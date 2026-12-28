//! Shared state of the visual effects and the basic ingredients they are built from.

pub mod ambient;
pub mod explosions;
pub mod lightning;
pub mod smallsun;
pub mod storm;
pub mod weapons;

use std::f32::consts::TAU;

use bevy::prelude::*;
use dryline_sim::{Ground, Tile, V2, Visibility};
use dryline_view::Sim;

use crate::audio::Sfx;
use crate::particles::{Particle, Particles, Shape};

pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Vec4 {
    Vec4::new(r, g, b, a)
}

/// A short-lived light.
pub struct Flash {
    pub pos: Vec3,
    pub color: Color,
    pub lumens: f32,
    pub life: f32,
    pub through_fog: bool,
}

pub struct Sound {
    pub sfx: Sfx,
    pub pos: Option<Vec3>,
    pub gain: f32,
    pub delay: f32,
    pub through_fog: bool,
}

/// Small, fast, seedless randomness: effects never feed back into the sim.
pub struct Rand(u32);

impl Default for Rand {
    fn default() -> Self {
        Self(0x9E37_79B9)
    }
}

impl Rand {
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
    pub fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
    pub fn angle(&mut self) -> f32 {
        self.unit() * TAU
    }
    /// A horizontal direction.
    pub fn flat(&mut self) -> Vec3 {
        let a = self.angle();
        Vec3::new(a.cos(), 0.0, a.sin())
    }
    pub fn in_ball(&mut self) -> Vec3 {
        Vec3::new(self.signed(), self.signed(), self.signed()) * 0.66
    }
    /// How many whole things a fractional rate yields this time.
    pub fn count(&mut self, expected: f32) -> usize {
        (expected + self.unit()) as usize
    }
}

/// What lies under a point.
#[derive(Clone, Copy)]
pub struct Surface {
    pub height: f32,
    pub normal: Vec3,
    pub ground: Ground,
}

pub fn surface(sim: &Sim, x: f32, z: f32) -> Surface {
    let map = &sim.world.map;
    let h = |x: f32, z: f32| map.elevation(V2::new(x, z));
    let ground = map.get(Tile::containing(V2::new(x, z))).map_or(Ground::Sand, |c| c.ground);
    let normal = Vec3::new(h(x - 0.4, z) - h(x + 0.4, z), 0.8, h(x, z - 0.4) - h(x, z + 0.4));
    Surface { height: h(x, z), normal: normal.normalize(), ground }
}

pub fn visible(sim: &Sim, pos: Vec3) -> bool {
    sim.world.visibility(sim.local, Tile::containing(V2::new(pos.x, pos.z))) == Visibility::Visible
}

/// Dust thrown up by each kind of ground.
pub fn dust_color(ground: Ground) -> Vec3 {
    match ground {
        Ground::Sand => Vec3::new(0.72, 0.47, 0.22),
        Ground::Dune => Vec3::new(0.82, 0.53, 0.23),
        Ground::Rock | Ground::Cliff => Vec3::new(0.27, 0.2, 0.16),
    }
}

#[derive(Resource, Default)]
pub struct Fx {
    pub particles: Particles,
    pub flashes: Vec<Flash>,
    pub sounds: Vec<Sound>,
    /// Ground position and strength of jolts to the camera.
    pub jolts: Vec<(Vec3, f32)>,
    /// Lasting shake of a great burst, felt even out of sight.
    pub quake: f32,
    pub rng: Rand,
    /// Combat heat for the music, decaying.
    pub heat: f32,
    /// How much of the particle budget `Quality` takes away.
    thinned: f32,
}

impl Fx {
    pub fn set_detail(&mut self, detail: f32) {
        self.thinned = 1.0 - detail;
    }

    pub fn detail(&self) -> f32 {
        1.0 - self.thinned
    }

    /// Pieces for one burst at this quality; never none where some were asked.
    pub fn amount(&self, full: usize) -> usize {
        ((full as f32 * self.detail()).round() as usize).max(full.min(1))
    }

    /// Pieces this frame from a steady stream of `expected` at full quality.
    pub fn count(&mut self, expected: f32) -> usize {
        let expected = expected * self.detail();
        self.rng.count(expected)
    }

    pub fn spawn(&mut self, p: Particle) {
        self.particles.spawn(p);
    }

    pub fn sound(&mut self, sfx: Sfx, pos: Vec3, gain: f32) {
        self.sounds.push(Sound { sfx, pos: Some(pos), gain, delay: 0.0, through_fog: false });
    }

    pub fn flash(&mut self, pos: Vec3, color: Color, lumens: f32, life: f32) {
        self.flashes.push(Flash { pos, color, lumens, life, through_fog: false });
    }

    /// A lit puff that swells, drifts and thins out.
    #[allow(clippy::too_many_arguments)]
    pub fn puff(&mut self, pos: Vec3, vel: Vec3, rgb: Vec3, alpha: f32, size: [f32; 2], life: f32, ground: f32) {
        let rot = self.rng.angle();
        let spin = self.rng.signed() * 0.6;
        self.spawn(Particle {
            pos,
            vel,
            drag: 1.8,
            gravity: -0.08,
            life,
            size,
            color: [rgb.extend(alpha), (rgb * 1.1).extend(0.0)],
            rot,
            spin,
            shape: Shape::Smoke,
            additive: 0.0,
            ground,
            softness: size[0] * 0.8,
            fade_in: 0.08,
            ..default()
        });
    }

    /// Hot streaks that fly out and fall.
    pub fn sparks(&mut self, at: Vec3, count: usize, speed: f32, rgb: Vec3, ground: f32) {
        for _ in 0..self.amount(count) {
            let dir = (self.rng.flat() + Vec3::Y * self.rng.range(0.2, 1.4)).normalize();
            let vel = dir * speed * self.rng.range(0.35, 1.0);
            let life = self.rng.range(0.25, 0.7);
            self.spawn(Particle {
                pos: at,
                vel,
                gravity: 9.0,
                drag: 1.0,
                life,
                size: [0.035, 0.015],
                color: [rgb.extend(1.0), (rgb * Vec3::new(0.5, 0.15, 0.05)).extend(0.0)],
                shape: Shape::Streak,
                stretch: 0.09,
                ground,
                ..default()
            });
        }
    }

    /// A crown of sand: heavy grains arcing up and a low ring of dust rolling out.
    pub fn plume(&mut self, at: Vec3, scale: f32, surface: Surface) {
        let rgb = dust_color(surface.ground);
        let soft = if surface.ground == Ground::Rock { 0.4 } else { 1.0 };
        let y = surface.height;
        for _ in 0..self.amount((10.0 * scale * soft) as usize + 3) {
            let dir = self.rng.flat();
            let up = self.rng.range(0.8, 2.8) * scale.sqrt() * soft;
            let pos = Vec3::new(at.x, y + 0.1, at.z) + dir * self.rng.range(0.0, 0.3) * scale;
            let vel = dir * self.rng.range(0.3, 1.2) * scale + Vec3::Y * up;
            let size = self.rng.range(0.14, 0.26) * scale;
            let life = self.rng.range(0.6, 1.3);
            self.puff(pos, vel, rgb, 0.75 * soft, [size, size * 2.6], life, y);
        }
        for i in 0..(14.0 * scale) as usize {
            let a = i as f32 / (14.0 * scale) * TAU + self.rng.signed() * 0.3;
            let dir = Vec3::new(a.cos(), 0.0, a.sin());
            let pos = Vec3::new(at.x, y + 0.08, at.z) + dir * 0.25 * scale;
            let speed = self.rng.range(1.8, 3.2) * scale;
            self.puff(pos, dir * speed, rgb * 1.1, 0.45 * soft, [0.12 * scale, 0.45 * scale], 0.9, y);
        }
        // Grains.
        for _ in 0..self.amount((24.0 * scale * soft) as usize) {
            let dir = self.rng.flat();
            let vel = dir * self.rng.range(0.4, 2.4) * scale + Vec3::Y * self.rng.range(1.5, 4.5) * scale.sqrt();
            let life = self.rng.range(0.5, 1.1);
            self.spawn(Particle {
                pos: Vec3::new(at.x, y + 0.05, at.z),
                vel,
                gravity: 9.0,
                life,
                size: [0.028, 0.02],
                color: [(rgb * 0.45).extend(1.0), (rgb * 0.45).extend(0.6)],
                shape: Shape::Chip,
                additive: 0.0,
                spin: 9.0,
                ground: y,
                ..default()
            });
        }
    }

    pub fn debris(&mut self, at: Vec3, count: usize, speed: f32, ground: f32) {
        for _ in 0..self.amount(count) {
            let dir = self.rng.flat();
            let vel = dir * self.rng.range(0.3, 1.0) * speed + Vec3::Y * self.rng.range(0.6, 1.5) * speed;
            let size = self.rng.range(0.02, 0.075);
            let life = self.rng.range(1.2, 2.6);
            let spin = self.rng.signed() * 14.0;
            self.spawn(Particle {
                pos: at,
                vel,
                gravity: 9.0,
                drag: 0.4,
                life,
                size: [size, size],
                color: [rgba(0.075, 0.05, 0.038, 1.0), rgba(0.075, 0.05, 0.038, 0.0)],
                hold: 0.75,
                spin,
                shape: Shape::Chip,
                additive: 0.0,
                ground,
                ..default()
            });
        }
    }

    /// A flat mark or glow that follows the slope, for the caller to adjust and spawn.
    #[allow(clippy::too_many_arguments)]
    pub fn decal(&mut self, shape: Shape, at: Vec3, surface: Surface, size: [f32; 2], color: [Vec4; 2], additive: f32, life: f32) -> Particle {
        let rot = self.rng.angle();
        Particle {
            pos: Vec3::new(at.x, surface.height + 0.03, at.z),
            axis: surface.normal,
            life,
            size,
            color,
            rot,
            shape,
            additive,
            ..default()
        }
    }

    pub fn scorch(&mut self, at: Vec3, surface: Surface, radius: f32) {
        let dark = rgba(0.02, 0.012, 0.008, 0.82);
        let mark = self.decal(Shape::Scorch, at, surface, [radius * 0.8, radius], [dark, dark.with_w(0.0)], 0.0, 45.0);
        self.spawn(Particle { hold: 0.6, ..mark });
    }

    /// The bright instant at the heart of a blast or a muzzle.
    pub fn burst(&mut self, at: Vec3, size: f32, rgb: Vec3, life: f32) {
        let rot = self.rng.angle();
        self.spawn(Particle {
            pos: at,
            life,
            size: [size, size * 1.35],
            color: [rgb.extend(1.0), (rgb * 0.5).extend(0.0)],
            rot,
            shape: Shape::Flash,
            ..default()
        });
        self.spawn(Particle {
            pos: at,
            life: life * 1.8,
            size: [size * 1.8, size * 2.4],
            color: [(rgb * 0.18).extend(0.5), Vec4::ZERO],
            ..default()
        });
    }
}
