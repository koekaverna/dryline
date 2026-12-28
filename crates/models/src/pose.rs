//! Pure maths behind the animation.

use std::f32::consts::{PI, TAU};

use bevy::math::Vec2;

pub fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// Interpolates along the shortest arc.
pub fn lerp_angle(from: f32, to: f32, t: f32) -> f32 {
    from + wrap(to - from) * t
}

pub fn approach(value: f32, target: f32, step: f32) -> f32 {
    value + (target - value).clamp(-step, step)
}

/// Two-bone leg in a side view (x forward, y up). Returns the rotations of thigh and
/// shin from their rest directions, the shin's relative to the thigh, so that the ankle
/// lands on `target` (relative to the hip) with the joint bent backwards.
pub fn leg(thigh: Vec2, shin: Vec2, target: Vec2) -> (f32, f32) {
    let (a, b) = (thigh.length(), shin.length());
    let d = target.length().clamp((a - b).abs() + 1e-3, a + b - 1e-3);
    let reach = target.normalize_or(Vec2::NEG_Y) * d;
    let bend = ((a * a + d * d - b * b) / (2.0 * a * d))
        .clamp(-1.0, 1.0)
        .acos();
    let upper = reach.to_angle() - bend;
    let lower = (reach - Vec2::from_angle(upper) * a).to_angle();
    let hip = wrap(upper - thigh.to_angle());
    (hip, wrap(lower - shin.to_angle() - hip))
}

/// Foot offset (forward, lift) after `travelled` tiles, for a walk that keeps the
/// planted foot still on the ground.
pub fn step(travelled: f32, offset: f32) -> Vec2 {
    const CYCLE: f32 = 0.7;
    const PLANTED: f32 = 0.6;
    const LIFT: f32 = 0.12;
    let reach = CYCLE * PLANTED / 2.0;
    let p = (travelled / CYCLE + offset).rem_euclid(1.0);
    if p < PLANTED {
        Vec2::new(reach - p * CYCLE, 0.0)
    } else {
        let s = (p - PLANTED) / (1.0 - PLANTED);
        Vec2::new(reach * -(s * PI).cos(), (s * PI).sin() * LIFT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_take_the_short_way() {
        assert!((lerp_angle(3.0, -3.0, 0.5).abs() - PI).abs() < 1e-4);
        assert!((lerp_angle(0.2, -0.2, 0.5)).abs() < 1e-6);
    }

    #[test]
    fn leg_reaches_its_target_and_rests_at_rest() {
        let (thigh, shin) = (Vec2::new(-0.25, -0.29), Vec2::new(0.29, -0.36));
        let (hip, knee) = leg(thigh, shin, thigh + shin);
        assert!(hip.abs() < 1e-4 && knee.abs() < 1e-4);
        for target in [
            Vec2::new(0.2, -0.5),
            Vec2::new(-0.15, -0.6),
            Vec2::new(0.04, -0.4),
        ] {
            let (hip, knee) = leg(thigh, shin, target);
            let joint = Vec2::from_angle(hip).rotate(thigh);
            let ankle = joint + Vec2::from_angle(hip + knee).rotate(shin);
            assert!(ankle.distance(target) < 1e-3, "{ankle} != {target}");
            assert!(joint.perp_dot(target) > 0.0, "knee must bend backwards");
        }
    }

    #[test]
    fn planted_foot_moves_back_as_fast_as_the_body_moves_forward() {
        let (a, b) = (step(0.05, 0.0), step(0.15, 0.0));
        assert!((a.x - b.x - 0.1).abs() < 1e-5 && a.y == 0.0 && b.y == 0.0);
        assert!(step(0.69, 0.0).distance(step(0.71, 0.0)) < 0.05);
    }
}
