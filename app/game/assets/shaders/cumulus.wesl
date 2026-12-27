// The low clouds and the ice cloud above them. Lengths in kilometres.
//
// cumulus.rs has grown the clouds' bodies into a block of distances that repeats sideways; here lumps too fine
// for it are added. The march along a line of sight is decoupled (after Kulla 2011): it first finds only where
// the cloud is, and then lights the few depths that matter, with light worked out beforehand (skymap.wesl).
import super::air::{sunlight, lobe, GROUND, RAYLEIGH, MIE};
import super::clouds::{unfold, WIND};

// As in cumulus.rs.
const SIDE: f32 = 16.384;
const TALL: f32 = 1.536;
const FOOT: f32 = 0.096;
const LOW: f32 = 0.15;
const SPAN: f32 = 0.51;
const NEAR: f32 = 0.8;
const REST: f32 = 9.2; // kilometres per whole byte, further off
// Cloud per kilometre, and how the cloud toward the sun is kept in a byte.
const THICK: f32 = 75.0;
const LIT: f32 = 0.07;

struct Weather {
    sun: vec3<f32>,
    grey: f32,  // share of the sky the clouds close
    hazy: f32,
    time: f32,  // that the clouds have drifted
}

fn foot(grey: f32) -> f32 { return select(0.65, 0.85, grey > 0.2); }
// Cloud at a distance from the surface as the block has it, without the fine lumps.
fn distance_kept(kept: f32) -> f32 { return min(kept, NEAR) / NEAR * SPAN - LOW + max(kept - NEAR, 0.0) * REST; }
fn bulk(kept: f32) -> f32 { return THICK * 0.8 * (1.0 - smoothstep(-0.045, 0.012, distance_kept(kept))); }

fn in_block(p: vec3<f32>, h: f32, w: Weather) -> vec3<f32> {
    return vec3<f32>((p.x - WIND.x * w.time) / SIDE, clamp((h - foot(w.grey) + FOOT) / TALL, 0.011, 0.989), (p.z - WIND.y * w.time) / SIDE);
}
// Around the sun the clouds always leave a gap: the light on the coast is baked with the sun out.
fn gap(p: vec3<f32>, h: f32, sun: vec3<f32>) -> f32 { return smoothstep(0.30, 1.1, length(p.xz - sun.xz * (h / max(sun.y, 0.1)))); }

fn body(p: vec3<f32>, h: f32, w: Weather, bodies: texture_3d<f32>, tiled: sampler) -> f32 {
    return distance_kept(textureSampleLevel(bodies, tiled, in_block(p, h, w), 0.0).r) + 0.5 * (1.0 - gap(p, h, w.sun));
}

// Cloud where the body is `d` away: lumps on lumps, down to the size of a point on the screen (`dot`).
struct Lumps { d: f32, soft: f32 }
fn lumps(p: vec3<f32>, h: f32, d: f32, dot_: f32, w: Weather, billows: texture_3d<f32>, tiled: sampler) -> Lumps {
    // they boil slowly as they drift
    let q = vec3<f32>(p.x - WIND.x * w.time, h - 0.0012 * w.time, p.z - WIND.y * w.time);
    let up = h - foot(w.grey);
    let lod = log2(max(dot_, 0.0001) / 0.008); // of points in the block of noise, 8 m wide
    let a = textureSampleLevel(billows, tiled, q / 1.024, clamp(lod, 0.0, 2.0));
    var v = (a.r - 0.62) * 0.052 + (a.g - 0.62) * 0.050 + (a.b - 0.62) * 0.034;
    // only where they can still make a difference
    if dot_ < 0.05 && abs(d - v + 0.02) < 0.05 {
        let b = textureSampleLevel(billows, tiled, vec3<f32>(q.z * 0.8 + q.x * 0.6, q.y, q.x * 0.8 - q.z * 0.6) / 0.262, clamp(lod + 1.97, 0.0, 2.0));
        v += (b.r - 0.62) * 0.024 * (1.0 - smoothstep(0.016, 0.05, dot_)) + (b.g - 0.62) * 0.017 * (1.0 - smoothstep(0.008, 0.025, dot_)) + (b.b - 0.62) * 0.010 * (1.0 - smoothstep(0.004, 0.012, dot_));
    }
    // the foot is torn, not lumpy, and here and there a side is drying up
    let torn = 1.0 - smoothstep(0.0, 0.11, up);
    let dry = smoothstep(0.56, 0.78, a.a);
    return Lumps(d - mix(v, -0.8 * v, torn), mix(0.024, 0.085, max(torn * 0.7, dry)));
}
fn thickness(l: Lumps) -> f32 { return THICK * (1.0 - smoothstep(-l.soft, 0.0, l.d)); }

// The light that a piece of cloud `t` along the ray sends to the eye.
struct Lamp { sunny: vec3<f32>, above: vec3<f32>, low: vec3<f32> }
fn glow(dir: vec3<f32>, t: f32, bend: f32, fine: f32, w: Weather, lamp: Lamp, bodies: texture_3d<f32>, inner: texture_3d<f32>, billows: texture_3d<f32>, tiled: sampler) -> vec3<f32> {
    let p = dir * t;
    let h = p.y + t * t * bend;
    let light = textureSampleLevel(inner, tiled, in_block(p + w.sun * 0.060, h + w.sun.y * 0.060, w), 0.0);
    var depth = -log(max(light.r, 0.004)) / LIT;
    // what is close by, finer than the block has it
    for (var j = 0; j < 2; j++) {
        let m = select(0.012, 0.040, j == 1);
        let q = p + w.sun * m;
        let hq = h + w.sun.y * m;
        depth += thickness(lumps(q, hq, body(q, hq, w, bodies, tiled), 0.01 + t * fine, w, billows, tiled)) * select(0.022, 0.036, j == 1);
    }
    // each further scattering spreads the light more evenly and lets it reach deeper (Wrenninge 2013)
    let c = dot(dir, w.sun);
    var sum = 0.0;
    var k = vec3<f32>(1.0);
    for (var j = 0; j < 5; j++) {
        sum += k.x * exp(-depth * k.y) * (0.70 * lobe(c, 0.80 * k.z) + 0.30 * lobe(c, -0.25 * k.z));
        k *= vec3<f32>(0.66, 0.36, 0.55);
    }
    return lamp.sunny * sum * 2.1 + lamp.above * light.g * 0.88 + lamp.low * light.b * 0.28;
}

struct Seen { light: vec3<f32>, through: f32, far: f32 }

const PARTS: i32 = 20;

// `fine` is the angle of one point of the picture.
fn clouds(dir: vec3<f32>, fine: f32, w: Weather, above: vec3<f32>, low: vec3<f32>, bodies: texture_3d<f32>, inner: texture_3d<f32>, billows: texture_3d<f32>, tiled: sampler) -> Seen {
    var o = Seen(vec3<f32>(0.0), 1.0, 0.0);
    // height over a round sea: y s + s^2 / 2R
    let bend = max((1.0 - dir.y * dir.y) / (2.0 * GROUND), 1e-9);
    let l = vec2<f32>(foot(w.grey) - 0.05, foot(w.grey) + select(1.26, 0.72, w.grey > 0.2));
    let reach = 2.0 * l / (dir.y + sqrt(dir.y * dir.y + 4.0 * bend * l));
    let end = min(reach.y, 45.0);
    let lamp = Lamp(sunlight(GROUND + l.x + 0.4, w.sun.y, w.hazy), above, low);
    var s = reach.x;
    var clear = s;  // the last place known to be outside
    // The march finds where the cloud is, stretch by stretch. Each stretch is then lit at two depths that
    // stand for equal parts of what is seen of it.
    var begun: array<f32, 20>;
    var upto: array<f32, 20>;
    var share: array<f32, 20>;
    var n = 0;
    var before = 1.0;
    for (var i = 0; i < 130; i++) {
        let p = dir * s;
        let h = p.y + s * s * bend;
        let dot_ = s * fine;
        let over = s >= end || o.through < 0.015 || i == 129;
        var b = 9.0;
        if !over { b = body(p, h, w, bodies, tiled); }
        if n > 0 && (over || n == PARTS || s - upto[n - 1] > 0.05) {
            let all = before - o.through;
            var at = 0;
            for (var j = 0; j < 2; j++) {
                let want = select(0.24, 0.72, j == 1) * all;
                while at < n - 1 && share[at] < want { at++; }
                var was = 0.0;
                if at > 0 { was = share[at - 1]; }
                let t = mix(begun[at], upto[at], clamp((want - was) / max(share[at] - was, 1e-4), 0.0, 1.0));
                o.light += 0.5 * all * glow(dir, t, bend, fine, w, lamp, bodies, inner, billows, tiled);
                o.far += 0.5 * all * t;
            }
            before = o.through;
            n = 0;
        }
        if over { break; }
        if b > 0.085 { clear = s; s += max(b - 0.075, 0.012 + dot_); continue; }
        let k = lumps(p, h, b, dot_, w, billows, tiled);
        if k.d >= 0.0 { clear = s; s += max(k.d * 0.7, 0.005 + 0.7 * dot_); continue; }
        // landed too deep: go halfway back, or the surface shows where the strides end
        if s - clear > 0.004 + 0.5 * dot_ && k.d < -0.15 * k.soft { s = 0.5 * (s + clear); continue; }
        clear = 1e6;
        let d = max(0.010, dot_) * (1.0 + 2.0 * (1.0 - o.through));
        begun[n] = s;
        s += d;
        o.through *= exp(-thickness(k) * d);
        upto[n] = s;
        share[n] = before - o.through;
        n++;
    }
    if o.through < 0.015 { o.through = 0.0; }
    o.far /= max(1.0 - o.through, 1e-4);
    return o;
}

// Thickness of the ice cloud, from a picture of streaks (scenery/cirrus.py).
fn ice(dir: vec3<f32>, fine: f32, w: Weather, streaks: texture_2d<f32>, tiled: sampler) -> f32 {
    let far = 8.5 / (dir.y + 0.05);
    let p = dir.xz * far - WIND * 2.5 * w.time;
    let along = vec2<f32>(p.x * 0.83 + p.y * 0.56, p.y * 0.83 - p.x * 0.56);
    let lod = log2(max(far * fine / sqrt(dir.y + 0.05) / 0.0098, 1.0));
    let a = textureSampleLevel(streaks, tiled, along / 40.0 + vec2<f32>(0.1, 0.45), lod).r;
    let where_ = textureSampleLevel(streaks, tiled, along.yx / 130.0 + 0.3, 6.0).r;
    return a * smoothstep(0.10, 0.55, where_) * smoothstep(0.02, 0.22, dir.y);
}

// Everything in one direction; w is how much of the sun gets through.
fn heaven(dir: vec3<f32>, fine: f32, w: Weather, bodies: texture_3d<f32>, inner: texture_3d<f32>, billows: texture_3d<f32>, streaks: texture_2d<f32>, tiled: sampler, fair: texture_2d<f32>, edge: sampler) -> vec4<f32> {
    let clear = textureSampleLevel(fair, edge, unfold(dir), 0.0).rgb;
    let side = normalize(dir.xz + vec2<f32>(1e-5, 0.0));
    let above = textureSampleLevel(fair, edge, unfold(normalize(vec3<f32>(0.3 * side.x, 1.0, 0.3 * side.y))), 0.0).rgb;
    let low = textureSampleLevel(fair, edge, unfold(normalize(vec3<f32>(side.x, 0.08, side.y))), 0.0).rgb;
    let c = dot(dir, w.sun);
    let veil = ice(dir, fine, w, streaks, tiled) * 0.62 * (1.0 - 0.6 * w.grey);
    let col = mix(clear, clear * 0.55 + sunlight(GROUND + 9.0, w.sun.y, w.hazy) * (0.45 * lobe(c, 0.7) + 0.10), veil);
    let k = clouds(dir, fine, w, above, low, bodies, inner, billows, tiled);
    // the air before a cloud shines too, and takes its own colour out of it
    let left = exp(-(RAYLEIGH + MIE * 1.11 * w.hazy) * k.far);
    return vec4<f32>(clear * (1.0 - left) * (1.0 - k.through) + k.light * left + col * k.through, k.through * (1.0 - 0.6 * veil));
}

// Share of the sunlight that reaches a place on the sea, `at` in kilometres.
fn sun_on_sea(at: vec2<f32>, w: Weather, inner: texture_3d<f32>, tiled: sampler) -> f32 {
    let h = foot(w.grey) - 0.02;
    let p = vec3<f32>(at.x, 0.0, at.y) + w.sun * (h / max(w.sun.y, 0.1));
    let depth = -log(max(textureSampleLevel(inner, tiled, in_block(p, h, w), 0.0).r, 0.004)) / LIT;
    return mix(1.0, 0.22 + 0.78 * exp(-0.25 * depth), gap(p, h, w.sun));
}
