//! What lies around the track: the land with its trees, houses and rocks, islands and boats where there is a sea, and a
//! grandstand at the start.

use bevy::prelude::*;
use tenths_sim::ground::{Kind, Land as Region};
use tenths_sim::track::Track;

use crate::noise::{fbm2, rows, smoothstep};
use crate::road::{coral, pillar_nodes};
use crate::scenery::{self, balloon, crown, far_tree};
use crate::shape::{Shape, Skin, on, rgb};
use crate::terrain;

struct Island {
    at: Vec2,
    radius: f32,
    tall: f32,
    seed: f32,
}

#[derive(Default)]
pub struct Land {
    /// The land and the islands. They throw no shadows.
    pub ground: Shape,
    /// Houses, rocks, boats and the grandstand.
    pub things: Shape,
    /// Every tree in a few faces.
    pub woods: Shape,
    /// White light in roofs over the road.
    pub glow: Shape,
    /// Where a full tree stands: which one, place, height and turn.
    pub trees: Vec<(usize, Vec3, f32, f32)>,
    /// Hubs of the wind turbines and where they face.
    pub rotors: Vec<(Vec3, f32)>,
    /// How shallow the water is around the track, row by row, with the corner and size of that picture.
    pub chart: Vec<u8>,
    pub chart_at: Vec3,
}

pub const CHART: usize = 1024;

impl Island {
    /// Height of the ground, well below zero out at sea.
    fn high(&self, p: Vec2) -> f32 {
        let d = p - self.at;
        let far = d.length();
        if far > self.radius * 1.9 + 30.0 {
            return -9.0;
        }
        let way = d / far.max(0.01);
        let edge = 0.72 + 0.56 * fbm2(way * 1.3 + self.seed, 3);
        let rough = fbm2(p / 17.0 + self.seed, 4) - 0.5;
        let inside = 1.0 - far / (self.radius * edge);
        if inside < 0.0 {
            // The beach goes on under water.
            return (inside * self.radius * 0.42 + rough * 1.2).clamp(-9.0, 0.0);
        }
        let step = |a: f32, b: f32| smoothstep(a, b, inside + rough * 0.16);
        // On one side cliffs in steps, on the other a slope down to the water.
        let steep = smoothstep(0.40, 0.62, fbm2(way * 1.1 + self.seed * 1.7 + 4.0, 2));
        let cliffs = step(0.02, 0.09) * 0.46 + step(0.20, 0.27) * 0.30 + step(0.45, 0.58) * 0.24;
        let slope = smoothstep(0.0, 0.9, inside).powf(0.8);
        let small = (fbm2(p / 6.0 + self.seed, 3) - 0.5) * 1.6 * smoothstep(0.0, 0.25, inside);
        self.tall * (slope + (cliffs - slope) * steep) * (1.0 + rough * 0.5) + small + inside * 0.8
    }

    fn mesh(&self, shape: &mut Shape, most: usize) {
        let reach = self.radius * 1.36;
        let count = ((reach * 0.95) as usize).clamp(26, most);
        let cell = reach * 2.0 / count as f32;
        let columns = count + 1;
        let place = |i: usize| self.at - reach + Vec2::new((i % columns) as f32, (i / columns) as f32) * cell;
        let high: Vec<f32> = (0..columns * columns).map(|i| self.high(place(i))).collect();
        let points: Vec<_> = (0..columns * columns)
            .map(|i| {
                let p = place(i);
                let e = (cell * 0.5).min(1.2);
                let slope = |d: Vec2| (self.high(p + d) - self.high(p - d)) / (2.0 * e);
                let n = Vec3::new(-slope(Vec2::X * e), 1.0, -slope(Vec2::Y * e)).normalize();
                (Vec3::new(p.x, high[i], p.y), n, on(LinearRgba::BLACK, Skin::Land), Vec2::ZERO)
            })
            .collect();
        // Rows run towards +z, so the faces are turned over to look up.
        let mirrored: Vec<_> = (0..columns).flat_map(|y| (0..columns).rev().map(move |x| y * columns + x)).map(|i| points[i]).collect();
        shape.net(&mirrored, columns, |i| {
            let at = |i: usize| mirrored[i].0.y;
            at(i).max(at(i + 1)).max(at(i + columns)).max(at(i + columns + 1)) > -2.5
        });
    }
}

pub fn build(track: &Track) -> Land {
    let mut dice = fastrand::Rng::with_seed(track.seed ^ 0x15_1a_4d);
    let mut land = Land::default();
    let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
    for n in &track.nodes {
        let p = Vec2::new(n.pos.x as f32, n.pos.z as f32);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let clear = |p: Vec2, room: f32| {
        track.nodes.iter().step_by(3).all(|n| Vec2::new(n.pos.x as f32, n.pos.z as f32).distance_squared(p) > room * room)
    };
    let ground = &track.ground;
    let region = ground.land;
    land.ground = terrain::build(track);
    let mut count = 0;
    for t in &ground.things {
        match t.kind {
            Kind::Rock => scenery::rock(&mut land.things, t),
            Kind::House => scenery::house(&mut land.things, region, t),
            Kind::Tree => {
                count += 1;
                far_tree(&mut land.woods, region, t, count);
                if region != Region::Canyon {
                    let which = count % 3 + crown(region, count).map_or(0, |c| 3 + c * 3);
                    land.trees.push((which, t.foot.as_vec3() - Vec3::Y * 0.2, t.tall as f32, t.turn as f32));
                }
            }
        }
    }
    scenery::cover(&mut land.things, &mut land.glow, track);
    let sea = matches!(region, Region::Coast | Region::City);
    if !sea {
        let colors = [[rgb(0.88, 0.26, 0.18), rgb(0.95, 0.92, 0.84)], [rgb(0.12, 0.45, 0.48), rgb(0.95, 0.78, 0.30)], [rgb(0.93, 0.62, 0.20), rgb(0.62, 0.17, 0.20)]];
        for color in colors {
            let p = track.nodes[dice.usize(0..track.nodes.len())].pos.as_vec3();
            let out = Vec2::from_angle(dice.f32() * 6.3) * (90.0 + dice.f32() * 130.0);
            balloon(&mut land.things, p + Vec3::new(out.x, 46.0 + dice.f32() * 45.0, out.y), 17.0, color);
        }
    }

    let water = |p: Vec2, room: f32| {
        (0..8).all(|i| {
            let q = p + Vec2::from_angle(i as f32 * 0.785) * room;
            ground.high(q.x as f64, q.y as f64) < -4.5
        })
    };
    let mut islands: Vec<Island> = Vec::new();
    // Sea stacks and small islands between the road, wooded ones around it, big ones further out.
    for (want, reach, size, tall) in [
        (7, 60.0, (4.0, 8.0), (9.0, 17.0)),
        (15, 120.0, (13.0, 40.0), (6.0, 15.0)),
        (13, 560.0, (60.0, 140.0), (16.0, 52.0)),
    ] {
        let mut made = 0;
        for _ in 0..500 {
            if made == want || !sea {
                break;
            }
            let p = lo - reach + (hi - lo + reach * 2.0) * Vec2::new(dice.f32(), dice.f32());
            let radius = size.0 + (size.1 - size.0) * dice.f32().powf(1.3);
            let apart = islands.iter().all(|i| i.at.distance(p) > (radius + i.radius) * 1.15);
            if apart && clear(p, radius * 1.36 + 13.0) && water(p, radius * 1.36) {
                made += 1;
                islands.push(Island { at: p, radius, tall: tall.0 + (tall.1 - tall.0) * dice.f32(), seed: dice.f32() * 90.0 });
            }
        }
    }
    let near = islands.len();
    let middle = (lo + hi) / 2.0;
    for i in 0..if sea { 13 } else { 0 } {
        let a = (i as f32 + dice.f32() * 0.7) / 13.0 * std::f32::consts::TAU;
        let far = 1500.0 + dice.f32() * 500.0;
        let at = middle + Vec2::new(a.cos(), a.sin()) * far;
        if !water(at, 200.0) {
            continue;
        }
        islands.push(Island {
            at,
            radius: 190.0 + dice.f32() * 230.0,
            tall: 55.0 + dice.f32() * 120.0,
            seed: dice.f32() * 90.0,
        });
    }

    let mut lighthouse = false;
    let mut turbines = 0;
    for (i, island) in islands.iter().enumerate() {
        island.mesh(&mut land.ground, if i < near { 70 } else { 44 });
        if i >= near {
            continue;
        }
        let top = Vec3::new(island.at.x, island.high(island.at), island.at.y);
        if !lighthouse && (18.0..34.0).contains(&island.radius) {
            lighthouse = true;
            tower(&mut land.things, top - Vec3::Y * 0.5);
        }
        if island.radius > 70.0 && turbines < 3 {
            turbines += 1;
            for k in 0..3 {
                let p = island.at + Vec2::from_angle(k as f32 * 2.1 + island.seed) * island.radius * 0.45;
                let foot = Vec3::new(p.x, island.high(p) - 1.0, p.y);
                let hub = foot + Vec3::Y * 58.0;
                let white = on(rgb(0.86, 0.87, 0.87), Skin::Painted);
                land.things.lathe(foot, hub, &[(0.0, 2.0), (0.5, 1.45), (1.0, 1.0)], 14, |_| white);
                let nose = Transform::from_translation(hub + Vec3::Y * 0.8).with_rotation(Quat::from_rotation_y(0.5));
                land.things.cuboid(nose, Vec3::new(2.0, 2.0, 6.0), white);
                land.rotors.push((nose * Vec3::new(0.0, 0.0, 3.5), 0.5));
            }
        }
        let far_away = !clear(island.at, island.radius + 170.0);
        let count = (island.radius * if far_away { 1.5 } else { 2.2 }) as usize;
        for _ in 0..count {
            let p = island.at + Vec2::from_angle(dice.f32() * 6.3) * dice.f32().sqrt() * island.radius * 0.95;
            let (h, e) = (island.high(p), 1.3);
            let steep = (island.high(p + Vec2::X * e) - h).abs().max((island.high(p + Vec2::Y * e) - h).abs()) / e;
            let wood = fbm2(p / 42.0 + island.seed, 2) > 0.44;
            let open = !(lighthouse && p.distance(island.at) < 7.0) && !(island.radius > 70.0 && steep > 0.8);
            if h < 2.6 || steep > 0.75 || !wood || !open {
                continue;
            }
            let tall = 6.0 + dice.f32().powf(1.4) * 9.0;
            let foot = Vec3::new(p.x, h - 0.3, p.y);
            let turn = dice.f32() * 6.3;
            scenery::far_spruce(&mut land.woods, foot, tall, turn);
            if far_away {
                land.trees.push((dice.usize(0..3), foot, tall, turn));
            }
        }
    }
    for _ in 0..if sea { 24 } else { 0 } {
        let p = lo - 90.0 + (hi - lo + 180.0) * Vec2::new(dice.f32(), dice.f32());
        if clear(p, 16.0) && water(p, 9.0) && islands.iter().all(|i| i.at.distance(p) > i.radius * 1.4 + 8.0) {
            boat(&mut land.things, Vec3::new(p.x, 0.0, p.y), dice.f32() * 6.0, if dice.bool() { coral() } else { rgb(0.93, 0.92, 0.88) });
        }
    }
    grandstand(&mut land.things, &mut dice, track, &clear);

    let size = (hi - lo).max_element() + 420.0;
    let corner = middle - size / 2.0;
    let feet: Vec<Vec2> = pillar_nodes(track)
        .into_iter()
        .map(|i| track.nodes[i].pos)
        .filter(|p| ground.high(p.x, p.z) < 0.5)
        .map(|p| Vec2::new(p.x as f32, p.z as f32))
        .collect();
    land.chart = vec![0; CHART * CHART];
    land.chart_at = corner.extend(size);
    rows(&mut land.chart, CHART, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            let p = corner + Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / CHART as f32 * size;
            let ground = islands[..near].iter().map(|i| i.high(p)).fold(ground.high(p.x as f64, p.y as f64) as f32, f32::max);
            let foot = feet.iter().map(|f| f.distance(p)).fold(99.0, f32::min);
            let shore = (1.0 + ground / 9.0).clamp(0.0, 1.0);
            *out = (shore.max((1.0 - (foot - 1.6) / 2.4).clamp(0.0, 0.93)) * 255.0) as u8;
        }
    });
    land
}

/// One spruce, a metre high: whorls of branches around a stem, each branch a picture on a bent sheet.
pub fn spruce(seed: u64) -> Mesh {
    let mut dice = fastrand::Rng::with_seed(seed);
    let mut shape = Shape::default();
    let bark = on(LinearRgba::WHITE, Skin::Leaf);
    let wood = Vec2::new(0.5, 0.7);
    for i in 0..5 {
        let (a, b) = (i as f32 * 1.2566, (i + 1) as f32 * 1.2566);
        let v = |t: f32, y: f32| Vec3::new(t.cos() * 0.014 * (1.02 - y), y, -t.sin() * 0.014 * (1.02 - y));
        let n = |t: f32| Vec3::new(t.cos(), 0.0, -t.sin());
        shape.smooth_quad([v(a, 0.0), v(b, 0.0), v(b, 1.0), v(a, 1.0)], [n(a), n(b), n(b), n(a)], [wood; 4], bark);
    }
    let whorls = 19;
    for w in 0..whorls {
        let t = w as f32 / (whorls - 1) as f32;
        let y = 0.10 + t * 0.86;
        let long = (0.235 * (1.0 - t).powf(0.85) + 0.022) * (0.88 + dice.f32() * 0.24);
        let count = if t < 0.6 { 7 } else { 5 };
        let offset = dice.f32() * 6.3;
        for i in 0..count {
            let a = offset + (i as f32 + dice.f32() * 0.5) / count as f32 * std::f32::consts::TAU;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let side = Vec3::Y.cross(out);
            let droop = 0.55 - t * 0.75;
            let wide = long * 0.66 + 0.012;
            let light = 0.72 + 0.5 * t + dice.f32() * 0.25;
            let green = on(LinearRgba::rgb(light, light, light), Skin::Leaf);
            // Two pieces, so the branch bends down and up again at its end.
            let spine = [
                Vec3::Y * (y + 0.012),
                Vec3::Y * (y - long * droop * 0.55) + out * long * 0.55,
                Vec3::Y * (y - long * droop * 0.75) + out * long,
            ];
            for k in 0..2 {
                let (p, q) = (spine[k], spine[k + 1]);
                let v = [1.0 - k as f32 * 0.5, 0.5 - k as f32 * 0.5];
                let sag = Vec3::Y * wide * 0.22;
                // Lit like a round tree and not like single sheets.
                let n = |p: Vec3, s: f32| (out * 0.75 + side * s * 0.45 + Vec3::Y * 0.65 + p * 0.0).normalize();
                for s in [-1.0f32, 1.0] {
                    let corners = [p, p + side * s * wide - sag, q + side * s * wide - sag, q];
                    let uv = [Vec2::new(0.5, v[0]), Vec2::new(0.5 + s * 0.5, v[0]), Vec2::new(0.5 + s * 0.5, v[1]), Vec2::new(0.5, v[1])];
                    shape.smooth_quad(corners, [n(p, 0.0), n(p, s), n(q, s), n(q, 0.0)], uv, green);
                }
            }
        }
    }
    shape.mesh()
}

/// Three blades around the z axis.
pub fn rotor() -> Mesh {
    let mut shape = Shape::default();
    let white = on(rgb(0.88, 0.89, 0.89), Skin::Painted);
    shape.lathe(Vec3::NEG_Z * 0.8, Vec3::Z * 1.2, &[(0.0, 1.1), (0.6, 1.0), (1.0, 0.1)], 12, |_| white);
    for i in 0..3 {
        let turn = Quat::from_rotation_z(i as f32 * std::f32::consts::TAU / 3.0);
        let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z);
        let blade = [
            v(-0.35, 0.8, -0.3), v(0.35, 0.8, -0.3), v(0.35, 0.8, 0.3), v(-0.35, 0.8, 0.3),
            v(-0.1, 27.0, -0.05), v(0.12, 27.0, -0.05), v(0.12, 27.0, 0.05), v(-0.1, 27.0, 0.05),
        ];
        let wide = [v(-0.4, 6.0, -0.2), v(1.3, 6.0, -0.2), v(1.3, 6.0, 0.15), v(-0.4, 6.0, 0.15)];
        shape.hexa([blade[3], blade[2], blade[1], blade[0], wide[3], wide[2], wide[1], wide[0]], white);
        shape.hexa([wide[3], wide[2], wide[1], wide[0], blade[7], blade[6], blade[5], blade[4]], white);
    }
    shape.mesh()
}

fn tower(shape: &mut Shape, p: Vec3) {
    let (white, red, black) = (on(rgb(0.90, 0.89, 0.85), Skin::Painted), on(coral(), Skin::Painted), on(rgb(0.13, 0.14, 0.16), Skin::Painted));
    shape.lathe(p - Vec3::Y * 2.0, p + Vec3::Y * 1.2, &[(0.0, 4.2), (1.0, 4.0), (1.0, 0.0)], 24, |_| on(LinearRgba::rgb(0.36, 0.35, 0.33), Skin::Concrete));
    for i in 0..5 {
        let wide = |i: usize| 2.7 - i as f32 * 0.24;
        let low = p + Vec3::Y * (1.2 + i as f32 * 3.7);
        shape.lathe(low, low + Vec3::Y * 3.7, &[(0.0, wide(i)), (1.0, wide(i + 1))], 24, |_| if i % 2 == 0 { white } else { red });
    }
    let deck = p + Vec3::Y * 19.7;
    shape.lathe(deck, deck + Vec3::Y * 0.35, &[(0.0, 1.5), (0.05, 2.3), (0.95, 2.3), (1.0, 0.0)], 24, |_| black);
    for i in 0..14 {
        let a = i as f32 / 14.0 * std::f32::consts::TAU;
        let q = deck + Vec3::new(a.cos() * 2.2, 0.3, a.sin() * 2.2);
        shape.tube(q, q + Vec3::Y * 1.0, 0.035, black);
    }
    shape.lathe(deck, deck + Vec3::Y * 2.5, &[(0.1, 1.05), (1.0, 1.05)], 16, |_| on(LinearRgba::rgb(0.9, 0.75, 0.45), Skin::Painted));
    shape.lathe(deck + Vec3::Y * 2.5, deck + Vec3::Y * 4.4, &[(0.0, 1.55), (0.45, 1.0), (0.8, 0.25), (1.0, 0.04)], 20, |_| red);
}

fn boat(shape: &mut Shape, p: Vec3, turn: f32, sail: LinearRgba) {
    let t = Transform::from_translation(p).with_rotation(Quat::from_rotation_y(turn) * Quat::from_rotation_z(0.10));
    let hull = on(rgb(0.93, 0.93, 0.91), Skin::Painted);
    let ribs = 12;
    for k in 0..ribs {
        let rib = |k: usize| -> Vec<Vec3> {
            let s = k as f32 / ribs as f32;
            let z = 4.2 - s * 9.6;
            let wide = 1.55 * (1.0 - (s * 1.02).powf(2.6)).max(0.0).sqrt() * (0.78 + 0.22 * (s * 3.0).min(1.0));
            let deck = 0.95 + s * s * 0.5;
            [(1.0, deck), (0.93, 0.45), (0.62, -0.1), (0.0, -0.45), (-0.62, -0.1), (-0.93, 0.45), (-1.0, deck)]
                .into_iter()
                .map(|(x, y)| t * Vec3::new(x * wide, y, z))
                .collect()
        };
        let (a, b) = (rib(k), rib(k + 1));
        for i in 0..6 {
            shape.quad([a[i], a[i + 1], b[i + 1], b[i]], if i == 0 || i == 5 { on(coral(), Skin::Painted) } else { hull });
        }
        shape.quad([a[6], a[0], b[0], b[6]], on(rgb(0.62, 0.45, 0.30), Skin::Painted));
    }
    shape.tube(t * Vec3::new(0.0, 0.8, 0.4), t * Vec3::new(0.0, 13.0, 0.4), 0.07, on(rgb(0.8, 0.8, 0.8), Skin::Steel));
    // Sails full of wind.
    for (foot, clew, head) in [((0.0, 1.9, 0.5), (-0.9, 1.9, 4.4), (0.0, 12.6, 0.5)), ((-0.7, 1.7, 0.2), (0.0, 1.5, -5.0), (0.0, 11.4, 0.2))] {
        let [foot, clew, head] = [foot, clew, head].map(|(x, y, z)| Vec3::new(x, y, z));
        let at = |u: f32, v: f32| {
            let p = foot.lerp(clew, u * (1.0 - v)).lerp(foot.lerp(head, v) + (clew - foot) * u * (1.0 - v), 1.0);
            t * (p + Vec3::NEG_X * (u * (1.0 - u) + v * (1.0 - v)) * 1.1)
        };
        for i in 0..5 {
            for j in 0..6 {
                let (u, v, d, e) = (i as f32 / 5.0, j as f32 / 6.0, 0.2, 1.0 / 6.0);
                let q = [at(u, v), at(u + d, v), at(u + d, v + e), at(u, v + e)];
                let cloth = on(sail, Skin::Painted);
                shape.quad(q, cloth);
                shape.quad([q[3], q[2], q[1], q[0]], cloth);
            }
        }
    }
}

/// Seats full of people beside the start, on their own piles.
fn grandstand(shape: &mut Shape, dice: &mut fastrand::Rng, track: &Track, clear: &dyn Fn(Vec2, f32) -> bool) {
    let start = &track.start;
    let (p, f, r) = (start.pos.as_vec3() + start.fwd.as_vec3() * 14.0, start.fwd.as_vec3(), start.right().as_vec3());
    let long = 34.0;
    let Some(side) = [1.0f32, -1.0].into_iter().find(|side| {
        // The road at the start itself is always close; anything else there means there is no room.
        [-15.0, 0.0, 15.0].into_iter().all(|along| {
            let q = p + r * *side * 21.0 + f * along;
            clear(Vec2::new(q.x, q.z), 11.0)
        })
    }) else {
        return;
    };
    let v = |x: f32, y: f32, z: f32| p + r * side * x + Vec3::Y * y + f * z;
    let grey = on(LinearRgba::rgb(0.36, 0.35, 0.33), Skin::Concrete);
    let dark = on(rgb(0.16, 0.18, 0.21), Skin::Painted);
    let steel = on(LinearRgba::rgb(0.40, 0.42, 0.44), Skin::Steel);
    let turn = Transform::from_translation(Vec3::ZERO).looking_to(f, Vec3::Y).rotation;
    let slab = |shape: &mut Shape, at: Vec3, size: Vec3, color: LinearRgba| {
        shape.cuboid(Transform::from_translation(at).with_rotation(turn), size, color);
    };
    let rows = 8;
    for row in 0..rows {
        let (x, y) = (12.0 + row as f32 * 1.15, -0.6 + row as f32 * 0.62);
        slab(shape, v(x, y / 2.0 - 0.6, 0.0), Vec3::new(1.15, y + 1.2, long), grey);
        slab(shape, v(x + 0.25, y + 0.22, 0.0), Vec3::new(0.45, 0.08, long - 0.6), on(coral(), Skin::Painted));
        let seats = (long / 0.72) as usize;
        for s in 0..seats {
            if dice.f32() < 0.22 {
                continue;
            }
            let z = -long / 2.0 + 0.6 + s as f32 * 0.70 + dice.f32() * 0.12;
            let shirt = [rgb(0.85, 0.22, 0.15), rgb(0.92, 0.90, 0.86), rgb(0.14, 0.30, 0.52), rgb(0.93, 0.70, 0.22), rgb(0.12, 0.13, 0.15), rgb(0.25, 0.55, 0.50)][dice.usize(0..6)];
            let stand = if dice.f32() < 0.25 { 0.35 } else { 0.0 };
            let q = v(x + 0.2, y + 0.55 + stand, z);
            shape.lathe(q - Vec3::Y * 0.35, q + Vec3::Y * 0.28, &[(0.0, 0.17), (0.7, 0.22), (1.0, 0.08)], 6, |_| on(shirt, Skin::Painted));
            let skin = [rgb(0.90, 0.72, 0.60), rgb(0.62, 0.44, 0.33), rgb(0.80, 0.60, 0.47)][dice.usize(0..3)];
            shape.lathe(q + Vec3::Y * 0.26, q + Vec3::Y * 0.56, &[(0.0, 0.05), (0.3, 0.12), (0.7, 0.12), (1.0, 0.02)], 6, |_| on(skin, Skin::Painted));
        }
    }
    let (back, high) = (12.0 + rows as f32 * 1.15, rows as f32 * 0.62);
    slab(shape, v(back + 0.1, high / 2.0 + 0.4, 0.0), Vec3::new(0.18, high + 3.0, long), dark);
    for i in 0..5 {
        let z = -long / 2.0 + 0.8 + i as f32 * (long - 1.6) / 4.0;
        shape.tube(v(back, -1.0, z), v(back, high + 4.6, z), 0.14, steel);
        shape.tube(v(back, high + 4.6, z), v(back - 8.5, high + 5.6, z), 0.11, steel);
        shape.tube(v(back, high + 2.4, z), v(back - 4.0, high + 5.0, z), 0.07, steel);
        for x in [13.0, back - 1.0] {
            let foot = v(x, 0.0, z);
            shape.lathe(Vec3::new(foot.x, -3.0, foot.z), foot, &[(0.0, 0.6), (1.0, 0.6)], 12, |_| grey);
        }
    }
    let (a, b) = (v(back + 0.6, high + 4.75, 0.0), v(back - 9.0, high + 5.85, 0.0));
    let half = f * long / 2.0;
    for (up, color) in [(0.0, dark), (0.14, on(rgb(0.90, 0.89, 0.85), Skin::Painted))] {
        let q = [a - half, a + half, b + half, b - half].map(|p| p + Vec3::Y * up);
        shape.quad(q, color);
        shape.quad([q[3], q[2], q[1], q[0]], color);
    }
}
