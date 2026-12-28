//! The sea surface, sky dome and spray: custom materials fed from the simulation.
use crate::{Session, place::PLACES, sky::Sky};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::{
        render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
use surfwave_sim::{
    layer::{H, N},
    patch::SPAN,
    reef::{D, DZ, PEAK, Reef, Wave, Z0, side_of},
    smoothstep,
};

/// Waves on screen at once. They last 128 s and are at least 6 s apart (`Surf::feed`); the outermost
/// carries the open sea, so none may be left out.
const SLOTS: usize = 24;
const DROPS: u32 = 120000;
/// How many of them are blown off the crest by the wind, and at how many places along it the wave is looked up.
const BLOWN: u32 = 34000;
const PLACES_ALONG: usize = 48;
/// Metres of reef behind the landing point that carry spray.
const SPRAY_REACH: f32 = 48.0;
const LIVE_DROPS: usize = 6000;

#[derive(Clone, Copy, Default, ShaderType, Debug)]
struct WaveInfo {
    a: Vec4,
    b: Vec4,
    x: Vec4,
}
#[derive(Clone, Default, ShaderType, Debug)]
struct WaterParams {
    waves: [WaveInfo; 4],
    chop: [Vec4; 16],
    p: Vec4,
    q: Vec4,
    r: Vec4,
    live: Vec4,
    sea: Vec4,
    bed: Vec4,
    run: Vec4,
    sun: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct WaterMaterial {
    #[uniform(0)]
    params: WaterParams,
    #[storage(1, read_only)]
    points: Handle<ShaderBuffer>,
    #[storage(2, read_only)]
    extra: Handle<ShaderBuffer>,
    #[storage(3, read_only)]
    crest: Handle<ShaderBuffer>,
    #[storage(4, read_only)]
    reef: Handle<ShaderBuffer>,
    #[texture(5)]
    #[sampler(6)]
    noise: Handle<Image>,
    #[storage(7, read_only)]
    layer: Handle<ShaderBuffer>,
    #[storage(8, read_only)]
    arc: Handle<ShaderBuffer>,
    #[texture(9, dimension = "2d_array")]
    #[sampler(10)]
    map: Handle<Image>,
    /// Light inside the clouds, for their shadows on the sea.
    #[texture(11, dimension = "3d")]
    #[sampler(12)]
    inner: Handle<Image>,
}

/// GPU copies of the live water, refreshed every frame, and of the reef, when it changes shape.
#[derive(Resource)]
struct Live {
    /// Edge of the reef, then the waterline, at every `DZ` from `Z0`.
    reef: Handle<ShaderBuffer>,
    shaped: (u32, usize),
    /// The wave library: points, extra, crest, tracks; and which reef it is of.
    library: (Handle<ShaderBuffer>, Handle<ShaderBuffer>, Handle<ShaderBuffer>, Handle<ShaderBuffer>),
    kind: &'static str,
    layer: Handle<ShaderBuffer>,
    arc: Handle<ShaderBuffer>,
    drops: Handle<ShaderBuffer>,
    motion: Handle<ShaderBuffer>,
    scratch: Vec<f32>,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct DropMaterial {
    #[storage(0, read_only)]
    drops: Handle<ShaderBuffer>,
    #[storage(1, read_only)]
    motion: Handle<ShaderBuffer>,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct SkyMaterial {
    #[uniform(0)]
    params: Vec4,
    /// The far land, painted by `solver/panorama.cpp`.
    #[texture(1)]
    #[sampler(2)]
    horizon: Handle<Image>,
    /// What the sky is made of, see `sky.rs`.
    #[texture(3)]
    #[sampler(4)]
    fair: Handle<Image>,
    #[texture(5, dimension = "3d")]
    #[sampler(6)]
    bodies: Handle<Image>,
    #[texture(7, dimension = "3d")]
    inner: Handle<Image>,
    #[texture(8, dimension = "3d")]
    billows: Handle<Image>,
    #[texture(9)]
    streaks: Handle<Image>,
    #[uniform(10)]
    air: Vec4,
}

#[derive(Clone, ShaderType, Debug)]
struct SprayParams {
    a: Vec4,
    b: Vec4,
    p: Vec4,
    q: Vec4,
    r: Vec4,
    c: Vec4,
    crest: [Vec4; PLACES_ALONG],
}
impl Default for SprayParams {
    fn default() -> Self {
        let z = Vec4::ZERO;
        Self { a: z, b: z, p: z, q: z, r: z, c: z, crest: [z; PLACES_ALONG] }
    }
}
#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct SprayMaterial {
    #[uniform(0)]
    params: SprayParams,
    #[storage(1, read_only)]
    tracks: Handle<ShaderBuffer>,
    #[storage(2, read_only)]
    reef: Handle<ShaderBuffer>,
}

fn double_sided(d: &mut RenderPipelineDescriptor) -> Result<(), SpecializedMeshPipelineError> {
    d.primitive.cull_mode = None;
    Ok(())
}

macro_rules! material {
    ($t:ty, $vertex:expr, $fragment:expr, $alpha:expr) => {
        impl Material for $t {
            fn vertex_shader() -> ShaderRef {
                $vertex
            }
            fn fragment_shader() -> ShaderRef {
                $fragment.into()
            }
            fn alpha_mode(&self) -> AlphaMode {
                $alpha
            }
            fn enable_prepass() -> bool {
                false
            }
            fn enable_shadows() -> bool {
                false
            }
            fn specialize(_: &MaterialPipeline, d: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
                double_sided(d)
            }
        }
    };
}
/// Drawn after everything that can stand in it, of which it shows what lies under water.
impl Material for WaterMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/water.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wesl".into()
    }
    fn reads_view_transmission_texture(&self) -> bool {
        true
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(_: &MaterialPipeline, d: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        double_sided(d)
    }
}
/// Drawn after everything solid, so that no cloud is marched through behind the sea or the land, but before the spray.
impl Material for SkyMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/skydome.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn depth_bias(&self) -> f32 {
        -1e6
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(_: &MaterialPipeline, d: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = &mut d.depth_stencil {
            depth.bias = default(); // it is only there for the order
        }
        double_sided(d)
    }
}
material!(DropMaterial, "shaders/drops.wesl".into(), "shaders/drops.wesl", AlphaMode::Blend);
material!(SprayMaterial, "shaders/spray.wesl".into(), "shaders/spray.wesl", AlphaMode::Blend);

/// The far land of every place.
#[derive(Resource)]
struct Horizons(Vec<Handle<Image>>);

#[derive(Component)]
struct Slot(usize);
/// The live water's own mesh, for calm water, where the wave's is too wide to show it.
#[derive(Component)]
struct OwnMesh;
#[derive(Component)]
struct SkyDome;
#[derive(Component)]
struct LipSpray;

/// Keeps imported-only shader modules loaded.
#[derive(Resource)]
struct SharedShaders(#[expect(dead_code)] [Handle<Shader>; 5]);

pub struct WaterPlugin;
impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((MaterialPlugin::<WaterMaterial>::default(), MaterialPlugin::<SkyMaterial>::default(), MaterialPlugin::<SprayMaterial>::default(), MaterialPlugin::<DropMaterial>::default()))
            .add_systems(Startup, setup)
            .add_systems(Update, (update_live, update_water, update_sky, update_spray).chain().after(crate::advance));
    }
}

/// How far the sea reaches along the reef and out from it, m: past where haze hides it. The same as
/// FAR in water.wesl.
const FAR: f32 = 25000.0;

/// Grid of (profile index, local spacing, along-reef position); the shader does the rest.
fn grid(n: usize, stride: usize, spacing: impl Fn(f32) -> f32) -> Mesh {
    let cols: Vec<usize> = (0..n - 1).step_by(stride).chain([n - 1]).collect();
    let (mut v, mut ix, mut z, mut rows) = (vec![], vec![], -FAR, 0u32);
    while z < FAR {
        // ever longer strides beyond the part with waves on it
        let d = spacing(z).max((z.abs() - 2400.0) * 0.15);
        v.extend(cols.iter().map(|&i| [i as f32, d, z]));
        z += d;
        rows += 1;
    }
    let c = cols.len() as u32;
    for r in 0..rows - 1 {
        for i in 0..c - 1 {
            let q = r * c + i;
            ix.extend([q, q + c, q + 1, q + 1, q + c, q + c + 1]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, v).with_inserted_indices(Indices::U32(ix))
}

/// One corner per cell of the live water: (column, -1 to tell it from `grid`, row).
fn own_grid() -> Mesh {
    let n = N as u32;
    let v: Vec<[f32; 3]> = (0..n * n).map(|q| [(q % n) as f32, -1.0, (q / n) as f32]).collect();
    let ix = (0..(n - 1) * (n - 1)).map(|k| k / (n - 1) * n + k % (n - 1)).flat_map(|q| [q, q + n, q + 1, q + 1, q + n, q + n + 1]).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, v).with_inserted_indices(Indices::U32(ix))
}

#[expect(clippy::too_many_arguments, reason = "one-off setup")]
fn setup(
    mut commands: Commands,
    s: Res<Session>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut water: ResMut<Assets<WaterMaterial>>,
    mut sky: ResMut<Assets<SkyMaterial>>,
    mut spray: ResMut<Assets<SprayMaterial>>,
    mut droplet: ResMut<Assets<DropMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    heaven: Res<Sky>,
    assets: Res<AssetServer>,
) {
    commands.insert_resource(SharedShaders(["shaders/sky.wesl", "shaders/clouds.wesl", "shaders/cumulus.wesl", "shaders/air.wesl", "shaders/mist.wesl"].map(|p| assets.load(p))));
    let reef = &s.surf.reef;
    let noise = heaven.noise.clone();
    let live = Live {
        reef: buffers.add(ShaderBuffer::from(lines(reef, s.place))),
        shaped: (reef.shaped, s.place),
        library: (buffers.add(ShaderBuffer::from(reef.a.clone())), buffers.add(ShaderBuffer::from(reef.b.clone())), buffers.add(ShaderBuffer::from(reef.steady.clone())), buffers.add(ShaderBuffer::from(reef.tracks.clone()))),
        kind: reef.kind.lib,
        layer: buffers.add(ShaderBuffer::from(vec![[0.0f32; 2]; N * N])),
        arc: buffers.add(ShaderBuffer::from(vec![-1.0f32; N * SPAN])),
        drops: buffers.add(ShaderBuffer::from(vec![[0.0f32; 4]; LIVE_DROPS])),
        motion: buffers.add(ShaderBuffer::from(vec![[0.0f32; 4]; LIVE_DROPS])),
        scratch: vec![],
    };
    let base = WaterMaterial {
        layer: live.layer.clone(),
        arc: live.arc.clone(),
        params: WaterParams::default(),
        points: live.library.0.clone(),
        extra: live.library.1.clone(),
        crest: live.library.2.clone(),
        reef: live.reef.clone(),
        noise,
        map: heaven.map.clone(),
        inner: heaven.inner.clone(),
    };
    // slot 0 follows the ridden wave's pocket and is dense there
    let fine = meshes.add(grid(reef.n, 1, |z| (0.14 + ((z + 3.0).abs() - 10.0).max(0.0) * 0.045).min(50.0)));
    let coarse = meshes.add(grid(reef.n, 4, |z| (2.0 + ((z - 50.0).abs() - 330.0).max(0.0) * 0.05).min(60.0)));
    for i in 0..SLOTS {
        let material = water.add(base.clone());
        if i == 0 {
            commands.spawn((OwnMesh, Mesh3d(meshes.add(own_grid())), MeshMaterial3d(material.clone()), NoFrustumCulling, NotShadowCaster, Visibility::Hidden));
        }
        commands.spawn((Slot(i), Mesh3d(if i == 0 { fine.clone() } else { coarse.clone() }), MeshMaterial3d(material), NoFrustumCulling, NotShadowCaster, Visibility::Hidden));
    }
    let horizons = PLACES.each_ref().map(|p| assets.load(p.horizon));
    commands.spawn((SkyDome, Mesh3d(meshes.add(Sphere::new(1.6 * FAR).mesh().ico(6).unwrap())), MeshMaterial3d(sky.add(SkyMaterial { params: vec4(0.0, PLACES[s.place].view[0], PLACES[s.place].view[1], 0.0), horizon: horizons[s.place].clone(), fair: heaven.fair.clone(), bodies: heaven.bodies_at(s.place).clone(), inner: heaven.inner.clone(), billows: heaven.billows.clone(), streaks: heaven.streaks.clone(), air: air(s.place) })), NoFrustumCulling, NotShadowCaster));
    commands.insert_resource(Horizons(horizons.to_vec()));

    let m = SprayMaterial { params: default(), tracks: live.library.3.clone(), reef: base.reef.clone() };
    commands.spawn((LipSpray, Mesh3d(meshes.add(droplets(DROPS))), MeshMaterial3d(spray.add(m)), NoFrustumCulling, NotShadowCaster));
    let quads = meshes.add(droplets(LIVE_DROPS as u32));
    commands.spawn((Mesh3d(quads), MeshMaterial3d(droplet.add(DropMaterial { drops: live.drops.clone(), motion: live.motion.clone() })), NoFrustumCulling, NotShadowCaster));
    commands.insert_resource(live);
}

fn droplets(n: u32) -> Mesh {
    let (mut v, mut ix) = (vec![], vec![]);
    for i in 0..n {
        v.extend([[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]| [i as f32, x, y]));
        ix.extend([0, 1, 2, 0, 2, 3].map(|k| i * 4 + k));
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, v).with_inserted_indices(Indices::U32(ix))
}

/// What the shaders know of the reef's outline: its edge, then the waterline.
fn lines(reef: &Reef, place: usize) -> Vec<f32> {
    let n = reef.edge_x.len();
    reef.edge_x.iter().copied().chain((0..n).map(|i| PLACES[place].shore((Z0 + i as f64 * DZ) as f32))).collect()
}

fn info(reef: &Reef, w: Option<&Wave>, t: f64) -> WaveInfo {
    let Some(w) = w else { return WaveInfo { a: vec4(-1.0, 1.0, 0.0, 0.0), b: vec4(1.0, 1.0, 0.0, 0.0), x: Vec4::ZERO } };
    let age = t - w.t;
    let env = Reef::shown(age);
    WaveInfo {
        // times are relative to now, so f32 stays precise however long the session runs
        a: vec4(w.layer as f32, w.s as f32, (w.t - t) as f32, w.p as f32),
        b: vec4(w.c0 as f32, w.c1 as f32, (w.y * env) as f32, w.row_max as f32),
        x: vec4(reef.layers[w.layer].crest_x as f32, reef.layers[w.layer].land as f32, w.at as f32, w.grown as f32),
    }
}

fn update_water(s: Res<Session>, time: Res<Time>, mut gone: Local<f32>, mut slots: Query<(&Slot, &MeshMaterial3d<WaterMaterial>, &mut Visibility)>, mut mesh: Single<&mut Visibility, (With<OwnMesh>, Without<Slot>)>, mut mats: ResMut<Assets<WaterMaterial>>) {
    let (surf, reef) = (&s.surf, &s.surf.reef);
    // which way the board runs over the live water, down the face and along the reef, and how far it has come
    let b = &surf.surfer;
    let (n, f) = (b.normal.as_vec3(), b.fwd.as_vec3());
    let track = vec2(f.dot(vec3(n.y, -n.x, 0.0)), f.z).normalize_or(Vec2::Y);
    *gone = (*gone + b.speed_water as f32 * time.delta_secs()) % 1000.0;
    // slot 0, the finely meshed one with live water, is the wave under the surfer
    let mine = surf.surfer.wave;
    let own = surf.water.wide();
    **mesh = if own { Visibility::Visible } else { Visibility::Hidden };
    let live: Vec<&Wave> = surf.waves.iter().filter(|w| **w == mine || (-78.0..50.0).contains(&(surf.t - w.t))).collect();
    let focus = live.iter().position(|w| **w == mine);
    let order: Vec<usize> = focus.into_iter().chain((0..live.len()).filter(|&i| Some(i) != focus)).collect();
    for (slot, handle, mut vis) in &mut slots {
        let Some(&i) = order.get(slot.0) else {
            *vis = Visibility::Hidden;
            continue;
        };
        *vis = Visibility::Visible;
        let Some(mut m) = mats.get_mut(&handle.0) else { continue };
        let at = |k: Option<usize>| info(reef, k.and_then(|k| live.get(k)).copied(), surf.t);
        let z = surf.surfer.pos.z;
        let side = surf.surfer.side;
        let pocket = reef.pocket(live[i], side, surf.t);
        // (the mesh is finest a little behind its middle, as seen going right)
        let shift = if slot.0 > 0 { 0.0 } else if (z - pocket).abs() < 18.0 * live[i].grown { 0.5 * (z + pocket) + 3.0 * (1.0 - side) } else { z };
        m.params = WaterParams {
            waves: [at(Some(i)), at(i.checked_sub(1)), at(Some(i + 1)), at(i.checked_sub(2))],
            chop: surf.sea.chop.map(Vec4::from_array),
            p: vec4(surf.surfer.pos.x as f32, shift as f32, reef.tunit as f32, reef.dt as f32),
            q: vec4(reef.vert as f32, reef.n as f32, reef.rows as f32, D as f32),
            r: vec4(Z0 as f32, DZ as f32, surf.surfer.pos.z as f32, surf.t as f32),
            bed: vec4(reef.toe as f32, 0.65 / reef.slope as f32, if reef.kind.shore.is_empty() { 0.16 } else { 0.06 }, if surf.surfer.fall.is_some() { 1.0 } else { surf.surfer.speed_water as f32 }),
            run: vec4(track.x, track.y, *gone, 0.0),
            sun: PLACES[s.place].light.sun.normalize().extend(0.0),
            sea: vec4(PLACES[s.place].sea[0], PLACES[s.place].sea[1], PLACES[s.place].sea[2], (slot.0 == 0 && own) as u8 as f32),
            // only the ridden wave carries live water
            live: if slot.0 == 0 { vec4(surf.water.row0 as f32 * H, H, N as f32, SPAN as f32) } else { Vec4::ZERO },
        };
    }
}

/// Haziness and strength of the sunlight at a place.
fn air(place: usize) -> Vec4 {
    let l = &PLACES[place].light;
    vec4(l.haziness, l.strength, 0.0, 0.0)
}

fn update_sky(s: Res<Session>, far: Res<Horizons>, heaven: Res<Sky>, cam: Single<&Transform, (With<Camera3d>, Without<SkyDome>)>, mut dome: Single<(&mut Transform, &MeshMaterial3d<SkyMaterial>), With<SkyDome>>, mut mats: ResMut<Assets<SkyMaterial>>) {
    dome.0.translation = cam.translation;
    if let Some(mut m) = mats.get_mut(&dome.1.0) {
        m.params.x = s.surf.t as f32;
        if m.horizon != far.0[s.place] {
            m.horizon = far.0[s.place].clone();
            m.bodies = heaven.bodies_at(s.place).clone();
            m.air = air(s.place);
            [m.params.y, m.params.z] = PLACES[s.place].view;
        }
    }
}

fn update_spray(s: Res<Session>, q: Single<&MeshMaterial3d<SprayMaterial>, With<LipSpray>>, mut mats: ResMut<Assets<SprayMaterial>>) {
    let (surf, reef) = (&s.surf, &s.surf.reef);
    // the wave that is breaking nearest to the surfer
    // on their side of the peak
    let side = side_of(surf.surfer.pos.z);
    let landing = |w: &Wave| reef.pocket(w, side, surf.t - reef.lip_time(w));
    // (a left closes out some way past its end)
    let last = side * (reef.kind.end(side) - PEAK) + if side < 0.0 { 95.0 } else { 165.0 };
    let breaking = |w: &&Wave| w.breaks && (0.5..last).contains(&(side * (landing(w) - PEAK)));
    let near = |w: &Wave| (landing(w) - surf.surfer.pos.z).abs();
    let found = surf.waves.iter().filter(breaking).min_by(|a, b| near(a).total_cmp(&near(b)));
    let on = found.is_some();
    let f = found.unwrap_or(&surf.focus);
    let l = &reef.layers[f.layer];
    let z = landing(f);
    // the top of the wave from well ahead of the break to where it has long come down
    let (first, apart) = (z - 75.0 * side * f.grown, 110.0 * side * f.grown / (PLACES_ALONG - 1) as f64);
    let crest = std::array::from_fn(|i| {
        let z = first + i as f64 * apart;
        let x = reef.crest_x(f, z, surf.t);
        // seconds since it stood upright here
        let since = (surf.t - f.t - reef.delay(f, z)) / f.grown.sqrt();
        let torn = smoothstep(-2.4, 0.2, since) * (1.0 - smoothstep(1.2, 5.0, since)) * smoothstep(1.0, 2.6, f.h);
        vec4(x as f32, reef.height(f, x, z, surf.t) as f32, torn as f32, f.grown as f32)
    });
    if let Some(mut m) = mats.get_mut(&q.0) {
        m.params = SprayParams {
            a: vec4(f.layer as f32, f.s as f32, (f.t - surf.t) as f32, f.p as f32),
            b: vec4(f.c0 as f32, l.crest_x as f32, reef.vert as f32, l.land as f32),
            p: vec4(reef.tunit as f32, reef.dt as f32, D as f32, if on { f.at as f32 } else { 0.0 }),
            q: vec4(Z0 as f32, DZ as f32, reef.track_count as f32, (reef.segments * 100 + reef.segment_rows) as f32),
            r: vec4(z as f32, side as f32 * SPRAY_REACH * f.grown as f32, l.tracks_from as f32, surf.t as f32),
            c: vec4(first as f32, apart as f32, 5.0, BLOWN as f32),
            crest,
        };
    }
}

/// Copy the live water and its droplets to the GPU.
fn update_live(s: Res<Session>, mut live: ResMut<Live>, mut buffers: ResMut<Assets<ShaderBuffer>>, mut mats: ResMut<Assets<DropMaterial>>) {
    let live = &mut *live;
    let p = &s.surf.water;
    let reef = &s.surf.reef;
    if live.shaped != (reef.shaped, s.place)
        && let Some(mut b) = buffers.get_mut(&live.reef)
    {
        live.shaped = (reef.shaped, s.place);
        b.clear();
        b.extend(lines(reef, s.place));
    }
    if live.kind != reef.kind.lib {
        // another reef brings its own solved waves; the tables are all of one size
        live.kind = reef.kind.lib;
        let l = &live.library;
        if let Some(mut b) = buffers.get_mut(&l.0) {
            b.clear();
            b.extend(reef.a.iter().copied());
        }
        if let Some(mut b) = buffers.get_mut(&l.1) {
            b.clear();
            b.extend(reef.b.iter().copied());
        }
        if let Some(mut b) = buffers.get_mut(&l.2) {
            b.clear();
            b.extend(reef.steady.iter().copied());
        }
        if let Some(mut b) = buffers.get_mut(&l.3) {
            b.clear();
            b.extend(reef.tracks.iter().copied());
        }
    }
    if let Some(mut b) = buffers.get_mut(&live.layer) {
        b.clear();
        b.extend(p.layer.eta.iter().zip(&p.layer.foam).map(|(e, f)| [*e, *f]));
    }
    if let Some(mut b) = buffers.get_mut(&live.arc) {
        p.arc(&mut live.scratch);
        b.clear();
        b.extend_from_slice(&live.scratch);
    }
    let pad = LIVE_DROPS.saturating_sub(p.drops.len());
    let blank = std::iter::repeat_n([0.0f32; 4], pad);
    if let Some(mut b) = buffers.get_mut(&live.drops) {
        b.clear();
        b.extend(p.drops.iter().take(LIVE_DROPS).map(|d| [d.pos.x, d.pos.y, d.pos.z, d.size]).chain(blank.clone()));
    }
    if let Some(mut b) = buffers.get_mut(&live.motion) {
        b.clear();
        b.extend(p.drops.iter().take(LIVE_DROPS).map(|d| [d.vel.x, d.vel.y, d.vel.z, 0.85 * (1.0 - d.age / 2.5).max(0.0)]).chain(blank));
    }
    // a buffer that was replaced needs its bind group rebuilt
    mats.iter_mut().for_each(|_| {});
}
