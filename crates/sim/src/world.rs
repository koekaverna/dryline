//! World state and the tick entry point.

use std::collections::BTreeMap;

use crate::Map;
use crate::ai::Ai;
use crate::api::*;
use crate::digest::{Digest, Mixer};
use crate::exact;
use crate::fog::Fog;
use crate::grid::Grid;
use crate::mind::{Mind, Order};
use crate::nav::Nav;
use crate::rng::Rng;
use crate::stats::{self, stats};
use crate::storm::Weather;

/// Minimum ticks between two `UnderAttack` events for one player.
const ALERT_GAP: u64 = 10 * TICK_HZ as u64;
const FOG_EVERY: u64 = 4;
/// Ticks a unit stays on an enemy's screen after leaving sight.
const LINGER: u64 = 3 * TICK_HZ as u64 / 2;

pub struct World {
    pub tick: u64,
    pub map: Map,
    pub players: Vec<Player>,
    /// Sorted by id.
    pub entities: Vec<Entity>,
    pub storm: Option<Storm>,
    pub rules: Rules,
    /// Small Suns in the air.
    pub suns: Vec<SmallSun>,
    pub craters: Vec<Crater>,
    /// Ticks each Crucible has charged.
    pub(crate) charges: BTreeMap<EntityId, u32>,
    pub(crate) events: Vec<Event>,
    next_id: u32,
    pub(crate) minds: BTreeMap<EntityId, Mind>,
    /// Gleaners queued at each Kiln or Anchor, the first being served.
    pub(crate) docks: BTreeMap<EntityId, Vec<EntityId>>,
    pub(crate) nav: Nav,
    /// Set when structures appear or vanish.
    pub(crate) nav_dirty: bool,
    pub(crate) grid: Grid,
    pub(crate) fog: Vec<Fog>,
    pub(crate) rng: Rng,
    pub(crate) weather: Weather,
    pub(crate) ai: Vec<Ai>,
    last_alert: Vec<Option<u64>>,
    /// Lets tests run scenes without giving both sides a base.
    #[cfg(test)]
    pub(crate) no_defeat: bool,
}

impl Digest for World {
    fn feed(&self, to: &mut Mixer) {
        // Spelled out, so that a new field asks to be considered. The way fields and the
        // grid follow from the rest, and events only tell what has happened.
        let Self {
            tick,
            map,
            players,
            entities,
            storm,
            rules,
            suns,
            craters,
            charges,
            events: _,
            next_id,
            minds,
            docks,
            nav: _,
            nav_dirty,
            grid: _,
            fog,
            rng,
            weather,
            ai,
            last_alert,
            #[cfg(test)]
                no_defeat: _,
        } = self;
        tick.feed(to);
        map.feed(to);
        players.feed(to);
        entities.feed(to);
        storm.feed(to);
        rules.feed(to);
        suns.feed(to);
        craters.feed(to);
        charges.feed(to);
        next_id.feed(to);
        minds.feed(to);
        docks.feed(to);
        nav_dirty.feed(to);
        fog.feed(to);
        rng.feed(to);
        weather.feed(to);
        ai.feed(to);
        last_alert.feed(to);
    }
}

/// Top-left tile of a footprint centred on `pos`.
pub(crate) fn top_left(kind: Kind, pos: V2) -> Tile {
    let (w, h) = stats(kind).footprint;
    Tile::containing(pos - V2::new(w as f32 * 0.5 - 0.5, h as f32 * 0.5 - 0.5))
}

/// Distance from a point to the outer edge of an entity.
pub(crate) fn surface_distance(from: V2, e: &Entity) -> f32 {
    match e.kind {
        Kind::Unit(_) => (from.distance(e.pos) - stats(e.kind).radius).max(0.0),
        Kind::Structure(_) => {
            let (w, h) = stats(e.kind).footprint;
            let dx = ((from.x - e.pos.x).abs() - w as f32 * 0.5).max(0.0);
            let dy = ((from.y - e.pos.y).abs() - h as f32 * 0.5).max(0.0);
            exact::hypot(dx, dy)
        }
    }
}

pub(crate) fn is_built(e: &Entity) -> bool {
    !matches!(e.activity, Activity::Constructing(_))
}

impl World {
    /// Two-player skirmish: player 0 is human, player 1 is the AI.
    pub fn skirmish(seed: u64, human: Faction, ai: Faction) -> Self {
        Self::skirmish_with(seed, human, ai, Difficulty::Normal)
    }

    pub fn skirmish_with(seed: u64, human: Faction, ai: Faction, difficulty: Difficulty) -> Self {
        let rules = Rules {
            difficulty,
            ..Rules::default()
        };
        Self::skirmish_by(rules, seed, human, ai)
    }

    /// A match between two people. Two machines that feed it the same commands on the same
    /// ticks go through the same match.
    pub fn duel(rules: Rules, seed: u64, factions: [Faction; 2]) -> Self {
        let mut world = Self::skirmish_by(rules, seed, factions[0], factions[1]);
        for player in &mut world.players {
            player.is_ai = false;
        }
        world
    }

    pub fn skirmish_by(rules: Rules, seed: u64, human: Faction, ai: Faction) -> Self {
        let map = Map::generate(seed, 96, 96);
        let bases = map.base_sites();
        let fog = vec![Fog::new(map.width, map.height); 2];
        let mut seeded = Rng::new(seed ^ 0x57_0121);
        let mut world = Self {
            tick: 0,
            map,
            players: Vec::new(),
            entities: Vec::new(),
            storm: None,
            rules,
            suns: Vec::new(),
            craters: Vec::new(),
            charges: BTreeMap::new(),
            events: Vec::new(),
            next_id: 1,
            minds: BTreeMap::new(),
            docks: BTreeMap::new(),
            nav: Nav::default(),
            nav_dirty: true,
            grid: Grid::default(),
            fog,
            rng: Rng::new(seed ^ 0xD21_11E),
            weather: Weather::new(seeded.range(130.0, 165.0)),
            ai: (0..2).map(|_| Ai::new(rules.difficulty)).collect(),
            last_alert: vec![None; 2],
            #[cfg(test)]
            no_defeat: false,
        };
        for (i, faction) in [human, ai].into_iter().enumerate() {
            let id = PlayerId(i as u8);
            world.players.push(Player {
                id,
                faction,
                is_ai: i == 1,
                credits: stats::START_CREDITS,
                power_made: 20,
                power_used: 0,
                structure_job: None,
                unit_queue: Vec::new(),
                defeated: false,
            });
            let base = Tile::containing(bases[i]).center();
            // Mirrored for the second player.
            let side = if i == 0 { 1.0 } else { -1.0 };
            world.spawn(id, Kind::Structure(StructureKind::Anchor), base);
            for (kind, offset) in [
                (UnitKind::Gleaner, V2::new(3.0, 0.0)),
                (UnitKind::Jackal, V2::new(0.0, 3.0)),
                (UnitKind::Mastiff, V2::new(3.0, 3.0)),
            ] {
                world.spawn(id, Kind::Unit(kind), base + offset * side);
            }
        }
        world.refresh_nav();
        world.update_power();
        world.update_fog();
        world
    }

    pub(crate) fn spawn(&mut self, owner: PlayerId, kind: Kind, pos: V2) -> EntityId {
        let id = EntityId(self.next_id);
        self.next_id += 1;
        let centre = V2::new(self.map.width as f32, self.map.height as f32) * 0.5;
        let facing = match kind {
            Kind::Unit(_) => (centre - pos).angle(),
            Kind::Structure(_) => 0.0,
        };
        self.entities.push(Entity {
            id,
            owner,
            kind,
            pos,
            prev_pos: pos,
            facing,
            prev_facing: facing,
            aim: facing,
            hp: stats(kind).hp,
            activity: Activity::Idle,
            cargo: 0,
            rally: None,
        });
        let mut mind = Mind {
            post: pos,
            ..Mind::default()
        };
        match kind {
            Kind::Unit(UnitKind::Gleaner) => mind.set_order(Order::Harvest(Tile::containing(pos))),
            Kind::Unit(_) => {}
            Kind::Structure(_) => self.nav_dirty = true,
        }
        self.minds.insert(id, mind);
        id
    }

    pub(crate) fn index_of(&self, id: EntityId) -> Option<usize> {
        self.entities.binary_search_by_key(&id, |e| e.id).ok()
    }

    pub(crate) fn player(&self, id: PlayerId) -> Option<&Player> {
        self.players.get(id.0 as usize)
    }

    pub(crate) fn refresh_nav(&mut self) {
        if !self.nav_dirty {
            return;
        }
        let footprints = self
            .entities
            .iter()
            .filter(|e| matches!(e.kind, Kind::Structure(_)))
            .map(|e| (top_left(e.kind, e.pos), stats(e.kind).footprint));
        self.nav.rebuild(&self.map, footprints);
        self.nav_dirty = false;
    }

    /// Advance one tick. Commands that are not legal for the player are ignored.
    pub fn step(&mut self, commands: &[(PlayerId, Command)]) {
        self.tick += 1;
        for e in &mut self.entities {
            e.prev_pos = e.pos;
            e.prev_facing = e.facing;
        }
        self.refresh_nav();
        for (player, command) in commands {
            self.apply(*player, command);
        }
        self.run_ai();
        self.refresh_nav();
        self.raise_structures();
        self.update_power();
        self.run_production();
        self.refresh_nav();
        self.tend_docks();
        self.run_entities();
        self.run_storm();
        self.run_suns();
        self.remove_dead();
        self.tend_docks();
        self.refresh_nav();
        if self.tick.is_multiple_of(FOG_EVERY) {
            self.update_fog();
        }
        self.check_defeat();
    }

    fn run_ai(&mut self) {
        let mut brains = std::mem::take(&mut self.ai);
        for (i, ai) in brains.iter_mut().enumerate() {
            let Some(p) = self.players.get(i) else {
                continue;
            };
            // Staggered so two computer players do not move in lockstep.
            if !p.is_ai || p.defeated || !(self.tick + i as u64 * 7).is_multiple_of(ai.reaction()) {
                continue;
            }
            let id = p.id;
            for command in ai.think(self, id) {
                self.apply(id, &command);
                self.refresh_nav();
            }
        }
        self.ai = brains;
    }

    pub(crate) fn alert(&mut self, owner: PlayerId, at: V2) {
        let Some(last) = self.last_alert.get_mut(owner.0 as usize) else {
            return;
        };
        if last.is_none_or(|t| self.tick >= t + ALERT_GAP) {
            *last = Some(self.tick);
            self.events.push(Event::UnderAttack { owner, at });
        }
    }

    fn remove_dead(&mut self) {
        let mut i = 0;
        while i < self.entities.len() {
            if self.entities[i].hp > 0.0 {
                i += 1;
                continue;
            }
            let e = self.entities.remove(i);
            self.minds.remove(&e.id);
            self.nav_dirty |= matches!(e.kind, Kind::Structure(_));
            self.events.push(Event::Destroyed {
                id: e.id,
                owner: e.owner,
                kind: e.kind,
                at: e.pos,
            });
        }
    }

    fn update_fog(&mut self) {
        let storm = self
            .storm
            .filter(|_| self.storm_is_live())
            .map(|s| (s.center, s.radius));
        let glares: Vec<(V2, f32)> = self.glares().collect();
        for (i, fog) in self.fog.iter_mut().enumerate() {
            fog.dim();
            for &(at, radius) in &glares {
                fog.reveal(at, radius, None);
            }
            let Some(player) = self.players.get(i) else {
                continue;
            };
            let low_power = player.power_used > player.power_made;
            for e in self.entities.iter().filter(|e| e.owner == player.id) {
                let mut sight = stats(e.kind).sight;
                if !is_built(e) {
                    sight = 3.0;
                } else if low_power && e.kind == Kind::Structure(StructureKind::Spire) {
                    sight = 4.0;
                }
                fog.reveal(e.pos, sight, storm);
            }
        }
        for e in &self.entities {
            for (i, player) in self.players.iter().enumerate().take(2) {
                if matches!(e.kind, Kind::Unit(_))
                    && self.can_see(player.id, e)
                    && let Some(mind) = self.minds.get_mut(&e.id)
                {
                    mind.seen[i] = self.tick;
                }
            }
        }
    }

    fn check_defeat(&mut self) {
        #[cfg(test)]
        if self.no_defeat {
            return;
        }
        for i in 0..self.players.len() {
            let id = self.players[i].id;
            let alive = self
                .entities
                .iter()
                .any(|e| e.owner == id && matches!(e.kind, Kind::Structure(_)));
            if !alive && !self.players[i].defeated {
                self.players[i].defeated = true;
                self.events.push(Event::Defeated { player: id });
            }
        }
    }

    /// Whether `player` currently knows where this entity is.
    pub(crate) fn can_see(&self, player: PlayerId, e: &Entity) -> bool {
        if e.owner == player {
            return true;
        }
        match e.kind {
            Kind::Unit(_) => {
                self.visibility(player, Tile::containing(e.pos)) == Visibility::Visible
            }
            Kind::Structure(_) => {
                let at = top_left(e.kind, e.pos);
                let (w, h) = stats(e.kind).footprint;
                (0..h).any(|y| {
                    (0..w).any(|x| {
                        self.visibility(player, Tile::new(at.x + x, at.y + y))
                            == Visibility::Visible
                    })
                })
            }
        }
    }

    /// Whether the screen of `player` should show this entity: what is in sight, and
    /// units that left it a moment ago. Sight ends at whole tiles, so a unit on its
    /// edge would otherwise blink with every step of whoever is looking. The rules
    /// themselves go by real sight.
    pub fn shows(&self, player: PlayerId, e: &Entity) -> bool {
        let lately = || {
            let seen = self.minds.get(&e.id)?.seen;
            let last = *seen.get(player.0 as usize)?;
            Some(last > 0 && self.tick < last + LINGER)
        };
        self.can_see(player, e) || lately().unwrap_or(false)
    }

    /// Events since the last call.
    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn entity(&self, id: EntityId) -> Option<&Entity> {
        self.index_of(id).map(|i| &self.entities[i])
    }

    /// Shows `player` the whole map until the next tick. For scenery, not for a match.
    pub fn lift_fog(&mut self, player: PlayerId) {
        let (width, height) = (self.map.width as f32, self.map.height as f32);
        if let Some(fog) = self.fog.get_mut(player.0 as usize) {
            fog.reveal(V2::new(width * 0.5, height * 0.5), width.max(height), None);
        }
    }

    pub fn visibility(&self, player: PlayerId, tile: Tile) -> Visibility {
        self.fog
            .get(player.0 as usize)
            .map_or(Visibility::Hidden, |f| f.get(tile))
    }

    pub fn can_place(
        &self,
        player: PlayerId,
        kind: StructureKind,
        at: Tile,
    ) -> Result<(), PlaceError> {
        let ready = self
            .player(player)
            .and_then(|p| p.structure_job)
            .is_some_and(|j| j.ready && j.kind == Kind::Structure(kind));
        if !ready {
            return Err(PlaceError::NothingReady);
        }
        self.check_site(player, kind, at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_bases_start_on_buildable_rock() {
        for seed in 0..20 {
            let world = World::skirmish(seed, Faction::Meridian, Faction::Cinder);
            for e in world
                .entities
                .iter()
                .filter(|e| matches!(e.kind, Kind::Structure(_)))
            {
                let c = Tile::containing(e.pos);
                for (dx, dy) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
                    let cell = world.map.get(Tile::new(c.x + dx, c.y + dy)).unwrap();
                    assert_eq!(cell.ground, Ground::Rock, "seed {seed}");
                }
            }
        }
    }

    #[test]
    fn every_map_has_glass_and_same_seed_gives_same_map() {
        for seed in 0..20 {
            let total = |m: &Map| -> u64 {
                (0..m.height)
                    .flat_map(|y| (0..m.width).map(move |x| Tile::new(x, y)))
                    .map(|t| m.get(t).unwrap().glass as u64)
                    .sum()
            };
            let (a, b) = (Map::generate(seed, 96, 96), Map::generate(seed, 96, 96));
            assert!(total(&a) > 5_000, "seed {seed}: {}", total(&a));
            assert_eq!(total(&a), total(&b));
        }
    }
}
