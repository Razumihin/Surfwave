//! The wave lab: sliders for the sea and the reef, with the break in view.
use crate::Session;
use bevy::{prelude::*, ui::RelativeCursorPosition};
use surfwave_sim::surf::Order;

/// What a slider sets: name, lowest, highest, step, and how its value reads.
struct Dial {
    name: &'static str,
    low: f64,
    high: f64,
    step: f64,
    show: fn(f64) -> String,
    ends: (&'static str, &'static str),
}
const DIALS: [Dial; 7] = [
    Dial { name: "Swell height", low: 0.5, high: 6.0, step: 0.1, show: |v| format!("{v:.1} m"), ends: ("small", "huge") },
    Dial { name: "Period", low: 8.0, high: 20.0, step: 0.5, show: |v| format!("{v:.1} s"), ends: ("short, weak", "long, powerful") },
    Dial { name: "Direction", low: -40.0, high: 50.0, step: 2.0, show: |v| format!("{v:+.0} deg"), ends: ("fast rights, slow lefts", "slow rights, fast lefts") },
    Dial { name: "Sets", low: 0.0, high: 1.0, step: 0.05, show: |v| format!("{:.0} %", v * 100.0), ends: ("jumbled", "clean") },
    Dial { name: "Wind chop", low: 0.0, high: 1.2, step: 0.05, show: |v| format!("{v:.2} m"), ends: ("glassy", "blown out") },
    Dial { name: "Peel", low: 0.5, high: 1.5, step: 0.05, show: |v| format!("{:.0} %", v * 100.0), ends: ("fast, closes out", "slow, mellow") },
    Dial { name: "Time", low: 0.1, high: 1.0, step: 0.05, show: |v| format!("{:.0} %", v * 100.0), ends: ("slow motion", "real time") },
];

fn values(o: &Order, pace: f32) -> [f64; 7] {
    [o.height, o.period, o.direction, o.sets, o.wind, o.peel, pace as f64]
}
fn order(v: &[f64; 7]) -> Order {
    Order { height: v[0], period: v[1], direction: v[2], sets: v[3], wind: v[4], peel: v[5] }
}

#[derive(Resource, Default)]
struct Lab {
    v: [f64; 7],
    row: usize,
    open: bool,
    /// The slider held by the mouse.
    grab: Option<usize>,
    /// Seconds until a new swell is made from the sliders, once they rest.
    settle: Option<f32>,
    /// Seconds an arrow key has been down.
    held: f32,
}

#[derive(Component)]
pub struct Panel;
#[derive(Component)]
struct Track(usize);
#[derive(Component)]
struct Fill(usize);
#[derive(Component)]
struct Label(usize);
#[derive(Component)]
struct Note;

pub struct LabPlugin;
impl Plugin for LabPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Lab>().add_systems(Startup, setup).add_systems(Update, (turn, draw).chain().after(crate::advance));
    }
}

fn setup(mut commands: Commands) {
    let text = |s: &str, size: f32, a: f32| (Text::new(s), TextFont::from_font_size(size), TextColor(Color::srgba(1.0, 1.0, 1.0, a)));
    commands
        .spawn((
            Panel,
            RelativeCursorPosition::default(),
            Visibility::Hidden,
            BackgroundColor(Color::srgba(0.02, 0.07, 0.10, 0.72)),
            Node { position_type: PositionType::Absolute, left: px(16), top: px(16), width: px(372), padding: UiRect::all(px(16)), flex_direction: FlexDirection::Column, row_gap: px(9), border_radius: BorderRadius::all(px(8)), ..default() },
        ))
        .with_children(|p| {
            p.spawn(text("Wave lab", 20.0, 1.0));
            for (i, d) in DIALS.iter().enumerate() {
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(3), ..default() }).with_children(|r| {
                    r.spawn((Label(i), text(d.name, 14.0, 1.0)));
                    r.spawn((
                        Track(i),
                        RelativeCursorPosition::default(),
                        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.16)),
                        Node { height: px(12), width: percent(100), border_radius: BorderRadius::all(px(6)), ..default() },
                        children![(Fill(i), BackgroundColor(Color::srgb(0.25, 0.72, 0.78)), Node { height: percent(100), width: percent(50), border_radius: BorderRadius::all(px(6)), ..default() })],
                    ));
                    r.spawn(Node { justify_content: JustifyContent::SpaceBetween, width: percent(100), ..default() }).with_children(|e| {
                        e.spawn(text(d.ends.0, 11.0, 0.62));
                        e.spawn(text(d.ends.1, 11.0, 0.62));
                    });
                });
            }
            p.spawn((Note, text("", 13.0, 0.9)));
            p.spawn(text("Drag, arrow keys or stick    L or A: surf it    R: reset", 12.0, 0.75));
        });
}

/// Read the mouse and keys, and hand the result to the sea.
fn turn(mut s: ResMut<Session>, mut lab: ResMut<Lab>, k: Res<ButtonInput<KeyCode>>, mouse: Res<ButtonInput<MouseButton>>, time: Res<Time<Real>>, tracks: Query<(&Track, &RelativeCursorPosition)>) {
    if !s.lab {
        lab.open = false;
        return;
    }
    if !lab.open {
        // start from the sea there is
        *lab = Lab { v: values(&s.surf.order, s.pace), open: true, ..default() };
        for (v, d) in lab.v.iter_mut().zip(&DIALS) {
            *v = v.clamp(d.low, d.high);
        }
        return; // the key that opened it is still down
    }
    let old = lab.v;
    if !mouse.pressed(MouseButton::Left) {
        lab.grab = None;
    }
    if mouse.just_pressed(MouseButton::Left) {
        lab.grab = tracks.iter().find(|(_, at)| at.cursor_over()).map(|(t, _)| t.0);
    }
    let dragging = lab.grab.is_some();
    for (t, at) in &tracks {
        if lab.grab == Some(t.0)
            && let Some(x) = at.normalized
        {
            let d = &DIALS[t.0];
            let v = d.low + (d.high - d.low) * (x.x as f64 + 0.5).clamp(0.0, 1.0);
            lab.v[t.0] = (v / d.step).round() * d.step;
            lab.row = t.0;
        }
    }
    let down = |a: [KeyCode; 2]| k.any_just_pressed(a) as i32;
    lab.row = (lab.row as i32 + down([KeyCode::ArrowDown, KeyCode::KeyS]) - down([KeyCode::ArrowUp, KeyCode::KeyW])).rem_euclid(DIALS.len() as i32) as usize;
    let (left, right) = ([KeyCode::ArrowLeft, KeyCode::KeyA], [KeyCode::ArrowRight, KeyCode::KeyD]);
    let way = k.any_pressed(right) as i32 - k.any_pressed(left) as i32;
    let was = lab.held;
    lab.held = if way == 0 { 0.0 } else { was + time.delta_secs() };
    // one step at once, then a run of them while held
    let beat = |t: f32| ((t - 0.35).max(0.0) * 14.0) as i32;
    let steps = if k.any_just_pressed(left) || k.any_just_pressed(right) { 1 } else { beat(lab.held) - beat(was) };
    if way != 0 && steps > 0 {
        let (row, d) = (lab.row, &DIALS[lab.row]);
        lab.v[row] = (((lab.v[row] / d.step).round() + (way * steps) as f64) * d.step).clamp(d.low, d.high);
    }
    if k.just_pressed(KeyCode::KeyR) {
        lab.v = [1.8, 15.0, 28.0, 0.5, 0.45, 1.0, 1.0];
    }
    s.pace = lab.v[6] as f32;
    if order(&lab.v) != order(&old) {
        let calm = Order { wind: s.surf.order.wind, ..order(&lab.v) } == s.surf.order;
        // wind is free to follow the slider; a new swell waits until the sliders rest
        if calm { s.surf.set_order(order(&lab.v), 0) } else { lab.settle = Some(0.35) }
    }
    let close = k.any_just_pressed([KeyCode::KeyL, KeyCode::Enter, KeyCode::Escape, KeyCode::Space]);
    if let Some(t) = lab.settle.filter(|_| !dragging || close) {
        lab.settle = Some(t - time.delta_secs());
        if t <= 0.0 || close {
            lab.settle = None;
            if order(&lab.v) != s.surf.order {
                s.surf.set_order(order(&lab.v), 5);
            }
        }
    }
    if close {
        s.lab = false;
        s.surf.hasten();
    }
}

fn draw(
    s: Res<Session>,
    lab: Res<Lab>,
    mut panel: Single<&mut Visibility, With<Panel>>,
    mut fills: Query<(&Fill, &mut Node, &mut BackgroundColor)>,
    mut labels: Query<(&Label, &mut Text), Without<Note>>,
    mut note: Single<&mut Text, With<Note>>,
) {
    **panel = if s.lab { Visibility::Visible } else { Visibility::Hidden };
    if !s.lab {
        return;
    }
    for (f, mut node, mut color) in &mut fills {
        let d = &DIALS[f.0];
        node.width = percent(((lab.v[f.0] - d.low) / (d.high - d.low) * 100.0) as f32);
        color.0 = if f.0 == lab.row { Color::srgb(1.0, 0.72, 0.25) } else { Color::srgb(0.25, 0.72, 0.78) };
    }
    for (l, mut t) in &mut labels {
        t.0 = format!("{:<14}{}", DIALS[l.0].name, (DIALS[l.0].show)(lab.v[l.0]));
    }
    // what it comes to at the reef
    let surf = &s.surf;
    let h: Vec<f64> = surf.waves.iter().map(|w| w.h).collect();
    let top = h.iter().copied().fold(0.0, f64::max);
    let breaking = surf.waves.iter().filter(|w| w.breaks).count();
    note.0 = if lab.settle.is_some() { "...".into() } else { format!("At the reef: sets of {:.1} m, largest {top:.1} m,\n{breaking} of {} waves break", surf.sea.hs_reef, h.len()) };
}
