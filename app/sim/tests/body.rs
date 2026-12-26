//! The moving body stays a body through whole sessions.
use surfwave_sim::{body::*, surf::Surf, surfer::*};

#[test]
fn body_stays_human_in_motion() {
    let mut s = Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), 7, 11);
    let b = bind();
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
            let want = target(&s.surfer, s.board.1).0;
            for k in 0..2 {
                worst_foot = worst_foot.max(p[FOOT[k]].pos.distance(want[FOOT[k]].pos));
            }
        }
        last = p;
    }
    println!("{up:.0} s on foot, feet within {:.1} cm of their place, fastest joint {fastest:.1} m/s ({when})", worst_foot * 100.0);
    assert!(up > 10.0 && worst_foot < 0.02 && fastest < 14.0);
}
