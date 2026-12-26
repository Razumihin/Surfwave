//! How the surfer moves: actions animated in Blender, driven by the physics.
//!
//! Three layers. The actions (`actions.rs`, made in `character/`) give style: paddling, sitting,
//! diving, springing up, stances and turns, each played by what is happening rather than by a clock.
//! `target` picks and blends them, then corrects for the forces of this moment: the body lines up
//! with gravity plus acceleration and the feet stay planted on the deck by IK. `Body` adds weight,
//! so limbs lag, swing and absorb.
//!
//! Bind pose: standing, facing -Z, right side +X. Board space: nose -Z, right +X, deck up +Y.
use crate::{
    actions::{Frame, RIG},
    smoothstep,
    surfer::{MAX_LEAN, POP_UP, Stage, Surfer},
};
use glam::{Mat3, Quat, Vec3, vec3};
use std::sync::LazyLock;

/// The bones that carry weight and follow as springs. The rest (fingers, toes, eyes, helpers)
/// just go along with their parents.
pub const BONES: usize = 19;
pub const PELVIS: usize = 0;
pub const SPINE: usize = 1;
pub const CHEST: usize = 2;
pub const NECK: usize = 3;
pub const HEAD: usize = 4;
pub const THIGH: [usize; 2] = [5, 8]; // left, right
pub const SHIN: [usize; 2] = [6, 9];
pub const FOOT: [usize; 2] = [7, 10];
pub const CLAVICLE: [usize; 2] = [11, 15];
pub const UPPER_ARM: [usize; 2] = [12, 16];
pub const FOREARM: [usize; 2] = [13, 17];
pub const HAND: [usize; 2] = [14, 18];

pub const PARENT: [usize; BONES] = [0, 0, 1, 2, 3, 0, 5, 6, 0, 8, 9, 2, 11, 12, 13, 2, 15, 16, 17];
const NAMES: [&str; BONES] = [
    "pelvis", "spine", "chest", "neck", "head", "thigh.L", "shin.L", "foot.L", "thigh.R", "shin.R", "foot.R", "clavicle.L", "upper_arm.L", "forearm.L", "hand.L", "clavicle.R",
    "upper_arm.R", "forearm.R", "hand.R",
];

/// How the bones above sit in the exported skeleton.
struct Map {
    /// Place of each bone in the rig, and the other way round.
    slot: [usize; BONES],
    main: Vec<Option<usize>>,
    bind: [Vec3; BONES],
    /// Bones halfway round a joint, with the bone they are halfway to.
    half: Vec<(usize, usize)>,
    /// Forearm bones that take on the turn of the hand.
    twist: Vec<(usize, usize)>,
}

static MAP: LazyLock<Map> = LazyLock::new(|| {
    let r = &*RIG;
    let slot = NAMES.map(|n| r.bone(n));
    let mut main = vec![None; r.names.len()];
    for (i, s) in slot.iter().enumerate() {
        main[*s] = Some(i);
        assert!(i == 0 || r.parent[*s] == slot[PARENT[i]], "{} hangs from the wrong bone", NAMES[i]);
    }
    let pairs = |list: &[(&str, &str)]| list.iter().flat_map(|(a, b)| [".L", ".R"].map(|s| (r.bone(&format!("{a}{s}")), r.bone(&format!("{b}{s}"))))).collect();
    Map {
        slot,
        main,
        bind: slot.map(|s| r.pos[s]),
        half: pairs(&[("shoulder_half", "upper_arm"), ("elbow_half", "forearm"), ("hip_half", "thigh"), ("knee_half", "shin")]),
        twist: pairs(&[("forearm_twist", "hand")]),
    }
});

/// Joint positions in the bind pose.
pub fn bind() -> [Vec3; BONES] {
    MAP.bind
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
    /// Where the rider is about to turn, same sign as `turn`.
    pub intent: f32,
    /// -1 = back foot, +1 = front foot.
    pub weight: f32,
    /// How fast the crouch is being released, 0..1: the push of a pump.
    pub spring: f32,
    /// 0 = open face, 1 = under the lip.
    pub tube: f32,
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
            intent: s.intent.x as f32,
            weight: s.weight.x as f32,
            spring: (-s.crouch.v / 3.5).clamp(0.0, 1.0) as f32,
            tube: (smoothstep(1.2, -0.8, s.ahead) * smoothstep(1.3, 2.0, s.wave.h)) as f32,
            balance: s.balance.clamp(0.0, 1.0) as f32,
            time: s.time as f32,
        }
    }
}

/// Turn part of the body about its own long axis; positive = to the left.
fn swivel(f: &mut Frame, bone: usize, angle: f32) {
    f.turn[MAP.slot[bone]] *= Quat::from_rotation_y(angle);
}

/// Lying, paddling, sitting and diving, blended.
fn lying(s: &Surfer) -> Frame {
    let r = &*RIG;
    let time = s.time as f32;
    let up_to = |x: f64| x.clamp(0.0, 1.0) as f32;
    let (sit, dive, effort) = (up_to(s.sit.x), up_to(s.dive.x), up_to(s.effort.x));
    let glide = r.clip("glide");
    let mut f = glide.round(time / glide.seconds());
    if effort > 0.0 {
        f = f.mix(&r.clip("paddle").round(s.stroke as f32), smoothstep(0.0, 0.7, effort as f64) as f32);
    }
    let turn = s.intent.x as f32 * (1.0 - dive);
    swivel(&mut f, HEAD, 0.35 * turn * (1.0 - sit));
    if sit > 0.0 {
        f = f.mix(&r.clip("sit_down").at(sit), (sit * 6.0).min(1.0));
        let wait = r.clip("sit");
        f = f.mix(&wait.round(time / wait.seconds()), smoothstep(0.7, 1.0, sit as f64) as f32);
        swivel(&mut f, SPINE, 0.15 * turn * sit);
        swivel(&mut f, CHEST, 0.20 * turn * sit);
        swivel(&mut f, HEAD, 0.30 * turn * sit);
    }
    if dive > 0.0 {
        f = f.mix(&r.clip("duck_dive").at(dive), (dive * 6.0).min(1.0));
    }
    f
}

/// On the feet: the stance at this crouch, with turning, pumping and tucking laid over it.
/// Regular stance: left foot forward, chest toward the board's right (the wave, going right).
fn riding(f: &Feel) -> Frame {
    let r = &*RIG;
    let mut out = r.clip("crouch").at(f.crouch);
    let over = |out: &mut Frame, name: &str, place: f32, amount: f32| {
        let c = r.clip(name);
        out.add(&c.at(0.0), &c.at(place), amount);
    };
    let idle = r.clip("ride");
    out.add(&idle.at(0.0), &idle.round(f.time / idle.seconds()), 1.0);
    let hard = (f.turn.abs() * 1.3).min(1.0);
    over(&mut out, if f.turn > 0.0 { "carve_left" } else { "carve_right" }, hard, 1.0);
    over(&mut out, "pump", 1.0, f.spring);
    over(&mut out, "tube", 1.0, f.tube * (1.0 - 0.7 * hard));
    // eyes and shoulders lead into the next turn
    let lead = (f.intent - f.turn).clamp(-1.0, 1.0);
    swivel(&mut out, CHEST, 0.28 * lead);
    swivel(&mut out, HEAD, 0.40 * lead);
    // weight over the front or the back foot
    out.hips.z -= 0.10 * f.weight;
    // arms fly up when the balance goes
    let wobble = 0.75 * (1.0 - f.balance);
    if wobble > 0.0 {
        let wild = r.clip("wipeout").round(f.time * 1.1);
        for i in CLAVICLE.into_iter().chain(UPPER_ARM).chain(FOREARM).chain(HAND) {
            let q = &mut out.turn[MAP.slot[i]];
            *q = q.slerp(wild.turn[MAP.slot[i]], wobble);
        }
    }
    out
}

/// Bones in space from their turns.
fn unfold(f: &Frame) -> Pose {
    let mut rot = [Quat::IDENTITY; BONES];
    for i in 0..BONES {
        let own = f.turn[MAP.slot[i]];
        rot[i] = if i == 0 { own } else { (rot[PARENT[i]] * own).normalize() };
    }
    assemble(f.hips, &rot)
}

/// Where the feet belong when standing.
static STANCE: LazyLock<[Joint; 2]> = LazyLock::new(|| {
    let p = unfold(&RIG.clip("crouch").at(0.0));
    FOOT.map(|i| p[i])
});

/// Stack the riding body along the force on it and plant its feet.
fn balance(f: &Feel, style: &Frame) -> Pose {
    let mut p = unfold(style);
    let mid = STANCE[0].pos.lerp(STANCE[1].pos, 0.5);
    let tilt = Quat::from_rotation_arc(Vec3::Y, f.up);
    let hips = mid + tilt * (p[PELVIS].pos - mid);
    // a hard lean has to be held on straighter legs, or the back knee drags in the water
    let hips = hips.with_y(hips.y.max(0.42 + 0.10 * (f.up.x.abs() / 0.5).min(1.0)));
    let level = Quat::IDENTITY.slerp(tilt, 0.35);
    let rot = std::array::from_fn(|i| match i {
        NECK => tilt.slerp(level, 0.5) * p[i].rot,
        HEAD => level * p[i].rot,
        _ => tilt * p[i].rot,
    });
    let knees = [0, 1].map(|k| tilt * bend(&p, k));
    p = assemble(hips, &rot);
    for k in 0..2 {
        plant(&mut p, k, STANCE[k], knees[k] + Vec3::Y * 1.2 * f.up.x.max(0.0));
    }
    p
}

/// Which way a knee points.
fn bend(p: &Pose, k: usize) -> Vec3 {
    let (hip, knee, foot) = (p[THIGH[k]].pos, p[SHIN[k]].pos, p[FOOT[k]].pos);
    let line = (foot - hip).normalize();
    let out = knee - hip - line * (knee - hip).dot(line);
    // a nearly straight leg does not say: ask the thigh
    out.normalize_or_zero() * (out.length() * 20.0).min(1.0) + p[THIGH[k]].rot * Vec3::NEG_Z * 0.05
}

/// Put a foot in its place, the knee bending toward `pole`.
fn plant(p: &mut Pose, k: usize, at: Joint, pole: Vec3) {
    let b = bind();
    let (up, down) = (b[SHIN[k]] - b[THIGH[k]], b[FOOT[k]] - b[SHIN[k]]);
    let hip = p[THIGH[k]].pos;
    let (knee, foot) = reach(hip, at.pos, up.length(), down.length(), pole);
    p[THIGH[k]].rot = align(up, Vec3::NEG_Z, knee - hip, pole);
    p[SHIN[k]] = Joint { pos: knee, rot: align(down, Vec3::NEG_Z, foot - knee, pole) };
    p[FOOT[k]] = Joint { pos: foot, rot: at.rot };
}

/// Positions from the hips and every bone's rotation.
fn assemble(hips: Vec3, rot: &[Quat; BONES]) -> Pose {
    let b = bind();
    let mut p = [Joint { pos: hips, rot: rot[PELVIS] }; BONES];
    for i in 1..BONES {
        let q = PARENT[i];
        p[i] = Joint { pos: p[q].pos + p[q].rot * (b[i] - b[q]), rot: rot[i] };
    }
    p
}

fn blend(a: &Pose, b: &Pose, t: f32) -> Pose {
    let rot = std::array::from_fn(|i| a[i].rot.slerp(b[i].rot, t));
    assemble(a[PELVIS].pos.lerp(b[PELVIS].pos, t), &rot)
}

/// The posture wanted now: bones, how firmly the feet are planted, and the action it came from
/// (which also turns fingers and toes).
fn wanted(s: &Surfer, deck: Quat) -> (Pose, f32, Frame) {
    if let Some(fall) = &s.fall {
        let c = RIG.clip("wipeout");
        let f = c.round(fall.age as f32 / c.seconds());
        return (unfold(&f), 0.0, f);
    }
    if s.stage == Stage::Prone {
        let f = lying(s);
        return (unfold(&f), 0.0, f);
    }
    let feel = Feel::from(s, deck);
    let ride = riding(&feel);
    let stand = balance(&feel, &ride);
    // springing up: push off the deck, feet swing under, then rise
    let u = s.time / POP_UP;
    if u >= 1.0 {
        return (stand, 1.0, ride);
    }
    let up = lying(s).mix(&RIG.clip("pop_up").at(u as f32), smoothstep(0.0, 0.08, u) as f32);
    let over = smoothstep(0.66, 1.0, u) as f32;
    (blend(&unfold(&up), &stand, over), smoothstep(0.66, 0.80, u) as f32, up.mix(&ride, over))
}

/// The posture wanted right now, in board space, and how firmly the feet are planted.
pub fn target(s: &Surfer, deck: Quat) -> (Pose, f32) {
    let (pose, plant, _) = wanted(s, deck);
    (pose, plant)
}

/// How quickly each part follows (1/s) and how well it is damped (1 = no overshoot).
fn follow(i: usize, lying: bool, springing: bool) -> (f32, f32) {
    match i {
        // getting up is quick and deliberate
        _ if springing => (26.0, 1.0),
        PELVIS => (13.0, 0.85),
        SPINE => (12.0, 0.8),
        CHEST => (10.5, 0.75),
        NECK => (13.0, 0.9),
        HEAD => (15.0, 1.0),
        11..=18 if lying => (32.0, 1.0),
        11 | 15 => (11.0, 0.8),
        12 | 16 => (8.5, 0.6),
        13 | 17 => (10.0, 0.6),
        14 | 18 => (12.0, 0.65),
        _ => (22.0, 1.0),
    }
}

/// The body with its weight: joints chase the target posture as damped springs.
pub struct Body {
    rot: [Quat; BONES],
    spin: [Vec3; BONES],
    hips: Vec3,
    drift: Vec3,
    steady: Vec3,
    pub pose: Pose,
    /// Turns of the small bones, by place in the rig.
    small: Vec<Quat>,
}

impl Body {
    pub fn new(p: Pose) -> Self {
        Body { rot: p.map(|j| j.rot), spin: [Vec3::ZERO; BONES], hips: p[PELVIS].pos, drift: Vec3::ZERO, steady: Vec3::ZERO, pose: p, small: vec![Quat::IDENTITY; RIG.names.len()] }
    }

    pub fn step(&mut self, s: &Surfer, deck: Quat, dt: f32) {
        let (want, plant_now, style) = wanted(s, deck);
        // fingers, toes and eyes ease along
        for (q, to) in self.small.iter_mut().zip(&style.turn) {
            *q = q.slerp(*to, (14.0 * dt).min(1.0));
        }
        let lying = s.stage == Stage::Prone || s.time < POP_UP * 0.8;
        let springing = s.stage == Stage::Up && s.time < POP_UP * 0.8;
        // sudden pushes on the board, felt in board space
        let push = deck.inverse() * s.accel.as_vec3();
        self.steady += (push - self.steady) * (3.0 * dt).min(1.0);
        let jerk = (push - self.steady).clamp_length_max(15.0);
        let b = bind();
        let n = (dt / 0.005).ceil().max(1.0);
        let h = dt / n;
        // legs soak up load: heavy landings sink the hips, light spots let them float
        let sink = if plant_now > 0.0 { Vec3::NEG_Y * (0.055 * (s.load as f32 - 0.85)).clamp(-0.05, 0.14) } else { Vec3::ZERO };
        for _ in 0..n as usize {
            let k = if springing { 26.0 } else if lying { 16.0 } else { 14.0 };
            let pull = (want[PELVIS].pos + sink - self.hips) * k * k - self.drift * 2.0 * 0.8 * k - jerk * if plant_now > 0.0 { 0.35 } else { 0.0 };
            self.drift += pull * h;
            self.hips += self.drift * h;
            for i in 0..BONES {
                let (k, damp) = follow(i, lying, springing);
                let d = want[i].rot * self.rot[i].inverse();
                let d = if d.w < 0.0 { -d } else { d };
                let err = d.to_scaled_axis();
                let mut a = err * k * k - self.spin[i] * 2.0 * damp * k;
                if !lying && matches!(i, 12 | 13 | 16 | 17) {
                    // loose arms are left behind when the body is thrown about
                    let along = self.rot[i] * (b[i + 1] - b[i]).normalize();
                    a += along.cross(-jerk) * 3.0;
                }
                self.spin[i] = (self.spin[i] + a * h).clamp_length_max(25.0);
                self.rot[i] = (Quat::from_scaled_axis(self.spin[i] * h) * self.rot[i]).normalize();
            }
        }
        let mut p = assemble(self.hips, &self.rot);
        if plant_now > 0.0 {
            // whatever the hips do, the feet stay on the deck
            let long = b[THIGH[0]].distance(b[SHIN[0]]) + b[SHIN[0]].distance(b[FOOT[0]]);
            // legs only reach so far: if the body has drifted beyond that, it comes down to them
            for _ in 0..4 {
                for k in 0..2 {
                    let d = want[FOOT[k]].pos - p[THIGH[k]].pos;
                    let over = (d.length() - 0.975 * long) * plant_now;
                    if over > 0.0 {
                        self.hips += d.normalize() * over;
                        p = assemble(self.hips, &self.rot);
                    }
                }
            }
            for k in 0..2 {
                let foot = Joint { pos: p[FOOT[k]].pos.lerp(want[FOOT[k]].pos, plant_now), rot: p[FOOT[k]].rot.slerp(want[FOOT[k]].rot, plant_now) };
                // the knee swings over from where it was as the foot finds the deck
                let pole = bend(&p, k).lerp(bend(&want, k), plant_now);
                plant(&mut p, k, foot, pole);
                for i in [THIGH[k], SHIN[k], FOOT[k]] {
                    self.rot[i] = p[i].rot;
                    self.spin[i] = Vec3::ZERO;
                }
            }
        }
        self.pose = p;
    }

    /// Every bone of the exported skeleton (named by `RIG.names`), in the rider's space, as the
    /// skin wants it: fingers and all.
    pub fn skeleton(&self) -> Vec<Joint> {
        let (r, m) = (&*RIG, &*MAP);
        let mut turn = self.small.clone();
        for i in 1..BONES {
            turn[m.slot[i]] = self.pose[PARENT[i]].rot.inverse() * self.pose[i].rot;
        }
        for &(h, to) in &m.half {
            turn[h] = Quat::IDENTITY.slerp(turn[to], 0.5);
        }
        for &(t, hand) in &m.twist {
            // only the part of the hand's turn that runs along the forearm
            let along = (r.pos[hand] - r.pos[t]).normalize();
            let q = turn[hand];
            let d = along * Vec3::new(q.x, q.y, q.z).dot(along);
            let q = Quat::from_xyzw(d.x, d.y, d.z, q.w);
            turn[t] = if q.length_squared() > 1e-6 { q.normalize() } else { Quat::IDENTITY };
        }
        // turns first, away from the bind pose, then the bones' own axes
        let mut out: Vec<Joint> = Vec::with_capacity(turn.len());
        for (i, own) in turn.iter().enumerate() {
            let up = r.parent[i];
            out.push(match m.main[i] {
                Some(k) => self.pose[k],
                None => Joint { pos: out[up].pos + out[up].rot * (r.pos[i] - r.pos[up]), rot: (out[up].rot * *own).normalize() },
            });
        }
        for (j, rest) in out.iter_mut().zip(&r.rot) {
            j.rot *= *rest;
        }
        out
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// Bones keep their length and every joint meets the next.
    fn whole(p: &Pose, what: &str) {
        let b = bind();
        for i in 1..BONES {
            let q = PARENT[i];
            let end = p[q].pos + p[q].rot * (b[i] - b[q]);
            assert!(end.distance(p[i].pos) < 0.006, "{what}: {} misses {} by {:.3}", NAMES[q], NAMES[i], end.distance(p[i].pos));
        }
        assert!(p.iter().all(|j| j.pos.is_finite() && j.rot.is_finite()), "{what}");
    }

    /// Over the whole range of riding poses: feet planted, bones never stretch, knees bend the
    /// right way, nothing goes through the deck.
    #[test]
    fn poses_are_human() {
        for n in 0..4000 {
            let r = |k: u32| ((n as f32 * 0.618_034 * (k as f32 + 1.0) * 1.37) % 1.0) * 2.0 - 1.0;
            let half = |k: u32| 0.5 + 0.5 * r(k);
            let f = Feel { up: vec3(0.7 * r(0), 1.0, 0.25 * r(1)).normalize(), crouch: half(2), turn: r(3), intent: r(6), weight: r(4), spring: half(7), tube: half(8), balance: half(5), time: n as f32 * 0.1 };
            let p = balance(&f, &riding(&f));
            whole(&p, "riding");
            for k in 0..2 {
                assert!(p[FOOT[k]].pos.distance(STANCE[k].pos) < 0.16, "{f:?}: foot {k} at {}", p[FOOT[k]].pos);
                assert!(p[SHIN[k]].pos.y > 0.12 && p[HAND[k]].pos.y > 0.0, "{f:?}: knee {} hand {}", p[SHIN[k]].pos, p[HAND[k]].pos);
            }
            assert!(p[HEAD].pos.y > p[PELVIS].pos.y);
        }
    }

    /// Hands pull through the water and come back over it; palms rest on the deck when pushing up.
    #[test]
    fn hands_meet_the_water() {
        let deck = 0.030;
        for k in 0..2 {
            let y: Vec<f32> = (0..32).map(|i| unfold(&RIG.clip("paddle").round(i as f32 / 32.0))[HAND[k]].pos.y).collect();
            let (low, high) = (y.iter().fold(9f32, |a, b| a.min(*b)), y.iter().fold(-9f32, |a, b| a.max(*b)));
            assert!(low < deck - 0.22 && high > deck + 0.12, "hand {k} runs from {low:.2} to {high:.2}");
            let p = unfold(&RIG.clip("pop_up").at(0.29));
            assert!((0.0..0.07).contains(&(p[HAND[k]].pos.y - deck)), "hand {k} pushes at {}", p[HAND[k]].pos);
        }
    }
}
