//! The motor and its gears. Only for the ear and the dial: the sim's car pulls the same at every speed.

use bevy::prelude::*;

use crate::game::{Seat, Seen};

/// Where the revs stop.
pub const LIMIT: f32 = 8600.0;
/// Metres per second at the limit in each gear.
const TOP: [f32; 6] = [15.0, 26.0, 38.0, 50.0, 62.0, 77.0];

#[derive(Component)]
pub struct Motor {
    pub gear: usize,
    pub rpm: f32,
    /// How far the throttle is open: closed for a moment while a gear goes in.
    pub gas: f32,
    /// The limiter takes the spark away for a moment.
    pub cut: bool,
    /// How many times it has changed up.
    pub shifts: u32,
    shifting: f32,
    limiting: f32,
    starts: u32,
}

impl Default for Motor {
    fn default() -> Motor {
        Motor { gear: 1, rpm: 1300.0, gas: 0.0, cut: false, shifts: 0, shifting: 0.0, limiting: 0.0, starts: 0 }
    }
}

pub struct MotorPlugin;

impl Plugin for MotorPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, turn);
    }
}

fn turn(time: Res<Time>, mut seats: Query<(&Seat, &Seen, &mut Motor)>) {
    for (seat, seen, mut motor) in &mut seats {
        one(time.delta_secs(), seat, seen, &mut motor);
    }
}

fn one(dt: f32, seat: &Seat, seen: &Seen, motor: &mut Motor) {
    if motor.starts != seat.starts {
        *motor = Motor { starts: seat.starts, shifts: motor.shifts, ..default() };
    }
    let car = &seat.race.car;
    let speed = seen.vel.dot(seen.rot * Vec3::NEG_Z).abs();
    let at = |gear: usize| speed / TOP[gear - 1] * LIMIT;
    let down = car.grounded() > 0;
    // On the line the clutch is in, and the limiter holds the revs where the car pulls best.
    let waiting = !seat.race.started;
    motor.shifting -= dt;
    let mut gas = if seen.gas { 1.0 } else { 0.0 };
    if motor.shifting > 0.0 {
        // Closed on the way up, a stab of gas on the way down.
        gas = if at(motor.gear) < motor.rpm { 0.0 } else { 0.7 };
    } else if down && seen.gas && motor.gear < TOP.len() && at(motor.gear) > LIMIT * 0.975 {
        motor.gear += 1;
        motor.shifts += 1;
        motor.shifting = 0.11;
    } else if motor.gear > 1 && at(motor.gear - 1) < LIMIT * 0.76 {
        motor.gear -= 1;
        motor.shifting = 0.13;
    }
    let mut want = at(motor.gear).max(1300.0);
    if seen.gas && motor.gear == 1 {
        want = want.max(4600.0);
    }
    motor.limiting -= dt;
    let top = if waiting { LIMIT * 0.74 } else { LIMIT };
    let free = waiting || !down;
    if seen.gas && free && motor.rpm > top * 0.985 && motor.limiting <= 0.0 {
        motor.limiting = 0.09;
    }
    motor.cut = seen.gas && free && motor.limiting > 0.045;
    if seen.gas {
        // Sliding rear wheels turn faster than the road goes by.
        want *= 1.0 + car.drift as f32 * 0.14;
        if free {
            want = if motor.cut { top * 0.90 } else { top * 1.03 };
        }
    }
    let quick = match () {
        _ if motor.shifting > 0.0 => 26.0,
        _ if waiting && !seen.gas => 3.2,
        _ if waiting && motor.rpm < top * 0.9 => 6.0,
        _ => 13.0,
    };
    let rpm = motor.rpm + (want.min(LIMIT * 1.12) - motor.rpm) * (1.0 - (-quick * dt).exp());
    motor.rpm = rpm;
    // The throttle takes a moment to open. That moment is what you hear as a push.
    motor.gas += (gas - motor.gas) * (1.0 - (-dt / if gas > motor.gas { 0.035 } else { 0.028 }).exp());
}
