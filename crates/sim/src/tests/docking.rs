//! One Gleaner per dock, orderly queues and a way to unload from the first second.

use super::*;
use crate::mind::Order;
use crate::{GLEANER_CAPACITY, World};

/// Full Gleaners beside a dock, told to go and unload.
fn loaded(w: &mut World, n: usize, x: f32, y: f32) -> Vec<EntityId> {
    (0..n)
        .map(|k| {
            let id = unit(
                w,
                P0,
                UnitKind::Gleaner,
                x + (k % 3) as f32 * 1.6,
                y + (k / 3) as f32 * 1.6,
            );
            let i = w.index_of(id).unwrap();
            w.entities[i].cargo = GLEANER_CAPACITY;
            w.order(i, Order::Return(Tile::new(x as i32, y as i32)));
            id
        })
        .collect()
}

fn unloading(w: &World) -> Vec<&Entity> {
    w.entities
        .iter()
        .filter(|e| e.activity == Activity::Unloading)
        .collect()
}

fn delivered(events: &[Event]) -> u32 {
    events
        .iter()
        .filter_map(|e| match e {
            Event::GlassDelivered { amount, .. } => Some(*amount),
            _ => None,
        })
        .sum()
}

#[test]
fn a_queue_of_six_drains_in_order_one_at_a_time() {
    let mut w = arena();
    let kiln = building(&mut w, P0, StructureKind::Kiln, 30, 30);
    let ids = loaded(&mut w, 6, 30.0, 36.0);
    run_until(&mut w, 400, |w, _| w.dock_queue(kiln).len() == 6);
    let queue: Vec<EntityId> = w.dock_queue(kiln).to_vec();
    let mut served = Vec::new();
    for _ in 0..2000 {
        w.step(&[]);
        let now = unloading(&w);
        assert!(now.len() <= 1, "{} unloading at once", now.len());
        if let Some(e) = now.first()
            && served.last() != Some(&e.id)
        {
            served.push(e.id);
        }
        // Waiting is standing still, not unloading.
        for &id in w.dock_queue(kiln).iter().skip(1) {
            assert!(matches!(
                w.entity(id).unwrap().activity,
                Activity::Idle | Activity::Moving
            ));
        }
    }
    assert_eq!(served, queue);
    assert!(ids.iter().all(|&id| w.entity(id).unwrap().cargo == 0));
    assert!(w.dock_queue(kiln).is_empty());
}

#[test]
fn a_full_hopper_takes_several_seconds() {
    let mut w = arena();
    building(&mut w, P0, StructureKind::Kiln, 30, 30);
    loaded(&mut w, 1, 31.0, 34.0);
    run_until(&mut w, 200, |w, _| !unloading(w).is_empty());
    let start = w.tick;
    run_until(&mut w, 400, |w, _| unloading(w).is_empty());
    let seconds = (w.tick - start) as f32 * TICK_SECONDS;
    assert!((6.0..=8.0).contains(&seconds), "{seconds}");
}

/// The queue moves on to another dock when its Kiln goes.
fn survives_losing_the_kiln(sell: bool) {
    let mut w = arena();
    let doomed = building(&mut w, P0, StructureKind::Kiln, 30, 30);
    let other = building(&mut w, P0, StructureKind::Kiln, 46, 30);
    let start = w.players[0].credits;
    loaded(&mut w, 6, 30.0, 36.0);
    run_until(&mut w, 600, |w, _| !unloading(w).is_empty());
    assert!(!w.dock_queue(doomed).is_empty());
    if sell {
        w.step(&[(P0, Command::Sell(doomed))]);
    } else {
        let i = w.index_of(doomed).unwrap();
        w.entities[i].hp = 0.0;
        w.step(&[]);
    }
    assert!(w.dock_queue(doomed).is_empty());
    let refund = w.players[0].credits - start;
    run(&mut w, 2500);
    assert!(w.entities.iter().all(|e| e.cargo == 0));
    assert!(w.players[0].credits >= start + refund + 5 * GLEANER_CAPACITY);
    assert!(w.dock_queue(other).is_empty());
}

#[test]
fn a_destroyed_kiln_does_not_strand_its_queue() {
    survives_losing_the_kiln(false);
}

#[test]
fn a_sold_kiln_does_not_strand_its_queue() {
    survives_losing_the_kiln(true);
}

#[test]
fn the_first_gleaner_delivers_to_the_anchor_before_any_kiln_exists() {
    for seed in 0..5 {
        let mut w = World::skirmish(seed, Faction::Meridian, Faction::Cinder);
        w.players[1].is_ai = false;
        let events = run(&mut w, 90 * u64::from(TICK_HZ));
        assert!(delivered(&events) >= GLEANER_CAPACITY, "seed {seed}");
    }
}

#[test]
fn the_anchor_is_slower_than_a_kiln_and_the_fallback_without_one() {
    let time = |kind| {
        let mut w = arena();
        building(&mut w, P0, kind, 30, 30);
        loaded(&mut w, 1, 31.0, 35.0);
        run_until(&mut w, 800, |_, ev| delivered(ev) > 0);
        w.tick
    };
    assert!(time(StructureKind::Anchor) > time(StructureKind::Kiln) + 5 * u64::from(TICK_HZ));
}

#[test]
fn a_gleaner_weighs_the_queue_against_the_drive() {
    let mut w = arena();
    let near = building(&mut w, P0, StructureKind::Kiln, 30, 30);
    let far = building(&mut w, P0, StructureKind::Kiln, 42, 30);
    let ids = loaded(&mut w, 4, 29.0, 36.0);
    run(&mut w, 100);
    assert!(
        !w.dock_queue(near).is_empty() && !w.dock_queue(far).is_empty(),
        "{:?}",
        ids
    );
}
