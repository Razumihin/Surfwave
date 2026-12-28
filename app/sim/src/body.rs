//! How the surfer moves: actions animated in Blender, driven by the physics.
//!
//! Three layers. The actions (`actions.rs`, made in `people/`) give style: paddling, sitting,
//! diving, springing up, stances and turns, each played by what is happening rather than by a clock.
//! `target` picks and blends them, then corrects for the forces of this moment: the body lines up
//! with gravity plus acceleration and the feet stay planted on the deck by IK. `Body` adds weight,
//! so limbs lag, swing and absorb.
//!
//! Bind pose: standing, facing -Z, right side +X. Board space: nose -Z, right +X, deck up +Y.
use crate::{
    actions::{Frame, PEOPLE, Rig},
    smoothstep,
    surfer::{BESIDE, Fall, MAX_LEAN, POP_UP, Stage, Surfer, Way},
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

/// One person: skeleton, actions, and how the bones above sit in them.
pub struct Figure {
    pub rig: Rig,
    /// Place of each bone in the rig, and the other way round.
    slot: [usize; BONES],
    main: Vec<Option<usize>>,
    /// Joint positions in the bind pose.
    pub bind: [Vec3; BONES],
    /// Bones halfway round a joint, with the bone they are halfway to.
    half: Vec<(usize, usize)>,
    /// Forearm bones that take on the turn of the hand.
    twist: Vec<(usize, usize)>,
    /// Bones halfway through the bend of the wrist, hanging from the twisted forearm.
    wrist: Vec<(usize, usize)>,
    /// Bones from the collar bone to the finger tips, either arm.
    arms: Vec<bool>,
    fingers: Vec<bool>,
    /// In the bind pose: along the forearm, along the fingers, and square to those toward the thumb.
    palm: [(Vec3, Vec3, Vec3); 2],
    /// Where the feet belong when standing.
    stance: [Joint; 2],
}

static CAST: [LazyLock<Figure>; PEOPLE.len()] = [LazyLock::new(|| Figure::of(0)), LazyLock::new(|| Figure::of(1))];

/// One of `PEOPLE`.
pub fn figure(who: usize) -> &'static Figure {
    &CAST[who]
}

impl Figure {
    fn of(who: usize) -> Figure {
        let r = Rig::of(who);
        let slot = NAMES.map(|n| r.bone(n));
        let mut main = vec![None; r.names.len()];
        for (i, s) in slot.iter().enumerate() {
            main[*s] = Some(i);
            assert!(i == 0 || r.parent[*s] == slot[PARENT[i]], "{} hangs from the wrong bone", NAMES[i]);
        }
        let pairs = |list: &[(&str, &str)]| list.iter().flat_map(|(a, b)| [".L", ".R"].map(|s| (r.bone(&format!("{a}{s}")), r.bone(&format!("{b}{s}"))))).collect();
        let mut arms = vec![false; r.names.len()];
        for i in 0..arms.len() {
            arms[i] = CLAVICLE.iter().any(|c| slot[*c] == i) || arms[r.parent[i]];
        }
        let mut fingers = vec![false; arms.len()];
        for i in 0..fingers.len() {
            fingers[i] = i > 0 && (HAND.iter().any(|h| slot[*h] == r.parent[i]) || fingers[r.parent[i]]);
        }
        let palm = [".L", ".R"].map(|s| {
            let way = |a: &str, b: &str| (r.pos[r.bone(&format!("{b}{s}"))] - r.pos[r.bone(&format!("{a}{s}"))]).normalize();
            let (fingers, thumb) = (way("hand", "middle1"), way("little1", "index1"));
            (way("forearm", "hand"), fingers, (thumb - fingers * thumb.dot(fingers)).normalize())
        });
        let mut m = Figure {
            arms,
            fingers,
            palm,
            slot,
            main,
            bind: slot.map(|s| r.pos[s]),
            half: pairs(&[("shoulder_half", "upper_arm"), ("elbow_half", "forearm"), ("hip_half", "thigh"), ("knee_half", "shin")]),
            twist: pairs(&[("forearm_twist", "hand")]),
            wrist: pairs(&[("wrist_half", "forearm_twist")]),
            stance: [Joint { pos: Vec3::ZERO, rot: Quat::IDENTITY }; 2],
            rig: r,
        };
        let p = unfold(&m, &m.rig.clip("crouch").at(0.0));
        m.stance = FOOT.map(|i| p[i]);
        m
    }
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
    /// -1..1, positive = turning left: off the wave, toward the beach, on a right; up its face on a left.
    pub turn: f32,
    /// Where the rider is about to turn, same sign as `turn`.
    pub intent: f32,
    /// -1 = back foot, +1 = front foot.
    pub weight: f32,
    /// How fast the crouch is being released, 0..1: the push of a pump.
    pub spring: f32,
    /// 0 = on the water, 1 = well up in the air.
    pub air: f32,
    /// 0 = open face, 1 = under the lip.
    pub tube: f32,
    /// Which side the wave is on, 1 = the board's right, before the chest; -1 = its left, behind the back.
    pub side: f32,
    /// 1 = steady, 0 = about to fall.
    pub balance: f32,
    /// 0 = slow, 1 = as fast as it gets.
    pub rush: f32,
    pub time: f32,
}

impl Feel {
    /// `deck` is the board's world orientation (nose -Z, up +Y) including roll and trim.
    pub fn from(s: &Surfer, deck: Quat) -> Self {
        let g = glam::DVec3::Y * crate::G;
        // stand mostly on the true force, partly square to the board, as ankles allow
        let force = (s.accel + g).as_vec3().normalize_or(Vec3::Y);
        // (nothing weighs in the air: there they stay over the board)
        let up = (deck.inverse() * force + Vec3::Y * if s.air.is_some() { 1.6 } else { 0.35 }).normalize();
        let up = (up * vec3(1.0, 1.0, 0.7)).normalize();
        Feel {
            up,
            crouch: s.crouch.x.clamp(0.0, 1.15) as f32,
            turn: (s.lean.x / MAX_LEAN) as f32,
            intent: s.intent.x as f32,
            weight: s.weight.x as f32,
            spring: (-s.crouch.v / 3.5).clamp(0.0, 1.0) as f32,
            air: s.air.map_or(0.0, |a| smoothstep(0.0, 0.25, a.age) * smoothstep(-0.1, 0.35, a.above)) as f32,
            tube: if s.air.is_some() { 0.0 } else { 1.0 } * (smoothstep(1.2, -0.8, s.ahead) * smoothstep(1.3, 2.0, s.wave.h)) as f32,
            side: s.side as f32,
            balance: s.balance.clamp(0.0, 1.0) as f32,
            rush: smoothstep(7.5, 11.0, s.speed_water) as f32,
            time: s.time as f32,
        }
    }
}

/// Turn part of the body about its own long axis; positive = to the left.
fn swivel(m: &Figure, f: &mut Frame, bone: usize, angle: f32) {
    f.turn[m.slot[bone]] *= Quat::from_rotation_y(angle);
}

/// Lying, paddling, sitting and diving, blended.
fn lying(m: &Figure, s: &Surfer) -> Frame {
    let r = &m.rig;
    let time = s.time as f32;
    let up_to = |x: f64| x.clamp(0.0, 1.0) as f32;
    let (sit, dive, effort) = (up_to(s.sit.x), up_to(s.dive.x), up_to(s.effort.x));
    let glide = r.clip("glide");
    let mut f = glide.round(time / glide.seconds());
    if effort > 0.0 {
        f = f.mix(&r.clip("paddle").round(s.stroke as f32), smoothstep(0.0, 0.7, effort as f64) as f32);
    }
    let turn = s.intent.x as f32 * (1.0 - dive);
    swivel(m, &mut f, HEAD, 0.35 * turn * (1.0 - sit));
    if sit > 0.0 {
        f = f.mix(&r.clip("sit_down").at(sit), (sit * 6.0).min(1.0));
        let wait = r.clip("sit");
        f = f.mix(&wait.round(time / wait.seconds()), smoothstep(0.7, 1.0, sit as f64) as f32);
        swivel(m, &mut f, SPINE, 0.15 * turn * sit);
        swivel(m, &mut f, CHEST, 0.20 * turn * sit);
        swivel(m, &mut f, HEAD, 0.30 * turn * sit);
    }
    if dive > 0.0 {
        f = f.mix(&r.clip("duck_dive").at(dive), (dive * 6.0).min(1.0));
    }
    f
}

/// How far the fingers are let go while riding, 1 = as they lie on the thighs when sitting.
const LOOSE: f32 = 0.75;

/// On the feet: the stance at this crouch, with turning, pumping and tucking laid over it.
/// Regular stance: left foot forward, chest toward the board's right: facing the wave going right, with the
/// back to it going left.
fn riding(m: &Figure, f: &Feel) -> Frame {
    let r = &m.rig;
    let mut out = r.clip("crouch").at(f.crouch);
    let over = |out: &mut Frame, name: &str, place: f32, amount: f32| {
        let c = r.clip(name);
        out.add(&c.at(0.0), &c.at(place), amount);
    };
    let idle = r.clip("ride");
    let hard = (f.turn.abs() * 1.3).min(1.0);
    // the arms work for balance while the line is held, less in a turn or tucked in
    let free = (1.0 - 0.6 * hard) * (1.0 - 0.5 * f.tube);
    out.add(&idle.at(0.0), &idle.round(f.time / idle.seconds()), free);
    over(&mut out, "trim", 1.0, 0.75 * f.rush * (1.0 - hard) * (1.0 - f.tube) * (1.0 - f.spring));
    over(&mut out, if f.turn > 0.0 { "carve_left" } else { "carve_right" }, hard, 1.0);
    // in the air the arms go up and out for balance, a little as when they push off
    over(&mut out, "pump", 1.0, f.spring.max(0.35 * f.air));
    // the back hand touches the wall, where the wave is before the chest; else the arms just go along with the body
    let c = r.clip("tube");
    let arms = if f.side > 0.0 { 1.0 } else { 0.0 };
    out.add_parts(&c.at(0.0), &c.at(1.0), f.tube * (1.0 - 0.7 * hard), |i| if m.arms[i] { arms } else { 1.0 });
    // the fingers are straight and spread in these actions, as if held up to be seen: let them hang loose
    let rest = r.clip("sit").at(0.0);
    for i in (0..out.turn.len()).filter(|i| m.fingers[*i]) {
        out.turn[i] = out.turn[i].slerp(rest.turn[i], LOOSE);
    }
    // eyes and shoulders lead into the next turn
    let lead = (f.intent - f.turn).clamp(-1.0, 1.0);
    swivel(m, &mut out, CHEST, 0.28 * lead);
    swivel(m, &mut out, HEAD, 0.40 * lead);
    // every so often a look over the shoulder at what the lip is doing, on whichever side it is
    let round = (f.time as f64 + 4.0) % 9.5;
    let look = (smoothstep(7.0, 7.35, round) * (1.0 - smoothstep(8.0, 8.4, round))) as f32 * (1.0 - hard) * (1.0 - f.tube) * f.side;
    swivel(m, &mut out, CHEST, -0.22 * look);
    swivel(m, &mut out, NECK, -0.35 * look);
    swivel(m, &mut out, HEAD, -0.60 * look);
    // weight over the front or the back foot
    out.hips.z -= 0.10 * f.weight;
    // arms fly up when the balance goes
    let wobble = 0.75 * (1.0 - f.balance);
    if wobble > 0.0 {
        let wild = r.clip("wipeout").round(f.time * 1.1);
        for i in CLAVICLE.into_iter().chain(UPPER_ARM).chain(FOREARM).chain(HAND) {
            let q = &mut out.turn[m.slot[i]];
            *q = q.slerp(wild.turn[m.slot[i]], wobble);
        }
    }
    out
}

/// How far a wrist bends sideways, toward the thumb and toward the little finger, rad.
const ASIDE: [f32; 2] = [0.40, 0.62];

/// How far the hand is bent sideways from the forearm when turned like this, positive toward the thumb.
fn aside(m: &Figure, k: usize, own: Quat) -> f32 {
    let (arm, fingers, thumb) = m.palm[k];
    // first round the forearm, then the bend
    let d = arm * vec3(own.x, own.y, own.z).dot(arm);
    let round = Quat::from_xyzw(d.x, d.y, d.z, own.w);
    let round = if round.length_squared() > 1e-6 { round.normalize() } else { Quat::IDENTITY };
    (own * fingers).dot(round * thumb).clamp(-1.0, 1.0).asin()
}

/// The hand turned no further sideways than a wrist goes. It turns in its own plane: a palm that lies flat stays flat.
fn eased(m: &Figure, k: usize, own: Quat) -> Quat {
    let (_, fingers, thumb) = m.palm[k];
    let mut own = own;
    for _ in 0..3 {
        let a = aside(m, k, own);
        own = Quat::from_axis_angle((own * fingers.cross(thumb)).normalize(), a.clamp(-ASIDE[1], ASIDE[0]) - a) * own;
    }
    own.normalize()
}

/// Bones in space from their turns.
fn unfold(m: &Figure, f: &Frame) -> Pose {
    let mut rot = [Quat::IDENTITY; BONES];
    for i in 0..BONES {
        let own = f.turn[m.slot[i]];
        let own = HAND.iter().position(|h| *h == i).map_or(own, |k| eased(m, k, own));
        rot[i] = if i == 0 { own } else { (rot[PARENT[i]] * own).normalize() };
    }
    assemble(m, f.hips, &rot)
}

/// Stack the riding body along the force on it and plant its feet.
fn balance(m: &Figure, f: &Feel, style: &Frame) -> Pose {
    let mut p = unfold(m, style);
    let mid = m.stance[0].pos.lerp(m.stance[1].pos, 0.5);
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
    p = assemble(m, hips, &rot);
    for k in 0..2 {
        plant(m, &mut p, k, m.stance[k], knees[k] + Vec3::Y * 1.2 * f.up.x.max(0.0));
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
fn plant(m: &Figure, p: &mut Pose, k: usize, at: Joint, pole: Vec3) {
    let b = &m.bind;
    let (up, down) = (b[SHIN[k]] - b[THIGH[k]], b[FOOT[k]] - b[SHIN[k]]);
    let hip = p[THIGH[k]].pos;
    let (knee, foot) = reach(hip, at.pos, up.length(), down.length(), pole);
    p[THIGH[k]].rot = align(up, Vec3::NEG_Z, knee - hip, pole);
    p[SHIN[k]] = Joint { pos: knee, rot: align(down, Vec3::NEG_Z, foot - knee, pole) };
    p[FOOT[k]] = Joint { pos: foot, rot: at.rot };
}

/// Positions from the hips and every bone's rotation.
fn assemble(m: &Figure, hips: Vec3, rot: &[Quat; BONES]) -> Pose {
    let b = &m.bind;
    let mut p = [Joint { pos: hips, rot: rot[PELVIS] }; BONES];
    for i in 1..BONES {
        let q = PARENT[i];
        p[i] = Joint { pos: p[q].pos + p[q].rot * (b[i] - b[q]), rot: rot[i] };
    }
    p
}

fn blend(m: &Figure, a: &Pose, b: &Pose, t: f32) -> Pose {
    let rot = std::array::from_fn(|i| a[i].rot.slerp(b[i].rot, t));
    assemble(m, a[PELVIS].pos.lerp(b[PELVIS].pos, t), &rot)
}

/// Off the board: reaching out in the air, thrown about under water, then treading it.
fn falling(m: &Figure, fall: &Fall) -> Frame {
    let round = |name: &str, speed: f32| {
        let c = m.rig.clip(name);
        c.round(fall.age as f32 * speed / c.seconds())
    };
    let mut f = m.rig.clip("fall_off").at((fall.age / 0.7) as f32);
    if fall.wet > 0.0 {
        // limbs go limp as the wave lets go
        f = f.mix(&round("wipeout", 1.0 - 0.4 * (fall.wet / fall.held).min(1.0) as f32), smoothstep(0.0, 0.45, fall.wet) as f32);
        f = f.mix(&round("tread", 1.0), fall.up() as f32);
    }
    f
}

/// The tail end of the board and the height of its deck, in the rider's space.
const TAIL: f32 = 0.925;
const DECK: f32 = 0.03;

/// Up out of the water over the tail, `u` from 0 to 1: hands on the deck, a kick, the chest slides on, and
/// they pull themselves forward until they lie as in `glide`. The straight body tips over the tail's edge
/// and never cuts it: what is ahead of the edge is above the deck, what is below it is still behind.
fn over_the_tail(m: &Figure, u: f32, time: f32) -> (Pose, Frame) {
    let ease = |a: f64, b: f64| smoothstep(a, b, u as f64) as f32;
    let round = |name: &str| {
        let c = m.rig.clip(name);
        c.round(time / c.seconds())
    };
    let glide = round("glide");
    let flat = unfold(m, &glide);
    // how far back the hips are, how upright the body, and how high it has to be to clear the edge
    let last = flat[PELVIS].pos;
    let from = BESIDE as f32;
    let z = from + (1.18 - from) * ease(0.0, 0.36) + (last.z - 1.18) * ease(0.34, 0.95);
    let tip = 1.30 * (1.0 - ease(0.05, 0.62)).powf(1.2);
    let clear = DECK + 0.17 - (z - TAIL) * tip.tan();
    let afloat = -0.44 + 0.46 * ease(0.10, 0.42);
    let y = afloat.max(clear) + (last.y - afloat.max(clear)) * ease(0.72, 1.0);
    let up = Quat::from_rotation_x(tip);
    let mut rot: [Quat; BONES] = std::array::from_fn(|i| up * flat[i].rot);
    // eyes ahead, not on the deck or the sky
    rot[HEAD] = Quat::from_rotation_x(tip * 0.35) * flat[HEAD].rot;
    // the legs kick, one and then the other, and trail
    let kick = 0.22 * ease(0.08, 0.2) * (1.0 - ease(0.55, 0.75)) * (time * 13.0).sin();
    for (k, way) in [(0, 1.0), (1, -1.0)] {
        for i in [THIGH[k], SHIN[k], FOOT[k]] {
            rot[i] = Quat::from_rotation_x(way * kick) * rot[i];
        }
    }
    let mut p = assemble(m, vec3(last.x * ease(0.3, 0.9), y, z), &rot);
    // hands: first by the tail, then one after the other forward to the rails
    for k in 0..2 {
        let side = if k == 0 { -1.0 } else { 1.0 };
        let on = vec3(0.15 * side, DECK + 0.03, 0.66);
        let far = flat[HAND[k]].pos;
        let step = ease(0.52 + 0.07 * k as f64, 0.76 + 0.07 * k as f64);
        let at = on.lerp(far, step) + Vec3::Y * (0.10 * (step * std::f32::consts::PI).sin() + 0.22 * (1.0 - ease(0.10, 0.26)));
        let hold = 1.0 - ease(0.86, 1.0);
        let b = &m.bind;
        let (a, f, h) = (UPPER_ARM[k], FOREARM[k], HAND[k]);
        let pole = vec3(side, 0.7, 0.3);
        let (elbow, hand) = reach(p[a].pos, p[h].pos.lerp(at, hold), b[f].distance(b[a]), b[h].distance(b[f]), pole);
        let bend = |from: Vec3, to: Vec3, was: Quat, rest: Vec3| Quat::from_rotation_arc((was * rest).normalize(), (to - from).normalize()) * was;
        rot[a] = p[a].rot.slerp(bend(p[a].pos, elbow, p[a].rot, b[f] - b[a]), hold);
        rot[f] = p[f].rot.slerp(bend(elbow, hand, p[f].rot, b[h] - b[f]), hold);
        rot[h] = p[h].rot.slerp(flat[h].rot, hold);
    }
    p = assemble(m, p[PELVIS].pos, &rot);
    // out of treading water
    let tread = round("tread");
    let begin = ease(0.0, 0.22);
    let mut water = unfold(m, &tread);
    let sunk = p[PELVIS].pos - water[PELVIS].pos;
    water.iter_mut().for_each(|j| j.pos += sunk);
    (blend(m, &water, &p, begin), tread.mix(&glide, begin))
}

/// The posture wanted now: bones, how firmly the feet are planted, and the action it came from
/// (which also turns fingers and toes).
fn wanted(m: &Figure, s: &Surfer, deck: Quat) -> (Pose, f32, Frame) {
    if let Some(fall) = &s.fall {
        let f = falling(m, fall);
        return (unfold(m, &f), 0.0, f);
    }
    if let Some((way, u)) = s.getting_on {
        if way == Way::Tail {
            let (pose, f) = over_the_tail(m, u as f32, s.time as f32);
            return (pose, 0.0, f);
        }
        // getting up, the other way round
        let mut f = m.rig.clip("pop_up").at(1.0 - u as f32).mix(&lying(m, s), smoothstep(0.88, 1.0, u) as f32);
        // without dragging the toes
        f.hips.y += 0.09 * (smoothstep(0.15, 0.5, u) * (1.0 - smoothstep(0.8, 1.0, u))) as f32;
        return (unfold(m, &f), 0.0, f);
    }
    if s.stage == Stage::Prone {
        let f = lying(m, s);
        return (unfold(m, &f), 0.0, f);
    }
    let feel = Feel::from(s, deck);
    let ride = riding(m, &feel);
    let stand = balance(m, &feel, &ride);
    // springing up: push off the deck, feet swing under, then rise
    let u = s.time / POP_UP;
    if u >= 1.0 {
        return (stand, 1.0, ride);
    }
    let up = lying(m, s).mix(&m.rig.clip("pop_up").at(u as f32), smoothstep(0.0, 0.08, u) as f32);
    let over = smoothstep(0.66, 1.0, u) as f32;
    (blend(m, &unfold(m, &up), &stand, over), smoothstep(0.66, 0.80, u) as f32, up.mix(&ride, over))
}

/// The posture wanted right now, in board space, and how firmly the feet are planted.
pub fn target(m: &Figure, s: &Surfer, deck: Quat) -> (Pose, f32) {
    let (pose, plant, _) = wanted(m, s, deck);
    (pose, plant)
}

/// Standing at ease on the board, whatever the sea does: to be looked at.
pub fn posing(who: usize, time: f32) -> Body {
    let m = figure(who);
    let mut f = m.rig.clip("crouch").at(0.0);
    let idle = m.rig.clip("ride");
    f.add(&idle.at(0.0), &idle.round(time / idle.seconds()), 1.0);
    Body { small: f.turn.clone(), ..Body::new(m, unfold(m, &f)) }
}

/// How quickly each part follows (1/s) and how well it is damped (1 = no overshoot).
fn follow(i: usize, lying: bool, springing: bool, falling: bool) -> (f32, f32) {
    match i {
        // loose, and heavier in water than in air
        12..=14 | 16..=18 if falling => (8.0, 0.75),
        _ if falling => (9.0, 0.85),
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
    pub who: &'static Figure,
    rot: [Quat; BONES],
    spin: [Vec3; BONES],
    hips: Vec3,
    drift: Vec3,
    steady: Vec3,
    /// 1 = has just taken hold of the board, 0 = settled: getting down, or up out of the water, takes a moment.
    settling: f32,
    pub pose: Pose,
    /// Turns of the small bones, by place in the rig.
    small: Vec<Quat>,
}

impl Body {
    pub fn new(who: &'static Figure, p: Pose) -> Self {
        Body { who, rot: p.map(|j| j.rot), spin: [Vec3::ZERO; BONES], hips: p[PELVIS].pos, drift: Vec3::ZERO, steady: Vec3::ZERO, settling: 0.0, pose: p, small: vec![Quat::IDENTITY; who.rig.names.len()] }
    }

    /// Come away from the board: from now on the pose is told from the hips. Returns how they were turned.
    pub fn let_go(&mut self) -> Quat {
        let turn = self.rot[PELVIS];
        let back = turn.inverse();
        for (q, w) in self.rot.iter_mut().zip(&mut self.spin) {
            (*q, *w) = ((back * *q).normalize(), back * *w);
        }
        (self.hips, self.drift, self.steady) = (Vec3::Y * 0.85, Vec3::ZERO, Vec3::ZERO);
        self.pose = assemble(self.who, self.hips, &self.rot);
        turn
    }

    /// The other way round: from now on the pose is told from the board, which sees the body turned by
    /// `turn` with its hips at `hips`.
    pub fn take_hold(&mut self, turn: Quat, hips: Vec3) {
        for (q, w) in self.rot.iter_mut().zip(&mut self.spin) {
            (*q, *w) = ((turn * *q).normalize(), turn * *w);
        }
        (self.hips, self.drift, self.steady, self.settling) = (hips, Vec3::ZERO, Vec3::ZERO, 1.0);
        self.pose = assemble(self.who, hips, &self.rot);
    }

    pub fn step(&mut self, s: &Surfer, deck: Quat, dt: f32) {
        let m = self.who;
        let (want, plant_now, style) = wanted(m, s, deck);
        // fingers, toes and eyes ease along
        for (q, to) in self.small.iter_mut().zip(&style.turn) {
            *q = q.slerp(*to, (14.0 * dt).min(1.0));
        }
        let lying = s.stage == Stage::Prone || s.time < POP_UP * 0.8;
        let (springing, lying) = (s.stage == Stage::Up && s.time < POP_UP * 0.8 && s.fall.is_none(), lying && s.fall.is_none());
        // turning over leaves the limbs trailing behind
        let whirl = s.fall.map_or(Vec3::ZERO, |f| (f.rot.inverse() * f.spin).as_vec3());
        // sudden pushes on the board, felt in board space
        let push = deck.inverse() * s.accel.as_vec3();
        self.steady += (push - self.steady) * (3.0 * dt).min(1.0);
        let jerk = (push - self.steady).clamp_length_max(15.0);
        let b = &m.bind;
        self.settling = if springing { 0.0 } else { (self.settling - dt / 1.2).max(0.0) };
        let calm = 1.0 - 0.72 * smoothstep(0.0, 0.8, self.settling as f64) as f32;
        let n = (dt / 0.005).ceil().max(1.0);
        let h = dt / n;
        // legs soak up load: heavy landings sink the hips, light spots let them float
        let sink = if plant_now > 0.0 { Vec3::NEG_Y * (0.055 * (s.load as f32 - 0.85)).clamp(-0.05, 0.14) } else { Vec3::ZERO };
        for _ in 0..n as usize {
            let k = calm * if springing { 26.0 } else if lying { 16.0 } else { 14.0 };
            let pull = (want[PELVIS].pos + sink - self.hips) * k * k - self.drift * 2.0 * 0.8 * k - jerk * if plant_now > 0.0 { 0.35 } else { 0.0 };
            self.drift += pull * h;
            self.hips += self.drift * h;
            for i in 0..BONES {
                let (k, damp) = follow(i, lying, springing, s.fall.is_some());
                let k = k * calm;
                let d = want[i].rot * self.rot[i].inverse();
                let d = if d.w < 0.0 { -d } else { d };
                let err = d.to_scaled_axis();
                let mut a = err * k * k - self.spin[i] * 2.0 * damp * k;
                if !lying && matches!(i, 12 | 13 | 16 | 17) {
                    // loose arms are left behind when the body is thrown about
                    let along = self.rot[i] * (b[i + 1] - b[i]).normalize();
                    a += along.cross(-jerk) * 3.0;
                }
                if s.fall.is_some() && matches!(i, 5..=10 | 12..=14 | 16..=18) {
                    a -= whirl * 7.0;
                }
                self.spin[i] = (self.spin[i] + a * h).clamp_length_max(25.0);
                self.rot[i] = (Quat::from_scaled_axis(self.spin[i] * h) * self.rot[i]).normalize();
            }
        }
        let mut p = assemble(m, self.hips, &self.rot);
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
                        p = assemble(m, self.hips, &self.rot);
                    }
                }
            }
            for k in 0..2 {
                let foot = Joint { pos: p[FOOT[k]].pos.lerp(want[FOOT[k]].pos, plant_now), rot: p[FOOT[k]].rot.slerp(want[FOOT[k]].rot, plant_now) };
                // the knee swings over from where it was as the foot finds the deck
                let pole = bend(&p, k).lerp(bend(&want, k), plant_now);
                plant(m, &mut p, k, foot, pole);
                for i in [THIGH[k], SHIN[k], FOOT[k]] {
                    self.rot[i] = p[i].rot;
                    self.spin[i] = Vec3::ZERO;
                }
            }
        }
        self.pose = p;
    }

    /// Every bone of the exported skeleton (named by `Rig::names`), in the rider's space, as the
    /// skin wants it: fingers and all.
    pub fn skeleton(&self) -> Vec<Joint> {
        let (r, m) = (&self.who.rig, self.who);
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
        for (&(h, t), &(_, hand)) in m.wrist.iter().zip(&m.twist) {
            turn[h] = Quat::IDENTITY.slerp(turn[t].inverse() * turn[hand], 0.5);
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
    fn whole(m: &Figure, p: &Pose, what: &str) {
        let b = &m.bind;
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
        for (n, m) in (0..4000).flat_map(|n| [0, 1].map(|w| (n, figure(w)))) {
            let r = |k: u32| ((n as f32 * 0.618_034 * (k as f32 + 1.0) * 1.37) % 1.0) * 2.0 - 1.0;
            let half = |k: u32| 0.5 + 0.5 * r(k);
            let f = Feel { up: vec3(0.7 * r(0), 1.0, 0.25 * r(1)).normalize(), crouch: half(2), turn: r(3), intent: r(6), weight: r(4), spring: half(7), air: if n % 5 == 0 { half(10) } else { 0.0 }, tube: half(8), side: if n % 2 == 0 { 1.0 } else { -1.0 }, balance: half(5), rush: half(9), time: n as f32 * 0.1 };
            let p = balance(m, &f, &riding(m, &f));
            whole(m, &p, "riding");
            for k in 0..2 {
                assert!(p[FOOT[k]].pos.distance(m.stance[k].pos) < 0.16, "{f:?}: foot {k} at {}", p[FOOT[k]].pos);
                assert!(p[SHIN[k]].pos.y > 0.12 && p[HAND[k]].pos.y > 0.0, "{f:?}: knee {} hand {}", p[SHIN[k]].pos, p[HAND[k]].pos);
            }
            assert!(p[HEAD].pos.y > p[PELVIS].pos.y);
        }
    }

    /// No wrist bends further sideways than wrists do, lying, sitting, springing up or riding.
    #[test]
    fn wrists_stay_within_reason() {
        for m in [figure(0), figure(1)] {
            for name in ["paddle", "glide", "sit_down", "sit", "duck_dive", "pop_up", "ride", "fall_off", "wipeout", "tread"] {
                for n in 0..=60 {
                    let p = unfold(m, &m.rig.clip(name).at(n as f32 / 60.0));
                    for k in 0..2 {
                        let a = aside(m, k, p[FOREARM[k]].rot.inverse() * p[HAND[k]].rot);
                        assert!((-ASIDE[1] - 0.03..ASIDE[0] + 0.03).contains(&a), "{name} {n}/60: hand {k} is bent {:.0} deg sideways", a.to_degrees());
                    }
                }
            }
        }
    }

    /// Hands pull through the water and come back over it; palms rest on the deck when pushing up.
    #[test]
    fn hands_meet_the_water() {
        let deck = 0.030;
        for (k, m) in (0..2).flat_map(|k| [0, 1].map(|w| (k, figure(w)))) {
            let y: Vec<f32> = (0..32).map(|i| unfold(m, &m.rig.clip("paddle").round(i as f32 / 32.0))[HAND[k]].pos.y).collect();
            let (low, high) = (y.iter().fold(9f32, |a, b| a.min(*b)), y.iter().fold(-9f32, |a, b| a.max(*b)));
            assert!(low < deck - 0.22 && high > deck + 0.12, "hand {k} runs from {low:.2} to {high:.2}");
            let p = unfold(m, &m.rig.clip("pop_up").at(0.29));
            assert!((0.0..0.07).contains(&(p[HAND[k]].pos.y - deck)), "hand {k} pushes at {}", p[HAND[k]].pos);
        }
    }

    /// In every action the fingers of both hands stay side by side, in order, and none folds backward.
    #[test]
    fn fingers_never_cross() {
        for m in [figure(0), figure(1)] {
            let r = &m.rig;
            for name in ["paddle", "glide", "sit_down", "sit", "duck_dive", "pop_up", "ride", "crouch", "carve_left", "carve_right", "pump", "trim", "tube", "fall_off", "wipeout", "tread"] {
                for n in 0..=8 {
                    let f = r.clip(name).at(n as f32 / 8.0);
                    let body = Body { small: f.turn.clone(), ..Body::new(m, unfold(m, &f)) };
                    let j = body.skeleton();
                    for side in ["L", "R"] {
                        let at = |b: &str| j[r.bone(&format!("{b}.{side}"))];
                        let across = (at("index1").pos - at("little1").pos).normalize();
                        for (a, b) in [("index", "middle"), ("middle", "ring"), ("ring", "little")] {
                            let gap = (at(&format!("{a}3")).pos - at(&format!("{b}3")).pos).dot(across);
                            assert!((0.008..0.040).contains(&gap), "{name} {n}/8: {a} and {b} of {side} are {:.0} mm apart", gap * 1000.0);
                        }
                        let along = |b: &str| (at(&format!("{b}2")).pos - at(&format!("{b}1")).pos).normalize();
                        let hand = (at("middle1").pos - at("hand").pos).normalize();
                        assert!(along("middle").dot(hand) > 0.6, "{name} {n}/8: middle finger of {side} bent too far at its root");
                    }
                }
            }
        }
    }
}
