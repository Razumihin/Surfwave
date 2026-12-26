//! Light and the volcanic island behind the lagoon.
use crate::{noise, water::SHORE_X};
use bevy::{
    asset::RenderAssetUsages,
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster, NotShadowReceiver},
    math::ops, mesh::{Indices, PrimitiveTopology}, prelude::*};

/// Toward the sun; same as SUN in sky.wesl.
const SUN: Vec3 = vec3(0.52, 0.64, -0.565);

pub struct WorldPlugin;
impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DirectionalLightShadowMap { size: 2048 }).insert_resource(GlobalAmbientLight { color: Color::srgb(0.65, 0.8, 1.0), brightness: 420.0, ..default() })
            .add_systems(Startup, setup);
    }
}

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn island() -> Mesh {
    const NX: usize = 130;
    const NZ: usize = 420;
    let (mut p, mut c) = (vec![], vec![]);
    for j in 0..NZ {
        for i in 0..NX {
            let u = i as f32 / (NX - 1) as f32;
            let z = -3300.0 + 6600.0 * j as f32 / (NZ - 1) as f32;
            let x = SHORE_X - 60.0 + 2300.0 * u * u + 60.0 * ops::sin(z * 0.004) * (1.0 - u);
            let inland = (x - SHORE_X - 30.0 - 40.0 * ops::sin(z * 0.009)).max(0.0);
            let ends = 1.0 - step(1700.0, 3200.0, (z + 200.0).abs());
            let q = vec2(x, z) * 0.0014;
            let y = -2.0 + (x - SHORE_X + 45.0).min(60.0) * 0.07 + step(0.0, 1300.0, inland) * ends * (150.0 + 1150.0 * noise::ridged(q, 6, 4));
            let g = noise::fbm(vec2(x, z) * 0.012, 0, 4, 77) + 0.5;
            let green = Vec3::new(0.030, 0.095, 0.022).lerp(Vec3::new(0.085, 0.17, 0.045), g.clamp(0.0, 1.0));
            let col = Vec3::new(0.72, 0.64, 0.47).lerp(green, step(SHORE_X + 15.0, SHORE_X + 40.0, x));
            p.push([x, y, z]);
            c.push([col.x, col.y, col.z, 1.0]);
        }
    }
    let mut ix = vec![];
    for j in 0..NZ - 1 {
        for i in 0..NX - 1 {
            let q = (j * NX + i) as u32;
            let n = NX as u32;
            ix.extend([q, q + n, q + 1, q + 1, q + n, q + n + 1]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, c)
        .with_inserted_indices(Indices::U32(ix))
        .with_computed_smooth_normals()
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    commands.spawn((DirectionalLight { illuminance: 4200.0, color: Color::srgb(1.0, 0.95, 0.86), shadow_maps_enabled: true, ..default() }, Transform::default().looking_to(-SUN, Vec3::Y),
        // only the surfer casts shadows, so keep the map tight around the action
        CascadeShadowConfigBuilder { num_cascades: 1, minimum_distance: 0.1, maximum_distance: 26.0, ..default() }.build(),
    ));
    commands.spawn((Mesh3d(meshes.add(island())), MeshMaterial3d(mats.add(StandardMaterial { perceptual_roughness: 1.0, reflectance: 0.1, ..default() })), NotShadowCaster, NotShadowReceiver));
}
