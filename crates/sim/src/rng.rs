use crate::digest::{Digest, Mixer};

/// SplitMix64: tiny, seedable and identical on every target.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Digest for Rng {
    fn feed(&self, to: &mut Mixer) {
        self.0.feed(to);
    }
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut h = self.0;
        h = (h ^ h >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
        h = (h ^ h >> 27).wrapping_mul(0x94D049BB133111EB);
        h ^ h >> 31
    }

    /// Uniform in 0..1.
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }
}
