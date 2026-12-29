//! What the computer builds and where.

use super::{Ai, View};
use crate::World;
use crate::api::*;
use crate::stats::stats;
use crate::storm::ROD_REACH;
use crate::world::top_left;

/// Soldiers wanted in hand before saving for a Spire, and for the much dearer Crucible.
const GUARD: usize = 3;
const SUN_GUARD: usize = 6;

impl Ai {
    /// The next structure worth having, and whether units should wait for it.
    fn wanted(&self, world: &World, view: &View) -> Option<(StructureKind, bool)> {
        use StructureKind::*;
        let p = world.player(view.me)?;
        let minutes = world.tick / (60 * u64::from(TICK_HZ));
        let have = |k| view.count(k);
        if have(Anchor) == 0 {
            return Some((Anchor, true));
        }
        if have(Vane) == 0 {
            return Some((Vane, true));
        }
        if have(Kiln) == 0 {
            return Some((Kiln, true));
        }
        // Count structures still rising so one shortage is not answered twice.
        let (made, used) = view.structures.iter().fold((0, 0), |(made, used), s| {
            let power = stats(Kind::Structure(s.1)).power;
            (made + power.max(0), used + (-power).max(0))
        });
        if made - used < 15 {
            return Some((Vane, true));
        }
        if have(Foundry) == 0 {
            return Some((Foundry, true));
        }
        let level = self.profile();
        let rich = p.credits > 1200;
        // Ahead of the luxuries, or the army would eat the money for ever.
        if let Some(want) = self.crucible_step(world, view, made - used) {
            return Some(want);
        }
        // The second one is worth saving for: it is another dock. Further ones wait for
        // spare money, or they would hold up everything below.
        let second = have(Kiln) < 2 && minutes >= level.second_kiln_from;
        if have(Kiln) < level.kilns && (p.credits > 2500 || second) {
            return Some((Kiln, second));
        }
        if have(Lance) < 1 && minutes >= level.lance_from {
            return Some((Lance, false));
        }
        if have(Spire) == 0 && minutes >= level.spire_from {
            return Some((Spire, view.army.len() >= GUARD));
        }
        // Spare money goes into production lines, lightning rods and turrets.
        let lines = have(Foundry);
        if lines < level.foundries && p.credits > if lines < 2 { level.spare } else { 6000 } {
            return Some((Foundry, false));
        }
        let bare = view
            .structures
            .iter()
            .filter(|s| s.1 != Vane && !rodded(view, s.2))
            .count();
        if rich && bare >= 2 && have(Vane) < level.rods {
            return Some((Vane, false));
        }
        let lances = if p.credits > 4000 {
            level.lances + 2
        } else {
            (minutes / 4 + 1).min(level.lances as u64) as usize
        };
        (have(Lance) < lances && rich).then_some((Lance, false))
    }

    /// The next step towards a Small Sun, once the economy is standing.
    fn crucible_step(
        &self,
        world: &World,
        view: &View,
        surplus: i32,
    ) -> Option<(StructureKind, bool)> {
        use StructureKind::*;
        let from = self.profile().crucible_from?;
        let minutes = world.tick / (60 * u64::from(TICK_HZ));
        let standing = view.count(Kiln) >= 2 && view.gleaners.len() >= 4;
        if !world.rules.small_sun || minutes < from || !standing || view.count(Crucible) > 0 {
            return None;
        }
        // A guard first, then every credit goes by: a slow save is the worst of both.
        let guarded = view.army.len() >= SUN_GUARD;
        if view.count(Spire) == 0 {
            return Some((Spire, guarded));
        }
        // Power first, or the new giant browns out its own base.
        if surplus + stats(Kind::Structure(Crucible)).power < 10 {
            return Some((Vane, guarded));
        }
        find_site(world, view, Crucible).map(|_| (Crucible, guarded))
    }

    /// Returns true while saving up for something essential.
    pub(super) fn construct(&mut self, world: &World, view: &View, out: &mut Vec<Command>) -> bool {
        let Some(p) = world.player(view.me) else {
            return false;
        };
        if let Some(job) = p.structure_job {
            let Kind::Structure(kind) = job.kind else {
                return false;
            };
            if job.ready {
                match find_site(world, view, kind) {
                    Some(at) => out.push(Command::Place { kind, at }),
                    None => out.push(Command::CancelBuild(job.kind)),
                }
            }
            return false;
        }
        // With no Gleaner left and no money for one, something has to be sold.
        let replacing = p
            .unit_queue
            .iter()
            .any(|j| j.kind == Kind::Unit(UnitKind::Gleaner));
        if view.gleaners.is_empty()
            && !replacing
            && p.credits < stats(Kind::Unit(UnitKind::Gleaner)).cost
        {
            use StructureKind::*;
            let luxury = [Crucible, Lance, Spire, Vane, Foundry, Kiln]
                .into_iter()
                .find_map(|k| {
                    let keep = usize::from(matches!(k, Vane | Foundry | Kiln));
                    view.structures.iter().filter(|s| s.1 == k).nth(keep)
                });
            if let Some(luxury) = luxury {
                out.push(Command::Sell(luxury.0));
                return true;
            }
        }
        let Some((kind, essential)) = self.wanted(world, view) else {
            return false;
        };
        let cost = stats(Kind::Structure(kind)).cost;
        if p.credits >= cost {
            // Do not start what there is no room for.
            if find_site(world, view, kind).is_some() {
                out.push(Command::Build(Kind::Structure(kind)));
            }
            return false;
        }
        // Raise money for a lost refinery by selling a luxury.
        if kind == StructureKind::Kiln && view.gleaners.is_empty() {
            let spare = view
                .structures
                .iter()
                .find(|s| matches!(s.1, StructureKind::Lance | StructureKind::Spire));
            if let Some(spare) = spare {
                out.push(Command::Sell(spare.0));
            }
        }
        essential
    }

    pub(super) fn train(
        &mut self,
        world: &World,
        view: &View,
        saving: bool,
        out: &mut Vec<Command>,
    ) {
        let Some(p) = world.player(view.me) else {
            return;
        };
        let lines = view.count(StructureKind::Foundry);
        if lines == 0 {
            return;
        }
        // Keep the muster point as the rally, clear of the buildings.
        for s in view
            .structures
            .iter()
            .filter(|s| s.1 == StructureKind::Foundry)
        {
            if world
                .entity(s.0)
                .is_some_and(|e| e.rally != Some(view.muster))
            {
                out.push(Command::SetRally {
                    structure: s.0,
                    to: view.muster,
                });
            }
        }
        if p.unit_queue.len() > lines.min(3) {
            return;
        }
        let queued_gleaners = p
            .unit_queue
            .iter()
            .filter(|j| j.kind == Kind::Unit(UnitKind::Gleaner))
            .count();
        let level = self.profile();
        let kilns = view.count(StructureKind::Kiln);
        let wanted_gleaners = (kilns.max(1) * level.gleaners_per_kiln).min(level.gleaners);
        let gleaners = view.gleaners.len();
        if gleaners + queued_gleaners < wanted_gleaners {
            // Without any Gleaner there is nothing to save with.
            if p.credits >= stats(Kind::Unit(UnitKind::Gleaner)).cost && (!saving || gleaners == 0)
            {
                out.push(Command::Build(Kind::Unit(UnitKind::Gleaner)));
            }
            return;
        }
        let cap = if p.credits > 4000 {
            level.army + level.army / 3
        } else {
            level.army
        };
        if saving || view.army.len() + p.unit_queue.len() >= cap {
            return;
        }
        let spire = view
            .structures
            .iter()
            .any(|s| s.1 == StructureKind::Spire && s.3);
        let unit = match level.mix[self.built % level.mix.len()] {
            UnitKind::Heron if !spire => UnitKind::Mastiff,
            kind => kind,
        };
        if p.credits >= stats(Kind::Unit(unit)).cost {
            self.built += 1;
            out.push(Command::Build(Kind::Unit(unit)));
        }
    }
}

fn rodded(view: &View, at: V2) -> bool {
    view.structures
        .iter()
        .any(|v| v.1 == StructureKind::Vane && v.2.distance(at) <= ROD_REACH)
}

fn find_site(world: &World, view: &View, kind: StructureKind) -> Option<Tile> {
    let enemy = world.map.base_sites()[1 - view.me.0 as usize];
    let heart = view.heart(world);
    // Turrets guard the side the enemy comes from.
    let near = if kind == StructureKind::Lance {
        let toward = enemy - heart;
        heart + toward * (8.0 / toward.length().max(1.0))
    } else {
        heart
    };
    // Further rods go where they shield the most.
    let shield = kind == StructureKind::Vane && view.count(StructureKind::Vane) > 0;
    let (w, h) = stats(Kind::Structure(kind)).footprint;
    let centre = Tile::containing(near);
    let mut best: Option<(f32, Tile)> = None;
    for dy in -12..=12 {
        for dx in -12..=12 {
            let at = Tile::new(centre.x + dx - w / 2, centre.y + dy - h / 2);
            let mid = V2::new(at.x as f32 + w as f32 * 0.5, at.y as f32 + h as f32 * 0.5);
            if world.check_site(view.me, kind, at).is_err() || mid.distance(view.muster) < 4.0 {
                continue;
            }
            let mut score = mid.distance(near);
            if shield {
                let covered = view
                    .structures
                    .iter()
                    .filter(|s| {
                        s.1 != StructureKind::Vane
                            && mid.distance(s.2) <= ROD_REACH
                            && !rodded(view, s.2)
                    })
                    .count();
                score -= 4.0 * covered as f32;
            }
            // A lane around every building keeps the base drivable.
            let crowded = world
                .entities
                .iter()
                .filter(|e| matches!(e.kind, Kind::Structure(_)))
                .any(|e| {
                    let o = top_left(e.kind, e.pos);
                    let (ow, oh) = stats(e.kind).footprint;
                    at.x <= o.x + ow && o.x <= at.x + w && at.y <= o.y + oh && o.y <= at.y + h
                });
            if crowded {
                score += 100.0;
            }
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, at));
            }
        }
    }
    best.map(|(_, at)| at)
}
