import super::sky::sky;
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::view;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>; // time, left and right end of the picture
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var samp: sampler;

@group(constants::MATERIAL_BIND_GROUP) @binding(3) var horizon: texture_2d<f32>; // the far land
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var edge: sampler;

// Where the picture was taken from and what it covers (solver/panorama.cpp).
const EYE: vec3<f32> = vec3<f32>(100.0, 2.5, 0.0);
const FAR: f32 = 7000.0;
const LOW: f32 = -0.010471976;
const HIGH: f32 = 0.20245819;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - view.world_position.xyz);
    var col = sky(dir, params.x, 0.0, noise, samp);
    // seen from here rather than from where it was taken
    let p = normalize(dir * FAR + view.world_position.xyz - EYE);
    var turn = atan2(p.z, p.x);
    turn += select(0.0, 6.2831853, turn < params.y);
    let at = vec2<f32>((turn - params.y) / (params.z - params.y), 1.0 - (asin(p.y) - LOW) / (HIGH - LOW));
    let land = textureSampleLevel(horizon, edge, at, 0.0);
    let inside = step(0.0, at.x) * step(at.x, 1.0) * step(0.0, at.y);
    col = mix(col, land.rgb, land.a * inside);
    return vec4<f32>(col, 1.0);
}
