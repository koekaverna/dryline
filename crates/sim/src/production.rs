//! Power, construction, unit queues, placement and selling.
//!
//! Costs are paid in full when a build is ordered, and cancelling returns them in full.

use crate::World;
use crate::api::*;
use crate::mind::Order;
use crate::stats::{self, stats};
use crate::world::{is_built, top_left};

impl World {
    pub(crate) fn has_built(&self, player: PlayerId, kind: StructureKind) -> bool {
        self.entities
            .iter()
            .any(|e| e.owner == player && e.kind == Kind::Structure(kind) && is_built(e))
    }

    fn requirements_met(&self, player: PlayerId, kind: Kind) -> bool {
        stats(kind)
            .requires
            .iter()
            .all(|&r| self.has_built(player, r))
    }

    pub(crate) fn build(&mut self, player: PlayerId, kind: Kind) {
        let s = stats(kind);
        let met = self.requirements_met(player, kind) && self.may_own_another(player, kind);
        let Some(p) = self.players.get_mut(player.0 as usize) else {
            return;
        };
        let room = match kind {
            Kind::Unit(_) => p.unit_queue.len() < stats::MAX_QUEUE,
            Kind::Structure(_) => p.structure_job.is_none(),
        };
        if !met || !room || p.credits < s.cost {
            return;
        }
        p.credits -= s.cost;
        let job = Production {
            kind,
            done_ticks: 0,
            total_ticks: s.build_ticks,
            ready: false,
        };
        match kind {
            Kind::Unit(_) => p.unit_queue.push(job),
            Kind::Structure(_) => p.structure_job = Some(job),
        }
    }

    pub(crate) fn cancel(&mut self, player: PlayerId, kind: Kind) {
        let Some(p) = self.players.get_mut(player.0 as usize) else {
            return;
        };
        let cancelled = match kind {
            // The newest entry goes first so progress on the front one is kept.
            Kind::Unit(_) => p
                .unit_queue
                .iter()
                .rposition(|j| j.kind == kind)
                .map(|i| p.unit_queue.remove(i)),
            Kind::Structure(_) => p.structure_job.take_if(|j| j.kind == kind),
        };
        if cancelled.is_some() {
            p.credits += stats(kind).cost;
        }
    }

    /// Position rules for a structure, whether or not one is ready.
    pub(crate) fn check_site(
        &self,
        player: PlayerId,
        kind: StructureKind,
        at: Tile,
    ) -> Result<(), PlaceError> {
        // Comes first: the sums below are only safe near the map.
        if self.map.get(at).is_none() {
            return Err(PlaceError::OutOfBounds);
        }
        let (w, h) = stats(Kind::Structure(kind)).footprint;
        let tiles = || (0..h).flat_map(move |y| (0..w).map(move |x| Tile::new(at.x + x, at.y + y)));
        if tiles().any(|t| self.map.get(t).is_none()) {
            return Err(PlaceError::OutOfBounds);
        }
        if tiles().any(|t| self.map.get(t).is_some_and(|c| c.ground != Ground::Rock)) {
            return Err(PlaceError::NeedsRock);
        }
        let mut near = false;
        for e in &self.entities {
            match e.kind {
                Kind::Structure(_) => {
                    let o = top_left(e.kind, e.pos);
                    let (ow, oh) = stats(e.kind).footprint;
                    // Free tiles between the two footprints, negative when they overlap.
                    let gx = (o.x - (at.x + w)).max(at.x - (o.x + ow));
                    let gy = (o.y - (at.y + h)).max(at.y - (o.y + oh));
                    if gx < 0 && gy < 0 {
                        return Err(PlaceError::Occupied);
                    }
                    near |= e.owner == player && gx.max(gy) <= stats::BUILD_REACH;
                }
                // Own units get out of the way; enemies hold their ground.
                Kind::Unit(_) => {
                    if e.owner != player && tiles().any(|t| t == Tile::containing(e.pos)) {
                        return Err(PlaceError::Occupied);
                    }
                }
            }
        }
        if near {
            return Ok(());
        }
        // An Anchor starts a base of its own wherever somebody is there to mark the spot.
        if kind != StructureKind::Anchor {
            return Err(PlaceError::TooFarFromBase);
        }
        if tiles().all(|t| self.visibility(player, t) == Visibility::Visible) {
            Ok(())
        } else {
            Err(PlaceError::NotScouted)
        }
    }

    pub(crate) fn place(&mut self, player: PlayerId, kind: StructureKind, at: Tile) {
        if self.can_place(player, kind, at).is_err() {
            return;
        }
        let (w, h) = stats(Kind::Structure(kind)).footprint;
        let centre = V2::new(at.x as f32 + w as f32 * 0.5, at.y as f32 + h as f32 * 0.5);
        let id = self.spawn(player, Kind::Structure(kind), centre);
        if let Some(e) = self.entities.last_mut() {
            e.activity = Activity::Constructing(0.0);
        }
        if let Some(p) = self.players.get_mut(player.0 as usize) {
            p.structure_job = None;
        }
        self.events.push(Event::StructurePlaced {
            id,
            owner: player,
            kind,
        });
    }

    pub(crate) fn sell(&mut self, player: PlayerId, id: EntityId) {
        let Some(i) = self.own_structure(player, id) else {
            return;
        };
        let e = self.entities.remove(i);
        self.minds.remove(&e.id);
        self.nav_dirty = true;
        self.tend_docks();
        let s = stats(e.kind);
        if let Some(p) = self.players.get_mut(player.0 as usize) {
            p.credits += (s.cost as f32 * stats::SELL_REFUND * (e.hp / s.hp)) as u32;
        }
    }

    pub(crate) fn raise_structures(&mut self) {
        let mut finished = Vec::new();
        for e in &mut self.entities {
            let Activity::Constructing(progress) = e.activity else {
                continue;
            };
            let rise = (stats(e.kind).build_ticks / 4).clamp(20, 80);
            let next = progress + 1.0 / rise as f32;
            if next < 1.0 {
                e.activity = Activity::Constructing(next);
            } else {
                e.activity = Activity::Idle;
                finished.push((e.id, e.owner, e.kind));
            }
        }
        for (id, owner, kind) in finished {
            if kind == Kind::Structure(StructureKind::Kiln)
                && let Some(at) = self.exit_of(id)
            {
                self.deliver(owner, UnitKind::Gleaner, at);
            }
        }
    }

    pub(crate) fn update_power(&mut self) {
        for i in 0..self.players.len() {
            let id = self.players[i].id;
            let (mut made, mut used) = (0, 0);
            for e in self
                .entities
                .iter()
                .filter(|e| e.owner == id && is_built(e))
            {
                let power = stats(e.kind).power;
                made += power.max(0);
                // Wind rotors run double inside the storm.
                if e.kind == Kind::Structure(StructureKind::Vane) && self.in_storm(e.pos) {
                    made += power;
                }
                used += (-power).max(0);
            }
            let p = &mut self.players[i];
            let was_low = p.power_used > p.power_made;
            p.power_made = made;
            p.power_used = used;
            if !was_low && used > made {
                self.events.push(Event::LowPower { owner: id });
            }
        }
    }

    pub(crate) fn low_power(&self, player: PlayerId) -> bool {
        self.player(player)
            .is_some_and(|p| p.power_used > p.power_made)
    }

    pub(crate) fn run_production(&mut self) {
        for i in 0..self.players.len() {
            let id = self.players[i].id;
            if self.players[i].defeated {
                continue;
            }
            // Half speed while the grid is short.
            if self.low_power(id) && self.tick.is_multiple_of(2) {
                continue;
            }
            if let Some(mut job) = self.players[i].structure_job
                && !job.ready
                && self.requirements_met(id, job.kind)
            {
                job.done_ticks += 1;
                if job.done_ticks >= job.total_ticks {
                    job.ready = true;
                    if let Kind::Structure(kind) = job.kind {
                        self.events.push(Event::StructureReady { owner: id, kind });
                    }
                }
                self.players[i].structure_job = Some(job);
            }
            let Some(&job) = self.players[i].unit_queue.first() else {
                continue;
            };
            let Kind::Unit(unit) = job.kind else { continue };
            if !self.requirements_met(id, job.kind) {
                continue;
            }
            if job.done_ticks < job.total_ticks {
                // Every further Foundry speeds the line up.
                let lines = self
                    .entities
                    .iter()
                    .filter(|e| {
                        e.owner == id
                            && e.kind == Kind::Structure(StructureKind::Foundry)
                            && is_built(e)
                    })
                    .count()
                    .min(3) as u32;
                self.players[i].unit_queue[0].done_ticks =
                    (job.done_ticks + lines).min(job.total_ticks);
                continue;
            }
            // The Foundry with a rally point is the one the player cares about.
            let foundries = || {
                self.entities.iter().filter(|e| {
                    e.owner == id
                        && e.kind == Kind::Structure(StructureKind::Foundry)
                        && is_built(e)
                })
            };
            let Some(foundry) = foundries()
                .find(|e| e.rally.is_some())
                .or_else(|| foundries().next())
            else {
                continue;
            };
            let (foundry, rally) = (foundry.id, foundry.rally);
            let Some(at) = self.exit_of(foundry) else {
                continue;
            };
            self.players[i].unit_queue.remove(0);
            let unit_id = self.deliver(id, unit, at);
            if let (Some(rally), Some(n)) = (rally, self.index_of(unit_id)) {
                let goal = self.nav.reachable(at, rally);
                let tile = Tile::containing(goal);
                let order = if unit != UnitKind::Gleaner {
                    Order::Move(goal)
                } else if self.map.get(tile).is_some_and(|c| c.glass > 0) {
                    Order::Harvest(tile)
                } else {
                    Order::Move(goal)
                };
                self.order(n, order);
            }
        }
    }

    fn deliver(&mut self, owner: PlayerId, kind: UnitKind, at: V2) -> EntityId {
        let id = self.spawn(owner, Kind::Unit(kind), at);
        self.events.push(Event::UnitReady { id, owner, kind });
        id
    }

    /// A free tile beside a structure, preferring its lower side.
    pub(crate) fn exit_of(&mut self, structure: EntityId) -> Option<V2> {
        self.refresh_nav();
        let e = self.entity(structure)?;
        let (w, h) = stats(e.kind).footprint;
        let below = Tile::containing(e.pos + V2::new(0.0, h as f32 * 0.5 + 0.5));
        let reach = w.max(h) + 2;
        let taken = |t: Tile| {
            self.entities
                .iter()
                .any(|u| matches!(u.kind, Kind::Unit(_)) && u.pos.distance(t.center()) < 0.9)
        };
        let ok = |t: Tile| {
            (t.x - below.x).abs() <= reach && (t.y - below.y).abs() <= reach && self.nav.open(t)
        };
        self.nav
            .nearest(below, |t| ok(t) && !taken(t))
            .or_else(|| self.nav.nearest(below, ok))
            .map(Tile::center)
    }
}
