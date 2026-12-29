//! A trench line: the timber wall behind the men, the boards they stand on, and a lantern in each bay. All of it is
//! behind the soldiers and below the lip, so nothing here looks like cover that is none.

use bevy::prelude::*;
use kickback_sim::map::{DEEP, Map};

use super::common::{Live, Pen, chance, lantern, pen, snow, wood};
use crate::{
    fx::{Batch, srgb, tone},
    weather::gust,
};

/// The bays of a line, from its middle: the deep one, and one on each side.
const BAYS: [(f32, f32); 3] = [(-128.0, 128.0), (172.0, 328.0), (-328.0, -172.0)];
/// Where the lanterns hang.
pub(super) const LANTERNS: [f32; 2] = [-206.0, 206.0];
const BOARD: f32 = 10.0;

/// How a place shores up its trenches.
pub(super) struct Shore {
    pub board: Vec4,
    pub snowy: bool,
}

/// Height of the field in front of and behind the line, before anything dug into it.
pub(super) fn lip(map: &Map, k: usize) -> f32 {
    map.fobs[k].y + DEEP
}

pub(super) fn build(b: &mut Batch, map: &Map, k: usize, shore: &Shore) {
    let (mid, top) = (map.fobs[k].x, lip(map, k) - 1.0);
    for (from, to) in BAYS {
        let mut p = pen(b, Vec2::new(mid, 0.0), 1.0);
        let stands = |x: f32| map.ground_height(mid + x) > top - 92.0 && map.ground_height(mid + x) < top - 6.0;
        let mut x = from;
        while x < to {
            let (end, luck) = ((x + BOARD).min(to), chance(mid + x));
            let floor = [x + 1.0, end - 1.0].map(|x| map.ground_height(mid + x)).into_iter().fold(f32::MAX, f32::min) - 6.0;
            if stands((x + end) * 0.5) {
                let c = tone(shore.board, 0.62 + 0.3 * luck);
                p.face([(x, floor), (end, floor), (end, top - 1.0), (x, top - 1.0)], tone(c, 0.2), tone(c, 0.25));
                p.face([(x + 0.6, floor), (end - 0.6, floor), (end - 0.6, top - 2.0 - 5.0 * luck), (x + 0.6, top - 2.0 - 5.0 * luck)], tone(c, 0.42), c);
            }
            x = end;
        }
        for x in posts(from, to).filter(|&x| stands(x)) {
            let floor = map.ground_height(mid + x);
            p.plate(x - 3.4, floor - 4.0, x + 3.4, top, tone(shore.board, 0.95));
        }
        rails(&mut p, map, (from, to), top, shore);
        duckboards(&mut p, map, (from + 4.0, to - 4.0));
    }
    kit(&mut pen(b, Vec2::new(mid, map.ground_height(mid + 24.0)), 1.0));
}

fn posts(from: f32, to: f32) -> impl Iterator<Item = f32> {
    let n = ((to - from) / 50.0).round();
    (0..=n as usize).map(move |k| from + 4.0 + (to - from - 8.0) * k as f32 / n)
}

/// A beam along the top of the boards. Snow lies on it in the winter village.
fn rails(p: &mut Pen, map: &Map, (from, to): (f32, f32), top: f32, shore: &Shore) {
    let left = p.at.x;
    let whole = |x: f32| map.ground_height(left + x) < top - 6.0;
    let n = ((to - from) / 40.0) as usize;
    for k in 0..n {
        let [a, b] = [k, k + 1].map(|k| from + (to - from) * k as f32 / n as f32);
        if !whole(a.max(from + 6.0)) || !whole(b.min(to - 6.0)) {
            continue;
        }
        p.line((a, top - 9.0), (b, top - 9.0 + 1.6 * chance(a) - 0.8), 4.4, tone(shore.board, 1.1));
        if shore.snowy {
            let h = |x: f32| 2.0 + 3.0 * chance(x);
            p.face([(a, top - 7.6), (b, top - 7.6), (b, top - 7.0 + h(b)), (a, top - 7.0 + h(a))], tone(snow(), 0.6), snow());
        }
    }
}

fn duckboards(p: &mut Pen, map: &Map, (from, to): (f32, f32)) {
    let c = srgb(0.24, 0.19, 0.135);
    let mut x = from;
    while x < to - 7.0 {
        let y = map.ground_height(p.at.x + x + 4.0);
        let tint = tone(c, 0.7 + 0.5 * chance(x + p.at.x));
        p.face([(x, y - 1.0), (x + 7.6, y - 1.0), (x + 7.6, y + 2.2), (x, y + 2.2)], tone(tint, 0.6), tone(tint, 1.4));
        x += 10.0;
    }
}

/// What lies on a shelf in the deep bay: tins, a field telephone and a map on the wall.
fn kit(p: &mut Pen) {
    let c = tone(wood(), 1.0);
    p.plate(-52.0, 27.0, 14.0, 30.0, c);
    for (x, h) in [(-46.0, 8.0), (-38.0, 6.0), (-31.0, 8.0)] {
        p.plate(x, 30.0, x + 6.0, 30.0 + h, srgb(0.3, 0.29, 0.25));
    }
    p.plate(-12.0, 30.0, 6.0, 41.0, srgb(0.13, 0.14, 0.11));
    p.line((-14.0, 43.0), (8.0, 43.0), 3.2, srgb(0.05, 0.05, 0.05));
    p.face([(40.0, 20.0), (72.0, 21.0), (71.0, 42.0), (41.0, 41.0)], srgb(0.33, 0.29, 0.2), srgb(0.44, 0.39, 0.28));
    p.line((44.0, 26.0), (68.0, 36.0), 1.2, srgb(0.36, 0.1, 0.08));
}

pub(super) fn stir(l: &mut Live) {
    for k in 0..l.map.fobs.len() {
        for off in LANTERNS {
            let x = l.map.fobs[k].x + off;
            if l.sees(x) {
                let sway = 0.05 * gust(l.wind, x, l.t) * (0.4 + (l.t * 1.7 + x * 0.05).sin());
                lantern(l.front, Vec2::new(x, lip(l.map, k) - 3.0), sway, 0.9 + 0.1 * (l.t * 7.0 + x).sin());
            }
        }
    }
}
