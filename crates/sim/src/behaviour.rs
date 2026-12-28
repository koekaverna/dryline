//! What every entity does in one tick, according to its order.

use crate::World;
use crate::api::*;
use crate::combat::{Hit, LEASH};
use crate::mind::Order;
use crate::movement::{turn, turn_rates};
use crate::world::{is_built, surface_distance};

/// Ticks between target searches.
const SCAN: u64 = 5;
const ARRIVED: f32 = 0.3;

impl World {
    pub(crate) fn run_entities(&mut self) {
        let points = self
            .entities
            .iter()
            .enumerate()
            .filter(|(_, e)| matches!(e.kind, Kind::Unit(_)))
            .map(|(i, e)| (i, e.pos));
        self.grid.rebuild(self.map.width, self.map.height, points);
        let mut hits = Vec::new();
        let mut moving = vec![false; self.entities.len()];
        for (i, moved) in moving.iter_mut().enumerate() {
            let e = &self.entities[i];
            if e.hp <= 0.0 || !is_built(e) {
                continue;
            }
            let (id, kind, owner) = (e.id, e.kind, e.owner);
            if let Some(m) = self.minds.get_mut(&id) {
                m.cooldown = m.cooldown.saturating_sub(1);
            }
            self.entities[i].activity = Activity::Idle;
            if let Kind::Structure(_) = kind {
                if !self.low_power(owner) {
                    self.defend(i, &mut hits);
                }
                continue;
            }
            if let Some(goal) = self.act(i, &mut hits) {
                self.drive(i, goal);
                self.entities[i].activity = Activity::Moving;
                *moved = true;
            }
            let e = &mut self.entities[i];
            if !matches!(e.activity, Activity::Attacking(_)) {
                e.aim = turn(e.aim, e.facing, turn_rates(e.kind).1 * TICK_SECONDS);
            }
        }
        self.separate(&moving);
        self.resolve(hits);
    }

    fn scanning(&self, i: usize) -> bool {
        (self.tick + u64::from(self.entities[i].id.0)).is_multiple_of(SCAN)
    }

    /// Keeps the current target while it is valid, otherwise looks for another.
    fn pick_target(&mut self, i: usize, reach: f32, min_range: f32) -> Option<EntityId> {
        let id = self.entities[i].id;
        let e = &self.entities[i];
        let held = self.minds.get(&id).and_then(|m| m.target).filter(|&t| {
            self.entity(t).is_some_and(|t| {
                t.hp > 0.0 && surface_distance(e.pos, t) <= reach + 1.0 && self.can_see(e.owner, t)
            })
        });
        // Rescan periodically so a unit busy with a building notices a gun.
        let target = if self.scanning(i) {
            self.acquire(i, reach, min_range).or(held)
        } else {
            held
        };
        if let Some(m) = self.minds.get_mut(&id) {
            m.target = target;
        }
        target
    }

    /// Stationary defences.
    fn defend(&mut self, i: usize, hits: &mut Vec<Hit>) {
        let Some(weapon) = self.weapon_of(i) else {
            return;
        };
        if let Some(target) = self.pick_target(i, weapon.range, weapon.min_range) {
            self.engage(i, target, weapon, hits);
        }
    }

    /// Runs the order of unit `i` and returns where it wants to drive.
    fn act(&mut self, i: usize, hits: &mut Vec<Hit>) -> Option<V2> {
        let id = self.entities[i].id;
        let order = self.minds.get(&id).map_or(Order::Idle, |m| m.order);
        match order {
            Order::Idle => self.stand_guard(i, hits),
            Order::Move(goal) => {
                if self.arrived(i, goal) {
                    self.finish(i);
                    None
                } else {
                    Some(self.nav.reachable(self.entities[i].pos, goal))
                }
            }
            Order::AttackMove(goal) => {
                if let Some(weapon) = self.weapon_of(i) {
                    let reach = weapon.range.max(crate::stats(self.entities[i].kind).sight);
                    if let Some(target) = self.pick_target(i, reach, weapon.min_range) {
                        let advance = self.engage(i, target, weapon, hits);
                        return advance.map(|p| self.nav.reachable(self.entities[i].pos, p));
                    }
                }
                if self.arrived(i, goal) {
                    self.finish(i);
                    None
                } else {
                    Some(self.nav.reachable(self.entities[i].pos, goal))
                }
            }
            Order::Attack(target) => {
                let e = &self.entities[i];
                let alive = self.entity(target).filter(|t| t.hp > 0.0);
                let seen = alive.is_some_and(|t| self.can_see(e.owner, t));
                match (alive.map(|t| t.pos), self.weapon_of(i)) {
                    (Some(_), Some(weapon)) if seen => {
                        let advance = self.engage(i, target, weapon, hits);
                        advance.map(|p| self.nav.reachable(self.entities[i].pos, p))
                    }
                    // Lost sight: drive to where it was last and look around.
                    (Some(last), _) => {
                        self.order(i, Order::AttackMove(last));
                        None
                    }
                    _ => {
                        self.finish(i);
                        None
                    }
                }
            }
            Order::Harvest(at) => self.harvest(i, at),
            Order::Return(back) => self.unload(i, back),
        }
    }

    fn stand_guard(&mut self, i: usize, hits: &mut Vec<Hit>) -> Option<V2> {
        if let Some(flight) = self.flee_sun(i, self.entities[i].pos) {
            return flight;
        }
        // A Gleaner with nothing to do still hides from the weather.
        if self.entities[i].kind == Kind::Unit(UnitKind::Gleaner) {
            let pos = self.entities[i].pos;
            return self.take_cover(i, pos).flatten();
        }
        let weapon = self.weapon_of(i)?;
        let id = self.entities[i].id;
        let pos = self.entities[i].pos;
        let mind = self.minds.get(&id)?;
        let (post, aggressor) = (mind.post, mind.aggressor);
        let reach = weapon.range.max(crate::stats(self.entities[i].kind).sight);
        let mut target = self.pick_target(i, reach, weapon.min_range);
        // Whoever is shooting at us gets chased even from beyond our sight.
        if target.is_none() {
            target = aggressor.filter(|&a| {
                self.entity(a)
                    .is_some_and(|a| a.pos.distance(post) < LEASH * 2.0)
            });
        }
        if let Some(target) = target
            && let Some(advance) = self.engage(i, target, weapon, hits)
        {
            if advance.distance(post) <= LEASH * 2.0 && pos.distance(post) <= LEASH {
                return Some(self.nav.reachable(pos, advance));
            }
        } else if matches!(self.entities[i].activity, Activity::Attacking(_)) {
            return None;
        }
        // Drift back only when pulled well away, so pushed units do not fidget.
        if target.is_none() && pos.distance(post) > 2.5 {
            return Some(self.nav.reachable(pos, post));
        }
        None
    }

    /// Whether unit `i` is as close to `goal` as it is going to get.
    fn arrived(&mut self, i: usize, goal: V2) -> bool {
        let e = &self.entities[i];
        let goal = self.nav.reachable(e.pos, goal);
        let dist = e.pos.distance(goal);
        if dist < ARRIVED {
            return true;
        }
        let Some(m) = self.minds.get_mut(&e.id) else {
            return true;
        };
        if dist < m.best - 0.1 {
            m.best = dist;
            m.stall = 0;
        } else {
            m.stall = m.stall.saturating_add(1);
        }
        // Someone is parked on the spot: close enough.
        dist < 3.0 && m.stall > TICK_HZ as u16 * 3 / 2
    }

    fn finish(&mut self, i: usize) {
        let e = &self.entities[i];
        let (id, pos, kind) = (e.id, e.pos, e.kind);
        let here = Tile::containing(pos);
        // A Gleaner sent near glass goes back to work by itself.
        let next = if kind == Kind::Unit(UnitKind::Gleaner) {
            self.nav
                .nearest(here, |t| {
                    (t.x - here.x).abs() <= 6
                        && (t.y - here.y).abs() <= 6
                        && self.map.get(t).is_some_and(|c| c.glass > 0)
                })
                .map_or(Order::Idle, Order::Harvest)
        } else {
            Order::Idle
        };
        if let Some(m) = self.minds.get_mut(&id) {
            m.set_order(next);
            m.post = pos;
        }
    }
}
