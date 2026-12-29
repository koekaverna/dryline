//! How the computer moves its army: gathering, waves, retreat, focus and cover.

use super::{Ai, View};
use crate::World;
use crate::api::*;
use crate::stats::stats;
use crate::world::surface_distance;

const THREAT_RANGE: f32 = 14.0;
/// Idle defenders further than this from the muster point go back to it.
const MUSTER_SPREAD: f32 = 5.0;
/// Gleaners further from home than this get an escort.
const ESCORT_BEYOND: f32 = 20.0;
/// Smaller waves stay together.
const FLANK_FROM: usize = 10;
/// Tiles of open sand attackers will cross under a storm. Bedrock shelters them.
const DASH: usize = 3;
/// How far ahead of the rest a machine may get before it stops, and starts again.
const STRETCH: (f32, f32) = (6.0, 3.0);
/// How far long guns trail the tanks on the march.
const TRAIL: f32 = 4.0;
/// How far a flanking prong swings out.
const FLANK_OFFSET: f32 = 26.0;

/// Fighting value: what it cost, scaled by the health left.
pub(super) fn strength(e: &Entity) -> f32 {
    let s = stats(e.kind);
    let weight = if matches!(e.kind, Kind::Structure(_)) {
        2.0
    } else {
        1.0
    };
    s.weapon
        .map_or(0.0, |_| s.cost as f32 * weight * (e.hp / s.hp))
}

impl Ai {
    /// Open ground in front of the base on the enemy's side, away from buildings and docks.
    pub(super) fn muster_point(&self, world: &World, view: &View) -> V2 {
        let heart = view.heart(world);
        let toward = world.map.base_sites()[1 - view.me.0 as usize] - heart;
        let dir = toward * (1.0 / toward.length().max(1.0));
        let clear = |p: V2| {
            let near_building = world
                .entities
                .iter()
                .any(|e| matches!(e.kind, Kind::Structure(_)) && surface_distance(p, e) < 5.0);
            !near_building && world.nav.open(Tile::containing(p))
        };
        (9..24)
            .map(|d| heart + dir * d as f32)
            .find(|&p| clear(p))
            .unwrap_or(heart + dir * 9.0)
    }

    /// Gets soldiers out of the storm's way. Gleaners look after themselves.
    pub(super) fn shelter(&mut self, world: &World, view: &View, out: &mut Vec<Command>) {
        if world.storm.is_none() {
            self.hiding.clear();
            return;
        }
        let mut orders: Vec<(V2, Vec<EntityId>)> = Vec::new();
        for &(id, pos, activity) in &view.army {
            if world.storm_eta(pos).is_none() {
                self.hiding.retain(|&h| h != id);
                continue;
            }
            let Some(refuge) = world.refuge(pos) else {
                continue;
            };
            if !world.storm_threatens(pos, refuge, pos) {
                self.hiding.retain(|&h| h != id);
                continue;
            }
            // Already on bedrock: safe, and still free to defend.
            if world
                .map
                .get(Tile::containing(pos))
                .is_some_and(|c| c.ground == Ground::Rock)
            {
                self.hiding.retain(|&h| h != id);
                continue;
            }
            let fresh = !self.hiding.contains(&id);
            if fresh {
                self.hiding.push(id);
            }
            if !(fresh || activity == Activity::Idle) {
                continue;
            }
            match orders.iter_mut().find(|o| o.0.distance(refuge) < 4.0) {
                Some(o) => o.1.push(id),
                None => orders.push((refuge, vec![id])),
            }
        }
        out.extend(
            orders
                .into_iter()
                .map(|(to, units)| Command::Move { units, to }),
        );
    }

    pub(super) fn fight(&mut self, world: &World, view: &View, out: &mut Vec<Command>) {
        let level = self.profile();
        self.attackers.retain(|&id| world.entity(id).is_some());
        self.flankers.retain(|id| self.attackers.contains(id));
        let foes: Vec<&Entity> = world
            .entities
            .iter()
            .filter(|e| e.owner != view.me && world.can_see(view.me, e))
            .collect();
        let retreating = self.retreat(world, view, &foes, out);
        let free = |id: EntityId| {
            !self.hiding.contains(&id) && !retreating.contains(&id) && !self.fleeing.contains(&id)
        };
        let free = |id: EntityId| free(id) && !self.raiders.contains(&id);
        let focused = if level.focus {
            focus_fire(world, view, &foes, &free)
        } else {
            Vec::new()
        };
        let busy: Vec<EntityId> = view
            .army
            .iter()
            .map(|u| u.0)
            .filter(|&id| !free(id) || focused.iter().any(|f| f.0.contains(&id)))
            .collect();
        self.march_flank(world, view, &busy, out);
        let mut home: Vec<(EntityId, V2, Activity)> = view
            .army
            .iter()
            .filter(|u| !self.attackers.contains(&u.0) && !busy.contains(&u.0))
            .copied()
            .collect();
        self.escort(world, view, &mut home, out);
        let ahead = self.ahead(world, view, &foes, &busy);
        let running: Vec<EntityId> = ahead
            .iter()
            .copied()
            .filter(|&id| {
                world
                    .entity(id)
                    .is_some_and(|e| e.activity == Activity::Moving)
            })
            .collect();
        if !running.is_empty() {
            out.push(Command::Stop { units: running });
        }
        let idle_attackers: Vec<(EntityId, V2)> = view
            .army
            .iter()
            .filter(|u| {
                u.2 == Activity::Idle && self.attackers.contains(&u.0) && !busy.contains(&u.0)
            })
            .filter(|u| !self.flankers.contains(&u.0) && !ahead.contains(&u.0))
            .map(|u| (u.0, u.1))
            .collect();

        // An enemy that can be seen near anything of ours.
        let threat = foes
            .iter()
            .find(|e| {
                view.structures
                    .iter()
                    .any(|s| s.2.distance(e.pos) < THREAT_RANGE)
                    || view
                        .gleaners
                        .iter()
                        .any(|g| g.1.distance(e.pos) < THREAT_RANGE)
            })
            .map(|e| e.pos);
        if let Some(at) = threat {
            let ready: Vec<EntityId> = home
                .iter()
                .filter(|u| u.2 == Activity::Idle)
                .map(|u| u.0)
                .collect();
            if !ready.is_empty() {
                out.push(Command::AttackMove {
                    units: ready,
                    to: at,
                });
            }
        } else {
            let stray: Vec<EntityId> = home
                .iter()
                .filter(|u| u.2 == Activity::Idle && u.1.distance(view.muster) > MUSTER_SPREAD)
                // Not while the weather sits on the muster point.
                .filter(|_| world.storm_eta(view.muster).is_none_or(|eta| eta > 20.0))
                .map(|u| u.0)
                .collect();
            let to = self.objective(world, view, view.muster);
            let (size, garrison) = if self.waves == 0 {
                (level.opening, level.garrison)
            } else {
                (
                    (level.wave + self.waves * level.growth).min(level.largest),
                    level.garrison,
                )
            };
            let due = level.first_wave.max(self.next_wave);
            // Hard strikes early while a storm blinds the enemy base.
            let covered =
                level.cover && world.in_storm(world.map.base_sites()[1 - view.me.0 as usize]);
            // An army that cannot grow to full strength attacks with what it has.
            let impatient = world.tick > due + 2 * level.wave_gap;
            let ready = home.len() >= size + garrison
                || ((impatient || covered) && home.len() >= (size / 2).max(3) + garrison);
            let on_time = world.tick >= due || (covered && world.tick >= level.first_wave);
            if ready && on_time && !self.stormy(world, view.muster, to) {
                // A wave is only so big; the rest stays to hold the base.
                let spare = home.len() - garrison;
                let going: Vec<EntityId> = home.iter().take(size.min(spare)).map(|u| u.0).collect();
                self.attackers.extend(&going);
                self.waves += 1;
                self.next_wave = world.tick + level.wave_gap;
                self.launch(world, view, going, to, out);
            } else if !stray.is_empty() {
                out.push(Command::AttackMove {
                    units: stray,
                    to: view.muster,
                });
            }
        }
        // Attackers that ran out of orders press on to the next thing.
        if let Some(&(_, from)) = idle_attackers.first() {
            let to = self.objective(world, view, from);
            if from.distance(to) < 4.0 {
                self.probe += 1;
            }
            let mut orders: Vec<(V2, Vec<EntityId>)> = Vec::new();
            for (id, at) in idle_attackers {
                // Those already there fight on: the storm only bars the way over sand.
                let Some(to) = self.within_reach(world, at, to) else {
                    continue;
                };
                match orders.iter_mut().find(|o| o.0 == to) {
                    Some(o) => o.1.push(id),
                    None => orders.push((to, vec![id])),
                }
            }
            out.extend(
                orders
                    .into_iter()
                    .map(|(to, units)| Command::AttackMove { units, to }),
            );
        }
        out.extend(
            focused
                .into_iter()
                .map(|(units, target)| Command::Attack { units, target }),
        );
    }

    /// Attackers that have outrun their wave and should let it catch up.
    fn ahead(
        &self,
        world: &World,
        view: &View,
        foes: &[&Entity],
        busy: &[EntityId],
    ) -> Vec<EntityId> {
        if !self.profile().together {
            return Vec::new();
        }
        let march: Vec<&Entity> = self
            .attackers
            .iter()
            .filter(|id| !busy.contains(id) && !self.flankers.contains(id))
            .filter_map(|&id| world.entity(id))
            .collect();
        let Some(first) = march.first() else {
            return Vec::new();
        };
        let goal = self.objective(world, view, first.pos);
        let to_go = |e: &Entity| {
            let long = e.kind == Kind::Unit(UnitKind::Heron);
            e.pos.distance(goal) - if long { TRAIL } else { 0.0 }
        };
        march
            .iter()
            .filter(|e| {
                let slack = match e.activity {
                    Activity::Moving => STRETCH.0,
                    Activity::Idle => STRETCH.1,
                    _ => return false,
                };
                // Only those still coming are worth waiting for.
                let rear = march
                    .iter()
                    .filter(|o| o.activity == Activity::Moving && o.pos.distance(e.pos) < 30.0)
                    .map(|o| to_go(o))
                    .fold(0.0, f32::max);
                // Nobody waits under the enemy's nose.
                let near = |at: V2| at.distance(e.pos) < THREAT_RANGE;
                to_go(e) + slack < rear
                    && !foes.iter().any(|f| near(f.pos))
                    && !self.known.iter().any(|k| near(k.1))
            })
            .map(|e| e.id)
            .collect()
    }

    /// Details a few soldiers to whichever Gleaner is working furthest afield.
    fn escort(
        &self,
        world: &World,
        view: &View,
        home: &mut Vec<(EntityId, V2, Activity)>,
        out: &mut Vec<Command>,
    ) {
        let size = self.profile().escort;
        let heart = view.heart(world);
        let far = view
            .gleaners
            .iter()
            .filter(|g| g.1.distance(heart) > ESCORT_BEYOND)
            .max_by(|a, b| a.1.distance(heart).total_cmp(&b.1.distance(heart)));
        let Some(&(_, at)) = far.filter(|_| size > 0 && home.len() > size) else {
            return;
        };
        let guards = home.split_off(home.len() - size);
        let units: Vec<EntityId> = guards
            .iter()
            .filter(|u| u.2 == Activity::Idle && u.1.distance(at) > 7.0)
            .map(|u| u.0)
            .collect();
        if !units.is_empty() && world.storm_eta(at).is_none() {
            out.push(Command::AttackMove { units, to: at });
        }
    }

    /// Sends a wave off, in two prongs if the level knows how.
    fn launch(
        &mut self,
        world: &World,
        view: &View,
        mut going: Vec<EntityId>,
        to: V2,
        out: &mut Vec<Command>,
    ) {
        if self.profile().flank && going.len() >= FLANK_FROM {
            let from = view.muster;
            let along = to - from;
            let side = V2::new(-along.y, along.x) * (FLANK_OFFSET / along.length().max(1.0));
            let side = if self.waves.is_multiple_of(2) {
                side
            } else {
                side * -1.0
            };
            let limit = V2::new(world.map.width as f32 - 8.0, world.map.height as f32 - 8.0);
            let via = from + along * 0.5 + side;
            let via = V2::new(via.x.clamp(8.0, limit.x), via.y.clamp(8.0, limit.y));
            self.flank_via = world.nav.reachable(from, via);
            self.flankers = going.split_off(going.len() / 2);
            out.push(Command::AttackMove {
                units: self.flankers.clone(),
                to: self.flank_via,
            });
        }
        out.push(Command::AttackMove { units: going, to });
    }

    /// Turns the flanking prong inwards once it has got round.
    fn march_flank(
        &mut self,
        world: &World,
        view: &View,
        busy: &[EntityId],
        out: &mut Vec<Command>,
    ) {
        let via = self.flank_via;
        let turning: Vec<(EntityId, V2)> = view
            .army
            .iter()
            .filter(|u| self.flankers.contains(&u.0) && !busy.contains(&u.0))
            .filter(|u| u.2 == Activity::Idle || u.1.distance(via) < 6.0)
            .map(|u| (u.0, u.1))
            .collect();
        if let Some(&(_, from)) = turning.first() {
            let units: Vec<EntityId> = turning.iter().map(|u| u.0).collect();
            self.flankers.retain(|id| !units.contains(id));
            out.push(Command::AttackMove {
                units,
                to: self.objective(world, view, from),
            });
        }
    }

    /// Whether the storm would catch a march from `from` to `to`.
    pub(super) fn stormy(&self, world: &World, from: V2, to: V2) -> bool {
        // A bold commander risks arriving under the storm, only not crossing it.
        let (legs, margin) = if self.profile().cover {
            (3, 10.0)
        } else {
            (4, 30.0)
        };
        (1..=legs).any(|k| {
            let p = from + (to - from) * (k as f32 / 4.0);
            let arrive = from.distance(p) / 1.6;
            world.storm_eta(p).is_some_and(|eta| eta < arrive + margin)
        })
    }

    /// `to`, or while a storm bars the way the closest known target that can be had.
    fn within_reach(&self, world: &World, from: V2, to: V2) -> Option<V2> {
        if !caught_out(world, from, to) {
            return Some(to);
        }
        self.known
            .iter()
            .map(|k| k.1)
            .filter(|&at| !caught_out(world, from, at))
            .min_by(|a, b| from.distance(*a).total_cmp(&from.distance(*b)))
    }

    /// Pulls badly outmatched attackers back home and returns who is leaving.
    fn retreat(
        &mut self,
        world: &World,
        view: &View,
        foes: &[&Entity],
        out: &mut Vec<Command>,
    ) -> Vec<EntityId> {
        let Some(odds) = self.profile().retreat else {
            return Vec::new();
        };
        let attackers: Vec<&Entity> = self
            .attackers
            .iter()
            .filter_map(|&id| world.entity(id))
            .collect();
        let leaving: Vec<EntityId> = attackers
            .iter()
            // Near home there is nowhere to fall back to.
            .filter(|a| a.pos.distance(view.muster) > 20.0)
            .filter(|a| {
                let around = |e: &&&Entity, r: f32| e.pos.distance(a.pos) < r;
                let ours: f32 = attackers
                    .iter()
                    .filter(|e| around(e, 10.0))
                    .map(|e| strength(e))
                    .sum();
                let theirs: f32 = foes
                    .iter()
                    .filter(|e| around(e, 11.0))
                    .map(|e| strength(e))
                    .sum();
                theirs > ours * odds
            })
            .map(|a| a.id)
            .collect();
        if !leaving.is_empty() {
            self.attackers.retain(|id| !leaving.contains(id));
            out.push(Command::Move {
                units: leaving.clone(),
                to: view.muster,
            });
        }
        leaving
    }

    /// The most tempting known target, else the enemy base, else a sweep of the map.
    fn objective(&self, world: &World, view: &View, from: V2) -> V2 {
        let smart = self.profile().smart_targets;
        // Hard goes for what feeds the enemy and is poorly guarded.
        let score = |&(_, at, kind): &(EntityId, V2, Kind)| {
            let mut score = from.distance(at);
            // A Crucible has to go before it fires again.
            if kind == Kind::Structure(StructureKind::Crucible) {
                score -= 80.0;
            }
            if smart {
                score -= match kind {
                    Kind::Structure(StructureKind::Kiln) => 18.0,
                    Kind::Structure(StructureKind::Vane) => 10.0,
                    _ => 0.0,
                };
                let guarded = self.known.iter().any(|&(_, p, other)| {
                    p.distance(at) < 8.0 && other == Kind::Structure(StructureKind::Lance)
                });
                score += if guarded { 12.0 } else { 0.0 };
            }
            score
        };
        if let Some(&(_, at, _)) = self
            .known
            .iter()
            .min_by(|a, b| score(a).total_cmp(&score(b)))
        {
            return at;
        }
        let enemy = world.map.base_sites()[1 - view.me.0 as usize];
        if world.visibility(view.me, Tile::containing(enemy)) == Visibility::Hidden {
            return enemy;
        }
        let (w, h) = (world.map.width as f32, world.map.height as f32);
        let sweep = [
            (0.85, 0.85),
            (0.15, 0.85),
            (0.85, 0.15),
            (0.15, 0.15),
            (0.5, 0.5),
            (0.5, 0.85),
            (0.85, 0.5),
        ];
        let (x, y) = sweep[self.probe % sweep.len()];
        V2::new(x * w, y * h)
    }
}

/// Whether the storm would catch a march from `from` to `to` on open sand.
fn caught_out(world: &World, from: V2, to: V2) -> bool {
    if world.storm.is_none() {
        return false;
    }
    let length = from.distance(to);
    let bare = (0..=length as usize).filter(|&k| {
        let p = from + (to - from) * (k as f32 / length.max(1.0));
        let cell = world.map.get(Tile::containing(p));
        cell.is_some_and(|c| c.ground != Ground::Rock)
            && world
                .storm_eta(p)
                .is_some_and(|eta| eta < k as f32 / 1.6 + 4.0)
    });
    bare.count() > DASH
}

/// Turns several guns on the same enemy, weakest first.
fn focus_fire(
    world: &World,
    view: &View,
    foes: &[&Entity],
    free: &dyn Fn(EntityId) -> bool,
) -> Vec<(Vec<EntityId>, EntityId)> {
    let mut guns: Vec<&Entity> = view
        .army
        .iter()
        .filter(|u| free(u.0))
        .filter_map(|u| world.entity(u.0))
        .collect();
    let mut targets: Vec<&&Entity> = foes
        .iter()
        .filter(|e| stats(e.kind).weapon.is_some())
        .collect();
    targets.sort_by(|a, b| a.hp.total_cmp(&b.hp).then(a.id.cmp(&b.id)));
    let mut out = Vec::new();
    for t in targets {
        let can_hit = |g: &&Entity| {
            world
                .index_of(g.id)
                .and_then(|i| world.weapon_of(i))
                .is_some_and(|w| {
                    let d = surface_distance(g.pos, t);
                    d <= w.range && d >= w.min_range
                })
        };
        // Enough guns to finish it, the rest look further.
        let mut wanted = t.hp;
        let mut squad = Vec::new();
        guns.retain(|g| {
            let take = wanted > 0.0 && can_hit(g);
            if take {
                wanted -= stats(g.kind).weapon.map_or(0.0, |w| w.damage);
                if g.activity != Activity::Attacking(t.id) {
                    squad.push(g.id);
                }
            }
            !take
        });
        if !squad.is_empty() {
            out.push((squad, t.id));
        }
    }
    out
}
