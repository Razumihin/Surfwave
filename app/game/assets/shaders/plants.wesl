// Plants photographed in Blender, sunlight and all (scenery/plants.py): cards that turn to the
// camera and show the picture taken from its side.
import super::sky::HORIZON;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;

const VIEWS: f32 = 8.0;
const KINDS: f32 = 9.0;
const SPREAD: f32 = 3.4906585; // the pictures cover this angle, centred on the sea
const PI: f32 = 3.14159265;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>; // time
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var sheet: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var samp: sampler;

struct In {
    @location(0) foot: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) corner: vec2<f32>,
    @location(3) what: vec4<f32>, // size, kind, tint
}
struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) pick: vec4<f32>, // two views, how much of the second, kind
    @location(3) tint: f32,
}

@vertex
fn vertex(v: In) -> Out {
    let to = view.world_position.xz - v.foot.xz;
    let d = normalize(to);
    // the card's right-hand side as the camera sees it
    let right = vec3<f32>(d.y, 0.0, -d.x);
    let size = v.what.x;
    var p = v.foot + right * v.corner.x * size + vec3<f32>(0.0, v.corner.y * size, 0.0);
    // crowns sway in the trade wind
    let t = params.x;
    let sway = v.corner.y * v.corner.y * size * 0.012;
    p += right * sway * (sin(t * 1.3 + v.foot.x * 0.21 + v.foot.z * 0.13) + 0.5 * sin(t * 2.9 + v.foot.z * 0.7));
    // angle of the camera from the sea side
    var a = atan2(d.y, d.x) - PI;
    a = a + select(0.0, 2.0 * PI, a < -PI);
    let at = clamp((a / SPREAD + 0.5) * VIEWS - 0.5, 0.0, VIEWS - 1.001);
    var o: Out;
    o.clip = position_world_to_clip(p);
    o.world = p;
    o.uv = vec2<f32>(v.corner.x + 0.5, 1.0 - v.corner.y);
    // change over quickly between pictures: half of each looks like two trees
    o.pick = vec4<f32>(floor(at), floor(at) + 1.0, smoothstep(0.4, 0.6, fract(at)), v.what.y);
    o.tint = v.what.z;
    return o;
}

fn picture(uv: vec2<f32>, column: f32, row: f32) -> vec4<f32> {
    let edge = 0.004;
    let q = clamp(uv, vec2<f32>(edge), vec2<f32>(1.0 - edge));
    return textureSample(sheet, samp, (vec2<f32>(column, row) + q) / vec2<f32>(VIEWS, KINDS));
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let c = mix(picture(in.uv, in.pick.x, in.pick.w), picture(in.uv, in.pick.y, in.pick.w), in.pick.z);
    if c.a < 0.12 { discard; }
    var col = c.rgb * vec3<f32>(in.tint, mix(1.0, in.tint, 0.8), in.tint);
    col = mix(HORIZON * 0.97, col, exp(-length(view.world_position.xyz - in.world) * 0.000060));
    // sharpen the rim to about a pixel, whatever the distance
    return vec4<f32>(col, clamp((c.a - 0.45) / max(fwidth(c.a), 0.05) + 0.5, 0.0, 1.0));
}
