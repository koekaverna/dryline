//! State of one build card, and placement feedback.

use bevy::utils::default;
use dryline_sim::stats::MAX_QUEUE;
use dryline_sim::{EntityId, Kind, PlayerId, StructureKind, Tile, V2, World, stats};

pub const STRUCTURES: [StructureKind; 7] = [
    StructureKind::Vane,
    StructureKind::Kiln,
    StructureKind::Foundry,
    StructureKind::Spire,
    StructureKind::Lance,
    StructureKind::Anchor,
    StructureKind::Crucible,
];

/// Why a card cannot start a new job.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Missing(Vec<StructureKind>),
    /// Another structure is on the line.
    Busy(Kind),
    QueueFull,
    Credits(u32),
    /// Switched off for this match.
    Disabled,
    /// Only one may stand at a time.
    Owned,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Card {
    /// Jobs of this kind, including the one in progress.
    pub count: usize,
    pub progress: Option<f32>,
    /// Built and waiting to be placed.
    pub ready: bool,
    /// In progress but not advancing, because a prerequisite was lost.
    pub stalled: bool,
    /// The player's finished Crucible, whose charge `progress` then shows.
    pub crucible: Option<EntityId>,
    /// That Crucible may launch now.
    pub armed: bool,
    pub block: Option<Block>,
}

pub fn has_built(world: &World, player: PlayerId, kind: StructureKind) -> bool {
    world.entities.iter().any(|e| {
        e.owner == player
            && e.kind == Kind::Structure(kind)
            && !matches!(e.activity, dryline_sim::Activity::Constructing(_))
    })
}

pub fn card(world: &World, player: PlayerId, kind: Kind) -> Card {
    let Some(p) = world.players.get(player.0 as usize) else { return Card::default() };
    let s = stats(kind);
    if kind == Kind::Structure(StructureKind::Crucible) {
        if !world.rules.small_sun {
            return Card { block: Some(Block::Disabled), ..default() };
        }
        if let Some(e) = world.entities.iter().find(|e| e.owner == player && e.kind == kind) {
            let Some(charge) = world.charge(e.id) else { return Card { block: Some(Block::Owned), ..default() } };
            return Card {
                progress: Some(charge),
                stalled: p.power_used > p.power_made,
                crucible: Some(e.id),
                armed: world.can_kindle(player, e.id),
                ..default()
            };
        }
    }
    let missing: Vec<_> = s.requires.iter().copied().filter(|&r| !has_built(world, player, r)).collect();
    let mut card = Card::default();
    match kind {
        Kind::Structure(_) => {
            if let Some(job) = p.structure_job {
                if job.kind == kind {
                    card.count = 1;
                    card.ready = job.ready;
                    card.progress = Some(job.done_ticks as f32 / job.total_ticks.max(1) as f32);
                } else {
                    card.block = Some(Block::Busy(job.kind));
                }
            }
        }
        Kind::Unit(_) => {
            card.count = p.unit_queue.iter().filter(|j| j.kind == kind).count();
            card.progress = p
                .unit_queue
                .first()
                .filter(|j| j.kind == kind)
                .map(|j| j.done_ticks as f32 / j.total_ticks.max(1) as f32);
            if p.unit_queue.len() >= MAX_QUEUE {
                card.block = Some(Block::QueueFull);
            }
        }
    }
    card.stalled = card.progress.is_some() && !card.ready && !missing.is_empty();
    if !missing.is_empty() {
        card.block = Some(Block::Missing(missing));
    } else if card.block.is_none() && p.credits < s.cost && !(matches!(kind, Kind::Structure(_)) && card.count > 0) {
        card.block = Some(Block::Credits(s.cost - p.credits));
    }
    card
}

/// Top-left tile of a footprint centred under the cursor.
pub fn footprint_at(kind: StructureKind, cursor: V2) -> Tile {
    let (w, h) = stats(Kind::Structure(kind)).footprint;
    Tile::containing(cursor - V2::new((w - 1) as f32 * 0.5, (h - 1) as f32 * 0.5))
}

/// Whether a single tile of the footprint is the problem.
pub fn tile_blocked(world: &World, player: PlayerId, t: Tile) -> bool {
    let rock = world.map.get(t).is_some_and(|c| c.ground == dryline_sim::Ground::Rock);
    let taken = world.entities.iter().any(|e| match e.kind {
        Kind::Structure(_) => {
            let (w, h) = stats(e.kind).footprint;
            let c = t.center();
            (c.x - e.pos.x).abs() < w as f32 * 0.5 && (c.y - e.pos.y).abs() < h as f32 * 0.5
        }
        Kind::Unit(_) => e.owner != player && Tile::containing(e.pos) == t,
    });
    !rock || taken
}
