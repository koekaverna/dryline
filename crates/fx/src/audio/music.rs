//! A generative score: a slow drone with glassy notes, and a lopsided seven-beat
//! pulse that fades in when there is fighting. Nothing is written down.

use std::f32::consts::TAU;

use super::synth::{Filter, Noise, RATE, RATE_F, env, glide};

/// Sixteenth notes of the combat pulse, in samples (102 bpm).
const STEP: usize = (RATE as usize * 60) / (102 * 4);
const BAR: usize = 14;
const CHORD_SECONDS: f32 = 11.0;
/// Level of the quiet score.
const CALM: f32 = 1.75;

/// Open voicings around D.
const CHORDS: [[f32; 3]; 5] = [
    [146.8, 220.0, 329.6],
    [116.5, 174.6, 261.6],
    [98.0, 146.8, 220.0],
    [130.8, 196.0, 293.7],
    [87.3, 174.6, 233.1],
];
const SPARKLE: [f32; 7] = [587.3, 659.3, 698.5, 880.0, 1046.5, 1174.7, 1318.5];

fn sine(phase: &mut f32, hz: f32) -> f32 {
    *phase = (*phase + hz / RATE_F).fract();
    (*phase * TAU).sin()
}

#[derive(Default, Clone, Copy)]
struct Glass {
    pitch: f32,
    age: f32,
    pan: f32,
    phase: [f32; 2],
}

pub struct Music {
    rng: Noise,
    time: u64,
    drone: [f32; 4],
    chord: usize,
    previous: usize,
    chord_at: u64,
    pad: [[f32; 3]; 2],
    glass: [Glass; 4],
    next_glass: u64,
    echo: Vec<[f32; 2]>,
    echo_at: usize,
    pattern: [u8; BAR],
    drum_phase: f32,
    bass_phase: f32,
    bass_hz: f32,
    tick: Filter,
    bass: Filter,
    /// The storm layer: bowed strings of its own, a slow pulse and a shimmer.
    bow: [f32; 5],
    bowed: [Filter; 2],
    pulse: f32,
    pulse_phase: f32,
    shimmer: [f32; 3],
}

/// Bits of a pattern step.
const DRUM: u8 = 1;
const TICK: u8 = 2;
const BASS: u8 = 4;

impl Music {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Noise::new(seed),
            time: 0,
            drone: [0.0; 4],
            chord: 0,
            previous: 0,
            chord_at: 0,
            pad: [[0.0; 3]; 2],
            glass: [Glass { age: 100.0, ..Glass::default() }; 4],
            next_glass: u64::from(RATE) * 3,
            echo: vec![[0.0; 2]; RATE as usize * 41 / 100],
            echo_at: 0,
            pattern: [0; BAR],
            drum_phase: 0.0,
            bass_phase: 0.0,
            bass_hz: 73.4,
            tick: Filter::default(),
            bass: Filter::default(),
            bow: [0.0; 5],
            bowed: Default::default(),
            pulse: 0.0,
            pulse_phase: 0.0,
            shimmer: [0.0; 3],
        }
    }

    fn compose(&mut self) {
        for (i, step) in self.pattern.iter_mut().enumerate() {
            let mut bits = 0;
            // Anchored on 1, with the other accents moving about.
            if i == 0 || (i % 2 == 0 && self.rng.unit() < 0.25) {
                bits |= DRUM;
            }
            if i % 2 == 1 && self.rng.unit() < 0.75 {
                bits |= TICK;
            }
            if i % 3 == 0 || self.rng.unit() < 0.2 {
                bits |= BASS;
            }
            *step = bits;
        }
    }

    fn calm(&mut self) -> (f32, f32) {
        let now = self.time;
        if now >= self.chord_at {
            self.previous = self.chord;
            self.chord = (self.chord + 1 + (self.rng.unit() * (CHORDS.len() - 1) as f32) as usize) % CHORDS.len();
            self.chord_at = now + (CHORD_SECONDS * RATE_F) as u64;
            self.pad.swap(0, 1);
        }
        let t = now as f32 / RATE_F;
        let [a, b, c, d] = &mut self.drone;
        let swell = 0.75 + 0.25 * (t * 0.11 * TAU).sin();
        let drone = [
            (sine(a, 73.42) + 0.3 * sine(b, 146.9)) * 0.07 * swell,
            (sine(c, 73.71) + 0.2 * sine(d, 220.3)) * 0.07 * swell,
        ];
        // Pads cross-fade from the old chord to the new over four seconds.
        let age = CHORD_SECONDS - (self.chord_at - now) as f32 / RATE_F;
        let rise = (age / 4.0).clamp(0.0, 1.0);
        let mut pad = [0.0; 2];
        for (slot, (chord, level)) in [(self.previous, 1.0 - rise), (self.chord, rise)].into_iter().enumerate() {
            for (i, hz) in CHORDS[chord].into_iter().enumerate() {
                let v = sine(&mut self.pad[slot][i], hz);
                // A touch of second harmonic warms the tone.
                let v = (v + 0.18 * v * v) * level * 0.04;
                let pan = [0.5, 0.25, 0.75][i];
                pad[0] += v * (1.0 - pan);
                pad[1] += v * pan;
            }
        }

        if now >= self.next_glass {
            self.next_glass = now + (self.rng.range(1.2, 5.0) * RATE_F) as u64;
            let pitch = SPARKLE[(self.rng.unit() * SPARKLE.len() as f32) as usize % SPARKLE.len()];
            let pan = self.rng.unit();
            if let Some(g) = self.glass.iter_mut().max_by(|a, b| a.age.total_cmp(&b.age)) {
                *g = Glass { pitch, age: 0.0, pan, phase: [0.0; 2] };
            }
        }
        let mut glass = [0.0; 2];
        for g in &mut self.glass {
            if g.age > 4.0 {
                continue;
            }
            let v = (sine(&mut g.phase[0], g.pitch) * env(g.age, 0.01, 0.9)
                + 0.3 * sine(&mut g.phase[1], g.pitch * 2.76) * env(g.age, 0.005, 0.25))
                * 0.035;
            glass[0] += v * (1.0 - g.pan);
            glass[1] += v * g.pan;
            g.age += 1.0 / RATE_F;
        }
        // Ping-pong echo.
        let back = self.echo[self.echo_at];
        self.echo[self.echo_at] = [glass[0] + back[1] * 0.45, glass[1] + back[0] * 0.45];
        self.echo_at = (self.echo_at + 1) % self.echo.len();

        (drone[0] + pad[0] + glass[0] + back[0] * 0.7, drone[1] + pad[1] + glass[1] + back[1] * 0.7)
    }

    fn tense(&mut self) -> (f32, f32) {
        let step = (self.time as usize / STEP) % BAR;
        let into = (self.time as usize % STEP) as f32 / RATE_F;
        if (self.time as usize).is_multiple_of(STEP * BAR * 4) {
            self.compose();
        }
        let bits = self.pattern[step];
        if (self.time as usize).is_multiple_of(STEP) {
            if bits & DRUM != 0 {
                self.drum_phase = 0.0;
            }
            if bits & BASS != 0 {
                // Now and then a semitone up, for unease.
                self.bass_hz = if self.rng.unit() < 0.18 { 77.8 } else { 73.4 };
            }
        }
        let drum = if bits & DRUM != 0 {
            sine(&mut self.drum_phase, glide(into, 130.0, 48.0, 0.025)) * env(into, 0.002, 0.07)
        } else {
            0.0
        };
        let noise = self.rng.white();
        let tick = self.tick.run(noise, 6500.0, 1.0).1 * env(into, 0.001, 0.012);
        let tick = if bits & TICK != 0 { tick } else { 0.0 };
        self.bass_phase = (self.bass_phase + self.bass_hz / RATE_F).fract();
        let saw = self.bass_phase * 2.0 - 1.0;
        let pluck = if bits & BASS != 0 { env(into, 0.004, 0.1) } else { 0.0 };
        let bass = self.bass.run(saw * pluck, 180.0 + 900.0 * pluck, 0.7).0;
        let mid = drum * 0.28 + bass * 0.17;
        (mid + tick * 0.04, mid + tick * 0.07)
    }

    /// A low bowed cluster that opens up, a pulse that quickens and high
    /// glassy trembling, all as `level` rises.
    fn storm(&mut self, level: f32) -> (f32, f32) {
        let t = self.time as f32 / RATE_F;
        let mut saws = [0.0_f32; 2];
        // D, a slightly flat D, the fifth, and a semitone that only creeps in late.
        let creep = (level - 0.55).max(0.0) * 2.0;
        for (i, (hz, amp)) in [(73.42, 1.0), (73.05, 1.0), (110.3, 0.7), (146.2, 0.45), (155.6, 0.6 * creep)].into_iter().enumerate() {
            self.bow[i] = (self.bow[i] + hz / RATE_F).fract();
            saws[i % 2] += (self.bow[i] * 2.0 - 1.0) * amp;
        }
        let breathe = 0.8 + 0.2 * (t * 0.23 * TAU).sin();
        let cutoff = 160.0 + 900.0 * level * level * breathe;
        let left = self.bowed[0].run(saws[0], cutoff, 0.8).0 * 0.075 * breathe;
        let right = self.bowed[1].run(saws[1], cutoff * 1.07, 0.8).0 * 0.075 * breathe;

        // Two beats close together, then a wait that shortens as it nears.
        let period = 2.1 - 1.2 * level;
        self.pulse += 1.0 / RATE_F;
        if self.pulse >= period {
            self.pulse = 0.0;
        }
        let since = if self.pulse < 0.23 { self.pulse } else { self.pulse - 0.23 };
        if since < 1.0 / RATE_F {
            self.pulse_phase = 0.0;
        }
        let beat = sine(&mut self.pulse_phase, glide(since, 95.0, 42.0, 0.04)) * env(since, 0.004, 0.14) * 0.22;

        let tremble = 0.5 + 0.5 * (t * (5.0 + 5.0 * level) * TAU).sin();
        let high = (level - 0.35).max(0.0) * tremble * 0.012;
        let [a, b, c] = &mut self.shimmer;
        let shimmer = (sine(a, 1174.7) + sine(b, 1244.5) * creep.min(1.0), sine(c, 880.0));
        (left + beat + shimmer.0 * high, right + beat + shimmer.1 * high)
    }

    /// One stereo frame; `tension` is 0 when calm, 1 in the thick of battle, and
    /// `storm` rises as the front closes in.
    pub fn frame(&mut self, tension: f32, storm: f32) -> (f32, f32) {
        let calm = self.calm();
        let tense = self.tense();
        let weather = self.storm(storm);
        self.time += 1;
        // The quiet score gives way a little so the storm can be heard.
        let calm_gain = CALM * (1.0 - 0.4 * storm);
        (
            calm.0 * calm_gain + tense.0 * tension + weather.0 * storm,
            calm.1 * calm_gain + tense.1 * tension + weather.1 * storm,
        )
    }
}
