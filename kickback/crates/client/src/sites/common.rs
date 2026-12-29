//! What the places share: the pen, the stone and wood, and what hangs in the wind.

use bevy::prelude::*;
use kickback_sim::map::Map;

use crate::fx::{Batch, srgb, tone};

/// Draws in the space of one thing: its foot at the origin, x toward the side it looks to.
pub(super) struct Pen<'a> {
    pub batch: &'a mut Batch,
    pub at: Vec2,
    pub rot: Vec2,
    pub side: f32,
}

impl Pen<'_> {
    pub fn spot(&self, x: f32, y: f32) -> Vec2 {
        self.at + self.rot.rotate(Vec2::new(x * self.side, y))
    }

    /// Four corners from the lower left, dark below and light above.
    pub fn face(&mut self, corners: [(f32, f32); 4], low: Vec4, high: Vec4) {
        self.batch.quad(corners.map(|(x, y)| self.spot(x, y)), [[0.5, 0.5]; 4], [low, low, high, high]);
    }

    /// A steel plate with a dark edge and a lit top.
    pub fn plate(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Vec4) {
        let ink = tone(c, 0.28);
        self.face([(x0 - 0.9, y0 - 0.9), (x1 + 0.9, y0 - 0.9), (x1 + 0.9, y1 + 0.9), (x0 - 0.9, y1 + 0.9)], ink, ink);
        self.face([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], tone(c, 0.68), tone(c, 1.12));
        self.face([(x0, y1 - 1.4), (x1, y1 - 1.4), (x1, y1), (x0, y1)], tone(c, 1.7), tone(c, 1.7));
    }

    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), w: f32, c: Vec4) {
        let (a, b) = (self.spot(a.0, a.1), self.spot(b.0, b.1));
        self.batch.bar(a, b, w, c);
    }

    pub fn disc(&mut self, x: f32, y: f32, r: f32, inner: Vec4, outer: Vec4) {
        let c = self.spot(x, y);
        for k in 0..7 {
            let [a, b, d] = [0.0, 0.5, 1.0].map(|f| c + Vec2::from_angle((k as f32 + f) / 7.0 * std::f32::consts::TAU) * r);
            self.batch.quad([c, a, b, d], [[0.5, 0.5]; 4], [inner, outer, outer, outer]);
        }
    }
}

pub(super) fn dark() -> Vec4 {
    srgb(0.105, 0.11, 0.115)
}

/// What moves, drawn anew each frame.
pub(super) struct Live<'a> {
    pub map: &'a Map,
    /// The foot of the landmark.
    pub mid: Vec2,
    pub back: &'a mut Batch,
    pub front: &'a mut Batch,
    pub t: f32,
    pub wind: f32,
    /// Middle of the view and half its width.
    pub view: (f32, f32),
}

impl Live<'_> {
    pub fn sees(&self, x: f32) -> bool {
        (x - self.view.0).abs() < self.view.1
    }
}

pub(super) fn pen(b: &mut Batch, at: Vec2, side: f32) -> Pen<'_> {
    Pen { batch: b, at, rot: Vec2::X, side }
}

pub(super) fn chance(x: f32) -> f32 {
    ((x * 12.9898).sin() * 43758.547).rem_euclid(1.0)
}

pub(super) fn wood() -> Vec4 {
    srgb(0.25, 0.185, 0.125)
}

pub(super) fn stone() -> Vec4 {
    srgb(0.29, 0.28, 0.26)
}

pub(super) fn iron() -> Vec4 {
    srgb(0.17, 0.175, 0.18)
}

pub(super) fn snow() -> Vec4 {
    srgb(0.56, 0.6, 0.66)
}

/// Light behind glass.
pub(super) fn warm() -> Vec4 {
    Vec4::new(1.5, 0.88, 0.34, 1.0)
}

/// A wall of uneven stones in courses.
pub(super) fn masonry(p: &mut Pen, x0: f32, y0: f32, x1: f32, y1: f32, c: Vec4) {
    p.face([(x0 - 0.9, y0), (x1 + 0.9, y0), (x1 + 0.9, y1 + 0.9), (x0 - 0.9, y1 + 0.9)], tone(c, 0.3), tone(c, 0.3));
    let rows = ((y1 - y0) / 13.0).ceil().max(1.0);
    let tall = (y1 - y0) / rows;
    for r in 0..rows as usize {
        let y = y0 + r as f32 * tall;
        // The light falls from above.
        let lit = 0.72 + 0.36 * (y - y0) / (y1 - y0);
        let mut x = x0;
        while x < x1 - 0.5 {
            let end = (x + 17.0 + 17.0 * chance(x * 0.37 + r as f32 * 7.7 + p.at.x)).min(x1);
            let end = if x1 - end < 8.0 { x1 } else { end };
            let s = tone(c, lit * (0.82 + 0.34 * chance(x + r as f32 * 3.3)));
            p.face([(x + 0.5, y + 0.5), (end - 0.5, y + 0.5), (end - 0.5, y + tall - 0.5), (x + 0.5, y + tall - 0.5)], tone(s, 0.78), tone(s, 1.1));
            x = end;
        }
    }
}

/// Upright boards, some darker, now and then one that is gone.
pub(super) fn planking(p: &mut Pen, x0: f32, y0: f32, x1: f32, y1: f32, c: Vec4) {
    p.face([(x0 - 1.0, y0), (x1 + 1.0, y0), (x1 + 1.0, y1 + 1.0), (x0 - 1.0, y1 + 1.0)], tone(c, 0.25), tone(c, 0.25));
    let n = ((x1 - x0) / 10.0).round().max(1.0);
    let w = (x1 - x0) / n;
    for k in 0..n as usize {
        let (x, luck) = (x0 + k as f32 * w, chance(x0 + k as f32 * 2.9 + y0));
        if luck < 0.05 {
            continue;
        }
        let s = tone(c, 0.72 + 0.4 * luck);
        p.face([(x + 0.5, y0), (x + w - 0.5, y0), (x + w - 0.5, y1), (x + 0.5, y1)], tone(s, 0.55), s);
    }
}

/// A gable or lean-to roof from its four corners, in rows of shingles.
pub(super) fn shingles(p: &mut Pen, low: (f32, f32, f32), high: (f32, f32, f32), c: Vec4) {
    let ((a0, a1, y0), (b0, b1, y1)) = (low, high);
    let rows = ((y1 - y0) / 9.0).ceil().max(1.0) as usize;
    let at = |f: f32| (a0 + (b0 - a0) * f, a1 + (b1 - a1) * f, y0 + (y1 - y0) * f);
    p.face([(a0 - 1.5, y0 - 2.0), (a1 + 1.5, y0 - 2.0), (b1 + 1.0, y1 + 1.0), (b0 - 1.0, y1 + 1.0)], tone(c, 0.25), tone(c, 0.25));
    for r in 0..rows {
        let ((l0, r0, h0), (l1, r1, h1)) = (at(r as f32 / rows as f32), at((r + 1) as f32 / rows as f32));
        let n = ((r0 - l0) / 15.0).ceil().max(1.0) as usize;
        for k in 0..n {
            let (f, g) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
            let s = tone(c, 0.7 + 0.42 * chance(l0 + k as f32 * 1.9 + r as f32 * 5.3));
            p.face([(l0 + (r0 - l0) * f, h0), (l0 + (r0 - l0) * g - 0.7, h0), (l1 + (r1 - l1) * g - 0.7, h1 - 0.8), (l1 + (r1 - l1) * f, h1 - 0.8)], tone(s, 1.05), tone(s, 0.7));
        }
    }
}

/// A window with bars. Some are lit.
pub(super) fn window(p: &mut Pen, x: f32, y: f32, w: f32, h: f32, lit: bool) {
    let frame = tone(wood(), 0.7);
    p.plate(x - w * 0.5 - 2.0, y - 2.0, x + w * 0.5 + 2.0, y + h + 2.0, frame);
    let glass = if lit { warm() } else { srgb(0.07, 0.09, 0.11) };
    p.face([(x - w * 0.5, y), (x + w * 0.5, y), (x + w * 0.5, y + h), (x - w * 0.5, y + h)], tone(glass, 0.6), glass);
    p.line((x, y), (x, y + h), 1.4, frame);
    p.line((x - w * 0.5, y + h * 0.55), (x + w * 0.5, y + h * 0.55), 1.4, frame);
    p.plate(x - w * 0.5 - 3.5, y - 4.5, x + w * 0.5 + 3.5, y - 2.0, tone(frame, 1.2));
}

/// A flag on a pole at `at`, streaming with the wind to the right.
pub(super) fn streamer(b: &mut Batch, at: Vec2, size: Vec2, live: (f32, f32), c: Vec4) {
    let (t, blow) = live;
    let droop = (1.0 - blow).clamp(0.05, 0.9);
    let point = |f: f32| at + Vec2::new(size.x * f * (1.0 - droop * 0.35), -size.x * f * droop * 0.6 + (t * 5.0 - f * 6.0 + at.x).sin() * size.y * 0.16 * f);
    for k in 0..7 {
        let (f, g) = (k as f32 / 7.0, (k + 1) as f32 / 7.0);
        let shade = 0.8 + 0.28 * (t * 5.0 - f * 6.0 + at.x).cos();
        b.quad([point(f) - Vec2::Y * size.y, point(g) - Vec2::Y * size.y, point(g), point(f)], [[0.5, 0.5]; 4], [tone(c, shade * 0.8), tone(c, shade * 0.8), tone(c, shade), tone(c, shade)]);
    }
}

/// A lantern on its hook at the top. `burn` 0 is out.
pub(super) fn lantern(b: &mut Batch, hook: Vec2, sway: f32, burn: f32) {
    let mut p = Pen { batch: b, at: hook, rot: Vec2::from_angle(sway), side: 1.0 };
    p.line((0.0, 0.0), (0.0, -7.0), 1.0, dark());
    p.face([(-5.0, -8.0), (5.0, -8.0), (1.5, -5.0), (-1.5, -5.0)], dark(), tone(iron(), 1.3));
    let glass = tone(warm(), 0.25 + 1.3 * burn);
    p.face([(-3.6, -19.0), (3.6, -19.0), (4.4, -8.0), (-4.4, -8.0)], glass, tone(glass, 1.4));
    p.line((-4.4, -8.0), (-3.6, -19.0), 1.0, dark());
    p.line((4.4, -8.0), (3.6, -19.0), 1.0, dark());
    p.plate(-5.0, -21.5, 5.0, -19.0, iron());
}
