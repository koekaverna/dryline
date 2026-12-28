//! What is solid and fast about the burst, and what hangs about afterwards. The
//! fireball, the cloud and the surge along the ground are the world's.

use std::f32::consts::TAU;

use bevy::prelude::*;
use dryline_sim::sun::RADIUS;
use dryline_sim::{EntityId, Kind, V2, stats};
use dryline_view::Sim;

use super::{SunShow, breeze, flat};
use crate::audio::Sfx;
use crate::effects::lightning::roof;
use crate::effects::{Fx, Sound, dust_color, rgba, surface, visible};
use crate::particles::{Instance, Particle, Shape};

/// Tiles between the rings of dust the shock wave raises.
const FRONT_STEP: f32 = 0.85;
const FRONT_SECONDS: f32 = 1.4;
/// Tiles between the pieces of a debris trail.
const TRAIL_STEP: f32 = 0.3;

/// Where the world draws its shock front `age` seconds after a burst.
pub(super) fn front_radius(age: f32) -> f32 {
    1.0 + RADIUS * 1.9 * (1.0 - (-age * 3.2).exp())
}

pub struct Shock {
    at: Vec3,
    age: f32,
    reached: f32,
    /// Buildings whose roofs have already been stripped.
    swept: Vec<EntityId>,
}

/// A burning piece that draws a thinning line of smoke until it lands.
pub struct Fragment {
    pos: Vec3,
    vel: Vec3,
    size: f32,
    age: f32,
    owed: f32,
}

/// A fire left in the crater.
pub struct CraterFire {
    at: V2,
    age: f32,
}

/// How strongly a burst at `distance` tiles from the camera focus moves it.
fn quake(distance: f32) -> f32 {
    0.75 / (1.0 + (distance / 18.0).powi(2))
}

pub fn burst(fx: &mut Fx, show: &mut SunShow, sim: &Sim, at: V2, radius: f32, focus: Option<Vec3>) {
    let under = surface(sim, at.x, at.y);
    let foot = flat(at, under.height);
    let distance = focus.map_or(0.0, |f| f.distance(foot));
    // Heard anywhere; nearer is only somewhat louder.
    let gain = 0.65 + 0.35 / (1.0 + (distance / 25.0).powi(2));
    fx.sounds.push(Sound { sfx: Sfx::SunBurst, pos: None, gain, delay: 0.0, through_fog: true });
    show.tremor = show.tremor.max(quake(distance));
    show.shocks.push(Shock { at: foot, age: 0.0, reached: 1.0, swept: Vec::new() });
    show.fires.push(CraterFire { at, age: 0.0 });
    fx.heat = 1.0;
    let wind = breeze(sim);

    let first = fx.particles.live.len();
    // Rock and glass thrown high.
    for _ in 0..fx.amount(260) {
        let dir = fx.rng.flat();
        let off = dir * fx.rng.unit() * radius * 0.35;
        let vel = dir * fx.rng.range(2.0, 13.0) + Vec3::Y * fx.rng.range(2.0, 12.0);
        let size = fx.rng.range(0.035, 0.13);
        let life = fx.rng.range(1.6, 3.6);
        let spin = fx.rng.signed() * 14.0;
        let c = rgba(0.06, 0.04, 0.032, 1.0);
        fx.particles.spawn(Particle {
            pos: foot + off + Vec3::Y * 0.2,
            vel,
            gravity: 9.0,
            drag: 0.3,
            life,
            size: [size, size],
            color: [c, c.with_w(0.0)],
            hold: 0.75,
            spin,
            shape: Shape::Chip,
            additive: 0.0,
            ground: under.height,
            ..default()
        });
    }
    fx.sparks(foot + Vec3::Y * 0.4, 200, 14.0, Vec3::new(9.0, 4.5, 0.9), under.height);
    // Glowing pieces that fly out past the cloud.
    for _ in 0..fx.amount(46) {
        let dir = fx.rng.flat();
        let vel = dir * fx.rng.range(6.0, 16.0) + Vec3::Y * fx.rng.range(4.0, 12.0);
        let size = fx.rng.range(0.05, 0.11);
        show.fragments.push(Fragment { pos: foot + dir * radius * 0.2 + Vec3::Y * 0.5, vel, size, age: 0.0, owed: 0.0 });
    }
    // Ash and embers that keep coming down long after.
    for i in 0..fx.amount(700) {
        let ember = i % 3 == 0;
        let off = fx.rng.flat() * fx.rng.unit().sqrt() * radius * 2.0;
        let pos = foot + off + Vec3::Y * fx.rng.range(2.0, 8.0);
        let age = -fx.rng.range(1.0, 8.0);
        let life = fx.rng.range(7.0, 13.0);
        let spin = fx.rng.signed() * 5.0;
        let size = fx.rng.range(0.015, if ember { 0.035 } else { 0.055 });
        let color = if ember {
            [rgba(5.0, 1.5, 0.12, 1.0), rgba(1.4, 0.12, 0.0, 0.0)]
        } else {
            let g = fx.rng.range(0.07, 0.3);
            [rgba(g, g * 0.95, g * 0.9, 0.9), rgba(g, g * 0.95, g * 0.9, 0.0)]
        };
        fx.particles.spawn(Particle {
            pos,
            drift: wind + Vec3::new(fx.rng.signed() * 0.35, 0.0, fx.rng.signed() * 0.35),
            gravity: 0.9,
            drag: 1.6,
            age,
            life,
            size: [size, size],
            color,
            hold: 0.7,
            fade_in: 0.1,
            spin,
            shape: if ember { Shape::Glow } else { Shape::Chip },
            additive: if ember { 1.0 } else { 0.0 },
            ground: under.height,
            ..default()
        });
    }
    fx.particles.live[first..].iter_mut().for_each(|p| p.through_fog = true);
}

/// Dust and grit leaping off the ground as the shock passes; low and short, so
/// that it joins the world's surge without hiding anyone.
fn front(fx: &mut Fx, sim: &Sim, shock: &mut Shock) {
    let reach = front_radius(shock.age);
    while shock.reached + FRONT_STEP <= reach {
        shock.reached += FRONT_STEP;
        let r = shock.reached;
        let fade = (1.0 - r / front_radius(10.0)).max(0.0);
        let pieces = fx.amount((TAU * r / 0.62) as usize);
        for i in 0..pieces {
            let a = (i as f32 + fx.rng.unit()) / pieces as f32 * TAU;
            let dir = Vec3::new(a.cos(), 0.0, a.sin());
            let ragged = r + fx.rng.signed() * 0.55;
            let x = shock.at.x + dir.x * ragged;
            let z = shock.at.z + dir.z * ragged;
            let under = surface(sim, x, z);
            let sand = dust_color(under.ground);
            let speed = fx.rng.range(1.5, 4.0);
            let rot = fx.rng.angle();
            let life = fx.rng.range(0.4, 0.8);
            fx.particles.spawn(Particle {
                pos: Vec3::new(x, under.height + 0.1, z),
                vel: dir * speed + Vec3::Y * 0.3,
                drag: 2.0,
                life,
                size: [0.5, 1.15],
                color: [(sand * 0.95).extend(0.1 + 0.2 * fade), sand.extend(0.0)],
                rot,
                shape: Shape::Smoke,
                additive: 0.0,
                ground: under.height,
                softness: 0.15,
                fade_in: 0.1,
                through_fog: true,
                ..default()
            });
            if i % 2 == 0 {
                continue;
            }
            let size = fx.rng.range(0.02, 0.05);
            let c = (sand * 0.55).extend(1.0);
            fx.particles.spawn(Particle {
                pos: Vec3::new(x, under.height + 0.05, z),
                vel: dir * speed * 0.6 + Vec3::Y * fx.rng.range(1.0, 3.5),
                gravity: 9.0,
                life: 0.7,
                size: [size, size],
                color: [c, c.with_w(0.0)],
                hold: 0.7,
                shape: Shape::Chip,
                additive: 0.0,
                spin: 8.0,
                ground: under.height,
                through_fog: true,
                ..default()
            });
        }
    }
    // Sheets of sand torn off roofs.
    for e in &sim.world.entities {
        let Kind::Structure(kind) = e.kind else { continue };
        let base = sim.ground(e.pos);
        let away = (base - shock.at).with_y(0.0);
        if away.length() > reach || shock.swept.contains(&e.id) || !visible(sim, base) {
            continue;
        }
        shock.swept.push(e.id);
        let (w, h) = stats(e.kind).footprint;
        let out = away.normalize_or(Vec3::X);
        let sand = dust_color(surface(sim, base.x, base.z).ground);
        for _ in 0..fx.amount((w * h * 4) as usize) {
            let pos = base
                + Vec3::new(fx.rng.signed() * w as f32 * 0.4, roof(kind) * fx.rng.range(0.7, 1.0), fx.rng.signed() * h as f32 * 0.4);
            let vel = out * fx.rng.range(2.0, 6.0) + Vec3::Y * fx.rng.range(0.5, 2.5);
            let size = fx.rng.range(0.07, 0.2);
            let spin = fx.rng.signed() * 11.0;
            let c = (sand * 0.95).extend(0.9);
            fx.particles.spawn(Particle {
                pos,
                vel,
                gravity: 4.0,
                drag: 1.0,
                life: 1.3,
                size: [size, size * 0.7],
                color: [c, c.with_w(0.0)],
                spin,
                shape: Shape::Chip,
                additive: 0.0,
                ground: base.y,
                ..default()
            });
            fx.puff(pos, vel * 0.5, sand * 1.2, 0.4, [0.12, 0.6], 0.9, base.y);
        }
    }
}

/// Flies the piece and lays its trail; false once it has landed.
fn fly(fx: &mut Fx, out: &mut Vec<Instance>, sim: &Sim, f: &mut Fragment, dt: f32) -> bool {
    f.age += dt;
    f.vel.y -= 9.0 * dt;
    f.vel *= 1.0 - 0.3 * dt;
    let from = f.pos;
    f.pos += f.vel * dt;
    let step = f.pos - from;
    let length = step.length();
    // The smoke thins as the piece burns out.
    let left = (1.0 - f.age / 2.6).clamp(0.0, 1.0);
    let mut at = TRAIL_STEP - f.owed;
    let wind = breeze(sim);
    while at <= length && left > 0.0 {
        let half = step / length * (TRAIL_STEP * 0.5);
        let mid = from + step * (at / length) - half;
        at += TRAIL_STEP;
        let w = f.size * 1.1 * left;
        fx.particles.spawn(Particle {
            pos: mid,
            axis: half,
            drift: wind,
            vel: Vec3::ZERO,
            drag: 1.0,
            life: 2.2,
            size: [w, w * 3.0],
            color: [rgba(0.2, 0.165, 0.14, 0.75 * left), rgba(0.33, 0.29, 0.26, 0.0)],
            shape: Shape::Trail,
            additive: 0.0,
            through_fog: true,
            ..default()
        });
    }
    f.owed = length - (at - TRAIL_STEP);
    // The burning head: a hot ragged core with a little glow round it.
    for (shape, size, color) in [
        (Shape::Glow, f.size * 2.0, rgba(2.5, 0.8, 0.08, 0.6 * left)),
        (Shape::Flash, f.size * 1.5, rgba(9.0, 4.0, 0.7, left.sqrt())),
    ] {
        out.push(Instance {
            pos_size: f.pos.extend(size).to_array(),
            axis_rot: [0.0, 0.0, 0.0, f.age * 9.0],
            color: color.to_array(),
            params: [shape as u8 as f32, 1.0, -100.0, 0.0],
        });
    }
    let floor = sim.world.map.elevation(V2::new(f.pos.x, f.pos.z));
    f.pos.y > floor && f.age < 3.0
}

/// Dark columns from whatever still burns in the crater, leaning with the wind.
fn burning(fx: &mut Fx, sim: &Sim, fire: &mut CraterFire, heat: f32, dt: f32) {
    // They show as the burst's own cloud thins.
    if fire.age < 2.5 {
        return;
    }
    let wind = breeze(sim);
    for (k, (angle, far, size)) in [(0.6, 1.9, 1.0), (2.7, 1.2, 0.75), (4.4, 2.2, 0.9)].into_iter().enumerate() {
        let x = fire.at.x + f32::cos(angle) * far;
        let z = fire.at.y + f32::sin(angle) * far;
        let under = surface(sim, x, z);
        let base = Vec3::new(x, under.height + 0.15, z);
        for _ in 0..fx.count(5.0 * heat.sqrt() * dt) {
            let pos = base + fx.rng.flat() * fx.rng.unit() * 0.25;
            let shade = fx.rng.range(0.05, 0.12);
            let rgb = Vec3::new(shade, shade * 0.93, shade * 0.88);
            let rot = fx.rng.angle();
            let spin = fx.rng.signed() * 0.3;
            fx.particles.spawn(Particle {
                pos,
                vel: Vec3::Y * 1.6,
                drift: wind * 1.6 + Vec3::Y * 0.75,
                drag: 0.7,
                life: 8.0,
                size: [0.3 * size, 1.7 * size],
                color: [rgb.extend(0.6), (rgb * 2.0).extend(0.0)],
                hold: 0.15,
                rot,
                spin,
                shape: Shape::Smoke,
                additive: 0.0,
                ground: under.height,
                softness: 0.2,
                fade_in: 0.08,
                ..default()
            });
        }
        // Flames at the root of each.
        for _ in 0..fx.count(9.0 * heat * dt) {
            let pos = base + fx.rng.flat() * fx.rng.unit() * 0.2;
            let rot = fx.rng.angle();
            fx.particles.spawn(Particle {
                pos,
                vel: Vec3::Y * fx.rng.range(0.5, 1.3),
                life: 0.45,
                size: [0.2 * size, 0.08],
                color: [rgba(2.8, 0.7, 0.03, 0.95), rgba(0.8, 0.05, 0.0, 0.0)],
                rot,
                shape: Shape::Smoke,
                additive: 0.6,
                ground: under.height,
                fade_in: 0.2,
                ..default()
            });
        }
        if fx.rng.unit() < 1.2 * heat * dt && k == 0 {
            fx.sparks(base, 6, 3.0, Vec3::new(8.0, 3.0, 0.4), under.height);
        }
    }
}

pub(super) fn run(
    fx: &mut Fx,
    show: &mut SunShow,
    out: &mut Vec<Instance>,
    sim: &Sim,
    focus: Option<Vec3>,
    dt: f32,
) {
    show.shocks.retain_mut(|s| {
        s.age += dt;
        front(fx, sim, s);
        s.age < FRONT_SECONDS
    });
    show.fragments.retain_mut(|f| fly(fx, out, sim, f, dt));
    // Ground still shaking: added to whatever else jolts the camera.
    show.tremor *= (-2.2 * dt).exp();
    if show.tremor < 0.01 {
        show.tremor = 0.0;
    }
    fx.quake = show.tremor;

    let craters = &sim.world.craters;
    show.fires.retain_mut(|f| {
        f.age += dt;
        let Some(c) = craters.iter().rev().find(|c| c.at == f.at && c.heat > 0.0) else {
            // The crater may not be listed in the frame of the burst.
            return f.age < 0.5;
        };
        burning(fx, sim, f, c.heat, dt);
        true
    });
    let hot = craters
        .iter()
        .filter(|c| c.heat > 0.0)
        .map(|c| (sim.ground(c.at), c.heat))
        .filter(|h| visible(sim, h.0))
        .min_by(|a, b| {
            let from = |p: Vec3| focus.map_or(0.0, |f| p.distance_squared(f));
            from(a.0).total_cmp(&from(b.0))
        });
    show.crackle -= dt;
    if let Some((at, heat)) = hot
        && show.crackle <= 0.0
    {
        show.crackle = fx.rng.range(0.7, 1.3);
        fx.sound(Sfx::Embers, at, 0.35 + 0.65 * heat);
    }
}
