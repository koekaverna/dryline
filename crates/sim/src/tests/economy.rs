use super::*;
use crate::{GLEANER_CAPACITY, stats};

fn glass_at(w: &World, x: i32, y: i32) -> u16 {
    w.map.get(Tile::new(x, y)).unwrap().glass
}

#[test]
fn a_gleaner_completes_full_cycles_on_its_own() {
    let mut w = arena();
    building(&mut w, P0, StructureKind::Kiln, 20, 20);
    fill(&mut w, 30, 20, 3, 3, |c| c.glass = 300);
    let g = unit(&mut w, P0, UnitKind::Gleaner, 24.0, 24.0);
    let start = w.players[0].credits;
    let events = run_until(&mut w, 2000, |_, ev| {
        ev.iter()
            .filter(|e| matches!(e, Event::GlassDelivered { .. }))
            .count()
            == 2
    });
    for e in events {
        if let Event::GlassDelivered { owner, amount } = e {
            assert_eq!((owner, amount), (P0, GLEANER_CAPACITY));
        }
    }
    assert_eq!(w.players[0].credits, start + 2 * GLEANER_CAPACITY);
    assert!(w.entity(g).is_some());
    let left: u32 = (30..33)
        .flat_map(|x| (20..23).map(move |y| (x, y)))
        .map(|(x, y)| u32::from(glass_at(&w, x, y)))
        .sum();
    assert!(left <= 2700 - 2 * GLEANER_CAPACITY);
}

#[test]
fn an_exhausted_field_sends_the_gleaner_home_and_to_rest() {
    let mut w = arena();
    building(&mut w, P0, StructureKind::Kiln, 20, 20);
    fill(&mut w, 30, 20, 1, 1, |c| c.glass = 90);
    let g = unit(&mut w, P0, UnitKind::Gleaner, 28.0, 24.0);
    let start = w.players[0].credits;
    run(&mut w, 800);
    assert_eq!(glass_at(&w, 30, 20), 0);
    assert_eq!(w.players[0].credits, start + 90);
    assert_eq!(w.entity(g).unwrap().activity, Activity::Idle);
}

#[test]
fn credits_pay_up_front_and_cancelling_refunds_all() {
    let mut w = arena();
    building(&mut w, P0, StructureKind::Anchor, 10, 10);
    let start = w.players[0].credits;
    let vane = Kind::Structure(StructureKind::Vane);
    w.step(&[(P0, Command::Build(vane))]);
    assert_eq!(w.players[0].credits, start - stats(vane).cost);
    run(&mut w, 30);
    w.step(&[(P0, Command::CancelBuild(vane))]);
    assert_eq!(w.players[0].credits, start);
    assert!(w.players[0].structure_job.is_none());
}

#[test]
fn prerequisites_are_enforced() {
    let mut w = arena();
    building(&mut w, P0, StructureKind::Anchor, 10, 10);
    w.step(&[
        (P0, Command::Build(Kind::Structure(StructureKind::Kiln))),
        (P0, Command::Build(Kind::Unit(UnitKind::Jackal))),
    ]);
    assert!(w.players[0].structure_job.is_none());
    assert!(w.players[0].unit_queue.is_empty());
}

#[test]
fn placement_rules_and_a_free_gleaner_with_the_kiln() {
    let mut w = arena();
    building(&mut w, P0, StructureKind::Anchor, 10, 10);
    building(&mut w, P0, StructureKind::Vane, 14, 10);
    rock(&mut w, 8, 14, 12, 6);
    rock(&mut w, 40, 40, 6, 6);
    let kiln = StructureKind::Kiln;
    assert_eq!(
        w.can_place(P0, kiln, Tile::new(10, 15)),
        Err(PlaceError::NothingReady)
    );
    w.step(&[(P0, Command::Build(Kind::Structure(kiln)))]);
    let events = run_until(&mut w, 400, |w, _| {
        w.players[0].structure_job.unwrap().ready
    });
    assert!(events.contains(&Event::StructureReady {
        owner: P0,
        kind: kiln
    }));
    assert_eq!(
        w.can_place(P0, kiln, Tile::new(-1, 0)),
        Err(PlaceError::OutOfBounds)
    );
    assert_eq!(
        w.can_place(P0, kiln, Tile::new(30, 30)),
        Err(PlaceError::NeedsRock)
    );
    assert_eq!(
        w.can_place(P0, kiln, Tile::new(11, 11)),
        Err(PlaceError::NeedsRock)
    );
    assert_eq!(
        w.can_place(P0, kiln, Tile::new(40, 40)),
        Err(PlaceError::TooFarFromBase)
    );
    rock(&mut w, 10, 10, 3, 6);
    assert_eq!(
        w.can_place(P0, kiln, Tile::new(10, 12)),
        Err(PlaceError::Occupied)
    );
    let at = Tile::new(10, 15);
    assert_eq!(w.can_place(P0, kiln, at), Ok(()));
    w.step(&[(P0, Command::Place { kind: kiln, at })]);
    assert!(matches!(
        w.entities.last().unwrap().activity,
        Activity::Constructing(_)
    ));
    let events = run_until(&mut w, 200, |w, _| {
        w.entities
            .iter()
            .any(|e| e.kind == Kind::Unit(UnitKind::Gleaner))
    });
    assert!(events.iter().any(|e| matches!(
        e,
        Event::UnitReady {
            kind: UnitKind::Gleaner,
            ..
        }
    )));
}

#[test]
fn produced_units_leave_the_foundry_for_the_rally_point() {
    let mut w = arena();
    let foundry = building(&mut w, P0, StructureKind::Foundry, 10, 10);
    building(&mut w, P0, StructureKind::Vane, 14, 10);
    let rally = V2::new(30.0, 12.0);
    w.step(&[
        (
            P0,
            Command::SetRally {
                structure: foundry,
                to: rally,
            },
        ),
        (P0, Command::Build(Kind::Unit(UnitKind::Jackal))),
    ]);
    run(&mut w, 400);
    let jackal = w
        .entities
        .iter()
        .find(|e| e.kind == Kind::Unit(UnitKind::Jackal))
        .unwrap();
    assert!(jackal.pos.distance(rally) < 0.5, "{:?}", jackal.pos);
}

#[test]
fn a_power_shortage_warns_once_and_halves_production() {
    let mut w = arena();
    building(&mut w, P0, StructureKind::Anchor, 10, 10);
    building(&mut w, P0, StructureKind::Kiln, 14, 10);
    let events = run(&mut w, 10);
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::LowPower { .. }))
            .count(),
        1
    );
    w.step(&[(P0, Command::Build(Kind::Structure(StructureKind::Vane)))]);
    let events = run(&mut w, 100);
    assert!(!events.iter().any(|e| matches!(e, Event::LowPower { .. })));
    let done = w.players[0].structure_job.unwrap().done_ticks;
    assert!((49..=51).contains(&done), "{done}");
}

#[test]
fn selling_refunds_half_and_losing_every_structure_is_defeat_once() {
    let mut w = arena();
    let anchor = building(&mut w, P0, StructureKind::Anchor, 10, 10);
    building(&mut w, P1, StructureKind::Anchor, 70, 70);
    w.no_defeat = false;
    let start = w.players[0].credits;
    w.step(&[(P0, Command::Sell(anchor))]);
    assert_eq!(w.players[0].credits, start + 1500);
    let mut events = w.drain_events();
    events.extend(run(&mut w, 50));
    assert_eq!(
        events
            .iter()
            .filter(|e| **e == Event::Defeated { player: P0 })
            .count(),
        1
    );
    assert!(w.players[0].defeated);
    assert!(!w.players[1].defeated);
}
