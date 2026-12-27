// How the map of the sky is folded and moves: shared by the pass that paints it (skymap.wesl) and by
// everything that looks at it (sky.wesl). Lengths in kilometres.

// Seconds between two pictures of the sky, and how many are kept: two on show, one being painted. As in sky.rs.
const STEP: f32 = 3.0;
const KEPT: i32 = 3;
const WIND: vec2<f32> = vec2<f32>(-0.0065, 0.0045);
// The wind carries the clouds as if all were this high.
const HEIGHT: f32 = 1.1;

// The upper half of all directions on a square (octahedral, turned by 45 degrees): the horizon is its rim.
fn unfold(dir: vec3<f32>) -> vec2<f32> {
    let y = max(dir.y, 0.0);
    let p = dir.xz / (abs(dir.x) + abs(dir.z) + y);
    return vec2<f32>(p.x + p.y, p.x - p.y) * 0.5 + 0.5;
}
fn fold(uv: vec2<f32>) -> vec3<f32> {
    let q = uv * 2.0 - 1.0;
    let p = vec2<f32>(q.x + q.y, q.x - q.y) * 0.5;
    return normalize(vec3<f32>(p.x, 1.0 - abs(p.x) - abs(p.y), p.y));
}
