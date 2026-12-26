//! Keyboard.
use crate::Session;
use bevy::prelude::*;
use surfwave_sim::surfer::Keys;

pub const HELP: &str = "A/D lean: tap to shift line, hold to carve   W/S weight front/back   Shift crouch, release to pump\nP autopilot   C camera   N next wave   1-6 buoy data   7-9 ideal swell   Space pause";

pub fn keys(mut s: ResMut<Session>, k: Res<ButtonInput<KeyCode>>, time: Res<Time<Real>>, mut exit: MessageWriter<AppExit>) {
    const DIGITS: [KeyCode; 9] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9];
    if k.just_pressed(KeyCode::KeyP) {
        s.autopilot = !s.autopilot;
    }
    if k.just_pressed(KeyCode::KeyC) {
        s.camera = (s.camera + 1) % crate::view::CAMERAS;
    }
    if k.just_pressed(KeyCode::KeyN) {
        s.surf.skip();
    }
    if k.just_pressed(KeyCode::Space) {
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
    let held = |a: &[KeyCode]| k.any_pressed(a.iter().copied()) as i32 as f64;
    s.input = Keys {
        // D / right = down the face, A / left = up the face
        lean: held(&[KeyCode::KeyD, KeyCode::ArrowRight]) - held(&[KeyCode::KeyA, KeyCode::ArrowLeft]),
        weight: held(&[KeyCode::KeyW, KeyCode::ArrowUp]) - held(&[KeyCode::KeyS, KeyCode::ArrowDown]),
        crouch: k.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]),
    };
}
