// The light of the place, and the sky as painted by skymap.wesl for all that mirrors it.
import super::clouds::{unfold, STEP, KEPT, WIND, HEIGHT};
import super::cumulus::{sun_on_sea, Weather};
import bevy_pbr::render::mesh_view_bindings::{lights, fog};

const SUN_COLOR: vec3<f32> = vec3<f32>(1.0, 0.94, 0.84);
// The light of the place (see Light in place.rs) travels with the scene's own sun and fog.
fn sun_dir() -> vec3<f32> { return lights.directional_lights[0].direction_to_light; }
fn haze() -> vec3<f32> { return fog.base_color.rgb; }
fn zenith() -> vec3<f32> { return fog.directional_light_color.rgb; }
fn overcast() -> f32 { return fog.directional_light_color.a; }
fn cloud_time() -> f32 { return fog.directional_light_exponent; }

// The sky in one direction, blurred by `lod`; w is how much of the sun gets past the clouds. The two
// pictures on show melt into each other, each moved on by the wind to where its clouds are by now.
fn sky(dir: vec3<f32>, lod: f32, pictures: texture_2d_array<f32>, samp: sampler) -> vec4<f32> {
    let t = cloud_time() / STEP;
    let f = fract(t);
    let k = i32(floor(t));
    let blown = vec3<f32>(WIND.x, 0.0, WIND.y) * STEP * max(dir.y, 0.0) / HEIGHT;
    let a = textureSampleLevel(pictures, samp, unfold(normalize(dir - blown * f)), k % KEPT, lod);
    let b = textureSampleLevel(pictures, samp, unfold(normalize(dir + blown * (1.0 - f))), (k + 1) % KEPT, lod);
    return mix(a, b, f);
}
// What distant things fade into, looking along `dir`.
fn distance_colour(dir: vec3<f32>, pictures: texture_2d_array<f32>, samp: sampler) -> vec3<f32> {
    return sky(normalize(vec3<f32>(dir.x, 0.004, dir.z)), 3.0, pictures, samp).rgb;
}
// Share of the sunlight that the clouds let through to a place on the sea.
fn sunlit(world: vec3<f32>, inner: texture_3d<f32>, tiled: sampler) -> f32 {
    return sun_on_sea(world.xz * 0.001, Weather(sun_dir(), overcast(), 0.0, cloud_time()), inner, tiled);
}
