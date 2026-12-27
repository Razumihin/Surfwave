//! The camera's own marks on the picture: glare toward the sun, darker corners, a trace of colour fringe and
//! grain. Glow around bright spots (bloom) comes before, the tone curve and grading after (view.rs).
use crate::place::PLACES;
use bevy::{
    core_pipeline::{
        fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin},
        schedule::Core3dSystems,
        tonemapping::tonemapping,
    },
    ecs::{schedule::ScheduleConfigs, system::BoxedSystem},
    post_process::bloom::bloom,
    prelude::*,
    render::{RenderApp, extract_component::ExtractComponent, render_resource::ShaderType},
    shader::ShaderRef,
};

#[derive(Component, ExtractComponent, ShaderType, Clone, Copy, Default)]
#[extract_app(RenderApp)]
pub struct Lens {
    /// Where the sun is on the screen, 1 if it is before the camera, and the time.
    sun: Vec4,
    glare: Vec4,
    /// Darkening of the corners, colour fringe, grain, sharpening.
    look: Vec4,
}

impl Lens {
    pub fn new() -> Self {
        Self { look: vec4(0.10, 0.0014, 0.012, 0.35), ..default() }
    }
}

impl FullscreenMaterial for Lens {
    fn fragment_shader() -> ShaderRef {
        "shaders/lens.wesl".into()
    }
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(Core3dSystems::PostProcess).after(bloom).before(tonemapping)
    }
}

pub struct LensPlugin;
impl Plugin for LensPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FullscreenMaterialPlugin::<Lens>::default()).add_systems(PostUpdate, aim.after(TransformSystems::Propagate));
    }
}

fn aim(s: Res<crate::Session>, time: Res<Time>, cam: Single<(&mut Lens, &Camera, &GlobalTransform)>) {
    let (mut lens, camera, at) = cam.into_inner();
    let l = &PLACES[s.place].light;
    let sun = l.sun.normalize();
    let on = camera.world_to_ndc(at, at.translation() + sun * 1000.0).filter(|_| at.forward().dot(sun) > 0.05);
    let p = on.map_or(Vec2::splat(-9.0), |p| vec2(0.5 + 0.5 * p.x, 0.5 - 0.5 * p.y));
    lens.sun = vec4(p.x, p.y, on.is_some() as u8 as f32, time.elapsed_secs_wrapped());
    lens.glare = vec4(1.0, 0.93, 0.80, 0.30 * (1.0 - 0.5 * l.overcast));
}
