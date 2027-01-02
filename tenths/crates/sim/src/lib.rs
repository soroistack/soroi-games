//! The whole race without any drawing: same track and same inputs always give the same run, bit for bit.

pub mod bot;
pub mod car;
pub mod challenge;
pub mod coach;
pub mod collide;
pub mod daily;
pub mod edge;
pub mod ground;
pub mod journeys;
pub mod lessons;
pub mod make;
pub mod math;
pub mod ring;
pub mod run;
pub mod track;
pub mod tracks;
pub mod weather;
pub mod yards;

use glam::DVec3;
use serde::{Deserialize, Serialize};

use car::{Car, HZ, RIDE};
use challenge::Twist;
use make::Make;
use track::{Spot, Track};

/// Raise this when a change to the driving makes old runs replay differently, so old best runs are dropped.
pub const RULES: u32 = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The nth lap is done, counted from 0, and how long it alone took. A checkpoint comes with it.
    Lap(usize, u32),
    Finish(u32),
    /// Crossed the finish without all checkpoints.
    Missed,
    Splash,
    Respawn,
}

/// How long each lap took, from the splits of a run.
pub fn lap_times(splits: &[u32], gates: usize) -> Vec<u32> {
    let ends = splits.chunks_exact(gates).map(|lap| lap[gates - 1]);
    ends.scan(0, |before, end| Some(end - std::mem::replace(before, end))).collect()
}

/// Seconds the car sinks before it comes back on its own.
const SINK: f64 = 0.7;
/// Steps after a respawn in which the car gets up to its speed, so you can look first. The clock runs on.
const EASE: u32 = HZ * 95 / 100;

/// The car in slow motion: where it was, where it goes next, and how far it is between them.
#[derive(Clone)]
struct Slow {
    left: u32,
    from: Car,
    to: Car,
    part: f64,
}

#[derive(Clone)]
pub struct Race {
    pub car: Car,
    /// Steps since the start. The clock starts with the first touch of the gas.
    pub ticks: u32,
    pub started: bool,
    pub finished: Option<u32>,
    /// A twist has ended the run before the finish.
    pub out: bool,
    pub splits: Vec<u32>,
    pub events: Vec<Event>,
    pub inputs: Vec<Input>,
    /// Which gates are behind the car.
    pub taken: Vec<bool>,
    last_gate: Option<(Spot, f64)>,
    stuck: f64,
    held_respawn: bool,
    slow: Option<Slow>,
}

pub fn millis(ticks: f64) -> u32 {
    (ticks * 1000.0 / HZ as f64).round() as u32
}

impl Race {
    pub fn new(track: &Track) -> Race {
        Race::with(track, track.make)
    }

    /// With a car of another make than the track is meant for.
    pub fn with(track: &Track, make: Make) -> Race {
        let mut car = car_at(&track.start, make);
        // Let the springs settle, so the car stands still on the line.
        for _ in 0..HZ {
            car.step(Input::default(), track);
        }
        car.tick = 0;
        Race {
            car,
            ticks: 0,
            started: false,
            finished: None,
            out: false,
            splits: Vec::new(),
            events: Vec::new(),
            inputs: Vec::new(),
            taken: vec![false; track.gates.len()],
            last_gate: None,
            stuck: 0.0,
            held_respawn: false,
            slow: None,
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
        if self.finished.is_some() || self.out {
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
        let input = track.twist.map_or(input, |t| t.hands(input));
        self.inputs.push(input);
        let from = self.car.pos;
        self.ticks += 1;
        if let Some(slow) = &mut self.slow {
            slow.left -= 1;
            let t = 1.0 - slow.left as f64 / EASE as f64;
            slow.part += t * t * (3.0 - 2.0 * t);
            if slow.part >= 1.0 {
                slow.part -= 1.0;
                slow.from = slow.to.clone();
                slow.to.tick = self.car.tick;
                slow.to.step(input, track);
            }
            let tick = self.car.tick + 1;
            self.car = slow.to.clone();
            if slow.left == 0 {
                self.slow = None;
            } else {
                self.car.pos = slow.from.pos.lerp(slow.to.pos, slow.part);
                self.car.rot = (slow.from.rot * (1.0 - slow.part) + slow.to.rot * slow.part).normalize();
            }
            self.car.tick = tick;
        } else {
            self.car.step(input, track);
        }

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
            } else if !self.taken[..last].iter().all(|t| *t) {
                // On a circuit everyone starts on this line.
                if track.laps == 0 || self.taken.contains(&true) {
                    self.events.push(Event::Missed);
                    self.out = track.twist == Some(Twist::OneLife);
                }
            } else if self.splits.len() + 1 < track.gates.len() * track.laps {
                self.taken.fill(false);
                self.last_gate = Some((*gate, self.car.vel.length()));
                let lap = self.splits.len() / track.gates.len();
                self.events.push(Event::Checkpoint(self.splits.len(), time));
                self.events.push(Event::Lap(lap, time - lap.checked_sub(1).map_or(0, |l| self.splits[l * track.gates.len() + last])));
                self.splits.push(time);
            } else {
                self.splits.push(time);
                self.finished = Some(time);
                self.events.push(Event::Finish(time));
                return;
            }
        }
        let steep = self.car.hit_n.dot(self.car.up()).abs();
        self.out |= track.twist.is_some_and(|t| t.breaks(self.car.hit, steep));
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
        let on_roof = car.grounded() < 2 && car.vel.length() < 2.0 && !car.hops();
        self.stuck = if wet || on_roof {
            self.stuck + car::DT
        } else {
            0.0
        };
        let asked = input.respawn && !self.held_respawn;
        self.held_respawn = input.respawn;
        if track.twist == Some(Twist::OneLife) {
            self.out |= self.stuck > SINK;
            return;
        }
        if asked || self.stuck > SINK {
            self.stuck = 0.0;
            let (tick, make) = (car.tick, car.make);
            self.car = match &self.last_gate {
                // As fast as you went through, so a jump after a checkpoint stays possible.
                Some((gate, speed)) => {
                    let mut car = car_at(gate, make);
                    car.vel = gate.fwd * *speed;
                    car
                }
                None => car_at(&track.start, make),
            };
            self.car.tick = tick;
            self.ease_in();
            self.events.push(Event::Respawn);
        }
    }

    /// Sets the car down on the road at this node, rolling this fast. Only for games, never in a run for time.
    pub fn bring(&mut self, track: &Track, node: usize, speed: f64) {
        let n = &track.nodes[node];
        let tick = self.car.tick;
        self.car = car_at(&Spot { pos: n.way(), fwd: n.fwd, up: n.up, half: n.half, node }, self.car.make);
        self.car.vel = n.fwd * speed;
        self.car.tick = tick;
        for (taken, gate) in self.taken.iter_mut().zip(&track.gates[..track.gates.len() - 1]) {
            if gate.node <= node && !*taken {
                *taken = true;
                self.splits.push(millis(self.ticks as f64));
                self.last_gate = Some((*gate, speed));
            }
        }
        self.ease_in();
        self.events.push(Event::Respawn);
    }

    fn ease_in(&mut self) {
        self.slow = Some(Slow { left: EASE, from: self.car.clone(), to: self.car.clone(), part: 0.0 });
    }

    /// Steps of slow motion left after a respawn.
    pub fn slow_left(&self) -> u32 {
        self.slow.as_ref().map_or(0, |s| s.left)
    }
}

fn car_at(spot: &Spot, make: Make) -> Car {
    let mut car = Car::new(spot.pos + DVec3::Y * RIDE, math::look(spot.fwd, spot.up));
    car.node = spot.node;
    car.make = make;
    car
}
