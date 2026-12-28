//! What the storm does to the daylight as it closes in: a dim coppery sun, soft
//! shadows, thick air, a darkened sky and a wall on the horizon.

use bevy::pbr::DistanceFog;
use bevy::prelude::*;
use dryline_view::{MainCamera, Sim};

use crate::sky::{self, SkyMaterial, Sun};

/// How close the storm is to what the camera looks at, smoothed, 0 to 1.
/// The second number is the glare of a Small Sun, which dims the day around it.
#[derive(Resource, Default)]
pub struct Mood(pub f32, pub f32);

pub fn apply(
    sim: Res<Sim>,
    mood: Res<Mood>,
    mut suns: Query<&mut DirectionalLight, With<Sun>>,
    mut cameras: Query<(&Transform, &mut DistanceFog, &mut EnvironmentMapLight), With<MainCamera>>,
    mut skies: ResMut<Assets<SkyMaterial>>,
    dome: Query<&MeshMaterial3d<SkyMaterial>>,
    mut last: Local<Option<(f32, f32, Vec2)>>,
) {
    let (g, glare) = (mood.0, mood.1);
    let Ok((camera, mut fog, mut ambient)) = cameras.single_mut() else { return };
    // The permanent front lies in the west until a storm breaks away from it.
    let (toward, strength) = sim.world.storm.map_or((Vec2::NEG_X, 0.0), |s| {
        let to = Vec2::new(s.center.x - camera.translation.x, s.center.y - camera.translation.z);
        (to.normalize_or(Vec2::NEG_X), s.intensity)
    });
    for handle in &dome {
        if let Some(mut material) = skies.get_mut(&handle.0) {
            material.set_weather(toward, strength, g);
        }
    }
    if last.is_some_and(|(was, lit, at)| (was - g).abs() < 0.002 && (lit - glare).abs() < 0.002 && at.distance(toward) < 0.01) {
        return;
    }
    *last = Some((g, glare, toward));

    let mix = |a: LinearRgba, b: LinearRgba| LinearRgba::from_vec3(a.to_vec3().lerp(b.to_vec3(), g));
    for mut sun in &mut suns {
        sun.illuminance = sky::SUN_LUX * (1.0 - 0.66 * g) * (1.0 - 0.75 * glare);
        sun.color = mix(sky::SUN_COLOR.to_linear(), LinearRgba::rgb(1.0, 0.30, 0.10)).into();
    }
    fog.color = mix(sky::HAZE, LinearRgba::rgb(0.20, 0.068, 0.028)).into();
    fog.directional_light_color = mix(sky::GLOW, LinearRgba::rgb(0.30, 0.09, 0.02)).into();
    fog.falloff = bevy::pbr::FogFalloff::ExponentialSquared { density: sky::FOG_DENSITY + 0.0055 * g };
    // Less loss here than on the sun: shadows go soft.
    ambient.intensity = sky::AMBIENT * (1.0 - 0.3 * g) * (1.0 - 0.55 * glare);
}
