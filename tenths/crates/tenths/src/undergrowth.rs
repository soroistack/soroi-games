//! What grows and lies between the trees: grass, flowers, ferns, bushes, stones and old wood. Each square of the land
//! has its own luck, so nothing jumps while a track grows.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use fastrand::Rng;
use tenths_sim::ground::{Kind, Land};
use tenths_sim::track::Track;

use crate::noise::{fbm2, rows, smoothstep};
use crate::river::Rivers;
use crate::scenery::lump;
use crate::shape::{Shape, Skin, on, rgb};
use crate::terrain::Net;

const TAU: f32 = std::f32::consts::TAU;

#[derive(Default)]
pub struct Undergrowth {
    /// Grass and small flowers.
    pub grass: Shape,
    /// Ferns, bushes and tall flowers.
    pub near: Shape,
    /// Stones, logs and everything that is there at any distance.
    pub stones: Shape,
}

/// Squares that are worked on together.
const PATCH: f32 = 24.0;
/// How far from the road things grow.
const REACH: f32 = if cfg!(target_arch = "wasm32") { 36.0 } else { 54.0 };
const MEADOW: f32 = if cfg!(target_arch = "wasm32") { 14.0 } else { 26.0 };

/// The land and what already stands on it.
struct Site<'a> {
    track: &'a Track,
    rivers: &'a Rivers,
    /// The land as it is drawn, so nothing floats over it.
    net: &'a Net<'a>,
    /// Place, radius and kind, by patch.
    things: HashMap<(i32, i32), Vec<(Vec2, f32, Kind)>>,
}

/// A place where something may grow.
struct Spot {
    foot: Vec3,
    away: f32,
    /// How steep the land is there.
    level: f32,
    /// How near the next tree is, from 0 to 1.
    shade: f32,
}

impl Site<'_> {
    fn high(&self, p: Vec2) -> f32 {
        self.net.high(p)
    }

    fn spot(&self, p: Vec2, room: f32, size: f32, least: f32) -> Option<Spot> {
        let ground = &self.track.ground;
        let away = ground.away(p.x as f64, p.y as f64) as f32;
        let level = ground.normal(p.x as f64, p.y as f64).y as f32;
        let high = self.high(p);
        // The dirt beside the road is bare, with an uneven edge.
        let bare = if matches!(ground.land, Land::City | Land::Port | Land::Metro) { 0.0 } else { 5.5 + 8.0 * fbm2(p / 9.0, 2) };
        if !(room.max(bare)..REACH).contains(&away) || ground.short(p.x as f64, p.y as f64) || level < least || self.rivers.wet(p.x, p.y) > 0.4 || high < if ground.land.sea() { 0.7 } else { 0.35 } {
            return None;
        }
        let start = self.track.start.pos.as_vec3();
        // The grandstand is there.
        if size > 0.5 && start.xz().distance(p) < 38.0 {
            return None;
        }
        let mut shade = 0.0f32;
        let patch = (p / PATCH).floor().as_ivec2();
        for (x, z) in (-1..2).flat_map(|x| (-1..2).map(move |z| (x, z))) {
            for (at, radius, kind) in self.things.get(&(patch.x + x, patch.y + z)).into_iter().flatten() {
                let far = at.distance(p);
                if far < radius + size {
                    return None;
                }
                if *kind == Kind::Tree {
                    shade = shade.max(1.0 - far / 6.0);
                }
            }
        }
        Some(Spot { foot: Vec3::new(p.x, high, p.y), away, level, shade })
    }
}

/// A blade with a bend in it, seen from both sides.
fn blade(shape: &mut Shape, root: Vec3, lean: Vec3, high: f32, wide: f32, color: LinearRgba) {
    let side = lean.cross(Vec3::Y).normalize_or(Vec3::X) * wide;
    let (mid, tip) = (root + lean * 0.35 + Vec3::Y * high * 0.62, root + lean + Vec3::Y * high);
    let n = (Vec3::Y + lean * 0.5).normalize_or(Vec3::Y);
    let at = shape.count();
    for (p, u) in [(root - side, 0.0), (root + side, 0.0), (mid + side * 0.8, 0.5), (mid - side * 0.8, 0.5), (tip, 1.0)] {
        shape.vertex(p, n, color, Vec2::new(u, 0.0));
    }
    shape.face([at, at + 1, at + 2, at + 3]);
    shape.face([at + 1, at, at + 3, at + 2]);
    shape.face([at + 3, at + 2, at + 4, at + 4]);
    shape.face([at + 2, at + 3, at + 4, at + 4]);
}

fn around(dice: &mut Rng) -> Vec3 {
    let a = dice.f32() * TAU;
    Vec3::new(a.cos(), 0.0, a.sin())
}

fn grassy(color: LinearRgba, light: f32) -> LinearRgba {
    on(color * light, Skin::Grass)
}

fn tuft(shape: &mut Shape, dice: &mut Rng, foot: Vec3, high: f32, count: usize, tone: LinearRgba) {
    for _ in 0..count {
        let out = around(dice);
        let root = foot + out * dice.f32() * 0.24 - Vec3::Y * 0.04;
        let high = high * (0.62 + dice.f32() * 0.55);
        blade(shape, root, out * high * (0.12 + dice.f32() * 0.50), high, 0.020 + high * 0.016, grassy(tone, 0.78 + dice.f32() * 0.44));
    }
}

/// Long stems with something on their ends: seeds, reed heads, lavender.
fn stems(shape: &mut Shape, dice: &mut Rng, foot: Vec3, high: f32, (count, head, thick): (usize, f32, f32), (stem, top): (LinearRgba, LinearRgba)) {
    for _ in 0..count {
        let out = around(dice);
        let high = high * (0.75 + dice.f32() * 0.4);
        let lean = out * high * 0.18 * dice.f32();
        let root = foot + out * dice.f32() * 0.30 - Vec3::Y * 0.04;
        blade(shape, root, lean, high, 0.012, grassy(stem, 0.9));
        let end = root + lean + Vec3::Y * high;
        let side = Vec3::new(-out.z, 0.0, out.x) * thick;
        cross(shape, end - Vec3::Y * head, end, side, grassy(top, 0.8 + dice.f32() * 0.4));
    }
}

/// Two upright sheets through each other, seen from all sides.
fn cross(shape: &mut Shape, low: Vec3, high: Vec3, side: Vec3, color: LinearRgba) {
    for side in [side, Vec3::new(-side.z, side.y, side.x)] {
        let mid = low.lerp(high, 0.45);
        let q = [low, mid + side, high, mid - side];
        shape.smooth_quad(q, [Vec3::Y; 4], [Vec2::X; 4], color);
        shape.smooth_quad([q[3], q[2], q[1], q[0]], [Vec3::Y; 4], [Vec2::X; 4], color);
    }
}

/// Open flowers on stems. `petals` is how many corners a head has.
fn flowers(shape: &mut Shape, dice: &mut Rng, foot: Vec3, high: f32, (count, size, petals): (usize, f32, usize), color: LinearRgba, heart: LinearRgba) {
    for _ in 0..count {
        let out = around(dice);
        let high = high * (0.70 + dice.f32() * 0.5);
        let lean = out * high * 0.25 * dice.f32();
        let root = foot + out * dice.f32() * 0.42 - Vec3::Y * 0.03;
        blade(shape, root, lean, high, 0.010, grassy(LinearRgba::rgb(0.07, 0.13, 0.03), 1.0));
        let head = root + lean + Vec3::Y * high;
        let up = (Vec3::Y + out * 0.5 * dice.f32()).normalize();
        let (a, b) = up.any_orthonormal_pair();
        let size = size * (0.8 + dice.f32() * 0.4);
        let light = 0.65 + dice.f32() * 0.35;
        let turn = dice.f32() * TAU;
        let rim = |k: usize| {
            let t = turn + k as f32 / petals as f32 * TAU;
            head + (a * t.cos() + b * t.sin()) * size + up * size * 0.45
        };
        for k in 0..petals {
            let (p, q) = (rim(k), rim(k + 1));
            shape.smooth_quad([head, p, q, head], [up; 4], [Vec2::X; 4], grassy(color, light));
            shape.smooth_quad([head, q, p, head], [up; 4], [Vec2::X; 4], grassy(color, light * 0.7));
        }
        let (a, b, up) = (a * size * 0.3, b * size * 0.3, up * size * 0.30);
        shape.smooth_quad([head - a + up, head - b + up, head + a + up, head + b + up], [Vec3::Y; 4], [Vec2::X; 4], grassy(heart, 1.0));
    }
}

/// Fronds that rise from one point and bend over, each with narrow sides.
fn fern(shape: &mut Shape, dice: &mut Rng, foot: Vec3, size: f32, count: usize, color: LinearRgba) {
    let start = dice.f32() * TAU;
    for i in 0..count {
        let a = start + (i as f32 + dice.f32() * 0.5) / count as f32 * TAU;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::Y.cross(out);
        let long = size * (0.75 + dice.f32() * 0.5);
        let at = |t: f32| foot + out * long * t + Vec3::Y * long * (1.25 * t - 1.05 * t * t);
        let light = 0.75 + dice.f32() * 0.4;
        for k in 0..7 {
            let t = 0.12 + k as f32 / 7.0 * 0.86;
            let p = at(t);
            let wide = long * 0.24 * (1.05 - t) * (0.55 + (t * 9.0).min(1.0) * 0.45);
            let ahead = at(t + 0.09) - p;
            for s in [-1.0f32, 1.0] {
                let tip = p + side * s * wide + ahead * 0.9 - Vec3::Y * wide * 0.25;
                let q = [p - ahead * 0.35, p + ahead * 0.55, tip, tip];
                let u = 0.25 + t * 0.7;
                let n = (Vec3::Y + side * s * 0.25 + out * 0.2).normalize();
                let uv = [Vec2::new(u, 0.0); 4];
                shape.smooth_quad(q, [n; 4], uv, grassy(color, light));
                shape.smooth_quad([q[1], q[0], tip, tip], [n; 4], uv, grassy(color, light * 0.8));
            }
        }
    }
}

/// A round bush: a dark middle with leaves all over it, and berries when it has a second colour.
fn bush(shape: &mut Shape, dice: &mut Rng, foot: Vec3, size: Vec3, leaf: LinearRgba, berry: Option<LinearRgba>) {
    let middle = foot + Vec3::Y * size.y * 0.75;
    lump(shape, middle, size * 0.82, dice.f32() * 90.0, 0.8, (7, 4), on(leaf * 0.55, Skin::Leaf));
    let count = 26 + (size.x * 26.0) as usize;
    for i in 0..count {
        let y = 1.0 - 1.45 * (i as f32 + 0.5) / count as f32;
        let a = i as f32 * 2.399_963 + dice.f32() * 0.5;
        let out = Vec3::new((1.0 - y * y).sqrt() * a.cos(), y, (1.0 - y * y).sqrt() * a.sin());
        let p = middle + out * size * (0.74 + dice.f32() * 0.30);
        let way = (out + around(dice) * 0.6 + Vec3::Y * 0.35).normalize();
        let side = way.cross(out + Vec3::new(0.1, 0.2, 0.3)).normalize_or(Vec3::X) * 0.075;
        let long = way * (0.17 + dice.f32() * 0.10);
        let color = match berry {
            Some(berry) if dice.f32() < 0.22 => grassy(berry, 0.9),
            _ => grassy(leaf, 0.70 + 0.35 * y.max(0.0) + dice.f32() * 0.35),
        };
        let q = [p, p + long * 0.5 + side, p + long, p + long * 0.5 - side];
        let n = (out + Vec3::Y * 0.6).normalize();
        let uv = [Vec2::new(0.45, 0.0), Vec2::new(0.6, 0.0), Vec2::new(0.75, 0.0), Vec2::new(0.6, 0.0)];
        shape.smooth_quad(q, [n; 4], uv, color);
        shape.smooth_quad([q[3], q[2], q[1], q[0]], [n; 4], uv, color);
    }
}

/// Fallen leaves on the ground.
fn leaves(shape: &mut Shape, dice: &mut Rng, site: &Site, middle: Vec2, count: usize) {
    let colors = [rgb(0.72, 0.30, 0.10), rgb(0.80, 0.55, 0.16), rgb(0.55, 0.16, 0.10), rgb(0.62, 0.42, 0.18)];
    for _ in 0..count {
        let out = around(dice);
        let p = middle + out.xz() * dice.f32().sqrt() * 2.4;
        let foot = Vec3::new(p.x, site.high(p) + 0.02 + dice.f32() * 0.03, p.y);
        let (long, wide) = (out * (0.07 + dice.f32() * 0.05), Vec3::new(-out.z, 0.0, out.x) * 0.05);
        let lift = Vec3::Y * dice.f32() * 0.05;
        let color = on(colors[dice.usize(0..4)] * (0.6 + dice.f32() * 0.5), Skin::Leaf);
        // From the right side, so they look up.
        shape.smooth_quad([foot - long, foot + wide + lift, foot + long, foot - wide + lift], [Vec3::Y; 4], [Vec2::ZERO; 4], color);
    }
}

fn stone(shape: &mut Shape, dice: &mut Rng, foot: Vec3, size: f32) {
    let parts = if size > 0.45 { (8, 5) } else { (5, 3) };
    let look = Vec3::new(size, size * (0.55 + dice.f32() * 0.35), size * (0.65 + dice.f32() * 0.35));
    lump(shape, foot + Vec3::Y * size * 0.15, look, dice.f32() * 90.0, 1.0, parts, on(LinearRgba::BLACK, Skin::Land));
}

/// A big stone with small ones around it.
fn stones(shape: &mut Shape, dice: &mut Rng, site: &Site, foot: Vec3, size: f32) {
    stone(shape, dice, foot, size);
    for _ in 0..3 + dice.usize(0..4) {
        let p = foot.xz() + around(dice).xz() * size * (1.1 + dice.f32() * 1.5);
        let little = size * (0.14 + dice.f32() * 0.26);
        stone(shape, dice, Vec3::new(p.x, site.high(p), p.y), little);
    }
}

fn wood(tone: f32) -> LinearRgba {
    on(LinearRgba::rgb(0.135 * tone, 0.098 * tone, 0.068 * tone), Skin::Concrete)
}

/// A trunk that fell long ago, with a broken end and what is left of a branch.
fn log(shape: &mut Shape, dice: &mut Rng, site: &Site, foot: Vec3, (long, thick): (f32, f32), color: LinearRgba) {
    let way = around(dice);
    let end = |s: f32| {
        let p = foot.xz() + way.xz() * long * 0.5 * s;
        Vec3::new(p.x, site.high(p) + thick * 0.7, p.y)
    };
    let (a, b) = (end(-1.0), end(1.0));
    let pale = on(LinearRgba::rgb(0.30, 0.22, 0.14), Skin::Concrete);
    shape.lathe(a, b, &[(0.0, 0.0), (0.0, thick * 0.96), (0.02, thick * 1.08), (0.5, thick * 0.94), (0.98, thick * 0.80), (1.0, 0.0)], 8, |k| if k == 0 { pale } else { color });
    let root = a.lerp(b, 0.62);
    let out = (Vec3::Y * 0.9 + Vec3::new(-way.z, 0.0, way.x) * 0.7).normalize();
    shape.lathe(root, root + out * (0.5 + dice.f32() * 0.5), &[(0.0, thick * 0.32), (1.0, thick * 0.14)], 5, |_| color);
}

fn stump(shape: &mut Shape, dice: &mut Rng, foot: Vec3, color: LinearRgba) {
    let (wide, high) = (0.24 + dice.f32() * 0.14, 0.30 + dice.f32() * 0.35);
    let pale = on(LinearRgba::rgb(0.34, 0.25, 0.16), Skin::Concrete);
    shape.lathe(foot - Vec3::Y * 0.15, foot + Vec3::Y * high, &[(0.0, wide * 1.7), (0.35, wide * 1.12), (1.0, wide), (1.0, wide), (1.0, 0.0)], 9, |k| if k > 2 { pale } else { color });
}

fn mushrooms(shape: &mut Shape, dice: &mut Rng, foot: Vec3) {
    let cap = on([LinearRgba::rgb(0.48, 0.055, 0.025), LinearRgba::rgb(0.26, 0.13, 0.055), LinearRgba::rgb(0.50, 0.29, 0.09)][dice.usize(0..3)], Skin::Painted);
    let pale = on(LinearRgba::rgb(0.58, 0.52, 0.42), Skin::Concrete);
    for _ in 0..2 + dice.usize(0..4) {
        let at = foot + around(dice) * dice.f32() * 0.35;
        let high = 0.09 + dice.f32() * 0.12;
        shape.lathe(at - Vec3::Y * 0.03, at + Vec3::Y * high * 1.35, &[(0.0, 0.022), (0.66, 0.018), (0.66, high * 0.55), (0.86, high * 0.40), (1.0, 0.0)], 7, |k| if k < 2 { pale } else { cap });
    }
}

/// Flat round leaves that stand on each other, with thorns too small to see.
fn prickly_pear(shape: &mut Shape, dice: &mut Rng, foot: Vec3) {
    let green = on(LinearRgba::rgb(0.105, 0.170, 0.070), Skin::Leaf);
    let mut ends = vec![(foot, 0.0f32)];
    for step in 0..7 {
        let (root, lean) = ends[dice.usize(0..ends.len())];
        let lean = lean + (dice.f32() - 0.5) * 1.5;
        let size = 0.24 - step as f32 * 0.012;
        let way = around(dice);
        let up = (Vec3::Y + way * lean * 0.6).normalize();
        let middle = root + up * size * 0.85;
        // Thin along x or z.
        let look = if step % 2 == 0 { Vec3::new(size * 0.85, size, size * 0.26) } else { Vec3::new(size * 0.26, size, size * 0.85) };
        lump(shape, middle, look, 4.0, 0.15, (7, 4), green);
        let top = middle + up * size * 0.85;
        if step > 2 {
            lump(shape, top, Vec3::splat(0.045), 1.0, 0.1, (4, 3), on(LinearRgba::rgb(0.55, 0.05, 0.10), Skin::Leaf));
        }
        ends.push((top, lean));
    }
}

fn barrel(shape: &mut Shape, dice: &mut Rng, foot: Vec3) {
    let size = 0.26 + dice.f32() * 0.22;
    let green = on(LinearRgba::rgb(0.095, 0.140, 0.055), Skin::Leaf);
    let bloom = on(LinearRgba::rgb(0.72, 0.30, 0.06), Skin::Leaf);
    shape.lathe(foot - Vec3::Y * 0.1, foot + Vec3::Y * size * 1.9, &[(0.0, size * 0.7), (0.4, size), (0.75, size * 0.85), (0.93, size * 0.45), (1.0, 0.0)], 11, |k| if k > 2 { bloom } else { green });
}

/// Clipped hedges around a bed of tulips.
fn bed(shape: &mut Shape, near: &mut Shape, dice: &mut Rng, foot: Vec3) {
    let turn = Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(dice.f32() * TAU));
    let hedge = on(LinearRgba::rgb(0.045, 0.092, 0.024), Skin::Leaf);
    let (long, deep) = (4.4f32, 2.2f32);
    for (x, z, w, d) in [(0.0, deep / 2.0, long, 0.4), (0.0, -deep / 2.0, long, 0.4), (long / 2.0, 0.0, 0.4, deep), (-long / 2.0, 0.0, 0.4, deep)] {
        shape.cuboid(turn * Transform::from_xyz(x, 0.15, z), Vec3::new(w, 0.75, d), hedge);
    }
    shape.cuboid(turn * Transform::from_xyz(0.0, -0.1, 0.0), Vec3::new(long, 0.4, deep), on(LinearRgba::rgb(0.050, 0.034, 0.022), Skin::Concrete));
    let colors = [LinearRgba::rgb(0.72, 0.035, 0.030), LinearRgba::rgb(0.80, 0.48, 0.030), LinearRgba::rgb(0.70, 0.19, 0.30), LinearRgba::rgb(0.78, 0.74, 0.64)];
    let first = dice.usize(0..4);
    for row in 0..4 {
        let color = colors[(first + row / 2) % 4];
        for i in 0..13 {
            let p = turn * Vec3::new((i as f32 - 6.0) * 0.29 + dice.f32() * 0.08, 0.08, (row as f32 - 1.5) * 0.42);
            let lean = around(dice) * 0.05;
            let high = 0.34 + dice.f32() * 0.12;
            blade(near, p, lean, high, 0.016, grassy(LinearRgba::rgb(0.06, 0.13, 0.04), 1.0));
            cross(near, p + lean + Vec3::Y * (high - 0.04), p + lean + Vec3::Y * (high + 0.12), Vec3::X * 0.055, grassy(color, 0.75));
        }
    }
}

/// How a land is covered: the tones of its grass, how high it stands, how many blades a tuft has and how thick it grows.
struct Turf {
    tones: [LinearRgba; 3],
    high: f32,
    blades: usize,
    cover: f32,
}

fn turf(land: Land) -> Option<Turf> {
    let c = LinearRgba::rgb;
    Some(match land {
        Land::Coast => Turf { tones: [c(0.115, 0.165, 0.040), c(0.235, 0.215, 0.080), c(0.070, 0.125, 0.030)], high: 0.52, blades: 6, cover: 0.62 },
        Land::Alps => Turf { tones: [c(0.080, 0.165, 0.030), c(0.150, 0.200, 0.048), c(0.055, 0.115, 0.028)], high: 0.30, blades: 6, cover: 0.68 },
        Land::Autumn => Turf { tones: [c(0.260, 0.190, 0.055), c(0.360, 0.250, 0.090), c(0.120, 0.130, 0.034)], high: 0.50, blades: 6, cover: 0.62 },
        Land::Lagoon => Turf { tones: [c(0.080, 0.190, 0.030), c(0.190, 0.230, 0.065), c(0.050, 0.130, 0.028)], high: 0.48, blades: 6, cover: 0.55 },
        Land::Canyon | Land::Gorge => Turf { tones: [c(0.420, 0.300, 0.130), c(0.330, 0.250, 0.100), c(0.210, 0.200, 0.085)], high: 0.44, blades: 8, cover: 0.26 },
        Land::Winter => Turf { tones: [c(0.300, 0.240, 0.140), c(0.240, 0.190, 0.115), c(0.360, 0.310, 0.210)], high: 0.42, blades: 5, cover: 0.22 },
        Land::Volcano => Turf { tones: [c(0.110, 0.092, 0.070), c(0.070, 0.056, 0.048), c(0.150, 0.110, 0.060)], high: 0.34, blades: 6, cover: 0.13 },
        Land::Port => Turf { tones: [c(0.130, 0.150, 0.050), c(0.210, 0.190, 0.085), c(0.090, 0.120, 0.040)], high: 0.32, blades: 6, cover: 0.10 },
        Land::Blossom => Turf { tones: [c(0.085, 0.170, 0.034), c(0.175, 0.215, 0.056), c(0.055, 0.120, 0.028)], high: 0.40, blades: 6, cover: 0.64 },
        Land::Timber => Turf { tones: [c(0.062, 0.140, 0.028), c(0.130, 0.165, 0.044), c(0.045, 0.095, 0.024)], high: 0.42, blades: 6, cover: 0.60 },
        Land::Airfield => Turf { tones: [c(0.095, 0.165, 0.036), c(0.200, 0.205, 0.070), c(0.065, 0.120, 0.028)], high: 0.26, blades: 6, cover: 0.55 },
        Land::Summit => Turf { tones: [c(0.190, 0.175, 0.066), c(0.290, 0.235, 0.105), c(0.095, 0.125, 0.036)], high: 0.30, blades: 6, cover: 0.34 },
        Land::City | Land::Metro | Land::Salt => return None,
    })
}

/// The meadow beside the road: thick near it, thinner further out, with spots of flowers.
fn meadow(out: &mut Undergrowth, site: &Site, from: Vec2) {
    const CELL: f32 = 2.0;
    let land = site.track.ground.land;
    let Some(turf) = turf(land) else { return };
    let c = LinearRgba::rgb;
    let count = (PATCH / CELL) as i32;
    for i in 0..count * count {
        let corner = from + Vec2::new((i % count) as f32, (i / count) as f32) * CELL;
        let mut dice = site.dice(corner, 1);
        let p = corner + Vec2::new(dice.f32(), dice.f32()) * CELL;
        let luck = dice.f32();
        if luck > turf.cover {
            continue;
        }
        let Some(spot) = site.spot(p, 1.4, 0.1, 0.78) else { continue };
        // Only the first metres are seen from the car.
        if spot.away > MEADOW || luck > turf.cover * (1.15 - spot.away / 34.0) {
            continue;
        }
        let thick = fbm2(p / 14.0 + 3.0, 3);
        if thick < 0.40 {
            continue;
        }
        let wide = fbm2(p / 47.0 + 11.0, 2);
        let tone = turf.tones[0].mix(&turf.tones[1], smoothstep(0.38, 0.62, wide)).mix(&turf.tones[2], smoothstep(0.55, 0.70, thick) * 0.7 + spot.shade * 0.3);
        let high = turf.high * (0.60 + (thick - 0.4) * 2.4 + dice.f32() * 0.35).min(1.6) * (0.55 + 0.45 * smoothstep(1.4, 5.0, spot.away));
        let first = out.grass.count();
        let own = dice.u32(0..16);
        tuft(&mut out.grass, &mut dice, spot.foot, high, turf.blades, tone);
        // One sort of flower in each part of the meadow.
        let sort = (fbm2(p / 31.0 + 29.0, 2) * 23.0) as usize;
        let bloom = fbm2(p / 9.0 + 41.0, 2);
        let (foot, grass) = (spot.foot, &mut out.grass);
        let white = c(0.80, 0.80, 0.74);
        let yellow = c(0.78, 0.48, 0.03);
        if bloom < 0.52 {
            if land == Land::Coast && dice.f32() < 0.35 {
                stems(grass, &mut dice, foot, 0.85, (2, 0.20, 0.022), (turf.tones[1], c(0.42, 0.32, 0.16)));
            }
            grass.root(first, foot.y, own, false);
            continue;
        }
        match (land, sort % 4) {
            (Land::Coast, 0) => flowers(grass, &mut dice, foot, 0.50, (4, 0.075, 5), c(0.76, 0.045, 0.018), c(0.02, 0.02, 0.02)),
            (Land::Coast, 1) => flowers(grass, &mut dice, foot, 0.48, (4, 0.050, 5), c(0.09, 0.14, 0.66), c(0.18, 0.10, 0.42)),
            (Land::Coast | Land::Alps | Land::Timber | Land::Airfield, 2) => flowers(grass, &mut dice, foot, 0.36, (5, 0.052, 6), white, yellow),
            (Land::Coast, _) => stems(grass, &mut dice, foot, 0.46, (6, 0.20, 0.026), (turf.tones[0], c(0.30, 0.13, 0.52))),
            (Land::Blossom, 0 | 1) => flowers(grass, &mut dice, foot, 0.32, (4, 0.052, 5), c(0.80, 0.34, 0.46), yellow),
            (Land::Alps | Land::Summit, 0) => flowers(grass, &mut dice, foot, 0.20, (5, 0.050, 5), c(0.045, 0.085, 0.62), white),
            (Land::Alps, 1) => flowers(grass, &mut dice, foot, 0.32, (5, 0.050, 5), yellow, c(0.55, 0.30, 0.02)),
            (Land::Alps, _) => stems(grass, &mut dice, foot, 0.48, (3, 0.24, 0.034), (turf.tones[0], c(0.58, 0.10, 0.32))),
            (Land::Autumn, 0 | 1) => stems(grass, &mut dice, foot, 0.70, (4, 0.16, 0.024), (turf.tones[1], c(0.40, 0.22, 0.10))),
            (Land::Autumn, 2) => flowers(grass, &mut dice, foot, 0.34, (3, 0.045, 5), c(0.44, 0.20, 0.52), yellow),
            (Land::Lagoon, 0 | 1) => flowers(grass, &mut dice, foot, 0.42, (3, 0.085, 5), c(0.78, 0.05, 0.12), yellow),
            (Land::Lagoon, 2) => flowers(grass, &mut dice, foot, 0.30, (4, 0.060, 5), white, yellow),
            (Land::Canyon | Land::Gorge, 0) => flowers(grass, &mut dice, foot, 0.28, (4, 0.055, 5), yellow, c(0.40, 0.16, 0.02)),
            (Land::Port, 0) => flowers(grass, &mut dice, foot, 0.28, (3, 0.040, 5), yellow, yellow),
            _ => {}
        }
        out.grass.root(first, foot.y, own, false);
    }
}

/// Bushes, ferns and stones, one thing for each larger square.
fn wild(out: &mut Undergrowth, site: &Site, from: Vec2) {
    const CELL: f32 = 4.0;
    let land = site.track.ground.land;
    let count = (PATCH / CELL) as i32;
    let c = LinearRgba::rgb;
    for i in 0..count * count {
        let corner = from + Vec2::new((i % count) as f32, (i / count) as f32) * CELL;
        let mut dice = site.dice(corner, 2);
        let p = corner + Vec2::new(dice.f32(), dice.f32()) * CELL;
        let luck = dice.f32();
        let Some(spot) = site.spot(p, 2.6, 0.7, 0.72) else { continue };
        let foot = spot.foot;
        // Whatever could stop a car stays well away from the road, because it does not.
        let hard = spot.away > 14.0;
        let patch = fbm2(p / 21.0 + 7.0, 2);
        let shady = spot.shade > 0.05;
        let (first, own) = (out.near.count(), dice.u32(0..16));
        let (near, solid) = (&mut out.near, &mut out.stones);
        let dice = &mut dice;
        let (pebble, big) = (0.10 + dice.f32() * 0.14, dice.f32());
        match land {
            Land::Coast => match luck {
                l if foot.y < 2.2 && l < 0.55 => stems(near, dice, foot, 1.6, (9, 0.22, 0.034), (c(0.150, 0.190, 0.070), c(0.140, 0.075, 0.035))),
                l if l < 0.10 && patch > 0.46 => bush(near, dice, foot, Vec3::new(0.55, 0.26, 0.55), c(0.17, 0.10, 0.17), Some(c(0.46, 0.17, 0.44))),
                l if l < 0.17 => bush(near, dice, foot, Vec3::new(0.70, 0.55, 0.65) * (0.7 + luck * 3.0), c(0.075, 0.120, 0.035), None),
                l if l > 0.95 && hard => stones(solid, dice, site, foot, 0.5 + big * 0.8),
                l if l > 0.85 => stone(solid, dice, foot, pebble),
                _ => {}
            },
            Land::Alps | Land::Timber => match luck {
                l if shady && l < 0.42 => fern(near, dice, foot, 0.62, 7, c(0.070, 0.140, 0.032)),
                l if l < 0.10 && patch > 0.44 => bush(near, dice, foot, Vec3::new(0.50, 0.28, 0.50), c(0.060, 0.115, 0.036), Some(c(0.045, 0.050, 0.200))),
                l if shady && hard && l > 0.95 => log(solid, dice, site, foot, (3.4, 0.26), wood(1.0)),
                l if shady && hard && l > 0.91 => stump(solid, dice, foot, wood(1.0)),
                l if l > 0.94 && hard => stones(solid, dice, site, foot, 0.45 + big * 0.9),
                l if l > 0.84 => stone(solid, dice, foot, pebble * 1.2),
                _ => {}
            },
            Land::Canyon | Land::Gorge => match luck {
                l if l < 0.09 => bush(near, dice, foot, Vec3::new(0.60, 0.42, 0.60) * (0.7 + l * 5.0), c(0.190, 0.215, 0.145), None),
                l if l < 0.12 && hard => prickly_pear(solid, dice, foot),
                l if l < 0.15 && hard => barrel(solid, dice, foot),
                l if l < 0.165 && hard => log(solid, dice, site, foot, (2.4, 0.15), on(c(0.44, 0.37, 0.29), Skin::Concrete)),
                l if l > 0.94 && hard => stones(solid, dice, site, foot, 0.5 + big * 1.0),
                l if l > 0.74 => stone(solid, dice, foot, pebble),
                _ => {}
            },
            Land::Airfield => {
                if luck > 0.97 {
                    stone(solid, dice, foot, pebble);
                }
            }
            Land::Blossom => match luck {
                l if l < 0.05 => bush(near, dice, foot, Vec3::new(0.62, 0.50, 0.62), c(0.060, 0.120, 0.030), Some(c(0.74, 0.16, 0.30))),
                l if l < 0.12 && shady => fern(near, dice, foot, 0.55, 7, c(0.070, 0.165, 0.032)),
                l if l > 0.93 => stone(solid, dice, foot, pebble),
                _ => {}
            },
            Land::Salt | Land::Metro => {}
            Land::Summit => match luck {
                l if l > 0.95 && hard => stones(solid, dice, site, foot, 0.4 + big * 0.9),
                l if l > 0.84 => stone(solid, dice, foot, pebble * 1.2),
                _ => {}
            },
            Land::Autumn => match luck {
                l if shady && l < 0.30 => leaves(solid, dice, site, p, 22),
                l if shady && l < 0.44 => fern(near, dice, foot, 0.66, 7, c(0.330, 0.145, 0.032)),
                l if shady && l < 0.50 => mushrooms(near, dice, foot),
                l if l < 0.07 => bush(near, dice, foot, Vec3::new(0.62, 0.55, 0.62), c(0.230, 0.110, 0.030), Some(c(0.56, 0.030, 0.020))),
                l if shady && hard && l > 0.95 => log(solid, dice, site, foot, (3.8, 0.28), wood(0.9)),
                l if shady && hard && l > 0.92 => stump(solid, dice, foot, wood(0.9)),
                l if l > 0.97 && hard => stones(solid, dice, site, foot, 0.4 + big * 0.6),
                l if l > 0.90 => stone(solid, dice, foot, pebble),
                _ => {}
            },
            Land::Winter => match luck {
                l if l < 0.12 => {
                    let size = 0.35 + dice.f32() * 0.55;
                    lump(solid, foot + Vec3::Y * size * 0.05, Vec3::new(size * 1.4, size * 0.42, size * 1.1), luck * 700.0, 0.5, (8, 4), on(c(0.72, 0.78, 0.86), Skin::Snow));
                }
                l if l < 0.17 => {
                    bush(near, dice, foot, Vec3::new(0.50, 0.55, 0.50), c(0.130, 0.090, 0.060), Some(c(0.62, 0.030, 0.022)));
                    lump(near, foot + Vec3::Y * 0.93, Vec3::new(0.40, 0.13, 0.40), luck * 300.0, 0.5, (7, 4), on(c(0.72, 0.78, 0.86), Skin::Snow));
                }
                l if shady && hard && l > 0.95 => log(solid, dice, site, foot, (3.4, 0.26), wood(0.8)),
                l if l > 0.95 && hard => stones(solid, dice, site, foot, 0.45 + big * 0.8),
                l if l > 0.88 => stone(solid, dice, foot, pebble * 1.3),
                _ => {}
            },
            Land::City => {
                if hard && luck < 0.07 && spot.level > 0.985 && site.spot(p, 14.0, 3.4, 0.98).is_some() {
                    bed(solid, near, dice, foot);
                }
            }
            Land::Lagoon => match luck {
                l if foot.y < 1.6 && l > 0.80 => stone(solid, dice, foot, pebble * 1.6),
                l if foot.y < 1.6 && l < 0.025 && hard => log(solid, dice, site, foot, (2.6, 0.14), on(c(0.42, 0.38, 0.32), Skin::Concrete)),
                l if l < 0.30 && patch > 0.44 => fern(near, dice, foot, 0.80 + luck, 8, c(0.055, 0.155, 0.026)),
                l if l < 0.36 => bush(near, dice, foot, Vec3::new(0.70, 0.62, 0.70), c(0.050, 0.135, 0.026), Some(c(0.72, 0.050, 0.130))),
                l if l > 0.965 && hard => stones(solid, dice, site, foot, 0.4 + big * 0.7),
                _ => {}
            },
            Land::Port => {
                if luck > 0.97 {
                    stone(solid, dice, foot, 0.08 + luck * 0.05);
                }
            }
            Land::Volcano => match luck {
                l if l > 0.93 && hard => stones(solid, dice, site, foot, 0.4 + big * 1.0),
                l if l > 0.60 => stone(solid, dice, foot, pebble * 1.3),
                l if l < 0.035 && patch > 0.48 => {
                    // Sulphur that dried around a vent.
                    let look = Vec3::new(0.65, 0.10, 0.55) * (0.6 + dice.f32() * 0.8);
                    lump(near, foot, look, luck * 900.0, 1.2, (8, 4), on(c(0.46, 0.38, 0.045), Skin::Concrete));
                }
                _ => {}
            },
        }
        out.near.root(first, foot.y, own, true);
    }
}

/// Blocks that broke off a cliff and lie at its foot.
fn fallen(out: &mut Undergrowth, site: &Site, from: Vec2) {
    const CELL: f32 = 6.0;
    if matches!(site.track.ground.land, Land::City | Land::Port | Land::Metro) {
        return;
    }
    let count = (PATCH / CELL) as i32;
    for i in 0..count * count {
        let corner = from + Vec2::new((i % count) as f32, (i / count) as f32) * CELL;
        let mut dice = site.dice(corner, 3);
        let p = corner + Vec2::new(dice.f32(), dice.f32()) * CELL;
        let Some(spot) = site.spot(p, 5.0, 1.2, 0.80) else { continue };
        let over = (0..6).map(|k| site.high(p + Vec2::from_angle(k as f32 * TAU / 6.0) * 6.5) - spot.foot.y).fold(0.0, f32::max);
        if over < 5.0 {
            continue;
        }
        // Near the road only what a wheel rolls over.
        let most = if spot.away > 15.5 { 0.5 + dice.f32().powi(2) * 1.3 } else { 0.22 };
        for _ in 0..2 + dice.usize(0..3) {
            let q = p + around(&mut dice).xz() * dice.f32() * 2.6;
            let size = most * (0.35 + dice.f32() * 0.65);
            stone(&mut out.stones, &mut dice, Vec3::new(q.x, site.high(q), q.y), size);
        }
    }
}

impl Site<'_> {
    fn dice(&self, p: Vec2, salt: u64) -> Rng {
        let place = ((p.x * 8.0).round() as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ ((p.y * 8.0).round() as i64 as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
        Rng::with_seed(place ^ (self.track.seed + salt * 977).wrapping_mul(0x1656_67b1_9e37_79f9))
    }
}

pub fn grow(track: &Track, rivers: &Rivers, net: &Net) -> Undergrowth {
    let mut things: HashMap<(i32, i32), Vec<(Vec2, f32, Kind)>> = HashMap::new();
    for t in &track.ground.things {
        let at = Vec2::new(t.foot.x as f32, t.foot.z as f32);
        let patch = (at / PATCH).floor().as_ivec2();
        things.entry((patch.x, patch.y)).or_default().push((at, t.radius as f32, t.kind));
    }
    let site = Site { track, rivers, net, things };
    let mut patches: HashSet<(i32, i32)> = HashSet::new();
    let far = (REACH / PATCH).ceil() as i32;
    for n in track.nodes.iter().step_by(6) {
        let patch = (n.pos.as_vec3().xz() / PATCH).floor().as_ivec2();
        patches.extend((-far..=far).flat_map(|x| (-far..=far).map(move |z| (patch.x + x, patch.y + z))));
    }
    let mut patches: Vec<_> = patches.into_iter().collect();
    patches.sort_unstable();
    let mut parts: Vec<Undergrowth> = patches.iter().map(|_| Undergrowth::default()).collect();
    rows(&mut parts, 1, |i, part| {
        let from = Vec2::new(patches[i].0 as f32, patches[i].1 as f32) * PATCH;
        meadow(&mut part[0], &site, from);
        wild(&mut part[0], &site, from);
        fallen(&mut part[0], &site, from);
    });
    let mut all = Undergrowth::default();
    for part in parts {
        all.grass.add(part.grass, Transform::IDENTITY);
        all.near.add(part.near, Transform::IDENTITY);
        all.stones.add(part.stones, Transform::IDENTITY);
    }
    all
}
