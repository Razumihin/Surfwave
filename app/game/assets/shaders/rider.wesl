// Whoever surfs, what they wear, and the board: lit by the same sky, sun, cloud shadows and sea as the water
// around them (water.wesl), and wet from it. Fed by wet.rs.
import super::sky::{sky, sun_dir, SUN_COLOR, overcast, sunlit, distance_colour};
import bevy_pbr::render::forward_io::{VertexOutput, FragmentOutput};
import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::pbr_functions::{alpha_discard, calculate_tbn_mikktspace};
import bevy_pbr::render::shadows::fetch_directional_shadow;
import bevy_pbr::render::view_transformations::position_world_to_view;
import bevy_pbr::render::mesh_view_bindings::view;

struct Wet {
    a: vec4<f32>,                // what it is made of, how wet it is, 1 for cold green water, time
    sea: vec4<f32>,              // the surface at the board: normal, distance from the origin
    run: vec4<f32>,              // where the board points; its speed through the water
    press: array<vec4<f32>, 6>,  // what stands or lies on the board: place, reach (0 = nothing)
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wet: Wet;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var noise: texture_2d<f32>; // soft, cellular, slope x, slope z
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var pictures: texture_2d_array<f32>; // the sky (skymap.wesl)
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var smooth_: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var inner: texture_3d<f32>; // light inside the clouds
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var tiled: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var shape: texture_2d<f32>; // the board's: slope, roughness, wax (scenery/board.py)
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var edge: sampler;

// As `Stuff` in wet.rs.
const SKIN = 0; const HAIR = 1; const CLOTH = 2; const RUBBER = 3; const BOARD = 4; const FIN = 5; const EYES = 6; const PLAIN = 7;
const PI: f32 = 3.14159265;
// Sunlight on a white surface facing it, against which the foam in water.wesl is set.
const SUN: f32 = 1.12;

fn tex(p: vec2<f32>) -> vec4<f32> { return textureSample(noise, samp, p); }

// What a surface with roughness `a` (squared already) throws back of a light from `l`, times the cosine.
fn glint(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, a: f32, f0: f32) -> f32 {
    let h = normalize(v + l);
    let nl = clamp(dot(n, l), 0.0, 1.0);
    let nv = clamp(dot(n, v), 0.001, 1.0);
    let nh = clamp(dot(n, h), 0.0, 1.0);
    let q = nh * nh * (a * a - 1.0) + 1.0;
    let f = f0 + (1.0 - f0) * pow(1.0 - clamp(dot(v, h), 0.0, 1.0), 5.0);
    let shade = 0.5 / max(nl * (nv * (1.0 - a) + a) + nv * (nl * (1.0 - a) + a), 1e-4);
    return min(a * a / (PI * q * q) * shade * f * nl, 6.0);
}
// The share of its surroundings that a rough surface mirrors (Karis 2014).
fn mirrors(nv: f32, rough: f32, f0: f32) -> f32 {
    let r = rough * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let k = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    return f0 * (-1.04 * k + r.z) + 1.04 * k + r.w;
}
// The sea as it lights things from below, and as they mirror it.
fn sea_colour(lit: f32) -> vec3<f32> {
    return mix(vec3<f32>(0.070, 0.170, 0.185), vec3<f32>(0.070, 0.095, 0.105), wet.a.z) * (0.5 + 0.5 * lit);
}
// All that reaches a surface facing `n` from around it but the sun: the blurred sky, looked up overhead and on
// four sides, and the sea.
fn light_from(n: vec3<f32>, lit: f32) -> vec3<f32> {
    var sum = vec4<f32>(sky(vec3<f32>(0.0, 1.0, 0.0), 7.0, pictures, smooth_).rgb, 1.0) * (0.15 + max(n.y, 0.0));
    for (var i = 0; i < 4; i++) {
        let a = 0.6 + 1.5708 * f32(i);
        let d = vec3<f32>(0.84 * cos(a), 0.54, 0.84 * sin(a));
        sum += vec4<f32>(sky(d, 7.0, pictures, smooth_).rgb, 1.0) * (0.12 + max(dot(n, d), 0.0));
    }
    return mix(sea_colour(lit), sum.rgb / sum.w, smoothstep(-0.85, 0.75, n.y));
}
fn mirrored(r: vec3<f32>, a: f32, lit: f32) -> vec3<f32> {
    let above = min(sky(normalize(vec3<f32>(r.x, max(r.y, 0.015), r.z)), min(log2(1.0 + 480.0 * a), 7.0), pictures, smooth_).rgb, vec3<f32>(4.0));
    return mix(sea_colour(lit) * 1.2, above, smoothstep(-0.12 - a, 0.05 + a, r.y));
}

// Beads of water: how much of one is here, and which way it leans.
fn beads(p: vec2<f32>, big: f32) -> vec3<f32> {
    let e = 1.5 / 512.0;
    let c = tex(p).g;
    let g = vec2<f32>(tex(p + vec2<f32>(e, 0.0)).g, tex(p + vec2<f32>(0.0, e)).g) - c;
    return vec3<f32>(g * 16.0, 1.0 - smoothstep(big - 0.07, big + 0.03, c));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var p = pbr_input_from_standard_material(in, is_front);
    p.material.base_color = alpha_discard(p.material.flags, p.material.alpha_cutoff, p.material.base_color);
    let kind = i32(wet.a.x + 0.5);
    let time = wet.a.w;
    let world = in.world_position.xyz;
    let V = p.V;
    let L = sun_dir();
    let G = normalize(p.world_normal);                  // the shape alone
    var N = p.N;                                        // with what its pictures add
    var albedo = p.material.base_color.rgb;
    var rough = p.material.perceptual_roughness;
    var open = p.diffuse_occlusion.r;
    let uv = in.uv;
    let dist = distance(view.world_position.xyz, world);
    let above = dot(world, wet.sea.xyz) - wet.sea.w;    // over the water, m
    let T0 = in.world_tangent.xyz;
    let T = normalize(T0 - G * dot(T0, G) + vec3<f32>(1e-5, 0.0, 0.0));
    let B = cross(G, T) * in.world_tangent.w;

    // the film of water on it: how much of it there is, the way it faces, how rough it is
    var film = 0.0;
    var film_n = N;
    var film_rough = 0.12;
    var foam = 0.0;
    var f0 = 0.04;
    var sheen = 0.0;
    var bleed = vec3<f32>(0.0);  // how far each colour spreads inside
    let soaked = wet.a.y;
    let splash = 1.0 - smoothstep(0.02, 0.45, above);   // wetter the nearer the sea

    if kind == SKIN {
        let soft = tex(uv * vec2<f32>(2.6, 2.1));
        let mid = tex(uv * 9.0 + 0.37);
        // pores and the fine creases between them; the pictures have them only on the face
        let e = 1.0 / 512.0;
        let q = uv * 57.0;
        let pore = tex(q).g;
        let lean = vec2<f32>(tex(q + vec2<f32>(e, 0.0)).g, tex(q + vec2<f32>(0.0, e)).g) - pore;
        let crease = tex(uv * 19.0).ba * 2.0 - 1.0;
        N = normalize(N - (T * lean.x + B * lean.y) * 2.6 - (T * crease.x + B * crease.y) * 0.11);
        // blood under it comes and goes; the sun has been at some of it more than the rest
        albedo *= 1.0 + (soft.r - 0.5) * vec3<f32>(0.16, -0.10, -0.16) + (mid.r - 0.5) * vec3<f32>(0.10, -0.10, -0.12) + (pore - 0.45) * 0.07;
        albedo = mix(vec3<f32>(dot(albedo, vec3<f32>(0.3, 0.6, 0.1))), albedo, 0.90);
        rough = clamp(0.50 + 0.22 * (mid.r - 0.5) + 0.14 * (pore - 0.4) + (rough - 0.56), 0.34, 1.0);
        f0 = 0.028;
        bleed = vec3<f32>(0.42, 0.16, 0.09);
        // water has run off most of it and stands in beads on the rest
        let left = smoothstep(0.52, 0.66, soft.r * 0.55 + mid.r * 0.45 + 0.16 * splash + 0.05 * G.y);
        let bead = beads(uv * 6.5, 0.17);
        let on = bead.z * smoothstep(0.40, 0.52, mid.r + 0.1 * splash);
        film = soaked * max(0.5 * left, on);
        film_n = normalize(mix(N, G, 0.55) + (T * bead.x + B * bead.y) * 0.8 * on - (T * crease.x + B * crease.y) * 0.05);
        film_rough = mix(0.30, 0.10, on);
        albedo *= 1.0 - 0.10 * film;
    } else if kind == HAIR {
        let strand = tex(vec2<f32>(uv.x * 46.0, uv.y * 1.7)).r - 0.5;
        albedo *= (1.0 + 0.9 * strand) * mix(1.0, 0.70, soaked);
        N = normalize(N + T * strand * 0.55);
        bleed = vec3<f32>(0.25, 0.22, 0.18);
    } else if kind == CLOTH || kind == RUBBER {
        let fine = tex(uv * 58.0).ba * 2.0 - 1.0;
        let folds = tex(uv * 5.0);
        let rubber = f32(kind == RUBBER);
        N = normalize(N - (T * fine.x + B * fine.y) * mix(0.24, 0.18, rubber) - (T * (folds.b * 2.0 - 1.0) + B * (folds.a * 2.0 - 1.0)) * 0.10);
        let damp = smoothstep(0.40, 0.62, folds.r + 0.25 * splash);
        albedo *= mix(1.0, mix(0.70, 0.86, rubber), soaked * (0.4 + 0.6 * damp)) * (1.0 + 0.10 * (folds.g - 0.45));
        rough = clamp(rough + 0.10, 0.55, 0.95);
        sheen = mix(0.16, 0.09, rubber);
        let bead = beads(uv * 8.0, 0.16);
        let on = bead.z * smoothstep(0.42, 0.55, folds.r) * rubber;
        film = soaked * max(damp * mix(0.35, 0.55, rubber), on);
        film_n = normalize(mix(N, G, 0.5) + (T * bead.x + B * bead.y) * 0.8 * on);
        film_rough = mix(0.36, 0.12, on);
    } else if kind == BOARD {
        let s = textureSample(shape, edge, uv);
        let fore = normalize(wet.run.xyz - G * dot(wet.run.xyz, G) + vec3<f32>(0.0, 1e-5, 0.0));
        let up = cross(G, fore);                        // up in the picture
        let slope = (s.rg - 0.5) * 1.6;
        N = normalize(G + fore * slope.x + up * slope.y);
        rough = s.b;
        let dry = s.a;
        // in metres, from the tail and from the middle
        let at = vec2<f32>(uv.x * 1.85, (uv.y - select(0.25, 0.75, uv.y > 0.5)) * 1.2);
        let speed = wet.run.w;
        // water runs off toward the tail, faster the faster it goes, in sheets that tear into threads
        let back = at + vec2<f32>(time * (0.05 + 0.32 * min(speed, 6.0)), 0.0);
        let sheet = 0.6 * tex(back * vec2<f32>(0.55, 2.3)).r + 0.4 * tex(back * vec2<f32>(1.7, 6.1) + 0.4).r;
        let near = 1.0 - smoothstep(0.0, 0.075, above);
        let runs = smoothstep(0.47, 0.56, sheet + 0.18 * near);
        let ripple = (tex(back * vec2<f32>(1.3, 2.4)).ba * 2.0 - 1.0) * 0.10 + (tex(back * vec2<f32>(4.1, 6.3)).ba * 2.0 - 1.0) * 0.06;
        let bead = beads(at * 3.1, 0.19);
        let on = bead.z * (1.0 - runs);
        // glass is glossy all over; on wax and rubber the water stands in beads
        film = clamp(mix(1.0, max(0.55 * runs, 0.8 * on), dry), 0.0, 1.0);
        film_n = normalize(mix(N, G, 0.7 * (1.0 - dry)) + (fore * ripple.x + up * ripple.y) * runs + (fore * bead.x + up * bead.y) * 0.7 * on);
        film_rough = mix(clamp(rough, 0.07, 0.4), 0.06, max(runs, on));
        albedo *= 1.0 - (0.05 + 0.22 * dry) * max(runs, 0.7 * near);
        // lace that the sea leaves where it washes over the edge
        let cells = 0.55 * tex(back * 0.75).g + 0.45 * tex(back * 2.6).g;
        let rim = max(smoothstep(0.55, 1.0, 1.0 - abs(G.y) + 0.25 * step(0.5, uv.y)), smoothstep(0.035, 0.0, uv.x));
        let wash = (1.0 - smoothstep(-0.02, 0.05, above + 0.05 * (sheet - 0.5))) * smoothstep(0.8, 4.5, speed) * mix(0.10, 0.50, rim);
        foam = smoothstep(1.02 - 0.62 * wash, 1.22 - 0.55 * wash, cells + 0.35) * smoothstep(0.02, 0.2, wash);
        // feet keep the sky off the deck
        for (var i = 0; i < 6; i++) {
            let d = wet.press[i];
            if d.w > 0.0 { open *= 1.0 - 0.78 * exp(-2.6 * dot(world - d.xyz, world - d.xyz) / (d.w * d.w)); }
        }
        f0 = 0.045;
    } else if kind == FIN {
        // glass cloth and resin: light comes through it
        albedo *= 1.0 + 0.25 * (tex(uv * vec2<f32>(3.0, 3.0)).r - 0.5);
        bleed = vec3<f32>(0.3);
        film = 1.0;
        film_rough = 0.10;
    } else if kind == EYES {
        film = 1.0;
        film_rough = 0.05;
        film_n = G;
    } else {
        film = 0.35 * soaked;
        film_rough = 0.3;
    }

    // ---- light
    let clouds = sunlit(world, inner, tiled);
    let shadow = fetch_directional_shadow(0u, in.world_position, G, position_world_to_view(world).z, in.position.xy);
    let lit = clouds * shadow;
    let sun = SUN_COLOR * SUN * (1.0 - 0.45 * overcast());
    let nv = clamp(dot(N, V), 0.001, 1.0);

    // light that enters skin comes out again a little way off, red the furthest: it softens the edge of the
    // shade and fills the pores
    var direct: vec3<f32>;
    if bleed.r > 0.0 {
        let c = vec3<f32>(dot(normalize(mix(N, G, 0.75)), L), dot(normalize(mix(N, G, 0.40)), L), dot(normalize(mix(N, G, 0.20)), L));
        let round = clamp((c + bleed) / (1.0 + bleed), vec3<f32>(0.0), vec3<f32>(1.0));
        direct = round * mix(round, vec3<f32>(1.0), 1.0 / (1.0 + 2.5 * bleed)) * pow(vec3<f32>(shadow), 1.0 / (1.0 + 1.6 * bleed)) * clouds;
    } else {
        direct = vec3<f32>(clamp(dot(N, L), 0.0, 1.0) * lit);
    }
    let bent = normalize(mix(N, G, 0.4));
    // hollows in skin and cloth glow in their own colour rather than going black
    let shut = pow(vec3<f32>(open), 1.0 / (1.0 + 0.9 * albedo));
    var col = albedo * (sun * direct * mix(1.0, open, 0.35) + light_from(bent, clouds) * shut);

    // ears, fingers and fins with the sun behind them
    if kind == SKIN || kind == FIN || kind == HAIR {
        let behind = pow(clamp(dot(V, -normalize(L + N * 0.35)), 0.0, 1.0), 3.0) * (0.35 + 0.65 * pow(1.0 - nv, 2.0));
        let through = select(select(vec3<f32>(0.62, 0.15, 0.07), albedo * 3.0, kind == FIN), albedo * 1.6, kind == HAIR);
        col += through * sun * behind * clouds * (0.25 + 0.75 * shadow) * 0.40;
    }

    // ---- shine
    let R = reflect(-V, N);
    let hidden = clamp(pow(nv + open, 2.0) - 1.0 + open, 0.0, 1.0);
    if kind == HAIR {
        // strands shine across themselves: once white from their surface, once in their own colour from within
        let shift = 0.30 * (tex(vec2<f32>(uv.x * 23.0, uv.y * 0.9)).r - 0.5);
        let H = normalize(V + L);
        let h1 = dot(normalize(B + N * (shift - 0.08)), H);
        let h2 = dot(normalize(B + N * (shift + 0.12)), H);
        let one = pow(sqrt(max(1.0 - h1 * h1, 0.0)), mix(60.0, 130.0, soaked));
        let two = pow(sqrt(max(1.0 - h2 * h2, 0.0)), 24.0);
        let faces = smoothstep(-0.15, 0.45, dot(N, L)) * lit;
        col += sun * faces * (0.16 * one + albedo * 0.9 * two) * open;
        col += mirrored(R, 0.25, clouds) * mirrors(nv, 0.5, 0.04) * hidden * 0.55;
    } else {
        let a = max(rough * rough, 0.004);
        var dull = sun * PI * glint(N, V, L, a, f0) * lit;
        if kind == SKIN { dull = 0.65 * dull + 0.35 * sun * PI * glint(N, V, L, a * 0.42, f0) * lit; } // oil on it
        dull += mirrored(R, a, clouds) * mirrors(nv, rough, f0) * hidden;
        let fa = max(film_rough * film_rough, 0.0025);
        let fv = clamp(dot(film_n, V), 0.001, 1.0);
        let gloss = sun * PI * glint(film_n, V, L, fa, 0.03) * lit + mirrored(reflect(-V, film_n), fa, clouds) * mirrors(fv, film_rough, 0.03) * mix(hidden, 1.0, 0.3);
        // what the film mirrors never gets to what lies under it
        col = col * (1.0 - film * mirrors(fv, film_rough, 0.03)) + mix(dull, gloss, film);
        // fuzz catches the light at a slant
        col += sheen * pow(1.0 - nv, 3.0) * (light_from(G, clouds) + sun * 0.5 * lit) * open * (1.0 - 0.6 * film);
    }
    if foam > 0.0 {
        let white = vec3<f32>(0.42, 0.49, 0.54) + SUN_COLOR * 0.60 * lit * clamp(0.25 + 0.75 * dot(G, L), 0.0, 1.0);
        col = mix(col, white, 0.92 * foam);
    }
    col = mix(distance_colour(-V, pictures, smooth_), col, exp(-dist * 0.00014));
    var out: FragmentOutput;
    out.color = vec4<f32>(col, p.material.base_color.a);
    return out;
}
