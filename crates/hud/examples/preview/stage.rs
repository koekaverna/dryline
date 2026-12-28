//! Placeholder ground and machines standing in for the world and model crates.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use dryline_hud::MatchStarted;
use dryline_sim::{Activity, EntityId, Ground, Kind, StructureKind, Tile, UnitKind, V2, stats};
use dryline_view::{Sim, SimEntity};

#[derive(Component)]
struct Scenery;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, (light, terrain))
        .add_systems(Update, (rebuild, sync).chain());
}

fn light(mut commands: Commands, mut ambient: ResMut<GlobalAmbientLight>) {
    ambient.color = Color::srgb(0.75, 0.8, 1.0);
    ambient.brightness = 350.0;
    commands.spawn((
        DirectionalLight { color: Color::srgb(1.0, 0.9, 0.75), illuminance: 8500.0, shadow_maps_enabled: true, ..default() },
        Transform::from_xyz(-0.7, 0.8, -0.4).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn rebuild(
    mut commands: Commands,
    mut started: MessageReader<MatchStarted>,
    old: Query<Entity, Or<(With<Scenery>, With<SimEntity>)>>,
    meshes: ResMut<Assets<Mesh>>,
    materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<Sim>,
) {
    if started.read().last().is_some() {
        for e in &old {
            commands.entity(e).despawn();
        }
        terrain(commands, sim, meshes, materials);
    }
}

fn terrain(mut commands: Commands, sim: Res<Sim>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let map = &sim.world.map;
    let (mut positions, mut normals, mut colors, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let columns = map.width * 2 + 1;
    for y in 0..=map.height * 2 {
        for x in 0..=map.width * 2 {
            let p = V2::new(x as f32 * 0.5, y as f32 * 0.5);
            let at = Tile::containing(V2::new(p.x.min(map.width as f32 - 0.5), p.y.min(map.height as f32 - 0.5)));
            let ground = map.get(at).map_or(Ground::Sand, |c| c.ground);
            positions.push([p.x, map.elevation(p), p.y]);
            let dx = map.elevation(p + V2::new(0.3, 0.0)) - map.elevation(p - V2::new(0.3, 0.0));
            let dy = map.elevation(p + V2::new(0.0, 0.3)) - map.elevation(p - V2::new(0.0, 0.3));
            normals.push(Vec3::new(-dx, 0.6, -dy).normalize().to_array());
            let c = match ground {
                Ground::Sand => Color::srgb(0.82, 0.62, 0.36),
                Ground::Dune => Color::srgb(0.74, 0.52, 0.29),
                Ground::Rock => Color::srgb(0.50, 0.43, 0.38),
                Ground::Cliff => Color::srgb(0.30, 0.22, 0.18),
            };
            colors.push(c.to_linear().to_f32_array());
        }
    }
    for y in 0..map.height * 2 {
        for x in 0..map.width * 2 {
            let i = (y * columns + x) as u32;
            let below = i + columns as u32;
            indices.extend([i, below, i + 1, i + 1, below, below + 1]);
        }
    }
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices));
    let sand = materials.add(StandardMaterial { perceptual_roughness: 0.95, reflectance: 0.1, ..default() });
    commands.spawn((Scenery, Mesh3d(meshes.add(mesh)), MeshMaterial3d(sand)));

    let shard = meshes.add(Cone { radius: 0.16, height: 0.55 }.mesh().resolution(4));
    let glass = materials.add(StandardMaterial {
        base_color: Color::srgb(0.2, 0.9, 0.82),
        emissive: LinearRgba::rgb(0.0, 0.35, 0.3),
        ..default()
    });
    for y in 0..map.height {
        for x in 0..map.width {
            let c = Tile::new(x, y).center();
            if map.get(Tile::new(x, y)).is_some_and(|cell| cell.glass > 0) {
                let jitter = ((x * 37 + y * 61) % 10) as f32 / 10.0 - 0.5;
                let at = Vec3::new(c.x + jitter * 0.5, map.elevation(c) + 0.2, c.y - jitter * 0.4);
                let tilt = Quat::from_rotation_z(jitter * 0.6);
                commands.spawn((Scenery, Mesh3d(shard.clone()), MeshMaterial3d(glass.clone()), Transform::from_translation(at).with_rotation(tilt)));
            }
        }
    }
}

fn sync(
    mut commands: Commands,
    sim: Res<Sim>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut known: Local<HashMap<EntityId, Entity>>,
    mut transforms: Query<&mut Transform, With<SimEntity>>,
) {
    known.retain(|id, &mut entity| {
        let alive = sim.world.entity(*id).is_some() && transforms.contains(entity);
        if !alive && let Ok(mut e) = commands.get_entity(entity) {
            e.despawn();
        }
        alive
    });
    for e in &sim.world.entities {
        let rise = match e.activity {
            Activity::Constructing(p) => 0.15 + 0.85 * p,
            _ => 1.0,
        };
        let turn = Quat::from_rotation_y(-(e.prev_facing + (e.facing - e.prev_facing) * sim.alpha));
        if let Some(mut t) = known.get(&e.id).and_then(|&k| transforms.get_mut(k).ok()) {
            t.translation = sim.smooth_pos(e);
            t.scale.y = rise;
            if matches!(e.kind, Kind::Unit(_)) {
                t.rotation = turn;
            }
            continue;
        }
        let paint = if e.owner == sim.local { Color::srgb(0.86, 0.85, 0.78) } else { Color::srgb(0.24, 0.20, 0.20) };
        let trim = if e.owner == sim.local { Color::srgb(0.16, 0.32, 0.78) } else { Color::srgb(0.85, 0.22, 0.10) };
        let body = materials.add(StandardMaterial { base_color: paint, perceptual_roughness: 0.7, ..default() });
        let accent = materials.add(StandardMaterial { base_color: trim, perceptual_roughness: 0.6, ..default() });
        let mut parts: Vec<(Vec3, Vec3, bool)> = Vec::new();
        match e.kind {
            Kind::Unit(u) => {
                let r = stats(e.kind).radius;
                parts.push((Vec3::new(0.0, 0.22, 0.0), Vec3::new(r * 2.0, 0.28, r * 1.4), false));
                match u {
                    UnitKind::Gleaner => parts.push((Vec3::new(r, 0.25, 0.0), Vec3::new(0.2, 0.2, r * 1.8), true)),
                    UnitKind::Heron => parts.push((Vec3::new(0.3, 0.75, 0.0), Vec3::new(1.2, 0.12, 0.12), true)),
                    _ => {
                        parts.push((Vec3::new(-0.05, 0.45, 0.0), Vec3::new(r, 0.2, r * 0.8), true));
                        parts.push((Vec3::new(r, 0.45, 0.0), Vec3::new(r * 1.1, 0.09, 0.09), true));
                    }
                }
            }
            Kind::Structure(s) => {
                let (w, h) = stats(e.kind).footprint;
                let (w, h) = (w as f32 - 0.25, h as f32 - 0.25);
                parts.push((Vec3::new(0.0, 0.4, 0.0), Vec3::new(w, 0.8, h), false));
                parts.push((Vec3::new(0.0, 0.86, 0.0), Vec3::new(w * 0.7, 0.14, h * 0.7), true));
                match s {
                    StructureKind::Anchor | StructureKind::Spire => parts.push((Vec3::Y * 1.6, Vec3::new(0.25, 1.5, 0.25), false)),
                    StructureKind::Vane => parts.push((Vec3::Y * 1.4, Vec3::new(0.9, 1.1, 0.14), false)),
                    StructureKind::Lance => parts.push((Vec3::new(0.3, 1.1, 0.0), Vec3::new(1.1, 0.14, 0.14), false)),
                    _ => {}
                }
            }
        }
        let root = commands
            .spawn((SimEntity(e.id), Transform::from_translation(sim.smooth_pos(e)).with_rotation(turn).with_scale(Vec3::new(1.0, rise, 1.0)), Visibility::default()))
            .id();
        for (at, size, trimmed) in parts {
            commands.spawn((
                Mesh3d(meshes.add(Cuboid::from_size(size))),
                MeshMaterial3d(if trimmed { accent.clone() } else { body.clone() }),
                Transform::from_translation(at),
                ChildOf(root),
            ));
        }
        known.insert(e.id, root);
    }
}
