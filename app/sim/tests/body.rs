//! The moving body stays a body through whole sessions.
use surfwave_sim::{body::*, surf::Surf, surfer::*};

#[test]
fn he_stays_human_in_motion() {
    stays_human(0);
}
#[test]
fn she_stays_human_in_motion() {
    stays_human(1);
}

fn stays_human(who: usize) {
    let mut s = Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), 13, 11);
    s.send(who);
    let b = figure(who).bind;
    let (mut worst_foot, mut fastest, mut up, mut when) = (0f32, 0f32, 0.0, String::new());
    let mut last = s.body.pose;
    let dt = 1.0 / 60.0;
    for _ in 0..60 * 150 {
        let cuts = s.cuts;
        s.advance(dt, None);
        let p = s.body.pose;
        for i in 1..BONES {
            let (now, was) = (p[i].pos.distance(p[PARENT[i]].pos), b[i].distance(b[PARENT[i]]));
            assert!((now - was).abs() < 0.012, "bone {i} is {now:.3} long, should be {was:.3}, {:?} t+{:.2}", s.surfer.stage, s.surfer.time);
            if cuts == s.cuts {
                let v = p[i].pos.distance(last[i].pos) / dt as f32;
                if v > fastest {
                    (fastest, when) = (v, format!("bone {i}, {:?} for {:.2} s, end {:?}", s.surfer.stage, s.surfer.time, s.surfer.end));
                }
            }
        }
        if s.surfer.time_up() > POP_UP && s.surfer.end.is_none() {
            up += dt;
            let want = target(figure(who), &s.surfer, s.board.1).0;
            for k in 0..2 {
                worst_foot = worst_foot.max(p[FOOT[k]].pos.distance(want[FOOT[k]].pos));
            }
        }
        last = p;
    }
    println!("{up:.0} s on foot, feet within {:.1} cm of their place, fastest joint {fastest:.1} m/s ({when})", worst_foot * 100.0);
    assert!(up > 10.0 && worst_foot < 0.02 && fastest < 14.0);
}

/// Whoever falls starts from where they stood, goes under and comes up again, head first.
#[test]
fn everyone_comes_up_again() {
    let mut s = Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), 13, 11);
    let dt = 1.0 / 60.0;
    for n in 0..6 {
        s.send(n % 2);
        while s.surfer.time_up() < 2.0 + n as f64 || s.surfer.end.is_some() {
            s.advance(dt, None);
        }
        let hips = s.board.0 + s.board.1 * s.body.pose[PELVIS].pos;
        s.surfer.balance = -1.0;
        while s.surfer.fall.is_none() {
            s.advance(dt, None);
        }
        let jump = s.surfer.fall.unwrap().pos.as_vec3().distance(hips);
        assert!(jump < 0.4, "fall {n} starts {jump:.2} m from where the hips were");
        let (mut deep, mut fastest) = (0f64, 0f64);
        while s.since_end < 4.3 {
            s.advance(dt, None);
            let f = s.surfer.fall.unwrap();
            deep = deep.max(s.reef.height(&s.surfer.wave, f.pos.x, f.pos.z, s.t) - f.pos.y);
            fastest = fastest.max(f.spin.length());
        }
        let f = s.surfer.fall.unwrap();
        let (under, head) = (s.reef.height(&s.surfer.wave, f.pos.x, f.pos.z, s.t) - f.pos.y, (f.rot * glam::DVec3::Y).y);
        println!("fall {n}: {:?}, {deep:.1} m deep, turning at most {fastest:.1} rad/s, at the end {under:.2} m under, head up {head:.2}", s.surfer.end);
        assert!(head > 0.85 && (0.2..0.9).contains(&under), "fall {n} ends {under:.2} m under, head up {head:.2}");
        assert!(deep > 0.6 && deep < 4.0 && fastest < 12.0);
        while s.surfer.end.is_some() {
            s.advance(dt, None);
        }
    }
}
