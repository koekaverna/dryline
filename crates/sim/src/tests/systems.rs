//! Fog, map and determinism.

use super::*;
use crate::Map;

#[test]
fn fog_remembers_what_was_seen() {
    let mut w = arena();
    let id = unit(&mut w, P0, UnitKind::Jackal, 20.0, 20.0);
    run(&mut w, 8);
    assert_eq!(w.visibility(P0, Tile::new(20, 20)), Visibility::Visible);
    assert_eq!(w.visibility(P0, Tile::new(70, 70)), Visibility::Hidden);
    assert_eq!(w.visibility(P1, Tile::new(20, 20)), Visibility::Hidden);
    w.step(&[(
        P0,
        Command::Move {
            units: vec![id],
            to: V2::new(60.0, 20.0),
        },
    )]);
    run(&mut w, 400);
    assert_eq!(w.visibility(P0, Tile::new(20, 20)), Visibility::Explored);
}

#[test]
fn every_seed_gives_connected_fair_maps_with_glass_near_both_bases() {
    for seed in 0..300 {
        let mut w = World::skirmish(seed, Faction::Meridian, Faction::Cinder);
        w.refresh_nav();
        let map: &Map = &w.map;
        let [a, b] = map
            .base_sites()
            .map(|p| Tile::containing(p + V2::new(3.0, 0.0)));
        let b = w.nav.nearest(b, |t| w.nav.open(t)).unwrap();
        assert!(w.nav.connected(a, b), "seed {seed}");
        for y in 0..map.height {
            for x in 0..map.width {
                let (here, there) = (map.get(Tile::new(x, y)), map.get(Tile::new(95 - x, 95 - y)));
                assert_eq!(here, there, "seed {seed} at {x},{y}");
            }
        }
        for site in map.base_sites() {
            let near: u32 = (0..96 * 96)
                .map(|i| Tile::new(i % 96, i / 96))
                .filter(|t| t.center().distance(site) < 20.0 && w.nav.connected(a, *t))
                .map(|t| u32::from(map.get(t).unwrap().glass))
                .sum();
            assert!(near > 8_000, "seed {seed}: {near}");
        }
    }
}

#[test]
fn same_seed_and_commands_give_the_same_world() {
    let play = || {
        let mut w = World::skirmish(9, Faction::Windward, Faction::Cinder);
        let army: Vec<_> = w
            .entities
            .iter()
            .filter(|e| e.owner == P0 && matches!(e.kind, Kind::Unit(_)))
            .map(|e| e.id)
            .collect();
        let mut log = Vec::new();
        for tick in 0..6000 {
            let commands = match tick {
                10 => vec![(P0, Command::Build(Kind::Structure(StructureKind::Vane)))],
                200 => vec![(
                    P0,
                    Command::AttackMove {
                        units: army.clone(),
                        to: V2::new(70.0, 70.0),
                    },
                )],
                _ => Vec::new(),
            };
            w.step(&commands);
            log.extend(w.drain_events());
        }
        let glass: u64 = (0..96 * 96)
            .map(|i| u64::from(w.map.get(Tile::new(i % 96, i / 96)).unwrap().glass))
            .sum();
        format!("{:?}{:?}{:?}{glass}{log:?}", w.entities, w.players, w.storm)
    };
    assert_eq!(play(), play());
}

#[test]
fn there_is_no_step_in_the_ground_along_the_middle_row() {
    let (mut seam, mut elsewhere) = (0.0, 0.0);
    for seed in 0..200 {
        let map = Map::generate(seed, 96, 96);
        // Mean height change between two rows of open ground.
        let step = |y: i32| {
            let diffs: Vec<f32> = (0..96)
                .filter_map(|x| {
                    let (a, b) = (
                        map.get(Tile::new(x, y)).unwrap(),
                        map.get(Tile::new(x, y + 1)).unwrap(),
                    );
                    let open = |c: &Cell| matches!(c.ground, Ground::Sand | Ground::Dune);
                    (open(a) && open(b)).then(|| (a.elevation - b.elevation).abs())
                })
                .collect();
            diffs.iter().sum::<f32>() / diffs.len().max(1) as f32
        };
        seam += step(47);
        elsewhere += (step(35) + step(41) + step(53) + step(59)) / 4.0;
    }
    println!(
        "height step: seam {:.4}, elsewhere {:.4}",
        seam / 200.0,
        elsewhere / 200.0
    );
    assert!(seam < elsewhere * 1.25);
}
