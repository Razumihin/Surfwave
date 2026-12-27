//! Directional spectrum -> what arrives at the reef edge, wave by wave.
//!
//! 1. A measured buoy spectrum (data/fetch_buoys.py) or an ideal JONSWAP groundswell.
//! 2. Each component is shoaled and refracted to the reef-edge depth (linear theory: energy
//!    flux conserved, Snell's law, straight parallel contours).
//! 3. A random-phase sum gives surface height there; zero up-crossings split it into waves.
//!    Sets are not scripted: they are the beating of nearby swell frequencies.
use crate::{G, rng::Rng};
use serde::Deserialize;
use std::f64::consts::{PI, TAU};

const COMPONENTS: usize = 180;
pub const CHOP: usize = 16;
/// Buoy energy below this frequency becomes breaking waves; the rest is drawn as chop.
const SPLIT: f64 = 0.15;
const DT: f64 = 0.4;

#[derive(Deserialize, Clone)]
pub struct Buoy {
    pub station: String,
    pub name: String,
    pub label: String,
    pub time: String,
    pub hs: f64,
    pub tp: f64,
    pub dir: f64,
    /// Direction (degrees from) the reef is turned to face.
    pub faces: f64,
    pub f: Vec<f64>,
    pub e: Vec<f64>,
    pub d: Vec<f64>,
    pub r1: Vec<f64>,
}

/// One individual wave at the foot of the reef.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Arrival {
    /// Crest time, s.
    pub t: f64,
    /// Crest-to-trough height, m.
    pub h: f64,
    pub period: f64,
    /// Along-reef slowness, s/m: positive when travelling toward the pass.
    pub p: f64,
}

struct Component {
    amp: f64,
    om: f64,
    kz: f64,
    ph: f64,
}

#[derive(Default, Clone, Copy)]
struct Partial {
    t0: f64,
    hi: f64,
    lo: f64,
    t: f64,
    stz: f64,
    stt: f64,
}

pub struct Spectrum {
    depth: f64,
    rng: Rng,
    comps: Vec<Component>,
    /// Wind sea: (kx, kz, amplitude, omega).
    pub chop: [[f32; 4]; CHOP],
    pub hs_reef: f64,
    /// Slowness along the reef that its shape already allows for, s/m (`Break::off`).
    lean: f64,
    t: f64,
    eta: f64,
    wave: Option<Partial>,
}

pub fn jonswap(f: f64, fp: f64, gamma: f64) -> f64 {
    let s = if f <= fp { 0.07 } else { 0.09 };
    f.powi(-5) * (-1.25 * (fp / f).powi(4)).exp() * gamma.powf((-((f - fp) / (s * fp)).powi(2) / 2.0).exp())
}

pub fn wavenumber(w: f64, h: f64) -> f64 {
    let mut k = w * w / G / (w * w * h / G).tanh().sqrt();
    for _ in 0..12 {
        let th = (k * h).tanh();
        k -= (G * k * th - w * w) / (G * th + G * k * h * (1.0 - th * th));
    }
    k
}

/// Shoal and refract one deep-water component. Returns (k, sin(angle), amplitude gain).
fn to_reef(w: f64, th: f64, depth: f64) -> (f64, f64, f64) {
    let k = wavenumber(w, depth);
    let kh2 = 2.0 * k * depth;
    let cg = 0.5 * (1.0 + kh2 / kh2.sinh()) * w / k;
    let s1 = th.sin() * (w * w / G) / k;
    (k, s1, (0.5 * G / w / cg * th.cos() / (1.0 - s1 * s1).sqrt()).sqrt())
}

impl Spectrum {
    fn empty(depth: f64, seed: u64) -> Self {
        Spectrum { depth, rng: Rng::new(seed), comps: vec![], chop: [[1.0, 0.0, 0.0, 1.0]; CHOP], hs_reef: 0.0, lean: 0.0, t: 0.0, eta: 0.0, wave: None }
    }

    fn add(&mut self, w: f64, th: f64, a0: f64) {
        let (k, s1, gain) = to_reef(w, th, self.depth);
        let ph = self.rng.f() * TAU;
        self.comps.push(Component { amp: a0 * gain, om: w, kz: k * s1, ph });
    }

    fn finish(mut self) -> Self {
        self.hs_reef = 4.0 * self.comps.iter().map(|c| c.amp * c.amp / 2.0).sum::<f64>().sqrt();
        self.eta = self.eta_at(0.0).0;
        self
    }

    /// Ideal groundswell: deep-water Hs (m), peak period (s), direction off the reef normal (deg).
    pub fn ideal(depth: f64, hs: f64, tp: f64, dir: f64, seed: u64) -> Self {
        let mut s = Self::empty(depth, seed);
        let fp = 1.0 / tp;
        let (f0, f1) = (0.6 * fp, 2.2 * fp);
        let df = (f1 - f0) / COMPONENTS as f64;
        let fs: Vec<(f64, f64)> = (0..COMPONENTS)
            .map(|i| {
                let f = f0 + (i as f64 + s.rng.f()) * df; // jittered, so the record never repeats
                (f, jonswap(f, fp, 5.0))
            })
            .collect();
        let norm = hs * hs / 16.0 / fs.iter().map(|x| x.1 * df).sum::<f64>();
        for (f, e) in fs {
            let off = loop {
                let x = s.rng.range(-PI / 2.0, PI / 2.0);
                if s.rng.f() < x.cos().powf(80.0) {
                    break x;
                }
            };
            let th = (dir.to_radians() + off).clamp(-1.2, 1.2);
            s.add(TAU * f, th, (2.0 * e * norm * df).sqrt());
        }
        s.wind_sea(0.45, 3.6, 35f64.to_radians());
        s.finish()
    }

    /// A sea made to order. `order` runs from 0, a jumble, to 1, long clean sets.
    pub fn custom(depth: f64, hs: f64, tp: f64, dir: f64, order: f64, wind: f64, seed: u64) -> Self {
        let mut s = Self::empty(depth, seed);
        let fp = 1.0 / tp;
        let (f0, f1) = (0.6 * fp, 2.2 * fp);
        let df = (f1 - f0) / COMPONENTS as f64;
        // a narrow peak in frequency gives sets, a narrow one in direction gives long crests
        let (gamma, tight) = (1.0 * 25f64.powf(order), 12.0 * 25f64.powf(order));
        let fs: Vec<(f64, f64)> = (0..COMPONENTS).map(|i| f0 + (i as f64 + s.rng.f()) * df).map(|f| (f, jonswap(f, fp, gamma))).collect();
        let norm = hs * hs / 16.0 / fs.iter().map(|x| x.1 * df).sum::<f64>();
        for (f, e) in fs {
            let off = loop {
                let x = s.rng.range(-PI / 2.0, PI / 2.0);
                if s.rng.f() < x.cos().powf(tight) {
                    break x;
                }
            };
            s.add(TAU * f, (dir.to_radians() + off).clamp(-1.2, 1.2), (2.0 * e * norm * df).sqrt());
        }
        let mut s = s.finish();
        s.set_wind(wind);
        s
    }

    /// Replace the wind sea by one of this height, m. The same height always gives the same waves,
    /// so it can be changed while they are on screen.
    pub fn set_wind(&mut self, hs: f64) {
        let rng = std::mem::replace(&mut self.rng, Rng::new(77));
        self.wind_sea(hs, 3.6, 35f64.to_radians());
        self.rng = rng;
    }

    fn wind_sea(&mut self, hs: f64, tp: f64, dir: f64) {
        let fp = 1.0 / tp;
        let edge = |i: usize| 0.75 * fp * 4.2f64.powf(i as f64 / CHOP as f64);
        let mut m0 = 0.0;
        let mut raw = [(0.0, 0.0); CHOP];
        for (i, r) in raw.iter_mut().enumerate() {
            let f = self.rng.range(edge(i), edge(i + 1));
            let e = jonswap(f, fp, 3.3) * (edge(i + 1) - edge(i));
            *r = (f, e);
            m0 += e;
        }
        for (i, (f, e)) in raw.into_iter().enumerate() {
            let w = TAU * f;
            let k = wavenumber(w, self.depth);
            let th = dir + 0.55 * (self.rng.f() + self.rng.f() + self.rng.f() - 1.5) * 2.0;
            self.chop[i] = [(k * th.cos()) as f32, (k * th.sin()) as f32, ((2.0 * e / m0).sqrt() * hs / 4.0) as f32, w as f32];
        }
    }

    /// Count directions along the reef from that of a 12 s swell `off` degrees off the deep contours.
    pub fn lean_from(&mut self, off: f64) {
        let w = TAU / 12.0;
        let (k, s, _) = to_reef(w, off.to_radians(), self.depth);
        self.lean = k * s / w;
    }

    /// Same chain from a measured spectrum. Directions are relative to the way the reef faces;
    /// anything more than 80 degrees off cannot reach it.
    pub fn buoy(depth: f64, b: &Buoy, seed: u64) -> Self {
        let mut s = Self::empty(depth, seed);
        let top = b.f[b.f.len() - 1].min(0.45);
        for (lo, hi, n, chop) in [(0.04, SPLIT, COMPONENTS, false), (SPLIT, top, CHOP, true)] {
            let df = (hi - lo) / n as f64;
            for i in 0..n {
                let f = lo + (i as f64 + s.rng.f()) * df;
                let j = b.f.partition_point(|&x| x <= f).saturating_sub(1).min(b.f.len() - 2);
                let u = ((f - b.f[j]) / (b.f[j + 1] - b.f[j])).clamp(0.0, 1.0);
                let near = if u < 0.5 { j } else { j + 1 }; // directions do not interpolate safely
                let e = (b.e[j] + (b.e[j + 1] - b.e[j]) * u) * df;
                let th = (b.d[near] - b.faces).to_radians() + s.half_angle(b.r1[near]);
                let th = (th + PI).rem_euclid(TAU) - PI;
                if th.abs() > 80f64.to_radians() {
                    continue;
                }
                let a0 = (2.0 * e).sqrt();
                if chop {
                    let (k, s1, gain) = to_reef(TAU * f, th, depth);
                    s.chop[i] = [(k * (1.0 - s1 * s1).sqrt()) as f32, (k * s1) as f32, (a0 * gain) as f32, (TAU * f) as f32];
                } else {
                    s.add(TAU * f, th, a0);
                }
            }
        }
        s.finish()
    }

    /// cos^2s(x/2) spreading, with s from the buoy's first directional moment.
    fn half_angle(&mut self, r1: f64) -> f64 {
        let r = r1.clamp(0.0, 0.98);
        let s = r / (1.0 - r);
        for _ in 0..400 {
            let x = self.rng.range(-PI, PI);
            if self.rng.f() < (x / 2.0).cos().powf(2.0 * s) {
                return x;
            }
        }
        0.0
    }

    /// Height, d/dt and d/dz at the reef edge, z = 0.
    fn eta_at(&self, t: f64) -> (f64, f64, f64) {
        let mut e = (0.0, 0.0, 0.0);
        for c in &self.comps {
            let (s, co) = (c.om * t - c.ph).sin_cos();
            e.0 += c.amp * co;
            e.1 -= c.om * c.amp * s;
            e.2 += c.kz * c.amp * s;
        }
        e
    }

    pub fn next_wave(&mut self) -> Arrival {
        loop {
            self.t += DT;
            let (e, et, ez) = self.eta_at(self.t);
            let mut out = None;
            if self.eta < 0.0 && e >= 0.0 {
                let tc = self.t - DT * e / (e - self.eta);
                if let Some(w) = self.wave {
                    out = Some(Arrival { t: w.t, h: w.hi - w.lo, period: tc - w.t0, p: -w.stz / w.stt - self.lean });
                }
                self.wave = Some(Partial { t0: tc, t: tc, ..Default::default() });
            }
            if let Some(w) = &mut self.wave {
                if e > w.hi {
                    (w.hi, w.t) = (e, self.t);
                }
                w.lo = w.lo.min(e);
                w.stz += et * ez;
                w.stt += et * et;
            }
            self.eta = e;
            if let Some(o) = out {
                return o;
            }
        }
    }
}
