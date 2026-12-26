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
    reef::{RIDE_END, Reef, Wave},
};
use glam::DVec3;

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
/// Seconds from paddling to standing.
pub const POP_UP: f64 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Channel,
    Lip,
    Whitewater,
    Shoulder,
    Lost,
    Balance,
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
}

/// What the player is holding down.
#[derive(Clone, Copy, Default, Debug)]
pub struct Keys {
    pub lean: f64,
    pub weight: f64,
    pub crouch: bool,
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

/// The rider after coming off: a tumbling body, separate from the board.
#[derive(Clone, Copy, Debug)]
pub struct Fall {
    pub pos: DVec3,
    pub vel: DVec3,
    pub angle: f64,
    pub age: f64,
}

#[derive(Clone, Debug)]
pub struct Surfer {
    pub wave: Wave,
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
    /// Seconds the lean key has been held (signed), seconds since release, and the height on
    /// the wave to hold, as a share of the crest.
    held: f64,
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
            idx: i as f64,
            pos: DVec3::new(p.x, p.y, z),
            vel: DVec3::new(wave.c0 * 0.9, 0.0, along),
            heading: 0.35,
            normal: DVec3::Y,
            fwd: DVec3::Z,
            lean: Spring::default(),
            weight: Spring::default(),
            crouch: Spring::at(1.0),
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
            held: 0.0,
            loose: 0.0,
            line: f64::NAN, // set when the player takes over
            water: None,
            heave: 0.0,
            heave_v: 0.0,
            end: None,
            fall: None,
        }
    }

    /// Advance one step. `input` of None hands the board to the autopilot.
    pub fn step(&mut self, reef: &Reef, t: f64, dt: f64, input: Option<Controls>) {
        self.time += dt;
        if let Some(f) = &mut self.fall {
            f.age += dt;
            let level = reef.height(&self.wave, f.pos.x, f.pos.z, t);
            let sunk = f.pos.y < level;
            // plunge, then float up to the surface and move with the water
            f.vel.y += if sunk { 14.0 * (level - 0.25 - f.pos.y) - 5.0 * f.vel.y } else { -G } * dt;
            let drag = if sunk { 2.0 } else { 0.1 };
            f.vel.x -= f.vel.x * drag * dt;
            f.vel.z -= f.vel.z * drag * dt;
            f.pos += f.vel * dt;
            f.angle += 5.0 * dt / (1.0 + if sunk { 3.0 * f.age } else { 0.0 });
            self.vel *= 1.0 - 1.5 * dt;
            self.pos += self.vel * dt;
            let level = reef.height(&self.wave, self.pos.x, self.pos.z, t);
            self.pos.y += (level + 0.05 - self.pos.y) * 8.0 * dt;
            self.roll += (0.25 * (self.time * 5.0).sin() - self.roll) * 2.0 * dt;
            return;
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
        self.end = if self.pos.z > RIDE_END {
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
            self.fall = Some(Fall { pos: self.pos + n * 0.7, vel: self.vel * 0.8 + pop, angle: 0.0, age: 0.0 });
        }
    }

    /// Profile index nearest to `p` in its slice, searching around `from`.
    pub fn project(reef: &Reef, w: &Wave, from: f64, p: DVec3, t: f64) -> f64 {
        let dist = |i: f64| {
            let s = reef.profile(w, i, p.z, t);
            (s.x - p.x).powi(2) + (s.y - p.y).powi(2)
        };
        (-24..25).map(|k| from + k as f64 * 0.25).min_by(|a, b| dist(*a).total_cmp(&dist(*b))).unwrap()
    }

    /// The board spans almost two metres of curved water: rest it on the surface at nose and
    /// tail. Returns (centre, forward, up) before roll and trim.
    pub fn deck(&self, reef: &Reef, t: f64) -> (DVec3, DVec3, DVec3) {
        if self.fall.is_some() {
            return (self.pos, self.fwd, DVec3::Y);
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

    /// Turn key presses into body movement. A tap leans a little; holding builds to a full
    /// carve. With the lean keys released the surfer trims to hold the line they were on.
    pub fn hands(&mut self, k: Keys, dt: f64) -> Controls {
        let crest = self.wave.crest_h;
        let lean = if k.lean != 0.0 {
            if k.lean.signum() != self.held.signum() {
                self.held = 0.0;
            }
            self.held += k.lean.signum() * dt;
            self.loose = 0.0;
            // the line to hold afterwards: where this turn is carrying the board
            let shift = k.lean.signum() * (0.10 + 0.25 * self.held.abs());
            self.line = ((self.pos.y + 0.45 * self.vel.y) / crest - shift).clamp(0.22, 0.82);
            k.lean.signum() * (0.28 + 2.4 * self.held.abs()).min(1.0)
        } else {
            self.held = 0.0;
            self.loose += dt;
            if self.line.is_nan() {
                self.line = (self.pos.y / crest).clamp(0.22, 0.82);
            }
            let s = 2.6 / crest;
            let want = 0.30 + 0.60 * s * (self.pos.y - self.line * crest) + 0.28 * s.sqrt() * self.vel.y;
            // let a turn finish before easing it onto the line
            let ease = (self.loose / 0.45).min(1.0);
            (self.lean_for((want.clamp(-0.6, 1.2) - self.heading) * 3.5) * ease).clamp(-0.6, 0.6)
        };
        Controls { lean, weight: k.weight, crouch: if k.crouch { 0.9 } else { 0.3 } }
    }

    /// Lean command (-1..1) that turns the board at about `turn` rad/s, allowing for the turn
    /// already coming from the present lean.
    fn lean_for(&self, turn: f64) -> f64 {
        let gn = self.load * G;
        let coming = gn * self.lean.x.tan() / self.speed_water.max(2.0);
        ((turn - coming).clamp(-2.6, 2.6) * self.speed_water / gn).atan() / MAX_LEAN
    }

    /// Hold a trim line: mid-face, a few metres ahead of the breaking section. Behind that,
    /// drop lower and pump for speed; too far ahead, stall.
    fn pilot(&self) -> Controls {
        let w = &self.wave;
        let k = 2.6 / w.crest_h; // same relative line on every wave size
        // judge the gap by where it will be shortly, as a surfer reads the section
        let ahead = (self.ahead + 0.9 * self.gaining) * k;
        let target = 0.50 + if ahead < 5.0 { 0.05 } else { 0.03 } * (ahead - 5.0);
        let want = 0.28 + 0.75 * k * (self.pos.y - target.clamp(0.30, 0.72) * w.crest_h) + 0.25 * k.sqrt() * self.vel.y;
        let lean = self.lean_for((want.clamp(-0.7, 1.45) - self.heading) * 4.5);
        let behind = (1.0 - ahead / 5.0).clamp(0.0, 1.0);
        // stay low when loaded up or under the lip, stand taller on the open face
        let mut crouch = 0.35 + 0.30 * (self.load - 1.0) + 0.35 * behind;
        if ahead > 1.5 && ahead < 5.0 {
            crouch += 0.35 * (self.time * 7.0).sin(); // pumping
        }
        Controls { lean, weight: -((ahead - 8.0) * 0.2).clamp(0.0, ((self.speed_water - 6.0) * 0.3).clamp(0.0, 1.0)), crouch: crouch.clamp(0.05, 1.0) }
    }
}
