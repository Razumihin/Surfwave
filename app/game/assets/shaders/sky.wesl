// Procedural trade-wind sky, shared by the sky dome and by reflections in the water.

const SUN: vec3<f32> = vec3<f32>(0.52, 0.64, -0.565);   // toward the sun, normalised
const SUN_COLOR: vec3<f32> = vec3<f32>(1.0, 0.94, 0.84);
const HORIZON: vec3<f32> = vec3<f32>(0.42, 0.60, 0.76);

fn sky(dir: vec3<f32>, time: f32, lod: f32, noise: texture_2d<f32>, samp: sampler) -> vec3<f32> {
    let y = max(dir.y, 0.0);
    var col = mix(HORIZON, vec3<f32>(0.045, 0.16, 0.46), pow(y, 0.5));
    let p = dir.xz / (y + 0.12) * 0.16 + time * 0.0008;
    let c = textureSampleLevel(noise, samp, p, lod).r * 0.60
          + textureSampleLevel(noise, samp, p * 2.7, lod + 1.0).r * 0.27
          + textureSampleLevel(noise, samp, p * 7.0, lod + 2.0).r * 0.13;
    let m = smoothstep(0.52, 0.68, c) * smoothstep(0.01, 0.12, y);
    let cloud = mix(vec3<f32>(1.0, 0.98, 0.95), vec3<f32>(0.52, 0.59, 0.68), smoothstep(0.60, 0.82, c));
    col = mix(col, cloud, m * 0.85);
    let s = max(dot(dir, SUN), 0.0);
    col += SUN_COLOR * (pow(s, 12.0) * 0.10 + pow(s, 2500.0) * 25.0 * (1.0 - m));
    return col;
}
