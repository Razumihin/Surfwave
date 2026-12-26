// The coast: sand, grass, earth and houses. Vertex colour carries the albedo, its alpha is 0 for
// the ground and 1 for things built. The light matches the picture of the far land (solver/panorama.cpp).
import super::sky::{SUN, HORIZON};
import bevy_pbr::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;


@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>; // time
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var samp: sampler;

struct In {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,      // ground: metres from the waterline, openness.
    @location(3) color: vec4<f32>,
}
struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
}

@vertex
fn vertex(v: In) -> Out {
    let p = v.position;
    var o: Out;
    o.clip = position_world_to_clip(p);
    o.world = p;
    o.normal = v.normal;
    o.uv = v.uv;
    o.color = v.color;
    return o;
}

fn tex(p: vec2<f32>) -> vec4<f32> { return textureSample(noise, samp, p); }

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let to_eye = view.world_position.xyz - in.world;
    let dist = length(to_eye);
    let V = to_eye / dist;
    var n = normalize(in.normal);
    var c = in.color.rgb;
    var open = 1.0;
    var gloss = 0.0;
    let kind = in.color.a;
    let w = in.world;
    let soft = tex(w.xz * 0.021);
    let mid = tex(w.xz * 0.13);
    let grain = tex(w.xz * 0.9);
    let side = tex(vec2<f32>(w.x + w.z, w.y) * 0.31);
    let near = 1.0 / (1.0 + dist * 0.01);
    if kind < 0.5 {
        open = in.uv.y;
        let s = in.uv.x;
        let sand = 1.0 - smoothstep(30.0, 38.0, s + (soft.r - 0.5) * 26.0);
        // the wash leaves the sand dark and shining, up to where the last waves reached
        let reach = 5.0 + 5.0 * soft.r + 1.6 * sin(params.x * 0.42 + w.z * 0.05 + soft.r * 5.0);
        let wet = 1.0 - smoothstep(reach - 1.5, reach + 2.5, s);
        let dry = vec3<f32>(0.60, 0.50, 0.355) * (0.86 + 0.28 * grain.r) * (0.90 + 0.2 * mid.r);
        let damp = vec3<f32>(0.27, 0.205, 0.135);
        let bare = mix(dry, damp, wet);
        let lines = smoothstep(0.62, 0.70, mid.g) * smoothstep(11.0, 13.0, s + soft.r * 6.0) * (1.0 - smoothstep(14.0, 18.0, s + soft.r * 6.0)); // drift line
        c = mix(c * (0.65 + 0.7 * mid.r) * (0.7 + 0.6 * grain.r), mix(bare, vec3<f32>(0.12, 0.085, 0.05), lines * 0.6), sand);
        n = normalize(n + vec3<f32>((mid.b - 0.5) + (grain.b - 0.5), 0.0, (mid.a - 0.5) + (grain.a - 0.5)) * mix(1.1, 0.5 * (1.0 - 0.9 * wet), sand) * near);
        gloss = wet * sand;
    } else {
        c *= 0.8 + 0.4 * side.r;
    }
    let nl = dot(n, SUN);
    let sun = max(nl, 0.0) * smoothstep(0.15, 0.55, open);
    let sky = vec3<f32>(0.27, 0.37, 0.52) * open * (0.6 + 0.4 * n.y) + vec3<f32>(0.10, 0.085, 0.05) * (1.0 - n.y) * 0.5;
    var col = c * (vec3<f32>(1.12, 1.03, 0.90) * sun + sky) * 1.55;
    let R = reflect(-V, n);
    let fres = 0.03 + 0.97 * pow(1.0 - clamp(dot(n, V), 0.0, 1.0), 5.0);
    col = mix(col, mix(HORIZON, vec3<f32>(0.10, 0.25, 0.52), sqrt(max(R.y, 0.0))), gloss * fres);
    col = mix(HORIZON * 0.97, col, exp(-dist * 0.000060));
    return vec4<f32>(col, 1.0);
}
