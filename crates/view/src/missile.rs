//! Where the missile that carries a Small Sun is. One path for its model, its
//! light, its smoke and its sound.

use bevy::prelude::*;
use dryline_sim::sun::FALL;
use dryline_sim::{SmallSun, TICK_SECONDS, V2};

use crate::Sim;

/// From nozzle to nose tip, in tiles.
pub const LENGTH: f32 = 3.2;
/// Height of the nozzle above the ground while it stands in its Crucible.
pub const PAD: f32 = 0.35;
/// Seconds the engine burns before the missile lifts.
pub const IGNITION: f32 = 0.8;
/// Seconds after the launch when it has left the sky, and when it is back.
pub const GONE: f32 = 3.6;
pub const BACK: f32 = 7.0;
/// Climb in tiles per second squared.
const CLIMB: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Missile {
    /// The nozzle.
    pub tail: Vec3,
    /// Unit vector from the nozzle to the nose, which is also the way it flies.
    pub nose: Vec3,
    /// Engine, 0 to 1. It coasts down with the engine nearly out.
    pub thrust: f32,
    pub rising: bool,
}

impl Missile {
    pub fn tip(&self) -> Vec3 {
        self.tail + self.nose * LENGTH
    }
}

/// `None` while it is too high to see. `from` and `to` are points on the ground.
pub fn flight(from: Vec3, to: Vec3, fall: f32) -> Option<Missile> {
    let t = fall.clamp(0.0, 1.0) * FALL;
    if t < GONE {
        let up = (t - IGNITION).max(0.0);
        let over = (to - from).with_y(0.0).normalize_or_zero();
        // It starts to lean towards its target only when it is well clear.
        let drift = 0.45 * up.powi(3);
        let tail = from + Vec3::Y * (PAD + 0.5 * CLIMB * up * up) + over * drift;
        let nose = (Vec3::Y * CLIMB * up.max(0.01) + over * 1.35 * up * up).normalize();
        return Some(Missile { tail, nose, thrust: (t / IGNITION).min(1.0), rising: true });
    }
    if t < BACK {
        return None;
    }
    // It always comes in from an upper corner of the screen, on the side it was
    // launched from, so the camera sees its flank and it never crosses the lens.
    let side = if from.x > to.x { 1.0 } else { -1.0 };
    let nose = Vec3::new(-side * 0.55, -1.0, 0.35).normalize();
    let left = FALL - t;
    let tip = to - nose * left * (8.0 + 3.8 * left);
    Some(Missile { tail: tip - nose * LENGTH, nose, thrust: 0.25, rising: false })
}

impl Sim {
    /// This frame's target on the ground and progress of the fall.
    pub fn sun_moment(&self, sun: &SmallSun) -> (Vec3, f32) {
        let at: V2 = sun.prev_at + (sun.at - sun.prev_at) * self.alpha;
        let fall = sun.fall + (self.alpha - 1.0) * TICK_SECONDS / FALL;
        (self.ground(at), fall.clamp(0.0, 1.0))
    }

    /// This frame's missile, if it is low enough to see.
    pub fn missile(&self, sun: &SmallSun) -> Option<Missile> {
        let (to, fall) = self.sun_moment(sun);
        flight(self.ground(sun.from), to, fall)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FROM: Vec3 = Vec3::new(10.0, 1.0, 12.0);

    fn targets() -> [Vec3; 4] {
        [Vec3::new(50.0, 0.5, 48.0), Vec3::new(3.0, 1.0, 60.0), Vec3::new(40.0, 0.0, 2.0), FROM]
    }

    #[test]
    fn stands_on_its_pad_and_lands_nose_first_on_the_target() {
        for to in targets() {
            let start = flight(FROM, to, 0.0).expect("on the pad");
            assert!(start.tail.distance(FROM + Vec3::Y * PAD) < 1e-4 && start.nose.y > 0.999);
            let end = flight(FROM, to, 1.0).expect("at the target");
            assert!(end.tip().distance(to) < 1e-3 && end.nose.y < -0.8);
        }
    }

    #[test]
    fn flies_smoothly_above_ground_the_way_it_points() {
        const STEP: f32 = 0.001;
        for to in targets() {
            for i in 0..1000 {
                let (a, b) = (flight(FROM, to, i as f32 * STEP), flight(FROM, to, (i + 1) as f32 * STEP));
                let (Some(a), Some(b)) = (a, b) else { continue };
                let moved = b.tail - a.tail;
                assert!(moved.length() < 0.6, "{to} jumps {moved} at {i}");
                assert!(b.tail.y.min(b.tip().y) > to.y.min(FROM.y) - 1e-3, "{to} under the ground at {i}");
                assert!((a.nose.length() - 1.0).abs() < 1e-4);
                if moved.length() > 0.05 {
                    assert!(moved.normalize().dot(b.nose) > 0.98, "{to} flies sideways at {i}");
                }
            }
        }
    }

    #[test]
    fn leaves_the_sky_high_up() {
        let to = targets()[0];
        assert!(flight(FROM, to, GONE / FALL - 0.001).expect("still rising").tail.y > 40.0);
        assert_eq!(flight(FROM, to, 0.5), None);
        assert!(flight(FROM, to, BACK / FALL + 0.001).expect("back").tail.y > 40.0);
    }
}
