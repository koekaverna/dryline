//! One number for the whole state, to tell whether two machines still agree.

use std::collections::BTreeMap;

use crate::World;
use crate::api::*;

pub(crate) struct Mixer(u64);

impl Mixer {
    pub fn new() -> Self {
        Self(0x9E37_79B9_7F4A_7C15)
    }

    pub fn add(&mut self, v: u64) {
        let h = (self.0 ^ v).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        self.0 = h ^ h >> 29;
    }

    pub fn finish(self) -> u64 {
        let h = (self.0 ^ self.0 >> 32).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^ h >> 31
    }
}

/// State that counts towards the digest.
pub(crate) trait Digest {
    fn feed(&self, to: &mut Mixer);
}

/// Feeds the listed fields. Every field has to be named, on one side or the other, so
/// a new one cannot be forgotten.
macro_rules! digest_fields {
    ($type:ty { $($used:ident),* $(,)? } skip { $($skipped:ident),* $(,)? }) => {
        impl crate::digest::Digest for $type {
            fn feed(&self, to: &mut crate::digest::Mixer) {
                let Self { $($used,)* $($skipped: _,)* } = self;
                $(crate::digest::Digest::feed($used, to);)*
            }
        }
    };
}
pub(crate) use digest_fields;

macro_rules! digest_numbers {
    ($($type:ty),*) => {$(
        impl Digest for $type {
            fn feed(&self, to: &mut Mixer) {
                to.add(*self as u64);
            }
        }
    )*};
}
digest_numbers!(u8, u16, u32, u64, usize, i32, bool);
digest_numbers!(UnitKind, StructureKind, Faction, Difficulty);

impl Digest for f32 {
    fn feed(&self, to: &mut Mixer) {
        // Platforms may differ in the sign of a zero, and nothing in the rules minds.
        let v = self + 0.0;
        to.add(u64::from(if v.is_nan() { u32::MAX } else { v.to_bits() }));
    }
}

impl<T: Digest> Digest for Option<T> {
    fn feed(&self, to: &mut Mixer) {
        self.is_some().feed(to);
        if let Some(v) = self {
            v.feed(to);
        }
    }
}

impl<T: Digest> Digest for Vec<T> {
    fn feed(&self, to: &mut Mixer) {
        self.len().feed(to);
        self.iter().for_each(|v| v.feed(to));
    }
}

impl<T: Digest, const N: usize> Digest for [T; N] {
    fn feed(&self, to: &mut Mixer) {
        self.iter().for_each(|v| v.feed(to));
    }
}

impl<K: Digest, V: Digest> Digest for BTreeMap<K, V> {
    fn feed(&self, to: &mut Mixer) {
        self.len().feed(to);
        for (k, v) in self {
            k.feed(to);
            v.feed(to);
        }
    }
}

impl<A: Digest, B: Digest, C: Digest> Digest for (A, B, C) {
    fn feed(&self, to: &mut Mixer) {
        self.0.feed(to);
        self.1.feed(to);
        self.2.feed(to);
    }
}

impl Digest for EntityId {
    fn feed(&self, to: &mut Mixer) {
        self.0.feed(to);
    }
}

impl Digest for PlayerId {
    fn feed(&self, to: &mut Mixer) {
        self.0.feed(to);
    }
}

impl Digest for Kind {
    fn feed(&self, to: &mut Mixer) {
        match self {
            Self::Unit(u) => u.feed(to),
            Self::Structure(s) => to.add(16 + *s as u64),
        }
    }
}

impl Digest for Activity {
    fn feed(&self, to: &mut Mixer) {
        match self {
            Self::Idle => to.add(0),
            Self::Moving => to.add(1),
            Self::Attacking(id) => {
                to.add(2);
                id.feed(to);
            }
            Self::Harvesting => to.add(3),
            Self::Unloading => to.add(4),
            Self::Constructing(done) => {
                to.add(5);
                done.feed(to);
            }
        }
    }
}

impl Digest for crate::Map {
    fn feed(&self, to: &mut Mixer) {
        self.width.feed(to);
        self.height.feed(to);
        for cell in self.cells() {
            let height = u64::from((cell.elevation + 0.0).to_bits());
            to.add(height << 32 | (cell.ground as u64) << 16 | u64::from(cell.glass));
        }
    }
}

digest_fields!(V2 { x, y } skip {});
digest_fields!(Tile { x, y } skip {});
digest_fields!(Entity { id, owner, kind, pos, facing, aim, hp, activity, cargo, rally }
    skip { prev_pos, prev_facing });
digest_fields!(Production { kind, done_ticks, total_ticks, ready } skip {});
digest_fields!(Player { id, faction, is_ai, credits, power_made, power_used, structure_job,
    unit_queue, defeated } skip {});
digest_fields!(Storm { center, velocity, radius, intensity } skip {});
digest_fields!(SmallSun { owner, from, at, fall } skip { prev_at });
digest_fields!(Crater { at, radius, heat } skip {});
digest_fields!(Rules { difficulty, small_sun } skip {});

impl World {
    /// Sums up everything that can influence later ticks. Two machines that played the
    /// same match get the same number, whatever they run on.
    pub fn digest(&self) -> u64 {
        let mut mixer = Mixer::new();
        self.feed(&mut mixer);
        mixer.finish()
    }
}
