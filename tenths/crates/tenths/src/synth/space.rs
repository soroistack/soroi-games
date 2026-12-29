//! The room around the car. Each wall sends the sound back as late as it is far, two walls throw it to and fro, and a
//! roof keeps it in. Out in the open only a short, quiet tail is left.

use std::f32::consts::TAU;

use super::{Low, RATE, STEP, ease};

/// The last three quarters of a second. A power of two, so it wraps with a mask.
const PAST: usize = 32768;

/// A place in the past that can move. A big step fades over and a small one glides, so nothing squeaks.
#[derive(Default)]
struct Tap {
    at: f32,
    next: f32,
    over: f32,
}

impl Tap {
    fn read(&mut self, past: &[f32], head: usize, want: f32) -> f32 {
        let look = |back: f32| {
            let i = back as usize;
            let a = past[(head + PAST - i) & (PAST - 1)];
            let b = past[(head + PAST - i - 1) & (PAST - 1)];
            a + (b - a) * back.fract()
        };
        if self.over <= 0.0 {
            if (want - self.at).abs() < 260.0 {
                ease(&mut self.at, want, 0.12);
                return look(self.at);
            }
            self.next = want;
            self.over = 1.0;
        }
        self.over -= STEP / 0.05;
        let out = look(self.at) * self.over.max(0.0) + look(self.next) * (1.0 - self.over).min(1.0);
        if self.over <= 0.0 {
            self.at = self.next;
        }
        out
    }
}

const LINES: [usize; 8] = [1117, 1399, 1733, 2081, 2473, 2843, 3331, 3911];

pub struct Space {
    past: Vec<f32>,
    head: usize,
    walls: [Tap; 2],
    dull: [Low; 2],
    again: [Tap; 2],
    dark: [Low; 2],
    lines: [Vec<f32>; 8],
    at: [usize; 8],
    soft: [Low; 8],
    keep: [f32; 8],
    boom: Low,
    turn: f32,
    sway: [f32; 2],
    count: u32,
}

impl Space {
    pub fn new() -> Space {
        Space {
            past: vec![0.0; PAST],
            head: 0,
            walls: Default::default(),
            dull: Default::default(),
            again: Default::default(),
            dark: Default::default(),
            lines: LINES.map(|n| vec![0.0; n]),
            at: [0; 8],
            soft: Default::default(),
            keep: [0.0; 8],
            boom: Low::default(),
            turn: 0.0,
            sway: [0.0; 2],
            count: 0,
        }
    }

    /// `car` is what the car itself makes, `tail` what always has a little echo. Walls are in metres.
    pub fn run(&mut self, car: f32, tail: f32, roof: f32, walls: [f32; 2]) -> [f32; 2] {
        if self.count % 64 == 0 {
            let lasts = 0.75 + 1.75 * roof;
            self.keep = LINES.map(|n| 10f32.powf(-3.0 * n as f32 * STEP / lasts));
            self.turn = (self.turn + 64.0 * STEP * 0.37) % 1.0;
            self.sway = [(self.turn * TAU).sin(), (self.turn * TAU).cos()].map(|v| 9.0 + v * 8.0);
        }
        self.count = self.count.wrapping_add(1);

        // From the wall and back. The closer, the brighter and louder.
        let late = |metres: f32| (metres.max(1.5) * 2.0 / 343.0 * RATE as f32).min(PAST as f32 - 4.0);
        let loud = |metres: f32| ((58.0 - metres) / 20.0).clamp(0.0, 1.0) / (1.0 + metres / 9.0);
        let both = loud(walls[0]).min(loud(walls[1]));
        let first = [0, 1].map(|s| {
            let v = self.walls[s].read(&self.past, self.head, late(walls[s]));
            self.dull[s].run(v, 5200.0 / (1.0 + walls[s] / 16.0)) * loud(walls[s])
        });
        // Over to the other wall and back again.
        let second = [0, 1].map(|s| {
            let v = self.again[s].read(&self.past, self.head, late(walls[0] + walls[1] + walls[s] * 0.5));
            self.dark[s].run(v, 1900.0) * both
        });
        self.head = (self.head + 1) & (PAST - 1);
        self.past[self.head] = car + (second[0] + second[1]) * 0.34 + 1e-9;

        let mut out = [0.0; 8];
        for i in 0..8 {
            let line = &self.lines[i];
            // Two lines wander a little, so the tail never settles on one pitch.
            let v = if i < 2 {
                let back = self.sway[i];
                let (from, part) = (self.at[i] + back as usize, back.fract());
                let (a, b) = (line[from % line.len()], line[(from + 1) % line.len()]);
                a + (b - a) * part
            } else {
                line[self.at[i]]
            };
            out[i] = self.soft[i].run(v, 3300.0 + 1500.0 * roof) * self.keep[i];
        }
        let mean = out.iter().sum::<f32>() / 4.0;
        let into = tail + (car + first[0] + first[1]) * roof * 0.17;
        for i in 0..8 {
            let at = self.at[i];
            self.lines[i][at] = into * if i % 2 == 0 { 1.0 } else { -1.0 } + out[i] - mean + 1e-9;
            self.at[i] = (at + 1) % LINES[i];
        }
        // Under a roof the low end piles up.
        let boom = self.boom.run(car, 105.0) * roof * 0.55;
        let hall = 0.42 + 0.30 * roof;
        [0, 1].map(|s| {
            let wide = out[s] - out[s + 2] + out[s + 4] - out[s + 6];
            first[s] * 0.62 + first[1 - s] * 0.16 + second[1 - s] * 0.42 + wide * hall + boom
        })
    }
}
