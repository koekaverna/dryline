//! What separates the difficulty levels. Only judgement differs: every level pays,
//! builds and sees by the same rules.

use crate::api::{Difficulty, TICK_HZ, UnitKind, UnitKind::*};

/// Harassment by Jackals.
#[derive(Clone, Copy, Debug)]
pub struct Raid {
    pub first: u64,
    pub gap: u64,
    pub size: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    /// Ticks between decisions.
    pub reaction: u64,
    pub kilns: usize,
    pub gleaners_per_kiln: usize,
    pub gleaners: usize,
    /// Minutes at which each step of the build order is due.
    pub lance_from: u64,
    pub spire_from: u64,
    pub second_kiln_from: u64,
    pub foundries: usize,
    /// Credits in hand that justify a second Foundry.
    pub spare: u32,
    pub rods: usize,
    pub lances: usize,
    pub army: usize,
    /// What the army is made of, built over and over. A Mastiff stands in for a Heron
    /// until there is a Spire.
    pub mix: &'static [UnitKind],
    /// Soldiers detailed to watch over distant Gleaners.
    pub escort: usize,
    /// Tick of the first full attack and the pause between attacks.
    pub first_wave: u64,
    pub wave_gap: u64,
    /// Size of the first wave; later ones start from `wave` and grow.
    pub opening: usize,
    pub wave: usize,
    /// Soldiers that must stay behind when a wave leaves.
    pub garrison: usize,
    pub growth: usize,
    pub largest: usize,
    /// Fall back when visibly outweighed by this factor.
    pub retreat: Option<f32>,
    pub focus: bool,
    /// Waves close up on the march, long guns behind the tanks.
    pub together: bool,
    pub raid: Option<Raid>,
    pub flank: bool,
    pub smart_targets: bool,
    pub cover: bool,
    /// Minute from which a Crucible is wanted; `None` never builds one.
    pub crucible_from: Option<u64>,
}

const fn seconds(s: u64) -> u64 {
    s * TICK_HZ as u64
}

const EASY: Profile = Profile {
    reaction: seconds(3),
    kilns: 2,
    gleaners_per_kiln: 2,
    gleaners: 3,
    lance_from: 3,
    spire_from: 7,
    second_kiln_from: 8,
    foundries: 1,
    spare: 0,
    rods: 2,
    lances: 2,
    army: 10,
    mix: &[Mastiff, Jackal, Heron, Mastiff, Heron],
    escort: 0,
    first_wave: seconds(420),
    wave_gap: seconds(150),
    opening: 3,
    wave: 3,
    garrison: 0,
    growth: 1,
    largest: 6,
    retreat: None,
    focus: false,
    together: false,
    raid: None,
    flank: false,
    smart_targets: false,
    cover: false,
    crucible_from: None,
};

const NORMAL: Profile = Profile {
    reaction: seconds(1),
    kilns: 3,
    gleaners_per_kiln: 3,
    gleaners: 7,
    lance_from: 3,
    spire_from: 5,
    second_kiln_from: 5,
    foundries: 3,
    spare: 2000,
    rods: 4,
    lances: 2,
    army: 32,
    // Raiding levels want their first scout early.
    mix: &[Jackal, Heron, Mastiff, Heron, Mastiff],
    escort: 0,
    first_wave: seconds(270),
    wave_gap: seconds(120),
    opening: 5,
    wave: 5,
    garrison: 1,
    growth: 3,
    largest: 20,
    retreat: Some(1.7),
    focus: true,
    together: true,
    raid: Some(Raid {
        first: seconds(170),
        gap: seconds(110),
        size: 2,
    }),
    flank: false,
    smart_targets: false,
    cover: false,
    crucible_from: Some(15),
};

/// Normal's economy, with quicker hands and more ways to hurt. Spending more on
/// Gleaners than this only leaves the base open.
const HARD: Profile = Profile {
    reaction: seconds(1) / 2,
    first_wave: seconds(230),
    wave_gap: seconds(100),
    opening: 7,
    wave: 9,
    growth: 4,
    largest: 26,
    garrison: 2,
    retreat: Some(1.3),
    raid: Some(Raid {
        first: seconds(90),
        gap: seconds(85),
        size: 3,
    }),
    flank: true,
    smart_targets: true,
    cover: true,
    crucible_from: Some(16),
    lances: 1,
    mix: &[Jackal, Heron, Mastiff, Heron, Mastiff, Heron, Mastiff],
    ..NORMAL
};

pub fn profile(level: Difficulty) -> &'static Profile {
    match level {
        Difficulty::Easy => &EASY,
        Difficulty::Normal => &NORMAL,
        Difficulty::Hard => &HARD,
    }
}
