//! The housing estate: a block they never finished, with the crane still over it.

use bevy::prelude::*;

use super::common::{Live, Pen, chance, dark, iron, pen, streamer, window};
use crate::fx::{Batch, srgb, tone};

const STOREY: f32 = 74.0;
const FLOORS: usize = 7;
/// Middle of the crane's mast, and how high its arm is.
const MAST: f32 = 236.0;
const ARM: f32 = 612.0;

pub(super) const LAMPS: &[(f32, f32, [f32; 3], f32)] = &[(0.0, 180.0, [1.0, 0.62, 0.2], 280.0), (-120.0, 430.0, [0.75, 0.85, 1.0], 230.0), (120.0, 430.0, [0.75, 0.85, 1.0], 230.0)];

fn concrete() -> Vec4 {
    srgb(0.3, 0.32, 0.34)
}

fn yellow() -> Vec4 {
    srgb(0.5, 0.36, 0.08)
}

/// A slow swing in the wind.
fn sway(l: &Live, x: f32, most: f32) -> f32 {
    most * (0.3 + 0.7 * l.wind.clamp(0.0, 1.0)) * (0.4 + (l.t * 1.7 + x * 0.05).sin())
}

pub(super) fn build(p: &mut Pen) {
    shell(p);
    crane(p);
}

/// Floors and columns without walls, but for the few panels that were hung.
fn shell(p: &mut Pen) {
    let c = concrete();
    let half = 176.0;
    for f in 0..=FLOORS {
        let y = f as f32 * STOREY;
        let last = f == FLOORS;
        if !last {
            // The dark inside. Some of the upper floors are open to the far side, so the sky of the hour shows through.
            let deep = srgb(0.05, 0.056, 0.064);
            for k in 0..4 {
                let x = -132.0 + k as f32 * 88.0;
                if f < 2 || chance(x + y) >= 0.6 {
                    p.face([(x - 44.0, y - 30.0), (x + 44.0, y - 30.0), (x + 44.0, y + STOREY), (x - 44.0, y + STOREY)], deep, tone(deep, 0.6));
                }
            }
            for k in 0..=4 {
                let x = -half + 8.0 + k as f32 * (half * 2.0 - 16.0) / 4.0;
                p.face([(x - 7.0, y - 30.0), (x + 7.0, y - 30.0), (x + 7.0, y + STOREY), (x - 7.0, y + STOREY)], tone(c, 0.55), tone(c, 0.75));
                p.face([(x - 7.0, y - 30.0), (x - 3.0, y - 30.0), (x - 3.0, y + STOREY), (x - 7.0, y + STOREY)], tone(c, 0.85), tone(c, 1.1));
            }
        }
        // The stairs behind, one flight a floor.
        if !last {
            let way = if f % 2 == 0 { 1.0 } else { -1.0 };
            p.line((-32.0 * way, y + 4.0), (32.0 * way, y + STOREY), 6.0, tone(c, 0.6));
        }
        // The slab. A shell broke the corner of the upper ones.
        let right = if f >= 5 { half - 52.0 * (f - 4) as f32 } else { half + 8.0 };
        p.plate(-half - 8.0, y - 7.0, right, y + 2.0, tone(c, 1.05));
        if f >= 5 {
            for k in 0..5 {
                let from = (right, y - 4.0 + k as f32);
                p.line(from, (right + 14.0 + 16.0 * chance(k as f32 + y), y - 14.0 + 9.0 * k as f32), 1.4, srgb(0.27, 0.15, 0.1));
            }
        }
    }
    // Panels with their windows: a flat somebody already moved into.
    for (col, floor) in [(0, 0), (1, 0), (3, 0), (0, 1), (2, 1), (3, 1), (0, 2), (1, 3), (0, 3), (3, 2)] {
        let (x, y) = (-168.0 + col as f32 * 84.0, floor as f32 * STOREY);
        let tint = tone(concrete().lerp(srgb(0.32, 0.36, 0.33), chance(col as f32 + floor as f32 * 3.0)), 0.95);
        p.plate(x + 2.0, y + 3.0, x + 82.0, y + STOREY - 8.0, tint);
        for q in 0..14 {
            let at = p.spot(x + 6.0 + 72.0 * chance(q as f32 + x), y + 8.0 + 52.0 * chance(q as f32 * 1.7 + y));
            p.batch.solid(at, Vec2::splat(1.6), 0.0, tone(tint, 1.35));
        }
        window(p, x + 28.0, y + 22.0, 25.0, 29.0, col == 0 && floor == 2);
        window(p, x + 62.0, y + 22.0, 14.0, 29.0, col == 0 && floor == 2);
    }
    // Rods over the last floor, and a plank hut of the builders.
    for k in 0..12 {
        let x = -half + 4.0 + k as f32 * 15.0;
        let y = FLOORS as f32 * STOREY;
        p.line((x, y), (x + 5.0 * chance(k as f32) - 2.0, y + 18.0 + 12.0 * chance(k as f32 * 2.0)), 1.4, srgb(0.27, 0.15, 0.1));
    }
    // The number of the block, painted by hand.
    let paint = srgb(0.5, 0.5, 0.46);
    for (a, b) in [((-148.0, 268.0), (-148.0, 280.0)), ((-148.0, 280.0), (-138.0, 280.0)), ((-138.0, 286.0), (-138.0, 266.0))] {
        p.line(a, b, 2.4, paint);
    }
}

fn crane(p: &mut Pen) {
    let c = yellow();
    let lattice = |p: &mut Pen, a: Vec2, b: Vec2, w: f32| {
        let along = (b - a).normalize();
        let side = along.perp() * w;
        let n = ((b - a).length() / 26.0) as usize;
        let at = |k: usize, s: f32| {
            let q = a.lerp(b, k as f32 / n as f32) + side * s;
            (q.x, q.y)
        };
        for s in [-1.0, 1.0] {
            p.line(at(0, s), at(n, s), 3.0, c);
        }
        for k in 0..n {
            let s = if k % 2 == 0 { 1.0 } else { -1.0 };
            p.line(at(k, -s), at(k + 1, s), 1.6, tone(c, 0.7));
            p.line(at(k, -1.0), at(k, 1.0), 1.6, tone(c, 0.8));
        }
    };
    p.plate(MAST - 30.0, -20.0, MAST + 30.0, 16.0, concrete());
    lattice(p, Vec2::new(MAST, 10.0), Vec2::new(MAST, ARM - 10.0), 9.0);
    p.plate(MAST - 12.0, ARM - 14.0, MAST + 12.0, ARM - 8.0, tone(c, 0.8));
    // The arm reaches over the block, the short end carries the weights.
    lattice(p, Vec2::new(MAST + 96.0, ARM + 2.0), Vec2::new(MAST - 446.0, ARM + 2.0), 6.0);
    p.line((MAST, ARM), (MAST, ARM + 58.0), 5.0, c);
    p.line((MAST, ARM + 57.0), (MAST - 300.0, ARM + 8.0), 1.3, dark());
    p.line((MAST, ARM + 57.0), (MAST + 88.0, ARM + 8.0), 1.3, dark());
    for k in 0..3 {
        p.plate(MAST + 60.0 + k as f32 * 13.0, ARM - 34.0, MAST + 71.0 + k as f32 * 13.0, ARM - 4.0, concrete());
    }
    p.plate(MAST - 34.0, ARM - 32.0, MAST - 11.0, ARM - 6.0, tone(c, 1.1));
    p.face([(MAST - 32.0, ARM - 26.0), (MAST - 20.0, ARM - 26.0), (MAST - 20.0, ARM - 10.0), (MAST - 32.0, ARM - 10.0)], srgb(0.1, 0.13, 0.16), srgb(0.25, 0.3, 0.34));
}

/// A plastic sheet that hangs from its upper edge.
fn sheet(b: &mut Batch, at: Vec2, size: Vec2, sway: f32, c: Vec4) {
    let mut last = at;
    for k in 0..4 {
        let turn = Vec2::from_angle(sway * (0.6 + 0.35 * k as f32));
        let next = last - turn.perp() * size.y * 0.25;
        let half = Vec2::X * size.x * 0.5;
        let (low, high) = (tone(c, 0.95 - 0.12 * k as f32), tone(c, 1.05 - 0.12 * k as f32));
        b.quad([next - half, next + half, last + half, last - half], [[0.5, 0.5]; 4], [low, tone(low, 0.8), tone(high, 0.8), high]);
        last = next;
    }
}

pub(super) fn stir(l: &mut Live) {
    let mid = l.mid;
    // A wall panel hangs over the block since the day the crane driver ran.
    let hook = mid + Vec2::new(-96.0, ARM - 4.0);
    let turn = sway(l, mid.x, 0.06);
    let down = Vec2::from_angle(turn - std::f32::consts::FRAC_PI_2);
    let ring = hook + down * 26.0;
    l.back.solid(hook, Vec2::new(18.0, 8.0), 0.0, tone(yellow(), 0.8));
    l.back.bar(hook, ring, 1.6, dark());
    let mut p = pen(l.back, ring, 1.0);
    p.rot = Vec2::from_angle(turn * 1.6);
    p.line((0.0, 0.0), (-34.0, -22.0), 1.2, dark());
    p.line((0.0, 0.0), (34.0, -22.0), 1.2, dark());
    p.plate(-40.0, -78.0, 40.0, -22.0, concrete());
    window(&mut p, -12.0, -62.0, 25.0, 28.0, false);
    window(&mut p, 24.0, -62.0, 13.0, 28.0, false);
    // The lamp on the crane blinks.
    if (l.t * 0.7).fract() < 0.5 {
        l.back.solid(mid + Vec2::new(MAST, ARM + 61.0), Vec2::splat(6.0), 0.785, Vec4::new(3.0, 0.3, 0.15, 1.0));
    }
    streamer(l.back, mid + Vec2::new(-174.0, FLOORS as f32 * STOREY + 34.0), Vec2::new(44.0, 15.0), (l.t, l.wind), srgb(0.42, 0.22, 0.07));
    l.back.bar(mid + Vec2::new(-174.0, FLOORS as f32 * STOREY), mid + Vec2::new(-174.0, FLOORS as f32 * STOREY + 36.0), 2.0, iron());
    // Sheets over the open floors.
    for (x, f, w) in [(-86.0, 5.0, 66.0), (6.0, 4.0, 70.0), (92.0, 5.0, 40.0)] {
        let turn = sway(l, mid.x + x * 4.0, 0.12);
        sheet(l.back, mid + Vec2::new(x, f * STOREY - 7.0), Vec2::new(w, 52.0), turn, srgb(0.25, 0.32, 0.36));
    }
}
