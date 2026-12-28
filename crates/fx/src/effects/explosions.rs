//! Layered blasts sized by what died, and the burning wrecks they leave.

use bevy::prelude::*;
use dryline_sim::{Kind, StructureKind, UnitKind, stats};

use super::weapons::Death;
use super::{Fx, Surface, dust_color, rgba, surface};
use crate::audio::Sfx;
use crate::particles::{Particle, Shape};
use dryline_view::Sim;

/// Something still burning.
pub struct Fire {
    pub pos: Vec3,
    pub spread: f32,
    pub size: f32,
    pub age: f32,
    pub life: f32,
    owed: f32,
}

#[derive(Resource, Default)]
pub struct Fires(pub Vec<Fire>);

/// Deaths of one tick waiting their turn to explode.
#[derive(Resource, Default)]
pub struct Doomed(pub Vec<Waiting>);

pub struct Waiting {
    pub wait: f32,
    pub death: Death,
    /// Share of the usual particles, lower the more die together.
    pub detail: f32,
    /// Only the first few light the ground, so that nothing strobes.
    pub lit: bool,
}

/// Up to this many at once simply explode.
const TOGETHER: usize = 3;
/// Time over which a crowd of deaths is spread.
const SPREAD: f32 = 0.5;

/// Explodes this tick's dead, spreading a crowd of them out; `from` is where
/// the harm came from, so that the nearest go first.
pub fn explode_all(fx: &mut Fx, fires: &mut Fires, doomed: &mut Doomed, sim: &Sim, mut dead: Vec<Death>, from: Option<Vec3>) {
    if dead.len() <= TOGETHER {
        for d in dead {
            explode(fx, fires, sim, d.kind, d.at, d.own);
        }
        return;
    }
    if let Some(from) = from {
        dead.sort_by(|a, b| a.at.distance_squared(from).total_cmp(&b.at.distance_squared(from)));
    }
    let count = dead.len();
    let detail = (7.0 / count as f32).clamp(0.3, 1.0);
    for (i, death) in dead.into_iter().enumerate() {
        let wait = (i as f32 + fx.rng.unit()) / count as f32 * SPREAD;
        doomed.0.push(Waiting { wait, death, detail, lit: i < 3 });
    }
}

pub fn blast_scale(kind: Kind) -> f32 {
    match kind {
        Kind::Unit(UnitKind::Jackal) => 0.75,
        Kind::Unit(UnitKind::Mastiff | UnitKind::Heron) => 1.05,
        Kind::Unit(UnitKind::Gleaner) => 1.3,
        Kind::Structure(StructureKind::Lance) => 1.1,
        Kind::Structure(StructureKind::Vane | StructureKind::Spire) => 1.5,
        Kind::Structure(StructureKind::Kiln | StructureKind::Foundry) => 2.1,
        Kind::Structure(StructureKind::Crucible) => 2.4,
        Kind::Structure(StructureKind::Anchor) => 2.8,
    }
}

/// One fireball with its smoke, sparks and light.
pub fn blast(fx: &mut Fx, at: Vec3, scale: f32, ground: Surface) {
    let y = ground.height;
    let heart = at + Vec3::Y * 0.3 * scale;
    fx.burst(heart, 0.8 * scale, Vec3::new(9.0, 4.2, 1.1), 0.12);
    fx.flash(heart + Vec3::Y * 0.6, Color::srgb(1.0, 0.62, 0.28), 220_000.0 * scale * scale, 0.45);
    // Fireball: glowing billows that cool into smoke.
    for _ in 0..fx.amount((16.0 * scale) as usize + 5) {
        let off = fx.rng.in_ball() * 0.35 * scale;
        let vel = fx.rng.in_ball() * 1.8 * scale + Vec3::Y * 0.9;
        let size = fx.rng.range(0.2, 0.34) * scale;
        let life = fx.rng.range(0.4, 0.8);
        let rot = fx.rng.angle();
        // A few white-yellow hearts among the orange.
        let hot = if fx.rng.unit() < 0.25 { rgba(3.2, 1.6, 0.25, 1.0) } else { rgba(1.7, 0.3, 0.012, 1.0) };
        fx.particles.spawn(Particle {
            pos: heart + off,
            vel,
            drag: 3.5,
            life,
            size: [size, size * 2.2],
            color: [hot, rgba(0.25, 0.02, 0.004, 0.0)],
            hold: 0.3,
            rot,
            spin: 1.0,
            shape: Shape::Smoke,
            additive: 0.15,
            ground: y,
            softness: size,
            ..default()
        });
    }
    for i in 0..fx.amount((10.0 * scale) as usize + 3) {
        let off = fx.rng.in_ball() * 0.4 * scale;
        let vel = off * 1.5 + Vec3::Y * fx.rng.range(0.5, 1.6) * scale.sqrt();
        let size = fx.rng.range(0.2, 0.34) * scale;
        let life = fx.rng.range(1.4, 2.8);
        let shade = fx.rng.range(0.035, 0.09);
        fx.puff(heart + off, vel, Vec3::new(shade, shade * 0.9, shade * 0.85), 0.8, [size, size * 2.8], life, y);
        // Smoke follows the fire out.
        if let Some(p) = fx.particles.live.last_mut() {
            p.age = -0.14 - i as f32 * 0.018;
        }
    }
    fx.sparks(heart, (26.0 * scale) as usize, 5.0 * scale.sqrt(), Vec3::new(7.0, 3.2, 0.8), y);
}

pub fn explode(fx: &mut Fx, fires: &mut Fires, sim: &Sim, kind: Kind, at: Vec3, through_fog: bool) {
    let ground = surface(sim, at.x, at.z);
    let scale = blast_scale(kind);
    let (first, lit, heard) = (fx.particles.live.len(), fx.flashes.len(), fx.sounds.len());
    let structure = matches!(kind, Kind::Structure(_));
    let (w, h) = stats(kind).footprint;
    let half = Vec2::new(w as f32, h as f32) * 0.5;

    // Dust first: later particles draw over earlier ones, and fire goes on top.
    fx.plume(at, scale * 0.9, ground);
    blast(fx, at, scale, ground);
    fx.debris(at + Vec3::Y * 0.2, (14.0 * scale) as usize, 2.6 * scale.sqrt(), ground.height);
    fx.scorch(at, ground, if structure { half.max_element() * 1.5 } else { 1.1 * scale });
    // Shock ring.
    let dust = dust_color(ground.ground) * 1.6;
    let ring = fx.decal(Shape::Ring, at, ground, [0.3 * scale, 2.8 * scale], [dust.extend(0.55), dust.extend(0.0)], 0.25, 0.4);
    fx.spawn(ring);
    // Embers glowing in the crater.
    let embers = rgba(2.6, 0.6, 0.08, 0.55);
    let glow = fx.decal(Shape::Pool, at, ground, [0.8 * scale, 0.7 * scale], [embers, rgba(0.3, 0.02, 0.0, 0.0)], 1.0, 3.5);
    fx.spawn(glow);

    if structure {
        // Magazines and fuel go up one after another across the footprint.
        for i in 0..(half.x * half.y * 2.0) as usize + 1 {
            let off = Vec3::new(fx.rng.signed() * half.x, fx.rng.range(0.1, 0.9), fx.rng.signed() * half.y);
            let delay = 0.18 + i as f32 * fx.rng.range(0.14, 0.24);
            let before = fx.particles.live.len();
            let lights = fx.flashes.len();
            blast(fx, at + off, scale * 0.55, ground);
            fx.flashes.truncate(lights);
            for p in &mut fx.particles.live[before..] {
                p.age -= delay;
            }
            fx.sounds.push(super::Sound { sfx: Sfx::BlastSmall, pos: Some(at + off), gain: 0.5, delay, through_fog: false });
        }
    }
    let sfx = match scale {
        s if s < 1.0 => Sfx::BlastSmall,
        s if s < 1.8 => Sfx::BlastMedium,
        _ => Sfx::BlastLarge,
    };
    fx.sound(sfx, at, 1.0);
    fx.jolts.push((at, 0.22 * scale * scale.sqrt()));
    fx.heat += 0.25 * scale;

    fires.0.push(Fire {
        pos: Vec3::new(at.x, ground.height, at.z),
        spread: if structure { half.min_element() * 0.8 } else { 0.2 },
        size: scale.min(1.8),
        age: 0.0,
        life: if structure { 18.0 } else { 9.0 },
        owed: 0.0,
    });

    // The player knows about their own losses even as their sight goes dark.
    if through_fog {
        fx.particles.live[first..].iter_mut().for_each(|p| p.through_fog = true);
        fx.flashes[lit..].iter_mut().for_each(|f| f.through_fog = true);
        fx.sounds[heard..].iter_mut().for_each(|s| s.through_fog = true);
    }
}

/// Flames low down, a leaning column of smoke above.
pub fn smoulder(fx: &mut Fx, pos: Vec3, spread: f32, size: f32, strength: f32, dt: f32) {
    let y = pos.y;
    for _ in 0..fx.count(9.0 * dt * strength) {
        let off = fx.rng.flat() * fx.rng.unit() * spread;
        let s = fx.rng.range(0.13, 0.24) * size;
        let vel = Vec3::new(0.35, fx.rng.range(0.7, 1.2), 0.12);
        let shade = fx.rng.range(0.025, 0.07);
        let life = fx.rng.range(2.2, 3.6);
        fx.puff(pos + off + Vec3::Y * 0.4, vel, Vec3::splat(shade), 0.7 * strength.min(1.0), [s, s * 3.6], life, y);
        if let Some(p) = fx.particles.live.last_mut() {
            p.drag = 0.15;
        }
    }
    for _ in 0..fx.count(34.0 * dt * strength) {
        let off = fx.rng.flat() * fx.rng.unit() * spread;
        let s = fx.rng.range(0.05, 0.12) * size;
        let life = fx.rng.range(0.25, 0.55);
        fx.particles.spawn(Particle {
            pos: pos + off + Vec3::Y * 0.15,
            vel: Vec3::new(0.15, fx.rng.range(0.6, 1.4), 0.0),
            life,
            size: [s, s * 0.3],
            color: [rgba(2.6, 0.55, 0.02, 0.95), rgba(0.7, 0.04, 0.0, 0.0)],
            rot: fx.rng.angle(),
            shape: Shape::Smoke,
            additive: 0.55,
            ground: y,
            softness: s,
            fade_in: 0.2,
            ..default()
        });
    }
}

pub fn burn(mut fx: ResMut<Fx>, mut fires: ResMut<Fires>, mut doomed: ResMut<Doomed>, sim: Res<Sim>, time: Res<Time>) {
    let dt = time.delta_secs();
    if dt > 0.0 {
        let usual = fx.detail();
        doomed.0.retain_mut(|w| {
            w.wait -= dt;
            if w.wait > 0.0 {
                return true;
            }
            fx.set_detail(usual * w.detail);
            let lit = fx.flashes.len();
            let d = w.death;
            explode(&mut fx, &mut fires, &sim, d.kind, d.at, d.own);
            if !w.lit {
                fx.flashes.truncate(lit);
            }
            false
        });
        fx.set_detail(usual);
    }
    fires.0.retain_mut(|f| {
        f.age += dt;
        let strength = (1.0 - f.age / f.life).clamp(0.0, 1.0);
        smoulder(&mut fx, f.pos, f.spread, f.size, strength, dt);
        f.owed += dt;
        // The glow of the fire on the ground around it.
        if f.owed > 0.12 && strength > 0.15 {
            f.owed = 0.0;
            let flicker = fx.rng.range(0.6, 1.0) * strength;
            let pos = f.pos;
            let size = f.size;
            fx.particles.spawn(Particle {
                pos: pos + Vec3::Y * 0.2,
                life: 0.24,
                size: [0.7 * size, 0.7 * size],
                color: [rgba(0.9, 0.3, 0.04, 0.35 * flicker), rgba(0.9, 0.3, 0.04, 0.0)],
                fade_in: 0.5,
                ..default()
            });
        }
        f.age < f.life
    });
}
