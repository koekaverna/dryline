//! Private per-entity state that the presentation crates never see.

use crate::api::{EntityId, Tile, V2};
use crate::digest::{Digest, Mixer, digest_fields};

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
    /// Last tick each player had this unit in sight, for `World::shows` only.
    pub seen: [u64; 2],
}

// `seen` only decides what is drawn.
digest_fields!(Mind { order, via, defiant, braving, shelter, station, post, target, aggressor,
    cooldown, best, stall, delivered } skip { seen });

impl Digest for Order {
    fn feed(&self, to: &mut Mixer) {
        match self {
            Self::Idle => to.add(0),
            Self::Move(at) => {
                to.add(1);
                at.feed(to);
            }
            Self::AttackMove(at) => {
                to.add(2);
                at.feed(to);
            }
            Self::Attack(id) => {
                to.add(3);
                id.feed(to);
            }
            Self::Harvest(at) => {
                to.add(4);
                at.feed(to);
            }
            Self::Return(at) => {
                to.add(5);
                at.feed(to);
            }
        }
    }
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
