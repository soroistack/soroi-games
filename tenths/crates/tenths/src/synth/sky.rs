//! Rain, gusts and thunder, made from noise alone, so nothing in them rings.

use super::{Low, Noise, Ring, STEP, ease};

/// What falls on one ear: a wide hush far away, single drops close by, and the drumming on the roof.
#[derive(Default)]
struct Ear {
    hush: [Low; 3],
    /// How loud the drops are that fall right now: small ones, larger ones, and those on the roof.
    drops: [f32; 3],
    tone: [[Low; 2]; 3],
    gust: Low,
    air: [Low; 2],
    howl: Ring,
}

#[derive(Default)]
pub struct Sky {
    ears: [Ear; 2],
    swell: Low,
    rain: f32,
    gale: f32,
}

impl Sky {
    pub fn run(&mut self, rain: f32, gale: f32, speed: f32, noise: &mut Noise) -> [f32; 2] {
        ease(&mut self.rain, rain, 0.35);
        ease(&mut self.gale, gale, 0.5);
        if self.rain < 1e-4 && self.gale < 1e-4 {
            return [0.0; 2];
        }
        let quick = (speed / 60.0).min(1.3);
        let swell = 1.0 + (self.swell.run(noise.next(), 0.5) * 60.0).clamp(-0.25, 0.25);
        let (rain, gale) = (self.rain * swell, self.gale);
        self.ears.each_mut().map(|ear| {
            let n = noise.next();
            let [low, soft, softer] = &mut ear.hush;
            let wide = n - low.run(n, 750.0);
            let hush = softer.run(soft.run(wide, 5200.0), 7800.0) * rain * (0.075 + 0.035 * quick);
            // More rain is more drops, not louder ones.
            let mut patter = 0.0;
            for (i, (often, lasts, cutoff, size)) in [(210.0, 0.0011, 6500.0, 0.34), (75.0, 0.0022, 2900.0, 0.62), (46.0, 0.0060, 620.0, 2.3)].into_iter().enumerate() {
                if noise.next() * 0.5 + 0.5 < often * rain * (1.0 + quick * 0.8) * STEP {
                    let big = noise.next() * 0.5 + 0.5;
                    ear.drops[i] += 0.25 + big * big * 0.75;
                }
                ear.drops[i] *= 1.0 - STEP / lasts;
                let [a, b] = &mut ear.tone[i];
                patter += b.run(a.run(noise.next() * ear.drops[i], cutoff), cutoff) * size;
            }
            let gust = (ear.gust.run(noise.next(), 0.35) * 95.0).clamp(-1.0, 1.0) * 0.5 + 0.5;
            let [a, b] = &mut ear.air;
            let body = b.run(a.run(noise.next(), 150.0 + 330.0 * gust), 260.0 + 420.0 * gust) * 2.6;
            let (leaves, _) = ear.howl.run(noise.next(), 1500.0 + 900.0 * gust, 0.5);
            hush + patter * 0.55 + (body * (0.25 + gust * gust) + leaves * gust * gust * 0.10) * gale
        })
    }
}

/// A bolt so many metres away, `t` seconds after its sound came here.
pub fn thunder(t: f32, far: f32, luck: f32, hiss: f32, ring: &mut Ring) -> (f32, f32) {
    let close = (1.0 - far / 1100.0).max(0.0);
    let spread = 1.1 + far / 1000.0;
    // Every part of the bolt is heard at another time, so it comes in claps that roll away.
    let mut roll = 0.0;
    for i in 0..11 {
        let a = (i as f32 * 0.618 + luck * 7.3).fract();
        let b = (i as f32 * 0.387 + luck * 3.1).fract();
        let at = if i == 0 { 0.0 } else { a * a * spread * 1.8 };
        let since = t - at;
        if since > 0.0 {
            roll += (0.30 + 0.70 * b) * (since * (14.0 + 90.0 * close)).min(1.0) * (-since * (1.3 + 1.6 * b)).exp() * (-at * 0.35).exp();
        }
    }
    let crack = [(0.0, 1.0), (0.055, 0.6), (0.10, 0.9), (0.21, 0.5)].iter().filter(|c| t > c.0).map(|(at, size)| size * (-(t - at) * 38.0).exp()).sum::<f32>();
    let (band, low) = ring.run(hiss, 85.0 + 240.0 * (-t * 0.8).exp() * (0.4 + close) + 1500.0 * close * (-t * 6.0).exp(), 0.6);
    let long = 5.0 + spread;
    let sound = (low * 9.0 + band * 2.4) * roll + hiss * crack * close * close * 0.55;
    (long, sound.tanh())
}
