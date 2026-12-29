//! Where there is room to build.

use super::*;

/// A second base: an Anchor, a Kiln, a Foundry, a Vane and lanes between them.
const ROOMY: usize = 120;

#[test]
fn every_map_has_room_for_second_bases_beside_glass() {
    for seed in 0..40 {
        let w = World::skirmish(seed, Faction::Meridian, Faction::Cinder);
        let home = w.map.base_sites()[0];
        for site in w.map.outposts() {
            let near = |r: f32| {
                let c = Tile::containing(site);
                (-20..=20)
                    .flat_map(move |y| (-20..=20).map(move |x| Tile::new(c.x + x, c.y + y)))
                    .filter(move |t| t.center().distance(site) < r)
            };
            let ground = |t: &Tile| w.map.get(*t).map(|c| c.ground);
            let rock = near(9.0)
                .filter(|t| ground(t) == Some(Ground::Rock))
                .count();
            assert!(rock >= ROOMY, "seed {seed}, {site:?}: {rock} tiles");
            let glass: u32 = near(19.0)
                .filter_map(|t| w.map.get(t))
                .map(|c| u32::from(c.glass))
                .sum();
            assert!(glass > 3000, "seed {seed}, {site:?}: {glass} glass");
            let there = w.nav.reachable(home + V2::new(4.0, 4.0), site);
            assert!(
                there.distance(site) < 0.1,
                "seed {seed}: {site:?} is cut off"
            );
        }
    }
}

#[test]
fn an_anchor_starts_a_second_base_where_a_machine_stands() {
    let mut w = arena();
    building(&mut w, P0, StructureKind::Anchor, 10, 10);
    rock(&mut w, 50, 40, 10, 10);
    let (anchor, vane) = (StructureKind::Anchor, StructureKind::Vane);
    let at = Tile::new(52, 42);
    run(&mut w, 8);
    assert_eq!(w.check_site(P0, anchor, at), Err(PlaceError::NotScouted));
    unit(&mut w, P0, UnitKind::Jackal, 50.5, 41.5);
    run(&mut w, 8);
    assert_eq!(w.check_site(P0, anchor, at), Ok(()));
    // Everything else still needs a base to grow from.
    assert_eq!(w.check_site(P0, vane, at), Err(PlaceError::TooFarFromBase));
    building(&mut w, P0, anchor, 52, 42);
    let beside = Tile::new(56, 42);
    assert_eq!(w.check_site(P0, vane, beside), Ok(()));
}

/// Draws maps as pictures: `MAPS=folder`.
#[test]
#[ignore = "a tool"]
fn draw_maps() {
    let dir = std::env::var("MAPS").expect("a folder");
    for seed in [1u64, 2, 3, 7, 11, 42] {
        let w = World::skirmish(seed, Faction::Meridian, Faction::Cinder);
        let mut out = format!("P3\n{} {}\n255\n", w.map.width, w.map.height);
        for y in 0..w.map.height {
            for x in 0..w.map.width {
                let c = w.map.get(Tile::new(x, y)).unwrap();
                let (r, g, b) = match c.ground {
                    _ if c.glass > 0 => (40, 200, 180),
                    Ground::Rock => (110, 80, 75),
                    Ground::Cliff => (40, 30, 30),
                    Ground::Dune => (225, 165, 95),
                    Ground::Sand => (205, 145, 80),
                };
                out += &format!("{r} {g} {b} ");
            }
        }
        std::fs::write(format!("{dir}/map{seed}.ppm"), out).unwrap();
    }
}

/// Puts buildings down one after another, a lane around each, and counts those that fit.
fn fits(w: &World, site: V2, wanted: &[StructureKind]) -> usize {
    let mut taken: Vec<(i32, i32, i32, i32)> = Vec::new();
    let c = Tile::containing(site);
    for &kind in wanted {
        let (fw, fh) = stats(Kind::Structure(kind)).footprint;
        let spot = (-10..=10)
            .flat_map(|dy| (-10..=10).map(move |dx| (dx, dy)))
            .filter(|(dx, dy)| {
                let (x, y) = (c.x + dx, c.y + dy);
                let rocky = (0..fh).all(|j| {
                    (0..fw).all(|i| {
                        w.map
                            .get(Tile::new(x + i, y + j))
                            .is_some_and(|c| c.ground == Ground::Rock)
                    })
                });
                rocky
                    && taken.iter().all(|&(ox, oy, ow, oh)| {
                        x > ox + ow || ox > x + fw || y > oy + oh || oy > y + fh
                    })
            })
            .min_by_key(|(dx, dy)| dx * dx + dy * dy);
        if let Some((dx, dy)) = spot {
            taken.push((c.x + dx, c.y + dy, fw, fh));
        }
    }
    taken.len()
}

#[test]
fn a_whole_base_fits_on_every_outpost() {
    use StructureKind::*;
    let base = [Anchor, Kiln, Foundry, Vane, Vane, Spire, Lance, Lance];
    let mut rock = Vec::new();
    for seed in 0..40 {
        let w = World::skirmish(seed, Faction::Meridian, Faction::Cinder);
        for site in w.map.outposts() {
            assert_eq!(fits(&w, site, &base), base.len(), "seed {seed}, {site:?}");
            let c = Tile::containing(site);
            let tiles = (-9..=9).flat_map(|y| (-9..=9).map(move |x| Tile::new(c.x + x, c.y + y)));
            rock.push(
                tiles
                    .filter(|t| w.map.get(*t).is_some_and(|c| c.ground == Ground::Rock))
                    .count(),
            );
        }
    }
    rock.sort_unstable();
    println!("ROCK least {}, median {}", rock[0], rock[rock.len() / 2]);
}
