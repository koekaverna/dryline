//! Everything derived from the map: built for the first match and again for
//! every new one. Dropping the old handles frees the old meshes and textures.

use bevy::prelude::*;
use dryline_view::{MatchStarted, Quality, Sim};

use crate::glass::{self, Cluster};
use crate::knowledge::Knowledge;
use crate::material::{Glass, GlassMaterial, MapInfo, Sand, SandMaterial};
use crate::shape::Shape;
use crate::{rubble, storm, terrain, textures};

/// Textures that do not depend on the map.
#[derive(Resource)]
pub struct Textures {
    pub detail: Handle<Image>,
    ripples: Handle<Image>,
}

impl Textures {
    pub fn new(images: &mut Assets<Image>) -> Self {
        Self { detail: images.add(textures::detail()), ripples: images.add(textures::ripples()) }
    }
}

/// The material of the current match's ground, which carries its craters.
#[derive(Resource)]
pub struct Ground(pub Handle<SandMaterial>);

/// Ground meshes and stones of the current match.
#[derive(Component)]
pub struct Terrain;

#[allow(clippy::too_many_arguments)]
pub fn rebuild(
    mut commands: Commands,
    mut started: MessageReader<MatchStarted>,
    mut built: Local<bool>,
    sim: Res<Sim>,
    quality: Res<Quality>,
    textures: Res<Textures>,
    old: Query<Entity, Or<(With<Terrain>, With<Cluster>)>>,
    mut field: ResMut<glass::Field>,
    mut flashes: ResMut<storm::Flashes>,
    mut mood: ResMut<storm::Mood>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sands: ResMut<Assets<SandMaterial>>,
    mut glasses: ResMut<Assets<GlassMaterial>>,
) {
    if started.read().count() == 0 && *built {
        return;
    }
    *built = true;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    *flashes = default();
    // Or a match started from the menu would open in the last one's gloom.
    *mood = default();

    let map = &sim.world.map;
    let shape = Shape { map };
    let knowledge = Knowledge::new(&mut images, map.width, map.height);
    let info = MapInfo { size: shape.size(), pad: Vec2::ZERO };

    let sand = sands.add(SandMaterial {
        base: StandardMaterial { perceptual_roughness: 0.92, reflectance: 0.2, ..default() },
        extension: Sand {
            map: info,
            detail: textures.detail.clone(),
            ripples: textures.ripples.clone(),
            data: knowledge.image.clone(),
            craters: default(),
        },
    });
    commands.insert_resource(Ground(sand.clone()));
    let per_tile = if *quality == Quality::High { 6 } else { 4 };
    let heights = terrain::Heightfield::new(&shape, per_tile);
    // Cliffs are few and close to the eye: cut them finer than the ground.
    let cliffs = terrain::cliffs(&shape, per_tile + 3);
    for mesh in heights.meshes(&shape).into_iter().chain(cliffs) {
        commands.spawn((Terrain, Mesh3d(meshes.add(mesh)), MeshMaterial3d(sand.clone())));
    }

    rubble::scatter(&mut commands, &mut meshes, &sand, &shape, &heights, *quality);

    let glass = glasses.add(GlassMaterial {
        base: StandardMaterial { perceptual_roughness: 0.16, reflectance: 0.2, ..default() },
        extension: Glass { map: info, detail: textures.detail.clone(), data: knowledge.image.clone() },
    });
    field.reset(glass, knowledge.glass.len());
    commands.insert_resource(knowledge);
}
