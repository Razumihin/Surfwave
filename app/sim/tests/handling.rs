//! How the board answers a human at the keys.
use surfwave_sim::{patch::Patch, reef::*, spectrum::Arrival, surfer::*};

fn ride(h: f64, p: f64, seconds: f64, keys: impl Fn(f64) -> Option<Keys>) -> (Surfer, f64, Vec<(f64, f64, f64)>) {
    let reef = Reef::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"));
    let w = reef.make_wave(&Arrival { t: 0.0, h, period: 14.0, p });
    let mut s = Surfer::take_off(&reef, w, w.t);
    let mut water = Patch::new(&reef, &s, w.t);
    let (dt, mut t, mut log) = (1.0 / 60.0, 0.0, vec![]);
    while t < seconds && s.end.is_none() {
        let c = keys(t).map(|k| s.hands(k, dt));
        s.step(&reef, w.t + t, dt / 2.0, c);
        s.step(&reef, w.t + t + dt / 2.0, dt / 2.0, c);
        t += dt;
        water.step(&reef, &mut s, w.t + t, dt);
        log.push((t, s.heading, s.pos.y / w.crest_h));
    }
    (s, t, log)
}

/// Let go and the board holds its line; a tap nudges, a hold carves, evenly both ways.
#[test]
fn keys_are_predictable() {
    for (h, p) in [(2.0, 0.012), (2.6, 0.015), (3.4, 0.02)] {
        let off = |t: f64| (t > 4.0).then(Keys::default);
        let (s, t, log) = ride(h, p, 14.0, off);
        let (lo, hi) = log.iter().filter(|l| l.0 > 5.0).fold((9.0f64, 0.0f64), |a, l| (a.0.min(l.2), a.1.max(l.2)));
        println!("h {h}: keys released at 4 s, still riding at {t:.1} s: {:?}; height stays within {lo:.2}..{hi:.2} of the wave", s.end.is_none());
        assert!(s.end.is_none() && hi - lo < 0.35);
        let (_, _, base) = ride(h, p, 5.4, off);
        let mut turned = vec![];
        for len in [0.10, 0.25, 0.5, 0.8, 1.0] {
            for lean in [-1.0, 1.0] {
                let (s, _, log) = ride(h, p, 5.4, |t| (t > 4.0).then(|| Keys { lean: if t < 4.0 + len { lean } else { 0.0 }, ..Default::default() }));
                let k = log.len().min(base.len()) - 1;
                let peak = log.iter().zip(&base).map(|(a, b)| (a.1 - b.1).to_degrees()).fold(0.0, |m: f64, d| if d * lean > m * lean { d } else { m });
                println!("   lean {lean:+} for {len:.2} s: turns {peak:+4.0} deg, height change {:+.2} of the wave after 1.4 s {:?}", log[k].2 - base[k].2, s.end);
                turned.push(peak.abs());
            }
        }
        assert!(turned[..4].iter().all(|t| (1.0..9.0).contains(t)), "a tap is a nudge");
        assert!(turned[4..6].iter().all(|t| (6.0..20.0).contains(t)), "a short press is still fine steering");
        assert!(turned[8] > 28.0 && turned[9] > 28.0, "a hold is a carve");
    }
}

/// A player keeps the board near the top of the wave with short presses, looking only now and then.
#[test]
fn the_top_of_the_wave_can_be_held() {
    for (h, p) in [(2.0, 0.012), (2.6, 0.015), (3.4, 0.02)] {
        for goal in [0.75, 0.85, 0.92] {
            let reef = Reef::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"));
            let w = reef.make_wave(&Arrival { t: 0.0, h, period: 14.0, p });
            let mut s = Surfer::take_off(&reef, w, w.t);
            let mut water = Patch::new(&reef, &s, w.t);
            let (dt, mut t, mut press, mut log) = (1.0 / 60.0, 0.0, (0.0, 0.0), vec![]);
            let mut next = 4.0;
            while t < 14.0 && s.end.is_none() {
                if t > next {
                    // up the face is the rider's right
                    let off = goal - (s.pos.y + 0.5 * s.vel.y) / w.crest_h;
                    press = (-off.signum(), if off.abs() < 0.05 { 0.0 } else { t + (off.abs() * 1.2).clamp(0.08, 0.4) });
                    next = t + 0.6;
                }
                let k = Keys { lean: if t < press.1 { press.0 } else { 0.0 }, ..Default::default() };
                let c = (t > 4.0).then(|| s.hands(k, dt));
                s.step(&reef, w.t + t, dt / 2.0, c);
                s.step(&reef, w.t + t + dt / 2.0, dt / 2.0, c);
                t += dt;
                water.step(&reef, &mut s, w.t + t, dt);
                if t > 6.0 { log.push(s.pos.y / w.crest_h); }
            }
            let mean = log.iter().sum::<f64>() / log.len() as f64;
            let sd = (log.iter().map(|y| (y - mean).powi(2)).sum::<f64>() / log.len() as f64).sqrt();
            println!("h {h} goal {goal}: {t:.1} s, mean {mean:.2} sd {sd:.3} max {:.2} {:?}", log.iter().fold(0.0f64, |a, b| a.max(*b)), s.end);
            // the thin top of a small wave throws the board over; elsewhere high lines are safe
            assert!((s.end.is_none() && sd < 0.08) || (h < 2.5 && goal > 0.8), "h {h} goal {goal}");
        }
    }
}

/// A stick leans the board by degrees: the further it is pushed the more it turns, at once and not only after a while, and
/// all the way over is as hard as a key can carve.
#[test]
fn a_stick_leans_by_degrees() {
    let turn = |k: Keys, long: f64| {
        let (_, _, log) = ride(2.6, 0.015, 5.0, |t| (t > 4.0).then(|| if t < 4.0 + long { k } else { Keys::default() }));
        let (_, _, base) = ride(2.6, 0.015, 5.0, |t| (t > 4.0).then(Keys::default));
        log.iter().zip(&base).map(|(a, b)| (a.1 - b.1).to_degrees()).fold(0.0, f64::max)
    };
    let stick = |lean: f64| turn(Keys { lean, stick: true, ..Default::default() }, 0.4);
    let (little, half, full, key) = (stick(0.2), stick(0.5), stick(1.0), turn(Keys { lean: 1.0, ..Default::default() }, 0.4));
    println!("0.4 s of stick turns {little:.0} deg at a fifth, {half:.0} at half, {full:.0} all the way; a key {key:.0}");
    assert!(little > 1.0 && half > 1.5 * little && full > 1.4 * half && full > key);
}
