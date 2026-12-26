// Weakly compressible MLS-MPM water. Lengths in cells, time in steps' dt.
struct P { x: vec3f, rho: f32, v: vec3f, pad: f32, c0: vec4f, c1: vec4f, c2: vec4f }
struct U { n: vec4u, k: vec4f } // grid size, count; dt, gravity, stiffness (c^2), rest density
@group(0) @binding(0) var<storage, read_write> ps: array<P>;
@group(0) @binding(1) var<storage, read_write> ga: array<atomic<i32>>;
@group(0) @binding(2) var<storage, read_write> g: array<vec4f>;
@group(0) @binding(3) var<uniform> u: U;
const S: f32 = 65536.0;
fn id(c: vec3i) -> u32 { return (u32(c.z) * u.n.y + u32(c.y)) * u.n.x + u32(c.x); }
fn weights(f: vec3f) -> array<vec3f, 3> {
  let a = 1.5 - f; let b = f - 1.0; let c = f - 0.5;
  return array<vec3f, 3>(0.5 * a * a, 0.75 - b * b, 0.5 * c * c);
}
@compute @workgroup_size(64) fn clear(@builtin(global_invocation_id) i: vec3u) {
  if i.x >= u.n.x * u.n.y * u.n.z { return; }
  for (var k = 0u; k < 4u; k++) { atomicStore(&ga[i.x * 4u + k], 0); }
}
@compute @workgroup_size(64) fn p2g(@builtin(global_invocation_id) i: vec3u) {
  if i.x >= u.n.w { return; }
  let p = ps[i.x];
  let b = vec3i(p.x - 0.5); let f = p.x - vec3f(b); let w = weights(f);
  let press = max(u.k.z * u.k.w / 7.0 * (pow(p.rho / u.k.w, 7.0) - 1.0), 0.0);
  let st = 4.0 * u.k.x * press / p.rho;
  let C = mat3x3f(p.c0.xyz, p.c1.xyz, p.c2.xyz);
  for (var z = 0; z < 3; z++) { for (var y = 0; y < 3; y++) { for (var x = 0; x < 3; x++) {
    let wt = w[x].x * w[y].y * w[z].z;
    let d = vec3f(vec3i(x, y, z)) - f;
    let m = wt * (p.v + C * d + st * d);
    let q = id(b + vec3i(x, y, z)) * 4u;
    atomicAdd(&ga[q], i32(m.x * S)); atomicAdd(&ga[q + 1u], i32(m.y * S)); atomicAdd(&ga[q + 2u], i32(m.z * S)); atomicAdd(&ga[q + 3u], i32(wt * S));
  } } }
}
@compute @workgroup_size(64) fn grid(@builtin(global_invocation_id) i: vec3u) {
  if i.x >= u.n.x * u.n.y * u.n.z { return; }
  let q = i.x * 4u; let m = f32(atomicLoad(&ga[q + 3u])) / S;
  if m <= 0.0 { g[i.x] = vec4f(0.0); return; }
  var v = vec3f(f32(atomicLoad(&ga[q])), f32(atomicLoad(&ga[q + 1u])), f32(atomicLoad(&ga[q + 2u]))) / S / m;
  v.y -= u.k.x * u.k.y;
  let c = vec3u(i.x % u.n.x, (i.x / u.n.x) % u.n.y, i.x / (u.n.x * u.n.y));
  v = select(v, max(v, vec3f(0.0)), c < vec3u(3u)); v = select(v, min(v, vec3f(0.0)), c > u.n.xyz - 4u);
  g[i.x] = vec4f(v, m);
}
@compute @workgroup_size(64) fn g2p(@builtin(global_invocation_id) i: vec3u) {
  if i.x >= u.n.w { return; }
  var p = ps[i.x];
  let b = vec3i(p.x - 0.5); let f = p.x - vec3f(b); let w = weights(f);
  var v = vec3f(0.0); var B = mat3x3f(); var rho = 0.0;
  for (var z = 0; z < 3; z++) { for (var y = 0; y < 3; y++) { for (var x = 0; x < 3; x++) {
    let wt = w[x].x * w[y].y * w[z].z; let d = vec3f(vec3i(x, y, z)) - f;
    let n = g[id(b + vec3i(x, y, z))];
    v += wt * n.xyz; rho += wt * n.w;
    B += mat3x3f(n.xyz * d.x, n.xyz * d.y, n.xyz * d.z) * wt;
  } } }
  B = B * 4.0;
  p.v = v; p.rho = max(rho, 0.2 * u.k.w); p.c0 = vec4f(B[0], 0.0); p.c1 = vec4f(B[1], 0.0); p.c2 = vec4f(B[2], 0.0);
  p.x = clamp(p.x + v * u.k.x, vec3f(2.0), vec3f(u.n.xyz) - 3.0);
  ps[i.x] = p;
}
