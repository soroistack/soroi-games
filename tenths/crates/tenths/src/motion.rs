//! How a camera feels the race: it sinks and closes in under braking, dips when the car lands and buzzes over
//! kerbs. It never moves or leans to a side. All of it stays small, and the setting "Camera motion" is the share of it that is left.

use std::f32::consts::TAU;

use bevy::prelude::*;
use tenths_sim::car::{Car, HZ};
use tenths_sim::track::Track;

use crate::sprung::kerbs;

/// What the car goes through in this frame.
pub struct Felt {
    pub speed: f32,
    /// How hard the car is pushed ahead, in metres per second squared.
    pub ahead: f32,
    pub grounded: bool,
    /// How fast it came down on its wheels.
    pub landed: f32,
    pub kerb: bool,
    /// The share of the wheels on the land.
    pub soft: f32,
}

/// How the camera moves because of that.
pub struct Nudge {
    pub back: f32,
    pub high: f32,
    pub pitch: f32,
    /// In degrees.
    pub fov: f32,
}

#[derive(Default)]
pub struct Sway {
    /// The push ahead, eased.
    push: f32,
    dip: f32,
    dip_speed: f32,
    kerb: f32,
    soft: f32,
    /// Counts the stripes of a kerb.
    beat: f32,
}

impl Sway {
    pub fn step(&mut self, dt: f32, felt: &Felt, much: f32) -> Nudge {
        let ease = |rate: f32| 1.0 - (-rate * dt).exp();
        let want = if felt.grounded { felt.ahead.clamp(-60.0, 60.0) } else { 0.0 };
        self.push += (want - self.push) * ease(4.5);
        self.kerb += (felt.kerb as i32 as f32 * (felt.speed / 12.0).min(1.0) - self.kerb) * ease(16.0);
        self.soft += (felt.soft * (felt.speed / 40.0).min(1.0) - self.soft) * ease(10.0);

        self.dip_speed -= (felt.landed - 1.5).clamp(0.0, 14.0) * 0.035;
        let step = dt.min(0.03);
        self.dip_speed -= (self.dip * 95.0 + self.dip_speed * 11.0) * step;
        self.dip = (self.dip + self.dip_speed * step).clamp(-0.05, 0.03);

        // A kerb has a stripe every 1.8 m. Faster than this the eye only sees a flicker.
        self.beat = (self.beat + (felt.speed / 1.8).min(11.0) * dt) % 64.0;
        let stripe = (self.beat * TAU).sin();
        let rough = (self.beat * TAU * 0.625).sin() + (self.beat * TAU * 0.75 + 1.0).sin() * 0.6;

        Nudge {
            back: self.push * 0.006 * much,
            high: (self.push * 0.005 + self.kerb * stripe * 0.010 + self.soft * rough * 0.014) * much,
            pitch: (self.push * 0.00045 + self.dip + self.soft * rough * 0.0016) * much,
            fov: (self.push * 0.10).clamp(-3.0, 2.5) * much,
        }
    }
}

/// The same for a camera that is bolted to a car in a replay. It only knows the moment, so a jump in time shows the same.
pub fn bolted(car: &Car, track: &Track, at: f32, much: f32) -> Quat {
    let speed = car.vel.length() as f32;
    let [left, right] = kerbs(car, track);
    let kerb = (right as i32 - left as i32) as f32 * (speed / 12.0).min(1.0);
    let soft = car.soft() as f32 * (speed / 40.0).min(1.0);
    let seconds = at / HZ as f32;
    let stripe = (seconds * 11.0 * TAU).sin();
    let rough = (seconds * 6.9 * TAU).sin() + (seconds * 8.2 * TAU + 1.0).sin() * 0.6;
    Quat::from_euler(EulerRot::XYZ, (soft * rough * 0.0022 + kerb.abs() * stripe * 0.0010) * much, 0.0, (kerb * stripe * 0.0026 + soft * rough * 0.0014) * much)
}
