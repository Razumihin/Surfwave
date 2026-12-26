//! Light, and the coast behind the lagoon: beach, plants, a bluff, a few houses. The plants
//! are photographs of Blender models (`scenery/plants.py`); everything further inland is one picture on the sky dome (`solver/panorama.cpp`).
use crate::{Session, noise};
use bevy::{
    image::{ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster},
    math::ops,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError},
    shader::ShaderRef,
};
use surfwave_sim::rng::Rng;

/// Toward the sun; same as SUN in sky.wesl.
const SUN: Vec3 = vec3(0.52, 0.64, -0.565);
/// What a vertex belongs to, stored in the alpha of its colour (see land.wesl).
const GROUND: f32 = 0.0;
const SOLID: f32 = 1.0;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct LandMaterial {
    #[uniform(0)]
    params: Vec4,
    #[texture(1)]
    #[sampler(2)]
    noise: Handle<Image>,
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
const PICTURE: [f32; 9] = [15.9, 12.6, 18.4, 12.69, 17.39, 12.22, 17.51, 14.42, 6.4];
const PALMS: std::ops::Range<usize> = 0..3;
const BROAD: std::ops::Range<usize> = 3..6;
const IRONWOOD: std::ops::Range<usize> = 6..8;
const SCRUB: usize = 8;

/// The loaded sheet, until it has been given its smaller copies.
#[derive(Resource)]
struct Sheet(Handle<Image>);

pub struct WorldPlugin;
impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((MaterialPlugin::<LandMaterial>::default(), MaterialPlugin::<PlantMaterial>::default()))
            .insert_resource(DirectionalLightShadowMap { size: 2048 })
            .insert_resource(GlobalAmbientLight { color: Color::srgb(0.65, 0.8, 1.0), brightness: 420.0, ..default() })
            .add_systems(Startup, setup)
            .add_systems(Update, (wind.after(crate::advance), shrink.run_if(resource_exists::<Sheet>)));
    }
}

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// x of the waterline: a long beach that opens into a bay beyond the pass. Mirrored in water.wesl.
pub fn shore(z: f32) -> f32 {
    500.0 + 880.0 * step(230.0, 620.0, z) + 16.0 * ops::sin(z * 0.011) + 7.0 * ops::sin(z * 0.031 + 1.0)
}

/// Height of the ground `s` metres inland of the waterline.
fn ground(s: f32, z: f32) -> f32 {
    if s < 0.0 {
        return s * 0.05;
    }
    let beach = 2.9 * (1.0 - ops::exp(-s / 26.0)) + 0.9 * step(24.0, 40.0, s);
    let p = vec2(s, z);
    // the bluff steps back behind a coastal strip and is cut by gullies; a river valley meets the bay
    let line = 190.0 + 90.0 * noise::fbm(vec2(z * 0.0021, 3.0), 0, 3, 21);
    let gully = noise::ridged(vec2(s * 0.0022, z * 0.0062), 4, 9);
    let valley = 1.0 - 0.85 * ops::exp(-((z - 1050.0) / 330.0).powi(2));
    let up = step(line, line + 210.0, s);
    let bluff = up * valley * (20.0 + 38.0 * gully) + (s - line - 120.0).max(0.0) * 0.022 * valley;
    beach + bluff + step(45.0, 90.0, s) * 1.6 * noise::fbm(p * 0.02, 0, 4, 5) + up * 9.0 * noise::fbm(p * 0.018, 0, 4, 15)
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

    fn slab(&mut self, at: Mat4, size: Vec3, c: Vec3) {
        for (n, u) in [(Vec3::X, Vec3::Y), (Vec3::NEG_X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::NEG_Y, Vec3::Z), (Vec3::Z, Vec3::Y), (Vec3::NEG_Z, Vec3::Y)] {
            let v = n.cross(u);
            let q: [u32; 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b)| self.push(at.transform_point3((n + u * a + v * b) * size * 0.5), at.transform_vector3(n), [0.0, 0.0], c, SOLID));
            self.ix.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
        }
    }

    /// A wooden beach house on posts, its porch to the sea.
    fn house(&mut self, foot: Vec3, r: &mut Rng) {
        let mut f = |a: f32, b: f32| r.range(a as f64, b as f64) as f32;
        let (w, d, h) = (f(9.0, 15.0), f(7.0, 10.0), if f(0.0, 1.0) < 0.4 { 5.6 } else { 3.0 });
        let at = Mat4::from_translation(foot + Vec3::Y * 0.9) * Mat4::from_rotation_y(f(-0.25, 0.25));
        let wall = [vec3(0.52, 0.53, 0.50), vec3(0.24, 0.33, 0.34), vec3(0.42, 0.36, 0.26), vec3(0.20, 0.26, 0.20), vec3(0.60, 0.57, 0.48)][f(0.0, 4.99) as usize];
        let roof = [vec3(0.12, 0.12, 0.125), vec3(0.22, 0.085, 0.05), vec3(0.10, 0.15, 0.12), vec3(0.24, 0.22, 0.19)][f(0.0, 3.99) as usize];
        let (trim, glass) = (vec3(0.66, 0.66, 0.62), vec3(0.025, 0.035, 0.045));
        let mv = |x: f32, y: f32, z: f32| at * Mat4::from_translation(vec3(x, y, z));
        self.slab(mv(0.0, h / 2.0, 0.0), vec3(d, h, w), wall);
        self.slab(mv(-d / 2.0 - 1.4, -0.1, 0.0), vec3(2.8, 0.2, w), vec3(0.25, 0.19, 0.13));
        for k in 0..5 {
            let z = (k as f32 / 4.0 - 0.5) * (w - 0.3);
            self.slab(mv(-d / 2.0 - 2.7, 1.25, z), vec3(0.14, 2.7, 0.14), trim);
            self.slab(mv(0.0, -0.8, z), vec3(d, 1.6, 0.25), vec3(0.15, 0.13, 0.11));
        }
        self.slab(mv(-d / 2.0 - 2.7, 0.9, 0.0), vec3(0.07, 0.08, w), trim);
        self.slab(mv(-d / 2.0 - 1.45, 2.65, 0.0), vec3(3.1, 0.14, w + 0.6), roof);
        for floor in 0..(h / 2.8) as usize {
            for k in 0..3 {
                let z = (k as f32 - 1.0) * w * 0.3;
                let y = 1.35 + 2.75 * floor as f32;
                self.slab(mv(-d / 2.0, y, z), vec3(0.10, 1.7, w * 0.21), trim);
                self.slab(mv(-d / 2.0, y, z), vec3(0.16, 1.5, w * 0.185), glass);
            }
        }
        let pitch = 0.42f32;
        for side in [-1.0f32, 1.0] {
            let len = (d / 2.0 + 0.7) / ops::cos(pitch);
            self.slab(mv(side * (d / 4.0 + 0.35), h + (d / 4.0 - 0.35) * ops::tan(pitch), 0.0) * Mat4::from_rotation_z(-side * pitch), vec3(len, 0.16, w + 1.2), roof);
            // gable
            let q = [vec3(-d / 2.0, h, side * w / 2.0), vec3(d / 2.0, h, side * w / 2.0), vec3(0.0, h + d / 2.0 * ops::tan(pitch), side * w / 2.0)].map(|p| self.push(at.transform_point3(p), at.transform_vector3(Vec3::Z * side), [0.0, 0.0], wall, SOLID));
            self.ix.extend(q);
        }
    }

    /// The yellow lifeguard tower every beach here has.
    fn tower(&mut self, foot: Vec3) {
        let at = Mat4::from_translation(foot);
        let mv = |x: f32, y: f32, z: f32| at * Mat4::from_translation(vec3(x, y, z));
        let (paint, wood) = (vec3(0.72, 0.42, 0.045), vec3(0.55, 0.52, 0.45));
        for (x, z) in [(-1.2, -1.2), (-1.2, 1.2), (1.2, -1.2), (1.2, 1.2)] {
            self.slab(mv(x, 1.1, z), vec3(0.18, 3.4, 0.18), wood);
        }
        self.slab(mv(0.0, 2.8, 0.0), vec3(3.4, 0.18, 3.4), wood);
        self.slab(mv(0.3, 4.0, 0.0), vec3(2.3, 2.3, 2.5), paint);
        self.slab(mv(-0.88, 4.3, 0.0), vec3(0.1, 1.0, 2.0), vec3(0.03, 0.04, 0.05));
        self.slab(mv(0.0, 5.25, 0.0), vec3(3.5, 0.16, 3.5), wood);
        self.slab(mv(2.6, 1.4, 0.0) * Mat4::from_rotation_z(-0.75), vec3(4.0, 0.12, 1.0), wood);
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

fn coast() -> Mesh {
    let mut b = Build::default();
    let (zs, ss) = (spread(-7000.0, 7000.0, 5.0, (-600.0, 1000.0), 0.03), spread(-60.0, 1150.0, 2.0, (-10.0, 50.0), 0.035));
    for &z in &zs {
        for &s in &ss {
            let h = |ds: f32, dz: f32| ground(s + ds, z + dz);
            let e = if s < 45.0 { 1.0 } else { 6.0 };
            let y = h(0.0, 0.0);
            let bend = (shore(z + 4.0) - shore(z - 4.0)) / 8.0; // the grid is slanted where the shore is
            let slope = (h(e, 0.0) - h(-e, 0.0)) / (2.0 * e);
            let n = vec3(-slope, 1.0, -(h(0.0, e) - h(0.0, -e)) / (2.0 * e) + slope * bend);
            // hollows are shaded
            let round = 0.25 * (h(22.0, 0.0) + h(-22.0, 0.0) + h(0.0, 22.0) + h(0.0, -22.0));
            let open = if s < 40.0 { 1.0 } else { (0.85 - (round - y) * 0.09).clamp(0.35, 1.0) };
            let g = noise::fbm(vec2(s, z) * 0.011, 0, 4, 77) + 0.5;
            let grass = vec3(0.060, 0.092, 0.026).lerp(vec3(0.140, 0.140, 0.055), g.clamp(0.0, 1.0));
            let cliff = vec3(0.115, 0.075, 0.048);
            let c = grass.lerp(cliff, step(0.62, 0.95, slope.abs()));
            // under the trees: dark, green and lumpy, so that gaps between crowns read as forest
            let wood = step(-0.16, 0.0, forest(s, z)) * step(46.0, 70.0, s);
            let c = c.lerp(vec3(0.030, 0.052, 0.016), 0.85 * wood);
            let open = open * (1.0 - 0.35 * wood);
            b.push(vec3(shore(z) + s, y, z), n, [s, open], c, GROUND);
        }
    }
    let w = ss.len() as u32;
    for j in 0..zs.len() as u32 - 1 {
        for i in 0..w - 1 {
            let q = j * w + i;
            b.ix.extend([q, q + w, q + 1, q + 1, q + w, q + w + 1]);
        }
    }
    b.mesh()
}

/// Where trees stand (above about -0.12) and where grass is left open.
fn forest(s: f32, z: f32) -> f32 {
    noise::fbm(vec2(s, z) * if s < 200.0 { 0.014 } else { 0.0075 }, 0, 3, 44) + 0.16 * step(150.0, 320.0, s)
}

/// Houses and towers, and the plants around them.
fn growth() -> (Mesh, Mesh) {
    let mut r = Rng::new(8);
    let (mut built, mut green) = (Build::default(), Build::default());
    let at = |s: f32, z: f32| vec3(shore(z) + s, ground(s, z), z);
    let mut lots: Vec<(f32, f32)> = vec![];
    let mut z = -720.0;
    while z < 900.0 {
        z += r.range(24.0, 85.0) as f32;
        let s = r.range(62.0, 84.0) as f32;
        if r.f() < 0.72 {
            built.house(at(s, z), &mut r);
            lots.push((s, z));
        }
    }
    built.tower(at(30.0, 40.0));
    built.tower(at(30.0, -420.0));
    let free = |s: f32, z: f32, gap: f32| lots.iter().all(|(a, b)| (s - a + 4.0).abs() > gap || (z - b).abs() > gap);
    let mut plants: Vec<(f32, f32, usize, f32, f32)> = vec![];
    let mut put = |r: &mut Rng, s: f32, z: f32, kinds: std::ops::Range<usize>, small: f64, large: f64| {
        let kind = kinds.start + (r.f() * kinds.len() as f64) as usize;
        plants.push((s, z, kind, r.range(small, large) as f32, r.range(0.80, 1.18) as f32));
    };
    // palms along the top of the beach and between the houses
    for _ in 0..360 {
        let (s, z) = (r.range(36.0, 110.0) as f32, r.range(-1000.0, 1200.0) as f32);
        if free(s, z, 9.0) && noise::fbm(vec2(z * 0.012, 1.0), 0, 2, 61) > -0.12 {
            put(&mut r, s, z, PALMS, 0.75, 1.1);
        }
    }
    // naupaka at the edge of the sand
    for _ in 0..760 {
        let (s, z) = (r.range(35.0, 48.0) as f32, r.range(-1000.0, 1200.0) as f32);
        put(&mut r, s, z, SCRUB..SCRUB + 1, 0.45, 1.05);
    }
    for _ in 0..2300 {
        let (s, z) = (50.0 + 190.0 * r.f() as f32, r.range(-1100.0, 1300.0) as f32);
        if free(s, z, 12.0) && forest(s, z) > -0.14 {
            let kinds = if r.f() < 0.26 { IRONWOOD } else { BROAD };
            put(&mut r, s, z, kinds, 0.65, 1.1);
        }
    }
    // the forest on the bluff
    for _ in 0..42000 {
        let (s, z) = (150.0 + 850.0 * r.f().powf(1.6) as f32, (r.f() + r.f() + r.f() - 1.5) as f32 * 3400.0 + 100.0);
        if z.abs() < 6500.0 && forest(s, z) > -0.12 {
            // few umbrella crowns here: in rows they look like terraces
            let kinds = match r.f() {
                q if q < 0.12 => IRONWOOD,
                q if q < 0.20 => 4..5,
                q if q < 0.62 => 3..4,
                _ => 5..6,
            };
            let far = 1.0 + z.abs() as f64 / 6000.0;
            put(&mut r, s, z, kinds, 0.55 * far, 0.95 * far);
        }
    }
    // the ones behind first: cards blend at their edges
    plants.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (s, z, kind, scale, tint) in plants {
        // out on the slopes the trunks are lost among the neighbours
        let sunk = if s > 170.0 { 2.6 * scale } else { 0.15 };
        green.plant(at(s, z) - Vec3::Y * sunk, kind, scale, tint);
    }
    (built.mesh(), green.mesh())
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<LandMaterial>>, mut plants: ResMut<Assets<PlantMaterial>>, mut images: ResMut<Assets<Image>>, assets: Res<AssetServer>) {
    commands.spawn((
        DirectionalLight { illuminance: 4200.0, color: Color::srgb(1.0, 0.95, 0.86), shadow_maps_enabled: true, ..default() },
        Transform::default().looking_to(-SUN, Vec3::Y),
        // only the surfer casts shadows, so keep the map tight around the action
        CascadeShadowConfigBuilder { num_cascades: 1, minimum_distance: 0.1, maximum_distance: 26.0, ..default() }.build(),
    ));
    let look = mats.add(LandMaterial { params: Vec4::ZERO, noise: images.add(noise::texture()) });
    let (built, green) = growth();
    for m in [coast(), built] {
        commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(look.clone()), NoFrustumCulling, NotShadowCaster));
    }
    let sheet = assets.load_builder().with_settings(|s: &mut ImageLoaderSettings| s.asset_usage = RenderAssetUsages::all()).load("plants.png");
    commands.spawn((Mesh3d(meshes.add(green)), MeshMaterial3d(plants.add(PlantMaterial { params: Vec4::ZERO, sheet: sheet.clone() })), NoFrustumCulling, NotShadowCaster));
    commands.insert_resource(Sheet(sheet));
}

/// Give the plant sheet smaller copies for the distance, once it has loaded. Leaves are kept from
/// thinning out: each copy covers as much as the original.
fn shrink(mut commands: Commands, sheet: Res<Sheet>, mut images: ResMut<Assets<Image>>, mut mats: ResMut<Assets<PlantMaterial>>) {
    const LEVELS: u32 = 7;
    let Some(mut im) = images.get_mut(&sheet.0) else { return };
    commands.remove_resource::<Sheet>();
    let (mut w, mut h) = (im.width() as usize, im.height() as usize);
    let Some(mut bytes) = im.data.take() else { return };
    let linear: Vec<f32> = (0..256).map(|i| ops::powf(i as f32 / 255.0, 2.2)).collect();
    let mut last = bytes.clone();
    for _ in 1..LEVELS {
        let (nw, nh) = (w / 2, h / 2);
        let mut next = vec![0u8; nw * nh * 4];
        for (k, o) in next.chunks_exact_mut(4).enumerate() {
            let (x, y) = (k % nw * 2, k / nw * 2);
            let q = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| ((y + b) * w + x + a) * 4);
            let a: f32 = q.iter().map(|i| last[i + 3] as f32).sum();
            for c in 0..3 {
                let v: f32 = q.iter().map(|i| linear[last[i + c] as usize] * (last[i + 3] as f32 + 0.5)).sum::<f32>() / (a + 2.0);
                o[c] = (ops::powf(v, 1.0 / 2.2) * 255.0 + 0.5) as u8;
            }
            o[3] = (a / 4.0 * 1.10).min(255.0) as u8;
        }
        bytes.extend_from_slice(&next);
        (w, h, last) = (nw, nh, next);
    }
    im.data = Some(bytes);
    im.texture_descriptor.mip_level_count = LEVELS;
    im.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear, mipmap_filter: ImageFilterMode::Linear, ..default() });
    mats.iter_mut().for_each(|_| {}); // the picture was replaced: bind it again
}

fn wind(s: Res<Session>, mut mats: ResMut<Assets<LandMaterial>>, mut plants: ResMut<Assets<PlantMaterial>>) {
    for (_, m) in plants.iter_mut() {
        m.params.x = s.surf.t as f32;
    }
    for (_, m) in mats.iter_mut() {
        m.params.x = s.surf.t as f32;
    }
}
