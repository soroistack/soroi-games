//! The old town: the town hall with its clock.

use bevy::prelude::*;

use super::common::{Live, Pen, chance, dark, masonry, pen, shingles, stone, streamer, warm, window};
use crate::fx::{srgb, tone};

/// Middle of the clock over the ground.
const CLOCK: f32 = 392.0;

pub(super) const LAMPS: &[(f32, f32, [f32; 3], f32)] = &[(0.0, 146.0, [1.0, 0.66, 0.3], 250.0), (0.0, CLOCK, [1.0, 0.8, 0.5], 300.0)];

fn plaster() -> Vec4 {
    srgb(0.4, 0.29, 0.17)
}

fn tiles() -> Vec4 {
    srgb(0.3, 0.125, 0.08)
}

pub(super) fn build(p: &mut Pen) {
    let (stone, wall) = (tone(stone(), 1.0), plaster());
    for side in [-1.0, 1.0] {
        p.side = side;
        // A wing: an arcade below, tall windows above, a steep roof with dormers.
        p.face([(60.0, -40.0), (290.0, -40.0), (290.0, 208.0), (60.0, 208.0)], tone(wall, 0.3), tone(wall, 0.3));
        p.face([(62.0, 96.0), (288.0, 96.0), (288.0, 206.0), (62.0, 206.0)], tone(wall, 0.72), tone(wall, 1.0));
        p.face([(62.0, -40.0), (288.0, -40.0), (288.0, 96.0), (62.0, 96.0)], srgb(0.045, 0.04, 0.036), srgb(0.075, 0.062, 0.05));
        for k in 0..5 {
            let x = 64.0 + k as f32 * 54.0;
            masonry(p, x, -40.0, x + 13.0, 62.0, stone);
            if k < 4 {
                for q in 0..8 {
                    let [a, b] = [q, q + 1].map(|q| std::f32::consts::PI * q as f32 / 8.0);
                    let at = |a: f32| (x + 33.5 - a.cos() * 20.5, 62.0 + a.sin() * 22.0);
                    let (from, to) = (at(a), at(b));
                    p.face([from, to, (to.0, 96.0), (from.0, 96.0)], tone(stone, 0.8), tone(stone, 1.05));
                }
                // The hall window over the arch. The third lost its glass to a shell.
                let burnt = side > 0.0 && k == 2;
                window(p, x + 33.0, 116.0, 23.0, 58.0, !burnt && k != 1);
                p.plate(x + 18.0, 178.0, x + 48.0, 183.0, tone(stone, 1.15));
                if burnt {
                    p.face([(x + 20.0, 114.0), (x + 46.0, 114.0), (x + 50.0, 202.0), (x + 15.0, 200.0)], srgb(0.02, 0.02, 0.02), srgb(0.07, 0.055, 0.045));
                }
            }
        }
        p.plate(58.0, 94.0, 292.0, 100.0, tone(stone, 1.2));
        p.plate(54.0, 204.0, 298.0, 211.0, tone(stone, 1.2));
        shingles(p, (52.0, 300.0, 211.0), (52.0, 258.0, 296.0), tiles());
        for x in [106.0, 162.0, 218.0] {
            p.face([(x - 13.0, 232.0), (x + 13.0, 232.0), (x + 13.0, 258.0), (x - 13.0, 258.0)], tone(wall, 0.7), wall);
            window(p, x, 236.0, 12.0, 17.0, x > 200.0);
            p.face([(x - 17.0, 257.0), (x + 17.0, 257.0), (x, 274.0), (x, 274.0)], tone(tiles(), 1.2), tone(tiles(), 0.7));
        }
        masonry(p, 236.0, 268.0, 252.0, 330.0, tone(stone, 0.8));
    }
    p.side = 1.0;
    // The tower.
    masonry(p, -58.0, -40.0, 58.0, 210.0, stone);
    p.face([(-56.0, 210.0), (56.0, 210.0), (56.0, 446.0), (-56.0, 446.0)], tone(wall, 0.7), tone(wall, 1.12));
    p.face([(22.0, 210.0), (56.0, 210.0), (56.0, 446.0), (22.0, 446.0)], tone(wall, 0.45), tone(wall, 0.66));
    for x in [-58.0, 48.0] {
        masonry(p, x, 210.0, x + 10.0, 446.0, tone(stone, 1.05));
    }
    for (y, h) in [(206.0, 8.0), (328.0, 6.0), (442.0, 11.0)] {
        p.plate(-65.0, y, 65.0, y + h, tone(stone, 1.25));
    }
    // The door, the balcony window over it and the coat of arms.
    p.face([(-24.0, -20.0), (24.0, -20.0), (24.0, 84.0), (-24.0, 84.0)], dark(), dark());
    p.plate(-21.0, -20.0, -1.0, 78.0, srgb(0.15, 0.09, 0.06));
    p.plate(1.0, -20.0, 21.0, 78.0, srgb(0.15, 0.09, 0.06));
    p.plate(-31.0, 84.0, 31.0, 92.0, tone(stone, 1.3));
    window(p, 0.0, 226.0, 26.0, 62.0, true);
    p.face([(-13.0, 302.0), (0.0, 294.0), (13.0, 302.0), (13.0, 322.0)], srgb(0.4, 0.3, 0.1), srgb(0.52, 0.4, 0.14));
    p.face([(-13.0, 302.0), (13.0, 322.0), (13.0, 322.0), (-13.0, 322.0)], srgb(0.3, 0.07, 0.06), srgb(0.42, 0.1, 0.08));
    // The clock is lit from behind.
    p.disc(0.0, CLOCK, 41.0, tone(stone, 0.6), tone(stone, 0.5));
    p.disc(0.0, CLOCK, 37.0, tone(stone, 1.4), tone(stone, 1.2));
    let face = tone(warm(), 0.62).lerp(srgb(0.7, 0.68, 0.6), 0.5);
    p.disc(0.0, CLOCK, 33.0, tone(face, 1.15), tone(face, 0.8));
    for k in 0..12 {
        let d = Vec2::from_angle(k as f32 * std::f32::consts::TAU / 12.0);
        let (from, w) = if k % 3 == 0 { (23.0, 3.4) } else { (26.0, 1.8) };
        p.line((d.x * from, CLOCK + d.y * from), (d.x * 31.0, CLOCK + d.y * 31.0), w, dark());
    }
    // The bell chamber, then the green copper roof.
    let copper = srgb(0.17, 0.32, 0.27);
    p.face([(-42.0, 452.0), (42.0, 452.0), (42.0, 502.0), (-42.0, 502.0)], dark(), srgb(0.05, 0.045, 0.04));
    for x in [-46.0, -16.0, 8.0, 38.0] {
        masonry(p, x, 452.0, x + 8.0, 502.0, stone);
    }
    p.plate(-53.0, 501.0, 53.0, 508.0, tone(stone, 1.2));
    for (y0, y1, a, b) in [(508.0, 530.0, 50.0, 41.0), (530.0, 548.0, 41.0, 20.0), (548.0, 566.0, 20.0, 15.0), (566.0, 640.0, 15.0, 1.5)] {
        p.face([(-a, y0), (a, y0), (b, y1), (-b, y1)], tone(copper, 0.8), tone(copper, 1.1));
        p.face([(a * 0.3, y0), (a, y0), (b, y1), (b * 0.3, y1)], tone(copper, 0.5), tone(copper, 0.6));
        p.line((-a * 0.4, y0), (-b * 0.4, y1), 1.2, tone(copper, 1.5));
    }
    p.line((0.0, 638.0), (0.0, 668.0), 2.2, srgb(0.5, 0.38, 0.12));
    // Holes from the street fight.
    for k in 0..16 {
        let (x, y) = (-50.0 + 100.0 * chance(k as f32 * 1.7), 220.0 + 200.0 * chance(k as f32 * 2.9));
        if Vec2::new(x, y - CLOCK).length() > 46.0 {
            p.disc(x, y, 2.0 + 2.4 * chance(k as f32), srgb(0.07, 0.05, 0.04), tone(wall, 0.45));
        }
    }
}

pub(super) fn stir(l: &mut Live) {
    let mid = l.mid;
    // The clock still runs, faster than a real one so a watcher sees it.
    let clock = mid + Vec2::Y * CLOCK;
    for (long, w, speed) in [(18.0, 3.6, 0.0052), (28.0, 2.4, 0.0628)] {
        let d = Vec2::from_angle(std::f32::consts::FRAC_PI_2 - l.t * speed - 1.1);
        l.back.bar(clock - d * 6.0, clock + d * long, w, dark());
    }
    let mut p = pen(l.back, mid + Vec2::Y * 498.0, 1.0);
    p.rot = Vec2::from_angle(0.03 * (l.t * 1.1).sin());
    for (y0, y1, a, b) in [(-30.0, -24.0, 13.0, 10.0), (-24.0, -8.0, 10.0, 6.0)] {
        p.face([(-a, y0), (a, y0), (b, y1), (-b, y1)], srgb(0.3, 0.2, 0.07), srgb(0.5, 0.35, 0.13));
    }
    streamer(l.back, mid + Vec2::Y * 666.0, Vec2::new(54.0, 17.0), (l.t, l.wind), srgb(0.36, 0.08, 0.07));

}
