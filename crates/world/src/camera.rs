//! Haze, ambient light and post-processing for the game camera.

use bevy::anti_alias::{fxaa::Fxaa, smaa::Smaa};
use bevy::camera::Hdr;
use bevy::core_pipeline::{prepass::DepthPrepass, tonemapping::Tonemapping};
use bevy::pbr::{DistanceFog, FogFalloff, ScreenSpaceAmbientOcclusion};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::{ColorGrading, ColorGradingGlobal, Msaa};
use dryline_view::{MainCamera, Quality};

use crate::sky;

#[derive(Component)]
pub struct Dressed;

pub fn dress(
    mut commands: Commands,
    cameras: Query<Entity, (With<MainCamera>, Without<Dressed>)>,
    quality: Res<Quality>,
    mut images: ResMut<Assets<Image>>,
) {
    for camera in &cameras {
        let mut entity = commands.entity(camera);
        entity.insert((
            Dressed,
            Hdr,
            Msaa::Off,
            DepthPrepass,
            Tonemapping::TonyMcMapface,
            ColorGrading {
                global: ColorGradingGlobal { post_saturation: 1.12, ..default() },
                ..default()
            },
            Bloom { intensity: 0.16, ..Bloom::NATURAL },
            DistanceFog {
                color: sky::HAZE.into(),
                directional_light_color: sky::GLOW.into(),
                directional_light_exponent: sky::GLOW_POWER,
                falloff: FogFalloff::ExponentialSquared { density: sky::FOG_DENSITY },
            },
            // Cool sky above, warm bounce below: blue shadows against amber sand.
            EnvironmentMapLight::hemispherical_gradient(
                &mut images,
                Color::linear_rgb(0.17, 0.25, 0.52),
                Color::linear_rgb(0.42, 0.26, 0.24),
                Color::linear_rgb(0.34, 0.17, 0.07),
            )
            .with_intensity(sky::AMBIENT),
        ));
        match *quality {
            Quality::Low => entity.insert(Fxaa::default()),
            Quality::Medium => entity.insert(Smaa::default()),
            // WebGPU cannot run SSAO; High is native only.
            Quality::High => entity.insert((Smaa::default(), ScreenSpaceAmbientOcclusion::default())),
        };
    }
}
