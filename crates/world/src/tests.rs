use bevy::math::Vec2;
use dryline_sim::{Ground, Map, Tile, V2};

use crate::shape::Shape;
use crate::terrain::Heightfield;

/// Largest and typical gap between the drawn ground and where units rest.
fn gaps(seed: u64, per_tile: u32) -> (f32, f32) {
    let map = Map::generate(seed, 96, 96);
    let shape = Shape { map: &map };
    let field = Heightfield::new(&shape, per_tile);
    let mut gaps = Vec::new();
    for y in 0..map.height {
        for x in 0..map.width {
            if map.get(Tile::new(x, y)).unwrap().ground == Ground::Cliff {
                continue;
            }
            for (i, j) in (0..5).flat_map(|i| (0..5).map(move |j| (i, j))) {
                let p = Vec2::new(x as f32 + (i as f32 + 0.5) / 5.0, y as f32 + (j as f32 + 0.5) / 5.0);
                gaps.push((field.sample(p) - map.elevation(V2::new(p.x, p.y))).abs());
            }
        }
    }
    gaps.sort_by(f32::total_cmp);
    (gaps[gaps.len() - 1], gaps[gaps.len() * 99 / 100])
}

#[test]
fn ground_matches_where_units_stand() {
    for seed in [1, 7, 42, 1234] {
        for per_tile in [4, 6] {
            let (worst, typical) = gaps(seed, per_tile);
            println!("seed {seed} x{per_tile}: worst {worst:.3}, p99 {typical:.3}");
            assert!(worst < 0.16, "seed {seed}: {worst}");
            assert!(typical < 0.1, "seed {seed}: {typical}");
        }
    }
}

/// Structures stand here: the plateau must be flush with `Sim::ground`.
#[test]
fn bedrock_interiors_are_flush() {
    let map = Map::generate(7, 96, 96);
    let field = Heightfield::new(&Shape { map: &map }, 6);
    let rock = |x, y| map.get(Tile::new(x, y)).is_some_and(|c| c.ground == Ground::Rock);
    for y in 1..95 {
        for x in 1..95 {
            if (-1..=1).all(|dx| (-1..=1).all(|dy| rock(x + dx, y + dy))) {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let gap = field.sample(p) - map.elevation(V2::new(p.x, p.y));
                assert!(gap.abs() < 0.06, "tile {x},{y}: {gap}");
            }
        }
    }
}

#[test]
fn cliffs_stay_inside_cliff_tiles() {
    let map = Map::generate(7, 96, 96);
    let shape = Shape { map: &map };
    for i in 0..384 {
        for j in 0..384 {
            let p = Vec2::new(i as f32, j as f32) * 0.25 + 0.01;
            let tile = Tile::containing(V2::new(p.x, p.y));
            if map.get(tile).is_some_and(|c| c.ground != Ground::Cliff) {
                assert!(shape.mesa(p) <= 0.0, "rock over an open tile at {p}");
            }
        }
    }
}

#[test]
fn cliff_walls_are_tall() {
    let map = Map::generate(7, 96, 96);
    let shape = Shape { map: &map };
    let mut lowest = f32::MAX;
    for i in 0..960 {
        for j in 0..960 {
            let p = Vec2::new(i as f32, j as f32) * 0.1;
            if (0.0..0.02).contains(&shape.mesa(p)) {
                lowest = lowest.min(shape.mesa_top(p) - shape.height(p));
            }
        }
    }
    assert!(lowest > 0.7, "shortest wall {lowest}");
}

/// Runs `scene::rebuild` headless, swaps the match and looks at what was rebuilt.
#[test]
fn a_new_match_rebuilds_the_terrain() {
    use bevy::asset::AssetPlugin;
    use bevy::mesh::VertexAttributeValues;
    use bevy::prelude::*;
    use dryline_sim::{Faction, World};
    use dryline_view::{MatchStarted, Quality, Setup, Sim};

    use crate::material::{GlassMaterial, SandMaterial};
    use crate::{glass, scene, storm};

    let (human, ai) = (Faction::Meridian, Faction::Cinder);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Image>()
        .init_asset::<Mesh>()
        .init_asset::<SandMaterial>()
        .init_asset::<GlassMaterial>()
        .add_message::<MatchStarted>()
        .init_resource::<storm::Flashes>().init_resource::<storm::Mood>()
        .insert_resource(Quality::Medium)
        .insert_resource(Sim { world: World::skirmish(7, human, ai), local: dryline_sim::PlayerId(0), alpha: 0.0 })
        .add_systems(Update, scene::rebuild);
    let world = app.world_mut();
    let textures = scene::Textures::new(&mut world.resource_mut::<Assets<Image>>());
    let field = glass::Field::new(&mut world.resource_mut::<Assets<Mesh>>());
    world.insert_resource(textures);
    world.insert_resource(field);

    // Every ground vertex on an open tile must sit where the current map says.
    let worst_gap = |app: &mut App| {
        let world = app.world_mut();
        let mut terrain = world.query_filtered::<(&Mesh3d, &Transform), With<scene::Terrain>>();
        // Ground is built in world space; stones are shared meshes moved into place.
        let handles: Vec<_> = terrain.iter(world).filter(|(_, t)| **t == Transform::IDENTITY).map(|(m, _)| m.0.clone()).collect();
        assert!(!handles.is_empty());
        let map = &world.resource::<Sim>().world.map;
        let meshes = world.resource::<Assets<Mesh>>();
        let mut worst: f32 = 0.0;
        for handle in handles {
            let mesh = meshes.get(&handle).unwrap();
            let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
                panic!("no positions");
            };
            for &[x, y, z] in points {
                let tile = Tile::containing(V2::new(x, z));
                // Mesa caps and walls share tiles with the apron, so skip cliffs.
                if map.get(tile).is_some_and(|c| c.ground != Ground::Cliff) {
                    let open = [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)]
                        .iter()
                        .all(|&(dx, dy)| map.get(Tile::new(tile.x + dx, tile.y + dy)).is_none_or(|c| c.ground != Ground::Cliff));
                    if open {
                        worst = worst.max((y - map.elevation(V2::new(x, z))).abs());
                    }
                }
            }
        }
        worst
    };
    let count = |app: &App| {
        let w = app.world();
        (w.resource::<Assets<Mesh>>().len(), w.resource::<Assets<Image>>().len(), w.resource::<Assets<SandMaterial>>().len())
    };

    app.update();
    app.update();
    assert!(worst_gap(&mut app) < 0.16);
    let first = count(&app);

    for seed in [11, 12, 13] {
        app.world_mut().resource_mut::<Sim>().world = World::skirmish(seed, human, ai);
        assert!(worst_gap(&mut app) > 0.3, "seed {seed} should differ from the old terrain");
        app.world_mut().write_message(MatchStarted(Setup { seed, human, ai, difficulty: default(), small_sun: true, seat: None }));
        for _ in 0..4 {
            app.update();
        }
        assert!(worst_gap(&mut app) < 0.16, "seed {seed}");
    }
    let last = count(&app);
    // Cliff block counts vary by map; everything else must stay level.
    assert!(last.0 < first.0 + 20, "meshes leak: {first:?} -> {last:?}");
    assert_eq!((first.1, first.2), (last.1, last.2), "textures or materials leak");
}
