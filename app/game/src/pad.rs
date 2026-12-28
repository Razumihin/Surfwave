//! Game controllers. In the menu, the lab and the flight a controller presses the keys that do the same; in the
//! water its sticks and triggers are felt by degrees (`Keys::stick`).
use crate::{Mode, Session, control, orbit::Orbit};
use bevy::{
    input::{
        InputSystems, gamepad::{Gamepad, GamepadRumbleIntensity, GamepadRumbleRequest}, keyboard::KeyboardInput,
    },
    platform::collections::HashSet,
    prelude::*,
};
use std::time::Duration;
use surfwave_sim::surfer::Stage;

/// Sticks do nothing up to here, and are all the way over from there.
const REST: f32 = 0.15;
const FULL: f32 = 0.95;
/// How far a stick has to be pushed to count as a press of a key, and let back to be let go of.
const PUSH: f32 = 0.6;
const LET_GO: f32 = 0.4;
/// Turning the view, rad/s.
const LOOK: f32 = 2.6;

#[derive(Resource, Default)]
pub struct Pad {
    /// The one that was used last.
    who: Option<Entity>,
    /// It was used later than the keyboard, so prompts name its buttons.
    pub using: bool,
    maker: Option<u16>,
    /// Sticks, 0 at rest to 1; right and up are positive.
    left: Vec2,
    right: Vec2,
    /// Low: crouch, dive. Back: weight on the tail.
    low: bool,
    back: f32,
    /// The left stick has just been pushed over.
    pub pushed: bool,
    /// Keys pressed for its buttons, and for the left stick.
    held: Vec<(GamepadButton, KeyCode)>,
    way: Option<KeyCode>,
    /// Controllers whose sticks have been seen at rest. Some keyboards pass for a controller, and one that is
    /// always over to one side is none.
    calm: HashSet<Entity>,
}

pub struct PadPlugin;
impl Plugin for PadPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Pad>().add_systems(PreUpdate, read.after(InputSystems)).add_systems(Update, (look.before(crate::view::move_camera), rumble).after(crate::advance));
    }
}

fn shape(v: Vec2) -> Vec2 {
    v.normalize_or_zero() * ((v.length() - REST) / (FULL - REST)).clamp(0.0, 1.0)
}

/// The key that does what `b` is for at the moment.
fn key(b: GamepadButton, s: &Session) -> Option<KeyCode> {
    use GamepadButton as B;
    use KeyCode as K;
    match b {
        B::DPadUp => return Some(K::ArrowUp),
        B::DPadDown => return Some(K::ArrowDown),
        B::DPadLeft => return Some(K::ArrowLeft),
        B::DPadRight => return Some(K::ArrowRight),
        _ => {}
    }
    if s.mode == Mode::Menu {
        // (there Escape leaves the game: not by a slip of the thumb)
        return (b == B::South).then_some(K::Enter);
    }
    if s.lab || s.tour.is_some() {
        return match b {
            B::East | B::Start => Some(K::Escape),
            // any will do to end the flight
            B::South => Some(K::Enter),
            _ => s.tour.map(|_| K::Enter),
        };
    }
    match b {
        B::Start => Some(K::Escape),
        B::Select => Some(K::Tab),
        B::North => Some(K::KeyN),
        B::LeftTrigger => Some(K::KeyC),
        // up on the board the thumb rests there to crouch and jump, and letting the wave go gets another button
        B::South if !s.surf.riding() => Some(K::Space),
        B::East if s.surf.riding() => Some(K::Space),
        _ => None,
    }
}

pub fn read(mut pad: ResMut<Pad>, s: Res<Session>, all: Query<(Entity, &Gamepad)>, mut k: ResMut<ButtonInput<KeyCode>>, mut typed: MessageReader<KeyboardInput>) {
    let pad = &mut *pad;
    if typed.read().any(|t| t.state.is_pressed()) {
        pad.using = false;
    }
    for (e, g) in &all {
        let sticks = g.left_stick().length().max(g.right_stick().length());
        if sticks < REST {
            pad.calm.insert(e);
        }
        if g.get_just_pressed().next().is_some() || sticks > PUSH && pad.calm.contains(&e) {
            (pad.who, pad.using, pad.maker) = (Some(e), true, g.vendor_id());
        }
    }
    let g = pad.who.and_then(|e| all.get(e).ok()).map(|(_, g)| g);
    // keys whose buttons are up again, or gone with the controller
    pad.held.retain(|(b, key)| {
        let down = g.is_some_and(|g| g.pressed(*b));
        if !down {
            k.release(*key);
        }
        down
    });
    let Some(g) = g else {
        if let Some(key) = pad.way.take() {
            k.release(key);
        }
        (pad.who, pad.using, pad.left, pad.right, pad.low, pad.back, pad.pushed) = (None, false, Vec2::ZERO, Vec2::ZERO, false, 0.0, false);
        return;
    };
    for b in g.get_just_pressed() {
        if let Some(key) = key(*b, &s) {
            k.press(key);
            pad.held.push((*b, key));
        }
    }
    let was = pad.left.length();
    (pad.left, pad.right) = (shape(g.left_stick()), shape(g.right_stick()));
    pad.pushed = was < LET_GO && pad.left.length() >= LET_GO;
    let trigger = |b| g.get(b).unwrap_or(0.0).max(g.pressed(b) as u8 as f32);
    pad.low = trigger(GamepadButton::RightTrigger2) > 0.3 || s.surf.riding() && g.pressed(GamepadButton::South);
    pad.back = trigger(GamepadButton::LeftTrigger2);

    // where there is something to choose from the stick goes one step at a time
    let choosing = s.mode == Mode::Menu || s.lab;
    let v = g.left_stick();
    let to = if v.x.abs() > v.y.abs() { if v.x > 0.0 { KeyCode::ArrowRight } else { KeyCode::ArrowLeft } } else if v.y > 0.0 { KeyCode::ArrowUp } else { KeyCode::ArrowDown };
    let far = v.abs().max_element();
    if let Some(key) = pad.way
        && (far < LET_GO || !choosing)
    {
        k.release(key);
        pad.way = None;
    }
    if choosing && far > PUSH && pad.way.is_none() {
        k.press(to);
        pad.way = Some(to);
    }
}

impl Pad {
    /// Put in what the sticks and triggers say, where the keyboard says nothing.
    pub fn add(&self, k: &mut surfwave_sim::surfer::Keys) {
        let (x, y) = (self.left.x as f64, self.left.y as f64);
        if k.lean == 0.0 && x != 0.0 {
            // finer near the middle
            (k.lean, k.stick) = (-x.signum() * x.abs().powf(1.4), true);
        }
        if k.toward == (0.0, 0.0) && self.left.length() > 0.3 {
            // the way it points, looking out to sea
            k.toward = (-y, -x);
        }
        if k.weight == 0.0 {
            // a thumb that steers goes up and down a little too: only what is meant
            let lean = y.signum() * ((y.abs() - 0.35) / 0.6).clamp(0.0, 1.0) * (1.0 - 0.7 * x.abs());
            k.weight = (lean - self.back as f64).clamp(-1.0, 1.0);
        }
        k.crouch |= self.low;
    }

    /// What is written on a button.
    fn name(&self, b: GamepadButton) -> &'static str {
        let k = match b {
            GamepadButton::South => 0,
            GamepadButton::East => 1,
            _ => 2,
        };
        match self.maker {
            Some(0x054c) => ["X", "CIRCLE", "TRIANGLE"][k],
            Some(0x057e) => ["B", "A", "X"][k],
            _ => ["A", "B", "Y"][k],
        }
    }
    /// How to catch a wave, to go back to the peak, to move about, and to steer, on what is being used.
    pub fn go(&self) -> &'static str {
        if self.using { self.name(GamepadButton::South) } else { "SPACE" }
    }
    pub fn peak(&self) -> &'static str {
        if self.using { self.name(GamepadButton::North) } else { "N" }
    }
    pub fn about(&self) -> &'static str {
        if self.using { "Left stick" } else { "W/A/S/D" }
    }
    pub fn steer(&self) -> &'static str {
        if self.using { "Left stick" } else { "A / D" }
    }
    /// The lines of help on the screen: lying down, riding, and always.
    pub fn help(&self, riding: bool) -> (String, String) {
        if !self.using {
            return (if riding { control::RIDING } else { control::LYING }.into(), control::HELP.into());
        }
        let (a, b, y) = (self.name(GamepadButton::South), self.name(GamepadButton::East), self.name(GamepadButton::North));
        let now = if riding {
            format!("Left stick surfer's left/right, up/down weight front/back   {a} or right trigger crouch, release to pump   left trigger stall   {b} let the wave go\nCarve hard up over the lip to jump, let go and push again in the air to spin")
        } else {
            format!("{a} catch a wave from here, with the wave there stand up   left stick paddle   right trigger duck dive   {y} back up to the peak, from there to its other side")
        };
        (now, "Right stick turn the view, press it to turn back   left bumper camera   Select pause   Start menu (place, swell, wave lab)".into())
    }
}

/// The right stick turns the view.
fn look(pad: Res<Pad>, s: Res<Session>, mut o: ResMut<Orbit>, all: Query<&Gamepad>, time: Res<Time<Real>>) {
    if s.mode != Mode::Free || s.tour.is_some() {
        return;
    }
    // slow near the middle
    o.steer(pad.right * pad.right.length() * LOOK * time.delta_secs());
    if pad.who.and_then(|e| all.get(e).ok()).is_some_and(|g| g.just_pressed(GamepadButton::RightThumb)) {
        o.reset(false);
    }
}

/// Felt in the hands: getting up, coming down from the air, and falling.
fn rumble(pad: Res<Pad>, s: Res<Session>, mut was: Local<(bool, bool, bool)>, mut out: MessageWriter<GamepadRumbleRequest>) {
    let b = &s.surf.surfer;
    let now = (b.stage == Stage::Up, b.landed.is_some_and(|l| l.1 < 0.1), b.fall.is_some());
    let before = std::mem::replace(&mut *was, now);
    let Some(gamepad) = pad.who.filter(|_| pad.using && s.mode == Mode::Free && !s.paused) else { return };
    let (strong, weak, ms) = if now.2 && !before.2 {
        (0.8, 0.6, 450)
    } else if now.1 && !before.1 {
        let high = b.landed.map_or(0.0, |l| l.0.height()) as f32;
        ((0.25 + 0.35 * high).min(1.0), 0.4, 180 + (90.0 * high) as u64)
    } else if now.0 && !before.0 {
        (0.0, 0.45, 220)
    } else {
        return;
    };
    out.write(GamepadRumbleRequest::Add { duration: Duration::from_millis(ms), intensity: GamepadRumbleIntensity { strong_motor: strong, weak_motor: weak }, gamepad });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::{InputPlugin, gamepad::{GamepadAxis, GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent, RawGamepadEvent}};
    use surfwave_sim::surfer::Keys;

    /// The game's controls without its pictures, with one controller plugged in.
    fn game() -> (App, Entity) {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin)).init_resource::<Pad>().add_systems(PreUpdate, read.after(InputSystems)).add_systems(Update, control::keys);
        app.insert_resource(Session { place: 0, surf: surfwave_sim::surf::Surf::new(&data, 3, 11), autopilot: false, paused: false, camera: 1, input: default(), tour: None, lab: false, pace: 1.0, mode: Mode::Free, who: 0, fitting: false });
        let e = plug(&mut app, 0x045e);
        (app, e)
    }
    fn plug(app: &mut App, maker: u16) -> Entity {
        let e = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(GamepadConnectionEvent::new(e, GamepadConnection::Connected { name: "test".into(), vendor_id: Some(maker), product_id: None }));
        app.update();
        app.update();
        e
    }
    fn press(app: &mut App, e: Entity, b: GamepadButton, v: f32) {
        app.world_mut().write_message(RawGamepadEvent::from(RawGamepadButtonChangedEvent::new(e, b, v)));
        app.update();
    }
    fn push(app: &mut App, e: Entity, x: f32, y: f32) {
        for (a, v) in [(GamepadAxis::LeftStickX, x), (GamepadAxis::LeftStickY, y)] {
            app.world_mut().write_message(RawGamepadEvent::from(RawGamepadAxisChangedEvent::new(e, a, v)));
        }
        app.update();
    }
    fn input(app: &App) -> Keys {
        app.world().resource::<Session>().input
    }
    fn down(app: &App, k: KeyCode) -> bool {
        app.world().resource::<ButtonInput<KeyCode>>().pressed(k)
    }
    fn session(app: &mut App) -> Mut<'_, Session> {
        app.world_mut().resource_mut::<Session>()
    }

    /// Lying down: the bottom button goes for a wave, the stick paddles the way it points, looking out to sea.
    #[test]
    fn paddling() {
        let (mut app, e) = game();
        press(&mut app, e, GamepadButton::South, 1.0);
        assert!(input(&app).go && app.world().resource::<Pad>().using);
        press(&mut app, e, GamepadButton::South, 0.0);
        assert!(!input(&app).go);
        for ((x, y), (to_beach, down_the_reef)) in [((0.0, 1.0), (-1.0, 0.0)), ((0.0, -1.0), (1.0, 0.0)), ((-1.0, 0.0), (0.0, 1.0)), ((1.0, 0.0), (0.0, -1.0))] {
            push(&mut app, e, x, y);
            let t = input(&app).toward;
            assert!((t.0 - to_beach).abs() < 0.01 && (t.1 - down_the_reef).abs() < 0.01, "stick {x} {y}: {t:?}");
        }
        push(&mut app, e, 0.0, 0.0);
        press(&mut app, e, GamepadButton::RightTrigger2, 1.0);
        assert!(input(&app).crouch && input(&app).toward == (0.0, 0.0));
    }

    /// Up on the board the stick leans by degrees, that button crouches, and it takes another to let the wave go.
    #[test]
    fn riding() {
        let (mut app, e) = game();
        while session(&mut app).surf.surfer.time_up() < 2.0 {
            session(&mut app).surf.advance(1.0 / 60.0, None);
        }
        // (it counts from when it is first used in earnest)
        press(&mut app, e, GamepadButton::South, 1.0);
        press(&mut app, e, GamepadButton::South, 0.0);
        let mut last = 0.0;
        for x in [0.1, 0.3, 0.6, 1.0] {
            push(&mut app, e, -x, 0.0);
            let k = input(&app);
            assert!(if x < REST { k.lean == 0.0 } else { k.lean > last && k.stick }, "{x}: {}", k.lean);
            last = k.lean;
        }
        assert!(last > 0.99);
        push(&mut app, e, 0.8, 0.25);
        assert!(input(&app).lean < -0.5 && input(&app).weight == 0.0);
        push(&mut app, e, 0.0, 0.0);
        press(&mut app, e, GamepadButton::South, 1.0);
        assert!(input(&app).crouch && !input(&app).go);
        press(&mut app, e, GamepadButton::South, 0.0);
        press(&mut app, e, GamepadButton::LeftTrigger2, 1.0);
        assert!(!input(&app).crouch && input(&app).weight < -0.9);
        press(&mut app, e, GamepadButton::LeftTrigger2, 0.0);
        press(&mut app, e, GamepadButton::East, 1.0);
        assert!(input(&app).go);
    }

    /// In menu and lab it presses the keys that work there, once for every push of the stick; and it cannot leave
    /// the game by mistake.
    #[test]
    fn choosing() {
        let (mut app, e) = game();
        session(&mut app).mode = Mode::Menu;
        let count = |app: &App, k| app.world().resource::<ButtonInput<KeyCode>>().just_pressed(k) as u32;
        let mut steps = 0;
        for y in [-0.3, -0.7, -1.0, -0.7, -0.5, -0.1, -0.9] {
            push(&mut app, e, 0.0, y);
            steps += count(&app, KeyCode::ArrowDown);
        }
        assert_eq!(steps, 2);
        push(&mut app, e, 0.0, 0.0);
        assert!(!down(&app, KeyCode::ArrowDown));
        for b in [GamepadButton::East, GamepadButton::Start, GamepadButton::North] {
            press(&mut app, e, b, 1.0);
            assert!(app.world().resource::<ButtonInput<KeyCode>>().get_pressed().next().is_none(), "{b:?}");
        }
        press(&mut app, e, GamepadButton::DPadRight, 1.0);
        assert!(down(&app, KeyCode::ArrowRight));
        press(&mut app, e, GamepadButton::DPadRight, 0.0);
        press(&mut app, e, GamepadButton::South, 1.0);
        assert!(down(&app, KeyCode::Enter));
        // what was pressed in the menu is let go of as that, wherever they are by then
        session(&mut app).mode = Mode::Free;
        press(&mut app, e, GamepadButton::South, 0.0);
        assert!(!down(&app, KeyCode::Enter) && !down(&app, KeyCode::Space));
    }

    /// Something that says it is a controller, but whose stick is always over to one side, steers nobody. Pulling the plug
    /// lets go of everything.
    #[test]
    fn only_real_ones_count() {
        let (mut app, e) = game();
        let odd = app.world_mut().spawn_empty().id();
        let connect = GamepadConnectionEvent::new(odd, GamepadConnection::Connected { name: "keyboard".into(), vendor_id: None, product_id: None });
        app.world_mut().write_message(connect);
        // from the very first moment
        push(&mut app, odd, -1.0, -1.0);
        for _ in 0..5 {
            push(&mut app, odd, -1.0, -1.0);
        }
        assert!(!app.world().resource::<Pad>().using && input(&app).lean == 0.0);
        push(&mut app, e, -1.0, 0.0);
        press(&mut app, e, GamepadButton::South, 1.0);
        assert!(input(&app).lean > 0.9 && down(&app, KeyCode::Space));
        app.world_mut().write_message(GamepadConnectionEvent::new(e, GamepadConnection::Disconnected));
        app.update();
        app.update();
        assert!(!app.world().resource::<Pad>().using && input(&app).lean == 0.0 && !down(&app, KeyCode::Space));
    }
}
