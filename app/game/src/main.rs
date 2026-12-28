//! Surfwave: a Pacific reef break driven by measured swell.
//!
//! Test flags: --shots <dir> saves staged scenes and quits (--scenes tube,drone only those, --least 7 only on waves that high); --live <dir> plays normally for a
//! minute, saving a picture every few seconds; --play <dir> does so from the keyboard: catches a wave, comes off, goes again from there, paddles about and goes back to the peak; --horizon <dir> looks all round from low and high
//! viewpoints, saves the pictures and quits; --tour <dir> does so along the flight over the scenery; --falls <dir> comes off the board in several ways, five pictures a second; --menu <dir> does the same with the start menu; --bench prints frame and graphics card times
//! without vsync and quits, of riding or with --flight of the flight over the scenery; --swell <n> picks the starting swell and with it the place, --place <n>
//! another place; --left surfs the lefts; --pad makes --play use a game controller that is not there; --surfer man|woman picks who surfs.
mod control;
mod cumulus;
mod lab;
mod lens;
mod menu;
mod noise;
mod orbit;
mod pad;
mod place;
mod rider;
mod scenery;
mod sky;
mod view;
mod water;
mod wet;
mod world;

use bevy::{
    diagnostic::DiagnosticsStore,
    prelude::*,
    render::diagnostic::RenderDiagnosticsPlugin,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{PresentMode, WindowLevel, WindowResolution},
};
use std::path::PathBuf;
use surfwave_sim::{actions::PEOPLE, reef::LEFT, surf::Surf, surfer::{Keys, Stage}};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Menu,
    Free,
}

/// Everything the renderer and controls need to know about the running session.
#[derive(Resource)]
pub struct Session {
    pub surf: Surf,
    pub autopilot: bool,
    pub paused: bool,
    pub camera: usize,
    pub input: Keys,
    /// Seconds into the flight over the scenery, while it lasts.
    pub tour: Option<f32>,
    /// The wave lab is open.
    pub lab: bool,
    /// How fast time runs: 1 is real time.
    pub pace: f32,
    pub mode: Mode,
    /// Which of `place::PLACES` this is.
    pub place: usize,
    /// Who surfs, one of `actions::PEOPLE`.
    pub who: usize,
    /// Choosing them in the menu: they stand before the camera.
    pub fitting: bool,
}

#[derive(Resource, Default)]
struct TestRun {
    shots: Option<PathBuf>,
    /// The staged scenes wanted, by name; all of them if empty.
    scenes: Vec<String>,
    /// Only on waves at least this high, m.
    least: f64,
    /// Watch the game exactly as launched, saving a picture every few seconds.
    live: Option<PathBuf>,
    /// Look all round for the edge of the world.
    horizon: Option<PathBuf>,
    /// Time the flight over the scenery instead of a ride.
    flight: bool,
    /// Fly over the scenery, stopping for pictures.
    tour: Option<PathBuf>,
    /// Come off the board in several ways, one picture after another.
    falls: Option<PathBuf>,
    /// Play from the keyboard, with two pictures a second.
    play: Option<PathBuf>,
    /// ...or from a controller.
    pad: bool,
    /// Work the start menu from the keyboard.
    menu: Option<PathBuf>,
    clock: f32,
    bench: bool,
    frame: u32,
    times: Vec<f32>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let after = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    let test = TestRun { shots: after("--shots").map(PathBuf::from), scenes: after("--scenes").map(|s| s.split(',').map(String::from).collect()).unwrap_or_default(), least: after("--least").and_then(|h| h.parse().ok()).unwrap_or(0.0), live: after("--live").map(PathBuf::from), horizon: after("--horizon").map(PathBuf::from), tour: after("--tour").map(PathBuf::from), falls: after("--falls").map(PathBuf::from), menu: after("--menu").map(PathBuf::from), play: after("--play").map(PathBuf::from), pad: args.iter().any(|a| a == "--pad"), bench: args.iter().any(|a| a == "--bench"), flight: args.iter().any(|a| a == "--flight"), ..default() };
    let swell = after("--swell").and_then(|s| s.parse().ok()).unwrap_or(3);
    let place = after("--place").and_then(|s| s.parse::<usize>().ok()).filter(|p| *p < place::PLACES.len());
    let watch = test.bench || test.shots.is_some() || test.falls.is_some() || test.live.is_some() || test.horizon.is_some() || test.tour.is_some() || test.menu.is_some() || test.play.is_some();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    let (menu, play) = (test.menu.is_some(), test.play.is_some());
    let present_mode = if test.bench || test.shots.is_some() { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync };
    let mut surf = Surf::new(&data, swell, 11);
    if let Some(p) = place
        && !place::PLACES[p].swells(&surf).contains(&swell)
    {
        place::arrive(&mut surf, p, 11);
    }
    if args.iter().any(|a| a == "--left") {
        surf.side = LEFT;
        surf.skip();
    }
    let bench = test.bench;
    let who = after("--surfer").and_then(|n| PEOPLE.iter().position(|p| *p == n)).unwrap_or(0);
    surf.send(who);
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window { title: "Surfwave".into(), resolution: WindowResolution::new(1280, 720), present_mode, focused: !watch || test.bench,
                // a covered window is not drawn, and saves black pictures
                window_level: if watch && !test.bench { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal }, ..default() }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(Session { place: place.or(place::of(&surf, swell)).unwrap_or(0), surf, autopilot: watch && !play, paused: false, camera: if watch && !play { 0 } else { 1 }, input: Keys::default(), tour: None, lab: false, pace: 1.0, mode: Mode::Free, who, fitting: false })
        .insert_resource(test)
        .add_plugins((sky::SkyPlugin, lens::LensPlugin, water::WaterPlugin, world::WorldPlugin, wet::WetPlugin, rider::RiderPlugin, view::ViewPlugin, lab::LabPlugin, menu::MenuPlugin, pad::PadPlugin))
        .add_systems(Startup, move |mut s: ResMut<Session>| if !watch || menu { menu::open(&mut s) })
        .add_systems(Update, (control::keys, test_run, advance).chain())
        .add_systems(PreUpdate, (work_menu, play_keys).after(bevy::input::InputSystems).before(pad::read))
        .add_systems(PostUpdate, look_round.before(TransformSystems::Propagate));
    if bench {
        app.add_plugins(RenderDiagnosticsPlugin);
    }
    app.run();
}

fn advance(mut s: ResMut<Session>, time: Res<Time>, test: Res<TestRun>) {
    if s.paused || test.shots.is_some() || test.falls.is_some() {
        return;
    }
    let input = (!s.autopilot || s.tour.is_some()).then_some(s.input);
    let pace = s.pace as f64;
    s.surf.frame(time.delta_secs_f64() * pace, input);
    if let Some(t) = s.tour {
        let t = t + time.delta_secs();
        // behind the menu it goes round and round, over the best part
        let round = s.mode == Mode::Menu && t > view::TOUR - 6.0;
        s.tour = if round { Some(0.0) } else { (t < view::TOUR).then_some(t) };
    }
}

fn test_run(mut commands: Commands, mut t: ResMut<TestRun>, mut s: ResMut<Session>, time: Res<Time<Real>>, gpu: Res<DiagnosticsStore>, mut orbit: ResMut<orbit::Orbit>, mut exit: MessageWriter<AppExit>) {
    t.frame += 1;
    if let Some(dir) = t.shots.clone() {
        const EVERY: u32 = 80;
        const SCENES: [(&str, usize); 27] =
            [("sit", 0), ("sitclose", 5), ("paddle", 0), ("paddleclose", 5), ("glide", 5), ("popup1", 5), ("popup2", 5), ("front", 0), ("chase", 1), ("tube", 2), ("drone", 3), ("close", 5), ("carve", 5), ("dive", 5), ("boat", 4),
             ("impact", view::INSPECT), ("curtain", view::INSPECT + 1), ("bore", view::INSPECT + 2), ("above", view::INSPECT + 3), ("air", 5), ("airfront", 0), ("airchase", 1), ("landing", 5),
             ("round1", 1), ("round2", 1), ("round3", 0), ("roundtube", 2)];
        let warm = 60; // let pipelines compile
        if t.frame < warm {
            return;
        }
        let (n, phase) = (((t.frame - warm) / EVERY) as usize, (t.frame - warm) % EVERY);
        let Some(&(name, cam)) = SCENES.iter().filter(|(name, _)| t.scenes.is_empty() || t.scenes.iter().any(|s| s == name)).nth(n) else {
            if phase == EVERY - 1 {
                exit.write(AppExit::Success);
            }
            return;
        };
        let dt = 1.0 / 60.0;
        let mut surf = &mut s.surf;
        if phase == 0 {
            // fast-forward on autopilot to just before the moment wanted, trying waves until one works
            let ready = |s: &Surf| {
                let b = &s.surfer;
                match name {
                    "sit" | "sitclose" => s.due() < 14.0,
                    "paddle" | "paddleclose" => s.due() < 5.0,
                    "glide" => b.stage == Stage::Prone && b.speed_water > 2.4 && b.vel.x > 4.5 && s.due().abs() < 2.5 && s.reef.broken(&b.wave, b.pos.z, s.t) == 0.0,
                    "popup1" | "popup2" => (1e-6..0.03).contains(&b.time_up()),
                    "dive" => s.due() < 9.0,
                    "air" | "airfront" | "airchase" | "landing" => b.time_up() > 5.0,
                    _ => b.time_up() > 9.0,
                }
            };
            surf.skip();
            for _ in 0..60 {
                if surf.focus.h >= t.least {
                    break;
                }
                surf.t += surf.due() + 1.0;
                surf.skip();
            }
            for _ in 0..60 * 600 {
                if ready(surf) && surf.surfer.end.is_none() {
                    break;
                }
                surf.advance(dt, None);
            }
            s.camera = cam;
            surf = &mut s.surf;
            if name.starts_with("air") || name == "landing" {
                // down the face, hard up again and off the lip
                for k in 0..60 * 8 {
                    let b = &surf.surfer;
                    if b.end.is_some() || if name == "landing" { b.landed.is_some() } else { b.air.is_some_and(|a| a.age > 0.15) } {
                        break;
                    }
                    let lean = if k < 54 { b.side } else if b.air.is_none() { -b.side } else { 0.0 };
                    surf.advance(dt, Some(Keys { lean, ..default() }));
                }
            }
            info!("{name}: due {:.1} stage {:?} end {:?} wave {:.1} m", surf.due(), surf.surfer.stage, surf.surfer.end, surf.surfer.wave.h);
        }
        let frames = match name {
            "glide" => 6,
            "popup1" => 15,
            "popup2" => 34,
            "dive" => 34,
            "air" | "airfront" | "airchase" => 22,
            "landing" => 5,
            _ => 70,
        };
        if phase < frames {
            let keys = match name {
                "carve" if phase > 30 => Some(Keys { lean: -surf.surfer.side, crouch: true, ..default() }),
                "air" | "airfront" | "airchase" | "landing" => Some(Keys::default()),
                "dive" => Some(Keys { crouch: true, ..default() }),
                _ => None,
            };
            surf.advance(dt, keys);
        }
        // as if turned with the mouse
        let turn = match name {
            "round1" => (1.5, 0.2),
            "round2" => (3.0, 0.1),
            "round3" => (-0.9, 1.0),
            "roundtube" => (0.7, 0.2),
            _ => (0.0, 0.0),
        };
        if phase > 1 && turn != (0.0, 0.0) {
            orbit.set(turn.0, turn.1);
        }
        if phase == frames + 2 {
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(dir.join(format!("{name}.png"))));
        }
    }
    if let Some(dir) = t.falls.clone() {
        const EVERY: u32 = 8; // frames drawn to save one picture
        const PICTURES: u32 = 40; // until they lie on the board again
        const WAYS: [&str; 4] = ["balance", "foam", "nose", "end"]; // the last not a fall: lying down after a ride
        let Some(f) = t.frame.checked_sub(60) else { return };
        let (way, n, phase) = ((f / (EVERY * PICTURES)) as usize, f / EVERY % PICTURES, f % EVERY);
        let Some(&name) = WAYS.get(way) else {
            if phase == EVERY - 1 {
                exit.write(AppExit::Success);
            }
            return;
        };
        let surf = &mut s.surf;
        let dt = 1.0 / 60.0;
        if n == 0 && phase == 0 {
            surf.skip();
            for _ in 0..60 * 600 {
                let b = &surf.surfer;
                if b.end.is_none() && if name == "nose" { b.stage == Stage::Prone && b.speed_water > 3.0 && surf.due() < 1.0 } else { b.time_up() > 5.0 } {
                    break;
                }
                surf.advance(dt, None);
            }
            // now it goes wrong
            for _ in 0..60 * 20 {
                match name {
                    "balance" => surf.surfer.balance = -1.0,
                    "nose" => surf.surfer.pearl = 2.0,
                    "end" => (surf.surfer.end, surf.since_end) = (Some(surfwave_sim::surfer::End::Channel), 0.0),
                    _ => {}
                }
                surf.advance(dt, Some(Keys { weight: if name == "foam" { -1.0 } else { 0.0 }, ..default() }));
                if surf.surfer.end.is_some() {
                    break;
                }
            }
            info!("{name}: {:?}", surf.surfer.end);
            s.camera = 5;
        } else if phase == 0 {
            for _ in 0..12 {
                s.surf.advance(dt, None);
            }
        }
        if phase == 4 {
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(dir.join(format!("{name}{n:02}.png"))));
        }
    }
    if let Some(dir) = t.live.clone() {
        let was = t.clock;
        t.clock += time.delta_secs();
        if (was / 6.0) as u32 != (t.clock / 6.0) as u32 {
            let b = &s.surf.surfer;
            info!("live {:.0} s: {:?} {:?} at {:.0}, {:.1} m/s, due {:.1} s", t.clock, b.stage, b.end, b.pos, b.vel.length(), s.surf.due());
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(dir.join(format!("live{:02}.png", t.clock as u32))));
        }
        if t.clock > 62.0 {
            exit.write(AppExit::Success);
        }
    }
    if let Some(dir) = t.tour.clone() {
        // the same moments every time, however fast it runs
        const STOPS: [f32; 10] = [0.5, 4.0, 6.5, 8.5, 10.5, 12.0, 13.5, 15.0, 17.0, 19.0];
        let Some(f) = t.frame.checked_sub(90) else { return };
        let (n, phase) = ((f / 12) as usize, f % 12);
        match STOPS.get(n) {
            Some(&at) => s.tour = Some(at),
            None if phase == 11 => _ = exit.write(AppExit::Success),
            None => {}
        }
        if phase == 6 && n < STOPS.len() {
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(dir.join(format!("tour{n}.png"))));
        }
    }
    if t.bench {
        if t.flight && s.tour.is_none() && t.frame > 100 {
            s.tour = Some(0.0);
        }
        if t.frame == 100 && !t.flight {
            for _ in 0..60 * 600 {
                if s.surf.surfer.time_up() > 3.0 && s.surf.riding() {
                    break;
                }
                s.surf.advance(1.0 / 60.0, None);
            }
        }
        // only count frames spent riding: that is when everything is on screen
        if t.frame > 120 && (t.flight || s.surf.riding()) {
            t.times.push(time.delta_secs() * 1000.0);
        }
        if t.times.len() >= if t.flight { 900 } else { 600 } || t.frame > 20000 && !t.times.is_empty() {
            t.times.sort_by(f32::total_cmp);
            let n = t.times.len();
            // what the graphics card spent, which a display that caps the frame rate cannot hide
            let mut passes: Vec<(f64, String)> = gpu.iter().filter(|d| d.path().as_str().ends_with("elapsed_gpu")).filter_map(|d| Some((d.average()?, d.path().to_string()))).collect();
            passes.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (ms, path) in passes.iter().take(12) {
                info!("bench: {ms:6.3} ms {path}");
            }
            info!("bench: graphics card {:.2} ms", passes.iter().map(|p| p.0).sum::<f64>());
            info!("bench: median {:.2} ms, 99th percentile {:.2} ms ({:.0} fps median)", t.times[n / 2], t.times[n * 99 / 100], 1000.0 / t.times[n / 2]);
            exit.write(AppExit::Success);
        }
    }
}

/// `--play`: presses the keys of a short session, by what has happened so far, and takes two pictures a second.
fn play_keys(mut commands: Commands, mut t: ResMut<TestRun>, mut s: ResMut<Session>, mut k: ResMut<ButtonInput<KeyCode>>, mut pads: Query<&mut Gamepad>, time: Res<Time<Real>>, mut step: Local<(usize, f32)>, mut worst: Local<f32>, mut exit: MessageWriter<AppExit>) {
    let Some(dir) = t.play.clone() else { return };
    t.frame += 1;
    if t.pad && t.frame == 1 {
        commands.spawn((Name::new("nobody's hands"), Gamepad::default()));
    }
    if t.frame < 120 {
        return; // let pipelines compile
    }
    let was = t.clock;
    t.clock += time.delta_secs();
    step.1 += time.delta_secs();
    *worst = worst.max(time.delta_secs());
    let lying = s.surf.surfer.stage == Stage::Prone && s.surf.surfer.end.is_none();
    let (key, done) = match step.0 {
        // a tap, and up on the first wave; then off it halfway
        0 | 4 => (Some(KeyCode::Space), step.1 > 0.1),
        1 | 5 => (None, s.surf.surfer.time_up() > 7.0 || step.1 > 60.0),
        2 => (Some(KeyCode::Space), !s.surf.riding()),
        3 | 6 => (None, lying && step.1 > 3.0),
        7 => (Some(KeyCode::KeyA), step.1 > 5.0),
        8 => (Some(KeyCode::KeyS), step.1 > 5.0),
        // a wave may have picked them up on the way in
        9 => (None, lying),
        10 => (Some(KeyCode::KeyN), step.1 > 0.1),
        11 => (None, s.surf.crossing().is_none() && !s.surf.waiting() && step.1 > 1.0),
        _ => {
            exit.write(AppExit::Success);
            return;
        }
    };
    if step.0 == 5 && done || step.0 == 9 && s.surf.riding() {
        s.surf.surfer.balance = -1.0;
    }
    // the keys as buttons and stick
    let mine = if t.pad { pads.iter_mut().find(|g| g.vendor_id().is_none()) } else { None };
    if let Some(mut g) = mine {
        let button = match key {
            Some(KeyCode::Space) if s.surf.riding() => Some(GamepadButton::East),
            Some(KeyCode::Space) => Some(GamepadButton::South),
            Some(KeyCode::KeyN) => Some(GamepadButton::North),
            _ => None,
        };
        for b in [GamepadButton::East, GamepadButton::South, GamepadButton::North] {
            if button == Some(b) && !done { g.digital_mut().press(b) } else { g.digital_mut().release(b) }
        }
        let (x, y) = if done { (0.0, 0.0) } else { (if key == Some(KeyCode::KeyA) { -1.0 } else { 0.0 }, if key == Some(KeyCode::KeyS) { -1.0 } else { 0.0 }) };
        g.analog_mut().set(GamepadAxis::LeftStickX, x);
        g.analog_mut().set(GamepadAxis::LeftStickY, y);
        if done {
            *step = (step.0 + 1, 0.0);
        }
    } else if done {
        if let Some(key) = key { k.release(key) }
        *step = (step.0 + 1, 0.0);
    } else if let Some(key) = key.filter(|key| !k.pressed(*key)) {
        k.press(key);
    }
    if (was * 2.0) as u32 != (t.clock * 2.0) as u32 {
        let (n, b) = ((t.clock * 2.0) as u32, &s.surf.surfer);
        info!("play {n:03} step {}: {:?} {:?} at {:.0}, clock {:.1}x, due {:.1} s, slowest frame {:.0} ms", step.0, b.stage, b.end, b.pos, s.surf.rate, s.surf.due(), *worst * 1000.0);
        *worst = 0.0;
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(dir.join(format!("play{n:03}.png"))));
    }
}

/// `--menu`: turns through surfers, places and swells with the keys, takes a picture of each, and surfs.
fn work_menu(mut commands: Commands, t: Res<TestRun>, s: Res<Session>, mut k: ResMut<ButtonInput<KeyCode>>, mut mouse: ResMut<Messages<CursorMoved>>, mut exit: MessageWriter<AppExit>) {
    use KeyCode::*;
    let Some(dir) = t.menu.clone() else { return };
    const KEYS: [Option<KeyCode>; 13] = [None, Some(ArrowDown), Some(ArrowRight), Some(ArrowDown), Some(ArrowRight), Some(ArrowRight), Some(ArrowUp), Some(ArrowRight), Some(ArrowDown), Some(ArrowDown), Some(ArrowRight), Some(ArrowUp), Some(Enter)];
    const EVERY: u32 = 40;
    mouse.clear(); // whoever is at the desk
    let Some(f) = t.frame.checked_sub(90) else { return };
    let (n, phase) = ((f / EVERY) as usize, f % EVERY);
    if n >= KEYS.len() {
        exit.write(AppExit::Success);
        return;
    }
    if let Some(key) = KEYS[n] {
        if phase == 0 { k.press(key) }
        if phase == 2 { k.release(key) }
    }
    if phase == 30 {
        info!("menu {n}: {:?} -> {} / {} / {} / menu open {}", KEYS[n], PEOPLE[s.who], place::PLACES[s.place].name, s.surf.title, s.mode == Mode::Menu);
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(dir.join(format!("menu{n}.png"))));
    }
}

/// `--horizon`: the camera is taken from wherever it was and turned through eight directions at
/// each viewpoint. 0 deg is the open sea, 90 deg down the line.
fn look_round(mut commands: Commands, t: Res<TestRun>, mut cam: Single<&mut Transform, With<Camera3d>>, mut exit: MessageWriter<AppExit>) {
    let Some(dir) = t.horizon.clone() else { return };
    const EYES: [Vec3; 4] = [vec3(-30.0, 4.0, -60.0), vec3(110.0, 42.0, 0.0), vec3(235.0, 27.0, 170.0), vec3(385.0, 11.0, 20.0)];
    const WARM: u32 = 90;
    const EVERY: u32 = 12;
    let Some(f) = t.frame.checked_sub(WARM) else { return };
    let (n, phase) = ((f / EVERY) as usize, f % EVERY);
    let Some(&eye) = EYES.get(n / 8) else {
        if phase == EVERY - 1 {
            exit.write(AppExit::Success);
        }
        return;
    };
    let turn = (n % 8) as f32 * 45.0;
    let (sin, cos) = turn.to_radians().sin_cos();
    **cam = Transform::from_translation(eye).looking_to(vec3(-cos, -0.06, sin), Vec3::Y);
    if phase == 5 {
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(dir.join(format!("eye{}_{turn:03}.png", n / 8))));
    }
}
