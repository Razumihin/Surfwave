//! The surfers' skeletons and actions, read from the files Blender exports (`people/` builds them).
//!
//! Everything is kept as turns away from the bind pose: `turn[i]` rotates bone `i` relative to its
//! parent, in axes that line up with the world when the surfer stands in the bind pose. That makes
//! poses easy to blend, add and correct whatever way the bones happen to point in Blender.
use glam::{Quat, Vec3};
use serde_json::Value;
use std::collections::HashMap;

/// Who can be chosen to surf; each is `<name>.glb` in the game's assets.
pub const PEOPLE: [&str; 2] = ["man", "woman"];

/// A pose: where the hips are (board space) and how every bone is turned.
#[derive(Clone, Debug)]
pub struct Frame {
    pub hips: Vec3,
    pub turn: Vec<Quat>,
}

impl Frame {
    pub fn mix(&self, to: &Frame, t: f32) -> Frame {
        Frame { hips: self.hips.lerp(to.hips, t), turn: self.turn.iter().zip(&to.turn).map(|(a, b)| a.slerp(*b, t)).collect() }
    }
    /// Lay the change from `a` to `b` on top of this pose.
    pub fn add(&mut self, a: &Frame, b: &Frame, amount: f32) {
        self.add_parts(a, b, amount, |_| 1.0);
    }
    /// The same with only a `share` of it for each bone, by its place in the rig.
    pub fn add_parts(&mut self, a: &Frame, b: &Frame, amount: f32, share: impl Fn(usize) -> f32) {
        self.hips += (b.hips - a.hips) * amount;
        for (i, (q, (a, b))) in self.turn.iter_mut().zip(a.turn.iter().zip(&b.turn)).enumerate() {
            *q *= Quat::IDENTITY.slerp(a.inverse() * *b, amount * share(i));
        }
    }
}

/// An action, one frame every 1/30 s.
pub struct Clip(Vec<Frame>);

impl Clip {
    /// The pose at a place in the action, 0 = first frame, 1 = last.
    pub fn at(&self, place: f32) -> Frame {
        let x = place.clamp(0.0, 1.0) * (self.0.len() - 1) as f32;
        let i = (x as usize).min(self.0.len().saturating_sub(2));
        self.0[i].mix(&self.0[(i + 1).min(self.0.len() - 1)], x - i as f32)
    }
    /// Playing round and round: `turns` counts whole passes.
    pub fn round(&self, turns: f32) -> Frame {
        self.at(turns.rem_euclid(1.0))
    }
    pub fn seconds(&self) -> f32 {
        (self.0.len() - 1) as f32 / FPS
    }
}

const FPS: f32 = 30.0;

pub struct Rig {
    pub names: Vec<String>,
    /// Parents come before children; the pelvis is its own parent.
    pub parent: Vec<usize>,
    /// Bind pose, in the surfer's space.
    pub pos: Vec<Vec3>,
    pub rot: Vec<Quat>,
    clips: HashMap<String, Clip>,
}

impl Rig {
    pub fn bone(&self, name: &str) -> usize {
        self.names.iter().position(|n| n == name).unwrap_or_else(|| panic!("the surfer has no bone {name}"))
    }
    pub fn clip(&self, name: &str) -> &Clip {
        self.clips.get(name).unwrap_or_else(|| panic!("the surfer has no action {name}"))
    }

    pub fn of(who: usize) -> Rig {
        let file = format!("{}/../game/assets/{}.glb", env!("CARGO_MANIFEST_DIR"), PEOPLE[who]);
        Rig::load(&std::fs::read(&file).unwrap_or_else(|e| panic!("{file}: {e}")))
    }

    fn load(glb: &[u8]) -> Rig {
        let word = |i: usize| u32::from_le_bytes(glb[i..i + 4].try_into().unwrap()) as usize;
        let text = word(12);
        let doc: Value = serde_json::from_slice(&glb[20..20 + text]).expect("surfer: bad header");
        let bin = &glb[28 + text..];
        let int = |v: &Value| v.as_u64().unwrap_or(0) as usize;
        let floats = |accessor: usize| -> Vec<f32> {
            let a = &doc["accessors"][accessor];
            let view = &doc["bufferViews"][int(&a["bufferView"])];
            let from = int(&view["byteOffset"]) + int(&a["byteOffset"]);
            let width = match a["type"].as_str() {
                Some("VEC3") => 3,
                Some("VEC4") => 4,
                _ => 1,
            };
            bin[from..from + int(&a["count"]) * width * 4].chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect()
        };
        let nums = |v: &Value| -> Vec<f32> { v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect()).unwrap_or_default() };

        // skeleton, parents first
        let nodes = doc["nodes"].as_array().expect("surfer: no nodes");
        let joints: Vec<usize> = doc["skins"][0]["joints"].as_array().expect("surfer: no skin").iter().map(int).collect();
        let local = |n: usize| {
            let (t, r) = (nums(&nodes[n]["translation"]), nums(&nodes[n]["rotation"]));
            (if t.len() == 3 { Vec3::from_slice(&t) } else { Vec3::ZERO }, if r.len() == 4 { Quat::from_slice(&r).normalize() } else { Quat::IDENTITY })
        };
        let mut rig = Rig { names: vec![], parent: vec![], pos: vec![], rot: vec![], clips: HashMap::new() };
        let mut slot = HashMap::new();
        let mut open: Vec<(usize, usize)> = joints.iter().filter(|j| nodes[**j]["name"] == "pelvis").map(|j| (*j, 0)).collect();
        while let Some((n, up)) = open.pop() {
            let i = rig.names.len();
            let (t, r) = local(n);
            let (pos, rot) = if i == 0 { (t, r) } else { (rig.pos[up] + rig.rot[up] * t, rig.rot[up] * r) };
            rig.names.push(nodes[n]["name"].as_str().unwrap_or("").into());
            rig.parent.push(up);
            rig.pos.push(pos);
            rig.rot.push(rot);
            slot.insert(n, i);
            open.extend(nodes[n]["children"].as_array().into_iter().flatten().map(int).filter(|c| joints.contains(c)).map(|c| (c, i)));
        }

        for a in doc["animations"].as_array().into_iter().flatten() {
            let mut tracks = vec![];
            let mut end = 0f32;
            for c in a["channels"].as_array().into_iter().flatten() {
                let Some(&i) = slot.get(&int(&c["target"]["node"])) else { continue };
                let s = &a["samplers"][int(&c["sampler"])];
                let times = floats(int(&s["input"]));
                end = end.max(*times.last().unwrap_or(&0.0));
                tracks.push((i, c["target"]["path"].as_str().unwrap_or("").to_owned(), times, floats(int(&s["output"]))));
            }
            let start = tracks.iter().filter_map(|t| t.2.first()).fold(f32::MAX, |a, b| a.min(*b));
            let count = ((end - start) * FPS).round() as usize + 1;
            let frames = (0..count).map(|k| {
                let t = start + k as f32 / FPS;
                let mut f = Frame { hips: rig.pos[0], turn: vec![Quat::IDENTITY; rig.names.len()] };
                for (i, path, times, values) in &tracks {
                    let n = times.partition_point(|x| *x <= t).clamp(1, times.len().max(2) - 1);
                    let (a, b) = (n - 1, n.min(times.len() - 1));
                    let u = if b > a { ((t - times[a]) / (times[b] - times[a])).clamp(0.0, 1.0) } else { 0.0 };
                    if path == "rotation" {
                        let q = |k: usize| Quat::from_slice(&values[k * 4..k * 4 + 4]).normalize();
                        // from the bone's own axes to world-aligned ones
                        let up = if *i == 0 { Quat::IDENTITY } else { rig.rot[rig.parent[*i]] };
                        f.turn[*i] = (up * q(a).slerp(q(b), u) * rig.rot[*i].inverse()).normalize();
                    } else if path == "translation" && *i == 0 {
                        f.hips = Vec3::from_slice(&values[a * 3..a * 3 + 3]).lerp(Vec3::from_slice(&values[b * 3..b * 3 + 3]), u);
                    }
                }
                f
            });
            let clip = Clip(frames.collect());
            rig.clips.insert(a["name"].as_str().unwrap_or("").into(), clip);
        }
        rig
    }
}
