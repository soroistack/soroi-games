//! How the one who drives moves: thrown around by the car, with eyes on the road ahead and hands on the wheel.

use bevy::prelude::*;

use crate::car_model::{DRIVER, open};
use crate::car_model::cockpit::{hip, lever, rim, shoulder, steering_at};
use crate::car_model::driver::{ARM, KNUCKLES, WRIST};
use crate::noise::smoothstep;

/// What moves on its own. A side is -1 on the left.
#[derive(Clone, Copy, PartialEq)]
pub enum Limb {
    Head,
    Chest,
    Legs,
    Steering,
    Upper(f32),
    Lower(f32),
    Hand(f32),
    Fingers(f32),
}

/// What the car does to the driver this frame, as seen from the car.
pub struct Feel {
    pub dt: f32,
    /// A replay stands still.
    pub still: bool,
    pub push: Vec3,
    pub grounded: bool,
    /// The front wheels in radians, positive to the left.
    pub steer: f32,
    pub speed: f32,
    pub drift: f32,
    pub gas: bool,
    pub brake: bool,
    /// How fast the car came down.
    pub landed: f32,
    /// Which way a crash pushes the car, and how hard.
    pub knock: Vec3,
    /// How far to the left the road goes ahead.
    pub bend: f32,
    /// Seconds in the air.
    pub fly: f32,
    /// How rough it is under the wheels: stripes at the edge of the road, or the land beside it.
    pub rough: f32,
    /// Seconds since the finish.
    pub cheer: Option<f32>,
    pub won: bool,
    pub seconds: f32,
}

#[derive(Clone, Copy, Default)]
struct Spring {
    at: Vec3,
    speed: Vec3,
}

impl Spring {
    fn pull(&mut self, to: Vec3, stiff: f32, damp: f32, dt: f32) {
        self.speed += ((to - self.at) * stiff - self.speed * damp) * dt;
        self.at += self.speed * dt;
    }
}

/// What a hand does besides holding the rim, each from 0 to 1.
#[derive(Clone, Copy, Default)]
struct Grip {
    lever: f32,
    /// A fist in the air, and how high it is right now.
    fist: f32,
    beat: f32,
    /// Lifted off the rim, to come down on it.
    lift: f32,
}

#[derive(Clone, Copy, Default)]
pub struct Driver {
    /// How far the steering wheel is turned.
    turn: f32,
    /// Roll, pitch and height.
    chest: Spring,
    /// Yaw, pitch and roll.
    head: Spring,
    /// Seconds until a hard crash is out of the head, and until the hand is back from the lever.
    daze: f32,
    shift: f32,
    gear: usize,
    /// Both with the small moves on top.
    sit: Vec3,
    look: Vec3,
    /// The left one first.
    hands: [Grip; 2],
}

/// How far the hands go with the steering wheel. After that the rim slides through them.
const REACH: f32 = 1.05;
const DAZE: f32 = 1.7;
const SHIFT: f32 = 0.46;
/// Metres per second where each gear starts.
const GEARS: [f32; 6] = [0.0, 11.0, 22.0, 35.0, 49.0, 64.0];

/// Up from 0 to 1 and down again, with this long for each way.
fn hold(t: f32, from: f32, to: f32, ease: f32) -> f32 {
    smoothstep(from, from + ease, t) * (1.0 - smoothstep(to - ease, to, t))
}

impl Driver {
    /// How the chest leans: roll and pitch.
    pub fn sit(&self) -> Vec3 {
        self.sit
    }

    pub fn live(&mut self, feel: &Feel) {
        let dt = feel.dt;
        self.turn = feel.steer * 2.3;
        // A slide is held with many small corrections, and rough ground pulls at the wheel.
        let (s, moving) = (feel.seconds, (feel.speed / 12.0).clamp(0.0, 1.0));
        let saw = (s * 9.0).sin() * 0.055 + (s * 14.7 + 1.0).sin() * 0.035;
        let pull = (s * 53.0).sin() * 0.018 + (s * 37.0 + 2.0).sin() * 0.022;
        self.turn += (saw * feel.drift.clamp(0.0, 1.0) + pull * feel.rough) * moving;

        // Thrown to where the knock came from. The head whips after the chest.
        let hit = feel.knock.length();
        if hit > 0.0 {
            let way = Vec3::new(feel.knock.x, -feel.knock.z, 0.0);
            self.chest.speed += (way * 0.20).clamp_length_max(3.6);
            self.head.speed += (Vec3::new(0.0, way.y, way.x) * 0.45).clamp_length_max(8.0);
            if hit > 6.0 {
                self.daze = DAZE;
            }
        }
        self.chest.speed.z -= (feel.landed * 0.05).min(0.5);
        self.head.speed.y -= (feel.landed * 0.50).min(5.0);

        // Out of the corner, forward under braking, a little off the seat in the air.
        let push = if feel.grounded { feel.push } else { Vec3::ZERO };
        let lean = Vec3::new(
            (push.x * 0.0024).clamp(-0.13, 0.13),
            (-push.z * 0.0035).clamp(-0.15, 0.045),
            0.018 * smoothstep(0.12, 0.60, feel.fly),
        );
        // The eyes are in the corner before the car is, and in a slide where the car goes.
        let yaw = (feel.bend * 0.85 + feel.steer * (0.30 + 0.45 * feel.drift)).clamp(-0.80, 0.80);
        if feel.still {
            self.chest = Spring { at: lean, speed: Vec3::ZERO };
            self.head = Spring { at: Vec3::new(yaw, 0.0, 0.0), speed: Vec3::ZERO };
        } else {
            let steps = (dt / 0.010).ceil().max(1.0);
            for _ in 0..steps as usize {
                let dt = dt / steps;
                self.chest.pull(lean, 125.0, 13.0, dt);
                // The neck holds the head up against the lean.
                let nod = self.chest.at.y * 0.45 + if feel.brake { -0.035 } else if feel.gas { 0.02 } else { 0.0 };
                // It tips into the corner that the eyes look for.
                self.head.pull(Vec3::new(yaw, nod, yaw * 0.16 - self.chest.at.x * 1.5), 105.0, 15.0, dt);
            }
            self.chest.at = self.chest.at.clamp(Vec3::new(-0.22, -0.26, -0.03), Vec3::new(0.22, 0.06, 0.022));
            self.head.at = self.head.at.clamp(Vec3::new(-1.0, -0.50, -0.45), Vec3::new(1.0, 0.32, 0.45));
            self.daze = (self.daze - dt).max(0.0);
            self.shift = (self.shift - dt).max(0.0);
        }

        let fast = if feel.grounded { (feel.speed / 70.0).clamp(0.0, 1.2) + feel.rough * 2.2 } else { 0.0 };
        let buzz = Vec3::new((s * 71.0).sin() * 0.002, (s * 97.0 + 1.0).sin() * 0.005, (s * 83.0 + 2.0).sin() * 0.003) * fast;
        self.sit = self.chest.at + Vec3::Y * 0.006 * (s * 1.9).sin();
        self.look = self.head.at + buzz;

        // Shakes it off after a hard one.
        let since = DAZE - self.daze;
        if self.daze > 0.0 {
            let much = smoothstep(0.45, 0.75, since) * smoothstep(0.0, 0.40, self.daze);
            self.look += Vec3::new((since * 13.0).sin() * 0.24, -0.10, 0.0) * much;
        }

        let up = self.gear + 1;
        let next = if up < GEARS.len() && feel.speed > GEARS[up] {
            up
        } else if self.gear > 0 && feel.speed < GEARS[self.gear] - 4.0 {
            self.gear - 1
        } else {
            self.gear
        };
        if next != self.gear {
            self.gear = next;
            // Both hands are needed in a corner.
            if self.shift == 0.0 && self.daze == 0.0 && feel.steer.abs() < 0.14 && feel.cheer.is_none() {
                self.shift = SHIFT;
            }
        }
        self.hands = [Grip::default(); 2];
        self.hands[1].lever = hold(SHIFT - self.shift, 0.0, SHIFT, 0.17);

        let Some(t) = feel.cheer else { return };
        if feel.won {
            // One fist, then both, and the whole body goes with them.
            let beat = |late: f32| 0.5 - 0.5 * ((t - late) * 15.0).cos();
            self.hands[1] = Grip { fist: hold(t, 0.15, 3.6, 0.30), beat: beat(0.15), ..default() };
            self.hands[0] = Grip { fist: hold(t, 1.05, 3.1, 0.30), beat: beat(0.15), ..default() };
            let much = hold(t, 0.15, 3.6, 0.30);
            self.sit.z += 0.014 * beat(0.10) * much;
            self.look += Vec3::new((t * 3.1).sin() * 0.16, 0.10 + 0.09 * beat(0.05), (t * 7.5).sin() * 0.06) * much;
        } else {
            // The flat hand comes down on the wheel twice, and the head sinks.
            let slap = |at: f32| smoothstep(at - 0.32, at - 0.07, t) * (1.0 - smoothstep(at - 0.07, at, t));
            self.hands[1] = Grip { lift: slap(0.95) + slap(1.42), ..default() };
            let much = hold(t, 0.80, 3.4, 0.45);
            self.look += Vec3::new((t * 4.6).sin() * 0.20 * hold(t, 1.7, 3.1, 0.3), -0.24, 0.0) * much;
            self.sit.y -= 0.04 * much;
        }
        // Out of breath, and slowly calm again.
        self.sit.y += 0.014 * (t * 6.2).sin() * (1.0 - smoothstep(3.0, 11.0, t)) * smoothstep(2.0, 3.5, t);
    }

    fn body(&self, design: usize) -> Transform {
        // The shoulders go with the arms.
        let twist = Quat::from_rotation_y(self.turn.clamp(-1.2, 1.2) * 0.07);
        Transform::from_translation(hip(design) + Vec3::Y * self.sit.z).with_rotation(Quat::from_rotation_z(self.sit.x) * Quat::from_rotation_x(self.sit.y) * twist)
    }

    fn wheel(&self, design: usize) -> Transform {
        let place = steering_at(design);
        place.with_rotation(place.rotation * Quat::from_rotation_z(self.turn))
    }

    /// Where a hand is, with the rim through its middle, and how far its fingers are open.
    fn hand(&self, design: usize, side: f32) -> (Transform, f32) {
        let grip = self.hands[(side > 0.0) as usize];
        let (angle, zero) = if side > 0.0 { (0.12, 0.0) } else { (3.02, std::f32::consts::PI) };
        let wheel = self.wheel(design);
        let past = self.turn - self.turn.clamp(-REACH, REACH);
        let mut at = wheel.transform_point(rim(design, angle - past));
        let mut turn = wheel.rotation * Quat::from_rotation_z(angle - past - zero);
        // Loose while the rim slides through.
        let mut spread = (past.abs() * 0.7).min(0.3);
        if grip.lift > 0.0 {
            at += steering_at(design).rotation * Vec3::new(0.0, 0.07, 0.10) * grip.lift;
            turn *= Quat::from_rotation_x(0.35 * grip.lift);
            spread = grip.lift;
        }
        if open(design) {
            // Its gears are paddles behind the wheel.
            spread += grip.lever * 0.35;
        } else if grip.lever > 0.0 {
            let k = grip.lever;
            at = at.lerp(lever(design), k) + Vec3::Y * 0.10 * k * (1.0 - k);
            turn = turn.slerp(Quat::from_rotation_y(-0.25) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), k);
            spread += 3.0 * k * (1.0 - k);
        }
        if grip.fist > 0.0 {
            // There is a roof over most of them.
            let up = if open(design) {
                Vec3::new(side * 0.22, 0.09 + 0.11 * grip.beat, -0.15)
            } else {
                Vec3::new(side * 0.17 + 0.02, -0.06 + 0.075 * grip.beat, -0.29)
            };
            let k = grip.fist;
            at = at.lerp(DRIVER[design] + up, k);
            turn = turn.slerp(Quat::from_rotation_y(side * 0.30) * Quat::from_rotation_x(1.25 + 0.20 * grip.beat), k);
            spread += 2.4 * k * (1.0 - k);
        }
        (Transform::from_translation(at).with_rotation(turn), spread.min(1.0))
    }

    /// Where a part of the driver is on the body of the car.
    pub fn place(&self, design: usize, limb: Limb) -> Transform {
        let mirror = |p: Vec3, side: f32| Vec3::new(p.x * side, p.y, p.z);
        match limb {
            Limb::Legs => Transform::from_translation(hip(design)),
            Limb::Chest => self.body(design),
            Limb::Head => Transform::from_translation(self.body(design).transform_point(DRIVER[design] - hip(design)))
                .with_rotation(Quat::from_euler(EulerRot::YXZ, self.look.x, self.look.y, self.look.z)),
            Limb::Steering => self.wheel(design),
            Limb::Hand(side) => self.hand(design, side).0,
            Limb::Fingers(side) => {
                let (hand, open) = self.hand(design, side);
                hand * Transform::from_translation(mirror(KNUCKLES, side)).with_rotation(Quat::from_rotation_y(-side * 1.15 * open))
            }
            Limb::Upper(side) | Limb::Lower(side) => {
                let shoulder = self.body(design).transform_point(shoulder(design, side) - hip(design));
                let wrist = self.hand(design, side).0.transform_point(mirror(WRIST, side));
                let (upper, lower) = ARM;
                let way = wrist - shoulder;
                let far = way.length().clamp(0.08, upper + lower - 0.004);
                let along = way.normalize_or(Vec3::NEG_Z);
                let share = (upper * upper - lower * lower + far * far) / (2.0 * far);
                // An open car leaves no room beside the driver.
                let hang = Vec3::new(side * if open(design) { 0.20 } else { 0.55 }, -1.0, 0.05);
                let out = (hang - along * hang.dot(along)).normalize_or(Vec3::NEG_Y);
                let elbow = shoulder + along * share + out * (upper * upper - share * share).max(0.0).sqrt();
                let (from, to) = if matches!(limb, Limb::Lower(_)) { (elbow, wrist) } else { (shoulder, elbow) };
                // The outer side of a sleeve looks away from the bend.
                Transform::from_translation(from).looking_to((to - from).normalize_or(Vec3::NEG_Z), out)
            }
        }
    }
}
