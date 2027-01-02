//! The motor and its gears. Only for the ear and the dial: the sim's car pulls the same at every speed.

use bevy::prelude::*;

use crate::game::{Seat, Seen};

/// How a motor revs and what its gearbox does.
pub struct Gears {
    /// Where the revs stop.
    pub limit: f32,
    /// Metres per second at the limit in each gear.
    tops: &'static [f32],
    idle: f32,
    /// The clutch slips at these revs until the road catches up.
    launch: f32,
    /// Where the revs hold on the line, as a share of the limit.
    line: f32,
    /// Up to where they climb with nothing to push, as a share of that. Over 1 it runs into the limiter.
    free: f32,
    /// How quickly the revs follow.
    quick: f32,
    /// How much faster the wheels turn in a slide.
    spin: f32,
    /// Seconds a gear takes on the way up and on the way down.
    up: f32,
    down: f32,
    /// Seconds from one cut of the limiter to the next.
    stutter: f32,
    /// How loud a gear goes in.
    pub clunk: f32,
}

const FIRST: Gears = Gears {
    limit: 8600.0,
    tops: &[15.0, 26.0, 38.0, 50.0, 62.0, 77.0],
    idle: 1300.0,
    launch: 4600.0,
    line: 0.74,
    free: 1.25,
    quick: 1.0,
    spin: 0.14,
    up: 0.11,
    down: 0.13,
    stutter: 0.07,
    clunk: 0.30,
};

static GEARS: [Gears; 8] = [
    FIRST,
    FIRST,
    FIRST,
    FIRST,
    // Wasp: a motorbike motor that is at the limit before you know it.
    Gears {
        limit: 13000.0,
        tops: &[13.0, 22.0, 32.0, 43.0, 56.0, 71.0],
        idle: 1900.0,
        launch: 7800.0,
        line: 0.70,
        free: 1.25,
        quick: 1.7,
        spin: 0.16,
        up: 0.05,
        down: 0.07,
        stutter: 0.06,
        clunk: 0.36,
    },
    // Bison: big pistons that take their time.
    Gears {
        limit: 6200.0,
        tops: &[27.0, 47.0, 67.0, 88.0],
        idle: 760.0,
        launch: 2900.0,
        line: 0.66,
        free: 1.25,
        quick: 0.70,
        spin: 0.24,
        up: 0.21,
        down: 0.23,
        stutter: 0.13,
        clunk: 0.44,
    },
    // Lynx: close gears that keep the turbo awake.
    Gears {
        limit: 7600.0,
        tops: &[15.0, 25.0, 36.0, 48.0, 60.0, 74.0],
        idle: 1150.0,
        launch: 4400.0,
        line: 0.68,
        free: 1.25,
        quick: 1.1,
        spin: 0.10,
        up: 0.07,
        down: 0.09,
        stutter: 0.12,
        clunk: 0.38,
    },
    // Kite: it hums up and never hits the limiter, also not in the air.
    Gears {
        limit: 10500.0,
        tops: &[29.0, 48.0, 66.0, 84.0],
        idle: 1500.0,
        launch: 4300.0,
        line: 0.62,
        free: 0.92,
        quick: 0.62,
        spin: 0.07,
        up: 0.17,
        down: 0.19,
        stutter: 0.08,
        clunk: 0.13,
    },
];

pub fn gears(car: usize) -> &'static Gears {
    &GEARS[car]
}

#[derive(Component)]
pub struct Motor {
    pub gear: usize,
    pub rpm: f32,
    /// How far the throttle is open: closed for a moment while a gear goes in.
    pub gas: f32,
    /// How hard it works: 1 pulls with all it has, -1 holds the car back.
    pub load: f32,
    /// The limiter takes the spark away for a moment.
    pub cut: bool,
    /// How many times it has changed up.
    pub shifts: u32,
    /// How many times it has changed down.
    pub downs: u32,
    /// Seconds until the gear is in, below 0 the time since.
    shifting: f32,
    limiting: f32,
    /// How fast the revs climb or fall, each second.
    flow: f32,
    /// The speed a frame ago and how fast it grows.
    speed: f32,
    push: f32,
    starts: u32,
}

impl Default for Motor {
    fn default() -> Motor {
        Motor { gear: 1, rpm: FIRST.idle, gas: 0.0, load: 0.0, cut: false, shifts: 0, downs: 0, shifting: -1.0, limiting: 0.0, flow: 0.0, speed: 0.0, push: 0.0, starts: 0 }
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
    if dt <= 0.0 {
        return;
    }
    let g = gears(seat.car);
    let car = &seat.race.car;
    let speed = seen.vel.dot(seen.rot * Vec3::NEG_Z).abs();
    if motor.starts != seat.starts {
        *motor = Motor { rpm: g.idle, starts: seat.starts, shifts: motor.shifts, downs: motor.downs, speed, ..default() };
    }
    // Another car can have fewer gears.
    motor.gear = motor.gear.min(g.tops.len());
    let at = |gear: usize| speed / g.tops[gear - 1] * g.limit;
    let down = car.grounded() > 0;
    let sliding = car.drift as f32;
    // On the line the clutch is in, and the limiter holds the revs where the car pulls best.
    let waiting = !seat.race.started;
    let free = waiting || !down;
    motor.shifting -= dt;
    let mut gas = if seen.gas { 1.0 } else { 0.0 };
    if motor.shifting > 0.0 {
        // Closed on the way up, a stab of gas on the way down.
        gas = if at(motor.gear) < motor.rpm { 0.0 } else { 0.7 };
    } else if down && seen.gas && sliding < 0.4 && motor.gear < g.tops.len() && at(motor.gear) > g.limit * 0.975 {
        motor.gear += 1;
        motor.shifts += 1;
        motor.shifting = g.up;
    } else if motor.gear > 1 && at(motor.gear - 1) < g.limit * 0.76 {
        motor.gear -= 1;
        motor.downs += 1;
        motor.shifting = g.down;
    }

    motor.limiting -= dt;
    let top = if waiting { g.limit * g.line } else { g.limit };
    if seen.gas && free && motor.rpm > top * 0.985 && motor.limiting <= 0.0 {
        motor.limiting = g.stutter;
    }
    motor.cut = seen.gas && free && motor.limiting > g.stutter * 0.5;

    let mut road = at(motor.gear).max(g.idle);
    if seen.gas {
        // Sliding rear wheels turn faster than the road goes by.
        road *= 1.0 + sliding * g.spin * (0.7 + 2.6 * car.slip().abs() as f32);
        if motor.gear == 1 {
            // The clutch slips until the car has caught up with the motor.
            road = road.max(g.launch * (1.13 - 0.28 * (speed / 6.0).min(1.0)));
        }
    }
    let road = road.min(g.limit * 1.12);
    // For a moment after a gear went in the revs swing past their place.
    let (stiff, calm) = if motor.shifting > -0.25 { (30.0, 0.60) } else { (26.0, 0.95) };
    let light = g.quick * g.limit / 8600.0;
    let steps = (dt * 240.0).ceil().min(60.0);
    let part = (dt / steps).min(1.0 / 240.0);
    for _ in 0..steps as usize {
        if free {
            // Nothing holds the motor back but its own weight.
            let climb = 26_000.0 * light * (g.free - motor.rpm / top).clamp(-0.4, 0.55) * motor.gas;
            let fall = (2200.0 + motor.rpm * 0.7) * g.quick * (1.0 - motor.gas);
            motor.flow = if motor.cut { -9000.0 } else { climb - fall };
        } else {
            motor.flow += ((road - motor.rpm) * stiff * stiff - 2.0 * calm * stiff * motor.flow) * part;
        }
        motor.rpm = (motor.rpm + motor.flow * part).clamp(g.idle, g.limit * 1.12);
    }

    // The throttle takes a moment to open. That moment is what you hear as a push.
    motor.gas += (gas - motor.gas) * (1.0 - (-dt / if gas > motor.gas { 0.035 } else { 0.028 }).exp());

    let push = ((speed - motor.speed) / dt).clamp(-40.0, 40.0);
    motor.speed = speed;
    motor.push += (push - motor.push) * (1.0 - (-dt / 0.12).exp());
    let revs = motor.rpm / g.limit;
    let load = if gas == 0.0 {
        -((revs - 0.16) * 1.5).clamp(0.0, 1.0)
    } else if free {
        0.25
    } else {
        // At top speed it only holds against the wind. Low in a gear it has to work.
        (0.30 + motor.push / 16.0 + 0.30 * (1.0 - revs)).max(0.9 * sliding).clamp(0.25, 1.0)
    };
    motor.load += (load - motor.load) * (1.0 - (-dt / 0.05).exp());
}