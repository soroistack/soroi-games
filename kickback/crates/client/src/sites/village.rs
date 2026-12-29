//! The winter village: a wooden church, its windows still lit.

use bevy::prelude::*;

use super::common::{Live, Pen, chance, dark, pen, planking, shingles, snow, warm, window, wood};
use crate::fx::{srgb, tone};

/// What the bell hangs from, over the ground.
const BELL: f32 = 372.0;

pub(super) const LAMPS: &[(f32, f32, [f32; 3], f32)] = &[(0.0, 120.0, [1.0, 0.62, 0.26], 260.0), (0.0, 340.0, [1.0, 0.66, 0.3], 240.0)];

fn logs() -> Vec4 {
    srgb(0.23, 0.15, 0.095)
}

/// Snow that lies on an edge.
fn cap(p: &mut Pen, a: (f32, f32), b: (f32, f32), thick: f32) {
    let c = snow();
    let n = (((b.0 - a.0).abs() + (b.1 - a.1).abs()) / 14.0).ceil().max(1.0) as usize;
    for k in 0..n {
        let at = |k: usize| (a.0 + (b.0 - a.0) * k as f32 / n as f32, a.1 + (b.1 - a.1) * k as f32 / n as f32);
        let h = |k: usize| thick * (0.65 + 0.5 * chance(a.0 + k as f32 * 1.7 + a.1));
        let (q, r) = (at(k), at(k + 1));
        p.face([(q.0, q.1 - 2.0), (r.0, r.1 - 2.0), (r.0, r.1 + h(k + 1)), (q.0, q.1 + h(k))], tone(c, 0.62), c);
    }
}

/// Round logs on top of each other, with their ends at the corners.
fn log_wall(p: &mut Pen, x0: f32, y0: f32, x1: f32, y1: f32) {
    let n = ((y1 - y0) / 11.0).round().max(1.0);
    let h = (y1 - y0) / n;
    for k in 0..n as usize {
        let (y, c) = (y0 + k as f32 * h, tone(logs(), 0.8 + 0.35 * chance(x0 + k as f32 * 2.3)));
        p.face([(x0, y), (x1, y), (x1, y + h * 0.5), (x0, y + h * 0.5)], tone(c, 0.35), c);
        p.face([(x0, y + h * 0.5), (x1, y + h * 0.5), (x1, y + h), (x0, y + h)], tone(c, 1.25), tone(c, 0.75));
        for x in [x0, x1] {
            p.disc(x, y + h * 0.5, h * 0.52, tone(c, 1.5), tone(c, 0.7));
        }
    }
}

pub(super) fn build(p: &mut Pen) {
    let roof = srgb(0.19, 0.165, 0.15);
    for side in [-1.0, 1.0] {
        p.side = side;
        log_wall(p, 52.0, -40.0, 236.0, 112.0);
        shingles(p, (44.0, 256.0, 108.0), (44.0, 204.0, 206.0), roof);
        cap(p, (256.0, 110.0), (206.0, 206.0), 9.0);
        cap(p, (206.0, 206.0), (44.0, 207.0), 9.0);
        for k in 0..6 {
            let x = 62.0 + k as f32 * 32.0;
            let long = 6.0 + 15.0 * chance(x);
            p.face([(x, 104.0 - long), (x + 0.6, 104.0 - long), (x + 3.0, 106.0), (x - 2.0, 106.0)], tone(snow(), 1.0), tone(snow(), 0.6));
        }
        for x in [92.0, 142.0, 192.0] {
            window(p, x, 34.0, 20.0, 42.0, true);
            p.face([(x - 10.0, 76.0), (x + 10.0, 76.0), (x, 92.0), (x, 92.0)], tone(warm(), 0.7), tone(warm(), 0.9));
            for q in [-15.0, 15.0] {
                planking(p, x + q - 4.0, 32.0, x + q + 4.0, 78.0, srgb(0.15, 0.24, 0.25));
            }
            cap(p, (x - 14.0, 30.0), (x + 14.0, 30.0), 4.0);
        }
    }
    p.side = 1.0;
    // The tower gets narrower in three steps. The bell room at the top is open.
    log_wall(p, -54.0, -40.0, 54.0, 226.0);
    shingles(p, (-64.0, 64.0, 224.0), (-46.0, 46.0, 250.0), roof);
    cap(p, (-60.0, 230.0), (60.0, 230.0), 5.0);
    planking(p, -44.0, 250.0, 44.0, 318.0, tone(logs(), 1.15));
    p.face([(-40.0, 318.0), (40.0, 318.0), (40.0, 386.0), (-40.0, 386.0)], srgb(0.03, 0.03, 0.035), srgb(0.06, 0.055, 0.05));
    for x in [-41.0, 35.0] {
        p.plate(x, 318.0, x + 6.0, 386.0, tone(logs(), 1.3));
    }
    for x in [-22.0, 22.0] {
        p.line((x * 1.7, 368.0), (x, 386.0), 3.6, tone(logs(), 1.2));
    }
    p.plate(-46.0, 316.0, 46.0, 322.0, tone(logs(), 1.4));
    p.line((-40.0, 336.0), (40.0, 336.0), 3.0, tone(logs(), 1.2));
    cap(p, (-46.0, 322.0), (46.0, 322.0), 3.6);
    shingles(p, (-56.0, 56.0, 384.0), (-30.0, 30.0, 418.0), roof);
    shingles(p, (-30.0, 30.0, 418.0), (-2.0, 2.0, 560.0), tone(roof, 1.15));
    cap(p, (-55.0, 388.0), (-31.0, 418.0), 7.0);
    cap(p, (-30.0, 420.0), (-9.0, 520.0), 5.0);
    let gold = srgb(0.5, 0.38, 0.13);
    p.disc(0.0, 566.0, 7.0, tone(gold, 1.3), tone(gold, 0.7));
    p.line((0.0, 566.0), (0.0, 600.0), 2.6, gold);
    p.line((-9.0, 588.0), (9.0, 588.0), 2.6, gold);
    // The porch with its light, and the path swept to the door.
    planking(p, -20.0, -20.0, 20.0, 74.0, srgb(0.27, 0.1, 0.07));
    p.disc(12.0, 26.0, 2.4, gold, tone(gold, 0.6));
    for x in [-34.0, 34.0] {
        p.line((x, -20.0), (x, 92.0), 5.0, tone(logs(), 1.4));
    }
    shingles(p, (-46.0, 46.0, 90.0), (-6.0, 6.0, 122.0), roof);
    cap(p, (-46.0, 92.0), (-4.0, 124.0), 6.0);
    cap(p, (4.0, 124.0), (46.0, 92.0), 6.0);
    window(p, 0.0, 268.0, 16.0, 26.0, true);
    window(p, 0.0, 150.0, 18.0, 30.0, false);
}

pub(super) fn stir(l: &mut Live) {
    let mid = l.mid;
    // The bell swings while the wind is up.
    let turn = 0.32 * (l.t * 1.9).sin() * (0.35 + l.wind).min(1.0);
    let mut p = pen(l.back, mid + Vec2::Y * BELL, 1.0);
    p.rot = Vec2::from_angle(turn);
    let bronze = srgb(0.36, 0.25, 0.09);
    p.line((-13.0, 3.0), (13.0, 3.0), 5.0, tone(wood(), 1.2));
    p.line((0.0, -30.0), (3.0 * turn, -39.0), 3.6, dark());
    for (y0, y1, a, b) in [(-34.0, -29.0, 18.0, 15.0), (-29.0, -12.0, 15.0, 10.0), (-12.0, -3.0, 10.0, 5.0)] {
        p.face([(-a, y0), (a, y0), (b, y1), (-b, y1)], tone(bronze, 0.8), tone(bronze, 1.2));
        p.face([(-a * 0.6, y0), (-a * 0.2, y0), (-b * 0.2, y1), (-b * 0.6, y1)], tone(bronze, 1.8), tone(bronze, 2.2));
    }
}
