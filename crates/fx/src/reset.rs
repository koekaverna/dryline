//! Forgets everything bound to the previous match.

use bevy::prelude::*;
use dryline_view::MatchStarted;

use crate::{CameraShake, SunShow, Tempest};
use crate::effects::smallsun::Flames;
use crate::audio::AudioReset;
use crate::effects::Fx;
use crate::effects::ambient::Tracks;
use crate::effects::explosions::{Doomed, Fires};
use crate::effects::lightning::{BoltInstances, Bolts};
use crate::effects::weapons::{Projectiles, Streaks};
use crate::lights::{FlashLight, put_out};
use crate::particles::render::FrameInstances;

#[allow(clippy::too_many_arguments)]
pub fn on_match_start(
    mut started: MessageReader<MatchStarted>,
    mut fx: ResMut<Fx>,
    mut shots: ResMut<Projectiles>,
    mut streaks: ResMut<Streaks>,
    mut fires: ResMut<Fires>,
    mut bolts: ResMut<Bolts>,
    mut bolt_instances: ResMut<BoltInstances>,
    mut tracks: ResMut<Tracks>,
    mut frame: ResMut<FrameInstances>,
    mut shake: ResMut<CameraShake>,
    mut audio: AudioReset,
    mut tempest: ResMut<Tempest>,
    mut doomed: ResMut<Doomed>,
    mut show: ResMut<SunShow>,
    mut flames: ResMut<Flames>,
    mut lights: Query<(&mut FlashLight, &mut PointLight, &mut Visibility)>,
) {
    if started.read().count() == 0 {
        return;
    }
    // Scorch marks, smoke and cooling glass are all particles.
    fx.particles.live.clear();
    fx.flashes.clear();
    fx.sounds.clear();
    fx.jolts.clear();
    fx.quake = 0.0;
    doomed.0.clear();
    show.clear();
    flames.0.clear();
    fx.heat = 0.0;
    shots.0.clear();
    streaks.0.clear();
    fires.0.clear();
    bolts.0.clear();
    bolt_instances.0.clear();
    tracks.0.clear();
    frame.0.clear();
    shake.0 = 0.0;
    audio.run();
    *tempest = Tempest::default();
    for (mut state, mut light, mut shown) in &mut lights {
        put_out(&mut state, &mut light, &mut shown);
    }
}
