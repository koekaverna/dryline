//! From the cold vapour on the pad to the last half second of the fall.

use std::f32::consts::TAU;

use bevy::prelude::*;
use dryline_sim::sun::FALL;
use dryline_sim::{Kind, PlayerId, StructureKind, V2};
use dryline_view::Sim;
use dryline_view::missile::{IGNITION, LENGTH, Missile, PAD};

use super::{announce, breeze, flat, owner_powered};
use crate::audio::Sfx;
use crate::effects::{Fx, Sound, dust_color, rgba, surface, visible};
use crate::particles::{Instance, Particle, Shape};

/// Radius of the hull.
const HULL: f32 = 0.25;
/// Height of the silo collar above the ground.
const COLLAR: f32 = 0.34;
/// Where the two flame trenches throw the exhaust, as seen from the silo.
const TRENCHES: [Vec3; 2] = [Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.866, 0.0, -0.5)];
const TRENCH_REACH: f32 = 1.3;
/// Seconds after the launch during which the trenches pour smoke.
const TRENCH_SECONDS: f32 = 1.7;
/// Tiles of flight between puffs of the column.
const SPACING: f32 = 0.22;
/// Nothing is left above this: the camera cannot see it.
const CEILING: f32 = 30.0;

/// What has been seen of one missile.
pub struct Flight {
    owner: PlayerId,
    /// Where the nozzle was, to lay smoke by the distance flown.
    last: Option<Vec3>,
    owed: f32,
    heard_fall: bool,
    /// Puffs laid so far.
    laid: u32,
}

/// Grey smoke, brighter on the side that faces the sun.
fn smoke(fx: &mut Fx, off: Vec3, sunward: Vec3, grey: f32) -> Vec3 {
    let side = off.normalize_or_zero().dot(sunward);
    let v = grey * (1.0 + 0.22 * side) * fx.rng.range(0.92, 1.06);
    Vec3::new(v, v * 0.985, v * 0.965)
}

/// Cold white vapour off a fuelled missile, spilling down over the pad.
pub fn silos(fx: &mut Fx, preview: Option<f32>, sim: &Sim, dt: f32) {
    for e in &sim.world.entities {
        if e.kind != Kind::Structure(StructureKind::Crucible) || sim.world.suns.iter().any(|s| s.owner == e.owner) {
            continue;
        }
        let Some(charge) = preview.or_else(|| sim.world.charge(e.id)) else { continue };
        let foot = sim.ground(e.pos);
        let own = e.owner == sim.local;
        if !own && !visible(sim, foot) {
            continue;
        }
        let fed = if owner_powered(sim, e.owner) { 1.0 } else { 0.15 };
        // An empty silo gives nothing off.
        let strength = charge * (0.15 + 0.85 * charge) * fed;
        // Off the hull, then creeping along the collar.
        for (rate, ring, low, high, floor) in
            [(20.0, HULL + 0.04, 0.9, 2.5, COLLAR), (11.0, 0.55, 0.45, 0.6, 0.08)]
        {
            for _ in 0..fx.count(rate * strength * dt) {
                let dir = fx.rng.flat();
                let pos = foot + dir * ring + Vec3::Y * fx.rng.range(low, high);
                let vel = dir * fx.rng.range(0.1, 0.4) - Vec3::Y * 0.1;
                let rot = fx.rng.angle();
                let c = Vec3::new(0.78, 0.86, 0.98);
                let life = fx.rng.range(2.6, 3.8);
                fx.particles.spawn(Particle {
                    pos,
                    vel,
                    gravity: 0.45,
                    drag: 1.4,
                    life,
                    size: [0.08, 0.42],
                    color: [c.extend(0.14 + 0.2 * charge), c.extend(0.0)],
                    rot,
                    shape: Shape::Smoke,
                    additive: 0.08,
                    ground: foot.y + floor,
                    softness: 0.12,
                    fade_in: 0.2,
                    through_fog: own,
                    ..default()
                });
            }
        }
    }
}

/// The instant of ignition and the horn both sides hear.
pub fn kindled(fx: &mut Fx, sim: &Sim, from: V2, focus: Option<Vec3>) {
    announce(fx, Sfx::SunKindled);
    let under = surface(sim, from.x, from.y);
    let foot = flat(from, under.height);
    // The launch carries: fainter far off, never gone.
    let distance = focus.map_or(0.0, |f| f.distance(foot));
    let gain = 0.3 + 0.7 / (1.0 + (distance / 22.0).powi(2));
    fx.sounds.push(Sound { sfx: Sfx::SunLaunch, pos: None, gain, delay: 0.0, through_fog: true });
    let first = fx.particles.live.len();
    fx.burst(foot + Vec3::Y * 0.5, 1.3, Vec3::new(10.0, 6.5, 2.4), 0.25);
    for dir in TRENCHES {
        let mouth = foot + dir * TRENCH_REACH + Vec3::Y * 0.3;
        fx.burst(mouth, 0.8, Vec3::new(9.0, 4.5, 1.0), 0.3);
        fx.sparks(mouth, 40, 7.0, Vec3::new(9.0, 5.0, 1.2), under.height);
    }
    fx.particles.live[first..].iter_mut().for_each(|p| p.through_fog = true);
    fx.jolts.push((foot, 0.45));
}

/// Smoke bursting sideways out of the trenches and rolling over the base.
fn trenches(fx: &mut Fx, sim: &Sim, foot: Vec3, t: f32, dt: f32) {
    // A hard onset, tailing off once the missile has left.
    let force = (t / 0.12).min(1.0) * ((TRENCH_SECONDS - t) / 0.8).clamp(0.0, 1.0);
    if force <= 0.0 {
        return;
    }
    let dust = dust_color(surface(sim, foot.x, foot.z).ground);
    // What spills out of the silo mouth and round the collar.
    for _ in 0..fx.count(90.0 * force * dt) {
        let dir = fx.rng.flat();
        let pos = foot + dir * fx.rng.range(0.5, 1.2) + Vec3::Y * fx.rng.range(0.2, 0.6);
        let white = fx.rng.range(0.6, 0.82);
        let rot = fx.rng.angle();
        let life = fx.rng.range(2.0, 4.0);
        fx.particles.spawn(Particle {
            pos,
            vel: dir * fx.rng.range(0.4, 3.0) + Vec3::Y * fx.rng.range(0.0, 1.0),
            drag: 1.5,
            life,
            size: [0.25, 0.9],
            color: [Vec4::new(white, white, white, 0.7), Vec4::new(white, white, white, 0.0)],
            hold: 0.2,
            rot,
            shape: Shape::Smoke,
            additive: 0.0,
            ground: foot.y,
            softness: 0.3,
            fade_in: 0.05,
            through_fog: true,
            ..default()
        });
    }
    for dir in TRENCHES {
        let across = Vec3::new(-dir.z, 0.0, dir.x);
        for i in 0..fx.count(115.0 * force * dt) {
            let off = across * fx.rng.signed() * 0.3;
            let pos = foot + dir * (TRENCH_REACH + fx.rng.unit() * 0.3) + off + Vec3::Y * 0.3;
            // Slow ones too, so the bank stays joined to the trench mouth.
            let speed = fx.rng.range(0.2, 8.5) * (0.5 + 0.5 * force);
            let vel = dir * speed + across * fx.rng.signed() * 1.8 + Vec3::Y * fx.rng.range(0.1, 2.0);
            let white = Vec3::splat(fx.rng.range(0.62, 0.86));
            // Every few puffs one carries the sand it scoured up.
            let rgb = if i % 4 == 0 { dust * 1.1 } else { white };
            let rot = fx.rng.angle();
            let spin = fx.rng.signed() * 0.7;
            let life = fx.rng.range(2.5, 5.5);
            let end = fx.rng.range(1.1, 1.8);
            fx.particles.spawn(Particle {
                pos,
                vel,
                drag: 1.7,
                gravity: -0.12,
                life,
                size: [0.3, end],
                color: [rgb.extend(0.85), rgb.extend(0.0)],
                hold: 0.25,
                rot,
                spin,
                shape: Shape::Smoke,
                additive: 0.0,
                ground: foot.y,
                softness: 0.3,
                fade_in: 0.03,
                through_fog: true,
                ..default()
            });
        }
        // Fire still in the mouth of the trench.
        for _ in 0..fx.count(40.0 * force * dt) {
            let pos = foot + dir * (TRENCH_REACH + fx.rng.unit() * 0.5) + Vec3::Y * 0.3;
            let rot = fx.rng.angle();
            fx.particles.spawn(Particle {
                pos,
                vel: dir * fx.rng.range(3.0, 7.0) + Vec3::Y * 0.5,
                drag: 3.0,
                life: 0.28,
                size: [0.3, 0.7],
                color: [rgba(3.2, 1.3, 0.15, 0.95), rgba(0.9, 0.2, 0.02, 0.0)],
                rot,
                shape: Shape::Smoke,
                additive: 0.7,
                ground: foot.y,
                softness: 0.2,
                through_fog: true,
                ..default()
            });
        }
    }
}

/// Frost and a few sparks shaken off the hull.
fn flakes(fx: &mut Fx, m: &Missile, floor: f32, dt: f32) {
    for _ in 0..fx.count(90.0 * dt) {
        let dir = fx.rng.flat();
        let pos = m.tail + m.nose * fx.rng.range(0.2, LENGTH * 0.85) + dir * HULL;
        let size = fx.rng.range(0.018, 0.045);
        let life = fx.rng.range(0.7, 1.6);
        let spin = fx.rng.signed() * 12.0;
        let c = rgba(1.3, 1.45, 1.6, 0.95);
        fx.particles.spawn(Particle {
            pos,
            vel: dir * fx.rng.range(0.3, 1.4),
            gravity: 7.0,
            drag: 0.6,
            life,
            size: [size, size],
            color: [c, c.with_w(0.0)],
            hold: 0.6,
            spin,
            shape: Shape::Chip,
            additive: 0.35,
            ground: floor,
            through_fog: true,
            ..default()
        });
    }
}

fn quad(out: &mut Vec<Instance>, shape: Shape, pos: Vec3, size: f32, rot: f32, color: Vec4, additive: f32) {
    out.push(Instance {
        pos_size: pos.extend(size).to_array(),
        axis_rot: [0.0, 0.0, 0.0, rot],
        color: color.to_array(),
        params: [shape as u8 as f32, additive, -100.0, 0.0],
    });
}

fn streak(out: &mut Vec<Instance>, a: Vec3, b: Vec3, width: f32, color: Vec4) {
    let half = (b - a) * 0.5;
    out.push(Instance {
        pos_size: (a + half).extend(width).to_array(),
        axis_rot: half.extend(0.0).to_array(),
        color: color.to_array(),
        params: [Shape::Streak as u8 as f32, 1.0, -100.0, 0.0],
    });
}

/// White-yellow core, orange tail and the bright knots of shock diamonds.
fn flame(out: &mut Vec<Instance>, m: &Missile, clock: f32, scale: f32) {
    let back = -m.nose;
    let flicker = 1.0 + 0.08 * (clock * 47.0).sin() + 0.05 * (clock * 83.0).sin();
    let length = 2.6 * scale * flicker;
    // The orange tail, billows that shrink and redden.
    for i in (0..9).rev() {
        let k = i as f32 / 8.0;
        let pos = m.tail + back * (0.15 + length * k);
        let size = (0.34 - 0.2 * k) * scale.sqrt() * flicker;
        let color = rgba(3.4, 1.25, 0.12, 0.95).lerp(rgba(1.3, 0.22, 0.02, 0.4), k);
        quad(out, Shape::Smoke, pos, size, clock * 11.0 + i as f32 * 2.1, color, 0.8);
    }
    streak(out, m.tail + back * length * 0.75, m.tail, 0.2 * scale.sqrt(), rgba(9.0, 6.5, 2.6, 1.0));
    for i in 0..4 {
        let k = i as f32 / 4.0;
        let pos = m.tail + back * (0.18 + 1.15 * k * scale);
        let size = 0.17 * (1.0 - 0.55 * k) * scale.sqrt();
        quad(out, Shape::Glow, pos, size, 0.0, rgba(14.0, 11.0, 6.0, 1.0 - 0.6 * k), 1.0);
    }
    quad(out, Shape::Glow, m.tail + back * 0.25, 1.1 * scale, 0.0, rgba(3.0, 1.3, 0.3, 0.55), 1.0);
}

/// Air heating on the way down: a glow at the nose and streaks torn off it.
fn heat(out: &mut Vec<Instance>, m: &Missile, clock: f32) {
    let tip = m.tail + m.nose * LENGTH;
    let side = m.nose.any_orthonormal_vector();
    for i in 0..8 {
        let around = Quat::from_axis_angle(m.nose, i as f32 / 8.0 * TAU + clock * 3.0) * side;
        let flutter = 1.0 + 0.35 * (clock * 31.0 + i as f32 * 2.4).sin();
        let a = tip - m.nose * 0.35 + around * HULL * 0.8;
        let b = a - m.nose * 1.7 * flutter + around * 0.22;
        streak(out, b, a, 0.06, rgba(5.0, 2.2, 0.6, 0.8));
    }
    quad(out, Shape::Glow, tip, 0.55, 0.0, rgba(5.0, 2.4, 0.8, 0.8), 1.0);
}

/// Lays smoke along the path by the distance flown, so that it stays unbroken
/// however fast the missile goes.
fn column(fx: &mut Fx, sim: &Sim, flight: &mut Flight, m: &Missile, sunward: Vec3, dt: f32) {
    let from = flight.last.unwrap_or(m.tail);
    flight.last = Some(m.tail);
    let step = m.tail - from;
    let length = step.length();
    let spacing = if m.rising { SPACING } else { 0.3 };
    let wind = breeze(sim);
    let mut at = spacing - flight.owed;
    while at <= length {
        let f = at / length;
        at += spacing;
        let p = from + step * f;
        if p.y > CEILING {
            continue;
        }
        let age = dt * (1.0 - f);
        let off = fx.rng.in_ball() * 0.13;
        let rot = fx.rng.angle();
        let spin = fx.rng.signed() * 0.25;
        let base = Particle {
            pos: p - m.nose * 0.25 + off,
            age,
            drift: wind,
            rot,
            spin,
            shape: Shape::Smoke,
            additive: 0.0,
            softness: 0.15,
            ground: surface(sim, p.x, p.z).height,
            through_fog: true,
            ..default()
        };
        if m.rising {
            let rgb = smoke(fx, off, sunward, 0.72);
            let out = Vec3::new(fx.rng.signed(), fx.rng.signed() * 0.3, fx.rng.signed());
            // Most of the puffs die young and a few stay, so that the old
            // column thins until the base shows through it.
            flight.laid = flight.laid.wrapping_add(1);
            let life = if flight.laid.is_multiple_of(3) { fx.rng.range(10.0, 12.5) } else { fx.rng.range(4.0, 7.0) };
            let end = fx.rng.range(1.3, 1.9);
            fx.particles.spawn(Particle {
                vel: -m.nose * 0.9 + out * 0.45,
                drag: 1.6,
                life,
                size: [0.3, end],
                color: [rgb.extend(0.68), rgb.extend(0.0)],
                hold: 0.06,
                ..base
            });
            // Lit orange from inside while the flame is still close.
            fx.particles.spawn(Particle {
                pos: p - m.nose * 0.5,
                age,
                life: 0.2,
                size: [0.42, 0.6],
                color: [rgba(2.4, 0.85, 0.12, 0.6), rgba(0.9, 0.3, 0.05, 0.0)],
                rot,
                shape: Shape::Smoke,
                additive: 0.75,
                through_fog: true,
                ..default()
            });
        } else {
            let rgb = smoke(fx, off, sunward, 0.85);
            fx.particles.spawn(Particle {
                life: 3.5,
                size: [0.3, 0.85],
                color: [rgb.extend(0.7), rgb.extend(0.0)],
                fade_in: 0.04,
                ..base
            });
        }
    }
    flight.owed = length - (at - spacing);
}

/// Sand starting to jump where the missile is about to hit.
fn tremble(fx: &mut Fx, sim: &Sim, to: Vec3, k: f32, dt: f32) {
    for _ in 0..fx.count((200.0 + 700.0 * k) * dt) {
        let dir = fx.rng.flat();
        let r = fx.rng.unit().sqrt() * 5.0;
        let under = surface(sim, to.x + dir.x * r, to.z + dir.z * r);
        let pos = Vec3::new(to.x + dir.x * r, under.height + 0.04, to.z + dir.z * r);
        let sand = dust_color(under.ground) * 0.85;
        let up = fx.rng.range(0.6, 2.4) * (0.4 + k);
        let size = fx.rng.range(0.035, 0.085);
        fx.particles.spawn(Particle {
            pos,
            vel: Vec3::Y * up,
            gravity: 9.0,
            life: 0.45,
            size: [size, size],
            color: [sand.extend(1.0), sand.extend(0.6)],
            shape: Shape::Chip,
            additive: 0.0,
            ground: under.height,
            through_fog: true,
            ..default()
        });
        if fx.rng.unit() < 0.12 {
            fx.puff(pos, Vec3::Y * 0.3, sand * 1.4, 0.35, [0.1, 0.45], 0.8, under.height);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn flights(
    fx: &mut Fx,
    flights: &mut Vec<Flight>,
    flames: &mut Vec<Instance>,
    sim: &Sim,
    focus: Option<Vec3>,
    sunward: Vec3,
    clock: f32,
    dt: f32,
) {
    flights.retain(|f| sim.world.suns.iter().any(|s| s.owner == f.owner));
    for sun in &sim.world.suns {
        let i = flights.iter().position(|f| f.owner == sun.owner).unwrap_or_else(|| {
            flights.push(Flight { owner: sun.owner, last: None, owed: 0.0, heard_fall: false, laid: 0 });
            flights.len() - 1
        });
        let flight = &mut flights[i];
        let (to, fall) = sim.sun_moment(sun);
        let t = fall * FALL;
        let foot = sim.ground(sun.from);
        if t < TRENCH_SECONDS {
            trenches(fx, sim, foot, t, dt);
        }
        let left = FALL - t;
        if left <= 0.5 {
            tremble(fx, sim, to, 1.0 - left / 0.5, dt);
        }
        let Some(m) = sim.missile(sun) else {
            flight.last = None;
            continue;
        };
        if m.rising {
            flame(flames, &m, clock, m.thrust.max(0.3));
            if t < IGNITION + 1.0 {
                flakes(fx, &m, foot.y + PAD, dt);
            }
            if t > IGNITION {
                column(fx, sim, flight, &m, sunward, dt);
            }
        } else {
            if !flight.heard_fall {
                flight.heard_fall = true;
                let distance = focus.map_or(0.0, |f| f.distance(to));
                let gain = 0.6 + 0.4 / (1.0 + (distance / 25.0).powi(2));
                fx.sounds.push(Sound { sfx: Sfx::SunDescent, pos: None, gain, delay: 0.0, through_fog: true });
            }
            flame(flames, &m, clock, 0.35);
            heat(flames, &m, clock);
            column(fx, sim, flight, &m, sunward, dt);
        }
    }
}
