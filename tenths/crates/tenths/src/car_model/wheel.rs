//! Wheels. Any of the cars takes any of them, with a tyre as wide as the car needs.

use bevy::prelude::*;
use tenths_sim::car::WHEEL_R;

use super::Stuff::*;
use super::{ANY, BLACK, Clay, STEEL};
use crate::garage::CARS;
use crate::noise::smoothstep;

/// With the outside towards +x.
#[derive(Default)]
pub struct Wheel {
    /// Tyre, rim and disc, which turn.
    pub turns: Clay,
    pub caliper: Clay,
    pub spokes: Clay,
    /// The spokes when they turn too fast to see.
    pub veil: Clay,
}

pub const WHEELS: usize = 8;

/// The shape of one spoke, from the hub (0) to the rim (1).
struct Style {
    count: usize,
    /// Half the width in metres at the hub, in the middle and at the rim.
    wide: [f32; 3],
    /// How far the middle lies deeper than the rim.
    deep: f32,
    /// How far it runs around on its way out, in radians. Pairs lean both ways.
    lean: &'static [f32],
    /// A ridge along it.
    ridge: f32,
    /// How bright the metal is next to the rim colour.
    tone: f32,
}

const STYLES: [Style; WHEELS] = [
    // Ten pairs.
    Style { count: 10, wide: [0.013, 0.010, 0.012], deep: 0.030, lean: &[-0.13, 0.13], ridge: 0.006, tone: 1.0 },
    // Six forks.
    Style { count: 6, wide: [0.020, 0.013, 0.017], deep: 0.045, lean: &[-0.24, 0.24], ridge: 0.008, tone: 1.0 },
    // Six wide ones for gravel.
    Style { count: 6, wide: [0.040, 0.030, 0.046], deep: 0.012, lean: &[0.0], ridge: 0.012, tone: 1.0 },
    // Wire.
    Style { count: 22, wide: [0.0026, 0.0026, 0.0026], deep: 0.050, lean: &[-0.42, 0.42], ridge: 0.002, tone: 1.4 },
    // Five, thin as knives.
    Style { count: 5, wide: [0.030, 0.012, 0.022], deep: 0.055, lean: &[0.0], ridge: 0.016, tone: 1.0 },
    // A turbine that points the way it turns.
    Style { count: 14, wide: [0.012, 0.017, 0.022], deep: 0.028, lean: &[0.55], ridge: 0.004, tone: 1.0 },
    // A closed dish with slots.
    Style { count: 9, wide: [0.026, 0.050, 0.074], deep: -0.004, lean: &[0.0], ridge: 0.002, tone: 1.0 },
    // A snowflake.
    Style { count: 8, wide: [0.011, 0.009, 0.009], deep: 0.026, lean: &[0.0, -0.36, 0.36], ridge: 0.005, tone: 1.0 },
];

/// How many bars pass by in one turn.
pub fn bars(style: usize) -> f32 {
    (STYLES[style].count * STYLES[style].lean.len()) as f32
}

const ROUND: f32 = std::f32::consts::TAU;
const RUBBER: LinearRgba = LinearRgba::rgb(0.017, 0.017, 0.018);
const GROOVE: LinearRgba = LinearRgba::rgb(0.003, 0.003, 0.003);
const IRON: LinearRgba = LinearRgba::rgb(0.34, 0.33, 0.32);

/// Half the width of the tyres of each car.
pub const WIDE: [f32; CARS] = [0.155, 0.200, 0.150, 0.140, 0.125, 0.185, 0.150, 0.130];

fn ring(a: f32, x: f32, r: f32) -> Vec3 {
    Vec3::new(x, r * a.cos(), r * a.sin())
}

pub fn wheel(design: usize, style: usize) -> Wheel {
    let half = WIDE[design % CARS];
    let style = &STYLES[style];
    let mut w = Wheel::default();
    let r = WHEEL_R as f32;
    let axis = |x: f32| Vec3::X * x;

    // The sides of the tyre, from the bead over a rib to the shoulder.
    for s in [-1.0f32, 1.0] {
        let line = [
            (half - 0.018, 0.246), (half - 0.004, 0.254), (half + 0.006, 0.270), (half + 0.010, 0.288), (half + 0.0095, 0.300), (half + 0.0125, 0.302),
            (half + 0.0125, 0.305), (half + 0.009, 0.307), (half + 0.007, 0.322), (half - 0.001, 0.338), (half - 0.012, 0.348), (half - 0.030, r - 0.004),
        ];
        // Nobody sees the ribs on the side towards the car.
        let rows: Vec<(f32, f32)> = if s > 0.0 { line.iter().rev().copied().collect() } else { [line[0], line[3], line[8], line[10], line[11]].to_vec() };
        let points: Vec<_> = rows
            .iter()
            .enumerate()
            .flat_map(|(k, &(x, high))| {
                let (a, b) = (rows[k.saturating_sub(1)], rows[(k + 1).min(rows.len() - 1)]);
                let lean = Vec2::new((b.1 - a.1).abs(), (b.0 - a.0) * s * if s > 0.0 { 1.0 } else { -1.0 }).normalize_or(Vec2::X);
                (0..=64).map(move |i| {
                    let turn = i as f32 / 64.0 * ROUND;
                    (ring(turn, x * s, high), (Vec3::X * s * lean.x + ring(turn, 0.0, -lean.y * if s > 0.0 { -1.0 } else { 1.0 })).normalize(), RUBBER, Vec2::ZERO)
                })
            })
            .collect();
        w.turns[Rubber].net(&points, 65, |_| true);
    }
    // The tread is round at its edges. The shader cuts the grooves.
    let (across, around) = (8, 96);
    let points: Vec<_> = (0..=across)
        .flat_map(|j| {
            let x = (j as f32 / across as f32 * 2.0 - 1.0) * (half - 0.030);
            (0..=around).map(move |i| {
                let a = i as f32 / around as f32 * ROUND;
                let edge = (x / half).powi(3);
                (ring(a, x, r - edge * x / half * 0.006), (ring(a, 0.0, 1.0) + Vec3::X * edge * 0.35).normalize(), RUBBER, Vec2::ZERO)
            })
        })
        .rev()
        .collect();
    w.turns[Rubber].net(&points, around + 1, |_| true);
    // Two arcs of paint on the outside, so you see it turn, and a valve.
    for side in [0.0f32, 0.5] {
        let points: Vec<_> = [0.3345f32, 0.316]
            .into_iter()
            .flat_map(|high| {
                (0..=16).map(move |i| {
                    let a = (side + i as f32 / 16.0 * 0.30) * ROUND;
                    (ring(a, half + 0.0098 - (high - 0.316) * 0.42, high), Vec3::X, ANY, Vec2::ZERO)
                })
            })
            .collect();
        w.turns[Rim].net(&points, 17, |_| true);
    }
    w.turns[Metal].tube(ring(0.4, half - 0.02, 0.226), ring(0.4, half + 0.012, 0.222), 0.0045, STEEL);

    // The rim: a rolled lip, a step and the bowl, seen from outside.
    w.turns[Rim].lathe(axis(half - 0.020), axis(half + 0.004), &[(0.0, 0.252), (0.5, 0.2545), (0.85, 0.2535), (1.0, 0.249), (0.95, 0.244), (0.55, 0.240), (0.40, 0.234)], 64, |_| ANY);
    let bowl: Vec<(Vec3, Vec3, LinearRgba, Vec2)> = [(half - 0.010, 0.234), (0.06, 0.224), (-0.06, 0.216)]
        .into_iter()
        .flat_map(|(x, r)| {
            (0..=56).map(move |i| {
                let a = i as f32 / 56.0 * ROUND;
                (ring(a, x, r), -ring(a, 0.0, 1.0), LinearRgba::rgb(0.06, 0.06, 0.06), Vec2::ZERO)
            })
        })
        .collect();
    w.turns[Metal].net(&bowl, 57, |_| true);
    // Behind everything it is dark.
    w.turns[Trim].lathe(axis(-0.07), axis(-0.05), &[(0.0, 0.22), (1.0, 0.22), (1.0, 0.0)], 32, |_| GROOVE);

    let color = ANY * style.tone;
    for i in 0..style.count {
        for lean in style.lean {
            const STEPS: usize = 7;
            let at = |k: usize| {
                let t = k as f32 / STEPS as f32;
                let r = 0.040 + 0.199 * t;
                let a = i as f32 / style.count as f32 * ROUND + lean * smoothstep(0.0, 1.0, t) * if style.lean.len() == 1 { 1.0 } else { t };
                let wide = style.wide[0].lerp(style.wide[1], (t * 2.0).min(1.0)).lerp(style.wide[2], (t * 2.0 - 1.0).max(0.0));
                let face = half - 0.010 - style.deep * (1.0 - t.powf(1.7));
                (r, a, wide, face)
            };
            let p = |(r, a, _, _): (f32, f32, f32, f32), x: f32, side: f32| {
                let out = Vec3::new(0.0, a.cos(), a.sin());
                out * r + Vec3::new(0.0, -a.sin(), a.cos()) * side + Vec3::X * x
            };
            for k in 0..STEPS {
                let (a, b) = (at(k), at(k + 1));
                // Across: a wall, a bevel, the top with its ridge, a bevel and a wall.
                let section = |s: (f32, f32, f32, f32)| {
                    let (w, x) = (s.2, s.3);
                    let e = (w * 0.35).min(0.005);
                    [p(s, x - 0.026, w), p(s, x - e, w), p(s, x, w - e), p(s, x + style.ridge * 0.6, 0.0), p(s, x, e - w), p(s, x - e, -w), p(s, x - 0.026, -w)]
                };
                let (from, to) = (section(a), section(b));
                for j in 0..6 {
                    w.spokes[Rim].quad([from[j], from[j + 1], to[j + 1], to[j]], color * if j == 0 || j == 5 { 0.55 } else { 1.0 });
                }
            }
        }
    }
    // At speed the spokes are a veil that lets as much through as there is room between them. The light on it stands still.
    let veil: Vec<_> = [0.060f32, 0.10, 0.15, 0.20, 0.236]
        .into_iter()
        .rev()
        .flat_map(|high| {
            let t = ((high - 0.04) / 0.199).clamp(0.0, 1.0);
            let wide = style.wide[0].lerp(style.wide[2], t);
            let share = ((style.count * style.lean.len()) as f32 * wide * 2.2 / (ROUND * high)).min(0.94);
            (0..=48).map(move |i| {
                let a = i as f32 / 48.0 * ROUND;
                let shine = 0.55 + 0.75 * (0.5 + 0.5 * (2.0 * (a - 0.7)).cos()).powi(3);
                let x = half - 0.010 - style.deep * (1.0 - t.powf(1.7));
                (ring(a, x, high), (Vec3::X + ring(a, 0.0, 0.25)).normalize(), LinearRgba::rgb(share, shine, 0.0), Vec2::ZERO)
            })
        })
        .collect();
    w.veil[Veil].net(&veil, 49, |_| true);

    // The hub with one nut in the middle and a ring of bolts.
    let face = half - 0.010 - style.deep;
    w.turns[Metal].lathe(axis(0.02), axis(face + 0.030), &[(0.0, 0.070), (0.8, 0.068), (0.90, 0.058), (0.92, 0.034), (1.0, 0.030), (1.0, 0.0)], 28, |k| STEEL * if k > 2 { 1.3 } else { 0.6 });
    w.turns[Rim].lathe(axis(face + 0.028), axis(face + 0.040), &[(0.0, 0.026), (0.7, 0.024), (1.0, 0.016), (1.0, 0.0)], 6, |_| ANY);
    // Wire wheels are held by a nut with two ears that you hit with a hammer.
    if style.count == 22 {
        for side in [-1.0f32, 1.0] {
            let turn = Transform::from_translation(Vec3::new(face + 0.040, side * 0.030, 0.0)).with_rotation(Quat::from_rotation_z(-side * 0.35));
            w.turns[Chrome].cuboid(turn, Vec3::new(0.009, 0.056, 0.020), STEEL * 1.5);
        }
    }
    for i in 0..5 {
        let at = ring(i as f32 / 5.0 * ROUND, face + 0.018, 0.048);
        w.turns[Chrome].lathe(at, at + Vec3::X * 0.012, &[(0.0, 0.0072), (0.8, 0.0066), (1.0, 0.004), (1.0, 0.0)], 6, |_| STEEL);
    }

    // The disc is vented at its edge. The shader drills it.
    w.turns[Disc].lathe(axis(0.030), axis(0.062), &[(0.0, 0.0), (0.0, 0.196), (0.3, 0.196), (0.32, 0.184), (0.68, 0.184), (0.70, 0.196), (1.0, 0.196), (1.0, 0.10)], 48, |k| IRON * if (3..=4).contains(&k) { 0.2 } else { 1.0 });
    w.turns[Metal].lathe(axis(0.055), axis(0.070), &[(0.0, 0.112), (0.8, 0.110), (1.0, 0.09), (1.0, 0.06)], 32, |_| BLACK * 3.0);
    // The hat of the disc is held by a ring of bolts.
    for i in 0..8 {
        let at = ring((i as f32 + 0.5) / 8.0 * ROUND, 0.069, 0.098);
        w.turns[Metal].lathe(at, at + Vec3::X * 0.006, &[(0.0, 0.0062), (1.0, 0.0050), (1.0, 0.0)], 6, |_| STEEL * 0.8);
    }
    // The caliper bends around the disc, with four pistons and a pipe.
    let turn = |a: f32, x: f32, high: f32| ring(a - 0.9, x, high);
    const STEPS: usize = 8;
    let section = [(0.014, 0.142), (0.014, 0.205), (0.030, 0.217), (0.084, 0.217), (0.102, 0.205), (0.102, 0.150), (0.094, 0.142)];
    for k in 0..STEPS {
        let (a, b) = (k as f32 / STEPS as f32 * 1.02 - 0.51, (k + 1) as f32 / STEPS as f32 * 1.02 - 0.51);
        for pair in section.windows(2) {
            let ((x0, r0), (x1, r1)) = (pair[0], pair[1]);
            w.caliper[Rim].quad([turn(a, x0, r0), turn(b, x0, r0), turn(b, x1, r1), turn(a, x1, r1)], ANY);
        }
    }
    for a in [-0.51f32, 0.51] {
        let c = section.map(|(x, r)| turn(a, x, r));
        for k in 1..6 {
            let quad = if a > 0.0 { [c[0], c[k + 1], c[k], c[0]] } else { [c[0], c[k], c[k + 1], c[0]] };
            w.caliper[Rim].quad(quad, ANY);
        }
    }
    for a in [-0.28f32, 0.0, 0.28] {
        let (from, to) = (turn(a, 0.100, 0.178), turn(a, 0.110, 0.178));
        w.caliper[Metal].lathe(from, to, &[(0.0, 0.021), (0.7, 0.020), (1.0, 0.016), (1.0, 0.0)], 14, |_| STEEL);
    }
    w.caliper[Rubber].tube(turn(0.40, 0.02, 0.17), Vec3::new(-0.10, -0.02, 0.12), 0.007, RUBBER);
    w
}
