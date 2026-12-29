//! Measurements behind two complaints of a player.

use super::*;
use std::collections::HashMap;

/// Computer attackers inside the enemy base: how long they stand there doing nothing.
#[test]
#[ignore = "a measurement"]
fn idle_in_the_enemy_base() {
    let handles: Vec<_> = (1..=12u64)
        .map(|seed| {
            std::thread::spawn(move || {
                let mut w = World::skirmish(seed, Faction::Meridian, Faction::Cinder);
                w.players[0].is_ai = true;
                // [calm, storm near] x [ticks there, ticks idle]
                let mut t = [[0u32; 2]; 2];
                for _ in 0..25 * 60 * TICK_HZ as u64 {
                    w.step(&[]);
                    w.drain_events();
                    for e in &w.entities {
                        let Kind::Unit(k) = e.kind else { continue };
                        if k == UnitKind::Gleaner {
                            continue;
                        }
                        let close = w.entities.iter().any(|s| {
                            s.owner != e.owner
                                && matches!(s.kind, Kind::Structure(_))
                                && s.pos.distance(e.pos) < 12.0
                        });
                        if close {
                            let near = usize::from(w.storm_eta(e.pos).is_some_and(|s| s < 40.0));
                            t[near][0] += 1;
                            t[near][1] += u32::from(e.activity == Activity::Idle);
                        }
                    }
                }
                t
            })
        })
        .collect();
    let mut sum = [[0u32; 2]; 2];
    for h in handles {
        let t = h.join().unwrap();
        for a in 0..2 {
            for b in 0..2 {
                sum[a][b] += t[a][b];
            }
        }
    }
    for (name, [there, idle]) in ["calm", "storm"].iter().zip(sum) {
        println!(
            "IDLE {name}: {:.0} unit-seconds near enemy buildings, {:.1}% idle",
            there as f32 / 20.0,
            100.0 * idle as f32 / there.max(1) as f32
        );
    }
}

/// How often enemy units blink at the edge of sight, and for how long they are gone.
#[test]
#[ignore = "a measurement"]
fn blinking_units() {
    let handles: Vec<_> = (1..=8u64)
        .map(|seed| {
            std::thread::spawn(move || {
                let mut w = World::skirmish(seed, Faction::Meridian, Faction::Cinder);
                w.players[0].is_ai = true;
                let mut last: HashMap<EntityId, (u64, V2)> = HashMap::new();
                // REAL=1 measures bare sight, without what is shown for a moment longer.
                let bare = std::env::var_os("REAL").is_some();
                let mut gaps: Vec<(u64, f32)> = Vec::new();
                for _ in 0..15 * 60 * TICK_HZ as u64 {
                    w.step(&[]);
                    w.drain_events();
                    for e in w
                        .entities
                        .iter()
                        .filter(|e| e.owner == P1 && matches!(e.kind, Kind::Unit(_)))
                    {
                        let visible = if bare {
                            w.can_see(P0, e)
                        } else {
                            w.shows(P0, e)
                        };
                        if visible
                            && let Some((tick, at)) = last.insert(e.id, (w.tick, e.pos))
                            && w.tick - tick > 1
                        {
                            gaps.push((w.tick - tick, at.distance(e.pos)));
                        }
                    }
                }
                gaps
            })
        })
        .collect();
    let gaps: Vec<(u64, f32)> = handles
        .into_iter()
        .flat_map(|h| h.join().unwrap())
        .collect();
    for limit in [5, 10, 20, 30, 40, 60, 100, 200] {
        let short = gaps.iter().filter(|g| g.0 <= limit).count();
        let still = gaps.iter().filter(|g| g.0 <= limit && g.1 < 0.3).count();
        println!(
            "BLINK gone up to {:.2} s: {short} times, {still} of them hardly moved",
            limit as f32 / 20.0
        );
    }
    println!("BLINK {} in all, over 8 matches of 15 min", gaps.len());
}

/// "If the storm does not cover the machines, their logic is paused: no moving, no shooting."
/// Computer fighters with an enemy close by, sorted by where the storm is.
#[test]
#[ignore = "a measurement"]
fn frozen_beside_a_storm() {
    const PLACES: [&str; 3] = ["no storm", "storm beside", "inside the storm"];
    #[derive(Default, Clone, Copy)]
    struct Count {
        close: u32,
        idle: u32,
        in_range: u32,
        silent: u32,
        long: u32,
    }
    // The defender gives up after a while, as a losing player does.
    let handles: Vec<_> = (1..=24u64)
        .map(|seed| {
            std::thread::spawn(move || {
                let mut w = World::skirmish(seed, Faction::Meridian, Faction::Cinder);
                let mut count = [Count::default(); 3];
                let mut run: HashMap<EntityId, u32> = HashMap::new();
                for _ in 0..25 * 60 * TICK_HZ as u64 {
                    w.players[0].is_ai = w.tick < 7 * 60 * TICK_HZ as u64;
                    w.step(&[]);
                    w.drain_events();
                    for e in w.entities.iter().filter(|e| e.owner == P1) {
                        let Some(weapon) = stats(e.kind).weapon else {
                            continue;
                        };
                        if !matches!(e.kind, Kind::Unit(_)) {
                            continue;
                        }
                        let place = match w.storm {
                            Some(s) if s.center.distance(e.pos) < s.radius => 2,
                            Some(s) if s.center.distance(e.pos) < s.radius + 20.0 => 1,
                            _ => 0,
                        };
                        let c = &mut count[place];
                        let seen = |o: &&Entity| o.owner != e.owner && w.can_see(e.owner, o);
                        let gap = |o: &Entity| o.pos.distance(e.pos);
                        let idle = e.activity == Activity::Idle;
                        if w.entities.iter().filter(seen).any(|o| gap(o) < 12.0) {
                            c.close += 1;
                            c.idle += u32::from(idle);
                        }
                        let target =
                            |o: &Entity| (weapon.min_range..weapon.range).contains(&gap(o));
                        if w.entities.iter().filter(seen).any(target) {
                            c.in_range += 1;
                            c.silent += u32::from(idle);
                        }
                        // Standing there for four seconds is what a player calls frozen.
                        let known = |o: &&Entity| o.owner != e.owner && gap(o) < 12.0;
                        let still = run.entry(e.id).or_default();
                        *still = if idle && w.entities.iter().any(|o| known(&o)) {
                            *still + 1
                        } else {
                            0
                        };
                        c.long += u32::from(*still == 4 * TICK_HZ);
                    }
                }
                count
            })
        })
        .collect();
    let mut sum = [Count::default(); 3];
    for h in handles {
        for (s, c) in sum.iter_mut().zip(h.join().unwrap()) {
            s.close += c.close;
            s.idle += c.idle;
            s.in_range += c.in_range;
            s.silent += c.silent;
            s.long += c.long;
        }
    }
    let percent = |a: u32, b: u32| 100.0 * a as f32 / b.max(1) as f32;
    for (name, c) in PLACES.iter().zip(sum) {
        println!(
            "FROZEN {name}: {} unit-seconds with an enemy in sight, {:.1}% idle; {:.1}% silent with a target in range; {} times frozen for 4 s",
            c.close / TICK_HZ,
            percent(c.idle, c.close),
            percent(c.silent, c.in_range),
            c.long
        );
    }
}
