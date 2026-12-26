//! Small tileable noise generators for textures and terrain.
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

fn hash(x: i32, y: i32, s: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ s.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}
fn unit(h: u32) -> f32 {
    h as f32 / u32::MAX as f32
}

/// Gradient noise, about -0.7..0.7. `tile` is the period in cells (0 = none).
pub fn gradient(p: Vec2, tile: i32, seed: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let g = |dx: i32, dy: i32| {
        let (mut x, mut y) = (i.x as i32 + dx, i.y as i32 + dy);
        if tile > 0 {
            (x, y) = (x.rem_euclid(tile), y.rem_euclid(tile));
        }
        Vec2::from_angle(unit(hash(x, y, seed)) * std::f32::consts::TAU).dot(f - vec2(dx as f32, dy as f32))
    };
    let a = g(0, 0).lerp(g(1, 0), u.x);
    a.lerp(g(0, 1).lerp(g(1, 1), u.x), u.y)
}

pub fn fbm(p: Vec2, tile: i32, octaves: i32, seed: u32) -> f32 {
    (0..octaves).map(|o| gradient(p * (1 << o) as f32, tile << o, seed + o as u32) * 0.5f32.powi(o)).sum()
}

/// Sharp-crested fbm for volcanic ridges, about 0..1.
pub fn ridged(p: Vec2, octaves: i32, seed: u32) -> f32 {
    let (mut sum, mut weight) = (0.0, 1.0);
    for o in 0..octaves {
        let v = 1.0 - (gradient(p * (1 << o) as f32, 0, seed + o as u32) * 1.6).abs().min(1.0);
        let v = v * v * weight;
        weight = (v * 1.6).clamp(0.0, 1.0);
        sum += v * 0.5f32.powi(o);
    }
    sum * 0.55
}

fn cellular(p: Vec2, tile: i32, seed: u32) -> f32 {
    let i = p.floor();
    let mut d = 9.0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (x, y) = (i.x as i32 + dx, i.y as i32 + dy);
            let h = hash(x.rem_euclid(tile), y.rem_euclid(tile), seed);
            let c = vec2(x as f32 + unit(h), y as f32 + unit(hash(h as i32, 1, seed)));
            d = d.min(c.distance(p));
        }
    }
    d.min(1.0)
}

/// f32 in 0..=1 to IEEE half. 8 bits is too coarse for slopes: it shows as contour rings.
fn half(v: f32) -> u16 {
    let b = v.to_bits();
    let e = (b >> 23) as i32 - 112;
    if e <= 0 { 0 } else { ((e as u32) << 10 | (b >> 13 & 0x3FF)) as u16 }
}

/// RGBA: soft fbm, foam cells, ripple slope x, ripple slope z. Tiles, with mipmaps.
pub fn texture() -> Image {
    const S: usize = 512;
    let at = |x: usize, y: usize, c: f32| vec2(x as f32, y as f32) / S as f32 * c;
    let ripple: Vec<f32> = (0..S * S).map(|k| fbm(at(k % S, k / S, 6.0), 6, 5, 40)).collect();
    let mut level: Vec<[f32; 4]> = (0..S * S)
        .map(|k| {
            let (x, y) = (k % S, k / S);
            let r = |dx: usize, dy: usize| ripple[(y + dy) % S * S + (x + dx) % S];
            let cells: f32 = (0..3).map(|o| cellular(at(x, y, 14.0) * (1 << o) as f32, 14 << o, 9 + o) * 0.5f32.powi(o as i32)).sum();
            [
                0.5 + 0.62 * fbm(at(x, y, 4.0), 4, 6, 1),
                (cells * 0.72).min(1.0),
                0.5 + (r(1, 0) - r(S - 1, 0)) * 9.0,
                0.5 + (r(0, 1) - r(0, S - 1)) * 9.0,
            ]
        })
        .collect();
    let mut bytes = vec![];
    let (mut s, mut mips) = (S, 0);
    loop {
        bytes.extend(level.iter().flatten().flat_map(|&v| half(v.clamp(0.0, 1.0)).to_le_bytes()));
        mips += 1;
        if s == 1 {
            break;
        }
        let h = s / 2;
        level = (0..h * h)
            .map(|k| {
                let (x, y) = (k % h * 2, k / h * 2);
                std::array::from_fn(|c| [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(a, b)| level[(y + b) * s + x + a][c]).sum::<f32>() / 4.0)
            })
            .collect();
        s = h;
    }
    let size = Extent3d { width: S as u32, height: S as u32, depth_or_array_layers: 1 };
    let mut im = Image::new_uninit(size, TextureDimension::D2, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    im.texture_descriptor.mip_level_count = mips;
    im.data = Some(bytes);
    im.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    im
}
