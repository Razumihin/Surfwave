// Spray of the breaking wave: droplets from the splash simulation, replayed at every station
// along the reef. Each quad picks a place, a droplet track and a moment; nothing is stored.
import super::sky::haze;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;

struct Spray {
    a: vec4<f32>, // layer, scale, break time from now, along-reef slowness
    b: vec4<f32>, // speed before, solver x of the crest, row of "vertical", landing row
    p: vec4<f32>, // tunit, dt, D, strength
    q: vec4<f32>, // reef z0, reef dz, droplets, 100 * segments + rows per segment
    r: vec4<f32>, // where the lip lands (z), length of reef covered, first track row, session time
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
fn rag(z: f32) -> f32 { return 2.6 * sin(z * 1.9) + 1.6 * sin(z * 4.3 + 1.0) + 2.2 * sin(z * 0.83 + 2.0); }
fn point(seg: u32, row: u32, k: u32) -> vec3<f32> { // solver x, y, visibility
    let n = u32(s.q.z);
    let segs = u32(s.q.w) / 100u;
    let rows = u32(s.q.w) % 100u + 1u;
    let v = tracks[((u32(s.a.x) * segs + seg) * rows + row) * n + k];
    return vec3<f32>(13.0 + f32(v & 0xffffu) / 65535.0 * 22.0, f32((v >> 16u) & 0x3ffu) / 1023.0 * 2.2 - 0.5, f32(v >> 26u) / 63.0);
}

@vertex
fn vertex(@location(0) v: vec3<f32>) -> Out {
    var o: Out;
    o.corner = v.yz;
    o.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
    o.alpha = 0.0;
    if s.p.w <= 0.0 { return o; }
    let h = hash(vec3<f32>(v.x, 11.0, 5.0));
    // quads are fixed to the reef and recycled from the tail end to the front
    let lead = s.r.x + 2.0;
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
    let puff = step(0.84, g.z); // some are fine mist, the rest little bursts of drops
    let size = mix(0.07 + 0.17 * h.y * h.y, 0.30 + 0.60 * h.y, puff) * sqrt(s.a.y);
    var p = vec3<f32>((d.x - s.b.y) * scale + s.b.y * s.p.z + e, d.y * scale, z);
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
    o.alpha = smoothstep(0.01, 0.15, d.z) * (1.0 - hop * hop) * mix(0.95, 0.17, puff) * smoothstep(segs * rows, segs * rows - 40.0, t) * smoothstep(0.0, 1.5, f) * smoothstep(rows, rows - 1.5, f);
    return o;
}
fn hash2(p: vec2<f32>) -> vec3<f32> {
    var q = fract(p.xyx * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.xxy + q.yzz) * q.zyx);
}
fn soft(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), p - i);
    return mix(mix(hash2(i).x, hash2(i + vec2<f32>(1.0, 0.0)).x, f.x), mix(hash2(i + vec2<f32>(0.0, 1.0)).x, hash2(i + vec2<f32>(1.0, 1.0)).x, f.x), f.y);
}
@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let round = smoothstep(1.0, 0.3, length(in.corner));
    let at = in.corner * 2.0 + in.seed.xy; // four drops each way
    let wide = max(fwidth(in.corner.x), fwidth(in.corner.y)) * 2.0;
    var cover = 0.0;
    if in.seed.z > 0.5 {
        // mist hangs in wisps
        let q = in.corner * 1.7 + in.seed.xy;
        cover = round * smoothstep(0.25, 0.85, 0.65 * soft(q) + 0.35 * soft(q * 2.7));
    } else {
        // a drop in every cell, of all sizes, most of them small
        let cell = floor(at);
        let r = hash2(cell);
        let big = 0.07 + 0.15 * r.z * r.z * r.z;
        let d = length(at - cell - 0.5 - (r.xy - 0.5) * (1.0 - 2.0 * big));
        let drop = 1.0 - smoothstep(big - 0.5 * wide, big + 0.5 * wide + 0.03, d);
        // from far off the drops run together
        cover = round * mix(drop, 0.26, smoothstep(0.35, 0.9, wide));
    }
    let lit = 0.94 + 0.10 * in.corner.y;
    return vec4<f32>(mix(vec3<f32>(0.96, 0.98, 1.0) * lit, haze(), 0.08), in.alpha * cover);
}
