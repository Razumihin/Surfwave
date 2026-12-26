//! Builds the rider's skin: a smooth body from blended signed-distance shapes around the bind
//! skeleton, meshed with surface nets and weighted to the bones. No artwork needed.
use crate::body::*;
use glam::{Vec3, vec3};

pub struct Skin {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Linear RGBA.
    pub colors: Vec<[f32; 4]>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}
/// Capsule with different radii at each end.
fn cone(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let h = (pa.dot(ba) / ba.length_squared()).clamp(0.0, 1.0);
    (pa - ba * h).length() - (ra + (rb - ra) * h)
}
fn ball(p: Vec3, c: Vec3, r: Vec3) -> f32 {
    let q = p - c;
    let k0 = (q / r).length();
    let k1 = (q / (r * r)).length();
    if k1 < 1e-6 { -r.min_element() } else { k0 * (k0 - 1.0) / k1 }
}

struct Shape {
    j: [Vec3; BONES],
}

const SKIN: Vec3 = vec3(0.33, 0.165, 0.088);
const HAIR: Vec3 = vec3(0.018, 0.011, 0.007);
const VEST: Vec3 = vec3(0.62, 0.045, 0.030);
const VEST_TRIM: Vec3 = vec3(0.80, 0.78, 0.72);
const SHORTS: Vec3 = vec3(0.012, 0.045, 0.11);

impl Shape {
    fn limbs(&self, p: Vec3) -> f32 {
        let j = &self.j;
        let mut d = f32::MAX;
        for k in 0..2 {
            let s = [-1.0, 1.0][k];
            let (hip, knee, ankle) = (j[THIGH[k]], j[SHIN[k]], j[FOOT[k]]);
            let mut leg = cone(p, hip + vec3(s * 0.004, -0.02, 0.0), knee + vec3(0.0, 0.05, 0.0), 0.083, 0.055);
            leg = smin(leg, ball(p, hip.lerp(knee, 0.45) + vec3(0.0, 0.0, -0.018), vec3(0.066, 0.17, 0.068)), 0.04);
            leg = smin(leg, ball(p, knee + vec3(0.0, 0.0, -0.012), vec3(0.052, 0.062, 0.054)), 0.03);
            leg = smin(leg, cone(p, knee - vec3(0.0, 0.03, 0.0), ankle + vec3(0.0, 0.03, 0.0), 0.047, 0.034), 0.03);
            leg = smin(leg, ball(p, knee.lerp(ankle, 0.30) + vec3(0.0, 0.0, 0.024), vec3(0.048, 0.115, 0.050)), 0.03);
            // foot
            let mut foot = cone(p, ankle + vec3(0.0, -0.045, 0.035), ankle + vec3(s * 0.012, -0.055, -0.135), 0.036, 0.034);
            foot = smin(foot, ball(p, ankle + vec3(s * 0.010, -0.040, -0.050), vec3(0.040, 0.036, 0.095)), 0.03);
            foot = smin(foot, ball(p, ankle + vec3(s * 0.002, -0.063, -0.165), vec3(0.042, 0.019, 0.034)), 0.02);
            foot = foot.max(ankle.y - 0.083 - p.y); // flat sole
            leg = smin(leg, foot, 0.03);
            d = d.min(leg);

            let (sh, el, ha) = (j[UPPER_ARM[k]], j[FOREARM[k]], j[HAND[k]]);
            let along = (el - sh).normalize();
            let mut arm = cone(p, sh, el, 0.049, 0.037);
            arm = smin(arm, ball(p, sh + vec3(s * 0.012, 0.006, 0.0), vec3(0.060, 0.058, 0.056)), 0.03);
            arm = smin(arm, ball(p, sh.lerp(el, 0.55) + vec3(0.0, 0.004, -0.010), vec3(0.075, 0.046, 0.043)), 0.03);
            arm = smin(arm, cone(p, el, ha, 0.038, 0.025), 0.03);
            arm = smin(arm, ball(p, el.lerp(ha, 0.28), vec3(0.068, 0.043, 0.040)), 0.03);
            // hand: palm, a mitten of slightly spread fingers, thumb
            let palm = ha + along * 0.045;
            let mut hand = cone(p, ha + along * 0.01, palm + along * 0.02, 0.024, 0.028);
            for (z, len) in [(-0.027, 0.070), (-0.009, 0.082), (0.009, 0.078), (0.026, 0.062)] {
                let root = palm + along * 0.025 + vec3(0.0, 0.0, z);
                hand = smin(hand, cone(p, root, root + along * len + vec3(0.0, -0.012, z * 0.35), 0.0098, 0.0078), 0.010);
            }
            hand = smin(hand, cone(p, ha + along * 0.02 + vec3(0.0, 0.0, -0.020), ha + along * 0.075 + vec3(0.0, -0.008, -0.058), 0.013, 0.009), 0.016);
            arm = smin(arm, hand, 0.018);
            d = d.min(arm);
        }
        d
    }

    fn trunk(&self, p: Vec3) -> f32 {
        let mut d = ball(p, vec3(0.0, 1.315, 0.012), vec3(0.158, 0.175, 0.104));
        d = smin(d, ball(p, vec3(0.0, 1.13, 0.008), vec3(0.130, 0.170, 0.088)), 0.07);
        d = smin(d, ball(p, vec3(0.0, 0.965, 0.010), vec3(0.152, 0.110, 0.102)), 0.07);
        d = smin(d, cone(p, vec3(-0.135, 1.435, 0.018), vec3(0.135, 1.435, 0.018), 0.052, 0.052), 0.07);
        for s in [-1.0, 1.0] {
            d = smin(d, ball(p, vec3(s * 0.070, 1.355, -0.062), vec3(0.075, 0.056, 0.040)), 0.04); // chest
            d = smin(d, ball(p, vec3(s * 0.105, 1.29, 0.050), vec3(0.060, 0.130, 0.050)), 0.05); // back
            d = smin(d, ball(p, vec3(s * 0.072, 0.920, 0.055), vec3(0.080, 0.085, 0.072)), 0.04); // seat
            d = smin(d, cone(p, vec3(s * 0.025, 1.52, 0.018), vec3(s * 0.12, 1.452, 0.024), 0.030, 0.026), 0.05); // neck to shoulder
        }
        smin(d, cone(p, vec3(0.0, 1.44, 0.020), vec3(0.0, 1.59, 0.004), 0.056, 0.052), 0.04)
    }

    fn head(&self, p: Vec3) -> f32 {
        let mut d = ball(p, vec3(0.0, 1.690, 0.008), vec3(0.074, 0.092, 0.095));
        d = smin(d, ball(p, vec3(0.0, 1.625, -0.028), vec3(0.055, 0.068, 0.062)), 0.05); // face and jaw
        d = smin(d, ball(p, vec3(0.0, 1.583, -0.060), vec3(0.024, 0.018, 0.022)), 0.03); // chin
        d = smin(d, cone(p, vec3(0.0, 1.676, -0.086), vec3(0.0, 1.640, -0.102), 0.007, 0.012), 0.016); // nose
        d = smin(d, cone(p, vec3(-0.032, 1.693, -0.078), vec3(0.032, 1.693, -0.078), 0.010, 0.010), 0.016); // brow
        d = smin(d, ball(p, vec3(0.0, 1.609, -0.084), vec3(0.020, 0.008, 0.009)), 0.012); // mouth
        for s in [-1.0, 1.0] {
            d = smin(d, ball(p, vec3(s * 0.076, 1.660, 0.012), vec3(0.010, 0.030, 0.019)), 0.010); // ears
        }
        d
    }

    /// Distance and which surface is nearest.
    fn sample(&self, p: Vec3) -> (f32, Vec3) {
        let limbs = self.limbs(p);
        let trunk = self.trunk(p);
        let body = smin(limbs, trunk, 0.035);
        let head = self.head(p);
        let skin = smin(body, head, 0.03);
        let mut best = (skin, SKIN);
        let mut layer = |d: f32, c: Vec3| {
            if d < best.0 {
                best = (d, c);
            }
        };

        // short surf-cut hair, longer at the back, tousled by salt water
        let tousle = 0.0035 * ((p.x * 95.0).sin() * (p.y * 70.0 + 1.0).sin() * (p.z * 88.0).cos() + (p.x * 41.0 + p.z * 57.0).sin());
        let hair = ball(p, vec3(0.0, 1.700, 0.020), vec3(0.085, 0.096, 0.101)) - tousle;
        let hairline = 1.752 - (p.z + 0.080).max(0.0) * 1.05;
        layer(hair.max(hairline - p.y).max(p.z.min(0.0) * -0.35 - 0.045 + (1.70 - p.y) * 0.4), HAIR);

        // rash vest: torso and short sleeves
        let j = &self.j;
        let sleeve = (0..2).map(|k| (p - j[UPPER_ARM[k]]).dot((j[FOREARM[k]] - j[UPPER_ARM[k]]).normalize()) - 0.185).fold(f32::MAX, |a, d| if d.abs() < a.abs() { d } else { a });
        let sleeve = if p.y < 1.22 && p.x.abs() < 0.24 { -1.0 } else { sleeve }; // the cut is for arms only
        let vest = (body - 0.0055).max(1.0 - p.y).max(sleeve).max(p.y - 1.505 + p.z * 0.25);
        let trim = p.y > 1.488 - p.z * 0.25 || sleeve > -0.016;
        layer(vest, if trim { VEST_TRIM } else { VEST });

        // boardshorts: loose, to just above the knee
        let mut shorts = trunk - 0.015;
        for k in 0..2 {
            let s = [-1.0, 1.0][k];
            let hip = j[THIGH[k]];
            shorts = smin(shorts, cone(p, hip + vec3(s * 0.004, -0.02, 0.0), hip + vec3(s * 0.016, -0.36, 0.002), 0.106, 0.104), 0.03);
        }
        let shorts = shorts.max(p.y - 1.025).max(0.585 - p.y);
        let stripe = (p.x.abs() - 0.165).abs() < 0.007 && p.y < 0.93;
        layer(shorts, if stripe { VEST_TRIM } else { SHORTS });
        best
    }
}

/// `cell` is the mesh resolution in metres.
pub fn build(cell: f32) -> Skin {
    let shape = Shape { j: bind() };
    let (lo, hi) = (vec3(-0.88, -0.02, -0.24), vec3(0.88, 1.84, 0.20));
    let n = ((hi - lo) / cell).ceil().as_usizevec3() + 1;
    let at = |x: usize, y: usize, z: usize| lo + vec3(x as f32, y as f32, z as f32) * cell;
    let id = |x: usize, y: usize, z: usize| (z * n.y + y) * n.x + x;

    // Distances, skipping blocks that are clearly far from the surface.
    const B: usize = 6;
    let mut field = vec![1.0f32; n.x * n.y * n.z];
    for bz in (0..n.z).step_by(B) {
        for by in (0..n.y).step_by(B) {
            for bx in (0..n.x).step_by(B) {
                let c = at(bx, by, bz) + Vec3::splat(cell * (B - 1) as f32 * 0.5);
                let d = shape.sample(c).0;
                let far = d.abs() > cell * B as f32 * 1.6 + 0.02;
                for z in bz..(bz + B).min(n.z) {
                    for y in by..(by + B).min(n.y) {
                        for x in bx..(bx + B).min(n.x) {
                            field[id(x, y, z)] = if far { d } else { shape.sample(at(x, y, z)).0 };
                        }
                    }
                }
            }
        }
    }

    // Surface nets: one vertex per cell that the surface crosses.
    let mut vert = vec![u32::MAX; field.len()];
    let mut pos: Vec<Vec3> = vec![];
    for z in 0..n.z - 1 {
        for y in 0..n.y - 1 {
            for x in 0..n.x - 1 {
                let corner = |c: usize| (x + (c & 1), y + (c >> 1 & 1), z + (c >> 2));
                let val = |c: usize| {
                    let (a, b, d) = corner(c);
                    field[id(a, b, d)]
                };
                let inside = (0..8).filter(|&c| val(c) < 0.0).count();
                if inside == 0 || inside == 8 {
                    continue;
                }
                let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                for a in 0..8usize {
                    for bit in [1, 2, 4] {
                        let b = a | bit;
                        if b != a && (val(a) < 0.0) != (val(b) < 0.0) {
                            let t = val(a) / (val(a) - val(b));
                            let (p, q) = (corner(a), corner(b));
                            sum += at(p.0, p.1, p.2).lerp(at(q.0, q.1, q.2), t);
                            count += 1.0;
                        }
                    }
                }
                vert[id(x, y, z)] = pos.len() as u32;
                pos.push(sum / count);
            }
        }
    }
    let mut indices = vec![];
    for z in 1..n.z - 1 {
        for y in 1..n.y - 1 {
            for x in 1..n.x - 1 {
                let a = field[id(x, y, z)] < 0.0;
                let mut quad = |other: usize, c: [usize; 4]| {
                    if a != (field[other] < 0.0) {
                        let v = c.map(|i| vert[i]);
                        let v = if a { v } else { [v[3], v[2], v[1], v[0]] };
                        indices.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
                    }
                };
                quad(id(x + 1, y, z), [id(x, y - 1, z - 1), id(x, y, z - 1), id(x, y, z), id(x, y - 1, z)]);
                quad(id(x, y + 1, z), [id(x - 1, y, z - 1), id(x - 1, y, z), id(x, y, z), id(x, y, z - 1)]);
                quad(id(x, y, z + 1), [id(x - 1, y - 1, z), id(x, y - 1, z), id(x, y, z), id(x - 1, y, z)]);
            }
        }
    }

    let b = shape.j;
    let mut tail = [Vec3::ZERO; BONES]; // far end of each bone
    for i in 0..BONES {
        tail[i] = match i {
            PELVIS => b[PELVIS] - vec3(0.0, 0.08, 0.0),
            SPINE => b[CHEST],
            CHEST => b[NECK],
            NECK => b[HEAD],
            HEAD => b[HEAD] + vec3(0.0, 0.2, 0.0),
            7 | 10 => b[i] + vec3(0.0, -0.05, -0.17),
            13 | 16 => b[i] + (b[i] - b[i - 1]).normalize() * 0.16,
            _ => b[i + 1],
        };
    }
    let mut skin = Skin { positions: vec![], normals: vec![], colors: vec![], joints: vec![], weights: vec![], indices };
    for p in pos {
        let e = 0.003;
        let g = |d: Vec3| shape.sample(p + d).0 - shape.sample(p - d).0;
        let normal = vec3(g(Vec3::X * e), g(Vec3::Y * e), g(Vec3::Z * e)).normalize_or(Vec3::Y);
        let c = shape.sample(p).1;
        skin.positions.push(p.into());
        skin.normals.push(normal.into());
        skin.colors.push([c.x, c.y, c.z, 1.0]);

        let dist: [f32; BONES] = std::array::from_fn(|i| cone(p, b[i], tail[i], 0.0, 0.0));
        let near = (0..BONES).min_by(|&a, &b| dist[a].total_cmp(&dist[b])).unwrap();
        // blend only between the nearest bone and its direct neighbours
        let mut w: Vec<(usize, f32)> = (0..BONES)
            .filter(|&i| i == near || PARENT[i] == near || PARENT[near] == i)
            .map(|i| (i, (-((dist[i] - dist[near]) / 0.022).powi(2)).exp()))
            .collect();
        w.sort_by(|a, b| b.1.total_cmp(&a.1));
        w.resize(4, (0, 0.0));
        let sum: f32 = w.iter().map(|x| x.1).sum();
        skin.joints.push(std::array::from_fn(|i| w[i].0 as u16));
        skin.weights.push(std::array::from_fn(|i| w[i].1 / sum));
    }
    skin
}

#[cfg(test)]
mod tests {
    /// One closed, outward-facing surface of about the right volume for an adult.
    #[test]
    fn skin_is_closed() {
        let t = std::time::Instant::now();
        let s = super::build(0.012);
        let mut edges = std::collections::HashMap::new();
        for t in s.indices.chunks(3) {
            assert!(t.iter().all(|&i| (i as usize) < s.positions.len()));
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges.entry((a, b)).or_insert(0) += 1;
                *edges.entry((b, a)).or_insert(0) -= 1;
            }
        }
        let volume: f32 = s.indices.chunks(3).map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| glam::Vec3::from(s.positions[i as usize]));
            a.dot(b.cross(c)) / 6.0
        }).sum();
        println!("{} vertices, {} triangles, {:.0} litres, {:?}", s.positions.len(), s.indices.len() / 3, volume * 1000.0, t.elapsed());
        assert!(edges.values().all(|&n| n == 0), "surface has holes");
        assert!((0.055..0.095).contains(&volume), "volume {volume}");
    }
}
