//! The surfer and surfboard on screen: the character made in Blender, board with fins, leash.
use crate::Session;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    gltf::GltfLoaderSettings,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    world_serialization::WorldInstanceReady,
};
use surfwave_sim::{actions::RIG, body};

#[derive(Component)]
struct Board;
/// The rider's root: rides with the board, or tumbles free of it after a fall.
#[derive(Component)]
struct Rider;
/// A bone of the character, by its place in the rig.
#[derive(Component)]
struct Bone(usize);
#[derive(Component)]
struct Leash(Handle<Mesh>);

pub struct RiderPlugin;
impl Plugin for RiderPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, place.after(crate::advance));
    }
}

const LENGTH: f32 = 1.85;
const WIDTH: f32 = 0.49;
const THICK: f32 = 0.060;
const DECK: f32 = 0.055; // deck height above the riding surface
/// Where the leash meets the ankle strap in the bind pose (`leash_cuff` in build_surfer.py).
const CUFF: Vec3 = vec3(0.105, 0.137, 0.070);

/// Half width along the board, t = 0 at the tail, 1 at the nose.
fn outline(t: f32) -> f32 {
    let nose = (1.0 - ((t - 0.47) / 0.53).max(0.0).powf(2.35)).max(0.0).powf(0.80);
    let tail = 0.40 + 0.60 * (1.0 - (1.0 - (t / 0.47).min(1.0)).powf(2.0));
    let squash = (t / 0.012).min(1.0).sqrt();
    0.5 * WIDTH * nose * tail * squash
}
/// Bottom curve: lifted nose, a little tail kick.
fn rocker(t: f32) -> f32 {
    0.125 * ((t - 0.42) / 0.58).max(0.0).powf(2.6) + 0.045 * ((0.42 - t) / 0.42).max(0.0).powf(2.2)
}

fn mesh(p: Vec<[f32; 3]>, c: Vec<[f32; 4]>, i: Vec<u32>) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, c)
        .with_inserted_indices(Indices::U32(i))
        .with_computed_smooth_normals()
}

fn hull() -> Mesh {
    const NT: usize = 90;
    const NS: usize = 40;
    let (mut p, mut c, mut ix) = (vec![], vec![], vec![]);
    for i in 0..=NT {
        // finer toward the ends
        let t = 0.5 - 0.5 * (i as f32 / NT as f32 * std::f32::consts::PI).cos();
        let half = outline(t).max(0.008);
        let foil = THICK * (1.0 - (2.0 * t - 0.95).abs().powf(3.2)).max(0.10).powf(0.55);
        for k in 0..NS {
            let a = k as f32 / NS as f32 * std::f32::consts::TAU;
            // superellipse section: flat bottom, domed deck, rails tucked low
            let (s, co) = a.sin_cos();
            let x = co.signum() * co.abs().powf(0.62) * half;
            let y = if s > 0.0 { 0.35 + 0.65 * s.powf(0.75) } else { 0.35 - 0.35 * s.abs().powf(0.45) };
            let z = (0.5 - t) * LENGTH;
            p.push([x, rocker(t) + y * foil, z]);
            let on_deck = s > 0.12;
            let u = x / half;
            let col = if on_deck && t < 0.215 && t > 0.03 && u.abs() < 0.82 {
                // traction pad
                let groove = ((z * 140.0).sin() > 0.86) || x.abs() < 0.003;
                if groove { [0.05, 0.05, 0.055] } else { [0.018, 0.019, 0.022] }
            } else if x.abs() < 0.004 && on_deck {
                [0.30, 0.19, 0.09] // stringer
            } else if t > 0.70 && ((t - 0.74).abs() < 0.012 || (t - 0.775).abs() < 0.005) {
                [0.75, 0.10, 0.03]
            } else if t > 0.79 {
                [0.03, 0.22, 0.30]
            } else {
                [0.80, 0.78, 0.71]
            };
            c.push([col[0], col[1], col[2], 1.0]);
        }
    }
    let n = NS as u32;
    for i in 0..NT as u32 {
        for k in 0..n {
            let (a, b) = (i * n + k, i * n + (k + 1) % n);
            ix.extend([a, a + n, b, b, a + n, b + n]);
        }
    }
    // close the tail and nose
    for (row, flip) in [(0, false), (NT as u32, true)] {
        let ring: Vec<Vec3> = (0..NS).map(|k| p[row as usize * NS + k].into()).collect();
        let hub = p.len() as u32;
        p.push((ring.iter().sum::<Vec3>() / NS as f32).into());
        c.push(c[row as usize * NS]);
        for k in 0..n {
            let (a, b) = (row * n + k, row * n + (k + 1) % n);
            ix.extend(if flip { [hub, b, a] } else { [hub, a, b] });
        }
    }
    mesh(p, c, ix)
}

/// One upright foil, base at the origin, leading edge toward -Z.
fn fin(height: f32, base: f32) -> Mesh {
    const NH: usize = 10;
    const NC: usize = 12;
    let (mut p, mut ix) = (vec![], vec![]);
    for i in 0..=NH {
        let h = i as f32 / NH as f32;
        let chord = base * (1.0 - h.powf(1.8) * 0.82);
        let rake = 0.075 * h.powf(1.5) * (height / 0.115);
        for k in 0..NC {
            let (s, co) = (k as f32 / NC as f32 * std::f32::consts::TAU).sin_cos();
            p.push([s * 0.0045 * (1.0 - 0.6 * h), -h * height, rake + (0.5 - 0.5 * co) * chord - base * 0.5]);
        }
    }
    let n = NC as u32;
    for i in 0..NH as u32 {
        for k in 0..n {
            let (a, b) = (i * n + k, i * n + (k + 1) % n);
            ix.extend([a, b, a + n, b, b + n, a + n]);
        }
    }
    let c = vec![[0.02, 0.025, 0.03, 1.0]; p.len()];
    mesh(p, c, ix)
}

const LEASH_RINGS: usize = 24;
const LEASH_SIDES: usize = 6;
fn leash_points(a: Vec3, b: Vec3, sag: f32) -> Vec<[f32; 3]> {
    let mut v = vec![];
    for i in 0..=LEASH_RINGS {
        let t = i as f32 / LEASH_RINGS as f32;
        let arc = 4.0 * t * (1.0 - t);
        let q = a.lerp(b, t) + vec3(sag * 0.5 * (t * 9.0).sin() * arc, sag * 0.35 * arc, sag * arc);
        for k in 0..LEASH_SIDES {
            let (s, c) = (k as f32 / LEASH_SIDES as f32 * std::f32::consts::TAU).sin_cos();
            v.push((q + vec3(s, c, 0.0) * 0.0035).into());
        }
    }
    v
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
) {
    // --- board ---
    let gloss = mats.add(StandardMaterial { perceptual_roughness: 0.22, reflectance: 0.5, clearcoat: 0.6, cull_mode: None, ..default() });
    let (side_fin, centre_fin) = (meshes.add(fin(0.112, 0.110)), meshes.add(fin(0.115, 0.108)));
    let mut leash_ix = vec![];
    let n = LEASH_SIDES as u32;
    for i in 0..LEASH_RINGS as u32 {
        for k in 0..n {
            let (a, b) = (i * n + k, i * n + (k + 1) % n);
            leash_ix.extend([a, a + n, b, b, a + n, b + n]);
        }
    }
    let lp = leash_points(Vec3::ZERO, Vec3::Z, 0.1);
    let leash = meshes.add(
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; lp.len()])
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, lp)
            .with_inserted_indices(Indices::U32(leash_ix)),
    );
    let cord = mats.add(StandardMaterial { base_color: Color::srgb(0.10, 0.16, 0.20), perceptual_roughness: 0.4, ..default() });
    let fin_at = |x: f32, z: f32, cant: f32| Transform::from_xyz(x, 0.012, z).with_rotation(Quat::from_rotation_z(cant) * Quat::from_rotation_y(cant * 0.35));
    commands.spawn((
        Board,
        Transform::default(),
        Visibility::Inherited,
        children![
            (Mesh3d(meshes.add(hull())), MeshMaterial3d(gloss.clone())),
            (Mesh3d(side_fin.clone()), MeshMaterial3d(gloss.clone()), fin_at(-0.118, 0.63, -0.10)),
            (Mesh3d(side_fin), MeshMaterial3d(gloss.clone()), fin_at(0.118, 0.63, 0.10)),
            (Mesh3d(centre_fin), MeshMaterial3d(gloss), fin_at(0.0, 0.80, 0.0)),
            (Leash(leash.clone()), Mesh3d(leash), MeshMaterial3d(cord), NoFrustumCulling),
        ],
    ));

    // --- body: built by character/build_surfer.py ---
    let surfer = assets
        .load_builder()
        .with_settings(|s: &mut GltfLoaderSettings| {
            // kept in memory so that `dress` can add smaller copies of the textures
            s.load_materials = RenderAssetUsages::all();
            s.load_animations = false; // played by the simulation, see actions.rs
            s.load_cameras = false;
            s.load_lights = false;
        })
        .load(GltfAssetLabel::Scene(0).from_asset("surfer.glb"));
    commands.spawn((Rider, WorldAssetRoot(surfer), Transform::default(), Visibility::Inherited)).observe(dress);
}

/// When the character has loaded: find its bones, never cull it, smooth its textures at a distance.
fn dress(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    names: Query<&Name>,
    skins: Query<&MeshMaterial3d<StandardMaterial>>,
    mats: Res<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut done = vec![];
    for e in children.iter_descendants(ready.entity) {
        if let Some(i) = names.get(e).ok().and_then(|n| RIG.names.iter().position(|b| b == n.as_str())) {
            commands.entity(e).insert(Bone(i));
        }
        let Ok(m) = skins.get(e) else { continue };
        commands.entity(e).insert(NoFrustumCulling);
        let Some(m) = mats.get(&m.0) else { continue };
        for h in [&m.base_color_texture, &m.normal_map_texture, &m.metallic_roughness_texture, &m.occlusion_texture].into_iter().flatten() {
            if !done.contains(&h.id()) {
                done.push(h.id());
                if let Some(mut im) = images.get_mut(h) {
                    shrink(&mut im);
                }
            }
        }
    }
}

/// Add ever smaller copies of a picture, so it does not sparkle when the surfer is far away.
fn shrink(im: &mut Image) {
    let (mut w, mut h) = (im.width() as usize, im.height() as usize);
    let Some(data) = im.data.as_mut().filter(|d| d.len() == w * h * 4) else { return };
    let (mut from, mut levels) = (0, 1);
    while w > 1 && h > 1 {
        let (nw, nh) = (w / 2, h / 2);
        let start = data.len();
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |x: usize, y: usize| data[from + (y * w + x) * 4 + c] as u32;
                    let sum = at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1);
                    data.push(((sum + 2) / 4) as u8);
                }
            }
        }
        (from, w, h, levels) = (start, nw, nh, levels + 1);
    }
    im.texture_descriptor.mip_level_count = levels;
    let mut s = bevy::image::ImageSamplerDescriptor::linear();
    s.anisotropy_clamp = 8;
    s.address_mode_u = bevy::image::ImageAddressMode::Repeat;
    s.address_mode_v = bevy::image::ImageAddressMode::Repeat;
    im.sampler = bevy::image::ImageSampler::Descriptor(s);
}

fn place(
    s: Res<Session>,
    mut board: Single<&mut Transform, (With<Board>, Without<Rider>, Without<Bone>)>,
    mut rider: Single<&mut Transform, (With<Rider>, Without<Board>, Without<Bone>)>,
    mut bones: Query<(&Bone, &mut Transform), (Without<Board>, Without<Rider>)>,
    leash: Single<&Leash>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let b = &s.surf.surfer;
    let (at, rot) = s.surf.board;
    let deck = Transform::from_translation(at).with_rotation(rot);
    **board = deck;
    let pose = &s.surf.body.pose;
    **rider = match &b.fall {
        None => deck.mul_transform(Transform::from_xyz(0.0, DECK - 0.03, 0.0)),
        Some(f) => {
            // spin about the hips
            let spin = Quat::from_axis_angle(vec3(0.6, 0.2, 0.75).normalize(), f.angle as f32) * deck.rotation;
            Transform::from_translation(f.pos.as_vec3() - spin * pose[body::PELVIS].pos).with_rotation(spin)
        }
    };
    let joints = s.surf.body.skeleton();
    for (bone, mut t) in &mut bones {
        let j = joints[bone.0];
        *t = if bone.0 == 0 {
            Transform::from_translation(j.pos).with_rotation(j.rot)
        } else {
            let up = joints[RIG.parent[bone.0]];
            let back = up.rot.inverse();
            Transform::from_translation(back * (j.pos - up.pos)).with_rotation(back * j.rot)
        };
    }
    // leash from the tail to the swivel at the back of the ankle strap, in board space
    let shin = pose[body::SHIN[1]];
    let swivel = shin.pos + shin.rot * (CUFF - body::bind()[body::SHIN[1]]);
    let ankle = deck.compute_affine().inverse().transform_point3(rider.transform_point(swivel));
    let plug = vec3(0.0, 0.075, 0.86);
    let slack = (1.0 - plug.distance(ankle) / 1.9).max(0.0) * 0.38;
    if let Some(mut m) = meshes.get_mut(&leash.0) {
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, leash_points(plug, ankle, slack));
    }
}
