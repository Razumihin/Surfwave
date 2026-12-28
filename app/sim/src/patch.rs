//! The live water around the board: `Layer` wrapped onto the curved, moving wave, plus
//! droplets. The board presses on it and it presses back.
//!
//! Rows are fixed stations along the reef. Columns measure distance along the surface from a line
//! through the board, positive down the face. That line runs square to the rows, over the surface:
//! the points of the wave library do not line up along the reef, least of all in calm water. Every step the pattern is carried by the wave's own water, so
//! a wake is drawn up the face and over with the lip.
use crate::{
    G,
    layer::{H, Layer, N},
    reef::{Reef, Wave},
    rng::Rng,
    surfer::{BEAM, MASS, Surfer},
};
use glam::{DVec3, Vec3};

/// Most profile points any row needs; also the stride of `arc`.
pub const SPAN: usize = 240;
const PAST: f32 = 1000.0;
const HALF: f32 = (N / 2) as f32 * H;
/// The layer yields this share of a planing hull's measured drag (see
/// `planing_drag_is_realistic`); the rest goes into splash too fine for the grid.
const RESOLVED: f64 = 0.65;
/// Share of that drag the board is given. The whole of it makes long high lines on big waves too
/// slow to stay ahead of the break; this keeps the ride the rest of the game is tuned to.
const EASE: f64 = 0.55;
const MAX_DROPS: usize = 6000;
/// Most that the points of the library may shift from one row to the next, m.
const SLIP: f32 = 0.8;

/// What the board feels from the live water.
#[derive(Clone, Copy, Default, Debug)]
pub struct Feel {
    /// Push along and across the board, m/s2.
    pub along: f64,
    pub across: f64,
    /// Water height under the front and back of the hull, m.
    pub nose: f64,
    pub tail: f64,
}

#[derive(Clone, Default)]
struct Row {
    lo: usize,
    /// x, y, water velocity u, v, and distance along the surface.
    p: Vec<[f32; 5]>,
}

#[derive(Clone, Copy)]
pub struct Drop {
    pub pos: Vec3,
    pub vel: Vec3,
    pub size: f32,
    pub age: f32,
}

pub struct Patch {
    pub layer: Layer,
    pub drops: Vec<Drop>,
    /// Lattice index of row 0: row r sits at z = (row0 + r) * H.
    pub row0: i64,
    rows: Vec<Row>,
    old: Vec<Row>,
    from: Vec<f32>,
    pull: Vec<f32>,
    press: Vec<f32>,
    owed: f32,
    rng: Rng,
}

fn trace(reef: &Reef, w: &Wave, i0: f64, z: f64, t: f64, row: &mut Row) {
    let at = |i: f64| {
        let q = reef.profile(w, i, z, t);
        [q.x as f32, q.y as f32, q.u as f32, q.v as f32, 0.0]
    };
    let gap = |a: &[f32; 5], b: &[f32; 5]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let base = at(i0);
    let slice = reef.slice(w, z, t);
    let at = |i: isize| {
        let [x, y, u, v] = slice(i as usize);
        [x, y, u, v, 0.0]
    };
    let reach = HALF + 0.6 + SLIP;
    let start = (i0 as usize).min(reef.n - 2);
    row.p.clear();
    // up the wave from the board, then down
    let (mut last, mut i) = (base, start as isize);
    while i >= 0 && last[4] > -reach && row.p.len() < SPAN / 2 {
        let mut q = at(i);
        q[4] = last[4] - gap(&q, &last);
        row.p.push(q);
        last = q;
        i -= 1;
    }
    row.lo = (i + 1) as usize;
    row.p.reverse();
    let (mut last, mut i) = (base, start as isize + 1);
    while i < reef.n as isize - 1 && last[4] < reach && row.p.len() < SPAN - 1 {
        let mut q = at(i);
        q[4] = last[4] + gap(&q, &last);
        row.p.push(q);
        last = q;
        i += 1;
    }
}

/// Trace all rows, outward from the board's.
fn trace_all(reef: &Reef, s: &Surfer, row0: i64, t: f64, rows: &mut [Row]) {
    let z = |r: usize| (row0 + r as i64) as f64 * H as f64;
    let mid = N / 2;
    trace(reef, &s.wave, s.idx, z(mid), t, &mut rows[mid]);
    let here = rows[mid].origin(0.0, s.idx);
    for side in [&mut (mid + 1..N) as &mut dyn Iterator<Item = usize>, &mut (0..mid).rev()] {
        let (mut at, mut idx) = here;
        for r in side {
            let row = &mut rows[r];
            trace(reef, &s.wave, idx, z(r), t, row);
            let mut d = row.nearest(at, SLIP);
            // in broken water the points can shift further than that: look again from there
            for _ in 0..4 {
                if d.abs() < SLIP {
                    break;
                }
                idx = row.origin(d, idx).1;
                trace(reef, &s.wave, idx, z(r), t, row);
                d = row.nearest(at, SLIP);
            }
            (at, idx) = row.origin(d, idx);
            row.p.iter_mut().for_each(|p| p[4] -= d);
        }
    }
}

impl Row {
    /// Distance along the surface to the point nearest to (x, y), no further than `most`.
    fn nearest(&self, (x, y): (f32, f32), most: f32) -> f32 {
        let (mut best, mut near) = (0.0, f32::MAX);
        for w in self.p.windows(2).filter(|w| w[1][4] > -most && w[0][4] < most) {
            let (a, b) = (w[0], w[1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let f = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
            let d2 = (a[0] + dx * f - x).powi(2) + (a[1] + dy * f - y).powi(2);
            if d2 < near {
                (best, near) = (a[4] + (b[4] - a[4]) * f, d2);
            }
        }
        best.clamp(-most, most)
    }

    /// The point `d` along the surface and its index in the profile; `idx` if there is none.
    fn origin(&self, d: f32, idx: f64) -> ((f32, f32), f64) {
        let Some(j) = self.p.windows(2).position(|w| w[0][4] <= d && w[1][4] >= d) else {
            return (self.p.first().map_or((0.0, 0.0), |p| (p[0], p[1])), idx);
        };
        let (a, b) = (self.p[j], self.p[j + 1]);
        let f = (d - a[4]) / (b[4] - a[4]).max(1e-6);
        ((a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f), (self.lo + j) as f64 + f as f64)
    }
}

impl Patch {
    pub fn new(reef: &Reef, s: &Surfer, t: f64) -> Self {
        let mut p = Patch {
            layer: Layer::default(),
            drops: vec![],
            row0: (s.pos.z / H as f64).round() as i64 - N as i64 / 2,
            rows: vec![Row::default(); N],
            old: vec![Row::default(); N],
            from: vec![0.0; N * N],
            pull: vec![0.0; N * N],
            press: vec![0.0; N * N],
            owed: 0.0,
            rng: Rng::new(3),
        };
        trace_all(reef, s, p.row0, t, &mut p.rows);
        p
    }

    /// Flat again, around where the surfer is now.
    pub fn rest(&mut self, reef: &Reef, s: &Surfer, t: f64) {
        self.row0 = (s.pos.z / H as f64).round() as i64 - N as i64 / 2;
        self.layer = Layer::default();
        self.drops.clear();
        trace_all(reef, s, self.row0, t, &mut self.rows);
    }

    /// The surfer has moved over to another wave, in the calm between the two: lay the water as it
    /// is onto the new wave, each bit where it was.
    pub fn rebase(&mut self, reef: &Reef, s: &Surfer, t: f64) {
        let row0 = (s.pos.z / H as f64).round() as i64 - N as i64 / 2;
        let by = (row0 - self.row0) as isize;
        self.row0 = row0;
        self.layer.shift_rows(by);
        std::mem::swap(&mut self.rows, &mut self.old);
        trace_all(reef, s, row0, t, &mut self.rows);
        self.from.fill(-1.0);
        for r in 0..N {
            let Some(old) = usize::try_from(r as isize + by).ok().and_then(|k| self.old.get(k)) else { continue };
            for c in 0..N {
                let d = c as f32 * H - HALF;
                let Some(w) = self.rows[r].p.windows(2).find(|w| w[0][4] <= d && w[1][4] >= d) else { continue };
                let x = w[0][0] + (w[1][0] - w[0][0]) * (d - w[0][4]) / (w[1][4] - w[0][4]).max(1e-6);
                if let Some(w) = old.p.windows(2).find(|w| w[0][0] <= x && w[1][0] >= x) {
                    self.from[r * N + c] = (w[0][4] + (w[1][4] - w[0][4]) * (x - w[0][0]) / (w[1][0] - w[0][0]).max(1e-6) + HALF) / H;
                }
            }
        }
        self.layer.carry(&self.from, 0.0);
    }

    #[cfg(test)]
    fn z(&self, r: usize) -> f64 {
        (self.row0 + r as i64) as f64 * H as f64
    }

    /// Advance to time `t` and tell the board what it feels.
    pub fn step(&mut self, reef: &Reef, s: &mut Surfer, t: f64, dt: f64) {
        // follow the board along the reef in whole cells
        let row0 = (s.pos.z / H as f64).round() as i64 - N as i64 / 2;
        let by = (row0 - self.row0) as isize;
        self.row0 = row0;
        self.layer.shift_rows(by);
        std::mem::swap(&mut self.rows, &mut self.old);
        trace_all(reef, s, row0, t, &mut self.rows);

        // where did each cell's water come from?
        for r in 0..N {
            let new = &self.rows[r];
            let prev = usize::try_from(r as isize + by).ok().and_then(|k| self.old.get(k));
            let (from, pull) = (&mut self.from[r * N..][..N], &mut self.pull[r * N..][..N]);
            let mut j = 0;
            for c in 0..N {
                let d = c as f32 * H - HALF;
                while j + 2 < new.p.len() && new.p[j + 1][4] < d {
                    j += 1;
                }
                (from[c], pull[c]) = (-1.0, G as f32);
                let (Some(a), Some(b)) = (new.p.get(j), new.p.get(j + 1)) else { continue };
                let len = (b[4] - a[4]).max(1e-4);
                let f = (d - a[4]) / len;
                if !(0.0..=1.0).contains(&f) {
                    continue;
                }
                let (tx, ty) = ((b[0] - a[0]) / len, (b[1] - a[1]) / len);
                pull[c] = (G as f32 * tx).max(1.5);
                let Some(prev) = prev else { continue };
                let k = new.lo + j;
                if k < prev.lo || k + 1 >= prev.lo + prev.p.len() {
                    continue;
                }
                let (pa, pb) = (&prev.p[k - prev.lo], &prev.p[k - prev.lo + 1]);
                let mix = |a: &[f32; 5], b: &[f32; 5], i: usize| a[i] + (b[i] - a[i]) * f;
                // this water was here one step ago; express that in the old row's distance
                let back = |i: usize| mix(a, b, i) - mix(a, b, i + 2) * dt as f32 - mix(pa, pb, i);
                from[c] = (mix(pa, pb, 4) + back(0) * tx + back(1) * ty + HALF) / H;
            }
        }
        self.layer.carry(&self.from, dt as f32);

        let hull = self.push(s);
        for _ in 0..2 {
            self.layer.step(&self.pull, &self.press, dt as f32 / 2.0);
        }
        s.water = hull.map(|h| self.feel(s, &h));
        self.spray(s, dt as f32);
        s.slam = 0.0;
        self.fly(dt as f32);
    }

    /// Lay the board's (or the falling body's) weight on the water.
    fn push(&mut self, s: &Surfer) -> Option<Hull> {
        self.press.fill(0.0);
        if let Some(f) = &s.fall {
            let (r, c, above) = self.locate(f.pos.as_vec3())?;
            if above < 0.3 && f.wet > 0.0 && f.wet < 0.8 {
                for q in 0..N * N {
                    let d2 = ((q / N) as f32 - r).powi(2) + ((q % N) as f32 - c).powi(2);
                    self.press[q] = 2600.0 * (-d2 * H * H / 0.10).exp();
                }
            }
            return None;
        }
        if s.air.is_some() {
            return None;
        }
        let row = &self.rows[N / 2];
        let j = row.p.iter().position(|p| p[4] > 0.0)?.max(1);
        let (a, b) = (row.p[j - 1], row.p[j]);
        let len = (b[4] - a[4]).max(1e-4);
        let down = DVec3::new((b[0] - a[0]) as f64 / len as f64, (b[1] - a[1]) as f64 / len as f64, 0.0);
        let (fc, fr) = (s.fwd.dot(down) as f32, s.fwd.z as f32);
        let n = fc.hypot(fr).max(0.1);
        let h = Hull {
            r: (s.pos.z / H as f64 - self.row0 as f64) as f32,
            fc: fc / n,
            fr: fr / n,
            wet: ((1.6 + 0.8 * s.weight.x) * BEAM).clamp(0.35, 1.5) as f32,
        };
        // planing pressure: greatest at the front of the wetted part, more on the buried rail
        let (half, tilt) = (BEAM as f32 / 2.0, (1.6 * s.roll.sin()) as f32);
        let planing = |along: f32, u: f32| {
            let v = (along + 0.85) / h.wet;
            if (0.0..1.0).contains(&v) { (1.0 - u * u).sqrt() * (0.25 + v).sqrt() * (1.0 + tilt * u).max(0.05) } else { 0.0 }
        };
        // a floating board rests on all of its length
        let floating = |along: f32, u: f32| (1.0 - u * u - (along / 0.95).powi(2)).max(0.0).sqrt();
        let (mut fast, mut still) = (0.0, 0.0);
        h.cells(|_, along, left| {
            let u = left / half;
            if u.abs() < 1.0 {
                fast += planing(along, u) * H * H;
                still += floating(along, u) * H * H;
            }
        });
        // at rest the hull and body displace their weight themselves; the dent in the open surface
        // is only part of it. A diver leaves the surface alone.
        let speed = crate::smoothstep(1.5, 4.0, s.speed_water);
        let weight = (MASS * s.load * G * (1.0 - 0.6 * (1.0 - speed)) * (1.0 - s.dive.x.clamp(0.0, 1.0))) as f32;
        let (fast, still) = (weight * speed as f32 / fast.max(1e-3), weight * (1.0 - speed as f32) / still.max(1e-3));
        h.cells(|q, along, left| {
            let u = left / half;
            if u.abs() < 1.0 {
                self.press[q] = planing(along, u) * fast + floating(along, u) * still;
            }
        });
        Some(h)
    }

    fn feel(&mut self, s: &Surfer, h: &Hull) -> Feel {
        let (mut fwd, mut left) = (0.0, 0.0);
        let (eta, press) = (&self.layer.eta, &self.press);
        let mut churn = vec![];
        h.cells(|q, along, across| {
            let p = press[q];
            if p > 0.0 {
                let (ec, er) = ((eta[q + 1] - eta[q - 1]) / (2.0 * H), (eta[q + N] - eta[q - N]) / (2.0 * H));
                fwd -= p * (ec * h.fc + er * h.fr) * H * H;
                left -= p * (ec * h.fr - er * h.fc) * H * H;
            }
            // white water along the rails and off the tail
            let rail = (across.abs() / (BEAM as f32 / 2.0) - 1.0).abs();
            if (-1.0..0.1).contains(&along) && rail < 0.22 || (-1.05..-0.85).contains(&along) && across.abs() < 0.16 {
                churn.push(q);
            }
        });
        let moving = crate::smoothstep(1.5, 4.5, s.speed_water);
        let work = (0.35 + s.side_force.abs() / 12.0 + 2.0 * s.slip.abs()) * s.speed_water / 8.0 * moving;
        for q in churn {
            let f = &mut self.layer.foam[q];
            *f = f.max(((0.25 + work as f32 * 0.35) * moving as f32).min(0.95));
        }
        let probe = |d: f32| self.layer.height(h.r + d * h.fr / H, (N / 2) as f32 + d * h.fc / H).0 as f64;
        Feel {
            along: (EASE * fwd as f64 / RESOLVED / MASS).clamp(-6.0, 3.0),
            across: (left as f64 / MASS).clamp(-4.0, 4.0),
            nose: probe(0.45),
            tail: 0.5 * (probe(-0.35) + probe(-0.7)),
        }
    }

    fn spray(&mut self, s: &Surfer, dt: f32) {
        let mut throw = |at: Vec3, vel: Vec3, wild: f32, big: f32| {
            if self.drops.len() < MAX_DROPS {
                let mut r = || (self.rng.f() + self.rng.f() - 1.0) as f32;
                let v = vel * (1.0 + 0.7 * r()) + Vec3::new(r(), r(), r()) * wild;
                let at = at + Vec3::new(r(), r(), r()) * 0.06;
                let size = big * (0.35 + 1.3 * (r() * r()).abs());
                self.drops.push(Drop { pos: at, vel: v, size, age: 0.0 });
            }
        };
        if let Some(f) = &s.fall {
            if f.wet > 0.0 && f.wet < 0.22 {
                // the harder the landing the bigger the splash
                let hard = (f.hit as f32 / 6.0).min(1.6);
                for _ in 0..(9000.0 * hard * dt) as usize {
                    throw(f.pos.as_vec3() + Vec3::Y * 0.15, Vec3::new(0.0, 2.2 + 2.0 * hard, 0.0) + f.vel.as_vec3() * 0.35, 1.2 + 1.8 * hard, 0.020);
                }
            }
            return;
        }
        if s.stage == crate::surfer::Stage::Prone && s.speed_water < 5.5 {
            return;
        }
        if s.slam > 1.0 {
            // the flat of the board comes down on the water: a sheet out from under both rails
            let (hit, across) = (s.slam as f32, s.normal.cross(s.fwd).as_vec3());
            for k in 0..(170.0 * hit) as usize {
                let (rail, along) = (if k % 2 == 0 { 1.0 } else { -1.0 }, ((k * 7) % 20) as f32 / 20.0 * 1.5 - 0.9);
                let out = across * rail;
                throw(s.pos.as_vec3() + s.fwd.as_vec3() * along + out * 0.22, s.vel.as_vec3() * 0.45 + out * (0.7 + 0.35 * hit) + Vec3::Y * (0.8 + 0.42 * hit), 0.9, 0.016);
            }
        }
        if s.air.is_some() {
            // what still runs off the tail
            if s.air.is_some_and(|a| a.age < 0.35) {
                for _ in 0..(420.0 * dt) as usize + 1 {
                    throw(s.pos.as_vec3() - s.fwd.as_vec3() * 0.8, s.vel.as_vec3() * 0.8, 0.8, 0.012);
                }
            }
            return;
        }
        let work = (((s.side_force.abs() - 3.0) / 11.0).max(0.0) + 4.0 * (s.slip.abs() - 0.10).max(0.0)) * s.speed_water / 9.0;
        self.owed = (self.owed + (160.0 + 7000.0 * work.min(1.3) as f32) * dt).min(400.0);
        let side = s.normal.cross(s.fwd).as_vec3(); // toward the beach
        let lean = (s.roll as f32).signum();
        let (fwd, up, vel) = (s.fwd.as_vec3(), s.normal.as_vec3(), s.vel.as_vec3());
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            let back = -0.25 - 0.6 * self.rng.f() as f32;
            let at = s.pos.as_vec3() + fwd * back + side * lean * 0.20 + up * 0.02;
            // the buried rail throws a sheet out behind and away from the turn
            let push = 1.0 + 1.6 * work.min(1.2) as f32;
            let v = vel * 0.30 - side * lean * 1.5 * push + up * 2.7 * push;
            let (rng, drops) = (&mut self.rng, &mut self.drops);
            if drops.len() < MAX_DROPS {
                let mut r = || (rng.f() + rng.f() - 1.0) as f32;
                let v = v * (0.75 + 0.6 * r()) + Vec3::new(r(), r(), r()) * 1.3;
                let at = at + Vec3::new(r(), r(), r()) * 0.05;
                drops.push(Drop { pos: at, vel: v, size: 0.004 + 0.016 * (r() * r()).abs().sqrt(), age: 0.0 });
            }
        }
    }

    /// Droplets fall through the air and land on whatever water is below them.
    fn fly(&mut self, dt: f32) {
        let mut drops = std::mem::take(&mut self.drops);
        drops.retain_mut(|d| {
            let was = d.pos;
            d.age += dt;
            d.vel.y -= G as f32 * dt;
            // small drops are slowed by the air much faster than large ones
            d.vel *= 1.0 - (0.012 / d.size * d.vel.length() * 0.10 * dt).min(0.5);
            d.pos += d.vel * dt;
            let r = d.pos.z / H - self.row0 as f32;
            if !(1.0..(N - 2) as f32).contains(&r) {
                return d.age < 1.5 && d.pos.y > -0.5;
            }
            for p in self.rows[r as usize].p.windows(2) {
                let (a, b) = (p[0], p[1]);
                if (a[0] - d.pos.x) * (b[0] - d.pos.x) > 0.0 {
                    continue;
                }
                let f = (d.pos.x - a[0]) / if b[0] == a[0] { 1.0 } else { b[0] - a[0] };
                let y = a[1] + (b[1] - a[1]) * f;
                if was.y + 0.15 >= y && d.pos.y < y && d.age > 0.08 {
                    let c = ((a[4] + (b[4] - a[4]) * f + HALF) / H) as isize;
                    if (1..N as isize - 1).contains(&c) {
                        let q = r as usize * N + c as usize;
                        self.layer.foam[q] = (self.layer.foam[q] + d.size * 10.0).min(1.2);
                        // a small dent: momentum of the drop spread over the cell
                        self.layer.phi[q] += d.vel.y * d.size.powi(3) * 0.5 / (H * H) * 4.0;
                    }
                    return false;
                }
            }
            d.age < 2.5 && d.pos.y > -1.0
        });
        self.drops = drops;
    }

    /// Row, column and height above the surface of a point near the patch.
    fn locate(&self, p: Vec3) -> Option<(f32, f32, f32)> {
        let r = p.z / H - self.row0 as f32;
        let row = self.rows.get(r as usize)?;
        let near = row.p.iter().min_by(|a, b| (a[0] - p.x).hypot(a[1] - p.y).total_cmp(&(b[0] - p.x).hypot(b[1] - p.y)))?;
        Some((r, (near[4] + HALF) / H, p.y - near[1]))
    }

    /// Whether the library's points lie too far apart here to carry the live water, which then needs
    /// a mesh of its own, and reach across all of it.
    pub fn wide(&self) -> bool {
        let mid = &self.rows[N / 2].p;
        let gap = mid.windows(2).find(|w| w[1][4] > 0.0).map_or(0.0, |w| w[1][4] - w[0][4]);
        gap > 2.5 * H && self.rows.iter().all(|r| r.p.first().is_some_and(|p| p[4] <= -HALF) && r.p.last().is_some_and(|p| p[4] >= HALF))
    }

    /// For the renderer: per row, the first profile index and then each point's column; `PAST`
    /// after the last point.
    pub fn arc(&self, out: &mut Vec<f32>) {
        out.clear();
        out.resize(N * SPAN, PAST);
        for (r, row) in self.rows.iter().enumerate() {
            let o = &mut out[r * SPAN..][..SPAN];
            o[0] = row.lo as f32;
            for (o, p) in o[1..].iter_mut().zip(&row.p) {
                *o = (p[4] + HALF) / H;
            }
        }
    }
}

/// The board's place on the grid.
struct Hull {
    r: f32,
    /// Forward direction in (column, row).
    fc: f32,
    fr: f32,
    /// Wetted length, m.
    wet: f32,
}
impl Hull {
    /// Visit cells near the hull with their distance ahead of its middle and to its left.
    fn cells(&self, mut f: impl FnMut(usize, f32, f32)) {
        const R: isize = 17;
        for dr in -R..=R {
            for dc in -R..=R {
                let r = self.r.round() as isize + dr;
                let c = (N / 2) as isize + dc;
                let (y, x) = ((r as f32 - self.r) * H, dc as f32 * H);
                if !(1..N as isize - 1).contains(&r) {
                    continue;
                }
                f(r as usize * N + c as usize, x * self.fc + y * self.fr, x * self.fr - y * self.fc);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{spectrum::Arrival, surfer::Surfer};

    fn ride() -> (Reef, Surfer, Patch, f64) {
        let reef = Reef::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"));
        let w = reef.make_wave(&Arrival { t: 0.0, h: 2.6, period: 14.0, p: 0.01 });
        let s = Surfer::take_off(&reef, w, w.t);
        let p = Patch::new(&reef, &s, w.t);
        (reef, s, p, w.t)
    }

    /// The fast slice used by the live water is the same surface the board rides.
    #[test]
    fn slice_matches_profile() {
        let (reef, s, _, t) = ride();
        for k in 0..60 {
            let (z, t) = (k as f64 * 7.0 - 120.0, t + k as f64 * 0.6 - 12.0);
            let f = reef.slice(&s.wave, z, t);
            for i in (0..reef.n - 1).step_by(37) {
                let (a, b) = (f(i), reef.profile(&s.wave, i as f64, z, t));
                assert!((a[0] as f64 - b.x).abs() < 0.01 && (a[1] as f64 - b.y).abs() < 0.002 && (a[2] as f64 - b.u).abs() < 0.01, "{a:?} {b:?}");
            }
        }
    }

    /// A mark on the water must travel with the water, not with the grid.
    #[test]
    fn wake_travels_with_the_water() {
        let (reef, mut s, mut p, mut t) = ride();
        let dt = 1.0 / 60.0;
        for _ in 0..60 {
            s.step(&reef, t, dt, None);
            t += dt;
            p.step(&reef, &mut s, t, dt);
        }
        // drop a dot of foam 1.4 m down the face, behind the board, and follow it by hand
        let (r, c) = (N / 2 - 25, N / 2 + 20);
        p.layer.foam.fill(0.0);
        for q in 0..N * N {
            let d2 = ((q / N) as f32 - r as f32).powi(2) + ((q % N) as f32 - c as f32).powi(2);
            p.layer.foam[q] = (-d2 / 8.0).exp();
        }
        let z = p.z(r);
        let row = &p.rows[r].p;
        let j = row.iter().position(|q| (q[4] + HALF) / H > c as f32).unwrap();
        let mut idx = (p.rows[r].lo + j) as f64;
        let mut at = DVec3::new(row[j][0] as f64, row[j][1] as f64, z);
        for _ in 0..20 {
            s.step(&reef, t, dt, None);
            t += dt;
            p.step(&reef, &mut s, t, dt);
            let v = reef.profile(&s.wave, idx, z, t);
            at += DVec3::new(v.u, v.v, 0.0) * dt;
            idx = Surfer::project(&reef, &s.wave, idx, at, t);
        }
        let (r, c, _) = p.locate(at.as_vec3()).unwrap();
        let row = &p.layer.foam[r.round() as usize * N..][..N];
        let peak = (0..N).filter(|k| (*k as f32 - c).abs() < 14.0).max_by(|a, b| row[*a].total_cmp(&row[*b])).unwrap();
        println!("foam peak at column {peak}, followed water at {c:.1}, strength {:.2}", row[peak]);
        assert!((peak as f32 - c).abs() < 3.0 && row[peak] > 0.4);
    }

    /// Sitting still, the board presses the water down under itself and nowhere else.
    #[test]
    fn a_resting_board_makes_a_board_shaped_dent() {
        let mut s = crate::surf::Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), 3, 11);
        s.skip();
        for _ in 0..40 {
            s.advance(1.0 / 60.0, None);
        }
        let e = &s.water.layer.eta;
        let (q, deepest) = e.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).unwrap();
        let away = ((q / N) as f32 - (N / 2) as f32).hypot((q % N) as f32 - (N / 2) as f32) * H;
        println!("deepest {deepest:.3} m, {away:.2} m from the middle of the board");
        assert!(away < 0.7 && (-0.14..-0.02).contains(deepest));
    }

    /// The rows line up square to the reef, or everything drawn on the water is sheared.
    #[test]
    fn grid_is_square_in_calm_water() {
        let (reef, mut s, _, t) = ride();
        for (back, x) in [(-9.0, 60.0), (6.0, 90.0), (12.0, 110.0)] {
            s.pos = DVec3::new(x, 0.0, 20.0);
            let near = (0..reef.n).min_by(|a, b| (reef.profile(&s.wave, *a as f64, 20.0, t + back).x - x).abs().total_cmp(&(reef.profile(&s.wave, *b as f64, 20.0, t + back).x - x).abs())).unwrap();
            s.idx = near as f64;
            let p = Patch::new(&reef, &s, t + back);
            let mid = |r: usize| p.rows[r].origin(0.0, 0.0).0.0;
            let off = (0..N).map(|r| (mid(r) - mid(N / 2)).abs()).fold(0.0, f32::max);
            println!("{back} s, x {x}: rows off by {off:.2} m");
            assert!(off < 0.5);
        }
    }

    #[test]
    fn step_cost() {
        let (reef, mut s, mut p, mut t) = ride();
        let start = std::time::Instant::now();
        for _ in 0..240 {
            s.step(&reef, t, 1.0 / 60.0, None);
            t += 1.0 / 60.0;
            p.step(&reef, &mut s, t, 1.0 / 60.0);
        }
        println!("live water: {:.2} ms per frame, {} droplets", start.elapsed().as_secs_f64() / 0.24, p.drops.len());
    }
}
