//! Turning the camera by dragging with the mouse: round the surfer, or where it stands if that is what the camera does.
use crate::{Mode, Session, lab};
use bevy::{input::mouse::AccumulatedMouseMotion, prelude::*, ui::RelativeCursorPosition};
use std::f32::consts::{PI, TAU};

/// Radians for every pixel dragged.
const PER_PIXEL: f32 = 0.005;
/// How low and how high the camera goes round something, and how far it looks up or down from where it stands, rad.
const ROUND: (f32, f32) = (0.03, 1.45);
const STANDING: (f32, f32) = (-1.2, 1.2);

/// How far the view is turned from where the camera would have it: yaw, and up over what it looks at.
#[derive(Resource, Default)]
pub struct Orbit {
    /// Where it has been dragged to; `now` follows, a little softer.
    to: Vec2,
    now: Vec2,
    held: bool,
    /// The camera stands still and only turns its head.
    standing: bool,
    /// Raised by this much to see over a wave in between, rad.
    lift: f32,
}

impl Orbit {
    pub fn turned(&self) -> bool {
        self.now.length() > 0.01
    }

    /// Back to where the camera would have it, the short way; not while it is being dragged.
    pub fn reset(&mut self, at_once: bool) {
        if !self.held {
            self.to = Vec2::ZERO;
            self.now.x = (self.now.x + PI).rem_euclid(TAU) - PI;
            if at_once {
                (self.now, self.lift) = (Vec2::ZERO, 0.0);
            }
        }
    }

    #[cfg(test)]
    fn at(yaw: f32, up: f32) -> Self {
        Orbit { to: vec2(yaw, up), now: vec2(yaw, up), ..default() }
    }
    /// Turn it without a mouse, for `--shots`.
    pub fn set(&mut self, yaw: f32, up: f32) {
        (self.to, self.now) = (vec2(yaw, up), vec2(yaw, up));
    }

    /// Turn it by a stick: that way goes what one sees, not what one takes hold of.
    pub fn steer(&mut self, by: Vec2) {
        self.to += vec2(by.x, -by.y) * if self.standing { -1.0 } else { 1.0 };
    }

    /// The camera at `eye`, looking at `look`, turned round `pivot`; round itself if that is `eye`. `clear` tells whether
    /// nothing stands before the lens there.
    pub fn apply(&mut self, eye: Vec3, look: Vec3, pivot: Vec3, dt: f32, clear: impl Fn(Vec3) -> bool) -> (Vec3, Vec3) {
        let standing = pivot == eye;
        self.standing = standing;
        // standing still it is the view that follows the mouse, going round it is what one looks at
        let (from, (low, high), way) = if standing { (eye - look, STANDING, -1.0) } else { (eye - pivot, ROUND, 1.0) };
        let up = from.normalize_or(Vec3::Z).y.asin();
        // no further than it goes, or one would have to drag all that back again
        let (low, high) = ((low - up).min(0.0), (high - up).max(0.0));
        self.to.y = way * (way * self.to.y).clamp(low, high);
        self.now.y = way * (way * self.now.y).clamp(low, high);
        if !self.turned() {
            self.lift = 0.0;
            return (eye, look);
        }
        let axis = from.cross(Vec3::Y).normalize_or(Vec3::NEG_X);
        let turn = |lift: f32| Quat::from_rotation_y(-way * self.now.x) * Quat::from_axis_angle(axis, (way * self.now.y + lift).min(high));
        let to = if standing { 0.0 } else { (0..9).map(|i| i as f32 * 0.12).find(|l| clear(pivot + turn(*l) * (eye - pivot))).unwrap_or(0.96) };
        self.lift += (to - self.lift) * (1.0 - (-6.0 * dt).exp());
        let q = turn(self.lift);
        (pivot + q * (eye - pivot), pivot + q * (look - pivot))
    }
}

/// Follow the mouse while its left button is down; the right one turns the view back.
pub fn drag(mut o: ResMut<Orbit>, s: Res<Session>, button: Res<ButtonInput<MouseButton>>, mouse: Res<AccumulatedMouseMotion>, panel: Query<&RelativeCursorPosition, With<lab::Panel>>, time: Res<Time<Real>>) {
    let free = s.mode == Mode::Free && s.tour.is_none();
    // the lab's sliders are dragged too
    if button.just_pressed(MouseButton::Left) && free && !(s.lab && panel.iter().any(|p| p.cursor_over())) {
        o.held = true;
    }
    o.held &= free && button.pressed(MouseButton::Left);
    if o.held {
        o.to += mouse.delta * PER_PIXEL;
    }
    if button.just_pressed(MouseButton::Right) {
        o.reset(false);
    }
    let ease = 1.0 - (-18.0 * time.delta_secs()).exp();
    let by = (o.to - o.now) * if o.held { ease } else { ease.min(1.0 - (-7.0 * time.delta_secs()).exp()) };
    o.now += by;
}

#[cfg(test)]
mod tests {
    use super::*;

    const SURFER: Vec3 = vec3(10.0, 2.0, -40.0);

    /// Dragged anywhere the camera stays as far from the surfer as it was, above the water, and has them
    /// where they were in the picture.
    #[test]
    fn it_goes_round_the_surfer() {
        let (eye, look) = (SURFER + vec3(3.0, 2.0, 5.0), SURFER + vec3(0.0, 0.5, -3.0));
        let place = |eye: Vec3, look: Vec3| Transform::from_translation(eye).looking_at(look, Vec3::Y).compute_affine().inverse().transform_point3(SURFER);
        for (yaw, up) in (-8..=8).flat_map(|a| (-4..=4).map(move |b| (a as f32 * 0.9, b as f32 * 0.7))) {
            let (e, l) = Orbit::at(yaw, up).apply(eye, look, SURFER, 0.016, |_| true);
            assert!((e.distance(SURFER) - eye.distance(SURFER)).abs() < 1e-3 && e.y > SURFER.y, "{yaw} {up}: {e}");
            // (the horizon stays level, which shifts them a little when it goes up or down too)
            let (now, was) = (place(e, l), place(eye, look));
            assert!(if up == 0.0 { now.distance(was) < 0.02 } else { now.with_z(0.0).length() < 0.5 * -now.z }, "{yaw} {up}: {now} was {was}");
        }
    }

    /// What one takes hold of goes along with the mouse, whichever kind of camera it is.
    #[test]
    fn the_view_follows_the_mouse() {
        let eye = SURFER + vec3(0.0, 1.0, 6.0);
        let seen = |e: Vec3, l: Vec3, p: Vec3| Transform::from_translation(e).looking_at(l, Vec3::Y).compute_affine().inverse().transform_point3(p);
        // dragged a little to the right and down
        for (pivot, thing) in [(SURFER, SURFER + vec3(0.0, 0.0, 1.0)), (eye, SURFER)] {
            let was = seen(eye, SURFER, thing);
            let (e, l) = Orbit::at(0.1, 0.1).apply(eye, SURFER, pivot, 0.016, |_| true);
            let now = seen(e, l, thing);
            assert!(now.x > was.x + 0.01 && now.y < was.y - 0.01, "round {pivot}: {was} to {now}");
        }
    }

    /// A stick to the right looks to the right, up looks up.
    #[test]
    fn a_stick_turns_the_head() {
        let eye = SURFER + vec3(0.0, 1.0, 6.0);
        for pivot in [SURFER, eye] {
            let mut o = Orbit::default();
            o.apply(eye, SURFER, pivot, 0.016, |_| true);
            o.steer(vec2(0.1, 0.05));
            o.now = o.to;
            let (e, l) = o.apply(eye, SURFER, pivot, 0.016, |_| true);
            let (was, now) = ((SURFER - eye).normalize(), (l - e).normalize());
            assert!(now.x > was.x + 0.05 && now.y > was.y + 0.02, "{pivot}: {was} to {now}");
        }
    }

    /// With a wave in between it rises until it sees over it.
    #[test]
    fn it_looks_over_the_wave() {
        let eye = SURFER + vec3(0.0, 1.0, 6.0);
        let mut o = Orbit::at(3.0, 0.0);
        let clear = |c: Vec3| c.y > SURFER.y + 3.0;
        let end = (0..200).map(|_| o.apply(eye, SURFER, SURFER, 0.016, clear).0).last().unwrap();
        assert!(clear(end), "{end}");
        o.reset(true);
        assert_eq!(o.apply(eye, SURFER, SURFER, 0.016, clear), (eye, SURFER));
    }

    /// The left button drags, the right one turns back; not in the menu, during the flight, or over the sliders of the lab.
    #[test]
    fn the_mouse_turns_it() {
        use bevy::ecs::system::RunSystemOnce;
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
        let mut world = World::new();
        let mut time = Time::<Real>::default();
        time.advance_by(std::time::Duration::from_millis(16));
        world.insert_resource(time);
        world.init_resource::<Orbit>();
        world.insert_resource(Session { place: 0, surf: surfwave_sim::surf::Surf::new(&data, 3, 11), autopilot: false, paused: false, camera: 1, input: default(), tour: None, lab: false, pace: 1.0, mode: Mode::Free, who: 0, fitting: false });
        let sliders = world.spawn((lab::Panel, RelativeCursorPosition { cursor_over: true, normalized: None })).id();
        // press, drag 100 pixels, let go
        let drag_it = |world: &mut World| {
            world.insert_resource(Orbit::default());
            let mut b = ButtonInput::<MouseButton>::default();
            b.press(MouseButton::Left);
            world.insert_resource(b);
            world.insert_resource(AccumulatedMouseMotion { delta: vec2(50.0, 0.0) });
            for _ in 0..2 {
                world.run_system_once(drag).unwrap();
                world.resource_mut::<ButtonInput<MouseButton>>().clear();
            }
            world.resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);
            for _ in 0..100 {
                world.run_system_once(drag).unwrap();
            }
            world.resource::<Orbit>().now.x
        };
        assert!((drag_it(&mut world) - 100.0 * PER_PIXEL).abs() < 1e-3);
        world.resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
        for _ in 0..200 {
            world.run_system_once(drag).unwrap();
        }
        assert!(!world.resource::<Orbit>().turned());
        world.resource_mut::<Session>().lab = true;
        assert_eq!(drag_it(&mut world), 0.0);
        world.get_mut::<RelativeCursorPosition>(sliders).unwrap().cursor_over = false;
        assert!(drag_it(&mut world) > 0.4);
        world.resource_mut::<Session>().tour = Some(1.0);
        assert_eq!(drag_it(&mut world), 0.0);
        (world.resource_mut::<Session>().tour, world.resource_mut::<Session>().mode) = (None, Mode::Menu);
        assert_eq!(drag_it(&mut world), 0.0);
    }
}
