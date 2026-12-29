//! Pieces of far land that several places share.


use bevy::prelude::*;
use fastrand::Rng;

use super::{BOTTOM, Shape, fbm, panes, table};

/// Draws layer i of these maps. False: the map has the common one there.
#[allow(clippy::too_many_arguments)]
pub(super) fn ground(shape: &mut Shape, rng: &mut Rng, x0: f32, x1: f32, base: f32, rise: f32, scale: f32) -> impl Fn(f32) -> f32 + use<> {
    let t = table(rng);
    let height = move |x: f32| base + rise * fbm(&t, x / scale, 4);
    let pts: Vec<Vec2> = (0..=((x1 - x0) / 12.0) as i32).map(|i| x0 + i as f32 * 12.0).map(|x| Vec2::new(x, height(x))).collect();
    shape.profile(&pts, BOTTOM);
    height
}

/// Sharp mountains.
pub(super) fn peaks(shape: &mut Shape, rng: &mut Rng, x0: f32, x1: f32, base: f32, rise: f32, scale: f32) {
    let t = table(rng);
    let height = |x: f32| {
        let ridge = 1.0 - (2.0 * fbm(&t, x / scale, 6) - 1.0).abs();
        base + rise * ridge.powi(2) * (0.5 + 0.8 * fbm(&t, x / 1900.0 + 40.0, 2))
    };
    let pts: Vec<Vec2> = (0..=((x1 - x0) / 7.0) as i32).map(|i| x0 + i as f32 * 7.0).map(|x| Vec2::new(x, height(x))).collect();
    shape.profile(&pts, BOTTOM);
}

/// Round crowns and a few poplars along a line of ground, drawn as one outline.
pub(super) fn woods(shape: &mut Shape, rng: &mut Rng, x0: f32, x1: f32, height: &impl Fn(f32) -> f32, size: (f32, f32), cover: impl Fn(f32) -> f32) {
    const STEP: f32 = 5.0;
    let mut tops: Vec<Vec2> = (0..=((x1 - x0) / STEP) as usize).map(|i| x0 + i as f32 * STEP).map(|x| Vec2::new(x, height(x) - 2.0)).collect();
    let mut x = x0;
    while x < x1 {
        let mut r = size.0 + (size.1 - size.0) * rng.f32();
        if rng.f32() < cover(x) {
            let mut tall = r * (0.9 + 0.5 * rng.f32());
            if rng.f32() < 0.07 {
                (r, tall) = ((r * 0.5).max(STEP), r * 3.2);
            }
            let foot = height(x) + r;
            let (from, to) = (((x - r - x0) / STEP).max(0.0) as usize, ((x + r - x0) / STEP) as usize);
            for p in tops.iter_mut().take(to + 1).skip(from) {
                let d = (p.x - x) / r;
                if d.abs() < 1.0 {
                    p.y = p.y.max(foot + tall * (1.0 - d * d).sqrt() - 0.16 * r * rng.f32());
                }
            }
        }
        x += r * (0.7 + 0.8 * rng.f32());
    }
    shape.profile(&tops, BOTTOM);
}

pub(super) fn house(shape: &mut Shape, windows: &mut Shape, rng: &mut Rng, at: Vec2, w: f32, h: f32) {
    let (x, top, pitch) = (at.x, at.y + h, 11.0 + 10.0 * rng.f32());
    shape.rect(x, at.y, x + w, top);
    if rng.f32() < 0.6 {
        shape.tri(Vec2::new(x - 2.5, top), Vec2::new(x + w + 2.5, top), Vec2::new(x + w * 0.5, top + pitch + 5.0));
    } else {
        shape.quad(Vec2::new(x - 3.0, top), Vec2::new(x + w + 3.0, top), Vec2::new(x + w - 5.0, top + pitch), Vec2::new(x + 5.0, top + pitch));
    }
    if rng.f32() < 0.6 {
        let pot = x + w * (0.25 + 0.5 * rng.f32());
        shape.rect(pot - 2.3, top, pot + 2.3, top + pitch + 8.0);
    }
    panes(windows, rng, x, x + w, at.y + 12.0, top);
}

/// A church with its tower on the left. `s` is its size.
pub(super) fn church(shape: &mut Shape, windows: &mut Shape, at: Vec2, s: f32) {
    let p = |x: f32, y: f32| at + Vec2::new(x, y) * s;
    let mut block = |x: f32, y0: f32, r: f32, y1: f32| shape.quad(p(x - r, y0), p(x + r, y0), p(x + r, y1), p(x - r, y1));
    block(50.0, 0.0, 40.0, 36.0);
    block(0.0, 0.0, 13.5, 106.0);
    block(0.0, 66.0, 15.0, 69.0);
    block(0.0, 104.0, 16.0, 108.0);
    for x in [28.0, 50.0, 72.0] {
        block(x, 0.0, 2.6, 41.0);
    }
    shape.quad(p(8.0, 36.0), p(93.0, 36.0), p(84.0, 63.0), p(8.0, 63.0));
    shape.quad(p(90.0, 0.0), p(104.0, 0.0), p(101.0, 30.0), p(90.0, 34.0));
    shape.tri(p(-13.0, 108.0), p(13.0, 108.0), p(0.0, 200.0));
    for x in [-14.0, 14.0] {
        shape.tri(p(x - 2.5, 106.0), p(x + 2.5, 106.0), p(x, 128.0));
    }
    shape.line(p(0.0, 196.0), p(0.0, 214.0), 1.8);
    shape.line(p(-4.5, 208.0), p(4.5, 208.0), 1.8);
    let mut pane = |x: f32, y: f32, h: f32| windows.quad(p(x - 2.0, y), p(x + 2.0, y), p(x + 2.0, y + h), p(x - 2.0, y + h));
    pane(0.0, 82.0, 9.0);
    pane(39.0, 14.0, 13.0);
    pane(61.0, 14.0, 13.0);
}
