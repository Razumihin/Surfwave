//! The start menu, over the flight along the coast.
use crate::{Mode, Session, control, pad::Pad, place::{self, PLACES}};
use bevy::{prelude::*, ui::RelativeCursorPosition};
use surfwave_sim::actions::PEOPLE;

const ITEMS: [&str; 7] = ["Surf", "Surfer", "Place", "Swell", "Wave lab", "Scenery", "Quit"];
const SURFER: usize = 1;
const PLACE: usize = 2;
const SWELL: usize = 3;
const LAB: usize = 4;
const SCENERY: usize = 5;
const QUIT: usize = 6;

/// What an item says now.
fn label(s: &Session, i: usize) -> String {
    match i {
        SURFER => format!("Surfer    < {} >", ["Man", "Woman"][s.who]),
        PLACE => format!("Place    < {} >", PLACES[s.place].name),
        SWELL => format!("Swell    < {} >", s.surf.swell.map_or("your own".into(), |k| s.surf.describe(k))),
        _ => ITEMS[i].into(),
    }
}
fn about(s: &Session, pad: &Pad, i: usize) -> String {
    match i {
        0 => format!("{} catches a wave.", if pad.using { pad.go() } else { "Space" }),
        SURFER => "Who paddles out, dressed for the water of the place.\nLeft / right: someone else.".into(),
        PLACE => format!("{}\nLeft / right: another place, with its own swells.", PLACES[s.place].about),
        SWELL => format!("{}\nLeft / right: another swell.", s.surf.title),
        LAB => "Shape the swell and the reef, then surf it.".into(),
        SCENERY => "Fly along the coast.".into(),
        _ => String::new(),
    }
}

#[derive(Resource, Default)]
struct Choice(usize);
#[derive(Component)]
struct Board;
#[derive(Component)]
struct Item(usize);
#[derive(Component)]
struct About;

pub struct MenuPlugin;
impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Choice>().add_systems(Startup, setup).add_systems(Update, choose.before(control::keys));
    }
}

fn setup(mut commands: Commands) {
    let shade = TextShadow { offset: Vec2::splat(2.0), color: Color::srgba(0.0, 0.0, 0.0, 0.6) };
    commands
        .spawn((Board, Visibility::Hidden, Node { position_type: PositionType::Absolute, left: percent(6), top: percent(12), flex_direction: FlexDirection::Column, row_gap: px(6), padding: UiRect::axes(px(26), px(20)), border_radius: BorderRadius::all(px(10)), ..default() }, BackgroundColor(Color::srgba(0.01, 0.03, 0.06, 0.42))))
        .with_children(|p| {
            p.spawn((Text::new("SURFWAVE"), TextFont::from_font_size(68.0), shade.clone(), Node { margin: UiRect::bottom(px(22)), ..default() }));
            for (i, item) in ITEMS.iter().enumerate() {
                p.spawn((Item(i), RelativeCursorPosition::default(), Text::new(*item), TextFont::from_font_size(30.0), shade.clone(), Node { padding: UiRect::axes(px(4), px(4)), width: px(790), ..default() }));
            }
            p.spawn((About, Text::default(), TextFont::from_font_size(17.0), shade.clone(), Node { margin: UiRect::top(px(20)), ..default() }));
        });
}

fn choose(
    mut s: ResMut<Session>,
    mut choice: ResMut<Choice>,
    mut k: ResMut<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut board: Single<&mut Visibility, With<Board>>,
    (time, pad): (Res<Time<Real>>, Res<Pad>),
    mut items: Query<(&Item, &RelativeCursorPosition, &mut TextColor, &mut Text), Without<About>>,
    mut text: Single<&mut Text, With<About>>,
    mut moved: MessageReader<CursorMoved>,
    mut exit: MessageWriter<AppExit>,
) {
    let open = s.mode == Mode::Menu;
    **board = if open { Visibility::Visible } else { Visibility::Hidden };
    s.fitting = open && choice.0 == SURFER;
    if !open {
        return;
    }
    let down = k.any_just_pressed([KeyCode::ArrowDown, KeyCode::KeyS]) as usize;
    let up = k.any_just_pressed([KeyCode::ArrowUp, KeyCode::KeyW]) as usize;
    choice.0 = (choice.0 + down + ITEMS.len() - up) % ITEMS.len();
    let click = mouse.just_pressed(MouseButton::Left);
    let pointing = moved.read().count() > 0 || click;
    let over = items.iter().find(|(_, at, ..)| at.cursor_over()).map(|(i, ..)| i.0);
    if let Some(i) = over.filter(|_| pointing) {
        choice.0 = i;
    }
    let go = k.any_just_pressed([KeyCode::Enter, KeyCode::Space]) || click && over.is_some();
    // place and swell are turned through; the coast behind the menu follows
    let turns = [SURFER, PLACE, SWELL].contains(&choice.0);
    let right = k.any_just_pressed([KeyCode::ArrowRight, KeyCode::KeyD]) || go;
    let by = right as isize - k.any_just_pressed([KeyCode::ArrowLeft, KeyCode::KeyA]) as isize;
    if turns && by != 0 {
        let seed = time.elapsed().as_nanos() as u64;
        let round = |i: usize, n: usize| (i as isize + by).rem_euclid(n as isize) as usize;
        match choice.0 {
            SURFER => {
                s.who = round(s.who, PEOPLE.len());
                let who = s.who;
                s.surf.send(who);
            }
            PLACE => place::travel(&mut s, by, seed),
            _ => place::change_swell(&mut s, by, seed),
        }
    }
    for (i, _, mut c, mut text) in &mut items {
        let now = label(&s, i.0);
        if text.0 != now {
            text.0 = now;
        }
        c.0 = if i.0 == choice.0 { Color::srgb(1.0, 0.78, 0.30) } else { Color::srgba(1.0, 1.0, 1.0, 0.88) };
    }
    text.0 = about(&s, &pad, choice.0);
    if k.just_pressed(KeyCode::Escape) || go && choice.0 == QUIT {
        exit.write(AppExit::Success);
        return;
    }
    if !go || turns {
        return;
    }
    s.mode = Mode::Free;
    s.fitting = false;
    s.tour = None;
    s.autopilot = false;
    s.camera = 1;
    s.lab = choice.0 == LAB;
    if choice.0 == SCENERY { control::tour(&mut s) } else { s.surf.skip() }
    // this press was for the menu alone
    k.reset_all();
}

/// Open the menu, with the coast going by behind it.
pub fn open(s: &mut Session) {
    s.mode = Mode::Menu;
    s.lab = false;
    s.paused = false;
    s.pace = 1.0;
    control::tour(s);
}
