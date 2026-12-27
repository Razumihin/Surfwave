//! The game must play the same whatever the frame rate.
use surfwave_sim::surf::Surf;

#[test]
fn frame_rate_does_not_matter() {
    let results: Vec<(f64, u32, f64)> = std::thread::scope(|sc| {
        let jobs: Vec<_> = [30.0, 60.0, 120.0, 200.0]
            .map(|fps| {
                sc.spawn(move || {
                    let mut s = Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), 13, 11);
                    let (mut t, mut up) = (0.0, 0.0);
                    while t < 100.0 {
                        s.frame(1.0 / fps, None);
                        t += 1.0 / fps;
                        up += if s.riding() { 1.0 / fps } else { 0.0 };
                    }
                    (fps, s.rides + s.riding() as u32, up)
                })
            })
            .into_iter()
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    for (fps, n, up) in &results {
        println!("{fps:3} fps: stood up on {n} waves, {up:.0} s on foot");
    }
    let base = results[1];
    assert!(base.2 > 20.0 && results.iter().all(|r| r.1 == base.1 && (r.2 - base.2).abs() < 5.0));
}

/// Zero-length, tiny and very long frames, as at start-up, on a stall or when unpausing.
#[test]
fn odd_frames_do_no_harm() {
    let mut s = Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), 13, 11);
    for k in 0..4000 {
        s.frame([0.0, 1.0 / 60.0, 1e-9, 2e-5, 0.004, 3.0][k % 6], None);
        let b = &s.surfer;
        assert!(b.pos.is_finite() && b.vel.is_finite() && b.heading.is_finite() && s.due().is_finite(), "frame {k}");
        assert!(s.body.pose.iter().all(|j| j.pos.is_finite() && j.rot.is_finite()), "frame {k}");
    }
}
