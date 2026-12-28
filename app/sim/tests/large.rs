//! Waves higher than the reef was solved for: the same water, larger, breaking further out.
use surfwave_sim::{patch::Patch, reef::*, spectrum::Arrival, surfer::*};

const KINDS: [&Break; 3] = [&CORAL, &BOULDERS, &LAVA];
fn reef(kind: &'static Break) -> Reef {
    Reef::load_kind(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), kind)
}
fn wave(r: &Reef, h: f64, p: f64) -> Wave {
    r.make_wave(&Arrival { t: 0.0, h, period: 15.0, p })
}

/// Froude's law: a wave n times as high is n times as large all over, and runs at the root of n times the speed.
#[test]
fn large_waves_are_solved_waves_scaled() {
    for kind in KINDS {
        let r = reef(kind);
        let (a, b) = (wave(&r, 4.5, 0.0), wave(&r, 9.0, 0.0));
        assert_eq!(a.layer, b.layer);
        let n = b.s / a.s;
        assert!(n > 1.6, "{}: only {n:.2} times larger", kind.name);
        for row in [120.0, 190.0, 210.0, 222.0] {
            let at = |w: &Wave| w.t + r.delay(w, 0.0) + (row - r.vert) * r.dt * r.tunit * w.s.sqrt();
            for i in (4..r.n - 4).step_by(7) {
                let (p, q) = (r.profile(&a, i as f64, 0.0, at(&a)), r.profile(&b, i as f64, 0.0, at(&b)));
                let off = [(q.x - b.at - r.edge(0.0)) - (p.x - a.at - r.edge(0.0)) * n, q.y - p.y * n, q.u - p.u * n.sqrt(), q.v - p.v * n.sqrt()];
                assert!(off.iter().all(|e| e.abs() < 1e-3), "{} row {row} point {i}: {off:?}", kind.name);
            }
        }
    }
}

/// Heights grow without a jump up to the highest wave, and break ever further out.
#[test]
fn height_has_no_step_and_an_end() {
    for kind in KINDS {
        let r = reef(kind);
        let mut last = wave(&r, 4.0, 0.0);
        for k in 0..200 {
            let w = wave(&r, 4.0 + 0.05 * k as f64, 0.0);
            assert!((0.0..0.06).contains(&(w.h - last.h)), "{}: {:.2} m, then {:.2} m", kind.name, last.h, w.h);
            assert!(w.h <= HIGHEST + 1e-9);
            assert!(w.layer != last.layer || w.at <= last.at + 1e-9, "{}: {:.2} m breaks further in", kind.name, w.h);
            last = w;
        }
        println!("{}: up to {:.1} m, breaking {:.0} m further out", kind.name, last.h, wave(&r, 4.5, 0.0).at - last.at);
        assert!(last.h > 8.8);
    }
}

/// A large wave gets the room it needs behind a small one while they can be seen, or it would lose its front:
/// it is levelled off over the last 12 m before the line between them, which moves over to the smaller as they close in
/// (`seam`, `sea_share` in water.wesl).
#[test]
fn large_waves_do_not_overtake() {
    for kind in KINDS {
        let r = reef(kind);
        for (ahead, behind) in [(3.0, 4.5), (4.5, 3.0), (3.0, 10.5), (10.5, 3.0), (10.5, 10.5)] {
            let (mut least, mut tight) = (f64::MAX, f64::MAX);
            let (a, b) = (wave(&r, ahead, 0.0), r.make_wave(&Arrival { t: 14.0, h: behind, period: 15.0, p: 0.0 }));
            // both are drawn, at more than half their height (`info` in water.rs)
            for t in 14 - 69..38 {
                for z in [-300.0, PEAK, 0.0, 120.0, 250.0] {
                    let gap = r.crest_x(&a, z, t as f64) - r.crest_x(&b, z, t as f64);
                    let (m, n) = (a.grown.powi(4), b.grown.powi(4));
                    let near = 1.0 - surfwave_sim::smoothstep(20.0, 70.0, gap);
                    let more = (m.max(n) / (m + n) - 0.5) * near;
                    let room = gap * (0.5 + more) + 24.0 * more + 2.0;
                    (least, tight) = (least.min(gap), tight.min(room));
                }
            }
            println!("{}: {:.1} m wave behind one of {:.1} m: at least {least:.0} m apart, the larger has {tight:.0} m of room", kind.name, b.h, a.h);
            // as good as all of those 12 m, even as the largest bore runs down a small one
            assert!(tight > 10.0 && least > -3.0);
        }
    }
}

/// The largest waves can be caught from the lineup and ridden to the end on every reef, on live water, unless
/// the swell runs against the peel.
#[test]
fn the_largest_waves_can_be_ridden() {
    let made: Vec<(&str, usize)> = std::thread::scope(|sc| {
        let rides: Vec<_> = KINDS.into_iter().flat_map(|kind| [0.005, 0.01, 0.015, 0.02, 0.025].map(|p| (kind, p))).map(|(kind, p)| (kind.name, sc.spawn(move || ride(kind, p)))).collect();
        rides.into_iter().map(|(name, r)| (name, r.join().unwrap() as usize)).collect()
    });
    for kind in KINDS {
        let n: usize = made.iter().filter(|m| m.0 == kind.name).map(|m| m.1).sum();
        println!("{}: {n} of 5 ridden to the end", kind.name);
        assert!(n >= 3, "{}: only {n} of 5", kind.name);
    }
}
fn ride(kind: &'static Break, p: f64) -> bool {
    let r = reef(kind);
    let w = wave(&r, 11.0, p);
    let (x, due) = r.break_point(&w, TAKE_OFF_Z);
    let (mut t, dt) = (due - TURN_FROM, 1.0 / 60.0);
    let mut s = Surfer::lineup(&r, w, x - outside(&w), TAKE_OFF_Z, t);
    let ways = [8.5, 7.5, 6.5, 5.5, 4.5, 3.5, 2.5].into_iter().flat_map(|lead| [0.0, 0.8, 1.8, 3.0].map(|help| Go { lead, help }));
    let go = ways.max_by(|a, b| s.rehearse(&r, &w, t, *a).total_cmp(&s.rehearse(&r, &w, t, *b))).unwrap();
    let mut water = Patch::new(&r, &s, t);
    while s.end.is_none() && t < due + 60.0 {
        let c = (s.stage == Stage::Prone).then(|| s.catch(&r, &w, t, TAKE_OFF_Z, go));
        for k in 0..2 {
            if s.end.is_none() {
                s.step(&r, t + 0.5 * k as f64 * dt, 0.5 * dt, c);
            }
        }
        t += dt;
        water.step(&r, &mut s, t, dt);
        assert!(s.pos.is_finite());
    }
    println!("{} {:.1} m, p {p}: {go:?}, {:.0} s on foot, top speed {:.1} m/s, {:?}", kind.name, w.h, s.time_up(), s.top_speed, s.end);
    s.end == Some(End::Channel)
}
