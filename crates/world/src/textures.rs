//! Tiling textures generated at startup, with their own mip chains.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::{Vec2, Vec3};
use bevy::prelude::Image;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::noise;

const SIZE: u32 = 512;
const VOLUME: u32 = 64;

/// R fine fbm, G ridged noise, B distance to the nearest crack, A plate id.
pub fn detail() -> Image {
    let texels = fill(SIZE, |uv| {
        let fine = noise::fbm(uv * 8.0, 5, 8);
        let ridged = 1.0 - (noise::fbm(uv * 6.0 + Vec2::new(3.0, 1.0), 5, 6) * 2.0 - 1.0).abs();
        let warp = Vec2::new(noise::fbm(uv * 16.0, 3, 16), noise::fbm(uv * 16.0 + 7.0, 3, 16)) - 0.5;
        let (_, border, id) = noise::voronoi(uv * 9.0 + warp * 0.7, 9);
        [fine, ridged, border.min(1.0), id]
    });
    tiling(texels)
}

/// Wind ripples: RG slope along u and v, B height, A broad patchiness.
pub fn ripples() -> Image {
    let height = |uv: Vec2| {
        let warp = noise::fbm(uv * 4.0, 3, 4) * 1.9 + noise::fbm(uv * 11.0 + 5.0, 2, 11) * 0.35;
        // Integer frequencies keep the pattern tileable.
        let phase = (uv.x * 13.0 + uv.y * 3.0 + warp).fract();
        // Gentle windward slope, short steep lee side.
        let crest = 0.74;
        let saw = if phase < crest { phase / crest } else { (1.0 - phase) / (1.0 - crest) };
        let strength = 0.45 + 0.55 * noise::fbm(uv * 5.0 + 9.0, 3, 5);
        saw * saw * (3.0 - 2.0 * saw) * strength
    };
    let step = 1.0 / SIZE as f32;
    let texels = fill(SIZE, |uv| {
        let du = height(uv + Vec2::X * step) - height(uv - Vec2::X * step);
        let dv = height(uv + Vec2::Y * step) - height(uv - Vec2::Y * step);
        [
            0.5 + du * 4.0,
            0.5 + dv * 4.0,
            height(uv),
            noise::fbm(uv * 3.0 + 2.0, 4, 3),
        ]
    });
    tiling(texels)
}

/// Tiling 3D noise for the storm: R soft fbm, G billows (inverted cell noise).
pub fn volume() -> Image {
    let n = VOLUME as i32;
    let mut data = Vec::with_capacity((n * n * n * 2) as usize);
    let (coarse, fine) = (noise::Cells::new(4), noise::Cells::new(9));
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let p = Vec3::new(x as f32, y as f32, z as f32) / VOLUME as f32;
                let v = noise::value3(p * 4.0, 4) * 0.55
                    + noise::value3(p * 8.0, 8) * 0.3
                    + noise::value3(p * 16.0, 16) * 0.15;
                let billow = coarse.puff(p) * 0.72 + fine.puff(p) * 0.28;
                // Spread the fbm: its values crowd around the middle.
                data.extend([(v - 0.5) * 1.35 + 0.5, billow].map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8));
            }
        }
    }
    let extent = Extent3d { width: VOLUME, height: VOLUME, depth_or_array_layers: VOLUME };
    let mut image = Image::new(
        extent,
        TextureDimension::D3,
        data,
        TextureFormat::Rg8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = repeat_sampler();
    image
}

fn fill(size: u32, texel: impl Fn(Vec2) -> [f32; 4]) -> Vec<u8> {
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let uv = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / size as f32;
            data.extend(texel(uv).map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8));
        }
    }
    data
}

fn repeat_sampler() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..Default::default()
    })
}

fn tiling(mut data: Vec<u8>) -> Image {
    let mips = SIZE.ilog2() + 1;
    let mut start = 0;
    for level in 1..mips {
        let size = (SIZE >> (level - 1)) as usize;
        let half = size / 2;
        let mut next = Vec::with_capacity(half * half * 4);
        for y in 0..half {
            for x in 0..half {
                for c in 0..4 {
                    let at = |dx, dy| data[start + ((y * 2 + dy) * size + x * 2 + dx) * 4 + c] as u32;
                    next.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
                }
            }
        }
        start = data.len();
        data.extend(next);
    }
    let extent = Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 };
    let mut image = Image::new_uninit(
        extent,
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = mips;
    image.data = Some(data);
    image.sampler = repeat_sampler();
    image
}
