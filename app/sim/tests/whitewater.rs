//! The broken wave in the library behaves like one.
use surfwave_sim::{patch::Patch, reef::*, spectrum::Arrival, surfer::*};

fn reef() -> Reef {
    Reef::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"))
}

/// Bores run at the speed mass and momentum demand: c^2 = g h1 (h1 + h2) / (2 h2), with h2 the
/// depth ahead and h1 the depth behind the front.
#[test]
fn bores_run_at_the_right_speed() {
    let r = reef();
    for (k, l) in r.layers.iter().enumerate() {
        let (mut sum, mut n) = (0.0, 0.0);
        for row in (l.land as usize + 60..l.land as usize + 170).step_by(10) {
            let q = (k * r.rows + row) * r.n;
            let front = (0..r.n).filter(|i| r.b[q + i][1] > 0.5 && r.a[q + i][0] < 33.0).map(|i| r.a[q + i][0]).fold(0.0, f32::max);
            for i in 0..r.n {
                let p = r.a[q + i];
                if (0.3..2.5).contains(&(front - p[0])) {
                    (sum, n) = (sum + p[1] as f64, n + 1.0);
                }
            }
        }
        let (h2, h1) = (0.35, 0.35 + sum / n);
        let theory = (h1 * (h1 + h2) / (2.0 * h2)).sqrt();
        println!("H {:.2}: bore {:.2} high runs at {:.2}, theory {theory:.2}", l.h, sum / n, l.c);
        assert!((l.c / theory - 1.0).abs() < 0.25);
    }
}

/// The table runs smoothly through the hand-over between solvers and has no wild points.
#[test]
fn library_is_smooth_through_landing() {
    let r = reef();
    assert!(r.a.iter().flatten().chain(r.b.iter().flatten()).all(|v| v.is_finite()));
    for (k, l) in r.layers.iter().enumerate() {
        // how far the surface itself moves: from each new point to the previous outline
        let jump = |row: usize| {
            let q = (k * r.rows + row) * r.n;
            let p = |i: usize| (r.a[i][0], r.a[i][1]);
            (0..r.n)
                .map(|i| {
                    let (x, y) = p(q + r.n + i);
                    (0..r.n - 1)
                        .map(|j| {
                            let ((ax, ay), (bx, by)) = (p(q + j), p(q + j + 1));
                            let (dx, dy) = (bx - ax, by - ay);
                            let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
                            (x - ax - dx * t).hypot(y - ay - dy * t)
                        })
                        .fold(9.0, f32::min)
                })
                .fold(0.0, f32::max)
        };
        let land = l.land as usize;
        let (before, during) = ((land - 12..land - 2).map(jump).fold(0.0, f32::max), (land - 1..land + 6).map(jump).fold(0.0, f32::max));
        println!("H {:.2}: largest move per row {before:.3} before landing, {during:.3} across it", l.h);
        assert!(during < 0.16);
    }
}

/// A board swallowed by the whitewater is carried shoreward at about the speed of the water.
#[test]
fn whitewater_carries_the_board() {
    let r = reef();
    let w = r.make_wave(&Arrival { t: 0.0, h: 2.8, period: 14.0, p: 0.0 });
    let start = w.t + 6.0;
    let mut s = Surfer::take_off(&r, w, start);
    // drop the board into the middle of the foam, 15 m behind the break, at a standstill
    let z = r.pocket_z(&w, start) - 15.0;
    let foamy: Vec<usize> = (0..r.n).filter(|i| r.foam(&w, *i as f64, z, start) > 0.8 && r.profile(&w, *i as f64, z, start).y > 0.2).collect();
    s.idx = foamy[foamy.len() / 2] as f64;
    let p = r.profile(&w, s.idx, z, start);
    (s.pos.x, s.pos.y, s.pos.z) = (p.x, p.y, z);
    s.vel = Default::default();
    let mut water = Patch::new(&r, &s, start);
    let (mut t, dt, x0) = (start, 1.0 / 60.0, s.pos.x);
    while s.end.is_none() && t < start + 8.0 {
        s.step(&r, t, dt, Some(Controls { lean: 0.0, weight: 0.0, crouch: 0.8, ..Default::default() }));
        t += dt;
        water.step(&r, &mut s, t, dt);
    }
    let v = (s.pos.x - x0) / (t - start);
    println!("held up for {:.1} s in the whitewater, carried {:.1} m shoreward at {v:.1} m/s (bore: {:.1}), then: {:?}", t - start, s.pos.x - x0, w.c1, s.end);
    assert!(v > 0.25 * w.c1 && v < 1.3 * w.c1);
    assert!(s.end == Some(End::Whitewater));
    assert!(s.end.is_some() && s.pos.is_finite());
}

/// Between a broken wave and the next one lies calm water: no steps in it, and no jumps of the line
/// where the two waves are joined. Either shows as ripples racing along the reef.
#[test]
fn water_behind_the_breaker_is_calm() {
    use surfwave_sim::reef::{BOULDERS, CORAL, LAVA};
    for kind in [&CORAL, &BOULDERS, &LAVA] {
        let r = Reef::load_kind(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), kind);
        let steady = &r.steady;
        for (l, layer) in r.layers.iter().enumerate() {
            let land = layer.land as usize;
            for row in land + 1..r.rows {
                let k = l * r.rows + row;
                let line = &r.a[k * r.n..(k + 1) * r.n];
                for p in line.windows(2).filter(|p| (13.0..19.0).contains(&p[0][0])) {
                    let slope = (p[1][1] - p[0][1]).abs() / (p[1][0] - p[0][0]).max(0.02);
                    assert!(slope < 0.12, "{} layer {l} row {row}: slope {slope:.2} at x {:.2}", kind.name, p[0][0]);
                }
                // the beach side, well ahead of the foam
                let foam = (0..r.n).filter(|i| r.b[k * r.n + i][1] > 0.1).map(|i| line[i][0]).fold(0.0, f32::max);
                for p in line.windows(2).filter(|p| p[0][0] > foam + 0.7) {
                    let slope = (p[1][1] - p[0][1]).abs() / (p[1][0] - p[0][0]).max(0.02);
                    assert!(slope < 0.12, "{} layer {l} row {row}: slope {slope:.2} ahead of the foam at x {:.2}", kind.name, p[0][0]);
                }
                let step = (steady[k] - steady[k - 1]) as f64 * D;
                assert!((-0.1..0.6).contains(&step), "{} layer {l} row {row}: the seam jumps {step:.2} m", kind.name);
            }
        }
    }
}

/// From row to row, open water moves smoothly. The splashing solver's surface is grainy; where no foam
/// hides that, it flashes from the moment the lip lands, ahead of the wave and behind.
#[test]
fn open_water_does_not_flicker() {
    use surfwave_sim::reef::{BOULDERS, CORAL, LAVA};
    for kind in [&CORAL, &BOULDERS, &LAVA] {
        let r = Reef::load_kind(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), kind);
        for (l, layer) in r.layers.iter().enumerate() {
            let line = |row: usize| &r.a[(l * r.rows + row) * r.n..][..r.n];
            let height = |row: usize, x: f32| {
                let w = line(row).windows(2).find(|w| w[0][0] <= x && w[1][0] >= x).unwrap();
                w[0][1] + (w[1][1] - w[0][1]) * (x - w[0][0]) / (w[1][0] - w[0][0]).max(1e-6)
            };
            for row in layer.land as usize + 1..layer.land as usize + 100 {
                let foam = (0..r.n).filter(|i| r.b[(l * r.rows + row) * r.n + i][1] > 0.1).map(|i| line(row)[i][0]).fold(0.0, f32::max);
                let behind = (0..20).map(|k| 14.0 + 0.25 * k as f32);
                for x in behind.chain((0..12).map(|k| foam + 1.2 + 0.25 * k as f32)) {
                    let jerk = (height(row - 1, x) - 2.0 * height(row, x) + height(row + 1, x)).abs() as f64 * D;
                    assert!(jerk < 0.01, "{} layer {l} row {row}: jerks {:.1} cm at x {x:.2}", kind.name, jerk * 100.0);
                }
            }
        }
    }
}

/// The spray is over the white water. Particles of the splash that lie on the surface, all over the
/// solver's box, must not count as spray (whitewater.cpp), or they are drawn as droplets on calm water.
#[test]
fn spray_is_over_the_white_water() {
    for kind in [&CORAL, &BOULDERS, &LAVA] {
        let r = Reef::load_kind(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), kind);
        let (rows, k) = (r.segment_rows + 1, r.track_count);
        let (mut shown, mut off) = (0, 0);
        for (l, layer) in r.layers.iter().enumerate() {
            for seg in 0..r.segments {
                for row in 0..rows {
                    let at = (l * r.rows + (layer.tracks_from as usize + seg * r.segment_rows + row).min(r.rows - 1)) * r.n;
                    let foam = || (0..r.n).filter(|i| r.b[at + i][1] > 0.3).map(|i| r.a[at + i][0]);
                    let (lo, hi) = (foam().fold(f32::MAX, f32::min), foam().fold(f32::MIN, f32::max));
                    if lo > hi {
                        continue;
                    }
                    for v in &r.tracks[((l * r.segments + seg) * rows + row) * k..][..k] {
                        let (x, seen) = (13.0 + (v & 0xffff) as f32 / 65535.0 * 22.0, (v >> 26) as f32 / 63.0);
                        // spray.wesl shows droplets from a visibility of 0.01
                        if seen > 0.01 {
                            (shown, off) = (shown + 1, off + (x < lo - 0.5 || x > hi + 0.5) as u32); // 3 m
                        }
                    }
                }
            }
        }
        println!("{}: {shown} droplets shown, {off} of them off the white water", kind.name);
        assert!(shown > 20000 && (off as f64) < 0.01 * shown as f64);
    }
}
