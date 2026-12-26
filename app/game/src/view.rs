//! Cameras and heads-up display.
use crate::{Session, control};
use bevy::{
    camera::Hdr,
    core_pipeline::tonemapping::Tonemapping,
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    pbr::{DistanceFog, FogFalloff},
    post_process::bloom::Bloom,
    prelude::*,
};
use bevy::render::view::{ColorGrading, ColorGradingGlobal};
use surfwave_sim::reef::RIDE_END;

pub const CAMERAS: usize = 6;
const BARS: usize = 40;

#[derive(Component)]
struct Readout;
#[derive(Component)]
struct Bar(usize);

pub struct ViewPlugin;
impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FrameTimeDiagnosticsPlugin::default()).add_systems(Startup, setup).add_systems(Update, (move_camera, readout, bars).after(crate::advance));
    }
}

fn setup(mut commands: Commands) {
    let haze = Color::linear_rgb(0.42, 0.60, 0.76);
    commands.spawn((
        Camera3d::default(),
        Hdr,
        Msaa::Sample4,
        Tonemapping::AcesFitted,
        ColorGrading { global: ColorGradingGlobal { exposure: 0.75, ..default() }, ..default() },
        Bloom { intensity: 0.06, ..Bloom::NATURAL },
        Projection::Perspective(PerspectiveProjection { near: 0.1, far: 12000.0, ..default() }),
        DistanceFog { color: haze, falloff: FogFalloff::Exponential { density: 0.00022 }, ..default() },
    ));
    commands.spawn((Readout, Text::default(), TextFont::from_font_size(13.0), TextShadow { offset: Vec2::splat(1.0), color: Color::srgba(0.0, 0.0, 0.0, 0.7) }, Node { position_type: PositionType::Absolute, left: px(16), top: px(12), ..default() }));
    for i in 0..BARS {
        commands.spawn((Bar(i), Node { position_type: PositionType::Absolute, bottom: px(14), width: px(10), ..default() }, BackgroundColor(Color::WHITE), Visibility::Hidden));
    }
}

fn move_camera(s: Res<Session>, time: Res<Time>, mut cam: Single<(&mut Transform, &mut Projection), With<Camera3d>>, mut last: Local<(u32, usize)>, mut was: Local<Vec3>) {
    let (surf, reef, f) = (&s.surf, &s.surf.reef, &s.surf.focus);
    let zp = reef.pocket_z(f, surf.t);
    let k = f.crest_h / 2.6;
    // stay with the surfer through a fall or a kick-out
    let rider = surf.surfer.as_ref().map(|b| b.fall.map_or(b.pos, |f| f.pos).as_vec3());
    let mode = if rider.is_some() { s.camera } else { 4 };
    let p = rider.unwrap_or_default();
    let kf = k as f32;
    let v = |x: f64, y: f64, z: f64| vec3(x as f32, y as f32, z as f32);
    let (pos, look, fov) = match mode {
        // in front, looking back
        0 => (vec3(p.x + 4.6 * kf, 1.9 * kf, p.z + 5.6 * kf), vec3(p.x - 0.5, 1.45 * kf, p.z - 1.3 * kf), 58f32),
        // chase
        1 => (p + vec3(2.4, 1.5, -3.9), p + vec3(-0.3, 0.6, 2.5), 62.0),
        // inside the tube
        2 => {
            let z = reef.pocket_z(f, surf.t - reef.lip_time(f)) + 0.5;
            let c = reef.tube(f, z, surf.t);
            (v(c.0, c.1, z), v(c.0 + 0.6, c.1 + 0.05, z + 10.0), 75.0)
        }
        // drone
        3 => (v(reef.edge(zp) + 215.0, 42.0, zp + 50.0), v(reef.edge(zp) + 105.0, 0.0, zp - 15.0), 62.0),
        // close-up from the water
        5 => (p + vec3(2.1, 0.75, 1.9), p + vec3(-0.05, 0.62, -0.05), 50.0),
        // boat in the pass
        _ => {
            let z = zp.clamp(20.0, 230.0);
            (v(reef.edge(RIDE_END) + 150.0, 5.0, 300.0), v(reef.edge(z) + 125.0, 1.0, z), 26.0)
        }
    };
    let cut = *last != (surf.cuts, mode);
    *last = (surf.cuts, mode);
    let t = &mut cam.0;
    // keep the lens above the water, except inside the tube
    let dry = |p: Vec3| if mode == 2 { p } else { p.with_y(p.y.max(reef.height(f, p.x as f64, p.z as f64, surf.t) as f32 + 0.35)) };
    // travel with the rider and only smooth the framing, or the camera trails at speed
    let carried = t.translation + (p - *was);
    *was = p;
    let at = if cut || mode == 2 || mode == 4 { pos } else { carried.lerp(pos, 1.0 - (-7.0 * time.delta_secs()).exp()) };
    **t = Transform::from_translation(dry(at)).looking_at(look, Vec3::Y);
    if let Projection::Perspective(pp) = &mut *cam.1 {
        pp.fov = fov.to_radians();
    }
}

fn readout(s: Res<Session>, diag: Res<DiagnosticsStore>, mut text: Single<&mut Text, With<Readout>>) {
    let surf = &s.surf;
    let fps = diag.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed()).unwrap_or(0.0);
    let state = match &surf.surfer {
        Some(b) if b.end.is_none() => {
            format!("RIDING, {}   {:.1} m wave   {:.1} m/s   lean {:.0} deg   {:.1} g   {:.0} m ahead of the break", if s.autopilot { "autopilot" } else { "manual" }, surf.focus.h, b.vel.length(), b.lean.x.abs().to_degrees(), b.load, b.ahead)
        }
        other => {
            let ended = other.as_ref().and_then(|b| b.end).filter(|_| surf.since_end < 6.0).map(|e| format!("Last ride: {}.   ", e.text())).unwrap_or_default();
            format!("{ended}Next wave: {:.1} m in {:.0} s", surf.focus.h, (surf.focus.t - surf.t).max(0.0))
        }
    };
    text.0 = format!("{}  ->  {:.1} m at the reef\n{state}\n{}\n{fps:.0} fps   rides made {}/{}", surf.title, surf.sea.hs_reef, control::HELP, surf.made, surf.rides);
}

/// The next few minutes of waves: height, spacing and grouping straight from the spectrum.
fn bars(s: Res<Session>, window: Single<&Window>, mut q: Query<(&Bar, &mut Node, &mut BackgroundColor, &mut Visibility)>) {
    let surf = &s.surf;
    let coming: Vec<_> = surf.waves.iter().filter(|w| (-10.0..230.0).contains(&(w.t - surf.t))).collect();
    for (b, mut node, mut color, mut vis) in &mut q {
        let Some(w) = coming.get(b.0) else {
            *vis = Visibility::Hidden;
            continue;
        };
        *vis = Visibility::Visible;
        node.left = px(11.0 + (w.t - surf.t + 10.0) as f32 / 240.0 * (window.width() - 32.0));
        node.height = px(w.h as f32 * 13.0);
        color.0 = if **w == surf.focus { Color::srgb(1.0, 0.8, 0.25) } else { Color::srgba(1.0, 1.0, 1.0, if w.breaks { 0.8 } else { 0.3 }) };
    }
}
