// Simulated droplets, one camera-facing quad each.
import super::sky::HORIZON;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<storage, read> drops: array<vec4<f32>>; // position, size
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> motion: array<vec4<f32>>; // velocity, opacity

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) alpha: f32,
}

@vertex
fn vertex(@location(0) v: vec3<f32>) -> Out {
    let i = u32(v.x + 0.5);
    var o: Out;
    o.corner = v.yz;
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
    let p = d.xyz + right * v.y * d.w + up * v.z * (d.w + speed * 0.006);
    o.clip = position_world_to_clip(p);
    o.alpha = motion[i].w;
    return o;
}
@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let r = length(in.corner);
    let lit = 0.86 + 0.16 * in.corner.y;
    return vec4<f32>(mix(vec3<f32>(0.95, 0.98, 1.0) * lit, HORIZON, 0.10), in.alpha * smoothstep(1.0, 0.45, r));
}
