//! Waves peel both ways from the peak, and can be ridden both ways.
use surfwave_sim::{reef::*, spectrum::Arrival, surf::*, surfer::*};

const DT: f64 = 1.0 / 60.0;

fn data() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data")
}

/// On a reef turned round in a mirror a left is the same ride as the right was: nothing in the board, the
/// surfer or the pilot favours one side.
#[test]
fn a_left_is_a_right_in_a_mirror() {
    let right = Reef::load(&data());
    let mut left = Reef::load(&data());
    left.edge_x = (0..NZ).map(|i| right.edge(mirrored(Z0 + i as f64 * DZ, LEFT)) as f32).collect();
    // what is held after four seconds, as someone going right would: nothing, down, up, back foot; or the pilot rides
    for (what, keys) in [("pilot", None), ("no keys", Some((0.0, 0.0))), ("down", Some((1.0, 0.0))), ("up", Some((-1.0, 0.0))), ("stall", Some((0.0, -1.0))), ("jump", Some((9.0, 0.0)))] {
        let w = right.make_wave(&Arrival { t: 0.0, h: 2.6, period: 14.0, p: 0.01 });
        // the same moment at the peak
        let m = Wave { p: -w.p, t: w.t + 2.0 * PEAK * w.p, ..w };
        let mut a = Surfer::take_off_to(&right, w, RIGHT, w.t);
        let mut b = Surfer::take_off_to(&left, m, LEFT, w.t);
        let (mut t, mut worst, mut flew) = (w.t, 0f64, false);
        for k in 0..60 * 7 {
            let mut held = |s: &mut Surfer| {
                if what == "jump" && k >= 240 {
                    // down the face, hard up again and off the lip
                    let lean = if k < 294 { 1.0 } else if s.air.is_none() && k < 390 { -1.0 } else { 0.0 };
                    flew |= s.air.is_some() && s.side == LEFT;
                    return Some(s.hands(Keys { lean: s.side * lean, ..Default::default() }, DT));
                }
                keys.map(|(lean, weight)| s.hands(if what != "jump" && (240..264).contains(&k) { Keys { lean: s.side * lean, weight, ..Default::default() } } else { Keys::default() }, DT))
            };
            let (ca, cb) = (held(&mut a), held(&mut b));
            a.step(&right, t, DT, ca);
            b.step(&left, t, DT, cb);
            t += DT;
            assert_eq!(a.end, b.end, "{what} after {:.1} s", k as f64 * DT);
            if a.end.is_some() {
                break;
            }
            let there = glam::DVec3::new(b.pos.x, b.pos.y, mirrored(b.pos.z, LEFT));
            worst = worst.max(a.pos.distance(there));
            assert!((a.lean.x + b.lean.x).abs() < 0.05 && (a.roll + b.roll).abs() < 0.05 && (a.ahead - b.ahead).abs() < 0.5, "{what}: {:?} {:?}", a.lean, b.lean);
        }
        println!("{what}: {:.0} m along, never more than {:.1} cm apart, {:?}", a.pos.z - PEAK, worst * 100.0, a.end);
        assert!(worst < 0.5, "{what}: {worst:.2} m apart");
        assert!(flew == (what == "jump"));
    }
}

/// From the lineup N leads over to the other side of the peak, by paddling; the wave caught there is a left and is ridden to
/// the end of the reef, and the next wave from there is a left too.
#[test]
fn lefts_can_be_surfed() {
    let play = |swell: usize| -> (u32, String) {
        let mut s = Surf::new(&data(), swell, 11);
        let (cuts, mut made) = (s.cuts, 0);
        assert!(s.surfer.side == RIGHT && s.at_the_peak());
        s.to_the_peak();
        let mut out = format!("swell {swell} {}:", s.reef.kind.name);
        for n in 0..2 {
            let mut t = 0.0;
            if n > 0 {
                s.advance(DT, Some(Keys { go: true, ..Default::default() }));
            }
            while !s.riding() && s.surfer.end.is_none() && t < 90.0 {
                let was = s.surfer.pos;
                s.advance(DT, Some(Keys::default()));
                assert!((s.surfer.pos - was).with_y(0.0).length() < 1.3, "swell {swell}: jumped");
                t += DT;
            }
            assert!(s.surfer.stage == Stage::Prone || s.surfer.side == LEFT, "swell {swell}: up on a right at {:.0}", s.surfer.pos.z);
            let (from, mut foot) = (s.surfer.pos.z, 0.0);
            while s.riding() && foot < 60.0 {
                s.advance(DT, if foot > 1.0 { None } else { Some(Keys::default()) });
                foot += DT;
            }
            made += (s.surfer.end == Some(End::Reef)) as u32;
            out += &format!("  {t:.0} s to the wave, {foot:.0} s on foot, z {from:.0} to {:.0}, {:?}", s.surfer.pos.z, s.surfer.end);
            while s.surfer.end.is_some() || s.surfer.getting_on.is_some() {
                s.advance(DT, Some(Keys::default()));
            }
        }
        assert_eq!(s.cuts, cuts, "swell {swell}: cut");
        (made, out)
    };
    let play = &play;
    let swells = [0, 1, 3, 5, 8, 11, 13, 14];
    let all: Vec<_> = std::thread::scope(|sc| {
        let jobs: Vec<_> = swells.map(|w| sc.spawn(move || play(w))).into_iter().collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    all.iter().for_each(|(_, out)| println!("{out}"));
    let made: u32 = all.iter().map(|a| a.0).sum();
    println!("{made} of {} ridden to the end", 2 * swells.len());
    assert!(made as usize * 10 >= 2 * swells.len() * 6);
}

/// Pressing the same key again leads back, past the waves that break at the peak meanwhile; and it is where the surfer
/// lies that tells right from left.
#[test]
fn the_side_can_be_chosen() {
    let over = |s: &mut Surf, side: f64, what: &str| {
        s.to_the_peak();
        let mut t = 0.0;
        while (s.surfer.pos.z - take_off_z(side)).abs() > 5.0 {
            s.advance(DT, Some(Keys::default()));
            t += DT;
            assert!(s.surfer.end.is_none() && t < 45.0, "{what}: {:?} at {:.0} after {t:.0} s", s.surfer.end, s.surfer.pos);
        }
        assert!(s.side == side && s.surfer.side == side && s.surfer.stage == Stage::Prone, "{what}: at {:.0}", s.surfer.pos.z);
        t
    };
    let over = &over;
    std::thread::scope(|sc| {
        for (swell, seed) in [0, 3, 5, 8, 11, 13].into_iter().flat_map(|w| [(w, 5), (w, 11), (w, 23)]) {
            sc.spawn(move || {
                let mut s = Surf::new(&data(), swell, seed);
                let what = format!("swell {swell} seed {seed}");
                let took: Vec<f64> = [LEFT, RIGHT, LEFT, RIGHT, LEFT].map(|side| over(&mut s, side, &what)).into();
                println!("{what}: over in {took:.0?} s");
                // a new swell starts on the side last surfed
                s.set_swell(swell, seed + 1);
                assert!(s.surfer.side == LEFT && (s.surfer.pos.z - take_off_z(LEFT)).abs() < 1.0);
            });
        }
    });
}
