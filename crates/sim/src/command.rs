//! Turns player commands into unit orders, ignoring anything illegal.

use crate::World;
use crate::api::*;
use crate::mind::Order;
use crate::stats::stats;

/// Gap between formation slots, wider than the biggest unit.
const SPACING: f32 = 1.3;

impl World {
    pub(crate) fn apply(&mut self, player: PlayerId, command: &Command) {
        if self.player(player).is_none_or(|p| p.defeated) {
            return;
        }
        match command {
            Command::Move { units, to } => self.order_group(player, units, *to, false),
            Command::AttackMove { units, to } => self.order_group(player, units, *to, true),
            Command::Attack { units, target } => {
                let legal = self
                    .entity(*target)
                    .is_some_and(|t| t.owner != player && self.can_see(player, t));
                if !legal {
                    return;
                }
                for i in self.own_units(player, units) {
                    if stats(self.entities[i].kind).weapon.is_some() {
                        self.command(i, Order::Attack(*target));
                    }
                }
            }
            Command::Harvest { units, at } => {
                if self.map.get(*at).is_none() {
                    return;
                }
                for i in self.own_units(player, units) {
                    if self.entities[i].kind == Kind::Unit(UnitKind::Gleaner) {
                        self.command(i, Order::Harvest(*at));
                    }
                }
            }
            Command::Stop { units } => {
                for i in self.own_units(player, units) {
                    let pos = self.entities[i].pos;
                    self.command(i, Order::Idle);
                    if let Some(m) = self.minds.get_mut(&self.entities[i].id) {
                        m.post = pos;
                    }
                }
            }
            Command::Build(kind) => self.build(player, *kind),
            Command::CancelBuild(kind) => self.cancel(player, *kind),
            Command::Place { kind, at } => self.place(player, *kind, *at),
            Command::SetRally { structure, to } => {
                if let Some(i) = self.own_structure(player, *structure)
                    && to.is_finite()
                    && self.map.get(Tile::containing(*to)).is_some()
                {
                    self.entities[i].rally = Some(*to);
                }
            }
            Command::Sell(id) => self.sell(player, *id),
            Command::Kindle { crucible, at } => self.kindle(player, *crucible, *at),
        }
    }

    pub(crate) fn own_structure(&self, player: PlayerId, id: EntityId) -> Option<usize> {
        self.index_of(id).filter(|&i| {
            let e = &self.entities[i];
            e.owner == player && matches!(e.kind, Kind::Structure(_))
        })
    }

    fn own_units(&self, player: PlayerId, ids: &[EntityId]) -> Vec<usize> {
        let mut found: Vec<usize> = ids
            .iter()
            .filter_map(|&id| self.index_of(id))
            .filter(|&i| {
                self.entities[i].owner == player && matches!(self.entities[i].kind, Kind::Unit(_))
            })
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// An order from the player, which also stops a unit hiding from the current storm.
    pub(crate) fn command(&mut self, i: usize, order: Order) {
        let defiant = self.storm.is_some();
        let braving = !self.sky_is_clear();
        self.order(i, order);
        if let Some(m) = self.minds.get_mut(&self.entities[i].id) {
            m.defiant = defiant;
            m.braving = braving;
        }
    }

    pub(crate) fn order(&mut self, i: usize, order: Order) {
        if let Some(m) = self.minds.get_mut(&self.entities[i].id) {
            m.set_order(order);
        }
    }

    fn order_group(&mut self, player: PlayerId, ids: &[EntityId], to: V2, attack: bool) {
        let units = self.own_units(player, ids);
        let Some(&first) = units.first() else { return };
        if !to.is_finite() {
            return;
        }
        let limit = V2::new(self.map.width as f32 - 0.5, self.map.height as f32 - 0.5);
        let to = V2::new(to.x.clamp(0.5, limit.x), to.y.clamp(0.5, limit.y));
        let via = self.nav.reachable(self.entities[first].pos, to);
        let slots = self.formation(&units, via);
        for (i, slot) in slots {
            let armed = stats(self.entities[i].kind).weapon.is_some();
            let order = if attack && armed {
                Order::AttackMove(slot)
            } else {
                Order::Move(slot)
            };
            self.command(i, order);
            if let Some(m) = self.minds.get_mut(&self.entities[i].id) {
                m.via = Some(via);
            }
        }
    }

    /// Spreads a group over reachable spots around the destination.
    fn formation(&self, units: &[usize], goal: V2) -> Vec<(usize, V2)> {
        let mut slots = vec![goal];
        let mut ring: i32 = 1;
        while slots.len() < units.len() && ring < 24 {
            for y in -ring..=ring {
                for x in -ring..=ring {
                    if x.abs().max(y.abs()) != ring || slots.len() >= units.len() {
                        continue;
                    }
                    let p = goal + V2::new(x as f32, y as f32) * SPACING;
                    if self
                        .nav
                        .connected(Tile::containing(goal), Tile::containing(p))
                    {
                        slots.push(p);
                    }
                }
            }
            ring += 1;
        }
        // Units keep their relative places: far slots go to the units already on that side.
        let centre = units
            .iter()
            .fold(V2::default(), |a, &i| a + self.entities[i].pos)
            * (1.0 / units.len() as f32);
        let offset = centre - goal;
        slots.sort_by(|a, b| b.distance(goal).total_cmp(&a.distance(goal)));
        let mut free = units.to_vec();
        let mut out = Vec::with_capacity(units.len());
        for slot in slots {
            let wanted = slot + offset;
            let Some(n) = (0..free.len()).min_by(|&a, &b| {
                self.entities[free[a]]
                    .pos
                    .distance(wanted)
                    .total_cmp(&self.entities[free[b]].pos.distance(wanted))
            }) else {
                break;
            };
            out.push((free.remove(n), slot));
        }
        out.extend(free.into_iter().map(|i| (i, goal)));
        out
    }
}
