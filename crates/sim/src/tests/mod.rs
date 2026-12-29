mod ai;
mod balance;
mod combat;
mod docking;
mod duel;
mod economy;
mod feedback;
mod income;
mod levels;
mod map;
mod movement;
mod storm;
mod sun;
mod systems;

use crate::api::*;
use crate::{World, stats};

pub const P0: PlayerId = PlayerId(0);
pub const P1: PlayerId = PlayerId(1);

/// Open flat sand, no entities, no computer player, no storm.
pub fn arena() -> World {
    let mut w = World::skirmish(1, Faction::Meridian, Faction::Cinder);
    for y in 0..w.map.height {
        for x in 0..w.map.width {
            let c = w.map.get_mut(Tile::new(x, y)).unwrap();
            *c = Cell {
                ground: Ground::Sand,
                elevation: 0.0,
                glass: 0,
            };
        }
    }
    w.entities.clear();
    w.minds.clear();
    w.players[1].is_ai = false;
    w.no_defeat = true;
    w.players[0].faction = Faction::Cinder;
    w.nav_dirty = true;
    w.refresh_nav();
    w.weather = crate::storm::Weather::never();
    w
}

pub fn unit(w: &mut World, owner: PlayerId, kind: UnitKind, x: f32, y: f32) -> EntityId {
    w.spawn(owner, Kind::Unit(kind), V2::new(x, y))
}

/// Places a finished structure with its top-left tile at `(x, y)`, on rock.
pub fn building(w: &mut World, owner: PlayerId, kind: StructureKind, x: i32, y: i32) -> EntityId {
    let (fw, fh) = stats(Kind::Structure(kind)).footprint;
    rock(w, x, y, fw, fh);
    let id = w.spawn(
        owner,
        Kind::Structure(kind),
        V2::new(x as f32 + fw as f32 * 0.5, y as f32 + fh as f32 * 0.5),
    );
    w.refresh_nav();
    w.update_power();
    id
}

pub fn rock(w: &mut World, x: i32, y: i32, width: i32, height: i32) {
    fill(w, x, y, width, height, |c| c.ground = Ground::Rock);
}

pub fn fill(w: &mut World, x: i32, y: i32, width: i32, height: i32, change: impl Fn(&mut Cell)) {
    for ty in y..y + height {
        for tx in x..x + width {
            change(w.map.get_mut(Tile::new(tx, ty)).unwrap());
        }
    }
    w.nav_dirty = true;
    w.refresh_nav();
}

/// Steps until `done` or `limit` ticks, collecting events. Panics on timeout.
pub fn run_until(w: &mut World, limit: u64, done: impl Fn(&World, &[Event]) -> bool) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..limit {
        w.step(&[]);
        events.extend(w.drain_events());
        if done(w, &events) {
            return events;
        }
    }
    panic!("condition not met within {limit} ticks");
}

pub fn run(w: &mut World, ticks: u64) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step(&[]);
        events.extend(w.drain_events());
    }
    events
}
