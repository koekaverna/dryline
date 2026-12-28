//! All sound is synthesised here; there are no audio files.

pub mod bank;
pub mod mixer;
mod music;
pub mod synth;
mod wind;

use std::collections::HashMap;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use dryline_sim::sun::FALL;
use dryline_view::{MainCamera, Sim};

pub use bank::Sfx;
use bank::Bank;
use mixer::{Bus, Levels, Mixer, Play};
use synth::Noise;

use crate::effects::{Fx, visible};
use crate::effects::storm::Tempest;
use crate::lights::Focus;

/// Seconds of near silence before a Small Sun bursts.
const BREATH: f32 = 0.3;

/// Player-facing volume controls, 0 to 1.
#[derive(Resource, Clone, Copy, Debug)]
pub struct AudioSettings {
    pub master: f32,
    pub sfx: f32,
    pub music: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        let l = Levels::default();
        Self { master: l.master, sfx: l.sfx, music: l.music }
    }
}

#[derive(Resource)]
pub(crate) struct Audio {
    bank: Bank,
    pub(crate) bus: Bus,
    rng: Noise,
    /// When each announcement last played.
    said: HashMap<Sfx, f32>,
}

/// The open device. Not `Send` on every platform.
#[derive(Default)]
pub(crate) struct Device {
    sink: Option<rodio::MixerDeviceSink>,
    pub(crate) tried: bool,
}

/// Silences everything left over from a finished match.
#[derive(SystemParam)]
pub(crate) struct AudioReset<'w> {
    audio: ResMut<'w, Audio>,
}

impl AudioReset<'_> {
    pub fn run(&mut self) {
        self.audio.said.clear();
        if let Ok(mut inbox) = self.audio.bus.lock() {
            inbox.plays.clear();
            inbox.reset = true;
        }
    }
}

pub struct FxAudioPlugin;

impl Plugin for FxAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AudioSettings>()
            .insert_resource(Audio {
                bank: Bank::generate(),
                bus: Bus::default(),
                rng: Noise::new(99),
                said: HashMap::new(),
            })
            .init_non_send::<Device>()
            .add_systems(Update, open_device)
            .add_systems(PostUpdate, play.run_if(resource_exists::<Sim>));
    }
}

/// Browsers only let audio start after the player has clicked or pressed a key,
/// so there the device is opened on the first input.
fn open_device(
    mut device: NonSendMut<Device>,
    audio: Res<Audio>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    touches: Option<Res<Touches>>,
) {
    if device.tried {
        return;
    }
    let gesture = !cfg!(target_arch = "wasm32")
        || keys.is_some_and(|k| k.get_just_released().next().is_some())
        || mouse.is_some_and(|m| m.get_just_released().next().is_some())
        || touches.is_some_and(|t| t.iter_just_released().next().is_some());
    if !gesture {
        return;
    }
    device.tried = true;
    // Unattended captures run beside whoever is using the computer.
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("DRYLINE_MUTE").is_some() {
        return;
    }
    match rodio::DeviceSinkBuilder::open_default_sink() {
        Ok(mut sink) => {
            sink.log_on_drop(false);
            // Anything queued while waiting is stale.
            if let Ok(mut inbox) = audio.bus.lock() {
                inbox.plays.clear();
            }
            sink.mixer().add(Mixer::new(audio.bus.clone()));
            device.sink = Some(sink);
        }
        Err(e) => warn!("no audio output: {e}"),
    }
}

#[allow(clippy::too_many_arguments)]
fn play(
    mut audio: ResMut<Audio>,
    mut fx: ResMut<Fx>,
    settings: Res<AudioSettings>,
    focus: Res<Focus>,
    tempest: Res<Tempest>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    sim: Res<Sim>,
    time: Res<Time<Real>>,
    clock: Option<Res<Time<Virtual>>>,
) {
    let right = camera.iter().next().map_or(Vec3::X, |t| *t.right());
    let centre = focus.0;
    let now = time.elapsed_secs();
    let mut plays = Vec::new();
    for s in fx.sounds.drain(..) {
        if s.sfx.is_notice() {
            let gap = if s.sfx == Sfx::Chime { 1.5 } else { 4.0 };
            if audio.said.get(&s.sfx).is_some_and(|t| now - t < gap) {
                continue;
            }
            audio.said.insert(s.sfx, now);
        }
        if !s.through_fog && s.pos.is_some_and(|p| !visible(&sim, p)) {
            continue;
        }
        let (mut gain, mut pan) = (s.gain, 0.0);
        if let (Some(pos), Some(centre)) = (s.pos, centre) {
            let off = pos - centre;
            gain /= 1.0 + (off.length() / 13.0).powi(2);
            pan = (off.dot(right) / 16.0).clamp(-0.8, 0.8);
        }
        if gain < 0.04 {
            continue;
        }
        let roll = (audio.rng.unit() * 1000.0) as u32;
        let rate = if s.sfx.steady() { 1.0 } else { audio.rng.range(0.94, 1.06) };
        plays.push(Play {
            clip: audio.bank.take(s.sfx, roll),
            sfx: s.sfx,
            left: gain * (1.0 - pan).min(1.0),
            right: gain * (1.0 + pan).min(1.0),
            delay: s.delay,
            rate,
        });
    }
    // How far along the nearest burst is, and the breath held just before it.
    // The mix only makes room once the missile is on its way down.
    let falling = sim.world.suns.iter().map(|s| ((s.fall - 0.66) / 0.25).clamp(0.0, 1.0)).fold(0.0_f32, f32::max);
    let hush = if sim.world.suns.iter().any(|s| (1.0 - s.fall) * FALL < BREATH) { 1.0 } else { 0.0 };
    let bus = audio.bus.clone();
    if let Ok(mut inbox) = bus.lock() {
        inbox.plays.append(&mut plays);
        // Without a device nothing drains the queue.
        let excess = inbox.plays.len().saturating_sub(64);
        inbox.plays.drain(..excess);
        inbox.paused = clock.is_some_and(|c| c.is_paused());
        inbox.levels = Levels {
            master: settings.master,
            sfx: settings.sfx,
            music: settings.music,
            tension: (fx.heat * 0.8).min(1.0),
            near: tempest.near,
            inside: tempest.inside,
            falling,
            hush,
        };
    }
}
