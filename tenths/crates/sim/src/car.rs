//! The car: a rigid box on four sprung wheels. The wheels hold it on any surface; steering and grip work on the car
//! as a whole, because that gives a car that always does what the keys say. Mass is 1, so forces are accelerations.

use glam::{DQuat, DVec3};

use crate::Input;
use crate::collide::{Tri, ball, ray};
use crate::make::{Make, Nature};
use crate::math::{approach, atan2, exp, turn};
use crate::track::{Surface, Track};
use crate::weather::Weather;

mod free;
mod slide;

use free::Hop;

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

const REVERSE_SPEED: f64 = 14.0;
const BOOST_PULL: f64 = 34.0;
const BOOST_SPEED: f64 = 98.0;
const BOOST_TIME: f64 = 0.55;

/// Sideways acceleration at full lock and high speed, and the most the tyres can hold.
pub const STEER_GRIP: f64 = 62.0;
pub const GRIP: f64 = 84.0;
pub const TIGHTEST: f64 = 7.0;
/// How much a corner at full lock slows the car. Half the bend costs a quarter, so a wide line past the inside edge is
/// the fast one.
const SCRUB: f64 = 5.0;

/// Radians per second the nose follows the steering on ice.
const ICE_TURN: f64 = 2.6;
/// How fast the tyres hold again behind the ice.
const ICE_BITE: f64 = 2.4;
/// Loose stones: grip and pull.
const GRAVEL_HOLD: (f64, f64) = (0.66, 0.94);
/// Packed earth and short grass.
const DIRT_HOLD: (f64, f64) = (0.74, 0.97);
const GRASS_HOLD: (f64, f64) = (0.62, 0.90);
const KERB_HOLD: (f64, f64) = (0.90, 1.0);
/// Standing water holds slow cars and lets quick ones float.
const WET_GRIP: (f64, f64) = (0.88, 0.40);
const WET_SPEED: (f64, f64) = (26.0, 58.0);
const WATER_DRAG: f64 = 0.34;
/// How hard a deck pulls the car down: at least this much, and more per metre a second squared.
const DECK_HOLD: f64 = 52.0;
const DECK_PRESS: f64 = 0.021;
/// How far from a deck a car still feels that.
const DECK_REACH: f64 = 2.2;
/// The dirt beside the road holds a car back only this much of what the wild land does, so going wide costs time, not the run.
const DIRT_DRAG: f64 = 0.35;
/// How hard a car on its belly pulls itself off.
const BELLY: f64 = 16.0;
/// Radians per second a wall turns the nose along itself.
const GLIDE: f64 = 2.2;
/// How hard a slow car that tips over turns back onto its wheels.
const UPRIGHT: f64 = 34.0;
const UPRIGHT_SPEED: f64 = 20.0;
/// How hard the strongest wind pushes a car in the air.
const WIND: f64 = 2.6;

/// How much of the grip and of the pull a surface leaves.
fn hold_of(skin: Surface, speed: f64, is: &Nature) -> (f64, f64) {
    match skin {
        Surface::Road | Surface::Deck => (1.0, 1.0),
        Surface::Ice => (is.ice_grip, is.ice_pull),
        Surface::Wet => {
            let fast = ((speed - WET_SPEED.0) / (WET_SPEED.1 - WET_SPEED.0)).clamp(0.0, 1.0);
            in_wet((WET_GRIP.0 + (WET_GRIP.1 - WET_GRIP.0) * fast, 0.92), is)
        }
        Surface::Water => in_wet((0.62, 0.85), is),
        Surface::Gravel => GRAVEL_HOLD,
        Surface::Dirt => DIRT_HOLD,
        Surface::Grass => GRASS_HOLD,
        Surface::Kerb => KERB_HOLD,
    }
}

/// What a car feels of the grip and the pull that water leaves.
pub(crate) fn in_wet(left: (f64, f64), is: &Nature) -> (f64, f64) {
    // The usual car takes the numbers untouched: saved runs need their last digit.
    if is.wet == 1.0 {
        return left;
    }
    let feel = |left: f64| (1.0 - (1.0 - left) * is.wet).max(0.1);
    (feel(left.0), feel(left.1))
}

/// Balls that stand in for the body when it touches a wall or lands on its roof.
const BODY: [(DVec3, f64); 10] = [
    (DVec3::new(0.0, 0.0, -1.1), 0.24),
    (DVec3::new(0.0, 0.0, 0.0), 0.24),
    (DVec3::new(0.0, 0.0, 1.1), 0.24),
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
    pub skin: Surface,
    /// How wet the road is here and how deep the water stands, 0 to 1, where the weather makes it so.
    pub wet: f64,
    pub pool: f64,
}

/// What the body of the car can run into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Struck {
    /// The road, its walls and what holds it up.
    Road,
    Land,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Car {
    pub make: Make,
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
    /// How much of the corner the sliding tyres pull, 0 to 1. Follows the steering.
    grab: f64,
    /// How far the driver has pulled the slide in, 0 wide to 1 tight. Grows while the steering is held.
    dig: f64,
    /// Where the car was steered a moment ago, and how hard it was thrown into this slide from the other side.
    sway: f64,
    throw: f64,
    /// The side the slide belongs to: 1 with the nose to the right, -1 to the left, 0 without one.
    side: f64,
    /// Whether this press of the brake has made its slide.
    spent: bool,
    pub wheels: [Wheel; 4],
    pub boost: f64,
    pub air_time: f64,
    /// How hard the car hit something this step, in metres per second.
    pub hit: f64,
    /// Where that was, which way it pushed, and on what.
    pub hit_at: DVec3,
    pub hit_n: DVec3,
    pub hit_on: Struck,
    /// Steps since the start, for the weather.
    pub tick: u32,
    /// 1 on ice, and back to 0 while the tyres find their grip again.
    iced: f64,
    /// The node of the road it is at, only kept while there is weather.
    pub node: usize,
    /// Seconds on the gas without getting anywhere, and the hop back to the road that follows.
    held: f64,
    hop: Option<Hop>,
}

impl Car {
    pub fn new(pos: DVec3, rot: DQuat) -> Car {
        Car {
            make: Make::Usual,
            pos,
            rot,
            vel: DVec3::ZERO,
            spin: DVec3::ZERO,
            steer: 0.0,
            drift: 0.0,
            aim: 0.0,
            grab: 0.0,
            dig: 0.0,
            sway: 0.0,
            throw: 0.0,
            side: 0.0,
            spent: false,
            wheels: [Wheel::default(); 4],
            boost: 0.0,
            air_time: 0.0,
            hit: 0.0,
            hit_at: DVec3::ZERO,
            hit_n: DVec3::Y,
            hit_on: Struck::Road,
            tick: 0,
            iced: 0.0,
            node: 0,
            held: 0.0,
            hop: None,
        }
    }

    /// The share of the wheels that stand on this.
    pub fn on(&self, skin: Surface) -> f64 {
        self.wheels.iter().filter(|w| w.touching && !w.soft && w.skin == skin).count() as f64 / 4.0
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
        let is = self.make.nature();
        self.hit = 0.0;
        self.tick += 1;
        if let Some(hop) = self.hop {
            self.hop_on(hop);
            return;
        }
        let tick = self.tick as f64;
        let want = input.steer as f64 / 127.0;
        let turning_in = want.abs() > self.steer.abs() && want * self.steer >= 0.0;
        // Slower at speed, so a tap on a key there is a small correction.
        let quick = if turning_in {
            (9.0 - 0.075 * self.vel.length()).max(4.5)
        } else {
            14.0 - 6.0 * self.drift
        };
        self.steer = approach(self.steer, want, quick * is.hands * DT);

        let reach = DVec3::splat(3.0);
        let near = track.collider.near(self.pos - reach, self.pos + reach);

        let mut push = DVec3::NEG_Y * GRAVITY;
        let mut twist = DVec3::ZERO;
        let up = self.up();
        let mut ground = DVec3::ZERO;
        let mut load = 0.0;
        let sky = track.skies(tick);
        if track.weather.is_some() {
            self.node = track.node_near(self.pos, self.node);
        }
        // The share of grip and pull that the weather leaves, for each wheel.
        let worn = track.twist.map_or((1.0, 1.0), |t| t.holds());
        let mut left = [worn; 4];
        for (i, mount) in WHEELS.into_iter().enumerate() {
            let (arm, speed) = self.at(mount);
            let from = self.pos + arm + up * RAY_UP;
            let road = ray(&near, from, -up, RAY_LEN);
            let land = track.ground.ray(from, -up, road.as_ref().map_or(RAY_LEN, |h| h.dist));
            let Some(hit) = land.or(road) else {
                self.wheels[i] = Wheel {
                    squeeze: RIDE - (RAY_LEN - RAY_UP),
                    touching: false,
                    soft: false,
                    ..Wheel::default()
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
                soft: hit.soft,
                skin: hit.skin,
                ..Wheel::default()
            };
            if let Some(chart) = &track.chart
                && !hit.soft
                && matches!(hit.skin, Surface::Road | Surface::Gravel | Surface::Dirt | Surface::Grass | Surface::Kerb)
            {
                let place = chart.look(self.node, &track.nodes[self.node], from);
                let (grip, pull, wet, pool) = sky.hold(place, self.vel.length());
                let (grip, pull) = in_wet((grip, pull), is);
                left[i] = (grip * worn.0, pull * worn.1);
                (self.wheels[i].wet, self.wheels[i].pool) = (wet, pool);
            }
        }

        if track.pads.iter().any(|p| p.on_pad(self.pos)) {
            self.boost = BOOST_TIME;
        }
        self.boost = (self.boost - DT).max(0.0);

        let touching = self.grounded();
        if touching > 0 {
            self.air_time = 0.0;
            let hold = [0.0, 0.3, 0.7, 1.0, 1.0][touching] * (load / (GRAVITY * 0.5)).min(1.0);
            let rough = if self.soft() > 0.0 { crate::ground::rough(track.ground.away(self.pos.x, self.pos.z)) } else { 0.0 };
            push += self.drive(input, ground.normalize(), hold, left, rough);
            if touching <= 2 {
                self.stand_up(ground.normalize());
            }
        } else {
            // A deck pulls a car back that hops off it.
            let deck = ray(&near, self.pos, -up, DECK_REACH).filter(|h| h.skin == Surface::Deck);
            self.air_time += DT;
            self.drift = approach(self.drift, 0.0, 2.0 * DT);
            self.aim = self.slip();
            match deck {
                Some(hit) => {
                    push -= hit.n * DECK_HOLD;
                    self.spin += up.cross(hit.n) * (40.0 * DT);
                }
                None => self.fly(input),
            }
        }
        if matches!(track.weather, Some(Weather::Wind | Weather::Storm)) {
            push += sky.wind * (WIND * (1.0 - 0.22 * touching as f64));
        }

        self.vel += push * DT;
        self.spin += twist * DT;
        let was = self.pos;
        self.pos += self.vel * DT;
        let angle = self.spin.length();
        if angle > 1e-9 {
            self.rot = (turn(self.spin / angle, angle * DT) * self.rot).normalize();
        }
        self.collide(&near, track);
        // Two walls can push from both sides. The middle of the car never goes through a surface.
        let moved = self.pos - was;
        let far = moved.length();
        if far > 1e-9
            && let Some(hit) = ray(&near, was, moved / far, far)
        {
            self.pos = was;
            self.vel -= hit.n * self.vel.dot(hit.n).min(0.0);
        }
        if self.hit > 0.0 && self.grounded() == 0 && self.hit_n.y > 0.5 {
            self.stand_up(self.hit_n);
        }
        // Lying on its belly over an edge, with the wheels in the air: it slides on, so no edge ever holds a car.
        if self.hit > 0.0 && self.hit_n.dot(self.up()) > 0.6 && self.grounded() < 4 && self.vel.length() < 5.0 && self.up().y > 0.2 {
            let way = input.gas as i32 as f64 - input.brake as i32 as f64;
            self.vel += self.fwd() * (way * BELLY * DT);
        }
        self.hangs(input, track);
    }

    fn stand_up(&mut self, n: DVec3) {
        let up = self.up();
        if up.dot(n) < 0.75 && self.vel.length() < UPRIGHT_SPEED {
            self.spin += up.cross(n).normalize_or(self.fwd()) * (UPRIGHT * DT);
        }
    }

    /// The share of the wheels that are off the road, on the land.
    pub fn soft(&self) -> f64 {
        self.wheels.iter().filter(|w| w.soft).count() as f64 / 4.0
    }

    /// Engine, brakes, steering and tyres, all in the plane of the ground. Returns the push and sets the yaw.
    fn drive(&mut self, input: Input, n: DVec3, hold: f64, left: [(f64, f64); 4], rough: f64) -> DVec3 {
        let is = self.make.nature();
        let fwd = (self.fwd() - n * self.fwd().dot(n)).normalize();
        let right = fwd.cross(n);
        let ahead = self.vel.dot(fwd);
        let aside = self.vel.dot(right);
        let slip = if ahead > 4.0 {
            atan2(-aside, ahead)
        } else {
            0.0
        };
        let (mut hold_on, mut pull, mut touching) = (0.0, 0.0, 0.0);
        let (mut sticks, mut pulls) = (0.0, 0.0);
        for (w, left) in self.wheels.iter().zip(left).filter(|(w, _)| w.touching) {
            let (a, b) = hold_of(w.skin, ahead, is);
            sticks += left.0;
            pulls += left.1;
            hold_on += a;
            pull += b;
            touching += 1.0;
        }
        // What the weather leaves: exactly 1 without any.
        let sticks = sticks / touching;
        let slides = hold_on / touching * (1.0 - 0.62 * (1.0 - sticks));
        let (hold_on, pull) = (hold_on / touching * sticks, pull / touching * (pulls / touching));
        // On a wet road the nose does not turn in much further than the tyres can follow.
        let bite = (sticks * is.grip / is.steer_grip * 1.06).min(1.0);
        // One wheel in the air must not let go of a deck.
        let (water, deck) = (self.on(Surface::Water), self.on(Surface::Deck) * 4.0 / touching);

        self.slide(input, ahead, slip, hold);
        let drift = self.drift;

        // Along the car.
        let mut along = 0.0;
        if input.gas && self.boost <= 0.0 {
            along += is.pull.min(is.power / ahead.max(1.0)) * pull;
        }
        if self.boost > 0.0 {
            along += BOOST_PULL.min((BOOST_SPEED - ahead).max(0.0) * 4.0);
        }
        if input.brake {
            if ahead > 0.5 {
                // With the gas on, the brake only holds the slide open. Without it, it still stops the car.
                let light = if input.gas && self.steer.abs() > 0.25 { (0.55 + drift).min(0.94) } else { 0.55 * drift };
                along -= is.brake * (1.0 - light) * pull;
            } else if !input.gas {
                along -= if ahead > -REVERSE_SPEED { 12.0 } else { 0.0 };
            }
        }
        let still = !input.gas && !input.brake;
        let drag = is.power / (is.top * is.top * is.top);
        along -= drag * ahead * ahead.abs();
        // Rolling resistance, which also stops a slow car for good.
        along -= (ahead / DT).clamp(-1.0, 1.0) * if still { 4.0 } else { 0.5 };

        // Grass holds the car back, more the faster it goes.
        let soft = self.soft();
        along -= soft * ahead * is.soft_drag * (DIRT_DRAG + (1.0 - DIRT_DRAG) * rough);
        along -= water * ahead * WATER_DRAG;

        // Across the car.
        let grip = is.grip * (1.0 - is.soft_slip * (0.6 + 0.4 * rough) * soft) * hold_on;
        let hold_line = (-aside * 15.0).clamp(-grip, grip);
        let scrub = (hold_line / is.steer_grip).powi(2) * SCRUB * ahead.signum() * (ahead.abs() / 10.0).min(1.0);
        along -= scrub * (1.0 - drift);
        // What bends the path works across the path, so the slide itself does not brake.
        let speed = ahead.hypot(aside).max(1.0);
        let path = (fwd * ahead + right * aside) / speed;
        let front = self.steer * ahead * ahead.abs() / (is.tightest + ahead * ahead / is.steer_grip);
        let bend = self.bend(slip, front) * slides;
        // A clean slide costs next to nothing, a deep one a lot.
        let deep = (slip.abs() - slide::FREE).max(0.0);
        let slow = is.slide_drag * if input.gas { 1.4 } else { 3.0 } * deep * deep * slides;

        // Yaw, counter-clockwise. The spin follows the wanted rate instead of tyre forces.
        let yaw = self.spin.dot(n);
        let grip_yaw = -self.steer * ahead / (is.tightest + ahead * ahead / (is.steer_grip * bite));
        let settle = (grip_yaw - yaw) * (1.0 - exp(-is.settle * hold * DT));
        // In a slide the angle is a weight on a soft spring: it swings in, stays and comes back without a jerk.
        let (spring, damped) = self.spring();
        let swing = -yaw - bend / speed;
        let push = spring * spring * (self.aim - slip) - damped * spring * swing;
        self.spin += n * (settle * (1.0 - drift) - push * hold * DT * drift);
        // The springs alone leave the body bobbing.
        let lean = self.spin - n * self.spin.dot(n);
        self.spin -= lean * (1.0 - exp(-4.0 * hold * DT));

        // Air over the car presses it down, which keeps it on crests at speed.
        // The order of the first product decides the last digit, and saved runs need that digit.
        let press = -n * 0.0022 * ahead * ahead - n * (deck * (DECK_PRESS * ahead * ahead).max(DECK_HOLD));
        let tyres = right * hold_line * (1.0 - drift) + (path.cross(n) * bend - path * slow) * drift;
        (fwd * along + tyres) * hold + press
    }

    /// In the air the nose follows the flight path, so a clean jump lands clean. Steering still turns a little.
    fn fly(&mut self, input: Input) {
        let is = self.make.nature();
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
        let want = -self.steer * is.air_turn;
        self.spin += up * (want - yaw) * (1.0 - exp(-3.0 * DT));
        let lean = self.spin - up * self.spin.dot(up);
        // The brake in the air stops the tumbling.
        self.spin -= lean * (1.0 - exp(if input.brake { -12.0 } else { -5.0 } * DT));
        self.vel -= self.vel * speed * 0.0004 * DT;
        if is.lift > 0.0 && speed > 5.0 {
            self.glide(input, is);
        }
    }

    /// The gas spreads the wings. Without it the car falls like any other, and steering pulls it to the side either way.
    fn glide(&mut self, input: Input, is: &Nature) {
        let speed = self.vel.length();
        let dir = self.vel / speed;
        let right = dir.cross(DVec3::Y).normalize_or_zero();
        let mut push = right * (self.steer * is.air_pull * (speed / 40.0).min(1.0));
        if input.gas && !input.brake {
            let lift = (is.wings * speed * speed).min(is.lift);
            // The first moment off a crest carries nothing, or small bumps would keep the wheels in the air.
            let spread = ((self.air_time - 0.12) / 0.25).clamp(0.0, 1.0);
            push += (right.cross(dir) - dir * 0.10) * (lift * spread);
        }
        self.vel += push * DT;
    }

    fn collide(&mut self, near: &[&Tri], track: &Track) {
        for (local, r) in BODY {
            let (arm, speed) = self.at(local);
            let road = ball(near, self.pos + arm, r);
            let under = ray(near, self.pos + arm, DVec3::NEG_Y, 2.0).map(|h| self.pos.y + arm.y - h.dist);
            let land = track.ground.ball(self.pos + arm, r, under);
            let deeper = land.filter(|l| road.as_ref().is_none_or(|h| l.dist > h.dist));
            let Some(hit) = deeper.or(road) else {
                continue;
            };
            let on = if hit.soft { Struck::Land } else { Struck::Road };
            self.pos += hit.n * hit.dist;
            // The nose turns along whatever stands in the way, so the car glides on and never stays there.
            let nose = self.fwd();
            if hit.n.y.abs() < 0.7 && nose.dot(hit.n) < -0.05 {
                let up = self.up();
                let way = if nose.cross(hit.n).dot(up) < 0.0 { -1.0 } else { 1.0 };
                self.rot = (turn(up, way * GLIDE * DT) * self.rot).normalize();
            }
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
                slide / len * (-into * self.make.nature().rub / give).min(len)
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
                self.hit_n = hit.n;
                self.hit_on = on;
            }
        }
    }
}