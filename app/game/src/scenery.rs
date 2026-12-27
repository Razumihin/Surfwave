//! What Blender made for the coast (`scenery/`): models and pictures, and the shade they throw.
use crate::{noise, place::Place};
use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor, ImageType},
    math::ops,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::sync::LazyLock;

/// Corners are place, normal and uv.
pub struct Model {
    name: String,
    pub v: Vec<[f32; 8]>,
    pub ix: Vec<u32>,
}

/// As written by `write_models` in `scenery/kit.py`.
fn read(mut rest: &[u8]) -> Vec<Model> {
    let mut take = |n: u32| rest.split_off(..n as usize).expect("models cut short");
    let int = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let float = |b: &[u8]| f32::from_bits(int(b));
    let count = int(take(4));
    (0..count)
        .map(|_| {
            let (name, v, ix) = (int(take(4)), int(take(4)), int(take(4)));
            Model {
                name: String::from_utf8_lossy(take(name)).into_owned(),
                v: take(v * 32).chunks_exact(32).map(|c| std::array::from_fn(|k| float(&c[k * 4..]))).collect(),
                ix: take(ix * 4).chunks_exact(4).map(int).collect(),
            }
        })
        .collect()
}
static MODELS: LazyLock<Vec<Model>> = LazyLock::new(|| [read(include_bytes!("../assets/buildings.bin")), read(include_bytes!("../assets/rocks.bin"))].into_iter().flatten().collect());

/// The models of this name, in the order they were made.
pub fn models(name: &str) -> Vec<&'static Model> {
    MODELS.iter().filter(|m| m.name == name).collect()
}

/// A picture with its smaller copies, so that it stays calm in the distance. `layers` are stacked in it.
/// `cut`: its alpha is an outline, which is kept from thinning out. `plain`: numbers, not colours.
pub fn picture(name: &str, layers: usize, cut: bool, plain: bool) -> Image {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(name);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let im = Image::from_buffer(&bytes, ImageType::Extension("png"), CompressedImageFormats::NONE, !plain, ImageSampler::Default, RenderAssetUsages::RENDER_WORLD).unwrap();
    let (w, h) = (im.width() as usize, im.height() as usize / layers);
    let data = im.data.unwrap();
    let light: Vec<f32> = (0..256).map(|i| if plain { i as f32 } else { ops::powf(i as f32 / 255.0, 2.2) * 4095.0 }).collect();
    let dark: Vec<u8> = (0..4096).map(|i| if plain { i.min(255) as u8 } else { (ops::powf(i as f32 / 4095.0, 1.0 / 2.2) * 255.0 + 0.5) as u8 }).collect();
    let levels = (w.min(h).ilog2() + 1).min(if layers > 1 { 11 } else { 7 });
    let mut all = Vec::with_capacity(data.len() * 4 / 3 + 64);
    for layer in data.chunks_exact(w * h * 4) {
        all.extend_from_slice(layer);
        let (mut w, mut h, mut last) = (w, h, layer.to_vec());
        for _ in 1..levels {
            let (nw, nh) = (w / 2, h / 2);
            let mut next = vec![0u8; nw * nh * 4];
            for (k, o) in next.chunks_exact_mut(4).enumerate() {
                let i = (k / nw * 2 * w + k % nw * 2) * 4;
                let q = [i, i + 4, i + w * 4, i + w * 4 + 4];
                let a = q.map(|i| last[i + 3] as f32);
                let sum = a[0] + a[1] + a[2] + a[3];
                for c in 0..3 {
                    // clear parts do not count towards the colour
                    let v: f32 = (0..4).map(|j| light[last[q[j] + c] as usize] * if cut { a[j] + 0.5 } else { 1.0 }).sum();
                    o[c] = dark[(v / if cut { sum + 2.0 } else { 4.0 } + 0.5) as usize];
                }
                o[3] = (sum / 4.0 * if cut { 1.10 } else { 1.0 }).min(255.0) as u8;
            }
            all.extend_from_slice(&next);
            (w, h, last) = (nw, nh, next);
        }
    }
    let size = Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: layers as u32 };
    let mut im = Image::new_uninit(size, TextureDimension::D2, if plain { TextureFormat::Rgba8Unorm } else { TextureFormat::Rgba8UnormSrgb }, RenderAssetUsages::RENDER_WORLD);
    im.texture_descriptor.mip_level_count = levels;
    im.data = Some(all);
    im.sampler = sampler(if layers > 1 { ImageAddressMode::Repeat } else { ImageAddressMode::ClampToEdge }, if cut { 1 } else { 4 });
    im
}
fn sampler(edge: ImageAddressMode, anisotropy_clamp: u16) -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: edge,
        address_mode_v: edge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp,
        ..default()
    })
}

/// Sun and open sky reaching the ground near the water, on a grid of (metres inland, z). The sun
/// never moves, so what stands on the ground is worked out once, here.
pub struct Shade {
    cells: Vec<[f32; 2]>,
    sun: Vec3,
}
impl Shade {
    /// Same in land.wesl.
    const START: Vec2 = vec2(-12.0, -1200.0);
    const CELL: f32 = 0.625;
    const SIZE: UVec2 = uvec2(768, 4160);

    pub fn new(place: &Place) -> Self {
        Self { cells: vec![[1.0; 2]; (Self::SIZE.x * Self::SIZE.y) as usize], sun: place.light.sun.normalize() }
    }
    fn on_grid(place: &Place, p: Vec3) -> Vec2 {
        (vec2(p.x - place.shore(p.z), p.z) - Self::START) / Self::CELL
    }
    fn within(lo: Vec2, hi: Vec2) -> impl Iterator<Item = (Vec2, usize)> {
        let (a, b) = (lo.floor().max(Vec2::ZERO).as_uvec2(), (hi.ceil().max(Vec2::ZERO)).as_uvec2().min(Self::SIZE));
        (a.y..b.y).flat_map(move |y| (a.x..b.x).map(move |x| (vec2(x as f32 + 0.5, y as f32 + 0.5), (y * Self::SIZE.x + x) as usize)))
    }
    /// A round thing `up` metres over `foot`: `r` its radius, `thick` the share of light it takes.
    pub fn round(&mut self, place: &Place, foot: Vec3, up: f32, r: f32, thick: f32) {
        let flat = vec2(self.sun.x, self.sun.z);
        let (dir, long) = (flat.normalize_or_zero(), 1.0 / self.sun.y);
        for (which, at, long, r, thick) in [(0, foot - vec3(flat.x, 0.0, flat.y) / self.sun.y * up, long, r, thick), (1, foot, 1.0, r * 1.1, thick * 0.6)] {
            let (c, r) = (Self::on_grid(place, at), r / Self::CELL);
            for (q, k) in Self::within(c - r * long, c + r * long) {
                let d = q - c;
                let far = vec2(d.dot(dir) / long, d.perp_dot(dir)).length() / r;
                if far < 1.0 {
                    self.cells[k][which] *= 1.0 - thick * (1.0 - far * far);
                }
            }
        }
    }
    /// A building: the exact outline of its shadow, and a soft dark rim where it stands.
    pub fn solid(&mut self, place: &Place, m: &Model, at: &Mat4) {
        let foot = at.w_axis.y;
        for (which, sun, blur) in [(0, self.sun, 1), (1, Vec3::Y, 3)] {
            let p: Vec<Vec2> = m.v.iter().map(|v| {
                let q = at.transform_point3(vec3(v[0], v[1], v[2]));
                Self::on_grid(place, q - sun / sun.y * (q.y - foot).max(0.0))
            }).collect();
            let pad = Vec2::splat(blur as f32 * 2.0 + 1.0);
            let lo = (p.iter().copied().reduce(Vec2::min).unwrap() - pad).floor();
            let hi = (p.iter().copied().reduce(Vec2::max).unwrap() + pad).ceil();
            let (w, h) = ((hi.x - lo.x) as usize, (hi.y - lo.y) as usize);
            let mut mask = vec![0.0f32; w * h];
            for t in m.ix.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| p[t[k] as usize] - lo);
                let area = (b - a).perp_dot(c - a);
                if area.abs() < 1e-4 {
                    continue;
                }
                let (from, to) = (a.min(b).min(c).floor(), a.max(b).max(c).ceil());
                for y in from.y as usize..(to.y as usize).min(h) {
                    for x in from.x as usize..(to.x as usize).min(w) {
                        let q = vec2(x as f32 + 0.5, y as f32 + 0.5);
                        if [(a, b), (b, c), (c, a)].iter().all(|(u, v)| (*v - *u).perp_dot(q - *u) * area.signum() >= -0.2) {
                            mask[y * w + x] = 1.0;
                        }
                    }
                }
            }
            for step in [1, w, 1, w] {
                let old = mask.clone();
                for (k, m) in mask.iter_mut().enumerate() {
                    let n = blur as usize;
                    *m = (0..=2 * n).map(|j| (k + j * step).checked_sub(n * step).and_then(|i| old.get(i)).copied().unwrap_or(0.0)).sum::<f32>() / (2 * n + 1) as f32;
                }
            }
            for (q, k) in Self::within(lo, hi) {
                let d = q - lo;
                self.cells[k][which] *= 1.0 - mask[d.y as usize * w + d.x as usize] * if which == 0 { 1.0 } else { 0.75 };
            }
        }
    }
    pub fn image(self) -> Image {
        let data = self.cells.iter().flatten().map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8).collect();
        let size = Extent3d { width: Self::SIZE.x, height: Self::SIZE.y, depth_or_array_layers: 1 };
        let mut im = Image::new(size, TextureDimension::D2, data, TextureFormat::Rg8Unorm, RenderAssetUsages::RENDER_WORLD);
        im.sampler = sampler(ImageAddressMode::ClampToEdge, 1);
        im
    }
}

/// -0.5..0.5, slowly changing along the shore.
pub fn along(z: f32, size: f32, seed: u32) -> f32 {
    noise::fbm(vec2(z / size, 2.0), 0, 3, seed)
}
