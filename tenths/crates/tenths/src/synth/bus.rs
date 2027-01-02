//! The last step before the ear: takes the edge off, keeps a long loud stretch from getting tiring, and never clips.

use super::{RATE, Ring, STEP, ease};

/// How far the loudness is known ahead, in samples.
const AHEAD: usize = 160;

pub struct Bus {
    deep: [f32; 2],
    edge: [Ring; 2],
    sharp: f32,
    whole: f32,
    /// How loud the last seconds were.
    long: f32,
    top: f32,
    gain: f32,
    line: [[f32; 2]; AHEAD],
    at: usize,
}

impl Bus {
    pub fn new() -> Bus {
        Bus { deep: [0.0; 2], edge: Default::default(), sharp: 0.0, whole: 0.0, long: 0.0, top: 0.0, gain: 1.0, line: [[0.0; 2]; AHEAD], at: 0 }
    }

    /// Nothing comes out louder than `most`.
    pub fn run(&mut self, mut v: [f32; 2], most: f32) -> [f32; 2] {
        let mut band = [0.0; 2];
        for s in 0..2 {
            // What is too deep to hear only eats room.
            self.deep[s] += (v[s] - self.deep[s]) * std::f32::consts::TAU * 27.0 * STEP;
            v[s] -= self.deep[s];
            band[s] = self.edge[s].run(v[s], 3300.0, 0.75).0;
        }
        // The ear tires where it hears best. That band only goes down while it stands out.
        let (sharp, whole) = (band[0].abs().max(band[1].abs()), v[0].abs().max(v[1].abs()));
        let time = if sharp > self.sharp { 0.006 } else { 0.09 };
        ease(&mut self.sharp, sharp, time);
        let time = if whole > self.whole { 0.006 } else { 0.09 };
        ease(&mut self.whole, whole, time);
        let over = (self.sharp / (self.whole + 1e-4) - 0.34).max(0.0) * (self.whole * 5.0).min(1.0);
        let less = (over * 2.2).min(0.62);
        for s in 0..2 {
            v[s] -= band[s] * less;
        }

        let time = if self.long < 1e-6 { 0.3 } else { 2.4 };
        ease(&mut self.long, (v[0] * v[0] + v[1] * v[1]) * 0.5, time);
        let calm = 1.0 / (1.0 + (self.long.sqrt() - 0.15).max(0.0) * 1.5);

        let loud = v[0].abs().max(v[1].abs()) * calm;
        self.top = if loud > self.top { loud } else { self.top * (1.0 - STEP / 0.14) };
        // Driving stays below this, so a hit has room to be louder than everything before it.
        let full = most / 1.4;
        let want = if self.top > full { (full / self.top).powf(0.70) } else { 1.0 };
        let time = if want < self.gain { AHEAD as f32 / RATE as f32 / 3.5 } else { 0.10 };
        ease(&mut self.gain, want, time);
        let past = std::mem::replace(&mut self.line[self.at], v);
        self.at = (self.at + 1) % AHEAD;
        // Soft at the very top.
        let bend = most * 0.735;
        past.map(|v| {
            let v = v * calm * self.gain;
            if v.abs() < bend { v } else { v.signum() * (bend + (most - bend) * ((v.abs() - bend) / (most - bend)).tanh()) }
        })
    }
}
