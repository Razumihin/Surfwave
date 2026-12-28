// The sea. One mesh per wave; neighbouring waves share a seam halfway between their crests.
// surf() mirrors Reef::profile in the sim crate, but for raggedness finer than the mesh.
import super::sky::{sky, sun_dir, SUN_COLOR, haze, overcast, sunlit, distance_colour};
import bevy_pbr::render::view_transformations::{position_world_to_clip, position_world_to_ndc, position_world_to_view, direction_world_to_view, depth_ndc_to_view_z, ndc_to_uv};
import bevy_pbr::render::mesh_view_bindings::{view, depth_prepass_texture, view_transmission_texture, view_transmission_sampler};
import bevy_pbr::render::shadows::fetch_directional_shadow;

struct WaveInfo {
    a: vec4<f32>, // library layer (-1 = none), scale, break time from now, along-reef slowness
    b: vec4<f32>, // speed before, speed after, height factor, last row
    x: vec4<f32>, // solver x of the breaking crest, row where the lip lands, where it breaks in metres from the edge, how many times larger it is than fits the reef (at least 1)
}
struct Water {
    waves: array<WaveInfo, 4>,   // this wave, the one ahead (shoreward), the one behind, the second ahead
    chop: array<vec4<f32>, 16>,  // wind sea: kx, kz, amplitude, omega
    p: vec4<f32>,                // surfer x, z shift, tunit, dt
    q: vec4<f32>,                // row of "vertical", points per row, rows, D
    r: vec4<f32>,                // reef z0, reef dz, surfer z, session time
    live: vec4<f32>,             // live water: z of row 0, cell size, cells per side (0 = off), arc stride
    sea: vec4<f32>,              // share of coral on the lagoon floor, reach of the sea shoreward, 1 for cold green water over dark rock, 1 when the live water has a mesh of its own
    bed: vec4<f32>,              // where the reef's slope starts and how long it is, in depths; slope further out; speed of the board through the water
    run: vec4<f32>,              // on the live water: which way the board points (column, row), and how far it has come, m
    sun: vec4<f32>,              // where the sun stands
}
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> w: Water;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> points: array<vec4<f32>>; // x, y, u, v
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<storage, read> extra: array<vec2<f32>>;  // label, foam
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<storage, read> crest: array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<storage, read> reef: array<f32>; // x of the edge, then of the waterline
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var noise: texture_2d<f32>; // soft, cellular, slope x, slope z
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var<storage, read> layer: array<vec2<f32>>; // height, foam
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var pictures: texture_2d_array<f32>; // the sky (skymap.wesl)
@group(constants::MATERIAL_BIND_GROUP) @binding(10) var smooth_: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(11) var inner: texture_3d<f32>; // light inside the clouds
@group(constants::MATERIAL_BIND_GROUP) @binding(12) var tiled: sampler;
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
    @location(10) tip: f32,            // 1 at the edge of the falling lip
    @location(11) shaded: f32,         // 1 where the lip hanging over it keeps off the sun
    @location(9) form: vec3<f32>,      // normal of the big shapes alone
    @location(8) sea: vec4<f32>,       // share of the wind chop, 1 under a lip that is coming down, foam left behind by broken waves, steepness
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
// Waves break here first and peel away both ways (reef.rs).
const PEAK: f32 = -82.0;

fn edge(z: f32) -> f32 {
    let n = arrayLength(&reef) / 2u;
    let f = clamp((z - w.r.x) / w.r.y, 0.0, f32(n) - 1.001);
    let i = u32(f);
    return mix(reef[i], reef[i + 1u], f - f32(i));
}
fn to_x(k: u32, x: f32, row: f32, r: f32, e: f32) -> f32 {
    let v = w.waves[k];
    let speed = select(v.b.y, v.b.x, row < r);
    // outside the solved rows a large wave eases to the speed of the others (Reef::run_on)
    let easy = 1.0 / sqrt(v.x.w);
    let ease = select(80.0, 120.0, row < r);
    let eased = (1.0 - exp(-abs(row - r) / ease)) * sign(row - r) * (1.0 - easy);
    let run = (row - r) * easy + ease * eased;
    let straight = min(eased, 0.0) * e;
    return (x - v.x.x) * w.q.w * v.a.y + v.x.z + run * w.p.w * w.p.z * sqrt(v.a.y) * speed + straight + e;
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
    let g = v.x.w;
    let rag = 2.6 * sin(z / g * 1.9) * carried(1.9 / g, spacing) + 1.6 * sin(z / g * 4.3 + 1.0) * carried(4.3 / g, spacing)
            + 2.2 * sin(z / g * 0.83 + 2.0) * carried(0.83 / g, spacing);
    return row + rag * smoothstep(v.x.y, v.x.y + 24.0, row);
}
// Steady (Reef::steady) and not ragged: any jerk here shakes the seam between two waves,
// and shows as ripples racing along the reef.
fn crest_x(k: u32, z: f32, e: f32) -> f32 {
    let row = even_row(k, z, e);
    let r = clamp(row, 0.0, w.waves[k].b.w);
    let i = u32(w.waves[k].a.x) * u32(w.q.z) + u32(r);
    return to_x(k, mix(crest[i], crest[i + 1u], fract(r)), row, r, e);
}

// How many of the `gap` metres of sea between this wave and wave k are this one's: half. But the bore of a
// large wave runs down a smaller one on the reef flat, and swallows it rather than lose its front.
fn sea_share(k: u32, gap: f32) -> f32 {
    let mine = pow(w.waves[0].x.w, 4.0);
    let all = mine + pow(w.waves[k].x.w, 4.0);
    let near = 1.0 - smoothstep(20.0, 70.0, gap);
    let more = (mine / all - 0.5) * near; // the other has as much less, so that no gap opens
    return gap * (0.5 + more) + 24.0 * more;
}

// Foam that broken wave k has left on the water at x: fresh just behind the bore, then thinning out.
// Only where it was already broken as it passed.
fn wake(k: u32, x: f32, z: f32, e: f32) -> f32 {
    let v = w.waves[k];
    if v.a.x < 0.0 || v.b.w < v.x.y { return 0.0; }
    let row = even_row(k, z, e);
    if row < v.x.y { return 0.0; }
    let broke = to_x(k, crest[u32(v.a.x) * u32(w.q.z) + u32(v.x.y)], v.x.y, v.x.y, e)
              + 5.0 * sin(z * 0.113) + 3.5 * sin(z * 0.29 + 1.0); // some break a little early, some late
    let age = (crest_x(k, z, e) - x) / v.b.y;
    let worn = max(row - v.b.w, 0.0) * w.p.w * w.p.z;
    return smoothstep(broke - 5.0, broke + 16.0, x) * smoothstep(-0.5, 0.8, age) * exp(-(max(age, 0.0) + worn) / 13.0)
         * smoothstep(v.x.y, v.x.y + 20.0, row) * min(v.b.z, 1.0);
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
    o.p = vec3<f32>(to_x(0u, p.x, row, r, e) + far, p.y * w.q.w * w.waves[0].a.y * w.waves[0].b.z * die, z);
    o.label = to_x(0u, x.x, row, r, e) + far;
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
    o.sea = mix(a.sea, b.sea, f);
    o.form = mix(a.form, b.form, f);
    o.tip = mix(a.tip, b.tip, f);
    o.shaded = mix(a.shaded, b.shaded, f);
    return o;
}
// The sea without the live water: profile point i at z.
fn corner(i: i32, z: f32, spacing: f32) -> Out {
    var s = surf(i, z, spacing);
    var p = s.p;
    let s0 = surf(i - 1, z, spacing);
    let s1 = surf(i + 1, z, spacing);
    let along = s1.p - s0.p;
    let dz = max(0.12, spacing * 0.5);
    let z0 = surf(i, z - dz, spacing);
    let z1 = surf(i, z + dz, spacing);
    let across = z1.p - z0.p;
    var n = normalize(cross(across, along));
    let flat = along.x / max(length(along), 1e-4);
    let land = w.waves[0].x.y;
    let breaks = step(land, w.waves[0].b.w);
    let big = w.waves[0].x.w;
    let row = even_row(0u, z, edge(z));
    // As the lip lands the points of the outline take new places within a few rows, and what is between
    // two rows is straight: kinks along its edge. Average them over a short stretch of the crest.
    let landing = breaks * smoothstep(land - 14.0, land - 6.0, row) * (1.0 - smoothstep(land + 12.0, land + 26.0, row));
    if landing > 0.0 && spacing < 2.5 {
        let q0 = surf(i, z - 0.4, spacing).p;
        let q1 = surf(i, z + 0.4, spacing).p;
        let r0 = surf(i, z - 0.2, spacing).p;
        let r1 = surf(i, z + 0.2, spacing).p;
        p = mix(p, vec3<f32>((p.xy * 2.0 + (r0.xy + r1.xy) * 1.5 + q0.xy + q1.xy) / 7.0, z), landing);
    }
    // what is left of the tube once the lip is down is churned to foam as well
    s.foam = max(s.foam, 0.9 * smoothstep(land - 1.0, land + 9.0, row) * breaks * (1.0 - smoothstep(0.3, 0.7, flat)));
    // The splash is solved in cross-section, which draws every jet out along the crest into a wall.
    // Keep only what stands on the body of the splash; the spray carries the rest.
    let burst = smoothstep(0.35, 0.8, s.foam) * s.landed * smoothstep(-0.2, 0.2, flat);
    if burst > 0.0 && spacing < 2.5 {
        let a0 = surf(i - 7, z, spacing).p;
        let a1 = surf(i + 7, z, spacing).p;
        let b0 = surf(i - 14, z, spacing).p;
        let b1 = surf(i + 14, z, spacing).p;
        let c0 = surf(i, z - 0.7 * big, spacing).p;
        let c1 = surf(i, z + 0.7 * big, spacing).p;
        var body = (p.y + a0.y + a1.y + b0.y + b1.y + c0.y + c1.y) / 7.0;
        if big > 1.0 {
            // the splash of a large wave towers for longer: round it over more of the crest
            let d = (surf(i, z - 1.9 * big, spacing).p.y + surf(i, z + 1.9 * big, spacing).p.y + surf(i - 9, z - 1.3 * big, spacing).p.y + surf(i + 9, z + 1.3 * big, spacing).p.y) / 4.0;
            body = mix(body, d, 0.5 * smoothstep(1.0, 1.4, big));
        }
        p.y += (body + 0.35 * tanh((p.y - body) / 0.35) - p.y) * burst;
        p.x += ((a0.x + a1.x + c0.x + c1.x) / 4.0 - p.x) * 0.7 * burst; // slices that run early or late would fold it
        let broad = normalize(cross(c1 - c0, a1 - a0 + b1 - b0));
        n = normalize(mix(n, broad * sign(broad.y), 0.75 * burst));
    }
    let form = n;

    // share the sea with the neighbouring waves, overlapping so that no gap opens between the meshes
    let e = edge(z);
    let me = crest_x(0u, z, e);
    var hi = 1e6;
    var lo = -1e6;
    if w.waves[1].a.x >= 0.0 { hi = me + sea_share(1u, crest_x(1u, z, e) - me) + 2.0; }
    if w.waves[2].a.x >= 0.0 { lo = me - sea_share(2u, me - crest_x(2u, z, e)) - 2.0; }
    let inside = min(p.x - lo, hi - p.x);
    p.x = clamp(p.x, lo, max(lo, hi));
    let seam = smoothstep(0.0, 12.0, inside);
    p.y *= seam;
    n = normalize(mix(vec3<f32>(0.0, 1.0, 0.0), n, seam));

    // Wind chop, calmed where the face goes steep and on the stretched ends. The corners carry its
    // height, as far as the mesh can; its slopes are worked out for every pixel (chop_at).
    var calm = smoothstep(0.55, 0.95, n.y) * smoothstep(0.0, 4.0, inside);
    calm *= smoothstep(4.0, 16.0, f32(min(i, i32(w.q.y) - 1 - i)));
    // the board does not feel the chop, so keep it low around the surfer
    let near = p.xz - vec2<f32>(w.p.x, w.r.z);
    calm *= 1.0 - 0.75 * exp(-dot(near, near) / 40.0);
    // and off the crest of a standing wave: its points are too far apart, which would kink the skyline
    let mesh = calm / (1.0 + max(spacing - 0.6, 0.0) * 0.8) * (1.0 - 0.85 * smoothstep(0.14, 0.30, p.y / w.q.w));
    var h = 0.0;
    for (var k = 0u; k < 16u; k++) {
        let c = w.chop[k];
        h += c.z * sin(dot(c.xy, p.xz) - c.w * w.r.w + f32(k) * 2.4);
    }
    p.y += h * mesh;

    var o: Out;
    o.own = 0u;
    o.live = vec3<f32>(-1000.0, -1000.0, smoothstep(0.0, 4.0, inside));
    let dir = along / max(length(along), 1e-4);
    // under an overhang the profile runs backwards, which swaps rising and falling
    let rise = dir.y * clamp(dir.x * 8.0, -1.0, 1.0);
    // inside the tube only labels follow the curl, and they hold until the lip lands, but not at its tip,
    // where water from far apart meets: they would draw it in fine stripes
    let hollow = (1.0 - s.landed) * (1.0 - smoothstep(0.3, 0.7, dir.x));
    let drift = vec4<f32>(s.vel * seam,
                          max(label_trust(s0, s1, z0, z1), hollow * (1.0 - smoothstep(2.0, 4.5, abs(s1.label - s0.label) / max(length(along), 1e-4)))) * s.solved * smoothstep(0.0, 12.0, inside),
                          smoothstep(0.12, 0.3, rise * seam));
    // broken water is lumpy at every scale: roughen it, moving with the foam
    let white = smoothstep(0.35, 0.9, s.foam) * seam;
    if white > 0.0 && spacing < 2.5 {
        let f = drifting(p.xy, drift.xy, -0.8);
        let lump = mix(mix(lumps(vec2<f32>(f.near, z)), lumps(vec2<f32>(f.far, z)), f.mix), lumps(vec2<f32>(s.label, z)), drift.z);
        p += (n * 0.75 + vec3<f32>(0.15, 0.5, 0.0)) * lump * white * 0.75;
        if big > 1.0 {
            // and has larger billows the larger the wave
            let q = vec2<f32>(mix(f.near, f.far, f.mix), z) / (1.6 * big);
            p += (n * 0.6 + vec3<f32>(0.10, 0.6, 0.0)) * lumps(q + 5.7) * white * 1.1 * (big - 1.0) * smoothstep(0.0, 0.25, p.y / w.q.w / big);
        }
    }
    o.world = p;
    o.normal = n;
    let t = along + vec3<f32>(1e-4, 0.0, 0.0);
    o.tangent = normalize(t - n * dot(t, n));
    o.uv = vec2<f32>(s.label, z);
    o.drift = drift;
    o.form = form;
    o.foam_thin = vec2<f32>(s.foam, smoothstep(0.18, 0.62, p.y / w.q.w));
    // The tip of the lip reaches further than the outline on either side of it: how near it this is.
    o.tip = 0.0;
    let falling = breaks * smoothstep(w.q.x + 6.0, land - 6.0, row) * (1.0 - smoothstep(land - 1.0, land + 3.0, row));
    if falling > 0.0 && spacing < 2.5 {
        let ahead = surf(i, z, spacing).p.x - max(surf(i - 5, z, spacing).p.x, surf(i + 5, z, spacing).p.x);
        o.tip = falling * smoothstep(-0.38, 0.30, ahead / w.waves[0].a.y);
    }
    // The hollow wall is a mirror bent round the tube, and would draw the sun as a line along it. But much of
    // it lies in the shade of the lip: does the way to the sun cross the outline between here and the crest?
    o.shaded = 0.0;
    if breaks * step(w.q.x - 4.0, row) * step(row, land + 4.0) > 0.0 && n.y < 0.6 && spacing < 2.5 {
        let sun = w.sun.xy;
        let here = surf(i - 6, z, spacing).p.xy - s.p.xy;
        var last = sun.x * here.y - sun.y * here.x;
        for (var k = 1; k < 13; k++) {
            let q = surf(i - 6 - k * 9, z, spacing).p.xy - s.p.xy;
            let side = sun.x * q.y - sun.y * q.x;
            if side * last < 0.0 && dot(q, sun) > 0.0 { o.shaded = 1.0; break; }
            last = side;
        }
    }
    let throwing = smoothstep(w.q.x + 4.0, mix(w.q.x, w.waves[0].x.y, 0.6), even_row(0u, z, e)) * step(w.waves[0].x.y, w.waves[0].b.w);
    o.sea = vec4<f32>(calm, throwing * hollow, max(wake(0u, p.x, z, e), max(wake(1u, p.x, z, e), wake(3u, p.x, z, e))), 1.0 - smoothstep(0.45, 0.9, n.y));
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
// `relief` is how far foam leans toward the sun: its cells stand up as rounded heaps.
struct Pattern { r1: vec2<f32>, r2: vec2<f32>, cells: f32, fine: f32, relief: f32 }
var<private> sunward: vec2<f32>; // along the texture's axes
var<private> ripple_near: f32;   // share of the smallest ripples, seen only from close by
fn pattern(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, weight: f32, foamy: bool, close: bool) -> Pattern {
    var o = Pattern(vec2<f32>(0.0), vec2<f32>(0.0), 0.0, 0.0, 0.0);
    if weight < 0.004 { return o; }
    let t = w.r.w;
    let k = vec2<f32>(0.37, 0.29);
    o.r1 = weight * (textureSampleGrad(noise, samp, uv * 0.11 + t * vec2<f32>(0.021, 0.013), dx * 0.11, dy * 0.11).ba * 2.0 - 1.0);
    o.r2 = weight * (textureSampleGrad(noise, samp, uv.yx * k - t * vec2<f32>(0.03, -0.022), dx.yx * k, dy.yx * k).ba * 2.0 - 1.0);
    if ripple_near > 0.0 {
        let q = vec2<f32>(1.43, 1.17);
        o.r2 += weight * 0.8 * ripple_near * (textureSampleGrad(noise, samp, uv * q + t * vec2<f32>(-0.055, 0.041), dx * q, dy * q).ba * 2.0 - 1.0);
    }
    if foamy {
        let big = textureSampleGrad(noise, samp, uv * 0.16, dx * 0.16, dy * 0.16).g;
        let small = textureSampleGrad(noise, samp, uv * 0.7, dx * 0.7, dy * 0.7).g;
        o.cells = weight * (big * 0.6 + small * 0.4);
        o.relief = weight * ((textureSampleGrad(noise, samp, (uv + sunward * 0.13) * 0.16, dx * 0.16, dy * 0.16).g - big)
                           + (textureSampleGrad(noise, samp, (uv + sunward * 0.03) * 0.7, dx * 0.7, dy * 0.7).g - small) * 0.8);
    }
    if close { o.fine = weight * (textureSampleGrad(noise, samp, uv * 0.9, dx * 0.9, dy * 0.9).g * 0.5 + textureSampleGrad(noise, samp, uv * 2.3, dx * 2.3, dy * 2.3).g * 0.5); }
    return o;
}
fn drift_pattern(f: Drift, z: f32, weight: f32, foamy: bool, close: bool) -> Pattern {
    let near = vec2<f32>(f.near, z);
    let far = vec2<f32>(f.far, z);
    let a = pattern(near, dpdx(near), dpdy(near), weight * (1.0 - f.mix), foamy, close);
    let b = pattern(far, dpdx(far), dpdy(far), weight * f.mix, foamy, close);
    return Pattern(a.r1 + b.r1, a.r2 + b.r2, a.cells + b.cells, a.fine + b.fine, a.relief + b.relief);
}

// Slope of the wind chop at p, and how much of its slope is too fine for a pixel `foot` metres wide.
fn chop_at(p: vec2<f32>, foot: f32) -> vec3<f32> {
    var o = vec3<f32>(0.0);
    for (var k = 0u; k < 16u; k++) {
        let c = w.chop[k];
        let steep = length(c.xy);
        let seen = 1.0 - smoothstep(0.7, 2.2, steep * foot);
        o += vec3<f32>(c.xy * c.z * cos(dot(c.xy, p) - c.w * w.r.w + f32(k) * 2.4) * seen, 0.5 * c.z * c.z * steep * steep * (1.0 - seen * seen));
    }
    return o;
}
// Thick foam has steep sides facing every way, on which any one projection of a texture smears.
// So it is laid on from three sides. Gives how far its heaps lean toward the light, and their height.
fn heap(uv: vec2<f32>, light: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec2<f32> {
    let k = vec3<f32>(0.24, 0.085, 0.55); // soft swelling, large and small cells
    let a = textureSampleGrad(noise, samp, uv * k.x, dx * k.x, dy * k.x).r;
    let b = textureSampleGrad(noise, samp, uv * k.y, dx * k.y, dy * k.y).g;
    let c = textureSampleGrad(noise, samp, uv * k.z, dx * k.z, dy * k.z).g;
    let far = uv + light * 0.22;
    let a1 = textureSampleGrad(noise, samp, far * k.x, dx * k.x, dy * k.x).r;
    let b1 = textureSampleGrad(noise, samp, far * k.y, dx * k.y, dy * k.y).g;
    let c1 = textureSampleGrad(noise, samp, (uv + light * 0.035) * k.z, dx * k.z, dy * k.z).g;
    return vec2<f32>((a - a1) * 1.5 + (b1 - b) * 1.1 + (c1 - c) * 0.7, a * 0.5 + (1.0 - b) * 0.35 + (1.0 - c) * 0.15);
}
fn heaps_at(p: vec3<f32>, side: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>) -> vec2<f32> {
    let l = sun_dir();
    var o = vec2<f32>(0.0);
    if side.x > 0.01 { o += side.x * heap(p.zy, l.zy, dx.zy, dy.zy); }
    if side.y > 0.01 { o += side.y * heap(p.xz + 7.3, l.xz, dx.xz, dy.xz); }
    if side.z > 0.01 { o += side.z * heap(p.xy + 3.1, l.xy, dx.xy, dy.xy); }
    return o;
}

// The board and whoever surfs are drawn before the water: how far off (along the view) what is seen at a pixel
// is, and its colour. Where only part of a pixel is covered, the colour is that part's.
fn solid(at: vec2<f32>) -> f32 {
    let q = vec2<i32>(clamp(at, vec2<f32>(0.0), view.viewport.zw - 1.0));
    let d = textureLoad(depth_prepass_texture, q, 0);
    return select(1e6, -depth_ndc_to_view_z(d), d > 0.0);
}
fn seen_at(at: vec2<f32>) -> vec4<f32> {
    let p = clamp(at - 0.5, vec2<f32>(0.0), view.viewport.zw - 2.0);
    let f = fract(p);
    var sum = vec4<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let o = vec2<i32>(i & 1, i >> 1u);
        let q = vec2<i32>(p) + o;
        var share = 0.0;
        for (var k = 0; k < 4; k++) { share += 0.25 * step(1e-7, textureLoad(depth_prepass_texture, q, k)); }
        let near = mix(1.0 - f, f, vec2<f32>(o));
        sum += near.x * near.y * vec4<f32>(textureLoad(view_transmission_texture, q, 0).rgb, share);
    }
    return vec4<f32>(sum.rgb / max(sum.w, 0.05), sum.w);
}
// What of them the water mirrors along R; w is 1 where it meets something.
fn mirrored_body(from_: vec3<f32>, R: vec3<f32>) -> vec4<f32> {
    var s = 0.05;
    for (var i = 0; i < 15; i++) {
        let ndc = position_world_to_ndc(from_ + R * s);
        if any(abs(ndc.xy) > vec2<f32>(1.0)) || ndc.z <= 0.0 { break; }
        let at = ndc_to_uv(ndc.xy) * view.viewport.zw;
        let past = -depth_ndc_to_view_z(ndc.z) - solid(at);
        if past > 0.0 && past < 0.10 + 0.30 * s {
            let c = seen_at(at);
            return vec4<f32>(c.rgb, c.w * (1.0 - smoothstep(0.7, 1.6, s)));
        }
        s *= 1.27;
    }
    return vec4<f32>(0.0);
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
    // the edge of the lip is torn into fingers and drops
    if in.tip > 0.02 && dist < 90.0 {
        let q = vec2<f32>(in.uv.y * 0.9, in.world.y * 0.35 + time * 0.5);
        let torn = 0.6 * textureSampleLevel(noise, samp, q * 0.55, 0.0).r + 0.4 * (1.0 - textureSampleLevel(noise, samp, q * 1.3, 0.0).g);
        if in.tip * 1.25 > torn + 0.35 { discard; }
    }
    let close = live > 0.0; // the finest foam is only drawn on the live water
    let left = max(in.sea.z, 0.0) * (0.30 + 1.0 * smoothstep(0.34, 0.68, 0.55 * tex(in.world.xz * vec2<f32>(0.013, 0.024)).r + 0.45 * tex(in.world.xz * vec2<f32>(0.047, 0.083)).r)); // lies in patches
    let thick = max(in.foam_thin.x, 0.46 * left);
    let calm = clamp(in.sea.x, 0.0, 1.0); // at the rim of a triangle it can come out just past its ends
    let lip = clamp(in.sea.y, 0.0, 1.0);
    let foamy = close || thick > 0.01 || h < 3.0; // or by the shore
    let px = dpdx(in.world);
    let py = dpdy(in.world);
    let foot = max(length(dpdx(in.world.xz)), length(dpdy(in.world.xz)));
    sunward = normalize(vec2<f32>(dot(sun_dir(), T), dot(sun_dir(), B)) + vec2<f32>(1e-4, 0.0));
    ripple_near = 1.0 - smoothstep(8.0, 34.0, dist);
    // gusts roughen the water in passing patches
    let gust = 0.55 + 0.9 * smoothstep(0.32, 0.68, 0.65 * tex(in.world.xz * 0.0047 + time * vec2<f32>(0.006, 0.004)).r + 0.35 * tex(in.world.xz * 0.023 + time * vec2<f32>(0.013, 0.007)).r);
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
    // the falling sheet is smooth, and a wind off the land leaves the steep face silky
    let d = (r1 * 0.155 + r2 * 0.12) * gust * (1.0 - 0.5 * lip) * (1.0 - 0.40 * smoothstep(0.05, 0.6, in.sea.w)) / (1.0 + dist * 0.005);
    let chop = chop_at(in.world.xz, foot);
    n = normalize(n - vec3<f32>(chop.x, 0.0, chop.y) * calm);
    // a large face carries the wind's bumps up with it, drawn out into ribs
    var ribs = vec2<f32>(0.0);
    let large = clamp(w.waves[0].x.w - 1.0, 0.0, 1.0) * smoothstep(0.03, 0.35, in.sea.w) * (1.0 - lip) * trust;
    if large > 0.01 {
        let q = in.uv * vec2<f32>(0.030, 0.052);
        ribs = ((tex(q + time * vec2<f32>(0.004, 0.006)).ba * 2.0 - 1.0) * 0.16 + (tex(q.yx * 2.3 - time * vec2<f32>(0.009, 0.005)).ba * 2.0 - 1.0) * 0.10) * large;
    }
    n = normalize(n - T * (d.x + ribs.x) - B * (d.y + ribs.y));
    // Slopes too fine to see one by one blur what the water mirrors: those left out above, and those
    // that differ from pixel to pixel, which would glitter.
    let uneven = dot(dpdx(n), dpdx(n)) + dot(dpdy(n), dpdy(n));
    // On a steep face `foot` is what the pixel spans sideways only, so there it goes by its whole width. Without
    // this a hollow wall mirrors the sun as one hard line.
    let span = max(length(px), length(py));
    let steep_rough = 0.020 * smoothstep(0.02, 0.22, span) * smoothstep(0.05, 0.5, in.sea.w) * (1.0 - lip);
    let rough = sqrt(min(0.35 * uneven, 0.07) + (chop.z * calm + 0.011 * smoothstep(0.015, 0.5, foot)) * gust + steep_rough);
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
    // from far off a pixel holds many cells of foam: then it shows how much of it they cover
    let blur = 0.30 * smoothstep(0.08, 0.8, foot) * (1.0 - smoothstep(0.55, 0.9, thick));
    var foam = smoothstep(0.75 - thick - blur, 1.05 - thick * 0.9 + blur, ns + 0.05) * smoothstep(0.01, 0.06, thick);
    if foam > 0.02 && foam < 0.98 && dist < 70.0 {
        // seen from near, its edge is a crowd of bubbles
        let q = in.uv * trust + vec2<f32>(f.near, in.uv.y) * (1.0 - trust);
        let grain = 0.6 * tex(q * 3.1).g + 0.4 * tex(q * 7.3).g;
        foam = mix(foam, smoothstep(0.30, 0.80, foam + (grain - 0.42) * 0.9), 0.75 * (1.0 - smoothstep(30.0, 70.0, dist)));
    }
    if live_foam > 0.01 {
        // The board draws its foam out behind it into a fan of threads, which come apart into bubbles as they age.
        let fine = pa.fine + pb.fine + pc.fine;
        let m = (in.live.xy - 0.5 * w.live.z) * w.live.y;
        let q = vec2<f32>(dot(m, w.run.xy) + w.run.z, dot(m, vec2<f32>(-w.run.y, w.run.x)));
        let threads = 0.42 * tex(q * vec2<f32>(0.10, 1.15)).r + 0.33 * tex(q * vec2<f32>(0.21, 2.9) + 0.31).r + 0.25 * (1.0 - tex(q * vec2<f32>(0.5, 3.3) + 0.7).g);
        let fresh = smoothstep(0.15, 0.75, live_foam);
        let body_ = mix(fine + 0.12, threads * 0.75 + fine * 0.40, 0.35 + 0.45 * fresh);
        foam = max(foam, (0.42 + 0.45 * fresh) * smoothstep(1.00 - live_foam * 0.50, 1.26 - live_foam * 0.38, body_ + 0.25));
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

    // The board and whoever surfs stand in this water: they throw their shadow on it, it shows what of them is
    // under it, bent by its ripples, and it froths where it laps at them.
    let off_surfer = distance(in.world.xz, vec2<f32>(w.p.x, w.r.z));
    let at_hand = 1.0 - smoothstep(5.0, 8.0, off_surfer);
    let eye_z = -position_world_to_view(in.world).z;
    var shaded = 1.0;
    var below = -1.0; // m of water before what is seen through it
    var sunk = vec4<f32>(0.0);
    if at_hand > 0.0 {
        shaded = mix(1.0, fetch_directional_shadow(0u, vec4<f32>(in.world, 1.0), normalize(in.normal), -eye_z, in.clip.xy), at_hand);
        let slant = dist / eye_z;
        let straight = (solid(in.clip.xy) - eye_z) * slant;
        let tilt = direction_world_to_view(n - normalize(in.normal)).xy * vec2<f32>(1.0, -1.0);
        var bent = in.clip.xy + tilt * clamp(straight, 0.0, 0.5) * 0.45 / eye_z * 0.5 * view.viewport.w * view.clip_from_view[1][1];
        below = (solid(bent) - eye_z) * slant;
        if below < 0.004 { // what is there stands before the water
            below = straight;
            bent = in.clip.xy;
        }
        if below > 0.0 && below < 5.0 { sunk = seen_at(bent); } else { below = -1.0; }
        if straight > 0.0 && straight < 0.5 {
            let going = smoothstep(0.5, 5.0, w.bed.w);
            let fringe = 1.0 - smoothstep(0.0, mix(0.03, 0.085, going), straight - 0.05 * (ns - 0.4));
            foam = max(foam, mix(0.10, 0.62, going) * smoothstep(0.95 - 0.55 * fringe, 1.30 - 0.55 * fringe, ns * 0.5 + (pa.fine + pb.fine + pc.fine) * 0.5 + 0.38 * fringe + 0.12) * smoothstep(0.0, 0.15, fringe));
        }
    }
    // shadows of the clouds
    let lit_by_sun = sunlit(in.world, inner, tiled) * shaded;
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
    // bubbles below the foam and behind the bore make the water milky
    let milk = clamp(max(in.foam_thin.x * 0.8, left * left * 0.9), 0.0, 1.0);
    body = mix(body, mix(vec3<f32>(0.13, 0.43, 0.44), vec3<f32>(0.15, 0.25, 0.275), cold), 0.6 * milk);
    // light coming through the thin upper wave
    let thin = in.foam_thin.y;
    let through = 0.55 + 0.45 * max(dot(-V, sun_dir()), 0.0);
    body = mix(body, mix(vec3<f32>(0.015, 0.36, 0.37), vec3<f32>(0.045, 0.165, 0.185), cold) * through, thin * 0.65);
    body *= 0.45 + 0.55 * lit_by_sun;
    // ripples focus the light that comes up through them
    body *= clamp(1.0 + 0.9 * dot(d, sunward), 0.8, 1.35);

    if below > 0.0 {
        let clear = exp(-mix(vec3<f32>(1.90, 0.95, 0.90), vec3<f32>(2.6, 1.9, 1.9), cold) * below) * (1.0 - 0.75 * milk) * at_hand * sunk.w;
        body = mix(body, sunk.rgb * vec3<f32>(0.80, 0.95, 0.95), clear);
    }

    // mirror of the sky; reflections that point down see water instead
    var R = reflect(-V, n);
    let up = smoothstep(-0.25, 0.08, R.y);
    // rough water shows the side of its ripples that is turned to the eye, which mirrors higher sky
    R.y = max(sqrt(R.y * R.y + 0.6 * rough * rough), 0.015);
    var mirror = sky(normalize(R), log2(1.0 + 700.0 * rough), pictures, smooth_).rgb;
    // under the lip only the open end of the tube is bright
    mirror = mix(mirror, body * 1.1, lip * (1.0 - smoothstep(0.45, 0.85, R.z * sign(in.world.z - PEAK))));
    mirror = mix(body * 0.9, mirror, up);
    if off_surfer < 4.5 {
        // ripples smaller than a pixel at that distance only blur them
        let other = mirrored_body(in.world, reflect(-V, normalize(mix(n, normalize(in.normal), 0.55))));
        mirror = mix(mirror, other.rgb, other.w * (1.0 - smoothstep(3.5, 4.5, off_surfer)));
    }
    // Fresnel over rough water after Bruneton et al. 2010
    let fres = 0.02 + 0.98 * pow(1.0 - clamp(dot(n, V), 0.0, 1.0), 5.0 * exp(-2.69 * rough)) / (1.0 + 22.7 * pow(rough, 1.5));
    var col = mix(body, min(mirror, vec3<f32>(6.0)), fres);
    let H = normalize(V + sun_dir());
    let gloss = 700.0 / (1.0 + 350.0 * rough * rough);
    col += lit_by_sun * SUN_COLOR * pow(max(dot(n, H), 0.0), gloss) * gloss / 140.0 * step(0.0, dot(n, sun_dir())) * (1.0 - thin) * (1.0 - lip) * (1.0 - clamp(in.shaded, 0.0, 1.0));

    // Foam is lit by its lumps, worked out for every pixel as the mesh is too coarse for them, and by
    // the heaps of bubbles on them. The hollows between lie in their own shade.
    if foam > 0.003 {
        let deep_foam = smoothstep(0.45, 0.95, in.foam_thin.x);
        var solid = vec2<f32>(0.0, 0.5);
        if deep_foam > 0.0 && dist < 260.0 {
            var side = pow(abs(normalize(in.form)), vec3<f32>(3.0));
            side /= side.x + side.y + side.z;
            // it drifts with the water for a moment at a time, as in `drifting`
            let turn = fract(time / TURN);
            let go = vec3<f32>(in.drift.xy, 0.0) * TURN;
            let late = abs(2.0 * turn - 1.0);
            solid = mix(heaps_at(in.world - go * (turn - 0.5), side, px, py), heaps_at(in.world - go * (fract(turn + 0.5) - 0.5), side, px, py), late)
                  * vec2<f32>(1.0 / sqrt(late * late + (1.0 - late) * (1.0 - late)), 1.0); // two copies together are flatter than one
        }
        let hollow = 0.45 * deep_foam * (1.0 - smoothstep(0.30, 0.62, solid.y));
        // light goes so far inside it that facets and creases of the surface do not show, only its billows
        let fn_ = normalize(mix(n - (T * (r1.x + r2.x) + B * (r1.y + r2.y)) * 0.22, normalize(in.form) + vec3<f32>(0.0, 0.35, 0.0), 0.78 * deep_foam));
        let relief = mix(pa.relief + pb.relief + pc.relief, 0.95 * solid.x, deep_foam);
        let heaps = mix(0.78 + 0.32 * smoothstep(0.25, 0.8, ns), 0.82 + 0.30 * smoothstep(0.30, 0.70, solid.y), deep_foam);
        let sunny = clamp((dot(fn_, sun_dir()) + 0.25) / 1.25 + 1.1 * relief, 0.0, 1.2);
        // light scatters about inside thick foam, and comes through where it is thin
        let sun = max(mix(sunny, 0.74, 0.35 * deep_foam), 0.45 * clamp(in.sea.w, 0.0, 1.0) * deep_foam) * (1.0 - 0.45 * overcast()) * lit_by_sun;
        let shade = mix(haze(), vec3<f32>(0.62, 0.70, 0.76), 0.55) * (0.80 + 0.20 * fn_.y);
        let white = mix(vec3<f32>(0.94), vec3<f32>(0.90, 0.945, 0.96), deep_foam) * (shade * 0.72 * heaps * (1.0 - 0.38 * hollow) + SUN_COLOR * 0.66 * sun * (1.0 - 0.25 * hollow));
        // under the lip foam gets its light through green water
        let lit = mix(white, mix(vec3<f32>(0.42, 0.80, 0.78), vec3<f32>(0.52, 0.63, 0.66), cold) * (0.75 + 0.35 * heaps + 1.5 * relief) * through, lip * 0.8);
        col = mix(col, lit, clamp(foam, 0.0, 1.0));
    }
    col = mix(distance_colour(-V, pictures, smooth_), col, exp(-dist * 0.00014));
    return vec4<f32>(col, 1.0);
}
