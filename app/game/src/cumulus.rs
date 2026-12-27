//! Bodies of the low clouds, grown the way cumulus grow: warm air rises in a few towers from a common flat
//! foot, and every tower bulges into lumps that carry lumps of their own. What comes out is the distance to
//! the nearest cloud all over a block of air that repeats sideways; cumulus.wesl adds everything finer.
use crate::noise;
use bevy::{math::ops, prelude::*};
use surfwave_sim::rng::Rng;

/// Cells of the block along and up, and the side of a cell, km. As in cumulus.wesl.
pub const ALONG: usize = 512;
pub const UP: usize = 48;
pub const CELL: f32 = 0.032;
const SIDE: f32 = ALONG as f32 * CELL;
/// Height of the clouds' foot above the floor of the block, km.
const FOOT: f32 = 0.096;
/// Distances are kept from -LOW to HIGH, km, in the first NEAR steps of a byte, and roughly up to FAR in the rest,
/// so that a ray can leap through clear air.
const LOW: f32 = 0.15;
const HIGH: f32 = 0.36;
const FAR: f32 = 2.2;
const NEAR: f32 = 204.0;

/// A lump of cloud: middle, radius, how flat it is, and how far around it distances are wanted.
struct Lump {
    at: Vec3,
    r: f32,
    flat: f32,
    reach: f32,
}

fn towers(r: &mut Rng, out: &mut Vec<Lump>, at: Vec2, wide: f32, high: f32, flat: f32) {
    let mut n = |a: f32, b: f32| r.range(a as f64, b as f64) as f32;
    let count = (2.0 + wide / 0.13).min(9.0) as usize;
    let mut stems = vec![];
    for i in 0..count {
        // the strongest stands near the middle, the others round it like the toes of a foot
        let (a, d) = (n(0.0, std::f32::consts::TAU), if i == 0 { 0.12 } else { n(0.35, 0.85) });
        let c = at + Vec2::from_angle(a) * d * wide;
        let top = high * (1.0 - 0.75 * d) * n(0.75, 1.1);
        let mut size = (wide * n(0.30, 0.46)).min(0.34);
        let mut y = 0.25 * size;
        let lean = vec2(n(-0.18, 0.18), n(-0.18, 0.18));
        loop {
            stems.push(Lump { at: vec3(c.x + lean.x * y + n(-0.2, 0.2) * size, y, c.y + lean.y * y + n(-0.2, 0.2) * size), r: size, flat, reach: HIGH });
            y += size * n(0.65, 0.95);
            size *= n(0.78, 0.98);
            if y + 0.6 * size > top || size < 0.05 {
                break;
            }
        }
    }
    // lumps on the towers, then lumps on those
    let mut last = out.len();
    out.append(&mut stems);
    let mut start = out.len();
    for (share, reach) in [(0.50, 0.20), (0.44, 0.10)] {
        for i in last..start {
            let (p, pr) = (out[i].at, out[i].r);
            if pr < 0.07 {
                continue;
            }
            for _ in 0..(if reach > 0.15 { 11 } else { 8 }) {
                let (a, y) = (n(0.0, std::f32::consts::TAU), n(-0.35, 1.0));
                let side = (1.0 - y * y).max(0.0).sqrt();
                let child = pr * share * n(0.65, 1.15);
                let q = p + vec3(ops::cos(a) * side, y * flat, ops::sin(a) * side) * pr * n(0.80, 0.98);
                if q.y > 0.0 {
                    out.push(Lump { at: q, r: child, flat: flat.max(0.8), reach });
                }
            }
        }
        last = start;
        start = out.len();
    }
}

/// Where the clouds of a sky stand: scattered ones of every size for the trades, a broken sheet for a grey day.
fn strew(sheet: bool) -> Vec<Lump> {
    let mut r = Rng::new(if sheet { 77 } else { 41 });
    let mut lumps = vec![];
    let mut stand: Vec<(Vec2, f32)> = vec![];
    let tries = if sheet { 5200 } else { 1500 };
    for i in 0..tries {
        let at = vec2(r.f() as f32, r.f() as f32) * SIDE;
        // clouds keep company: the air rises in some parts and sinks in others
        let rise = noise::fbm(at / SIDE * 5.0, 5, 3, 7);
        let big = 1.0 - i as f32 / tries as f32;
        let wide = if sheet { 0.24 + 0.55 * big * big } else { 0.10 + 0.62 * big.powi(5) * r.f() as f32 + 0.16 * r.f() as f32 };
        let near = |a: Vec2, b: Vec2| {
            let d = (a - b).abs();
            d.min(Vec2::splat(SIDE) - d).length()
        };
        if rise < if sheet { -0.17 } else { 0.02 } || stand.iter().any(|(p, w)| near(*p, at) < (w + wide) * if sheet { 0.62 } else { 1.12 }) {
            continue;
        }
        stand.push((at, wide));
        let high = if sheet { (0.30 + 0.25 * wide) * r.range(0.7, 1.3) as f32 } else { (wide * r.range(1.0, 1.9) as f32).min(1.25) };
        towers(&mut r, &mut lumps, at, wide, high, if sheet { 0.62 } else { 0.92 });
    }
    lumps
}

/// The block, a byte per cell: along x, then up, then along z.
pub fn grow(sheet: bool) -> Vec<u8> {
    let lumps = strew(sheet);
    let mut block = vec![HIGH; ALONG * UP * ALONG];
    let threads = 16;
    let slab = ALONG / threads;
    std::thread::scope(|sc| {
        for (k, part) in block.chunks_mut(slab * UP * ALONG).enumerate() {
            let lumps = &lumps;
            sc.spawn(move || {
                let first = (k * slab) as i32;
                for l in lumps {
                    let far = l.r + l.reach;
                    let at = l.at + Vec3::Y * FOOT;
                    let cells = |c: f32| (((c - far) / CELL - 0.5).ceil() as i32, ((c + far) / CELL - 0.5).floor() as i32);
                    let ((x0, x1), (y0, y1), (z0, z1)) = (cells(at.x), cells(at.y), cells(at.z));
                    for z in z0..=z1 {
                        let zz = z.rem_euclid(ALONG as i32) - first;
                        if !(0..slab as i32).contains(&zz) {
                            continue;
                        }
                        let dz = (z as f32 + 0.5) * CELL - at.z;
                        for y in y0.max(0)..=y1.min(UP as i32 - 1) {
                            let dy = ((y as f32 + 0.5) * CELL - at.y) / l.flat;
                            let row = &mut part[(zz as usize * UP + y as usize) * ALONG..][..ALONG];
                            for x in x0..=x1 {
                                let dx = (x as f32 + 0.5) * CELL - at.x;
                                let d = ((dx * dx + dy * dy + dz * dz).sqrt() - l.r) * (0.5 + 0.5 * l.flat);
                                let c = &mut row[x.rem_euclid(ALONG as i32) as usize];
                                // lumps grow together a little where they touch, but keep their creases
                                let k = 0.12 * l.r;
                                let h = (k - (*c - d).abs()).max(0.0) / k;
                                *c = c.min(d) - 0.25 * h * h * k;
                            }
                        }
                    }
                }
                for (i, c) in part.iter_mut().enumerate() {
                    // cut level where the rising air reaches its dew point
                    let y = (i / ALONG % UP) as f32 * CELL + 0.5 * CELL;
                    *c = c.max(FOOT - y);
                }
            });
        }
    });
    let away = away(&block);
    block.iter().enumerate().map(|(i, &d)| {
        let kept = if d < HIGH { (d + LOW) / (LOW + HIGH) * NEAR } else { NEAR + (away[i / (ALONG * UP) / WIDE * COARSE + i % ALONG / WIDE] - HIGH).max(0.0) / (FAR - HIGH) * (255.0 - NEAR) };
        (kept + 0.5).clamp(0.0, 255.0) as u8
    }).collect()
}

/// Cells across one coarse square, and squares along the block.
const WIDE: usize = 4;
const COARSE: usize = ALONG / WIDE;

/// For every coarse square seen from above, a distance that is surely clear of cloud, for places that are further than HIGH from one.
fn away(block: &[f32]) -> Vec<f32> {
    let mut near = vec![false; COARSE * COARSE];
    for (i, d) in block.iter().enumerate() {
        near[i / (ALONG * UP) / WIDE * COARSE + i % ALONG / WIDE] |= *d < HIGH;
    }
    let square = WIDE as f32 * CELL;
    let most = (FAR / square) as i32;
    let wrap = |a: i32| a.rem_euclid(COARSE as i32) as usize;
    (0..COARSE * COARSE).map(|i| {
        let (x, z) = ((i % COARSE) as i32, (i / COARSE) as i32);
        // ring by ring until one touches
        let ring = (0..=most).find(|&r| (-r..=r).any(|k| near[wrap(z - r) * COARSE + wrap(x + k)] || near[wrap(z + r) * COARSE + wrap(x + k)] || near[wrap(z + k) * COARSE + wrap(x - r)] || near[wrap(z + k) * COARSE + wrap(x + r)]));
        HIGH + (ring.unwrap_or(most) as f32 - 1.0).max(0.0) * square
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ray that leaps as far as the block says it may never lands inside a cloud.
    #[test]
    fn leaps_stay_clear() {
        for sheet in [false, true] {
            let b = grow(sheet);
            let kept = |x: i32, y: usize, z: i32| b[(z.rem_euclid(ALONG as i32) as usize * UP + y) * ALONG + x.rem_euclid(ALONG as i32) as usize] as f32;
            let mut leaps = 0;
            for i in 0..200_000usize {
                let (x, y, z) = ((i * 7919 % ALONG) as i32, i * 31 % UP, (i * 104_729 % ALONG) as i32);
                let k = kept(x, y, z);
                if k <= NEAR {
                    continue;
                }
                leaps += 1;
                let cells = ((HIGH + (k - NEAR) / (255.0 - NEAR) * (FAR - HIGH)) / CELL) as i32;
                for (dx, dz) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7), (-0.7, -0.7)] {
                    let c = (cells - 1) as f32;
                    assert!(kept(x + (dx * c) as i32, y, z + (dz * c) as i32) > LOW / (LOW + HIGH) * NEAR, "sheet {sheet}: a leap of {cells} cells from {x} {y} {z}");
                }
            }
            println!("sheet {sheet}: {leaps} leaps");
        }
    }

    /// Open sky between the clouds, a flat foot, and room above the highest top.
    #[test]
    fn clouds_leave_sky_between_them() {
        for (sheet, few, many) in [(false, 0.10, 0.35), (true, 0.55, 0.85)] {
            let start = std::time::Instant::now();
            let b = grow(sheet);
            let inside = |x: usize, y: usize, z: usize| (b[(z * UP + y) * ALONG + x] as f32) < LOW / (LOW + HIGH) * NEAR;
            let columns = ALONG * ALONG;
            let covered = (0..columns).filter(|c| (0..UP).any(|y| inside(c % ALONG, y, c / ALONG))).count() as f32 / columns as f32;
            let top = (0..UP).rev().find(|&y| (0..columns).any(|c| inside(c % ALONG, y, c / ALONG))).unwrap();
            println!("sheet {sheet}: {covered:.2} covered, top at {:.2} km, {} lumps, {:?}", top as f32 * CELL - FOOT, strew(sheet).len(), start.elapsed());
            assert!(covered > few && covered < many, "{covered} covered");
            assert!(top < UP - 1, "a cloud is cut off at the top");
            assert!((0..columns).all(|c| (0..2).all(|y| !inside(c % ALONG, y, c / ALONG))), "clouds hang below their foot");
        }
    }
}
