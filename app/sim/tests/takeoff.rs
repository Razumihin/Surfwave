//! Where and when a paddler can catch these waves.
use surfwave_sim::{patch::Patch, reef::*, spectrum::Arrival, surfer::*};

fn reef() -> Reef {
    Reef::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"))
}

/// Sit `off` metres outside the break, start paddling `lead` seconds before the wave stands up
/// (or never), stand when gliding. Returns what happened and seconds on foot.
fn attempt(r: &Reef, h: f64, p: f64, off: f64, lead: f64, paddle: bool) -> (char, f64) {
    let w = r.make_wave(&Arrival { t: 0.0, h, period: 14.0, p });
    let (x, due) = r.break_point(&w, TAKE_OFF_Z);
    let (mut t, dt) = (due - lead, 1.0 / 60.0);
    let mut s = Surfer::lineup(r, w, x - off, TAKE_OFF_Z, t);
    s.heading = std::f64::consts::FRAC_PI_2;
    s.sit = Spring::default();
    let mut water = Patch::new(r, &s, t);
    while s.end.is_none() && s.time_up() < 6.0 {
        if s.stage == Stage::Prone && t > due + 4.0 {
            return ('-', 0.0);
        }
        let c = (s.stage == Stage::Prone).then(|| Controls { stroke: paddle as u8 as f64, stand: s.gliding(), ..Default::default() });
        s.step(r, t, dt / 2.0, c);
        s.step(r, t + dt / 2.0, dt / 2.0, c);
        t += dt;
        water.step(r, &mut s, t, dt);
    }
    let end = match s.end {
        None => '#',
        Some(End::Lip) => 'l',
        Some(End::Pitched) => 'f',
        Some(End::Pearl) => 'p',
        Some(End::Whitewater) => 'w',
        Some(End::Lost) => 'o',
        _ => 'b',
    };
    (end, s.time_up())
}

/// There is a take-off spot for every size, it is a window and not a point, and it takes
/// paddling: the same surfer drifting is not picked up.
#[test]
fn waves_can_be_caught_by_paddling() {
    let r = reef();
    println!("# riding 6 s later, l lip, f pitched, p pearl, w whitewater, o lost, - never caught;  50 .. 6 m outside the break");
    let sizes = [(1.7, 0.01), (2.1, 0.02), (2.6, 0.0), (2.6, 0.02), (3.1, 0.01), (3.6, 0.01), (4.4, 0.01)];
    let r = &r;
    let rows: Vec<(f64, f64, [String; 3])> = std::thread::scope(|sc| {
        let jobs: Vec<_> = sizes
            .into_iter()
            .map(|(h, p)| {
                sc.spawn(move || {
                    let row = |lead, paddle| -> String { (0..12).map(|i| attempt(r, h, p, 50.0 - 4.0 * i as f64, lead, paddle).0).collect() };
                    (h, p, [row(PADDLE_FROM, true), row(PADDLE_FROM - 1.5, true), row(PADDLE_FROM, false)])
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    for (h, p, [on, late, drift]) in rows {
        println!("h {h} p {p:4}: paddling {on}   starting later {late}   drifting {drift}");
        assert!(!drift.contains('#'), "h {h}");
        assert!(on.contains('#') || h > 4.0, "h {h}: only the heaviest may be beyond the autopilot");
    }
}

/// Players of every kind get riding: one key is enough, and neither a late decision nor paddling
/// off first spoils it.
#[test]
fn a_player_can_catch_waves() {
    let kinds = ["taps go", "taps go late", "paddles for the beach", "wanders off first"];
    let play = |kind: usize, swell: usize, seed: u64| -> f64 {
        let mut s = surfwave_sim::surf::Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), swell, seed);
        let (start, mut foot) = (s.t, 0.0);
        while s.t - start < 90.0 && s.surfer.end.is_none() && foot < 5.0 {
            let (since, due) = (s.t - start, s.due());
            let mut k = Keys::default();
            match kind {
                0 => k.go = (0.5..0.6).contains(&since),
                1 => k.go = (5.0..6.0).contains(&due),
                2 if due < 6.5 => k.toward = (1.0, 0.0),
                3 if since < 5.0 => k.toward = [(1.0, 0.0), (0.0, 1.0), (-0.7, -0.7), (0.0, -1.0)][seed as usize % 4],
                3 => k.go = since < 5.6,
                _ => {}
            }
            if s.surfer.stage == Stage::Up {
                // the beach paddler is slow to let go of the key, which now means "weight back"
                k = Keys { weight: if kind == 2 && foot < 1.5 { -1.0 } else { 0.0 }, ..Default::default() };
                foot += 1.0 / 60.0;
            }
            s.advance(1.0 / 60.0, Some(k));
        }
        foot
    };
    let play = &play;
    let rows: Vec<Vec<f64>> = std::thread::scope(|sc| {
        let jobs: Vec<Vec<_>> = (0..4).map(|kind| [1, 2, 4, 6, 9, 13].into_iter().flat_map(|swell| [5, 6].map(|seed| sc.spawn(move || play(kind, swell, seed)))).collect()).collect();
        jobs.into_iter().map(|row| row.into_iter().map(|j| j.join().unwrap()).collect()).collect()
    });
    let mut good = 0;
    for (kind, row) in kinds.iter().zip(&rows) {
        let (stood, rode) = (row.iter().filter(|r| **r > 0.0).count(), row.iter().filter(|r| **r >= 4.9).count());
        println!("{kind}: stood up {stood} of {}, still riding after 5 s {rode}", row.len());
        good += rode;
    }
    assert!(rows[0].iter().filter(|r| **r > 0.0).count() >= 9, "one key is enough");
    assert!(good * 10 >= 48 * 6, "most players get a real ride");
}

/// The go key with the wave right there stands up on it at once: for someone who paddles for it on their own, for
/// someone who is being taken to it, and on a wave that the game has just let go by.
#[test]
fn a_player_can_stand_up_themselves() {
    let kinds = ["paddles in and stands", "asks for a wave, then stands", "takes one that was let go by"];
    // seconds on foot, and before the wave broke that they said so; None if it never came to that
    let play = |kind: usize, swell: usize, side: f64| -> Option<(f64, f64)> {
        let mut s = surfwave_sim::surf::Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), swell, 11);
        s.side = side;
        s.skip();
        let (start, mut said, mut foot, mut at) = (s.t, None, 0.0, 0.0);
        while s.t - start < 120.0 && foot < 5.0 && (s.surfer.end.is_none() || foot == 0.0) {
            let due = s.due();
            let mut k = Keys::default();
            if s.surfer.stage == Stage::Up {
                foot += 1.0 / 60.0;
            } else if said.is_none() {
                match kind {
                    0 if due < 6.0 => k.toward = (1.0, 0.0),
                    1 => k.go = s.t - start < 0.1,
                    2 => k.go = !s.going && (s.t * 5.0) as i64 % 2 == 0,
                    _ => {}
                }
                let now = if kind == 2 { s.t - s.passed < 1.0 } else { (0.0..1.8).contains(&due) };
                if now && s.at_hand().is_some() {
                    k.go = true;
                    said = Some(s.t);
                    at = due;
                }
            }
            s.advance(1.0 / 60.0, Some(k));
            if said.is_some_and(|t| s.t - t < 0.02) {
                assert!(s.daring || s.surfer.stage == Stage::Up, "swell {swell}: nothing happened");
            }
            if said.is_some_and(|t| s.t - t > 6.0) && foot == 0.0 {
                break;
            }
        }
        said.map(|_| (foot, at))
    };
    let play = &play;
    let rows: Vec<Vec<Option<(f64, f64)>>> = std::thread::scope(|sc| {
        let jobs: Vec<Vec<_>> = (0..3).map(|kind| [1, 2, 5, 9, 14].into_iter().flat_map(|swell| [1.0, -1.0].map(|side| sc.spawn(move || play(kind, swell, side)))).collect()).collect();
        jobs.into_iter().map(|row| row.into_iter().map(|j| j.join().unwrap()).collect()).collect()
    });
    for (kind, row) in kinds.iter().zip(&rows) {
        let tried: Vec<_> = row.iter().flatten().collect();
        let (stood, rode) = (tried.iter().filter(|r| r.0 > 0.0).count(), tried.iter().filter(|r| r.0 >= 4.9).count());
        println!("{kind}: tried {}, stood up {stood}, still riding after 5 s {rode}   {:.1?}", tried.len(), tried.iter().map(|r| r.0).collect::<Vec<_>>());
        // (what the game lets go by mostly throws them, but it is theirs to try)
        assert!(stood * 10 >= tried.len() * 8 && !tried.is_empty(), "{kind}");
        assert!(rode * 10 >= tried.len() * 7 || kind.contains("let go by"), "{kind}");
    }
}

/// Whoever asks for a wave gets one of the next few, on seas of every size, and not only the best of a set.
#[test]
fn few_waves_are_let_by() {
    let play = |swell: usize, side: f64| -> (i32, i32) {
        let mut s = surfwave_sim::surf::Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), swell, 11);
        s.side = side;
        s.skip();
        let (start, mut rides, mut by) = (s.t, 0, 0);
        while s.t - start < 70.0 {
            let asked = s.t;
            let mut k = Keys { go: true, ..Default::default() };
            while !s.riding() && s.surfer.end.is_none() && s.t - asked < 90.0 {
                let was = s.t;
                s.advance(1.0 / 60.0, Some(k));
                k.go = false;
                let z = s.surfer.pos.z;
                by += s.waves.iter().filter(|w| w.breaks && (was..s.t).contains(&s.reef.break_point(w, z).1)).count() as i32;
            }
            rides += s.riding() as i32;
            // off again after five seconds, to ask for the next from there
            while s.surfer.end.is_some() || s.surfer.stage == Stage::Up || s.surfer.getting_on.is_some() {
                if s.surfer.time_up() > 5.0 && s.surfer.end.is_none() {
                    s.surfer.balance = -1.0;
                }
                s.advance(1.0 / 60.0, Some(Keys::default()));
            }
        }
        (rides, by)
    };
    let play = &play;
    let all: Vec<_> = std::thread::scope(|sc| {
        let jobs: Vec<_> = [3, 8, 9, 11].into_iter().flat_map(|swell| [1.0, -1.0].map(|side| (swell, side, sc.spawn(move || play(swell, side))))).collect();
        jobs.into_iter().map(|(swell, side, j)| (swell, side, j.join().unwrap())).collect()
    });
    for (swell, side, (rides, by)) in &all {
        println!("swell {swell} side {side:+}: {rides} rides, {by} waves went by");
    }
    let (rides, by) = all.iter().fold((0, 0), |a, r| (a.0 + r.2.0, a.1 + r.2.1));
    println!("{rides} rides, {by} went by");
    assert!(by * 10 < rides * 15, "{by} waves let by for {rides} rides");
}

/// Paddling goes where the player points, from any heading.
#[test]
fn paddles_where_pointed() {
    let mut s = surfwave_sim::surf::Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), 1, 5);
    for (x, z) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        s.skip();
        let from = s.surfer.pos;
        for _ in 0..60 * 7 {
            s.advance(1.0 / 60.0, Some(Keys { toward: (x, z), ..Default::default() }));
        }
        let went = s.surfer.pos - from;
        println!("pointed {x:+} {z:+}: went {:+.1} {:+.1} m in 7 s", went.x, went.z);
        assert!(went.x * x + went.z * z > 3.0 && !s.going);
    }
}
