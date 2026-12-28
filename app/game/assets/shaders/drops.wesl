// Water thrown up by the board and by falls. The simulation carries a few thousand lumps; each is shown as the burst
// of fine drops it comes apart into, with the mist between them: one camera-facing quad each.
import super::sky::{haze, overcast};
import super::mist::{burst, wisp};
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<storage, read> drops: array<vec4<f32>>; // position, size
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> motion: array<vec4<f32>>; // velocity, opacity

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) @interpolate(flat) seed: vec2<f32>,
    @location(3) long: f32, // how much longer than wide
}

@vertex
fn vertex(@location(0) v: vec3<f32>) -> Out {
    let i = u32(v.x + 0.5);
    var o: Out;
    o.corner = v.yz;
    o.long = 1.0;
    if i >= arrayLength(&drops) || drops[i].w <= 0.0 {
        o.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
        o.alpha = 0.0;
        return o;
    }
    let d = drops[i];
    let eye = normalize(view.world_position.xyz - d.xyz);
    // stretch along the motion, as a shutter would see it
    let vel = motion[i].xyz;
    let flat_v = vel - eye * dot(vel, eye);
    let speed = length(flat_v);
    let up = select(vec3<f32>(0.0, 1.0, 0.0), flat_v / max(speed, 0.001), speed > 0.2);
    let right = normalize(cross(up, eye));
    // it comes apart as it flies (opacity counts down with age, see update_live in water.rs)
    let age = 2.5 * (1.0 - motion[i].w / 0.85);
    let wide = 0.022 + 2.4 * d.w + 0.16 * min(age, 1.2);
    let tall = wide + speed * 0.014;
    o.long = tall / wide;
    o.seed = fract(d.w * vec2<f32>(91731.7, 53197.3)) * 61.0;
    o.clip = position_world_to_clip(d.xyz + right * v.y * wide + up * v.z * tall);
    o.alpha = motion[i].w / (1.0 + 2.2 * age) * smoothstep(0.0, 0.03, age + 0.005);
    return o;
}
@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let r = length(in.corner);
    let wide = max(fwidth(in.corner.x), fwidth(in.corner.y));
    let cover = smoothstep(1.0, 0.55, r) * burst(in.corner, in.seed, 6.5, wide) + 0.20 * wisp(in.corner, in.seed);
    let lit = (0.92 + 0.10 * in.corner.y) * (1.0 - 0.12 * overcast());
    return vec4<f32>(mix(vec3<f32>(0.95, 0.98, 1.0) * lit, haze(), 0.10), clamp(in.alpha * cover * 1.25, 0.0, 1.0));
}
