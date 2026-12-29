//! The far land of the hill, the old town, no man's land, the winter village and the high-rises. Each has one tall thing in the middle
//! that shows from both ends of the map.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;
use fastrand::Rng;
use kickback_sim::place::Place;

use super::farland::{church, ground, house, peaks, woods};
use super::{BOTTOM, Shape, crane, fbm, jagged, panes, pine, pylon, ridge, table, tree, wire};

/// One layer while it is drawn. `mid` is what stands behind the middle flag.
struct Far<'a> {
    shape: &'a mut Shape,
    windows: &'a mut Shape,
    fires: &'a mut Vec<(Vec2, Vec2)>,
    rng: &'a mut Rng,
    x0: f32,
    x1: f32,
    mid: f32,
}

/// Draws layer i of these maps. False: the map has the common one there.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint(place: Place, i: usize, shape: &mut Shape, windows: &mut Shape, fires: &mut Vec<(Vec2, Vec2)>, rng: &mut Rng, x0: f32, x1: f32) -> bool {
    let f = &mut Far { shape, windows, fires, rng, x0, x1, mid: (x0 + x1) * 0.5 };
    match (place, i) {
        (Place::Hill, 1) => abbey(f),
        (Place::Hill, 3) => farmland(f),
        (Place::Hill, 5) => orchards(f),
        (Place::Hill, 7) => hedges(f),
        (Place::OldTown, 1) => cathedral_hill(f),
        (Place::OldTown, 3) => roofs(f, 188.0, (26.0, 46.0), (44.0, 60.0)),
        (Place::OldTown, 5) => town_wall(f),
        (Place::OldTown, 7) => backyards(f),
        (Place::HighRise, 1) => tv_tower(f),
        (Place::HighRise, 3) => estate(f),
        (Place::HighRise, 5) => works_edge(f),
        (Place::HighRise, 7) => street_lamps(f),
        (Place::Trenches, 1) => ridge(f.shape, f.rng, x0, x1, 236.0, 56.0, 1000.0, None),
        (Place::Trenches, 3) => shot_village(f),
        (Place::Trenches, 5) => stumps(f, 158.0, (26.0, 58.0)),
        (Place::Trenches, 7) => graves(f),
        (Place::Village, 0) => peaks(f.shape, f.rng, x0, x1, 275.0, 300.0, 1000.0),
        (Place::Village, 1) => chapel_rock(f),
        (Place::Village, 3) => huts(f),
        (Place::Village, 5) => ridge(f.shape, f.rng, x0, x1, 172.0, 96.0, 520.0, Some((34.0, 64.0, 0.6))),
        (Place::Village, 7) => ridge(f.shape, f.rng, x0, x1, 138.0, 80.0, 420.0, Some((60.0, 112.0, 0.28))),
        _ => return false,
    }
    true
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

/// Rolling land with one broad hill in the middle.
fn mound(f: &mut Far, [base, rise, scale]: [f32; 3], hill: f32, half: f32) -> impl Fn(f32) -> f32 + use<> {
    let (t, mid) = (table(f.rng), f.mid);
    let height = move |x: f32| base + rise * fbm(&t, x / scale, 4) + hill * (-((x - mid) / half).powi(2)).exp();
    let pts: Vec<Vec2> = (0..=((f.x1 - f.x0) / 10.0) as i32).map(|i| f.x0 + i as f32 * 10.0).map(|x| v(x, height(x))).collect();
    f.shape.profile(&pts, BOTTOM);
    height
}

fn disc(shape: &mut Shape, c: Vec2, size: Vec2) {
    for k in 0..12 {
        let [a, b, d] = [0.0, 0.5, 1.0].map(|q| c + Vec2::from_angle((k as f32 + q) / 12.0 * TAU) * size);
        shape.quad(c, a, b, d);
    }
}

/// A square tower with a pointed roof. `w` is half its width.
fn turret(shape: &mut Shape, x: f32, y: f32, w: f32, h: f32, roof: f32) {
    shape.rect(x - w, y, x + w, y + h);
    shape.tri(v(x - w * 1.25, y + h), v(x + w * 1.25, y + h), v(x, y + h + roof));
}

/// Teeth along the top of a wall.
fn battlements(shape: &mut Shape, x0: f32, x1: f32, y: f32, tooth: f32) {
    let n = ((x1 - x0) / (tooth * 2.0)).round().max(1.0);
    let step = (x1 - x0) / n;
    for k in 0..n as usize {
        let x = x0 + k as f32 * step;
        shape.rect(x, y - 1.0, x + step * 0.55, y + tooth);
    }
}

fn poplars(f: &mut Far, height: &impl Fn(f32) -> f32, x: f32, n: usize, h: f32) {
    for k in 0..n {
        let (px, tall) = (x + k as f32 * h * 0.42, h * (0.85 + 0.3 * f.rng.f32()));
        let y = height(px) - 3.0;
        disc(f.shape, v(px, y + tall * 0.54), v(tall * 0.13, tall * 0.46));
        f.shape.line(v(px, y), v(px, y + tall * 0.3), 1.8);
    }
}

/// An abbey on its hill, with a road of poplars up to it.
fn abbey(f: &mut Far) {
    let height = mound(f, [246.0, 62.0, 900.0], 128.0, 300.0);
    let (mid, y) = (f.mid, height(f.mid) - 8.0);
    church(f.shape, f.windows, v(mid - 34.0, y), 1.12);
    for (x, w) in [(-150.0, 62.0), (-86.0, 40.0), (92.0, 54.0)] {
        house(f.shape, f.windows, f.rng, v(mid + x, height(mid + x + w * 0.5) - 8.0), w, 30.0);
    }
    f.shape.rect(mid - 176.0, y - 26.0, mid + 176.0, y + 9.0);
    for x in [mid - 520.0, mid + 260.0] {
        poplars(f, &height, x, 11, 34.0);
    }
    let mut x = f.x0;
    while x < f.x1 {
        if (x - mid).abs() > 620.0 && f.rng.f32() < 0.4 {
            poplars(f, &height, x, 4, 28.0);
        }
        x += 240.0 + 200.0 * f.rng.f32();
    }
}

/// Farms, haystacks and old mills on open fields.
fn farmland(f: &mut Far) {
    let height = ground(f.shape, f.rng, f.x0, f.x1, 186.0, 64.0, 760.0);
    let mut x = f.x0;
    while x < f.x1 {
        match f.rng.usize(..5) {
            0 | 1 => {
                for _ in 0..2 + f.rng.usize(..3) {
                    let (w, h) = (34.0 + 40.0 * f.rng.f32(), 18.0 + 12.0 * f.rng.f32());
                    house(f.shape, f.windows, f.rng, v(x, height(x + w * 0.5) - 6.0), w, h);
                    x += w + 8.0 + 20.0 * f.rng.f32();
                }
                // A silo beside the barn.
                let y = height(x + 9.0) - 6.0;
                f.shape.rect(x, y, x + 18.0, y + 62.0);
                disc(f.shape, v(x + 9.0, y + 62.0), Vec2::splat(9.0));
                x += 30.0;
            }
            2 => {
                let y = height(x) - 5.0;
                f.shape.taper(v(x, y), v(x, y + 70.0), 34.0, 20.0);
                disc(f.shape, v(x, y + 71.0), v(12.0, 9.0));
                let turn = f.rng.f32();
                for k in 0..4 {
                    let arm = Vec2::from_angle(turn + k as f32 * FRAC_PI_2);
                    let hub = v(x, y + 70.0);
                    f.shape.line(hub, hub + arm * 50.0, 1.8);
                    f.shape.line(hub + arm * 14.0 + arm.perp() * 3.5, hub + arm * 50.0 + arm.perp() * 3.5, 6.0);
                }
                x += 40.0;
            }
            3 => {
                for _ in 0..3 + f.rng.usize(..5) {
                    disc(f.shape, v(x, height(x)), v(11.0, 15.0));
                    x += 34.0 + 16.0 * f.rng.f32();
                }
            }
            _ => poplars(f, &height, x, 7, 52.0),
        }
        x += 130.0 + 190.0 * f.rng.f32();
    }
}

/// Rows of round trees, and a power line over them.
fn orchards(f: &mut Far) {
    let height = ground(f.shape, f.rng, f.x0, f.x1, 164.0, 78.0, 640.0);
    let t = table(f.rng);
    woods(f.shape, f.rng, f.x0, f.x1, &height, (13.0, 24.0), |x| if fbm(&t, x / 420.0, 2) < 0.52 { 0.85 } else { 0.0 });
    power_line(f, &height, 640.0);
}

fn power_line(f: &mut Far, height: &impl Fn(f32) -> f32, step: f32) {
    let mut last: Option<[Vec2; 2]> = None;
    let mut x = f.x0 + step * f.rng.f32();
    while x < f.x1 {
        let tips = pylon(f.shape, f.rng, v(x, height(x) - 6.0));
        if let (Some(a), Some(b)) = (last, tips) {
            (0..2).for_each(|k| wire(f.shape, a[k], b[k], 22.0));
        }
        last = tips;
        x += step * (1.0 + 0.4 * f.rng.f32());
    }
}

/// Hedges, field gates and lone trees close behind the fight.
fn hedges(f: &mut Far) {
    let height = ground(f.shape, f.rng, f.x0, f.x1, 146.0, 66.0, 520.0);
    let t = table(f.rng);
    woods(f.shape, f.rng, f.x0, f.x1, &height, (9.0, 17.0), |x| if fbm(&t, x / 260.0, 2) < 0.5 { 0.9 } else { 0.0 });
    let mut x = f.x0;
    while x < f.x1 {
        if f.rng.bool() {
            tree(f.shape, f.rng, v(x, height(x) - 4.0), FRAC_PI_2 + 0.1, 40.0, 6.0, 4);
        } else {
            fence(f, &height, x, 6);
        }
        x += 330.0 + 260.0 * f.rng.f32();
    }
}

fn fence(f: &mut Far, height: &impl Fn(f32) -> f32, x: f32, n: usize) {
    let top = |k: usize| v(x + k as f32 * 26.0, height(x + k as f32 * 26.0) + 26.0);
    for k in 0..=n {
        f.shape.line(top(k) - v(0.0, 34.0), top(k) + v(0.0, 3.0), 3.4);
        if k < n {
            f.shape.line(top(k) - v(0.0, 3.0), top(k + 1) - v(0.0, 3.0), 2.4);
            f.shape.line(top(k) - v(0.0, 13.0), top(k + 1) - v(0.0, 13.0), 2.4);
        }
    }
}

/// The cathedral with its two towers, on the hill the town grew round.
fn cathedral_hill(f: &mut Far) {
    let height = mound(f, [240.0, 40.0, 800.0], 84.0, 420.0);
    let (mid, y) = (f.mid, height(f.mid) - 10.0);
    for (x, tall) in [(-62.0, 168.0), (-14.0, 160.0)] {
        turret(f.shape, mid + x, y, 15.0, tall, 96.0);
        f.shape.rect(mid + x - 17.0, y + tall - 48.0, mid + x + 17.0, y + tall - 44.0);
        for side in [-14.0, 14.0] {
            turret(f.shape, mid + x + side, y + tall - 6.0, 2.6, 10.0, 22.0);
        }
        f.windows.rect(mid + x - 3.0, y + tall - 34.0, mid + x + 3.0, y + tall - 12.0);
    }
    // The nave with its buttresses and the small tower on the crossing.
    f.shape.quad(v(mid - 40.0, y), v(mid + 170.0, y), v(mid + 160.0, y + 104.0), v(mid - 40.0, y + 104.0));
    f.shape.quad(v(mid - 44.0, y + 70.0), v(mid + 168.0, y + 70.0), v(mid + 154.0, y + 118.0), v(mid - 30.0, y + 118.0));
    turret(f.shape, mid + 74.0, y + 100.0, 8.0, 34.0, 62.0);
    for k in 0..6 {
        let x = mid + 14.0 + k as f32 * 28.0;
        f.shape.rect(x - 2.6, y, x + 2.6, y + 92.0);
        f.shape.tri(v(x - 4.0, y + 90.0), v(x + 4.0, y + 90.0), v(x, y + 106.0));
        f.windows.rect(x + 11.0, y + 34.0, x + 17.0, y + 62.0);
    }
    disc(f.windows, v(mid - 38.0, y + 92.0), Vec2::splat(7.0));
    let mut x = f.x0;
    while x < f.x1 {
        let (w, h) = (20.0 + 20.0 * f.rng.f32(), 20.0 + 22.0 * f.rng.f32());
        if x + w < mid - 84.0 || x > mid + 176.0 {
            house(f.shape, f.windows, f.rng, v(x, height(x + w * 0.5) - 8.0), w, h);
        }
        x += w + if f.rng.f32() < 0.12 { 30.0 } else { 0.0 };
    }
}

/// Street after street of tall narrow houses, with a steeple here and there.
fn roofs(f: &mut Far, base: f32, wide: (f32, f32), tall: (f32, f32)) {
    let height = ground(f.shape, f.rng, f.x0, f.x1, base, 36.0, 620.0);
    let mut x = f.x0;
    while x < f.x1 {
        let (w, h) = (wide.0 + (wide.1 - wide.0) * f.rng.f32(), tall.0 + (tall.1 - tall.0) * f.rng.f32());
        let y = height(x + w * 0.5) - 8.0;
        match f.rng.usize(..14) {
            0 => {
                turret(f.shape, x + w * 0.5, y, w * 0.3, h * 1.7, h * 1.5);
                f.windows.rect(x + w * 0.5 - 2.4, y + h * 1.4, x + w * 0.5 + 2.4, y + h * 1.56);
            }
            1 => {
                let tops: Vec<Vec2> = jagged(f.rng, x, x + w, y + h, h * 0.6);
                f.shape.profile(&tops, y);
            }
            2 | 3 => {
                // A stepped gable.
                for k in 0..4 {
                    let q = k as f32 / 4.0;
                    f.shape.rect(x + w * 0.5 * q, y, x + w * (1.0 - 0.5 * q), y + h + k as f32 * 9.0);
                }
                panes(f.windows, f.rng, x, x + w, y + 12.0, y + h);
            }
            _ => house(f.shape, f.windows, f.rng, v(x, y), w, h),
        }
        x += w + if f.rng.f32() < 0.1 { 24.0 + 30.0 * f.rng.f32() } else { 0.0 };
    }
}

/// The old wall round the town, with its towers and the roofs behind it.
fn town_wall(f: &mut Far) {
    roofs(f, 158.0, (30.0, 54.0), (50.0, 74.0));
    let height = ground(f.shape, f.rng, f.x0, f.x1, 156.0, 30.0, 900.0);
    let mut x = f.x0;
    while x < f.x1 {
        let (w, y) = (170.0 + 60.0 * f.rng.f32(), height(x) - 10.0);
        if f.rng.f32() < 0.14 {
            // A breach.
            let tops = jagged(f.rng, x, x + w, y + 46.0, 38.0);
            f.shape.profile(&tops, y - 30.0);
        } else {
            f.shape.rect(x, y - 30.0, x + w, y + 58.0);
            battlements(f.shape, x, x + w, y + 58.0, 6.5);
        }
        let r = 21.0 + 6.0 * f.rng.f32();
        turret(f.shape, x, y - 30.0, r, 128.0, if f.rng.bool() { 44.0 } else { 0.0 });
        battlements(f.shape, x - r, x + r, y + 98.0, 6.0);
        if f.rng.bool() {
            f.windows.rect(x - 2.5, y + 66.0, x + 2.5, y + 76.0);
        }
        x += w;
    }
}

/// Garden walls, lamp posts and washing lines close behind the houses of the fight.
fn backyards(f: &mut Far) {
    let height = ground(f.shape, f.rng, f.x0, f.x1, 148.0, 40.0, 700.0);
    let mut x = f.x0;
    while x < f.x1 {
        let y = height(x) - 8.0;
        match f.rng.usize(..4) {
            0 => {
                let w = 120.0 + 100.0 * f.rng.f32();
                f.shape.rect(x, y - 20.0, x + w, y + 34.0);
                for k in 0..3 {
                    turret(f.shape, x + w * k as f32 * 0.5, y - 20.0, 6.0, 62.0, 9.0);
                }
                x += w;
            }
            1 => lamp_post(f, v(x, y), 104.0),
            2 => {
                let (a, b) = (v(x, y + 70.0), v(x + 120.0, y + 66.0));
                f.shape.line(v(x, y), a + Vec2::Y * 6.0, 4.0);
                f.shape.line(v(x + 120.0, y), b + Vec2::Y * 6.0, 4.0);
                wire(f.shape, a, b, 9.0);
                for k in 1..5 {
                    let at = a.lerp(b, k as f32 / 5.0) - Vec2::Y * 7.0;
                    f.shape.rect(at.x - 9.0, at.y - 20.0 - 9.0 * f.rng.f32(), at.x + 9.0, at.y);
                }
                x += 120.0;
            }
            _ => tree(f.shape, f.rng, v(x, y), FRAC_PI_2, 38.0, 6.0, 4),
        }
        x += 170.0 + 220.0 * f.rng.f32();
    }
}

fn lamp_post(f: &mut Far, foot: Vec2, h: f32) {
    f.shape.taper(foot, foot + Vec2::Y * h, 5.0, 2.6);
    f.shape.line(foot + v(-11.0, h - 16.0), foot + v(11.0, h - 16.0), 2.0);
    f.shape.quad(foot + v(-4.0, h), foot + v(4.0, h), foot + v(7.0, h + 14.0), foot + v(-7.0, h + 14.0));
    f.shape.tri(foot + v(-8.0, h + 14.0), foot + v(8.0, h + 14.0), foot + v(0.0, h + 22.0));
    f.windows.rect(foot.x - 2.8, foot.y + h + 2.0, foot.x + 2.8, foot.y + h + 11.0);
}

/// What the guns left of a village: one church tower, a few walls, dead trees.
fn shot_village(f: &mut Far) {
    let height = ground(f.shape, f.rng, f.x0, f.x1, 186.0, 34.0, 380.0);
    let mid = f.mid;
    let mut x = f.x0;
    while x < f.x1 {
        let y = height(x) - 6.0;
        if f.rng.f32() < 0.4 {
            let (w, h) = (34.0 + 50.0 * f.rng.f32(), 26.0 + 46.0 * f.rng.f32());
            let tops = jagged(f.rng, x, x + w, y + h, h * 0.75);
            f.shape.profile(&tops, y);
            if (x - mid).abs() < 1100.0 && f.fires.len() < 3 && f.rng.f32() < 0.3 {
                f.fires.push((v(x + w * 0.5, y + 8.0), v(300.0, 520.0)));
            }
            x += w;
        } else {
            let (lean, len) = ((f.rng.f32() - 0.5) * 0.4, 22.0 + 20.0 * f.rng.f32());
            tree(f.shape, f.rng, v(x, y), FRAC_PI_2 + lean, len, 5.0, 1);
        }
        x += 36.0 + 90.0 * f.rng.f32();
    }
    for off in [-640.0, 700.0] {
        let (x, y) = (mid + off, height(mid + off) - 8.0);
        f.shape.rect(x, y, x + 34.0, y + 116.0);
        let tops = jagged(f.rng, x, x + 34.0, y + 158.0, 44.0);
        f.shape.profile(&tops, y + 100.0);
        let nave = jagged(f.rng, x + 34.0, x + 128.0, y + 62.0, 50.0);
        f.shape.profile(&nave, y);
    }
}

/// Shell-torn flats with the stumps of a wood.
fn stumps(f: &mut Far, base: f32, tall: (f32, f32)) {
    let t = table(f.rng);
    let height = |x: f32| base + 38.0 * fbm(&t, x / 520.0, 3) - 11.0 * (x / 46.0 + 5.0 * fbm(&t, x / 170.0, 2)).sin().max(0.2);
    let pts: Vec<Vec2> = (0..=((f.x1 - f.x0) / 8.0) as i32).map(|i| f.x0 + i as f32 * 8.0).map(|x| v(x, height(x))).collect();
    f.shape.profile(&pts, BOTTOM);
    let mut x = f.x0;
    while x < f.x1 {
        if fbm(&t, x / 480.0 + 30.0, 2) < 0.62 {
            let (foot, h) = (v(x, height(x) - 6.0), tall.0 + (tall.1 - tall.0) * f.rng.f32());
            let top = foot + Vec2::from_angle(FRAC_PI_2 + (f.rng.f32() - 0.5) * 0.4) * h;
            f.shape.taper(foot, top, h * 0.15, h * 0.08);
            f.shape.tri(top - v(h * 0.05, 1.0), top + v(h * 0.05, -1.0), top + v(h * 0.04, h * 0.2));
            if f.rng.bool() {
                let from = foot.lerp(top, 0.6);
                f.shape.taper(from, from + v(h * (f.rng.f32() - 0.5), h * 0.22), h * 0.06, 1.2);
            }
        }
        x += 22.0 + 74.0 * f.rng.f32();
    }
}

/// Wooden crosses and wire in front of the stumps.
fn graves(f: &mut Far) {
    stumps(f, 138.0, (40.0, 84.0));
    let mut x = f.x0;
    while x < f.x1 {
        let y = 146.0;
        if f.rng.bool() {
            for _ in 0..4 + f.rng.usize(..5) {
                let (foot, up) = (v(x, y - 22.0), Vec2::from_angle(FRAC_PI_2 + (f.rng.f32() - 0.5) * 0.24));
                f.shape.line(foot, foot + up * 66.0, 4.0);
                f.shape.line(foot + up * 50.0 - up.perp() * 13.0, foot + up * 50.0 + up.perp() * 13.0, 4.0);
                x += 38.0 + 10.0 * f.rng.f32();
            }
        } else {
            for _ in 0..5 {
                let (a, b) = (v(x, y + 38.0), v(x + 62.0, y + 38.0));
                f.shape.line(v(x - 16.0, y - 14.0), v(x + 12.0, y + 46.0), 3.0);
                f.shape.line(v(x + 16.0, y - 14.0), v(x - 12.0, y + 46.0), 3.0);
                wire(f.shape, a, b, 7.0);
                wire(f.shape, a - Vec2::Y * 18.0, b - Vec2::Y * 14.0, 5.0);
                x += 62.0;
            }
        }
        x += 260.0 + 320.0 * f.rng.f32();
    }
}

/// The television tower over the city.
fn tv_tower(f: &mut Far) {
    let height = ground(f.shape, f.rng, f.x0, f.x1, 236.0, 40.0, 800.0);
    let (mid, y) = (f.mid, height(f.mid) - 8.0);
    f.shape.taper(v(mid, y), v(mid, y + 60.0), 62.0, 20.0);
    f.shape.taper(v(mid, y + 58.0), v(mid, y + 250.0), 20.0, 11.0);
    for (up, w, h) in [(196.0, 46.0, 9.0), (207.0, 58.0, 12.0), (221.0, 40.0, 8.0), (262.0, 22.0, 7.0)] {
        f.shape.quad(v(mid - w * 0.4, y + up - 6.0), v(mid + w * 0.4, y + up - 6.0), v(mid + w * 0.5, y + up), v(mid - w * 0.5, y + up));
        f.shape.rect(mid - w * 0.5, y + up, mid + w * 0.5, y + up + h);
    }
    f.shape.taper(v(mid, y + 248.0), v(mid, y + 300.0), 9.0, 5.0);
    f.shape.line(v(mid, y + 298.0), v(mid, y + 372.0), 2.4);
    for k in 0..8 {
        f.windows.rect(mid - 25.0 + k as f32 * 6.6, y + 210.0, mid - 21.0 + k as f32 * 6.6, y + 214.5);
    }
    for up in [300.0, 370.0] {
        f.windows.rect(mid - 2.2, y + up, mid + 2.2, y + up + 4.0);
    }
    let mut x = f.x0;
    while x < f.x1 {
        let (w, h) = (36.0 + 44.0 * f.rng.f32(), 60.0 + 90.0 * f.rng.f32());
        if x + w < mid - 60.0 || x > mid + 60.0 {
            let y = height(x + w * 0.5) - 8.0;
            f.shape.rect(x, y, x + w, y + h);
            panes(f.windows, f.rng, x, x + w, y + 16.0, y + h);
        }
        x += w + 10.0 + 60.0 * f.rng.f32();
    }
}

/// Rows of the same slab block, some with a corner shot away, and the cranes that built them.
fn estate(f: &mut Far) {
    let height = ground(f.shape, f.rng, f.x0, f.x1, 184.0, 24.0, 700.0);
    let mut hit = Vec::new();
    let mut x = f.x0;
    while x < f.x1 {
        let (w, h) = if f.rng.f32() < 0.3 { (62.0, 232.0) } else { (150.0 + 90.0 * f.rng.f32(), 118.0) };
        for _ in 0..1 + f.rng.usize(..3) {
            let y = height(x + w * 0.5) - 10.0;
            if f.rng.f32() < 0.2 {
                let cut = w * 0.4;
                f.shape.rect(x, y, x + w - cut, y + h);
                let tops = jagged(f.rng, x + w - cut, x + w, y + h * 0.7, h * 0.35);
                f.shape.profile(&tops, y);
                hit.push(v(x + w - cut * 0.5, y + h * 0.4));
                panes(f.windows, f.rng, x, x + w - cut, y + 14.0, y + h);
            } else {
                f.shape.rect(x, y, x + w, y + h);
                panes(f.windows, f.rng, x, x + w, y + 14.0, y + h);
            }
            // Lift houses and aerials on the roof.
            for q in [0.2, 0.7] {
                f.shape.rect(x + w * q, y + h, x + w * q + 15.0, y + h + 12.0);
                f.shape.line(v(x + w * q + 20.0, y + h), v(x + w * q + 20.0, y + h + 24.0), 1.4);
            }
            x += w + 26.0;
        }
        if f.rng.f32() < 0.35 {
            let y = height(x + 20.0) - 6.0;
            crane(f.shape, f.rng, x + 20.0, y);
            x += 40.0;
        }
        x += 40.0 + 130.0 * f.rng.f32();
    }
    let mid = f.mid;
    hit.retain(|p| (p.x - mid).abs() < 1300.0);
    f.fires.extend(hit.into_iter().take(2).map(|p| (p, v(300.0, 520.0))));
}

fn chimney(shape: &mut Shape, x: f32, y: f32, w: f32, h: f32) {
    shape.taper(Vec2::new(x, y), Vec2::new(x, y + h), w, w * 0.66);
    shape.rect(x - w * 0.43, y + h - 9.0, x + w * 0.43, y + h - 3.0);
}

/// Garages, a heating plant with striped stacks, and the power line that feeds the estate.
fn works_edge(f: &mut Far) {
    let height = ground(f.shape, f.rng, f.x0, f.x1, 164.0, 34.0, 800.0);
    let mut x = f.x0;
    while x < f.x1 {
        let y = height(x + 60.0) - 8.0;
        if f.rng.f32() < 0.3 {
            f.shape.rect(x, y, x + 150.0, y + 66.0);
            f.shape.rect(x + 40.0, y, x + 110.0, y + 96.0);
            for (dx, h) in [(24.0, 230.0), (62.0, 266.0), (128.0, 214.0)] {
                chimney(f.shape, x + dx, y, 17.0, h);
            }
            panes(f.windows, f.rng, x, x + 150.0, y + 14.0, y + 62.0);
            x += 150.0;
        } else {
            let n = 4 + f.rng.usize(..6);
            for k in 0..n {
                let gx = x + k as f32 * 30.0;
                f.shape.rect(gx, y, gx + 29.0, y + 27.0 + 3.0 * (k % 2) as f32);
            }
            x += n as f32 * 30.0;
        }
        x += 80.0 + 220.0 * f.rng.f32();
    }
    power_line(f, &height, 520.0);
}

/// Bent street lamps, a bus shelter, goal posts and swings close behind the blocks.
fn street_lamps(f: &mut Far) {
    let height = ground(f.shape, f.rng, f.x0, f.x1, 146.0, 28.0, 800.0);
    let mut x = f.x0;
    while x < f.x1 {
        let y = height(x) - 8.0;
        match f.rng.usize(..5) {
            0 => {
                f.shape.rect(x, y + 58.0, x + 92.0, y + 63.0);
                for dx in [3.0, 88.0] {
                    f.shape.line(v(x + dx, y), v(x + dx, y + 60.0), 3.4);
                }
                f.shape.rect(x + 14.0, y + 14.0, x + 70.0, y + 19.0);
                x += 92.0;
            }
            1 => {
                f.shape.line(v(x, y), v(x, y + 48.0), 4.0);
                f.shape.line(v(x + 110.0, y), v(x + 110.0, y + 48.0), 4.0);
                f.shape.line(v(x - 2.0, y + 48.0), v(x + 112.0, y + 48.0), 4.0);
                x += 110.0;
            }
            2 => {
                f.shape.line(v(x, y), v(x + 16.0, y + 66.0), 3.4);
                f.shape.line(v(x + 32.0, y), v(x + 16.0, y + 66.0), 3.4);
                f.shape.line(v(x + 86.0, y), v(x + 102.0, y + 66.0), 3.4);
                f.shape.line(v(x + 118.0, y), v(x + 102.0, y + 66.0), 3.4);
                f.shape.line(v(x + 16.0, y + 66.0), v(x + 102.0, y + 66.0), 3.4);
                for dx in [40.0, 70.0] {
                    f.shape.line(v(x + dx, y + 66.0), v(x + dx + 5.0, y + 18.0), 1.4);
                    f.shape.line(v(x + dx + 12.0, y + 66.0), v(x + dx + 17.0, y + 18.0), 1.4);
                    f.shape.rect(x + dx + 3.0, y + 15.0, x + dx + 19.0, y + 18.0);
                }
                x += 118.0;
            }
            _ => {
                let top = v(x, y + 150.0);
                f.shape.taper(v(x, y), top, 6.0, 3.6);
                f.shape.line(top, top + v(34.0, 10.0), 3.0);
                f.shape.rect(x + 28.0, y + 156.0, x + 52.0, y + 162.0);
                if f.rng.bool() {
                    f.windows.rect(x + 32.0, y + 153.5, x + 49.0, y + 156.5);
                }
            }
        }
        x += 190.0 + 230.0 * f.rng.f32();
    }
}

/// A chapel on a rock over the village.
fn chapel_rock(f: &mut Far) {
    let height = mound(f, [246.0, 96.0, 520.0], 150.0, 190.0);
    let (mid, y) = (f.mid, height(f.mid) - 10.0);
    church(f.shape, f.windows, v(mid - 40.0, y), 0.8);
    let mut x = f.x0;
    while x < f.x1 {
        if (x - mid).abs() > 100.0 && f.rng.f32() < 0.8 {
            let h = 15.0 + 16.0 * f.rng.f32();
            pine(f.shape, f.rng, v(x, height(x) - 3.0), h);
        }
        x += 7.0 + 12.0 * f.rng.f32();
    }
}

/// Log houses with light in the windows, among firs.
fn huts(f: &mut Far) {
    ridge(f.shape, f.rng, f.x0, f.x1, 200.0, 100.0, 600.0, Some((22.0, 40.0, 0.5)));
    let height = ground(f.shape, f.rng, f.x0, f.x1, 186.0, 44.0, 560.0);
    let mut x = f.x0;
    while x < f.x1 {
        for _ in 0..2 + f.rng.usize(..5) {
            let (w, h) = (32.0 + 22.0 * f.rng.f32(), 14.0 + 8.0 * f.rng.f32());
            let y = height(x + w * 0.5) - 5.0;
            f.shape.rect(x, y, x + w, y + h);
            // Steep roofs that let the snow slide off.
            f.shape.tri(v(x - 7.0, y + h - 3.0), v(x + w + 7.0, y + h - 3.0), v(x + w * 0.5, y + h + w * 0.62));
            f.shape.rect(x + w * 0.66, y + h, x + w * 0.66 + 5.0, y + h + w * 0.5);
            for q in [0.25, 0.62] {
                if f.rng.f32() < 0.6 {
                    f.windows.rect(x + w * q, y + 6.0, x + w * q + 5.0, y + 12.0);
                }
            }
            x += w + 16.0 + 26.0 * f.rng.f32();
        }
        for _ in 0..2 + f.rng.usize(..6) {
            let h = 34.0 + 34.0 * f.rng.f32();
            pine(f.shape, f.rng, v(x, height(x) - 4.0), h);
            x += h * 0.45;
        }
        x += 60.0 + 200.0 * f.rng.f32();
    }
}

