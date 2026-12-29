//! The column a blast throws out of deep water: jets that climb, thin out into torn curtains and fall back. Client only.

use bevy::prelude::*;

/// Slower than the drops, so that it reads as tall as it is.
const FALL: f32 = 640.0;
const PARTS: usize = 9;

struct Jet {
    way: Vec2,
    speed: f32,
    wide: f32,
    /// Seconds it pours.
    pour: f32,
    seed: f32,
}

pub(crate) struct Spout {
    pub at: Vec2,
    pub size: f32,
    age: f32,
    jets: Vec<Jet>,
    fell: bool,
}

fn rand(lo: f32, hi: f32) -> f32 {
    lo + fastrand::f32() * (hi - lo)
}

impl Spout {
    /// `size` 1 is a hand grenade.
    pub fn new(at: Vec2, size: f32) -> Spout {
        let speed = (2.0 * FALL * 215.0 * size).sqrt();
        let mut jets = Vec::new();
        for _ in 0..(24.0 + 14.0 * size) as usize {
            let lean = rand(-1.0, 1.0) * rand(0.2, 1.0) * 0.27;
            let speed = speed * (1.0 - 3.2 * lean * lean) * rand(0.66, 1.0);
            jets.push(Jet { way: Vec2::from_angle(lean).perp(), speed, wide: rand(3.0, 8.0) * size.sqrt(), pour: rand(0.16, 0.3) * (0.7 + 0.3 * size), seed: rand(0.0, 60.0) });
        }
        // Lower ones lean far out around its foot.
        for i in 0..(10.0 + 4.0 * size) as usize {
            let lean = if i % 2 == 0 { 1.0 } else { -1.0 } * rand(0.36, 1.05);
            jets.push(Jet { way: Vec2::from_angle(lean).perp(), speed: speed * rand(0.32, 0.58), wide: rand(3.5, 7.5) * size.sqrt(), pour: rand(0.12, 0.22), seed: rand(0.0, 60.0) });
        }
        Spout { at, size, age: 0.0, jets, fell: false }
    }

    /// True once, when most of it comes down.
    pub fn step(&mut self, dt: f32) -> bool {
        self.age += dt;
        let falls = !self.fell && self.age > 1.5 * (2.0 * 215.0 * self.size / FALL).sqrt();
        self.fell |= falls;
        falls
    }

    pub fn over(&self) -> bool {
        self.age > 3.6 * (2.0 * 215.0 * self.size / FALL).sqrt()
    }

    pub fn draw(&self, light: impl Fn(Vec2) -> Vec3, quad: &mut impl FnMut([Vec2; 4], [Vec4; 4])) {
        for j in &self.jets {
            // Along the jet from the water that left first to the last.
            let part = |k: usize| {
                let s = k as f32 / PARTS as f32;
                let t = self.age - s * j.pour;
                let side = j.way.perp();
                let torn = (j.seed + s * 8.0 + t * 2.0).sin() * 0.5 + (j.seed * 1.7 + s * 19.0).sin() * 0.35;
                let wide = j.wide * (0.4 + 1.5 * t.max(0.0)) * (0.75 + 0.45 * (j.seed * 3.1 + s * 13.0).sin().abs());
                let p = j.way * (j.speed * (1.0 - 0.72 * s) * t) - Vec2::Y * (0.5 * FALL * t * t) + side * torn * wide * 0.8;
                let thin = (0.72 * (-0.7 * t).exp()) * (0.55 + 0.45 * (j.seed + s * 27.0).sin().abs()) * (s * 5.0 + 0.25).min(1.0);
                (t, self.at + p, side * wide, if p.y < 0.0 { 0.0 } else { thin * (p.y / 12.0 + 0.5).min(1.0) })
            };
            for k in 0..PARTS {
                let ((ta, a, wa, fa), (tb, b, wb, fb)) = (part(k), part(k + 1));
                if tb <= 0.0 || ta <= 0.0 || fa + fb <= 0.0 {
                    continue;
                }
                // A bright core, soft sides, the lee side darker.
                let (ca, cb) = (light(a), light(b));
                let lane = |c: Vec3, tone: f32, f: f32| (c * tone).extend(f);
                quad([a - wa, b - wb, b - wb * 0.3, a - wa * 0.3], [lane(ca, 0.7, 0.0), lane(cb, 0.7, 0.0), lane(cb, 0.85, fb), lane(ca, 0.85, fa)]);
                quad([a - wa * 0.3, b - wb * 0.3, b + wb * 0.35, a + wa * 0.35], [lane(ca, 0.85, fa), lane(cb, 0.85, fb), lane(cb, 1.15, fb), lane(ca, 1.15, fa)]);
                quad([a + wa * 0.35, b + wb * 0.35, b + wb, a + wa], [lane(ca, 1.15, fa), lane(cb, 1.15, fb), lane(cb, 1.1, 0.0), lane(ca, 1.1, 0.0)]);
            }
        }
    }
}
