//! The gamepad's reticle, rasterised at startup from a few primitives.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

const GRID: f32 = 64.0;
const PIXELS: u32 = 128;

#[derive(Resource)]
pub struct Reticle(pub Handle<Image>);

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(PreStartup, load);
}

/// Signed distance to a ring, four ticks and a dot on a 64x64 grid, negative inside.
fn distance(p: Vec2) -> f32 {
    let q = (p - GRID * 0.5).abs();
    let ring = (q.length() - 14.0).abs() - 2.0;
    let along = q.max_element();
    let tick = Vec2::new(q.min_element(), along - along.clamp(16.0, 28.0)).length() - 2.0;
    ring.min(tick).min(q.length() - 3.0)
}

fn load(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let cell = GRID / PIXELS as f32;
    let mut data = Vec::with_capacity((PIXELS * PIXELS * 4) as usize);
    for y in 0..PIXELS {
        for x in 0..PIXELS {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * cell;
            let alpha = (0.5 - distance(p) / cell).clamp(0.0, 1.0);
            data.extend([255, 255, 255, (alpha * 255.0) as u8]);
        }
    }
    let size = Extent3d { width: PIXELS, height: PIXELS, depth_or_array_layers: 1 };
    let image = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    commands.insert_resource(Reticle(images.add(image)));
}
