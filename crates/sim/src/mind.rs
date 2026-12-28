//! Private per-entity state that the presentation crates never see.

use crate::api::{EntityId, Tile, V2};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Order {
    #[default]
    Idle,
    Move(V2),
    AttackMove(V2),
    Attack(EntityId),
    /// Gleaner working the glass around a tile.
    Harvest(Tile),
    /// Gleaner carrying its load home, then back to this tile.
    Return(Tile),
}

#[derive(Clone, Debug, Default)]
pub struct Mind {
    pub order: Order,
    /// Destination of the group this unit moves with.
    pub via: Option<V2>,
    /// Ordered about by its player during the current storm, so it will not hide.
    pub defiant: bool,
    /// Ordered about while a sun was falling: stays where the player wants it.
    pub braving: bool,
    /// Refuge this Gleaner is heading to or waiting at.
    pub shelter: Option<V2>,
    /// Kiln or Anchor this Gleaner is delivering to.
    pub station: Option<EntityId>,
    /// Where an idle unit stands guard.
    pub post: V2,
    pub target: Option<EntityId>,
    /// Who hit this entity last.
    pub aggressor: Option<EntityId>,
    pub cooldown: u32,
    /// Closest approach to the destination so far and ticks without improving it.
    pub best: f32,
    pub stall: u16,
    /// Glass unloaded during the current visit to a Kiln.
    pub delivered: u32,
}

impl Mind {
    pub fn set_order(&mut self, order: Order) {
        self.order = order;
        self.via = None;
        self.target = None;
        self.aggressor = None;
        self.best = f32::MAX;
        self.stall = 0;
    }
}
