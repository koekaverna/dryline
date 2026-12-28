//! Renders every sound and a scripted minute of the full mix to WAV files, so
//! levels and spectra can be checked without listening.
//!
//! `cargo run -p dryline-fx --example audio_dump -- OUTPUT_DIR`

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::Instant;

use dryline_fx::audio::Sfx;
use dryline_fx::audio::bank::Bank;
use dryline_fx::audio::mixer::{Bus, Mixer, Play};
use dryline_fx::audio::synth::{Noise, RATE};

/// 16 bit PCM.
fn wav(path: &Path, channels: u16, samples: &[f32]) -> io::Result<()> {
    let data = samples.len() as u32 * 2;
    let mut f = io::BufWriter::new(fs::File::create(path)?);
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&channels.to_le_bytes())?;
    f.write_all(&RATE.to_le_bytes())?;
    f.write_all(&(RATE * u32::from(channels) * 2).to_le_bytes())?;
    f.write_all(&(channels * 2).to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data.to_le_bytes())?;
    for s in samples {
        f.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
    }
    f.flush()
}

fn main() -> io::Result<()> {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "target/fx_audio".into());
    let dir = Path::new(&dir);
    fs::create_dir_all(dir)?;

    let sun = [Sfx::SunCharged, Sfx::SunKindled, Sfx::SunLaunch, Sfx::SunDescent, Sfx::SunBurst, Sfx::Embers];
    let start = Instant::now();
    for s in sun {
        for take in 0..if s == Sfx::Embers { 3 } else { 1 } {
            let one = Instant::now();
            dryline_fx::audio::bank::make(s, take);
            println!("  {s:?} {:?}", one.elapsed());
        }
    }
    println!("of which the Small Sun sounds take {:?}", start.elapsed());
    let start = Instant::now();
    let bank = Bank::generate();
    println!("bank generated in {:?}", start.elapsed());
    for sfx in Sfx::ALL {
        wav(&dir.join(format!("{sfx:?}.wav")), 1, &bank.take(sfx, 0))?;
    }

    // 0-20 s calm, 20-45 a battle, 45-75 a storm approaching, 75-105 inside it
    // with fighting and lightning, 105-135 the aftermath.
    let bus = Bus::default();
    let mut mixer = Mixer::new(bus.clone());
    let mut rng = Noise::new(3);
    let mut mix = Vec::new();
    let weapons = [Sfx::Cannon, Sfx::Tracer, Sfx::Rail, Sfx::Lance, Sfx::Hit, Sfx::Hit, Sfx::BlastSmall, Sfx::BlastMedium];
    let start = Instant::now();
    let step = RATE as usize / 10 * 2;
    for tick in 0..1350 {
        let t = tick as f32 * 0.1;
        {
            let mut inbox = bus.lock().expect("single thread");
            let fighting = (20.0..45.0).contains(&t) || (85.0..100.0).contains(&t);
            inbox.levels.tension = if (20.0..45.0).contains(&t) { 1.0 } else { 0.0 };
            let (near, inside) = match t {
                45.0..75.0 => ((t - 45.0) / 30.0, 0.0),
                75.0..105.0 => (1.0, ((t - 75.0) / 3.0).min(1.0)),
                105.0.. => ((1.0 - (t - 105.0) / 10.0).max(0.0), (1.0 - (t - 105.0) / 4.0).max(0.0)),
                _ => (0.0, 0.0),
            };
            inbox.levels.near = near;
            inbox.levels.inside = inside;
            let mut play = |sfx: Sfx, gain: f32, rng: &mut Noise| {
                let clip = bank.take(sfx, (rng.unit() * 100.0) as u32);
                inbox.plays.push(Play { clip, sfx, left: gain, right: gain, delay: rng.range(0.0, 0.1), rate: rng.range(0.94, 1.06) });
            };
            if fighting && rng.unit() < 0.7 {
                let sfx = weapons[(rng.unit() * weapons.len() as f32) as usize % weapons.len()];
                play(sfx, rng.range(0.4, 1.0), &mut rng);
            }
            if inside > 0.5 && tick % 7 == 0 {
                play(Sfx::Rattle, rng.range(0.3, 0.8), &mut rng);
            }
            if inside > 0.5 && tick % 31 == 0 {
                play(Sfx::Creak, rng.range(0.5, 0.9), &mut rng);
            }
            match tick {
                100 => play(Sfx::Harvest, 0.6, &mut rng),
                150 => play(Sfx::Chime, 1.0, &mut rng),
                205 => play(Sfx::Alarm, 1.0, &mut rng),
                400 => play(Sfx::BlastLarge, 1.0, &mut rng),
                455 => play(Sfx::StormWarning, 1.0, &mut rng),
                700 => play(Sfx::Thunder, 0.4, &mut rng),
                800 | 960 => {
                    play(Sfx::Crack, 1.0, &mut rng);
                    play(Sfx::Thunder, 0.55, &mut rng);
                }
                900 => play(Sfx::Alarm, 1.0, &mut rng),
                930 => play(Sfx::Catch, 1.0, &mut rng),
                1100 => play(Sfx::Thunder, 0.45, &mut rng),
                _ => {}
            }
        }
        mix.extend((&mut mixer).take(step));
    }
    println!("135 s mixed in {:?}", start.elapsed());
    wav(&dir.join("mix.wav"), 2, &mix)?;
    wav(&dir.join("sun_mix.wav"), 2, &small_sun(&bank))
}

/// A charge, a launch at 6 s, the flight with a battle going on, the burst at
/// 16 s among dying buildings, and the crater afterwards.
fn small_sun(bank: &Bank) -> Vec<f32> {
    let bus = Bus::default();
    let mut mixer = Mixer::new(bus.clone());
    let mut rng = Noise::new(11);
    let mut mix = Vec::new();
    let step = RATE as usize / 100 * 2;
    for tick in 0..3200 {
        let t = tick as f32 * 0.01;
        {
            let mut inbox = bus.lock().expect("single thread");
            let fall = (t - 6.0) / 10.0;
            let up = (0.0..1.0).contains(&fall);
            inbox.levels.falling = if up { ((fall - 0.66) / 0.25).clamp(0.0, 1.0) } else { 0.0 };
            inbox.levels.hush = if up && (1.0 - fall) * 10.0 < 0.3 { 1.0 } else { 0.0 };
            inbox.levels.tension = if t < 16.0 { 0.7 } else { 0.0 };
            let mut play = |sfx: Sfx, gain: f32, delay: f32| {
                let clip = bank.take(sfx, (tick / 7) as u32);
                inbox.plays.push(Play { clip, sfx, left: gain, right: gain, delay, rate: 1.0 });
            };
            if t < 17.0 && tick % 13 == 0 {
                let sfx = [Sfx::Cannon, Sfx::Tracer, Sfx::Hit, Sfx::BlastSmall][(tick / 13) % 4];
                play(sfx, rng.range(0.4, 0.9), 0.0);
            }
            match tick {
                100 => play(Sfx::SunCharged, 1.0, 0.0),
                600 => {
                    play(Sfx::SunKindled, 1.0, 0.0);
                    play(Sfx::SunLaunch, 1.0, 0.0);
                }
                // The missile comes back into sight seven seconds after launch.
                1300 => play(Sfx::SunDescent, 1.0, 0.0),
                1600 => {
                    play(Sfx::SunBurst, 1.0, 0.0);
                    for i in 0..6 {
                        play(Sfx::BlastLarge, 0.6, i as f32 * 0.09);
                    }
                }
                2100..3200 if tick % 100 == 0 => play(Sfx::Embers, 0.8, 0.0),
                _ => {}
            }
        }
        mix.extend((&mut mixer).take(step));
    }
    mix
}
