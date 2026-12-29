//! Aiming the Small Sun, and getting out from under one.

use super::{Ai, View};
use crate::World;
use crate::api::*;
use crate::exact;
use crate::stats::stats;
use crate::sun::{DRIFT, FALL, RADIUS, damage_at};
use crate::world::surface_distance;

/// Least value, in credits, worth a charge.
const WORTH: f32 = 1800.0;
/// Most of its own value a launch may burn.
const OWN_LIMIT: f32 = 400.0;
/// Soldiers this close to a landing point are called away.
const CALL_AWAY: f32 = RADIUS + 1.5;
/// Soldiers left at home when the rest follow a launch in.
const HOME_GUARD: usize = 4;
/// How far off the intended spot the storm may leave a sun.
const MISS: f32 = 2.5;

impl Ai {
    pub(super) fn flee(&mut self, world: &World, view: &View, out: &mut Vec<Command>) {
        self.fleeing.clear();
        if world.suns.is_empty() {
            return;
        }
        for &(id, pos, _) in &view.army {
            if !world.suns.iter().any(|s| pos.distance(s.at) < CALL_AWAY) {
                continue;
            }
            self.fleeing.push(id);
            if let Some(to) = world.way_out(pos) {
                out.push(Command::Move {
                    units: vec![id],
                    to,
                });
            }
        }
    }

    pub(super) fn kindle(&mut self, world: &World, view: &View, out: &mut Vec<Command>) {
        let ready = view
            .structures
            .iter()
            .find(|s| world.can_kindle(view.me, s.0));
        let Some(&(crucible, ..)) = ready else {
            return;
        };
        if let Some(at) = self.sun_target(world, view) {
            out.push(Command::Kindle { crucible, at });
            // Follow the burst in while they are still reeling.
            let going: Vec<EntityId> = view
                .army
                .iter()
                .map(|u| u.0)
                .filter(|id| !self.hiding.contains(id) && !self.raiders.contains(id))
                .skip(HOME_GUARD)
                .collect();
            if !going.is_empty() {
                self.attackers.retain(|id| !going.contains(id));
                self.attackers.extend(&going);
                out.push(Command::AttackMove {
                    units: going,
                    to: at,
                });
            }
        }
    }

    /// Where to launch: the richest spot it has seen that will not burn its own side.
    fn sun_target(&self, world: &World, view: &View) -> Option<V2> {
        // Buildings as remembered, units only while in sight.
        let seen: Vec<&Entity> = world
            .entities
            .iter()
            .filter(|e| e.owner != view.me && matches!(e.kind, Kind::Unit(_)))
            .filter(|e| world.can_see(view.me, e))
            .collect();
        let spots = self
            .known
            .iter()
            .map(|k| k.1)
            .chain(seen.iter().map(|e| e.pos));
        let own: Vec<&Entity> = world
            .entities
            .iter()
            .filter(|e| e.owner == view.me)
            .collect();
        let burnt = |at: V2| -> f32 {
            own.iter()
                .map(|e| harm(surface_distance(at, e), e.kind, e.hp))
                .sum()
        };
        let gain = |at: V2| -> f32 {
            let buildings: f32 = self
                .known
                .iter()
                .map(|&(_, pos, kind)| {
                    harm(remembered_distance(at, pos, kind), kind, stats(kind).hp)
                })
                .sum();
            // Units may well walk out from under it, so they count for half.
            let units: f32 = seen
                .iter()
                .map(|e| harm(surface_distance(at, e), e.kind, e.hp))
                .sum();
            buildings + units * 0.5
        };
        let mut ranked: Vec<(f32, V2)> = spots.map(|p| (gain(p), p)).collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        ranked
            .into_iter()
            .take_while(|r| r.0 >= WORTH)
            .find_map(|(_, wanted)| {
                let aim = allow_for_wind(world, wanted)?;
                (burnt(wanted) <= OWN_LIMIT).then_some(aim)
            })
    }
}

/// Value destroyed by a burst at `at` on something `distance` from it.
fn harm(distance: f32, kind: Kind, hp: f32) -> f32 {
    let cost = stats(kind).cost as f32;
    // An Anchor costs nothing to list but losing it hurts.
    let cost = if kind == Kind::Structure(StructureKind::Anchor) {
        3000.0
    } else {
        cost
    };
    cost * (damage_at(distance) / hp.max(1.0)).min(1.0)
}

fn remembered_distance(from: V2, pos: V2, kind: Kind) -> f32 {
    let (w, h) = stats(kind).footprint;
    let dx = ((from.x - pos.x).abs() - w as f32 * 0.5).max(0.0);
    let dy = ((from.y - pos.y).abs() - h as f32 * 0.5).max(0.0);
    exact::hypot(dx, dy)
}

/// Where a sun aimed at `aim` would come down, going by the storm in sight.
fn landing(world: &World, aim: V2) -> V2 {
    let Some(storm) = world.storm else {
        return aim;
    };
    let speed = storm.velocity.length();
    if speed <= 0.0 {
        return aim;
    }
    let wind = storm.velocity * (DRIFT / speed);
    let (mut at, mut centre) = (aim, storm.center);
    let steps = (FALL * 4.0) as u32;
    for _ in 0..steps {
        centre = centre + storm.velocity * 0.25;
        if at.distance(centre) < storm.radius {
            at = at + wind * 0.25;
        }
    }
    at
}

/// The aim that brings a sun down near `wanted`, if the weather allows one.
fn allow_for_wind(world: &World, wanted: V2) -> Option<V2> {
    let mut aim = wanted;
    for _ in 0..4 {
        aim = aim + (wanted - landing(world, aim));
    }
    let on_map = world.map.get(Tile::containing(aim)).is_some();
    (on_map && landing(world, aim).distance(wanted) <= MISS).then_some(aim)
}
