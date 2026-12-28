//! Whole rides and sessions, and whether the waves are those of the spectrum.
use std::path::PathBuf;
use surfwave_sim::{reef::*, spectrum::*, surf::Surf, surfer};

fn data() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data")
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
                // in the smallest surf there is hardly one worth it in six minutes
                assert!(s.rides >= if s.sea.hs_reef < 1.2 { 1 } else { 2 }, "the autopilot catches waves");
            });
        }
    });
}

/// A set of waves of every size, one after another; most are ridden to the end.
#[test]
fn board_rides_recorded_waves() {
    let reef = Reef::load(&data());
    let waves: Vec<Arrival> = serde_json::from_str(include_str!("waves.json")).unwrap();
    let mut made = 0;
    for (n, a) in waves.iter().enumerate() {
        // only up to what fits the reef; those that break further out have their own test (large.rs)
        let w = reef.make_wave(&Arrival { h: a.h.min(0.76 * D), ..*a });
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
        println!("{n:2} h={:.1} z={:3.0} {:4.1}s mean {:4.1} m/s lean {:2.0} deg load {load:.1} g slip {:2.0} deg water drag {:4.2} m/s2 highest {high:.2} m  {}", a.h, s.pos.z, k as f64 / 120.0, v / k as f64, lean.to_degrees(), slip.to_degrees(), -2.0 * pull / k as f64, s.end.map_or("still going", |e| e.text()));
    }
    println!("made {made} of {}", waves.len());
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
