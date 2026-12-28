//! Terrain, sand and glass, sky, light, fog of war and storm visuals.

mod mushroom;
mod camera;
mod glass;
mod knowledge;
mod material;
mod noise;
mod rubble;
mod scene;
mod shape;
mod sky;
mod small_sun;
mod storm;
mod terrain;
mod textures;

#[cfg(test)]
mod tests;

use bevy::light::GlobalAmbientLight;
use bevy::pbr::MaterialPlugin;
use bevy::prelude::*;
use dryline_view::Quality;

pub use storm::Lightning;

/// Shows the whole map as if in sight. For previews and debugging.
#[derive(Resource, Default)]
pub struct RevealAll(pub bool);

/// Needs `dryline_view::ViewPlugin` first, and the shaders from the workspace `assets`.
pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            MaterialPlugin::<material::SandMaterial>::default(),
            MaterialPlugin::<material::GlassMaterial>::default(),
            MaterialPlugin::<sky::SkyMaterial>::default(),
            storm::StormPlugin,
            small_sun::SmallSunPlugin,
        ))
        .init_resource::<RevealAll>()
        .insert_resource(GlobalAmbientLight::NONE)
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                camera::dress,
                (scene::rebuild, knowledge::survey, glass::plant, glass::grow).chain(),
            ),
        )
        .add_systems(PostUpdate, sky::follow_camera.before(TransformSystems::Propagate));
    }
}

/// What lasts for the whole run; the map itself is built by `scene::rebuild`.
fn setup(
    mut commands: Commands,
    quality: Res<Quality>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut skies: ResMut<Assets<sky::SkyMaterial>>,
) {
    let textures = scene::Textures::new(&mut images);
    commands.insert_resource(glass::Field::new(&mut meshes));
    sky::spawn(&mut commands, &mut meshes, &mut skies, textures.detail.clone(), *quality);
    commands.insert_resource(storm::StormNoise(images.add(textures::volume())));
    commands.insert_resource(textures);
}
