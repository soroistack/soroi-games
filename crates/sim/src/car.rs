//! The car: a rigid box on four sprung wheels. The wheels hold it on any surface; steering and grip work on the car
//! as a whole, because that gives a car that always does what the keys say. Mass is 1, so forces are accelerations.

use glam::{DQuat, DVec3};

use crate::Input;
use crate::collide::{Tri, ball, ray};
use crate::math::{approach, atan2, exp, turn};
use crate::track::Track;

/// Steps per second. A step is short enough that the fastest car moves less than its own collision balls.
pub const HZ: u32 = 240;
pub const DT: f64 = 1.0 / HZ as f64;

pub const GRAVITY: f64 = 22.0;
/// Rest height of the body centre over the road.
pub const RIDE: f64 = 0.5;
pub const WHEEL_X: f64 = 0.82;
pub const WHEEL_Z: f64 = 1.3;
pub const WHEEL_R: f64 = 0.36;

/// Front left, front right, rear left, rear right. Forward is -Z.
pub const WHEELS: [DVec3; 4] = [
    DVec3::new(-WHEEL_X, 0.0, -WHEEL_Z),
    DVec3::new(WHEEL_X, 0.0, -WHEEL_Z),
    DVec3::new(-WHEEL_X, 0.0, WHEEL_Z),
    DVec3::new(WHEEL_X, 0.0, WHEEL_Z),
];

const SPRING: f64 = 62.0;
const DAMPER: f64 = 5.6;
/// The last part of the travel is this much stiffer, for landings and loops.
const STOP_AT: f64 = 0.15;
const STOP_SPRING: f64 = 700.0;
/// The ray starts this far above the wheel mount, so a hard landing cannot push the road past it.
const RAY_UP: f64 = 0.35;
const RAY_LEN: f64 = RAY_UP + RIDE + GRAVITY / (4.0 * SPRING);

const TOP_SPEED: f64 = 72.0;
const POWER: f64 = 440.0;
const PULL: f64 = 19.0;
const BRAKE: f64 = 27.0;
const REVERSE_SPEED: f64 = 14.0;
const BOOST_PULL: f64 = 34.0;
const BOOST_SPEED: f64 = 98.0;
const BOOST_TIME: f64 = 0.55;

/// Sideways acceleration at full lock and high speed, and the most the tyres can hold.
pub const STEER_GRIP: f64 = 62.0;
const GRIP: f64 = 84.0;
pub const TIGHTEST: f64 = 7.0;
/// Share of the cornering force that slows the car: a smooth line is a fast line.
const SCRUB: f64 = 0.09;

const SLIDE_GRIP: f64 = 66.0;
/// The nose-in angle where sliding tyres pull best. A deeper slide runs wider and slower.
const SLIDE_BEST: f64 = 0.30;
/// Nose-in angle a slide goes for with full steering, and with the brake held as well.
const SLIDE_ANGLE: f64 = 0.44;
const SLIDE_ANGLE_BRAKE: f64 = 0.85;
/// Radians per second the angle opens with the brake, with the gas, and closes again.
const SLIDE_DEEPEN: f64 = 1.25;
const SLIDE_CARRY: f64 = 0.65;
const SLIDE_CLOSE: f64 = 1.5;
const SLIDE_MIN_SPEED: f64 = 16.0;
/// How much a slide slows the car, times its angle squared.
const SLIDE_DRAG: f64 = 34.0;
/// Seconds of good sliding that fill the shove out of the corner, how strong that is and how long it lasts.
const SHOVE_FILL: f64 = 1.1;
const SHOVE_PULL: f64 = 12.0;
const SHOVE_TIME: f64 = 0.6;

/// What the land beside the road does: how much it slows per metre a second, and how much grip is gone.
const SOFT_DRAG: f64 = 0.42;
const SOFT_SLIP: f64 = 0.45;

/// Balls that stand in for the body when it touches a wall or lands on its roof.
const BODY: [(DVec3, f64); 7] = [
    (DVec3::new(-0.78, 0.0, -1.75), 0.32),
    (DVec3::new(0.78, 0.0, -1.75), 0.32),
    (DVec3::new(-0.78, 0.0, 0.0), 0.32),
    (DVec3::new(0.78, 0.0, 0.0), 0.32),
    (DVec3::new(-0.78, 0.0, 1.75), 0.32),
    (DVec3::new(0.78, 0.0, 1.75), 0.32),
    (DVec3::new(0.0, 0.45, 0.2), 0.45),
];
/// Moments of inertia about the car's own axes.
const INERTIA: DVec3 = DVec3::new(1.9, 2.1, 0.75);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    /// Metres the spring is pushed in; negative hangs free.
    pub squeeze: f64,
    pub touching: bool,
    /// On the land beside the road.
    pub soft: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Car {
    pub pos: DVec3,
    pub rot: DQuat,
    pub vel: DVec3,
    /// Radians per second about the world axes.
    pub spin: DVec3,
    /// -1 left to 1 right, after the steering has moved.
    pub steer: f64,
    /// 0 grips, 1 slides. The brake lets the tyres go bit by bit, so a tap is a small slide and holding on a big one.
    pub drift: f64,
    /// The angle the slide goes for right now. It moves slower than the keys.
    aim: f64,
    /// Filled by sliding, 0 to 1.
    pub charge: f64,
    /// What is left of the shove a finished slide gives, 0 to 1.
    pub shove: f64,
    pub wheels: [Wheel; 4],
    pub boost: f64,
    pub air_time: f64,
    /// How hard the car hit something this step, in metres per second.
    pub hit: f64,
    /// Where that was.
    pub hit_at: DVec3,
}

impl Car {
    pub fn new(pos: DVec3, rot: DQuat) -> Car {
        Car {
            pos,
            rot,
            vel: DVec3::ZERO,
            spin: DVec3::ZERO,
            steer: 0.0,
            drift: 0.0,
            aim: 0.0,
            charge: 0.0,
            shove: 0.0,
            wheels: [Wheel::default(); 4],
            boost: 0.0,
            air_time: 0.0,
            hit: 0.0,
            hit_at: DVec3::ZERO,
        }
    }

    pub fn fwd(&self) -> DVec3 {
        self.rot * DVec3::NEG_Z
    }

    pub fn up(&self) -> DVec3 {
        self.rot * DVec3::Y
    }

    pub fn grounded(&self) -> usize {
        self.wheels.iter().filter(|w| w.touching).count()
    }

    /// Angle from where the car goes to where the nose points, positive to the right.
    pub fn slip(&self) -> f64 {
        let right = self.rot * DVec3::X;
        let ahead = self.vel.dot(self.fwd());
        if ahead < 4.0 {
            0.0
        } else {
            atan2(-self.vel.dot(right), ahead)
        }
    }

    fn at(&self, local: DVec3) -> (DVec3, DVec3) {
        let arm = self.rot * local;
        (arm, self.vel + self.spin.cross(arm))
    }

    /// What a push at `arm` does to the spin.
    fn twist(&self, arm: DVec3, push: DVec3) -> DVec3 {
        let local = self.rot.conjugate() * arm.cross(push);
        self.rot * (local / INERTIA)
    }

    pub fn step(&mut self, input: Input, track: &Track) {
        self.hit = 0.0;
        let want = input.steer as f64 / 127.0;
        let turning_in = want.abs() > self.steer.abs() && want * self.steer >= 0.0;
        // Slower at speed, so a tap on a key there is a small correction.
        let quick = if turning_in {
            (9.0 - 0.075 * self.vel.length()).max(4.5)
        } else {
            11.0 - 4.0 * self.drift
        };
        self.steer = approach(self.steer, want, quick * DT);

        let reach = DVec3::splat(3.0);
        let near = track.collider.near(self.pos - reach, self.pos + reach);

        let mut push = DVec3::NEG_Y * GRAVITY;
        let mut twist = DVec3::ZERO;
        let up = self.up();
        let mut ground = DVec3::ZERO;
        let mut load = 0.0;
        for (i, mount) in WHEELS.into_iter().enumerate() {
            let (arm, speed) = self.at(mount);
            let from = self.pos + arm + up * RAY_UP;
            let road = ray(&near, from, -up, RAY_LEN);
            let land = track.ground.ray(from, -up, road.as_ref().map_or(RAY_LEN, |h| h.dist));
            let soft = land.is_some();
            let Some(hit) = land.or(road) else {
                self.wheels[i] = Wheel {
                    squeeze: RIDE - (RAY_LEN - RAY_UP),
                    touching: false,
                    soft: false,
                };
                continue;
            };
            let squeeze = RAY_LEN - hit.dist;
            let spring = SPRING * squeeze + STOP_SPRING * (squeeze - STOP_AT).max(0.0);
            let force = (spring - DAMPER * speed.dot(hit.n)).max(0.0);
            push += hit.n * force;
            twist += self.twist(arm, hit.n * force);
            ground += hit.n;
            load += force;
            self.wheels[i] = Wheel {
                squeeze,
                touching: true,
                soft,
            };
        }

        if track.pads.iter().any(|p| p.on_pad(self.pos)) {
            self.boost = BOOST_TIME;
        }
        self.boost = (self.boost - DT).max(0.0);

        let touching = self.grounded();
        if touching > 0 {
            self.air_time = 0.0;
            let hold = [0.0, 0.3, 0.7, 1.0, 1.0][touching] * (load / (GRAVITY * 0.5)).min(1.0);
            push += self.drive(input, ground.normalize(), hold);
        } else {
            self.air_time += DT;
            self.drift = approach(self.drift, 0.0, 2.0 * DT);
            self.aim = self.slip();
            self.fly(input);
        }

        self.vel += push * DT;
        self.spin += twist * DT;
        self.pos += self.vel * DT;
        let angle = self.spin.length();
        if angle > 1e-9 {
            self.rot = (turn(self.spin / angle, angle * DT) * self.rot).normalize();
        }
        self.collide(&near, track);
    }

    /// The share of the wheels that are off the road, on the land.
    pub fn soft(&self) -> f64 {
        self.wheels.iter().filter(|w| w.soft).count() as f64 / 4.0
    }

    /// Engine, brakes, steering and tyres, all in the plane of the ground. Returns the push and sets the yaw.
    fn drive(&mut self, input: Input, n: DVec3, hold: f64) -> DVec3 {
        let fwd = (self.fwd() - n * self.fwd().dot(n)).normalize();
        let right = fwd.cross(n);
        let ahead = self.vel.dot(fwd);
        let aside = self.vel.dot(right);
        let slip = if ahead > 4.0 {
            atan2(-aside, ahead)
        } else {
            0.0
        };

        self.slide(input, ahead, slip, hold);
        let drift = self.drift;

        // Along the car.
        let mut along = 0.0;
        if input.gas && self.boost <= 0.0 {
            along += PULL.min(POWER / ahead.max(1.0));
        }
        if self.boost > 0.0 {
            along += BOOST_PULL.min((BOOST_SPEED - ahead).max(0.0) * 4.0);
        }
        if input.brake {
            if ahead > 0.5 {
                along -= BRAKE * (1.0 - 0.7 * drift);
            } else if !input.gas {
                along -= if ahead > -REVERSE_SPEED { 12.0 } else { 0.0 };
            }
        }
        let still = !input.gas && !input.brake;
        let drag = POWER / (TOP_SPEED * TOP_SPEED * TOP_SPEED);
        along -= drag * ahead * ahead.abs();
        // Rolling resistance, which also stops a slow car for good.
        along -= (ahead / DT).clamp(-1.0, 1.0) * if still { 4.0 } else { 0.5 };

        along += SHOVE_PULL * self.shove;
        // Grass holds the car back, more the faster it goes.
        let soft = self.soft();
        along -= soft * ahead * SOFT_DRAG;

        // Across the car.
        let grip = GRIP * (1.0 - SOFT_SLIP * soft);
        let hold_line = (-aside * 15.0).clamp(-grip, grip);
        let scrub = hold_line.abs() * SCRUB * ahead.signum() * (ahead.abs() / 10.0).min(1.0);
        along -= scrub * (1.0 - drift);
        // A sliding tyre pulls hardest at one angle and less on both sides of it. That bends the path by as much as
        // the car is turned in, and it works across the path, so the slide itself does not brake.
        let speed = ahead.hypot(aside).max(1.0);
        let path = (fwd * ahead + right * aside) / speed;
        let turned = slip / SLIDE_BEST;
        let bend = SLIDE_GRIP * (1.7 * turned / (1.0 + turned * turned) + 0.2 * self.steer);
        let slow = SLIDE_DRAG * slip * slip;

        // Yaw, counter-clockwise. The spin follows the wanted rate instead of tyre forces.
        let yaw = self.spin.dot(n);
        let grip_yaw = -self.steer * ahead / (TIGHTEST + ahead * ahead / STEER_GRIP);
        let settle = (grip_yaw - yaw) * (1.0 - exp(-14.0 * hold * DT));
        // In a slide the angle is a weight on a soft spring: it swings in, stays and comes back without a jerk.
        let spring = 7.5;
        let swing = -yaw - bend / speed;
        let push = spring * spring * (self.aim - slip) - 1.7 * spring * swing;
        self.spin += n * (settle * (1.0 - drift) - push * hold * DT * drift);
        // The springs alone leave the body bobbing.
        let lean = self.spin - n * self.spin.dot(n);
        self.spin -= lean * (1.0 - exp(-4.0 * hold * DT));

        // Air over the car presses it down, which keeps it on crests at speed.
        let press = -n * 0.0022 * ahead * ahead;
        let tyres = right * hold_line * (1.0 - drift) + (path.cross(n) * bend - path * slow) * drift;
        (fwd * along + tyres) * hold + press
    }

    /// Lets the tyres go and catches them again.
    fn slide(&mut self, input: Input, ahead: f64, slip: f64, hold: f64) {
        let steering = self.steer.abs() > 0.25;
        let fast = ahead > SLIDE_MIN_SPEED;
        let was = self.drift;
        if fast && hold > 0.9 && slip.abs() > 0.35 {
            // Thrown sideways by a wall or a landing.
            self.drift = approach(was, 1.0, 5.0 * DT);
        } else if fast && hold > 0.9 && input.brake && steering && self.up().y > 0.5 {
            self.drift = approach(was, 1.0, 2.6 * DT);
        } else {
            let carried = fast && steering && input.gas;
            self.drift = approach(was, 0.0, if carried { 0.22 } else { 1.7 } * DT);
        }

        if self.drift == 0.0 {
            self.aim = slip;
            self.charge = 0.0;
        } else {
            let limit = if input.brake { SLIDE_ANGLE_BRAKE } else { SLIDE_ANGLE };
            let goal = self.steer * limit;
            let quick = if goal.abs() < self.aim.abs() || goal * self.aim < 0.0 {
                SLIDE_CLOSE
            } else if input.brake {
                SLIDE_DEEPEN
            } else {
                SLIDE_CARRY
            };
            self.aim = approach(self.aim, goal, quick * DT);
        }

        let good = self.drift * (slip.abs() / SLIDE_BEST).min(1.0);
        self.charge = (self.charge + good * DT / SHOVE_FILL).min(1.0);
        if self.drift < 0.45 && self.drift < was && slip.abs() < 0.22 && input.gas && self.charge > 0.25 {
            self.shove = self.charge;
            self.charge = 0.0;
        }
        self.shove = (self.shove - DT / SHOVE_TIME).max(0.0);
    }

    /// In the air the nose follows the flight path, so a clean jump lands clean. Steering still turns a little.
    fn fly(&mut self, input: Input) {
        let up = self.up();
        let speed = self.vel.length();
        if speed > 5.0 {
            let dir = self.vel / speed;
            let level = DVec3::Y - dir * dir.y;
            let aim = if level.length_squared() > 0.05 {
                level.normalize()
            } else {
                up
            };
            self.spin += up.cross(aim) * 22.0 * DT;
        }
        let yaw = self.spin.dot(up);
        let want = -self.steer * 0.9;
        self.spin += up * (want - yaw) * (1.0 - exp(-3.0 * DT));
        let lean = self.spin - up * self.spin.dot(up);
        // The brake in the air stops the tumbling.
        self.spin -= lean * (1.0 - exp(if input.brake { -12.0 } else { -5.0 } * DT));
        self.vel -= self.vel * speed * 0.0004 * DT;
    }

    fn collide(&mut self, near: &[&Tri], track: &Track) {
        for (local, r) in BODY {
            let (arm, speed) = self.at(local);
            let road = ball(near, self.pos + arm, r);
            let land = track.ground.ball(self.pos + arm, r);
            let deeper = land.filter(|l| road.as_ref().is_none_or(|h| l.dist > h.dist));
            let Some(hit) = deeper.or(road) else {
                continue;
            };
            self.pos += hit.n * hit.dist;
            let into = speed.dot(hit.n);
            if into >= 0.0 {
                continue;
            }
            let arm = arm - hit.n * r;
            let give = 1.0 + arm.cross(hit.n).dot(self.twist(arm, hit.n));
            let bounce = hit.n * (-into * 1.12 / give);
            let slide = speed - hit.n * into;
            let len = slide.length();
            let rub = if len > 0.1 {
                slide / len * (-into * 0.25 / give).min(len)
            } else {
                DVec3::ZERO
            };
            let hit_push = bounce - rub;
            self.vel += hit_push;
            // A wall straightens the car a bit, but never throws it around.
            self.spin += self.twist(arm, hit_push) * 0.4;
            if -into > self.hit {
                self.hit = -into;
                self.hit_at = self.pos + arm;
            }
        }
    }
}
