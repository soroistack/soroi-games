//! The clouds of each land. A few marched pictures are turned to where the sun stands, thinned or piled up, and woven
//! together with clouds of other kinds, so no two lands share a sky.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::noise::{fbm2, rows, smoothstep};

#[derive(Clone, Copy, PartialEq)]
pub enum Weave {
    Nothing,
    /// Long threads of ice, very high.
    Threads,
    /// Rows of small flakes.
    Ripples,
    /// Smooth lenses that stand still in the lee of mountains.
    Lenses,
    /// A thin grey sheet with gaps.
    Sheet,
    /// Mist that lies along the horizon.
    Bank,
}

pub struct Form {
    /// Clouds thinner than the first are gone, thicker than the second stay whole.
    pub cut: (f32, f32),
    /// Above 1 they pile up, below 1 they lie low over the horizon.
    pub tall: f32,
    pub weave: Weave,
    /// How much there is of it, from 0 to 1.
    pub much: f32,
}

/// The light the clouds stand in.
pub struct Scene<'a> {
    /// Towards the sun, and its light.
    pub sun: Vec3,
    pub light: Vec3,
    /// The clear sky in a direction.
    pub air: &'a (dyn Fn(Vec3) -> Vec3 + Sync),
}

/// How thick the woven clouds are in a direction, and how light.
fn woven(weave: Weave, dir: Vec3) -> (f32, f32) {
    // A flat ceiling over the land.
    let p = dir.xz() / (dir.y + 0.10);
    let lean = Vec2::new(p.x * 0.88 + p.y * 0.47, p.y * 0.88 - p.x * 0.47);
    match weave {
        Weave::Nothing => (0.0, 1.0),
        Weave::Threads => {
            let bend = fbm2(lean * 0.35 + 5.0, 3) * 1.6;
            let thread = fbm2(Vec2::new(lean.x * 0.45 + bend, lean.y * 3.6 + bend * 1.4), 5);
            let patch = smoothstep(0.40, 0.66, fbm2(lean * 0.42 + 13.0, 3));
            (smoothstep(0.42, 0.80, thread) * patch * 0.75, 1.0)
        }
        Weave::Ripples => {
            let bend = fbm2(lean * 0.8 + 3.0, 3) * 2.2;
            let row = 0.5 + 0.5 * (lean.y * 9.0 + bend * 3.0).sin();
            let flake = fbm2(Vec2::new(lean.x * 5.0 + bend, lean.y * 7.0), 3);
            let patch = smoothstep(0.40, 0.62, fbm2(lean * 0.55 + 31.0, 3));
            let thick = smoothstep(0.42, 0.80, row * 0.42 + flake * 0.62) * patch;
            (thick * 0.72, 0.85 + 0.3 * row)
        }
        Weave::Lenses => {
            let (mut thick, mut light) = (0.0f32, 1.0);
            let turn = dir.x.atan2(-dir.z) / TAU;
            let high = dir.y.clamp(0.0, 1.0).asin() / (PI / 2.0);
            let rough = fbm2(Vec2::new(turn * 40.0, high * 30.0), 3) - 0.5;
            for (at, up, wide, deep) in [(0.09, 0.15, 0.060, 0.022), (0.31, 0.21, 0.075, 0.026), (0.48, 0.12, 0.050, 0.017), (0.67, 0.18, 0.066, 0.024), (0.86, 0.25, 0.080, 0.028)] {
                // Two or three plates lie on each other.
                for (k, share) in [(0.0f32, 1.0f32), (1.0, 0.72), (2.0, 0.42)] {
                    let x = ((turn - at + 0.5).rem_euclid(1.0) - 0.5) / (wide * share);
                    let y = (high - up - k * deep * 1.15) / (deep * 0.62) + x * x * 0.55;
                    let edge = 1.0 - (x * x + y * y).sqrt() + rough * 0.45;
                    let one = smoothstep(0.0, 0.42, edge);
                    if one > thick {
                        (thick, light) = (one, 0.72 + 0.42 * smoothstep(-0.5, 0.7, y));
                    }
                }
            }
            (thick * 0.90, light)
        }
        Weave::Sheet => {
            let wide = fbm2(lean * 0.9 + 7.0, 5);
            let folds = fbm2(Vec2::new(lean.x * 1.2, lean.y * 3.4) + 19.0, 4);
            let thick = smoothstep(0.30, 0.58, wide * 0.7 + folds * 0.3);
            (thick * 0.92, 1.12 - 0.50 * smoothstep(0.42, 0.70, wide * 0.5 + folds * 0.5))
        }
        Weave::Bank => {
            let turn = dir.x.atan2(-dir.z);
            let round = Vec2::new(turn.cos(), turn.sin());
            let top = 0.045 + 0.075 * fbm2(round * 2.6 + 3.0, 4) + 0.02 * fbm2(round * 11.0 + 9.0, 3);
            (smoothstep(top, top * 0.30, dir.y) * 0.80, 1.05)
        }
    }
}

/// Which spot of a cloud picture shows a direction: around, and from the top down.
fn spot(clouds: &[Vec4], (w, h): (usize, usize), u: f32, v: f32) -> Vec4 {
    let (x, y) = (u.rem_euclid(1.0) * w as f32, (v * h as f32 - 0.5).clamp(0.0, h as f32 - 1.0));
    let (x0, y0) = (x as usize % w, y as usize);
    let (x1, y1) = ((x0 + 1) % w, (y0 + 1).min(h - 1));
    let (fx, fy) = (x.fract(), y.fract());
    let row = |y: usize| clouds[y * w + x0].lerp(clouds[y * w + x1], fx);
    row(y0).lerp(row(y1), fy)
}

/// Makes the clouds of a sky from a picture. `turn` is how far its sun has to go round, as a share of a full turn.
pub fn shape(picture: &[Vec4], size: (usize, usize), turn: f32, form: &Form, scene: &Scene) -> Vec<Vec4> {
    let (w, h) = size;
    let mut out = vec![Vec4::ZERO; w * h];
    let top = (scene.air)(Vec3::Y);
    rows(&mut out, w, |y, row| {
        // Up from the horizon. The picture has more lines near it.
        let up = 1.0 - (y as f32 + 0.5) / h as f32;
        let high = up * up * PI / 2.0;
        for (x, out) in row.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) / w as f32;
            let one = spot(picture, size, u - turn, 1.0 - (up / form.tall).min(1.0));
            let keep = smoothstep(form.cut.0, form.cut.1, one.w);
            let one = one * if form.cut.1 > 0.0 { keep } else { 1.0 };
            if form.much <= 0.0 {
                *out = one;
                continue;
            }
            let round = u * TAU;
            let dir = Vec3::new(round.sin() * high.cos(), high.sin(), -round.cos() * high.cos());
            let (thick, light) = woven(form.weave, dir);
            let thick = thick * form.much;
            if thick <= 0.001 {
                *out = one;
                continue;
            }
            // Thin clouds glow where the sun is behind them.
            let to = dir.dot(scene.sun).max(0.0);
            let level = (scene.air)(Vec3::new(-dir.x, 0.25, -dir.z).normalize());
            let glow = (scene.light * (0.055 + 0.10 * to.powi(3) + 0.42 * to.powi(24)) + top * 0.52 + level * 0.22) * light;
            let glow = if form.weave == Weave::Bank { (scene.air)(Vec3::new(dir.x, 0.06, dir.z).normalize()) * 0.94 + scene.light * 0.030 } else { glow };
            let other = (glow * thick).extend(thick);
            // Mist lies in front of the clouds, everything else high behind them.
            *out = if form.weave == Weave::Bank { other + one * (1.0 - thick) } else { one + other * (1.0 - one.w) };
        }
    });
    out
}
