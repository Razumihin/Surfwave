// The coast. Its ground is laid from materials modelled in Blender (scenery/ground.py), its houses are looked up
// as they were lit there, and what stands on it shades it (Shade in scenery.rs). The light matches the picture
// of the far land (solver/panorama.cpp).
import super::sky::{sun_dir, haze, zenith};
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>; // time, which of PLACES
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var ground: texture_2d_array<f32>; // colour, height
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var tiled: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var shape: texture_2d_array<f32>;  // slope, openness
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var built: texture_2d<f32>;        // lit colour, 1 where it is glass
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var clamped: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var shade: texture_2d<f32>;        // sun, sky

// Layers of the ground pictures, and the side of each square in metres.
const SAND = 0; const GRASS = 1; const LITTER = 2; const COBBLES = 3; const MOSS = 4; const RUBBLE = 5; const ROCK = 6;
const LAYERS = array<f32, 7>(3.0, 3.0, 5.0, 6.0, 6.0, 8.0, 4.0);

// What each place is made of: the shore, what covers it, what covers the rest, and their tints.
struct Coat { shore: i32, cover: i32, other: i32, sand: vec3<f32>, green: vec3<f32>, dark: vec3<f32>, rock: vec3<f32> }
fn coat() -> Coat {
    switch i32(params.y) {
        case 0: { return Coat(SAND, GRASS, LITTER, vec3<f32>(0.95, 0.92, 0.88), vec3<f32>(1.05, 1.0, 0.95), vec3<f32>(0.8, 0.8, 0.75), vec3<f32>(2.0, 1.25, 0.85)); }
        case 1: { return Coat(SAND, GRASS, LITTER, vec3<f32>(1.02, 1.03, 1.08), vec3<f32>(0.85, 1.1, 0.9), vec3<f32>(0.8, 0.9, 0.75), vec3<f32>(1.0, 1.0, 0.95)); }
        case 2: { return Coat(COBBLES, MOSS, GRASS, vec3<f32>(0.95, 0.97, 1.0), vec3<f32>(0.92, 0.82, 0.80), vec3<f32>(1.25, 1.24, 1.20), vec3<f32>(0.9, 0.9, 0.9)); }
        default: { return Coat(RUBBLE, MOSS, GRASS, vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(0.92, 0.78, 0.80), vec3<f32>(1.25, 1.22, 1.20), vec3<f32>(0.85, 0.82, 0.80)); }
    }
}

struct In {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,      // ground: metres from the waterline, openness. Stones: openness. Built: place in the picture
    @location(3) color: vec4<f32>,   // ground: shares of cover, other and bare rock, snow. Else tint, 2 for stones, 3 for built
}
// taken inside the triangle: far ground is seen so flat that values run wild just outside it
struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) @interpolate(perspective, centroid) normal: vec3<f32>,
    @location(2) @interpolate(perspective, centroid) uv: vec2<f32>,
    @location(3) @interpolate(perspective, centroid) color: vec4<f32>,
}

@vertex
fn vertex(v: In) -> Out {
    var o: Out;
    o.clip = position_world_to_clip(v.position);
    o.world = v.position;
    o.normal = v.normal;
    o.uv = v.uv;
    o.color = v.color;
    return o;
}

fn tex(p: vec2<f32>) -> vec4<f32> { return textureSample(noise, samp, p); }

struct Stuff { colour: vec3<f32>, height: f32, slope: vec2<f32>, open: f32 }
fn mixed(a: Stuff, b: Stuff, t: f32) -> Stuff {
    return Stuff(mix(a.colour, b.colour, t), mix(a.height, b.height, t), mix(a.slope, b.slope, t), mix(a.open, b.open, t));
}
fn one(layer: i32, q: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> Stuff {
    let a = textureSampleGrad(ground, tiled, q, layer, dx, dy);
    let b = textureSampleGrad(shape, tiled, q, layer, dx, dy);
    return Stuff(a.rgb, a.a, b.rg * 2.0 - 1.0, b.b);
}
// Close by as it is; further off a larger, turned copy takes over, so that the squares never show and
// there is always something left to see.
const TURN = mat2x2<f32>(0.809, 0.588, -0.588, 0.809);
fn stuff(layer: i32, p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, far: f32) -> Stuff {
    var sizes = LAYERS;
    let k = 1.0 / sizes[layer];
    let big = k / 2.7;
    var o: Stuff;
    if far < 0.99 { o = one(layer, p * k, dx * k, dy * k); }
    if far > 0.01 {
        var b = one(layer, TURN * p * big, TURN * dx * big, TURN * dy * big);
        b.slope = b.slope * TURN;
        if far < 0.99 { o = mixed(o, b, far); } else { o = b; }
    }
    return o;
}
// Lay b over a: it comes first where a is low and b is high.
fn over(a: Stuff, b: Stuff, share: f32) -> Stuff {
    return mixed(a, b, smoothstep(-0.12, 0.12, share * 1.5 - 0.75 + (b.height - a.height) * 0.5 * (1.0 - abs(2.0 * share - 1.0))));
}
fn mirror(R: vec3<f32>) -> vec3<f32> {
    return mix(haze(), zenith() * vec3<f32>(1.6, 1.4, 1.1) + 0.03, sqrt(max(R.y, 0.0)));
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let to_eye = view.world_position.xyz - in.world;
    let dist = length(to_eye);
    let V = to_eye / dist;
    let kind = in.color.a;
    let w = in.world;
    let mist = exp(-dist * 0.000060);
    if kind > 2.5 {
        let c = textureSample(built, clamped, in.uv);
        let n = normalize(in.normal);
        let f = 0.04 + 0.96 * pow(1.0 - abs(dot(n, V)), 5.0);
        let col = mix(c.rgb * in.color.rgb, mirror(reflect(-V, n)), c.a * clamp(f * 1.5 + 0.10, 0.0, 1.0));
        return vec4<f32>(mix(haze() * 0.97, col, mist), 1.0);
    }
    var n = normalize(in.normal);
    let soft = tex(w.xz * 0.021);
    let mid = tex(w.xz * 0.13);
    let coat = coat();
    let dx = dpdx(w);
    let dy = dpdy(w);
    var s: Stuff;
    var open = in.uv.x;
    var lit = 1.0;
    var gloss = 0.0;
    var wet = 0.0;
    if kind > 1.5 {
        // stones: the picture is laid on from three sides
        let b = pow(abs(n), vec3<f32>(4.0));
        let k = 1.0 / 2.6;
        var slope = vec3<f32>(0.0);
        s = Stuff(vec3<f32>(0.0), 0.0, vec2<f32>(0.0), 0.0);
        let sum = b.x + b.y + b.z;
        if b.x > 0.08 * sum { let q = one(ROCK, w.zy * k, dx.zy * k, dy.zy * k); s.colour += q.colour * b.x; s.open += q.open * b.x; slope += vec3<f32>(0.0, q.slope.y, q.slope.x) * b.x; }
        if b.y > 0.08 * sum { let q = one(ROCK, w.xz * k, dx.xz * k, dy.xz * k); s.colour += q.colour * b.y; s.open += q.open * b.y; slope += vec3<f32>(q.slope.x, 0.0, q.slope.y) * b.y; }
        if b.z > 0.08 * sum { let q = one(ROCK, w.xy * k, dx.xy * k, dy.xy * k); s.colour += q.colour * b.z; s.open += q.open * b.z; slope += vec3<f32>(q.slope.x, q.slope.y, 0.0) * b.z; }
        let all = dot(b, step(vec3<f32>(0.08 * sum), b));
        s.colour *= in.color.rgb * vec3<f32>(0.85, 0.84, 0.85) / all;
        s.open /= all;
        n = normalize(n + slope / all * 0.9);
        // the sea keeps the foot black; dry tops go grey, and mossy in the north
        wet = 1.0 - smoothstep(0.5, 1.5, w.y + mid.r * 1.4 - 0.7);
        let top = smoothstep(0.35, 0.8, n.y) * (1.0 - wet);
        s.colour = mix(s.colour, s.colour * 1.35 + 0.012, top);
        if params.y > 1.5 { s.colour = mix(s.colour, vec3<f32>(0.13, 0.125, 0.07), top * smoothstep(0.50, 0.68, mid.r) * smoothstep(2.6, 4.0, w.y)); }
        gloss = wet * 0.5;
    } else {
        open = in.uv.y;
        let inland = in.uv.x;
        let far = smoothstep(45.0, 85.0, dist);
        let p = w.xz;
        let wide = tex(w.xz * 0.0033).r;
        let edge = (soft.r - 0.5) * 26.0 + (mid.r - 0.5) * 7.0;
        let cover = smoothstep(29.0, 37.0, inland + edge);
        if cover < 0.99 {
            s = stuff(coat.shore, p, dx.xz, dy.xz, far);
            s.colour *= coat.sand * (0.86 + 0.28 * soft.g);
        }
        if cover > 0.01 {
            var c = Stuff(vec3<f32>(0.0), 0.0, vec2<f32>(0.0), 1.0);
            let share = clamp(in.color.g + (mid.r - 0.5) * 0.9 * (1.0 - abs(2.0 * in.color.g - 1.0)), 0.0, 1.0);
            if share < 0.95 { c = stuff(coat.cover, p, dx.xz, dy.xz, far); c.colour *= coat.green * mix(vec3<f32>(1.15, 1.05, 0.95), vec3<f32>(0.80, 0.92, 0.85), smoothstep(0.35, 0.65, soft.r)); }
            if share > 0.05 {
                var o = stuff(coat.other, p, dx.xz, dy.xz, far);
                if params.y > 1.5 { o.colour = mix(dot(o.colour, vec3<f32>(0.3, 0.6, 0.1)) * vec3<f32>(1.32, 1.02, 0.55), o.colour, 0.25); } // faded by winter
                o.colour *= coat.dark * (0.7 + 0.6 * soft.r);
                if share < 0.95 { c = over(c, o, share); } else { c = o; }
            }
            let bare = clamp(in.color.b + (mid.r - 0.5) * 0.8 * step(0.02, in.color.b), 0.0, 1.0);
            if bare > 0.05 {
                var r = stuff(ROCK, p, dx.xz, dy.xz, far);
                r.colour *= coat.rock * (0.8 + 0.4 * soft.r);
                c = over(c, r, bare);
            }
            // snow fills the hollows first
            let snow = smoothstep(0.42, 0.62, in.color.a * 1.05 + (0.5 - c.height) * 0.55 + (mid.r - 0.5) * 0.7 - 0.12);
            c.colour = mix(c.colour, vec3<f32>(0.60, 0.64, 0.70), snow);
            c.slope *= 1.0 - 0.75 * snow;
            c.open = mix(c.open, 1.0, snow * 0.8);
            c.colour *= 0.65 + 0.7 * wide;
            if cover < 0.99 { s = over(s, c, cover); } else { s = c; }
        }
        // the wash leaves the shore dark, and shining where the last wave has just drained away
        let ragged = 5.0 * soft.r + 1.6 * sin(params.x * 0.42 + w.z * 0.05 + soft.r * 5.0);
        let reach = 4.0 + ragged;
        wet = 1.0 - smoothstep(reach - 1.0, reach + 5.0 + 3.0 * mid.r, inland);
        let film = 1.0 - smoothstep(reach - 4.0, reach - 0.5, inland + (mid.r - 0.5) * 4.0);
        // what the tide left: weed and broken coral in broken lines
        let line = inland + soft.r * 7.0 + (mid.b - 0.5) * 2.0;
        let left = smoothstep(0.50, 0.62, mid.g) * smoothstep(13.5, 14.5, line) * (1.0 - smoothstep(15.0, 17.0, line));
        s.colour = mix(s.colour, vec3<f32>(0.10, 0.075, 0.045), 0.65 * left * f32(coat.shore == SAND));
        s.slope *= 1.0 - 0.7 * film * f32(coat.shore == SAND);
        gloss = mix(0.12 * wet, 0.75, film);
        n = normalize(n + vec3<f32>(s.slope.x, 0.0, s.slope.y) * mix(1.0, 0.8, far));
        // what stands here keeps off the sun
        let at = (vec2<f32>(inland, w.z) - vec2<f32>(-12.0, -1200.0)) / (0.625 * vec2<f32>(768.0, 4160.0));
        if all(at > vec2<f32>(0.0)) && all(at < vec2<f32>(1.0)) {
            let here = textureSampleLevel(shade, clamped, at, 0.0).rg;
            let rim = smoothstep(0.0, 0.04, 1.0 - at.x) * smoothstep(0.0, 0.03, min(at.y, 1.0 - at.y));
            // light comes through the leaves in patches
            lit = mix(1.0, smoothstep(0.18, 0.72, here.r + (mid.r - 0.5) * 0.5 * (1.0 - abs(2.0 * here.r - 1.0))), rim);
            open *= mix(1.0, here.g, rim);
        }
    }
    s.colour = mix(s.colour, s.colour * vec3<f32>(0.48, 0.45, 0.42), wet);
    let sun = max(dot(n, sun_dir()), 0.0) * smoothstep(0.15, 0.55, in.uv.y + f32(kind > 1.5)) * lit * (0.45 + 0.55 * s.open);
    let sky = (vec3<f32>(0.27, 0.37, 0.52) * (0.6 + 0.4 * n.y) + vec3<f32>(0.10, 0.085, 0.05) * (1.0 - n.y) * 0.5) * open * s.open;
    var col = s.colour * (vec3<f32>(1.12, 1.03, 0.90) * sun + sky) * 1.55;
    if gloss > 0.01 {
        let fres = 0.03 + 0.97 * pow(1.0 - clamp(dot(n, V), 0.0, 1.0), 5.0);
        col = mix(col, mirror(reflect(-V, n)), gloss * fres);
    }
    return vec4<f32>(mix(haze() * 0.97, col, mist), 1.0);
}
