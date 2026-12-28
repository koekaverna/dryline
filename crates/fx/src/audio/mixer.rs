//! One endless stereo stream that mixes everything, so voices can be capped and
//! the sum limited. It can also be run offline for measurement.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::{ChannelCount, SampleRate, Source};

use super::bank::Sfx;
use super::music::Music;
use super::wind::Wind;
use super::synth::{RATE, RATE_F};

pub const VOICES: usize = 28;
const BLOCK: usize = 256;
/// The limiter holds the mix under this.
const CEILING: f32 = 0.89;

#[derive(Clone)]
pub struct Play {
    pub clip: Arc<[f32]>,
    pub sfx: Sfx,
    pub left: f32,
    pub right: f32,
    pub delay: f32,
    pub rate: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Levels {
    pub master: f32,
    pub sfx: f32,
    pub music: f32,
    /// Combat heat, 0 to 1.
    pub tension: f32,
    /// How close the storm front is, 0 to 1.
    pub near: f32,
    /// How deep inside the storm the listener is, 0 to 1.
    pub inside: f32,
    /// A Small Sun on its way down, 0 none to 1 about to land.
    pub falling: f32,
    /// 1 during the breath before a burst.
    pub hush: f32,
}

impl Default for Levels {
    fn default() -> Self {
        Self { master: 0.9, sfx: 1.0, music: 0.9, tension: 0.0, near: 0.0, inside: 0.0, falling: 0.0, hush: 0.0 }
    }
}

#[derive(Default)]
pub struct Inbox {
    pub plays: Vec<Play>,
    pub levels: Levels,
    /// The game is paused: hold the effects and pull the loops down.
    pub paused: bool,
    /// Drop every voice and calm the loops at once; cleared once applied.
    pub reset: bool,
}

pub type Bus = Arc<Mutex<Inbox>>;

struct Voice {
    play: Play,
    at: f32,
    wait: usize,
}

impl Voice {
    fn loudness(&self) -> f32 {
        let remaining = 1.0 - self.at / self.play.clip.len() as f32;
        self.play.left.max(self.play.right) * remaining * self.play.sfx.rank()
    }
}

pub struct Mixer {
    bus: Bus,
    voices: Vec<Voice>,
    music: Music,
    wind: Wind,
    levels: Levels,
    tension: f32,
    near: f32,
    inside: f32,
    /// How hard the latest thunder is pushing everything else down.
    duck: f32,
    falling: f32,
    hush: f32,
    /// Ears still ringing from a burst, 1 fading to 0.
    shock: f32,
    /// Low-pass state of the muffled battle.
    muffled: [f32; 2],
    paused: bool,
    /// 1 while the game runs, fading to 0 when paused.
    running: f32,
    gain: f32,
    block: [f32; BLOCK * 2],
    at: usize,
}

impl Mixer {
    pub fn new(bus: Bus) -> Self {
        Self {
            bus,
            voices: Vec::with_capacity(VOICES),
            music: Music::new(0xD21),
            wind: Wind::new(7),
            levels: Levels::default(),
            tension: 0.0,
            near: 0.0,
            inside: 0.0,
            duck: 0.0,
            falling: 0.0,
            hush: 0.0,
            shock: 0.0,
            muffled: [0.0; 2],
            paused: false,
            running: 1.0,
            gain: 1.0,
            block: [0.0; BLOCK * 2],
            at: BLOCK * 2,
        }
    }

    pub fn voice_count(&self) -> usize {
        self.voices.len()
    }

    fn start(&mut self, play: Play) {
        let wait = (play.delay * RATE_F) as usize;
        let voice = Voice { play, at: 0.0, wait };
        let loud = voice.loudness();
        let same: Vec<usize> = (0..self.voices.len()).filter(|&i| self.voices[i].play.sfx == voice.play.sfx).collect();
        let victim = if same.len() >= voice.play.sfx.max_voices() {
            same.into_iter().min_by(|&a, &b| self.voices[a].loudness().total_cmp(&self.voices[b].loudness()))
        } else if self.voices.len() >= VOICES {
            (0..self.voices.len()).min_by(|&a, &b| self.voices[a].loudness().total_cmp(&self.voices[b].loudness()))
        } else {
            self.voices.push(voice);
            return;
        };
        // A full house only gives way to something louder.
        if let Some(i) = victim
            && self.voices[i].loudness() <= loud
        {
            self.voices[i] = voice;
        }
    }

    fn render(&mut self) {
        // Never wait inside the audio callback.
        let bus = self.bus.clone();
        if let Ok(mut inbox) = bus.try_lock() {
            self.levels = inbox.levels;
            self.paused = inbox.paused;
            if std::mem::take(&mut inbox.reset) {
                self.voices.clear();
                self.tension = 0.0;
                self.near = 0.0;
                self.inside = 0.0;
                self.duck = 0.0;
                self.falling = 0.0;
                self.hush = 0.0;
                self.shock = 0.0;
            }
            for play in std::mem::take(&mut inbox.plays) {
                self.start(play);
            }
        }
        let dt = BLOCK as f32 / RATE_F;
        let target = self.levels.tension.clamp(0.0, 1.0);
        // Quick to rise, slow to settle.
        let speed = if target > self.tension { 0.8 } else { 0.2 };
        if !self.paused {
            self.tension += (target - self.tension) * speed * dt;
            // Weather swells quickly and lingers on the way out.
            let ease = |now: &mut f32, to: f32, rise: f32, fall: f32| {
                let speed = if to > *now { rise } else { fall };
                *now += (to.clamp(0.0, 1.0) - *now) * speed * dt;
            };
            ease(&mut self.near, self.levels.near, 0.5, 0.15);
            ease(&mut self.inside, self.levels.inside, 1.0, 0.5);
            ease(&mut self.falling, self.levels.falling, 4.0, 3.0);
        }
        // About a tenth of a second either way, so pausing does not click.
        let step = 1.0 / (0.1 * RATE_F);

        let mut peak = 0.0_f32;
        // One-pole low-pass at about 900 Hz.
        let smooth = 0.12;
        let score = self.near.powf(1.3).max(self.inside);
        for frame in 0..BLOCK {
            self.running = (self.running + if self.paused { -step } else { step }).clamp(0.0, 1.0);
            let run = self.running;
            // A fully paused voice neither advances nor counts down its delay.
            let held = run <= 0.0;
            // Battle sounds, those that must stay clear, and the burst, which
            // nothing holds down.
            let (mut world, mut clear, mut burst) = ([0.0_f32; 2], [0.0_f32; 2], [0.0_f32; 2]);
            for v in self.voices.iter_mut().filter(|_| !held) {
                if v.wait > 0 {
                    v.wait -= 1;
                    continue;
                }
                let i = v.at as usize;
                let Some(&a) = v.play.clip.get(i) else { continue };
                if v.at == 0.0 {
                    let hit = v.play.sfx.ducks() * v.play.left.max(v.play.right).min(1.0);
                    self.duck = self.duck.max(hit);
                    if v.play.sfx == Sfx::SunBurst {
                        self.shock = 1.0;
                    }
                }
                let b = v.play.clip.get(i + 1).copied().unwrap_or(0.0);
                let s = a + (b - a) * v.at.fract();
                let bus = match v.play.sfx {
                    Sfx::SunBurst => &mut burst,
                    sfx if sfx.cuts_through() => &mut clear,
                    _ => &mut world,
                };
                bus[0] += s * v.play.left;
                bus[1] += s * v.play.right;
                v.at += v.play.rate;
            }
            // Quick to fall silent, instant to let go.
            let (to, speed) = (self.levels.hush, if self.levels.hush > self.hush { 0.06 } else { 0.01 });
            self.hush += (to - self.hush) / (speed * RATE_F);
            let breath = 1.0 - 0.93 * self.hush;
            let shock = (self.shock * 1.6).min(1.0);
            self.shock *= 1.0 - 1.0 / (2.2 * RATE_F);
            let muffle = self.inside.max(shock);
            // Flying sand, or ringing ears, swallow the top end of everything out there.
            for (s, low) in world.iter_mut().zip(&mut self.muffled) {
                *low += smooth * (*s - *low);
                *s += (*low - *s) * muffle;
                *s *= (1.0 - 0.25 * muffle) * (1.0 - 0.4 * self.falling);
            }
            let under = 1.0 - 0.55 * self.duck;
            self.duck *= 1.0 - 1.0 / (0.9 * RATE_F);
            let (ml, mr) = self.music.frame(self.tension * run, score);
            let (wl, wr) = self.wind.frame(self.near, self.inside);
            let k = &self.levels;
            // Paused: effects stop, the calm score and the wind carry on quietly.
            let (fx, music, wind) = (k.sfx * 0.75 * run, k.music * (0.5 + 0.5 * run), k.sfx * (0.25 + 0.75 * run));
            let music = music * (1.0 - 0.65 * self.falling) * (1.0 - 0.7 * shock);
            let wind = wind * (1.0 - 0.45 * self.falling) * (1.0 - 0.7 * shock);
            let l = ((world[0] * under + clear[0]) * fx + (ml * music + wl * wind) * under) * breath + burst[0] * fx;
            let r = ((world[1] * under + clear[1]) * fx + (mr * music + wr * wind) * under) * breath + burst[1] * fx;
            let (l, r) = (l * k.master, r * k.master);
            peak = peak.max(l.abs()).max(r.abs());
            self.block[frame * 2] = l;
            self.block[frame * 2 + 1] = r;
        }
        self.voices.retain(|v| (v.at as usize) < v.play.clip.len());

        // Duck at once when the block would clip, recover over half a second.
        let allowed = if peak > CEILING { CEILING / peak } else { 1.0 };
        let next = if allowed < self.gain { allowed } else { self.gain + (allowed - self.gain) * dt * 3.0 };
        for (i, s) in self.block.iter_mut().enumerate() {
            let k = ((i / 2) as f32 / 48.0).min(1.0);
            let gain = self.gain + (next - self.gain) * k;
            *s = soft_clip(*s * gain);
        }
        self.gain = next;
        self.at = 0;
    }
}

/// Transparent below the ceiling, never reaches full scale.
fn soft_clip(x: f32) -> f32 {
    let knee = 0.8;
    let a = x.abs();
    if a <= knee { x } else { x.signum() * (knee + 0.17 * ((a - knee) / 0.17).tanh()) }
}

impl Iterator for Mixer {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at >= self.block.len() {
            self.render();
        }
        let s = self.block[self.at];
        self.at += 1;
        Some(s)
    }
}

impl Source for Mixer {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).expect("two is not zero")
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).expect("the rate is not zero")
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::bank::Bank;

    #[test]
    fn a_pile_up_never_clips_and_voices_stay_capped() {
        let bank = Bank::generate();
        let bus = Bus::default();
        let mut mixer = Mixer::new(bus.clone());
        {
            let mut inbox = bus.lock().unwrap();
            inbox.levels.tension = 1.0;
            inbox.levels.near = 1.0;
            inbox.levels.inside = 1.0;
            for i in 0..200 {
                let sfx = Sfx::ALL[i % Sfx::ALL.len()];
                inbox.plays.push(Play { clip: bank.take(sfx, i as u32), sfx, left: 1.0, right: 1.0, delay: 0.0, rate: 1.0 });
            }
        }
        let peak = (&mut mixer).take(RATE as usize * 4).fold(0.0_f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.5 && peak < 0.98, "peak {peak}");
        assert!(mixer.voice_count() <= VOICES);
    }

    fn play(bank: &Bank, sfx: Sfx) -> Play {
        Play { clip: bank.take(sfx, 0), sfx, left: 1.0, right: 1.0, delay: 0.0, rate: 1.0 }
    }

    #[test]
    fn pause_holds_effects_and_reset_drops_them() {
        let bank = Bank::generate();
        let bus = Bus::default();
        let mut mixer = Mixer::new(bus.clone());
        bus.lock().unwrap().plays.push(play(&bank, Sfx::Thunder));
        (&mut mixer).take(RATE as usize).count();
        bus.lock().unwrap().paused = true;
        (&mut mixer).take(RATE as usize).count();
        let at = mixer.voices[0].at;
        // Far longer than the clip: it must still be waiting where it stopped.
        (&mut mixer).take(RATE as usize * 12).count();
        assert_eq!(mixer.voices[0].at, at);
        {
            let mut inbox = bus.lock().unwrap();
            inbox.paused = false;
            inbox.reset = true;
        }
        (&mut mixer).take(BLOCK * 2).count();
        assert_eq!(mixer.voice_count(), 0);
        assert!(mixer.tension < 0.01 && mixer.near < 0.01 && mixer.inside < 0.01);
    }

    #[test]
    fn thunder_ducks_the_rest_and_the_storm_muffles_the_battle() {
        let bank = Bank::generate();
        // What one sound adds to the mix, as (top end energy, duck).
        let added = |inside: f32, sfx: Sfx| {
            let run = |with: bool| {
                let bus = Bus::default();
                let mut mixer = Mixer::new(bus.clone());
                bus.lock().unwrap().levels.inside = inside;
                // Let the weather settle first.
                (&mut mixer).take(RATE as usize * 12).count();
                if with {
                    bus.lock().unwrap().plays.push(play(&bank, sfx));
                }
                let out: Vec<f32> = (&mut mixer).take(RATE as usize / 4).step_by(2).collect();
                (out, mixer.duck)
            };
            let ((with, duck), (without, _)) = (run(true), run(false));
            let only: Vec<f32> = with.iter().zip(&without).map(|(a, b)| a - b).collect();
            (only.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>(), duck)
        };
        let (open, buried) = (added(0.0, Sfx::Tracer).0, added(1.0, Sfx::Tracer).0);
        assert!(buried < open * 0.3, "{buried} {open}");
        let (open, buried) = (added(0.0, Sfx::Alarm).0, added(1.0, Sfx::Alarm).0);
        assert!(buried > open * 0.8, "{buried} {open}");
        assert!(added(0.0, Sfx::Tracer).1 == 0.0 && added(0.0, Sfx::Crack).1 > 0.5);
    }

    #[test]
    fn a_breath_is_held_before_the_burst_and_the_burst_is_not_held() {
        let bank = Bank::generate();
        let level = |hush: f32, sfx: Sfx| {
            let bus = Bus::default();
            let mut mixer = Mixer::new(bus.clone());
            {
                let mut inbox = bus.lock().unwrap();
                inbox.levels.hush = hush;
                inbox.plays.push(play(&bank, sfx));
            }
            (&mut mixer).take(RATE as usize).count();
            (&mut mixer).take(RATE as usize).map(f32::abs).fold(0.0, f32::max)
        };
        assert!(level(1.0, Sfx::Cannon) < 0.03);
        assert!(level(1.0, Sfx::SunBurst) > 0.3);
    }

    #[test]
    fn every_sound_is_finite_audible_and_ends_quietly() {
        for sfx in Sfx::ALL {
            let clip = crate::audio::bank::make(sfx, 0);
            assert!(clip.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "{sfx:?}");
            let rms = (clip.iter().map(|s| s * s).sum::<f32>() / clip.len() as f32).sqrt();
            assert!(rms > 0.01, "{sfx:?} rms {rms}");
            assert!(clip.last().unwrap().abs() < 1e-3, "{sfx:?}");
        }
    }
}
