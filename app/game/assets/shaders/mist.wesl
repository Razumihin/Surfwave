// Water in the air, shared by spray.wesl and drops.wesl: every quad is a little cloud of it, not a single drop.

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
// How much a burst of `n` drops each way covers at `corner` (-1..1); `wide` is a pixel in those units.
fn burst(corner: vec2<f32>, seed: vec2<f32>, n: f32, wide: f32) -> f32 {
    let at = corner * n + seed;
    let cell = floor(at);
    let r = hash2(cell);
    let w = wide * n;
    // of all sizes, most of them small
    let big = 0.06 + 0.20 * r.z * r.z * r.z * r.z;
    let d = length(at - cell - 0.5 - (r.xy - 0.5) * (1.0 - 2.0 * big));
    let drop = 1.0 - smoothstep(big - 0.5 * w, big + 0.5 * w + 0.03, d);
    // from far off the drops run together
    return mix(drop, 0.055, smoothstep(0.30, 0.9, w));
}
// Mist hangs in wisps.
fn wisp(corner: vec2<f32>, seed: vec2<f32>) -> f32 {
    let r = length(corner);
    let q = corner * 1.5 + seed;
    let n = 0.50 * soft(q) + 0.30 * soft(q * 2.3 + 7.1) + 0.20 * soft(q * 5.1 + 3.7);
    return smoothstep(1.0, 0.0, r) * smoothstep(0.22 + 0.25 * r, 0.80, n);
}
