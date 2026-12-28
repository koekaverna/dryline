//! What the local player knows about each tile, smoothed and uploaded for the shaders.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageSampler, ImageSamplerDescriptor, ImageFilterMode};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use dryline_sim::{Tile, Visibility};
use dryline_view::Sim;

use crate::RevealAll;

/// Fulgurite amount that counts as a full tile.
pub const FULL_GLASS: f32 = 1200.0;
/// Seconds for scoured ground to cool and its dust to settle.
const SETTLING: f32 = 40.0;

#[derive(Resource)]
pub struct Knowledge {
    pub image: Handle<Image>,
    /// Glass per tile as last seen. Never updated for tiles out of sight.
    pub glass: Vec<u16>,
    /// This is the first survey of the match.
    pub first: bool,
    surveyed: bool,
    visible: Vec<f32>,
    explored: Vec<f32>,
    /// How freshly the storm went over each tile.
    scour: Vec<f32>,
    /// The largest of `scour`.
    pub residue: f32,
}

impl Knowledge {
    pub fn new(images: &mut Assets<Image>, width: i32, height: i32) -> Self {
        let tiles = (width * height) as usize;
        let mut image = Image::new(
            Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: 1 },
            TextureDimension::D2,
            vec![0; tiles * 4],
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            ..default()
        });
        Self {
            image: images.add(image),
            glass: vec![0; tiles],
            first: true,
            surveyed: false,
            visible: vec![0.0; tiles],
            explored: vec![0.0; tiles],
            scour: vec![0.0; tiles],
            residue: 0.0,
        }
    }
}

pub fn survey(
    sim: Res<Sim>,
    reveal: Res<RevealAll>,
    time: Res<Time>,
    mut knowledge: ResMut<Knowledge>,
    mut images: ResMut<Assets<Image>>,
) {
    let map = &sim.world.map;
    // The first frame shows the truth at once, later changes fade.
    let knowledge = knowledge.as_mut();
    // The world may have been replaced moments before `MatchStarted` is read.
    if knowledge.glass.len() != (map.width * map.height) as usize {
        return;
    }
    knowledge.first = !knowledge.surveyed;
    knowledge.surveyed = true;
    let rate = if knowledge.first { 1.0 } else { 1.0 - (-time.delta_secs() * 7.0).exp() };
    let mut texels = Vec::with_capacity(knowledge.glass.len() * 4);
    let fade = time.delta_secs() / SETTLING;
    knowledge.residue = 0.0;
    for y in 0..map.height {
        for x in 0..map.width {
            let tile = Tile::new(x, y);
            let i = (y * map.width + x) as usize;
            let seen = if reveal.0 { Visibility::Visible } else { sim.world.visibility(sim.local, tile) };
            if seen == Visibility::Visible {
                knowledge.glass[i] = map.get(tile).map_or(0, |c| c.glass);
            }
            let approach = |value: &mut f32, target: bool| {
                let target = f32::from(target);
                *value += (target - *value) * rate;
                if (*value - target).abs() < 0.004 {
                    *value = target;
                }
                (*value * 255.0).round() as u8
            };
            texels.push(approach(&mut knowledge.visible[i], seen == Visibility::Visible));
            texels.push(approach(&mut knowledge.explored[i], seen != Visibility::Hidden));
            texels.push((f32::from(knowledge.glass[i]) / FULL_GLASS * 255.0).min(255.0) as u8);
            // Weather is no secret, so this does not depend on sight.
            let under = sim.world.storm.map_or(0.0, |s| {
                let d = tile.center().distance(s.center) / s.radius;
                s.intensity * ((1.05 - d) / 0.3).clamp(0.0, 1.0)
            });
            let scour = &mut knowledge.scour[i];
            *scour = (*scour - fade).max(under).max(0.0);
            knowledge.residue = knowledge.residue.max(*scour);
            texels.push((*scour * 255.0).round() as u8);
        }
    }
    if images.get(&knowledge.image).is_some_and(|image| image.data.as_ref() != Some(&texels))
        && let Some(mut image) = images.get_mut(&knowledge.image)
    {
        image.data = Some(texels);
    }
}
