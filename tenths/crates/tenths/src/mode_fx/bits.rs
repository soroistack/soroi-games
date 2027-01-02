//! Everything that flies about in the party games: fire, smoke, paper, stars, sparks, and rings that run over the road.

use bevy::prelude::*;

use super::models::{Sheets, disc, floor, glow, ring};
use super::{between, scatter};
use crate::game::Seen;
use crate::shape::rgb;

/// The most pieces in the air at once.
const MOST: usize = 420;
/// Seconds a burnt place stays.
const BURNT: f32 = 9.0;
/// Seconds the light of a bang lasts.
const FLASH: f32 = 0.45;

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    /// Burns first, then it is smoke.
    Fire,
    Smoke,
    Paper,
    Spark,
}

struct Bit {
    look: Look,
    pos: Vec3,
    vel: Vec3,
    age: f32,
    life: f32,
    size: f32,
    axis: Vec3,
    seed: f32,
    color: LinearRgba,
}

/// A ring that runs out over the road.
struct Wave {
    at: Vec3,
    up: Vec3,
    age: f32,
    life: f32,
    wide: f32,
    color: LinearRgba,
}

/// A place on the road, which way is up there, and seconds since then.
type Spot = (Vec3, Vec3, f32);

#[derive(Default)]
pub struct Bits {
    bits: Vec<Bit>,
    waves: Vec<Wave>,
    burnt: Vec<Spot>,
    flash: Option<Spot>,
}

impl Bits {
    pub fn throw(&mut self, look: Look, pos: Vec3, vel: Vec3, size: f32, life: f32, color: LinearRgba) {
        if self.bits.len() < MOST {
            self.bits.push(Bit { look, pos, vel, age: 0.0, life, size, axis: scatter(1.0).normalize_or(Vec3::X), seed: fastrand::f32(), color });
        }
    }

    pub fn wave(&mut self, seen: &Seen, wide: f32, life: f32, color: LinearRgba) {
        self.waves.push(Wave { at: floor(seen), up: seen.rot * Vec3::Y, age: 0.0, life, wide, color });
    }

    /// The car goes up in paper of its own colour.
    pub fn pieces(&mut self, seen: &Seen, color: LinearRgba) {
        let colors = [color, color, color, rgb(0.95, 0.94, 0.90), rgb(0.99, 0.80, 0.22)];
        for i in 0..110 {
            let vel = seen.vel * 0.45 + scatter(16.0) + Vec3::Y * between(3.0, 14.0);
            let at = seen.pos + seen.rot * (scatter(1.0) * Vec3::new(1.8, 0.9, 4.0));
            self.throw(Look::Paper, at, vel, between(0.15, 0.34), between(1.3, 2.6), colors[i % colors.len()]);
        }
        for _ in 0..12 {
            self.throw(Look::Smoke, seen.pos + scatter(2.5), seen.vel * 0.3 + scatter(8.0), between(1.0, 1.9), between(0.6, 1.1), rgb(0.86, 0.86, 0.86).with_alpha(0.8));
        }
    }

    pub fn bang(&mut self, seen: &Seen, on_road: bool) {
        let up = seen.rot * Vec3::Y;
        let middle = seen.pos + up * 0.6;
        self.flash = Some((middle, up, 0.0));
        if on_road {
            self.burnt.push((floor(seen), up, 0.0));
        }
        self.wave(seen, 15.0, 0.60, rgb(1.0, 0.66, 0.30) * 2.8);
        self.wave(seen, 8.0, 0.95, rgb(1.0, 0.33, 0.10) * 1.6);
        let coal = rgb(0.20, 0.185, 0.18);
        for _ in 0..22 {
            let out = scatter(2.0).normalize_or(Vec3::Y);
            let vel = seen.vel * 0.2 + out * between(3.0, 11.0) + up * between(2.0, 10.0);
            self.throw(Look::Fire, middle + out * 0.6, vel, between(1.3, 2.7), between(0.9, 1.9), coal.with_alpha(0.92));
        }
        // Dust that runs out flat over the road.
        for i in 0..16 {
            let out = Quat::from_axis_angle(up, i as f32 / 16.0 * std::f32::consts::TAU) * up.any_orthonormal_vector();
            let vel = out * between(13.0, 19.0) + up * between(0.3, 1.6);
            self.throw(Look::Smoke, floor(seen) + out + up * 0.4, vel, between(1.4, 2.3), between(0.9, 1.6), rgb(0.60, 0.56, 0.52).with_alpha(0.6));
        }
        for _ in 0..70 {
            let vel = seen.vel * 0.3 + scatter(38.0) + up * between(3.0, 16.0);
            self.throw(Look::Spark, middle, vel, between(0.06, 0.12), between(0.4, 1.1), rgb(1.0, 0.62, 0.20) * 4.5);
        }
        for _ in 0..26 {
            let vel = seen.vel * 0.3 + scatter(17.0) + up * between(5.0, 13.0);
            self.throw(Look::Paper, middle, vel, between(0.12, 0.30), between(1.0, 1.9), rgb(0.07, 0.07, 0.08));
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.bits.retain_mut(|b| {
            let (fall, drag) = match b.look {
                Look::Fire => (-2.2, 2.4),
                Look::Smoke => (-0.8, 2.8),
                Look::Paper => (7.0, 1.5),
                Look::Spark => (13.0, 0.7),
            };
            b.age += dt;
            b.vel *= (-drag * dt).exp();
            b.vel.y -= fall * dt;
            b.pos += b.vel * dt;
            b.age < b.life
        });
        self.waves.retain_mut(|w| {
            w.age += dt;
            w.age < w.life
        });
        self.burnt.retain_mut(|b| {
            b.2 += dt;
            b.2 < BURNT
        });
        self.flash = self.flash.map(|(at, up, age)| (at, up, age + dt)).filter(|f| f.2 < FLASH);
    }

    pub fn draw(&self, sheets: &mut Sheets) {
        let Sheets { solid, smoke, light, burnt } = sheets;
        for b in &self.bits {
            let t = b.age / b.life;
            let turn = Quat::from_axis_angle(b.axis, b.age * 9.0 + b.seed * 6.0);
            let (x, y) = (turn * Vec3::X, turn * Vec3::Y);
            match b.look {
                Look::Fire | Look::Smoke => {
                    // Quick to open up, slow to thin out.
                    let size = b.size * (0.35 + 0.65 * (1.0 - (1.0 - t).powi(3)));
                    let hot = if b.look == Look::Fire { (1.0 - t * 2.4).max(0.0) } else { 0.0 };
                    glow(smoke, b.pos, size, b.color.with_alpha(b.color.alpha * (1.0 - t).powf(0.8)), b.seed);
                    if hot > 0.0 {
                        glow(light, b.pos, size * 0.98, (rgb(1.0, 0.28 + 0.42 * hot, 0.05 + 0.25 * hot * hot) * 1.9).with_alpha(hot), 0.0);
                    }
                }
                Look::Paper => {
                    let (x, y) = (x * b.size * 0.5, y * b.size * 0.8 * ((1.0 - t) * 5.0).min(1.0));
                    solid.quad([b.pos - x - y, b.pos + x - y, b.pos + x + y, b.pos - x + y], b.color);
                }
                Look::Spark => {
                    let long = b.vel * 0.024 + b.axis * 0.03;
                    let color = b.color.with_alpha(1.0 - t);
                    for side in [b.vel.cross(Vec3::Y), b.vel.cross(Vec3::X)] {
                        let side = side.normalize_or(Vec3::X) * b.size * 0.5;
                        light.quad([b.pos - long, b.pos - side, b.pos + long, b.pos + side], color);
                    }
                }
            }
        }
        for w in &self.waves {
            let t = w.age / w.life;
            let wide = w.wide * (1.0 - (1.0 - t).powi(3));
            ring(light, w.at + w.up * 0.2 * t, w.up, wide.max(0.4), 0.4 + 1.3 * t, w.color.with_alpha((1.0 - t).powi(2)));
        }
        if let Some((at, up, age)) = self.flash {
            let (quick, slow) = ((1.0 - age / 0.20).max(0.0), 1.0 - age / FLASH);
            glow(light, at, 3.0 + 14.0 * age, (rgb(1.0, 0.90, 0.70) * 3.0).with_alpha(quick), 0.0);
            glow(light, at, 6.5 + 8.0 * age, rgb(1.0, 0.50, 0.18).with_alpha(slow * slow * 0.9), 0.0);
            let warm = |a: f32| rgb(1.0, 0.52, 0.20).with_alpha(a * slow * slow);
            disc(light, at - up * 0.95, up, &[(0.0, warm(1.2)), (4.0, warm(0.6)), (8.0, warm(0.18)), (13.0, warm(0.0))]);
        }
        for (at, up, age) in &self.burnt {
            let strong = 0.85 * ((BURNT - age) / 3.0).min(1.0);
            let black = |a: f32| LinearRgba::new(0.012, 0.010, 0.009, a * strong);
            disc(burnt, *at, *up, &[(0.0, black(1.0)), (1.4, black(0.92)), (2.4, black(0.5)), (3.0, black(0.18)), (3.9, black(0.0))]);
        }
    }
}
