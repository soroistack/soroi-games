//! The slide: how the tyres let go, how much of the corner they still pull and how they catch the car again.

use super::{Car, DT, ICE_BITE, ICE_TURN};
use crate::Input;
use crate::math::{approach, exp};
use crate::track::Surface;

// The feel of a slide is these numbers. Slide more and turn less: OPEN down, BUILD up. Turn more: TIGHT up, BUILD down.

/// How much of their pull the sliding tyres have when a slide starts, and after a long hold of the steering.
const OPEN: f64 = 0.33;
const TIGHT: f64 = 1.06;
/// Seconds of full steering from the first to the second, and back again after letting go.
const BUILD: f64 = 1.8;
const FADE: f64 = 0.45;
/// How much faster the car comes around on the brake alone, without the gas: that is how a late driver saves the corner.
const BRAKED: f64 = 3.0;
/// Seconds until the slide takes the corner at all, and until it lets go of it, wide and tight. The first of these two
/// is what holds a wide slide between short taps on a key.
const TAKE: f64 = 0.16;
const GIVE: (f64, f64) = (0.40, 0.10);
/// Nose-in angle a slide goes for at the start, after a long hold, and what the brake adds.
const ANGLE_OPEN: f64 = 0.46;
const ANGLE_TIGHT: f64 = 0.62;
const ANGLE_BRAKE: f64 = 0.10;

/// How much of the bend the front tyres still make while the nose swings in.
const FRONT: f64 = 0.6;
/// The nose-in angle where sliding tyres pull well. With less the path hardly bends.
const LEAN: f64 = 0.30;
/// Up to this angle a slide does not slow the car.
pub(super) const FREE: f64 = 0.12;
/// What a flick to the other side just before adds to the angle, and how long the car remembers it.
const FLICK_ANGLE: f64 = 0.20;
const FLICK_TIME: f64 = 0.30;
/// How much tighter a car thrown in like that goes around, and how much faster it can be pulled in.
const SWING: f64 = 0.16;
const SWING_BUILD: f64 = 0.6;
/// Share of the way per second that the angle opens with the brake, with the gas, and closes again. The last bit goes
/// slowest, so a slide has no hard end.
const DEEPEN: f64 = 4.5;
const CARRY: f64 = 4.0;
const CLOSE: f64 = 7.0;
/// From here on a slide opens by itself while steering and gas are held. A shorter tap on the brake stays a tap.
const CAUGHT: f64 = 0.40;
/// How fast the tyres hold again after letting go, and only once the nose is back to less than this angle. Sooner they
/// would pull the car to the inside at the end of the corner.
const CATCH: f64 = 4.5;
const CATCH_AT: f64 = 0.16;
const MIN_SPEED: f64 = 16.0;
/// Seconds until the slide lets go when the driver steers against it.
const AGAINST: f64 = 0.08;
/// The spring that turns the nose, and how much it is damped: while a slide is held, and while it closes. Damped by 2 or
/// more it stops where it should and does not swing past.
const HOLDS: (f64, f64) = (8.0, 1.7);
const CLOSES: (f64, f64) = (11.0, 2.1);

impl Car {
    /// How much of the bend a gripping car would make is left at full steering. A driver has to steer that much more.
    pub fn follows(&self) -> f64 {
        1.0 - self.drift * (1.0 - self.pulls()).max(0.0)
    }

    /// The share of their pull that the sliding tyres have, from how long the steering is held.
    fn pulls(&self) -> f64 {
        OPEN + (TIGHT - OPEN) * self.dig * self.dig * (3.0 - 2.0 * self.dig)
    }

    /// How hard the path of a sliding car bends, to the right, in metres a second squared. `front` is what the front
    /// tyres would do without a slide.
    pub(super) fn bend(&self, slip: f64, front: f64) -> f64 {
        let is = self.make.nature();
        let turned = slip / LEAN;
        let built = turned.abs().min(1.0);
        let steered = (1.0 - built * built * (3.0 - 2.0 * built)) * (1.0 - self.iced);
        let tar = 1.15 * turned / (1.0 + turned * turned).sqrt() * self.grab * self.pulls();
        // On ice the path follows the nose, with or without steering.
        let ice = 1.4 * turned / (1.0 + 0.6 * turned * turned) + 0.2 * self.steer * (1.0 - steered);
        // The swing from the other side goes on pulling the car around.
        let swung = is.slide_grip * (1.0 + SWING * self.throw);
        swung * (tar + (ice - tar) * self.iced) + front * steered * FRONT
    }

    /// Lets the tyres go and catches them again.
    pub(super) fn slide(&mut self, input: Input, ahead: f64, slip: f64, hold: f64) {
        let is = self.make.nature();
        let fast = ahead > MIN_SPEED;
        let was = self.drift;
        let ice = if is.studs { 0.0 } else { self.on(Surface::Ice) };
        // A slide belongs to one side. Steering against it only ends it: to slide the other way takes a new press of the
        // brake, ice or a knock.
        if !input.brake {
            self.spent = false;
        }
        let mine = self.side * self.steer;
        let thrown = fast && hold > 0.9 && slip.abs() > is.break_away;
        // A knock turns the nose further out. On its way to the other side it comes back.
        let out = self.spin.dot(self.up()) * slip < 0.0;
        let braked = fast && hold > 0.9 && input.brake && self.steer.abs() > 0.25 && self.steer * input.steer as f64 >= 0.0 && self.up().y > 0.5 && (mine > 0.0 || !self.spent);
        if ice > 0.5 || thrown && (self.side == 0.0 || out && slip * self.side < 0.0) {
            self.side = slip.signum();
        } else if braked {
            self.side = self.steer.signum();
        }
        let into = if ice > 0.5 || self.side == 0.0 {
            if self.steer * slip > 0.0 || slip.abs() < 0.05 { self.steer.abs() } else { 0.0 }
        } else {
            (self.side * self.steer).max(0.0)
        };
        let quick = if into > self.grab {
            TAKE
        } else if self.side * self.steer < -0.1 && ice == 0.0 {
            AGAINST
        } else {
            GIVE.0 + (GIVE.1 - GIVE.0) * self.dig
        };
        self.grab = approach(self.grab, into, DT / quick);
        self.sway += (self.steer - self.sway) * (1.0 - exp(-DT / FLICK_TIME));
        if input.brake && fast && was < 0.9 && self.sway * self.steer < 0.0 {
            self.throw = self.throw.max((self.sway.abs() * 1.6).min(1.0));
        }
        if ice > 0.5 && ahead > 6.0 {
            // On ice the tyres never quite hold: the nose goes where you steer and the car follows later.
            self.drift = approach(was, 1.0, 3.0 * DT);
            self.iced = 1.0;
        } else if self.iced > 0.0 && ice == 0.0 {
            self.iced = approach(self.iced, 0.0, ICE_BITE * DT);
            self.drift = approach(was, 0.0, ICE_BITE * DT);
        } else if thrown {
            // Thrown sideways by a wall or a landing.
            self.drift = approach(was, 1.0, 5.0 * DT);
        } else if braked {
            self.spent = true;
            self.drift = approach(was, 1.0, is.let_go * (1.0 + self.throw) * DT);
        } else {
            let carried = fast && into > 0.25 && input.gas;
            // The tyres only hold again once the nose has come back, or they would snap the car straight.
            let back = CATCH * (1.0 - 0.95 * (slip.abs() / CATCH_AT).min(1.0));
            self.drift = if carried && was > CAUGHT {
                approach(was, 1.0, is.let_go * DT)
            } else {
                approach(was, 0.0, if carried { 1.2 } else { back } * DT)
            };
            // The nose is back where the car goes, so the slide is over.
            if into == 0.0 && slip * self.side <= 0.0 {
                self.drift = 0.0;
            }
        }

        if self.drift == 0.0 {
            self.aim = slip;
            self.side = 0.0;
            self.throw = 0.0;
            self.dig = 0.0;
        } else {
            let alone = if input.brake && !input.gas { BRAKED } else { 1.0 };
            let build = if into > self.dig { (1.0 + SWING_BUILD * self.throw) * alone / BUILD } else { 1.0 / FADE };
            self.dig = approach(self.dig, into, build * DT);
            let more = if input.brake { ANGLE_BRAKE } else { 0.0 };
            let limit = ANGLE_OPEN + (ANGLE_TIGHT - ANGLE_OPEN) * self.dig + more + FLICK_ANGLE * self.throw;
            // The nose goes far in with half the steering already, and stays there as long as the tyres pull.
            let held = if ice <= 0.5 {
                self.grab.max(into) * self.side
            } else if self.steer * slip < 0.0 {
                self.steer
            } else {
                self.grab.max(self.steer.abs()).copysign(slip)
            };
            let goal = held * (1.6 - 0.6 * held.abs()) * limit;
            let quick = if goal.abs() < self.aim.abs() || goal * self.aim < 0.0 {
                CLOSE
            } else if input.brake {
                DEEPEN
            } else {
                CARRY
            };
            self.aim = if ice > 0.5 {
                approach(self.aim, goal, ICE_TURN * DT)
            } else {
                self.aim + (goal - self.aim) * (1.0 - exp(-quick * DT))
            };
        }
    }

    pub(super) fn spring(&self) -> (f64, f64) {
        if self.side * self.steer > 0.0 { HOLDS } else { CLOSES }
    }
}
