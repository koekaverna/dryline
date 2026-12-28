//! Turning a click into commands.

use dryline_sim::{Command, EntityId, Kind, PlayerId, StructureKind, Tile, UnitKind, V2, Visibility, World, stats};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderKind {
    Move,
    Attack,
    AttackMove,
    Harvest,
    Rally,
}

/// What a right click (or an attack-move click) means for the selection.
/// The first element drives the cursor hint and the marker.
pub fn context(
    world: &World,
    local: PlayerId,
    selection: &[EntityId],
    target: Option<EntityId>,
    at: V2,
    attack_move: bool,
) -> Option<(OrderKind, Vec<Command>)> {
    let own: Vec<_> = selection.iter().filter_map(|&id| world.entity(id)).filter(|e| e.owner == local).collect();
    let units: Vec<EntityId> = own.iter().filter(|e| matches!(e.kind, Kind::Unit(_))).map(|e| e.id).collect();

    if units.is_empty() {
        let structure = own.iter().find(|e| e.kind == Kind::Structure(StructureKind::Foundry))?.id;
        return Some((OrderKind::Rally, vec![Command::SetRally { structure, to: at }]));
    }

    let armed = |id: &EntityId| world.entity(*id).is_some_and(|e| stats(e.kind).weapon.is_some());
    let (fighters, others): (Vec<_>, Vec<_>) = units.iter().copied().partition(armed);
    let enemy = target.and_then(|t| world.entity(t)).filter(|e| e.owner != local);

    if let Some(enemy) = enemy
        && !fighters.is_empty()
    {
        let mut commands = vec![Command::Attack { units: fighters, target: enemy.id }];
        if !others.is_empty() {
            commands.push(Command::Move { units: others, to: at });
        }
        return Some((OrderKind::Attack, commands));
    }

    if attack_move {
        return Some((OrderKind::AttackMove, vec![Command::AttackMove { units, to: at }]));
    }

    let tile = Tile::containing(at);
    let glass = world.map.get(tile).is_some_and(|c| c.glass > 0) && world.visibility(local, tile) != Visibility::Hidden;
    let gleaner = |id: &EntityId| world.entity(*id).is_some_and(|e| e.kind == Kind::Unit(UnitKind::Gleaner));
    let (gleaners, rest): (Vec<_>, Vec<_>) = units.iter().copied().partition(gleaner);
    if glass && !gleaners.is_empty() {
        let mut commands = vec![Command::Harvest { units: gleaners, at: tile }];
        if !rest.is_empty() {
            commands.push(Command::Move { units: rest, to: at });
        }
        return Some((OrderKind::Harvest, commands));
    }

    Some((OrderKind::Move, vec![Command::Move { units, to: at }]))
}
