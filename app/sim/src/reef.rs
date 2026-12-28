//! The reef and the library of solved breaking waves.
//!
//! The reef edge is the curve x = edge(z). Each slice along it plays the 2D solution with a
//! delay, so where a wave breaks, and how fast it peels, follows from reef shape and swell
//! direction. The water shader mirrors `profile`.
use crate::{G, smoothstep, spectrum::Arrival};
use glam::DVec3;
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Depth at the foot of the reef, m (the solver's length unit).
pub const D: f64 = 6.0;
pub const Z0: f64 = -2600.0;
pub const NZ: usize = 8192;
pub const DZ: f64 = 5200.0 / NZ as f64;

/// What makes one reef different from another.
pub struct Break {
    pub name: &'static str,
    /// Folder of the wave library solved for its slope (solver/bake.sh).
    pub lib: &'static str,
    /// (z, slope of the edge) along the ride. Empty: the coral reef of `edge_slope`.
    pub wall: &'static [(f64, f64)],
    /// How uneven the wall is, as a share of the coral reef's sections.
    pub sections: f64,
    /// The ride to the right ends here: the pass, a harbour, the end of the shelf.
    pub ride_end: f64,
    /// The ride to the left ends here, before the reef straightens and the rest comes down at once.
    pub left_end: f64,
    /// How far off the deep contours the swell comes for which `wall` was worked out, deg.
    pub off: f64,
    /// (z, x) of the waterline, where it was taken from a map; x from the line where waves break.
    pub shore: &'static [(f64, f64)],
}

/// Depth over the reef flat, as a share of `D`.
const FLAT: f64 = 0.35;
/// Steepest wave the foot of the reef lets by, as a share of `D`; a higher one has broken further out.
const FULL: f64 = 0.76;
/// The highest wave there is, m from trough to crest. Beyond, one reef is not enough to describe the sea.
pub const HIGHEST: f64 = 9.0;

/// Where waves break, metres shoreward of the edge line, for a middling wave.
pub const BREAKS_AT: f64 = 135.0;

/// Metres of water left between a surfer and the beach.
const KEEP_OFF: f64 = 25.0;
/// How far beyond the breaking waves, and beyond either end of the ride, one can paddle.
const OUT_TO_SEA: f64 = 130.0;
pub const PAST_THE_END: f64 = 70.0;

pub static CORAL: Break = Break { name: "coral ledge", lib: "", wall: &[], sections: 1.0, ride_end: 255.0, left_end: LEFT_END, off: 0.0, shore: &[] };

// The two Icelandic reefs. A 12 s swell from 200 degrees was marched over EMODnet's depths (about
// 50 x 115 m cells, so nothing smaller is real) and timed along the 4 m contour; the slopes give
// the same peel. Waterlines are OpenStreetMap's, smoothed.
/// Thorlakshofn: the swell wraps along a point of round boulders, evenly, all the way to the harbour.
pub static BOULDERS: Break = Break {
    name: "boulder point",
    lib: "boulders",
    wall: &[(38.0, 0.89), (112.0, 1.12), (185.0, 1.03), (259.0, 1.32), (332.0, 1.22), (403.0, 1.10)],
    sections: 0.2,
    ride_end: 340.0,
    left_end: LEFT_END,
    off: 70.0,
    shore: &[(-2600.0, 2600.0), (-1600.0, 1500.0), (-1000.0, 800.0), (-700.0, 440.0), (-400.0, 170.0), (-200.0, 115.0), (0.0, 110.0), (100.0, 110.0), (200.0, 180.0), (300.0, 339.0), (400.0, 420.0), (600.0, 560.0), (1000.0, 560.0), (1250.0, 850.0), (1500.0, 1150.0), (1800.0, 1300.0), (2200.0, 1170.0), (2600.0, 941.0)],
};
/// Hopsnes at Grindavik: a lava shelf with deep water close in. It closes out across the tip; the ride is
/// round the south-east corner, fast at first.
pub static LAVA: Break = Break {
    name: "lava shelf",
    lib: "lava",
    wall: &[(20.0, 0.77), (115.0, 0.97), (195.0, 0.99), (270.0, 1.0)],
    sections: 1.0,
    ride_end: 230.0,
    left_end: LEFT_END,
    off: 45.0,
    shore: &[(-2600.0, 2100.0), (-1500.0, 1900.0), (-1200.0, 1600.0), (-1000.0, 1000.0), (-800.0, 427.0), (-600.0, 233.0), (-400.0, 150.0), (-200.0, 140.0), (0.0, 165.0), (100.0, 250.0), (200.0, 420.0), (350.0, 800.0), (500.0, 1150.0), (700.0, 1250.0), (1100.0, 1010.0), (1500.0, 1250.0), (2000.0, 1450.0), (2600.0, 1550.0)],
};

/// The reef a measured swell belongs to.
pub fn of_station(station: &str) -> &'static Break {
    match station {
        "thorlakshofn" => &BOULDERS,
        "grindavik" => &LAVA,
        _ => &CORAL,
    }
}

fn along(t: &[(f64, f64)], z: f64) -> f64 {
    let i = t.partition_point(|p| p.0 <= z).clamp(1, t.len() - 1);
    let (a, b) = (t[i - 1], t[i]);
    a.1 + (b.1 - a.1) * ((z - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
}

impl Break {
    /// Where the ride on this side of the peak ends.
    pub fn end(&self, side: f64) -> f64 {
        if side < 0.0 { self.left_end } else { self.ride_end }
    }

    fn slope(&self, z: f64) -> f64 {
        if self.wall.is_empty() {
            return edge_slope(z);
        }
        // away from the ride the edge keeps to the shore
        let tail = ((along(self.shore, z + 70.0) - along(self.shore, z - 70.0)) / 140.0).clamp(-1.0, 1.0);
        let wall = along(self.wall, z) + self.sections * (0.15 * (z / 14.0).cos() + 0.10 * (z / 37.0 + 1.0).cos());
        if z >= 0.0 {
            return wall + (tail - wall) * smoothstep(self.ride_end + 40.0, self.ride_end + 160.0, z);
        }
        let ledge = 1.6;
        let far_side = far_slope(z, self.sections, tail);
        let right = ledge + (wall - ledge) * smoothstep(-14.0, 0.0, z);
        far_side + (right - far_side) * smoothstep(PEAK - 9.0, PEAK + 7.0, z)
    }

    /// x of the edge at every `DZ` from `Z0`. See `Reef::shape`.
    fn outline(&self, peel: f64) -> Vec<f32> {
        let end = self.ride_end;
        let ridden = |z: f64| (1.0 - smoothstep(end - 20.0, end + 40.0, z)) * smoothstep(self.left_end - 60.0, self.left_end + 20.0, z);
        let slant = |z: f64| self.slope(z) * (1.0 + (peel - 1.0) * ridden(z));
        let mut x = 0.0;
        let edge: Vec<f64> = (0..NZ)
            .map(|i| {
                let here = x;
                x += slant(Z0 + i as f64 * DZ) * DZ;
                here
            })
            .collect();
        let f = -Z0 / DZ;
        let i = f as usize;
        let mid = edge[i] + (edge[i + 1] - edge[i]) * (f - i as f64);
        edge.into_iter().map(|e| (e - mid) as f32).collect()
    }

    /// x of the mapped waterline at every `DZ` from `Z0`; it leaves the waves some room.
    pub fn waterline(&self) -> Vec<f32> {
        let raw: Vec<f64> = self.outline(1.0).into_iter().enumerate().map(|(i, e)| (BREAKS_AT + along(self.shore, Z0 + i as f64 * DZ)).max(e as f64 + BREAKS_AT + 75.0)).collect();
        // round off the corners of the table
        let mut sum = vec![0.0];
        raw.iter().for_each(|v| sum.push(sum[sum.len() - 1] + v));
        (0..NZ).map(|i| (i.saturating_sub(60), (i + 61).min(NZ))).map(|(a, b)| ((sum[b] - sum[a]) / (b - a) as f64) as f32).collect()
    }
}

fn coral_toe() -> f64 {
    14.0
}
fn coral_ramp() -> f64 {
    0.125
}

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
    /// Where the slope starts, in depths, and how steep it is.
    #[serde(default = "coral_toe")]
    toe: f64,
    #[serde(default = "coral_ramp")]
    slope: f64,
}

pub struct Reef {
    pub kind: &'static Break,
    pub toe: f64,
    pub slope: f64,
    dir: PathBuf,
    pub n: usize,
    pub rows: usize,
    pub vert: f64,
    pub dt: f64,
    pub layers: Vec<Layer>,
    /// x, y, u, v per point; label, foam per point; crest x per row.
    pub a: Vec<[f32; 4]>,
    pub b: Vec<[f32; 2]>,
    pub crest: Vec<f32>,
    /// `steady_crest`, for the renderer.
    pub steady: Vec<f32>,
    /// Droplets thrown up by the break: packed x, y, visibility per (layer, segment,
    /// row, track). Each segment has its own droplets and one more row than it covers.
    pub tracks: Vec<u32>,
    pub track_count: usize,
    pub segments: usize,
    pub segment_rows: usize,
    pub edge_x: Vec<f32>,
    /// The mapped waterline, where there is one.
    beach: Vec<f32>,
    /// Goes up whenever the reef changes shape, so the renderer knows.
    pub shaped: u32,
    pub tunit: f64,
    pub vunit: f64,
}

/// A wave from the spectrum matched to the library.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub layer: usize,
    /// Froude scale applied to the library wave.
    pub s: f64,
    /// How many times higher than a wave that fits the reef as it was solved, at least 1.
    pub grown: f64,
    /// Where the front goes vertical, m shoreward of the reef edge.
    pub at: f64,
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

/// A side of the peak, by the way its waves peel: a right runs toward +z, a left toward -z. Named as surfers do,
/// looking at the beach.
pub const RIGHT: f64 = 1.0;
pub const LEFT: f64 = -1.0;
/// The side on which station `z` lies.
pub fn side_of(z: f64) -> f64 {
    if z < PEAK { LEFT } else { RIGHT }
}
/// Station `z` of the right, or for a left the one as far from the peak on the other side.
pub fn mirrored(z: f64, side: f64) -> f64 {
    if side < 0.0 { 2.0 * PEAK - z } else { z }
}

const LEFT_END: f64 = -300.0;
/// Slope of the edge on the far side of the peak, where waves peel to the left: a ledge to take off from, then the
/// wall, until it eases into what lies beyond, `tail`.
fn far_slope(z: f64, sections: f64, tail: f64) -> f64 {
    // the right in a mirror; a little slower, as the usual swell runs against it
    let (ledge, m) = (1.6, mirrored(z, LEFT));
    let wall = 1.1 + sections * (0.15 * (m / 14.0).cos() + 0.10 * (m / 37.0 + 1.0).cos());
    let left = ledge + (wall - ledge) * smoothstep(-14.0, 0.0, m);
    tail - (left + tail) * smoothstep(-460.0, -300.0, z)
}

/// Slope of the reef edge: 1.0 is a 45 degree peel for a wave arriving square-on, more is a
/// slower peel. From the peak a steep ledge gives time to take off; then the wall runs.
fn edge_slope(z: f64) -> f64 {
    let along = 1.0 - smoothstep(420.0, 600.0, z);
    let sections = 1.0 + 0.15 * (z / 14.0).cos() + 0.10 * (z / 37.0 + 1.0).cos();
    let pass_bend = 3.2 * smoothstep(235.0, 330.0, z) * (1.0 - smoothstep(420.0, 520.0, z));
    let wall = sections * along + pass_bend;
    let ledge = 1.6;
    let far_side = far_slope(z, 1.0, 0.0);
    if z >= 0.0 {
        wall
    } else {
        let right = ledge + (wall - ledge) * smoothstep(-14.0, 0.0, z);
        far_side + (right - far_side) * smoothstep(PEAK - 9.0, PEAK + 7.0, z)
    }
}

impl Reef {
    pub fn load(dir: &Path) -> Self {
        Self::load_kind(dir, &CORAL)
    }

    pub fn load_kind(root: &Path, kind: &'static Break) -> Self {
        let dir = &root.join(kind.lib);
        let m: Meta = serde_json::from_slice(&std::fs::read(dir.join("lib.json")).expect("lib.json")).expect("lib.json");
        let mut r = Reef {
            kind,
            toe: m.toe,
            slope: m.slope,
            dir: root.to_path_buf(),
            n: m.n,
            rows: m.rows,
            vert: m.vert,
            dt: m.dt,
            layers: m.layers,
            a: read(&dir.join("lib_a.bin")),
            b: read(&dir.join("lib_b.bin")),
            crest: read(&dir.join("lib_c.bin")),
            steady: vec![],
            tracks: read(&dir.join("lib_t.bin")),
            track_count: m.tracks,
            segments: m.segments,
            segment_rows: m.segment_rows,
            edge_x: vec![],
            beach: if kind.shore.is_empty() { vec![] } else { kind.waterline() },
            shaped: 0,
            tunit: (D / G).sqrt(),
            vunit: (D * G).sqrt(),
        };
        r.steady = r.steady_crest();
        r.shape(1.0);
        assert_eq!(r.a.len(), r.n * r.rows * r.layers.len(), "wave library size");
        r
    }

    /// Lay out the reef edge. `peel` stretches how far it slants away along the ride, on both sides of the peak: more than 1
    /// peels slower, less than 1 faster, until the whole wall comes down at once.
    pub fn shape(&mut self, peel: f64) {
        self.edge_x = self.kind.outline(peel);
        if !self.kind.shore.is_empty() {
            // not onto the land, however slow the peel
            self.edge_x.iter_mut().zip(self.kind.waterline()).for_each(|(e, s)| *e = e.min(s - BREAKS_AT as f32 - 50.0));
        } else {
            // (to the right the lagoon opens into the pass and has room enough)
            for i in 0..((PEAK - Z0) / DZ) as usize {
                self.edge_x[i] = self.edge_x[i].min((self.shallows(Z0 + i as f64 * DZ) - BREAKS_AT - 50.0) as f32);
            }
        }
        self.shaped += 1;
    }

    /// Become another reef, with its own waves.
    pub fn turn_into(&mut self, kind: &'static Break) {
        if !std::ptr::eq(self.kind, kind) {
            let shaped = self.shaped;
            *self = Self::load_kind(&self.dir.clone(), kind);
            self.shaped += shaped;
        }
    }

    pub fn edge(&self, z: f64) -> f64 {
        let f = ((z - Z0) / DZ).clamp(0.0, NZ as f64 - 1.001);
        let i = f as usize;
        let (a, b) = (self.edge_x[i] as f64, self.edge_x[i + 1] as f64);
        a + (b - a) * (f - i as f64)
    }

    /// How far in there is water to surf in: from here on it is too shallow, x at station z.
    pub fn shallows(&self, z: f64) -> f64 {
        if self.beach.is_empty() {
            // the nearer of the two coral coasts (place.rs draws them, and checks this)
            return 450.0 + 880.0 * smoothstep(230.0, 620.0, z) + 16.0 * (z * 0.011).sin() + 7.0 * (z * 0.031 + 1.0).sin() - KEEP_OFF;
        }
        let f = ((z - Z0) / DZ).clamp(0.0, NZ as f64 - 1.001);
        let i = f as usize;
        let (a, b) = (self.beach[i] as f64, self.beach[i + 1] as f64);
        a + (b - a) * (f - i as f64) - KEEP_OFF
    }

    /// `v` for someone at `p`, turned so that it carries nobody up the beach or out of the bay: it dies
    /// away over the last metres, and beyond them leads back.
    pub fn hem(&self, p: DVec3, v: DVec3) -> DVec3 {
        let ease = |room: f64| (0.4 * room).max(-2.0);
        let out = self.edge(p.z) + BREAKS_AT - OUT_TO_SEA;
        DVec3::new(v.x.min(ease(self.shallows(p.z) - p.x)).max(-ease(p.x - out)), v.y, v.z.min(ease(self.kind.ride_end + PAST_THE_END - p.z)).max(-ease(p.z - self.kind.left_end + PAST_THE_END)))
    }

    /// Turn one arrival (crest over the reef foot at `d.t`) into a library wave.
    pub fn make_wave(&self, d: &Arrival) -> Wave {
        let h0 = (d.h / D).min(FULL);
        let off = |l: &Layer| (h0 / l.h).ln().abs();
        let layer = (0..self.layers.len()).min_by(|&a, &b| off(&self.layers[a]).total_cmp(&off(&self.layers[b]))).unwrap();
        let l = &self.layers[layer];
        let s = (h0 / l.h).clamp(0.80, 1.12);
        // A higher wave breaks the same way in deeper water, further out: the whole solution grows, times and
        // speeds with it (Froude). It has shoaled less by then, by the fourth root of the depth (Green).
        let grown = (d.h / D / FULL).max(1.0).powf(0.8).min(HIGHEST / (l.h * s * D));
        let s = s * grown;
        let at = self.breaks_at(l, grown) * D;
        let breaks = h0 >= 0.27; // smaller swells roll over the reef intact
        let y = if breaks { 1.0 } else { h0 / (l.h * s) };
        let c0 = l.c0 * self.vunit * s.sqrt();
        Wave {
            layer,
            s,
            grown,
            at,
            t: d.t + (at - self.toe * D) / c0,
            p: d.p.clamp(-0.05, 0.05),
            c0,
            c1: if breaks { l.c * self.vunit * s.sqrt() } else { c0 },
            breaks,
            row_max: if breaks { self.rows as f64 - 1.001 } else { self.vert - 40.0 },
            y,
            h: if grown > 1.0 { l.h * s * D } else { d.h },
            period: d.period,
            crest_h: l.crest_y * D * s * y,
        }
    }

    /// Where a wave of layer `l` goes vertical, in depths, when it is `grown` times what fits this reef:
    /// as far past the point where the slope is as deep as the scaled reef flat.
    fn breaks_at(&self, l: &Layer, grown: f64) -> f64 {
        let run = (1.0 - FLAT) / self.slope;
        let rise = ((1.0 - FLAT * grown) / (1.0 - FLAT)).clamp(0.0, 1.0);
        // the bed of the solver (core.hpp) turned round
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..30 {
            let t: f64 = 0.5 * (lo + hi);
            if t * t * t * (t * (6.0 * t - 15.0) + 10.0) < rise { lo = t } else { hi = t }
        }
        if grown > 1.0 { self.toe + hi * run + (l.crest_x - self.toe - run) * grown } else { l.crest_x }
    }

    pub fn delay(&self, w: &Wave, z: f64) -> f64 {
        self.edge(z) / w.c0 + w.p * z
    }
    fn even_row(&self, w: &Wave, z: f64, t: f64) -> f64 {
        self.vert + (t - w.t - self.delay(w, z)) / (self.tunit * w.s.sqrt() * self.dt)
    }
    /// Row of the broken water at station z; `torn` tells where that is.
    pub fn row_at(&self, w: &Wave, z: f64, t: f64) -> f64 {
        let row = self.even_row(w, z, t);
        // broken water is ragged along the crest: stations run a little early or late
        let land = self.layers[w.layer].land;
        // (longer ones on a larger wave: teeth of the same length would stand up as spires)
        let z = z / w.grown;
        let rag = 2.6 * (z * 1.9).sin() + 1.6 * (z * 4.3 + 1.0).sin() + 2.2 * (z * 0.83 + 2.0).sin();
        row + rag * smoothstep(land, land + 24.0, row)
    }
    /// Share of the ragged row in water with this much foam on it, in either row: only what foam
    /// covers is ragged. On clean water, as on the back of the crest, raggedness shows as ripples
    /// racing along the reef.
    fn torn(foam: f32) -> f32 {
        smoothstep(0.3, 0.65, foam as f64) as f32
    }
    /// Seconds between the front going vertical and the lip landing.
    pub fn lip_time(&self, w: &Wave) -> f64 {
        (self.layers[w.layer].land - self.vert) * self.dt * self.tunit * w.s.sqrt()
    }

    /// Along-reef position where this wave is just going vertical, on the right.
    pub fn pocket_z(&self, w: &Wave, t: f64) -> f64 {
        self.pocket(w, RIGHT, t)
    }
    /// The same on either side of the peak. Stays at the peak until the wave gets there.
    pub fn pocket(&self, w: &Wave, side: f64, t: f64) -> f64 {
        // (not far past the end of the left: there it breaks all at once, or from the other way)
        let (mut lo, mut hi) = (PEAK, if side < 0.0 { self.kind.left_end - 100.0 } else { 900.0 });
        for _ in 0..26 {
            let m = 0.5 * (lo + hi);
            if w.t + self.delay(w, m) < t { lo = m } else { hi = m }
        }
        0.5 * (lo + hi)
    }

    /// Metres a wave runs in `rows` before or after the solved ones, at `speed` where they end. A large one
    /// eases to the speed of the others, or it would run into the wave ahead, far out or on the reef flat; and
    /// far out its crest is as straight as theirs, whatever the reef's `edge` here.
    fn run_on(&self, w: &Wave, rows: f64, speed: f64, edge: f64) -> f64 {
        let ease = if rows < 0.0 { 120.0 } else { 80.0 }; // rows
        let easy = 1.0 / w.grown.sqrt();
        let eased = ease * (1.0 - (-rows.abs() / ease).exp()) * rows.signum();
        let straight = if rows < 0.0 { edge * eased / ease * (1.0 - easy) } else { 0.0 };
        (rows * easy + eased * (1.0 - easy)) * self.dt * self.tunit * w.s.sqrt() * speed + straight
    }

    /// Library x -> world x, where the reef has this `edge`.
    fn wx(&self, w: &Wave, x: f64, row: f64, r: f64, edge: f64) -> f64 {
        let xr = self.layers[w.layer].crest_x;
        (x - xr) * D * w.s + w.at + self.run_on(w, row - r, if row < r { w.c0 } else { w.c1 }, edge) + edge
    }

    /// How much is left of wave `w` in `row`: bores and small swells die away across the reef flat and the lagoon
    /// once past the solved rows, and all waves fade in far out. The shader does the same (`die` in water.wesl,
    /// `env` in water.rs), or a surfer near the beach would float in the air above the water that is drawn.
    pub fn left(&self, w: &Wave, row: f64, t: f64) -> f64 {
        let secs = (row - w.row_max).max(0.0) * self.dt * self.tunit;
        // the end of a long ride is as strong as its start: only spent waves are taken away
        let age = t - w.t;
        let gone = if age > 0.0 { smoothstep(0.0, 6.0, secs) } else { 1.0 };
        (-secs / 9.0).exp() * (1.0 - gone * (1.0 - Self::shown(age)))
    }
    /// Share of a wave's height that is there, `age` seconds after it breaks at z = 0.
    pub fn shown(age: f64) -> f64 {
        smoothstep(-78.0, -60.0, age) * (1.0 - smoothstep(38.0, 50.0, age))
    }

    /// Surface point `i` (fractional index along the profile) of wave `w` at station `z`.
    pub fn profile(&self, w: &Wave, i: f64, z: f64, t: f64) -> Point {
        let (even, row) = (self.even_row(w, z, t), self.row_at(w, z, t));
        let (p, here) = self.sample(w, i, z, even, self.left(w, even, t));
        if even == row {
            return p;
        }
        let (q, there) = self.sample(w, i, z, row, self.left(w, row, t));
        let k = Self::torn(here.max(there)) as f64;
        let mix = |a: f64, b: f64| a + (b - a) * k;
        Point { x: mix(p.x, q.x), y: mix(p.y, q.y), u: mix(p.u, q.u), v: mix(p.v, q.v) }
    }

    /// Point `i` in one row of the library, and the foam on it. Beyond either end lies still water, a metre
    /// to every point: in a lull no wave may reach where someone is paddling.
    fn sample(&self, w: &Wave, i: f64, z: f64, row: f64, left: f64) -> (Point, f32) {
        let r = row.clamp(0.0, w.row_max);
        let past = i - i.clamp(0.0, self.n as f64 - 1.001);
        let i = i - past;
        let (i0, r0) = (i as usize, r as usize);
        let (fi, fr) = (i - i0 as f64, r - r0 as f64);
        let k = (w.layer * self.rows + r0) * self.n + i0;
        let q: [f64; 4] = std::array::from_fn(|c| {
            let v = |k: usize| self.a[k][c] as f64;
            let near = v(k) + (v(k + 1) - v(k)) * fi;
            let far = v(k + self.n) + (v(k + self.n + 1) - v(k + self.n)) * fi;
            near + (far - near) * fr
        });
        let v = self.vunit * w.s.sqrt() * w.y * left;
        let f = |k: usize| self.b[k][1] + (self.b[k + 1][1] - self.b[k][1]) * fi as f32;
        let foam = f(k) + (f(k + self.n) - f(k)) * fr as f32;
        let v = if past == 0.0 { v } else { 0.0 };
        (Point { x: self.wx(w, q[0], row, r, self.edge(z)) + past, y: q[1] * D * w.s * w.y * left, u: q[2] * v, v: q[3] * v }, foam)
    }

    /// Fast access to the table points of one slice: call the result with an index.
    pub fn slice(&self, w: &Wave, z: f64, t: f64) -> impl Fn(usize) -> [f32; 4] {
        let (even, row) = (self.even_row(w, z, t), self.row_at(w, z, t));
        let scale = (D * w.s) as f32;
        let read = |row: f64| {
            let y = w.y * self.left(w, row, t);
            let (high, v) = (scale * y as f32, (self.vunit * w.s.sqrt() * y) as f32);
            let r = row.clamp(0.0, w.row_max);
            let (r0, fr) = (r as usize, r.fract() as f32);
            let k = (w.layer * self.rows + r0) * self.n;
            let (now, next) = (&self.a[k..k + self.n], &self.a[k + self.n..k + 2 * self.n]);
            let (foam, later) = (&self.b[k..k + self.n], &self.b[k + self.n..k + 2 * self.n]);
            let shift = self.wx(w, 0.0, row, r, self.edge(z)) as f32;
            move |i: usize| {
                let q: [f32; 4] = std::array::from_fn(|c| now[i][c] + (next[i][c] - now[i][c]) * fr);
                (foam[i][1] + (later[i][1] - foam[i][1]) * fr, [q[0] * scale + shift, q[1] * high, q[2] * v, q[3] * v])
            }
        };
        let (whole, ragged) = (read(even), read(row));
        move |i| {
            let (here, p) = whole(i);
            if even == row {
                return p;
            }
            let (there, q) = ragged(i);
            let k = Self::torn(here.max(there));
            std::array::from_fn(|c| p[c] + (q[c] - p[c]) * k)
        }
    }

    /// 0 while the wave is whole or throwing at station z, 1 once its lip has come down.
    pub fn broken(&self, w: &Wave, z: f64, t: f64) -> f64 {
        let land = self.layers[w.layer].land;
        if w.breaks { smoothstep(land + 6.0, land + 22.0, self.row_at(w, z, t)) } else { 0.0 }
    }

    /// How strong its white water is there: that wears off on the way in.
    pub fn white(&self, w: &Wave, z: f64, t: f64) -> f64 {
        self.broken(w, z, t) * self.left(w, self.row_at(w, z, t), t)
    }

    pub fn foam(&self, w: &Wave, i: f64, z: f64, t: f64) -> f64 {
        let row = self.row_at(w, z, t);
        let r = row.clamp(0.0, w.row_max) as usize;
        self.b[(w.layer * self.rows + r) * self.n + i.clamp(0.0, self.n as f64 - 1.0) as usize][1] as f64 * self.left(w, row, t)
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
        self.wx(w, a + (b - a) * r.fract(), row, r, self.edge(z))
    }

    /// `crest` for drawing: where neighbouring waves share out the sea between them. In broken water
    /// the highest splash is now here, now 10 m further on; this follows the bore steadily instead.
    fn steady_crest(&self) -> Vec<f32> {
        const REACH: usize = 30; // rows
        let mut out = self.crest.clone();
        for (l, c) in self.layers.iter().zip(out.chunks_exact_mut(self.rows)) {
            // what is left after its average advance hardly changes, so it can be averaged up to the end
            let run = |r: usize| (l.c * self.dt * r as f64) as f32;
            let mut rest: Vec<f32> = c.iter().enumerate().map(|(r, x)| x - run(r)).collect();
            for _ in 0..2 {
                rest = (0..self.rows).map(|r| &rest[r.saturating_sub(REACH)..(r + REACH + 1).min(self.rows)]).map(|w| w.iter().sum::<f32>() / w.len() as f32).collect();
            }
            for (r, x) in c.iter_mut().enumerate() {
                *x += (rest[r] + run(r) - *x) * smoothstep(l.land - 10.0, l.land + 18.0, r as f64) as f32;
            }
        }
        out
    }

    /// The solved water of `w` covers (x, z), with some to spare for a board.
    pub fn reaches(&self, w: &Wave, x: f64, z: f64, t: f64) -> bool {
        self.profile(w, 0.0, z, t).x + 4.0 < x && x < self.profile(w, self.n as f64 - 1.001, z, t).x - 4.0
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
        if top > f32::MIN {
            return best;
        }
        let (first, last) = (f(0)[0] as f64, self.n as f64 - 1.001);
        if x < first { x - first } else { last + x - a[0] as f64 }
    }

    /// Where along x wave `w` first goes vertical at station z, and when.
    pub fn break_point(&self, w: &Wave, z: f64) -> (f64, f64) {
        (w.at + self.edge(z), w.t + self.delay(w, z))
    }

    /// Where the lip touches down at station z.
    pub fn lip_x(&self, w: &Wave, z: f64) -> f64 {
        self.wx(w, self.layers[w.layer].tip_x, 0.0, 0.0, self.edge(z))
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
