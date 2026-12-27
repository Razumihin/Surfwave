import super::sky::{sun_dir, overcast, cloud_time, SUN_COLOR};
import super::cumulus::{heaven, Weather};
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::view;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>; // time, left and right end of the picture
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var horizon: texture_2d<f32>; // the far land
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var edge: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var fair: texture_2d<f32>; // the clear sky (skymap.wesl)
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var smooth_: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var bodies: texture_3d<f32>; // the clouds, see cumulus.wesl
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var tiled: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var inner: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var billows: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var streaks: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(10) var<uniform> air: vec4<f32>; // how hazy, strength of the sunlight

// Where the picture was taken from and what it covers (solver/panorama.cpp).
const EYE: vec3<f32> = vec3<f32>(100.0, 2.5, 0.0);
const FAR: f32 = 7000.0;
const LOW: f32 = -0.010471976;
const HIGH: f32 = 0.20245819;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - view.world_position.xyz);
    let fine = max(length(dpdx(in.world_position.xyz)), length(dpdy(in.world_position.xyz))) / length(in.world_position.xyz - view.world_position.xyz);
    // seen from here rather than from where it was taken
    let p = normalize(dir * FAR + view.world_position.xyz - EYE);
    var turn = atan2(p.z, p.x);
    turn += select(0.0, 6.2831853, turn < params.y);
    let at = vec2<f32>((turn - params.y) / (params.z - params.y), 1.0 - (asin(p.y) - LOW) / (HIGH - LOW));
    let land = textureSampleLevel(horizon, edge, at, 0.0);
    let inside = step(0.0, at.x) * step(at.x, 1.0) * step(0.0, at.y);
    let hidden = land.a * inside;
    if hidden > 0.995 { return vec4<f32>(land.rgb, 1.0); }
    var seen = heaven(normalize(vec3<f32>(dir.x, max(dir.y, 0.0015), dir.z)), fine, Weather(sun_dir(), overcast(), air.x, cloud_time()), bodies, inner, billows, streaks, tiled, fair, smooth_);
    seen = vec4<f32>(seen.rgb * air.y, seen.w);
    // the sun itself, darker toward its rim, and its glow in the thin edges of clouds
    let off = acos(clamp(dot(dir, sun_dir()), -1.0, 1.0)) / 0.0062;
    let disc = (1.0 - smoothstep(0.85, 1.05, off)) * (0.55 + 0.45 * sqrt(max(1.0 - off * off, 0.0)));
    var col = seen.rgb + SUN_COLOR * disc * 90.0 * seen.w * seen.w;
    col = mix(col, land.rgb, hidden);
    return vec4<f32>(col, 1.0);
}
