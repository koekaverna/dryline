//! Computer opponent. It reads what a player could see and acts only through `Command`.

mod build;
mod level;
mod raid;
mod sun;
mod war;

use crate::World;
use crate::api::*;
use crate::digest::digest_fields;
use crate::world::is_built;

pub(crate) use level::Profile;

#[derive(Debug)]
pub struct Ai {
    pub(crate) profile: Profile,
    /// Fast light units out after the enemy's economy.
    raiders: Vec<EntityId>,
    next_raid: u64,
    raids: usize,
    /// Half of a wave still on its way round the side.
    flankers: Vec<EntityId>,
    flank_via: V2,
    pub(crate) attackers: Vec<EntityId>,
    /// Units hiding from the current storm.
    hiding: Vec<EntityId>,
    /// Enemy structures seen and not yet found to be gone.
    known: Vec<(EntityId, V2, Kind)>,
    /// Soldiers running from a falling sun.
    fleeing: Vec<EntityId>,
    /// Where the current storm has passed on our side of the map.
    wake: Vec<V2>,
    pub(crate) waves: usize,
    pub(crate) next_wave: u64,
    built: usize,
    probe: usize,
}

digest_fields!(Ai { raiders, next_raid, raids, flankers, flank_via, attackers, hiding, known,
    fleeing, wake, waves, next_wave, built, probe } skip { profile });

struct View {
    me: PlayerId,
    structures: Vec<(EntityId, StructureKind, V2, bool)>,
    army: Vec<(EntityId, V2, Activity)>,
    gleaners: Vec<(EntityId, V2)>,
    /// Where the army gathers, in front of the base.
    muster: V2,
}

impl View {
    fn count(&self, kind: StructureKind) -> usize {
        self.structures.iter().filter(|s| s.1 == kind).count()
    }

    fn heart(&self, world: &World) -> V2 {
        self.structures
            .iter()
            .find(|s| s.1 == StructureKind::Anchor)
            .or(self.structures.first())
            .map_or(world.map.base_sites()[self.me.0 as usize], |s| s.2)
    }
}

impl Ai {
    pub fn new(level: Difficulty) -> Self {
        Self {
            profile: *level::profile(level),
            raiders: Vec::new(),
            next_raid: 0,
            raids: 0,
            flankers: Vec::new(),
            flank_via: V2::default(),
            attackers: Vec::new(),
            hiding: Vec::new(),
            known: Vec::new(),
            fleeing: Vec::new(),
            wake: Vec::new(),
            waves: 0,
            next_wave: 0,
            built: 0,
            probe: 0,
        }
    }

    fn profile(&self) -> Profile {
        self.profile
    }

    /// Ticks between decisions.
    pub fn reaction(&self) -> u64 {
        self.profile().reaction
    }

    pub fn think(&mut self, world: &World, me: PlayerId) -> Vec<Command> {
        let mut view = View {
            me,
            structures: Vec::new(),
            army: Vec::new(),
            gleaners: Vec::new(),
            muster: V2::default(),
        };
        for e in world.entities.iter().filter(|e| e.owner == me) {
            match e.kind {
                Kind::Structure(s) => view.structures.push((e.id, s, e.pos, is_built(e))),
                Kind::Unit(UnitKind::Gleaner) => view.gleaners.push((e.id, e.pos)),
                Kind::Unit(_) => view.army.push((e.id, e.pos, e.activity)),
            }
        }
        view.muster = self.muster_point(world, &view);
        self.remember(world, me);
        let mut out = Vec::new();
        let waiting = self.construct(world, &view, &mut out);
        self.train(world, &view, waiting, &mut out);
        self.shelter(world, &view, &mut out);
        self.flee(world, &view, &mut out);
        self.kindle(world, &view, &mut out);
        self.raid(world, &view, &mut out);
        self.fight(world, &view, &mut out);
        self.glean_the_wake(world, &view, &mut out);
        out
    }

    fn remember(&mut self, world: &World, me: PlayerId) {
        // Forget what we can see is no longer there.
        self.known.retain(|&(id, at, _)| {
            world.entity(id).is_some()
                || world.visibility(me, Tile::containing(at)) != Visibility::Visible
        });
        for e in &world.entities {
            if e.owner != me
                && matches!(e.kind, Kind::Structure(_))
                && !self.known.iter().any(|k| k.0 == e.id)
                && world.can_see(me, e)
            {
                self.known.push((e.id, e.pos, e.kind));
            }
        }
    }

    /// Once a storm has gone, work the glass it left on our side.
    fn glean_the_wake(&mut self, world: &World, view: &View, out: &mut Vec<Command>) {
        let bases = world.map.base_sites();
        let (home, enemy) = (bases[view.me.0 as usize], bases[1 - view.me.0 as usize]);
        // An order now would keep Gleaners standing under a falling sun.
        if !world.sky_is_clear() {
            return;
        }
        if let Some(storm) = world.storm {
            let c = storm.center;
            let inside = c.x > 4.0
                && c.y > 4.0
                && c.x < world.map.width as f32 - 4.0
                && c.y < world.map.height as f32 - 4.0;
            if world.storm_is_live() && inside && c.distance(home) < c.distance(enemy) {
                self.wake.push(c);
            }
            return;
        }
        let heart = view.heart(world);
        let spot = self
            .wake
            .iter()
            .copied()
            .filter(|p| p.distance(heart) > 10.0)
            .min_by(|a, b| a.distance(heart).total_cmp(&b.distance(heart)));
        self.wake.clear();
        if let Some(spot) = spot.filter(|p| p.distance(heart) < 45.0) {
            let units: Vec<EntityId> = view.gleaners.iter().step_by(2).map(|g| g.0).collect();
            if !units.is_empty() {
                out.push(Command::Harvest {
                    units,
                    at: Tile::containing(spot),
                });
            }
        }
    }
}
