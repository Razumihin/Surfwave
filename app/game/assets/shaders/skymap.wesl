// What the graphics card works out for the sky (sky.rs): the noise in the clouds, the light inside them, the
// clear sky, and a small picture of all of it for the water to mirror. Lengths in kilometres.
import super::air::{clear_sky, GROUND};
import super::clouds::{fold, unfold};
import super::cumulus::{heaven, bulk, Weather, SIDE, TALL, FOOT, LIT, foot};

struct Job {
    sun: vec4<f32>,  // toward the sun; share of the sky the clouds close
    air: vec4<f32>,  // how hazy, strength of the sunlight, cloud time, first row
}
@group(0) @binding(0) var<uniform> job: Job;
@group(0) @binding(2) var tiled: sampler;
@group(0) @binding(3) var billows: texture_3d<f32>;
@group(0) @binding(4) var out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(5) var carved: texture_storage_3d<rgba8unorm, write>;
@group(0) @binding(6) var finer: texture_2d<f32>;
@group(0) @binding(7) var bodies: texture_3d<f32>;
@group(0) @binding(8) var inner: texture_3d<f32>;
@group(0) @binding(9) var fair: texture_2d<f32>;
@group(0) @binding(10) var streaks: texture_2d<f32>;
@group(0) @binding(11) var edge: sampler;

fn weather() -> Weather { return Weather(job.sun.xyz, job.sun.w, job.air.x, job.air.z); }
fn looking(at: vec2<u32>) -> vec3<f32> {
    let dir = fold((vec2<f32>(at) + 0.5) / vec2<f32>(textureDimensions(out)));
    return normalize(vec3<f32>(dir.x, max(dir.y, 0.0015), dir.z));
}

// ---- the clear sky

@compute @workgroup_size(8, 8, 1)
fn clear(@builtin(global_invocation_id) id: vec3<u32>) {
    textureStore(out, id.xy, vec4<f32>(clear_sky(looking(id.xy), job.sun.xyz, job.air.x), 1.0));
}

// ---- the picture for the water

@compute @workgroup_size(8, 8, 1)
fn paint(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = id.xy + vec2<u32>(0u, u32(job.air.w));
    let seen = heaven(looking(at), 2.2 / f32(textureDimensions(out).x), weather(), bodies, inner, billows, streaks, tiled, fair, edge);
    textureStore(out, at, vec4<f32>(seen.rgb * job.air.y, seen.w));
}

// ---- light inside the clouds: how much cloud lies toward the sun, and how much of the sky and the sea is seen

fn between(p: vec3<f32>, dir: vec3<f32>, first: f32, count: i32) -> f32 {
    var depth = 0.0;
    var d = first;
    var s = 0.0;
    for (var i = 0; i < count; i++) {
        let q = p + dir * (s + 0.5 * d);
        if q.y <= 0.0 || q.y >= TALL { break; }
        depth += bulk(textureSampleLevel(bodies, tiled, vec3<f32>(q.x / SIDE, clamp(q.y / TALL, 0.011, 0.989), q.z / SIDE), 0.0).r) * d;
        s += d;
        d *= 1.03;
    }
    return depth;
}
@compute @workgroup_size(4, 4, 4)
fn shine(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = (vec3<f32>(id) + 0.5) / vec3<f32>(textureDimensions(carved)) * vec3<f32>(SIDE, TALL, SIDE);
    let sun = between(p, job.sun.xyz, 0.022, 50);
    var open = exp(-0.10 * between(p, vec3<f32>(0.0, 1.0, 0.0), 0.06, 14));
    for (var i = 0; i < 6; i++) {
        let a = f32(i) * 1.0472;
        open += exp(-0.10 * between(p, vec3<f32>(cos(a) * 0.8, 0.6, sin(a) * 0.8), 0.06, 14));
    }
    let below = exp(-0.10 * between(p, vec3<f32>(0.0, -1.0, 0.0), 0.05, 14));
    textureStore(carved, id, vec4<f32>(exp(-LIT * sun), open / 7.0, below, 1.0));
}

// ---- the next smaller copy of the picture, for blurred reflections

@compute @workgroup_size(8, 8, 1)
fn shrink(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(out)) { return; }
    let last = textureDimensions(finer) - 1u;
    var sum = vec4<f32>(0.0);
    for (var i = 0u; i < 4u; i++) { sum += textureLoad(finer, min(id.xy * 2u + vec2<u32>(i & 1u, i >> 1u), last), 0); }
    textureStore(out, id.xy, sum * 0.25);
}

// ---- billows: a block of noise that repeats every way

fn hash3(p: vec3<i32>, seed: u32) -> vec3<f32> {
    var h = vec3<u32>(p) * vec3<u32>(1597334677u, 3812015801u, 2798796415u);
    var n = (h.x ^ h.y ^ h.z) + seed * 2654435769u;
    n = (n ^ (n >> 15u)) * 747796405u;
    let a = n ^ (n >> 13u);
    let b = (a ^ (a >> 16u)) * 2891336453u;
    let c = (b ^ (b >> 14u)) * 1181783497u;
    return vec3<f32>(vec3<u32>(a, b ^ (b >> 15u), c ^ (c >> 16u)) & vec3<u32>(0xFFFFFFu)) / 16777215.0;
}
fn wrap(p: vec3<i32>, n: i32) -> vec3<i32> { return ((p % n) + n) % n; }
fn swell(p: vec3<f32>, n: i32, seed: u32) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var v: array<f32, 8>;
    for (var k = 0; k < 8; k++) {
        let o = vec3<i32>(k & 1, (k >> 1u) & 1, k >> 2u);
        v[k] = dot(hash3(wrap(i + o, n), seed) * 2.0 - 1.0, f - vec3<f32>(o));
    }
    return mix(mix(mix(v[0], v[1], u.x), mix(v[2], v[3], u.x), u.y), mix(mix(v[4], v[5], u.x), mix(v[6], v[7], u.x), u.y), u.z);
}
// Domes with sharp creases between them: 1 at the heart of a cell
fn cells(p: vec3<f32>, n: i32, seed: u32) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    var d = 9.0;
    for (var k = 0; k < 27; k++) {
        let o = vec3<i32>(k % 3, (k / 3) % 3, k / 9) - 1;
        let q = vec3<f32>(o) + hash3(wrap(i + o, n), seed) - f;
        d = min(d, dot(q, q));
    }
    return 1.0 - min(d, 1.0);
}
@compute @workgroup_size(4, 4, 4)
fn carve(@builtin(global_invocation_id) id: vec3<u32>) {
    // the smaller copies are averages, so that far lumps do not flicker
    var sum = vec4<f32>(0.0);
    for (var k = 0u; k < 8u; k++) { sum += lump((vec3<f32>(id) + 0.25 + 0.5 * vec3<f32>(vec3<u32>(k & 1u, (k >> 1u) & 1u, k >> 2u))) / vec3<f32>(textureDimensions(carved))); }
    textureStore(carved, id, sum * 0.125);
}
fn lump(p: vec3<f32>) -> vec4<f32> {
    var soft = 0.0;
    for (var o = 0; o < 4; o++) { soft += swell(p * f32(4 << u32(o)), 4 << u32(o), 11u + u32(o)) * pow(0.5, f32(o)); }
    return clamp(vec4<f32>(cells(p * 4.0, 4, 21u), cells(p * 8.0, 8, 22u), cells(p * 16.0, 16, 23u), 0.5 + 0.8 * soft), vec4<f32>(0.0), vec4<f32>(1.0));
}
