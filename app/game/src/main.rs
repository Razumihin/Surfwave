//! Surfwave: a Pacific reef break driven by measured swell.
//!
//! Test flags: --shots <dir> saves staged scenes and quits; --live <dir> plays normally for a
//! minute, saving a picture every few seconds; --bench prints frame times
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
    window::{PresentMode, WindowLevel, WindowResolution},
};
use std::path::PathBuf;
use surfwave_sim::{surf::Surf, surfer::{Keys, Stage}};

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
}

#[derive(Resource, Default)]
struct TestRun {
    shots: Option<PathBuf>,
    /// Watch the game exactly as launched, saving a picture every few seconds.
    live: Option<PathBuf>,
    clock: f32,
    bench: bool,
    frame: u32,
    times: Vec<f32>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let after = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    let test = TestRun { shots: after("--shots").map(PathBuf::from), live: after("--live").map(PathBuf::from), bench: args.iter().any(|a| a == "--bench"), ..default() };
    let swell = after("--swell").and_then(|s| s.parse().ok()).unwrap_or(3);
    let watch = test.bench || test.shots.is_some() || test.live.is_some();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    let present_mode = if test.bench { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync };
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window { title: "Surfwave".into(), resolution: WindowResolution::new(1280, 720), present_mode, focused: !watch || test.bench,
                // a covered window is not drawn, and saves black pictures
                window_level: if watch && !test.bench { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal }, ..default() }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(Session { surf: Surf::new(&data, swell, 11), autopilot: watch, paused: false, camera: if watch { 0 } else { 1 }, input: Keys::default(), tour: None })
        .insert_resource(test)
        .add_plugins((water::WaterPlugin, world::WorldPlugin, rider::RiderPlugin, view::ViewPlugin))
        .add_systems(Startup, move |mut s: ResMut<Session>| if !watch { control::tour(&mut s) })
        .add_systems(Update, (control::keys, test_run, advance).chain())
        .run();
}

fn advance(mut s: ResMut<Session>, time: Res<Time>, test: Res<TestRun>) {
    if s.paused || test.shots.is_some() {
        return;
    }
    let input = (!s.autopilot || s.tour.is_some()).then_some(s.input);
    s.surf.frame(time.delta_secs_f64(), input);
    if let Some(t) = s.tour {
        let t = t + time.delta_secs();
        s.tour = (t < view::TOUR).then_some(t);
    }
}

fn test_run(mut commands: Commands, mut t: ResMut<TestRun>, mut s: ResMut<Session>, time: Res<Time<Real>>, mut exit: MessageWriter<AppExit>) {
    t.frame += 1;
    if let Some(dir) = t.shots.clone() {
        const EVERY: u32 = 80;
        const SCENES: [(&str, usize); 14] =
            [("sit", 0), ("sitclose", 5), ("paddle", 0), ("paddleclose", 5), ("glide", 5), ("popup1", 5), ("popup2", 5), ("front", 0), ("chase", 1), ("tube", 2), ("drone", 3), ("close", 5), ("carve", 5), ("dive", 5)];
        let warm = 60; // let pipelines compile
        if t.frame < warm {
            return;
        }
        let (n, phase) = (((t.frame - warm) / EVERY) as usize, (t.frame - warm) % EVERY);
        let Some(&(name, cam)) = SCENES.get(n) else {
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
                    _ => b.time_up() > 9.0,
                }
            };
            surf.skip();
            for _ in 0..60 * 600 {
                if ready(surf) && surf.surfer.end.is_none() {
                    break;
                }
                surf.advance(dt, None);
            }
            s.camera = cam;
            surf = &mut s.surf;
            info!("{name}: due {:.1} stage {:?} end {:?} wave {:.1} m", surf.due(), surf.surfer.stage, surf.surfer.end, surf.surfer.wave.h);
        }
        let frames = match name {
            "glide" => 6,
            "popup1" => 15,
            "popup2" => 34,
            "dive" => 34,
            _ => 70,
        };
        if phase < frames {
            let keys = match name {
                "carve" if phase > 30 => Some(Keys { lean: -1.0, crouch: true, ..default() }),
                "dive" => Some(Keys { crouch: true, ..default() }),
                _ => None,
            };
            surf.advance(dt, keys);
        }
        if phase == frames + 2 {
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(dir.join(format!("{name}.png"))));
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
    if t.bench {
        if t.frame == 100 {
            for _ in 0..60 * 600 {
                if s.surf.surfer.time_up() > 3.0 && s.surf.riding() {
                    break;
                }
                s.surf.advance(1.0 / 60.0, None);
            }
        }
        // only count frames spent riding: that is when everything is on screen
        if t.frame > 120 && s.surf.riding() {
            t.times.push(time.delta_secs() * 1000.0);
        }
        if t.times.len() >= 600 || t.frame > 20000 && !t.times.is_empty() {
            t.times.sort_by(f32::total_cmp);
            let n = t.times.len();
            info!("bench: median {:.2} ms, 99th percentile {:.2} ms ({:.0} fps median)", t.times[n / 2], t.times[n * 99 / 100], 1000.0 / t.times[n / 2]);
            exit.write(AppExit::Success);
        }
    }
}
