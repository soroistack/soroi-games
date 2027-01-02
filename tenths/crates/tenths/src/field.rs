//! The open places a road runs into: their floor, the paint that shows the way, what stands on them and around them.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;
use tenths_sim::ground::{Land as Region, Thing};
use tenths_sim::track::{Node, Surface, Track};
use tenths_sim::yards::{self, Place, What, Yard};

use crate::folk::Role;
use crate::journeys;
use crate::land::{self, FLAGS, Land, flag};
use crate::places;
use crate::plane;
use crate::road::{Road, coral, glyph};
use crate::scenery::lump;
use crate::shape::{Shape, Skin, on, rgb};
use crate::town::{CARS, CLOTHS, bar, bush, dark, gable, glass, green, paint, panel, parasol, slab, steel, stone, taper, wood};

/// Hard things around a field stay this far from its edge.
const ROOM: f32 = 15.0;

/// One field of a track. Places on it are metres along the way of the road that comes in, and metres to its right.
struct Plan<'a> {
    nodes: &'a [Node],
    yard: Yard,
}

fn plans(track: &Track) -> Vec<Plan<'_>> {
    yards::runs(&track.nodes)
        .into_iter()
        .filter_map(|(from, to)| Some(Plan { nodes: &track.nodes[from..=to], yard: track.nodes[from].yard?.yard }))
        .collect()
}

impl Plan<'_> {
    /// The node there, how far on it is, where its middle and its best way are.
    fn node(&self, along: f32) -> (&Node, f32, f32, f32) {
        let i = self.nodes.partition_point(|n| n.yard.is_some_and(|h| h.along < along as f64)).min(self.nodes.len() - 1);
        let n = &self.nodes[i];
        let here = n.yard.unwrap();
        (n, here.along as f32, here.mid as f32, here.way as f32)
    }

    fn at(&self, along: f32, side: f32, high: f32) -> Vec3 {
        let (n, far, mid, _) = self.node(along);
        n.at((side - mid) as f64, high as f64).as_vec3() + n.fwd.as_vec3() * (along - far)
    }

    fn way(&self, along: f32) -> f32 {
        let (_, _, mid, way) = self.node(along);
        mid + way
    }

    fn edge(&self, along: f32, side: f32) -> f32 {
        let (n, _, mid, _) = self.node(along);
        mid + side * n.half as f32
    }

    fn holds(&self, along: f32, side: f32) -> bool {
        side > self.edge(along, -1.0) + 0.8 && side < self.edge(along, 1.0) - 0.8
    }

    fn long(&self) -> f32 {
        self.yard.field().len as f32
    }

    /// Its right as seen by who comes in, or its left where the field lies the other way around.
    fn sign(&self) -> f32 {
        if self.yard.flip { -1.0 } else { 1.0 }
    }

    fn quad(&self, shape: &mut Shape, corners: [Vec2; 4], color: LinearRgba) {
        let p = corners.map(|c| self.at(c.x, c.y, 0.016));
        shape.smooth_quad(p, [Vec3::Y; 4], corners.map(|c| Vec2::new(c.y, c.x)), color);
    }

    /// A painted line from one place to another.
    fn stripe(&self, shape: &mut Shape, a: Vec2, b: Vec2, wide: f32, color: LinearRgba) {
        let parts = (a.distance(b) / 5.0).ceil().max(1.0) as usize;
        let way = (b - a).normalize_or(Vec2::X);
        let out = Vec2::new(-way.y, way.x) * wide / 2.0;
        for k in 0..parts {
            let (p, q) = (a.lerp(b, k as f32 / parts as f32), a.lerp(b, (k + 1) as f32 / parts as f32));
            if self.holds(p.x, p.y) && self.holds(q.x, q.y) {
                self.quad(shape, [p - out, p + out, q + out, q - out], color);
            }
        }
    }

    fn frame(&self, shape: &mut Shape, (a0, a1): (f32, f32), (s0, s1): (f32, f32), wide: f32, color: LinearRgba) {
        let c = [Vec2::new(a0, s0), Vec2::new(a1, s0), Vec2::new(a1, s1), Vec2::new(a0, s1)];
        for k in 0..4 {
            self.stripe(shape, c[k], c[(k + 1) % 4], wide, color);
        }
    }

    fn arc(&self, shape: &mut Shape, middle: Vec2, r: f32, (from, to): (f32, f32), wide: f32, color: LinearRgba) {
        let parts = ((to - from).abs() * 5.0).ceil() as usize;
        let spot = |k: usize| middle + Vec2::from_angle(from + (to - from) * k as f32 / parts as f32) * r;
        for k in 0..parts {
            self.stripe(shape, spot(k), spot(k + 1), wide, color);
        }
    }
}

fn paved(place: Place) -> bool {
    !matches!(place, Place::Beach | Place::DryLake | Place::FrozenLake | Place::Sawmill | Place::Quarry)
}

/// The floor between two nodes. `length` is how far along the road they are.
pub fn floor(shape: &mut Shape, (a, b): (&Node, &Node), length: (f32, f32)) {
    let (Some(from), Some(to)) = (a.yard.or(b.yard), b.yard.or(a.yard)) else { return };
    let place = from.yard.place;
    let normals = [a.up, a.up, b.up, b.up].map(|n| n.as_vec3());
    for strip in yards::strips(a, b, 5.0) {
        let grey = |light: f32, skin: Skin| on(LinearRgba::rgb(light, light * 0.99, light * 0.96), skin);
        let color = match (strip.skin, place) {
            (Surface::Road, Place::Square) => on(LinearRgba::rgb(0.235, 0.215, 0.190), Skin::Paving),
            (Surface::Road, Place::Stadium) => on(LinearRgba::rgb(0.255, 0.062, 0.038), Skin::OpenTar),
            (Surface::Road, Place::Harbour) => grey(0.175, Skin::Slabs),
            (Surface::Road, Place::Apron) => grey(0.245, Skin::Slabs),
            (Surface::Wet | Surface::Water, _) => on(LinearRgba::rgb(0.075, 0.078, 0.084), Skin::Wet),
            (Surface::Ice, _) => on(LinearRgba::rgb(5.0, 0.0, 0.0), Skin::Ice),
            (Surface::Dirt, Place::DryLake) => on(LinearRgba::rgb(0.0, 1.0, 0.0), Skin::Loose),
            (Surface::Dirt, _) => on(LinearRgba::rgb(0.0, 0.0, 0.0), Skin::Loose),
            (Surface::Gravel, _) => on(LinearRgba::rgb(1.0, 0.0, 0.0), Skin::Loose),
            (Surface::Grass, _) => on(LinearRgba::rgb(2.0, 0.0, 0.0), Skin::Loose),
            _ => grey(0.105, Skin::OpenTar),
        };
        // Wheels have worn the best way into the floor, so the shader counts from there. Lawns and slabs lie straight.
        let straight = matches!(strip.skin, Surface::Grass) || matches!(place, Place::Square | Place::Harbour | Place::Apron);
        let (za, zb) = if straight { (from.mid, to.mid) } else { (-from.way, -to.way) };
        let corners = [(a, strip.a.0, za, length.0), (a, strip.a.1, za, length.0), (b, strip.b.1, zb, length.1), (b, strip.b.0, zb, length.1)];
        shape.smooth_quad(corners.map(|(n, x, ..)| n.at(x, 0.0).as_vec3()), normals, corners.map(|(_, x, zero, far)| Vec2::new((x + zero) as f32, far)), color);
    }
    if paved(place) {
        let white = on(LinearRgba::rgb(0.62, 0.62, 0.60), Skin::OpenPaint);
        for s in [-1.0f64, 1.0] {
            let row = |n: &Node, far: f32| [n.half - 0.62, n.half].map(|x| (n.at(x * s, 0.014).as_vec3(), Vec2::new((x * s) as f32, far)));
            let (p, q) = (row(a, length.0), row(b, length.1));
            let c = if s > 0.0 { [p[0], p[1], q[1], q[0]] } else { [p[1], p[0], q[0], q[1]] };
            shape.smooth_quad(c.map(|c| c.0), normals, c.map(|c| c.1), white);
        }
    }
}

/// Paint on all fields, and the balloon over the gate behind each.
pub fn dress(road: &mut Road, track: &Track) {
    for plan in plans(track) {
        lines(&mut road.solid, &plan);
        chevrons(&mut road.solid, &plan);
    }
    for (from, to) in yards::runs(&track.nodes) {
        let gate = track.gates.iter().find(|g| (from..to + 40).contains(&g.node));
        if let Some(gate) = gate.filter(|g| !track.nodes[g.node].roof) {
            balloon(&mut road.solid, &mut road.lamps, gate.pos.as_vec3(), gate.fwd.as_vec3());
        }
    }
    for t in &track.ground.things {
        if t.kind == tenths_sim::ground::Kind::Prop(What::Mast) {
            road.heads.push(t.foot.as_vec3() + Vec3::Y * 9.5);
        }
    }
}

/// Arrows on the floor along the way that suits most.
fn chevrons(shape: &mut Shape, plan: &Plan) {
    let color = if paved(plan.yard.place) { rgb(0.98, 0.76, 0.12) } else { rgb(0.97, 0.36, 0.08) };
    let color = on(color, Skin::OpenPaint);
    let mut along = 7.0;
    while along < plan.long() - 6.0 {
        let middle = Vec2::new(along, plan.way(along));
        let ahead = Vec2::new(4.0, plan.way(along + 2.0) - plan.way(along - 2.0)).normalize();
        let right = Vec2::new(-ahead.y, ahead.x);
        for s in [-1.0f32, 1.0] {
            let (tip, tail) = (middle + ahead * 1.1, middle - ahead * 0.5 + right * s * 2.0);
            let thick = ahead * 1.1;
            let q = if s < 0.0 { [tail, tip, tip + thick, tail + thick] } else { [tip, tail, tail + thick, tip + thick] };
            plan.quad(shape, q, color);
        }
        along += 13.0;
    }
}

/// A striped balloon high over the next gate, so everybody sees from anywhere where the way goes on.
fn balloon(shape: &mut Shape, lamps: &mut Shape, foot: Vec3, ahead: Vec3) {
    let middle = foot + Vec3::Y * 21.0;
    let (count, rings) = (16usize, 10usize);
    let spot = |i: usize, j: usize| {
        let (a, b) = (i as f32 / count as f32 * TAU, (j as f32 / rings as f32 - 0.5) * std::f32::consts::PI);
        Vec3::new(a.cos() * b.cos(), b.sin(), -a.sin() * b.cos())
    };
    for i in 0..count {
        let color = on(if i % 4 < 2 { rgb(0.98, 0.42, 0.06) } else { rgb(0.96, 0.94, 0.88) }, Skin::Painted);
        for j in 0..rings {
            let q = [spot(i, j), spot(i + 1, j), spot(i + 1, j + 1), spot(i, j + 1)];
            shape.smooth_quad(q.map(|d| middle + d * 3.6), q, [Vec2::ZERO; 4], color);
        }
    }
    shape.tube(foot + Vec3::Y * 8.7, middle - Vec3::Y * 3.5, 0.04, dark());
    // An arrow of light under it, for both ways to look.
    let right = ahead.cross(Vec3::Y).normalize();
    let p = |x: f32, y: f32| foot + right * x + Vec3::Y * (12.6 + y);
    let shaft = [p(-0.55, 1.6), p(0.55, 1.6), p(0.55, 3.6), p(-0.55, 3.6)];
    let head = [p(0.0, 0.0), p(1.7, 1.7), p(-1.7, 1.7)];
    lamps.quad(shaft, LinearRgba::WHITE);
    lamps.quad([shaft[1], shaft[0], shaft[3], shaft[2]], LinearRgba::WHITE);
    lamps.triangle(head, LinearRgba::WHITE);
    lamps.triangle([head[1], head[0], head[2]], LinearRgba::WHITE);
}

/// What the people who use such a place have painted on it.
fn lines(shape: &mut Shape, plan: &Plan) {
    let white = on(LinearRgba::rgb(0.60, 0.60, 0.58), Skin::OpenPaint);
    let yellow = on(LinearRgba::rgb(0.66, 0.40, 0.03), Skin::OpenPaint);
    let s = plan.sign();
    let v = Vec2::new;
    match plan.yard.place {
        Place::Stadium => {
            // The pitch, and the lanes for runners around it.
            let (a, b, l, r) = (50.0, 120.0, -17.0 * s, 25.0 * s);
            plan.frame(shape, (a, b), (l, r), 0.16, white);
            plan.stripe(shape, v(85.0, l), v(85.0, r), 0.16, white);
            plan.arc(shape, v(85.0, 4.0 * s), 8.0, (0.0, TAU), 0.16, white);
            for (end, way) in [(a, 1.0), (b, -1.0)] {
                plan.frame(shape, (end, end + way * 13.0), (-9.0 * s, 17.0 * s), 0.16, white);
            }
            for k in 0..6 {
                let out = 3.5 + k as f32 * 1.6;
                for side in [l - out * s, r + out * s] {
                    plan.stripe(shape, v(46.0, side), v(124.0, side), 0.09, white);
                }
            }
            for side in [-28.0 * s, 36.0 * s] {
                plan.stripe(shape, v(82.0, side - 8.0), v(82.0, side + 8.0), 0.5, white);
            }
        }
        Place::Harbour => {
            for (along, side) in [(64.8, 11.0), (71.5, -22.0), (72.8, 40.0), (110.8, 26.0), (118.8, -5.0), (122.0, -33.0)] {
                let half = if side == -22.0 { 21.5 } else if side == -33.0 { 8.0 } else { 14.8 };
                plan.frame(shape, (along - half, along + half), ((side - 4.0) * s, (side + 4.0) * s), 0.22, yellow);
            }
            // Lanes of the straddle carriers.
            for side in [-10.0f32, 18.5] {
                let mut along = 34.0;
                while along < 150.0 {
                    plan.stripe(shape, v(along, side * s), v(along + 4.0, side * s), 0.22, white);
                    along += 9.0;
                }
            }
        }
        Place::CarPark => {
            // Bays on both sides of each row of cars, and rows that are empty tonight.
            for (along, side, count, deep) in [(62.0, 14.0, 13, 5.2), (62.0, -16.0, 13, 5.2), (98.0, 8.0, 11, 5.2), (98.0, -36.0, 11, 5.2), (56.0, 30.0, 8, 5.2), (62.0, -33.0, 12, 5.2), (100.0, 28.0, 7, 5.2)] {
                let from = along - count as f32 * 1.4;
                for k in 0..=count {
                    let a = from + k as f32 * 2.8;
                    plan.stripe(shape, v(a, side * s - deep / 2.0), v(a, side * s + deep / 2.0), 0.12, white);
                }
            }
            for along in [38.0f32, 84.0, 116.0] {
                for k in 0..8 {
                    let side = (-26.0 + k as f32 * 1.0) * s;
                    plan.stripe(shape, v(along, side), v(along + 3.4, side), 0.45, white);
                }
            }
        }
        Place::Apron => {
            // A line for each plane, and the one all of them follow.
            for (along, side, turn) in [(84.0f32, 8.0f32, 28.0f32), (104.0, -34.0, -30.0), (126.0, 38.0, 28.0), (158.0, -4.0, -30.0)] {
                let way = Vec2::from_angle(turn.to_radians() * s);
                let at = v(along, side * s);
                plan.stripe(shape, at - way * 24.0, at + way * 11.0, 0.24, yellow);
                let out = v(-way.y, way.x);
                plan.stripe(shape, at + way * 9.0 - out * 3.0, at + way * 9.0 + out * 3.0, 0.24, yellow);
                plan.arc(shape, at, 13.0, (0.0, TAU), 0.16, on(LinearRgba::rgb(0.52, 0.03, 0.018), Skin::OpenPaint));
            }
            for side in [-46.0f32, 50.0] {
                plan.stripe(shape, v(26.0, side * s), v(210.0, side * s), 0.3, yellow);
                plan.stripe(shape, v(26.0, side * s + 0.7), v(210.0, side * s + 0.7), 0.3, yellow);
            }
        }
        Place::Square => {
            for k in 0..3 {
                plan.arc(shape, v(66.0, 7.0 * s), 8.6 + k as f32 * 2.2, (0.0, TAU), 0.35, on(LinearRgba::rgb(0.42, 0.38, 0.32), Skin::OpenPaint));
            }
        }
        Place::Beach => {
            // A field to play on.
            plan.frame(shape, (134.0, 152.0), (-52.0 * s, -43.0 * s), 0.10, on(LinearRgba::rgb(0.05, 0.16, 0.42), Skin::OpenPaint));
        }
        _ => {}
    }
}

const RUST: (f32, f32, f32) = (0.46, 0.27, 0.17);
const BOXES: [(f32, f32, f32); 7] = [(0.66, 0.20, 0.13), (0.13, 0.32, 0.45), (0.80, 0.52, 0.14), (0.72, 0.71, 0.67), (0.16, 0.38, 0.30), (0.40, 0.17, 0.14), (0.28, 0.31, 0.35)];

fn tyre(shape: &mut Shape, foot: Vec3, r: f32, high: f32, color: LinearRgba) {
    shape.lathe(foot, foot + Vec3::Y * high, &[(0.0, r * 0.86), (0.14, r), (0.86, r), (1.0, r * 0.86), (1.0, r * 0.5), (0.3, r * 0.45)], 12, |_| color);
}

fn wheel(shape: &mut Shape, middle: Vec3, out: Vec3, r: f32) {
    shape.lathe(middle - out * 0.16, middle + out * 0.16, &[(0.0, 0.0), (0.0, r * 0.92), (0.15, r), (0.85, r), (1.0, r * 0.92), (1.0, r * 0.5)], 12, |_| paint(0.07, 0.07, 0.07));
    shape.lathe(middle, middle + out * 0.13, &[(0.0, r * 0.52), (1.0, r * 0.46), (1.0, 0.0)], 10, |_| steel());
}

/// Trunks on each other. They lie along z.
fn trunks(shape: &mut Shape, at: &Transform, base: usize, rows: usize, half: f32) {
    let bark = on(LinearRgba::rgb(0.105, 0.066, 0.040), Skin::Painted);
    let cut = paint(0.76, 0.58, 0.36);
    for row in 0..rows {
        for k in 0..base - row {
            let (x, y) = ((k as f32 - (base - 1 - row) as f32 / 2.0) * 0.94, 0.42 + row as f32 * 0.80);
            let long = half - ((k * 3 + row * 5) % 4) as f32 * 0.16;
            shape.lathe(*at * Vec3::new(x, y, long), *at * Vec3::new(x, y, -long), &[(0.0, 0.0), (0.0, 0.46), (1.0, 0.42), (1.0, 0.0)], 9, |k| if k == 0 || k == 3 { cut } else { bark });
        }
    }
}

/// One thing that stands on a field. Cars run into it, so its shape follows `What::size`.
pub fn prop(shape: &mut Shape, glow: &mut Shape, land: Region, t: &Thing, what: What) {
    let mut dice = fastrand::Rng::with_seed((t.foot.x * 31.0 + t.foot.z * 7.0).to_bits());
    let dice = &mut dice;
    // It lies along z.
    let foot = t.foot.as_vec3() - Vec3::Y * 0.04;
    let at = Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(t.turn as f32));
    let across = at * Transform::from_rotation(Quat::from_rotation_y(FRAC_PI_2));
    let v = |x: f32, y: f32, z: f32| at * Vec3::new(x, y, z);
    let (long, wide, high) = what.size();
    let (long, wide, high) = (long as f32, wide as f32, high as f32);
    let seed = t.turn as f32 * 9.0 + t.foot.x as f32;
    let earth = on(LinearRgba::BLACK, Skin::Land);
    match what {
        What::Boat => {
            let lies = at * Transform::from_xyz(0.0, 0.50, 0.0).with_rotation(Quat::from_rotation_z(0.24 * if dice.bool() { 1.0 } else { -1.0 }));
            let (r, g, b) = CLOTHS[dice.usize(0..CLOTHS.len())];
            land::hull(shape, &lies, paint(r, g, b));
            slab(shape, &lies, (0.0, 0.9, 1.6), (1.5, 1.6, 1.9), paint(0.92, 0.90, 0.84));
            slab(shape, &lies, (0.0, 2.5, 1.5), (1.8, 0.1, 2.3), paint(r, g, b));
            panel(shape, &(lies * Transform::from_xyz(0.0, 0.0, 0.64).with_rotation(Quat::from_rotation_y(std::f32::consts::PI))), (-0.6, 0.6), (1.6, 2.2), 0.01, glass());
            bar(shape, lies * Vec3::new(0.0, 1.0, -1.2), lies * Vec3::new(0.0, 4.8, -0.9), 0.06, wood(0.9));
            for x in [-0.6f32, 0.7] {
                bar(shape, lies * Vec3::new(0.0, 4.6, -0.9), lies * Vec3::new(x, 1.1, 3.4), 0.018, dark());
            }
        }
        What::Rock => lump(shape, foot + Vec3::Y * high * 0.15, Vec3::new(wide * 1.08, high * 0.85, wide), seed, 0.8, (14, 9), earth),
        What::Boulder => {
            lump(shape, foot + Vec3::Y * high * 0.12, Vec3::new(wide, high * 0.92, wide), seed, 0.75, (18, 12), earth);
            for s in [-1.0f32, 1.0] {
                lump(shape, v(0.0, 0.4, s * long), Vec3::new(wide * 0.94, high * (0.48 + 0.12 * s), wide * 0.94), seed + s, 0.7, (14, 9), earth);
            }
        }
        What::Goal => {
            let white = paint(0.94, 0.94, 0.92);
            for z in [-long, long] {
                shape.tube(v(0.0, 0.0, z), v(0.0, 2.5, z), 0.08, white);
                shape.tube(v(0.0, 2.5, z), v(0.9, 0.0, z), 0.04, white);
            }
            shape.tube(v(0.0, 2.5, -long), v(0.0, 2.5, long), 0.08, white);
            shape.tube(v(0.9, 0.03, -long), v(0.9, 0.03, long), 0.04, white);
            for k in 1..18 {
                let z = -long + k as f32 * long / 9.0;
                bar(shape, v(0.0, 2.5, z), v(0.9, 0.0, z), 0.012, white);
            }
            for k in 1..7 {
                let y = k as f32 / 7.0;
                bar(shape, v(0.9 * y, 2.5 * (1.0 - y), -long), v(0.9 * y, 2.5 * (1.0 - y), long), 0.012, white);
            }
        }
        What::Tyres => {
            for k in 0..9 {
                let z = -long + k as f32 * long / 4.0;
                for y in 0..3 {
                    let color = [paint(0.86, 0.16, 0.10), paint(0.92, 0.91, 0.87)][(k + y) % 2];
                    tyre(shape, v((k % 2) as f32 * 0.24 - 0.12, y as f32 * 0.42, z), 0.60, 0.43, if y == 1 { paint(0.05, 0.05, 0.05) } else { color });
                }
            }
        }
        What::Wreck => {
            // A bus that did not come home.
            let lies = at * Transform::from_rotation(Quat::from_rotation_z(0.05) * Quat::from_rotation_x(0.02));
            let rust = on(rgb(RUST.0, RUST.1, RUST.2), Skin::Concrete);
            let old = on(rgb(0.62, 0.55, 0.34), Skin::Concrete);
            taper(shape, &lies, (0.10, 1.35), (2.7, 11.4), (2.7, 11.6), old);
            taper(shape, &lies, (1.35, 1.55), (2.72, 11.6), (2.7, 11.5), rust);
            taper(shape, &lies, (2.35, 3.05), (2.64, 11.4), (2.1, 10.8), old);
            for x in [-1.26f32, 1.26] {
                for k in 0..9 {
                    slab(shape, &lies, (x, 1.5, -5.5 + k as f32 * 1.375), (0.10, 0.95, 0.12), rust);
                }
            }
            slab(shape, &lies, (0.0, 1.5, 0.0), (2.2, 0.8, 10.6), paint(0.05, 0.045, 0.04));
            for (x, z) in [(-1.2f32, -3.7f32), (1.2, -3.7), (-1.2, 3.6), (1.2, 3.6)] {
                shape.lathe(lies * Vec3::new(x, 0.25, z), lies * Vec3::new(x * 1.14, 0.25, z), &[(0.0, 0.46), (1.0, 0.42), (1.0, 0.0)], 12, |_| paint(0.06, 0.05, 0.05));
            }
            lump(shape, v(0.9, -0.2, 5.0), Vec3::new(1.7, 0.9, 2.0), seed, 0.6, (12, 7), earth);
        }
        What::Fountain => {
            shape.lathe(foot - Vec3::Y * 0.4, foot + Vec3::Y * 0.34, &[(0.0, wide), (0.96, wide), (1.0, wide - 0.08), (1.0, 0.0)], 32, |_| stone(0.36));
            places::fountain(shape, &(at * Transform::from_xyz(0.0, 0.34, 0.0)));
        }
        What::Planter => {
            shape.lathe(foot - Vec3::Y * 0.3, foot + Vec3::Y * 0.85, &[(0.0, wide * 0.90), (0.9, wide), (1.0, wide), (1.0, wide * 0.8), (0.9, wide * 0.8), (0.9, 0.0)], 18, |k| if k > 3 { green(0.7) } else { stone(0.42) });
            bar(shape, v(0.0, 0.7, 0.0), v(0.1, 3.4, 0.0), 0.13, wood(0.6));
            for (x, y, z, r) in [(0.0, 2.7, 0.0, 1.9), (0.7, 3.6, 0.4, 1.3), (-0.6, 3.9, -0.3, 1.35)] {
                bush(shape, v(x, y, z), r, r * 1.55, green(0.85 + dice.f32() * 0.3));
            }
        }
        What::Stall => places::stall(shape, dice, &across),
        What::Hut => {
            let (r, g, b) = CLOTHS[dice.usize(0..CLOTHS.len())];
            let wall = paint(r, g, b);
            slab(shape, &at, (0.0, 0.18, 0.0), (2.5, 2.1, 3.1), wall);
            gable(shape, &at, (2.5, 3.1), (2.2, 3.1), 0.25, on(LinearRgba::rgb(0.74, 0.79, 0.87), Skin::Snow), wall);
            for x in [-1.0f32, 1.0] {
                slab(shape, &at, (x, 0.0, 0.0), (0.14, 0.18, 3.9), wood(0.8));
            }
            let front = at * Transform::from_xyz(0.0, 0.0, 1.55);
            panel(shape, &front, (-0.45, 0.45), (0.2, 1.9), 0.02, wood(1.2));
            let side = at * Transform::from_xyz(1.25, 0.0, 0.0).with_rotation(Quat::from_rotation_y(FRAC_PI_2));
            panel(shape, &side, (-0.4, 0.4), (1.1, 1.8), 0.02, on(rgb(0.95, 0.78, 0.45), Skin::Pane));
            slab(glow, &front, (0.62, 1.7, 0.10), (0.14, 0.2, 0.14), LinearRgba::WHITE);
            shape.tube(v(-0.6, 2.4, -0.8), v(-0.6, 3.7, -0.8), 0.10, dark());
        }
        What::Mound => {
            let snow = on(LinearRgba::rgb(0.74, 0.79, 0.86), Skin::Snow);
            lump(shape, foot - Vec3::Y * 0.2, Vec3::new(wide, high * 1.06, wide + long), seed, 0.35, (18, 10), snow);
        }
        What::Boxes(levels) => {
            for x in [-1.28f32, 1.28] {
                let line = BOXES[dice.usize(0..7)];
                for level in 0..levels {
                    let (r, g, b) = if dice.f32() < 0.35 { line } else { BOXES[dice.usize(0..7)] };
                    let place = Transform::from_xyz(x, level as f32 * 2.6 + 1.30, dice.f32() * 0.2 - 0.1).with_rotation(Quat::from_rotation_y(FRAC_PI_2));
                    shape.cuboid(at * place, Vec3::new(12.1, 2.56, 2.44), on(rgb(r, g, b), Skin::Folded));
                }
            }
        }
        What::Cars(count) => {
            for k in 0..count {
                let z = (k as f32 - (count as f32 - 1.0) / 2.0) * 2.8;
                let turn = if dice.f32() < 0.3 { -FRAC_PI_2 } else { FRAC_PI_2 } + (dice.f32() - 0.5) * 0.05;
                let place = at * Transform::from_xyz(dice.f32() * 0.4 - 0.2, 0.0, z).with_rotation(Quat::from_rotation_y(turn));
                places::car(shape, &place, CARS[dice.usize(0..CARS.len())]);
            }
        }
        What::Mast => {
            shape.lathe(foot - Vec3::Y * 0.5, foot + Vec3::Y * 1.0, &[(0.0, 0.7), (0.95, 0.7), (1.0, 0.6), (1.0, 0.0)], 14, |_| stone(0.36));
            shape.lathe(foot + Vec3::Y * 0.9, foot + Vec3::Y * high, &[(0.0, 0.30), (1.0, 0.15)], 10, |_| steel());
            for s in [-1.0f32, 1.0] {
                for (row, y) in [0.0f32, 0.9].into_iter().enumerate() {
                    slab(shape, &at, (s * 0.42, high - 1.6 + y, 0.0), (0.10, 0.10, 3.6), steel());
                    for k in 0..4 - row {
                        let lamp = at * Transform::from_xyz(s * 0.62, high - 1.5 + y, (k as f32 - (3 - row) as f32 / 2.0) * 0.95).with_rotation(Quat::from_rotation_z(-s * 0.6));
                        shape.cuboid(lamp, Vec3::new(0.26, 0.56, 0.70), dark());
                        glow.cuboid(lamp * Transform::from_xyz(s * 0.14, 0.0, 0.0), Vec3::new(0.03, 0.44, 0.58), LinearRgba::WHITE);
                    }
                }
            }
        }
        What::Logs => trunks(shape, &at, 5, 4, long + wide),
        What::Shed => {
            let wall = wood(0.85);
            let (w, d) = (wide * 1.84, (long + wide) * 1.9);
            slab(shape, &at, (0.0, -0.4, 0.0), (w, 4.6, d), wall);
            gable(shape, &at, (w, d), (4.2, 6.6), 0.5, on(rgb(0.44, 0.18, 0.13), Skin::Roof), wall);
            for s in [0.0f32, std::f32::consts::PI] {
                let front = at * Transform::from_rotation(Quat::from_rotation_y(s)) * Transform::from_xyz(0.0, 0.0, d / 2.0);
                panel(shape, &front, (-3.0, 3.0), (0.0, 3.6), 0.02, paint(0.045, 0.040, 0.036));
                for x in [-3.1f32, 3.1] {
                    slab(shape, &front, (x, 0.0, 0.05), (0.22, 3.8, 0.2), paint(0.90, 0.88, 0.82));
                }
                slab(shape, &front, (0.0, 3.6, 0.05), (6.4, 0.22, 0.2), paint(0.90, 0.88, 0.82));
                slab(glow, &front, (0.0, 4.4, 0.15), (0.9, 0.22, 0.2), LinearRgba::WHITE);
                // Boards that are cut already.
                for k in 0..4 {
                    slab(shape, &front, (-1.6 + (k % 2) as f32 * 1.9, (k / 2) as f32 * 0.55, -0.4), (1.5, 0.46, 1.2), wood(1.7));
                }
            }
            for side in [-1.0f32, 1.0] {
                let front = at * Transform::from_rotation(Quat::from_rotation_y(side * FRAC_PI_2)) * Transform::from_xyz(0.0, 0.0, w / 2.0);
                for k in 0..5 {
                    let x = (k as f32 - 2.0) * 2.9;
                    panel(shape, &front, (x - 0.7, x + 0.7), (1.7, 2.9), 0.02, glass());
                }
            }
        }
        What::Heap => {
            let color = match land {
                Region::Timber => on(LinearRgba::rgb(0.52, 0.36, 0.17), Skin::Concrete),
                Region::Winter => on(LinearRgba::rgb(0.74, 0.79, 0.86), Skin::Snow),
                _ => on(LinearRgba::rgb(0.38, 0.33, 0.27), Skin::Concrete),
            };
            for (z, r, tall) in [(-0.9f32, 1.0f32, 1.0f32), (1.5, 0.80, 0.68)] {
                let p = v(0.0, 0.0, z) - Vec3::Y * 0.3;
                shape.lathe(p, p + Vec3::Y * (high * tall + 0.3), &[(0.0, wide * r), (0.10, wide * r * 0.93), (0.55, wide * r * 0.46), (0.90, wide * r * 0.13), (1.0, 0.0)], 18, |_| color);
            }
        }
        What::Digger => {
            let yellow = paint(0.93, 0.62, 0.08);
            for x in [-1.25f32, 1.25] {
                taper(shape, &(at * Transform::from_xyz(x, 0.0, 0.2)), (0.0, 0.95), (0.62, 3.3), (0.62, 4.1), dark());
            }
            slab(shape, &at, (0.0, 1.0, 0.6), (2.7, 1.25, 3.1), yellow);
            slab(shape, &at, (0.3, 2.2, 1.3), (1.9, 0.5, 1.6), yellow);
            taper(shape, &(at * Transform::from_xyz(-0.75, 0.0, -0.4)), (1.4, 3.2), (1.15, 1.7), (1.05, 1.3), glass());
            slab(shape, &at, (-0.75, 3.2, -0.4), (1.2, 0.1, 1.5), yellow);
            for (a, b, half) in [((1.5, -0.7), (3.95, -1.9), 0.26), ((3.95, -1.9), (0.9, -3.1), 0.20)] {
                bar(shape, v(0.45, a.0, a.1), v(0.45, b.0, b.1), half, yellow);
            }
            taper(shape, &(at * Transform::from_xyz(0.45, 0.0, -2.9)), (0.0, 0.95), (1.1, 0.7), (1.3, 1.1), dark());
        }
        What::Truck => {
            let (r, g, b) = match land {
                Region::Airfield => (0.90, 0.62, 0.10),
                Region::Timber => (0.24, 0.40, 0.24),
                _ => (0.88, 0.50, 0.08),
            };
            let body = paint(r, g, b);
            let cab = at * Transform::from_xyz(0.0, 0.0, -3.3);
            taper(shape, &cab, (0.55, 1.6), (2.5, 2.1), (2.5, 2.05), body);
            taper(shape, &cab, (1.6, 2.65), (2.46, 2.0), (2.2, 1.5), glass());
            slab(shape, &cab, (0.0, 2.65, 0.1), (2.25, 0.12, 1.5), body);
            slab(shape, &at, (0.0, 0.65, 0.9), (1.1, 0.35, 6.4), dark());
            for z in [-3.3f32, 1.9, 3.2] {
                for x in [-1.15f32, 1.15] {
                    wheel(shape, v(x, 0.52, z), (at.rotation * Vec3::X) * x.signum(), 0.52);
                }
            }
            match land {
                Region::Airfield => {
                    shape.lathe(v(0.0, 2.0, 4.3), v(0.0, 2.0, -1.9), &[(0.0, 0.0), (0.0, 0.95), (0.04, 1.12), (0.96, 1.12), (1.0, 0.95), (1.0, 0.0)], 18, |_| paint(0.90, 0.90, 0.87));
                    slab(shape, &at, (0.0, 1.7, 1.2), (2.28, 0.28, 5.0), body);
                }
                Region::Timber => {
                    slab(shape, &at, (0.0, 1.0, 1.2), (2.5, 0.14, 6.2), dark());
                    trunks(shape, &(at * Transform::from_xyz(0.0, 1.1, 1.25)), 3, 2, 3.2);
                }
                _ => {
                    taper(shape, &(at * Transform::from_xyz(0.0, 0.0, 1.2)), (1.05, 2.9), (2.2, 5.2), (2.8, 6.2), body);
                    lump(shape, v(0.0, 2.7, 1.2), Vec3::new(1.2, 0.8, 2.7), seed, 0.5, (12, 7), on(LinearRgba::rgb(0.38, 0.33, 0.27), Skin::Concrete));
                }
            }
        }
        What::Plane => {
            let (r, g, b) = [(0.12, 0.35, 0.62), (0.86, 0.24, 0.12), (0.93, 0.62, 0.10), (0.10, 0.45, 0.40)][dice.usize(0..4)];
            plane::commuter(shape, at, rgb(r, g, b));
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Cabin,
    Parasol,
    Stand,
    Camp,
    Cafe,
    Snowman,
    Crane,
    Sign,
    Pile,
    Mill,
    Hall,
    Tower,
}

/// What stands around a field. Its front looks along z, to the field.
pub struct Site {
    sort: Sort,
    pub place: Transform,
    pub room: f32,
}

/// Where all of that finds room: on level land, away from the road and from what the sim put there.
pub fn sites(track: &Track) -> Vec<Site> {
    let mut found: Vec<Site> = Vec::new();
    let screens = crate::screens::sites(track);
    for plan in plans(track) {
        let long = plan.long();
        let wishes: Vec<(Sort, f32, f32, f32)> = match plan.yard.place {
            Place::Beach => (0..9).flat_map(|k| [(Sort::Cabin, 34.0 + k as f32 * 13.0, -1.0, 3.2), (Sort::Parasol, 38.0 + k as f32 * 13.0, 1.0, 2.4)]).collect(),
            Place::Stadium => (0..5).flat_map(|k| [-1.0f32, 1.0].map(|s| (Sort::Stand, 49.0 + k as f32 * 18.0, s, 9.0))).collect(),
            Place::DryLake => vec![(Sort::Camp, 70.0, 1.0, 8.0), (Sort::Camp, 150.0, -1.0, 8.0)],
            Place::Square => (0..6).flat_map(|k| [-1.0f32, 1.0].map(|s| (Sort::Cafe, 34.0 + k as f32 * 14.0, s, 3.4))).collect(),
            Place::FrozenLake => (0..5).flat_map(|k| [-1.0f32, 1.0].map(|s| (Sort::Snowman, 50.0 + k as f32 * 26.0, s, 3.0))).chain([(Sort::Camp, 104.0, 1.0, 8.0)]).collect(),
            Place::Harbour => vec![(Sort::Crane, 60.0, -1.0, 13.0), (Sort::Crane, 110.0, -1.0, 13.0), (Sort::Crane, 78.0, 1.0, 13.0), (Sort::Crane, 130.0, 1.0, 13.0)],
            Place::CarPark => vec![(Sort::Sign, 30.0, -1.0, 2.6), (Sort::Sign, 30.0, 1.0, 2.6), (Sort::Sign, 112.0, 1.0, 2.6)],
            Place::Sawmill => (0..6).flat_map(|k| [-1.0f32, 1.0].map(|s| (Sort::Pile, 30.0 + k as f32 * 20.0, s, 5.0))).collect(),
            Place::Quarry => vec![(Sort::Mill, 84.0, 1.0, 9.0), (Sort::Mill, 120.0, -1.0, 9.0)],
            Place::Apron => vec![(Sort::Hall, 76.0, 1.0, 26.0), (Sort::Hall, 132.0, 1.0, 26.0), (Sort::Hall, 92.0, -1.0, 26.0), (Sort::Tower, 160.0, 1.0, 9.0), (Sort::Tower, 160.0, -1.0, 9.0)],
        };
        for (sort, along, side, room) in wishes {
            if along > long || sort == Sort::Tower && found.iter().any(|f| f.sort == Sort::Tower) {
                continue;
            }
            let side = side * plan.sign();
            let place = (0..5).find_map(|k| {
                let edge = [along - room * 0.7, along, along + room * 0.7].map(|a| plan.edge(a, side) * side).into_iter().fold(f32::MIN, f32::max);
                let p = plan.at(along, side * (edge + ROOM + room + k as f32 * 5.0), 0.0);
                let high = |q: Vec3| track.ground.high(q.x as f64, q.z as f64) as f32;
                let foot = p.with_y(high(p));
                let ring = (0..8).map(|i| p + Quat::from_rotation_y(i as f32 * TAU / 8.0) * Vec3::X * room * 0.9);
                let level = ring.clone().all(|q| (high(q) - foot.y).abs() < 0.5 + room * 0.10);
                let away = ring.clone().all(|q| track.ground.away(q.x as f64, q.z as f64) > ROOM as f64 - 1.0);
                let free = track.ground.things.iter().all(|t| t.foot.as_vec3().xz().distance(p.xz()) > room + t.radius as f32 + 0.4)
                    && found.iter().all(|f| f.place.translation.xz().distance(p.xz()) > (room + f.room) * if f.sort == sort { 0.92 } else { 1.0 })
                    && screens.iter().all(|s| s.at.xz().distance(p.xz()) > room + 9.0);
                let to = (plan.at(along, 0.0, 0.0) - p).with_y(0.0).normalize_or(Vec3::Z);
                (foot.y > 0.9 && level && away && free).then(|| Transform::from_translation(foot - Vec3::Y * 0.05).with_rotation(Quat::from_rotation_y(to.x.atan2(to.z))))
            });
            if let Some(place) = place {
                found.push(Site { sort, place, room });
            }
        }
    }
    found
}

/// Puts up what stands around the fields.
pub fn build(land: &mut Land, dice: &mut fastrand::Rng, track: &Track) {
    let cold = track.ground.land == Region::Winter;
    for (no, site) in sites(track).into_iter().enumerate() {
        let at = site.place;
        let v = |x: f32, y: f32, z: f32| at * Vec3::new(x, y, z);
        let shape = &mut land.things;
        let cloth = CLOTHS[no % CLOTHS.len()];
        match site.sort {
            Sort::Cabin => {
                // A hut to change in, with stripes.
                for k in 0..7 {
                    let x = -1.05 + k as f32 * 0.35;
                    slab(shape, &at, (x, 0.3, 0.0), (0.35, 2.3, 2.2), if k % 2 == 0 { paint(cloth.0, cloth.1, cloth.2) } else { paint(0.94, 0.92, 0.86) });
                }
                slab(shape, &at, (0.0, 0.0, 0.3), (2.7, 0.3, 3.2), wood(1.2));
                gable(shape, &at, (2.45, 2.2), (2.6, 3.5), 0.25, paint(cloth.0, cloth.1, cloth.2), paint(0.94, 0.92, 0.86));
                panel(shape, &(at * Transform::from_xyz(0.0, 0.0, 1.1)), (-0.42, 0.42), (0.3, 2.2), 0.03, paint(0.94, 0.92, 0.86));
            }
            Sort::Parasol => {
                parasol(shape, &at, cloth);
                for x in [-1.1f32, 1.1] {
                    slab(shape, &at, (x, 0.0, 0.2), (0.8, 0.12, 1.9), paint(cloth.1, cloth.2, cloth.0));
                }
                land.folk.person(dice, v(0.0, 0.0, 1.6), at.rotation * Vec3::Z, 0.3, Role::Stands, false, true);
            }
            Sort::Stand => {
                let long = 17.0f32;
                for row in 0..9 {
                    let (z, y) = (6.5 - row as f32 * 1.1, 1.0 + row as f32 * 0.62);
                    slab(shape, &at, (0.0, -1.2, z), (long, y + 1.2, 1.1), stone(0.36));
                    slab(shape, &at, (0.0, y + 0.18, z - 0.2), (long - 0.5, 0.08, 0.45), on([coral(), rgb(0.93, 0.90, 0.84)][(no / 2 + row / 3) % 2], Skin::Painted));
                    for k in 0..20 {
                        if dice.f32() < 0.42 {
                            let x = -long / 2.0 + 0.9 + k as f32 * 0.82;
                            land.folk.person(dice, v(x, y + 0.02, z - 0.1), at.rotation * Vec3::Z, x / long + 0.5, Role::Sits, cold, true);
                        }
                    }
                }
                slab(shape, &at, (0.0, 0.0, -3.0), (long, 9.4, 0.25), paint(0.16, 0.18, 0.21));
                for x in [-long / 2.0 + 0.2, long / 2.0 - 0.2] {
                    shape.tube(v(x, 0.0, -2.8), v(x, 10.2, -2.8), 0.16, steel());
                    shape.tube(v(x, 10.2, -2.8), v(x, 11.4, 5.6), 0.13, steel());
                }
                for (y, color) in [(0.0f32, paint(0.16, 0.18, 0.21)), (0.16, paint(0.92, 0.91, 0.87))] {
                    let q = [v(-long / 2.0, 10.2 + y, -3.2), v(-long / 2.0, 11.4 + y, 5.8), v(long / 2.0, 11.4 + y, 5.8), v(long / 2.0, 10.2 + y, -3.2)];
                    shape.quad(q, color);
                    shape.quad([q[3], q[2], q[1], q[0]], color);
                }
                slab(&mut land.glow, &at, (0.0, 11.15, 5.3), (long - 2.0, 0.06, 0.25), LinearRgba::WHITE);
                flag(shape, v(0.0, 11.4, 5.4), 3.4, at.rotation * Vec3::X, FLAGS[no % 4]);
                land.stands.push(v(0.0, 3.0, 2.0));
            }
            Sort::Camp => {
                places::van(shape, &(at * Transform::from_xyz(-4.6, 0.0, 0.0).with_rotation(Quat::from_rotation_y(0.4))), cloth);
                places::van(shape, &(at * Transform::from_xyz(5.0, 0.0, -1.0).with_rotation(Quat::from_rotation_y(-0.7))), CLOTHS[(no + 2) % 6]);
                for (x, z) in [(-2.0f32, 2.0f32), (2.0, 2.0), (2.0, 5.0), (-2.0, 5.0)] {
                    bar(shape, v(x, 0.0, z), v(x, 2.5, z), 0.05, steel());
                }
                taper(shape, &(at * Transform::from_xyz(0.0, 0.0, 3.5)), (2.5, 3.5), (4.6, 3.6), (0.3, 0.3), paint(0.93, 0.36, 0.10));
                slab(shape, &at, (0.0, 0.0, 3.4), (2.2, 0.8, 0.8), wood(1.2));
                for x in [-1.4f32, 0.2, 1.5] {
                    land.folk.person(dice, v(x, 0.0, 4.6), at.rotation * Vec3::Z, x * 0.2 + 0.5, Role::Stands, cold, true);
                }
                for x in [-6.4f32, 6.8] {
                    flag(shape, v(x, 0.0, 4.4), 6.5, at.rotation * Vec3::X, FLAGS[no % 4]);
                }
            }
            Sort::Cafe => places::cafe(shape, dice, &at),
            Sort::Snowman => {
                places::snowman(shape, dice, &at);
                flag(shape, v(1.8, 0.0, 0.0), 5.0, at.rotation * Vec3::X, FLAGS[no % 4]);
            }
            Sort::Crane => {
                let colors = [coral(), rgb(0.16, 0.34, 0.48), rgb(0.90, 0.88, 0.82)];
                land::crane(shape, at * Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::PI)), on(colors[no % 3], Skin::Painted), -24.0 - (no % 3) as f32 * 7.0);
            }
            Sort::Sign => {
                // A tall sign with a letter of light: here you park.
                shape.tube(v(0.0, -0.4, 0.0), v(0.0, 6.4, 0.0), 0.18, steel());
                slab(shape, &at, (0.0, 6.0, 0.0), (4.0, 5.2, 0.4), paint(0.05, 0.16, 0.42));
                for (row, bits) in glyph('P').into_iter().enumerate() {
                    for col in 0..5 {
                        if bits >> (4 - col) & 1 == 1 {
                            slab(&mut land.glow, &at, ((col as f32 - 2.0) * 0.58, 10.1 - row as f32 * 0.58, 0.24), (0.52, 0.52, 0.06), LinearRgba::WHITE);
                        }
                    }
                }
            }
            Sort::Pile => trunks(shape, &(at * Transform::from_rotation(Quat::from_rotation_y((no % 3) as f32 * 0.35))), 7, 5, 4.4),
            Sort::Mill => {
                // It breaks the stone, and a belt carries it onto a heap.
                let grey = on(LinearRgba::rgb(0.38, 0.33, 0.27), Skin::Concrete);
                for (x, z) in [(-2.4f32, -2.4f32), (2.4, -2.4), (2.4, 2.4), (-2.4, 2.4)] {
                    shape.tube(v(x, -0.5, z), v(x, 9.0, z), 0.22, steel());
                }
                taper(shape, &at, (5.0, 9.0), (3.0, 3.0), (6.0, 6.0), paint(0.88, 0.58, 0.10));
                slab(shape, &at, (0.0, 9.0, 0.0), (6.2, 3.0, 6.2), on(rgb(0.50, 0.54, 0.56), Skin::Roof));
                for z in [-0.6f32, 0.6] {
                    shape.tube(v(-7.4, 6.4, z), v(1.0, 3.6, z), 0.16, paint(0.88, 0.58, 0.10));
                }
                let belt = [v(1.0, 3.7, 0.55), v(1.0, 3.7, -0.55), v(-7.4, 6.5, -0.55), v(-7.4, 6.5, 0.55)];
                shape.quad(belt, dark());
                shape.quad([belt[3], belt[2], belt[1], belt[0]], dark());
                shape.tube(v(-5.0, -0.4, 0.0), v(-5.0, 5.5, 0.0), 0.18, steel());
                let p = v(-7.6, -0.4, 0.0);
                shape.lathe(p, p + Vec3::Y * 4.6, &[(0.0, 4.4), (0.55, 1.9), (0.92, 0.5), (1.0, 0.0)], 16, |_| grey);
            }
            Sort::Hall => {
                let mut hall = Shape::default();
                journeys::hall(&mut hall, Vec3::ZERO, no);
                // Its door is on +x.
                shape.add(hall, at * Transform::from_rotation(Quat::from_rotation_y(-FRAC_PI_2)));
            }
            Sort::Tower => journeys::tower(shape, at.translation),
        }
    }
}
