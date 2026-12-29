use super::*;
use crate::mind::Order;
use crate::storm::{BUILD_UP, DRAG, GLASS_CAP, STATIC_REACH, Weather, force};
use crate::{Map, Radar, stats};

const BUILD_TICKS: u64 = BUILD_UP as u64 * TICK_HZ as u64;

/// Starts storm `number` heading straight east along row `y`.
fn eastward(w: &mut World, number: u32, y: f32) {
    w.weather = Weather::new(0.0);
    w.weather.number = number - 1;
    w.launch(V2::new(0.0, y), V2::new(96.0, y));
    w.nav_dirty = true;
    w.refresh_nav();
}

/// Holds a unit where it is, hiding instinct off.
fn stubborn(w: &mut World, id: EntityId) {
    let m = w.minds.get_mut(&id).unwrap();
    m.set_order(Order::Idle);
    m.defiant = true;
}

fn ride_out(w: &mut World) -> Vec<Event> {
    run_until(w, 6000, |w, _| w.storm.is_none())
}

/// Percent of health a unit parked on the storm's centre line loses, averaged over seeds.
fn loss(kind: UnitKind, number: u32) -> f32 {
    let seeds = 12;
    (0..seeds)
        .map(|seed| {
            let mut w = arena();
            w.players[0].faction = Faction::Meridian;
            w.rng = crate::rng::Rng::new(seed);
            eastward(&mut w, number, 48.0);
            let id = unit(&mut w, P0, kind, 48.0, 48.0);
            stubborn(&mut w, id);
            ride_out(&mut w);
            let max = stats(Kind::Unit(kind)).hp;
            (max - w.entity(id).map_or(0.0, |e| e.hp)) / max * 100.0
        })
        .sum::<f32>()
        / seeds as f32
}

#[test]
fn each_storm_is_worse_than_the_last() {
    for kind in [
        UnitKind::Gleaner,
        UnitKind::Jackal,
        UnitKind::Mastiff,
        UnitKind::Heron,
    ] {
        let lost = [1, 2, 3].map(|n| loss(kind, n));
        println!(
            "{kind:?} left in the open loses {:.0}% / {:.0}% / {:.0}% to storms 1, 2, 3+",
            lost[0], lost[1], lost[2]
        );
        assert!(lost[0] <= lost[1] && lost[1] <= lost[2]);
    }
    assert!((40.0..65.0).contains(&loss(UnitKind::Mastiff, 1)));
    assert_eq!(loss(UnitKind::Mastiff, 3), 100.0);
    assert!(force(1).radius >= 15.0 && force(5).radius <= 24.0);
    assert!(force(3).strikes > force(1).strikes);
}

#[test]
fn a_storm_gathers_harmlessly_then_grows_and_moves() {
    let mut w = arena();
    eastward(&mut w, 1, 48.0);
    let id = unit(&mut w, P0, UnitKind::Mastiff, 3.0, 48.0);
    stubborn(&mut w, id);
    let events = run(&mut w, BUILD_TICKS - 1);
    let gathering = w.storm.unwrap();
    assert!(!events.iter().any(|e| matches!(e, Event::Lightning { .. })));
    assert_eq!(w.entity(id).unwrap().hp, 340.0);
    assert!(
        gathering.center.x < 1.0,
        "still at the edge: {:?}",
        gathering.center
    );
    run(&mut w, 100);
    let moving = w.storm.unwrap();
    assert!(moving.radius > force(1).radius * 0.95 && moving.intensity == 1.0);
    assert!(moving.velocity.x > gathering.velocity.x * 3.0);
    assert!(w.entity(id).unwrap().hp < 340.0);
}

#[test]
fn the_first_storm_comes_in_the_third_minute_and_calms_last() {
    for seed in 0..10 {
        let mut w = World::skirmish(seed, Faction::Meridian, Faction::Cinder);
        w.players[1].is_ai = false;
        run_until(&mut w, 4000, |w, _| w.storm.is_some());
        let first = w.tick / u64::from(TICK_HZ);
        assert!((120..=180).contains(&first), "seed {seed}: {first} s");
        ride_out(&mut w);
        let ended = w.tick;
        run_until(&mut w, 4000, |w, _| w.storm.is_some());
        assert!((w.tick - ended) / u64::from(TICK_HZ) >= 100);
    }
}

#[test]
fn storms_never_cross_both_bases_and_favour_neither() {
    let mut hits = [0u32; 2];
    let mut first = [0u32; 2];
    for seed in 0..400 {
        let mut w = arena();
        w.rng = crate::rng::Rng::new(seed);
        for n in 0..4 {
            // Raise the next storm right away and trace where it goes.
            w.storm = None;
            w.weather.force_next(w.tick);
            w.run_storm();
            let s = w.storm.expect("raised");
            let reach = force(n + 1).radius;
            let dir = s.velocity * (1.0 / s.velocity.length());
            let crossed = w
                .map
                .base_sites()
                .map(|b| (0..400).any(|k| (s.center + dir * (k as f32 * 0.5)).distance(b) < reach));
            assert!(!(crossed[0] && crossed[1]), "seed {seed} storm {}", n + 1);
            for i in 0..2 {
                hits[i] += u32::from(crossed[i]);
                first[i] += u32::from(n == 0 && crossed[i]);
            }
        }
    }
    println!("bases crossed in 1600 storms: {hits:?}, by the first storm: {first:?}");
    assert!(hits[0] > 300 && hits[1] > 300);
    assert!(hits[0].abs_diff(hits[1]) * 10 < hits[0] + hits[1]);
    assert!(first[0].abs_diff(first[1]) * 5 < first[0] + first[1]);
}

#[test]
fn units_in_the_open_are_slowed_but_not_on_bedrock() {
    let travelled = |on_rock: bool| {
        let mut w = arena();
        if on_rock {
            rock(&mut w, 30, 40, 30, 16);
        }
        eastward(&mut w, 1, 48.0);
        run(&mut w, BUILD_TICKS);
        w.storm.as_mut().unwrap().center = V2::new(45.0, 48.0);
        w.weather.hold();
        let id = unit(&mut w, P0, UnitKind::Mastiff, 40.0, 48.0);
        w.step(&[(
            P0,
            Command::Move {
                units: vec![id],
                to: V2::new(55.0, 48.0),
            },
        )]);
        run(&mut w, 40);
        w.entity(id).unwrap().pos.x - 40.0
    };
    let (open, sheltered) = (travelled(false), travelled(true));
    // Rock is 1.15 times faster than sand to begin with.
    let ratio = open / (sheltered / 1.15);
    assert!((ratio - DRAG).abs() < 0.05, "{ratio}");
}

#[test]
fn sight_is_halved_inside_the_storm_even_on_bedrock() {
    let mut w = arena();
    rock(&mut w, 30, 40, 20, 16);
    eastward(&mut w, 1, 48.0);
    run(&mut w, BUILD_TICKS);
    w.weather.hold();
    w.storm.as_mut().unwrap().center = V2::new(40.0, 48.0);
    unit(&mut w, P0, UnitKind::Jackal, 40.5, 48.5);
    run(&mut w, 8);
    assert_eq!(w.visibility(P0, Tile::new(44, 48)), Visibility::Visible);
    assert_ne!(w.visibility(P0, Tile::new(47, 48)), Visibility::Visible);
    // Looking in from outside only reaches half as deep.
    let s = w.storm.unwrap();
    let edge = 40.5 + s.radius;
    unit(&mut w, P1, UnitKind::Jackal, edge + 1.0, 48.5);
    run(&mut w, 8);
    assert_eq!(
        w.visibility(P1, Tile::new(edge as i32 - 2, 48)),
        Visibility::Visible
    );
    assert_ne!(
        w.visibility(P1, Tile::new(edge as i32 - 6, 48)),
        Visibility::Visible
    );
}

#[test]
fn lightning_damages_buildings_and_a_vane_draws_it_away() {
    let struck = |vane: bool| {
        let mut w = arena();
        let anchor = building(&mut w, P0, StructureKind::Anchor, 46, 46);
        let rod = vane.then(|| building(&mut w, P0, StructureKind::Vane, 51, 46));
        eastward(&mut w, 3, 48.0);
        run(&mut w, BUILD_TICKS);
        // Every strike this storm can aim falls within the rod's reach.
        let storm = Storm {
            center: V2::new(49.0, 47.5),
            radius: 2.5,
            ..w.storm.unwrap()
        };
        for _ in 0..200 {
            w.strike(storm);
        }
        let hp = |id| w.entity(id).unwrap().hp;
        (3200.0 - hp(anchor), rod.map(|r| 500.0 - hp(r)))
    };
    let (bare, _) = struck(false);
    let (guarded, rod) = struck(true);
    println!(
        "200 strikes: anchor loses {bare} bare, {guarded} with a Vane (rod takes {:?})",
        rod
    );
    assert!(bare > 500.0);
    assert_eq!(guarded, 0.0);
    assert!(rod.unwrap() > 0.0);
}

#[test]
fn a_vane_inside_the_storm_makes_double_power() {
    let mut w = arena();
    building(&mut w, P0, StructureKind::Vane, 46, 46);
    building(&mut w, P0, StructureKind::Vane, 80, 80);
    eastward(&mut w, 1, 47.0);
    run(&mut w, BUILD_TICKS / 2);
    assert_eq!(w.players[0].power_made, 200);
    run_until(&mut w, 3000, |w, _| w.players[0].power_made == 300);
    run_until(&mut w, 3000, |w, _| w.players[0].power_made == 200);
}

#[test]
fn the_wake_is_rich_in_glass_near_the_centre_line_and_capped() {
    let mut w = arena();
    eastward(&mut w, 1, 48.0);
    let events = ride_out(&mut w);
    let total = |lo: i32, hi: i32| -> u32 {
        (0..96)
            .flat_map(|x| (lo..hi).map(move |y| Tile::new(x, y)))
            .map(|t| u32::from(w.map.get(t).unwrap().glass))
            .sum()
    };
    let formed: u32 = events
        .iter()
        .filter_map(|e| match e {
            Event::GlassFormed { amount, .. } => Some(u32::from(*amount)),
            _ => None,
        })
        .sum();
    let centre = total(43, 53);
    let flank = total(33, 43).max(total(53, 63));
    println!("glass from storm 1: {formed}, centre band {centre}, flank band {flank}");
    // Worth racing for, not a flood.
    assert!((15_000..40_000).contains(&formed), "{formed}");
    assert!(centre > flank * 2);
    assert!((0..96 * 96).all(|i| w.map.get(Tile::new(i % 96, i / 96)).unwrap().glass <= GLASS_CAP));
}

#[test]
fn gleaners_hide_on_bedrock_and_go_back_to_work() {
    let mut w = arena();
    building(&mut w, P0, StructureKind::Kiln, 20, 40);
    rock(&mut w, 14, 36, 14, 16);
    fill(&mut w, 44, 46, 4, 4, |c| c.glass = 1200);
    let g = unit(&mut w, P0, UnitKind::Gleaner, 42.0, 48.0);
    run(&mut w, 100);
    eastward(&mut w, 3, 48.0);
    ride_out(&mut w);
    assert_eq!(w.entity(g).unwrap().hp, 420.0);
    let cargo = w.entity(g).unwrap().cargo;
    let credits = w.players[0].credits;
    run(&mut w, 1200);
    assert!(
        w.players[0].credits > credits || w.entity(g).unwrap().cargo > cargo,
        "did not resume"
    );
}

#[test]
fn a_direct_order_overrides_hiding() {
    let mut w = arena();
    rock(&mut w, 2, 40, 10, 16);
    eastward(&mut w, 1, 48.0);
    let g = unit(&mut w, P0, UnitKind::Gleaner, 20.0, 48.0);
    run(&mut w, BUILD_TICKS);
    let to = V2::new(30.0, 48.0);
    w.step(&[(P0, Command::Move { units: vec![g], to })]);
    // Straight on through the open, weather or not.
    run_until(&mut w, 400, |w, _| {
        w.entity(g).unwrap().pos.distance(to) < 1.0
    });
    assert!(w.entity(g).unwrap().hp < 420.0);
}

/// An unattended economy must not lose a single Gleaner to the weather.
fn gleaners_survive(seed: u64) {
    let mut w = World::skirmish(seed, Faction::Meridian, Faction::Cinder);
    w.players[1].is_ai = false;
    let base = Tile::containing(w.map.base_sites()[0]);
    building(&mut w, P0, StructureKind::Kiln, base.x - 1, base.y + 3);
    for k in 0..3 {
        unit(
            &mut w,
            P0,
            UnitKind::Gleaner,
            base.x as f32 + 3.0 + k as f32,
            base.y as f32 + 2.0,
        );
    }
    let count = |w: &World| {
        w.entities
            .iter()
            .filter(|e| e.owner == P0 && e.kind == Kind::Unit(UnitKind::Gleaner))
            .count()
    };
    let had = count(&w);
    let mut storms = 0;
    let mut lowest = 420.0f32;
    for _ in 0..20 * 60 * TICK_HZ {
        w.step(&[]);
        storms += w
            .drain_events()
            .iter()
            .filter(|e| **e == Event::StormRising)
            .count();
        for e in w
            .entities
            .iter()
            .filter(|e| e.owner == P0 && e.kind == Kind::Unit(UnitKind::Gleaner))
        {
            lowest = lowest.min(e.hp);
        }
    }
    println!(
        "seed {seed}: {storms} storms, weakest Gleaner {lowest:.0} hp, credits {}",
        w.players[0].credits
    );
    assert_eq!(count(&w), had, "seed {seed}");
    assert!(storms >= 4);
}

#[test]
fn unattended_gleaners_survive_seed_1() {
    gleaners_survive(1);
}

#[test]
fn unattended_gleaners_survive_seed_2() {
    gleaners_survive(2);
}

#[test]
fn unattended_gleaners_survive_seed_5() {
    gleaners_survive(5);
}

#[test]
fn map_height_has_point_symmetry() {
    let map = Map::generate(4, 96, 96);
    for i in 0..96 * 48 {
        let t = Tile::new(i % 96, i / 96);
        assert_eq!(map.get(t), map.get(Tile::new(95 - t.x, 95 - t.y)));
    }
}

#[test]
fn the_ai_pulls_its_army_out_of_the_storm() {
    let mut w = arena();
    w.no_defeat = true;
    w.players[1].is_ai = true;
    building(&mut w, P1, StructureKind::Anchor, 72, 72);
    rock(&mut w, 66, 66, 18, 18);
    let soldiers: Vec<_> = (0..5)
        .map(|k| unit(&mut w, P1, UnitKind::Mastiff, 50.0 + k as f32 * 1.3, 72.0))
        .collect();
    eastward(&mut w, 3, 72.0);
    ride_out(&mut w);
    let alive = soldiers.iter().filter(|&&s| w.entity(s).is_some()).count();
    assert_eq!(alive, 5);
}

/// A powered Spire for each player on the given row, the Vanes out of the way below.
fn listening_post(row: i32) -> World {
    let mut w = arena();
    for (owner, x) in [(P0, 40), (P1, 60)] {
        building(&mut w, owner, StructureKind::Vane, x, 88);
        building(&mut w, owner, StructureKind::Spire, x, row);
    }
    w
}

#[test]
fn a_passing_front_jams_the_radar_of_both_sides_once() {
    let mut w = listening_post(47);
    assert_eq!([P0, P1].map(|p| w.radar(p)), [Radar::Online; 2]);
    eastward(&mut w, 1, 48.0);
    let mut changes = [0; 2];
    let mut before = [Radar::Online; 2];
    while w.storm.is_some() {
        run(&mut w, 1);
        let now = [P0, P1].map(|p| w.radar(p));
        for (i, x) in [41.0, 61.0].into_iter().enumerate() {
            changes[i] += usize::from(now[i] != before[i]);
            let Some(s) = w.storm else { continue };
            let gap = V2::new(x, 48.0).distance(s.center) - s.radius;
            // A tile of doubt for the size of the building.
            if gap < STATIC_REACH - 1.0 {
                assert_eq!(now[i], Radar::Jammed, "{gap} tiles off");
            } else if gap > STATIC_REACH + 1.5 {
                assert_eq!(now[i], Radar::Online, "{gap} tiles off");
            }
        }
        before = now;
    }
    assert_eq!(changes, [2, 2], "goes and comes back once");
    assert_eq!(before, [Radar::Online; 2]);
}

#[test]
fn a_second_spire_clear_of_the_storm_keeps_the_map() {
    let mut w = listening_post(47);
    building(&mut w, P0, StructureKind::Spire, 40, 4);
    eastward(&mut w, 1, 48.0);
    run_until(&mut w, 6000, |w, _| w.radar(P1) == Radar::Jammed);
    let storm = w.storm.unwrap();
    assert!(storm.center.distance(V2::new(41.0, 48.0)) < storm.radius);
    assert_eq!(w.radar(P0), Radar::Online);
}

#[test]
fn the_radar_needs_a_spire_and_power_whatever_the_weather() {
    let mut w = arena();
    assert_eq!(w.radar(P0), Radar::NoSpire);
    building(&mut w, P0, StructureKind::Spire, 40, 47);
    assert_eq!(w.radar(P0), Radar::NoPower);
    eastward(&mut w, 1, 48.0);
    // A front still gathering is harmless.
    building(&mut w, P0, StructureKind::Vane, 40, 88);
    run(&mut w, BUILD_TICKS - 1);
    assert_eq!(w.radar(P0), Radar::Online);
}
