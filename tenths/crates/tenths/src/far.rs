//! What stands at the edge of the world: mountains, mesas, wooded hills, a skyline, a volcano. A ring around the land,
//! too far away to ever drive there.

use std::f32::consts::{FRAC_PI_4, TAU};

use bevy::prelude::*;
use fastrand::Rng;
use tenths_sim::ground::Land;
use tenths_sim::track::Track;

use crate::noise::{fbm2, noise, rows, smoothstep};
use crate::scenery::lump;
use crate::shape::{Shape, Skin, on, rgb};
use crate::town::{bar, paint, steel, stone};

const NEAR: f32 = 1430.0;
const FAR: f32 = 2640.0;
const ROUND: usize = 480;
const DEEP: usize = 34;
/// The volcano: metres from the middle, radius, height and radius of its crater.
const CONE: (f32, f32, f32, f32) = (2030.0, 590.0, 560.0, 80.0);

struct Ring<'a> {
    track: &'a Track,
    middle: Vec2,
    land: Land,
}

fn ring(track: &Track) -> Option<Ring<'_>> {
    let (corner, size) = track.ground.area();
    let middle = (corner + size / 2.0).as_vec2();
    (track.ground.high(middle.x as f64, middle.y as f64) > -90.0).then_some(Ring { track, middle, land: track.ground.land })
}

/// Where the volcano smokes.
pub fn crater(track: &Track) -> Option<Vec3> {
    let ring = ring(track).filter(|r| r.land == Land::Volcano)?;
    let at = ring.cone();
    Some(Vec3::new(at.x, CONE.2 * 0.86, at.y))
}

/// Mountain ridges, from 0 to about 1.
fn ridges(p: Vec2, octaves: usize) -> f32 {
    let (mut q, mut sum, mut part, mut sharp) = (p, 0.0, 0.56, 1.0f32);
    for i in 0..octaves {
        let line = 1.0 - (noise(Vec3::new(q.x, i as f32 * 7.3, q.y), 0) * 2.0 - 1.0).abs();
        let line = line * line * sharp;
        sum += line * part;
        sharp = (line * 1.9).min(1.0);
        part *= 0.5;
        q = Vec2::new(q.x * 0.8 - q.y * 0.6, q.x * 0.6 + q.y * 0.8) * 2.07;
    }
    sum
}

impl Ring<'_> {
    /// The volcano is ahead of you at the start.
    fn cone(&self) -> Vec2 {
        let ahead = self.track.start.fwd.as_vec3().xz().normalize_or(Vec2::X);
        self.middle + Vec2::from_angle(0.22).rotate(ahead) * CONE.0
    }

    /// The way out to the open sea.
    fn sea(&self) -> Vec2 {
        Vec2::from_angle((self.track.seed % 8) as f32 * FRAC_PI_4)
    }

    /// From 0 out at sea to 1 on the side of the land.
    fn inland(&self, way: Vec2) -> f32 {
        if self.land.sea() { smoothstep(0.10, 0.50, -way.dot(self.sea())) } else { 1.0 }
    }

    fn high(&self, p: Vec2) -> f32 {
        let out = p - self.middle;
        let far = out.length();
        let t = (far - NEAR) / (FAR - NEAR);
        let q = p + (self.track.seed % 97) as f32 * 311.0;
        let rise = smoothstep(0.02, 0.72, t);
        let hills = match self.land {
            Land::Alps => 60.0 + 150.0 * fbm2(q / 420.0, 3) * rise + 690.0 * ridges(q / 1150.0, 5) * rise,
            Land::Winter => 45.0 + 130.0 * fbm2(q / 420.0, 3) * rise + 470.0 * ridges(q / 980.0, 5) * rise,
            Land::Canyon | Land::Gorge => {
                let m = fbm2(q / 560.0, 3);
                let step = |a: f32, b: f32| smoothstep(a, b, m);
                12.0 + 55.0 * step(0.36, 0.50) + 125.0 * step(0.50, 0.53) + 95.0 * step(0.58, 0.61) + 12.0 * fbm2(q / 90.0, 2)
            }
            // Low bare hills on the other shore of the salt.
            Land::Salt => 6.0 + 110.0 * fbm2(q / 520.0, 4) * rise + 60.0 * ridges(q / 1300.0, 3) * rise,
            // Peaks that stand out of the sea of clouds.
            Land::Summit => -40.0 + 520.0 * ridges(q / 900.0, 5) * rise,
            Land::Autumn | Land::Blossom | Land::Timber => 40.0 + 190.0 * fbm2(q / 520.0, 4) * rise + 90.0 * ridges(q / 1400.0, 3) * rise,
            Land::Coast => 30.0 + 150.0 * fbm2(q / 480.0, 4) * rise + 230.0 * ridges(q / 1300.0, 4) * rise,
            Land::City | Land::Port | Land::Metro | Land::Airfield => 8.0 + 85.0 * fbm2(q / 520.0, 3) * smoothstep(0.35, 1.0, t),
            Land::Lagoon => return -30.0,
            Land::Volcano => {
                let d = p.distance(self.cone());
                let side = (1.0 - d / CONE.1).max(0.0);
                let gullies = 1.0 - 0.13 * ridges(out / 150.0, 2) * smoothstep(0.0, 0.3, side) * smoothstep(1.0, 0.8, side);
                let cone = CONE.2 * side.powf(1.45) * gullies;
                let edge = CONE.2 * (1.0 - CONE.3 / CONE.1).powf(1.45);
                let cone = if d < CONE.3 { edge - 46.0 * (1.0 - d / CONE.3) } else { cone };
                25.0 + 175.0 * ridges(q / 700.0, 4) * rise * smoothstep(0.55, 0.0, side) + cone
            }
        };
        let ground = (self.track.ground.high(p.x as f64, p.y as f64) as f32).clamp(-20.0, 160.0);
        // It comes up out of the land and does not begin with an edge.
        let foot = smoothstep(0.0, 0.26, t);
        let high = (ground - 14.0) * (1.0 - foot) + (ground.max(0.0) * 0.5 + hills) * foot;
        let inland = self.inland(out / far.max(1.0));
        -30.0 + (high + 30.0) * inland
    }

    /// What lies on it: snow and wood.
    fn cover(&self, p: Vec3, n: Vec3) -> (f32, f32) {
        let patch = fbm2(p.xz() / 160.0, 3) - 0.5;
        let level = smoothstep(0.50, 0.74, n.y);
        match self.land {
            Land::Alps | Land::Summit => {
                let snow = smoothstep(230.0, 340.0, p.y + patch * 190.0) * level;
                (snow, smoothstep(230.0, 150.0, p.y + patch * 120.0) * 0.9)
            }
            Land::Winter => (level, smoothstep(210.0, 120.0, p.y + patch * 160.0) * smoothstep(-0.05, 0.10, patch)),
            Land::Autumn | Land::Coast | Land::Blossom | Land::Timber | Land::Airfield => (0.0, smoothstep(-0.16, 0.02, patch) * level),
            _ => (0.0, 0.0),
        }
    }

    fn hills(&self, shape: &mut Shape) {
        let place = |i: usize, j: usize| {
            let far = NEAR + (FAR - NEAR) * j as f32 / (DEEP - 1) as f32;
            self.middle + Vec2::from_angle((i % ROUND) as f32 / ROUND as f32 * TAU) * far
        };
        let mut high = vec![0.0f32; ROUND * DEEP];
        rows(&mut high, ROUND, |j, row| {
            for (i, out) in row.iter_mut().enumerate() {
                *out = self.high(place(i, j));
            }
        });
        let at = |i: usize, j: usize| {
            let p = place(i, j);
            Vec3::new(p.x, high[j * ROUND + i % ROUND], p.y)
        };
        let columns = ROUND + 1;
        let points: Vec<_> = (0..columns * DEEP)
            .map(|k| {
                let (i, j) = (k % columns, k / columns);
                let p = at(i, j);
                let along = at(i + 1, j) - at(i + ROUND - 1, j);
                let out = at(i, (j + 1).min(DEEP - 1)) - at(i, j.saturating_sub(1));
                let n = along.cross(out).normalize_or(Vec3::Y);
                let (snow, wood) = self.cover(p, n);
                (p, n, on(LinearRgba::rgb(0.0, snow, wood), Skin::Land), Vec2::ZERO)
            })
            .collect();
        shape.net(&points, columns, |k| {
            let y = |k: usize| points[k].0.y;
            y(k).max(y(k + 1)).max(y(k + columns)).max(y(k + columns + 1)) > -4.0
        });
    }

    /// Steep green towers of rock that stand in the sea.
    fn towers(&self, shape: &mut Shape, dice: &mut Rng) {
        for _ in 0..13 {
            let (a, far) = (dice.f32() * TAU, 1500.0 + dice.f32() * 800.0);
            let group = self.middle + Vec2::from_angle(a) * far;
            for _ in 0..dice.usize(2..6) {
                let p = group + Vec2::new(dice.f32() - 0.5, dice.f32() - 0.5) * 330.0;
                let (wide, tall, seed) = (38.0 + dice.f32() * 62.0, 70.0 + dice.f32() * 150.0, dice.f32() * 90.0);
                if self.track.ground.high(p.x as f64, p.y as f64) > -4.0 {
                    continue;
                }
                let size = Vec3::new(wide, tall * 0.72, wide * 0.8);
                lump(shape, Vec3::new(p.x, tall * 0.28, p.y), size, seed, 0.85, (22, 16), on(LinearRgba::rgb(0.0, 0.0, 0.7), Skin::Land));
            }
        }
    }

    /// The place where something stands out there, or None at sea.
    fn stand(&self, angle: f32, far: f32) -> Option<Vec3> {
        let p = self.middle + Vec2::from_angle(angle) * far;
        let y = self.high(p);
        (y > 1.0).then_some(Vec3::new(p.x, y - 6.0, p.y))
    }

    fn skyline(&self, shape: &mut Shape, dice: &mut Rng) {
        let tones = [rgb(0.60, 0.57, 0.52), rgb(0.42, 0.46, 0.52), rgb(0.30, 0.34, 0.40), rgb(0.70, 0.67, 0.61)];
        for _ in 0..6 {
            let (middle, center) = (dice.f32() * TAU, 1720.0 + dice.f32() * 300.0);
            for _ in 0..26 {
                let off = (dice.f32() + dice.f32() - 1.0) * 0.21;
                let far = center + (dice.f32() - 0.5) * 260.0;
                let (wide, deep, luck, turn) = (22.0 + dice.f32() * 26.0, 22.0 + dice.f32() * 26.0, dice.f32(), dice.f32() * 0.5);
                let tone = tones[dice.usize(0..tones.len())];
                let Some(foot) = self.stand(middle + off, far) else { continue };
                // The highest ones are in the middle.
                let tall = 34.0 + (210.0 * (1.0 - off.abs() / 0.21).powf(1.6) * (0.35 + luck * 0.65)).max(luck * 40.0);
                let place = Transform::from_translation(foot + Vec3::Y * tall / 2.0).with_rotation(Quat::from_rotation_y(turn));
                shape.cuboid(place, Vec3::new(wide, tall, deep), on(tone, Skin::Windows));
                if tall > 120.0 {
                    let up = place * Transform::from_xyz(0.0, tall * 0.64, 0.0);
                    shape.cuboid(up, Vec3::new(wide * 0.6, tall * 0.28, deep * 0.6), on(tone, Skin::Windows));
                    let top = foot + Vec3::Y * tall * 1.28;
                    shape.tube(top, top + Vec3::Y * 34.0, 1.1, steel());
                }
            }
        }
    }

    /// A long bridge over the water.
    fn bridge(&self, shape: &mut Shape) {
        let way = self.sea();
        let at = self.middle + way * 1640.0;
        let along = Vec3::new(-way.y, 0.0, way.x);
        let v = |x: f32, y: f32| Vec3::new(at.x, y, at.y) + along * x;
        let red = paint(0.62, 0.20, 0.13);
        let turn = Transform::from_translation(Vec3::ZERO).looking_to(along, Vec3::Y).rotation;
        shape.cuboid(Transform::from_translation(v(0.0, 46.0)).with_rotation(turn), Vec3::new(22.0, 6.0, 1500.0), red);
        let side = way.extend(0.0).xzy() * 10.0;
        for x in [-360.0f32, 360.0] {
            shape.cuboid(Transform::from_translation(v(x, 0.0)).with_rotation(turn), Vec3::new(46.0, 14.0, 30.0), stone(0.36));
            for s in [-1.0f32, 1.0] {
                bar(shape, v(x, -6.0) + side * s, v(x, 172.0) + side * s, 4.0, red);
            }
            for y in [80.0f32, 122.0, 168.0] {
                bar(shape, v(x, y) - side, v(x, y) + side, 3.0, red);
            }
        }
        // The cable hangs between the towers and comes down to the ends.
        let cable = |x: f32| {
            let u = x.abs() / 360.0;
            if u < 1.0 { 56.0 + 114.0 * u * u } else { 170.0 - 120.0 * (u - 1.0) / 1.08 }
        };
        let parts = 40;
        for i in 0..parts {
            let x = |i: usize| -748.0 + 1496.0 * i as f32 / parts as f32;
            let (a, b) = (x(i), x(i + 1));
            for s in [-1.0f32, 1.0] {
                bar(shape, v(a, cable(a)) + side * s, v(b, cable(b)) + side * s, 1.3, red);
                bar(shape, v(b, 46.0) + side * s, v(b, cable(b)) + side * s, 0.5, red);
            }
        }
        for x in [-748.0f32, -560.0, 560.0, 748.0] {
            shape.cuboid(Transform::from_translation(v(x, 20.0)).with_rotation(turn), Vec3::new(18.0, 50.0, 9.0), stone(0.36));
        }
    }

    /// Tanks, chimneys and cranes behind the harbour.
    fn works(&self, shape: &mut Shape, dice: &mut Rng) {
        let colors = [paint(0.78, 0.76, 0.70), paint(0.60, 0.63, 0.64), paint(0.52, 0.30, 0.22)];
        for _ in 0..34 {
            let (a, far, luck) = (dice.f32() * TAU, 1620.0 + dice.f32() * 380.0, dice.f32());
            let color = colors[dice.usize(0..colors.len())];
            let Some(foot) = self.stand(a, far) else { continue };
            if luck < 0.5 {
                for k in 0..3 {
                    let p = foot + Vec3::new(k as f32 * 52.0, 0.0, (k % 2) as f32 * 30.0);
                    shape.lathe(p, p + Vec3::Y * 34.0, &[(0.0, 22.0), (0.94, 22.0), (0.96, 21.0), (1.0, 0.0)], 18, |_| color);
                }
            } else if luck < 0.72 {
                let white = paint(0.84, 0.83, 0.79);
                let red = paint(0.66, 0.18, 0.13);
                for k in 0..6 {
                    let low = foot + Vec3::Y * k as f32 * 24.0;
                    let wide = |k: usize| 7.5 - k as f32 * 0.7;
                    shape.lathe(low, low + Vec3::Y * 24.0, &[(0.0, wide(k)), (1.0, wide(k + 1))], 12, |_| if k % 2 == 1 { red } else { white });
                }
            } else {
                let yellow = paint(0.80, 0.55, 0.16);
                let top = foot + Vec3::Y * 96.0;
                let out = Vec3::new(a.cos(), 0.0, a.sin()).cross(Vec3::Y);
                bar(shape, foot, top, 1.8, yellow);
                bar(shape, top - out * 24.0 - Vec3::Y * 8.0, top + out * 66.0 - Vec3::Y * 8.0, 1.5, yellow);
                bar(shape, top, top + out * 58.0 - Vec3::Y * 8.0, 0.6, yellow);
                shape.cuboid(Transform::from_translation(top - out * 21.0 - Vec3::Y * 12.0), Vec3::splat(7.0), stone(0.4));
            }
        }
    }
}

pub fn build(track: &Track) -> Shape {
    let mut shape = Shape::default();
    let Some(ring) = ring(track) else { return shape };
    let mut dice = Rng::with_seed(track.seed ^ 0xfa_12);
    if ring.land != Land::Lagoon {
        ring.hills(&mut shape);
    }
    match ring.land {
        Land::Lagoon => ring.towers(&mut shape, &mut dice),
        Land::City | Land::Metro => {
            ring.skyline(&mut shape, &mut dice);
            if ring.land.sea() {
                ring.bridge(&mut shape);
            }
        }
        Land::Port => ring.works(&mut shape, &mut dice),
        _ => {}
    }
    shape
}
