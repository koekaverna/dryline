//! The shape of the Small Sun's cloud over its life: a fireball that lifts off,
//! rolls into a ring, draws a stem up after it and drifts apart. The shaders
//! build the mushroom from these few lengths, in tiles.

/// Seconds until the last of the cloud is gone.
pub const LIFE: f32 = 22.0;
/// Degrees the axis leans away from the camera, so that stem and cap both show.
pub const LEAN: f32 = 42.0;

/// The cloud at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mushroom {
    /// Height of the rolling ring's centre along the axis.
    pub cap: f32,
    /// Radius of that ring, and of its cross-section. A ring of radius nought is
    /// the fireball.
    pub ring: f32,
    pub tube: f32,
    /// Radius of the stem, and how far up to the cap it has been drawn.
    pub stem: f32,
    pub drawn: f32,
    /// Reach and height of the dust running out over the ground.
    pub surge: f32,
    pub surge_height: f32,
    /// Heat of the fire inside: above one it is white, at nought it is out.
    pub heat: f32,
    /// Opacity per tile of smoke.
    pub density: f32,
}

/// `value` of each (seconds, value) key, straight between them.
fn keys(table: &[(f32, f32)], age: f32) -> f32 {
    match table.windows(2).find(|w| age < w[1].0) {
        Some(w) => w[0].1 + (w[1].1 - w[0].1) * ((age - w[0].0) / (w[1].0 - w[0].0)).max(0.0),
        None => table.last().map_or(0.0, |k| k.1),
    }
}

impl Mushroom {
    pub fn at(age: f32) -> Self {
        let k = |table: &[(f32, f32)]| keys(table, age);
        Self {
            cap: k(&[(0.0, 0.3), (0.3, 1.1), (1.0, 2.0), (2.0, 3.2), (3.5, 4.2), (6.0, 4.7), (9.0, 4.9), (LIFE, 5.5)]),
            ring: k(&[(0.0, 0.0), (0.8, 0.1), (2.0, 1.1), (3.5, 1.6), (6.0, 1.8), (9.0, 1.95), (LIFE, 2.7)]),
            tube: k(&[(0.0, 0.7), (0.12, 1.9), (0.5, 2.8), (1.0, 3.0), (2.0, 1.9), (3.5, 1.5), (9.0, 1.42), (LIFE, 1.65)]),
            stem: k(&[(0.7, 0.0), (1.6, 1.15), (3.5, 1.02), (9.0, 0.95), (LIFE, 0.7)]),
            drawn: k(&[(0.7, 0.0), (2.6, 1.0)]),
            surge: 2.0 + 6.5 * (1.0 - (-age * 0.55).exp()),
            surge_height: k(&[(0.0, 0.2), (0.4, 1.0), (2.0, 1.2), (3.5, 1.15), (6.0, 0.85), (12.0, 0.4), (LIFE, 0.2)]),
            heat: k(&[(0.0, 1.5), (0.2, 1.25), (0.6, 1.0), (1.2, 0.82), (2.0, 0.66), (3.5, 0.49), (6.0, 0.35), (9.0, 0.23), (12.0, 0.0)]),
            density: k(&[(0.0, 6.0), (6.0, 5.0), (9.0, 2.0), (10.5, 0.7), (12.0, 0.35), (16.0, 0.16), (LIFE, 0.0)]),
        }
    }
}
