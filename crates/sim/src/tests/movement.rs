use std::time::Instant;

use super::*;

#[test]
fn fifty_units_reach_a_point_spread_out_and_settle() {
    let mut w = arena();
    let ids: Vec<_> = (0..50)
        .map(|i| {
            unit(
                &mut w,
                P0,
                UnitKind::Mastiff,
                10.0 + (i % 10) as f32 * 1.2,
                10.0 + (i / 10) as f32 * 1.2,
            )
        })
        .collect();
    let to = V2::new(60.0, 50.0);
    w.step(&[(
        P0,
        Command::Move {
            units: ids.clone(),
            to,
        },
    )]);
    run(&mut w, 1500);
    for &id in &ids {
        let e = w.entity(id).unwrap();
        assert!(e.pos.distance(to) < 9.0, "{:?} ended at {:?}", id, e.pos);
        assert_eq!(e.activity, Activity::Idle);
    }
    for (n, &a) in ids.iter().enumerate() {
        for &b in &ids[n + 1..] {
            let d = w.entity(a).unwrap().pos.distance(w.entity(b).unwrap().pos);
            assert!(d > 0.8, "{a:?} and {b:?} overlap: {d}");
        }
    }
    let before: Vec<V2> = w.entities.iter().map(|e| e.pos).collect();
    run(&mut w, 100);
    for (e, p) in w.entities.iter().zip(before) {
        assert!(e.pos.distance(p) < 0.05, "jitter at {:?}", e.pos);
    }
}

#[test]
fn units_drive_around_cliffs_without_entering_them() {
    let mut w = arena();
    fill(&mut w, 30, 0, 2, 80, |c| c.ground = Ground::Cliff);
    let id = unit(&mut w, P0, UnitKind::Jackal, 20.0, 20.0);
    let to = V2::new(45.0, 20.0);
    w.step(&[(
        P0,
        Command::Move {
            units: vec![id],
            to,
        },
    )]);
    for _ in 0..1200 {
        w.step(&[]);
        let t = Tile::containing(w.entity(id).unwrap().pos);
        assert_ne!(w.map.get(t).unwrap().ground, Ground::Cliff);
    }
    assert!(w.entity(id).unwrap().pos.distance(to) < 0.5);
}

#[test]
fn gaps_between_diagonal_cliffs_are_not_cut() {
    let mut w = arena();
    // A diagonal wall touching only at corners.
    for i in 0..96 {
        fill(&mut w, i, 95 - i, 1, 1, |c| c.ground = Ground::Cliff);
    }
    assert!(!w.nav.connected(Tile::new(10, 10), Tile::new(90, 90)));
}

#[test]
fn unreachable_destinations_end_at_the_nearest_reachable_tile() {
    let mut w = arena();
    fill(&mut w, 40, 40, 9, 9, |c| c.ground = Ground::Cliff);
    fill(&mut w, 43, 43, 3, 3, |c| c.ground = Ground::Sand);
    let id = unit(&mut w, P0, UnitKind::Jackal, 20.0, 44.0);
    let to = V2::new(44.5, 44.5);
    w.step(&[(
        P0,
        Command::Move {
            units: vec![id],
            to,
        },
    )]);
    run(&mut w, 800);
    let e = w.entity(id).unwrap();
    assert_eq!(e.activity, Activity::Idle);
    assert!(e.pos.distance(to) < 6.0, "{:?}", e.pos);
}

#[test]
fn previous_position_and_facing_follow_each_tick() {
    let mut w = arena();
    let id = unit(&mut w, P0, UnitKind::Jackal, 20.0, 20.0);
    w.step(&[(
        P0,
        Command::Move {
            units: vec![id],
            to: V2::new(20.0, 60.0),
        },
    )]);
    run(&mut w, 20);
    let last = w.entity(id).unwrap().clone();
    w.step(&[]);
    let now = w.entity(id).unwrap();
    assert_eq!((now.prev_pos, now.prev_facing), (last.pos, last.facing));
    assert!(now.pos.y > last.pos.y);
}

#[test]
fn two_hundred_units_stay_cheap() {
    let mut w = arena();
    let mut groups = [Vec::new(), Vec::new()];
    for i in 0..200 {
        let p = i % 2;
        let n = i / 2;
        let x = if p == 0 { 8.0 } else { 70.0 } + (n % 10) as f32 * 1.3;
        let kind = [UnitKind::Mastiff, UnitKind::Jackal, UnitKind::Heron][n % 3];
        groups[p].push(unit(
            &mut w,
            PlayerId(p as u8),
            kind,
            x,
            20.0 + (n / 10) as f32 * 1.3,
        ));
    }
    // Something to path around.
    fill(&mut w, 46, 10, 3, 30, |c| c.ground = Ground::Cliff);
    let [a, b] = groups;
    w.step(&[
        (
            P0,
            Command::AttackMove {
                units: a,
                to: V2::new(76.0, 27.0),
            },
        ),
        (
            P1,
            Command::AttackMove {
                units: b,
                to: V2::new(14.0, 27.0),
            },
        ),
    ]);
    let ticks = 600;
    let mut worst = 0.0f64;
    let started = Instant::now();
    for _ in 0..ticks {
        let t = Instant::now();
        w.step(&[]);
        worst = worst.max(t.elapsed().as_secs_f64() * 1000.0);
    }
    let mean = started.elapsed().as_secs_f64() * 1000.0 / ticks as f64;
    println!(
        "200 units: mean {mean:.3} ms, worst {worst:.3} ms per tick, {} left",
        w.entities.len()
    );
    // A tick has 50 ms; leave the renderer nearly all of it.
    assert!(mean < 10.0, "mean {mean} ms");
    assert!(worst < 50.0, "worst {worst} ms");
}

#[test]
fn two_hundred_units_crossing_a_real_map_arrive_without_stalls() {
    let mut w = World::skirmish(11, Faction::Meridian, Faction::Cinder);
    w.players[1].is_ai = false;
    w.weather = crate::storm::Weather::never();
    let base = w.map.base_sites()[0];
    let ids: Vec<_> = (0..200)
        .map(|i| {
            unit(
                &mut w,
                P0,
                UnitKind::Jackal,
                base.x - 9.0 + (i % 20) as f32,
                base.y + 5.0 + (i / 20) as f32 * 0.8,
            )
        })
        .collect();
    let to = V2::new(48.0, 48.0);
    let started = Instant::now();
    w.step(&[(
        P0,
        Command::Move {
            units: ids.clone(),
            to,
        },
    )]);
    let order = started.elapsed().as_secs_f64() * 1000.0;
    let mut worst = 0.0f64;
    for _ in 0..1200 {
        let t = Instant::now();
        w.step(&[]);
        worst = worst.max(t.elapsed().as_secs_f64() * 1000.0);
    }
    let far = ids
        .iter()
        .filter(|&&id| w.entity(id).is_some_and(|e| e.pos.distance(to) > 14.0))
        .count();
    println!("real map: order tick {order:.2} ms, worst {worst:.2} ms, {far} stragglers");
    assert!(order < 50.0 && worst < 50.0);
    assert_eq!(far, 0);
}
