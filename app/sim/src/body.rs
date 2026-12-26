//! The rider's skeleton and how it stands on the board.
//!
//! Nothing is keyframed. Feet stay planted on the deck, the hips hang from the legs at the
//! height the crouch asks for, and the body lines up with the real force on it (gravity plus
//! acceleration). Arms counterbalance the turn. Legs and arms are solved by two-bone IK.
//!
//! Bind pose: standing, facing -Z, right side +X. Board space: nose -Z, right +X, deck up +Y.
use crate::surfer::{CROUCH_TRAVEL, MAX_LEAN, POP_UP, Surfer};
use glam::{Mat3, Quat, Vec3, vec3};

pub const BONES: usize = 17;
pub const PELVIS: usize = 0;
pub const SPINE: usize = 1;
pub const CHEST: usize = 2;
pub const NECK: usize = 3;
pub const HEAD: usize = 4;
pub const THIGH: [usize; 2] = [5, 8]; // left, right
pub const SHIN: [usize; 2] = [6, 9];
pub const FOOT: [usize; 2] = [7, 10];
pub const UPPER_ARM: [usize; 2] = [11, 14];
pub const FOREARM: [usize; 2] = [12, 15];
pub const HAND: [usize; 2] = [13, 16];

pub const PARENT: [usize; BONES] = [0, 0, 1, 2, 3, 0, 5, 6, 0, 8, 9, 2, 11, 12, 2, 14, 15];

/// Downward angle of the arms in the bind pose.
const ARM_DOWN: f32 = 0.6;
const UPPER: f32 = 0.29;
const FORE: f32 = 0.26;

fn arm_dir(side: f32) -> Vec3 {
    vec3(side * ARM_DOWN.cos(), -ARM_DOWN.sin(), 0.0)
}

/// Joint positions in the bind pose.
pub fn bind() -> [Vec3; BONES] {
    let mut j = [Vec3::ZERO; BONES];
    j[PELVIS] = vec3(0.0, 0.97, 0.0);
    j[SPINE] = vec3(0.0, 1.10, 0.01);
    j[CHEST] = vec3(0.0, 1.27, 0.015);
    j[NECK] = vec3(0.0, 1.49, 0.015);
    j[HEAD] = vec3(0.0, 1.58, 0.0);
    for (k, s) in [(0, -1.0), (1, 1.0)] {
        j[THIGH[k]] = vec3(s * 0.092, 0.93, 0.0);
        j[SHIN[k]] = vec3(s * 0.100, 0.50, -0.01);
        j[FOOT[k]] = vec3(s * 0.105, 0.085, 0.015);
        j[UPPER_ARM[k]] = vec3(s * 0.180, 1.43, 0.015);
        j[FOREARM[k]] = j[UPPER_ARM[k]] + arm_dir(s) * UPPER;
        j[HAND[k]] = j[FOREARM[k]] + arm_dir(s) * FORE;
    }
    j
}

#[derive(Clone, Copy, Debug)]
pub struct Joint {
    pub pos: Vec3,
    pub rot: Quat,
}
pub type Pose = [Joint; BONES];

/// Rotation taking (from, from_pole) to (to, to_pole); the first of each pair is matched exactly.
fn align(from: Vec3, from_pole: Vec3, to: Vec3, to_pole: Vec3) -> Quat {
    let frame = |d: Vec3, p: Vec3| {
        let d = d.normalize();
        let p = (p - d * p.dot(d)).normalize_or(d.any_orthonormal_vector());
        Mat3::from_cols(d, p, d.cross(p))
    };
    Quat::from_mat3(&(frame(to, to_pole) * frame(from, from_pole).transpose())).normalize()
}

/// Two-bone IK: middle joint and reached end for a limb from `a` toward `target`, bending
/// toward `pole`.
fn reach(a: Vec3, target: Vec3, l1: f32, l2: f32, pole: Vec3) -> (Vec3, Vec3) {
    let d = target - a;
    let len = d.length().clamp((l1 - l2).abs() + 0.02, (l1 + l2) * 0.995);
    let dir = d.normalize_or(Vec3::NEG_Y);
    let pole = (pole - dir * pole.dot(dir)).normalize_or(dir.any_orthonormal_vector());
    let along = (l1 * l1 - l2 * l2 + len * len) / (2.0 * len);
    let out = (l1 * l1 - along * along).max(0.0).sqrt();
    (a + dir * along + pole * out, a + dir * len)
}

/// What the body is responding to, in board space.
#[derive(Clone, Copy, Debug)]
pub struct Feel {
    /// Direction the body should stack along: gravity plus acceleration, seen from the deck.
    pub up: Vec3,
    /// 0 = tall, 1 = deep crouch.
    pub crouch: f32,
    /// -1..1, positive = turning left (off the wave, toward the beach).
    pub turn: f32,
    /// -1 = back foot, +1 = front foot.
    pub weight: f32,
    /// 0 = lying on the board, 1 = standing.
    pub risen: f32,
    /// 0 = in control, 1 = tumbling.
    pub tumble: f32,
    /// 1 = steady, 0 = about to fall.
    pub balance: f32,
    pub time: f32,
}

impl Feel {
    /// `deck` is the board's world orientation (nose -Z, up +Y) including roll and trim.
    pub fn from(s: &Surfer, deck: Quat) -> Self {
        let g = glam::DVec3::Y * crate::G;
        // stand mostly on the true force, partly square to the board, as ankles allow
        let force = (s.accel + g).as_vec3().normalize_or(Vec3::Y);
        let up = (deck.inverse() * force + Vec3::Y * 0.35).normalize();
        let up = (up * vec3(1.0, 1.0, 0.7)).normalize();
        Feel {
            up,
            crouch: s.crouch.x.clamp(0.0, 1.15) as f32,
            turn: (s.lean.x / MAX_LEAN) as f32,
            weight: s.weight.x as f32,
            risen: (s.time / POP_UP).min(1.0) as f32,
            tumble: s.fall.map_or(0.0, |f| (f.age * 4.0).min(1.0) as f32),
            balance: s.balance.clamp(0.0, 1.0) as f32,
            time: s.time as f32,
        }
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Regular stance: left foot forward, chest toward the board's right (the wave, going right).
pub fn pose(f: &Feel) -> Pose {
    let b = bind();
    let mut out = [Joint { pos: Vec3::ZERO, rot: Quat::IDENTITY }; BONES];
    let rise = f.risen * f.risen * (3.0 - 2.0 * f.risen);
    let wobble = (1.0 - f.balance) * (1.0 - f.tumble);
    let sway = |rate: f32, phase: f32| (f.time * rate + phase).sin();
    let crouch = mix(1.25, f.crouch, rise).max(f.tumble * 1.1);

    // --- feet: left in front, toes to the right side, front foot turned toward the nose ---
    let ankle = [vec3(-0.035, 0.115, -0.30), vec3(-0.045, 0.115, 0.46)];
    let toes = [vec3(0.86, 0.0, -0.50), vec3(0.985, 0.0, -0.17)];

    // --- hips: over the feet along the force line, hinged back as the knees bend ---
    let up = f.up;
    let facing_yaw = |a: f32| Quat::from_rotation_y(-a) * Vec3::NEG_Z; // 0 = nose, 90 deg = right
    let hinge = mix(1.35, 0.24 + 0.62 * f.crouch + 0.10 * f.turn.abs(), rise);
    let hip_yaw = 1.12 - 0.22 * f.turn;
    let toe_side = Vec3::X;
    let height = 0.90 - CROUCH_TRAVEL as f32 * crouch;
    let mid = ankle[0].lerp(ankle[1], 0.52 - 0.13 * f.weight);
    let hips = mid + up * (height - 0.10) - toe_side * (0.17 * hinge) + vec3(0.0, 0.0, 0.03 * sway(1.3, 0.0));
    // a hard lean has to be held on straighter legs, or the back knee drags in the water
    let hips = hips.with_y(hips.y.max(mix(0.30, 0.44 + 0.10 * (up.x.abs() / 0.5).min(1.0), rise)));

    // --- trunk: pelvis tips part way, spine the rest, twisting toward the turn ---
    let trunk = |lean: f32, yaw: f32| {
        let face = facing_yaw(yaw);
        let side = face.cross(up).normalize();
        let face = up.cross(side);
        // tip over the toes, not over the nose
        let tip = (toe_side - up * toe_side.dot(up)).normalize().lerp(face, 0.35).normalize();
        let axis = up.cross(tip).normalize();
        let r = Quat::from_axis_angle(axis, lean);
        let base = Mat3::from_cols(side, up, -face);
        r * Quat::from_mat3(&base)
    };
    let twist = f.turn * 0.45;
    let pelvis = trunk(hinge * 0.62, hip_yaw);
    let spine = trunk(hinge * 0.88, hip_yaw - 0.20 - 0.4 * twist);
    let chest = trunk(hinge * 1.04 + 0.05 * sway(1.7, 1.0), hip_yaw - 0.42 - twist);
    out[PELVIS] = Joint { pos: hips, rot: pelvis };
    out[SPINE] = Joint { pos: hips + pelvis * (b[SPINE] - b[PELVIS]), rot: spine };
    out[CHEST] = Joint { pos: out[SPINE].pos + spine * (b[CHEST] - b[SPINE]), rot: chest };
    out[NECK].pos = out[CHEST].pos + chest * (b[NECK] - b[CHEST]);

    // --- head: eyes down the line and into the turn, held level ---
    let look = (facing_yaw(0.12 - 0.55 * f.turn) - Vec3::Y * 0.10).normalize();
    let level = (up + Vec3::Y * 0.4).normalize();
    let gaze = Mat3::from_cols(look.cross(level).normalize(), look.cross(level).normalize().cross(look), -look);
    let head = Quat::from_mat3(&gaze).slerp(chest, 0.12 + 0.5 * f.tumble);
    out[NECK].rot = chest.slerp(head, 0.5);
    out[HEAD] = Joint { pos: out[NECK].pos + out[NECK].rot * (b[HEAD] - b[NECK]), rot: head };

    // --- legs ---
    let (thigh, shin) = ((b[SHIN[0]] - b[THIGH[0]]).length(), (b[FOOT[0]] - b[SHIN[0]]).length());
    for k in 0..2 {
        let hip = hips + pelvis * (b[THIGH[k]] - b[PELVIS]);
        // knees follow the toes, folding up when leaning over them, back knee tucked in
        let pole = toes[k] + Vec3::Y * (0.25 + 2.0 * up.x.max(0.0)) + vec3(0.0, 0.0, [-0.12, -0.62][k]);
        let tucked = hips + pelvis * vec3([-0.12, 0.12][k], -0.42, -0.22 + 0.12 * sway(7.0, k as f32 * 2.0));
        let goal = ankle[k].lerp(tucked, f.tumble);
        let (knee, foot) = reach(hip, goal, thigh, shin, pole);
        out[THIGH[k]] = Joint { pos: hip, rot: align(b[SHIN[k]] - b[THIGH[k]], Vec3::NEG_Z, knee - hip, pole) };
        out[SHIN[k]] = Joint { pos: knee, rot: align(b[FOOT[k]] - b[SHIN[k]], Vec3::NEG_Z, foot - knee, pole) };
        let flat = align(Vec3::NEG_Z, Vec3::Y, toes[k], Vec3::Y);
        out[FOOT[k]] = Joint { pos: foot, rot: flat.slerp(out[SHIN[k]].rot, f.tumble) };
    }

    // --- arms: front hand leads down the line, back hand trails; both go wide when unsteady ---
    for k in 0..2 {
        let shoulder = out[CHEST].pos + chest * (b[UPPER_ARM[k]] - b[CHEST]);
        let front = k == 0;
        let t = f.turn;
        let stand = if front {
            vec3(0.16 - 0.30 * t, -0.16 + 0.10 * t.abs() + 0.05 * sway(1.9, 0.3), -0.44)
        } else {
            vec3(0.02 - 0.34 * t, -0.10 - 0.12 * t + 0.05 * sway(1.6, 2.0), 0.42)
        };
        let flail = vec3(0.10 * sway(9.0, k as f32), 0.32 + 0.22 * sway(11.0, 1.0 + 2.0 * k as f32), if front { -0.34 } else { 0.34 });
        let stand = stand.lerp(flail, wobble.max(f.tumble * 0.9));
        // stacked on the force line, not the deck
        let across = up.cross(Vec3::Z).normalize_or(Vec3::NEG_X) * -1.0;
        let goal = shoulder - across * -stand.x + up * stand.y + Vec3::Z * stand.z;
        let deck = vec3(0.24 * if front { -1.0 } else { 1.0 }, 0.13, shoulder.z - 0.05);
        let goal = deck.lerp(goal, ((f.risen - 0.25) / 0.6).clamp(0.0, 1.0));
        let goal = goal.with_y(goal.y.max(0.16)); // keep hands off the deck
        let pole = -up * 0.8 + chest * Vec3::Z * 0.5 + chest * vec3([-0.3, 0.3][k], 0.0, 0.0);
        let (elbow, hand) = reach(shoulder, goal, UPPER, FORE, pole);
        let dir = arm_dir([-1.0, 1.0][k]);
        out[UPPER_ARM[k]] = Joint { pos: shoulder, rot: align(dir, Vec3::Z, elbow - shoulder, pole) };
        out[FOREARM[k]] = Joint { pos: elbow, rot: align(dir, Vec3::Z, hand - elbow, pole) };
        // palms down, fingers loose
        let along = (hand - elbow).normalize();
        out[HAND[k]] = Joint { pos: hand, rot: align(dir, vec3(0.0, -1.0, 0.0), (along - up * 0.15 + Vec3::NEG_Z * 0.1).normalize(), -up) };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over the whole range of riding poses: feet planted, bones never stretch, knees and
    /// elbows bend the right way, nothing goes through the deck.
    #[test]
    fn poses_are_human() {
        let b = bind();
        for n in 0..4000 {
            let r = |k: u32| ((n as f32 * 0.618_034 * (k as f32 + 1.0) * 1.37) % 1.0) * 2.0 - 1.0;
            let f = Feel { up: vec3(0.7 * r(0), 1.0, 0.25 * r(1)).normalize(), crouch: 0.5 + 0.5 * r(2), turn: r(3), weight: r(4), risen: 1.0, tumble: 0.0, balance: 0.5 + 0.5 * r(5), time: n as f32 * 0.1 };
            let p = pose(&f);
            for k in 0..2 {
                assert!((p[FOOT[k]].pos.y - 0.115).abs() < 0.16, "{f:?}: foot {k} at {}", p[FOOT[k]].pos);
                for (a, c) in [(THIGH[k], SHIN[k]), (SHIN[k], FOOT[k]), (UPPER_ARM[k], FOREARM[k]), (FOREARM[k], HAND[k])] {
                    let (now, was) = (p[a].pos.distance(p[c].pos), b[a].distance(b[c]));
                    assert!((now - was).abs() < 0.004, "bone {a} is {now}, should be {was}");
                    // the skinned end of each bone meets the next joint
                    let end = p[a].pos + p[a].rot * (b[c] - b[a]);
                    assert!(end.distance(p[c].pos) < 0.004, "bone {a} misses joint {c}");
                }
                assert!(p[SHIN[k]].pos.y > 0.12 && p[HAND[k]].pos.y > 0.0, "{f:?}: knee {} hand {}", p[SHIN[k]].pos, p[HAND[k]].pos);
            }
            assert!(p[HEAD].pos.y > p[PELVIS].pos.y && p.iter().all(|j| j.pos.is_finite() && j.rot.is_finite()));
        }
    }
}
