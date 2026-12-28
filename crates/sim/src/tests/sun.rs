use super::*;
use crate::sun::{CHARGE, CORE, FALL, RADIUS};

const FULL: u32 = (CHARGE as u32) * TICK_HZ;
const FALL_TICKS: u64 = FALL as u64 * TICK_HZ as u64;
const SECOND: u64 = TICK_HZ as u64;
const MINUTE: u64 = 60 * SECOND;
const CRUCIBLE: Kind = Kind::Structure(StructureKind::Crucible);

/// A powered Crucible for `owner` with its top-left tile at `(x, y)`.
fn crucible(w: &mut World, owner: PlayerId, x: i32, y: i32) -> EntityId {
    building(w, owner, StructureKind::Vane, x - 3, y);
    building(w, owner, StructureKind::Vane, x - 3, y + 3);
    building(w, owner, StructureKind::Crucible, x, y)
}

fn charged(w: &mut World, id: EntityId) {
    w.charges.insert(id, FULL);
}

fn kindle(w: &mut World, owner: PlayerId, id: EntityId, at: V2) -> Vec<Event> {
    w.step(&[(owner, Command::Kindle { crucible: id, at })]);
    w.drain_events()
}

fn hp(w: &World, id: EntityId) -> f32 {
    w.entity(id).map_or(0.0, |e| e.hp)
}

fn pos(w: &World, id: EntityId) -> V2 {
    w.entity(id).expect("alive").pos
}

fn until_burst(w: &mut World) -> Vec<Event> {
    run_until(w, 2 * FALL_TICKS, |_, events| {
        events.iter().any(|e| matches!(e, Event::SunBurst { .. }))
    })
}

#[test]
fn charges_in_five_minutes_of_power() {
    let mut w = arena();
    let id = crucible(&mut w, P0, 10, 10);
    let events = run(&mut w, u64::from(FULL) - 1);
    assert!(w.charge(id).unwrap() < 1.0 && !w.can_kindle(P0, id));
    assert!(!events.iter().any(|e| matches!(e, Event::SunCharged { .. })));
    let events = run(&mut w, 1);
    assert_eq!(w.charge(id), Some(1.0));
    assert!(events.contains(&Event::SunCharged { owner: P0, id }));
    assert!(w.can_kindle(P0, id));
    let vane = w.entities.iter().find(|e| e.kind != CRUCIBLE).unwrap().id;
    assert_eq!(w.charge(vane), None);
}

#[test]
fn a_shortage_pauses_the_charge_and_blocks_the_launch() {
    let mut w = arena();
    let id = building(&mut w, P0, StructureKind::Crucible, 10, 10);
    run(&mut w, MINUTE);
    assert_eq!(w.charge(id), Some(0.0));
    let vane = building(&mut w, P0, StructureKind::Vane, 7, 10);
    run(&mut w, MINUTE);
    let held = w.charge(id).unwrap();
    assert!((held - 0.2).abs() < 0.01, "{held}");
    w.step(&[(P0, Command::Sell(vane))]);
    run(&mut w, MINUTE);
    assert!((w.charge(id).unwrap() - held).abs() < 0.001);
    charged(&mut w, id);
    assert!(!w.can_kindle(P0, id));
    kindle(&mut w, P0, id, V2::new(50.0, 50.0));
    assert!(w.suns.is_empty());
}

#[test]
fn only_its_owner_launches_and_only_when_charged() {
    let mut w = arena();
    let id = crucible(&mut w, P0, 10, 10);
    let target = V2::new(50.0, 50.0);
    kindle(&mut w, P0, id, target);
    assert!(w.suns.is_empty(), "uncharged");
    charged(&mut w, id);
    kindle(&mut w, P1, id, target);
    assert!(w.suns.is_empty(), "wrong player");
    kindle(&mut w, P0, id, V2::new(500.0, 50.0));
    kindle(&mut w, P0, id, V2::new(f32::NAN, 50.0));
    assert!(w.suns.is_empty(), "off the map");
    let events = kindle(&mut w, P0, id, target);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::SunKindled { owner: P0, .. }))
    );
    assert_eq!(w.suns.len(), 1);
    assert!(w.charge(id).unwrap() < 0.001, "spent");
}

#[test]
fn one_crucible_each_and_none_when_the_rules_forbid() {
    let order = (P0, Command::Build(CRUCIBLE));
    for allowed in [true, false] {
        let mut w = arena();
        w.rules.small_sun = allowed;
        w.players[0].credits = 20_000;
        for (k, x) in [(StructureKind::Spire, 20), (StructureKind::Vane, 23)] {
            building(&mut w, P0, k, x, 20);
        }
        w.step(std::slice::from_ref(&order));
        assert_eq!(w.players[0].structure_job.is_some(), allowed);
        if allowed {
            w.players[0].structure_job = None;
            crucible(&mut w, P0, 30, 30);
            w.step(std::slice::from_ref(&order));
            assert!(w.players[0].structure_job.is_none(), "a second one");
        }
    }
}

#[test]
fn falls_for_ten_seconds() {
    let mut w = arena();
    let id = crucible(&mut w, P0, 10, 10);
    charged(&mut w, id);
    kindle(&mut w, P0, id, V2::new(50.0, 50.0));
    let launched = w.tick;
    until_burst(&mut w);
    assert_eq!(w.tick - launched + 1, FALL_TICKS);
    assert!(w.suns.is_empty());
}

#[test]
fn a_live_storm_carries_it_downwind() {
    let mut w = arena();
    let id = crucible(&mut w, P0, 10, 80);
    w.launch(V2::new(20.0, 40.0), V2::new(90.0, 40.0));
    w.run_storm();
    w.weather.hold();
    run_until(&mut w, MINUTE, |w, _| w.storm_is_live());
    charged(&mut w, id);
    let aim = w.storm.unwrap().center + V2::new(5.0, 0.0);
    kindle(&mut w, P0, id, aim);
    run(&mut w, FALL_TICKS - 2);
    let drifted = w.suns[0].at - aim;
    assert!(drifted.x > 6.0 && drifted.y.abs() < 0.1, "{drifted:?}");
}

#[test]
fn burns_all_at_the_centre_and_little_at_the_edge() {
    let mut w = arena();
    let id = crucible(&mut w, P0, 10, 10);
    let anchor = building(&mut w, P1, StructureKind::Anchor, 49, 49);
    let own = building(&mut w, P0, StructureKind::Vane, 53, 50);
    let foe = building(&mut w, P1, StructureKind::Vane, 46, 50);
    let edge = building(&mut w, P1, StructureKind::Kiln, 57, 49);
    let clear = building(&mut w, P1, StructureKind::Vane, 62, 50);
    charged(&mut w, id);
    kindle(&mut w, P0, id, V2::new(50.5, 50.5));
    until_burst(&mut w);
    let full = stats(Kind::Structure(StructureKind::Anchor)).hp;
    let left = hp(&w, anchor);
    assert!(left > 0.0 && left < full * 0.1, "anchor keeps {left}");
    assert!(w.entity(own).is_none() && w.entity(foe).is_none());
    let kiln = stats(Kind::Structure(StructureKind::Kiln)).hp;
    assert!(hp(&w, edge) > kiln * 0.5, "{}", hp(&w, edge));
    assert_eq!(hp(&w, clear), 500.0);
}

#[test]
fn idle_units_of_both_sides_get_out_from_under_it() {
    // The launcher's own side first, then the enemy's.
    for side in [P0, P1] {
        let mut w = arena();
        let id = crucible(&mut w, P0, 10, 10);
        let centre = V2::new(50.0, 50.0);
        let runners = [
            unit(&mut w, side, UnitKind::Mastiff, 47.0, 50.0),
            unit(&mut w, side, UnitKind::Gleaner, 50.0, 52.0),
            unit(&mut w, side, UnitKind::Jackal, 51.0, 49.0),
        ];
        let stayer = unit(&mut w, side, UnitKind::Mastiff, 50.0, 49.0);
        w.step(&[]);
        charged(&mut w, id);
        kindle(&mut w, P0, id, centre);
        w.step(&[(
            side,
            Command::Stop {
                units: vec![stayer],
            },
        )]);
        until_burst(&mut w);
        for r in runners {
            let e = w.entity(r).expect("escaped");
            assert!(e.pos.distance(centre) > RADIUS, "{:?}", e.pos);
            assert_eq!(e.hp, stats(e.kind).hp);
        }
        assert!(w.entity(stayer).is_none(), "ordered to stay");
        // And they do not drift back while the crater burns.
        run(&mut w, 20 * SECOND);
        for r in runners {
            assert!(pos(&w, r).distance(centre) > CORE);
        }
    }
}

#[test]
fn crater_burns_then_turns_to_glass() {
    let mut w = arena();
    let id = crucible(&mut w, P0, 10, 10);
    let centre = V2::new(50.0, 50.0);
    rock(&mut w, 50, 50, 1, 1);
    charged(&mut w, id);
    kindle(&mut w, P0, id, centre);
    until_burst(&mut w);
    let victim = unit(&mut w, P1, UnitKind::Mastiff, 49.0, 50.0);
    w.step(&[(
        P1,
        Command::Stop {
            units: vec![victim],
        },
    )]);
    let before = hp(&w, victim);
    run(&mut w, 5 * SECOND);
    assert!(
        before - hp(&w, victim) > 80.0,
        "{}",
        before - hp(&w, victim)
    );
    w.entities.retain(|e| e.id != victim);
    let glass = |w: &World, t| w.map.get(t).unwrap().glass;
    assert_eq!(glass(&w, Tile::new(48, 50)), 0);
    let events = run(&mut w, 40 * SECOND);
    assert_eq!(w.craters[0].heat, 0.0);
    assert!(glass(&w, Tile::new(48, 50)) >= 240);
    assert_eq!(glass(&w, Tile::new(50, 50)), 0, "bedrock stays bare");
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::GlassFormed { .. }))
    );
}

#[test]
fn everybody_sees_where_it_strikes_until_the_crater_dims() {
    let mut w = arena();
    let id = crucible(&mut w, P0, 5, 5);
    charged(&mut w, id);
    let at = V2::new(40.5, 40.5);
    let seen = |w: &World| [0, 1].map(|p: usize| w.fog[p].get(Tile::containing(at)));
    kindle(&mut w, P0, id, at);
    run(&mut w, 8 * SECOND);
    assert_eq!(seen(&w), [Visibility::Hidden; 2], "a launch is no scout");
    until_burst(&mut w);
    run(&mut w, 20 * SECOND);
    assert_eq!(seen(&w), [Visibility::Visible; 2]);
    run(&mut w, 6 * SECOND);
    assert_eq!(seen(&w), [Visibility::Explored; 2]);
}

#[test]
fn gleaners_leave_a_hot_crater_alone() {
    let mut w = arena();
    building(&mut w, P1, StructureKind::Kiln, 70, 49);
    let id = crucible(&mut w, P0, 10, 10);
    fill(&mut w, 48, 48, 5, 5, |c| c.glass = 500);
    fill(&mut w, 62, 48, 3, 3, |c| c.glass = 500);
    let gleaner = unit(&mut w, P1, UnitKind::Gleaner, 50.0, 50.0);
    run(&mut w, 2 * SECOND);
    assert_eq!(w.entity(gleaner).unwrap().activity, Activity::Harvesting);
    charged(&mut w, id);
    kindle(&mut w, P0, id, V2::new(50.0, 50.0));
    until_burst(&mut w);
    for _ in 0..38 * SECOND {
        w.step(&[]);
        let e = w.entity(gleaner).expect("survives");
        if e.activity == Activity::Harvesting {
            assert!(e.pos.distance(V2::new(50.0, 50.0)) > CORE, "{:?}", e.pos);
        }
    }
    assert!(w.entity(gleaner).unwrap().cargo > 0, "found work elsewhere");
}

#[test]
fn selling_losing_or_cancelling_a_crucible() {
    let mut w = arena();
    let id = crucible(&mut w, P0, 10, 10);
    run(&mut w, MINUTE);
    let before = w.players[0].credits;
    w.step(&[(P0, Command::Sell(id))]);
    assert!(w.entity(id).is_none() && w.charge(id).is_none() && w.charges.is_empty());
    assert!(w.players[0].credits > before);

    let id = building(&mut w, P0, StructureKind::Crucible, 10, 10);
    run(&mut w, SECOND);
    let i = w.index_of(id).unwrap();
    w.entities[i].hp = 0.0;
    run(&mut w, 2);
    assert!(w.charges.is_empty() && !w.can_kindle(P0, id));

    building(&mut w, P0, StructureKind::Spire, 20, 20);
    w.players[0].credits = 6000;
    w.step(&[(P0, Command::Build(CRUCIBLE))]);
    assert_eq!(w.players[0].credits, 1000);
    w.step(&[(P0, Command::CancelBuild(CRUCIBLE))]);
    assert_eq!(w.players[0].credits, 6000);
}

#[test]
fn a_launch_replays_exactly() {
    let play = || {
        let mut w = World::skirmish(3, Faction::Meridian, Faction::Cinder);
        let base = w.map.base_sites()[0];
        let id = crucible(&mut w, P0, 10, 10);
        charged(&mut w, id);
        kindle(&mut w, P0, id, base);
        run(&mut w, MINUTE);
        let state: Vec<(EntityId, f32, f32, f32)> = w
            .entities
            .iter()
            .map(|e| (e.id, e.pos.x, e.pos.y, e.hp))
            .collect();
        (state, w.craters.clone())
    };
    assert_eq!(play(), play());
}

/// An unopposed computer that has glimpsed the enemy base. Returns where it
/// launched, if it did within half an hour.
fn left_alone(level: Difficulty, small_sun: bool) -> (World, Option<(f32, V2)>) {
    let mut w = World::skirmish_with(2, Faction::Meridian, Faction::Cinder, level);
    w.rules.small_sun = small_sun;
    w.no_defeat = true;
    w.weather = crate::storm::Weather::never();
    w.ai[1].profile.first_wave = u64::MAX / 2;
    w.ai[1].profile.raid = None;
    let enemy = w.map.base_sites()[0];
    let scout = unit(&mut w, P1, UnitKind::Jackal, enemy.x + 6.0, enemy.y + 6.0);
    // Long enough for the computer to take note of what the scout sees.
    run(&mut w, 2 * SECOND);
    w.entities.retain(|e| e.id != scout);
    for _ in 0..30 * MINUTE {
        w.step(&[]);
        for e in w.drain_events() {
            if let Event::SunKindled { owner: P1, at, .. } = e {
                let minute = w.tick as f32 / MINUTE as f32;
                return (w, Some((minute, at)));
            }
        }
    }
    (w, None)
}

fn computer_launches(level: Difficulty) {
    let (w, launch) = left_alone(level, true);
    let (minute, at) = launch.expect("no launch");
    let bases = w.map.base_sites();
    println!("SUN {level:?} launched at minute {minute:.1} on {at:?}");
    assert!((15.0..28.0).contains(&minute), "{minute}");
    assert!(at.distance(bases[0]) < 14.0, "{at:?} {:?}", bases[0]);
    assert!(!w.low_power(P1), "the base browned out");
}

#[test]
fn normal_computer_builds_and_launches() {
    computer_launches(Difficulty::Normal);
}

#[test]
fn hard_computer_builds_and_launches() {
    computer_launches(Difficulty::Hard);
}

#[test]
fn easy_computer_and_forbidding_rules_mean_no_crucible() {
    for (level, allowed) in [(Difficulty::Easy, true), (Difficulty::Hard, false)] {
        let (w, launch) = left_alone(level, allowed);
        assert!(launch.is_none());
        assert!(!w.entities.iter().any(|e| e.kind == CRUCIBLE));
    }
}

/// A computer with a charged Crucible and a pair of eyes over `(x, y)`.
fn gunner(x: f32, y: f32) -> (World, EntityId) {
    let mut w = arena();
    let id = crucible(&mut w, P1, 80, 80);
    unit(&mut w, P1, UnitKind::Jackal, x, y);
    charged(&mut w, id);
    (w, id)
}

fn orders(w: &mut World) -> Vec<Command> {
    run(w, 4);
    let mut brains = std::mem::take(&mut w.ai);
    let out = brains[1].think(w, P1);
    w.ai = brains;
    out
}

fn launch_of(w: &mut World) -> Option<V2> {
    orders(w).into_iter().find_map(|c| match c {
        Command::Kindle { at, .. } => Some(at),
        _ => None,
    })
}

fn enemy_base(w: &mut World, x: i32, y: i32) {
    building(w, P0, StructureKind::Anchor, x, y);
    building(w, P0, StructureKind::Kiln, x + 4, y);
}

#[test]
fn computer_will_not_burn_its_own_base() {
    let (mut w, _) = gunner(36.0, 30.0);
    enemy_base(&mut w, 30, 30);
    let at = launch_of(&mut w).expect("a clear target");
    assert!(at.distance(V2::new(33.0, 31.0)) < 6.0, "{at:?}");
    building(&mut w, P1, StructureKind::Foundry, 30, 33);
    building(&mut w, P1, StructureKind::Spire, 36, 33);
    assert_eq!(launch_of(&mut w), None);
}

#[test]
fn computer_only_aims_at_what_it_has_seen() {
    let (mut w, _) = gunner(36.0, 70.0);
    enemy_base(&mut w, 30, 30);
    assert_eq!(launch_of(&mut w), None);
}

#[test]
fn computer_aims_upwind_of_a_storm() {
    let (mut w, id) = gunner(36.0, 30.0);
    enemy_base(&mut w, 30, 30);
    w.launch(V2::new(20.0, 31.0), V2::new(90.0, 31.0));
    w.run_storm();
    w.weather.hold();
    run_until(&mut w, MINUTE, |w, _| w.storm_is_live());
    w.players[1].credits = 0;
    let at = launch_of(&mut w).expect("a target");
    assert!(at.x < 32.0, "{at:?}");
    kindle(&mut w, P1, id, at);
    run(&mut w, FALL_TICKS - 2);
    let landing = w.suns[0].at;
    assert!(landing.distance(V2::new(33.0, 31.0)) < 6.0, "{landing:?}");
}

#[test]
fn computer_army_marches_out_from_under_an_enemy_sun() {
    let mut w = arena();
    let id = crucible(&mut w, P0, 10, 10);
    building(&mut w, P1, StructureKind::Anchor, 80, 80);
    let soldier = unit(&mut w, P1, UnitKind::Mastiff, 48.0, 50.0);
    w.step(&[(
        P1,
        Command::AttackMove {
            units: vec![soldier],
            to: V2::new(52.0, 50.0),
        },
    )]);
    charged(&mut w, id);
    kindle(&mut w, P0, id, V2::new(50.0, 50.0));
    w.players[1].is_ai = true;
    until_burst(&mut w);
    assert_eq!(hp(&w, soldier), stats(Kind::Unit(UnitKind::Mastiff)).hp);
}

/// Forty AI-against-AI matches with the Small Sun allowed and forbidden.
/// A measurement, not a check: `-- --ignored --nocapture measure_sun`.
fn measure(first: Difficulty, second: Difficulty) {
    let play = |seed: u64, side: usize, small_sun: bool| {
        let mut w = World::skirmish(seed, Faction::Meridian, Faction::Meridian);
        w.players[0].is_ai = true;
        w.rules.small_sun = small_sun;
        let levels = if side == 0 {
            [first, second]
        } else {
            [second, first]
        };
        w.ai = levels.map(crate::ai::Ai::new).into();
        let mut launches = [0u32; 2];
        for _ in 0..45 * MINUTE {
            w.step(&[]);
            for e in w.drain_events() {
                match e {
                    Event::SunKindled { owner, .. } => launches[owner.0 as usize] += 1,
                    Event::Defeated { player } => {
                        let winner = 1 - player.0 as usize;
                        return (Some(winner), w.tick as f32 / MINUTE as f32, launches);
                    }
                    _ => {}
                }
            }
        }
        (None, 45.0, launches)
    };
    let (mut lengths, mut wins) = ([Vec::new(), Vec::new()], [0u32; 2]);
    let (mut games, mut launches, mut by_winner, mut only_loser, mut flipped) = (0, 0, 0, 0, 0);
    for seed in 101..=120 {
        for side in 0..2 {
            let on = play(seed, side, true);
            let off = play(seed, side, false);
            for (i, game) in [&on, &off].into_iter().enumerate() {
                lengths[i].push(game.1);
                wins[i] += u32::from(game.0 == Some(side));
            }
            flipped += u32::from(on.0 != off.0);
            if let Some(winner) = on.0 {
                let (w, l) = (on.2[winner], on.2[1 - winner]);
                launches += w + l;
                games += u32::from(w + l > 0);
                by_winner += u32::from(w > 0);
                only_loser += u32::from(w == 0 && l > 0);
            }
        }
    }
    for (i, name) in ["on ", "off"].into_iter().enumerate() {
        let l = &mut lengths[i];
        l.sort_by(f32::total_cmp);
        println!(
            "MEASURE {first:?} v {second:?} {name}: {first:?} wins {}/40, mean {:.1} median {:.1} range {:.1}-{:.1} min, over 25 min: {}",
            wins[i],
            l.iter().sum::<f32>() / 40.0,
            l[20],
            l[0],
            l[39],
            l.iter().filter(|&&t| t > 25.0).count(),
        );
    }
    println!(
        "MEASURE {first:?} v {second:?}: matches with a launch {games}, launches {launches}, winner launched {by_winner}, only the loser {only_loser}, result changed {flipped}",
    );
}

#[test]
#[ignore]
fn measure_sun_normal() {
    measure(Difficulty::Normal, Difficulty::Normal);
}

#[test]
#[ignore]
fn measure_sun_hard() {
    measure(Difficulty::Hard, Difficulty::Hard);
}

#[test]
#[ignore]
fn measure_sun_hard_normal() {
    measure(Difficulty::Hard, Difficulty::Normal);
}

#[test]
#[ignore]
fn measure_sun_normal_easy() {
    measure(Difficulty::Normal, Difficulty::Easy);
}
