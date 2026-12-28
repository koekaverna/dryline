//! Seedless value and cell noise, optionally periodic so it can fill tiling textures.

use bevy::math::{IVec3, Vec2, Vec3};

pub fn hash(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 0..1. `period` wraps the lattice; 0 means unbounded.
pub fn value(p: Vec2, period: i32) -> f32 {
    let cell = p.floor();
    let (x, y) = (cell.x as i32, cell.y as i32);
    let (tx, ty) = (ease(p.x - cell.x), ease(p.y - cell.y));
    let at = |x: i32, y: i32| {
        if period > 0 { hash(x.rem_euclid(period), y.rem_euclid(period), 0) } else { hash(x, y, 0) }
    };
    lerp(
        lerp(at(x, y), at(x + 1, y), tx),
        lerp(at(x, y + 1), at(x + 1, y + 1), tx),
        ty,
    )
}

pub fn value3(p: Vec3, period: i32) -> f32 {
    let cell = p.floor();
    let c = cell.as_ivec3();
    let f = p - cell;
    let at = |x: i32, y: i32, z: i32| {
        hash((c.x + x).rem_euclid(period), (c.y + y).rem_euclid(period), (c.z + z).rem_euclid(period))
    };
    let plane = |z| {
        lerp(
            lerp(at(0, 0, z), at(1, 0, z), ease(f.x)),
            lerp(at(0, 1, z), at(1, 1, z), ease(f.x)),
            ease(f.y),
        )
    };
    lerp(plane(0), plane(1), ease(f.z))
}

/// Fractal value noise, 0..1. Periodic when `period > 0` (period of the first octave).
pub fn fbm(p: Vec2, octaves: u32, period: i32) -> f32 {
    let (mut sum, mut total, mut amp, mut scale) = (0.0, 0.0, 0.5, 1);
    for o in 0..octaves {
        let offset = Vec2::new(17.3, 5.9) * o as f32;
        // Periodic noise cannot be offset by fractions, or the edges stop matching.
        let offset = if period > 0 { offset.floor() } else { offset };
        sum += value(p * scale as f32 + offset, period * scale) * amp;
        total += amp;
        amp *= 0.5;
        scale *= 2;
    }
    sum / total
}

/// Periodic Voronoi: (distance to nearest site, distance to the cell border, cell id).
pub fn voronoi(p: Vec2, period: i32) -> (f32, f32, f32) {
    let cell = p.floor().as_ivec2();
    let (mut d1, mut d2, mut id) = (f32::MAX, f32::MAX, 0.0);
    for dy in -2..=2 {
        for dx in -2..=2 {
            let (x, y) = (cell.x + dx, cell.y + dy);
            let (wx, wy) = (x.rem_euclid(period), y.rem_euclid(period));
            let site = Vec2::new(x as f32 + hash(wx, wy, 1), y as f32 + hash(wx, wy, 2));
            let d = site.distance(p);
            if d < d1 {
                (d2, d1, id) = (d1, d, hash(wx, wy, 3));
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1, d2 - d1, id)
}

/// Periodic 3D cell noise: one feature point in each of `n`^3 cells.
pub struct Cells {
    n: i32,
    points: Vec<Vec3>,
}

impl Cells {
    pub fn new(n: i32) -> Self {
        let points = (0..n * n * n)
            .map(|i| {
                let (x, y, z) = (i % n, i / n % n, i / (n * n));
                Vec3::new(hash(x, y, z + 101), hash(x, y, z + 211), hash(x, y, z + 307))
            })
            .collect();
        Self { n, points }
    }

    /// Rounded lumps with sharp creases: 1 at a feature point, 0 far from all.
    /// `p` repeats every unit.
    pub fn puff(&self, p: Vec3) -> f32 {
        let n = self.n;
        let p = p * n as f32;
        let cell = p.floor().as_ivec3();
        let mut best = f32::MAX;
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let c = cell + IVec3::new(dx, dy, dz);
                    let i = c.x.rem_euclid(n) + n * (c.y.rem_euclid(n) + n * c.z.rem_euclid(n));
                    best = best.min((c.as_vec3() + self.points[i as usize]).distance_squared(p));
                }
            }
        }
        (1.0 - best).max(0.0)
    }
}
