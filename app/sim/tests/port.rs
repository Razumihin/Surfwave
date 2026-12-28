use serde::Deserialize;
use std::path::PathBuf;
use surfwave_sim::{reef::*, spectrum::*, surf::Surf, surfer};

#[path = "reference/point_board.rs"]
#[allow(dead_code)]
mod point_board;

fn data() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data")
}

#[derive(Deserialize)]
struct Ride {
    wave: Arrival,
    path: Vec<[f64; 3]>,
    result: String,
    seconds: f64,
    end_z: f64,
}

/// The prototype cut higher waves down to what fits the reef; here they break further out (tests/large.rs).
fn as_in_godot(a: Arrival) -> Arrival {
    Arrival { h: a.h.min(0.76 * D), ..a }
}

/// The original point board on the same waves must repeat the Godot rides: this checks the
/// reef, wave library and sampling.
#[test]
fn rides_match_godot() {
    use point_board::Surfer;
    let reef = Reef::load(&data());
    let rides: Vec<Ride> = serde_json::from_str(include_str!("godot_rides.json")).unwrap();
    let mut worst: f64 = 0.0;
    for (n, r) in rides.iter().enumerate() {
        let w = reef.make_wave(&as_in_godot(r.wave));
        let mut t = w.t;
        let mut s = Surfer::take_off(&reef, w, t);
        let (mut k, mut path) = (0, vec![]);
        while s.end.is_none() && k < 3600 {
            s.step(&reef, t, 1.0 / 120.0, None);
            s.step(&reef, t + 1.0 / 120.0, 1.0 / 120.0, None);
            t += 1.0 / 60.0;
            k += 1;
            if k % 60 == 0 {
                path.push(s.pos);
            }
        }
        let off = path.iter().zip(&r.path).map(|(a, b)| (a.x - b[0]).abs().max((a.y - b[1]).abs()).max((a.z - b[2]).abs())).fold(0.0, f64::max);
        println!("{n:2} h={:.2} {:>5.2}s vs {:>5.2}s  max offset {off:.4} m  {}", r.wave.h, k as f64 / 60.0, r.seconds, s.end.unwrap().text());
        assert_eq!(s.end.unwrap().text(), r.result, "ride {n}");
        assert!((s.pos.z - r.end_z).abs() < 0.5, "ride {n} ended at {} not {}", s.pos.z, r.end_z);
        worst = worst.max(off);
    }
    println!("{} rides, worst offset {worst:.4} m", rides.len());
    assert!(worst < 0.25);
}

/// H1/3 of the individual waves should equal the spectrum's own Hs.
#[test]
fn wave_heights_match_spectrum() {
    let surf = Surf::new(&data(), 0, 7);
    let check = |name: &str, mut s: Spectrum| {
        let mut h: Vec<f64> = (0..1500).map(|_| s.next_wave().h).collect();
        h.sort_by(|a, b| b.total_cmp(a));
        let third = h[..500].iter().sum::<f64>() / 500.0;
        println!("{name}: Hs {:.2}, H1/3 {third:.2}", s.hs_reef);
        assert!((third / s.hs_reef - 1.0).abs() < 0.08, "{name}");
    };
    for b in &surf.buoys {
        check(&format!("{} {}", b.name, b.label), Spectrum::buoy(D, b, 7));
    }
    check("ideal", Spectrum::ideal(D, 1.8, 15.0, 28.0, 7));
}

/// Whole sessions on every swell, live water included: wait, paddle, catch, ride, repeat.
#[test]
fn sessions_run() {
    std::thread::scope(|scope| {
        for k in 0..12 {
            scope.spawn(move || {
                let mut s = Surf::new(&data(), k, 11);
                let (mut frames, mut falls, mut stood) = (0, 0, 0.0);
                while s.rides < 4 && frames < 60 * 60 * 6 {
                    let was = s.since_end;
                    s.advance(1.0 / 60.0, None);
                    frames += 1;
                    falls += (s.since_end < was && s.surfer.stage == surfer::Stage::Prone) as u32;
                    stood += s.riding() as u32 as f64 / 60.0;
                    assert!(s.surfer.pos.is_finite());
                    if s.surfer.stage == surfer::Stage::Prone && s.surfer.end.is_none() && s.due() > 25.0 {
                        s.skip();
                    }
                }
                println!("{} -> {:.2} m at reef: caught {}, rode {} to the pass, {falls} wiped out lying down, {:.0} s on foot, {:.0} s in all", s.title, s.sea.hs_reef, s.rides, s.made, stood, frames as f64 / 60.0);
                assert!(s.rides >= 2, "the autopilot catches waves");
            });
        }
    });
}

/// The real board on the same waves.
#[test]
fn board_rides_recorded_waves() {
    let reef = Reef::load(&data());
    let rides: Vec<Ride> = serde_json::from_str(include_str!("godot_rides.json")).unwrap();
    let (mut made, mut before) = (0, 0);
    for (n, r) in rides.iter().enumerate() {
        let w = reef.make_wave(&as_in_godot(r.wave));
        let mut s = surfer::Surfer::take_off(&reef, w, w.t);
        let mut live = surfwave_sim::patch::Patch::new(&reef, &s, w.t);
        let (mut pull, mut high) = (0.0, 0f32);
        let (mut t, mut k) = (w.t, 0);
        let (mut lean, mut load, mut slip, mut v) = (0f64, 0f64, 0f64, 0f64);
        while s.end.is_none() && k < 7200 {
            s.step(&reef, t, 1.0 / 120.0, None);
            t += 1.0 / 120.0;
            k += 1;
            if k % 2 == 0 {
                live.step(&reef, &mut s, t, 1.0 / 60.0);
                let w = s.water.unwrap_or_default();
                (pull, high) = (pull + w.along, live.layer.eta.iter().fold(high, |a, b| a.max(b.abs())));
                assert!(high.is_finite() && s.pos.is_finite());
            }
            lean = lean.max(s.lean.x.abs());
            load = load.max(s.load);
            slip = slip.max(s.slip.abs());
            v += s.speed_water;
        }
        made += (s.end == Some(surfer::End::Channel)) as u32;
        before += (r.result == "made it to the channel") as u32;
        println!("{n:2} h={:.1} z={:3.0} {:4.1}s mean {:4.1} m/s lean {:2.0} deg load {load:.1} g slip {:2.0} deg water drag {:4.2} m/s2 highest {high:.2} m  {}", r.wave.h, s.pos.z, k as f64 / 120.0, v / k as f64, lean.to_degrees(), slip.to_degrees(), -2.0 * pull / k as f64, s.end.map_or("still going", |e| e.text()));
    }
    println!("made {made} of {} (point board: {before})", rides.len());
    assert!(made >= 20);
}

/// Holding "down" must take the board down the face, "up" must take it up, "brake" must slow it.
#[test]
fn manual_controls_do_what_they_say() {
    use surfer::{Controls, Surfer};
    let reef = Reef::load(&data());
    let w = reef.make_wave(&Arrival { t: 0.0, h: 2.6, period: 14.0, p: 0.01 });
    let ride = |lean: f64, weight: f64| {
        let mut s = Surfer::take_off(&reef, w, w.t);
        let mut t = w.t;
        for _ in 0..90 {
            s.step(&reef, t, 1.0 / 120.0, Some(Controls { lean, weight, crouch: 0.4, ..Default::default() }));
            t += 1.0 / 120.0;
        }
        println!("lean {lean:+} weight {weight:+}: height {:.2} m, speed {:.1} m/s, {:?}", s.pos.y, s.vel.length(), s.end);
        s
    };
    let (up, straight, down, brake) = (ride(-1.0, 0.0), ride(0.0, 0.0), ride(1.0, 0.0), ride(0.0, -1.0));
    assert!(up.pos.y > straight.pos.y && straight.pos.y > down.pos.y);
    assert!(brake.speed_water < straight.speed_water);
}
