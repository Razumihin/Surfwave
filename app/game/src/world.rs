//! Light, and the coast behind the lagoon: beach, plants, a bluff, a few houses. What it is made of
//! and what stands on it comes from Blender (`scenery/`); everything further inland is one picture on the sky dome (`solver/panorama.cpp`).
use crate::{Session, noise, place::{PLACES, Place, Style}, scenery::{Model, Shade, along, models, picture}, sky::Sky};
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster},
    math::ops,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError},
    shader::ShaderRef,
};
use surfwave_sim::rng::Rng;

/// What a vertex belongs to, stored in the alpha of its colour (see land.wesl). Below 1 it is ground,
/// and the alpha is how much snow lies there.
const ROCK: f32 = 2.0;
const BUILT: f32 = 3.0;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct LandMaterial {
    #[uniform(0)]
    params: Vec4,
    #[texture(1)]
    #[sampler(2)]
    noise: Handle<Image>,
    /// Colour and height of LAYERS in land.wesl (`scenery/ground.py`).
    #[texture(3, dimension = "2d_array")]
    #[sampler(4)]
    ground: Handle<Image>,
    /// Their slope and shade.
    #[texture(5, dimension = "2d_array")]
    shape: Handle<Image>,
    /// Lit pictures of everything built (`scenery/buildings.py`).
    #[texture(6)]
    #[sampler(7)]
    built: Handle<Image>,
    #[texture(8)]
    shade: Handle<Image>,
}
impl Material for LandMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/land.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "shaders/land.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(_: &MaterialPipeline, d: &mut RenderPipelineDescriptor, layout: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        d.primitive.cull_mode = None;
        d.vertex.buffers = vec![layout.0.get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0), Mesh::ATTRIBUTE_NORMAL.at_shader_location(1), Mesh::ATTRIBUTE_UV_0.at_shader_location(2), Mesh::ATTRIBUTE_COLOR.at_shader_location(3)])?];
        Ok(())
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct PlantMaterial {
    #[uniform(0)]
    params: Vec4,
    /// Rows are plants, columns the direction they were photographed from (`scenery/plants.py`).
    #[texture(1)]
    #[sampler(2)]
    sheet: Handle<Image>,
}
impl Material for PlantMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/plants.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "shaders/plants.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::AlphaToCoverage
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(_: &MaterialPipeline, d: &mut RenderPipelineDescriptor, layout: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        d.primitive.cull_mode = None;
        d.vertex.buffers = vec![layout.0.get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0), Mesh::ATTRIBUTE_NORMAL.at_shader_location(1), Mesh::ATTRIBUTE_UV_0.at_shader_location(2), Mesh::ATTRIBUTE_COLOR.at_shader_location(3)])?];
        Ok(())
    }
}

/// Side of each plant's picture in metres, in the order of PLANTS in `scenery/plants.py`.
const PICTURE: [f32; 13] = [15.9, 12.6, 18.4, 12.69, 17.39, 12.22, 17.51, 14.42, 6.4, 13.65, 11.55, 6.8, 2.6];
const PALMS: std::ops::Range<usize> = 0..3;
const BROAD: std::ops::Range<usize> = 3..6;
const IRONWOOD: std::ops::Range<usize> = 6..8;
const SCRUB: usize = 8;
const JUNGLE: std::ops::Range<usize> = 9..11;
const UNDER: usize = 11;
const LYME: usize = 12;
/// Where the crown of each sits and how wide it is, in shares of its picture.
const CROWN: [(f32, f32); 13] = [(0.80, 0.30), (0.76, 0.36), (0.82, 0.27), (0.50, 0.42), (0.52, 0.42), (0.36, 0.42), (0.45, 0.17), (0.45, 0.17), (0.12, 0.40), (0.55, 0.38), (0.55, 0.38), (0.25, 0.42), (0.1, 0.3)];

/// Part of the coast of one of `PLACES`.
#[derive(Component)]
struct Land(usize);

pub struct WorldPlugin;
impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((MaterialPlugin::<LandMaterial>::default(), MaterialPlugin::<PlantMaterial>::default()))
            .insert_resource(DirectionalLightShadowMap { size: 2048 })
            .insert_resource(GlobalAmbientLight { color: Color::srgb(0.65, 0.8, 1.0), brightness: 420.0, ..default() })
            .add_systems(Startup, setup)
            .add_systems(Update, wind.after(crate::advance));
    }
}

pub fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Default)]
struct Build {
    p: Vec<[f32; 3]>,
    n: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    c: Vec<[f32; 4]>,
    ix: Vec<u32>,
}
impl Build {
    fn push(&mut self, p: Vec3, n: Vec3, uv: [f32; 2], c: Vec3, kind: f32) -> u32 {
        self.p.push(p.into());
        self.n.push(n.normalize_or(Vec3::Y).into());
        self.uv.push(uv);
        self.c.push([c.x, c.y, c.z, kind]);
        self.p.len() as u32 - 1
    }
    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.p)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.n)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.c)
            .with_inserted_indices(Indices::U32(self.ix))
    }

    /// A photographed plant: a card that turns to the camera. Its colour is its size, kind and tint.
    fn plant(&mut self, foot: Vec3, kind: usize, scale: f32, tint: f32) {
        let q = [(-0.5, 0.0), (0.5, 0.0), (0.5, 1.0), (-0.5, 1.0)].map(|(x, y): (f32, f32)| self.push(foot, Vec3::Y, [x, y], vec3(PICTURE[kind] * scale, kind as f32, tint), 1.0));
        self.ix.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
    }

    /// `c`: what the shader is told of it, `kind` ROCK or BUILT.
    fn model(&mut self, m: &Model, at: &Mat4, c: Vec3, kind: f32) {
        let first = self.p.len() as u32;
        for v in &m.v {
            self.push(at.transform_point3(vec3(v[0], v[1], v[2])), at.transform_vector3(vec3(v[3], v[4], v[5])), [v[6], v[7]], c, kind);
        }
        self.ix.extend(m.ix.iter().map(|i| first + i));
    }
}

/// Meshes for stretches of the shore, so that what is out of sight is not drawn.
#[derive(Default)]
struct Coast(std::collections::BTreeMap<i32, Build>);
impl Coast {
    fn at(&mut self, z: f32) -> &mut Build {
        self.0.entry((z / 300.0).floor() as i32).or_default()
    }
    /// `room` is kept around each for what the shader adds.
    fn meshes(self, room: f32) -> Vec<(Mesh, Aabb)> {
        self.0.into_values().map(|b| {
            let p = |f: fn(Vec3, Vec3) -> Vec3| b.p.iter().map(|p| Vec3::from(*p)).reduce(f).unwrap();
            let round = Aabb::from_min_max(p(Vec3::min) - room, p(Vec3::max) + room);
            (b.mesh(), round)
        }).collect()
    }
}

/// Stones, thrown on the shore one by one.
struct Quarry {
    lava: Vec<&'static Model>,
    boulder: Vec<&'static Model>,
    shelf: Vec<&'static Model>,
}
impl Quarry {
    fn open() -> Self {
        Self { lava: models("lava"), boulder: models("boulder"), shelf: models("shelf") }
    }
    /// Every stone comes in three grades: what is small or far gets a coarse one.
    fn drop(kind: &[&'static Model], b: &mut Coast, at: Vec3, size: f32, r: &mut Rng) {
        let grade = ((size < 2.6) as usize + (size < 1.5) as usize + (at.z.abs() > 800.0) as usize).min(2);
        let m = kind[(r.f() * (kind.len() / 3) as f64) as usize * 3 + grade];
        let turn = Quat::from_euler(EulerRot::YXZ, r.range(0.0, 6.28) as f32, r.range(-0.3, 0.3) as f32, r.range(-0.3, 0.3) as f32);
        let tone = Vec3::splat(r.range(0.65, 1.3) as f32);
        b.at(at.z).model(m, &(Mat4::from_translation(at) * Mat4::from_quat(turn) * Mat4::from_scale(Vec3::splat(size))), tone, ROCK);
    }
}

/// Sample positions: `fine` apart in the middle, spreading out to `end` on both sides.
fn spread(start: f32, end: f32, fine: f32, flat: (f32, f32), grow: f32) -> Vec<f32> {
    let (mut v, mut x) = (vec![start], start);
    while x < end {
        x += fine + grow * (x - flat.1).max(flat.0 - x).max(0.0);
        v.push(x);
    }
    v
}

fn coast(at: &Place) -> Vec<(Mesh, Aabb)> {
    let (samoa, iceland) = (at.style == Style::Samoa, at.style == Style::Iceland);
    let shore = |z: f32| at.shore(z);
    let mut all = Build::default();
    let (zs, ss) = (spread(-7000.0, 7000.0, 5.0, (-600.0, 1000.0), 0.03), spread(-60.0, at.inland, 2.0, (-10.0, 50.0), if iceland { 0.022 } else { 0.035 }));
    for &z in &zs {
        for &s in &ss {
            let h = |ds: f32, dz: f32| at.ground(s + ds, z + dz);
            let e = if s < 45.0 { 1.0 } else { 6.0 };
            let y = h(0.0, 0.0);
            let bend = (shore(z + 4.0) - shore(z - 4.0)) / 8.0; // the grid is slanted where the shore is
            let slope = (h(e, 0.0) - h(-e, 0.0)) / (2.0 * e);
            let n = vec3(-slope, 1.0, -(h(0.0, e) - h(0.0, -e)) / (2.0 * e) + slope * bend);
            // hollows are shaded
            let round = 0.25 * (h(22.0, 0.0) + h(-22.0, 0.0) + h(0.0, 22.0) + h(0.0, -22.0));
            let open = if s < 40.0 { 1.0 } else { (0.85 - (round - y) * 0.09).clamp(0.35, 1.0) };
            // shares of what covers the beach: turf or moss, forest floor or winter grass, bare rock; and snow
            let p = vec2(s, z);
            let steep = step(0.55, 0.95, slope.abs());
            let (cover, snow) = if iceland {
                let lava = at.station == "grindavik";
                // moss over the lava, winter grass where there is soil: along the point, and past the harbour
                let turf = step(-0.12, 0.22, noise::fbm(p * 0.007, 0, 4, 78) + if lava { -0.16 } else { 0.10 + 0.5 * step(900.0, 1400.0, z) });
                let bare = step(0.10, 0.40, slope.abs() + 0.7 * noise::fbm(p * 0.03, 0, 3, 79)) * (1.0 - 0.8 * step(900.0, 1400.0, z)) * if lava { 0.9 } else { 0.35 };
                let snow = step(0.12, 0.36, noise::fbm(p * 0.013, 0, 5, 80) + (round - y) * 0.10) * step(60.0, 130.0, s);
                (vec3(1.0 - turf, turf, bare), snow * 0.9)
            } else {
                let wood = step(-0.16, 0.0, forest(at, s, z)) * step(40.0, 62.0, s);
                // steep ground is bare in Hawaii, and overgrown where it never stops raining
                let wood = if samoa { wood.max(steep) } else { wood };
                (vec3(1.0 - wood, wood, if samoa { 0.12 * steep } else { steep }), 0.0)
            };
            let open = if iceland { open } else { open * (1.0 - 0.35 * cover.y) };
            all.push(vec3(shore(z) + s, y, z), n, [s, open], cover, snow);
        }
    }
    let w = ss.len();
    let mut b = Coast::default();
    for j in 0..zs.len() - 1 {
        let b = b.at(zs[j]);
        let first = b.p.len() as u32;
        // each stretch has its own copy of the rows it needs
        let rows = if first == 0 { j..j + 2 } else { j + 1..j + 2 };
        let of = rows.start * w..rows.end * w;
        b.p.extend(&all.p[of.clone()]);
        b.n.extend(&all.n[of.clone()]);
        b.uv.extend(&all.uv[of.clone()]);
        b.c.extend(&all.c[of]);
        let (q, w) = (b.p.len() as u32 - 2 * w as u32, w as u32);
        for q in q..q + w - 1 {
            b.ix.extend([q, q + w, q + 1, q + 1, q + w, q + w + 1]);
        }
    }
    b.meshes(1.0)
}

/// Where trees stand (above about -0.12) and where grass is left open.
fn forest(at: &Place, s: f32, z: f32) -> f32 {
    let jungle = if at.style == Style::Samoa { 0.25 * step(0.0, 60.0, s - at.foot(z)) } else { 0.0 };
    jungle + noise::fbm(vec2(s, z) * if s < 200.0 { 0.014 } else { 0.0075 }, 0, 3, 44) + 0.16 * step(150.0, 320.0, s)
}

/// What stands on a coast: built things and stones, plants, and the shade of it all on the ground.
struct Stand {
    built: Coast,
    green: Coast,
    shade: Shade,
}
impl Stand {
    fn build(&mut self, place: &Place, m: &Model, s: f32, z: f32, turn: f32, tint: f32) {
        let at = Mat4::from_translation(vec3(place.shore(z) + s, place.ground(s, z), z)) * Mat4::from_rotation_y(turn);
        self.shade.solid(place, m, &at);
        self.built.at(z).model(m, &at, Vec3::splat(tint), BUILT);
    }
    fn plant(&mut self, place: &Place, foot: Vec3, kind: usize, scale: f32, tint: f32) {
        let (up, wide) = (CROWN[kind].0 * PICTURE[kind] * scale, CROWN[kind].1 * PICTURE[kind] * scale);
        self.shade.round(place, foot, up, wide, if PALMS.contains(&kind) { 0.6 } else { 0.85 });
        self.green.at(foot.z).plant(foot, kind, scale, tint);
    }
}

/// The fishing town, its harbour and lighthouse, and rock along the shore.
fn town(place: &Place) -> Stand {
    let mut r = Rng::new(12);
    let mut b = Stand { built: Coast::default(), green: Coast::default(), shade: Shade::new(place) };
    let (stones, houses) = (Quarry::open(), models("gabled"));
    let grindavik = place.station == "grindavik";
    let at = |s: f32, z: f32| vec3(place.shore(z) + s, place.ground(s, z), z);
    // Thorlakshofn lies behind its harbour at the end of the point; Grindavik across the lava to the west
    let (rows, from, to, back) = if grindavik { (9, -1500.0, -860.0, 420.0) } else { (8, 330.0, 980.0, 120.0) };
    for row in 0..rows {
        let mut z = from + 9.0 * row as f32;
        while z < to {
            z += r.range(19.0, 34.0) as f32;
            let s = back + 42.0 * row as f32 + r.range(-5.0, 5.0) as f32;
            if r.f() < 0.8 {
                // mostly white ones
                let kind = [0, 0, 0, 1, 1, 2, 3, 4][(r.f() * 7.99) as usize];
                b.build(place, houses[kind], s, z, r.range(-0.12, 0.12) as f32, r.range(0.82, 1.05) as f32);
            }
        }
    }
    if grindavik {
        // Really some 900 m from this corner of the point; brought near enough to be seen from the water.
        b.build(place, models("hopsnes")[0], 62.0, -255.0, 0.0, 1.0);
    } else {
        // the fish works, and the breakwater the wave runs up to
        for (s, z, tint) in [(58.0, 470.0, 0.95), (66.0, 540.0, 1.0), (60.0, 620.0, 0.88)] {
            b.build(place, models("works")[0], s, z, 0.0, tint);
        }
        b.build(place, models("hafnarnes")[0], 50.0, 53.0, 0.0, 1.0);
        let boat = models("trawler")[0];
        for (out, z, turn) in [(26.0, 566.0, 0.10), (31.0, 598.0, -0.06), (24.0, 640.0, 3.0)] {
            let at = Mat4::from_translation(vec3(place.shore(z) - out, 0.1, z)) * Mat4::from_rotation_y(turn);
            b.built.at(z).model(boat, &at, Vec3::ONE, BUILT);
        }
        let root = at(-4.0, 452.0);
        for k in 0..1100 {
            let f = k as f32 / 1100.0;
            let p = root + vec3(-105.0 * f, 0.0, 275.0 * f) + vec3(r.range(-7.0, 7.0) as f32, 0.0, r.range(-5.0, 5.0) as f32);
            Quarry::drop(&stones.lava, &mut b.built, p.with_y(r.range(-0.5, 3.0) as f32), r.range(1.0, 2.1) as f32, &mut r);
        }
    }
    // Lava blocks, washed by the sea. The point at Thorlakshofn is all round boulders; past its harbour comes sand.
    for _ in 0..if grindavik { 3800 } else { 6000 } {
        let z = r.range(-1900.0, 1400.0) as f32;
        if !grindavik && z > 440.0 {
            continue;
        }
        let clump = along(z, 59.0, 90);
        let (kind, s, size) = if grindavik {
            (&stones.lava, 12.0 + 26.0 * clump + r.range(-24.0, 18.0) as f32, 0.5 + 3.0 * r.f().powi(3) as f32)
        } else {
            (&stones.boulder, 6.0 + 14.0 * clump + r.range(-22.0, 18.0) as f32, 0.35 + 1.1 * r.f().powi(3) as f32)
        };
        let p = at(s, z);
        Quarry::drop(kind, &mut b.built, p, size, &mut r);
        b.shade.round(place, p, 0.0, size * 1.5, 0.7);
    }
    if grindavik {
        for _ in 0..90 {
            let z = r.range(-900.0, 700.0) as f32;
            let p = at(r.range(-9.0, 9.0) as f32, z) - Vec3::Y * 0.4;
            Quarry::drop(&stones.shelf, &mut b.built, p, r.range(2.5, 6.0) as f32, &mut r);
        }
    }
    // lyme grass above the stones, thinning out inland
    let mut tufts: Vec<(f32, f32)> = (0..if grindavik { 3500 } else { 6500 }).map(|_| (34.0 + 230.0 * r.f().powi(2) as f32, r.range(-1000.0, 1000.0) as f32)).filter(|(s, z)| noise::fbm(vec2(*s, *z) * 0.045, 0, 3, 91) > 0.0).collect();
    tufts.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (s, z) in tufts {
        b.plant(place, at(s, z) - Vec3::Y * 0.05, LYME, r.range(0.55, 1.15) as f32, r.range(0.75, 1.15) as f32);
    }
    b
}

/// Houses and towers, and the plants around them.
fn growth(place: &Place) -> Stand {
    let samoa = place.style == Style::Samoa;
    if place.style == Style::Iceland {
        return town(place);
    }
    let forest = |s: f32, z: f32| forest(place, s, z);
    let mut r = Rng::new(8);
    let mut b = Stand { built: Coast::default(), green: Coast::default(), shade: Shade::new(place) };
    let stones = Quarry::open();
    let at = |s: f32, z: f32| vec3(place.shore(z) + s, place.ground(s, z), z);
    let mut lots: Vec<(f32, f32)> = vec![];
    let (beach, fale, palagi) = (models("beach"), models("fale"), models("palagi"));
    let mut z = -720.0;
    while z < 900.0 {
        z += r.range(24.0, 85.0) as f32;
        let s = r.range(62.0, 84.0) as f32;
        let (turn, tint, pick) = (r.range(-0.2, 0.2) as f32, r.range(0.85, 1.05) as f32, r.f());
        if samoa {
            // a village on the flat ground, nothing under the spurs
            if z.abs() < 420.0 && place.foot(z) > 105.0 && (z - 66.0).abs() > 22.0 {
                let two = (pick * 40.0) as usize % 2;
                if pick < 0.55 { b.build(place, fale[two], s, z, turn, tint) } else { b.build(place, palagi[two], s + 8.0, z, turn, tint) }
                lots.push((s, z));
            }
        } else if r.f() < 0.72 {
            b.build(place, beach[(pick * 3.99) as usize], s, z, turn, tint);
            lots.push((s, z));
        }
    }
    let canoe = models("canoe")[0];
    if samoa {
        b.build(place, models("church")[0], 74.0, 66.0, 0.0, 1.0);
        lots.extend([(74.0, 66.0), (54.0, 58.0), (54.0, 74.0)]); // and a green before it
        for (s, z, turn) in [(27.0, -38.0, 1.2), (28.0, -32.0, 1.3), (29.0, 118.0, 1.7)] {
            b.build(place, canoe, s, z, turn, 1.0);
        }
    } else {
        b.build(place, models("tower")[0], 30.0, 40.0, 0.0, 1.0);
        b.build(place, models("tower")[0], 30.0, -420.0, 0.0, 1.0);
        for (s, z, turn) in [(31.0, 84.0, 1.1), (32.0, 91.0, 1.25)] {
            b.build(place, canoe, s, z, turn, 1.0);
        }
    }
    // Lava rock: where the spurs come down to the water in Samoa, with a few strays along the beach;
    // at the corner of the bay in Hawaii, where people jump from it.
    for _ in 0..2600 {
        let z = r.range(-1500.0, 1900.0) as f32;
        let near = if samoa { (1.0 - step(45.0, 95.0, place.foot(z))).max(0.012) } else { ops::exp(-((z - 225.0) / 42.0).powi(2)).max(0.9 * ops::exp(-((z + 610.0) / 70.0).powi(2))) };
        if r.f() as f32 > near {
            continue;
        }
        let (s, big) = (r.range(-14.0, 22.0) as f32, (r.f() * r.f()) as f32);
        let (kind, size) = if big > 0.5 && near > 0.3 { (&stones.shelf, 5.5 * big) } else { (&stones.lava, 0.5 + 4.2 * big) };
        let p = at(s, z) - Vec3::Y * size * 0.12;
        Quarry::drop(kind, &mut b.built, p, size, &mut r);
        b.shade.round(place, p, 0.0, size * 1.5, 0.7);
    }
    let free = |s: f32, z: f32, gap: f32| lots.iter().all(|(a, b)| (s - a + 4.0).abs() > gap || (z - b).abs() > gap);
    let mut plants: Vec<(f32, f32, usize, f32, f32)> = vec![];
    let mut put = |r: &mut Rng, s: f32, z: f32, kinds: std::ops::Range<usize>, small: f64, large: f64| {
        let kind = kinds.start + (r.f() * kinds.len() as f64) as usize;
        plants.push((s, z, kind, r.range(small, large) as f32, r.range(0.80, 1.18) as f32));
    };
    // palms along the top of the beach and between the houses
    for _ in 0..if samoa { 900 } else { 360 } {
        let (s, z) = (r.range(36.0, 110.0) as f32, r.range(-1000.0, 1200.0) as f32);
        if free(s, z, 9.0) && noise::fbm(vec2(z * 0.012, 1.0), 0, 2, 61) > -0.12 {
            put(&mut r, s, z, PALMS, 0.75, 1.1);
        }
    }
    // naupaka at the edge of the sand
    for _ in 0..1300 {
        let z = r.range(-1000.0, 1200.0) as f32;
        let s = 41.0 + 12.0 * along(z, 40.0, 63) + r.range(-4.0, 6.0) as f32;
        put(&mut r, s, z, SCRUB..SCRUB + 1, 0.35, 1.05);
    }
    for _ in 0..2600 {
        let (s, z) = (50.0 + 190.0 * r.f() as f32, r.range(-1100.0, 1300.0) as f32);
        // away from the village the jungle hangs over the beach
        let s = if samoa && z.abs() > 430.0 { s - 14.0 * r.f() as f32 } else { s };
        if free(s, z, 12.0) && forest(s, z) > -0.14 {
            let kinds = match r.f() {
                q if samoa && q < 0.25 => PALMS,
                q if samoa && q < 0.65 => JUNGLE,
                q if !samoa && q < 0.26 => IRONWOOD,
                q if q < 0.75 => BROAD,
                _ => JUNGLE,
            };
            put(&mut r, s, z, kinds, 0.65, 1.1);
        }
    }
    // what grows under them, thick at the edge of the forest
    for _ in 0..if samoa { 4200 } else { 1900 } {
        let (s, z) = (44.0 + 200.0 * r.f() as f32, r.range(-1100.0, 1300.0) as f32);
        if free(s, z, 9.0) && (-0.22..0.12).contains(&forest(s, z)) {
            let kind = if samoa || r.f() < 0.35 { UNDER } else { SCRUB };
            put(&mut r, s, z, kind..kind + 1, 0.5, 1.1);
        }
    }
    // the forest on the bluff
    for _ in 0..if samoa { 60000 } else { 42000 } {
        let (s, z) = (if samoa { 60.0 } else { 150.0 } + if samoa { 1080.0 } else { 850.0 } * r.f().powf(1.6) as f32, (r.f() + r.f() + r.f() - 1.5) as f32 * 3400.0 + 100.0);
        if z.abs() < 6500.0 && forest(s, z) > -0.12 && (s > 150.0 || s > place.foot(z)) && free(s, z, 14.0) {
            // few umbrella crowns here: in rows they look like terraces
            let kinds = match r.f() {
                q if q < 0.09 => if samoa { PALMS } else { IRONWOOD },
                q if q < 0.13 => 4..5,
                q if q < 0.24 => 3..4,
                q if q < 0.36 => 5..6,
                _ => JUNGLE,
            };
            let far = 1.0 + z.abs() as f64 / 6000.0;
            put(&mut r, s, z, kinds, 0.50 * far, 0.95 * far);
        }
    }
    // the ones behind first: cards blend at their edges
    plants.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (s, z, kind, scale, tint) in plants {
        // out on the slopes the trunks are lost among the neighbours
        let sunk = if s > 170.0 { 2.6 * scale } else { 0.15 };
        b.plant(place, at(s, z) - Vec3::Y * sunk, kind, scale, tint);
    }
    b
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<LandMaterial>>, mut plants: ResMut<Assets<PlantMaterial>>, mut images: ResMut<Assets<Image>>, sky: Res<Sky>) {
    commands.spawn((
        DirectionalLight { illuminance: 4200.0, color: Color::srgb(1.0, 0.95, 0.86), shadow_maps_enabled: true, ..default() },
        Transform::default(), // turned by view::light
        // only the surfer casts shadows, so keep the map tight around the action
        CascadeShadowConfigBuilder { num_cascades: 1, minimum_distance: 0.1, maximum_distance: 26.0, ..default() }.build(),
    ));
    let (coasts, stands, pictures) = std::thread::scope(|sc| {
        let jobs = PLACES.each_ref().map(|p| (sc.spawn(|| coast(p)), sc.spawn(|| growth(p))));
        let pictures = [("ground.png", 7, false, false), ("ground_shape.png", 7, false, true), ("buildings.png", 1, false, false), ("plants.png", 1, true, false)].map(|(n, l, c, p)| sc.spawn(move || picture(n, l, c, p)));
        let (coasts, stands): (Vec<_>, Vec<_>) = jobs.into_iter().map(|(a, b)| (a.join().unwrap(), b.join().unwrap())).unzip();
        (coasts, stands, pictures.map(|p| p.join().unwrap()))
    });
    let [ground, shape, built, sheet] = pictures.map(|p| images.add(p));
    let noise = sky.noise.clone();
    let leaves = plants.add(PlantMaterial { params: Vec4::ZERO, sheet });
    for (i, (coast, stand)) in coasts.into_iter().zip(stands).enumerate() {
        let look = mats.add(LandMaterial { params: vec4(0.0, i as f32, 0.0, 0.0), noise: noise.clone(), ground: ground.clone(), shape: shape.clone(), built: built.clone(), shade: images.add(stand.shade.image()) });
        for (m, round) in coast.into_iter().chain(stand.built.meshes(1.0)) {
            commands.spawn((Land(i), Mesh3d(meshes.add(m)), MeshMaterial3d(look.clone()), round, NotShadowCaster, Visibility::Hidden));
        }
        for (m, round) in stand.green.meshes(20.0) {
            commands.spawn((Land(i), Mesh3d(meshes.add(m)), MeshMaterial3d(leaves.clone()), round, NotShadowCaster, Visibility::Hidden));
        }
    }
}

fn wind(s: Res<Session>, mut lands: Query<(&Land, &mut Visibility)>, mut mats: ResMut<Assets<LandMaterial>>, mut plants: ResMut<Assets<PlantMaterial>>) {
    for (l, mut v) in &mut lands {
        v.set_if_neq(if l.0 == s.place { Visibility::Visible } else { Visibility::Hidden });
    }
    for (_, m) in plants.iter_mut() {
        m.params.x = s.surf.t as f32;
    }
    for (_, m) in mats.iter_mut() {
        m.params.x = s.surf.t as f32;
    }
}
