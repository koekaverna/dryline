//! CPU particle pool; drawing is in `render`.

pub mod render;

use bevy::prelude::*;
use bytemuck::{Pod, Zeroable};

pub const CAPACITY: usize = 24_000;

/// Keep in step with the constants in `particles.wesl`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Glow,
    Smoke,
    Streak,
    Bolt,
    Shard,
    Flash,
    Ring,
    Scorch,
    Pool,
    Chip,
    /// A soft still line of smoke; `axis` is its half length.
    Trail,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Instance {
    pub pos_size: [f32; 4],
    pub axis_rot: [f32; 4],
    pub color: [f32; 4],
    pub params: [f32; 4],
}

#[derive(Clone, Copy)]
pub struct Particle {
    pub pos: Vec3,
    pub vel: Vec3,
    /// Surface normal of a decal, or the half length of a still beam.
    pub axis: Vec3,
    /// Downward acceleration; negative makes hot smoke rise.
    pub gravity: f32,
    pub drag: f32,
    /// Velocity that drag settles towards: the wind.
    pub drift: Vec3,
    /// Negative while waiting to appear.
    pub age: f32,
    pub life: f32,
    pub size: [f32; 2],
    /// Linear HDR colour and opacity at birth and death.
    pub color: [Vec4; 2],
    pub rot: f32,
    pub spin: f32,
    /// Radians per second the horizontal velocity veers, for flying debris.
    pub turn: f32,
    pub shape: Shape,
    pub additive: f32,
    /// Ground height under the particle.
    pub ground: f32,
    pub softness: f32,
    /// Seconds of velocity a streak is drawn across.
    pub stretch: f32,
    /// Fraction of life spent at the birth colour before it starts to change.
    pub hold: f32,
    /// Fraction of life spent fading in.
    pub fade_in: f32,
    /// Stays visible where the local player cannot see.
    pub through_fog: bool,
}

impl Default for Particle {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            vel: Vec3::ZERO,
            axis: Vec3::Y,
            gravity: 0.0,
            drag: 0.0,
            drift: Vec3::ZERO,
            age: 0.0,
            life: 1.0,
            size: [0.2, 0.2],
            color: [Vec4::ONE, Vec4::ONE.with_w(0.0)],
            rot: 0.0,
            spin: 0.0,
            turn: 0.0,
            shape: Shape::Glow,
            additive: 1.0,
            ground: -100.0,
            softness: 0.0,
            stretch: 0.0,
            hold: 0.0,
            fade_in: 0.0,
            through_fog: false,
        }
    }
}

impl Shape {
    /// Lies on the ground, so it is drawn before everything standing on it.
    pub fn is_decal(self) -> bool {
        matches!(self, Shape::Ring | Shape::Scorch | Shape::Pool)
    }
}

impl Particle {
    pub fn instance(&self) -> Instance {
        let t = (self.age / self.life).clamp(0.0, 1.0);
        // Fast out, slow in: puffs burst and then hang.
        let grow = 1.0 - (1.0 - t) * (1.0 - t);
        let size = self.size[0] + (self.size[1] - self.size[0]) * grow;
        let fade = ((t - self.hold) / (1.0 - self.hold).max(1e-3)).max(0.0);
        let mut color = self.color[0].lerp(self.color[1], fade);
        if t < self.fade_in {
            color.w *= t / self.fade_in;
        }
        let axis = if self.stretch > 0.0 { self.vel * (self.stretch * 0.5) } else { self.axis };
        Instance {
            pos_size: self.pos.extend(size).to_array(),
            axis_rot: axis.extend(self.rot).to_array(),
            color: color.to_array(),
            params: [self.shape as u8 as f32, self.additive, self.ground, self.softness],
        }
    }

    fn step(&mut self, dt: f32) -> bool {
        self.age += dt;
        if self.age < 0.0 {
            return true;
        }
        self.vel.y -= self.gravity * dt;
        self.vel = self.drift + (self.vel - self.drift) / (1.0 + self.drag * dt);
        self.pos += self.vel * dt;
        self.rot += self.spin * dt;
        if self.turn != 0.0 {
            let (s, c) = (self.turn * dt).sin_cos();
            self.vel = Vec3::new(self.vel.x * c - self.vel.z * s, self.vel.y, self.vel.x * s + self.vel.z * c);
        }
        // Falling things bounce once or twice and settle.
        if self.gravity > 0.0 && self.pos.y < self.ground + 0.02 {
            self.pos.y = self.ground + 0.02;
            self.vel = Vec3::new(self.vel.x * 0.5, -self.vel.y * 0.3, self.vel.z * 0.5);
            self.spin *= 0.4;
        }
        self.age < self.life
    }
}

#[derive(Resource, Default)]
pub struct Particles {
    pub live: Vec<Particle>,
}

impl Particles {
    /// Silently drops once the budget is spent.
    pub fn spawn(&mut self, p: Particle) {
        if self.live.len() < CAPACITY {
            self.live.push(p);
        }
    }

    pub fn update(&mut self, dt: f32) {
        // Paused: even a zero step would keep damping whatever has landed.
        if dt <= 0.0 {
            return;
        }
        self.live.retain_mut(|p| p.step(dt));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pool_holds_its_budget_and_empties() {
        let mut pool = Particles::default();
        for _ in 0..CAPACITY + 100 {
            pool.spawn(Particle::default());
        }
        assert_eq!(pool.live.len(), CAPACITY);
        pool.update(2.0);
        assert!(pool.live.is_empty());
    }

    /// Run with `-- --nocapture` to see the CPU cost of a full pool.
    #[test]
    fn cost_of_twenty_thousand() {
        let mut pool = Particles::default();
        for _ in 0..20_000 {
            pool.spawn(Particle { life: 1e6, vel: Vec3::ONE, gravity: 1.0, drag: 1.0, ..default() });
        }
        let mut out = Vec::new();
        let start = std::time::Instant::now();
        for _ in 0..200 {
            pool.update(1.0 / 60.0);
            out.clear();
            out.extend(pool.live.iter().map(Particle::instance));
            std::hint::black_box(&out);
        }
        println!("update + instances for 20k: {:?} per frame", start.elapsed() / 200);
    }
}
