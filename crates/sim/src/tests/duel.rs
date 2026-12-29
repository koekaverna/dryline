//! Matches between two people: the digest, the wire format, and commands from a
//! stranger's machine.

use super::*;
use crate::rng::Rng;
use crate::wire::{MAX_COMMANDS, MAX_UNITS, decode, encode};

const RULES: Rules = Rules {
    difficulty: Difficulty::Hard,
    small_sun: true,
};

/// A match some minutes in, with bases and armies on both sides, now in human hands.
fn midgame(seed: u64) -> World {
    let mut w = World::skirmish_by(RULES, seed, Faction::Cinder, Faction::Windward);
    w.players[0].is_ai = true;
    run(&mut w, 8 * 60 * TICK_HZ as u64);
    w.players.iter_mut().for_each(|p| p.is_ai = false);
    assert!(w.players.iter().all(|p| !p.defeated));
    w
}

/// The same with money, power and a charged Crucible for both, so that every command can
/// have an effect.
fn wealthy(seed: u64) -> World {
    let mut w = midgame(seed);
    for (player, y) in [(P0, 36), (P1, 56)] {
        for x in 0..8 {
            building(&mut w, player, StructureKind::Vane, 30 + x * 3, y);
        }
        let id = building(&mut w, player, StructureKind::Crucible, 56, y);
        w.charges.insert(id, 1_000_000);
        w.players[player.0 as usize].credits = 50_000;
    }
    w
}

fn kinds() -> Vec<Kind> {
    (0..=u8::MAX)
        .filter_map(|n| match decode(&[5, n])?.pop()? {
            Command::Build(kind) => Some(kind),
            _ => None,
        })
        .collect()
}

/// Any command at all: right or wrong ids, sane or absurd places.
fn any_command(w: &World, rng: &mut Rng, wild: bool) -> Command {
    let id = |rng: &mut Rng| match rng.below(8) {
        0 => EntityId(rng.next_u64() as u32),
        _ => w.entities[rng.below(w.entities.len() as u64) as usize].id,
    };
    let units = {
        let count = [1, 3, 30][rng.below(3) as usize];
        (0..count).map(|_| id(rng)).collect::<Vec<_>>()
    };
    let number = |rng: &mut Rng| match rng.below(if wild { 6 } else { 2 }) {
        0 => rng.range(0.0, 96.0),
        1 => rng.range(-9_000.0, 9_000.0),
        2 => f32::NAN,
        3 => f32::INFINITY,
        4 => f32::MIN,
        _ => f32::from_bits(rng.next_u64() as u32),
    };
    let to = V2::new(number(rng), number(rng));
    let at = match rng.below(4) {
        0 if wild => Tile::new(i32::MAX, i32::MIN),
        1 if wild => Tile::new(rng.next_u64() as i32, i32::MAX - 1),
        _ => Tile::new(rng.below(100) as i32 - 2, rng.below(100) as i32 - 2),
    };
    let kinds = kinds();
    let kind = kinds[rng.below(kinds.len() as u64) as usize];
    let structure = |rng: &mut Rng| loop {
        if let Kind::Structure(s) = kinds[rng.below(kinds.len() as u64) as usize] {
            return s;
        }
    };
    match rng.below(11) {
        0 => Command::Move { units, to },
        1 => Command::AttackMove { units, to },
        2 => Command::Attack {
            units,
            target: id(rng),
        },
        3 => Command::Harvest { units, at },
        4 => Command::Stop { units },
        5 => Command::Build(kind),
        6 => Command::CancelBuild(kind),
        7 => Command::Place {
            kind: structure(rng),
            at,
        },
        8 => Command::SetRally {
            structure: id(rng),
            to,
        },
        9 => Command::Sell(id(rng)),
        _ => Command::Kindle {
            crucible: match w.charges.keys().nth(rng.below(4) as usize) {
                Some(&crucible) => crucible,
                None => id(rng),
            },
            at: to,
        },
    }
}

#[test]
fn nobody_plays_for_the_people_in_a_duel() {
    let mut w = World::duel(RULES, 3, [Faction::Meridian, Faction::Windward]);
    assert_eq!(w.players[0].faction, Faction::Meridian);
    assert_eq!(w.players[1].faction, Faction::Windward);
    let before: Vec<_> = w.players.iter().map(|p| p.unit_queue.len()).collect();
    run(&mut w, 1200);
    for (p, before) in w.players.iter().zip(before) {
        assert!(!p.is_ai && p.unit_queue.len() == before && p.structure_job.is_none());
    }
}

#[test]
fn the_digest_follows_the_match() {
    let (mut a, mut b) = (midgame(5), midgame(5));
    assert_eq!(a.digest(), b.digest());
    run(&mut a, 1);
    assert_ne!(a.digest(), b.digest());
    run(&mut b, 1);
    assert_eq!(a.digest(), b.digest());
}

#[test]
fn the_digest_notices_every_small_thing() {
    let clean = midgame(5).digest();
    type Change = fn(&mut World);
    let changes: [(&str, Change); 12] = [
        ("credits", |w| w.players[1].credits += 1),
        ("hp", |w| w.entities[7].hp -= 0.001),
        ("position", |w| {
            w.entities[7].pos.x = f32::from_bits(w.entities[7].pos.x.to_bits() + 1);
        }),
        ("glass", |w| {
            w.map.get_mut(Tile::new(40, 40)).unwrap().glass += 1;
        }),
        ("order", |w| {
            let id = w.entities[7].id;
            w.minds.get_mut(&id).unwrap().cooldown += 1;
        }),
        ("rng", |w| {
            w.rng.next_u64();
        }),
        ("charge", |w| {
            w.charges.insert(EntityId(9), 1);
        }),
        ("rally", |w| w.entities[0].rally = Some(V2::new(1.0, 1.0))),
        ("queues", |w| {
            w.docks.entry(EntityId(9)).or_default().push(EntityId(1));
        }),
        ("rules", |w| w.rules.small_sun = false),
        ("weather", |w| w.weather = crate::storm::Weather::never()),
        ("suns", |w| {
            w.craters.push(Crater {
                at: V2::new(9.0, 9.0),
                radius: 1.0,
                heat: 0.5,
            });
        }),
    ];
    for (name, change) in changes {
        let mut w = midgame(5);
        change(&mut w);
        assert_ne!(w.digest(), clean, "{name}");
    }
}

#[test]
fn commands_survive_the_wire() {
    let w = midgame(5);
    let mut rng = Rng::new(1);
    for _ in 0..3000 {
        let commands: Vec<Command> = (0..rng.below(5))
            .map(|_| any_command(&w, &mut rng, false))
            .collect();
        assert_eq!(decode(&encode(&commands)), Some(commands));
    }
    let army: Vec<EntityId> = (300..340).map(EntityId).collect();
    let march = Command::Move {
        units: army,
        to: V2::new(10.0, 20.0),
    };
    let size = encode(&[march]).len();
    println!("WIRE forty units take {size} bytes");
    assert!(size < 60);
}

#[test]
fn absurd_bytes_are_refused() {
    let units = |n: usize| vec![EntityId(1); n];
    let ok = |c: &Command| decode(&encode(std::slice::from_ref(c))).is_some();
    let to = |x: f32| Command::Move {
        units: units(1),
        to: V2::new(x, 1.0),
    };
    assert!(ok(&to(1.0)) && !ok(&to(f32::NAN)) && !ok(&to(f32::INFINITY)) && !ok(&to(1e6)));
    let place = |x: i32| Command::Place {
        kind: StructureKind::Vane,
        at: Tile::new(x, 1),
    };
    assert!(ok(&place(-3)) && !ok(&place(i32::MAX)) && !ok(&place(i32::MIN)));
    let stop = |n: usize| Command::Stop { units: units(n) };
    assert!(ok(&stop(MAX_UNITS)) && !ok(&stop(MAX_UNITS + 1)));
    let many = vec![stop(0); MAX_COMMANDS + 1];
    assert!(decode(&encode(&many[1..])).is_some() && decode(&encode(&many)).is_none());
    // Unknown command and kind, cut short, a length nothing follows, an endless number.
    for bytes in [
        &[11][..],
        &[5, 11],
        &[5],
        &[4, 0xFF, 0x07],
        &[9, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        &[9, 255, 255, 255, 255, 31],
    ] {
        assert_eq!(decode(bytes), None, "{bytes:?}");
    }
}

/// What belongs to a player, as text: units, structures, their orders, money, charges.
fn belongings(w: &World, player: PlayerId) -> String {
    let own: Vec<_> = w.entities.iter().filter(|e| e.owner == player).collect();
    let minds: Vec<_> = own.iter().map(|e| w.minds.get(&e.id)).collect();
    let charges: Vec<_> = own.iter().map(|e| w.charges.get(&e.id)).collect();
    format!("{own:?}{minds:?}{charges:?}{:?}", w.player(player))
}

#[test]
fn a_stranger_can_neither_crash_the_match_nor_touch_what_is_not_theirs() {
    let mut rng = Rng::new(77);
    let (mut decoded, mut tried, mut launched, mut sold) = (0, 0, 0, 0);
    for part in 0..24 {
        let mut w = wealthy(5);
        for round in 0..500 {
            if round % 20 == 0 {
                w.charges.values_mut().for_each(|c| *c = 1_000_000);
            }
            let (player, other) = [(P0, P1), (P1, P0)][(round + part) % 2];
            // Sensible bytes with a few of them spoilt, or plain noise.
            let mut bytes = encode(&[any_command(&w, &mut rng, round % 3 == 0)]);
            for _ in 0..rng.below(3) {
                let at = rng.below(bytes.len() as u64) as usize;
                bytes[at] = rng.next_u64() as u8;
            }
            if rng.below(4) == 0 {
                bytes = (0..rng.below(40)).map(|_| rng.next_u64() as u8).collect();
            }
            tried += 1;
            let mut commands = decode(&bytes).unwrap_or_default();
            decoded += usize::from(!commands.is_empty());
            // The world itself has to cope even with what the wire would refuse.
            commands.push(any_command(&w, &mut rng, true));
            if round % 10 == 0 {
                let before = belongings(&w, other);
                commands.iter().for_each(|c| w.apply(player, c));
                assert!(before == belongings(&w, other), "{commands:?}");
            }
            let all: Vec<_> = commands.into_iter().map(|c| (player, c)).collect();
            let standing = w.entities.len();
            w.step(&all);
            sold += usize::from(w.entities.len() < standing);
            let kindled = |e: &Event| matches!(e, Event::SunKindled { .. });
            launched += w.drain_events().iter().filter(|e| kindled(e)).count();
            assert!(w.entities.iter().all(|e| e.pos.is_finite()));
            if w.players.iter().any(|p| p.defeated) {
                w = wealthy(5);
            }
        }
    }
    println!(
        "FUZZ {decoded} of {tried} byte strings were commands, {launched} launches, {sold} losses"
    );
    assert!(decoded > tried / 4 && launched > 5 && sold > 50);
}

/// What the digest costs in a big match.
#[test]
#[ignore = "a measurement"]
fn digest_time() {
    let w = midgame(5);
    let start = std::time::Instant::now();
    let sum = (0..1000).fold(0, |s, _| s ^ w.digest());
    println!("DIGEST {:?} each ({sum})", start.elapsed() / 1000);
}
