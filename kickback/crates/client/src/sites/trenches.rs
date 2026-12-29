//! The trenches: a farmhouse burnt down to its chimney, and the trees the shells left of a wood.

use bevy::prelude::*;

use super::common::{Live, Pen, chance, dark, masonry, stone, streamer, window, wood};
use crate::fx::{srgb, tone};

pub(super) const LAMPS: &[(f32, f32, [f32; 3], f32)] = &[];

pub(super) fn build(p: &mut Pen) {
    let (wall, soot) = (tone(stone(), 0.72), srgb(0.05, 0.045, 0.04));
    // What stands of the back wall, lower toward both ends.
    p.face([(-150.0, -40.0), (160.0, -40.0), (160.0, 54.0), (-150.0, 84.0)], tone(wall, 0.3), tone(wall, 0.35));
    for k in 0..14 {
        let x = -152.0 + k as f32 * 22.0;
        let top = 150.0 - (x - 10.0).abs() * 0.62 + 34.0 * chance(k as f32 * 1.7);
        masonry(p, x, -40.0, x + 22.0, top, tone(wall, 0.9 + 0.2 * chance(k as f32 * 2.3)));
    }
    for x in [-88.0, 92.0] {
        window(p, x, 26.0, 26.0, 36.0, false);
        p.face([(x - 12.0, 62.0), (x + 12.0, 62.0), (x + 17.0, 92.0), (x - 15.0, 88.0)], soot, tone(wall, 0.4));
    }
    p.face([(-20.0, -30.0), (18.0, -30.0), (18.0, 62.0), (-20.0, 58.0)], soot, dark());
    // The chimney, and two rafters that still lean on it.
    masonry(p, 34.0, -40.0, 76.0, 262.0, tone(srgb(0.3, 0.17, 0.12), 0.85));
    masonry(p, 28.0, 250.0, 82.0, 262.0, tone(srgb(0.3, 0.17, 0.12), 1.05));
    p.face([(36.0, 262.0), (74.0, 262.0), (66.0, 280.0), (48.0, 271.0)], soot, tone(wall, 0.5));
    p.line((-128.0, 74.0), (36.0, 204.0), 7.0, tone(wood(), 0.45));
    p.line((-60.0, 78.0), (36.0, 150.0), 5.0, tone(wood(), 0.4));
    p.line((158.0, 40.0), (76.0, 176.0), 7.0, tone(wood(), 0.42));
    for (x, up, lean) in [(-420.0, 210.0, 0.05), (-330.0, 130.0, -0.09), (-236.0, 178.0, 0.08), (232.0, 236.0, -0.04), (318.0, 118.0, 0.12), (402.0, 188.0, -0.07)] {
        stump(p, x, up, lean);
    }
}

/// A tree without its crown: a trunk that ends in splinters and two broken branches.
fn stump(p: &mut Pen, x: f32, up: f32, lean: f32) {
    let c = srgb(0.115, 0.1, 0.088);
    let q = |dx: f32, y: f32| (x + dx + y * lean, y);
    p.face([q(-13.0, -40.0), q(13.0, -40.0), q(6.0, up), q(-7.0, up)], tone(c, 0.7), c);
    p.face([q(3.0, -40.0), q(13.0, -40.0), q(6.0, up), q(2.0, up)], tone(c, 0.4), tone(c, 0.6));
    for (dx, tall) in [(-6.0, 26.0), (-1.0, 44.0), (4.0, 18.0)] {
        p.face([q(dx - 2.6, up - 2.0), q(dx + 2.6, up - 2.0), q(dx + 0.8, up + tall), q(dx, up + tall)], tone(c, 1.3), tone(c, 2.6));
    }
    for (f, side) in [(0.55, 1.0), (0.76, -1.0)] {
        let long = 24.0 + 34.0 * chance(x * f);
        p.line(q(0.0, up * f), q(side * long, up * f + long * 0.6), 5.0, tone(c, 0.9));
        p.line(q(side * long, up * f + long * 0.6), q(side * long * 1.3, up * f + long * 1.2), 2.6, tone(c, 0.9));
    }
}

pub(super) fn stir(l: &mut Live) {
    // Smoke still rises from the chimney, a rag hangs from the wall.
    streamer(l.back, l.mid + Vec2::new(-112.0, 118.0), Vec2::new(36.0, 12.0), (l.t, l.wind), srgb(0.3, 0.27, 0.22));
}
