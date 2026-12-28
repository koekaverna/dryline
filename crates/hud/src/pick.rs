//! Choosing entities from a screen position or rectangle.

use bevy::prelude::*;
use dryline_sim::{Entity, EntityId, Kind, PlayerId, StructureKind, Tile, Visibility, World, stats};
use dryline_view::Sim;

use crate::camera::View;

/// Fog check for the presentation side.
pub fn visible(world: &World, player: PlayerId, e: &Entity) -> bool {
    if e.owner == player {
        return true;
    }
    let (w, h) = stats(e.kind).footprint;
    let corner = Tile::containing(e.pos - dryline_sim::V2::new(w as f32 * 0.5 - 0.5, h as f32 * 0.5 - 0.5));
    (0..h).any(|y| (0..w).any(|x| world.visibility(player, Tile::new(corner.x + x, corner.y + y)) == Visibility::Visible))
}

pub fn height(kind: Kind) -> f32 {
    match kind {
        Kind::Unit(_) => 0.8,
        Kind::Structure(StructureKind::Anchor | StructureKind::Spire) => 2.4,
        Kind::Structure(StructureKind::Lance) => 1.4,
        Kind::Structure(StructureKind::Crucible) => 2.2,
        Kind::Structure(_) => 1.6,
    }
}

/// Distance along the ray to an axis-aligned box, if it is hit.
fn ray_box(from: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let inv = dir.recip();
    let (a, b) = ((min - from) * inv, (max - from) * inv);
    let near = a.min(b).max_element();
    let far = a.max(b).min_element();
    (far >= near.max(0.0)).then_some(near.max(0.0))
}

/// The entity under the cursor. Units win over structures.
pub fn pick(sim: &Sim, view: &View, cursor: Vec2) -> Option<EntityId> {
    let (from, dir) = view.ray(cursor);
    let mut unit: Option<(f32, EntityId)> = None;
    let mut structure: Option<(f32, EntityId)> = None;
    for e in &sim.world.entities {
        if !visible(&sim.world, sim.local, e) {
            continue;
        }
        let pos = sim.smooth_pos(e);
        match e.kind {
            Kind::Unit(_) => {
                let centre = pos + Vec3::Y * 0.35;
                // Rank by how close the ray passes, so a crowd resolves to what is aimed at.
                let miss = (centre - from).cross(dir).length();
                if miss < stats(e.kind).radius + 0.25 && unit.is_none_or(|u| miss < u.0) {
                    unit = Some((miss, e.id));
                }
            }
            Kind::Structure(_) => {
                let (w, h) = stats(e.kind).footprint;
                let half = Vec3::new(w as f32 * 0.5, 0.0, h as f32 * 0.5);
                let top = half + Vec3::Y * height(e.kind);
                if let Some(t) = ray_box(from, dir, pos - half, pos + top)
                    && structure.is_none_or(|s| t < s.0)
                {
                    structure = Some((t, e.id));
                }
            }
        }
    }
    unit.or(structure).map(|(_, id)| id)
}

/// Own entities inside a screen rectangle. Harvesters and structures are left
/// out when there are fighters in it.
pub fn in_rect(sim: &Sim, view: &View, rect: Rect) -> Vec<EntityId> {
    let inside = |e: &&Entity| {
        e.owner == sim.local && view.project(sim.smooth_pos(e) + Vec3::Y * 0.3).is_some_and(|p| rect.contains(p))
    };
    let found: Vec<&Entity> = sim.world.entities.iter().filter(inside).collect();
    // A box takes the most combat-ready class in it: fighters, else other units, else structures.
    let rank = |e: &Entity| match e.kind {
        Kind::Unit(_) if stats(e.kind).weapon.is_some() => 2,
        Kind::Unit(_) => 1,
        Kind::Structure(_) => 0,
    };
    let best = found.iter().map(|e| rank(e)).max();
    found.iter().filter(|e| Some(rank(e)) == best).map(|e| e.id).collect()
}

/// All own entities of one kind currently on screen.
pub fn same_kind_on_screen(sim: &Sim, view: &View, kind: Kind) -> Vec<EntityId> {
    let screen = Rect::from_corners(Vec2::ZERO, view.size);
    sim.world
        .entities
        .iter()
        .filter(|e| e.owner == sim.local && e.kind == kind)
        .filter(|e| view.project(sim.smooth_pos(e)).is_some_and(|p| screen.contains(p)))
        .map(|e| e.id)
        .collect()
}

/// Every own armed unit.
pub fn army(sim: &Sim) -> Vec<EntityId> {
    sim.world
        .entities
        .iter()
        .filter(|e| e.owner == sim.local && matches!(e.kind, Kind::Unit(_)) && stats(e.kind).weapon.is_some())
        .map(|e| e.id)
        .collect()
}

/// New selection after picking `found`; `add` toggles a single entity or extends.
pub fn merge(current: &[EntityId], found: Vec<EntityId>, add: bool) -> Vec<EntityId> {
    if !add {
        return found;
    }
    let mut out = current.to_vec();
    if let [one] = found[..]
        && out.contains(&one)
    {
        out.retain(|&id| id != one);
        return out;
    }
    out.extend(found.into_iter().filter(|id| !current.contains(id)));
    out
}
