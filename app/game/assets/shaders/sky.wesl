// Procedural trade-wind sky, shared by the sky dome and by reflections in the water.
import bevy_pbr::render::mesh_view_bindings::{lights, fog};

const SUN_COLOR: vec3<f32> = vec3<f32>(1.0, 0.94, 0.84);
// The light of the place (see Light in place.rs) travels with the scene's own sun and fog.
fn sun_dir() -> vec3<f32> { return lights.directional_lights[0].direction_to_light; }
fn haze() -> vec3<f32> { return fog.base_color.rgb; }
fn zenith() -> vec3<f32> { return fog.directional_light_color.rgb; }
fn overcast() -> f32 { return fog.directional_light_color.a; }

fn sky(dir: vec3<f32>, time: f32, lod: f32, noise: texture_2d<f32>, samp: sampler) -> vec3<f32> {
    let y = max(dir.y, 0.0);
    var col = mix(haze(), zenith(), pow(y, 0.5));
    let p = dir.xz / (y + 0.12) * 0.16 + time * 0.0008;
    let c = textureSampleLevel(noise, samp, p, lod).r * 0.60
          + textureSampleLevel(noise, samp, p * 2.7, lod + 1.0).r * 0.27
          + textureSampleLevel(noise, samp, p * 7.0, lod + 2.0).r * 0.13;
    let grey = overcast();
    // blurred clouds, as rough water mirrors them, have no edges
    let soft = min(0.035 * lod, 0.16);
    let m = smoothstep(0.52 - 0.22 * grey - soft, 0.68 - 0.12 * grey + soft, c) * smoothstep(0.01, 0.12, y);
    var cloud = mix(vec3<f32>(1.0, 0.98, 0.95), vec3<f32>(0.52, 0.59, 0.68), smoothstep(0.60, 0.82, c));
    cloud = mix(cloud, cloud * vec3<f32>(0.70, 0.74, 0.79), grey);
    col = mix(col, cloud, m * (0.85 + 0.08 * grey));
    let s = max(dot(dir, sun_dir()), 0.0);
    col += SUN_COLOR * (pow(s, 12.0) * 0.10 + pow(s, 2500.0) * 25.0 * (1.0 - m));
    return col;
}
