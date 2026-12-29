use super::*;

const MINUTE: u64 = 60 * TICK_HZ as u64;

/// Plays until someone is defeated, returning the minute it happened.
fn play(mut w: World, limit_minutes: u64) -> (World, Option<(PlayerId, f32)>) {
    // Units and structures lost by each side.
    let mut lost = [[0; 2]; 2];
    let mut storms = 0;
    let mut result = None;
    for _ in 0..limit_minutes * MINUTE {
        w.step(&[]);
        for e in w.drain_events() {
            match e {
                Event::Destroyed { owner, kind, .. } => {
                    lost[owner.0 as usize][matches!(kind, Kind::Structure(_)) as usize] += 1
                }
                Event::StormRising => storms += 1,
                Event::Defeated { player } => {
                    result = Some((player, w.tick as f32 / MINUTE as f32))
                }
                _ => {}
            }
        }
        if result.is_some() {
            break;
        }
    }
    println!("losses (units, structures): {lost:?}, storms {storms}");
    (w, result)
}

fn count(w: &World, owner: PlayerId, kind: Kind) -> usize {
    w.entities
        .iter()
        .filter(|e| e.owner == owner && e.kind == kind)
        .count()
}

#[test]
fn the_ai_builds_a_working_base() {
    let mut w = World::skirmish(3, Faction::Meridian, Faction::Cinder);
    run(&mut w, 4 * MINUTE);
    for s in [
        StructureKind::Vane,
        StructureKind::Kiln,
        StructureKind::Foundry,
        StructureKind::Lance,
    ] {
        assert!(count(&w, P1, Kind::Structure(s)) >= 1, "missing {s:?}");
    }
    assert!(count(&w, P1, Kind::Unit(UnitKind::Gleaner)) >= 2);
    let p = &w.players[1];
    assert!(p.power_made >= p.power_used);
}

fn beats_idle(seed: u64) {
    let (w, end) = play(
        World::skirmish(seed, Faction::Meridian, Faction::Cinder),
        20,
    );
    let (loser, at) =
        end.unwrap_or_else(|| panic!("seed {seed}: no result, entities {}", w.entities.len()));
    println!("seed {seed}: AI beat an idle player at {at:.1} min");
    assert_eq!(loser, P0);
}

#[test]
fn ai_defeats_an_idle_player_seed_1() {
    beats_idle(1);
}

#[test]
fn ai_defeats_an_idle_player_seed_2() {
    beats_idle(2);
}

#[test]
fn ai_defeats_an_idle_player_seed_7() {
    beats_idle(7);
}

fn duel(seed: u64, a: Faction, b: Faction) {
    let mut w = World::skirmish(seed, a, b);
    w.players[0].is_ai = true;
    let (w, end) = play(w, 40);
    let army = |p| {
        w.entities
            .iter()
            .filter(|e| e.owner == p && matches!(e.kind, Kind::Unit(_)))
            .count()
    };
    let base = |p| {
        w.entities
            .iter()
            .filter(|e| e.owner == p && matches!(e.kind, Kind::Structure(_)))
            .count()
    };
    println!(
        "seed {seed} {a:?} v {b:?}: {end:?}; units {}/{}, structures {}/{}",
        army(P0),
        army(P1),
        base(P0),
        base(P1)
    );
    assert!(end.is_some(), "no winner");
}

#[test]
fn two_ais_finish_a_match_seed_1() {
    duel(1, Faction::Meridian, Faction::Cinder);
}

#[test]
fn two_ais_finish_a_match_seed_2() {
    duel(2, Faction::Cinder, Faction::Windward);
}

#[test]
fn two_ais_finish_a_match_seed_3() {
    duel(3, Faction::Windward, Faction::Meridian);
}

#[test]
fn two_ais_finish_a_match_seed_4() {
    duel(4, Faction::Meridian, Faction::Meridian);
}

#[test]
fn two_ais_finish_a_match_seed_5() {
    duel(5, Faction::Cinder, Faction::Cinder);
}

#[test]
fn the_ai_rebuilds_what_it_loses() {
    let mut w = World::skirmish(3, Faction::Meridian, Faction::Cinder);
    run(&mut w, 3 * MINUTE);
    for e in &mut w.entities {
        if e.owner == P1
            && matches!(
                e.kind,
                Kind::Structure(StructureKind::Vane | StructureKind::Foundry)
            )
        {
            e.hp = 0.0;
        }
    }
    w.step(&[]);
    assert_eq!(count(&w, P1, Kind::Structure(StructureKind::Foundry)), 0);
    run(&mut w, 2 * MINUTE);
    assert!(count(&w, P1, Kind::Structure(StructureKind::Foundry)) >= 1);
    assert!(count(&w, P1, Kind::Structure(StructureKind::Vane)) >= 1);
}

#[test]
fn the_ai_sends_its_army_at_intruders() {
    let mut w = World::skirmish(3, Faction::Meridian, Faction::Cinder);
    run(&mut w, 2 * MINUTE);
    let anchor = w
        .entities
        .iter()
        .find(|e| e.owner == P1 && e.kind == Kind::Structure(StructureKind::Anchor))
        .unwrap()
        .pos;
    let intruder = unit(
        &mut w,
        P0,
        UnitKind::Gleaner,
        anchor.x - 5.0,
        anchor.y - 5.0,
    );
    // Parked, so it cannot wander out of reach on its own.
    w.step(&[(
        P0,
        Command::Stop {
            units: vec![intruder],
        },
    )]);
    run_until(&mut w, MINUTE, |w, _| w.entity(intruder).is_none());
}

/// Flat ground with a computer player based in the far corner.
fn outpost() -> World {
    let mut w = arena();
    w.players[1].is_ai = true;
    building(&mut w, P1, StructureKind::Anchor, 78, 78);
    w
}

fn soldiers(w: &mut World, owner: PlayerId, n: usize, x: f32, y: f32) -> Vec<EntityId> {
    (0..n)
        .map(|k| {
            unit(
                w,
                owner,
                UnitKind::Mastiff,
                x + (k % 5) as f32 * 1.3,
                y + (k / 5) as f32 * 1.3,
            )
        })
        .collect()
}

fn centre(w: &World, ids: &[EntityId]) -> V2 {
    let alive: Vec<V2> = ids
        .iter()
        .filter_map(|&id| w.entity(id))
        .map(|e| e.pos)
        .collect();
    alive.iter().fold(V2::default(), |a, &p| a + p) * (1.0 / alive.len() as f32)
}

#[test]
fn the_ai_gathers_in_front_of_its_base_not_among_the_buildings() {
    let mut w = World::skirmish(3, Faction::Meridian, Faction::Cinder);
    run(&mut w, 6 * MINUTE + MINUTE / 2);
    let army: Vec<&Entity> = w
        .entities
        .iter()
        .filter(|e| e.owner == P1 && matches!(e.kind, Kind::Unit(k) if k != UnitKind::Gleaner))
        .collect();
    assert!(army.len() >= 6, "{}", army.len());
    let crowding = army
        .iter()
        .filter(|u| {
            w.entities.iter().any(|s| {
                s.owner == P1
                    && matches!(s.kind, Kind::Structure(_))
                    && crate::world::surface_distance(u.pos, s) < 1.5
            })
        })
        .count();
    assert!(
        crowding * 5 <= army.len(),
        "{crowding} of {} among buildings",
        army.len()
    );
    let [home, enemy] = [w.map.base_sites()[1], w.map.base_sites()[0]];
    let mean = army.iter().fold(V2::default(), |a, e| a + e.pos) * (1.0 / army.len() as f32);
    assert!(mean.distance(enemy) < home.distance(enemy) - 4.0);
}

#[test]
fn the_ai_holds_its_wave_until_the_storm_has_passed() {
    let mut w = outpost();
    let army = soldiers(&mut w, P1, 10, 66.0, 66.0);
    rock(&mut w, 60, 60, 30, 30);
    w.tick = 8 * MINUTE;
    w.weather = crate::storm::Weather::new(1.0);
    // Straight across the road to the enemy.
    w.launch(V2::new(0.0, 48.0), V2::new(96.0, 48.0));
    run(&mut w, 20 * u64::from(TICK_HZ));
    assert!(w.ai[1].attackers.is_empty(), "launched into the storm");
    run_until(&mut w, 3 * MINUTE, |w, _| w.storm.is_none());
    run(&mut w, 5 * u64::from(TICK_HZ));
    assert!(!w.ai[1].attackers.is_empty());
    assert!(army.iter().all(|&id| w.entity(id).is_some()));
}

/// A player saw the attackers in their base freeze until the storm had gone by.
#[test]
fn the_ai_presses_its_attack_while_a_storm_crosses_the_base() {
    let mut w = outpost();
    rock(&mut w, 8, 8, 34, 34);
    let mut targets = Vec::new();
    for y in [12, 22, 32] {
        for x in [12, 22, 32] {
            targets.push(building(&mut w, P0, StructureKind::Foundry, x, y));
        }
    }
    let attackers = soldiers(&mut w, P1, 8, 26.0, 28.0);
    w.ai[1].attackers = attackers.clone();
    w.weather = crate::storm::Weather::new(1.0);
    w.launch(V2::new(0.0, 24.0), V2::new(96.0, 24.0));
    let (mut idle, mut total, mut frozen, mut longest) = (0, 0, 0, 0);
    while w.storm.is_some() && targets.iter().any(|&t| w.entity(t).is_some()) {
        run(&mut w, 1);
        let resting = |id: &EntityId| w.entity(*id).is_some_and(|e| e.activity == Activity::Idle);
        let still = attackers.iter().filter(|id| resting(id)).count();
        idle += still;
        total += attackers.len();
        frozen = if still * 2 > attackers.len() {
            frozen + 1
        } else {
            0
        };
        longest = longest.max(frozen);
    }
    let left = targets.iter().filter(|&&t| w.entity(t).is_some()).count();
    println!(
        "STORM RAID: idle {:.0}%, most of them frozen for {:.1} s at worst, {left} of 9 buildings left",
        100.0 * idle as f32 / total as f32,
        longest as f32 / TICK_HZ as f32
    );
    assert!(longest < 4 * TICK_HZ, "frozen for {longest} ticks");
}

#[test]
fn a_badly_outmatched_ai_group_falls_back() {
    let mut w = outpost();
    let scouts = soldiers(&mut w, P1, 2, 30.0, 30.0);
    w.ai[1].attackers = scouts.clone();
    soldiers(&mut w, P0, 8, 22.0, 27.0);
    run(&mut w, 15 * u64::from(TICK_HZ));
    assert!(w.ai[1].attackers.is_empty());
    assert!(centre(&w, &scouts).distance(V2::new(30.0, 30.0)) > 10.0);
}

#[test]
fn the_ai_focuses_its_fire() {
    let mut w = outpost();
    soldiers(&mut w, P1, 5, 60.0, 60.0);
    let healthy = unit(&mut w, P0, UnitKind::Mastiff, 61.0, 56.0);
    let wounded = unit(&mut w, P0, UnitKind::Mastiff, 64.0, 56.0);
    let i = w.index_of(wounded).unwrap();
    w.entities[i].hp = 150.0;
    run(&mut w, 2 * u64::from(TICK_HZ) + 10);
    let on = |t| {
        w.entities
            .iter()
            .filter(|e| e.activity == Activity::Attacking(t))
            .filter(|e| e.owner == P1)
            .count()
    };
    assert!(
        w.entity(wounded).is_none() || on(wounded) >= 3,
        "{} on wounded, {} on healthy",
        on(wounded),
        on(healthy)
    );
}

#[test]
fn the_ai_spends_a_large_credit_pile() {
    let mut w = World::skirmish(3, Faction::Meridian, Faction::Cinder);
    run(&mut w, 3 * MINUTE);
    w.players[1].credits = 30_000;
    run(&mut w, 3 * MINUTE);
    assert!(w.players[1].credits < 18_000, "{}", w.players[1].credits);
    assert!(count(&w, P1, Kind::Structure(StructureKind::Foundry)) >= 3);
    assert!(count(&w, P1, Kind::Structure(StructureKind::Vane)) >= 2);
}

#[test]
fn the_ai_sends_gleaners_to_the_glass_a_storm_left() {
    let mut w = outpost();
    rock(&mut w, 68, 68, 24, 24);
    let g = unit(&mut w, P1, UnitKind::Gleaner, 76.0, 76.0);
    w.weather = crate::storm::Weather::new(1.0);
    // Passes well short of the base, on the AI's side of the map.
    w.launch(V2::new(96.0, 40.0), V2::new(40.0, 96.0));
    run_until(&mut w, 3 * MINUTE, |w, _| w.storm.is_none());
    run(&mut w, u64::from(TICK_HZ) + 5);
    let order = w.minds[&g].order;
    // A full Gleaner unloads first and remembers the field.
    let (crate::mind::Order::Harvest(at) | crate::mind::Order::Return(at)) = order else {
        panic!("{order:?}")
    };
    assert!(at.center().distance(V2::new(68.0, 68.0)) < 25.0, "{at:?}");
}
