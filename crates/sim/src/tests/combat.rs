use super::*;

#[test]
fn a_mastiff_destroys_a_jackal_and_reports_it() {
    let mut w = arena();
    let a = unit(&mut w, P0, UnitKind::Mastiff, 20.0, 20.0);
    let b = unit(&mut w, P1, UnitKind::Jackal, 24.0, 20.0);
    let events = run_until(&mut w, 400, |w, _| w.entity(b).is_none());
    assert!(w.entity(a).is_some());
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Shot { shooter, .. } if *shooter == a))
    );
    assert!(events.iter().any(|e| matches!(e, Event::Impact { .. })));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Destroyed { id, .. } if *id == b))
    );
}

#[test]
fn attack_move_engages_on_the_way_then_carries_on() {
    let mut w = arena();
    let ids: Vec<_> = (0..3)
        .map(|i| unit(&mut w, P0, UnitKind::Mastiff, 10.0, 20.0 + i as f32 * 1.5))
        .collect();
    let victim = unit(&mut w, P1, UnitKind::Jackal, 30.0, 22.0);
    let to = V2::new(45.0, 21.0);
    w.step(&[(
        P0,
        Command::AttackMove {
            units: ids.clone(),
            to,
        },
    )]);
    run(&mut w, 900);
    assert!(w.entity(victim).is_none());
    for id in ids {
        assert!(
            w.entity(id).unwrap().pos.distance(to) < 4.0,
            "{:?}",
            w.entity(id).unwrap().pos
        );
    }
}

#[test]
fn an_explicit_attack_chases_its_target() {
    let mut w = arena();
    let a = unit(&mut w, P0, UnitKind::Jackal, 20.0, 20.0);
    let b = unit(&mut w, P1, UnitKind::Gleaner, 27.0, 20.0);
    run(&mut w, 4);
    w.step(&[(
        P0,
        Command::Attack {
            units: vec![a],
            target: b,
        },
    )]);
    run_until(&mut w, 1600, |w, _| w.entity(b).is_none());
}

#[test]
fn a_heron_backs_away_from_point_blank_targets_before_firing() {
    let mut w = arena();
    let heron = unit(&mut w, P0, UnitKind::Heron, 30.0, 30.0);
    let target = unit(&mut w, P1, UnitKind::Gleaner, 32.0, 30.0);
    run(&mut w, 4);
    w.step(&[(
        P0,
        Command::Attack {
            units: vec![heron],
            target,
        },
    )]);
    let events = run_until(&mut w, 300, |_, ev| {
        ev.iter().any(|e| matches!(e, Event::Shot { .. }))
    });
    let Some(Event::Shot { from, to, .. }) =
        events.iter().find(|e| matches!(e, Event::Shot { .. }))
    else {
        unreachable!()
    };
    assert!(
        from.distance(*to) >= 4.0,
        "fired from {}",
        from.distance(*to)
    );
}

#[test]
fn splash_hurts_neighbours_but_never_friends() {
    let mut w = arena();
    unit(&mut w, P0, UnitKind::Heron, 20.0, 30.0);
    let friend = unit(&mut w, P0, UnitKind::Gleaner, 29.0, 31.2);
    let a = unit(&mut w, P1, UnitKind::Gleaner, 29.0, 30.0);
    let b = unit(&mut w, P1, UnitKind::Gleaner, 30.3, 30.0);
    run_until(&mut w, 200, |_, ev| {
        ev.iter().any(|e| matches!(e, Event::Impact { .. }))
    });
    let hp = |id| w.entity(id).unwrap().hp;
    assert!(hp(a) < 420.0 && hp(b) < 420.0);
    assert_eq!(hp(friend), 420.0);
}

#[test]
fn idle_units_defend_themselves_even_against_fire_from_beyond_sight() {
    let mut w = arena();
    // Three, because a Heron is more than a match for one.
    let guards = [29.0, 30.5, 32.0].map(|y| unit(&mut w, P0, UnitKind::Mastiff, 30.5, y));
    // A building out of the guards' reach spots for a Heron they cannot see.
    building(&mut w, P1, StructureKind::Anchor, 29, 37);
    let heron = unit(&mut w, P1, UnitKind::Heron, 40.5, 30.5);
    run(&mut w, 8);
    assert_eq!(w.visibility(P0, Tile::new(40, 30)), Visibility::Hidden);
    run_until(&mut w, 600, |w, _| w.entity(heron).is_none());
    assert!(guards.iter().any(|&g| w.entity(g).is_some()));
}

#[test]
fn idle_units_engage_whatever_comes_into_range() {
    let mut w = arena();
    unit(&mut w, P0, UnitKind::Mastiff, 30.0, 30.0);
    let intruder = unit(&mut w, P1, UnitKind::Gleaner, 34.0, 30.0);
    run_until(&mut w, 600, |w, _| w.entity(intruder).is_none());
}

#[test]
fn under_attack_is_rate_limited() {
    let mut w = arena();
    unit(&mut w, P0, UnitKind::Jackal, 20.0, 20.0);
    unit(&mut w, P1, UnitKind::Gleaner, 23.0, 20.0);
    let events = run(&mut w, 190);
    let alerts = events
        .iter()
        .filter(|e| matches!(e, Event::UnderAttack { owner, .. } if *owner == P1))
        .count();
    assert_eq!(alerts, 1);
}

#[test]
fn a_lance_fires_only_while_powered() {
    let mut w = arena();
    building(&mut w, P0, StructureKind::Lance, 30, 30);
    let target = unit(&mut w, P1, UnitKind::Gleaner, 34.0, 30.5);
    run(&mut w, 100);
    assert_eq!(w.entity(target).unwrap().hp, 420.0);
    building(&mut w, P0, StructureKind::Vane, 24, 30);
    run(&mut w, 100);
    assert!(w.entity(target).unwrap().hp < 420.0);
}

#[test]
fn orders_for_other_players_units_are_ignored() {
    let mut w = arena();
    let theirs = unit(&mut w, P1, UnitKind::Jackal, 20.0, 20.0);
    w.step(&[(
        P0,
        Command::Move {
            units: vec![theirs],
            to: V2::new(60.0, 60.0),
        },
    )]);
    run(&mut w, 40);
    assert_eq!(w.entity(theirs).unwrap().pos, V2::new(20.0, 20.0));
}
