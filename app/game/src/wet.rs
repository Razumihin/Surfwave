//! What the surfers and the board are made of: Bevy's own material carries their pictures, `rider.wesl` lights
//! them with the sky and the sea of the place and keeps them wet.
use crate::{Session, place::PLACES, sky::Sky};
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};

/// `SOLID` things are in the depth that the water sees them by. Hair is not: its soft edges would cut holes there.
pub type WetMaterial<const SOLID: bool = true> = ExtendedMaterial<StandardMaterial, Wet<SOLID>>;

/// As in rider.wesl.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Stuff {
    Skin,
    Hair,
    Cloth,
    Rubber,
    Board,
    Fin,
    Eyes,
    Plain,
}

#[derive(Clone, Default, ShaderType, Debug)]
struct WetParams {
    a: Vec4,
    sea: Vec4,
    run: Vec4,
    press: [Vec4; 6],
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct Wet<const SOLID: bool = true> {
    #[uniform(100)]
    params: WetParams,
    #[texture(101)]
    #[sampler(102)]
    noise: Handle<Image>,
    #[texture(103, dimension = "2d_array")]
    #[sampler(104)]
    map: Handle<Image>,
    #[texture(105, dimension = "3d")]
    #[sampler(106)]
    inner: Handle<Image>,
    /// The board's own relief, see scenery/board.py.
    #[texture(107)]
    #[sampler(108)]
    shape: Option<Handle<Image>>,
    /// Whose it is; the board and the leash are nobody's.
    who: Option<usize>,
}

impl<const SOLID: bool> Wet<SOLID> {
    pub fn new(sky: &Sky, stuff: Stuff, who: Option<usize>, shape: Option<Handle<Image>>) -> Self {
        let params = WetParams { a: vec4(stuff as u8 as f32, 1.0, 0.0, 0.0), ..default() };
        Self { params, noise: sky.noise.clone(), map: sky.map.clone(), inner: sky.inner.clone(), shape, who }
    }
}

impl<const SOLID: bool> MaterialExtension for Wet<SOLID> {
    fn fragment_shader() -> ShaderRef {
        "shaders/rider.wesl".into()
    }
    fn enable_prepass() -> bool {
        SOLID
    }
}

/// The board on the water, and what presses on it, from `rider::place`.
#[derive(Resource, Default)]
pub struct Deck {
    pub ahead: Vec3,
    /// Places on the board that something covers, and how far around it is dark.
    pub press: [Vec4; 6],
}

pub struct WetPlugin;
impl Plugin for WetPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((MaterialPlugin::<WetMaterial>::default(), MaterialPlugin::<WetMaterial<false>>::default()))
            .init_resource::<Deck>()
            .add_systems(PostUpdate, (soak::<true>, soak::<false>));
    }
}

fn soak<const SOLID: bool>(s: Res<Session>, deck: Res<Deck>, mut mats: ResMut<Assets<WetMaterial<SOLID>>>) {
    let b = &s.surf.surfer;
    let shown: Vec<_> = mats.iter().filter(|(_, m)| m.extension.who.is_none_or(|w| w == s.who)).map(|(id, _)| id).collect();
    // in the menu they stand well clear of the sea
    let (up, height) = if s.fitting { (Vec3::Y, -9.0) } else { (b.normal.as_vec3(), b.pos.as_vec3().dot(b.normal.as_vec3())) };
    for id in shown {
        let Some(mut m) = mats.get_mut(id) else { continue };
        let p = &mut m.extension.params;
        p.a = vec4(p.a.x, if s.fitting { 0.35 } else { 1.0 }, PLACES[s.place].sea[2], (s.surf.t % 3600.0) as f32);
        p.sea = up.extend(height);
        p.run = deck.ahead.extend(if s.fitting { 0.0 } else { b.speed_water as f32 });
        p.press = deck.press;
    }
}
