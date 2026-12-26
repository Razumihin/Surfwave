//! The surfer and surfboard on screen: skinned body, board with fins, leash and eyes.
use crate::Session;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    mesh::{
        Indices, PrimitiveTopology, VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    prelude::*,
};
use surfwave_sim::{body, body_mesh, surfer::Surfer};

#[derive(Component)]
struct Board;
/// The rider's root: rides with the board, or tumbles free of it after a fall.
#[derive(Component)]
struct Rider;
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
    mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>,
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
        Visibility::Hidden,
        children![
            (Mesh3d(meshes.add(hull())), MeshMaterial3d(gloss.clone())),
            (Mesh3d(side_fin.clone()), MeshMaterial3d(gloss.clone()), fin_at(-0.118, 0.63, -0.10)),
            (Mesh3d(side_fin), MeshMaterial3d(gloss.clone()), fin_at(0.118, 0.63, 0.10)),
            (Mesh3d(centre_fin), MeshMaterial3d(gloss), fin_at(0.0, 0.80, 0.0)),
            (Leash(leash.clone()), Mesh3d(leash), MeshMaterial3d(cord), NoFrustumCulling),
        ],
    ));

    // --- body ---
    let s = body_mesh::build(0.0085);
    let skin = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, s.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, s.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, s.colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(s.joints))
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, s.weights)
        .with_inserted_indices(Indices::U32(s.indices));
    let bind = body::bind();
    let inverse: Vec<Mat4> = bind.iter().map(|p| Mat4::from_translation(-*p)).collect();
    let wet = mats.add(StandardMaterial { perceptual_roughness: 0.62, reflectance: 0.35, ..default() });
    let eye = mats.add(StandardMaterial { base_color: Color::srgb(0.03, 0.02, 0.02), perceptual_roughness: 0.1, ..default() });
    let white = mats.add(StandardMaterial { base_color: Color::srgb(0.85, 0.83, 0.80), perceptual_roughness: 0.2, ..default() });
    let (ball, iris) = (meshes.add(Sphere::new(0.0115)), meshes.add(Sphere::new(0.0068)));
    let bones: Vec<Entity> = (0..body::BONES).map(|i| commands.spawn((Bone(i), Transform::from_translation(bind[i]), Visibility::Inherited)).id()).collect();
    for x in [-0.0295f32, 0.0295] {
        let at = vec3(x, 1.674, -0.0775) - bind[body::HEAD];
        let whites = commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(white.clone()), Transform::from_translation(at))).id();
        let pupil = commands.spawn((Mesh3d(iris.clone()), MeshMaterial3d(eye.clone()), Transform::from_translation(at + vec3(0.0, 0.0, -0.0062)))).id();
        commands.entity(bones[body::HEAD]).add_children(&[whites, pupil]);
    }
    let body = commands.spawn((Mesh3d(meshes.add(skin)), MeshMaterial3d(wet), SkinnedMesh { inverse_bindposes: binds.add(SkinnedMeshInverseBindposes::from(inverse)), joints: bones.clone() }, NoFrustumCulling)).id();
    commands.spawn((Rider, Transform::default(), Visibility::Hidden)).add_children(&bones).add_child(body);
}

/// The board's world transform, resting on the water with its roll and trim.
pub fn board_transform(s: &Session, b: &Surfer) -> Transform {
    let (at, fwd, up) = b.deck(&s.surf.reef, s.surf.t);
    let flat = Transform::default().looking_to(fwd.as_vec3(), up.as_vec3()).rotation;
    // trim is mostly already in the way the hull sits; show a part of it
    let rot = flat * Quat::from_rotation_z(b.roll as f32) * Quat::from_rotation_x(b.trim as f32 * 0.8);
    // roll about the buried rail, so the board edges in rather than sinking through
    let lift = up.as_vec3() * (0.05 * (b.roll as f32).sin().abs() - 0.022);
    Transform::from_translation(at.as_vec3() + lift).with_rotation(rot)
}

fn place(
    s: Res<Session>,
    mut board: Single<(&mut Transform, &mut Visibility), (With<Board>, Without<Rider>, Without<Bone>)>,
    mut rider: Single<(&mut Transform, &mut Visibility), (With<Rider>, Without<Board>, Without<Bone>)>,
    mut bones: Query<(&Bone, &mut Transform), (Without<Board>, Without<Rider>)>,
    leash: Single<&Leash>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(b) = &s.surf.surfer else {
        (*board.1, *rider.1) = (Visibility::Hidden, Visibility::Hidden);
        return;
    };
    (*board.1, *rider.1) = (Visibility::Visible, Visibility::Visible);
    let deck = board_transform(&s, b);
    *board.0 = deck;
    let pose = body::pose(&body::Feel::from(b, deck.rotation));
    *rider.0 = match &b.fall {
        None => deck.mul_transform(Transform::from_xyz(0.0, DECK - 0.03, 0.0)),
        Some(f) => {
            // spin about the hips
            let spin = Quat::from_axis_angle(vec3(0.6, 0.2, 0.75).normalize(), f.angle as f32) * deck.rotation;
            Transform::from_translation(f.pos.as_vec3() - spin * pose[body::PELVIS].pos).with_rotation(spin)
        }
    };
    for (bone, mut t) in &mut bones {
        let j = pose[bone.0];
        *t = Transform::from_translation(j.pos).with_rotation(j.rot);
    }
    // leash from the tail to the back ankle, in board space
    let ankle = deck.compute_affine().inverse().transform_point3(rider.0.transform_point(pose[body::FOOT[1]].pos));
    let plug = vec3(0.0, 0.075, 0.86);
    let slack = (1.0 - plug.distance(ankle) / 1.9).max(0.0) * 0.38;
    if let Some(mut m) = meshes.get_mut(&leash.0) {
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, leash_points(plug, ankle, slack));
    }
}
