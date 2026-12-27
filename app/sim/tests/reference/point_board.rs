//! The original point-mass board, kept only to check the reef and wave sampling against Godot.
//!
//! Forces: gravity, low drag along the board, strong resistance across it, all measured
//! against the water's own velocity from the solver.
use surfwave_sim::{
    G,
    reef::{CORAL, Reef, Wave},
};
use glam::DVec3;

/// Forward drag, 1/m.
const CF: f64 = 0.018;
/// Sideways (rail and fin) damping, 1/s.
const CL: f64 = 7.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Channel,
    Lip,
    Whitewater,
    Shoulder,
    Lost,
}

impl End {
    pub fn text(self) -> &'static str {
        match self {
            End::Channel => "made it to the channel",
            End::Lip => "went over with the lip",
            End::Whitewater => "caught by the whitewater",
            End::Shoulder => "ran out onto the flat shoulder",
            End::Lost => "lost the wave",
        }
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Controls {
    /// -1 = up the face, +1 = down the face.
    pub steer: f64,
    pub brake: f64,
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
    pub speed_water: f64,
    pub top_speed: f64,
    pub ahead: f64,
    pub end: Option<End>,
}

impl Surfer {
    pub fn take_off(reef: &Reef, wave: Wave, t: f64) -> Self {
        let z = reef.pocket_z(&wave, t) + 5.0;
        let y = |i: usize| reef.profile(&wave, i as f64, z, t).y;
        let mut i = 0;
        for k in 0..reef.n {
            if y(k) > y(i) {
                i = k;
            }
        }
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
            speed_water: 0.0,
            top_speed: 0.0,
            ahead: 5.0,
            end: None,
        }
    }

    /// Advance one step. `input` of None hands the board to the autopilot.
    pub fn step(&mut self, reef: &Reef, t: f64, dt: f64, input: Option<Controls>) {
        if self.end.is_some() {
            return;
        }
        let w = self.wave;
        let (z, h) = (self.pos.z, 0.1);
        let at = |i: f64, z: f64| reef.profile(&w, i, z, t);
        let p = at(self.idx, z);
        let (a, b) = (at(self.idx - 1.0, z), at(self.idx + 1.0, z));
        let (za, zb) = (at(self.idx, z - h), at(self.idx, z + h));
        let n = DVec3::new(zb.x - za.x, zb.y - za.y, 2.0 * h).cross(DVec3::new(b.x - a.x, b.y - a.y, 0.0)).normalize();
        self.normal = n;
        let water = DVec3::new(p.u, p.v, 0.0);
        self.ahead = z - reef.pocket_z(&w, t);
        let c = input.unwrap_or_else(|| self.pilot());
        self.heading = (self.heading + c.steer * 2.6 * dt).clamp(-1.2, 1.5);

        let fwd = DVec3::new(self.heading.sin(), 0.0, self.heading.cos());
        let fwd = (fwd - n * fwd.dot(n)).normalize();
        let side = fwd.cross(n);
        self.fwd = fwd;
        let mut rel = self.vel - water;
        rel -= n * rel.dot(n);
        let g = DVec3::NEG_Y * G;
        rel += (g - n * g.dot(n)) * dt;
        let vf = rel.dot(fwd);
        rel -= fwd * (CF * (1.0 + 4.0 * c.brake) * vf * vf.abs() * dt);
        rel -= side * (rel.dot(side) * (1.0 - (-CL * dt).exp()));
        self.vel = water + rel;
        self.pos += self.vel * dt;
        self.speed_water = rel.length();
        self.top_speed = self.top_speed.max(self.vel.length());

        // back onto the surface, near the previous index
        let next = |i: f64| reef.profile(&w, i, self.pos.z, t + dt);
        let dist = |i: f64| {
            let s = next(i);
            (s.x - self.pos.x).powi(2) + (s.y - self.pos.y).powi(2)
        };
        let (mut best, mut bd) = (self.idx, f64::MAX);
        for k in -24..25 {
            let i = self.idx + k as f64 * 0.25;
            let d = dist(i);
            if d < bd {
                (best, bd) = (i, d);
            }
        }
        let s = next(best);
        self.idx = best;
        (self.pos.x, self.pos.y) = (s.x, s.y);
        self.end = if self.pos.z > CORAL.ride_end {
            Some(End::Channel)
        } else if n.y < 0.12 {
            Some(End::Lip)
        } else if reef.foam(&w, self.idx, self.pos.z, t + dt) > 0.6 {
            Some(End::Whitewater)
        } else if self.ahead > 45.0 {
            Some(End::Shoulder)
        } else if self.pos.y < 0.06 * w.crest_h && self.speed_water < 3.0 {
            Some(End::Lost)
        } else {
            None
        };
    }

    /// Hold a trim line: mid-face, a few metres ahead of the breaking section.
    fn pilot(&self) -> Controls {
        let w = &self.wave;
        let k = 2.6 / w.crest_h; // same relative line on every wave size
        let target = (0.50 + 0.035 * k * (self.ahead - 5.0 / k)).clamp(0.36, 0.72);
        let want = 0.30 + 0.55 * k * (self.pos.y - target * w.crest_h) + 0.22 * k.sqrt() * self.vel.y;
        Controls {
            steer: ((want.clamp(-0.7, 1.2) - self.heading) * 4.0).clamp(-1.0, 1.0),
            brake: ((self.ahead * k - 6.0) * 0.25).clamp(0.0, 1.0),
        }
    }
}
