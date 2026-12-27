// The sea. One mesh per wave; neighbouring waves share a seam halfway between their crests.
// surf() mirrors Reef::profile in the sim crate, but for raggedness finer than the mesh.
import super::sky::{sky, sun_dir, SUN_COLOR, haze};
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;

struct WaveInfo {
    a: vec4<f32>, // library layer (-1 = none), scale, break time from now, along-reef slowness
    b: vec4<f32>, // speed before, speed after, height factor, last row
    x: vec4<f32>, // solver x of the breaking crest, row where the lip lands
}
struct Water {
    waves: array<WaveInfo, 3>,   // this wave, the one ahead (shoreward), the one behind
    chop: array<vec4<f32>, 16>,  // wind sea: kx, kz, amplitude, omega
    p: vec4<f32>,                // surfer x, z shift, tunit, dt
    q: vec4<f32>,                // row of "vertical", points per row, rows, D
    r: vec4<f32>,                // reef z0, reef dz, surfer z, session time
    live: vec4<f32>,             // live water: z of row 0, cell size, cells per side (0 = off), arc stride
    sea: vec4<f32>,              // share of coral on the lagoon floor, reach of the sea shoreward, 1 for cold green water over dark rock, 1 when the live water has a mesh of its own
    bed: vec4<f32>,              // where the reef's slope starts and how long it is, in depths; slope further out
}
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> w: Water;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> points: array<vec4<f32>>; // x, y, u, v
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<storage, read> extra: array<vec2<f32>>;  // label, foam
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<storage, read> crest: array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<storage, read> reef: array<f32>; // x of the edge, then of the waterline
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var noise: texture_2d<f32>; // soft, cellular, slope x, slope z
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var<storage, read> layer: array<vec2<f32>>; // height, foam
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var<storage, read> arc: array<f32>;         // per row: first index, then columns

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,        // metres: where this water came from
    @location(6) drift: vec4<f32>,     // water velocity across the wave and up, trust in uv, 1 where the surface rises shoreward
    @location(4) foam_thin: vec2<f32>,
    @location(7) @interpolate(flat) own: u32, // 1 on the live water's own mesh
    @location(5) live: vec3<f32>,      // column, row on the live grid, also outside it; 1 where it applies
}

// Column of profile point i on live row r; far below 0 or far above the last where it has none.
fn arc_at(r: i32, i: i32) -> f32 {
    let stride = i32(w.live.w);
    let k = i - i32(arc[r * stride]);
    if k < 0 { return -1000.0; }
    if k >= stride - 1 { return 1000.0; }
    return arc[r * stride + 1 + k];
}
// Share of the live water at (column, row): all of it but near the border, none outside.
fn live_share(c: vec2<f32>) -> f32 {
    return smoothstep(0.0, 8.0, min(min(c.x, c.y), w.live.z - 1.0 - max(c.x, c.y)));
}
// Height and foam of the live water, smoothly interpolated.
fn live_at(c: vec2<f32>) -> vec2<f32> {
    let n = i32(w.live.z);
    let q = clamp(c, vec2<f32>(0.0), vec2<f32>(f32(n) - 1.001));
    let i = vec2<i32>(q);
    let f = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), fract(q));
    let k = i.y * n + i.x;
    return mix(mix(layer[k], layer[k + 1], f.x), mix(layer[k + n], layer[k + n + 1], f.x), f.y);
}

// How far the sea reaches, m, and how far along the reef its waves keep bending: beyond, they run straight.
const FAR: f32 = 25000.0;
const BEND: f32 = 2600.0;

fn edge(z: f32) -> f32 {
    let n = arrayLength(&reef) / 2u;
    let f = clamp((z - w.r.x) / w.r.y, 0.0, f32(n) - 1.001);
    let i = u32(f);
    return mix(reef[i], reef[i + 1u], f - f32(i));
}
fn to_x(k: u32, x: f32, row: f32, r: f32) -> f32 {
    let v = w.waves[k];
    let speed = select(v.b.y, v.b.x, row < r);
    return (x - v.x.x) * w.q.w * v.a.y + v.x.x * w.q.w + (row - r) * w.p.w * w.p.z * sqrt(v.a.y) * speed;
}
fn even_row(k: u32, z: f32, e: f32) -> f32 {
    let v = w.waves[k];
    return w.q.x + (-v.a.z - e / v.b.x - v.a.w * clamp(z, -BEND, BEND)) / (w.p.z * sqrt(v.a.y) * w.p.w);
}
// 1 where a mesh with this spacing along the reef can carry a wave of wavenumber k, 0 where it would
// only catch it here and there: as a false, longer zigzag, which crawls when the mesh moves.
fn carried(k: f32, spacing: f32) -> f32 {
    return 1.0 - smoothstep(1.2, 2.5, k * spacing);
}
fn row_of(k: u32, z_in: f32, e: f32, spacing: f32) -> f32 {
    let z = clamp(z_in, -BEND, BEND);
    let v = w.waves[k];
    let row = even_row(k, z, e);
    // broken water is ragged along the crest (as Reef::row_at), as finely as the mesh allows
    let rag = 2.6 * sin(z * 1.9) * carried(1.9, spacing) + 1.6 * sin(z * 4.3 + 1.0) * carried(4.3, spacing)
            + 2.2 * sin(z * 0.83 + 2.0) * carried(0.83, spacing);
    return row + rag * smoothstep(v.x.y, v.x.y + 24.0, row);
}
// Steady (Reef::steady) and not ragged: any jerk here shakes the seam between two waves,
// and shows as ripples racing along the reef.
fn crest_x(k: u32, z: f32, e: f32) -> f32 {
    let row = even_row(k, z, e);
    let r = clamp(row, 0.0, w.waves[k].b.w);
    let i = u32(w.waves[k].a.x) * u32(w.q.z) + u32(r);
    return to_x(k, mix(crest[i], crest[i + 1u], fract(r)), row, r) + e;
}

struct Surf { p: vec3<f32>, label: f32, foam: f32, vel: vec2<f32>, solved: f32, landed: f32, white: f32 /* foam as in the library */ }
// Only water under foam is ragged (Reef::torn); clean water is drawn from the even row.
fn surf(i: i32, z: f32, spacing: f32) -> Surf {
    let e = edge(z);
    let even = even_row(0u, z, e);
    let row = row_of(0u, z, e, spacing);
    var a = surf_at(i, z, e, even);
    if row == even { return a; }
    let b = surf_at(i, z, e, row);
    let k = smoothstep(0.3, 0.65, max(a.white, b.white));
    if k == 0.0 { return a; }
    a.p = mix(a.p, b.p, k);
    a.label = mix(a.label, b.label, k);
    a.foam = mix(a.foam, b.foam, k);
    a.vel = mix(a.vel, b.vel, k);
    a.solved = mix(a.solved, b.solved, k);
    a.landed = mix(a.landed, b.landed, k);
    return a;
}
fn surf_at(i_in: i32, z: f32, e: f32, row: f32) -> Surf {
    let n = i32(w.q.y);
    let i = clamp(i_in, 0, n - 1);
    let r = clamp(row, 0.0, w.waves[0].b.w);
    let k = (u32(w.waves[0].a.x) * u32(w.q.z) + u32(r)) * u32(n) + u32(i);
    let q = mix(points[k], points[k + u32(n)], fract(r));
    let p = q.xy;
    let x = mix(extra[k], extra[k + u32(n)], fract(r));
    let secs = max(row - r, 0.0) * w.p.w * w.p.z;
    let die = exp(-secs / 9.0); // bores and small swells fade across reef flat and lagoon
    var far = 0.0;              // stretch the ends out to the horizon
    if i == 0 { far = -FAR; }
    if i == n - 1 { far = w.sea.y; }
    var o: Surf;
    o.white = x.y;
    o.p = vec3<f32>(to_x(0u, p.x, row, r) + e + far, p.y * w.q.w * w.waves[0].a.y * w.waves[0].b.z * die, z);
    o.label = to_x(0u, x.x, row, r) + e + far;
    o.foam = x.y * die * step(w.q.x, w.waves[0].b.w);
    o.vel = q.zw * w.q.w / w.p.z * sqrt(w.waves[0].a.y) * w.waves[0].b.z * die;
    let land = w.waves[0].x.y;
    o.landed = smoothstep(land + 5.0, land + 25.0, row);
    // outside the solved rows the labels just slide along with the wave
    o.solved = smoothstep(0.0, 25.0, row) * (1.0 - smoothstep(w.waves[0].b.w - 25.0, w.waves[0].b.w, row));
    return o;
}

// Texture for moving water. Labels say where the water came from, which is exact until the wave
// breaks and tears them apart: then a texture pinned to them smears into streaks. There the
// pattern is laid on the surface as it is now and drifts with the water for a moment at a time,
// two copies taking turns so that neither is seen to jump back.
const TURN: f32 = 0.8; // s
struct Drift { near: f32, far: f32, mix: f32 }
// `lean` lets height count as distance too, or steep water would be stretched: -0.8 suits
// surface that falls toward the shore, 0.8 surface that rises.
fn drifting(p: vec2<f32>, vel: vec2<f32>, lean: f32) -> Drift {
    let a = fract(w.r.w / TURN);
    let b = fract(a + 0.5);
    let x = p.x + lean * p.y;
    let u = (vel.x + lean * vel.y) * TURN;
    if abs(u) < 0.03 { return Drift(x, x, 0.0); } // still water needs only one copy
    return Drift(x - u * (a - 0.5), x - u * (b - 0.5), abs(2.0 * a - 1.0));
}
fn lumps(q: vec2<f32>) -> f32 {
    let t = w.r.w;
    return textureSampleLevel(noise, samp, q * 0.09 + t * 0.05, 1.0).r * 0.9
         + textureSampleLevel(noise, samp, q * 0.31 - t * vec2<f32>(0.11, 0.07), 1.0).r * 0.6 - 0.72;
}
// 1 where labels map onto the surface nearly true to scale, 0 where they are stretched or sheared.
fn label_trust(a: Surf, b: Surf, c: Surf, d: Surf) -> f32 {
    let along = b.p - a.p;
    let across = d.p - c.p;
    let len = max(length(along), 1e-4);
    let t = along / len;
    let scale = (b.label - a.label) / len;
    let slant = dot(across, t);
    let shear = abs(d.label - c.label - scale * slant) / max(length(across - t * slant), 1e-4);
    return smoothstep(0.35, 0.65, scale) * (1.0 - smoothstep(1.7, 2.6, scale)) * (1.0 - smoothstep(0.7, 1.4, shear));
}

@vertex
fn vertex(@location(0) v: vec3<f32>) -> Out {
    var o: Out;
    var wide = 0.0; // columns of the live grid to the next corner
    if v.y > 0.0 {
        let i = i32(v.x + 0.5);
        let z = v.z + w.p.y;
        o = corner(i, z, v.y); // y: along-crest mesh spacing here
        if w.live.z > 0.0 {
            // corners outside the grid get true coordinates too: triangles reach across its border
            let row = (z - w.live.x) / w.live.y;
            let f = clamp(row, 0.0, w.live.z - 1.001);
            let r = i32(f);
            let a = arc_at(r, i);
            let b = arc_at(r + 1, i);
            let none = max(abs(a), abs(b));
            o.live = vec3<f32>(select(mix(a, b, fract(f)), none * sign(a + b), none > 900.0), row, o.live.z);
            wide = max(abs(arc_at(r, i + 1) - a), abs(a - arc_at(r, i - 1)));
        }
    } else {
        // the live water's own mesh, column and row: laid on the straight edges of the wide one
        let r = i32(v.z + 0.5);
        let base = r * i32(w.live.w);
        var lo = 0;
        var hi = i32(w.live.w) - 2;
        while hi - lo > 1 {
            let m = (lo + hi) / 2;
            if arc[base + 1 + m] <= v.x { lo = m; } else { hi = m; }
        }
        let a = arc[base + 1 + lo];
        let b = arc[base + 1 + hi];
        let z = w.live.x + v.z * w.live.y;
        let i = i32(arc[base]) + lo;
        o = between(corner(i, z, 0.14), corner(i + 1, z, 0.14), clamp((v.x - a) / max(b - a, 1e-4), 0.0, 1.0));
        o.live = vec3<f32>(v.x, v.z, o.live.z);
        o.own = 1u;
    }
    if w.live.z > 0.0 {
        // a wide mesh would catch only a bit of the board's dent here and there, as spikes
        o.world += o.normal * live_at(o.live.xy).x * live_share(o.live.xy) * o.live.z * (1.0 - smoothstep(3.0, 7.0, wide));
    }
    o.clip = position_world_to_clip(o.world);
    return o;
}
fn between(a: Out, b: Out, f: f32) -> Out {
    var o = a;
    o.world = mix(a.world, b.world, f);
    o.normal = normalize(mix(a.normal, b.normal, f));
    o.tangent = normalize(mix(a.tangent, b.tangent, f));
    o.uv = mix(a.uv, b.uv, f);
    o.drift = mix(a.drift, b.drift, f);
    o.foam_thin = mix(a.foam_thin, b.foam_thin, f);
    o.live = mix(a.live, b.live, f);
    return o;
}
// The sea without the live water: profile point i at z.
fn corner(i: i32, z: f32, spacing: f32) -> Out {
    let s = surf(i, z, spacing);
    var p = s.p;
    let s0 = surf(i - 1, z, spacing);
    let s1 = surf(i + 1, z, spacing);
    let along = s1.p - s0.p;
    let dz = max(0.12, spacing * 0.5);
    let z0 = surf(i, z - dz, spacing);
    let z1 = surf(i, z + dz, spacing);
    let across = z1.p - z0.p;
    var n = normalize(cross(across, along));

    // share the sea with the neighbouring waves, overlapping so that no gap opens between the meshes
    let e = edge(z);
    let me = crest_x(0u, z, e);
    var hi = 1e6;
    var lo = -1e6;
    if w.waves[1].a.x >= 0.0 { hi = 0.5 * (me + crest_x(1u, z, e)) + 2.0; }
    if w.waves[2].a.x >= 0.0 { lo = 0.5 * (me + crest_x(2u, z, e)) - 2.0; }
    let inside = min(p.x - lo, hi - p.x);
    p.x = clamp(p.x, lo, max(lo, hi));
    let seam = smoothstep(0.0, 12.0, inside);
    p.y *= seam;
    n = normalize(mix(vec3<f32>(0.0, 1.0, 0.0), n, seam));

    // wind chop, calmed where the face goes steep and on the stretched ends
    var calm = smoothstep(0.55, 0.95, n.y) * smoothstep(0.0, 4.0, inside) / (1.0 + max(spacing - 0.6, 0.0) * 0.8);
    calm *= smoothstep(4.0, 16.0, f32(min(i, i32(w.q.y) - 1 - i)));
    // the board does not feel the chop, so keep it low around the surfer
    let near = p.xz - vec2<f32>(w.p.x, w.r.z);
    calm *= 1.0 - 0.75 * exp(-dot(near, near) / 40.0);
    var h = 0.0;
    var g = vec2<f32>(0.0);
    for (var k = 0u; k < 16u; k++) {
        let c = w.chop[k];
        let ph = dot(c.xy, p.xz) - c.w * w.r.w + f32(k) * 2.4;
        h += c.z * sin(ph);
        g += c.z * c.xy * cos(ph);
    }
    p.y += h * calm;
    n = normalize(n - vec3<f32>(g.x, 0.0, g.y) * calm);

    var o: Out;
    o.own = 0u;
    o.live = vec3<f32>(-1000.0, -1000.0, smoothstep(0.0, 4.0, inside));
    let dir = along / max(length(along), 1e-4);
    // under an overhang the profile runs backwards, which swaps rising and falling
    let rise = dir.y * clamp(dir.x * 8.0, -1.0, 1.0);
    // inside the tube only labels follow the curl, and they hold until the lip lands
    let hollow = (1.0 - s.landed) * (1.0 - smoothstep(0.3, 0.7, dir.x));
    let drift = vec4<f32>(s.vel * seam,
                          max(label_trust(s0, s1, z0, z1), hollow) * s.solved * smoothstep(0.0, 12.0, inside),
                          smoothstep(0.12, 0.3, rise * seam));
    // broken water is lumpy at every scale: roughen it, moving with the foam
    let white = smoothstep(0.35, 0.9, s.foam) * seam;
    if white > 0.0 && spacing < 2.5 {
        let f = drifting(p.xy, drift.xy, -0.8);
        let lump = mix(mix(lumps(vec2<f32>(f.near, z)), lumps(vec2<f32>(f.far, z)), f.mix), lumps(vec2<f32>(s.label, z)), drift.z);
        p += (n * 0.75 + vec3<f32>(0.15, 0.5, 0.0)) * lump * white * 0.75;
    }
    o.world = p;
    o.normal = n;
    let t = along + vec3<f32>(1e-4, 0.0, 0.0);
    o.tangent = normalize(t - n * dot(t, n));
    o.uv = vec2<f32>(s.label, z);
    o.drift = drift;
    o.foam_thin = vec2<f32>(s.foam, smoothstep(0.18, 0.62, p.y / w.q.w));
    return o;
}

// x of the waterline; past the end of the table it runs straight on.
fn shore(z: f32) -> f32 {
    let n = arrayLength(&reef) / 2u;
    let at = (z - w.r.x) / w.r.y;
    let f = clamp(at, 0.0, f32(n) - 1.001);
    let i = n + u32(f);
    let far = at - f;
    let k = select(i, i - 200u, i > n + 300u);
    return mix(reef[i], reef[i + 1u], fract(f)) + select(0.0, far * (reef[k + 200u] - reef[k]) / 200.0, abs(far) > 0.01);
}
fn water_depth(p: vec2<f32>) -> f32 {
    let u = (p.x - edge(p.y)) / w.q.w;
    var d = w.q.w * mix(1.0, 0.35, smoothstep(w.bed.x, w.bed.x + w.bed.y, u)) + max(w.bed.x - u, 0.0) * w.q.w * w.bed.z;
    d = mix(d, 4.5, smoothstep(34.0, 42.0, u)); // lagoon behind the reef flat
    return clamp(min(d, (shore(p.y) - p.x) * 0.05), 0.0, 60.0);
}
fn tex(uv: vec2<f32>) -> vec4<f32> { return textureSample(noise, samp, uv); }

// Everything the water's own texture gives: ripple slopes and foam cells, coarse and fine.
struct Pattern { r1: vec2<f32>, r2: vec2<f32>, cells: f32, fine: f32 }
fn pattern(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, weight: f32, foamy: bool, close: bool) -> Pattern {
    var o = Pattern(vec2<f32>(0.0), vec2<f32>(0.0), 0.0, 0.0);
    if weight < 0.004 { return o; }
    let t = w.r.w;
    let k = vec2<f32>(0.37, 0.29);
    o.r1 = weight * (textureSampleGrad(noise, samp, uv * 0.11 + t * vec2<f32>(0.021, 0.013), dx * 0.11, dy * 0.11).ba * 2.0 - 1.0);
    o.r2 = weight * (textureSampleGrad(noise, samp, uv.yx * k - t * vec2<f32>(0.03, -0.022), dx.yx * k, dy.yx * k).ba * 2.0 - 1.0);
    if foamy { o.cells = weight * (textureSampleGrad(noise, samp, uv * 0.16, dx * 0.16, dy * 0.16).g * 0.6 + textureSampleGrad(noise, samp, uv * 0.7, dx * 0.7, dy * 0.7).g * 0.4); }
    if close { o.fine = weight * (textureSampleGrad(noise, samp, uv * 0.9, dx * 0.9, dy * 0.9).g * 0.5 + textureSampleGrad(noise, samp, uv * 2.3, dx * 2.3, dy * 2.3).g * 0.5); }
    return o;
}
fn drift_pattern(f: Drift, z: f32, weight: f32, foamy: bool, close: bool) -> Pattern {
    let near = vec2<f32>(f.near, z);
    let far = vec2<f32>(f.far, z);
    let a = pattern(near, dpdx(near), dpdy(near), weight * (1.0 - f.mix), foamy, close);
    let b = pattern(far, dpdx(far), dpdy(far), weight * f.mix, foamy, close);
    return Pattern(a.r1 + b.r1, a.r2 + b.r2, a.cells + b.cells, a.fine + b.fine);
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let time = w.r.w;
    let to_eye = view.world_position.xyz - in.world;
    let dist = length(to_eye);
    let V = to_eye / dist;
    var n = normalize(in.normal);
    let T = normalize(in.tangent - n * dot(in.tangent, n));
    let B = cross(T, n);

    let h = water_depth(in.world.xz);
    let trust = in.drift.z;
    let live = live_share(in.live.xy) * in.live.z;
    if w.sea.w > 0.0 && in.own == 0u && min(min(in.live.x, in.live.y), w.live.z - 1.0 - max(in.live.x, in.live.y)) > 1.0 { discard; }
    let close = live > 0.0; // the finest foam is only drawn on the live water
    let foamy = close || in.foam_thin.x > 0.01 || h < 3.0; // or by the shore
    let falls = (1.0 - trust) * (1.0 - in.drift.w);
    let rises = (1.0 - trust) * in.drift.w;
    let vel = in.drift.xy * (1.0 - smoothstep(35.0, 80.0, dist)); // too small to follow far away
    let f = drifting(in.world.xy, vel, -0.8);
    let g = drifting(in.world.xy, vel, 0.8);
    let pa = pattern(in.uv, dpdx(in.uv), dpdy(in.uv), trust, foamy, close);
    let pb = drift_pattern(f, in.uv.y, falls, foamy, close);
    let pc = drift_pattern(g, in.uv.y, rises, foamy, close);
    let r1 = pa.r1 + pb.r1 + pc.r1;
    let r2 = pa.r2 + pb.r2 + pc.r2;
    let d = (r1 * 0.22 + r2 * 0.14) / (1.0 + dist * 0.012);
    n = normalize(n - T * d.x - B * d.y);
    var live_foam = 0.0;
    if live > 0.0 {
        let c = in.live.xy;
        let e = 0.6;
        let slope = vec2<f32>(live_at(c + vec2<f32>(e, 0.0)).x - live_at(c - vec2<f32>(e, 0.0)).x,
                              live_at(c + vec2<f32>(0.0, e)).x - live_at(c - vec2<f32>(0.0, e)).x) / (2.0 * e * w.live.y);
        let along = vec3<f32>(0.0, 0.0, 1.0) - n * n.z;
        n = normalize(n - (T * slope.x + normalize(along) * slope.y) * live);
        live_foam = live_at(c).y * live;
    }

    let ns = pa.cells + pb.cells + pc.cells;
    var foam = smoothstep(0.75 - in.foam_thin.x, 1.05 - in.foam_thin.x * 0.9, ns + 0.05) * step(0.01, in.foam_thin.x);
    if live_foam > 0.01 {
        // broken into bubbles at the water's own scale
        let fine = pa.fine + pb.fine + pc.fine;
        foam = max(foam, 0.92 * smoothstep(1.0 - live_foam * 0.75, 1.28 - live_foam * 0.62, fine + 0.22));
    }
    // little waves run up the sand one after another and leave lace behind them
    let off = shore(in.world.z) - in.world.x;
    if off < 60.0 {
        let ragged = 5.0 * tex(vec2<f32>(in.world.z * 0.013, time * 0.011)).r + 1.5 * tex(vec2<f32>(in.world.z * 0.07, 0.3)).r;
        let run = fract((off + ragged) / 17.0 + time * 0.085);
        let crest = smoothstep(0.80, 0.985, run) * (1.0 - smoothstep(0.985, 1.0, run));
        let lace = (1.0 - smoothstep(0.0, 0.75, run)) * 0.42;
        let close_in = 1.0 - smoothstep(18.0, 44.0, off);
        let wash = max(crest * 1.15, lace) * close_in + 0.55 * (1.0 - smoothstep(-2.0, 5.0, off + ragged - 4.0));
        foam = max(foam, 0.95 * smoothstep(1.0 - wash, 1.25 - wash * 0.7, ns + 0.28));
    }

    // coral seen through clear Pacific water
    let bp = in.world.xz + d * h * 1.2 - V.xz / max(V.y, 0.35) * h * 0.4;
    let spur = tex(vec2<f32>(bp.x * 0.006, bp.y * 0.045)).r;
    let clump = tex(bp * 0.021).r * 0.6 + tex(bp * 0.11).r * 0.4;
    var bottom = mix(vec3<f32>(0.10, 0.075, 0.035), vec3<f32>(0.34, 0.27, 0.15), smoothstep(0.38, 0.66, clump * 0.65 + spur * 0.35));
    let lagoon = smoothstep(30.0, 42.0, (in.world.x - edge(in.world.z)) / w.q.w);
    bottom = mix(bottom, vec3<f32>(0.62, 0.56, 0.42), lagoon * smoothstep(0.35, 0.5, clump - 0.28 * w.sea.x * (0.6 + 0.8 * spur)));
    let cold = w.sea.z;
    bottom = mix(bottom, mix(vec3<f32>(0.020, 0.022, 0.018), vec3<f32>(0.075, 0.070, 0.050), smoothstep(0.35, 0.7, clump)), cold);
    let path = (h + max(in.world.y, 0.0)) * 1.9;
    let trans = exp(-mix(vec3<f32>(0.42, 0.075, 0.05), vec3<f32>(0.50, 0.16, 0.19), cold) * path);
    let deep = mix(vec3<f32>(0.002, 0.050, 0.115), vec3<f32>(0.006, 0.038, 0.050), cold);
    var body = bottom * trans * 1.1 + deep * (1.0 - trans.g * trans.b);
    // light coming through the thin upper wave
    let thin = in.foam_thin.y;
    let through = 0.55 + 0.45 * max(dot(-V, sun_dir()), 0.0);
    body = mix(body, mix(vec3<f32>(0.015, 0.36, 0.37), vec3<f32>(0.035, 0.235, 0.205), cold) * through, thin * 0.65);

    // mirror of the sky; reflections that point down see water instead
    let R = reflect(-V, n);
    let up = smoothstep(-0.25, 0.08, R.y);
    let mirror = mix(body * 0.9, sky(normalize(vec3<f32>(R.x, max(R.y, 0.015), R.z)), time, 1.5, noise, samp), up);
    let fres = 0.02 + 0.98 * pow(1.0 - clamp(dot(n, V), 0.0, 1.0), 5.0);
    var col = mix(body, min(mirror, vec3<f32>(6.0)), fres);
    let H = normalize(V + sun_dir());
    col += SUN_COLOR * pow(max(dot(n, H), 0.0), 700.0) * 5.0 * step(0.0, dot(n, sun_dir())) * (1.0 - thin);

    // foam is lit by its real lumps, taken from the geometry on screen
    let facet = normalize(cross(dpdy(in.world), dpdx(in.world)));
    let lumpy = normalize(mix(n, facet * sign(dot(facet, n)), 0.7));
    let fn_ = normalize(lumpy - (T * (r1.x + r2.x) + B * (r1.y + r2.y)) * 0.6);
    let white = vec3<f32>(0.86, 0.91, 0.94) * (0.56 + 0.52 * max(dot(fn_, sun_dir()), 0.0)) * (0.74 + 0.36 * smoothstep(0.25, 0.8, ns));
    col = mix(col, white, clamp(foam, 0.0, 1.0));
    col = mix(haze(), col, exp(-dist * 0.00022));
    return vec4<f32>(col, 1.0);
}
