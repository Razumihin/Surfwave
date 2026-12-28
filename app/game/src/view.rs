//! Cameras and heads-up display.
use crate::{Mode, Session, control, lens::Lens, place::{PLACES, Style}};
use bevy::{
    camera::Hdr,
    core_pipeline::{prepass::DepthPrepass, tonemapping::Tonemapping},
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    pbr::{DistanceFog, FogFalloff, ScreenSpaceTransmission},
    post_process::bloom::Bloom,
    prelude::*,
};
use bevy::render::view::{ColorGrading, ColorGradingGlobal};
use surfwave_sim::{
    surfer::{Stage, TURN_FROM},
};

pub const CAMERAS: usize = 6;
/// Looking over the break from the lagoon, to judge the waves.
const LAB: usize = CAMERAS + 1;
/// Four views of the breaking wave itself, from places that grow with it: for `--shots`.
pub const INSPECT: usize = CAMERAS + 2;
const BARS: usize = 40;

#[derive(Component)]
struct Readout;
#[derive(Component)]
struct Bar(usize);
/// Big one-line prompt while catching a wave.
#[derive(Component)]
struct Call;

/// Length of the flight over the scenery, s.
pub const TOUR: f32 = 23.0;
/// Where it goes and what it looks at: in over the break with the land ahead, along the beach,
/// and back out. It ends at the lineup camera.
const FLIGHT: [(Vec3, Vec3); 8] = [
    (vec3(-95.0, 17.0, -170.0), vec3(420.0, 24.0, 110.0)),
    (vec3(20.0, 20.0, -165.0), vec3(500.0, 22.0, 90.0)),
    (vec3(235.0, 17.0, -130.0), vec3(545.0, 12.0, 70.0)),
    (vec3(405.0, 8.0, -45.0), vec3(530.0, 9.0, 115.0)),
    (vec3(432.0, 9.0, 75.0), vec3(520.0, 12.0, 330.0)),
    (vec3(412.0, 19.0, 140.0), vec3(330.0, 12.0, 420.0)),
    (vec3(335.0, 27.0, 170.0), vec3(130.0, 0.0, 60.0)),
    (vec3(160.0, 21.0, 75.0), vec3(10.0, 1.0, -70.0)),
];

/// Smooth path through `FLIGHT` and on to `end`, `t` from 0 to 1.
fn flight(t: f32, end: (Vec3, Vec3)) -> (Vec3, Vec3) {
    let n = FLIGHT.len();
    let at = |i: isize| if i >= n as isize { end } else { FLIGHT[i.max(0) as usize] };
    // set off and arrive gently
    let u = 0.5 * (t + t * t * (3.0 - 2.0 * t)) * n as f32;
    let i = (u as isize).min(n as isize - 1);
    let f = u - i as f32;
    let curve = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| 0.5 * (2.0 * b + (c - a) * f + (2.0 * a - 5.0 * b + 4.0 * c - d) * f * f + (3.0 * b - a - 3.0 * c + d) * f * f * f);
    let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
    (curve(a.0, b.0, c.0, d.0), curve(a.1, b.1, c.1, d.1))
}

pub struct ViewPlugin;
impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FrameTimeDiagnosticsPlugin::default()).add_systems(Startup, setup).add_systems(Update, (move_camera, readout, bars, light).after(crate::advance));
    }
}

fn setup(mut commands: Commands) {
    let haze = Color::linear_rgb(0.42, 0.60, 0.76);
    commands.spawn((
        Camera3d::default(),
        Hdr,
        Msaa::Sample4,
        // the water is drawn over a picture of what stands in it, and knows how far below that is
        (DepthPrepass, ScreenSpaceTransmission { steps: 1, ..default() }),
        Tonemapping::AcesFitted,
        ColorGrading { global: ColorGradingGlobal { exposure: 0.75, ..default() }, ..default() },
        Bloom { intensity: 0.06, ..Bloom::NATURAL },
        Lens::new(),
        Projection::Perspective(PerspectiveProjection { near: 0.1, far: 60000.0, ..default() }),
        DistanceFog { color: haze, falloff: FogFalloff::Exponential { density: 0.00022 }, ..default() },
    ));
    commands.spawn((Readout, Text::default(), TextFont::from_font_size(13.0), TextShadow { offset: Vec2::splat(1.0), color: Color::srgba(0.0, 0.0, 0.0, 0.7) }, Node { position_type: PositionType::Absolute, left: px(16), top: px(12), ..default() }));
    commands.spawn((
        Call,
        Text::default(),
        TextFont::from_font_size(30.0),
        TextLayout::justify(Justify::Center),
        TextShadow { offset: Vec2::splat(2.0), color: Color::srgba(0.0, 0.0, 0.0, 0.6) },
        Node { position_type: PositionType::Absolute, width: percent(100), top: percent(24), ..default() },
    ));
    for i in 0..BARS {
        commands.spawn((Bar(i), Node { position_type: PositionType::Absolute, bottom: px(14), width: px(10), ..default() }, BackgroundColor(Color::WHITE), Visibility::Hidden));
    }
}

/// The light of the place, when it changes.
fn light(s: Res<Session>, mut last: Local<Option<usize>>, mut sun: Single<&mut Transform, With<DirectionalLight>>, cam: Single<(&mut DistanceFog, &mut ColorGrading), With<Camera3d>>) {
    if last.replace(s.place) == Some(s.place) {
        return;
    }
    let l = &PLACES[s.place].light;
    sun.look_to(-l.sun, Vec3::Y);
    let (mut fog, mut look) = cam.into_inner();
    let ([r, g, b], [x, y, z]) = (l.haze, l.zenith);
    fog.color = Color::linear_rgb(r, g, b);
    fog.directional_light_color = Color::linear_rgba(x, y, z, l.overcast);
    look.global.post_saturation = l.colour;
}

pub fn move_camera(s: Res<Session>, time: Res<Time>, mut cam: Single<(&mut Transform, &mut Projection), With<Camera3d>>, mut last: Local<(u32, usize)>, mut was: Local<Vec3>, mut aim: Local<Vec3>) {
    let (surf, reef, b) = (&s.surf, &s.surf.reef, &s.surf.surfer);
    let f = &b.wave;
    let zp = reef.pocket_z(f, surf.t);
    let k = (f.crest_h as f32 / 2.6).max(0.6);
    // stay with the surfer through a fall or a kick-out
    let p = b.fall.map_or(b.pos, |f| {
        // where they went under, while they are
        let y = f.pos.y - 0.75 * (-2.0 * f.age).exp();
        f.pos.with_y(y.max(reef.height(&b.wave, f.pos.x, f.pos.z, surf.t) - 0.35))
    }).as_vec3();
    let lying = b.stage == Stage::Prone;
    // out in the lineup the view is back to sea, past the surfer, so the sets can be seen coming
    let mode = if s.lab { LAB } else if lying && s.camera < 3 { CAMERAS } else { s.camera };
    let v = |x: f64, y: f64, z: f64| vec3(x as f32, y as f32, z as f32);
    let (pos, look, fov) = match mode {
        // in front, looking back
        0 => (vec3(p.x + 4.6 * k, 1.9 * k, p.z + 5.6 * k), vec3(p.x - 0.5, 1.45 * k, p.z - 1.3 * k), 58f32),
        // chase: down the line behind the rider, on the open side of the wave. Following the board
        // straight down the drop would put the camera behind the crest.
        1 => {
            let run = Vec3::new((b.vel.x as f32 * 0.35).clamp(-1.5, 2.5), 0.0, (b.vel.z as f32).max(5.0)).normalize();
            let side = vec3(run.z, 0.0, -run.x);
            let head = p + Vec3::Y * 0.9;
            let at = |out: f32| p - run * (4.6 - 0.25 * out) + side * (1.5 + out) + Vec3::Y * 1.9;
            // step out toward the beach until no water stands between the lens and the rider
            let clear = |c: Vec3| [0.0, 0.3, 0.55, 0.75].iter().all(|k| {
                let q = c.lerp(head, *k);
                (reef.height(f, q.x as f64, q.z as f64, surf.t) as f32) < q.y - 0.1
            });
            let out = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0].into_iter().find(|o| clear(at(*o))).map_or(5.0, |o| if o > 0.0 { o + 1.0 } else { o });
            (at(out), p + run * 3.0 + Vec3::Y * 0.7, 64.0)
        }
        // inside the tube
        2 => {
            let z = reef.pocket_z(f, surf.t - reef.lip_time(f)) + 0.5;
            let c = reef.tube(f, z, surf.t);
            (v(c.0, c.1, z), v(c.0 + 0.6, c.1 + 0.05, z + 10.0), 75.0)
        }
        // drone
        3 => {
            let z = if lying { b.pos.z + 15.0 } else { zp };
            (v(reef.edge(z) + 215.0, 42.0, z + 50.0), v(reef.edge(z) + 105.0, 0.0, z - 15.0), 62.0)
        }
        // boat in the pass
        4 if !reef.kind.shore.is_empty() => {
            // no pass here: off the end of the ride, outside the break
            let (z, end) = (b.pos.z.clamp(-70.0, reef.kind.ride_end), reef.kind.ride_end + 90.0);
            (v(reef.edge(end) + 20.0, 5.0, end), v(b.pos.x, 1.0, z), 24.0)
        }
        4 => {
            let z = b.pos.z.clamp(-70.0, 230.0);
            (v(reef.edge(reef.kind.ride_end) + 150.0, 5.0, 300.0), v(b.pos.x, 1.0, z), 24.0)
        }
        // close-up from the water
        5 => (p + vec3(2.1, 0.75, 1.9), p + vec3(-0.05, if lying { 0.3 } else { 0.62 }, -0.05), 50.0),
        LAB => (v(reef.edge(20.0) + 175.0, 30.0, 75.0), v(reef.edge(-40.0) + 25.0, 0.0, -45.0), 60.0),
        m if m >= INSPECT => {
            // from where the lip lands
            let z = reef.pocket_z(f, surf.t - reef.lip_time(f));
            let o = v(reef.lip_x(f, z), 0.0, z);
            let (a, b) = [((14.0, 2.0, 10.0), (-4.0, 1.6, -2.0)), ((4.0, 1.4, 20.0), (-2.0, 1.4, 0.0)), ((24.0, 3.0, -14.0), (0.0, 1.4, -26.0)), ((22.0, 15.0, 14.0), (0.0, 0.0, -8.0))][(m - INSPECT).min(3)];
            let at = |q: (f32, f32, f32)| o + vec3(q.0, q.1, q.2) * k;
            (at(a), at(b), 55.0)
        }
        // lineup
        _ => (p + vec3(6.2, 2.1, 3.6), p + vec3(-5.0, 0.5, -1.6), 60.0),
    };
    if let Some(t) = s.tour {
        let (mut at, look) = flight(t / TOUR, (pos, look));
        // over the water's edge, wherever that is
        at.x += (PLACES[s.place].shore(at.z) - PLACES[0].shore(at.z)) * ((at.x - 100.0) / 250.0).clamp(0.0, 1.0);
        if PLACES[s.place].style == Style::Iceland {
            at.y += 7.0; // over breaking waves, not a quiet lagoon
        }
        *cam.0 = Transform::from_translation(at).looking_at(look, Vec3::Y);
        // carry on from here when it ends
        (*last, *was, *aim) = ((surf.cuts, mode), p, look);
        if let Projection::Perspective(pp) = &mut *cam.1 {
            pp.fov = fov.to_radians();
        }
        return;
    }
    let cut = last.0 != surf.cuts || (last.1 != mode && (last.1.is_multiple_of(2) || mode.is_multiple_of(2)) && last.1 != CAMERAS);
    let was_lab = last.1 == LAB;
    *last = (surf.cuts, mode);
    let t = &mut cam.0;
    // keep the lens above the water, except inside the tube
    let dry = |p: Vec3| if mode == 2 { p } else { p.with_y(p.y.max(reef.height(f, p.x as f64, p.z as f64, surf.t) as f32 + 0.35)) };
    // travel with the surfer and only smooth the framing, or the camera trails at speed
    let ease = 1.0 - (-if mode == CAMERAS { 2.5f32 } else { 4.0 } * time.delta_secs()).exp();
    let moved = p - *was;
    *was = p;
    let cut = cut || (mode == LAB) != was_lab;
    let fixed = cut || mode == 2 || mode == 4 || mode >= LAB;
    let at = if fixed { pos } else { (t.translation + moved).lerp(pos, ease) };
    *aim = if fixed { look } else { (*aim + moved).lerp(look, ease * 1.3) };
    **t = Transform::from_translation(dry(at)).looking_at(*aim, Vec3::Y);
    if let Projection::Perspective(pp) = &mut *cam.1 {
        pp.fov = fov.to_radians();
    }
}

fn readout(s: Res<Session>, diag: Res<DiagnosticsStore>, mut text: Single<&mut Text, With<Readout>>, mut call: Single<&mut Text, (With<Call>, Without<Readout>)>) {
    let (surf, b) = (&s.surf, &s.surf.surfer);
    if s.mode != Mode::Free {
        (text.0, call.0) = (String::new(), String::new());
        return;
    }
    if let Some(t) = s.tour {
        // just the name of the place, and out of the way before the end
        text.0 = if t < TOUR - 1.5 { "Any key: start surfing".into() } else { String::new() };
        call.0 = if (1.0..7.0).contains(&t) { format!("{}\n{:.1} m at the reef", PLACES[s.place].name, surf.sea.hs_reef) } else { String::new() };
        return;
    }
    if s.lab {
        (text.0, call.0) = (String::new(), String::new());
        return;
    }
    let fps = diag.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed()).unwrap_or(0.0);
    let who = if s.autopilot { "autopilot" } else { "you" };
    let (state, keys, shout) = if let Some(e) = b.end {
        (format!("{}: {}", if b.stage == Stage::Up { "Ride over" } else { "Wiped out" }, e.text()), "", String::new())
    } else if b.stage == Stage::Up {
        let line = format!("RIDING ({who})   {:.1} m wave   {:.1} m/s   lean {:.0} deg   {:.1} g   {:.0} m ahead of the break", b.wave.h, b.vel.length(), b.lean.x.abs().to_degrees(), b.load, b.ahead);
        let shout = if !s.autopilot && surf.rides < 2 && b.first_turn() { "You're up!  A / D to steer" } else { "" };
        (line, control::RIDING, shout.into())
    } else {
        let due = surf.due();
        let line = format!("LINEUP ({who})   next good wave {:.1} m in {:.0} s", surf.focus.h, due.max(0.0));
        let shout = if s.autopilot {
            String::new()
        } else if b.gliding() {
            "Up you get!".into()
        } else if surf.t - surf.passed < 3.0 {
            "Letting that one go".into()
        } else if !surf.going {
            "SPACE to catch a wave".into()
        } else if due > TURN_FROM {
            format!("Waiting for a good one... {due:.0}")
        } else {
            "Here it comes!".into()
        };
        (line, control::LYING, shout)
    };
    call.0 = shout;
    let slow = if s.pace < 0.99 { format!("   time at {:.0} %", s.pace * 100.0) } else { String::new() };
    text.0 = format!("{}  ->  {:.1} m at the reef{slow}\n{state}\n{keys}\n{}\n{fps:.0} fps   waves caught {}   ridden to the pass {}", surf.title, surf.sea.hs_reef, control::HELP, surf.rides, surf.made);
}

/// The next few minutes of waves: height, spacing and grouping straight from the spectrum.
fn bars(s: Res<Session>, window: Single<&Window>, mut q: Query<(&Bar, &mut Node, &mut BackgroundColor, &mut Visibility)>) {
    let surf = &s.surf;
    let coming: Vec<_> = surf.waves.iter().filter(|w| (-10.0..230.0).contains(&(w.t - surf.t))).collect();
    for (b, mut node, mut color, mut vis) in &mut q {
        let Some(w) = coming.get(b.0).filter(|_| s.tour.is_none()) else {
            *vis = Visibility::Hidden;
            continue;
        };
        *vis = Visibility::Visible;
        node.left = px(11.0 + (w.t - surf.t + 10.0) as f32 / 240.0 * (window.width() - 32.0));
        node.height = px(w.h as f32 * 13.0);
        color.0 = if **w == surf.focus { Color::srgb(1.0, 0.8, 0.25) } else { Color::srgba(1.0, 1.0, 1.0, if w.breaks { 0.8 } else { 0.3 }) };
    }
}
