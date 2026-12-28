//! The weather, made as it is heard: breeze, gusts and howls, the rumble that
//! runs ahead of the front and the roar inside it.

use super::synth::{Filter, Noise, RATE_F};

pub struct Wind {
    rng: Noise,
    breeze: [Filter; 2],
    howl: [Filter; 2],
    roar: [Filter; 2],
    low: [Filter; 2],
    /// Current and next gust strength, and the pitch each howl is heading to.
    gust: f32,
    gust_to: f32,
    pitch: [f32; 2],
    pitch_to: [f32; 2],
    until: usize,
    phase: f32,
}

impl Wind {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Noise::new(seed),
            breeze: Default::default(),
            howl: Default::default(),
            roar: Default::default(),
            low: Default::default(),
            gust: 0.4,
            gust_to: 0.4,
            pitch: [420.0, 610.0],
            pitch_to: [420.0, 610.0],
            until: 0,
            phase: 0.0,
        }
    }

    /// One stereo frame for a front `near` 0..1 away and a listener `inside` 0..1.
    pub fn frame(&mut self, near: f32, inside: f32) -> (f32, f32) {
        if self.until == 0 {
            self.gust_to = self.rng.unit();
            self.pitch_to = [self.rng.range(290.0, 620.0), self.rng.range(480.0, 940.0)];
            self.until = (self.rng.range(0.5, 1.7) * RATE_F) as usize;
        }
        self.until -= 1;
        self.gust += (self.gust_to - self.gust) / (0.45 * RATE_F);
        for (p, to) in self.pitch.iter_mut().zip(self.pitch_to) {
            *p += (to - *p) / (0.8 * RATE_F);
        }
        let gust = self.gust;
        // Gusts cut deeper the worse the weather gets.
        let surge = 1.0 + (gust - 0.5) * (0.5 + 1.2 * near);
        let centre = (240.0 + 420.0 * gust) * (1.0 + near * 0.8);
        let level = (0.032 + near * near * 0.19) * surge;
        let mut out = [0.0_f32; 2];
        for (i, s) in out.iter_mut().enumerate() {
            let detune = 1.0 + i as f32 * 0.13;
            *s = self.breeze[i].run(self.rng.white(), centre * detune, 0.6).1 * level;
            // Howls: narrow resonances that come and go with the gusts.
            let voice = if i == 0 { gust } else { 1.0 - gust };
            let howl = self.howl[i].run(self.rng.white(), self.pitch[i] * (1.0 + 0.25 * voice), 0.06).1;
            *s += howl * 0.06 * near * near * voice * voice * voice * 1.6;
            let roar = self.roar[i].run(self.rng.white(), 500.0 + 1100.0 * gust * detune, 1.3).0;
            *s += roar * inside * 0.2 * surge;
        }
        // The rumble: low noise and a slow beating tone, felt long before the wind.
        let first = self.low[0].run(self.rng.white(), 75.0, 1.0).0;
        let rumble = self.low[1].run(first, 110.0, 1.0).0;
        self.phase = (self.phase + (38.0 + 9.0 * gust) / RATE_F).fract();
        let deep = near.powf(0.6);
        let low = rumble * 3.3 * deep + (self.phase * std::f32::consts::TAU).sin() * 0.055 * deep * (0.4 + gust);
        (out[0] + low, out[1] + low)
    }
}
