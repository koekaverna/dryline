//! Life inside the Dryline: how close it is, what it carries past the camera and
//! how it works on whatever it catches. The dust wall itself belongs to `world`.

use bevy::prelude::*;
use dryline_sim::{Kind, Storm, V2};
use dryline_view::{Quality, Sim};

use super::{Fx, dust_color, rgba, surface, visible};
use crate::audio::Sfx;
use crate::lights::Focus;
use crate::particles::{Particle, Shape};

/// Distance from the front at which the first rumble is felt, in tiles.
const FELT: f32 = 70.0;

/// How the storm stands to the point the camera looks at.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq)]
pub struct Tempest {
    /// 0 far away or calm, 1 when the front is here.
    pub near: f32,
    /// 0 outside, 1 well inside at full strength.
    pub inside: f32,
}

impl Tempest {
    pub fn measure(storm: Option<Storm>, at: V2) -> Self {
        let Some(storm) = storm else { return Self::default() };
        let out = at.distance(storm.center) - storm.radius;
        // A rising storm is already heard before it has any strength.
        let near = (1.0 - out.max(0.0) / FELT).clamp(0.0, 1.0) * (0.35 + 0.65 * storm.intensity);
        let inside = (0.5 - out / 5.0).clamp(0.0, 1.0) * storm.intensity;
        Self { near, inside }
    }
}

pub fn weather(sim: Res<Sim>, focus: Res<Focus>, quality: Option<Res<Quality>>, mut tempest: ResMut<Tempest>, mut fx: ResMut<Fx>) {
    fx.set_detail(match quality.map_or_else(Quality::default, |q| *q) {
        Quality::High => 1.0,
        Quality::Medium => 0.6,
        Quality::Low => 0.35,
    });
    let at = focus.0.map(|f| V2::new(f.x, f.z));
    *tempest = at.map_or_else(Tempest::default, |at| Tempest::measure(sim.world.storm, at));
}

/// Which way the air is going at a point: along the storm's track, swirling.
pub fn wind(storm: Storm, at: V2) -> Vec3 {
    let heading = Vec2::new(storm.velocity.x, storm.velocity.y).normalize_or(Vec2::X);
    let out = Vec2::new(at.x - storm.center.x, at.y - storm.center.y) / storm.radius.max(1.0);
    let flow = (heading + Vec2::new(-out.y, out.x) * 1.3).normalize_or(heading);
    Vec3::new(flow.x, 0.0, flow.y)
}

/// Grit, scraps, glass and skating sand crossing the view. Everything is small
/// or thin, so units stay readable through it.
pub fn debris(mut fx: ResMut<Fx>, sim: Res<Sim>, focus: Res<Focus>, time: Res<Time>) {
    let dt = time.delta_secs();
    let (Some(storm), Some(focus)) = (sim.world.storm, focus.0) else { return };
    if storm.intensity <= 0.02 || dt == 0.0 {
        return;
    }
    let strength = storm.intensity;
    // (per second at full strength, kind)
    for (rate, kind) in [(480.0, 0), (55.0, 1), (32.0, 2), (240.0, 3)] {
        for _ in 0..fx.count(rate * strength * strength * dt) {
            let at = focus + Vec3::new(fx.rng.signed() * 17.0, 0.0, fx.rng.signed() * 12.0);
            let flat = V2::new(at.x, at.z);
            if flat.distance(storm.center) > storm.radius {
                continue;
            }
            let under = surface(&sim, at.x, at.z);
            let flow = wind(storm, flat);
            let speed = fx.rng.range(6.0, 11.0);
            let rise = fx.rng.signed() * 0.8;
            let pos = Vec3::new(at.x, under.height + fx.rng.range(0.15, 2.8), at.z);
            let life = fx.rng.range(0.9, 1.9);
            let rot = fx.rng.angle();
            let spin = fx.rng.signed() * 16.0;
            let turn = fx.rng.signed() * 1.1;
            let base = Particle {
                pos,
                vel: flow * speed + Vec3::Y * rise,
                life,
                rot,
                spin,
                turn,
                ground: under.height,
                fade_in: 0.15,
                hold: 0.75,
                additive: 0.0,
                through_fog: true,
                ..default()
            };
            let sand = dust_color(under.ground);
            let piece = match kind {
                // Tumbling grit.
                0 => {
                    let s = fx.rng.range(0.03, 0.085);
                    let c = sand * fx.rng.range(0.25, 0.55);
                    Particle { size: [s, s], color: [c.extend(1.0), c.extend(0.0)], shape: Shape::Chip, ..base }
                }
                // Torn scraps of plate and fabric.
                1 => {
                    let s = fx.rng.range(0.05, 0.12);
                    let c = (sand * 0.22).extend(0.9);
                    Particle { size: [s, s], color: [c, c.with_w(0.0)], shape: Shape::Chip, ..base }
                }
                // Glass lifted from old strikes, flashing as it turns.
                2 => {
                    let s = fx.rng.range(0.045, 0.1);
                    let c = rgba(0.15, 1.3, 1.15, 0.9);
                    Particle { size: [s, s], color: [c, c.with_w(0.0)], shape: Shape::Shard, additive: 0.45, ..base }
                }
                // Skeins of sand.
                _ => {
                    let c = (sand * 1.45).extend(0.4);
                    let w = fx.rng.range(0.04, 0.12);
                    Particle {
                        size: [w, w * 1.6],
                        color: [c, c.with_w(0.0)],
                        shape: Shape::Streak,
                        stretch: 0.17,
                        spin: 0.0,
                        fade_in: 0.35,
                        hold: 0.3,
                        additive: 0.1,
                        ..base
                    }
                }
            };
            fx.spawn(piece);
        }
    }
}

/// Sparks and torn dust off a unit the storm is wearing down.
pub fn scoured(fx: &mut Fx, storm: Storm, unit: V2, pos: Vec3) {
    let flow = wind(storm, unit);
    let top = pos + Vec3::Y * 0.35;
    for _ in 0..fx.amount(14) {
        let vel = flow * fx.rng.range(2.5, 6.0) + Vec3::Y * fx.rng.range(0.2, 2.2) + fx.rng.in_ball() * 1.6;
        let life = fx.rng.range(0.2, 0.5);
        let off = fx.rng.in_ball() * 0.3;
        fx.particles.spawn(Particle {
            pos: top + off,
            vel,
            gravity: 6.0,
            life,
            size: [0.045, 0.015],
            color: [rgba(9.0, 3.6, 0.5, 1.0), rgba(3.0, 0.4, 0.02, 0.0)],
            shape: Shape::Streak,
            stretch: 0.09,
            ground: pos.y,
            ..default()
        });
    }
    // Where the grit bites.
    let off = fx.rng.in_ball() * 0.3;
    fx.particles.spawn(Particle {
        pos: top + off,
        life: 0.16,
        size: [0.32, 0.08],
        color: [rgba(8.0, 3.0, 0.4, 1.0), rgba(2.0, 0.3, 0.0, 0.0)],
        shape: Shape::Flash,
        ..default()
    });
    for _ in 0..fx.amount(3) {
        let rot = fx.rng.angle();
        let off = fx.rng.in_ball() * 0.25;
        let c = Vec3::splat(0.2);
        fx.particles.spawn(Particle {
            pos: top + off,
            vel: flow * 3.0 + Vec3::Y * 0.4,
            drag: 1.0,
            life: 0.6,
            size: [0.1, 0.4],
            color: [c.extend(0.45), c.extend(0.0)],
            rot,
            shape: Shape::Smoke,
            additive: 0.0,
            ground: pos.y,
            softness: 0.1,
            ..default()
        });
    }
}

/// Buildings groan as the wind leans on them.
pub fn creak(mut fx: ResMut<Fx>, sim: Res<Sim>, focus: Res<Focus>, tempest: Res<Tempest>, time: Res<Time>) {
    let Some(focus) = focus.0 else { return };
    if fx.rng.unit() >= tempest.inside * 0.8 * time.delta_secs() {
        return;
    }
    let near: Vec<Vec3> = sim
        .world
        .entities
        .iter()
        .filter(|e| matches!(e.kind, Kind::Structure(_)))
        .map(|e| sim.ground(e.pos))
        .filter(|&p| p.distance(focus) < 16.0 && visible(&sim, p))
        .collect();
    if !near.is_empty() {
        let pick = (fx.rng.unit() * near.len() as f32) as usize % near.len();
        fx.sound(Sfx::Creak, near[pick], 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn storm(radius: f32, intensity: f32) -> Option<Storm> {
        Some(Storm { center: V2::new(0.0, 0.0), velocity: V2::new(1.0, 0.0), radius, intensity })
    }

    #[test]
    fn the_storm_is_felt_before_it_arrives() {
        let at = |x: f32, r: f32| Tempest::measure(storm(r, 1.0), V2::new(x, 0.0));
        assert_eq!(Tempest::measure(None, V2::new(0.0, 0.0)), Tempest::default());
        let (far, close, within) = (at(75.0, 24.0), at(34.0, 24.0), at(10.0, 24.0));
        assert!(far.near > 0.1 && far.inside == 0.0);
        assert!(close.near > far.near && close.inside == 0.0);
        assert_eq!(within, Tempest { near: 1.0, inside: 1.0 });
        // A wider storm reaches the same spot sooner.
        assert!(at(30.0, 24.0).near > at(30.0, 15.0).near);
    }
}
