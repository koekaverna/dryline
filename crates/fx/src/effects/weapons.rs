//! What each weapon looks like leaving the barrel, in flight and on arrival.

use bevy::prelude::*;
use dryline_sim::{EntityId, Ground, Kind, StructureKind, UnitKind, V2, stats};
use dryline_view::{Sim, SimEntity};

use super::explosions::{Fires, blast, explode};
use super::{Fx, rgba, surface, visible};
use crate::audio::Sfx;
use crate::particles::{Instance, Particle, Shape};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Round {
    Tracer,
    Shell,
    Slug,
    Dart,
}

/// Something the dead leave to be shown when the killing shot arrives.
#[derive(Clone, Copy)]
pub struct Death {
    pub kind: Kind,
    pub at: Vec3,
    pub own: bool,
}

pub struct Projectile {
    pub round: Round,
    pub from: Vec3,
    pub to: Vec3,
    /// Negative while a later barrel waits its turn.
    pub t: f32,
    pub flight: f32,
    pub arc: f32,
    /// Sim aim point, used to pair with `Impact` and `Destroyed`.
    pub aim: V2,
    pub splash: Option<f32>,
    pub deaths: Vec<Death>,
    /// One round of a burst stands for the sim's shot; the rest are dressing.
    carries_hit: bool,
}

#[derive(Resource, Default)]
pub struct Projectiles(pub Vec<Projectile>);

fn round_of(kind: Kind) -> Option<Round> {
    match kind {
        Kind::Unit(UnitKind::Jackal) => Some(Round::Tracer),
        Kind::Unit(UnitKind::Mastiff) => Some(Round::Shell),
        Kind::Unit(UnitKind::Heron) => Some(Round::Slug),
        Kind::Structure(StructureKind::Lance) => Some(Round::Dart),
        _ => None,
    }
}

impl Round {
    fn speed(self) -> f32 {
        match self {
            Round::Tracer => 32.0,
            Round::Shell => 30.0,
            Round::Slug => 30.0,
            Round::Dart => 60.0,
        }
    }
}

/// Muzzles worked out from the sim alone, for when the model has no markers.
fn fallback_muzzles(kind: Kind, base: Vec3, aim: f32, facing: f32) -> Vec<Vec3> {
    let dir = |a: f32| Vec3::new(a.cos(), 0.0, a.sin());
    // (pivot along the hull, height, barrel along the aim, side offsets)
    let (pivot, height, length, sides): (f32, f32, f32, &[f32]) = match kind {
        Kind::Unit(UnitKind::Jackal) => (-0.17, 0.42, 0.45, &[-0.145, 0.145]),
        Kind::Unit(UnitKind::Mastiff) => (-0.03, 0.4, 0.7, &[0.0]),
        Kind::Unit(UnitKind::Heron) => (0.04, 0.55, 0.95, &[0.0]),
        _ => (0.0, 0.57, 0.82, &[0.0]),
    };
    let side = Vec3::new(-aim.sin(), 0.0, aim.cos());
    sides
        .iter()
        .map(|s| base + dir(facing) * pivot + Vec3::Y * height + dir(aim) * length + side * *s)
        .collect()
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct Models<'w, 's> {
    roots: Query<'w, 's, (Entity, &'static SimEntity)>,
    children: Query<'w, 's, &'static Children>,
    names: Query<'w, 's, &'static Name>,
    places: Query<'w, 's, &'static GlobalTransform>,
}

impl Models<'_, '_> {
    /// World positions of the entity's nodes named `prefix…`, in name order.
    /// Empty until the model has loaded.
    pub fn marker_positions(&self, id: EntityId, prefix: &str) -> Vec<Vec3> {
        let mut found: Vec<(&str, Vec3)> = self
            .roots
            .iter()
            .filter(|(_, s)| s.0 == id)
            .flat_map(|(root, _)| self.children.iter_descendants(root))
            .filter_map(|e| {
                let name = self.names.get(e).ok()?.as_str();
                let place = name.starts_with(prefix).then(|| self.places.get(e).ok())??;
                Some((name, place.translation()))
            })
            .collect();
        found.sort_by(|a, b| a.0.cmp(b.0));
        found.into_iter().map(|(_, p)| p).collect()
    }
}

/// Where the shot lands: the near face of a building, otherwise the body of the target.
fn target_point(sim: &Sim, from: V2, to: V2) -> Vec3 {
    let building = sim.world.entities.iter().find(|e| {
        let (w, h) = stats(e.kind).footprint;
        matches!(e.kind, Kind::Structure(_))
            && (e.pos.x - to.x).abs() < w as f32 * 0.5
            && (e.pos.y - to.y).abs() < h as f32 * 0.5
    });
    let Some(b) = building else {
        return sim.ground(to) + Vec3::Y * 0.3;
    };
    let (w, h) = stats(b.kind).footprint;
    let back = from - to;
    let half = V2::new(w as f32, h as f32) * 0.5;
    let reach = (half.x / back.x.abs().max(1e-3)).min(half.y / back.y.abs().max(1e-3)).min(0.8);
    sim.ground(to + back * (reach * 0.9)) + Vec3::Y * if w > 1 { 0.7 } else { 0.4 }
}

#[allow(clippy::too_many_arguments)]
pub fn fire(
    fx: &mut Fx,
    shots: &mut Projectiles,
    sim: &Sim,
    models: &Models,
    shooter: EntityId,
    kind: Kind,
    from: V2,
    to: V2,
) {
    let Some(round) = round_of(kind) else { return };
    let e = sim.world.entity(shooter);
    let aim = e.map_or((to - from).angle(), |e| e.aim);
    let facing = e.map_or(aim, |e| e.facing);
    let mut muzzles = models.marker_positions(shooter, "muzzle_");
    if muzzles.is_empty() {
        let base = e.map_or_else(|| sim.ground(from), |e| sim.smooth_pos(e));
        muzzles = fallback_muzzles(kind, base, aim, facing);
    }
    let end = target_point(sim, from, to);
    let ground = surface(sim, from.x, from.y);
    let seen = visible(sim, muzzles[0]) || visible(sim, end);

    let launch = |muzzle: Vec3, delay: f32, offset: Vec3, main: bool, shots: &mut Projectiles| {
        let distance = muzzle.distance(end);
        shots.0.push(Projectile {
            round,
            from: muzzle,
            to: end + offset,
            t: -delay,
            flight: distance / round.speed(),
            arc: if round == Round::Slug { distance * 0.12 } else { 0.0 },
            aim: to,
            splash: None,
            deaths: Vec::new(),
            carries_hit: main,
        });
    };

    match round {
        Round::Tracer => {
            // Twin guns fire side by side in a short burst; one round carries the hit.
            let middle = muzzles.iter().sum::<Vec3>() / muzzles.len() as f32;
            for i in 0..8 {
                let muzzle = muzzles[i % muzzles.len()];
                let spread = fx.rng.in_ball() * if i < 2 { 0.0 } else { 0.18 };
                launch(muzzle, (i / 2) as f32 * 0.055, muzzle - middle + spread, i == 0, shots);
            }
            for &m in &muzzles {
                fx.burst(m, 0.17, Vec3::new(8.0, 5.0, 1.6), 0.07);
            }
            fx.flash(muzzles[0], Color::srgb(1.0, 0.75, 0.35), 40_000.0, 0.12);
        }
        Round::Shell => {
            let m = muzzles[0];
            let dir = (end - m).normalize_or(Vec3::X);
            launch(m, 0.0, Vec3::ZERO, true, shots);
            fx.burst(m + dir * 0.2, 0.75, Vec3::new(10.0, 4.6, 1.2), 0.14);
            fx.burst(m + dir * 0.55, 0.4, Vec3::new(8.0, 2.8, 0.4), 0.11);
            fx.flash(m + Vec3::Y * 0.3, Color::srgb(1.0, 0.65, 0.3), 260_000.0, 0.18);
            for i in 0..13 {
                let spread = fx.rng.in_ball();
                let vel = dir * fx.rng.range(0.8, 4.0) + spread * 0.7;
                let shade = fx.rng.range(0.22, 0.34);
                fx.puff(m + dir * 0.1, vel, Vec3::new(shade, shade * 0.9, shade * 0.8), 0.6, [0.12, 0.55], 0.8 + i as f32 * 0.08, ground.height);
            }
            fx.sparks(m, 8, 4.0, Vec3::new(7.0, 3.5, 0.9), ground.height);
            fx.plume(Vec3::new(m.x, ground.height, m.z), 0.35, ground);
            if seen {
                fx.jolts.push((m, 0.07));
            }
        }
        Round::Slug => {
            let m = muzzles[0];
            let back = (m - end).normalize_or(Vec3::X);
            launch(m, 0.0, Vec3::ZERO, true, shots);
            fx.burst(m, 0.55, Vec3::new(2.5, 7.0, 9.0), 0.16);
            fx.flash(m, Color::srgb(0.5, 0.85, 1.0), 350_000.0, 0.25);
            fx.sparks(m, 14, 4.5, Vec3::new(2.0, 6.0, 8.0), ground.height);
            // The recoil drives into the sand behind the walker.
            let foot = Vec3::new(sim.ground(from).x, ground.height, sim.ground(from).z);
            fx.plume(foot + Vec3::new(back.x, 0.0, back.z) * 0.6, 0.85, ground);
            let dust = super::dust_color(ground.ground) * 1.5;
            let ring = fx.decal(Shape::Ring, foot, ground, [0.2, 1.7], [dust.extend(0.6), dust.extend(0.0)], 0.2, 0.35);
            fx.spawn(ring);
            if seen {
                fx.jolts.push((m, 0.14));
            }
        }
        Round::Dart => {
            let m = muzzles[0];
            launch(m, 0.0, Vec3::ZERO, true, shots);
            fx.burst(m, 0.32, Vec3::new(3.0, 4.5, 10.0), 0.12);
            fx.flash(m, Color::srgb(0.5, 0.65, 1.0), 140_000.0, 0.2);
            // The line it burns through the air, gone almost at once.
            let half = (end - m) * 0.5;
            fx.particles.spawn(Particle {
                pos: m + half,
                axis: half,
                life: 0.16,
                size: [0.09, 0.02],
                color: [rgba(2.0, 3.5, 9.0, 0.9), rgba(0.3, 0.5, 2.0, 0.0)],
                shape: Shape::Bolt,
                ..default()
            });
        }
    }
    let sfx = match round {
        Round::Tracer => Sfx::Tracer,
        Round::Shell => Sfx::Cannon,
        Round::Slug => Sfx::Rail,
        Round::Dart => Sfx::Lance,
    };
    if seen {
        fx.sound(sfx, muzzles[0], 1.0);
        fx.heat += 0.04;
    }
}

fn position(p: &Projectile, k: f32) -> Vec3 {
    p.from.lerp(p.to, k) + Vec3::Y * p.arc * 4.0 * k * (1.0 - k)
}

fn impact(fx: &mut Fx, sim: &Sim, round: Round, at: Vec3, dir: Vec3, splash: f32) {
    let ground = surface(sim, at.x, at.z);
    let soft = ground.ground != Ground::Rock;
    match round {
        Round::Tracer => {
            fx.sparks(at, 9, 3.5, Vec3::new(7.0, 4.0, 1.2), ground.height);
            fx.burst(at, 0.14, Vec3::new(6.0, 3.5, 1.0), 0.07);
            fx.sound(Sfx::Hit, at, 0.45);
        }
        Round::Shell => {
            fx.plume(at, 1.0, ground);
            blast(fx, at, 0.5, ground);
            fx.scorch(at, ground, 0.75);
            fx.sound(Sfx::Hit, at, 1.0);
            fx.jolts.push((at, 0.08));
        }
        Round::Slug => {
            let reach = splash.max(1.0);
            // Dust first, so the fire is drawn over it.
            fx.plume(at, 1.1 * reach, ground);
            blast(fx, at, 1.0 * reach, ground);
            fx.scorch(at, ground, 0.9 * reach);
            let teal = rgba(0.05, 1.3, 1.2, 0.75);
            let ring = fx.decal(Shape::Ring, at, ground, [0.2, reach * 1.5], [teal, teal.with_w(0.0)], 0.9, 0.35);
            fx.spawn(ring);
            fx.sparks(at, 22, 6.0, Vec3::new(2.0, 7.0, 7.0), ground.height);
            fx.sound(Sfx::BlastMedium, at, 0.8);
            fx.jolts.push((at, 0.3));
        }
        Round::Dart => {
            fx.burst(at, 0.45, Vec3::new(3.0, 5.0, 10.0), 0.14);
            fx.flash(at, Color::srgb(0.5, 0.65, 1.0), 120_000.0, 0.2);
            fx.sparks(at, 16, 4.5, Vec3::new(3.0, 5.0, 9.0), ground.height);
            fx.scorch(at, ground, 0.3);
            fx.sound(Sfx::Hit, at, 0.9);
        }
    }
    // Stray rounds that reach the sand kick it up.
    if soft && round != Round::Shell && round != Round::Slug {
        let kick = at + Vec3::new(dir.x, 0.0, dir.z) * 0.15;
        fx.plume(Vec3::new(kick.x, ground.height, kick.z), 0.22, ground);
    }
}

/// Advances rounds, draws them for this frame and lands those that arrive.
pub fn fly(
    mut fx: ResMut<Fx>,
    mut fires: ResMut<Fires>,
    mut shots: ResMut<Projectiles>,
    mut streaks: ResMut<Streaks>,
    sim: Res<Sim>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    streaks.0.clear();
    let mut i = 0;
    while i < shots.0.len() {
        let p = &mut shots.0[i];
        p.t += dt;
        let k = p.t / p.flight;
        if k >= 1.0 {
            let p = shots.0.swap_remove(i);
            let dir = (p.to - p.from).normalize_or(Vec3::X);
            if p.carries_hit {
                impact(&mut fx, &sim, p.round, p.to, dir, p.splash.unwrap_or(0.0));
            } else {
                let at = surface(&sim, p.to.x, p.to.z);
                fx.sparks(p.to, 3, 2.5, Vec3::new(6.0, 3.0, 0.8), at.height);
                if at.ground != Ground::Rock {
                    fx.plume(Vec3::new(p.to.x, at.height, p.to.z), 0.14, at);
                }
            }
            for d in p.deaths {
                explode(&mut fx, &mut fires, &sim, d.kind, d.at, d.own);
            }
            continue;
        }
        i += 1;
        if k < 0.0 {
            continue;
        }
        let head = position(p, k);
        // Length, width and colour of the streak behind the head.
        let (length, width, color) = match p.round {
            Round::Tracer => (0.7, 0.042, rgba(9.0, 4.5, 0.9, 1.0)),
            Round::Shell => (1.1, 0.1, rgba(9.0, 4.0, 1.0, 1.0)),
            Round::Slug => (2.6, 0.13, rgba(2.0, 8.0, 9.0, 1.0)),
            Round::Dart => (2.8, 0.08, rgba(3.0, 6.0, 12.0, 1.0)),
        };
        let back = (k - length / (p.from.distance(p.to)).max(0.1)).max(0.0);
        let tail = position(p, back);
        let half = (head - tail) * 0.5;
        if visible(&sim, head) && half.length_squared() > 1e-5 {
            streaks.0.push(Instance {
                pos_size: (tail + half).extend(width).to_array(),
                axis_rot: half.extend(0.0).to_array(),
                color: color.to_array(),
                params: [Shape::Streak as u8 as f32, 1.0, 0.0, 0.0],
            });
            streaks.0.push(Instance {
                pos_size: head.extend(width * 3.0).to_array(),
                axis_rot: [0.0; 4],
                color: (color * 0.25).with_w(0.8).to_array(),
                params: [Shape::Glow as u8 as f32, 1.0, 0.0, 0.0],
            });
        }
        // Trails.
        let rate = match p.round {
            Round::Shell => 40.0,
            Round::Slug => 90.0,
            _ => continue,
        };
        for _ in 0..fx.count(rate * dt) {
            let pos = tail.lerp(head, fx.rng.unit()) + fx.rng.in_ball() * 0.05;
            if p.round == Round::Shell {
                fx.puff(pos, Vec3::Y * 0.15, Vec3::splat(0.3), 0.3, [0.05, 0.2], 0.55, -100.0);
            } else {
                let vel = fx.rng.in_ball() * 0.5;
                let life = fx.rng.range(0.2, 0.55);
                fx.particles.spawn(Particle {
                    pos,
                    vel,
                    life,
                    size: [0.07, 0.015],
                    color: [rgba(1.0, 5.0, 5.0, 0.8), rgba(0.05, 0.4, 0.5, 0.0)],
                    ..default()
                });
            }
        }
    }
}

/// Rounds in flight, redrawn every frame.
#[derive(Resource, Default)]
pub struct Streaks(pub Vec<Instance>);

impl Projectiles {
    /// Hands an impact to the shot that caused it.
    pub fn claim_impact(&mut self, aim: V2, splash: f32) -> bool {
        let found = self.0.iter_mut().find(|p| p.splash.is_none() && p.carries_hit && p.aim == aim);
        found.map(|p| p.splash = Some(splash)).is_some()
    }

    /// Holds a death back until the last round headed at it lands.
    pub fn claim_death(&mut self, at: V2, death: Death) -> Option<Death> {
        let waiting = self
            .0
            .iter_mut()
            .filter(|p| p.carries_hit && p.aim.distance(at) < 0.6)
            .max_by(|a, b| (a.flight - a.t).total_cmp(&(b.flight - b.t)));
        match waiting {
            Some(p) => {
                p.deaths.push(death);
                None
            }
            None => Some(death),
        }
    }
}
