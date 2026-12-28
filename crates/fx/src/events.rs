//! Turns simulation events into effects and sounds.

use bevy::prelude::*;
use dryline_sim::{Activity, Event, Kind, StructureKind, UnitKind, stats};
use dryline_view::{MatchStarted, Sim, SimEvent};

use crate::audio::Sfx;
use crate::effects::explosions::{Doomed, Fires, blast_scale, explode_all};
use crate::effects::smallsun::{self, SunShow};
use crate::effects::lightning::{Bolts, glass_formed, strike};
use crate::effects::weapons::{Death, Models, Projectiles, fire};
use crate::effects::{Fx, Sound, dust_color, rgba, surface, visible};
use crate::lights::Focus;
use crate::particles::{Particle, Shape};

fn notice(fx: &mut Fx, sfx: Sfx) {
    fx.sounds.push(Sound { sfx, pos: None, gain: 1.0, delay: 0.0, through_fog: true });
}

/// A flash and a knot of smoke where something vanished, until its blast.
fn cover(fx: &mut Fx, sim: &Sim, at: Vec3, scale: f32, own: bool) {
    let under = surface(sim, at.x, at.z);
    let heart = at + Vec3::Y * 0.3;
    let first = fx.particles.live.len();
    fx.burst(heart, 0.7 * scale, Vec3::new(9.0, 4.5, 1.2), 0.2);
    for _ in 0..fx.amount(9) {
        let off = fx.rng.in_ball() * 0.35 * scale;
        let rot = fx.rng.angle();
        let shade = Vec3::splat(fx.rng.range(0.05, 0.14));
        fx.particles.spawn(Particle {
            pos: heart + off,
            vel: off * 1.5,
            drag: 3.0,
            life: 0.9,
            size: [0.3 * scale, 0.6 * scale],
            color: [shade.extend(0.95), shade.extend(0.0)],
            rot,
            shape: Shape::Smoke,
            additive: 0.0,
            ground: under.height,
            softness: 0.15,
            hold: 0.35,
            ..default()
        });
    }
    if own {
        fx.particles.live[first..].iter_mut().for_each(|p| p.through_fog = true);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn react(
    mut events: MessageReader<SimEvent>,
    mut started: MessageReader<MatchStarted>,
    mut fx: ResMut<Fx>,
    mut shots: ResMut<Projectiles>,
    mut fires: ResMut<Fires>,
    mut bolts: ResMut<Bolts>,
    mut doomed: ResMut<Doomed>,
    mut show: ResMut<SunShow>,
    sim: Res<Sim>,
    focus: Res<Focus>,
    models: Models,
) {
    // Whatever is still queued belongs to the match that has just been replaced.
    if started.read().count() > 0 {
        events.clear();
        return;
    }
    let local = sim.local;
    let events: Vec<_> = events.read().map(|e| e.0).collect();
    let sheet = events.iter().filter(|e| matches!(e, Event::GlassFormed { .. })).count() > 8;
    let mut dead = Vec::new();
    let mut ground_zero = None;
    for event in events {
        match event {
            Event::Shot { shooter, kind, from, to } => {
                fire(&mut fx, &mut shots, &sim, &models, shooter, kind, from, to);
            }
            Event::Impact { at, splash } => {
                shots.claim_impact(at, splash);
            }
            Event::Destroyed { id: _, owner, kind, at } => {
                let death = Death { kind, at: sim.ground(at), own: owner == local };
                if !death.own && !visible(&sim, death.at) {
                    continue;
                }
                let spot = death.at;
                let mine = death.own;
                match shots.claim_death(at, death) {
                    Some(d) => dead.push(d),
                    // The model is already gone and the killing round is still in the air.
                    None => cover(&mut fx, &sim, spot, blast_scale(kind), mine),
                }
            }
            Event::Lightning { at } => strike(&mut fx, &mut bolts, &sim, at, focus.0),
            Event::GlassFormed { at, .. } => glass_formed(&mut fx, &sim, at, sheet),
            Event::SunCharged { owner, .. } if owner == local => smallsun::charged(&mut fx),
            Event::SunKindled { from, .. } => smallsun::kindled(&mut fx, &sim, from, focus.0),
            Event::SunBurst { at, radius, .. } => {
                ground_zero = Some(sim.ground(at));
                smallsun::burst(&mut fx, &mut show, &sim, at, radius, focus.0);
            }
            Event::StructurePlaced { id, owner, kind } => {
                let Some(e) = sim.world.entity(id) else { continue };
                let pos = sim.ground(e.pos);
                if owner != local && !visible(&sim, pos) {
                    continue;
                }
                let (w, h) = stats(Kind::Structure(kind)).footprint;
                let under = surface(&sim, pos.x, pos.z);
                for _ in 0..(w * h * 8) {
                    let dir = fx.rng.flat();
                    let at = pos + Vec3::new(dir.x * w as f32 * 0.5, 0.1, dir.z * h as f32 * 0.5);
                    let vel = dir * fx.rng.range(1.0, 3.0) + Vec3::Y * fx.rng.range(0.1, 0.8);
                    fx.puff(at, vel, dust_color(under.ground) * 1.3, 0.65, [0.2, 0.75], 1.4, under.height);
                }
                fx.sound(Sfx::Thud, pos, 1.0);
                fx.jolts.push((pos, 0.25));
            }
            Event::UnitReady { owner, .. } if owner == local => notice(&mut fx, Sfx::UnitReady),
            Event::StructureReady { owner, .. } if owner == local => notice(&mut fx, Sfx::StructureReady),
            Event::GlassDelivered { owner, .. } => {
                // The event has no place, so find who is at the dock.
                let dock = sim.world.entities.iter().find(|e| {
                    e.owner == owner && e.kind == Kind::Unit(UnitKind::Gleaner) && e.activity == Activity::Unloading
                });
                let kiln = sim.world.entities.iter().find(|e| e.owner == owner && e.kind == Kind::Structure(StructureKind::Kiln));
                if let Some(e) = dock.or(kiln) {
                    let pos = sim.smooth_pos(e) + Vec3::Y * 0.8;
                    if visible(&sim, pos) {
                        for _ in 0..28 {
                            let vel = fx.rng.flat() * fx.rng.range(0.3, 1.2) + Vec3::Y * fx.rng.range(1.0, 2.8);
                            let life = fx.rng.range(0.5, 1.1);
                            fx.particles.spawn(Particle {
                                pos,
                                vel,
                                gravity: 3.0,
                                life,
                                size: [0.07, 0.01],
                                color: [rgba(1.0, 5.0, 4.2, 1.0), rgba(0.1, 1.0, 1.0, 0.0)],
                                ..default()
                            });
                        }
                    }
                }
                if owner == local {
                    notice(&mut fx, Sfx::Chime);
                }
            }
            Event::UnderAttack { owner, .. } if owner == local => notice(&mut fx, Sfx::Alarm),
            Event::LowPower { owner } if owner == local => notice(&mut fx, Sfx::LowPower),
            Event::StormRising => notice(&mut fx, Sfx::StormWarning),
            _ => {}
        }
    }
    explode_all(&mut fx, &mut fires, &mut doomed, &sim, dead, ground_zero);
}
