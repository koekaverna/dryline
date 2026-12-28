//! Finding bedrock before the storm arrives. Gleaners do this on their own.

use crate::World;
use crate::api::*;
use crate::sun::RADIUS;

/// Cautious driving speed used to judge how early to leave.
const PACE: f32 = 1.3;
const MARGIN: f32 = 8.0;
/// Units this close to a falling sun's landing point get out.
const CLEAR_OF_SUN: f32 = RADIUS + 1.0;

impl World {
    /// The closest spot well inside bedrock that `from` can drive to.
    pub(crate) fn refuge(&self, from: V2) -> Option<V2> {
        let here = Tile::containing(from);
        let rock = |t: Tile| self.map.get(t).is_some_and(|c| c.ground == Ground::Rock);
        self.nav
            .nearest(here, |t| {
                self.nav.connected(here, t)
                    && [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .all(|&(x, y)| rock(Tile::new(t.x + x, t.y + y)))
            })
            .map(Tile::center)
    }

    /// Whether something at `pos` should leave for `refuge` now, or must not set out for `work`.
    pub(crate) fn storm_threatens(&self, pos: V2, refuge: V2, work: V2) -> bool {
        let soon = |p: V2, travel: f32| {
            self.storm_eta(p)
                .is_some_and(|eta| eta < travel / PACE + MARGIN)
        };
        soon(pos, pos.distance(refuge)) || soon(work, pos.distance(work))
    }

    /// No sun falling and no crater still burning.
    pub(crate) fn sky_is_clear(&self) -> bool {
        self.suns.is_empty() && self.craters.iter().all(|c| c.heat <= 0.0)
    }

    /// Whether a tile lies in a crater that still burns.
    pub(crate) fn scorching(&self, t: Tile) -> bool {
        self.craters
            .iter()
            .any(|c| c.heat > 0.0 && t.center().distance(c.at) < c.radius + 0.5)
    }

    /// Whether `p` is under a falling sun or in a burning crater.
    pub(crate) fn blast_zone(&self, p: V2) -> bool {
        self.suns.iter().any(|s| p.distance(s.at) < CLEAR_OF_SUN)
            || self.scorching(Tile::containing(p))
    }

    /// The closest spot clear of every falling sun and burning crater.
    pub(crate) fn way_out(&self, from: V2) -> Option<V2> {
        let here = Tile::containing(from);
        self.nav
            .nearest(here, |t| {
                self.nav.connected(here, t) && !self.blast_zone(t.center())
            })
            .map(Tile::center)
    }

    /// Like `take_cover`, for the Small Sun: `Some` while unit `i` is getting out of
    /// the way, or holding back because `work` lies under it.
    pub(crate) fn flee_sun(&mut self, i: usize, work: V2) -> Option<Option<V2>> {
        let clear = self.sky_is_clear();
        let (id, pos) = (self.entities[i].id, self.entities[i].pos);
        let mind = self.minds.get_mut(&id)?;
        if clear {
            mind.braving = false;
            return None;
        }
        if mind.braving {
            return None;
        }
        if !self.blast_zone(pos) {
            // Do not set out for a spot that is about to burst.
            let doomed = self.suns.iter().any(|s| work.distance(s.at) < RADIUS);
            return doomed.then_some(None);
        }
        let out = self.way_out(pos)?;
        // Stay out afterwards rather than drifting back into the fire.
        self.minds.get_mut(&id)?.post = out;
        Some(Some(out))
    }

    /// `Some` while Gleaner `i` is hiding from the storm, holding where it should drive.
    /// `work` is where it would otherwise be going.
    pub(crate) fn take_cover(&mut self, i: usize, work: V2) -> Option<Option<V2>> {
        let id = self.entities[i].id;
        let pos = self.entities[i].pos;
        let calm = self.storm.is_none();
        let mind = self.minds.get_mut(&id)?;
        if calm {
            mind.defiant = false;
            mind.shelter = None;
            return None;
        }
        // A player who ordered it on during this storm knows best.
        let (defiant, known) = (mind.defiant, mind.shelter);
        if defiant {
            return None;
        }
        // Spare the search for rock when the storm's course misses both places.
        if self.storm_eta(pos).is_none() && self.storm_eta(work).is_none() {
            return None;
        }
        let refuge = known
            .filter(|&r| self.nav.open(Tile::containing(r)))
            .or_else(|| self.refuge(pos))?;
        if !self.storm_threatens(pos, refuge, work) {
            return None;
        }
        self.minds.get_mut(&id)?.shelter = Some(refuge);
        let safe = self
            .map
            .get(Tile::containing(pos))
            .is_some_and(|c| c.ground == Ground::Rock);
        // Several may share a refuge, so anywhere on rock next to it will do.
        Some((!safe || pos.distance(refuge) > 2.5).then_some(refuge))
    }
}
