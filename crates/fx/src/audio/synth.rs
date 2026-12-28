//! Building blocks for sounds made from nothing but arithmetic.

use std::f32::consts::TAU;

pub const RATE: u32 = 44_100;
pub const RATE_F: f32 = RATE as f32;

/// White noise and random choices.
#[derive(Clone)]
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9) | 1)
    }
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
    pub fn white(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

/// State variable filter, stable up to about a fifth of the sample rate.
#[derive(Clone, Copy, Default)]
pub struct Filter {
    low: f32,
    band: f32,
}

impl Filter {
    /// Returns (low, band, high). `damp` near 0 rings, 1.4 is flat.
    pub fn run(&mut self, x: f32, cutoff: f32, damp: f32) -> (f32, f32, f32) {
        let f = 2.0 * (std::f32::consts::PI * cutoff.min(RATE_F / 6.0) / RATE_F).sin();
        self.low += f * self.band;
        let high = x - self.low - damp * self.band;
        self.band += f * high;
        (self.low, self.band, high)
    }
}

/// Linear attack, exponential decay.
pub fn env(t: f32, attack: f32, decay: f32) -> f32 {
    (t / attack.max(1e-5)).min(1.0) * (-(t - attack).max(0.0) / decay).exp()
}

/// Exponential glide from `a` towards `b`.
pub fn glide(t: f32, a: f32, b: f32, time: f32) -> f32 {
    b + (a - b) * (-t / time).exp()
}

/// A mono sound being assembled.
pub struct Buf(pub Vec<f32>);

impl Buf {
    pub fn new(seconds: f32) -> Self {
        Self(vec![0.0; (seconds * RATE_F) as usize])
    }

    /// Adds `f(t)` from `start` seconds to the end.
    pub fn add(&mut self, start: f32, mut f: impl FnMut(f32) -> f32) {
        let first = ((start * RATE_F) as usize).min(self.0.len());
        for (i, s) in self.0[first..].iter_mut().enumerate() {
            *s += f(i as f32 / RATE_F);
        }
    }

    /// A sine whose pitch and loudness are functions of time.
    pub fn tone(&mut self, start: f32, pitch: impl Fn(f32) -> f32, amp: impl Fn(f32) -> f32) {
        let mut phase = 0.0;
        self.add(start, |t| {
            phase = (phase + pitch(t) / RATE_F).fract();
            (phase * TAU).sin() * amp(t)
        });
    }

    /// Noise through a moving low-pass.
    pub fn rumble(&mut self, start: f32, rng: &mut Noise, cutoff: impl Fn(f32) -> f32, amp: impl Fn(f32) -> f32) {
        let mut filter = Filter::default();
        self.add(start, |t| filter.run(rng.white(), cutoff(t), 1.2).0 * amp(t));
    }

    /// Noise through a band-pass.
    pub fn band(&mut self, start: f32, rng: &mut Noise, centre: impl Fn(f32) -> f32, damp: f32, amp: impl Fn(f32) -> f32) {
        let mut filter = Filter::default();
        self.add(start, |t| filter.run(rng.white(), centre(t), damp).1 * damp * amp(t));
    }

    /// Sparse clicks of debris or breaking glass.
    pub fn crackle(&mut self, start: f32, rng: &mut Noise, per_second: f32, tone: f32, amp: impl Fn(f32) -> f32) {
        let mut filter = Filter::default();
        self.add(start, |t| {
            let kick = if rng.unit() < per_second / RATE_F { rng.white() * 8.0 } else { 0.0 };
            filter.run(kick, tone, 0.5).1 * amp(t)
        });
    }

    pub fn drive(&mut self, amount: f32) {
        for s in &mut self.0 {
            *s = (*s * amount).tanh();
        }
    }

    /// Feedback echo with a dulled return, for a sense of open country.
    pub fn echo(&mut self, delay: f32, gain: f32) {
        let d = (delay * RATE_F) as usize;
        let mut dull = 0.0;
        for i in d..self.0.len() {
            dull += 0.25 * (self.0[i - d] - dull);
            self.0[i] += dull * gain;
        }
    }

    /// Removes rumble below hearing, sets the peak and closes without a click.
    pub fn finish(mut self, peak: f32) -> Vec<f32> {
        let (mut prev_in, mut prev_out) = (0.0, 0.0);
        for s in &mut self.0 {
            prev_out = *s - prev_in + 0.996 * prev_out;
            prev_in = *s;
            *s = prev_out;
        }
        let max = self.0.iter().fold(1e-6_f32, |m, s| m.max(s.abs()));
        let gain = peak / max;
        let fade = (self.0.len() / 6).min(RATE as usize / 4);
        let len = self.0.len();
        for (i, s) in self.0.iter_mut().enumerate() {
            let tail = ((len - 1 - i) as f32 / fade as f32).min(1.0);
            *s *= gain * tail * (i as f32 / 32.0).min(1.0);
        }
        self.0
    }
}
