// Spray of the breaking wave: droplets from the splash simulation, replayed at every station
// along the reef. Each quad picks a place, a droplet track and a moment; nothing is stored.
import super::sky::{haze, overcast};
import super::mist::{burst, wisp};
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;

struct Spray {
    a: vec4<f32>, // layer, scale, break time from now, along-reef slowness
    b: vec4<f32>, // speed before, solver x of the crest, row of "vertical", landing row
    p: vec4<f32>, // tunit, dt, D, where it breaks in metres from the edge (0 = no spray)
    q: vec4<f32>, // reef z0, reef dz, droplets, 100 * segments + rows per segment
    r: vec4<f32>, // where the lip lands (z), length of reef covered (negative on a left, which runs toward -z), first track row, session time
    c: vec4<f32>, // z of the first place in `crest`, how far they lie apart, wind out to sea, quads for the spindrift
    crest: array<vec4<f32>, 48>, // the top of the wave along the reef: x, y, how hard the wind tears at it; how many times larger it is than fits the reef
}
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> s: Spray;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> tracks: array<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<storage, read> reef: array<f32>;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) @interpolate(flat) seed: vec3<f32>, // two random numbers, 1 for mist
}
// PCG on integers: float hashes run out of digits with this many droplets
fn hash(p: vec3<f32>) -> vec3<f32> {
    var v = vec3<u32>(vec3<i32>(p)) * 1664525u + 1013904223u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    return vec3<f32>(v >> vec3<u32>(8u)) / 16777216.0;
}
fn edge(z: f32) -> f32 {
    let f = clamp((z - s.q.x) / s.q.y, 0.0, f32(arrayLength(&reef) / 2u) - 1.001);
    let i = u32(f);
    return mix(reef[i], reef[i + 1u], f - f32(i));
}
fn rag(z_in: f32) -> f32 { let z = z_in / s.crest[0].w; return 2.6 * sin(z * 1.9) + 1.6 * sin(z * 4.3 + 1.0) + 2.2 * sin(z * 0.83 + 2.0); }
fn point(seg: u32, row: u32, k: u32) -> vec3<f32> { // solver x, y, visibility
    let n = u32(s.q.z);
    let segs = u32(s.q.w) / 100u;
    let rows = u32(s.q.w) % 100u + 1u;
    let v = tracks[((u32(s.a.x) * segs + seg) * rows + row) * n + k];
    return vec3<f32>(13.0 + f32(v & 0xffffu) / 65535.0 * 22.0, f32((v >> 16u) & 0x3ffu) / 1023.0 * 2.2 - 0.5, f32(v >> 26u) / 63.0);
}

// The wind off the land meets the wave as it stands up, tears water off its top and carries it back out to sea: a
// veil over the whole length that is about to break or has just broken.
fn spindrift(v: vec3<f32>) -> Out {
    var o: Out;
    o.corner = v.yz;
    o.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
    o.alpha = 0.0;
    let h = hash(vec3<f32>(v.x, 3.0, 17.0));
    let life = 1.1 + 1.5 * h.y;
    let turn = s.r.w / life + h.z * 13.0;
    let age = fract(turn) * life;
    let g = hash(vec3<f32>(v.x, floor(turn) % 991.0, 23.0));
    // a different place each time round, wherever the wave is by now
    let at = g.x * 46.99;
    let i = u32(at);
    let c = mix(s.crest[i], s.crest[i + 1u], fract(at));
    let z = s.c.x + at * s.c.y;
    // it comes in gusts
    let gust = smoothstep(0.15, 0.85, 0.5 + 0.30 * sin(z * 0.31 + s.r.w * 0.9) + 0.25 * sin(z * 0.83 - s.r.w * 1.7 + 2.0) + 0.5 * (g.y - 0.5));
    let force = c.z * gust;
    if force < 0.01 { return o; }
    let fine = step(0.30, g.z); // mist, or drops heavy enough to fall back
    // thrown forward with the crest, then stopped by the wind and carried off with it
    let slowed = age - (1.0 - exp(-2.6 * age)) / 2.6;
    let gone = (s.b.x + s.c.z * (0.6 + 0.6 * h.x)) * slowed;
    let r = hash(vec3<f32>(v.x, floor(turn) % 991.0, 41.0)) - 0.5;
    let size = mix(0.10 + 0.10 * age, 0.22 + (0.42 + 0.3 * h.x) * age, fine) * sqrt(s.a.y);
    let rise = (0.5 + 1.3 * g.y) * (1.0 - exp(-1.8 * age)) * mix(0.8, 1.0, fine) - mix(1.6, 0.12, fine) * age * age;
    let p = vec3<f32>(c.x - gone + r.x * 0.5, c.y + 0.02 + rise * s.a.y + r.y * 0.12, z + r.z * 1.2 + (r.x + 0.2) * age);
    let eye = normalize(view.world_position.xyz - p);
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), eye));
    o.seed = vec3<f32>(g.xy * 97.0, fine);
    o.clip = position_world_to_clip(p + right * v.y * size * (1.0 + 0.8 * fine) + cross(eye, right) * v.z * size);
    o.alpha = force * smoothstep(0.0, 0.12, age) * pow(1.0 - age / life, 1.3) * mix(0.75, 0.10, fine);
    return o;
}

@vertex
fn vertex(@location(0) v: vec3<f32>) -> Out {
    var o: Out;
    o.corner = v.yz;
    o.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
    o.alpha = 0.0;
    if s.p.w <= 0.0 { return o; }
    if v.x < s.c.w { return spindrift(v); }
    let h = hash(vec3<f32>(v.x, 11.0, 5.0));
    // quads are fixed to the reef and recycled from the tail end to the front
    let lead = s.r.x + 2.0 * sign(s.r.y);
    let reach = s.r.y * select(1.0, 0.28, h.z < 0.65); // most of them near the impact
    let turn = (lead - h.x * reach) / reach;
    let z = lead - fract(turn) * reach;
    let g = hash(vec3<f32>(v.x, floor(turn) % 997.0, 9.0));
    let beat = s.p.x * sqrt(s.a.y) * s.p.y;
    let e = edge(z);
    var row = s.b.z + (-s.a.z - e / s.b.x - s.a.w * z) / beat;
    row += rag(z) * smoothstep(s.b.w, s.b.w + 24.0, row) + (g.y - 0.5) * 7.0;
    let t = row - s.r.z;
    let segs = f32(u32(s.q.w) / 100u);
    let rows = f32(u32(s.q.w) % 100u);
    if t < 0.0 || t >= segs * rows - 0.001 { return o; }
    let seg = floor(t / rows);
    let f = t - seg * rows;
    // The tracks are the particles most in the air, but mostly there are too few to fill them, and
    // the rest are not seen. Look for one that flies at some time in this stretch, so that it is the
    // same droplet all the way.
    var k = 0u;
    for (var n = 0.0; n < 6.0; n += 1.0) {
        k = u32(fract(g.x * 61.7 + h.y + n * 0.381966) * (s.q.z - 1.0));
        let third = u32(rows) / 3u;
        if max(max(point(u32(seg), 1u, k).z, point(u32(seg), third + 1u, k).z), max(point(u32(seg), 2u * third + 1u, k).z, point(u32(seg), u32(rows) - 1u, k).z)) >= 0.15 { break; }
    }
    let a = point(u32(seg), u32(f), k);
    let b = point(u32(seg), u32(f) + 1u, k);
    let d = mix(a, b, fract(f));
    let scale = s.p.z * s.a.y;
    let puff = step(0.78, g.z); // some are fine mist, the rest little bursts of drops
    // drops are drops however high the wave, but its clouds of mist are larger
    let size = mix(0.08 + 0.20 * h.y * h.y, (0.45 + 0.85 * h.y) * sqrt(s.crest[0].w), puff) * sqrt(s.a.y);
    var p = vec3<f32>((d.x - s.b.y) * scale + s.p.w + e, d.y * scale, z);
    p += (hash(vec3<f32>(v.x, floor(turn) % 997.0, 2.0)) - 0.5) * vec3<f32>(0.45, 0.30, 0.0);
    // Drops too fine for the simulation are thrown off its splashes: each hops up and over from
    // its source, higher where the water is moving fast and soon after the impact.
    let hop = fract(row / 9.0 + g.z * 7.0);
    let force = min(length(vec2<f32>(b.x - a.x, b.y - a.y)) * scale / beat, 14.0) / 9.0 * (0.35 + exp(-t / 28.0));
    // one in three goes up with a jet: the surface shows only the foot of those (corner in water.wesl)
    let jet = 1.0 + 0.7 * step(0.67, h.x * 7.0 - floor(h.x * 7.0)) * exp(-t / 40.0);
    let loft = force * (0.25 + 1.7 * g.x * g.x) * jet * s.a.y;
    p += vec3<f32>(hop * loft * 0.8, 4.0 * hop * (1.0 - hop) * loft, (g.y - 0.5) * hop * loft);
    let vel = vec3<f32>(b.x - a.x, b.y - a.y, 0.0) * scale / beat;
    let eye = normalize(view.world_position.xyz - p);
    let across = vel - eye * dot(vel, eye);
    let speed = length(across);
    let up = select(vec3<f32>(0.0, 1.0, 0.0), across / max(speed, 0.001), speed > 0.3);
    let right = normalize(cross(up, eye));
    p += right * v.y * size + up * v.z * (size + speed * 0.010 * (1.0 - puff));
    o.seed = vec3<f32>(g.xy * 97.0, puff);
    o.clip = position_world_to_clip(p);
    o.alpha = smoothstep(0.01, 0.15, d.z) * (1.0 - hop * hop) * mix(0.95, 0.085 + 0.03 * (s.crest[0].w - 1.0), puff) * smoothstep(segs * rows, segs * rows - 40.0, t) * smoothstep(0.0, 1.5, f) * smoothstep(rows, rows - 1.5, f);
    return o;
}
@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let wide = max(fwidth(in.corner.x), fwidth(in.corner.y));
    var cover = 0.0;
    if in.seed.z > 0.5 {
        cover = wisp(in.corner, in.seed.xy);
    } else {
        cover = smoothstep(1.0, 0.4, length(in.corner)) * burst(in.corner, in.seed.xy, 6.0, wide) + 0.10 * wisp(in.corner, in.seed.xy);
    }
    let lit = (mix(0.96, 0.90, in.seed.z) + mix(0.08, 0.14, in.seed.z) * in.corner.y) * (1.0 - 0.12 * overcast());
    return vec4<f32>(mix(vec3<f32>(0.95, 0.98, 1.0) * lit, haze(), 0.10), clamp(in.alpha * cover, 0.0, 1.0));
}
