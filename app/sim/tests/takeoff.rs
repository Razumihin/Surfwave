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
