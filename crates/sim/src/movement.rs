//! Steering, turning, local separation and collision with walls.

use std::f32::consts::{PI, TAU};

use crate::World;
use crate::api::*;
use crate::exact;
use crate::nav::ground_speed;
use crate::stats::{stats, traits};
use crate::storm::DRAG;

/// Widest body that still fits through a one-tile gap.
const WALL_RADIUS: f32 = 0.45;

pub fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// Rotates `from` towards `to` by at most `limit` radians.
pub fn turn(from: f32, to: f32, limit: f32) -> f32 {
    wrap(from + wrap(to - from).clamp(-limit, limit))
}

pub fn heading(angle: f32) -> V2 {
    let (sin, cos) = exact::sin_cos(angle);
    V2::new(cos, sin)
}

/// Body and turret turn rates in radians per second.
pub fn turn_rates(kind: Kind) -> (f32, f32) {
    match kind {
        Kind::Unit(UnitKind::Gleaner) => (3.0, 3.0),
        Kind::Unit(UnitKind::Jackal) => (7.0, 10.0),
        Kind::Unit(UnitKind::Mastiff) => (3.5, 5.0),
        Kind::Unit(UnitKind::Heron) => (2.5, 3.0),
        Kind::Structure(_) => (0.0, 5.0),
    }
}

impl World {
    /// Drives unit `i` one tick towards a reachable point.
    pub(crate) fn drive(&mut self, i: usize, goal: V2) {
        let e = &self.entities[i];
        let s = stats(e.kind);
        let trait_speed = self
            .player(e.owner)
            .map_or(1.0, |p| traits(p.faction).speed);
        let ground = self
            .map
            .get(Tile::containing(e.pos))
            .map_or(1.0, |c| ground_speed(c.ground));
        let (pos, facing) = (e.pos, e.facing);
        // The group field only helps while heading where the group was sent, not when chasing.
        let via = self
            .minds
            .get(&e.id)
            .and_then(|m| m.via)
            .filter(|v| v.distance(goal) < 14.0)
            .unwrap_or(goal);
        let target = self
            .nav
            .waypoint(pos, goal, via, s.radius.min(WALL_RADIUS) * 0.9);
        let to = target - pos;
        let dist = to.length();
        if dist < 1e-3 {
            return;
        }
        let facing = turn(facing, to.angle(), turn_rates(e.kind).0 * TICK_SECONDS);
        let off = wrap(to.angle() - facing).abs();
        // Swing round before driving off, so units do not orbit their target.
        let align = if off > 1.0 { 0.0 } else { exact::cos(off) };
        let drag = if self.exposed(pos) { DRAG } else { 1.0 };
        let mut step = s.speed * trait_speed * ground * drag * align * TICK_SECONDS;
        if target == goal {
            step = step.min(dist);
        }
        let e = &mut self.entities[i];
        e.facing = facing;
        e.pos = pos + heading(facing) * step;
    }

    /// Pushes overlapping units apart and keeps everyone out of walls.
    pub(crate) fn separate(&mut self, moving: &[bool]) {
        let points = self
            .entities
            .iter()
            .enumerate()
            .filter(|(_, e)| matches!(e.kind, Kind::Unit(_)))
            .map(|(i, e)| (i, e.pos));
        self.grid.rebuild(self.map.width, self.map.height, points);
        let mut push = vec![V2::default(); self.entities.len()];
        for (i, a) in self.entities.iter().enumerate() {
            if !matches!(a.kind, Kind::Unit(_)) {
                continue;
            }
            let ra = stats(a.kind).radius;
            for j in self.grid.near(a.pos, ra + 0.6) {
                let b = &self.entities[j];
                let reach = ra + stats(b.kind).radius;
                let d = a.pos - b.pos;
                let len = d.length();
                if i == j || len > reach - 0.02 {
                    continue;
                }
                // Gleaners working a dock slip past each other, or the queue would jam itself.
                let docking =
                    |e: &Entity| self.minds.get(&e.id).is_some_and(|m| m.station.is_some());
                if (moving.get(i) == Some(&true) || moving.get(j) == Some(&true))
                    && docking(a)
                    && docking(b)
                {
                    continue;
                }
                // Coincident units split along a direction taken from their ids.
                let away = if len > 1e-4 {
                    d * (1.0 / len)
                } else {
                    heading(a.id.0 as f32 * 2.4)
                };
                // Parked units give way to driving ones.
                let share = match (moving.get(i), moving.get(j)) {
                    (Some(true), Some(false)) => 0.25,
                    (Some(false), Some(true)) => 0.75,
                    _ => 0.5,
                };
                push[i] = push[i] + away * ((reach - len) * share * 0.6);
            }
        }
        for (i, mut p) in push.into_iter().enumerate() {
            let e = &self.entities[i];
            if !matches!(e.kind, Kind::Unit(_)) {
                continue;
            }
            let len = p.length();
            if len > 0.15 {
                p = p * (0.15 / len);
            }
            let r = stats(e.kind).radius.min(WALL_RADIUS);
            self.entities[i].pos = self.out_of_walls(e.pos + p, r);
        }
    }

    fn out_of_walls(&self, mut p: V2, r: f32) -> V2 {
        let (w, h) = (self.map.width as f32, self.map.height as f32);
        p = V2::new(p.x.clamp(r, w - r), p.y.clamp(r, h - r));
        let here = Tile::containing(p);
        if !self.nav.open(here) {
            // Caught inside something, e.g. a structure placed on top: crawl out.
            let Some(free) = self.nav.nearest(here, |t| self.nav.open(t)) else {
                return p;
            };
            let d = free.center() - p;
            return p + d * (0.3 / d.length().max(0.3));
        }
        for (dx, dy) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
            let t = Tile::new(here.x + dx, here.y + dy);
            if self.nav.open(t) {
                continue;
            }
            let near = V2::new(
                p.x.clamp(t.x as f32, t.x as f32 + 1.0),
                p.y.clamp(t.y as f32, t.y as f32 + 1.0),
            );
            let d = p - near;
            let len = d.length();
            if len < r && len > 1e-4 {
                p = near + d * (r / len);
            }
        }
        p
    }
}
