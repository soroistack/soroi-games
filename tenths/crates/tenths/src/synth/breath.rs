//! The air around a glider: it rushes through the body, and off the ground the wings carry it.

use super::engine::Drive;
use super::{Low, Noise, Ring, ease};

#[derive(Default)]
pub struct Breath {
    stream: [Ring; 2],
    sway: Low,
    wings: [Ring; 2],
    carried: f32,
}

impl Breath {
    pub fn run(&mut self, revs: f32, d: &Drive, noise: &mut Noise) -> f32 {
        let go = (d.speed / 76.0).clamp(0.0, 1.3);
        let sway = (self.sway.run(noise.next(), 1.1) * 90.0).clamp(-1.0, 1.0);
        // Two wide bands that open with the speed. Neither is a note.
        let pitch = (520.0 + 1250.0 * go + 500.0 * revs) * (1.0 + sway * 0.06);
        let air = noise.next();
        let mut out = 0.0;
        for (i, times) in [1.0, 2.3].into_iter().enumerate() {
            out += self.stream[i].run(air, pitch * times, 1.3).0 * [0.23, 0.10][i];
        }
        out *= go * go * (0.45 + 0.55 * d.gas);
        // A hop over a kerb is too short for the wings.
        let want = (1.0 - d.road).clamp(0.0, 1.0) * go;
        let time = if want > self.carried { 0.45 } else { 0.10 };
        ease(&mut self.carried, want, time);
        let wind = noise.next();
        for (i, times) in [1.0, 1.9].into_iter().enumerate() {
            let song = (230.0 + 70.0 * go) * times * (1.0 + sway * 0.10);
            out += self.wings[i].run(wind, song, 2.2).0 * self.carried * [0.85, 0.42][i];
        }
        out
    }
}
