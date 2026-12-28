//! Off the lip: fast enough up the face the board leaves the water, and comes down again.
use surfwave_sim::{patch::Patch, reef::*, spectrum::Arrival, surf::*, surfer::*};

const DT: f64 = 1.0 / 60.0;

fn data() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data")
}

/// What the rider holds: nothing up to here, then down the face, hard up it until in the air, and there this.
struct Try {
    down: f64,
    spin: f64,
    /// Up the face for ever, in the air too.
    keep: bool,
}

/// Highest above the water, turned (rad), where it came down from the crest (m shoreward), and what came of it.
fn jump(r: &Reef, h: f64, side: f64, by: Try) -> (f64, f64, f64, Surfer) {
    let w = r.make_wave(&Arrival { t: 0.0, h, period: 14.0, p: 0.005 });
    let mut s = Surfer::take_off_to(r, w, side, w.t);
    let (mut t, mut live) = (w.t, Patch::new(r, &s, w.t));
    let (mut high, mut turned, mut down, mut after) = (0f64, 0.0, f64::NAN, 0.0);
    while s.end.is_none() && t < w.t + 14.0 && after < 1.5 {
        let since = t - w.t - 4.5;
        let lean = if since < 0.0 || !down.is_nan() { 0.0 } else if since < by.down { 1.0 } else if let (Some(a), false) = (s.air, by.keep) { if a.age > 0.1 && a.turned.abs() < 4.6 { by.spin } else { 0.0 } } else { -1.0 };
        let (was, flying) = (s.pos, s.air.is_some());
        for i in 0..2 {
            let c = s.hands(Keys { lean: side * lean, ..Default::default() }, DT / 2.0);
            if s.end.is_none() {
                s.step(r, t + i as f64 * DT / 2.0, DT / 2.0, Some(c));
            }
        }
        t += DT;
        live.step(r, &mut s, t, DT);
        assert!(s.pos.distance(was) < 0.32, "h {h}: jumped {:.2} m in a frame", s.pos.distance(was));
        if let Some(a) = s.air {
            (high, turned) = (high.max(a.above), a.turned);
        } else if flying {
            down = s.pos.x - r.crest_x(&w, s.pos.z, t);
        }
        after += !down.is_nan() as u8 as f64 * DT;
    }
    (high, turned, down, s)
}

/// A bottom turn and a hard carve up take the board off the lip, on either side; it comes down on the face and the ride
/// goes on. The key still held from the climb does not turn them away.
#[test]
fn the_lip_is_a_ramp() {
    let r = &Reef::load(&data());
    std::thread::scope(|sc| {
        for (h, side, keep) in [2.0, 2.4, 2.8, 3.2].into_iter().flat_map(|h| [(h, RIGHT, false), (h, LEFT, false), (h, RIGHT, true)]) {
            sc.spawn(move || {
                let (high, turned, down, s) = jump(r, h, side, Try { down: 0.9, spin: 0.0, keep });
                println!("h {h} side {side:+} keep {keep}: {high:.1} m up, turned {:.0} deg, down {down:.1} m before the crest, then {:?}", turned.to_degrees(), s.end);
                assert!(high > 0.15 && high < 3.0 && down > 0.0 && s.end.is_none());
            });
        }
    });
}

/// Pressed again in the air the key turns them; with height enough all the way round.
#[test]
fn one_can_spin() {
    let r = &Reef::load(&data());
    let mut round = 0;
    for (h, side) in [(2.0, RIGHT), (2.2, RIGHT), (2.4, RIGHT), (1.8, LEFT), (2.0, LEFT)] {
        for spin in [-1.0, 1.0] {
            let (high, turned, _, s) = jump(r, h, side, Try { down: 0.9, spin, keep: false });
            println!("h {h} side {side:+} spin {spin:+}: {high:.1} m up, turned {:.0} deg, {:?}", turned.to_degrees(), s.end);
            assert!(turned.abs() > 1.5);
            round += (s.end.is_none() && turned.abs() > 4.7) as u32;
        }
    }
    println!("{round} of 10 all the way round and landed");
    assert!(round >= 3);
}

/// Nobody takes off who does not mean to: the pilot, and a rider who only holds the line, stay on the water.
#[test]
fn an_easy_ride_stays_on_the_water() {
    let r = &Reef::load(&data());
    std::thread::scope(|sc| {
        for (h, pilot) in [1.7, 2.4, 3.2, 4.4, 6.0].into_iter().flat_map(|h| [(h, true), (h, false)]) {
            sc.spawn(move || {
                let w = r.make_wave(&Arrival { t: 0.0, h, period: 14.0, p: 0.01 });
                let (mut s, mut t) = (Surfer::take_off(r, w, w.t), w.t);
                while s.end.is_none() && t < w.t + 30.0 {
                    let c = (!pilot).then(|| s.hands(Keys::default(), DT / 2.0));
                    s.step(r, t, DT / 2.0, c);
                    t += DT / 2.0;
                    assert!(s.air.is_none(), "h {h} pilot {pilot}: in the air after {:.1} s", t - w.t);
                }
            });
        }
    });
}

/// Out over the back the wave leaves them behind on calm water: they slow down and lie down on the board. No tumble.
#[test]
fn over_the_back_is_no_fall() {
    std::thread::scope(|sc| {
        for (swell, side, seed) in [(13, RIGHT, 11), (13, LEFT, 11), (3, RIGHT, 5), (8, LEFT, 11), (11, RIGHT, 11), (5, RIGHT, 11)] {
            sc.spawn(move || {
                let mut s = Surf::new(&data(), swell, seed);
                s.side = side;
                s.skip();
                while s.surfer.time_up() < 4.5 {
                    s.advance(DT, None);
                }
                let mut t = 0.0;
                // up and over, without a run at it
                while s.surfer.end.is_none() && t < 12.0 {
                    let up = s.surfer.pos.x > s.reef.crest_x(&s.surfer.wave, s.surfer.pos.z, s.t) - 0.5;
                    s.advance(DT, Some(Keys { lean: if up && s.surfer.air.is_none() { -side } else { 0.0 }, ..Default::default() }));
                    t += DT;
                }
                let end = s.surfer.end;
                assert!(end == Some(End::Over) && s.surfer.fall.is_none(), "swell {swell} side {side}: {end:?} after {t:.1} s");
                let from = s.surfer.pos;
                for _ in 0..60 * 3 {
                    let was = s.board.0;
                    s.advance(DT, Some(Keys::default()));
                    assert!(s.surfer.fall.is_none() && s.board.0.distance(was) < 0.2, "swell {swell}");
                }
                println!("swell {swell} side {side:+}: {end:?} after {t:.1} s, {:.0} m on lying on the board", s.surfer.pos.distance(from));
                assert!(s.surfer.stage == Stage::Prone && s.surfer.end.is_none());
            });
        }
    });
}

/// In play, on every reef and either side: a run at the lip takes most people off it and back onto the face, still riding.
#[test]
fn jumps_come_back_to_the_wave() {
    let play = |swell: usize, side: f64| -> bool {
        let mut s = Surf::new(&data(), swell, 11);
        s.side = side;
        s.skip();
        while s.surfer.time_up() < 5.0 {
            s.advance(DT, None);
        }
        let (mut t, mut since, mut top) = (0.0, 0.0, 0f64);
        while s.surfer.end.is_none() && t < 6.0 && since < 1.5 {
            let lean = if t < 0.9 { side } else if s.surfer.air.is_none() && top == 0.0 { -side } else { 0.0 };
            s.advance(DT, Some(Keys { lean, ..Default::default() }));
            top = s.surfer.air.map_or(top, |a| a.height().max(1e-3));
            t += DT;
            since += s.surfer.landed.is_some() as u8 as f64 * DT;
        }
        println!("swell {swell} side {side:+}: {top:.1} m up, {:?}", s.surfer.end);
        top > 0.2 && s.surfer.end.is_none()
    };
    let play = &play;
    let good: usize = std::thread::scope(|sc| {
        let jobs: Vec<_> = [1, 3, 4, 6, 8, 11, 13, 14].into_iter().flat_map(|w| [RIGHT, LEFT].map(|side| sc.spawn(move || play(w, side)))).collect();
        jobs.into_iter().map(|j| j.join().unwrap() as usize).sum()
    });
    println!("{good} of 16 back on the face");
    assert!(good >= 10);
}
