//! Keyboard. Every key does the same thing whichever camera is on.
use crate::{Mode, Session, menu, pad::Pad, place::PLACES, view};
use bevy::prelude::*;
use surfwave_sim::{surf::LINEUP_WAIT, surfer::{Keys, Stage}};

pub const LYING: &str = "SPACE catch a wave from here, with the wave there stand up   W out to sea   S to the beach   A/D along the reef   Shift duck dive   N back up to the peak, from there to its other side";
pub const RIDING: &str = "A/D surfer's left/right: tap to shift line, hold to carve   W/S weight front/back   Shift crouch, release to pump   SPACE let the wave go\nCarve hard up over the lip to jump, A/D in the air to spin";
pub const HELP: &str = "P watch the autopilot   C camera, drag with the mouse to turn it   V scenery   L wave lab   1-3 measured swell   4-7 ideal swell   Tab pause   Esc menu (place)";

/// Fly over the scenery while the surfer waits; the next good wave comes after it.
pub fn tour(s: &mut Session) {
    s.surf.skip_to(LINEUP_WAIT + view::TOUR as f64);
    s.tour = Some(0.0);
}

pub fn keys(mut s: ResMut<Session>, k: Res<ButtonInput<KeyCode>>, pad: Res<Pad>, time: Res<Time<Real>>) {
    const DIGITS: [KeyCode; 9] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9];
    if s.mode == Mode::Menu {
        s.input = Keys::default();
        return; // see menu.rs
    }
    if s.tour.is_some() {
        s.input = Keys::default();
        if k.just_pressed(KeyCode::Escape) {
            menu::open(&mut s);
        } else if k.get_just_pressed().next().is_some() {
            // any key goes straight to the lineup
            s.tour = None;
            s.surf.hasten();
        }
        return;
    }
    if s.lab {
        // the lab has the keys (see lab.rs)
        s.input = Keys::default();
        return;
    }
    if k.just_pressed(KeyCode::KeyL) {
        s.lab = true;
        s.autopilot = false;
        s.camera = 1;
        s.input = Keys::default();
        return;
    }
    if k.just_pressed(KeyCode::KeyV) && s.surf.surfer.stage == Stage::Prone {
        tour(&mut s);
        return;
    }
    if k.just_pressed(KeyCode::KeyP) {
        s.autopilot = !s.autopilot;
        // ride from behind, watch from in front
        s.camera = if s.autopilot { 0 } else { 1 };
    }
    if k.just_pressed(KeyCode::KeyC) {
        s.camera = (s.camera + 1) % view::CAMERAS;
    }
    if k.just_pressed(KeyCode::KeyN) && !s.autopilot {
        s.surf.to_the_peak();
    }
    if k.just_pressed(KeyCode::Tab) {
        s.paused = !s.paused;
    }
    if k.just_pressed(KeyCode::Escape) {
        menu::open(&mut s);
        return;
    }
    let swells = PLACES[s.place].swells(&s.surf);
    for (key, &i) in DIGITS.iter().zip(&swells) {
        if k.just_pressed(*key) {
            s.pace = 1.0;
            s.surf.set_swell(i, time.elapsed().as_nanos() as u64);
        }
    }
    // any playing key takes over from the autopilot
    use KeyCode::*;
    if s.autopilot && (pad.pushed || k.any_just_pressed([Space, KeyW, KeyA, KeyS, KeyD, ArrowUp, ArrowLeft, ArrowDown, ArrowRight])) {
        s.autopilot = false;
        s.camera = 1;
    }
    s.input = read(&k);
    pad.add(&mut s.input);
}

/// What the held keys mean. Riding, left and right are the rider's own. Lying down they are a
/// compass, laid out as seen looking out to sea: W the open sea, S the beach.
fn read(k: &ButtonInput<KeyCode>) -> Keys {
    let held = |a: [KeyCode; 2]| k.any_pressed(a) as i32 as f64;
    let left = held([KeyCode::KeyA, KeyCode::ArrowLeft]) - held([KeyCode::KeyD, KeyCode::ArrowRight]);
    let up = held([KeyCode::KeyW, KeyCode::ArrowUp]) - held([KeyCode::KeyS, KeyCode::ArrowDown]);
    Keys {
        lean: left,
        weight: up,
        crouch: k.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]),
        go: k.pressed(KeyCode::Space),
        toward: (-up, left),
        stick: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Any key ends the flight, does nothing else, and does not leave a long wait behind.
    #[test]
    fn a_key_skips_the_flight() {
        use bevy::ecs::system::RunSystemOnce;
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
        let mut world = World::new();
        world.init_resource::<Time<Real>>();
        world.init_resource::<Pad>();
        let mut s = Session { place: 0, surf: surfwave_sim::surf::Surf::new(&data, 3, 11), autopilot: false, paused: false, camera: 1, input: Keys::default(), tour: None, lab: false, pace: 1.0, mode: Mode::Free, who: 0, fitting: false };
        tour(&mut s);
        let far = s.surf.due();
        assert!(far > LINEUP_WAIT + view::TOUR as f64 - 1.0, "{far}");
        for _ in 0..180 {
            s.surf.frame(1.0 / 60.0, Some(Keys::default()));
        }
        world.insert_resource(s);
        let mut k = ButtonInput::<KeyCode>::default();
        k.press(KeyCode::Space);
        world.insert_resource(k);
        world.run_system_once(keys).unwrap();
        let s = world.resource::<Session>();
        assert!(s.tour.is_none() && !s.input.go);
        assert!((s.surf.due() - LINEUP_WAIT).abs() < 0.5, "{}", s.surf.due());
    }

    #[test]
    fn keys_have_one_meaning() {
        let press = |c| {
            let mut k = ButtonInput::default();
            k.press(c);
            let r = read(&k);
            (r.lean, r.weight, r.toward)
        };
        // world x runs toward the beach, z down the line; lean +1 is the rider's left
        assert_eq!(press(KeyCode::KeyA), (1.0, 0.0, (0.0, 1.0)));
        assert_eq!(press(KeyCode::KeyD), (-1.0, 0.0, (0.0, -1.0)));
        assert_eq!(press(KeyCode::KeyW).2, (-1.0, 0.0));
        assert_eq!(press(KeyCode::KeyS).2, (1.0, 0.0));
        assert_eq!(press(KeyCode::KeyA), press(KeyCode::ArrowLeft));
    }
}
