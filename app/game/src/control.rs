//! Keyboard. Every key does the same thing whichever camera is on.
use crate::{Session, view};
use bevy::prelude::*;
use surfwave_sim::{surf::LINEUP_WAIT, surfer::{Keys, Stage}};

pub const LYING: &str = "SPACE catch the next wave   W out to sea   S to the beach   A/D along the reef   Shift duck dive";
pub const RIDING: &str = "A/D surfer's left/right: tap to shift line, hold to carve   W/S weight front/back   Shift crouch, release to pump";
pub const HELP: &str = "P watch the autopilot   C camera   N next set wave   V scenery   1-6 buoy data   7-9 ideal swell   Tab pause";

/// Fly over the scenery while the surfer waits; the next good wave comes after it.
pub fn tour(s: &mut Session) {
    s.surf.skip_to(LINEUP_WAIT + view::TOUR as f64);
    s.tour = Some(0.0);
}

pub fn keys(mut s: ResMut<Session>, k: Res<ButtonInput<KeyCode>>, time: Res<Time<Real>>, mut exit: MessageWriter<AppExit>) {
    const DIGITS: [KeyCode; 9] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9];
    if s.tour.is_some() {
        s.input = Keys::default();
        if k.just_pressed(KeyCode::Escape) {
            exit.write(AppExit::Success);
        } else if k.get_just_pressed().next().is_some() {
            // any key goes straight to the lineup
            s.tour = None;
            s.surf.hasten();
        }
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
    if k.just_pressed(KeyCode::KeyN) {
        s.surf.skip();
    }
    if k.just_pressed(KeyCode::Tab) {
        s.paused = !s.paused;
    }
    if k.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
    for (i, key) in DIGITS.iter().enumerate() {
        if k.just_pressed(*key) && i < s.surf.swells() {
            s.surf.set_swell(i, time.elapsed().as_nanos() as u64);
        }
    }
    // any playing key takes over from the autopilot
    use KeyCode::*;
    if s.autopilot && k.any_just_pressed([Space, KeyW, KeyA, KeyS, KeyD, ArrowUp, ArrowLeft, ArrowDown, ArrowRight]) {
        s.autopilot = false;
        s.camera = 1;
    }
    s.input = read(&k);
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
        world.init_resource::<Messages<AppExit>>();
        let mut s = Session { surf: surfwave_sim::surf::Surf::new(&data, 3, 11), autopilot: false, paused: false, camera: 1, input: Keys::default(), tour: None };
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
