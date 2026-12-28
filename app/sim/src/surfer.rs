//! Board and rider.
//!
//! The board is a planing hull held on the water surface. All forces are measured against the
//! water's own velocity from the solver:
//!
//!   - planing lift and drag (Savitsky's flat-plate fit), skin friction, air drag
//!   - fins and buried rail: lift proportional to slip angle, saturating into a slide
//! The rider steers by leaning. A lean only holds if a turn supports it, so lean angle, speed
//! and load on the board together set how tight the turn is. Extending the legs while the
//! board is loaded in a curve adds speed (pumping).
use crate::{
    G,
    patch::Feel,
    reef::{Reef, Wave},
};
use glam::{DQuat, DVec3};

const RHO: f64 = 1025.0;
/// Rider and board, kg.
pub const MASS: f64 = 80.0;
/// Wetted beam, m.
pub const BEAM: f64 = 0.46;
const SKIN_FRICTION: f64 = 0.0038;
/// Drag area of a crouched surfer, over mass: 0.5 * rho_air * CdA / m, 1/m.
const AIR: f64 = 0.0037;
const FIN_AREA: f64 = 0.026;
/// Extra side area when the rail is fully buried, m2.
const RAIL_AREA: f64 = 0.08;
const FIN_SLOPE: f64 = 3.5;
/// Slip angle at which fins and rail let go, rad.
const STALL: f64 = 0.30;
/// Turn radius of the board on its rail with the rider centred, m.
const RADIUS: f64 = 3.2;
pub const MAX_LEAN: f64 = 1.15;
/// How far the hips travel between standing tall and a deep crouch, m.
pub const CROUCH_TRAVEL: f64 = 0.40;
/// Where the lineup is: along the reef, how far outside the break, and how long before the
/// wave stands up to start paddling.
pub const TAKE_OFF_Z: f64 = -65.0;
pub const SIT_OUTSIDE: f64 = 24.0;
/// The same for this wave: the higher it is, the further out it can be caught.
pub fn outside(w: &Wave) -> f64 {
    SIT_OUTSIDE * w.grown.sqrt()
}
pub const PADDLE_FROM: f64 = 7.5;
/// Seconds before the wave breaks to be turning for the beach.
pub const TURN_FROM: f64 = 11.0;
/// Seconds from paddling to standing.
pub const POP_UP: f64 = 0.9;
/// Seconds after standing during which the drop and first turn are made for a player who does
/// not steer.
const FIRST_TURN: f64 = 4.0;
/// The highest line held with the keys released, as a share of the crest height.
const HIGH_LINE: f64 = 0.82;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Channel,
    Lip,
    Whitewater,
    Shoulder,
    Lost,
    Balance,
    Pearl,
    Pitched,
}

impl End {
    pub fn text(self) -> &'static str {
        match self {
            End::Channel => "made it to the channel",
            End::Lip => "went over with the lip",
            End::Whitewater => "caught by the whitewater",
            End::Shoulder => "ran out onto the flat shoulder",
            End::Lost => "lost the wave",
            End::Balance => "lost balance",
            End::Pearl => "buried the nose on take-off",
            End::Pitched => "pitched over the falls",
        }
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Controls {
    /// -1 = lean up the face, +1 = lean down the face.
    pub lean: f64,
    /// -1 = weight on the tail (stall), +1 = over the front foot.
    pub weight: f64,
    /// 0 = standing tall, 1 = deep crouch.
    pub crouch: f64,
    /// Lying down: paddling effort 0..1, sitting up, pushing the board under, springing up.
    pub stroke: f64,
    /// Extra paddling power, as a share of a real paddler's: help with catching a wave.
    pub help: f64,
    pub sit: bool,
    pub dive: bool,
    pub stand: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    /// Lying or sitting on the board.
    Prone,
    /// On the feet, or getting there (see `POP_UP`).
    Up,
}

/// What the player is holding down.
#[derive(Clone, Copy, Default, Debug)]
pub struct Keys {
    /// +1 = to the rider's left, -1 = to the right.
    pub lean: f64,
    pub weight: f64,
    pub crouch: bool,
    /// Lying down: go for the coming wave. A tap is enough.
    pub go: bool,
    /// Lying down: the way to paddle, in world (x, z). Zero when no direction is held.
    pub toward: (f64, f64),
}

/// Critically damped follower: moves like a body part, not a switch.
#[derive(Clone, Copy, Default, Debug)]
pub struct Spring {
    pub x: f64,
    pub v: f64,
}
impl Spring {
    fn at(x: f64) -> Self {
        Spring { x, v: 0.0 }
    }
    fn follow(&mut self, target: f64, rate: f64, dt: f64) {
        self.v += (rate * rate * (target - self.x) - 2.0 * rate * self.v) * dt;
        self.x += self.v * dt;
    }
}

/// How to go for a wave: seconds before it breaks to start paddling, and `Controls::help`.
#[derive(Clone, Copy, Debug)]
pub struct Go {
    pub lead: f64,
    pub help: f64,
}

/// The rider after coming off: a tumbling body, separate from the board.
#[derive(Clone, Copy, Debug)]
pub struct Fall {
    /// The hips.
    pub pos: DVec3,
    pub vel: DVec3,
    /// Which way the hips are turned, and how fast that changes (rad/s, in the world).
    pub rot: DQuat,
    pub spin: DVec3,
    pub age: f64,
    /// Seconds since hitting the water, and how hard, m/s; both 0 in the air.
    pub wet: f64,
    pub hit: f64,
    /// Seconds the wave keeps the body under.
    pub held: f64,
}

/// Leash from the tail of the board to the hips, at full stretch, m.
const LEASH: f64 = 2.7;
/// Hips below the surface when floating upright.
const FLOAT: f64 = 0.52;

impl Fall {
    /// 0 = under and being thrown about, 1 = head out, treading water.
    pub fn up(&self) -> f64 {
        crate::smoothstep(self.held - 0.5, self.held + 0.5, self.wet)
    }

    fn step(&mut self, level: f64, white: f64, h: f64, dt: f64) {
        self.age += dt;
        if self.wet == 0.0 && self.pos.y > level - 0.15 {
            self.vel.y -= G * dt;
            self.vel *= 1.0 - 0.1 * dt;
        } else {
            if self.wet == 0.0 {
                self.hit = self.vel.length();
                // the water stops a flat body hard and its spin with it
                self.vel *= 0.7;
                self.spin *= 0.6;
            }
            self.wet += dt;
            let (up, held) = (self.up(), (1.0 - self.wet / self.held).max(0.0));
            // pressed down and carried along by the broken wave, then lifted by the lungs
            let lift = 1.5 + 12.5 * up;
            self.vel.y += (lift * (level - FLOAT - self.pos.y).clamp(-1.0, 1.5) - (2.5 + 3.0 * up) * self.vel.y - 5.0 * held * (0.4 + white)) * dt;
            // the wave may drop away from under a floating body: only water holds it up
            self.vel.y -= G * crate::smoothstep(level - 0.35, level + 0.05, self.pos.y) * dt;
            let flow = DVec3::new(3.2 * white * held, 0.0, 0.0);
            for (v, w) in [(&mut self.vel.x, flow.x), (&mut self.vel.z, flow.z)] {
                *v += (w - *v) * 2.0 * dt;
            }
            // eddies turn the body one way and another, less and less
            let wild = (0.35 + white) * (4.0 + 2.5 * h) * held;
            let a = self.age * 5.0 + self.held * 40.0;
            let eddy = DVec3::new((a * 1.1).sin() + 0.6 * (a * 0.47).cos(), 0.7 * (a * 0.8 + 1.0).sin(), (a * 0.9 + 2.0).cos() + 0.6 * (a * 0.61).sin());
            // head up again: air in the lungs and a kick of the legs
            let head = self.rot * DVec3::Y;
            let rise = head.cross(DVec3::Y) + if head.y < -0.95 { self.rot * DVec3::X * 0.3 } else { DVec3::ZERO };
            let sure = crate::smoothstep(0.35 * self.held, self.held + 0.2, self.wet);
            self.spin += (eddy * wild + rise * 26.0 * sure - self.spin * (1.6 + 6.5 * sure)) * dt;
        }
        self.pos += self.vel * dt;
        self.rot = (DQuat::from_scaled_axis(self.spin * dt) * self.rot).normalize();
    }
}

#[derive(Clone, Debug)]
pub struct Surfer {
    pub wave: Wave,
    pub stage: Stage,
    /// 0 = lying down, 1 = sitting up astride the board.
    pub sit: Spring,
    /// Depth of a duck dive, 0..1.
    pub dive: Spring,
    /// Paddling: effort now, place in the stroke (one turn = both arms), strength left 0..1.
    pub effort: Spring,
    pub stroke: f64,
    pub energy: f64,
    /// How close the nose is to going under, 0..1.
    pub pearl: f64,
    /// Position along the profile.
    pub idx: f64,
    pub pos: DVec3,
    pub vel: DVec3,
    /// 0 = straight down the line (+Z), positive = toward the beach.
    pub heading: f64,
    pub normal: DVec3,
    pub fwd: DVec3,
    /// Lean into the turn, rad; positive = toward the beach.
    pub lean: Spring,
    pub weight: Spring,
    pub crouch: Spring,
    /// Where the rider means to turn, -1..1: eyes and shoulders go first, the board follows.
    pub intent: Spring,
    /// Board roll about its long axis (same sign as lean) and nose-up trim, rad.
    pub roll: f64,
    pub trim: f64,
    /// Smoothed acceleration; the body lines up with this plus gravity.
    pub accel: DVec3,
    /// Force pressing the board into the water, in g.
    pub load: f64,
    /// Sideways force from fins and rail, m/s2 (positive toward the beach side).
    pub side_force: f64,
    pub slip: f64,
    /// 1 = solid, 0 = falling.
    pub balance: f64,
    pub time: f64,
    pub speed_water: f64,
    pub top_speed: f64,
    pub ahead: f64,
    /// How fast the gap to the break is opening, m/s.
    pub gaining: f64,
    /// Seconds until the wave breaks where the board will shortly be.
    pub lead: f64,
    /// Heading that keeps pace with this wave where it peels at this speed, compared with the
    /// running wall: slow sections are ridden pointing more toward the beach.
    pub aim: f64,
    /// Seconds the lean key has been held (signed), seconds since release, and the height on
    /// the wave to hold, as a share of the crest.
    held: f64,
    /// The player has steered since getting up; until then the first turn is made for them.
    steered: bool,
    /// Keys held while standing up were meant for paddling: they count again once let go.
    stale: bool,
    loose: f64,
    line: f64,
    /// What the live water did at the last step, if it is being simulated.
    pub water: Option<Feel>,
    /// Height of the hull on the live water and how fast it is changing.
    pub heave: f64,
    pub heave_v: f64,
    pub end: Option<End>,
    pub fall: Option<Fall>,
}

impl Surfer {
    pub fn take_off(reef: &Reef, wave: Wave, t: f64) -> Self {
        let z = reef.pocket_z(&wave, t) + 5.0;
        let y = |i: usize| reef.profile(&wave, i as f64, z, t).y;
        let mut i = (0..reef.n).max_by(|&a, &b| y(a).total_cmp(&y(b))).unwrap();
        while i < reef.n - 2 && y(i) > 0.62 * wave.crest_h {
            i += 1;
        }
        let p = reef.profile(&wave, i as f64, z, t);
        let along = 1.0 / ((reef.edge(z + 1.0) - reef.edge(z - 1.0)) * 0.5 / wave.c0 + wave.p);
        Surfer {
            wave,
            stage: Stage::Up,
            sit: Spring::default(),
            dive: Spring::default(),
            effort: Spring::default(),
            stroke: 0.0,
            energy: 1.0,
            pearl: 0.0,
            idx: i as f64,
            pos: DVec3::new(p.x, p.y, z),
            vel: DVec3::new(wave.c0 * 0.9, 0.0, along),
            heading: 0.35,
            normal: DVec3::Y,
            fwd: DVec3::Z,
            lean: Spring::default(),
            weight: Spring::default(),
            crouch: Spring::at(1.0),
            intent: Spring::default(),
            roll: 0.0,
            trim: 0.05,
            accel: DVec3::ZERO,
            load: 1.0,
            side_force: 0.0,
            slip: 0.0,
            balance: 1.0,
            time: 0.0,
            speed_water: along,
            top_speed: 0.0,
            ahead: 5.0,
            gaining: 0.0,
            lead: 0.5,
            aim: 0.0,
            held: 0.0,
            steered: false,
            stale: false,
            loose: 0.0,
            line: f64::NAN, // set when the player takes over
            water: None,
            heave: 0.0,
            heave_v: 0.0,
            end: None,
            fall: None,
        }
    }

    /// Waiting on the board at (x, z), facing out to sea.
    pub fn lineup(reef: &Reef, wave: Wave, x: f64, z: f64, t: f64) -> Self {
        let mut s = Self::take_off(reef, wave, wave.t);
        s.stage = Stage::Prone;
        s.sit = Spring::at(1.0);
        s.idx = reef.index_at(&wave, x, z, t);
        let p = reef.profile(&wave, s.idx, z, t);
        s.pos = DVec3::new(p.x, p.y, z);
        s.vel = DVec3::new(p.u, p.v, 0.0);
        s.heading = -std::f64::consts::FRAC_PI_2;
        s.crouch = Spring::at(0.4);
        s.speed_water = 0.0;
        s
    }

    /// Swap to the wave now underneath (they join where the water is calm).
    pub fn change_wave(&mut self, reef: &Reef, wave: Wave, t: f64) {
        self.wave = wave;
        self.idx = reef.index_at(&wave, self.pos.x, self.pos.z, t);
    }

    /// Resistance of the hull at `speed` through the water, m/s2: a displacement hull when slow,
    /// planing when fast, with the hump between them that paddling alone cannot climb.
    fn hull_drag(&self, speed: f64, gn: f64) -> f64 {
        let q = 0.5 * RHO * speed * speed;
        let plane = {
            let trim = (MASS * gn / (q * BEAM * BEAM + 1.0) / 0.0152).powf(1.0 / 1.1).min(14.0).to_radians();
            gn * trim.tan() + q * 1.6 * BEAM * BEAM * SKIN_FRICTION / MASS + AIR * speed * speed
        };
        let slow = 0.29 * speed * speed;
        let k = crate::smoothstep(2.0, 4.0, speed);
        slow + (plane - slow) * k
    }

    /// Lying on the board: paddling, being lifted, and sliding down the face if fast enough.
    fn paddle(&mut self, reef: &Reef, t: f64, dt: f64, c: Controls) {
        let w = self.wave;
        let (z, h) = (self.pos.z, 0.1);
        let at = |i: f64, z: f64| reef.profile(&w, i, z, t);
        let p = at(self.idx, z);
        let (a, b, za, zb) = (at(self.idx - 1.0, z), at(self.idx + 1.0, z), at(self.idx, z - h), at(self.idx, z + h));
        let n = DVec3::new(zb.x - za.x, zb.y - za.y, 2.0 * h).cross(DVec3::new(b.x - a.x, b.y - a.y, 0.0)).normalize();
        let broken = reef.broken(&w, z, t);
        let steep = n.y;
        let n = (n * n.y.signum().max(1.0 - broken) + DVec3::Y * 1.5 * broken).normalize();
        self.normal = n;
        self.ahead = z - reef.pocket_z(&w, t);
        let peel = (reef.pocket_z(&w, t + 0.1) - reef.pocket_z(&w, t - 0.1)) / 0.2;
        self.gaining = self.vel.z - peel;

        self.sit.follow((c.sit && c.stroke == 0.0) as u8 as f64, 5.0, dt);
        self.dive.follow(c.dive as u8 as f64, 5.0, dt);
        let under = self.dive.x.clamp(0.0, 1.0);
        self.weight.follow(c.weight.clamp(-1.0, 1.0), 6.0, dt);
        let able = (1.0 - self.sit.x).clamp(0.0, 1.0) * (1.0 - under);
        self.effort.follow(c.stroke * able, 6.0, dt);
        let effort = self.effort.x.clamp(0.0, 1.0);
        self.energy = (self.energy + (0.045 - 0.11 * effort * effort) * dt).clamp(0.0, 1.0);

        let fwd = DVec3::new(self.heading.sin(), 0.0, self.heading.cos());
        let fwd = (fwd - n * fwd.dot(n)).normalize();
        let left = n.cross(fwd);
        self.fwd = fwd;
        // under water the wave passes over: little of its motion reaches the diver
        let water = DVec3::new(p.u, p.v, 0.0) * (1.0 - 0.75 * under);
        let mut rel = self.vel - water;
        rel -= n * rel.dot(n);
        let speed = rel.length();
        let gn = self.load * G;

        // turning: pivoting while seated, uneven strokes lying down, a dipped rail when planing
        let nimble = 1.0 + 0.9 * self.sit.x + 0.25 * effort;
        let planing = crate::smoothstep(3.0, 6.0, speed);
        self.intent.follow(c.lean.clamp(-1.0, 1.0), 6.0, dt);
        self.lean.follow(c.lean * 0.45 * (0.3 + 0.7 * planing), 6.0, dt);
        let turn = c.lean * nimble * (1.0 - planing) + gn * self.lean.x.tan() / speed.max(3.0) * planing;
        self.heading += turn * dt;
        self.heading = (self.heading + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;

        // arms: two pulls a turn, each surging and easing
        let vf = rel.dot(fwd);
        self.stroke = (self.stroke + (0.35 + 0.75 * effort) * dt * (effort > 0.02) as u8 as f64).rem_euclid(1.0);
        let pull = (self.stroke * std::f64::consts::TAU).sin().powi(2) * 2.0;
        let thrust = effort * (0.45 + 0.55 * self.energy) * 1.35 * (1.0 + c.help) * (1.0 - vf / (2.7 * (1.0 + c.help).sqrt())).max(0.0) * pull;

        rel += (DVec3::NEG_Y * G + n * (G * n.y)) * (dt * (1.0 - 0.9 * under));
        let (vf, vs) = (rel.dot(fwd), rel.dot(left));
        self.slip = vs.atan2(vf.abs().max(0.5));
        let q = 0.5 * RHO * speed * speed;
        // sideways: hull, body and legs when slow, fins when fast
        let rate = 0.6 + 1.6 * vs.abs() + q * FIN_AREA * FIN_SLOPE / MASS / speed.max(1.0) * planing;
        let dvs = -vs * (1.0 - (-rate * dt).exp());
        rel += left * dvs;
        self.side_force = dvs / dt;
        let mut drag = self.hull_drag(vf.abs(), gn) + (0.8 * self.sit.x + 1.2 * under) * vf * vf;
        if let (Some(live), true) = (self.water, planing > 0.0) {
            // once planing, the live water decides
            let fit = self.hull_drag(vf.abs(), gn);
            drag += (-live.along + q * 1.6 * BEAM * BEAM * SKIN_FRICTION / MASS + AIR * vf * vf - fit) * planing * 0.7;
        }
        drag += 0.05 * self.weight.x.min(0.0).powi(2) * vf * vf * planing;
        rel += fwd * ((thrust - drag * vf.signum()).max(-vf.abs() / dt * 0.5) * dt);

        let vel = water + rel;
        let push = (vel - self.vel) / dt;
        let k = 1.0 - (-10.0 * dt).exp();
        self.accel += (push.clamp_length_max(40.0) - self.accel) * k;
        if let Some(l) = self.water {
            let v = (0.4 * l.nose + 0.6 * l.tail - self.heave) * 10.0;
            self.heave_v += (v - self.heave_v) * (10.0 * dt).min(1.0);
            self.heave += self.heave_v * dt;
        }
        self.load = ((self.accel.dot(n) + G * n.y) / G).clamp(0.15, 4.0);
        self.roll += (0.6 * self.lean.x + 0.05 * (self.stroke * std::f64::consts::TAU).sin() * effort - self.roll) * k;
        self.trim += (0.03 + 0.20 * self.sit.x - self.trim) * k;
        self.vel = vel;
        let white = reef.foam(&w, self.idx, self.pos.z, t + dt) > if broken > 0.5 { 0.25 } else { 0.6 };
        if white {
            let push = DVec3::new(p.u, 0.0, 0.0);
            self.vel += (push - self.vel) * (1.6 * dt * (1.0 - 0.9 * under));
        }
        self.pos += self.vel * dt;
        self.speed_water = rel.length();
        self.top_speed = self.top_speed.max(self.vel.length());

        // back onto the water; a diver comes up through whatever is on top
        self.idx = if under > 0.3 { reef.index_at(&w, self.pos.x, self.pos.z, t + dt) } else { Self::project(reef, &w, self.idx, self.pos, t + dt) };
        let s = reef.profile(&w, self.idx, self.pos.z, t + dt);
        (self.pos.x, self.pos.y) = (s.x, s.y);

        // straight down a steep face with the weight forward puts the nose under
        let dig = (-fwd.y - 0.72 + 0.10 * self.weight.x).max(0.0) * 9.0 * (speed / 6.0).min(1.0);
        self.pearl = (self.pearl + (dig - 0.8) * dt).clamp(0.0, 1.0);
        self.balance = (self.balance + if white { 0.4 - 0.95 * crate::smoothstep(1.5, 4.0, p.u.abs()) * (1.0 - under) } else { 0.4 } * dt).min(1.0);
        self.end = if under > 0.3 {
            None
        } else if steep < 0.10 && broken < 0.5 {
            Some(End::Pitched)
        } else if self.pearl >= 1.0 {
            Some(End::Pearl)
        } else if self.balance <= 0.0 {
            Some(End::Whitewater)
        } else {
            None
        };
        if self.end.is_some() {
            self.come_off(reef, t, n * 0.3, self.vel * 0.9 + DVec3::Y * 1.5);
        } else if c.stand && under < 0.1 && (self.gliding() || self.speed_water > 4.0) {
            self.stage = Stage::Up;
            self.time = 1e-9;
            self.crouch = Spring::at(1.0);
            self.lean = Spring::default();
            self.balance = 1.0;
            self.line = f64::NAN;
            self.steered = false;
            self.stale = true;
        }
    }

    /// Advance one step. `input` of None hands the board to the autopilot.
    pub fn step(&mut self, reef: &Reef, t: f64, dt: f64, input: Option<Controls>) {
        self.time += dt;
        if let Some(mut f) = self.fall {
            let level = reef.height(&self.wave, f.pos.x, f.pos.z, t);
            // broken water around the body, not out on the shoulder
            let near = crate::smoothstep(9.0, 3.0, (f.pos.x - reef.crest_x(&self.wave, f.pos.z, t)).abs());
            f.step(level, reef.broken(&self.wave, f.pos.z, t) * near, self.wave.h, dt);
            self.drift(reef, t, dt, &mut f);
            self.fall = Some(f);
            return;
        }
        if self.stage == Stage::Prone {
            return self.paddle(reef, t, dt, input.unwrap_or_default());
        }
        let w = self.wave;
        let (z, h) = (self.pos.z, 0.1);
        let at = |i: f64, z: f64| reef.profile(&w, i, z, t);
        let p = at(self.idx, z);
        let (a, b) = (at(self.idx - 1.0, z), at(self.idx + 1.0, z));
        let (za, zb) = (at(self.idx, z - h), at(self.idx, z + h));
        let n = DVec3::new(zb.x - za.x, zb.y - za.y, 2.0 * h).cross(DVec3::new(b.x - a.x, b.y - a.y, 0.0)).normalize();
        // a board floats on the average of churning foam, not on every lump of it
        let broken = reef.broken(&w, z, t);
        let n = (n * n.y.signum().max(1.0 - broken) + DVec3::Y * 1.5 * broken).normalize();
        self.normal = n;
        let water = DVec3::new(p.u, p.v, 0.0);
        self.ahead = z - reef.pocket_z(&w, t);
        let peel = (reef.pocket_z(&w, t + 0.1) - reef.pocket_z(&w, t - 0.1)) / 0.2;
        self.gaining = self.vel.z - peel;
        let run = 8.0 / (reef.delay(&w, z + 6.0) - reef.delay(&w, z - 2.0)).max(0.2);
        let keep = 0.55 * w.c0;
        self.aim = keep.atan2(run) - keep.atan2(9.2);
        self.lead = w.t + reef.delay(&w, z + 0.9 * self.vel.z) - (t + 0.9);
        let c = input.unwrap_or_else(|| self.pilot());

        // --- rider ---
        let gn = self.load * G; // m/s2 pressing the board down
        let fwd = DVec3::new(self.heading.sin(), 0.0, self.heading.cos());
        let fwd = (fwd - n * fwd.dot(n)).normalize();
        let left = n.cross(fwd); // toward the beach when trimming down the line
        self.fwd = fwd;
        let mut rel = self.vel - water;
        rel -= n * rel.dot(n);
        let speed = rel.length().max(0.5);
        let radius = RADIUS * (1.0 - 0.35 * (-self.weight.x).max(0.0));
        // the tightest turn the rail can draw limits how far the rider can lean and not fall in
        let max = (speed * speed * 0.8 / (radius * gn)).atan().min(MAX_LEAN);
        self.intent.follow(c.lean.clamp(-1.0, 1.0), 9.0, dt);
        self.lean.follow((c.lean * MAX_LEAN).clamp(-max, max), 6.5, dt);
        self.weight.follow(c.weight.clamp(-1.0, 1.0), 6.0, dt);
        let up_yet = (self.time / POP_UP).min(1.0);
        self.crouch.follow(if up_yet < 1.0 { 1.0 - 0.6 * up_yet } else { c.crouch.clamp(0.0, 1.0) }, 9.0, dt);

        // --- turn: a lean is held up by going round a corner ---
        let turn = gn * self.lean.x.tan() / speed;
        self.heading = (self.heading + turn * dt).clamp(-1.9, 1.9);

        // --- forces along and across the board ---
        rel += (DVec3::NEG_Y * G + n * (G * n.y)) * dt;
        let (vf, vs) = (rel.dot(fwd), rel.dot(left));
        let q = 0.5 * RHO * speed * speed;
        self.slip = vs.atan2(vf.abs().max(0.5));
        let grip = q * (FIN_AREA + RAIL_AREA * self.roll.sin().abs()) * FIN_SLOPE / MASS;
        let side = grip * STALL * (self.slip / STALL).tanh();
        let rate = (side / if vs.abs() > 1e-6 { vs } else { 1e-6 }).clamp(0.8, 40.0);
        let dvs = -vs * (1.0 - (-rate * dt).exp());
        rel += left * dvs;
        self.side_force = dvs / dt;

        let wet = 1.6 + 0.8 * self.weight.x; // wetted length over beam
        let lift = MASS * gn / (q * BEAM * BEAM);
        let trim = (lift / (0.012 * wet.sqrt())).powf(1.0 / 1.1).min(15.0).to_radians();
        self.trim += (trim + 0.12 * (-self.weight.x).max(0.0) - self.trim) * (1.0 - (-8.0 * dt).exp());
        // hull drag: from the slope of the live water under the board, or from the towing-tank fit
        let hull = self.water.map_or(gn * trim.tan(), |w| -w.along);
        let mut drag = hull + q * wet * BEAM * BEAM * SKIN_FRICTION / MASS + AIR * speed * speed;
        drag += self.side_force.abs() * self.slip.sin().abs(); // induced drag of fins and rail
        drag += 0.05 * self.weight.x.min(0.0).powi(2) * speed * speed; // sunk tail
        // leg extension against more than static weight does work on the board
        let total = (gn * gn + (turn * speed).powi(2)).sqrt();
        let pump = (total - G * n.y) * -CROUCH_TRAVEL * self.crouch.v / speed;
        rel += left * (self.water.map_or(0.0, |w| w.across) * dt);
        rel += fwd * ((pump - drag * vf.signum()).max(-vf.abs() / dt * 0.5) * dt);

        let vel = water + rel;
        let push = (vel - self.vel) / dt;
        let k = 1.0 - (-10.0 * dt).exp();
        self.accel += (push.clamp_length_max(40.0) - self.accel) * k;
        // riding over live bumps and wakes jolts the board
        let mut jolt = 0.0;
        if let Some(w) = self.water {
            let v = (0.4 * w.nose + 0.6 * w.tail - self.heave) * 14.0;
            jolt = ((v - self.heave_v) * 14.0).clamp(-6.0, 9.0) * 0.6;
            self.heave_v += (v - self.heave_v) * (14.0 * dt).min(1.0);
            self.heave += self.heave_v * dt;
        }
        self.load = ((self.accel.dot(n) + G * n.y + jolt) / G).clamp(0.15, 4.0);
        let bank = 0.55 * (self.side_force / gn).atan() + 0.35 * self.lean.x;
        self.roll += (bank.clamp(-0.85, 0.85) - self.roll) * k;
        self.vel = vel;
        self.pos += self.vel * dt;
        self.speed_water = rel.length();
        self.top_speed = self.top_speed.max(self.vel.length());

        // --- balance: sliding out, big hits and overrunning the turn wear it down ---
        let white = reef.foam(&w, self.idx, self.pos.z, t + dt) > if broken > 0.5 { 0.25 } else { 0.6 };
        if white {
            // broken water drags the board along at its own simulated speed, and its churning
            // shakes it: the harder the water is moving, the harder the ride
            let push = DVec3::new(p.u, 0.0, 0.0);
            let shake = DVec3::new((self.time * 23.0).sin(), 0.0, (self.time * 31.0).cos()) * (0.8 + 0.25 * push.length());
            self.vel += (push + shake - self.vel) * (1.6 * dt);
        }
        let mut upset = (self.slip.abs() - 0.38).max(0.0) * 4.0 * (speed / 5.0).min(1.0) + (self.load - 3.0).max(0.0) * 1.5;
        upset += if white { 1.6 } else { 0.0 };
        if speed < 2.0 {
            upset += 1.2; // too slow to plane: the board sinks and wobbles
        }
        if self.time > POP_UP {
            self.balance = (self.balance + (0.5 - upset) * dt).min(1.0);
        }

        // back onto the surface, near the previous index
        self.idx = Self::project(reef, &w, self.idx, self.pos, t + dt);
        let s = reef.profile(&w, self.idx, self.pos.z, t + dt);
        (self.pos.x, self.pos.y) = (s.x, s.y);
        if self.end == Some(End::Channel) {
            return; // gliding out over the shoulder
        }
        self.end = if self.pos.z > reef.kind.ride_end {
            Some(End::Channel)
        } else if n.y < 0.12 && broken < 0.5 {
            Some(End::Lip)
        } else if self.ahead < -30.0 {
            // the break has gone on down the reef without us
            Some(if white { End::Whitewater } else { End::Lost })
        } else if self.ahead > 45.0 {
            Some(End::Shoulder)
        } else if self.pos.y < 0.06 * w.crest_h && self.speed_water < 3.0 {
            Some(End::Lost)
        } else if self.balance <= 0.0 {
            Some(if white { End::Whitewater } else if speed < 3.0 { End::Lost } else { End::Balance })
        } else {
            None
        };
        if broken > 0.5 && matches!(self.end, Some(End::Lost | End::Balance)) {
            self.end = Some(End::Whitewater);
        }
        if self.end.is_some_and(|e| e != End::Channel) {
            let pop = n * 1.5 + DVec3::Y * 1.5 - left * self.side_force.clamp(-10.0, 10.0) * 0.15;
            self.come_off(reef, t, n * 0.7, self.vel * 0.8 + pop);
        }
    }

    /// Part from the board. How the body turns over depends on what went wrong.
    fn come_off(&mut self, reef: &Reef, t: f64, up: DVec3, vel: DVec3) {
        let on = self.deck(reef, t);
        let along = (self.vel * DVec3::new(1.0, 0.0, 1.0)).normalize_or(self.fwd);
        // toppling toward `d`
        let over = |d: DVec3| DVec3::Y.cross(d);
        let beach = DVec3::X;
        let low = over(self.fwd.cross(DVec3::Y).normalize_or(beach)) * -self.lean.x.signum();
        let (spin, kick) = match self.end {
            // the lip takes the body with it, head first
            Some(End::Pitched | End::Lip) => (over((beach + along * 0.5).normalize()) * 3.4 + DVec3::Y * 0.8, 0.6),
            // the board stops, the body does not
            Some(End::Pearl) => (over(self.fwd) * 4.2 + DVec3::Y * 0.5, 0.8),
            // feet swept from under
            Some(End::Whitewater) => (over(beach) * 2.6 + low * 0.8 + DVec3::Y * 1.2, 0.9),
            // off the inside or outside rail
            Some(End::Balance) => (low * 2.4 + over(along) * 0.9, 0.4),
            // no speed left: sits down backward into the water
            _ => (over(-along) * 0.9 + low * 0.4, -0.7),
        };
        let held = match self.end {
            Some(End::Shoulder | End::Lost) => 0.6,
            _ => (0.7 + 0.25 * self.wave.h).min(1.6),
        };
        self.fall = Some(Fall { pos: self.pos + up, vel: vel + DVec3::Y * kick, rot: DQuat::IDENTITY, spin, age: 0.0, wet: 0.0, hit: 0.0, held });
        (self.pos, self.fwd, self.normal) = on;
        // pushed off with the feet, the board shoots away and turns over
        self.vel += self.fwd * 1.0 + DVec3::Y * 1.2;
    }

    /// The board on its own, on the end of the leash.
    fn drift(&mut self, reef: &Reef, t: f64, dt: f64, f: &mut Fall) {
        let level = reef.height(&self.wave, self.pos.x, self.pos.z, t) + 0.05;
        if self.pos.y > level + 0.02 {
            self.vel.y -= G * dt;
        } else {
            self.vel.y += (60.0 * (level - self.pos.y) - 9.0 * self.vel.y) * dt;
        }
        self.vel.x *= 1.0 - 1.1 * dt;
        self.vel.z *= 1.0 - 1.1 * dt;
        // the cord stretches, then snaps the board back and tugs at the ankle
        let cord = f.pos - self.pos;
        let long = cord.length();
        if long > LEASH {
            let pull = cord / long * (22.0 * (long - LEASH));
            self.vel += pull * dt;
            f.vel -= pull * 0.12 * dt;
        }
        self.pos += self.vel * dt;
        // settles bottom up after a hard fall, else the right way
        let over = if matches!(self.end, Some(End::Shoulder | End::Lost)) { 0.0 } else { std::f64::consts::PI * if self.lean.x < 0.0 { -1.0 } else { 1.0 } };
        let rock = 0.14 * (f.age * 3.1).sin() + 0.08 * (f.age * 5.3).sin();
        self.roll += (over + rock - self.roll) * 3.2 * dt;
        self.trim += (0.10 * (f.age * 2.3).sin() - self.trim) * 3.0 * dt;
        self.normal = (self.normal + (DVec3::Y - self.normal) * 4.0 * dt).normalize();
        let turn = DQuat::from_rotation_y(1.6 * (-0.9 * f.age).exp() * dt);
        self.fwd = turn * self.fwd;
        self.fwd = (self.fwd - self.normal * self.fwd.dot(self.normal)).normalize();
    }

    /// Profile index nearest to `p` in its slice, searching around `from`.
    pub fn project(reef: &Reef, w: &Wave, from: f64, p: DVec3, t: f64) -> f64 {
        let dist = |i: f64| {
            let s = reef.profile(w, i, p.z, t);
            (s.x - p.x).powi(2) + (s.y - p.y).powi(2)
        };
        let near = (-24..25).map(|k| from + k as f64 * 0.25).min_by(|a, b| dist(*a).total_cmp(&dist(*b))).unwrap();
        // then the exact foot of the perpendicular, or the board sticks to the mesh where it is coarse
        let (a, b) = (reef.profile(w, near - 0.25, p.z, t), reef.profile(w, near + 0.25, p.z, t));
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let f = ((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy).max(1e-12);
        (near - 0.25 + 0.5 * f.clamp(0.0, 1.0)).clamp(0.0, reef.n as f64 - 1.001)
    }

    /// The board spans almost two metres of curved water: rest it on the surface at nose and
    /// tail. Returns (centre, forward, up) before roll and trim.
    pub fn deck(&self, reef: &Reef, t: f64) -> (DVec3, DVec3, DVec3) {
        if self.fall.is_some() {
            return (self.pos, self.fwd, self.normal);
        }
        let on = |d: f64| {
            let q = self.pos + self.fwd * d;
            let i = Self::project(reef, &self.wave, self.idx, q, t);
            let s = reef.profile(&self.wave, i, q.z, t);
            DVec3::new(s.x, s.y, q.z)
        };
        let (nose, tail) = (on(0.6), on(-0.7));
        let fwd = (nose - tail).normalize_or(self.fwd);
        let up = (self.normal - fwd * self.normal.dot(fwd)).normalize();
        // a hollow face touches nose and tail; a bump touches the middle
        let mid = nose.lerp(tail, 0.6 / 1.3);
        let lift = (mid - self.pos).dot(up).max(0.0);
        // settle into the live water: the trough under the tail is what lifts the nose
        let (a, b) = self.water.map_or((0.0, 0.0), |w| (w.nose, w.tail));
        let (nose, tail) = (nose + up * a, tail + up * b);
        let fwd = (nose - tail).normalize_or(fwd);
        let up = (up - fwd * up.dot(fwd)).normalize();
        (self.pos + up * (lift + self.heave), fwd, up)
    }

    /// The board as it sits in the water: centre and orientation (nose -Z, right +X, deck +Y).
    pub fn board(&self, reef: &Reef, t: f64) -> (glam::Vec3, glam::Quat) {
        use glam::{Mat3, Quat};
        let (at, fwd, up) = self.deck(reef, t);
        let (fwd, up) = (fwd.as_vec3(), up.as_vec3());
        let right = fwd.cross(up).normalize();
        let flat = Quat::from_mat3(&Mat3::from_cols(right, right.cross(fwd), -fwd));
        let dive = self.dive.x as f32;
        // a duck dive goes down nose first and comes up nose first
        let pitch = self.trim as f32 * 0.8 - 1.4 * self.dive.v.clamp(-1.0, 1.0) as f32 * 0.35 - 0.10 * dive;
        let rot = flat * Quat::from_rotation_z(self.roll as f32) * Quat::from_rotation_x(pitch);
        // roll about the buried rail, so the board edges in rather than sinking through
        let slow = 1.0 - crate::smoothstep(1.5, 4.0, self.speed_water) as f32;
        let lift = 0.05 * (self.roll as f32).sin().abs() - 0.022 + if self.stage == Stage::Prone { 0.125 } else { 0.0 } + slow * (-0.085 - 0.10 * self.sit.x as f32) - 1.15 * dive;
        (at.as_vec3() + up * lift, rot)
    }

    /// Turn key presses into body movement. A tap leans a little; holding builds slowly
    /// at first, for fine steering, then to a full carve in under a second. With the lean keys
    /// released the surfer trims to hold the line they were on.
    pub fn hands(&mut self, k: Keys, dt: f64) -> Controls {
        self.stale &= (k.lean != 0.0 || k.weight != 0.0 || k.crouch) && self.time < FIRST_TURN;
        let k = if self.stale { Keys::default() } else { k };
        self.steered |= k.lean != 0.0 || k.weight != 0.0 || k.crouch;
        if self.first_turn() {
            return self.pilot();
        }
        let crest = self.wave.crest_h;
        let lean = if k.lean != 0.0 {
            if k.lean.signum() != self.held.signum() {
                self.held = 0.0;
            }
            self.held += k.lean.signum() * dt;
            self.loose = 0.0;
            // the line to hold afterwards: where this turn is carrying the board
            let held = self.held.abs();
            let shift = k.lean.signum() * (0.03 + 0.30 * held);
            self.line = ((self.pos.y + 0.45 * self.vel.y) / crest - shift).clamp(0.22, HIGH_LINE);
            k.lean.signum() * (0.14 + 0.25 * held + 2.4 * (held - 0.35).max(0.0)).min(1.0)
        } else {
            self.held = 0.0;
            self.loose += dt;
            if self.line.is_nan() {
                self.line = (self.pos.y / crest).clamp(0.22, HIGH_LINE);
            }
            let s = 2.6 / crest;
            let want = 0.30 + self.aim * ((self.aim - 0.12) / 0.10).clamp(0.0, 1.0) + 0.60 * s * (self.pos.y - self.line * crest) + 0.28 * s.sqrt() * self.vel.y;
            // let a turn finish before easing it onto the line
            let ease = (self.loose / 0.45).min(1.0);
            (self.lean_for((want.clamp(-0.6, 1.2) - self.heading) * 3.5) * ease).clamp(-0.6, 0.6)
        };
        Controls { lean, weight: k.weight, crouch: if k.crouch { 0.9 } else { 0.3 }, ..Default::default() }
    }

    /// Lying down, not going for a wave: paddle whichever way is held, else sit and wait. Broken
    /// water is ducked without being asked.
    pub fn roam(&self, reef: &Reef, k: Keys, t: f64) -> Controls {
        let (x, z) = k.toward;
        if k.crouch || self.white_ahead(reef, t) || self.under_lip(reef, t) {
            return Controls { dive: true, ..Default::default() };
        }
        if x == 0.0 && z == 0.0 {
            return Controls { sit: self.speed_water < 3.0, ..Default::default() };
        }
        let turn = self.turn_to(x.atan2(z));
        Controls { lean: (turn * 1.8).clamp(-1.8, 1.8), stroke: if turn.abs() < 0.9 { 1.0 } else { 0.25 }, help: 1.5, ..Default::default() }
    }

    /// Steering toward heading `h`, -1..1.
    fn turn_to(&self, h: f64) -> f64 {
        use std::f64::consts::{PI, TAU};
        (((h - self.heading + PI).rem_euclid(TAU) - PI) * 2.0).clamp(-1.0, 1.0)
    }

    /// Broken water is bearing down on a paddler too slow to run from it.
    fn white_ahead(&self, reef: &Reef, t: f64) -> bool {
        self.speed_water < 3.0 && reef.broken(&self.wave, self.pos.z, t) > 0.3 && self.pos.x - reef.crest_x(&self.wave, self.pos.z, t) > -4.0
    }

    /// A wave that is not being taken is about to throw its lip here.
    fn under_lip(&self, reef: &Reef, t: f64) -> bool {
        let (near, due) = (self.pos.x - reef.crest_x(&self.wave, self.pos.z, t), reef.break_point(&self.wave, self.pos.z).1 - t);
        self.wave.breaks && self.speed_water < 3.0 && (-2.0..8.0).contains(&near) && (-1.5..1.5).contains(&due)
    }

    /// Lean command (-1..1) that turns the board at about `turn` rad/s, allowing for the turn
    /// already coming from the present lean.
    fn lean_for(&self, turn: f64) -> f64 {
        let gn = self.load * G;
        let coming = gn * self.lean.x.tan() / self.speed_water.max(2.0);
        ((turn - coming).clamp(-2.6, 2.6) * self.speed_water / gn).atan() / MAX_LEAN
    }

    /// Seconds since getting up, 0 while lying down.
    pub fn time_up(&self) -> f64 {
        if self.stage == Stage::Up { self.time } else { 0.0 }
    }

    /// Just up, and the drop is still being made for the player.
    pub fn first_turn(&self) -> bool {
        self.stage == Stage::Up && !self.steered && self.time < FIRST_TURN
    }

    /// The board has been picked up and is sliding down the face: time to stand.
    pub fn gliding(&self) -> bool {
        self.vel.x > 0.7 * self.wave.c0 && self.speed_water > 3.0 && self.fwd.y < -0.15
    }

    /// Catch `wave` (which may still be far out): sit where it will stand up, turn, paddle, go.
    pub fn catch(&self, reef: &Reef, wave: &Wave, t: f64, go: Go) -> Controls {
        use std::f64::consts::FRAC_PI_2;
        let (at, when) = reef.break_point(wave, self.pos.z);
        let due = when - t;
        let turn_to = |h: f64| self.turn_to(h);
        let spot = DVec3::new(at - outside(wave), 0.0, TAKE_OFF_Z);
        let to = DVec3::new(spot.x - self.pos.x, 0.0, spot.z - self.pos.z);
        if due > TURN_FROM && self.under_lip(reef, t) {
            return Controls { dive: true, ..Default::default() };
        }
        if due > TURN_FROM {
            // get to the spot, then sit up and watch the horizon
            return if to.length() > 5.0 || to.length() > 2.0 && self.sit.x < 0.5 {
                let turn = turn_to(to.x.atan2(to.z));
                Controls { lean: turn, stroke: if turn.abs() < 0.8 { 0.8 } else { 0.2 }, help: 1.5, ..Default::default() }
            } else {
                Controls { lean: turn_to(-FRAC_PI_2) * 0.5, sit: true, ..Default::default() }
            };
        }
        // broken water bearing down: push under it
        if self.white_ahead(reef, t) {
            return Controls { dive: true, ..Default::default() };
        }
        let turn = turn_to(FRAC_PI_2);
        if due > go.lead {
            return Controls { lean: turn, sit: turn.abs() > 0.3, ..Default::default() };
        }
        // a higher wave runs faster, too fast for arms: then it is as if a jet ski gave them a tow
        let help = (1.0 + go.help) * wave.grown - 1.0;
        Controls { lean: turn * 0.6, stroke: 1.0, help, stand: self.gliding(), ..Default::default() }
    }

    /// Rehearse catching `wave` with this plan, from here to the first seconds on foot. Higher is
    /// better: a ride that lasts, stood up for in good time, with little help.
    pub fn rehearse(&self, reef: &Reef, wave: &Wave, t: f64, go: Go) -> f64 {
        let mut s = self.clone();
        let (mut t, dt) = (t, 1.0 / 40.0);
        if s.wave != *wave {
            s.change_wave(reef, *wave, t);
        }
        s.water = None;
        let mut stood = None;
        loop {
            let due = reef.break_point(wave, s.pos.z).1 - t;
            let c = (s.stage == Stage::Prone).then(|| s.catch(reef, wave, t, go));
            s.step(reef, t, dt, c);
            t += dt;
            if s.stage == Stage::Prone {
                if s.end.is_some() || due < -2.0 {
                    return -2.0 - go.help * 0.1;
                }
            } else {
                let at = *stood.get_or_insert(due);
                if s.end.is_some() || s.time > 2.5 {
                    let lasts = if s.end.is_some() { s.time / 2.5 - 1.0 } else { 3.0 };
                    return lasts - 0.6 * (at - 1.1).abs() - 0.35 * go.help;
                }
            }
        }
    }

    /// Hold a trim line: mid-face, a few metres ahead of the breaking section. Behind that,
    /// drop lower and pump for speed; too far ahead, stall.
    fn pilot(&self) -> Controls {
        let w = &self.wave;
        let k = 2.6 / w.crest_h; // same relative line on every wave size
        // judge the gap by where it will be shortly, as a surfer reads the section
        // (on a large wave there is more time to: about as much more as its lip takes to fall)
        let ahead = 9.2 * self.lead * k * w.grown.sqrt();
        // on a slow section, being early means running out of slope: fade back toward the pocket
        let slow = ((self.aim - 0.023) / 0.10).clamp(0.0, 1.0);
        let fade = slow * ((self.lead - 0.75) * 1.8).clamp(0.0, 1.1);
        let climb = 0.03 * (1.0 - slow);
        let target = 0.50 - 0.135 * slow + if ahead < 5.0 { 0.05 } else { climb } * (ahead - 5.0);
        let want = 0.28 + 0.95 * self.aim * slow + fade + 0.92 * k * (self.pos.y - target.clamp(0.30, 0.72) * w.crest_h) + 0.25 * k.sqrt() * self.vel.y;
        let lean = self.lean_for((want.clamp(-0.7, 1.55) - self.heading) * 4.5);
        let behind = (1.0 - ahead / 5.0).clamp(0.0, 1.0);
        // stay low when loaded up or under the lip, stand taller on the open face
        let mut crouch = 0.35 + 0.30 * (self.load - 1.0) + 0.35 * behind;
        if ahead > 1.5 && ahead < 5.0 {
            crouch += 0.35 * (self.time * 7.0).sin(); // pumping
        }
        Controls { lean, weight: -((ahead - 8.0) * 0.2 * (1.0 - slow)).clamp(0.0, ((self.speed_water - 6.0) * 0.3).clamp(0.0, 1.0)), crouch: crouch.clamp(0.05, 1.0), ..Default::default() }
    }
}
