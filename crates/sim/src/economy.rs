//! The Gleaner loop: find glass, fill up, queue at a dock, unload, repeat.
//!
//! A Kiln takes one Gleaner at a time. The Anchor does too, at half the speed, so
//! there is always somewhere to unload.

use crate::World;
use crate::api::*;
use crate::mind::Order;
use crate::stats::{GLEANER_CAPACITY, HARVEST_PER_TICK, UNLOAD_PER_TICK, stats};
use crate::world::{is_built, surface_distance};

/// How far a Gleaner looks for more glass before giving up: the whole map.
const SEARCH: i32 = 128;
/// Gleaners closer than this to a dock take a place in its queue.
const QUEUE_REACH: f32 = 6.0;
/// Gleaners this close lift glass at half speed.
const CROWDING: f32 = 1.8;
/// A head of queue that cannot get onto the dock for this long goes to the back.
const BLOCKED_TICKS: u16 = 20 * TICK_HZ as u16;
/// Ticks between second thoughts about which dock to use.
const RECONSIDER: u64 = 5 * TICK_HZ as u64;
/// Where to wait, relative to the dock, clear of the way out below it.
const WAITING: [(f32, f32); 12] = [
    (-1.7, 0.0),
    (1.7, 0.0),
    (-3.2, 0.0),
    (3.2, 0.0),
    (-1.7, 1.6),
    (1.7, 1.6),
    (-3.2, 1.6),
    (3.2, 1.6),
    (-4.7, 0.0),
    (4.7, 0.0),
    (-4.7, 1.6),
    (4.7, 1.6),
];

/// Glass unloaded per tick at a structure, if it takes glass at all.
fn dock_rate(kind: Kind) -> Option<u32> {
    match kind {
        Kind::Structure(StructureKind::Kiln) => Some(UNLOAD_PER_TICK),
        Kind::Structure(StructureKind::Anchor) => Some(UNLOAD_PER_TICK / 2),
        _ => None,
    }
}

impl World {
    /// Gleaners waiting at a Kiln or Anchor in service order; the first is at the dock.
    pub fn dock_queue(&self, station: EntityId) -> &[EntityId] {
        self.docks.get(&station).map_or(&[], Vec::as_slice)
    }

    /// The nearest reachable glass, avoiding tiles another Gleaner is working.
    fn find_glass(&self, i: usize, around: Tile) -> Option<Tile> {
        let me = &self.entities[i];
        let taken: Vec<Tile> = self
            .entities
            .iter()
            .filter(|e| e.id != me.id && e.kind == Kind::Unit(UnitKind::Gleaner))
            .filter_map(|e| match self.minds.get(&e.id)?.order {
                Order::Harvest(t) => Some(t),
                _ => None,
            })
            .collect();
        let here = Tile::containing(me.pos);
        self.nav.nearest(around, |t| {
            (t.x - around.x).abs() <= SEARCH
                && (t.y - around.y).abs() <= SEARCH
                && self.map.get(t).is_some_and(|c| c.glass > 0)
                && !self.scorching(t)
                && self.nav.connected(here, t)
                && !taken.contains(&t)
        })
    }

    /// Where a Gleaner stands to unload.
    fn dock_point(&self, station: &Entity) -> V2 {
        let (_, h) = stats(station.kind).footprint;
        let below = station.pos + V2::new(0.0, h as f32 * 0.5 + 0.5);
        let tile = Tile::containing(below);
        if self.nav.open(tile) {
            below
        } else {
            self.nav
                .nearest(tile, |t| self.nav.open(t))
                .map_or(below, Tile::center)
        }
    }

    /// The `n`th waiting place beside a dock.
    fn waiting_spot(&self, station: &Entity, n: usize) -> V2 {
        let dock = self.dock_point(station);
        let exit = |p: V2| {
            self.entities.iter().any(|e| match e.kind {
                Kind::Structure(StructureKind::Foundry) => {
                    (p.x - e.pos.x).abs() < 2.0 && (0.0..3.5).contains(&(p.y - e.pos.y))
                }
                Kind::Structure(_) if e.id != station.id && dock_rate(e.kind).is_some() => {
                    self.dock_point(e).distance(p) < 1.4
                }
                _ => false,
            })
        };
        WAITING
            .iter()
            .map(|&(x, y)| dock + V2::new(x, y))
            .filter(|&p| self.nav.open(Tile::containing(p)) && !exit(p))
            .nth(n)
            // A queue longer than the room for it just holds back.
            .unwrap_or(dock + V2::new(0.0, 4.0 + n as f32 * 0.3))
    }

    /// The dock where Gleaner `i` can expect to be done soonest, and that time in ticks.
    fn best_dock(&self, i: usize) -> Option<(EntityId, f32)> {
        let me = &self.entities[i];
        let speed = stats(me.kind).speed * TICK_SECONDS;
        self.entities
            .iter()
            .filter(|e| e.owner == me.owner && is_built(e))
            .filter_map(|e| Some((e, dock_rate(e.kind)?)))
            .map(|(e, rate)| (e.id, self.dock_time(i, e, rate, speed)))
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
    }

    fn dock_time(&self, i: usize, station: &Entity, rate: u32, speed: f32) -> f32 {
        let me = &self.entities[i];
        let queue = self.dock_queue(station.id);
        let mine = queue.iter().position(|&q| q == me.id);
        // Those ahead: the queue up to my place, or everyone heading there.
        let ahead: u32 = match mine {
            Some(at) => queue[..at]
                .iter()
                .filter_map(|&q| self.entity(q))
                .map(|e| e.cargo)
                .sum(),
            None => self
                .entities
                .iter()
                .filter(|e| {
                    e.id != me.id
                        && self
                            .minds
                            .get(&e.id)
                            .is_some_and(|m| m.station == Some(station.id))
                })
                .map(|e| e.cargo)
                .sum(),
        };
        let drive = me.pos.distance(self.dock_point(station)) / speed;
        drive.max((ahead / rate) as f32) + (me.cargo / rate) as f32
    }

    /// Drops everyone from the queues who has gone elsewhere, and dead docks with them.
    pub(crate) fn tend_docks(&mut self) {
        let mut docks = std::mem::take(&mut self.docks);
        docks.retain(|station, queue| {
            let alive = self.entity(*station).is_some_and(|e| e.hp > 0.0);
            queue.retain(|id| {
                alive
                    && self.entity(*id).is_some_and(|e| e.hp > 0.0)
                    && self.minds.get(id).is_some_and(|m| {
                        matches!(m.order, Order::Return(_)) && m.station == Some(*station)
                    })
            });
            !queue.is_empty()
        });
        self.docks = docks;
    }

    fn leave_dock(&mut self, id: EntityId) {
        if let Some(station) = self.minds.get_mut(&id).and_then(|m| m.station.take())
            && let Some(queue) = self.docks.get_mut(&station)
        {
            queue.retain(|&q| q != id);
        }
    }

    /// Returns where the Gleaner should drive, if anywhere.
    pub(crate) fn harvest(&mut self, i: usize, at: Tile) -> Option<V2> {
        if self.entities[i].cargo >= GLEANER_CAPACITY {
            self.order(i, Order::Return(at));
            return None;
        }
        if let Some(flight) = self.flee_sun(i, at.center()) {
            return flight;
        }
        if let Some(cover) = self.take_cover(i, at.center()) {
            return cover;
        }
        let pos = self.entities[i].pos;
        let usable = !self.scorching(at)
            && self.map.get(at).is_some_and(|c| c.glass > 0)
            && self.nav.connected(Tile::containing(pos), at);
        if !usable {
            // Searching is not free, so an idle field is checked once a second.
            let retry =
                (self.tick + u64::from(self.entities[i].id.0)).is_multiple_of(u64::from(TICK_HZ));
            let first =
                self.map.get(at).is_some_and(|c| c.glass == 0) && pos.distance(at.center()) < 1.5;
            if retry || first {
                match self.find_glass(i, at) {
                    Some(next) => self.order(i, Order::Harvest(next)),
                    None if self.entities[i].cargo > 0 => self.order(i, Order::Return(at)),
                    None => {}
                }
                return None;
            }
            // Wait outside a burning crater rather than driving in.
            if self.scorching(at) {
                return None;
            }
            return Some(self.nav.reachable(pos, at.center()));
        }
        if pos.distance(at.center()) > 0.75 {
            return Some(at.center());
        }
        let cargo = self.entities[i].cargo;
        let id = self.entities[i].id;
        let crowded = self.entities.iter().any(|e| {
            e.id < id
                && e.kind == Kind::Unit(UnitKind::Gleaner)
                && e.activity == Activity::Harvesting
                && e.pos.distance(pos) < CROWDING
        });
        let rate = if crowded {
            HARVEST_PER_TICK.div_ceil(2)
        } else {
            HARVEST_PER_TICK
        };
        // Half speed on an odd rate of one still has to be slower.
        let resting = crowded && HARVEST_PER_TICK < 2 * rate && self.tick.is_multiple_of(2);
        self.entities[i].activity = Activity::Harvesting;
        if !resting && let Some(cell) = self.map.get_mut(at) {
            let take = rate
                .min(u32::from(cell.glass))
                .min(GLEANER_CAPACITY - cargo);
            cell.glass -= take as u16;
            self.entities[i].cargo += take;
        }
        None
    }

    pub(crate) fn unload(&mut self, i: usize, back: Tile) -> Option<V2> {
        let (pos, id, owner) = (
            self.entities[i].pos,
            self.entities[i].id,
            self.entities[i].owner,
        );
        let held = self.minds.get(&id).and_then(|m| m.station);
        let current = held.filter(|&s| self.entity(s).is_some_and(|e| e.hp > 0.0 && is_built(e)));
        let reconsider = (self.tick + u64::from(id.0)).is_multiple_of(RECONSIDER)
            && current.is_some_and(|s| self.dock_queue(s).first() != Some(&id));
        let station = match current {
            Some(s) if !reconsider => s,
            _ => {
                let Some((best, time)) = self.best_dock(i) else {
                    self.leave_dock(id);
                    return self.take_cover(i, pos).flatten();
                };
                // Only switch for a clear saving, or queues would churn.
                let keep = current.filter(|&s| {
                    let e = self.entity(s);
                    let speed = stats(self.entities[i].kind).speed * TICK_SECONDS;
                    e.and_then(|e| Some(self.dock_time(i, e, dock_rate(e.kind)?, speed)))
                        .is_some_and(|now| now < time + 4.0 * TICK_HZ as f32)
                });
                let chosen = keep.unwrap_or(best);
                if Some(chosen) != current {
                    self.leave_dock(id);
                    self.minds.get_mut(&id)?.station = Some(chosen);
                }
                chosen
            }
        };
        let k = self.index_of(station)?;
        let dock = self.dock_point(&self.entities[k]);
        if let Some(flight) = self.flee_sun(i, dock) {
            self.leave_dock(id);
            return flight;
        }
        // A dock on bedrock close by is shelter enough.
        let dock_safe = self
            .map
            .get(Tile::containing(dock))
            .is_some_and(|c| c.ground == Ground::Rock)
            && self
                .refuge(pos)
                .is_some_and(|r| pos.distance(dock) < pos.distance(r) + 5.0);
        if !dock_safe && let Some(cover) = self.take_cover(i, dock) {
            self.leave_dock(id);
            return cover;
        }
        let place = self.dock_queue(station).iter().position(|&q| q == id);
        let place = match place {
            Some(place) => place,
            None if pos.distance(dock) > QUEUE_REACH => return Some(self.nav.reachable(pos, dock)),
            None => {
                let queue = self.docks.entry(station).or_default();
                queue.push(id);
                queue.len() - 1
            }
        };
        if place > 0 {
            let spot = self
                .nav
                .reachable(pos, self.waiting_spot(&self.entities[k], place - 1));
            self.minds.get_mut(&id)?.stall = 0;
            return (pos.distance(spot) > 0.5).then_some(spot);
        }
        // Close enough counts once something has been in the way for a while.
        let stall = {
            let mind = self.minds.get_mut(&id)?;
            mind.stall = mind.stall.saturating_add(1);
            mind.stall
        };
        // Once pumping it keeps going, even if nudged off the mark.
        let started = self.minds.get(&id).is_some_and(|m| m.delivered > 0);
        let docked = pos.distance(dock) < 0.8
            || (started && pos.distance(dock) < 2.0)
            || (stall > 3 * TICK_HZ as u16 && surface_distance(pos, &self.entities[k]) < 1.3);
        if !docked {
            if stall > BLOCKED_TICKS
                && let Some(queue) = self.docks.get_mut(&station)
            {
                queue.rotate_left(1);
                self.minds.get_mut(&id)?.stall = 0;
            }
            return Some(self.nav.reachable(pos, dock));
        }
        let amount = dock_rate(self.entities[k].kind)?.min(self.entities[i].cargo);
        self.entities[i].cargo -= amount;
        self.entities[i].activity = Activity::Unloading;
        if let Some(p) = self.players.get_mut(owner.0 as usize) {
            p.credits += amount;
        }
        let empty = self.entities[i].cargo == 0;
        let mind = self.minds.get_mut(&id)?;
        mind.delivered += amount;
        if empty {
            let total = std::mem::take(&mut mind.delivered);
            self.events.push(Event::GlassDelivered {
                owner,
                amount: total,
            });
            self.leave_dock(id);
            self.order(i, Order::Harvest(back));
        }
        None
    }
}
