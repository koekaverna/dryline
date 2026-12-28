//! The recipes. Everything is generated once at startup, several takes each.

use std::f32::consts::TAU;
use std::sync::Arc;

use super::synth::{Buf, Filter, Noise, RATE_F, env, glide};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sfx {
    Cannon,
    Tracer,
    Rail,
    Lance,
    Hit,
    BlastSmall,
    BlastMedium,
    BlastLarge,
    Thud,
    Harvest,
    Chime,
    UnitReady,
    StructureReady,
    Alarm,
    LowPower,
    StormWarning,
    Crack,
    Thunder,
    /// Sheet metal giving under the wind.
    Creak,
    /// Grit flung against a hull.
    Rattle,
    /// A Vane taking a strike.
    Catch,
    /// The Crucible is full, for its owner.
    SunCharged,
    /// A Small Sun is up: heard by both sides.
    SunKindled,
    /// Ignition and the roar of the climb.
    SunLaunch,
    /// The last three seconds of the fall.
    SunDescent,
    SunBurst,
    /// A hot crater spitting.
    Embers,
}

impl Sfx {
    pub const ALL: [Sfx; 27] = [
        Sfx::Cannon,
        Sfx::Tracer,
        Sfx::Rail,
        Sfx::Lance,
        Sfx::Hit,
        Sfx::BlastSmall,
        Sfx::BlastMedium,
        Sfx::BlastLarge,
        Sfx::Thud,
        Sfx::Harvest,
        Sfx::Chime,
        Sfx::UnitReady,
        Sfx::StructureReady,
        Sfx::Alarm,
        Sfx::LowPower,
        Sfx::StormWarning,
        Sfx::Crack,
        Sfx::Thunder,
        Sfx::Creak,
        Sfx::Rattle,
        Sfx::Catch,
        Sfx::SunCharged,
        Sfx::SunKindled,
        Sfx::SunLaunch,
        Sfx::SunDescent,
        Sfx::SunBurst,
        Sfx::Embers,
    ];

    /// Announcements: no position, no pitch variation, never stacked.
    pub fn is_notice(self) -> bool {
        matches!(
            self,
            Sfx::Chime | Sfx::UnitReady | Sfx::StructureReady | Sfx::Alarm | Sfx::LowPower | Sfx::StormWarning | Sfx::SunCharged | Sfx::SunKindled
        )
    }

    /// Heard clearly even when the storm muffles the battle.
    pub fn cuts_through(self) -> bool {
        self.is_notice() || matches!(self, Sfx::Crack | Sfx::Thunder | Sfx::Catch | Sfx::SunLaunch | Sfx::SunDescent | Sfx::SunBurst)
    }

    /// Thunder, which pushes everything else down while it lasts.
    pub fn ducks(self) -> f32 {
        match self {
            Sfx::Crack => 1.0,
            Sfx::Thunder => 0.6,
            _ => 0.0,
        }
    }

    /// The Small Sun is never crowded out by lesser noise.
    pub fn rank(self) -> f32 {
        match self {
            Sfx::SunBurst | Sfx::SunDescent | Sfx::SunLaunch | Sfx::SunKindled => 10.0,
            _ => 1.0,
        }
    }

    /// Kept at its own speed and pitch.
    pub fn steady(self) -> bool {
        self.is_notice() || matches!(self, Sfx::SunLaunch | Sfx::SunDescent | Sfx::SunBurst)
    }

    pub fn max_voices(self) -> usize {
        match self {
            Sfx::Tracer | Sfx::Harvest => 3,
            Sfx::Cannon | Sfx::Hit | Sfx::Rail | Sfx::Lance => 4,
            Sfx::BlastSmall | Sfx::BlastMedium | Sfx::Thunder | Sfx::Rattle => 3,
            Sfx::BlastLarge | Sfx::Crack | Sfx::Thud | Sfx::Creak | Sfx::Catch => 2,
            Sfx::SunLaunch | Sfx::SunDescent | Sfx::SunBurst | Sfx::Embers => 2,
            _ => 1,
        }
    }

    fn takes(self) -> u32 {
        match self {
            s if s.is_notice() => 1,
            Sfx::Harvest | Sfx::Tracer | Sfx::Hit => 5,
            Sfx::Creak | Sfx::Rattle => 4,
            // Long ones: one take keeps startup short.
            Sfx::SunLaunch | Sfx::SunDescent | Sfx::SunBurst => 1,
            _ => 3,
        }
    }
}

/// Struck metal or glass: partials that do not line up.
fn bell(b: &mut Buf, start: f32, pitch: f32, decay: f32, amp: f32) {
    for (ratio, level, d) in [(1.0, 1.0, 1.0), (2.41, 0.45, 0.6), (3.93, 0.25, 0.35), (5.7, 0.12, 0.2)] {
        b.tone(start, |_| pitch * ratio, |t| env(t, 0.002, decay * d) * level * amp);
    }
}

/// A rounded, slightly buzzy note for the announcer beeps.
fn pip(b: &mut Buf, start: f32, length: f32, pitch: f32, amp: f32) {
    for (ratio, level) in [(1.0, 1.0), (2.0, 0.28), (3.0, 0.16)] {
        b.tone(start, |_| pitch * ratio, |t| {
            (t / 0.008).min(1.0) * ((length - t) / 0.03).clamp(0.0, 1.0) * level * amp
        });
    }
}

pub fn make(sfx: Sfx, take: u32) -> Vec<f32> {
    let rng = &mut Noise::new(sfx as u32 * 131 + take * 17 + 5);
    let v = rng.range(0.88, 1.14);
    match sfx {
        Sfx::Cannon => {
            let mut b = Buf::new(1.3);
            b.tone(0.0, |t| glide(t, 130.0 * v, 38.0, 0.09), |t| env(t, 0.003, 0.22) * 1.3);
            b.rumble(0.0, rng, |t| glide(t, 5000.0, 180.0, 0.07 * v), |t| env(t, 0.001, 0.16) * 1.8);
            b.band(0.0, rng, |_| 1400.0 * v, 0.9, |t| env(t, 0.001, 0.035) * 0.9);
            b.drive(1.7);
            b.echo(0.11 * v, 0.35);
            b.echo(0.23, 0.22);
            b.finish(0.85)
        }
        Sfx::Tracer => {
            let mut b = Buf::new(0.36);
            for i in 0..4 {
                let at = i as f32 * 0.042 + rng.range(0.0, 0.006);
                let pitch = rng.range(1900.0, 2700.0);
                b.band(at, rng, move |_| pitch, 0.8, |t| env(t, 0.001, 0.016));
                b.tone(at, |t| glide(t, 620.0 * v, 190.0, 0.012), |t| env(t, 0.001, 0.018) * 0.7);
            }
            b.drive(1.8);
            b.echo(0.09, 0.25);
            b.finish(0.55)
        }
        Sfx::Rail => {
            let mut b = Buf::new(1.4);
            // Charge, discharge, then the ringing of the rail itself.
            b.tone(0.0, |t| 240.0 * v + 5200.0 * t * t * 40.0, |t| if t < 0.07 { t / 0.07 * 0.35 } else { 0.0 });
            b.band(0.07, rng, |t| glide(t, 6500.0, 1500.0, 0.05), 1.1, |t| env(t, 0.001, 0.09) * 1.8);
            b.tone(0.07, |t| glide(t, 170.0, 44.0, 0.05), |t| env(t, 0.002, 0.2) * 1.1);
            bell(&mut b, 0.075, 520.0 * v, 0.45, 0.22);
            bell(&mut b, 0.08, 527.0 * v, 0.4, 0.16);
            b.drive(1.4);
            b.echo(0.17, 0.35);
            b.finish(0.8)
        }
        Sfx::Lance => {
            let mut b = Buf::new(0.75);
            let mut mod_phase = 0.0_f32;
            let mut phase = 0.0_f32;
            b.add(0.0, |t| {
                let carrier = glide(t, 1500.0 * v, 260.0, 0.06);
                mod_phase += std::f32::consts::TAU * carrier * 1.41 / RATE_F;
                phase += std::f32::consts::TAU * carrier / RATE_F;
                (phase + mod_phase.sin() * 3.0 * (-t / 0.1).exp()).sin() * env(t, 0.002, 0.11)
            });
            b.band(0.0, rng, |_| 4200.0, 0.7, |t| env(t, 0.001, 0.05) * 0.9);
            b.echo(0.13 * v, 0.3);
            b.finish(0.6)
        }
        Sfx::Hit => {
            let mut b = Buf::new(0.45);
            b.tone(0.0, |t| glide(t, 190.0 * v, 60.0, 0.03), |t| env(t, 0.001, 0.05));
            b.rumble(0.0, rng, |t| glide(t, 4500.0, 700.0, 0.05), |t| env(t, 0.001, 0.07) * 1.2);
            b.crackle(0.02, rng, 160.0, 2600.0 * v, |t| env(t, 0.01, 0.1) * 0.35);
            b.drive(1.3);
            b.finish(0.55)
        }
        Sfx::BlastSmall | Sfx::BlastMedium | Sfx::BlastLarge => {
            let (length, size, peak): (f32, f32, f32) = match sfx {
                Sfx::BlastSmall => (1.1, 0.6, 0.7),
                Sfx::BlastMedium => (1.9, 1.0, 0.85),
                _ => (3.4, 1.8, 0.95),
            };
            let mut b = Buf::new(length);
            b.tone(0.0, |t| glide(t, 95.0 * v / size.sqrt(), 30.0, 0.13 * size), |t| env(t, 0.004, 0.28 * size) * 1.2);
            b.rumble(0.0, rng, |t| glide(t, 3800.0 / size, 140.0, 0.12 * size), |t| env(t, 0.002, 0.3 * size) * 2.0);
            b.rumble(0.05, rng, |_| 320.0 * v, |t| env(t, 0.08 * size, 0.5 * size) * 0.8);
            b.crackle(0.05, rng, 90.0, 1500.0 * v, |t| env(t, 0.05, 0.35 * size) * 0.3);
            // Secondary thumps make the big ones feel like more than one thing.
            for i in 1..(size * 2.0) as u32 {
                let at = i as f32 * rng.range(0.14, 0.28);
                b.rumble(at, rng, |t| glide(t, 1400.0, 150.0, 0.08), move |t| env(t, 0.003, 0.14) * 0.9 / i as f32);
            }
            b.drive(1.8);
            b.echo(0.16 * v, 0.3);
            b.echo(0.31, 0.2);
            b.finish(peak)
        }
        Sfx::Thud => {
            let mut b = Buf::new(1.2);
            b.tone(0.0, |t| glide(t, 85.0 * v, 36.0, 0.08), |t| env(t, 0.005, 0.25) * 1.2);
            b.rumble(0.0, rng, |t| glide(t, 900.0, 120.0, 0.1), |t| env(t, 0.005, 0.2) * 1.2);
            b.crackle(0.08, rng, 120.0, 900.0, |t| env(t, 0.03, 0.25) * 0.4);
            bell(&mut b, 0.01, 147.0 * v, 0.25, 0.18);
            b.drive(1.4);
            b.echo(0.14, 0.25);
            b.finish(0.75)
        }
        Sfx::Harvest => {
            let mut b = Buf::new(0.5);
            for _ in 0..5 {
                let at = rng.range(0.0, 0.2);
                let pitch = rng.range(1700.0, 4300.0);
                let amp = rng.range(0.3, 1.0);
                bell(&mut b, at, pitch, 0.05, amp);
            }
            b.band(0.0, rng, |_| 5200.0, 1.2, |t| env(t, 0.05, 0.08) * 0.35);
            b.finish(0.3)
        }
        Sfx::Chime => {
            // Credits arriving: three glassy notes settling upwards then back.
            let mut b = Buf::new(1.3);
            for (i, pitch) in [587.3, 1046.5, 880.0].into_iter().enumerate() {
                bell(&mut b, i as f32 * 0.085, pitch, 0.35, 0.8 - i as f32 * 0.1);
            }
            b.echo(0.19, 0.25);
            b.finish(0.38)
        }
        Sfx::UnitReady => {
            let mut b = Buf::new(0.55);
            pip(&mut b, 0.0, 0.09, 415.3, 0.8);
            pip(&mut b, 0.11, 0.09, 415.3, 0.8);
            pip(&mut b, 0.22, 0.2, 622.3, 1.0);
            b.echo(0.12, 0.2);
            b.finish(0.34)
        }
        Sfx::StructureReady => {
            let mut b = Buf::new(1.1);
            pip(&mut b, 0.0, 0.14, 293.7, 1.0);
            pip(&mut b, 0.16, 0.14, 440.0, 1.0);
            bell(&mut b, 0.32, 659.3, 0.3, 0.9);
            b.echo(0.16, 0.22);
            b.finish(0.38)
        }
        Sfx::Alarm => {
            let mut b = Buf::new(1.0);
            for i in 0..3 {
                let at = i as f32 * 0.24;
                pip(&mut b, at, 0.1, 740.0, 1.0);
                pip(&mut b, at + 0.11, 0.1, 523.3, 1.0);
            }
            b.drive(2.0);
            b.finish(0.42)
        }
        Sfx::LowPower => {
            let mut b = Buf::new(1.1);
            b.tone(0.0, |t| glide(t, 330.0, 70.0, 0.35), |t| env(t, 0.02, 0.5) * if (t * 14.0).fract() < 0.6 { 1.0 } else { 0.3 });
            b.tone(0.0, |t| glide(t, 996.0, 212.0, 0.35), |t| env(t, 0.02, 0.35) * 0.25);
            b.drive(1.6);
            b.finish(0.42)
        }
        Sfx::StormWarning => {
            // Iron struck faster and faster over a swelling drone: unlike any
            // of the announcer's beeps.
            let mut b = Buf::new(3.6);
            for (i, at) in [0.0, 0.55, 0.98, 1.31, 1.57, 1.79].into_iter().enumerate() {
                let pitch = if i % 2 == 0 { 233.0 } else { 329.6 };
                bell(&mut b, at, pitch, 0.5, 0.9);
                bell(&mut b, at, pitch * 1.012, 0.4, 0.5);
                b.band(at, rng, move |_| pitch * 6.0, 0.5, |t| env(t, 0.001, 0.02) * 0.8);
            }
            for (pitch, level) in [(61.7, 0.8), (92.5, 0.5), (185.6, 0.25)] {
                b.tone(1.7, move |t| pitch * (1.0 + 0.12 * (t / 1.9).min(1.0)), move |t| {
                    (t / 1.2).min(1.0) * ((1.9 - t) / 0.4).clamp(0.0, 1.0) * level
                });
            }
            b.drive(1.3);
            b.echo(0.31, 0.3);
            b.finish(0.6)
        }
        Sfx::Crack => {
            let mut b = Buf::new(2.6);
            // The snap, the tearing, then the weight under it.
            b.band(0.0, rng, |t| glide(t, 7000.0, 900.0, 0.08), 1.3, |t| env(t, 0.001, 0.07) * 2.4);
            b.crackle(0.0, rng, 900.0, 3200.0 * v, |t| env(t, 0.002, 0.11));
            b.tone(0.0, |t| glide(t, 240.0, 40.0, 0.06), |t| env(t, 0.001, 0.2) * 1.2);
            b.tone(0.04, |t| glide(t, 68.0 * v, 30.0, 0.5), |t| env(t, 0.02, 0.6) * 0.9);
            b.rumble(0.03, rng, |t| glide(t, 1100.0, 110.0, 0.3), |t| env(t, 0.02, 0.55) * 1.8);
            b.drive(2.2);
            b.echo(0.08 * v, 0.4);
            b.echo(0.29, 0.25);
            b.finish(0.95)
        }
        Sfx::Thunder => {
            let mut b = Buf::new(5.5);
            // Several uneven swells rolling away.
            let mut at = 0.0;
            let mut level = 1.0;
            for _ in 0..8 {
                let cutoff = rng.range(120.0, 420.0);
                let decay = rng.range(0.35, 0.85);
                b.rumble(at, rng, move |t| glide(t, cutoff * 3.0, cutoff, 0.15), move |t| env(t, 0.07, decay) * level);
                at += rng.range(0.2, 0.55);
                level *= 0.85;
            }
            b.tone(0.0, |t| 36.0 * v + 5.0 * (t * 7.0).sin(), |t| env(t, 0.2, 1.5) * 0.3);
            b.drive(1.6);
            b.echo(0.37, 0.32);
            b.finish(0.75)
        }
        Sfx::Creak => {
            // Stick and slip: a low sawtooth jerking through two stiff resonances.
            let mut b = Buf::new(1.3);
            let base = rng.range(38.0, 72.0);
            let ring = rng.range(420.0, 900.0);
            let length = rng.range(0.6, 1.1);
            let (mut phase, mut a, mut c) = (0.0_f32, Filter::default(), Filter::default());
            b.add(0.0, |t| {
                let pitch = base * (1.0 + 0.6 * (t * 2.6).sin() + 0.15 * (t * 23.0).sin());
                phase = (phase + pitch / RATE_F).fract();
                let saw = phase * 2.0 - 1.0;
                let shape = (t / 0.15).min(1.0) * ((length - t) / 0.25).clamp(0.0, 1.0);
                (a.run(saw, ring, 0.08).1 * 0.1 + c.run(saw, ring * 2.37, 0.05).1 * 0.06) * shape
            });
            b.echo(0.07, 0.3);
            b.finish(0.4)
        }
        Sfx::Rattle => {
            let mut b = Buf::new(0.45);
            for _ in 0..14 {
                let at = rng.range(0.0, 0.3);
                let pitch = rng.range(1800.0, 5200.0);
                let amp = rng.range(0.2, 1.0);
                b.band(at, rng, move |_| pitch, 0.25, move |t| env(t, 0.0005, 0.006) * amp);
                b.tone(at, move |_| pitch * 0.41, move |t| env(t, 0.0005, 0.012) * amp * 0.25);
            }
            b.finish(0.35)
        }
        Sfx::Catch => {
            // The charge ringing in the mast and settling to a clean fifth.
            let mut b = Buf::new(2.2);
            b.band(0.0, rng, |t| glide(t, 5200.0, 1100.0, 0.25), 0.6, |t| env(t, 0.01, 0.2) * 0.8);
            for (pitch, level) in [(196.0, 0.8), (293.7, 0.7), (587.3, 0.35), (881.0, 0.2)] {
                b.tone(0.0, move |t| pitch * glide(t, 1.6, 1.0, 0.12), move |t| {
                    env(t, 0.02, 0.7) * level * (0.75 + 0.25 * (t * 31.0).sin())
                });
            }
            bell(&mut b, 0.3, 1174.7, 0.6, 0.35);
            b.echo(0.21, 0.3);
            b.finish(0.55)
        }
        Sfx::SunCharged => {
            // A chord built from the bottom up, one string at a time.
            let mut b = Buf::new(4.2);
            let notes = [73.4, 146.8, 220.0, 293.7, 370.0, 440.0];
            let mut phase = [[0.0_f32; 2]; 6];
            b.add(0.0, |t| {
                let mut sum = 0.0;
                for (i, (pitch, p)) in notes.into_iter().zip(&mut phase).enumerate() {
                    let since = t - i as f32 * 0.3;
                    if since < 0.0 {
                        break;
                    }
                    p[0] = (p[0] + pitch / RATE_F).fract();
                    p[1] = (p[1] + pitch * 1.004 / RATE_F).fract();
                    let shape = (since / 0.5).min(1.0) * ((4.0 - t) / 1.2).clamp(0.0, 1.0) / (1.0 + i as f32 * 0.25);
                    let (a, c) = ((p[0] * TAU).sin(), (p[1] * TAU).sin());
                    // The octave comes from the double angle: no third oscillator.
                    sum += (a + 0.7 * c + 0.44 * a * (p[0] * TAU).cos()) * shape;
                }
                sum
            });
            b.echo(0.29, 0.3);
            b.finish(0.6)
        }
        Sfx::SunKindled => {
            // The silo's horn: three long blasts on one note, as a works klaxon
            // gives them. No wail and no alternating beeps.
            let mut b = Buf::new(3.8);
            let (mut low, mut high) = (0.0_f32, 0.0_f32);
            let (mut mouth, mut throat) = (Filter::default(), Filter::default());
            b.add(0.0, |t| {
                let since = t % 1.1;
                let on = if t < 3.3 { (since / 0.04).min(1.0) * ((0.78 - since) / 0.09).clamp(0.0, 1.0) } else { 0.0 };
                // The diaphragm comes up to pitch as each blast starts.
                let pitch = 172.0 * (1.0 - 0.18 * (-since / 0.05).exp());
                low = (low + pitch / RATE_F).fract();
                high = (high + pitch * 1.498 / RATE_F).fract();
                let saw = (low * 2.0 - 1.0) + 0.7 * (high * 2.0 - 1.0);
                (mouth.run(saw * on, 780.0, 0.35).1 * 0.7 + throat.run(saw * on, 1650.0, 0.3).1 * 0.35) + saw * on * 0.18
            });
            b.drive(1.6);
            b.echo(0.19, 0.35);
            b.finish(0.7)
        }
        Sfx::SunLaunch => {
            // A crack, then a roar that builds, crackles and climbs away.
            let mut b = Buf::new(5.0);
            b.band(0.0, rng, |t| glide(t, 4200.0, 700.0, 0.05), 1.1, |t| env(t, 0.001, 0.06) * 1.6);
            let (mut body, mut air, mut tear) = (Filter::default(), Filter::default(), Filter::default());
            let mut deep = 0.0_f32;
            b.add(0.02, |t| {
                let rise = (t / 0.8).min(1.0).powf(0.6);
                // Fading and dulling as it goes up and away.
                let gone = (-(t - 1.9).max(0.0) / 0.95).exp();
                let amp = (0.35 + 0.65 * rise) * gone;
                let noise = rng.white();
                let low = body.run(noise, 180.0 + 420.0 * rise * gone, 0.9).0;
                let hiss = air.run(noise, 900.0 + 1300.0 * gone, 1.1).1 * 0.22 * gone;
                let pop = if rng.unit() < 260.0 / RATE_F * amp { rng.white() * 9.0 } else { 0.0 };
                let crackle = tear.run(pop, 1500.0, 0.8).1 * gone.sqrt();
                deep = (deep + (44.0 + 6.0 * (t * 9.0).sin()) / RATE_F).fract();
                (low * 2.4 + hiss + crackle * 0.55 + (deep * TAU).sin() * 0.45) * amp
            });
            b.drive(1.4);
            b.echo(0.33, 0.28);
            b.finish(0.85)
        }
        Sfx::SunDescent => {
            // A roar coming down with a whistle tearing through it, cut dead.
            let mut b = Buf::new(3.0);
            let (mut body, mut whistle, mut tear) = (Filter::default(), Filter::default(), Filter::default());
            let mut phase = 0.0_f32;
            b.add(0.0, |t| {
                if t > 2.73 {
                    return 0.0;
                }
                let k = t / 2.73;
                let amp = (0.15 + 0.85 * k * k) * (t / 0.15).min(1.0) * ((2.73 - t) / 0.03).clamp(0.0, 1.0);
                let noise = rng.white();
                let pitch = 2300.0 - 1500.0 * k.powf(1.5);
                phase = (phase + pitch / RATE_F).fract();
                let sing = whistle.run(noise, pitch, 0.08).1 * 0.35 + (phase * TAU).sin() * 0.12;
                // The air ripping: the hiss chopped faster and faster.
                let chop = 0.6 + 0.4 * (TAU * (14.0 * t + 6.0 * t * t)).sin();
                let rip = tear.run(noise, 3100.0 - 900.0 * k, 0.6).1 * 0.3 * chop * k;
                let roar = body.run(noise, 250.0 + 1100.0 * k * k, 1.0).0 * 1.9;
                (roar + sing * (0.5 + k) + rip) * amp
            });
            b.drive(1.2);
            b.finish(0.78)
        }
        Sfx::SunBurst => {
            let mut b = Buf::new(12.5);
            // The sharp crack of the front, softened above the harsh range.
            b.band(0.0, rng, |t| glide(t, 3200.0, 900.0, 0.03), 1.2, |t| env(t, 0.0008, 0.045) * 2.2);
            // Then the weight: a drop into the floor under a roar.
            b.tone(0.06, |t| glide(t, 82.0, 24.0, 0.3), |t| env(t, 0.012, 1.7) * 1.6);
            b.rumble(0.06, rng, |t| glide(t, 1900.0, 90.0, 0.3), |t| env(t, 0.008, 1.0) * 2.3);
            // (start, level, cutoff, decay) of each rolling swell.
            let mut swells = [(0.0, 0.0, 0.0, 0.0); 17];
            let (mut at, mut level) = (0.45, 1.15);
            for swell in &mut swells {
                *swell = (at, level, rng.range(80.0, 240.0), rng.range(0.55, 1.2));
                at += rng.range(0.25, 0.75);
                level *= 0.89;
            }
            let (mut tail, mut wind) = (Filter::default(), Filter::default());
            b.add(0.3, |t| {
                let now = t + 0.3;
                let (mut amp, mut cutoff) = (0.0, 100.0);
                for &(at, level, to, decay) in swells.iter().take_while(|s| s.0 <= now) {
                    amp += env(now - at, 0.11, decay) * level;
                    cutoff = glide(now - at, to * 2.6, to, 0.2);
                }
                let noise = rng.white();
                // The wind that follows the shock out, and dies.
                let gust = env(t, 0.55, 1.5) * (1.0 + 0.3 * (t * 7.0).sin());
                tail.run(noise, cutoff, 1.2).0 * amp + wind.run(noise, 620.0 - 90.0 * t.min(4.0), 0.55).1 * gust * 0.3
            });
            // Debris pattering down.
            b.crackle(1.3, rng, 55.0, 850.0, |t| env(t, 0.7, 1.9) * 0.3);
            b.crackle(1.9, rng, 30.0, 2300.0, |t| env(t, 0.8, 1.6) * 0.12);
            b.drive(1.5);
            b.echo(0.43, 0.3);
            b.finish(0.95)
        }
        Sfx::Embers => {
            let mut b = Buf::new(1.6);
            let fade = |t: f32| (t / 0.2).min(1.0) * ((1.6 - t) / 0.4).clamp(0.0, 1.0);
            b.crackle(0.0, rng, 55.0, 2600.0 * v, fade);
            b.crackle(0.0, rng, 18.0, 800.0 * v, move |t| fade(t) * 1.3);
            b.rumble(0.0, rng, |_| 400.0, move |t| fade(t) * 0.35);
            b.finish(0.32)
        }
    }
}

pub struct Bank(Vec<Vec<Arc<[f32]>>>);

impl Bank {
    pub fn generate() -> Self {
        Self(
            Sfx::ALL
                .iter()
                .map(|&s| (0..s.takes()).map(|t| make(s, t).into()).collect())
                .collect(),
        )
    }

    pub fn take(&self, sfx: Sfx, roll: u32) -> Arc<[f32]> {
        let takes = &self.0[sfx as usize];
        takes[roll as usize % takes.len()].clone()
    }
}
