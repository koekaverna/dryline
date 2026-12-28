//! Targeting, firing and damage.

use crate::World;
use crate::api::*;
use crate::movement::{turn, turn_rates, wrap};
use crate::stats::{damage_factor, stats, traits};
use crate::world::surface_distance;

/// How far an idle unit strays from its post to fight.
pub const LEASH: f32 = 8.0;

pub struct Hit {
    shooter: EntityId,
    owner: PlayerId,
    kind: Kind,
    target: EntityId,
    at: V2,
    damage: f32,
    splash: f32,
}

/// Where a unit should drive to fight, or `None` to hold still.
pub type Advance = Option<V2>;

impl World {
    pub(crate) fn weapon_of(&self, i: usize) -> Option<Weapon> {
        let e = &self.entities[i];
        let mut w = stats(e.kind).weapon?;
        w.range *= self
            .player(e.owner)
            .map_or(1.0, |p| traits(p.faction).range);
        Some(w)
    }

    /// The best visible enemy for unit `i` within `reach`: armed ones first, then the closest.
    pub(crate) fn acquire(&self, i: usize, reach: f32, min_range: f32) -> Option<EntityId> {
        let me = &self.entities[i];
        let score = |e: &Entity| {
            if e.owner == me.owner || e.hp <= 0.0 {
                return None;
            }
            let d = surface_distance(me.pos, e);
            if d > reach || !self.can_see(me.owner, e) {
                return None;
            }
            let harmless = if stats(e.kind).weapon.is_none() {
                6.0
            } else {
                0.0
            };
            let too_close = if d < min_range { 20.0 } else { 0.0 };
            Some((d + harmless + too_close, e.id))
        };
        let units = self
            .grid
            .near(me.pos, reach + 1.0)
            .filter_map(|j| self.entities.get(j));
        let structures = self
            .entities
            .iter()
            .filter(|e| matches!(e.kind, Kind::Structure(_)));
        units
            .filter(|e| matches!(e.kind, Kind::Unit(_)))
            .chain(structures)
            .filter_map(score)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, id)| id)
    }

    /// Aims at the target and fires when possible.
    pub(crate) fn engage(
        &mut self,
        i: usize,
        target: EntityId,
        weapon: Weapon,
        hits: &mut Vec<Hit>,
    ) -> Advance {
        let t = self.entity(target)?;
        let (tpos, dist) = (t.pos, surface_distance(self.entities[i].pos, t));
        let e = &self.entities[i];
        let mobile = matches!(e.kind, Kind::Unit(_));
        if dist > weapon.range {
            return mobile.then_some(tpos);
        }
        if dist < weapon.min_range {
            // Step back until the weapon can bear.
            let away = e.pos - tpos;
            let back = e.pos + away * ((weapon.min_range - dist + 1.0) / away.length().max(0.1));
            return mobile.then_some(self.nav.reachable(e.pos, back));
        }
        let (body, turret) = turn_rates(e.kind);
        let bearing = (tpos - e.pos).angle();
        let id = e.id;
        let e = &mut self.entities[i];
        e.aim = turn(e.aim, bearing, turret * TICK_SECONDS);
        // A walker's rail is part of its body.
        if e.kind == Kind::Unit(UnitKind::Heron) {
            e.facing = turn(e.facing, bearing, body * TICK_SECONDS);
        }
        e.activity = Activity::Attacking(target);
        if wrap(bearing - e.aim).abs() > 0.2 {
            return None;
        }
        let (from, owner, kind) = (e.pos, e.owner, e.kind);
        let mind = self.minds.entry(id).or_default();
        if mind.cooldown == 0 {
            mind.cooldown = weapon.reload_ticks;
            self.events.push(Event::Shot {
                shooter: id,
                kind,
                from,
                to: tpos,
            });
            hits.push(Hit {
                shooter: id,
                owner,
                kind,
                target,
                at: tpos,
                damage: weapon.damage,
                splash: weapon.splash,
            });
        }
        None
    }

    /// Damage lands after everyone has fired, so turn order gives no edge.
    pub(crate) fn resolve(&mut self, hits: Vec<Hit>) {
        for hit in hits {
            self.events.push(Event::Impact {
                at: hit.at,
                splash: hit.splash,
            });
            let victims: Vec<(usize, f32)> = self
                .entities
                .iter()
                .enumerate()
                .filter(|(_, e)| e.owner != hit.owner)
                .filter_map(|(i, e)| {
                    if e.id == hit.target {
                        Some((i, 1.0))
                    } else if hit.splash > 0.0 && surface_distance(hit.at, e) <= hit.splash {
                        Some((i, 0.5))
                    } else {
                        None
                    }
                })
                .collect();
            for (i, share) in victims {
                let e = &self.entities[i];
                let armour = self
                    .player(e.owner)
                    .map_or(1.0, |p| traits(p.faction).damage_taken);
                let damage = hit.damage * share * armour * damage_factor(hit.kind, e.kind);
                let (id, owner, at) = (e.id, e.owner, e.pos);
                self.entities[i].hp -= damage;
                if let Some(m) = self.minds.get_mut(&id) {
                    m.aggressor = Some(hit.shooter);
                }
                self.alert(owner, at);
            }
        }
    }
}
