//! The body on its springs and the wheels on the road, for the eye: how far each car rolls, dives and squats, how its
//! wheels patter over kerbs and land, and how hot its brakes get. The sim's car knows nothing of it.

use std::f32::consts::TAU;

use bevy::prelude::*;
use tenths_sim::car::{Car, WHEEL_X};
use tenths_sim::track::{Surface, Track};

use crate::garage::CARS;

pub struct Springs {
    /// Radians for each metre per second squared: to the side, under braking and under power.
    roll: f32,
    dive: f32,
    squat: f32,
    /// How hard the springs pull back, and how quickly the body comes to rest.
    pub stiff: f32,
    pub damp: f32,
    /// How far the wheels hang down in the air, in metres.
    pub droop: f64,
}

/// In the order of the garage.
static SPRINGS: [Springs; CARS] = [
    Springs { roll: 0.0014, dive: 0.0023, squat: 0.0025, stiff: 170.0, damp: 12.0, droop: 0.075 },
    // Needle: a racing car that hardly moves.
    Springs { roll: 0.0007, dive: 0.0012, squat: 0.0011, stiff: 330.0, damp: 20.0, droop: 0.050 },
    // Badger: high and soft.
    Springs { roll: 0.0019, dive: 0.0029, squat: 0.0032, stiff: 125.0, damp: 9.0, droop: 0.100 },
    // Heron: a long nose that rises when it pulls.
    Springs { roll: 0.0015, dive: 0.0024, squat: 0.0028, stiff: 150.0, damp: 11.0, droop: 0.070 },
    // Wasp: next to no weight on hard springs.
    Springs { roll: 0.0008, dive: 0.0015, squat: 0.0016, stiff: 360.0, damp: 18.0, droop: 0.060 },
    // Bison: a lot of weight that takes its time.
    Springs { roll: 0.0019, dive: 0.0030, squat: 0.0041, stiff: 92.0, damp: 8.8, droop: 0.080 },
    // Lynx: long springs for bad roads.
    Springs { roll: 0.0018, dive: 0.0028, squat: 0.0030, stiff: 135.0, damp: 9.5, droop: 0.110 },
    Springs { roll: 0.0012, dive: 0.0021, squat: 0.0021, stiff: 180.0, damp: 13.0, droop: 0.075 },
];

pub fn springs(car: usize) -> &'static Springs {
    &SPRINGS[car]
}

impl Springs {
    /// Roll, pitch and height the body goes for. The push is as the car sees it: right, up and back.
    pub fn lean(&self, push: Vec3, grounded: bool) -> Vec3 {
        if !grounded {
            return Vec3::Z * 0.03;
        }
        Vec3::new(push.x * self.roll, push.z * if push.z > 0.0 { self.dive } else { self.squat }, 0.0)
    }

    /// How the springs pull the body to where it wants to be. The dampers let it go over quickly and hold it on its way
    /// back, so it settles like something heavy.
    pub fn pull(&self, want: Vec3, lean: Vec3, speed: Vec3) -> Vec3 {
        let hold = |lean: f32, speed: f32| if lean * speed < 0.0 { 1.40 } else { 0.85 };
        (want - lean) * self.stiff - speed * self.damp * Vec3::new(hold(lean.x, speed.x), hold(lean.y, speed.y), 1.0)
    }

    /// While the car stands, its motor shakes it and twists it to one side with the revs, which are a share of the limit.
    pub fn idle(&self, seconds: f32, revs: f32, speed: f32) -> Vec3 {
        let still = 1.0 - (speed.abs() / 4.0).min(1.0);
        let heavy = self.roll / 0.0014;
        Vec3::new((seconds * 61.0).sin() * 5.0 + revs * heavy * 1.3, (seconds * 47.0).sin() * 2.0, 0.0) * still
    }
}

/// What a wheel does right now.
pub struct Turns {
    pub ahead: f32,
    pub drift: f32,
    pub gas: bool,
    pub brake: bool,
    pub touching: bool,
    /// The motor turns this one.
    pub driven: bool,
}

/// How fast the rim of a wheel goes, in metres per second. Under power it is faster than the road, when it is locked it
/// stands, and in the air it runs free.
pub fn rim(have: f32, now: &Turns, dt: f32) -> f32 {
    let power = now.gas && !now.brake && now.driven;
    let (want, rate) = if !now.touching {
        if power { (now.ahead.max(0.0) + 26.0, 3.5) } else if now.brake { (0.0, 9.0) } else { (have, 0.0) }
    } else if now.brake && !now.gas && now.driven && now.drift > 0.3 && now.ahead > 3.0 {
        (0.0, 28.0)
    } else if power {
        let away = 9.0 * (1.0 - now.ahead / 15.0).clamp(0.0, 1.0);
        (now.ahead * (1.0 + now.drift * 1.6) + away, 14.0)
    } else {
        (now.ahead, 24.0)
    };
    have + (want - have) * (1.0 - (-rate * dt).exp())
}

/// If the left and the right wheels are on the stripes at the edge of the road.
pub fn kerbs(car: &Car, track: &Track) -> [bool; 2] {
    let near = track.nodes.iter().min_by(|a, b| a.pos.distance_squared(car.pos).total_cmp(&b.pos.distance_squared(car.pos)));
    let Some(n) = near else { return [false; 2] };
    let striped = matches!(n.skin, Surface::Road | Surface::Wet) && n.dish == [0.0; 2];
    if !striped || car.grounded() == 0 || car.soft() > 0.0 {
        return [false; 2];
    }
    let side = (car.pos - n.pos).dot(n.right());
    let clear = n.half - 0.62 - WHEEL_X;
    [-side > clear, side > clear]
}

/// How far a wheel is pushed up by what it rolls over, in metres. `soft` and `kerb` are 0 to 1.
pub fn patter(metres: f32, wheel: usize, soft: f32, kerb: f32) -> f32 {
    let a = metres + wheel as f32 * 0.9;
    let land = ((a * 2.1).sin() + (a * 4.7 + 1.0).sin() * 0.6) * 0.022;
    let stripe = (a * TAU / 1.8).sin().max(0.0) * 0.030;
    land * soft + stripe * kerb
}

/// What the body gets of that, as a push on its roll and its pitch. `kerb` is -1 on the left and 1 on the right.
pub fn tremble(metres: f32, soft: f32, kerb: f32) -> Vec3 {
    let land = Vec3::new((metres * 1.7).sin() * 1.8, (metres * 2.3 + 2.0).sin() * 1.4, 0.0);
    land * soft + Vec3::X * (kerb * (metres * TAU / 1.8).sin() * 1.6)
}

/// How hot the brake discs are after this frame, 0 to 1. They take the speed that the brakes take from the car.
pub fn discs(heat: f32, braking: bool, slowing: f32, speed: f32, dt: f32) -> f32 {
    let work = if braking { (slowing.clamp(0.0, 30.0) * speed.max(0.0) / 1100.0).min(1.0) } else { 0.0 };
    // The air that flows past cools them.
    let rate = if work > heat { 2.4 } else { 0.25 + speed.abs() * 0.008 };
    heat + (work - heat) * (1.0 - (-rate * dt).exp())
}
