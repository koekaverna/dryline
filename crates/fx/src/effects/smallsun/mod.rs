//! The Small Sun: a missile out of the Crucible and what its burst leaves flying.
//! Models draws the missile and the silo; world draws the lights, the mark, the
//! fireball, the mushroom cloud and the crater. This is the smoke, flame, debris
//! and sound around them.

mod blast;
mod missile;

use bevy::prelude::*;
use dryline_sim::{PlayerId, V2};
use dryline_view::Sim;

use super::{Fx, Sound};
use crate::audio::Sfx;
use crate::lights::Focus;
use crate::particles::Instance;
use crate::particles::render::SunLight;

pub use blast::burst;
pub use missile::kindled;

/// Engine flames and heat streaks, redrawn every frame.
#[derive(Resource, Default)]
pub struct Flames(pub Vec<Instance>);

#[derive(Resource, Default)]
pub struct SunShow {
    flights: Vec<missile::Flight>,
    shocks: Vec<blast::Shock>,
    fragments: Vec<blast::Fragment>,
    fires: Vec<blast::CraterFire>,
    /// The ground still shaking after a burst, 0 to 1.
    tremor: f32,
    /// Seconds until the next crackle of a hot crater.
    crackle: f32,
    /// Seconds of effect time, for flicker.
    clock: f32,
    /// Stands in for the sim's charge where there is no running sim.
    pub preview_charge: Option<f32>,
}

impl SunShow {
    pub fn clear(&mut self) {
        *self = Self { preview_charge: self.preview_charge, ..Self::default() };
    }

    pub fn is_quiet(&self) -> bool {
        self.flights.is_empty() && self.shocks.is_empty() && self.fragments.is_empty() && self.fires.is_empty() && self.tremor == 0.0
    }
}

/// Announcement heard by everyone who it is meant for, wherever they look.
fn announce(fx: &mut Fx, sfx: Sfx) {
    fx.sounds.push(Sound { sfx, pos: None, gain: 1.0, delay: 0.0, through_fog: true });
}

pub fn charged(fx: &mut Fx) {
    announce(fx, Sfx::SunCharged);
}

/// The way smoke drifts: with the storm, or on a light breeze.
fn breeze(sim: &Sim) -> Vec3 {
    sim.world.storm.map_or(Vec3::new(0.45, 0.0, 0.16), |s| Vec3::new(s.velocity.x, 0.0, s.velocity.y) * 0.6)
}

fn owner_powered(sim: &Sim, owner: PlayerId) -> bool {
    sim.world.players.get(owner.0 as usize).is_none_or(|p| p.power_used <= p.power_made)
}

fn flat(v: V2, y: f32) -> Vec3 {
    Vec3::new(v.x, y, v.y)
}

#[allow(clippy::too_many_arguments)]
pub fn run(
    mut fx: ResMut<Fx>,
    mut show: ResMut<SunShow>,
    mut flames: ResMut<Flames>,
    sim: Res<Sim>,
    focus: Res<Focus>,
    light: Res<SunLight>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    // Paused: the last frame's flames stay as they are.
    if dt == 0.0 {
        return;
    }
    flames.0.clear();
    let show = show.as_mut();
    show.clock += dt;
    let sunward = light.direction.truncate().with_y(0.0).normalize_or(Vec3::X);
    missile::silos(&mut fx, show.preview_charge, &sim, dt);
    missile::flights(&mut fx, &mut show.flights, &mut flames.0, &sim, focus.0, sunward, show.clock, dt);
    blast::run(&mut fx, show, &mut flames.0, &sim, focus.0, dt);
}
