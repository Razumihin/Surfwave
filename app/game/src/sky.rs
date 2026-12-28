//! The sky: what the graphics card works out for it, and when.
//!
//! The dome (skydome.wesl) marches through the clouds afresh for every point of the screen. It can afford to
//! because everything that stays the same at a place is worked out once: the bodies of the clouds
//! (cumulus.rs), the light inside them and the clear sky. The sun stands still (it is baked into the land),
//! and the wind carries the clouds along whole, light and all.
//!
//! The water mirrors a smaller picture of the sky. One is painted every `STEP` seconds, a strip per frame,
//! while the two before it are on show (`sky` in sky.wesl).
use crate::{Session, cumulus::{self, ALONG, UP}, noise, place::PLACES};
use bevy::{
    asset::RenderAssetUsages,
    core_pipeline::schedule::camera_driver,
    image::{CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor, ImageType},
    pbr::DistanceFog,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        diagnostic::RecordDiagnostics,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{sampler, texture_2d, texture_3d, texture_storage_2d, texture_storage_3d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, RenderGraph, RenderQueue},
        texture::GpuImage,
    },
};

/// Side of the mirrored picture, and how many times it halves.
const SIZE: u32 = 768;
const MIPS: u32 = 8;
/// As in clouds.wesl.
const STEP: f32 = 3.0;
const KEPT: u32 = 3;
/// Side of a group of pixels in skymap.wesl.
const GROUP: u32 = 8;
const BILLOWS: u32 = 128;
const BILLOW_MIPS: u32 = 3;
/// Side of the picture of the clear sky.
const FAIR: u32 = 512;

/// The mirrored picture, and what the sky is made of.
#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
pub struct Sky {
    pub map: Handle<Image>,
    pub noise: Handle<Image>,
    pub billows: Handle<Image>,
    /// Bodies of the clouds: scattered ones, and the sheet of a grey day.
    pub bodies: [Handle<Image>; 2],
    /// Light inside the clouds of this place.
    pub inner: Handle<Image>,
    pub fair: Handle<Image>,
    pub streaks: Handle<Image>,
}
impl Sky {
    pub fn bodies_at(&self, place: usize) -> &Handle<Image> {
        &self.bodies[(PLACES[place].light.overcast > 0.2) as usize]
    }
}

/// What to paint.
#[derive(Resource, Clone, Default, ExtractResource)]
#[extract_app(RenderApp)]
struct Weather {
    /// Seconds the clouds have drifted since we came to this place.
    clock: f32,
    place: usize,
}

#[derive(ShaderType, Clone, Default)]
struct Job {
    sun: Vec4,
    air: Vec4,
}

pub struct SkyPlugin;
impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Weather>()
            .add_plugins((ExtractResourcePlugin::<Sky>::default(), ExtractResourcePlugin::<Weather>::default()))
            .add_systems(PreStartup, setup)
            .add_systems(Update, drift.after(crate::advance));
        app.sub_app_mut(RenderApp).init_resource::<Painted>().add_systems(RenderStartup, prepare).add_systems(RenderGraph, paint.before(camera_driver));
    }
}

fn block(size: [u32; 3], format: TextureFormat) -> Image {
    let mut im = Image::new_uninit(Extent3d { width: size[0], height: size[1], depth_or_array_layers: size[2] }, TextureDimension::D3, format, RenderAssetUsages::RENDER_WORLD);
    im.sampler = smooth(ImageAddressMode::Repeat);
    im
}
fn smooth(edge: ImageAddressMode) -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor { mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear, mipmap_filter: ImageFilterMode::Linear, address_mode_u: edge, address_mode_v: edge, address_mode_w: edge, ..default() })
}

/// A grey picture with its smaller copies.
fn grey(name: &str) -> Image {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(name);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut im = Image::from_buffer(&bytes, ImageType::Extension("png"), CompressedImageFormats::NONE, false, ImageSampler::Default, RenderAssetUsages::RENDER_WORLD).unwrap();
    let mut side = im.width() as usize;
    // it comes with four equal channels, of which one will do
    let data = im.data.take().unwrap();
    let mut all: Vec<u8> = data.iter().step_by(data.len() / (side * side)).copied().collect();
    im.texture_descriptor.format = TextureFormat::R8Unorm;
    let (mut last, mut mips) = (0, 1);
    while side > 1 {
        let half = side / 2;
        let next: Vec<u8> = (0..half * half).map(|k| {
            let i = last + k / half * 2 * side + k % half * 2;
            ((all[i] as u32 + all[i + 1] as u32 + all[i + side] as u32 + all[i + side + 1] as u32 + 2) / 4) as u8
        }).collect();
        last = all.len();
        all.extend(next);
        (side, mips) = (half, mips + 1);
    }
    im.data = Some(all);
    im.texture_descriptor.mip_level_count = mips;
    im.sampler = smooth(ImageAddressMode::Repeat);
    im
}

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let drawn = TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING;
    let flat = |side, layers, mips| {
        let mut im = Image::new_uninit(Extent3d { width: side, height: side, depth_or_array_layers: layers }, TextureDimension::D2, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
        im.texture_descriptor.usage = drawn;
        im.texture_descriptor.mip_level_count = mips;
        im.sampler = smooth(ImageAddressMode::ClampToEdge);
        im
    };
    let mut map = flat(SIZE, KEPT, MIPS);
    map.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    let [mut billows, mut inner] = [block([BILLOWS; 3], TextureFormat::Rgba8Unorm), block([ALONG as u32 / 2, UP as u32, ALONG as u32 / 2], TextureFormat::Rgba8Unorm)];
    billows.texture_descriptor.usage = drawn;
    billows.texture_descriptor.mip_level_count = BILLOW_MIPS;
    inner.texture_descriptor.usage = drawn;
    let (noise, streaks, bodies) = std::thread::scope(|sc| {
        let (noise, streaks) = (sc.spawn(noise::texture), sc.spawn(|| grey("cirrus.png")));
        let bodies = [false, true].map(|sheet| {
            sc.spawn(move || {
                let mut im = block([ALONG as u32, UP as u32, ALONG as u32], TextureFormat::R8Unorm);
                im.data = Some(cumulus::grow(sheet));
                im
            })
        });
        (noise.join().unwrap(), streaks.join().unwrap(), bodies.map(|b| b.join().unwrap()))
    });
    commands.insert_resource(Sky { map: images.add(map), noise: images.add(noise), billows: images.add(billows), bodies: bodies.map(|b| images.add(b)), inner: images.add(inner), fair: images.add(flat(FAIR, 1, 1)), streaks: images.add(streaks) });
}

/// The shaders read the time off the fog, as they do the rest of the light (see sky.wesl).
fn drift(s: Res<Session>, time: Res<Time>, mut w: ResMut<Weather>, mut fog: Single<&mut DistanceFog, With<Camera3d>>) {
    if w.place != s.place {
        *w = Weather { clock: 0.0, place: s.place };
    } else if !s.paused {
        w.clock += (time.delta_secs() * s.pace * s.surf.rate as f32).min(0.5 * STEP);
    }
    fog.directional_light_exponent = w.clock;
}

type Brush = (BindGroupLayoutDescriptor, CachedComputePipelineId);
#[derive(Resource)]
struct Brushes {
    paint: Brush,
    shrink: Brush,
    carve: Brush,
    shine: Brush,
    clear: Brush,
}

fn prepare(mut commands: Commands, assets: Res<AssetServer>, cache: Res<PipelineCache>) {
    let shader = assets.load("shaders/skymap.wesl");
    let brush = |name: &'static str, entries: &[BindGroupLayoutEntry]| {
        let layout = BindGroupLayoutDescriptor::new(name, entries);
        let id = cache.queue_compute_pipeline(ComputePipelineDescriptor { label: Some(name.into()), layout: vec![layout.clone()], shader: shader.clone(), entry_point: Some(name.into()), ..default() });
        (layout, id)
    };
    let float = TextureSampleType::Float { filterable: true };
    let filter = SamplerBindingType::Filtering;
    let out = || texture_storage_2d(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly);
    let carved = || texture_storage_3d(TextureFormat::Rgba8Unorm, StorageTextureAccess::WriteOnly);
    let job = || uniform_buffer::<Job>(false);
    let on = ShaderStages::COMPUTE;
    commands.insert_resource(Brushes {
        paint: brush("paint", &BindGroupLayoutEntries::with_indices(on, ((0, job()), (2, sampler(filter)), (3, texture_3d(float)), (4, out()), (7, texture_3d(float)), (8, texture_3d(float)), (9, texture_2d(float)), (10, texture_2d(float)), (11, sampler(filter))))),
        shrink: brush("shrink", &BindGroupLayoutEntries::with_indices(on, ((4, out()), (6, texture_2d(float))))),
        carve: brush("carve", &BindGroupLayoutEntries::with_indices(on, ((5, carved()),))),
        shine: brush("shine", &BindGroupLayoutEntries::with_indices(on, ((0, job()), (2, sampler(filter)), (5, carved()), (7, texture_3d(float))))),
        clear: brush("clear", &BindGroupLayoutEntries::with_indices(on, ((0, job()), (4, out())))),
    });
}

/// How far the pictures have come.
#[derive(Resource, Default)]
struct Painted {
    carved: bool,
    /// The place whose light and clear sky are worked out.
    lit: Option<usize>,
    /// Place and number of the finished picture in each layer.
    done: [Option<(usize, u32)>; KEPT as usize],
    /// The one in progress, and its rows of groups so far.
    begun: Option<((usize, u32), u32)>,
}

/// The rows of groups to paint now, as (picture, first, end): whatever is on show but missing, and the next one's share.
fn todo(p: &mut Painted, place: usize, clock: f32) -> Vec<(u32, u32, u32)> {
    const ROWS: u32 = SIZE / GROUP;
    let t = clock / STEP;
    let k = t as u32;
    let mut jobs = vec![];
    for (n, upto) in [(k, ROWS), (k + 1, ROWS), (k + 2, (t.fract() * ROWS as f32).ceil() as u32)] {
        let (slot, what) = ((n % KEPT) as usize, (place, n));
        if p.done[slot] == Some(what) {
            continue;
        }
        let from = p.begun.filter(|b| b.0 == what).map_or(0, |b| b.1);
        if upto > from {
            jobs.push((n, from, upto));
            p.done[slot] = (upto == ROWS).then_some(what);
            p.begun = (upto < ROWS).then_some((what, upto));
        }
    }
    jobs
}

#[expect(clippy::too_many_arguments, reason = "all of it is needed to paint")]
fn paint(mut ctx: RenderContext, mut painted: ResMut<Painted>, sky: Option<Res<Sky>>, w: Res<Weather>, images: Res<RenderAssets<GpuImage>>, brushes: Option<Res<Brushes>>, cache: Res<PipelineCache>, device: Res<RenderDevice>, queue: Res<RenderQueue>) {
    let (Some(sky), Some(b)) = (sky, brushes) else { return };
    let image = |h: &Handle<Image>| images.get(h);
    let (Some(map), Some(billows), Some(bodies), Some(inner), Some(fair), Some(streaks)) = (image(&sky.map), image(&sky.billows), image(sky.bodies_at(w.place)), image(&sky.inner), image(&sky.fair), image(&sky.streaks)) else { return };
    let get = |b: &Brush| cache.get_compute_pipeline(b.1);
    let (Some(painter), Some(shrinker), Some(carver), Some(shiner), Some(clearer)) = (get(&b.paint), get(&b.shrink), get(&b.carve), get(&b.shine), get(&b.clear)) else { return };
    let jobs = todo(&mut painted, w.place, w.clock);
    if jobs.is_empty() {
        return;
    }
    let view = |layer: u32, mip: u32| {
        map.texture.create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2), base_array_layer: layer, array_layer_count: Some(1), base_mip_level: mip, mip_level_count: Some(1), ..default() })
    };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(ctx.command_encoder(), "sky");
    {
        let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("sky"), timestamp_writes: None });
        if !std::mem::replace(&mut painted.carved, true) {
            pass.set_pipeline(carver);
            for mip in 0..BILLOW_MIPS {
                let view = billows.texture.create_view(&TextureViewDescriptor { base_mip_level: mip, mip_level_count: Some(1), ..default() });
                let group = device.create_bind_group("carve", &cache.get_bind_group_layout(&b.carve.0), &BindGroupEntries::with_indices(((5, &view),)));
                pass.set_bind_group(0, &group, &[]);
                let side = (BILLOWS >> mip) / 4;
                pass.dispatch_workgroups(side, side, side);
            }
        }
        let l = &PLACES[w.place].light;
        let order = |time: f32, row: u32| {
            let mut job = UniformBuffer::from(Job { sun: l.sun.normalize().extend(l.overcast), air: vec4(l.haziness, l.strength, time, row as f32) });
            job.write_buffer(&device, &queue);
            job
        };
        if painted.lit.replace(w.place) != Some(w.place) {
            let job = order(0.0, 0);
            let group = device.create_bind_group("shine", &cache.get_bind_group_layout(&b.shine.0), &BindGroupEntries::with_indices(((0, &job), (2, &bodies.sampler), (5, &inner.texture_view), (7, &bodies.texture_view))));
            pass.set_pipeline(shiner);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(ALONG as u32 / 8, UP as u32 / 4, ALONG as u32 / 8);
            let group = device.create_bind_group("clear", &cache.get_bind_group_layout(&b.clear.0), &BindGroupEntries::with_indices(((0, &job), (4, &fair.texture_view))));
            pass.set_pipeline(clearer);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(FAIR / GROUP, FAIR / GROUP, 1);
        }
        for (n, from, upto) in jobs {
            let job = order(n as f32 * STEP, from * GROUP);
            let layer = n % KEPT;
            let group = device.create_bind_group("paint", &cache.get_bind_group_layout(&b.paint.0), &BindGroupEntries::with_indices(((0, &job), (2, &bodies.sampler), (3, &billows.texture_view), (4, &view(layer, 0)), (7, &bodies.texture_view), (8, &inner.texture_view), (9, &fair.texture_view), (10, &streaks.texture_view), (11, &fair.sampler))));
            pass.set_pipeline(painter);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(SIZE / GROUP, upto - from, 1);
            if upto * GROUP < SIZE {
                continue;
            }
            pass.set_pipeline(shrinker);
            for mip in 1..MIPS {
                let group = device.create_bind_group("shrink", &cache.get_bind_group_layout(&b.shrink.0), &BindGroupEntries::with_indices(((4, &view(layer, mip)), (6, &view(layer, mip - 1)))));
                pass.set_bind_group(0, &group, &[]);
                let side = (SIZE >> mip).div_ceil(GROUP);
                pass.dispatch_workgroups(side, side, 1);
            }
        }
    }
    span.end(ctx.command_encoder());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever the frame rate, the two pictures on show are always finished, and nothing is painted twice.
    #[test]
    fn what_is_on_show_is_painted() {
        for frame in [1.0 / 240.0, 1.0 / 60.0, 0.21, 1.4] {
            let (mut p, mut clock, mut rows) = (Painted::default(), 0.0f32, 0);
            for i in 0..4000 {
                let place = (i / 1000) % 2;
                if i % 1000 == 0 {
                    clock = 0.0;
                }
                rows += todo(&mut p, place, clock).iter().map(|j| j.2 - j.1).sum::<u32>();
                let k = (clock / STEP) as u32;
                for n in [k, k + 1] {
                    assert_eq!(p.done[(n % KEPT) as usize], Some((place, n)), "at {clock} s, {frame} s a frame");
                }
                if i % 1000 == 999 {
                    let pictures = k + 3;
                    assert!(rows <= pictures * SIZE / GROUP, "{rows} rows for {pictures} pictures");
                    rows = 0;
                }
                clock += frame;
            }
        }
    }
}
