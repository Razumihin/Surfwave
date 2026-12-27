//! The surfers and surfboard on screen: the people made in Blender (`people/`), board with fins, leash.
use crate::{Session, place::{PLACES, Style}};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    gltf::{GltfLoaderSettings, GltfMaterialName},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    world_serialization::WorldInstanceReady,
};
use surfwave_sim::{actions::PEOPLE, body::{self, figure}, surf::RIDER_UP};

#[derive(Component)]
struct Board;
/// The rider's root: rides with the board, or tumbles free of it after a fall.
#[derive(Component)]
struct Rider;
/// One of `PEOPLE`; only the one chosen in the menu is seen.
#[derive(Component)]
struct Person(usize);
/// A bone: whose, and its place in their rig.
#[derive(Component)]
struct Bone(usize, usize);
/// Worn, or skin seen, only in warm (0) or cold (1) water.
#[derive(Component)]
struct Worn(usize);
#[derive(Component)]
struct Leash(Handle<Mesh>);

pub struct RiderPlugin;
impl Plugin for RiderPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, (place.after(crate::view::move_camera), wear).after(crate::advance));
    }
}

const LENGTH: f32 = 1.85;
const WIDTH: f32 = 0.49;
const THICK: f32 = 0.060;
/// Where the leash meets the ankle strap, from the ankle in the bind pose (`cuff` in people/build.py).
const CUFF: Vec3 = vec3(0.0, 0.050, 0.062);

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

    // --- people: built by people/build.py ---
    let rider = commands.spawn((Rider, Transform::default(), Visibility::Inherited)).id();
    for (who, name) in PEOPLE.iter().enumerate() {
        let scene = assets
            .load_builder()
            .with_settings(|s: &mut GltfLoaderSettings| {
                // kept in memory so that `dress` can add smaller copies of the textures
                s.load_materials = RenderAssetUsages::all();
                s.load_animations = false; // played by the simulation, see actions.rs
                s.load_cameras = false;
                s.load_lights = false;
            })
            .load(GltfAssetLabel::Scene(0).from_asset(format!("{name}.glb")));
        commands.spawn((Person(who), ChildOf(rider), WorldAssetRoot(scene), Transform::default(), Visibility::Hidden)).observe(dress);
    }
}

/// Show whoever surfs, in what they wear here.
fn wear(s: Res<Session>, mut people: Query<(&Person, &mut Visibility), Without<Worn>>, mut worn: Query<(&Worn, &mut Visibility), Without<Person>>) {
    let show = |v: &mut Mut<Visibility>, on: bool| v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    for (p, mut v) in &mut people {
        show(&mut v, p.0 == s.who);
    }
    let cold = (PLACES[s.place].style == Style::Iceland) as usize;
    for (w, mut v) in &mut worn {
        show(&mut v, w.0 == cold);
    }
}

/// When a person has loaded: find their bones and clothes, never cull them, smooth their textures at a distance.
fn dress(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    people: Query<&Person>,
    children: Query<&Children>,
    names: Query<&Name>,
    skins: Query<(&MeshMaterial3d<StandardMaterial>, Option<&GltfMaterialName>)>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok(&Person(who)) = people.get(ready.entity) else { return };
    let bones = &figure(who).rig.names;
    let mut done = vec![];
    for e in children.iter_descendants(ready.entity) {
        let skin = skins.get(e).ok();
        if let (Ok(n), None) = (names.get(e), skin) {
            if let Some(i) = bones.iter().position(|b| b == n.as_str()) {
                commands.entity(e).insert(Bone(who, i));
            }
            if let Some(k) = ["_warm", "_cold"].iter().position(|w| n.ends_with(w)) {
                commands.entity(e).insert(Worn(k));
            }
        }
        let Some((m, kind)) = skin else { continue };
        commands.entity(e).insert(NoFrustumCulling);
        let Some(mut m) = mats.get_mut(&m.0) else { continue };
        match kind.map_or("", |k| &k.0) {
            // strands keep their depth and stay soft
            "Hair" => m.alpha_mode = AlphaMode::AlphaToCoverage,
            // the clear front of the eye is left out
            // a little light comes through where the sun is behind
            "Skin" => {
                m.diffuse_transmission = 0.18;
                m.perceptual_roughness = 1.0;
            }
            "Eyes" => m.alpha_mode = AlphaMode::Mask(0.5),
            _ => {}
        }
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
    cam: Single<&Transform, (With<Camera3d>, Without<Board>, Without<Rider>, Without<Bone>)>,
    time: Res<Time<Real>>,
    mut shown: Local<(f32, Option<usize>)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let b = &s.surf.surfer;
    let (at, rot) = s.surf.board;
    let mut deck = Transform::from_translation(at).with_rotation(rot);
    let (mut body, mut fall) = (&s.surf.body, &b.fall);
    let posing;
    let now = s.fitting.then_some(s.who);
    *shown = (if shown.1 == now { shown.0 + time.delta_secs() } else { 0.0 }, now);
    if s.fitting {
        // turning slowly before the camera, beside the menu, first seen from the front
        let t = shown.0;
        posing = body::posing(s.who, t);
        (body, fall) = (&posing, &None);
        let ahead = Transform::from_translation(cam.translation).looking_to(cam.forward().with_y(0.0), Vec3::Y);
        let middle = cam.translation + cam.forward() * 3.7;
        deck = Transform::from_translation(middle + ahead.right() * 2.4 - Vec3::Y * 0.95).with_rotation(ahead.rotation * Quat::from_rotation_y(-1.9 - 0.45 * t));
    }
    **board = deck;
    let pose = &body.pose;
    **rider = match fall {
        None => deck.mul_transform(Transform::from_xyz(0.0, RIDER_UP, 0.0)),
        // turning about the hips
        Some(f) => {
            let rot = f.rot.as_quat();
            Transform::from_translation(f.pos.as_vec3() - rot * pose[body::PELVIS].pos).with_rotation(rot)
        }
    };
    let joints = body.skeleton();
    let rig = &body.who.rig;
    for (&Bone(who, i), mut t) in &mut bones {
        if who != s.who {
            continue;
        }
        let j = joints[i];
        *t = if i == 0 {
            Transform::from_translation(j.pos).with_rotation(j.rot)
        } else {
            let up = joints[rig.parent[i]];
            let back = up.rot.inverse();
            Transform::from_translation(back * (j.pos - up.pos)).with_rotation(back * j.rot)
        };
    }
    // leash from the tail to the swivel at the back of the ankle strap, in board space
    let shin = pose[body::SHIN[1]];
    let bind = &body.who.bind;
    let swivel = shin.pos + shin.rot * (bind[body::FOOT[1]] + CUFF - bind[body::SHIN[1]]);
    let ankle = deck.compute_affine().inverse().transform_point3(rider.transform_point(swivel));
    let plug = vec3(0.0, 0.075, 0.86);
    let slack = (1.0 - plug.distance(ankle) / 1.9).max(0.0) * 0.38;
    if let Some(mut m) = meshes.get_mut(&leash.0) {
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, leash_points(plug, ankle, slack));
    }
}
