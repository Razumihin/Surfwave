//! The surfers and surfboard on screen: the people made in Blender (`people/`), board with fins, leash.
use crate::{Session, place::{PLACES, Style}, scenery::picture, sky::Sky, wet::{Deck, Stuff, Wet, WetMaterial}};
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

/// Metres of girth that each half of the board's picture covers (scenery/board.py).
const GIRTH: f32 = 0.60;

fn mesh(p: Vec<[f32; 3]>, n: Vec<[f32; 3]>, uv: Vec<[f32; 2]>, i: Vec<u32>) -> Mesh {
    let tangents = vec![[1.0, 0.0, 0.0, 1.0]; p.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangents)
        .with_inserted_indices(Indices::U32(i))
}

/// Point `a` of the way round the board at `t`: superellipse section with a flat bottom, domed deck, rails tucked low.
fn section(t: f32, a: f32) -> Vec3 {
    let half = outline(t).max(0.008);
    let foil = THICK * (1.0 - (2.0 * t - 0.95).abs().powf(3.2)).max(0.10).powf(0.55);
    let (s, co) = a.sin_cos();
    let x = co.signum() * co.abs().powf(0.62) * half;
    let y = if s > 0.0 { 0.35 + 0.65 * s.powf(0.75) } else { 0.35 - 0.35 * s.abs().powf(0.45) };
    vec3(x, rocker(t) + y * foil, (0.5 - t) * LENGTH)
}

/// Deck and bottom, each with its half of the picture, laid on by the distance round from the middle.
fn hull() -> Mesh {
    use std::f32::consts::PI;
    const NT: usize = 160;
    const NS: usize = 40; // from rail to rail
    let (mut p, mut n, mut uv, mut ix) = (vec![], vec![], vec![], vec![]);
    let w = NS as u32 + 1;
    for under in [false, true] {
        let first = p.len() as u32;
        for i in 0..=NT {
            // finer toward the ends
            let t = 0.5 - 0.5 * (i as f32 / NT as f32 * PI).cos();
            // from the right rail over the deck, or from the left one under the bottom
            let turn = |k: f32| PI * (k / NS as f32 + under as u8 as f32);
            let ring: Vec<Vec3> = (0..=NS).map(|k| section(t, turn(k as f32))).collect();
            let mut round = vec![0.0; NS + 1];
            for k in 1..=NS {
                round[k] = round[k - 1] + ring[k].distance(ring[k - 1]);
            }
            let middle = round[NS / 2];
            for k in 0..=NS {
                p.push(ring[k].to_array());
                uv.push([t, if under { 0.75 } else { 0.25 } + (middle - round[k]) / GIRTH * 0.5]);
                // across and along the surface, the same from both sides of the rail
                let d = 0.35;
                let across = section(t, turn(k as f32 + d)) - section(t, turn(k as f32 - d));
                let (t0, t1) = ((t - 0.003).max(0.0), (t + 0.003).min(1.0));
                let along = section(t1, turn(k as f32)) - section(t0, turn(k as f32));
                // the ends are rounded off
                let end = (1.0 - t / 0.010).max(0.0) - (1.0 - (1.0 - t) / 0.010).max(0.0);
                n.push((along.cross(across).normalize_or(Vec3::Y) + Vec3::Z * 1.2 * end).normalize().to_array());
            }
        }
        for i in 0..NT as u32 {
            for k in 0..NS as u32 {
                let a = first + i * w + k;
                ix.extend([a, a + w, a + 1, a + 1, a + w, a + w + 1]);
            }
        }
    }
    // close the tail and nose
    let half = (NT as u32 + 1) * w;
    for (row, z) in [(0, 1.0), (NT as u32, -1.0)] {
        for k in 0..NS as u32 {
            let (a, b) = (row * w + k, half + row * w + NS as u32 - k);
            let q = p.len() as u32;
            for v in [a, a + 1, b, b - 1] {
                p.push(p[v as usize]);
                uv.push(uv[v as usize]);
                n.push([0.0, 0.0, z]);
            }
            ix.extend(if z > 0.0 { [q, q + 1, q + 2, q + 1, q + 3, q + 2] } else { [q, q + 2, q + 1, q + 1, q + 2, q + 3] });
        }
    }
    mesh(p, n, uv, ix)
}

/// One upright foil, base at the origin, leading edge toward -Z.
fn fin(height: f32, base: f32) -> Mesh {
    const NH: usize = 10;
    const NC: usize = 12;
    let (mut p, mut out, mut uv, mut ix) = (vec![], vec![], vec![], vec![]);
    for i in 0..=NH {
        let h = i as f32 / NH as f32;
        let chord = base * (1.0 - h.powf(1.8) * 0.82);
        let rake = 0.075 * h.powf(1.5) * (height / 0.115);
        for k in 0..NC {
            let (s, co) = (k as f32 / NC as f32 * std::f32::consts::TAU).sin_cos();
            p.push([s * 0.0045 * (1.0 - 0.6 * h), -h * height, rake + (0.5 - 0.5 * co) * chord - base * 0.5]);
            // square to the ellipse; worked out from such thin triangles it would come to nothing
            out.push(vec3(s / (0.0045 * (1.0 - 0.6 * h)), 0.0, -co / (0.5 * chord)).normalize().to_array());
            uv.push([0.5 - 0.5 * co, h]);
        }
    }
    let n = NC as u32;
    for i in 0..NH as u32 {
        for k in 0..n {
            let (a, b) = (i * n + k, i * n + (k + 1) % n);
            ix.extend([a, b, a + n, b, b + n, a + n]);
        }
    }
    mesh(p, out, uv, ix)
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
    mut mats: ResMut<Assets<WetMaterial>>,
    mut images: ResMut<Assets<Image>>,
    sky: Res<Sky>,
    assets: Res<AssetServer>,
) {
    // --- board ---
    let [paint, relief] = std::thread::scope(|sc| [("board.png", false), ("board_shape.png", true)].map(|(n, plain)| sc.spawn(move || picture(n, 1, false, plain))).map(|p| p.join().unwrap()));
    let mut made = |base: StandardMaterial, stuff, shape| mats.add(WetMaterial { base, extension: Wet::new(&sky, stuff, None, shape) });
    let glass = made(StandardMaterial { base_color_texture: Some(images.add(paint)), cull_mode: None, ..default() }, Stuff::Board, Some(images.add(relief)));
    let foil = made(StandardMaterial { base_color: Color::linear_rgb(0.035, 0.21, 0.27), perceptual_roughness: 0.25, cull_mode: None, ..default() }, Stuff::Fin, None);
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
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; lp.len()])
            .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1.0f32, 0.0, 0.0, 1.0]; lp.len()])
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, lp)
            .with_inserted_indices(Indices::U32(leash_ix)),
    );
    let cord = made(StandardMaterial { base_color: Color::srgb(0.10, 0.16, 0.20), perceptual_roughness: 0.4, ..default() }, Stuff::Plain, None);
    let fin_at = |x: f32, z: f32, cant: f32| Transform::from_xyz(x, 0.012, z).with_rotation(Quat::from_rotation_z(cant) * Quat::from_rotation_y(cant * 0.35));
    commands.spawn((
        Board,
        Transform::default(),
        Visibility::Inherited,
        children![
            (Mesh3d(meshes.add(hull())), MeshMaterial3d(glass)),
            (Mesh3d(side_fin.clone()), MeshMaterial3d(foil.clone()), fin_at(-0.118, 0.63, -0.10)),
            (Mesh3d(side_fin), MeshMaterial3d(foil.clone()), fin_at(0.118, 0.63, 0.10)),
            (Mesh3d(centre_fin), MeshMaterial3d(foil), fin_at(0.0, 0.80, 0.0)),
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

/// When a person has loaded: find their bones and clothes, never cull them, smooth their textures at a distance,
/// and make them of what gets wet.
fn dress(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    people: Query<&Person>,
    children: Query<&Children>,
    names: Query<&Name>,
    skins: Query<(&MeshMaterial3d<StandardMaterial>, Option<&GltfMaterialName>)>,
    mats: Res<Assets<StandardMaterial>>,
    mut soaked: ResMut<Assets<WetMaterial>>,
    mut strands: ResMut<Assets<WetMaterial<false>>>,
    mut images: ResMut<Assets<Image>>,
    sky: Res<Sky>,
) {
    let Ok(&Person(who)) = people.get(ready.entity) else { return };
    let bones = &figure(who).rig.names;
    let mut done = vec![];
    let mut made: Vec<(AssetId<StandardMaterial>, Handle<WetMaterial>)> = vec![];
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
        let old = m.0.id();
        commands.entity(e).remove::<MeshMaterial3d<StandardMaterial>>();
        if let Some((_, new)) = made.iter().find(|(id, _)| *id == old) {
            commands.entity(e).insert(MeshMaterial3d(new.clone()));
            continue;
        }
        let Some(mut m) = mats.get(old).cloned() else { continue };
        let stuff = match kind.map_or("", |k| &k.0) {
            // strands keep their depth and stay soft
            "Hair" => {
                m.alpha_mode = AlphaMode::AlphaToCoverage;
                Stuff::Hair
            }
            "Skin" => Stuff::Skin,
            // the clear front of the eye is left out
            "Eyes" => {
                m.alpha_mode = AlphaMode::Mask(0.5);
                Stuff::Eyes
            }
            "Clothes_warm" => Stuff::Cloth,
            "Clothes_cold" => Stuff::Rubber,
            _ => Stuff::Plain,
        };
        for h in [&m.base_color_texture, &m.normal_map_texture, &m.metallic_roughness_texture, &m.occlusion_texture].into_iter().flatten() {
            if !done.contains(&h.id()) {
                done.push(h.id());
                if let Some(mut im) = images.get_mut(h) {
                    shrink(&mut im);
                }
            }
        }
        if stuff == Stuff::Hair {
            commands.entity(e).insert(MeshMaterial3d(strands.add(WetMaterial { base: m, extension: Wet::new(&sky, stuff, Some(who), None) })));
            continue;
        }
        let new = soaked.add(WetMaterial { base: m, extension: Wet::new(&sky, stuff, Some(who), None) });
        made.push((old, new.clone()));
        commands.entity(e).insert(MeshMaterial3d(new));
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
    mut covered: ResMut<Deck>,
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
    // what stands or lies on the board keeps the light off it
    let on = |bone: usize, by: Vec3, reach: f32| rider.transform_point(pose[bone].pos + pose[bone].rot * by).extend(reach);
    let [l, r] = body::FOOT;
    *covered = Deck {
        ahead: deck.rotation * Vec3::NEG_Z,
        press: [on(l, vec3(0.0, -0.05, 0.03), 0.085), on(l, vec3(0.0, -0.06, -0.10), 0.085), on(r, vec3(0.0, -0.05, 0.03), 0.085), on(r, vec3(0.0, -0.06, -0.10), 0.085), on(body::PELVIS, Vec3::ZERO, 0.24), on(body::CHEST, Vec3::ZERO, 0.26)],
    };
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
