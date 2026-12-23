//! The whole race without any drawing: same track and same inputs always give the same run, bit for bit.

pub mod bot;
pub mod car;
pub mod collide;
pub mod daily;
pub mod ground;
pub mod math;
pub mod run;
pub mod track;
pub mod tracks;

use glam::DVec3;

use car::{Car, HZ, RIDE};
use track::{Spot, Track};

/// Raise this when a change to the driving makes old runs replay differently, so old best runs are dropped.
pub const RULES: u32 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    /// -127 left to 127 right.
    pub steer: i8,
    pub gas: bool,
    pub brake: bool,
    /// Back to the last checkpoint.
    pub respawn: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Start,
    /// The nth gate, counted from 0, and the race time in milliseconds.
    Checkpoint(usize, u32),
    Finish(u32),
    /// Crossed the finish without all checkpoints.
    Missed,
    Splash,
    Respawn,
}

/// Seconds the car sinks before it comes back on its own.
const SINK: f64 = 0.7;

#[derive(Clone)]
pub struct Race {
    pub car: Car,
    /// Steps since the start. The clock starts with the first touch of the gas.
    pub ticks: u32,
    pub started: bool,
    pub finished: Option<u32>,
    pub splits: Vec<u32>,
    pub events: Vec<Event>,
    pub inputs: Vec<Input>,
    taken: Vec<bool>,
    last_gate: Option<(Spot, f64)>,
    stuck: f64,
    held_respawn: bool,
}

pub fn millis(ticks: f64) -> u32 {
    (ticks * 1000.0 / HZ as f64).round() as u32
}

impl Race {
    pub fn new(track: &Track) -> Race {
        let mut car = car_at(&track.start);
        // Let the springs settle, so the car stands still on the line.
        for _ in 0..HZ {
            car.step(Input::default(), track);
        }
        Race {
            car,
            ticks: 0,
            started: false,
            finished: None,
            splits: Vec::new(),
            events: Vec::new(),
            inputs: Vec::new(),
            taken: vec![false; track.gates.len()],
            last_gate: None,
            stuck: 0.0,
            held_respawn: false,
        }
    }

    /// Whether the nth gate is behind the car.
    pub fn taken(&self, gate: usize) -> bool {
        self.taken[gate] || self.finished.is_some()
    }

    pub fn time(&self) -> u32 {
        self.finished.unwrap_or(millis(self.ticks as f64))
    }

    pub fn step(&mut self, input: Input, track: &Track) {
        self.events.clear();
        if !self.started {
            if !input.gas {
                return;
            }
            self.started = true;
            self.events.push(Event::Start);
        }
        if self.finished.is_some() {
            // The run is over: roll to a stop.
            let going = self.car.vel.dot(self.car.fwd()) > 1.0;
            self.car.step(
                Input {
                    brake: going,
                    ..Input::default()
                },
                track,
            );
            return;
        }
        self.inputs.push(input);
        let from = self.car.pos;
        self.car.step(input, track);
        self.ticks += 1;

        let last = track.gates.len() - 1;
        for (i, gate) in track.gates.iter().enumerate() {
            let Some(part) = gate.crossed(from, self.car.pos).filter(|_| !self.taken[i]) else {
                continue;
            };
            let time = millis(self.ticks as f64 - 1.0 + part);
            if i < last {
                self.taken[i] = true;
                self.last_gate = Some((*gate, self.car.vel.length()));
                self.events.push(Event::Checkpoint(self.splits.len(), time));
                self.splits.push(time);
            } else if self.splits.len() == last {
                self.splits.push(time);
                self.finished = Some(time);
                self.events.push(Event::Finish(time));
                return;
            } else {
                self.events.push(Event::Missed);
            }
        }
        self.rescue(input, track);
    }

    fn rescue(&mut self, input: Input, track: &Track) {
        let car = &mut self.car;
        let wet = car.pos.y < 0.3;
        if wet && self.stuck == 0.0 {
            self.events.push(Event::Splash);
        }
        if wet {
            car.vel -= car.vel * 6.0 * car::DT;
        }
        let on_roof = car.grounded() == 0 && car.vel.length() < 2.0;
        self.stuck = if wet || on_roof {
            self.stuck + car::DT
        } else {
            0.0
        };
        let asked = input.respawn && !self.held_respawn;
        self.held_respawn = input.respawn;
        if asked || self.stuck > SINK {
            self.stuck = 0.0;
            self.car = match &self.last_gate {
                // As fast as you went through, so a jump after a checkpoint stays possible.
                Some((gate, speed)) => {
                    let mut car = car_at(gate);
                    car.vel = gate.fwd * *speed;
                    car
                }
                None => car_at(&track.start),
            };
            self.events.push(Event::Respawn);
        }
    }
}

fn car_at(spot: &Spot) -> Car {
    Car::new(spot.pos + DVec3::Y * RIDE, math::look(spot.fwd, spot.up))
}
