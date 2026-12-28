//! The surfer stays where they are: nothing in play moves them but water, arms and legs.
use surfwave_sim::{body::PELVIS, reef::*, surf::*, surfer::*};

const DT: f64 = 1.0 / 60.0;
const GO: Keys = Keys { lean: 0.0, stick: false, weight: 0.0, crouch: false, go: true, toward: (0.0, 0.0) };

fn surf(swell: usize, seed: u64) -> Surf {
    Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), swell, seed)
}
fn toward(x: f64, z: f64) -> Keys {
    Keys { toward: (x, z), ..Default::default() }
}
/// Put someone on the board at station `z`, `x` there.
fn put(s: &mut Surf, x: f64, z: f64) {
    s.surfer = Surfer::lineup(&s.reef, s.under(x, z), x, z, s.t);
    assert!((s.surfer.pos.x - x).abs() < 1.0);
    s.advance(DT, Some(Keys::default()));
}
/// The hips in the world, which is where one sees the surfer.
fn hips(s: &Surf) -> glam::DVec3 {
    match &s.surfer.fall {
        Some(f) => f.pos,
        None => (s.board.0 + s.board.1 * (s.body.pose[PELVIS].pos + glam::Vec3::Y * RIDER_UP)).as_dvec3(),
    }
}
/// The clock does not run as it should.
fn hurried(s: &Surf) -> bool {
    s.crossing().is_some() || s.waiting()
}
/// One frame, making sure that nothing jumps.
fn step(s: &mut Surf, k: Option<Keys>, what: &str) {
    let (was, cuts, away) = (hips(s), s.cuts, s.crossing().is_some());
    s.advance(DT, k);
    let p = s.surfer.pos;
    let far = (hips(s) - was).with_y(0.0).length();
    // no faster than anyone rides, or than the eye can follow when the clock runs fast
    // (broken water throws a rider about)
    let torn = s.riding() && s.reef.broken(&s.surfer.wave, p.z, s.t) > 0.0;
    let most = if away { 1.3 } else if torn { 0.8 } else { 0.4 };
    assert!(far < most, "{what}: jumped {far:.2} m, {:?} {:?} rate {:.1} since {:.2}", s.surfer.stage, s.surfer.end, s.rate, s.since_end);
    assert!(s.cuts == cuts && p.is_finite(), "{what}: cut");
    // seen from close by, a sea that runs fast past a paddler looks as if it moved and not they
    assert!(s.rate < 1.01 || hurried(s), "{what}: the clock runs {:.1}x while paddling", s.rate);
    assert!(p.x < s.reef.shallows(p.z) + 4.0, "{what}: {:.0} m up the beach", p.x - s.reef.shallows(p.z));
}

/// Three waves in a row on every reef, with one key, falling on purpose or riding to the end: the
/// surfer gets up where they came off, and is seen all the way to the next wave.
#[test]
fn a_session_has_no_jumps() {
    let play = |swell: usize, seed: u64, fall: bool| {
        let mut s = surf(swell, seed);
        let mut out = format!("swell {swell} {} {}\n", s.reef.kind.name, if fall { "falling" } else { "riding on" });
        let (mut rode, mut slow, clock) = (0, 0f64, std::time::Instant::now());
        for n in 0..3 {
            let what = format!("swell {swell} seed {seed} fall {fall} wave {n}");
            let (from, mut t, mut fast, mut quick) = (s.surfer.pos, 0.0, 0.0, 1f64);
            step(&mut s, Some(GO), &what);
            while !s.riding() && s.surfer.end.is_none() && t < 90.0 {
                let c = std::time::Instant::now();
                step(&mut s, Some(Keys::default()), &what);
                slow = slow.max(c.elapsed().as_secs_f64() * 1e3);
                t += DT;
                fast += hurried(&s) as u8 as f64 * DT;
                quick = quick.max(s.rate);
            }
            let up = s.surfer.pos;
            let mut foot = 0.0;
            while s.surfer.end.is_none() && foot < 70.0 && s.surfer.stage == Stage::Up {
                if fall && foot > 5.0 {
                    s.surfer.balance = -1.0;
                }
                step(&mut s, if foot > 1.0 && !fall { None } else { Some(Keys::default()) }, &what);
                foot += DT;
            }
            rode += (foot > 3.0) as u32;
            let (end, off) = (s.surfer.end, hips(&s));
            while s.surfer.end.is_some() {
                step(&mut s, Some(Keys::default()), &what);
            }
            let on = s.surfer.pos;
            out += &format!("  from z {:4.0}: {t:4.1} s to the wave ({fast:.1} s of it fast, up to {quick:.0}x), up at z {:4.0}, {foot:4.1} s on foot, {end:?}, back on the board {:.1} m from there\n", from.z, up.z, (on - off).with_y(0.0).length());
            // gliding out covers some ground; a wave rolls a fallen surfer along
            assert!((on - off).with_y(0.0).length() < 30.0, "{what}");
        }
        out += &format!("  took {:.0} s, slowest frame {slow:.0} ms\n", clock.elapsed().as_secs_f64());
        (rode, out)
    };
    let play = &play;
    let all: Vec<(u32, String)> = std::thread::scope(|sc| {
        let jobs: Vec<_> = [(3, false), (5, true), (6, false), (6, true), (9, true), (11, false), (13, false), (13, true)].map(|(w, f)| sc.spawn(move || play(w, 11, f))).into_iter().collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    all.iter().for_each(|(_, out)| print!("{out}"));
    let rode: u32 = all.iter().map(|a| a.0).sum();
    println!("{rode} rides of {}", all.len() * 3);
    assert!(rode as usize * 10 >= all.len() * 3 * 7);
}

/// Paddling covers ground in every direction, and the surfer stays where it took them.
#[test]
fn paddling_gets_somewhere() {
    std::thread::scope(|sc| {
        for (x, z) in [(-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (0.7, 0.7)] {
            sc.spawn(move || {
                let mut s = surf(13, 11);
                let from = s.surfer.pos;
                for _ in 0..60 * 12 {
                    step(&mut s, Some(toward(x, z)), "paddling");
                }
                let there = s.surfer.pos;
                let far = (there - from).x * x + (there - from).z * z;
                for _ in 0..60 * 30 {
                    step(&mut s, Some(Keys::default()), "waiting");
                }
                let drift = (s.surfer.pos - there).with_y(0.0).length();
                println!("toward {x:+} {z:+}: {far:.0} m in 12 s, then {drift:.1} m away after half a minute");
                assert!(far > 22.0 || x > 0.0, "toward {x} {z}: {far}");
                assert!(drift < 9.0 || x > 0.0, "toward {x} {z}: drifted {drift}");
            });
        }
    });
}

/// Pointing anywhere stops the fast clock at once, and leaves the surfer there.
#[test]
fn a_trip_can_be_stopped() {
    let mut s = surf(13, 11);
    // far down the reef, by hand
    let x = s.reef.edge(230.0) + 160.0;
    put(&mut s, x, 230.0);
    s.advance(DT, Some(GO));
    assert!(s.crossing().is_some());
    for _ in 0..150 {
        step(&mut s, Some(Keys::default()), "on the way");
    }
    let (at, fast) = (s.surfer.pos, s.rate);
    println!("after 2.5 s at z {:.0}, {fast:.1}x", at.z);
    assert!(at.z < 215.0 && fast > 2.0);
    for _ in 0..30 {
        step(&mut s, Some(toward(0.0, 1.0)), "stopping");
    }
    assert!(!hurried(&s) && !s.going && s.rate == 1.0 && (s.surfer.pos - at).with_y(0.0).length() < 4.0);
}

/// Paddling for the beach the surfer keeps moving until a wave picks them up or the water runs out.
#[test]
fn the_beach_is_the_end() {
    for swell in [13, 7, 9] {
        let mut s = surf(swell, 11);
        // on the reef flat, inside the break
        let z = 40.0;
        let x = s.reef.shallows(z) - 30.0;
        put(&mut s, x, z);
        for _ in 0..60 * 40 {
            s.advance(DT, Some(toward(1.0, 0.0)));
            let p = s.surfer.pos;
            assert!(p.x < s.reef.shallows(p.z) + 4.0, "{}: {:.1} m too far in at z {:.1}, moving {:.1}, {:?} {:?}", s.reef.kind.name, p.x - s.reef.shallows(p.z), p.z, s.surfer.vel, s.surfer.stage, s.surfer.end);
        }
        println!("{}: {:.1} m from where it is too shallow", s.reef.kind.name, s.reef.shallows(s.surfer.pos.z) - s.surfer.pos.x);
        assert!(s.shallow());
    }
}

/// Someone who falls in the white water is rolled along a little, not taken to the beach: neither in the fall nor
/// afterwards, back on the board, by the waves that follow.
#[test]
fn white_water_lets_go() {
    let fall = |swell: usize, seed: u64| -> String {
        let mut s = surf(swell, seed);
        while s.surfer.time_up() < 4.0 {
            s.advance(DT, None);
        }
        // stall until the foam has them
        let mut t = 0.0;
        while s.surfer.end.is_none() && t < 30.0 {
            s.advance(DT, Some(Keys { weight: -1.0, ..Default::default() }));
            t += DT;
        }
        assert!(s.surfer.fall.is_some(), "swell {swell}: did not fall");
        let (from, end) = (hips(&s), s.surfer.end.unwrap());
        let what = format!("swell {swell} {end:?}");
        let (mut on, mut most) = (f64::NAN, 0f64);
        for _ in 0..60 * 40 {
            let was = s.surfer.pos;
            step(&mut s, Some(Keys::default()), &what);
            most = most.max(s.surfer.pos.x - from.x);
            if s.surfer.end.is_none() {
                if on.is_nan() {
                    on = s.surfer.pos.x - from.x;
                }
                // they go where their own speed takes them, not where a wave runs
                let (went, own) = ((s.surfer.pos.x - was.x) / DT, s.surfer.vel.x);
                assert!((went - own).abs() < 3.0 || s.surfer.getting_on.is_some(), "{what}: moved at {went:.1} m/s, going {own:.1}, {:.1} m from the crest, broken {:.2} white {:.2}, idx {:.1}, normal {:.2}, dive {:.2}, wave {:.1} m breaks {} age {:.1}", s.surfer.pos.x - s.reef.crest_x(&s.surfer.wave, s.surfer.pos.z, s.t), s.reef.broken(&s.surfer.wave, s.surfer.pos.z, s.t), s.reef.white(&s.surfer.wave, s.surfer.pos.z, s.t), s.surfer.idx, s.surfer.normal, s.surfer.dive.x, s.surfer.wave.h, s.surfer.wave.breaks, -s.due());
            }
        }
        let far = s.surfer.pos.x - from.x;
        let line = format!("{what}: {on:.0} m toward the beach by the time they were back on the board, {far:.0} m after 40 s, at most {most:.0} m");
        assert!(on < 25.0 && far < 25.0 && most < 35.0, "{line}");
        line
    };
    let fall = &fall;
    std::thread::scope(|sc| {
        let jobs: Vec<_> = [(3, 11), (5, 11), (6, 11), (9, 11), (11, 5), (13, 11), (13, 5)].map(|(w, s)| sc.spawn(move || fall(w, s))).into_iter().collect();
        jobs.into_iter().for_each(|j| println!("{}", j.join().unwrap_or_else(|e| std::panic::resume_unwind(e))));
    });
}

/// Left alone in front of the beach for a minute, wave after wave, nobody ends up on it, and they float on the
/// water that is there: far in, little is left of the waves.
#[test]
fn waves_carry_nobody_up_the_beach() {
    std::thread::scope(|sc| {
        for swell in [3, 6, 9, 13] {
            sc.spawn(move || {
                let mut s = surf(swell, 11);
                let x = s.reef.shallows(40.0) - 20.0;
                put(&mut s, x, 40.0);
                let (mut most, mut high) = (f64::MIN, 0f64);
                for _ in 0..60 * 60 {
                    s.advance(DT, Some(Keys::default()));
                    let p = s.surfer.pos;
                    most = most.max(p.x - s.reef.shallows(p.z));
                    high = high.max(p.y);
                }
                println!("{}: at most {most:.1} m past where it gets too shallow, lifted {high:.1} m", s.reef.kind.name);
                assert!(most < 4.0, "{}: {most:.0} m up the beach", s.reef.kind.name);
            });
        }
    });
}

/// Space on the wave lets it go; the surfer is back on the board near there.
#[test]
fn a_wave_can_be_let_go() {
    let mut s = surf(13, 11);
    while s.surfer.time_up() < 4.0 {
        step(&mut s, None, "riding");
    }
    let at = s.surfer.pos;
    step(&mut s, Some(GO), "stepping off");
    assert!(s.surfer.end == Some(End::Off));
    while s.surfer.end.is_some() {
        step(&mut s, Some(Keys::default()), "in the water");
    }
    let far = (s.surfer.pos - at).with_y(0.0).length();
    println!("back on the board {far:.1} m from where they stepped off");
    assert!(far < 15.0 && s.surfer.stage == Stage::Prone);
}

/// Wherever one can paddle there is water, whatever the waves are doing: nobody is snatched away in a lull.
#[test]
fn there_is_water_everywhere() {
    for swell in [1, 5, 9, 10] {
        let mut s = surf(swell, 11);
        for _ in 0..400 {
            s.t += 3.7;
            if s.t > s.waves.back().unwrap().t - 120.0 {
                s.advance(DT, None);
            }
            for z in [s.reef.kind.left_end - 60.0, -200.0, -65.0, 60.0, 200.0, s.reef.kind.ride_end + 60.0] {
                let line = s.reef.edge(z) + BREAKS_AT;
                for x in [line - 125.0, line - 60.0, line - 20.0, line + 40.0, s.reef.shallows(z)] {
                    let w = s.under(x, z);
                    let p = s.reef.profile(&w, s.reef.index_at(&w, x, z, s.t), z, s.t);
                    // (in torn foam `index_at` is now and then half a metre off; where water is missing it is many)
                    assert!((p.x - x).abs() < 1.0 && p.y.abs() < 10.0, "swell {swell} at {x:.0} {z:.0}: water at {:.1} {:.1}, wave {w:?}", p.x, p.y);
                }
            }
        }
    }
}

/// There is water between the break and the shallows wherever it is ridden.
#[test]
fn rides_do_not_run_aground() {
    for kind in [&CORAL, &BOULDERS, &LAVA] {
        let r = Reef::load_kind(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), kind);
        for z in (kind.left_end as i32..=kind.ride_end as i32).step_by(5) {
            let room = r.shallows(z as f64) - r.edge(z as f64) - BREAKS_AT;
            assert!(room > 40.0, "{}: {room:.0} m at {z}", kind.name);
        }
    }
}
