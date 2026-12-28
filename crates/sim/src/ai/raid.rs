//! Small fast parties that hunt Gleaners and, on Hard, unguarded economy.

use super::level::Raid;
use super::war::strength;
use super::{Ai, View};
use crate::World;
use crate::api::*;
use crate::map::HOME_FIELDS;
use crate::stats::stats;

/// How far a raiding party will turn aside for a victim.
const HUNT: f32 = 14.0;

impl Ai {
    pub(super) fn raid(&mut self, world: &World, view: &View, out: &mut Vec<Command>) {
        let Some(raid) = self.profile().raid else {
            return;
        };
        self.raiders.retain(|&id| world.entity(id).is_some());
        if self.raiders.is_empty() {
            self.send_raiders(world, view, raid, out);
        } else {
            self.lead_raiders(world, view, out);
        }
    }

    fn send_raiders(&mut self, world: &World, view: &View, raid: Raid, out: &mut Vec<Command>) {
        let due = self.next_raid.max(raid.first);
        let ground = self.hunting_ground(world, view);
        if world.tick < due || self.stormy(world, view.muster, ground) {
            return;
        }
        let ready: Vec<EntityId> = view
            .army
            .iter()
            .filter(|u| !self.attackers.contains(&u.0) && !self.hiding.contains(&u.0))
            .filter(|u| {
                world
                    .entity(u.0)
                    .is_some_and(|e| e.kind == Kind::Unit(UnitKind::Jackal))
            })
            .map(|u| u.0)
            .take(raid.size)
            .collect();
        // Wait a while for a full party, then go with what there is.
        let late = world.tick > due + 30 * u64::from(TICK_HZ);
        if ready.len() >= raid.size || (late && !ready.is_empty()) {
            self.raiders = ready;
            self.raids += 1;
            self.next_raid = world.tick + raid.gap;
            out.push(Command::Move {
                units: self.raiders.clone(),
                to: ground,
            });
        }
    }

    /// Where enemy Gleaners usually work, taking turns between the two home fields.
    fn hunting_ground(&self, world: &World, view: &View) -> V2 {
        let (w, h) = (world.map.width as f32, world.map.height as f32);
        let (x, y) = HOME_FIELDS[self.raids % HOME_FIELDS.len()];
        let at = V2::new(x * w, y * h);
        // The listed fields belong to the first base.
        if view.me.0 == 0 {
            V2::new(w - at.x, h - at.y)
        } else {
            at
        }
    }

    fn lead_raiders(&mut self, world: &World, view: &View, out: &mut Vec<Command>) {
        let party: Vec<&Entity> = self
            .raiders
            .iter()
            .filter_map(|&id| world.entity(id))
            .collect();
        let Some(lead) = party.first().map(|e| e.pos) else {
            return;
        };
        // The weather comes first.
        if self
            .raiders
            .iter()
            .any(|id| self.hiding.contains(id) || self.fleeing.contains(id))
        {
            return;
        }
        let foes: Vec<&Entity> = world
            .entities
            .iter()
            .filter(|e| e.owner != view.me && world.can_see(view.me, e))
            .collect();
        let ours: f32 = party.iter().map(|e| strength(e)).sum();
        let theirs: f32 = foes
            .iter()
            .filter(|e| e.pos.distance(lead) < 9.0)
            .map(|e| strength(e))
            .sum();
        // Raiders never trade blows with a stronger force, and go home if hurt.
        let worn = party.iter().all(|e| e.hp < stats(e.kind).hp * 0.4);
        if theirs > ours * 1.1 || worn {
            out.push(Command::Move {
                units: std::mem::take(&mut self.raiders),
                to: view.muster,
            });
            return;
        }
        let smart = self.profile().smart_targets;
        let worth = |e: &Entity| match e.kind {
            Kind::Unit(UnitKind::Gleaner) => Some(e.pos.distance(lead)),
            Kind::Structure(StructureKind::Vane | StructureKind::Kiln) if smart => {
                Some(e.pos.distance(lead) + 6.0)
            }
            _ => None,
        };
        let victim = foes
            .iter()
            .filter_map(|e| Some((worth(e)?, e.id)))
            .filter(|v| v.0 < HUNT)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        if let Some((_, target)) = victim {
            let units: Vec<EntityId> = party
                .iter()
                .filter(|e| e.activity != Activity::Attacking(target))
                .map(|e| e.id)
                .collect();
            if !units.is_empty() {
                out.push(Command::Attack { units, target });
            }
        } else if party.iter().all(|e| e.activity == Activity::Idle) {
            self.raids += 1;
            out.push(Command::Move {
                units: self.raiders.clone(),
                to: self.hunting_ground(world, view),
            });
        }
    }
}
