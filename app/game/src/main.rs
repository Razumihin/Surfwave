//! Surfwave: a Pacific reef break driven by measured swell.
//!
//! Test flags: --shots <dir> saves every camera view and quits; --bench prints frame times
//! without vsync and quits; --swell <0..8> picks the starting swell.
mod control;
mod noise;
mod rider;
mod view;
mod water;
mod world;

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{PresentMode, WindowResolution},
};
use std::path::PathBuf;
use surfwave_sim::{surf::Surf, surfer::Keys};

/// Everything the renderer and controls need to know about the running session.
#[derive(Resource)]
pub struct Session {
    pub surf: Surf,
    pub autopilot: bool,
    pub paused: bool,
    pub camera: usize,
    pub input: Keys,
}

#[derive(Resource, Default)]
struct TestRun {
    shots: Option<PathBuf>,
    bench: bool,
    frame: u32,
    times: Vec<f32>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let after = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    let test = TestRun { shots: after("--shots").map(PathBuf::from), bench: args.iter().any(|a| a == "--bench"), ..default() };
    let swell = after("--swell").and_then(|s| s.parse().ok()).unwrap_or(3);
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    let present_mode = if test.bench { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync };
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window { title: "Surfwave".into(), resolution: WindowResolution::new(1280, 720), present_mode, ..default() }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(Session { surf: Surf::new(&data, swell, 11), autopilot: true, paused: false, camera: 0, input: Keys::default() })
        .insert_resource(test)
        .add_plugins((water::WaterPlugin, world::WorldPlugin, rider::RiderPlugin, view::ViewPlugin))
        .add_systems(Update, (control::keys, test_run, advance).chain())
        .run();
}

fn advance(mut s: ResMut<Session>, time: Res<Time>, test: Res<TestRun>) {
    if s.paused || test.shots.is_some() {
        return;
    }
    let input = (!s.autopilot).then_some(s.input);
    // steps no longer than 1/60 s, so a slow frame cannot upset the board
    let dt = time.delta_secs_f64().min(0.1);
    let n = (dt * 60.0).ceil().max(1.0);
    for _ in 0..n as usize {
        s.surf.advance(dt / n, input);
    }
}

fn test_run(mut commands: Commands, mut t: ResMut<TestRun>, mut s: ResMut<Session>, time: Res<Time<Real>>, mut exit: MessageWriter<AppExit>) {
    t.frame += 1;
    if let Some(dir) = t.shots.clone() {
        const EVERY: u32 = 100;
        let warm = 60; // let pipelines compile
        if t.frame < warm {
            return;
        }
        let (n, phase) = (((t.frame - warm) / EVERY) as usize, (t.frame - warm) % EVERY);
        // every camera, then a hard turn up the face, a hard turn down it, and a fall
        let cams: [(usize, f64); 9] = [(0, 0.0), (1, 0.0), (2, 0.0), (3, 0.0), (4, 0.0), (5, 0.0), (5, -1.0), (5, 1.0), (0, 2.0)];
        let Some(&(cam, turn)) = cams.get(n) else {
            if phase == EVERY - 1 {
                exit.write(AppExit::Success);
            }
            return;
        };
        let carve = Keys { lean: turn, weight: -0.4, crouch: true };
        if phase == 0 {
            s.camera = cam;
            s.surf.skip();
            let mut run = |secs: f64, c: Option<Keys>| (0..(secs * 60.0) as usize).for_each(|_| s.surf.advance(1.0 / 60.0, c));
            // the boat view waits outside; the others ride for a few seconds
            run(if cam == 4 { 7.5 } else { 9.0 }, None);
            if turn == 2.0 {
                for _ in 0..1200 {
                    if !s.surf.riding() {
                        break;
                    }
                    s.surf.advance(1.0 / 60.0, Some(Keys { lean: -1.0, weight: -1.0, crouch: false }));
                }
            }
            if cam == 4 {
                s.surf.surfer = None;
            }
            info!("view {n}: riding={} wave={:.1} m {:?}", s.surf.riding(), s.surf.focus.h, s.surf.surfer.as_ref().and_then(|b| b.end));
        }
        // the last moments play frame by frame, so the wake and spray build up as in the game
        if phase < if turn == 2.0 { 22 } else { 90 } && cam != 4 {
            let input = match turn {
                1.0 | -1.0 if phase > 40 => Some(carve),
                _ => None,
            };
            s.surf.advance(1.0 / 60.0, input);
        }
        if phase == 92 {
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(dir.join(format!("bevy{n}.png"))));
        }
    }
    if t.bench {
        if t.frame > 120 {
            t.times.push(time.delta_secs() * 1000.0);
        }
        if t.frame > 1200 {
            t.times.sort_by(f32::total_cmp);
            let n = t.times.len();
            info!("bench: median {:.2} ms, 99th percentile {:.2} ms ({:.0} fps median)", t.times[n / 2], t.times[n * 99 / 100], 1000.0 / t.times[n / 2]);
            exit.write(AppExit::Success);
        }
    }
}
