//! The wave lab: seas and reefs made to order.
use surfwave_sim::{surf::{Order, Surf}, surfer::*};

const FAIR: Order = Order { height: 1.8, period: 15.0, direction: 28.0, sets: 0.5, wind: 0.45, peel: 1.0 };

fn surf(o: Order) -> Surf {
    let mut s = Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), 13, 5);
    s.set_order(o, 5);
    s
}
/// Mean speed of the peel along the ride for the waves on their way, m/s.
fn peel(s: &Surf) -> f64 {
    let w: Vec<_> = s.waves.iter().filter(|w| w.breaks).collect();
    w.iter().map(|w| 200.0 / (s.reef.delay(w, 150.0) - s.reef.delay(w, -50.0)).max(1.0)).sum::<f64>() / w.len() as f64
}

/// Each slider does what it says.
#[test]
fn sliders_do_what_they_say() {
    let base = surf(FAIR);
    let hs = |o| surf(o).sea.hs_reef;
    let spacing = |s: &Surf| (s.waves.back().unwrap().t - s.waves[0].t) / (s.waves.len() - 1) as f64;
    assert!(hs(Order { height: 3.0, ..FAIR }) > 1.4 * base.sea.hs_reef);
    assert!(hs(Order { period: 19.0, ..FAIR }) > 1.05 * hs(Order { period: 9.0, ..FAIR }), "long swell shoals higher");
    assert!(spacing(&surf(Order { period: 19.0, ..FAIR })) > 1.3 * spacing(&surf(Order { period: 9.0, ..FAIR })));
    // clean sets: heights and spacing are more even from wave to wave
    let even = |s: &Surf| { let t: Vec<f64> = s.waves.iter().zip(s.waves.iter().skip(1)).map(|(a, b)| b.t - a.t).collect(); let m = t.iter().sum::<f64>() / t.len() as f64; (t.iter().map(|x| (x - m).powi(2)).sum::<f64>() / t.len() as f64).sqrt() / m };
    let (jumble, clean) = (even(&surf(Order { sets: 0.0, ..FAIR })), even(&surf(Order { sets: 1.0, ..FAIR })));
    println!("spread of spacing: jumbled {jumble:.2}, clean {clean:.2}");
    assert!(clean < 0.75 * jumble);
    let speeds = [0.5, 1.0, 1.5].map(|p| peel(&surf(Order { peel: p, ..FAIR })));
    let turned = [-30.0, 0.0, 40.0].map(|d| peel(&surf(Order { direction: d, ..FAIR })));
    println!("peel at 50/100/150 %: {speeds:.1?} m/s; from -30/0/40 deg: {turned:.1?} m/s");
    assert!(speeds[0] > speeds[1] && speeds[1] > speeds[2] && turned[0] > turned[1] && turned[1] > turned[2]);
    let mut s = surf(FAIR);
    let (t, chop) = (s.t, s.sea.chop);
    s.set_order(Order { wind: 1.2, ..FAIR }, 9);
    assert!(s.t == t && s.sea.chop.iter().zip(&chop).all(|(a, b)| a[0] == b[0] && a[2] >= b[2]), "wind changes in place");
}

/// Nothing breaks at the ends of the sliders, and a player who asks for a wave can surf most of them.
#[test]
fn extremes_hold_together() {
    let mut all = vec![("fair", FAIR)];
    for (n, o) in [
        ("tiny", Order { height: 0.5, period: 8.0, ..FAIR }), ("huge", Order { height: 5.0, period: 20.0, ..FAIR }), ("short", Order { period: 8.0, ..FAIR }), ("long", Order { period: 20.0, ..FAIR }),
        ("against", Order { direction: -40.0, ..FAIR }), ("with", Order { direction: 50.0, ..FAIR }), ("fast", Order { peel: 0.5, ..FAIR }), ("slow", Order { peel: 1.5, ..FAIR }),
        ("jumbled", Order { sets: 0.0, ..FAIR }), ("clean", Order { sets: 1.0, ..FAIR }), ("closeout", Order { peel: 0.5, direction: -40.0, ..FAIR }),
    ] {
        all.push((n, o));
    }
    let rode: Vec<(f64, String)> = std::thread::scope(|sc| {
        let jobs: Vec<_> = all.iter().map(|&(n, o)| sc.spawn(move || {
            let mut s = surf(o);
            let (mut t, mut foot) = (0.0, 0.0);
            while t < 70.0 && foot < 6.0 && s.surfer.end.is_none() {
                s.advance(1.0 / 60.0, Some(Keys { go: true, ..Default::default() }));
                assert!(s.surfer.pos.is_finite() && s.surfer.vel.is_finite(), "{n}");
                t += 1.0 / 60.0;
                foot += (s.surfer.stage == Stage::Up) as u8 as f64 / 60.0;
            }
            (foot, format!("{n:9} {:.1} m at the reef, wave {:.1} m: on foot {foot:.1} s after {:.0} s {:?}", s.sea.hs_reef, s.surfer.wave.h, t - foot, s.surfer.end))
        })).collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    for (_, line) in &rode {
        println!("{line}");
    }
    assert!(rode[0].0 > 5.0 && rode.iter().filter(|r| r.0 > 0.0).count() * 3 >= rode.len() * 2);
}
