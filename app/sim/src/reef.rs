//! The reef and the library of solved breaking waves.
//!
//! The reef edge is the curve x = edge(z). Each slice along it plays the 2D solution with a
//! delay, so where a wave breaks, and how fast it peels, follows from reef shape and swell
//! direction. The water shader mirrors `profile`.
use crate::{G, smoothstep, spectrum::Arrival};
use serde::Deserialize;
use std::path::Path;

/// Depth at the foot of the reef, m (the solver's length unit).
pub const D: f64 = 6.0;
/// Solver x of the foot of the reef slope.
const TOE: f64 = 14.0;
/// The reef bends away into the pass here.
pub const RIDE_END: f64 = 255.0;
pub const Z0: f64 = -2600.0;
pub const NZ: usize = 8192;
pub const DZ: f64 = 5200.0 / NZ as f64;

#[derive(Deserialize)]
pub struct Layer {
    pub h: f64,
    pub land: f64,
    pub c: f64,
    pub c0: f64,
    pub crest_y: f64,
    pub crest_x: f64,
    pub tip_x: f64,
    /// First row that has droplet tracks.
    pub tracks_from: f64,
}

#[derive(Deserialize)]
struct Meta {
    n: usize,
    rows: usize,
    vert: f64,
    dt: f64,
    tracks: usize,
    segments: usize,
    segment_rows: usize,
    layers: Vec<Layer>,
}

pub struct Reef {
    pub n: usize,
    pub rows: usize,
    pub vert: f64,
    pub dt: f64,
    pub layers: Vec<Layer>,
    /// x, y, u, v per point; label, foam per point; crest x per row.
    pub a: Vec<[f32; 4]>,
    pub b: Vec<[f32; 2]>,
    pub crest: Vec<f32>,
    /// Droplets thrown up by the break: packed x, y, visibility per (layer, segment,
    /// row, track). Each segment has its own droplets and one more row than it covers.
    pub tracks: Vec<u32>,
    pub track_count: usize,
    pub segments: usize,
    pub segment_rows: usize,
    pub edge_x: Vec<f32>,
    pub tunit: f64,
    pub vunit: f64,
}

/// A wave from the spectrum matched to the library.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub layer: usize,
    /// Froude scale applied to the library wave.
    pub s: f64,
    /// Time the front goes vertical at z = 0.
    pub t: f64,
    /// Along-reef slowness, s/m.
    pub p: f64,
    /// Speed before / after the table.
    pub c0: f64,
    pub c1: f64,
    pub breaks: bool,
    pub row_max: f64,
    /// Extra height factor (small swells that never break).
    pub y: f64,
    pub h: f64,
    pub period: f64,
    pub crest_h: f64,
}

/// Surface point: position and water velocity in the slice plane.
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub u: f64,
    pub v: f64,
}

fn read<T: bytemuck::AnyBitPattern + Copy>(p: &Path) -> Vec<T> {
    let raw = std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    raw.chunks_exact(size_of::<T>()).map(bytemuck::pod_read_unaligned).collect()
}

/// Where waves first stand up: the reef juts out furthest here, so they peel away both ways.
pub const PEAK: f64 = -82.0;

/// Slope of the reef edge: 1.0 is a 45 degree peel for a wave arriving square-on, more is a
/// slower peel. From the peak a steep ledge gives time to take off; then the wall runs.
fn edge_slope(z: f64) -> f64 {
    let along = 1.0 - smoothstep(420.0, 600.0, z);
    let sections = 1.0 + 0.15 * (z / 14.0).cos() + 0.10 * (z / 37.0 + 1.0).cos();
    let pass_bend = 3.2 * smoothstep(235.0, 330.0, z) * (1.0 - smoothstep(420.0, 520.0, z));
    let wall = sections * along + pass_bend;
    let ledge = 1.6;
    let far_side = -1.1 * smoothstep(-460.0, -300.0, z);
    if z >= 0.0 {
        wall
    } else {
        let right = ledge + (wall - ledge) * smoothstep(-14.0, 0.0, z);
        far_side + (right - far_side) * smoothstep(PEAK - 9.0, PEAK + 7.0, z)
    }
}

impl Reef {
    pub fn load(dir: &Path) -> Self {
        let m: Meta = serde_json::from_slice(&std::fs::read(dir.join("lib.json")).expect("lib.json")).expect("lib.json");
        let mut x = 0.0;
        let mut edge: Vec<f64> = (0..NZ)
            .map(|i| {
                let here = x;
                x += edge_slope(Z0 + i as f64 * DZ) * DZ;
                here
            })
            .collect();
        let f = -Z0 / DZ;
        let i = f as usize;
        let mid = edge[i] + (edge[i + 1] - edge[i]) * (f - i as f64);
        edge.iter_mut().for_each(|e| *e -= mid);
        let r = Reef {
            n: m.n,
            rows: m.rows,
            vert: m.vert,
            dt: m.dt,
            layers: m.layers,
            a: read(&dir.join("lib_a.bin")),
            b: read(&dir.join("lib_b.bin")),
            crest: read(&dir.join("lib_c.bin")),
            tracks: read(&dir.join("lib_t.bin")),
            track_count: m.tracks,
            segments: m.segments,
            segment_rows: m.segment_rows,
            edge_x: edge.into_iter().map(|e| e as f32).collect(),
            tunit: (D / G).sqrt(),
            vunit: (D * G).sqrt(),
        };
        assert_eq!(r.a.len(), r.n * r.rows * r.layers.len(), "wave library size");
        r
    }

    pub fn edge(&self, z: f64) -> f64 {
        let f = ((z - Z0) / DZ).clamp(0.0, NZ as f64 - 1.001);
        let i = f as usize;
        let (a, b) = (self.edge_x[i] as f64, self.edge_x[i + 1] as f64);
        a + (b - a) * (f - i as f64)
    }

    /// Turn one arrival (crest over the reef foot at `d.t`) into a library wave.
    pub fn make_wave(&self, d: &Arrival) -> Wave {
        let h0 = (d.h / D).min(0.76);
        let off = |l: &Layer| (h0 / l.h).ln().abs();
        let layer = (0..self.layers.len()).min_by(|&a, &b| off(&self.layers[a]).total_cmp(&off(&self.layers[b]))).unwrap();
        let l = &self.layers[layer];
        let s = (h0 / l.h).clamp(0.80, 1.12);
        let breaks = h0 >= 0.27; // smaller swells roll over the reef intact
        let y = if breaks { 1.0 } else { h0 / (l.h * s) };
        let c0 = l.c0 * self.vunit * s.sqrt();
        Wave {
            layer,
            s,
            t: d.t + (l.crest_x - TOE) * D / c0,
            p: d.p.clamp(-0.05, 0.05),
            c0,
            c1: if breaks { l.c * self.vunit * s.sqrt() } else { c0 },
            breaks,
            row_max: if breaks { self.rows as f64 - 1.001 } else { self.vert - 40.0 },
            y,
            h: d.h,
            period: d.period,
            crest_h: l.crest_y * D * s * y,
        }
    }

    pub fn delay(&self, w: &Wave, z: f64) -> f64 {
        self.edge(z) / w.c0 + w.p * z
    }
    pub fn row_at(&self, w: &Wave, z: f64, t: f64) -> f64 {
        let row = self.vert + (t - w.t - self.delay(w, z)) / (self.tunit * w.s.sqrt() * self.dt);
        // broken water is ragged along the crest: stations run a little early or late
        let land = self.layers[w.layer].land;
        let rag = 2.6 * (z * 1.9).sin() + 1.6 * (z * 4.3 + 1.0).sin() + 2.2 * (z * 0.83 + 2.0).sin();
        row + rag * smoothstep(land, land + 24.0, row)
    }
    /// Seconds between the front going vertical and the lip landing.
    pub fn lip_time(&self, w: &Wave) -> f64 {
        (self.layers[w.layer].land - self.vert) * self.dt * self.tunit * w.s.sqrt()
    }

    /// Along-reef position where this wave is just going vertical, on the side being surfed.
    /// Stays at the peak until the wave gets there.
    pub fn pocket_z(&self, w: &Wave, t: f64) -> f64 {
        let (mut lo, mut hi) = (PEAK, 900.0);
        for _ in 0..26 {
            let m = 0.5 * (lo + hi);
            if w.t + self.delay(w, m) < t { lo = m } else { hi = m }
        }
        0.5 * (lo + hi)
    }

    /// Library x -> world x relative to the reef edge.
    fn wx(&self, w: &Wave, x: f64, row: f64, r: f64) -> f64 {
        let xr = self.layers[w.layer].crest_x;
        (x - xr) * D * w.s + xr * D + (row - r) * self.dt * self.tunit * w.s.sqrt() * if row < r { w.c0 } else { w.c1 }
    }

    /// Surface point `i` (fractional index along the profile) of wave `w` at station `z`.
    pub fn profile(&self, w: &Wave, i: f64, z: f64, t: f64) -> Point {
        let row = self.row_at(w, z, t);
        let r = row.clamp(0.0, w.row_max);
        let i = i.clamp(0.0, self.n as f64 - 1.001);
        let (i0, r0) = (i as usize, r as usize);
        let (fi, fr) = (i - i0 as f64, r - r0 as f64);
        let k = (w.layer * self.rows + r0) * self.n + i0;
        let q: [f64; 4] = std::array::from_fn(|c| {
            let v = |k: usize| self.a[k][c] as f64;
            let near = v(k) + (v(k + 1) - v(k)) * fi;
            let far = v(k + self.n) + (v(k + self.n + 1) - v(k + self.n)) * fi;
            near + (far - near) * fr
        });
        let v = self.vunit * w.s.sqrt() * w.y;
        Point { x: self.wx(w, q[0], row, r) + self.edge(z), y: q[1] * D * w.s * w.y, u: q[2] * v, v: q[3] * v }
    }

    /// Fast access to the table points of one slice: call the result with an index.
    pub fn slice(&self, w: &Wave, z: f64, t: f64) -> impl Fn(usize) -> [f32; 4] {
        let row = self.row_at(w, z, t);
        let r = row.clamp(0.0, w.row_max);
        let (r0, fr) = (r as usize, r.fract() as f32);
        let k = (w.layer * self.rows + r0) * self.n;
        let (now, next) = (&self.a[k..k + self.n], &self.a[k + self.n..k + 2 * self.n]);
        let scale = (D * w.s) as f32;
        let shift = (self.wx(w, 0.0, row, r) + self.edge(z)) as f32;
        let (high, v) = (scale * w.y as f32, (self.vunit * w.s.sqrt() * w.y) as f32);
        move |i| {
            let q: [f32; 4] = std::array::from_fn(|c| now[i][c] + (next[i][c] - now[i][c]) * fr);
            [q[0] * scale + shift, q[1] * high, q[2] * v, q[3] * v]
        }
    }

    /// 0 while the wave is whole or throwing at station z, 1 once its lip has come down.
    pub fn broken(&self, w: &Wave, z: f64, t: f64) -> f64 {
        let land = self.layers[w.layer].land;
        if w.breaks { smoothstep(land + 6.0, land + 22.0, self.row_at(w, z, t)) } else { 0.0 }
    }

    pub fn foam(&self, w: &Wave, i: f64, z: f64, t: f64) -> f64 {
        let r = self.row_at(w, z, t).clamp(0.0, w.row_max) as usize;
        self.b[(w.layer * self.rows + r) * self.n + i.clamp(0.0, self.n as f64 - 1.0) as usize][1] as f64
    }

    /// Height of the topmost water surface of wave `w` above (x, z).
    pub fn height(&self, w: &Wave, x: f64, z: f64, t: f64) -> f64 {
        let (mut top, mut last) = (f64::MIN, self.profile(w, 0.0, z, t));
        for i in 1..self.n {
            let p = self.profile(w, i as f64, z, t);
            if (last.x - x) * (p.x - x) <= 0.0 {
                let f = if p.x == last.x { 0.0 } else { (x - last.x) / (p.x - last.x) };
                top = top.max(last.y + (p.y - last.y) * f);
            }
            last = p;
        }
        if top == f64::MIN { 0.0 } else { top }
    }

    /// x of the crest of wave `w` at station z.
    pub fn crest_x(&self, w: &Wave, z: f64, t: f64) -> f64 {
        let row = self.row_at(w, z, t);
        let r = row.clamp(0.0, w.row_max);
        let k = w.layer * self.rows + r as usize;
        let (a, b) = (self.crest[k] as f64, self.crest[k + 1] as f64);
        self.wx(w, a + (b - a) * r.fract(), row, r) + self.edge(z)
    }

    /// Profile index of the topmost water surface at (x, z).
    pub fn index_at(&self, w: &Wave, x: f64, z: f64, t: f64) -> f64 {
        let f = self.slice(w, z, t);
        let (mut best, mut top, mut a) = (0.0, f32::MIN, f(0));
        for i in 1..self.n {
            let b = f(i);
            if (a[0] as f64 - x) * (b[0] as f64 - x) <= 0.0 {
                let k = if a[0] == b[0] { 0.0 } else { (x as f32 - a[0]) / (b[0] - a[0]) };
                let y = a[1] + (b[1] - a[1]) * k;
                if y > top {
                    (top, best) = (y, i as f64 - 1.0 + k as f64);
                }
            }
            a = b;
        }
        best
    }

    /// Where along x wave `w` first goes vertical at station z, and when.
    pub fn break_point(&self, w: &Wave, z: f64) -> (f64, f64) {
        (self.layers[w.layer].crest_x * D + self.edge(z), w.t + self.delay(w, z))
    }

    /// Where the lip touches down at station z.
    pub fn lip_x(&self, w: &Wave, z: f64) -> f64 {
        self.wx(w, self.layers[w.layer].tip_x, 0.0, 0.0) + self.edge(z)
    }

    /// Centre of the hollow at station z while the wave is throwing: (x, y, half-width).
    pub fn tube(&self, w: &Wave, z: f64, t: f64) -> (f64, f64, f64) {
        let at = |i: usize| self.profile(w, i as f64, z, t);
        let ic = (0..self.n).step_by(2).max_by(|&a, &b| at(a).y.total_cmp(&at(b).y)).unwrap();
        let mut it = ic;
        while it < self.n - 2 && at(it + 1).x >= at(it).x {
            it += 1;
        }
        let tip = at(it);
        let wall = (it..(it + 200).min(self.n - 1)).map(at).min_by(|a, b| a.x.total_cmp(&b.x)).unwrap_or(tip);
        (0.5 * (wall.x + tip.x), wall.y, 0.5 * (tip.x - wall.x))
    }
}
