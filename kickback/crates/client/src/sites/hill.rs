//! The hill: a windmill the war forgot.

use bevy::prelude::*;

use super::common::{Live, Pen, chance, dark, masonry, pen, planking, shingles, streamer, window, wood};
use crate::fx::{srgb, tone};

/// Height of the hub of the sails over the ground.
const HUB: f32 = 424.0;

pub(super) const LAMPS: &[(f32, f32, [f32; 3], f32)] = &[(0.0, 104.0, [1.0, 0.6, 0.25], 260.0)];

fn straw() -> Vec4 {
    srgb(0.46, 0.35, 0.15)
}

pub(super) fn build(p: &mut Pen) {
    let (stone, plaster) = (srgb(0.27, 0.25, 0.22), srgb(0.36, 0.33, 0.27));
    // A barn on each side leans on the tower.
    for side in [-1.0, 1.0] {
        p.side = side;
        planking(p, 58.0, -30.0, 236.0, 92.0, tone(wood(), 0.62));
        shingles(p, (48.0, 254.0, 88.0), (58.0, 206.0, 158.0), srgb(0.24, 0.185, 0.115));
        for x in [96.0, 156.0, 216.0] {
            p.line((x, -30.0), (x, 90.0), 5.0, tone(wood(), 0.5));
        }
        // The barn door is open on hay.
        p.face([(102.0, -20.0), (150.0, -20.0), (150.0, 66.0), (102.0, 66.0)], dark(), srgb(0.05, 0.042, 0.03));
        p.face([(104.0, -20.0), (148.0, -20.0), (138.0, 30.0), (112.0, 24.0)], tone(straw(), 0.35), tone(straw(), 0.6));
        planking(p, 154.0, -20.0, 178.0, 66.0, tone(wood(), 0.85));
        window(p, 200.0, 34.0, 18.0, 20.0, side > 0.0);
    }
    p.side = 1.0;
    let half = |y: f32| 74.0 - 34.0 * y / 400.0;
    masonry(p, -half(0.0), -40.0, half(0.0), 66.0, stone);
    for k in 0..24 {
        let (y0, y1) = (66.0 + k as f32 * 13.8, 80.0 + k as f32 * 13.8);
        let (a, b) = (half(y0), half(y1));
        // Three sides of the tower: one in the light, one toward us, one in the shade.
        for (l0, r0, lit) in [(-1.0, -0.46, 1.16), (-0.46, 0.42, 0.92), (0.42, 1.0, 0.58)] {
            let c = tone(plaster, lit * (0.9 + 0.16 * chance(k as f32 * 3.1 + lit)));
            p.face([(a * l0, y0), (a * r0, y0), (b * r0, y1), (b * l0, y1)], c, tone(c, 1.04));
        }
        p.line((-a, y0), (a, y0), 0.9, tone(plaster, 0.5));
    }
    for edge in [-0.46, 0.42] {
        p.line((half(66.0) * edge, 66.0), (half(396.0) * edge, 396.0), 2.2, tone(wood(), 0.8));
    }
    // A shell took plaster off the shoulder: laths and dark behind them.
    p.face([(-46.0, 268.0), (-8.0, 262.0), (-14.0, 314.0), (-44.0, 306.0)], dark(), dark());
    for k in 0..6 {
        let y = 268.0 + k as f32 * 7.0;
        p.line((-45.0, y), (-12.0, y - 2.0), 1.8, tone(wood(), 1.1));
    }
    // The door under the gallery and the windows up the tower.
    planking(p, -17.0, -20.0, 17.0, 70.0, srgb(0.17, 0.2, 0.15));
    p.plate(-21.0, 70.0, 21.0, 76.0, tone(stone, 1.2));
    window(p, 0.0, 118.0, 18.0, 26.0, true);
    window(p, 6.0, 236.0, 16.0, 24.0, false);
    window(p, 0.0, 346.0, 13.0, 18.0, true);
    // The cap, like an upturned boat.
    shingles(p, (-48.0, 50.0, 396.0), (-36.0, 34.0, 438.0), srgb(0.2, 0.15, 0.11));
    shingles(p, (-36.0, 34.0, 438.0), (-9.0, 8.0, 460.0), srgb(0.22, 0.165, 0.12));
    p.line((0.0, 460.0), (0.0, 486.0), 2.0, dark());
    // The tail pole that turns the cap into the wind.
    p.line((40.0, 404.0), (104.0, 214.0), 5.0, tone(wood(), 0.9));
    p.line((46.0, 392.0), (72.0, 300.0), 3.0, tone(wood(), 0.7));
}

pub(super) fn stir(l: &mut Live) {
    let mid = l.mid;
    let hub = mid + Vec2::Y * HUB;
    let turn = l.t * 0.24;
    let (pole, sail) = (tone(wood(), 0.95), srgb(0.47, 0.43, 0.34));
    for k in 0..4 {
        let along = Vec2::from_angle(turn + k as f32 * std::f32::consts::FRAC_PI_2);
        let side = along.perp();
        let at = |r: f32, w: f32| hub + along * r + side * w;
        // The third sail lost its cloth, and the tip of the last one is gone.
        let long = if k == 3 { 196.0 } else { 262.0 };
        l.back.bar(hub, at(long, 0.0), 6.0, pole);
        l.back.bar(at(46.0, 34.0), at(long - 4.0, 34.0), 2.4, pole);
        let rungs = ((long - 46.0) / 18.0) as usize;
        for q in 0..=rungs {
            let r = 46.0 + (long - 50.0) * q as f32 / rungs as f32;
            l.back.bar(at(r, -7.0), at(r, 34.0), 2.0, tone(pole, 0.85));
        }
        if k != 2 {
            let lit = 0.72 + 0.3 * side.y;
            for q in 0..5 {
                let [a, b] = [q, q + 1].map(|q| 50.0 + (long - 60.0) * q as f32 / 5.0);
                if k == 1 && q == 3 {
                    continue;
                }
                let c = tone(sail, lit * (0.85 + 0.25 * chance(k as f32 * 4.0 + q as f32)));
                l.back.quad([at(a, 2.0), at(b - 2.0, 2.0), at(b - 2.0, 32.0), at(a, 32.0)], [[0.5, 0.5]; 4], [tone(c, 0.8), c, c, tone(c, 0.8)]);
            }
        }
    }
    let mut p = pen(l.back, hub, 1.0);
    p.disc(0.0, 0.0, 13.0, tone(wood(), 1.3), tone(wood(), 0.5));
    p.disc(0.0, 0.0, 5.0, tone(dark(), 2.0), dark());

    streamer(l.back, mid + Vec2::new(0.0, 486.0), Vec2::new(46.0, 14.0), (l.t, l.wind), srgb(0.4, 0.1, 0.07));
}
