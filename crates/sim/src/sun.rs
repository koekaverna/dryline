//! The Small Sun: a Crucible's slow, terrible and very visible weapon.
//!
//! It charges for minutes while the base has power, then falls for ten seconds onto
//! a spot everyone can see. A live storm carries it off course. Bedrock is no
//! shelter. The crater burns for a while, then cools into thick glass.

use crate::World;
use crate::api::*;
use crate::world::{is_built, surface_distance};

/// Seconds of full power for one charge.
pub const CHARGE: f32 = 300.0;
/// Seconds from launch to burst.
pub const FALL: f32 = 10.0;
/// Reach of the burst in tiles. Damage is full inside `CORE` and fades out to here.
pub const RADIUS: f32 = 7.0;
pub const CORE: f32 = 3.0;
const DAMAGE: f32 = 3000.0;
/// Share of the damage left at the very edge.
const EDGE: f32 = 0.08;
/// Tiles per second a live storm carries a falling sun.
pub(crate) const DRIFT: f32 = 0.9;
/// Seconds until a crater is cold and turns to glass.
pub const COOLING: f32 = 40.0;
const BURN_PER_SECOND: f32 = 24.0;
/// The missile's fire and the glowing crater light up the land for everybody: this
/// far, from this much of the fall, and until the crater has cooled this much.
const GLARE: f32 = RADIUS + 2.0;
const GLARE_FROM: f32 = 0.9;
const GLARE_UNTIL: f32 = 0.4;

/// Damage done to something whose surface is `distance` tiles from the burst.
pub(crate) fn damage_at(distance: f32) -> f32 {
    if distance >= RADIUS {
        return 0.0;
    }
    let fade = ((distance - CORE) / (RADIUS - CORE)).clamp(0.0, 1.0);
    DAMAGE * (1.0 - fade * (1.0 - EDGE))
}

const fn ticks(seconds: f32) -> u32 {
    (seconds * TICK_HZ as f32) as u32
}

impl World {
    /// How far a finished Crucible has charged, 0.0 to 1.0. `None` for anything else.
    pub fn charge(&self, id: EntityId) -> Option<f32> {
        let e = self.entity(id)?;
        (e.kind == Kind::Structure(StructureKind::Crucible) && is_built(e))
            .then(|| self.charges.get(&id).copied().unwrap_or(0) as f32 / ticks(CHARGE) as f32)
    }

    /// Whether `player` may launch from this Crucible right now.
    pub fn can_kindle(&self, player: PlayerId, id: EntityId) -> bool {
        self.entity(id).is_some_and(|e| e.owner == player)
            && self.charge(id).is_some_and(|c| c >= 1.0)
            && !self.short_of_power(player)
    }

    pub(crate) fn short_of_power(&self, player: PlayerId) -> bool {
        self.player(player)
            .is_none_or(|p| p.power_used > p.power_made)
    }

    pub(crate) fn kindle(&mut self, player: PlayerId, id: EntityId, at: V2) {
        if !self.can_kindle(player, id)
            || !(at.x.is_finite() && at.y.is_finite())
            || self.map.get(Tile::containing(at)).is_none()
        {
            return;
        }
        let Some(from) = self.entity(id).map(|e| e.pos) else {
            return;
        };
        self.charges.insert(id, 0);
        self.suns.push(SmallSun {
            owner: player,
            from,
            at,
            prev_at: at,
            fall: 0.0,
        });
        self.events.push(Event::SunKindled {
            owner: player,
            from,
            at,
        });
    }

    pub(crate) fn run_suns(&mut self) {
        self.charge_crucibles();
        let wind = self.weather_heading() * (DRIFT * TICK_SECONDS);
        let edge = V2::new(self.map.width as f32 - 0.5, self.map.height as f32 - 0.5);
        for i in 0..self.suns.len() {
            let blown = self.in_storm(self.suns[i].at);
            let sun = &mut self.suns[i];
            sun.prev_at = sun.at;
            if blown {
                let to = sun.at + wind;
                sun.at = V2::new(to.x.clamp(0.5, edge.x), to.y.clamp(0.5, edge.y));
            }
            sun.fall += TICK_SECONDS / FALL;
        }
        // Half a tick of slack, so rounding cannot add one.
        let landed = |s: &SmallSun| s.fall >= 1.0 - 0.5 * TICK_SECONDS / FALL;
        let down: Vec<SmallSun> = self.suns.iter().copied().filter(landed).collect();
        self.suns.retain(|s| !landed(s));
        for sun in down {
            self.burst(sun);
        }
        self.cool_craters();
    }

    /// Places every player can see right now, whoever owns what, and how far around.
    pub(crate) fn glares(&self) -> impl Iterator<Item = (V2, f32)> {
        let falling = self.suns.iter().filter(|s| s.fall >= GLARE_FROM);
        let burning = self.craters.iter().filter(|c| c.heat > GLARE_UNTIL);
        falling
            .map(|s| s.at)
            .chain(burning.map(|c| c.at))
            .map(|at| (at, GLARE))
    }

    fn charge_crucibles(&mut self) {
        let crucibles: Vec<(EntityId, PlayerId)> = self
            .entities
            .iter()
            .filter(|e| e.kind == Kind::Structure(StructureKind::Crucible) && is_built(e))
            .map(|e| (e.id, e.owner))
            .collect();
        self.charges
            .retain(|id, _| crucibles.iter().any(|c| c.0 == *id));
        for (id, owner) in crucibles {
            let starved = self.short_of_power(owner);
            let charge = self.charges.entry(id).or_insert(0);
            if starved || *charge >= ticks(CHARGE) {
                continue;
            }
            *charge += 1;
            if *charge == ticks(CHARGE) {
                self.events.push(Event::SunCharged { owner, id });
            }
        }
    }

    fn burst(&mut self, sun: SmallSun) {
        for i in 0..self.entities.len() {
            let d = surface_distance(sun.at, &self.entities[i]);
            if d >= RADIUS {
                continue;
            }
            self.entities[i].hp -= damage_at(d);
            let (owner, pos) = (self.entities[i].owner, self.entities[i].pos);
            if owner != sun.owner {
                self.alert(owner, pos);
            }
        }
        for tile in self.disc(sun.at, CORE) {
            if let Some(cell) = self.map.get_mut(tile) {
                cell.glass = 0;
            }
        }
        self.craters.push(Crater {
            at: sun.at,
            radius: CORE,
            heat: 1.0,
        });
        self.events.push(Event::SunBurst {
            owner: sun.owner,
            at: sun.at,
            radius: RADIUS,
        });
    }

    fn cool_craters(&mut self) {
        for i in 0..self.craters.len() {
            let crater = self.craters[i];
            if crater.heat <= 0.0 {
                continue;
            }
            let burn = BURN_PER_SECOND * crater.heat * TICK_SECONDS;
            for e in &mut self.entities {
                if matches!(e.kind, Kind::Unit(_)) && e.pos.distance(crater.at) < crater.radius {
                    e.hp -= burn;
                }
            }
            let heat = (crater.heat - TICK_SECONDS / COOLING).max(0.0);
            self.craters[i].heat = heat;
            if heat == 0.0 {
                for tile in self.disc(crater.at, crater.radius) {
                    self.fuse_glass(tile, 1, 4.0);
                }
            }
        }
    }

    /// Tiles whose centre lies within `radius` of a point.
    fn disc(&self, at: V2, radius: f32) -> Vec<Tile> {
        let (c, r) = (Tile::containing(at), radius.ceil() as i32);
        (-r..=r)
            .flat_map(|y| (-r..=r).map(move |x| Tile::new(c.x + x, c.y + y)))
            .filter(|t| t.center().distance(at) <= radius)
            .collect()
    }

    /// One Crucible per side, and only in matches that allow it.
    pub(crate) fn may_own_another(&self, player: PlayerId, kind: Kind) -> bool {
        kind != Kind::Structure(StructureKind::Crucible)
            || (self.rules.small_sun
                && !self
                    .entities
                    .iter()
                    .any(|e| e.owner == player && e.kind == kind))
    }
}
