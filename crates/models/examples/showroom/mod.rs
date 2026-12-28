//! The staged match the preview renders.

use std::f32::consts::TAU;

use bevy::prelude::*;
use dryline_models::model_name;
use dryline_sim::{
    Activity, Command, Entity as SimState, EntityId, Event, Faction, Kind, PlayerId, SmallSun,
    StructureKind, Tile, UnitKind, V2, World as SimWorld, stats,
};
use dryline_view::{Sim, SimEvent};

const UNITS: [UnitKind; 4] = [
    UnitKind::Gleaner,
    UnitKind::Jackal,
    UnitKind::Mastiff,
    UnitKind::Heron,
];

fn kinds() -> impl Iterator<Item = Kind> {
    use StructureKind::*;
    UNITS
        .map(Kind::Unit)
        .into_iter()
        .chain([Anchor, Vane, Kiln, Foundry, Spire, Lance, Crucible].map(Kind::Structure))
}

/// Faction each kind wears in single shots, so all three show.
fn owner_of(kind: Kind) -> u8 {
    use StructureKind::*;
    match kind {
        Kind::Unit(UnitKind::Mastiff) | Kind::Structure(Kiln | Lance) => 1,
        Kind::Unit(UnitKind::Jackal) | Kind::Structure(Vane | Spire) => 2,
        _ => 0,
    }
}

fn entity(id: u32, kind: Kind, owner: u8, pos: V2, facing: f32) -> SimState {
    let cargo = if kind == Kind::Unit(UnitKind::Gleaner) {
        500
    } else {
        0
    };
    SimState {
        id: EntityId(id),
        owner: PlayerId(owner),
        kind,
        pos,
        prev_pos: pos,
        facing,
        prev_facing: facing,
        aim: facing,
        hp: stats(kind).hp,
        activity: Activity::Idle,
        cargo,
        rally: None,
    }
}

const CRUCIBLE: Kind = Kind::Structure(StructureKind::Crucible);

/// How the staged Crucibles stand.
#[derive(Clone, Copy, Default)]
pub struct Stage {
    /// 0.0 to 1.0.
    pub charge: f32,
    pub paused: bool,
    /// Faction of a single shot, instead of the kind's usual one.
    pub owner: Option<u8>,
    /// Crucibles this far built, instead of finished.
    pub built: Option<f32>,
    /// A missile from each Crucible this far through its flight, held still.
    pub fall: Option<f32>,
}

/// Charges the Crucibles by running a match that holds only them, their power, and an
/// Anchor for every player, without which the match would already be over.
fn charge(world: &mut SimWorld, list: &[SimState], amount: f32) {
    let crucibles: Vec<_> = list
        .iter()
        .filter(|e| e.kind == CRUCIBLE)
        .cloned()
        .collect();
    let Some(first) = crucibles.first().map(|e| e.id) else {
        return;
    };
    let mut staged = crucibles.clone();
    let mut put = |kind, owner, x: f32, y: f32| {
        let id = 1000 + staged.len() as u32;
        staged.push(entity(id, Kind::Structure(kind), owner, V2::new(x, y), 0.0));
    };
    for player in 0..world.players.len() as u8 {
        put(
            StructureKind::Anchor,
            player,
            4.0 + f32::from(player) * 6.0,
            36.0,
        );
    }
    for (i, c) in crucibles.iter().enumerate() {
        for j in 0..10 {
            put(
                StructureKind::Vane,
                c.owner.0,
                3.0 + j as f32 * 3.0,
                40.0 + i as f32 * 3.0,
            );
        }
    }
    world.entities = staged;
    world.step(&[]);
    while world.charge(first).is_some_and(|c| c < amount) {
        world.step(&[]);
    }
}

/// `view` is `close`, `strategy`, `all`, `compare`, or a motion test: `drive`, `fire`, `work`,
/// `launch`.
pub fn sim(only: Option<&str>, view: &str, bench: bool, stage: Stage) -> Sim {
    let mut world = SimWorld::skirmish(1, Faction::Meridian, Faction::Cinder);
    for y in 0..world.map.height {
        for x in 0..world.map.width {
            if let Some(cell) = world.map.get_mut(Tile::new(x, y)) {
                cell.elevation = 0.0;
            }
        }
    }
    let mut third = world.players[1].clone();
    (third.id, third.faction) = (PlayerId(2), Faction::Windward);
    world.players.push(third);

    let mut list = Vec::new();
    let mut add = |kind, owner, x: f32, y: f32, facing| {
        list.push(entity(
            list.len() as u32 + 1,
            kind,
            owner,
            V2::new(x, y),
            facing,
        ));
    };
    let front = 0.75;
    if bench {
        for i in 0..100 {
            let kind = Kind::Unit(UNITS[i % 4]);
            add(
                kind,
                (i / 4 % 3) as u8,
                6.0 + (i % 10) as f32 * 2.0,
                5.0 + (i / 10) as f32 * 1.8,
                front,
            );
        }
    } else if view == "compare" {
        use StructureKind::*;
        for owner in 0..3 {
            for (i, kind) in [Anchor, Crucible, Kiln, Foundry].into_iter().enumerate() {
                let (x, y) = (9.0 + i as f32 * 4.0, 9.0 + f32::from(owner) * 4.0);
                add(Kind::Structure(kind), owner, x, y, 0.0);
            }
        }
    } else if let Some(kind) = only.and_then(|name| kinds().find(|&k| model_name(k) == name)) {
        let owner = stage.owner.unwrap_or_else(|| owner_of(kind));
        if view == "strategy" {
            let step = if stats(kind).speed > 0.0 { 2.0 } else { 4.0 };
            for (i, (dx, dy)) in [
                (-1.0, -0.5),
                (0.0, -0.5),
                (1.0, -0.5),
                (-0.5, 0.5),
                (0.5, 0.5),
            ]
            .into_iter()
            .enumerate()
            {
                add(
                    kind,
                    stage.owner.unwrap_or((i % 3) as u8),
                    15.0 + dx * step * 1.5,
                    13.0 + dy * step,
                    front,
                );
            }
        } else {
            add(
                kind,
                owner,
                15.0,
                13.0,
                if stats(kind).speed > 0.0 { front } else { 0.0 },
            );
        }
    } else {
        for (i, kind) in kinds().enumerate() {
            let (x, y) = match i {
                0..4 => (10.5 + i as f32 * 2.6, 16.5),
                4..8 => (9.0 + (i - 4) as f32 * 4.0, 9.5),
                _ => (10.0 + (i - 8) as f32 * 3.6, 13.3),
            };
            add(kind, owner_of(kind), x, y, if i < 4 { front } else { 0.0 });
        }
    }
    for e in &mut list {
        match view {
            "drive" => e.activity = Activity::Moving,
            "work" if e.kind == Kind::Unit(UnitKind::Gleaner) => e.activity = Activity::Harvesting,
            "fire" if e.kind == Kind::Unit(UnitKind::Heron) => {
                e.activity = Activity::Attacking(e.id)
            }
            "damaged" => e.hp *= 0.3,
            _ => {}
        }
    }
    charge(&mut world, &list, stage.charge);
    world.entities = list;
    for e in &mut world.entities {
        if e.kind == CRUCIBLE
            && let Some(built) = stage.built
        {
            e.activity = Activity::Constructing(built);
        }
    }
    if let Some(fall) = stage.fall {
        let launched: Vec<_> = world
            .entities
            .iter()
            .filter(|e| e.kind == CRUCIBLE)
            .map(|e| {
                let at = e.pos + V2::new(5.0, 3.0);
                SmallSun {
                    owner: e.owner,
                    from: e.pos,
                    at,
                    prev_at: at,
                    fall,
                }
            })
            .collect();
        world.suns = launched;
    }
    if stage.paused {
        for p in &mut world.players {
            p.power_used = p.power_made + 1;
        }
    } else {
        for p in &mut world.players {
            p.power_made = p.power_used;
        }
    }
    Sim {
        world,
        local: PlayerId(0),
        alpha: 1.0,
    }
}

/// Camera target, distance and pitch.
pub fn frame(sim: &Sim, view: &str, single: bool, bench: bool) -> (Vec3, f32, f32) {
    if bench {
        return (Vec3::new(15.0, 0.0, 13.5), 30.0, 0.96);
    }
    if view == "compare" {
        return (Vec3::new(15.0, 0.0, 13.4), 24.0, 0.96);
    }
    if !single {
        return (Vec3::new(14.4, 0.0, 13.6), 17.0, 0.96);
    }
    let e = &sim.world.entities[0];
    if view == "strategy" {
        return (
            Vec3::new(15.0, 0.0, 13.0),
            if stats(e.kind).speed > 0.0 {
                24.0
            } else {
                30.0
            },
            0.96,
        );
    }
    let (distance, height) = match e.kind {
        Kind::Unit(UnitKind::Jackal) => (2.6, 0.2),
        Kind::Unit(UnitKind::Heron) => (4.0, 0.6),
        Kind::Unit(_) => (3.9, 0.25),
        Kind::Structure(StructureKind::Lance) => (3.6, 0.5),
        Kind::Structure(StructureKind::Anchor) => (10.5, 0.8),
        Kind::Structure(StructureKind::Spire | StructureKind::Vane) => (8.0, 1.1),
        Kind::Structure(StructureKind::Crucible) => (9.0, 0.7),
        Kind::Structure(_) => (8.6, 0.4),
    };
    // Drivers stay under the camera; see `act`.
    (Vec3::new(e.pos.x, height, e.pos.y), distance, 0.62)
}

/// The preview's `--view`.
#[derive(Resource)]
pub struct View(pub String);

/// Drives, fires and delivers so every animation plays. Drivers run in place on a
/// treadmill: the previous position trails by one step while the position holds.
pub fn act(
    view: Res<View>,
    time: Res<Time>,
    mut sim: ResMut<Sim>,
    mut events: MessageWriter<SimEvent>,
    mut clock: Local<f32>,
) {
    let before = *clock;
    *clock += time.delta_secs().min(0.05);
    let beat = |every: f32| (before / every) as u32 != (*clock / every) as u32;
    // The sim is not stepped here, so missiles in the air are flown by hand.
    let step = if view.0 == "launch" {
        *clock - before
    } else {
        0.0
    };
    sim.world.suns.retain_mut(|sun| {
        sun.fall += step / dryline_sim::sun::FALL;
        sun.fall < 1.0
    });
    // Once, early enough to watch the arms snap and the ember return.
    if view.0 == "launch" && before < 4.0 && *clock >= 4.0 {
        let world = &mut sim.world;
        let first = world.entities.iter().find(|e| e.kind == CRUCIBLE);
        if let Some((player, crucible, at)) = first.map(|e| (e.owner, e.id, e.pos)) {
            let at = at + V2::new(8.0, 0.0);
            world.step(&[(player, Command::Kindle { crucible, at })]);
            events.write_batch(world.drain_events().into_iter().map(SimEvent));
        }
    }
    for e in &mut sim.world.entities {
        if e.activity == Activity::Moving {
            let dir = V2::new(e.facing.cos(), e.facing.sin());
            // Out and back again, small enough to stay in frame.
            let speed = stats(e.kind).speed.min(2.0) * 0.5;
            let phase = *clock * TAU / 6.0;
            let home = e.prev_pos;
            e.pos = home + dir * (speed * phase.sin() * 0.6);
        }
        if beat(1.5) && stats(e.kind).weapon.is_some() && e.activity != Activity::Moving {
            events.write(SimEvent(Event::Shot {
                shooter: e.id,
                kind: e.kind,
                from: e.pos,
                to: e.pos,
            }));
        }
    }
    // Late enough to watch the roof open on a sequence.
    if *clock > 6.0 && beat(1.5) {
        events.write(SimEvent(Event::UnitReady {
            id: EntityId(0),
            owner: PlayerId(0),
            kind: UnitKind::Jackal,
        }));
    }
}
