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
        for len in [0.10, 0.25, 0.8] {
            for lean in [-1.0, 1.0] {
                let (s, _, log) = ride(h, p, 5.4, |t| (t > 4.0).then(|| Keys { lean: if t < 4.0 + len { lean } else { 0.0 }, ..Default::default() }));
                let k = log.len().min(base.len()) - 1;
                let peak = log.iter().zip(&base).map(|(a, b)| (a.1 - b.1).to_degrees()).fold(0.0, |m: f64, d| if d * lean > m * lean { d } else { m });
                println!("   lean {lean:+} for {len:.2} s: turns {peak:+4.0} deg, height change {:+.2} of the wave after 1.4 s {:?}", log[k].2 - base[k].2, s.end);
                turned.push(peak.abs());
            }
        }
        assert!(turned[..2].iter().all(|t| (1.0..13.0).contains(t)), "a tap is a nudge");
        assert!(turned[4] > 28.0 && turned[5] > 35.0, "a hold is a carve");
    }
}
