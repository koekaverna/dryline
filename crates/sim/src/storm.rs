//! The Dryline itself: a wall of weather that crosses the map, wrecks what it
//! catches in the open and leaves fresh glass behind.
//!
//! A storm gathers at the edge, then crosses the map, then dies down. Each one is
//! wider and harsher than the last until the third.

use crate::World;
use crate::api::*;
use crate::digest::digest_fields;
use crate::movement::heading;
use crate::world::{is_built, surface_distance};

pub const SPEED: f32 = 1.7;
/// Harmless gathering time at the edge, in seconds.
pub const BUILD_UP: f32 = 20.0;
const CREEP: f32 = 0.25;
const FADE: f32 = 10.0;
/// Speed of units caught in the open.
pub const DRAG: f32 = 0.6;
/// Share of normal sight inside the storm.
pub const MURK: f32 = 0.5;

const STRIKE_DAMAGE: f32 = 35.0;
const STRIKE_STRUCTURE_DAMAGE: f32 = 60.0;
const STRIKE_RADIUS: f32 = 1.2;
/// Share of strikes drawn to a building when one stands under the storm.
const STRIKE_SEEKS: f32 = 0.25;
/// A Vane catches every strike aimed this close to it.
pub const ROD_REACH: f32 = 6.0;
const ROD_DAMAGE: f32 = 6.0;

/// A live front whose edge comes this close, in tiles, drowns a Spire's radar in static.
/// Fronts travel straight, so one passing by crosses the line once each way.
pub const STATIC_REACH: f32 = 5.0;

/// Ticks between glass deposits in the wake.
const WAKE_EVERY: u64 = 60;
/// Fresh glass never stacks beyond this in one tile.
pub const GLASS_CAP: u16 = 1200;
/// Extent of a base around its site, for keeping one storm off both.
const BASE_REACH: f32 = 9.0;

/// How hard the `number`th storm hits, starting from 1.
#[derive(Clone, Copy, Debug)]
pub struct Force {
    pub radius: f32,
    pub damage_per_second: f32,
    /// Chance of a lightning strike on each tick.
    pub strikes: f32,
}

pub fn force(number: u32) -> Force {
    let k = (number.saturating_sub(1) as f32 / 2.0).min(1.0);
    Force {
        radius: 15.0 + 9.0 * k,
        damage_per_second: 9.0 + 9.0 * k,
        strikes: 0.07 + 0.07 * k,
    }
}

#[derive(Clone, Debug)]
pub struct Weather {
    next_at: u64,
    pub number: u32,
    born: u64,
    ends: u64,
    dir: V2,
    /// Base the previous storm to reach one passed over.
    last_hit: Option<usize>,
}

digest_fields!(Weather { next_at, number, born, ends, dir, last_hit } skip {});

impl Weather {
    pub fn new(first_at_seconds: f32) -> Self {
        Self {
            next_at: (first_at_seconds * TICK_HZ as f32) as u64,
            number: 0,
            born: 0,
            ends: 0,
            dir: V2::new(1.0, 0.0),
            last_hit: None,
        }
    }

    #[cfg(test)]
    pub fn force_next(&mut self, tick: u64) {
        self.next_at = tick;
    }

    /// Keeps the current storm from ending while a test arranges it.
    #[cfg(test)]
    pub fn hold(&mut self) {
        self.ends = u64::MAX / 2;
    }

    #[cfg(test)]
    pub fn never() -> Self {
        let mut w = Self::new(0.0);
        w.next_at = u64::MAX;
        w
    }
}

/// Distance from `p` to the segment from `a` to `b`.
fn to_segment(p: V2, a: V2, b: V2) -> f32 {
    let (ab, ap) = (b - a, p - a);
    let t = ((ap.x * ab.x + ap.y * ab.y) / (ab.x * ab.x + ab.y * ab.y)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Whether a player's Spires give a map, or why not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radar {
    Online,
    NoSpire,
    NoPower,
    /// Every Spire has a storm close by.
    Jammed,
}

impl World {
    /// The state of `player`'s map: one powered Spire clear of the weather is enough.
    pub fn radar(&self, player: PlayerId) -> Radar {
        let mut spires = self
            .entities
            .iter()
            .filter(|e| {
                e.owner == player && e.kind == Kind::Structure(StructureKind::Spire) && is_built(e)
            })
            .peekable();
        if spires.peek().is_none() {
            Radar::NoSpire
        } else if self.low_power(player) {
            Radar::NoPower
        } else if spires.any(|e| !self.jams(e)) {
            Radar::Online
        } else {
            Radar::Jammed
        }
    }

    /// Whether the storm is close enough to `spire` to blind its radar.
    fn jams(&self, spire: &Entity) -> bool {
        self.storm_is_live()
            && self
                .storm
                .is_some_and(|s| surface_distance(s.center, spire) < s.radius + STATIC_REACH)
    }

    /// Whether the storm has finished gathering and does harm.
    pub(crate) fn storm_is_live(&self) -> bool {
        self.storm.is_some() && self.tick >= self.weather.born + (BUILD_UP * TICK_HZ as f32) as u64
    }

    /// Unit vector the current or last storm travels along.
    pub(crate) fn weather_heading(&self) -> V2 {
        self.weather.dir
    }

    pub(crate) fn in_storm(&self, p: V2) -> bool {
        self.storm_is_live() && self.storm.is_some_and(|s| p.distance(s.center) < s.radius)
    }

    /// Caught in the storm with no bedrock underfoot.
    pub(crate) fn exposed(&self, p: V2) -> bool {
        self.in_storm(p)
            && self
                .map
                .get(Tile::containing(p))
                .is_some_and(|c| c.ground != Ground::Rock)
    }

    /// Seconds until the storm covers `p`, `None` if its course misses it.
    /// Uses nothing a player cannot see: the front, its heading and how far it has gathered.
    pub(crate) fn storm_eta(&self, p: V2) -> Option<f32> {
        let s = self.storm?;
        let reach = force(self.weather.number).radius + 1.5;
        let to = p - s.center;
        let dir = self.weather.dir;
        let along = to.x * dir.x + to.y * dir.y;
        let across = (to.x * dir.y - to.y * dir.x).abs();
        if across >= reach {
            return None;
        }
        let half = (reach * reach - across * across).sqrt();
        if along + half < 0.0 {
            return None;
        }
        let gathering = (BUILD_UP - (self.tick - self.weather.born) as f32 * TICK_SECONDS).max(0.0);
        Some(gathering + (along - half).max(0.0) / SPEED)
    }

    pub(crate) fn run_storm(&mut self) {
        let Some(mut storm) = self.storm else {
            if self.tick >= self.weather.next_at {
                self.raise_storm();
            }
            return;
        };
        if self.tick >= self.weather.ends {
            self.storm = None;
            self.weather.next_at =
                self.tick + (self.rng.range(110.0, 150.0) * TICK_HZ as f32) as u64;
            return;
        }
        let force = force(self.weather.number);
        let live = self.storm_is_live();
        let age = (self.tick - self.weather.born) as f32 * TICK_SECONDS;
        let left = (self.weather.ends - self.tick) as f32 * TICK_SECONDS;
        storm.intensity = (age / BUILD_UP).min(left / FADE).clamp(0.0, 1.0);
        storm.radius = force.radius * (0.6 + 0.4 * storm.intensity);
        storm.velocity = self.weather.dir * if live { SPEED } else { CREEP };
        storm.center = storm.center + storm.velocity * TICK_SECONDS;
        if self.weather.ends - self.tick == (FADE * TICK_HZ as f32) as u64 {
            self.events.push(Event::StormFading);
        }
        self.storm = Some(storm);
        if !live {
            return;
        }
        let damage = force.damage_per_second * TICK_SECONDS * storm.intensity;
        for i in 0..self.entities.len() {
            let e = &self.entities[i];
            if matches!(e.kind, Kind::Unit(_)) && self.exposed(e.pos) {
                self.entities[i].hp -= damage;
            }
        }
        if storm.intensity > 0.4 && self.rng.unit() < force.strikes {
            self.strike(storm);
        }
        if left > FADE && self.tick.is_multiple_of(WAKE_EVERY) {
            self.lay_wake(storm, force.radius);
        }
    }

    fn raise_storm(&mut self) {
        let size = V2::new(self.map.width as f32, self.map.height as f32);
        let bases = self.map.base_sites();
        let force = force(self.weather.number + 1);
        let (mut from, mut to, mut passes);
        loop {
            let a = self.rng.range(0.2, 0.8);
            let b = self.rng.range(0.2, 0.8);
            (from, to) = match self.rng.below(4) {
                0 => (V2::new(0.0, a * size.y), V2::new(size.x, b * size.y)),
                1 => (V2::new(size.x, a * size.y), V2::new(0.0, b * size.y)),
                2 => (V2::new(a * size.x, 0.0), V2::new(b * size.x, size.y)),
                _ => (V2::new(a * size.x, size.y), V2::new(b * size.x, 0.0)),
            };
            passes = bases.map(|p| to_segment(p, from, to));
            if passes.iter().any(|&d| d >= force.radius + BASE_REACH) {
                break;
            }
        }
        // Take turns: a path over the same base as last time is mirrored onto the other.
        let mut hit = (0..2).find(|&i| passes[i] < force.radius);
        if hit.is_some() && hit == self.weather.last_hit {
            (from, to) = (size - from, size - to);
            hit = hit.map(|i| 1 - i);
        }
        self.weather.last_hit = hit.or(self.weather.last_hit);
        self.launch(from, to);
    }

    /// Starts the next storm on a course between two edge points.
    pub(crate) fn launch(&mut self, from: V2, to: V2) {
        let force = force(self.weather.number + 1);
        let path = to - from;
        let dir = path * (1.0 / path.length());
        self.weather.number += 1;
        self.weather.dir = dir;
        self.weather.born = self.tick;
        // The centre reaches the far edge just as the storm starts to die.
        let crossing = path.length() / SPEED + FADE;
        self.weather.ends = self.tick + ((BUILD_UP + crossing) * TICK_HZ as f32) as u64;
        self.storm = Some(Storm {
            center: from - dir * (CREEP * BUILD_UP),
            velocity: dir * CREEP,
            radius: force.radius * 0.6,
            intensity: 0.0,
        });
        self.events.push(Event::StormRising);
    }

    pub(crate) fn strike(&mut self, storm: Storm) {
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        // Square root spreads strikes evenly over the disc.
        let far = self.rng.unit().sqrt() * storm.radius * 0.85;
        let mut at = storm.center + heading(angle) * far;
        if self.rng.unit() < STRIKE_SEEKS {
            let below: Vec<V2> = self
                .entities
                .iter()
                .filter(|e| {
                    matches!(e.kind, Kind::Structure(_))
                        && e.pos.distance(storm.center) < storm.radius
                })
                .map(|e| e.pos)
                .collect();
            if !below.is_empty() {
                at = below[self.rng.below(below.len() as u64) as usize];
            }
        }
        let rod = self
            .entities
            .iter()
            .enumerate()
            .filter(|(_, e)| e.kind == Kind::Structure(StructureKind::Vane) && is_built(e))
            .map(|(i, e)| (i, e.pos.distance(at)))
            .filter(|&(_, d)| d <= ROD_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = rod {
            self.entities[i].hp -= ROD_DAMAGE;
            self.events.push(Event::Lightning {
                at: self.entities[i].pos,
            });
            return;
        }
        let tile = Tile::containing(at);
        let Some(ground) = self.map.get(tile).map(|c| c.ground) else {
            return;
        };
        self.events.push(Event::Lightning { at });
        for i in 0..self.entities.len() {
            let e = &self.entities[i];
            let damage = match e.kind {
                Kind::Unit(_) if e.pos.distance(at) < STRIKE_RADIUS && self.exposed(e.pos) => {
                    STRIKE_DAMAGE
                }
                Kind::Structure(_) if surface_distance(at, e) < STRIKE_RADIUS * 0.5 => {
                    STRIKE_STRUCTURE_DAMAGE
                }
                _ => continue,
            };
            self.entities[i].hp -= damage;
        }
        if matches!(ground, Ground::Sand | Ground::Dune) && self.rng.below(6) == 0 {
            let tiles = 3 + self.rng.below(4);
            self.fuse_glass(tile, tiles, 1.0);
        }
    }

    /// Glass left behind the front, thickest along the middle of its path.
    fn lay_wake(&mut self, storm: Storm, radius: f32) {
        let dir = self.weather.dir;
        let u = self.rng.unit();
        let side = if self.rng.below(2) == 0 { 1.0 } else { -1.0 };
        let off = u * u * radius * 0.9;
        let behind = self.rng.range(0.2, 0.6) * radius;
        let at = storm.center - dir * behind + V2::new(-dir.y, dir.x) * (off * side);
        let tiles = 5 + self.rng.below(4);
        self.fuse_glass(
            Tile::containing(at),
            tiles,
            0.3 + 1.2 * (1.0 - off / radius),
        );
    }

    /// A small branching cluster of up to `tiles` tiles.
    pub(crate) fn fuse_glass(&mut self, mut at: Tile, tiles: u64, richness: f32) {
        for _ in 0..tiles {
            let amount = ((60 + self.rng.below(80)) as f32 * richness) as u16;
            if let Some(cell) = self.map.get_mut(at)
                && matches!(cell.ground, Ground::Sand | Ground::Dune)
                && cell.glass < GLASS_CAP
            {
                let added = amount.min(GLASS_CAP - cell.glass);
                cell.glass += added;
                self.events.push(Event::GlassFormed { at, amount: added });
            }
            let (dx, dy) = [(1, 0), (-1, 0), (0, 1), (0, -1)][self.rng.below(4) as usize];
            at = Tile::new(at.x + dx, at.y + dy);
        }
    }
}
