//! Coming off the board and getting back onto it, nobody passes through it.
use glam::Vec3;
use surfwave_sim::{body::*, surf::*, surfer::*};

const DT: f64 = 1.0 / 60.0;

/// Points along every bone, in the board's space, with the bone's number.
fn points(s: &Surf) -> Vec<(usize, Vec3)> {
    let (at, rot) = s.board;
    let (back, p) = (rot.inverse(), &s.body.pose);
    let own = |q: Vec3| match &s.surfer.fall {
        Some(f) => back * (f.pos.as_vec3() + f.rot.as_quat() * (q - p[PELVIS].pos) - at),
        None => q + Vec3::Y * RIDER_UP,
    };
    (1..BONES).flat_map(|i| (0..=4).map(move |k| (i, own(p[PARENT[i]].pos.lerp(p[i].pos, k as f32 / 4.0))))).collect()
}

/// Well within the outline of the board (hands may hold its rails).
fn over(p: Vec3) -> bool {
    p.z.abs() < 0.925 && p.x.abs() < 0.20 * (1.0 - (p.z / 0.925).powi(4)).sqrt()
}

#[test]
fn nobody_goes_through_the_board() {
    let ways = [Some(End::Balance), Some(End::Whitewater), Some(End::Pearl), Some(End::Lip), Some(End::Off), Some(End::Channel)];
    let climb = |who: usize, n: usize, end: End| -> (f64, String) {
        let mut s = Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), 13, 5 + n as u64);
        s.send(who);
        while s.surfer.time_up() < 3.0 + n as f64 * 0.7 {
            s.advance(DT, None);
        }
        match end {
            End::Off => s.surfer.step_off(&s.reef, s.t),
            End::Channel => s.surfer.end = Some(end),
            _ => s.surfer.come_to_grief(&s.reef, s.t, end),
        }
        s.since_end = 0.0;
        let (mut last, mut fell, mut t, mut moved) = (points(&s), s.surfer.fall.is_some(), 0.0, 0f32);
        while s.surfer.end.is_some() || s.surfer.getting_on.is_some() {
            let board = s.board.0;
            s.advance(DT, Some(Keys::default()));
            t += DT;
            assert!(t < 14.0, "{who} {end:?}: still not on the board");
            let now = points(&s);
            let same = fell == s.surfer.fall.is_some();
            if !same {
                // taking hold of it moves neither the board nor anyone
                moved = s.board.0.distance(board);
                fell = !fell;
            }
            for ((i, a), (_, b)) in last.iter().zip(&now) {
                assert!(!over(*b) || b.y.abs() > 0.025 && !(over(*a) && a.y * b.y < 0.0), "{who} {end:?} after {t:.2} s, {:?}: bone {i} went from {a:.2} to {b:.2}", s.surfer.getting_on);
            }
            last = now;
        }
        let hips = last.iter().find(|p| p.0 == SPINE).unwrap().1;
        assert!(hips.y > 0.08 && hips.x.abs() < 0.1, "{who} {end:?}: ends up at {hips:.2}, not on the board");
        (t, format!("{} {end:?}: lying on the board after {t:.1} s, which moved {:.0} cm at most when taken hold of", ["man", "woman"][who], moved * 100.0))
    };
    let climb = &climb;
    std::thread::scope(|sc| {
        let jobs: Vec<_> = (0..2).flat_map(|who| ways.into_iter().flatten().enumerate().map(move |(n, end)| (who, n, end))).map(|(who, n, end)| sc.spawn(move || climb(who, n, end))).collect();
        for j in jobs {
            let (t, line) = j.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
            println!("{line}");
            assert!(t < 11.0);
        }
    });
}
