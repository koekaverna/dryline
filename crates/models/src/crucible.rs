//! The Crucible's state on screen: the silo doors, the missile coming up, what holds it
//! and the lights.

use dryline_view::missile::PAD;

use crate::pose;

/// Tilt of the arms with no missile to hold, and when a launch throws them wide.
const ARM_OPEN: f32 = 0.38;
const ARM_THROWN: f32 = 0.62;
/// How far the umbilical booms swing aside and the hold-down claws fold out.
const BOOM_SWUNG: f32 = 1.25;
const CLAMP_FOLDED: f32 = 1.9;
/// Height the missile climbs out of its shaft; its nose ends up below the floor.
const DEPTH: f32 = 3.5;
/// Charge at which the doors are open, the missile is up, and it is held.
const DOORS: f32 = 0.05;
const UP: f32 = 0.66;
const HELD: f32 = 0.74;
/// Seconds after a launch until the pad is cold and the silo shuts.
const AFTERMATH: f32 = 7.0;

fn ramp(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub struct Silo {
    /// How far construction has come, 0 to 1.
    pub grown: f32,
    built: bool,
    /// Seconds since the last launch.
    since: f32,
    charge: f32,
    powered: bool,
    /// Arm and boom angle from closed, and claw angle from gripping, in radians.
    pub arm: f32,
    pub boom: f32,
    pub clamp: f32,
    /// 0 shut to 1 open.
    pub door: f32,
    /// Brightness of the floodlights and of the red beacons, 0 to 1.
    pub lamps: f32,
    pub beacon: f32,
    /// Heat left on the pad by a launch, 0 to 1.
    pub heat: f32,
}

impl Default for Silo {
    fn default() -> Self {
        Self {
            grown: 1.0,
            built: false,
            since: AFTERMATH,
            charge: 0.0,
            powered: true,
            arm: ARM_OPEN,
            boom: BOOM_SWUNG,
            clamp: CLAMP_FOLDED,
            door: 0.0,
            lamps: 0.0,
            beacon: 0.0,
            heat: 0.0,
        }
    }
}

impl Silo {
    /// How far a tall part that starts rising at construction share `from`, `depth`
    /// tiles long, is still under the deck.
    pub fn still_down(&self, from: f32, depth: f32) -> f32 {
        depth * (1.0 - ramp(from, 1.0, self.grown))
    }

    pub fn launch(&mut self) {
        self.since = 0.0;
    }

    /// `charge` is `None` while under construction.
    pub fn run(&mut self, charge: Option<f32>, powered: bool, dt: f32, time: f32) {
        // A new model takes its pose at once.
        let fresh = !self.built && charge.is_some();
        self.built = charge.is_some();
        self.charge = charge.unwrap_or(0.0);
        self.powered = powered;
        self.since = (self.since + dt).min(AFTERMATH);
        let launching = self.since < AFTERMATH;

        let held = if launching {
            0.0
        } else {
            ramp(UP, HELD, self.charge)
        };
        let door = f32::from(u8::from(
            self.built && (launching && self.since < AFTERMATH - 1.0 || self.charge > 0.004),
        ));
        // Starved machinery stops where it is, but a launch already under way finishes.
        let pace = if fresh {
            f32::MAX
        } else if powered || launching {
            dt
        } else {
            0.0
        };
        let throw = self.since < 2.0;
        self.arm = pose::approach(
            self.arm,
            if throw {
                ARM_THROWN
            } else {
                ARM_OPEN * (1.0 - held)
            },
            pace * if throw { 5.0 } else { 0.35 },
        );
        self.boom = pose::approach(
            self.boom,
            BOOM_SWUNG * (1.0 - held),
            pace * if launching { 4.0 } else { 0.8 },
        );
        self.clamp = pose::approach(
            self.clamp,
            CLAMP_FOLDED * (1.0 - held),
            pace * if launching { 8.0 } else { 1.2 },
        );
        self.door = pose::approach(self.door, door, pace * 0.9);

        self.heat = if !launching {
            0.0
        } else if self.since < 0.8 {
            self.since / 0.8
        } else {
            ((1.8 - self.since) / 2.2).exp().min(1.0) * ramp(0.0, 1.5, AFTERMATH - self.since)
        };

        // Starved: mostly dark, with a stutter.
        let flicker = (time * 23.0).sin() + (time * 7.3).sin() + (time * 41.0).sin() > 1.2;
        let fed = if powered {
            1.0
        } else if flicker {
            0.4
        } else {
            0.0
        };
        let built = f32::from(u8::from(self.built));
        self.lamps = built * fed * (0.3 + 0.7 * self.charge);
        self.beacon = built
            * if !powered {
                // A slow amber blink, so that an outage shows from afar.
                f32::from(u8::from((time * 0.4).fract() < 0.6))
            } else if self.ready() {
                // Hard on, hard off.
                f32::from(u8::from((time * 1.1).fract() < 0.55))
            } else {
                0.3 * ramp(DOORS, UP, self.charge)
            };
    }

    /// Full and fed: the state an enemy has to notice.
    pub fn ready(&self) -> bool {
        self.charge >= 1.0 && self.powered && self.since >= AFTERMATH
    }

    /// Height of the standing missile's nozzle above the ground; `None` while there is
    /// none to see.
    pub fn missile(&self) -> Option<f32> {
        let rise = ramp(DOORS, UP, self.charge);
        (self.built && rise > 0.0).then(|| PAD - DEPTH * (1.0 - rise))
    }

    /// Frost on the cold tank as it is fuelled, 0 to 1.
    pub fn frost(&self) -> f32 {
        ramp(UP, 0.98, self.charge)
    }

    /// Mesh tag bits the shader reads.
    pub fn tag(&self) -> u32 {
        lights(self.lamps, self.beacon, self.heat) | u32::from(!self.powered) << 29
    }
}

/// Tag bits of a mesh whose lights and hot glass the game drives: `lamps` doubles as the
/// frost on a missile, `heat` is its nozzle.
pub fn lights(lamps: f32, beacon: f32, heat: f32) -> u32 {
    let step = |v: f32| (v.clamp(0.0, 1.0) * 63.0).round() as u32;
    step(lamps) << 10 | step(beacon) << 16 | 1 << 22 | step(heat) << 23
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(s: &mut Silo, charge: f32, powered: bool) {
        for i in 0..400 {
            s.run(Some(charge), powered, 0.05, i as f32 * 0.05);
        }
    }

    #[test]
    fn empty_is_shut_and_full_stands_held() {
        let mut s = Silo::default();
        settle(&mut s, 0.0, true);
        assert_eq!(
            (s.door, s.missile(), s.arm, s.ready()),
            (0.0, None, ARM_OPEN, false)
        );
        settle(&mut s, 0.4, true);
        let tail = s.missile().expect("on its way up");
        assert!(s.door == 1.0 && tail < PAD && tail > PAD - DEPTH && s.arm == ARM_OPEN);
        settle(&mut s, 1.0, true);
        assert_eq!(
            (s.missile(), s.arm, s.boom, s.clamp, s.frost()),
            (Some(PAD), 0.0, 0.0, 0.0, 1.0)
        );
        assert!(s.ready());
    }

    #[test]
    fn starved_is_dark_and_still() {
        let mut s = Silo::default();
        settle(&mut s, 0.3, true);
        let pose = (s.arm, s.door, s.missile());
        s.run(Some(0.3), false, 1.0, 0.0);
        assert_eq!((s.arm, s.door, s.missile()), pose);
        assert_eq!((s.lamps, s.beacon), (0.0, 1.0));
        assert_ne!(s.tag() & 1 << 29, 0);
    }

    #[test]
    fn a_launch_opens_everything_glows_and_shuts_again() {
        let mut s = Silo::default();
        settle(&mut s, 1.0, true);
        s.launch();
        for _ in 0..16 {
            s.run(Some(0.0), true, 0.05, 0.0);
        }
        assert_eq!(s.missile(), None, "the flying one has taken over");
        assert!(s.arm > ARM_OPEN && s.boom == BOOM_SWUNG && s.clamp == CLAMP_FOLDED);
        assert!(s.heat > 0.9 && s.door == 1.0);
        settle(&mut s, 0.0, true);
        assert_eq!((s.door, s.heat, s.arm), (0.0, 0.0, ARM_OPEN));
    }
}
