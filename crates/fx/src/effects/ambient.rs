//! The life between battles: dust behind wheels, glass under the comb, heat over
//! the Kiln, smoke from the wounded and sand on the wind.

use std::collections::HashMap;

use bevy::prelude::*;
use dryline_sim::{Activity, Entity as Actor, EntityId, Ground, Kind, StructureKind, Tile, UnitKind, V2, stats};
use dryline_view::Sim;

use super::explosions::smoulder;
use super::storm::scoured;
use super::weapons::Models;
use super::{Fx, dust_color, rgba, surface, visible};
use crate::audio::Sfx;
use crate::lights::Focus;
use crate::particles::{Particle, Shape};

/// Distance between dust puffs from one wheel.
const PUFF_EVERY: f32 = 0.16;

/// Per-entity history, keyed by ids that restart with every match.
#[derive(Resource, Default)]
pub struct Tracks(pub HashMap<EntityId, Track>);

#[derive(Default)]
pub struct Track {
    last: Option<Vec3>,
    travelled: f32,
    step: bool,
    tinkle: f32,
    hp: f32,
    /// Seconds of being scoured still to show, and the wait until the next burst.
    worn: f32,
    burst: f32,
}

fn forward(facing: f32) -> Vec3 {
    Vec3::new(facing.cos(), 0.0, facing.sin())
}

fn loose(ground: Ground) -> f32 {
    match ground {
        Ground::Dune => 1.0,
        Ground::Sand => 0.65,
        Ground::Rock | Ground::Cliff => 0.07,
    }
}

fn wheel_dust(fx: &mut Fx, sim: &Sim, e: &Actor, kind: UnitKind, pos: Vec3, track: &mut Track) {
    let ahead = forward(e.facing);
    let side = Vec3::new(-ahead.z, 0.0, ahead.x);
    // Rear of the hull, half width, and puff size.
    let (back, width, size) = match kind {
        UnitKind::Jackal => (0.35, 0.3, 0.15),
        UnitKind::Mastiff => (0.45, 0.24, 0.18),
        UnitKind::Gleaner => (0.6, 0.38, 0.2),
        // A walker stamps one foot at a time.
        UnitKind::Heron => (0.0, 0.2, 0.26),
    };
    let heron = kind == UnitKind::Heron;
    let every = if heron { 0.5 } else { PUFF_EVERY };
    while track.travelled >= every {
        track.travelled -= every;
        track.step = !track.step;
        let sides: &[f32] = if heron { if track.step { &[1.0] } else { &[-1.0] } } else { &[-1.0, 1.0] };
        for &s in sides {
            let at = pos - ahead * back + side * (s * width);
            let under = surface(sim, at.x, at.z);
            let loose = loose(under.ground);
            if fx.rng.unit() > loose.max(0.25) {
                continue;
            }
            let rgb = dust_color(under.ground);
            let vel = -ahead * fx.rng.range(0.2, 0.7) + side * (s * fx.rng.range(0.0, 0.35)) + Vec3::Y * fx.rng.range(0.15, 0.5) * loose;
            let big = size * (0.6 + loose * 0.7);
            let life = fx.rng.range(0.7, 1.2) * (0.5 + loose);
            fx.puff(Vec3::new(at.x, under.height + 0.08, at.z), vel, rgb, 0.3 + 0.35 * loose, [big * 0.6, big * 2.4], life, under.height);
            if loose > 0.5 && fx.rng.unit() < 0.5 {
                let grain = -ahead * fx.rng.range(0.8, 2.0) + Vec3::Y * fx.rng.range(0.6, 1.6) + side * fx.rng.signed() * 0.5;
                fx.particles.spawn(Particle {
                    pos: Vec3::new(at.x, under.height + 0.05, at.z),
                    vel: grain,
                    gravity: 8.0,
                    life: 0.5,
                    size: [0.022, 0.018],
                    color: [(rgb * 1.3).extend(1.0), rgb.extend(0.0)],
                    shape: Shape::Chip,
                    additive: 0.0,
                    ground: under.height,
                    ..default()
                });
            }
        }
    }
}

fn harvesting(fx: &mut Fx, sim: &Sim, e: &Actor, comb: Option<Vec3>, pos: Vec3, track: &mut Track, dt: f32) {
    let ahead = forward(e.facing);
    let side = Vec3::new(-ahead.z, 0.0, ahead.x);
    let comb = comb.unwrap_or(pos + ahead * 0.72);
    let under = surface(sim, comb.x, comb.z);
    let comb = Vec3::new(comb.x, under.height, comb.z);
    for _ in 0..fx.count(60.0 * dt) {
        let at = comb + side * fx.rng.signed() * 0.45;
        let vel = -ahead * fx.rng.range(0.4, 1.3) + Vec3::Y * fx.rng.range(0.8, 2.2) + side * fx.rng.signed() * 0.5;
        let size = fx.rng.range(0.045, 0.11);
        let life = fx.rng.range(0.35, 0.7);
        fx.particles.spawn(Particle {
            pos: at + Vec3::Y * 0.12,
            vel,
            gravity: 5.5,
            life,
            size: [size, size * 0.6],
            color: [rgba(0.5, 4.0, 3.4, 1.0), rgba(0.05, 0.9, 0.9, 0.0)],
            rot: fx.rng.angle(),
            spin: fx.rng.signed() * 9.0,
            shape: Shape::Shard,
            additive: 0.6,
            ground: under.height,
            ..default()
        });
    }
    // Glints that flash and die.
    for _ in 0..fx.count(14.0 * dt) {
        let at = comb + side * fx.rng.signed() * 0.6 + ahead * fx.rng.signed() * 0.4;
        fx.particles.spawn(Particle {
            pos: at + Vec3::Y * 0.2,
            life: 0.22,
            size: [0.2, 0.03],
            color: [rgba(3.0, 9.0, 8.0, 1.0), rgba(0.5, 2.0, 2.0, 0.0)],
            shape: Shape::Shard,
            fade_in: 0.3,
            ..default()
        });
    }
    if fx.rng.unit() < 6.0 * dt {
        fx.puff(comb + Vec3::Y * 0.1, -ahead * 0.3 + Vec3::Y * 0.3, dust_color(under.ground), 0.3, [0.12, 0.4], 0.9, under.height);
        fx.particles.spawn(Particle {
            pos: comb + Vec3::Y * 0.15,
            life: 0.3,
            size: [0.7, 0.8],
            color: [rgba(0.05, 1.3, 1.1, 0.5), Vec4::ZERO],
            fade_in: 0.4,
            ..default()
        });
    }
    track.tinkle -= dt;
    if track.tinkle <= 0.0 {
        track.tinkle = fx.rng.range(0.28, 0.45);
        fx.sound(Sfx::Harvest, comb, 0.55);
    }
}

/// Motes streaming out of a Gleaner as it empties.
fn unloading(fx: &mut Fx, pos: Vec3, dt: f32) {
    for _ in 0..fx.count(20.0 * dt) {
        let at = pos + fx.rng.in_ball() * 0.3 + Vec3::Y * 0.6;
        let life = fx.rng.range(0.4, 0.8);
        fx.particles.spawn(Particle {
            pos: at,
            vel: Vec3::Y * fx.rng.range(0.6, 1.4),
            life,
            size: [0.05, 0.015],
            color: [rgba(0.4, 3.0, 2.6, 0.9), rgba(0.05, 0.6, 0.6, 0.0)],
            fade_in: 0.2,
            ..default()
        });
    }
}

/// Faint rising wisps stand in for heat shimmer: a true refraction pass would
/// need the scene colour and is not worth it at this camera height.
/// `exhausts` are the chimneys, then the furnace crown.
fn kiln_heat(fx: &mut Fx, exhausts: &[Vec3], pos: Vec3, dt: f32) {
    let crown = exhausts.get(2).copied().unwrap_or(pos + Vec3::new(-0.7, 1.1, -0.1));
    for _ in 0..fx.count(10.0 * dt) {
        let at = crown + Vec3::new(fx.rng.signed() * 0.45, fx.rng.range(0.0, 0.3), fx.rng.signed() * 0.45);
        let life = fx.rng.range(0.9, 1.5);
        let rot = fx.rng.angle();
        fx.particles.spawn(Particle {
            pos: at,
            vel: Vec3::new(fx.rng.signed() * 0.12 + 0.1, fx.rng.range(0.5, 0.9), 0.0),
            life,
            size: [0.16, 0.45],
            color: [rgba(1.0, 0.5, 0.2, 0.1), Vec4::ZERO],
            rot,
            spin: 1.5,
            shape: Shape::Smoke,
            fade_in: 0.3,
            ..default()
        });
    }
    if fx.rng.unit() < 2.0 * dt {
        fx.sparks(crown, 1, 1.4, Vec3::new(5.0, 1.8, 0.3), pos.y);
    }
    for &mouth in exhausts.iter().take(2) {
        chimney(fx, mouth, 3.0 * dt);
    }
}

fn chimney(fx: &mut Fx, mouth: Vec3, rate: f32) {
    for _ in 0..fx.count(rate) {
        let shade = fx.rng.range(0.1, 0.2);
        let rgb = Vec3::new(shade, shade * 0.85, shade * 0.75);
        fx.puff(mouth, Vec3::new(0.3, 0.7, 0.1), rgb, 0.4, [0.08, 0.5], 2.2, mouth.y - 1.0);
    }
}

fn building(fx: &mut Fx, sim: &Sim, e: &Actor, pos: Vec3, dt: f32) {
    let (w, h) = stats(e.kind).footprint;
    let under = surface(sim, pos.x, pos.z);
    for _ in 0..fx.count((w + h) as f32 * 3.0 * dt) {
        let edge = fx.rng.flat();
        let at = pos + Vec3::new(edge.x * w as f32 * 0.55, 0.1, edge.z * h as f32 * 0.55);
        fx.puff(at, edge * 0.5 + Vec3::Y * 0.3, dust_color(under.ground) * 1.2, 0.5, [0.15, 0.6], 1.2, under.height);
    }
}

fn producing(sim: &Sim, e: &Actor) -> bool {
    sim.world.players.get(usize::from(e.owner.0)).is_some_and(|p| !p.unit_queue.is_empty())
}

/// Sand skating downwind over open ground near the camera.
fn drift(fx: &mut Fx, sim: &Sim, focus: Vec3, dt: f32) {
    for _ in 0..fx.count(9.0 * dt) {
        let at = focus + Vec3::new(fx.rng.signed() * 16.0, 0.0, fx.rng.signed() * 12.0);
        let under = surface(sim, at.x, at.z);
        if under.ground == Ground::Rock || !visible(sim, at) || sim.world.map.get(Tile::containing(V2::new(at.x, at.z))).is_none() {
            continue;
        }
        let wind = Vec3::new(1.0, 0.0, 0.35).normalize() * fx.rng.range(1.6, 3.2);
        let rgb = dust_color(under.ground) * 1.25;
        // One gust is a short train of thin streaks.
        for i in 0..4 {
            let off = Vec3::new(fx.rng.signed() * 0.6, 0.0, fx.rng.signed() * 0.25);
            fx.particles.spawn(Particle {
                pos: Vec3::new(at.x + off.x, under.height + 0.09, at.z + off.z),
                vel: wind,
                age: -0.1 * i as f32,
                life: fx.rng.range(1.2, 2.2),
                size: [0.035, 0.05],
                color: [rgb.extend(0.4), rgb.extend(0.0)],
                shape: Shape::Streak,
                additive: 0.15,
                stretch: 0.3,
                fade_in: 0.3,
                ..default()
            });
        }
    }
}

pub fn life(
    mut fx: ResMut<Fx>,
    sim: Res<Sim>,
    time: Res<Time>,
    models: Models,
    focus: Res<Focus>,
    mut tracks: ResMut<Tracks>,
) {
    let dt = time.delta_secs();
    if let Some(focus) = focus.0 {
        drift(&mut fx, &sim, focus, dt);
    }
    tracks.0.retain(|id, _| sim.world.entity(*id).is_some());
    for e in &sim.world.entities {
        let pos = sim.smooth_pos(e);
        let track = tracks.0.entry(e.id).or_default();
        let moved = track.last.map_or(0.0, |last| last.distance(pos));
        track.last = Some(pos);
        let lost = track.hp > e.hp;
        track.hp = e.hp;
        if !visible(&sim, pos) {
            continue;
        }
        // Losing health in the open under the storm: show the grit doing it.
        if let (Kind::Unit(_), Some(storm)) = (e.kind, sim.world.storm)
            && e.pos.distance(storm.center) < storm.radius
            && surface(&sim, pos.x, pos.z).ground != Ground::Rock
        {
            if lost {
                track.worn = 0.3;
            }
            track.worn -= dt;
            track.burst -= dt;
            if track.worn > 0.0 && track.burst <= 0.0 && dt > 0.0 {
                track.burst = fx.rng.range(0.22, 0.45);
                scoured(&mut fx, storm, e.pos, pos);
                if fx.rng.unit() < 0.5 {
                    fx.sound(Sfx::Rattle, pos, 0.8);
                }
            }
        }
        match e.kind {
            Kind::Unit(kind) => {
                // A jump is a teleport or a respawn, not driving.
                if moved < 1.0 {
                    track.travelled += moved;
                }
                if moved > 1e-4 {
                    wheel_dust(&mut fx, &sim, e, kind, pos, track);
                    if fx.rng.unit() < 5.0 * dt {
                        for mouth in models.marker_positions(e.id, "exhaust_") {
                            fx.puff(mouth, -forward(e.facing) * 0.5 + Vec3::Y * 0.3, Vec3::splat(0.06), 0.3, [0.03, 0.18], 0.7, pos.y);
                        }
                    }
                }
                match e.activity {
                    Activity::Harvesting => {
                        let comb = models.marker_positions(e.id, "comb").first().copied();
                        harvesting(&mut fx, &sim, e, comb, pos, track, dt);
                    }
                    Activity::Unloading => unloading(&mut fx, pos, dt),
                    _ => {}
                }
            }
            Kind::Structure(kind) => match e.activity {
                Activity::Constructing(_) => building(&mut fx, &sim, e, pos, dt),
                _ if kind == StructureKind::Kiln => {
                    let mouths = models.marker_positions(e.id, "exhaust_");
                    kiln_heat(&mut fx, &mouths, pos, dt);
                }
                // The works smoke while something is on the line.
                _ if kind == StructureKind::Foundry && producing(&sim, e) => {
                    for mouth in models.marker_positions(e.id, "exhaust_") {
                        chimney(&mut fx, mouth, 4.0 * dt);
                    }
                }
                _ => {}
            },
        }
        let health = e.hp / stats(e.kind).hp;
        if health < 0.4 && !matches!(e.activity, Activity::Constructing(_)) {
            let spread = if matches!(e.kind, Kind::Structure(_)) { 0.8 } else { 0.15 };
            let top = if matches!(e.kind, Kind::Structure(_)) { 0.8 } else { 0.1 };
            smoulder(&mut fx, pos + Vec3::Y * top, spread, 0.7, (0.4 - health) * 1.8, dt);
        }
    }
}
