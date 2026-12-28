//! The Small Sun as the player sees it: the light of its missile, the target
//! mark, the burst and its mushroom cloud, and the craters left in the ground.
//! Without a sun or a fresh burst nothing here is drawn or lit.

mod pass;

use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use dryline_sim::sun::{COOLING, CORE, RADIUS};
use dryline_sim::{Crater, Event};
use dryline_view::{MainCamera, MatchStarted, Quality, Sim, SimEvent};

use crate::mushroom::{self, Mushroom};
use crate::material::{CRATERS, Craters, SandMaterial};
use crate::scene::Ground;
use crate::sky::SUN;
use crate::storm::{self, Mood};

/// One per side.
const SUNS: usize = 2;
/// Lumens of the engine while the missile lifts and while it comes down, of the
/// flash and fireball, and of the glowing cloud after them.
const LAUNCH_LIGHT: f32 = 7.0e6;
const FALL_LIGHT: f32 = 5.0e6;
const BURST_LIGHT: f32 = 26.0e6;
const GLOW_LIGHT: f32 = 9.0e6;
/// Reach of these lights in tiles. Everything within it is drawn six times over for
/// the shadows, so it is no more than the screen shows.
const SHINE: f32 = 27.0;

pub struct SmallSunPlugin;

impl Plugin for SmallSunPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(pass::SunPassPlugin)
            .init_resource::<Bursts>()
            .add_systems(Startup, spawn_lights)
            .add_systems(
                Update,
                (update, scar).after(crate::scene::rebuild).before(crate::storm::Daylight),
            );
    }
}

/// Clouds still in the air.
#[derive(Resource, Default)]
struct Bursts(Vec<Burst>);

struct Burst {
    at: Vec3,
    age: f32,
    /// The cloud's axis, fixed when it bursts so that turning the camera does
    /// not swing it.
    axis: Vec3,
}

#[derive(Component)]
struct SunLight(usize);

#[derive(Clone, Copy, ShaderType, Debug, Default)]
struct Cloud {
    /// xyz: foot on the crater, w: age in seconds.
    foot: Vec4,
    /// xyz: axis, w: opacity per tile.
    axis: Vec4,
    /// Height, radius and cross-section of the rolling ring, heat.
    cap: Vec4,
    /// Stem radius and how far it is drawn up, surge reach and height.
    stem: Vec4,
}

/// The frame's numbers for the sun shaders, carried on the camera.
#[derive(Component, Clone, Copy, ShaderType, ExtractComponent, Debug, Default)]
#[extract_app(RenderApp)]
pub struct SunFx {
    /// x, z of the target and how far the fall is.
    marks: [Vec4; SUNS],
    /// x, z and seconds since the burst.
    shocks: [Vec4; SUNS],
    /// Nearest first.
    clouds: [Cloud; SUNS],
    /// The storm's x, z, radius and height; no radius, no storm.
    storm: Vec4,
    light: Vec4,
    /// Core radius, damage radius, flash, time.
    reach: Vec4,
    /// Marks, shocks, clouds.
    count: UVec4,
    /// March steps, shadow steps.
    steps: UVec4,
}

impl SunFx {
    fn active(&self) -> bool {
        self.count != UVec4::ZERO || self.reach.z > 0.0
    }
}

fn spawn_lights(mut commands: Commands) {
    for i in 0..SUNS {
        commands.spawn((SunLight(i), PointLight { intensity: 0.0, range: SHINE, ..default() }, Visibility::Hidden));
    }
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn update(
    mut commands: Commands,
    sim: Res<Sim>,
    time: Res<Time>,
    quality: Res<Quality>,
    mut started: MessageReader<MatchStarted>,
    mut events: MessageReader<SimEvent>,
    mut bursts: ResMut<Bursts>,
    mut mood: ResMut<Mood>,
    mut cameras: Query<(Entity, &Transform, Option<&mut SunFx>), With<MainCamera>>,
    mut lights: Query<(&SunLight, &mut PointLight, &mut Transform, &mut Visibility), Without<MainCamera>>,
) {
    let dt = time.delta_secs();
    for burst in &mut bursts.0 {
        burst.age += dt;
    }
    bursts.0.retain(|b| b.age < mushroom::LIFE);
    if started.read().count() > 0 {
        bursts.0.clear();
        events.clear();
    }
    let Ok((entity, camera, fx)) = cameras.single_mut() else { return };
    let eye = camera.translation;
    let forward = *camera.forward();
    for SimEvent(event) in events.read() {
        if let Event::SunBurst { at, .. } = *event {
            let away = forward.with_y(0.0).normalize_or(Vec3::NEG_Z);
            let lean = mushroom::LEAN.to_radians();
            bursts.0.push(Burst { at: sim.ground(at), age: 0.0, axis: Vec3::Y * lean.cos() + away * lean.sin() });
        }
    }
    let excess = bursts.0.len().saturating_sub(SUNS);
    bursts.0.drain(..excess);
    let focus = eye + forward * (eye.y / (-forward.y).max(0.05)).min(200.0);
    // How much something over `p` matters to what is on screen.
    let near = |p: Vec3| smooth(60.0, 18.0, focus.xz().distance(p.xz()));

    let clock = time.elapsed_secs_wrapped();
    let mut next = SunFx {
        light: SUN.normalize().extend(0.0),
        reach: Vec4::new(CORE, RADIUS, 0.0, clock),
        steps: match *quality {
            Quality::High => UVec4::new(72, 4, 0, 0),
            Quality::Medium => UVec4::new(48, 3, 0, 0),
            Quality::Low => UVec4::new(32, 2, 0, 0),
        },
        ..default()
    };
    if let Some(s) = sim.world.storm.filter(|s| s.intensity > 0.05) {
        next.storm = Vec4::new(s.center.x, s.center.y, s.radius, storm::height(s.radius, s.intensity));
    }
    // Position, lumens and colour of each light.
    let mut shine: Vec<(Vec3, f32, Vec3)> = Vec::new();
    let mut glare: f32 = 0.0;

    for (i, sun) in sim.world.suns.iter().take(SUNS).enumerate() {
        let (to, fall) = sim.sun_moment(sun);
        next.marks[i] = Vec4::new(to.x, to.z, fall, 0.0);
        next.count.x += 1;
        if let Some(missile) = sim.missile(sun) {
            let flicker = 0.9 + 0.1 * (clock * 37.0).sin() * (clock * 23.0).sin();
            let lumens = if missile.rising { LAUNCH_LIGHT } else { FALL_LIGHT };
            // Behind the nozzle, but never on the ground, which would burn white.
            let at = missile.tail - missile.nose * 0.8;
            let at = at.with_y(at.y.max(sim.ground(sun.from).y + 1.6));
            shine.push((at, lumens * missile.thrust * flicker, Vec3::new(1.0, 0.55, 0.22)));
        }
    }

    let mut flash: f32 = 0.0;
    let mut clouds: Vec<(f32, Cloud)> = Vec::new();
    for (i, burst) in bursts.0.iter().enumerate() {
        let (age, at) = (burst.age, burst.at);
        // One pulse: up in a twentieth of a second, then only down.
        flash = flash.max(smooth(0.0, 0.05, age) * (-(age - 0.05).max(0.0) / 0.16).exp() * (0.35 + 0.65 * near(at)));
        next.shocks[i] = Vec4::new(at.x, at.z, age, 0.0);
        next.count.y += 1;
        let m = Mushroom::at(age);
        let cloud = Cloud {
            foot: at.extend(age),
            axis: burst.axis.extend(m.density),
            cap: Vec4::new(m.cap, m.ring, m.tube, m.heat),
            stem: Vec4::new(m.stem, m.drawn, m.surge, m.surge_height),
        };
        clouds.push((eye.distance_squared(at), cloud));
        // The fireball, then the cloud it leaves glowing.
        let fire = BURST_LIGHT * (-age * 1.8).exp();
        let glow = GLOW_LIGHT * m.heat.min(1.0) * smooth(0.2, 1.0, age);
        let lumens = (fire + glow) * smooth(0.0, 0.06, age);
        if lumens > 1.0e4 {
            let warm = smooth(0.2, 1.0, m.heat);
            let colour = Vec3::new(1.0, 0.22 + 0.4 * warm, 0.05 + 0.2 * warm);
            shine.push((at + burst.axis * m.cap + Vec3::Y * 1.5, lumens, colour));
        }
        glare = glare.max(near(at) * 0.45 * smooth(6.0, 0.5, age));
    }
    clouds.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (i, (_, cloud)) in clouds.into_iter().enumerate() {
        next.clouds[i] = cloud;
        next.count.z += 1;
    }
    next.reach.z = if flash > 0.004 { flash } else { 0.0 };
    mood.1 += (glare - mood.1) * (1.0 - (-dt * 4.0).exp());

    // The brightest two lights.
    shine.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (slot, mut light, mut transform, mut visibility) in &mut lights {
        match shine.get(slot.0) {
            Some(&(at, lumens, color)) if lumens > 0.0 => {
                transform.translation = at;
                light.intensity = lumens;
                light.color = LinearRgba::from_vec3(color).into();
                light.shadow_maps_enabled = slot.0 == 0 && *quality != Quality::Low && near(at) > 0.1;
                *visibility = Visibility::Visible;
            }
            _ => *visibility = Visibility::Hidden,
        }
    }
    match fx {
        Some(mut fx) => *fx = next,
        None if next.active() => {
            commands.entity(entity).insert(next);
        }
        None => {}
    }
}

/// Hands the craters to the ground material. A change of the material costs a slow
/// frame, so it is told once when each will be cold and the shader does the cooling.
fn scar(sim: Res<Sim>, time: Res<Time>, ground: Option<Res<Ground>>, mut sands: ResMut<Assets<SandMaterial>>) {
    let Some(ground) = ground else { return };
    let craters = &sim.world.craters;
    let newest = &craters[craters.len().saturating_sub(CRATERS)..];
    let Some(shown) = sands.get(&ground.0).map(|m| m.extension.craters) else { return };
    if let Some(next) = cooling(newest, &shown, time.elapsed_secs_wrapped())
        && let Some(mut material) = sands.get_mut(&ground.0)
    {
        material.extension.craters = next;
    }
}

/// The craters as the shader needs them, or `None` while it already shows them right.
fn cooling(craters: &[Crater], shown: &Craters, now: f32) -> Option<Craters> {
    let right = |(slot, c): (&Vec4, &Crater)| {
        let heat = ((slot.w - now) / COOLING).clamp(0.0, 1.0);
        slot.truncate() == Vec3::new(c.at.x, c.at.y, c.radius) && (heat - c.heat).abs() < 0.03
    };
    if shown.count.x as usize == craters.len() && shown.list.iter().zip(craters).all(right) {
        return None;
    }
    let mut next = Craters { count: UVec4::new(craters.len() as u32, COOLING as u32, 0, 0), ..default() };
    for (slot, c) in next.list.iter_mut().zip(craters) {
        *slot = Vec4::new(c.at.x, c.at.y, c.radius, if c.heat > 0.0 { now + c.heat * COOLING } else { -COOLING });
    }
    Some(next)
}

#[cfg(test)]
mod tests;
