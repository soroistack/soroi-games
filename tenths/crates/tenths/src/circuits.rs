//! The big things of the three lands with circuits, what hangs over their roads, and the pits beside the line.

use std::f32::consts::TAU;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use tenths_sim::ground::Land;
use tenths_sim::track::{Node, Track, WALL_HEIGHT};

use crate::camera::Eye;
use crate::game::Seen;
use crate::land::{self, FLAGS, flag};
use crate::moving::beam;
use crate::noise::smoothstep;
use crate::plane;
use crate::road::{Road, at, coral};
use crate::scenery::{balloon, heap, hood};
use crate::shape::{Shape, Skin, on, rgb};

pub struct CircuitsPlugin;

impl Plugin for CircuitsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, act);
    }
}

/// What a big thing does all day.
#[derive(Component, Clone, Copy, Serialize, Deserialize)]
pub enum Act {
    /// A dish that turns on its foot, in step with all others.
    Turn(Vec3),
    /// A cabin that goes around on a rope between two stations. The last number is how far around it is at the start.
    Glide(Vec3, Vec3, f32),
    /// A balloon in a light wind.
    Drift(Vec3, f32),
    Bird(Bird),
    /// One square of a cloud of petals that is wherever you look from.
    Petals(i32, i32),
    /// The plane that starts beside the cars, and where its nose wheel stands before that.
    Plane(plane::Part, Vec3),
}

/// A bird that stands in the water until a car comes, flies a round and lands where it was.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Bird {
    home: Vec3,
    /// Its round leads along this and then to the right of it.
    way: Vec3,
    late: f32,
    part: Part,
    since: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Part {
    Standing,
    Flying,
    Wings,
}

/// Seconds of one round.
const ROUND: f32 = 22.0;
const PETALS: f32 = 36.0;
/// How far the two ropes of a cable car are from the middle.
const APART: f32 = 3.2;

fn rope(from: Vec3, to: Vec3, t: f32, side: f32) -> Vec3 {
    let right = (to - from).with_y(0.0).normalize().cross(Vec3::Y);
    from.lerp(to, t) + right * side * APART - Vec3::Y * from.distance(to) * 0.12 * t * (1.0 - t)
}

fn act(
    time: Res<Time>,
    cars: Query<&Seen>,
    eyes: Query<(&Eye, &Transform), Without<Act>>,
    mut things: Query<(&mut Act, &mut Transform, &mut Visibility)>,
) {
    let t = time.elapsed_secs();
    let tick = cars.iter().map(|c| c.tick).fold(0.0, f64::max);
    for (mut act, mut place, mut shown) in &mut things {
        match &mut *act {
            Act::Turn(foot) => *place = Transform::from_translation(*foot).with_rotation(Quat::from_rotation_y(t * 0.03)),
            Act::Glide(from, to, late) => {
                let around = (t * 5.5 / from.distance(*to) + *late).rem_euclid(2.0);
                let (s, side) = if around < 1.0 { (around, 1.0) } else { (2.0 - around, -1.0) };
                let swing = Quat::from_rotation_z((t * 0.9 + *late * 9.0).sin() * 0.035);
                let way = Transform::IDENTITY.looking_to((*to - *from).with_y(0.0), Vec3::Y).rotation;
                *place = Transform::from_translation(rope(*from, *to, s, side)).with_rotation(way * swing);
            }
            Act::Drift(middle, late) => {
                let off = Vec3::new((t * 0.020 + *late).sin() * 26.0, (t * 0.047 + *late * 2.0).sin() * 5.0, (t * 0.017 + *late).cos() * 26.0);
                *place = Transform::from_translation(*middle + off).with_rotation(Quat::from_rotation_y(t * 0.03 + *late));
            }
            Act::Bird(bird) => fly(bird, t, &cars, &mut place, &mut shown),
            Act::Plane(part, foot) => plane::fly(*part, *foot, tick, t, &mut place, &mut shown),
            Act::Petals(i, j) => {
                let Some((_, eye)) = eyes.iter().find(|(e, _)| e.0 == 0) else { continue };
                let wind = Vec2::new(t * 1.3, t * 0.55);
                let corner = (((eye.translation.xz() - wind) / PETALS).floor() + Vec2::new(*i as f32, *j as f32)) * PETALS + wind;
                *place = Transform::from_xyz(corner.x, eye.translation.y - 1.0 + (t * 0.6 + *i as f32 * 1.9 + *j as f32).sin() * 0.6, corner.y);
            }
        }
    }
}

fn fly(bird: &mut Bird, t: f32, cars: &Query<&Seen>, place: &mut Transform, shown: &mut Mut<Visibility>) {
    if bird.since.is_none() && cars.iter().any(|c| c.speed > 6.0 && c.pos.distance(bird.home) < 62.0) {
        bird.since = Some(t);
    }
    let s = bird.since.map_or(0.0, |since| t - since - bird.late);
    if s > ROUND {
        bird.since = None;
    }
    let up = s > 0.0 && s <= ROUND;
    shown.set_if_neq(if up == (bird.part == Part::Standing) { Visibility::Hidden } else { Visibility::Inherited });
    if !up {
        *place = Transform::from_translation(bird.home).with_rotation(Quat::from_rotation_y(bird.late * 9.0));
        return;
    }
    let u = smoothstep(0.0, 1.0, s / ROUND);
    let a = u * TAU;
    let right = bird.way.cross(Vec3::Y);
    let high = 1.1 + 16.0 * smoothstep(0.0, 0.2, u) * (1.0 - smoothstep(0.8, 1.0, u));
    let to = bird.way * a.cos() * 70.0 + right * a.sin() * 45.0;
    *place = Transform::from_translation(bird.home + bird.way * a.sin() * 70.0 + right * (1.0 - a.cos()) * 45.0 + Vec3::Y * high).looking_to(to, Vec3::Y);
    if bird.part == Part::Wings {
        let beat = (s * 11.0 + bird.late * 7.0).sin();
        place.scale.y = if beat.abs() < 0.05 { 0.05 } else { beat };
    }
}

pub fn spawn(commands: &mut Commands, sights: &[(Handle<Mesh>, Vec<Act>)], material: impl Bundle + Clone, mark: impl Bundle + Clone) {
    for (mesh, acts) in sights {
        for act in acts {
            let mut one = commands.spawn((mark.clone(), *act, Mesh3d(mesh.clone()), material.clone()));
            if !matches!(act, Act::Turn(_) | Act::Plane(..)) {
                one.insert(NotShadowCaster);
            }
        }
    }
}

fn painted(r: f32, g: f32, b: f32) -> LinearRgba {
    on(rgb(r, g, b), Skin::Painted)
}

fn white() -> LinearRgba {
    painted(0.90, 0.90, 0.88)
}

fn steel() -> LinearRgba {
    on(LinearRgba::rgb(0.36, 0.38, 0.40), Skin::Steel)
}

/// Finds places on the land around a track.
struct Finder<'a> {
    track: &'a Track,
    dice: fastrand::Rng,
    lo: Vec2,
    hi: Vec2,
}

impl Finder<'_> {
    fn new(track: &Track) -> Finder<'_> {
        let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
        for n in &track.nodes {
            let p = n.pos.as_vec3().xz();
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        Finder { track, dice: fastrand::Rng::with_seed(track.seed ^ 0x0c17), lo, hi }
    }

    fn middle(&self) -> Vec2 {
        (self.lo + self.hi) / 2.0
    }

    fn high(&self, p: Vec2) -> f32 {
        self.track.ground.high(p.x as f64, p.y as f64) as f32
    }

    /// Metres to the middle of the nearest road.
    fn road(&self, p: Vec2) -> f32 {
        self.track.nodes.iter().step_by(3).map(|n| n.pos.as_vec3().xz().distance_squared(p)).fold(f32::MAX, f32::min).sqrt()
    }

    /// How much higher one side of a round place is than another.
    fn uneven(&self, p: Vec2, r: f32) -> f32 {
        let (mut low, mut top) = (f32::MAX, f32::MIN);
        for i in 0..8 {
            let h = self.high(p + Vec2::from_angle(i as f32 * TAU / 8.0) * r);
            (low, top) = (low.min(h), top.max(h));
        }
        top - low
    }

    /// Whether no tree, rock or house stands within this distance.
    fn free(&self, p: Vec2, r: f32) -> bool {
        self.track.ground.things.iter().all(|t| Vec2::new(t.foot.x as f32, t.foot.z as f32).distance(p) > r + t.radius as f32)
    }

    /// The place with the most points. It gets the place, its height and how far the road is.
    fn best(&mut self, reach: f32, free: f32, points: impl Fn(&Finder, Vec2, f32, f32) -> Option<f32>) -> Option<Vec3> {
        let mut best: Option<(f32, Vec3)> = None;
        let start = self.track.start.pos.as_vec3().xz();
        for _ in 0..1400 {
            let p = self.lo - reach + (self.hi - self.lo + reach * 2.0) * Vec2::new(self.dice.f32(), self.dice.f32());
            // The stands and the pits are there.
            if p.distance(start) < 85.0 {
                continue;
            }
            let (high, road) = (self.high(p), self.road(p));
            let Some(score) = points(self, p, high, road) else { continue };
            if best.is_none_or(|b| score > b.0) && self.free(p, free) {
                best = Some((score, Vec3::new(p.x, high, p.y)));
            }
        }
        best.map(|b| b.1)
    }
}

/// Everything big that stands or moves around a track in one of the three lands.
pub fn build(land: &mut land::Land, track: &Track) {
    if track.ground.land == Land::Blossom {
        let all = (-1..=1).flat_map(|i| (-1..=1).map(move |j| Act::Petals(i, j))).collect();
        land.sights.push((petals(), all));
    }
    let mut finder = Finder::new(track);
    match track.ground.land {
        Land::Blossom => blossom(land, &mut finder),
        Land::Salt => salt(land, &mut finder),
        Land::Summit => summit(land, &mut finder),
        _ => {}
    }
}

fn petals() -> Shape {
    let mut dice = fastrand::Rng::with_seed(61);
    let mut shape = Shape::default();
    for _ in 0..90 {
        let p = Vec3::new(dice.f32() * PETALS, dice.f32() * 11.0 - 2.5, dice.f32() * PETALS);
        let (a, b) = Vec3::new(dice.f32() - 0.5, dice.f32() - 0.5, dice.f32() - 0.5).normalize_or(Vec3::Y).any_orthonormal_pair();
        let (a, b) = (a * 0.055, b * 0.038);
        let color = on(LinearRgba::rgb(0.88, 0.50 + dice.f32() * 0.22, 0.60 + dice.f32() * 0.14), Skin::Painted);
        let q = [p - a, p + b, p + a, p - b];
        shape.smooth_quad(q, [Vec3::Y; 4], [Vec2::ZERO; 4], color);
        shape.smooth_quad([q[3], q[2], q[1], q[0]], [Vec3::Y; 4], [Vec2::ZERO; 4], color);
    }
    shape
}

// Blossom

/// A paper lantern under a hook.
fn lantern(solid: &mut Shape, hook: Vec3, size: f32, red: bool) {
    let dark = painted(0.16, 0.07, 0.06);
    let v = |y: f32| hook - Vec3::Y * y * size;
    solid.lathe(v(0.16), v(0.0), &[(0.0, 0.26 * size), (0.6, 0.26 * size), (1.0, 0.02)], 7, |_| dark);
    solid.lathe(v(1.28), v(1.16), &[(0.0, 0.0), (0.0, 0.24 * size), (1.0, 0.24 * size)], 7, |_| dark);
    let paper = on(if red { rgb(1.0, 0.17, 0.035) } else { rgb(1.0, 0.56, 0.17) }, Skin::Paper);
    solid.lathe(v(1.17), v(0.14), &[(0.0, 0.24 * size), (0.22, 0.42 * size), (0.5, 0.49 * size), (0.78, 0.42 * size), (1.0, 0.24 * size)], 9, |_| paper);
}

fn blossom(land: &mut land::Land, finder: &mut Finder) {
    let middle = finder.middle();
    let spot = finder.best(0.0, 9.0, |f, p, high, road| {
        let uneven = f.uneven(p, 9.0);
        (high > 2.0 && (34.0..150.0).contains(&road) && uneven < 5.0).then(|| high - uneven * 2.0 - p.distance(middle) * 0.10)
    });
    if let Some(foot) = spot {
        tower(&mut land.things, foot);
        steps(land, finder, foot);
    }
    bridges(&mut land.things, finder);
}

/// Five storeys, each a little smaller, under curved roofs with a lantern on every corner.
fn tower(solid: &mut Shape, foot: Vec3) {
    let big = 1.55;
    let turn = Transform::from_translation(foot).with_scale(Vec3::splat(big));
    let (red, cream, gold) = (painted(0.60, 0.12, 0.09), painted(0.91, 0.87, 0.78), on(LinearRgba::rgb(0.80, 0.50, 0.14), Skin::Steel));
    let tiles = on(rgb(0.20, 0.26, 0.29), Skin::Roof);
    let paper = on(rgb(0.86, 0.76, 0.56), Skin::Pane);
    let stone = on(LinearRgba::rgb(0.30, 0.29, 0.27), Skin::Concrete);
    let slab = |solid: &mut Shape, x: f32, y: f32, z: f32, size: Vec3, color: LinearRgba| solid.cuboid(turn * Transform::from_xyz(x, y, z), size, color);
    slab(solid, 0.0, -2.6, 0.0, Vec3::new(17.0, 7.6, 17.0), stone);
    slab(solid, 0.0, -3.4, 0.0, Vec3::new(20.0, 7.6, 20.0), stone);
    let mut y = 1.2;
    for k in 0..5 {
        let step = k as f32;
        let (half, tall) = (5.4 - step * 0.62, 4.4 - step * 0.25);
        slab(solid, 0.0, y + tall / 2.0, 0.0, Vec3::new(half * 2.0, tall, half * 2.0), cream);
        slab(solid, 0.0, y + 0.35, 0.0, Vec3::new(half * 2.0 + 1.5, 0.22, half * 2.0 + 1.5), red);
        for i in 0..4 {
            let face = turn * Transform::from_rotation(Quat::from_rotation_y(i as f32 * TAU / 4.0));
            solid.cuboid(face * Transform::from_xyz(0.0, y + tall - 0.3, half), Vec3::new(half * 2.0 + 0.3, 0.5, 0.3), red);
            solid.cuboid(face * Transform::from_xyz(0.0, y + 1.25, half + 0.7), Vec3::new(half * 2.0 + 1.5, 0.12, 0.12), red);
            for x in [-1.0f32, -0.34, 0.34, 1.0] {
                solid.cuboid(face * Transform::from_xyz(x * half, y + tall / 2.0, half), Vec3::new(0.4, tall, 0.3), red);
            }
            solid.cuboid(face * Transform::from_xyz(0.0, y + 1.9, half + 0.02), Vec3::new(half * 0.52, 2.2, 0.1), paper);
            for x in [-0.67f32, 0.67] {
                solid.cuboid(face * Transform::from_xyz(x * half, y + 2.1, half + 0.02), Vec3::new(half * 0.36, 1.4, 0.1), paper);
            }
            let reach = half + 2.5;
            lantern(solid, face * Vec3::new(reach, y + tall + 0.55, reach), 1.9, true);
        }
        hood(solid, turn, y + tall, 2.0, Vec2::splat(half + 2.8), Vec2::splat(half - 0.9), tiles);
        y += tall + 1.7;
    }
    hood(solid, turn, y - 0.4, 2.0, Vec2::splat(2.6), Vec2::splat(0.1), tiles);
    let top = foot + Vec3::Y * (y + 1.4) * big;
    solid.lathe(top, top + Vec3::Y * 12.0, &[(0.0, 0.7), (0.06, 0.7), (0.08, 0.14), (1.0, 0.05)], 8, |_| gold);
    for k in 0..6 {
        let ring = top + Vec3::Y * (2.0 + k as f32 * 1.3);
        solid.lathe(ring, ring + Vec3::Y * 0.16, &[(0.0, 0.1), (0.0, 0.75 - k as f32 * 0.07), (1.0, 0.75 - k as f32 * 0.07), (1.0, 0.1)], 10, |_| gold);
    }
}

/// Stone steps from the tower down towards the road, with stone lamps beside them.
fn steps(land: &mut land::Land, finder: &Finder, foot: Vec3) {
    let from = foot.xz();
    let Some(near) = finder.track.nodes.iter().min_by(|a, b| a.pos.as_vec3().xz().distance(from).total_cmp(&b.pos.as_vec3().xz().distance(from))) else { return };
    let to = near.pos.as_vec3().xz();
    let way = (to - from).normalize();
    let long = to.distance(from) - near.half as f32 - 7.0;
    let turn = Transform::IDENTITY.looking_to(Vec3::new(way.x, 0.0, way.y), Vec3::Y).rotation;
    let stone = on(LinearRgba::rgb(0.33, 0.32, 0.30), Skin::Concrete);
    let pace = 0.75;
    for k in 0..((long - 10.0) / pace).max(0.0) as usize {
        let p = from + way * (10.0 + k as f32 * pace);
        if !finder.free(p, 1.9) {
            continue;
        }
        let high = finder.high(p).max(finder.high(p - way * pace)).max(finder.high(p + way * pace));
        if high < 0.4 {
            break;
        }
        let v = Vec3::new(p.x, high + 0.10, p.y);
        land.things.cuboid(Transform::from_translation(v - Vec3::Y * 0.7).with_rotation(turn), Vec3::new(3.4, 1.4, pace + 0.06), stone);
        if k % 12 == 4 {
            for s in [-2.3f32, 2.3] {
                let q = v + turn * Vec3::X * s;
                land.things.lathe(q - Vec3::Y * 0.8, q + Vec3::Y * 1.1, &[(0.0, 0.34), (0.45, 0.30), (0.5, 0.15), (0.94, 0.15), (0.95, 0.36), (1.0, 0.36), (1.0, 0.0)], 6, |_| stone);
                land.glow.cuboid(Transform::from_translation(q + Vec3::Y * 1.3), Vec3::new(0.36, 0.4, 0.36), LinearRgba::WHITE);
                land.things.lathe(q + Vec3::Y * 1.5, q + Vec3::Y * 2.0, &[(0.0, 0.0), (0.0, 0.58), (0.4, 0.28), (1.0, 0.0)], 6, |_| stone);
            }
        }
    }
}

/// Small red bridges where water lies between two banks.
fn bridges(solid: &mut Shape, finder: &mut Finder) {
    let (red, wood) = (painted(0.70, 0.12, 0.08), painted(0.42, 0.24, 0.16));
    let mut made: Vec<Vec2> = Vec::new();
    for _ in 0..2500 {
        if made.len() == 4 {
            break;
        }
        let p = finder.lo - 40.0 + (finder.hi - finder.lo + 80.0) * Vec2::new(finder.dice.f32(), finder.dice.f32());
        let turn = finder.dice.f32() * TAU;
        if finder.high(p) > -0.3 || made.iter().any(|m| m.distance(p) < 60.0) || !(27.0..140.0).contains(&finder.road(p)) {
            continue;
        }
        let bank = |p: Vec2| (0.3..3.2).contains(&finder.high(p));
        let fit = (0..8).map(|i| Vec2::from_angle(turn + i as f32 * TAU / 16.0)).find_map(|way| {
            [6.0f32, 8.0, 10.0, 12.0, 14.0].into_iter().find(|l| bank(p + way * *l) && bank(p - way * *l)).map(|l| (way, l))
        });
        let Some((way, half)) = fit else { continue };
        made.push(p);
        let side = Vec3::new(-way.y, 0.0, way.x);
        let (a, b) = (finder.high(p - way * half), finder.high(p + way * half));
        let line = |k: usize| {
            let t = k as f32 / 12.0;
            let q = p + way * (t * 2.0 - 1.0) * (half + 0.6);
            Vec3::new(q.x, a + (b - a) * t + 0.1 + half * 0.8 * t * (1.0 - t), q.y)
        };
        for k in 0..12 {
            let (q, r) = (line(k), line(k + 1));
            let (s, low) = (side * 1.3, Vec3::Y * 0.28);
            solid.hexa([q - s - low, q + s - low, r + s - low, r - s - low, q - s, q + s, r + s, r - s], wood);
            for s in [-side * 1.35, side * 1.35] {
                solid.tube(q + s + Vec3::Y * 1.0, r + s + Vec3::Y * 1.0, 0.09, red);
                solid.tube(q + s + Vec3::Y * 0.5, r + s + Vec3::Y * 0.5, 0.05, red);
                if k % 3 == 0 {
                    solid.lathe(q + s - Vec3::Y * 2.4, q + s + Vec3::Y * 1.3, &[(0.0, 0.12), (0.93, 0.12), (0.95, 0.17), (1.0, 0.0)], 6, |_| red);
                }
            }
        }
    }
}

// Salt

const DISH: f32 = 34.0;
/// From the ground to the ring a dish turns on.
const NECK: f32 = 24.0;

fn salt(land: &mut land::Land, finder: &mut Finder) {
    let middle = finder.middle();
    let mut dishes: Vec<Vec3> = Vec::new();
    for k in 0..3 {
        let others = dishes.clone();
        let spot = finder.best(if k == 0 { 0.0 } else { 90.0 }, 13.0, |f, p, high, road| {
            let apart = others.iter().map(|d| d.xz().distance(p)).fold(f32::MAX, f32::min);
            // The rim passes over a flat road, but not over one that stands on its edge.
            let tall = f.track.nodes.iter().step_by(4).any(|n| n.pos.y as f32 > high + 11.0 && n.pos.as_vec3().xz().distance(p) < 58.0);
            if tall || apart < 105.0 || f.uneven(p, 12.0) > 2.0 {
                return None;
            }
            if k == 0 { (road > 38.0).then_some(-road) } else { (road > 62.0).then(|| -road * 0.4 - p.distance(middle) * 0.3) }
        });
        if let Some(foot) = spot {
            pedestal(&mut land.things, &mut land.glow, foot);
            dishes.push(foot);
        }
    }
    land.sights.push((dish(), dishes.iter().map(|foot| Act::Turn(*foot + Vec3::Y * NECK)).collect()));

    for k in 0..4 {
        let spot = finder.best(20.0, 6.0, |f, p, _, road| {
            let apart = dishes.iter().all(|d| d.xz().distance(p) > 45.0);
            ((46.0..110.0).contains(&road) && apart && f.uneven(p, 18.0) < 1.0).then(|| f.dice.clone().f32() - road * 0.01)
        });
        let Some(p) = spot else { continue };
        let turn = Vec2::from_angle(k as f32 * 0.9 + 0.3);
        for row in 0..4 {
            for i in 0..8 {
                let q = p.xz() + turn.rotate(Vec2::new(i as f32 - 3.5, row as f32 - 1.5) * 6.6);
                if finder.road(q) > 32.0 {
                    heap(&mut land.things, Vec3::new(q.x, finder.high(q), q.y), 2.3 + finder.dice.f32() * 0.7, 2.1 + finder.dice.f32() * 0.7);
                }
            }
        }
    }
    poles(&mut land.things, finder, &dishes);
    train(&mut land.things, finder, &dishes);
    flamingos(land, finder);
}

/// What a dish stands on: a round house with a door and a stair, and a ring of lamps under the joint.
fn pedestal(solid: &mut Shape, glow: &mut Shape, foot: Vec3) {
    let grey = painted(0.62, 0.62, 0.60);
    let v = |x: f32, y: f32, z: f32| foot + Vec3::new(x, y, z);
    solid.lathe(v(0.0, -2.5, 0.0), v(0.0, 1.0, 0.0), &[(0.0, 11.5), (1.0, 11.0), (1.0, 0.0)], 28, |_| grey);
    solid.lathe(v(0.0, 1.0, 0.0), v(0.0, NECK, 0.0), &[(0.0, 8.2), (0.10, 7.2), (0.82, 5.4), (0.86, 6.6), (0.94, 6.6), (0.96, 5.8), (1.0, 5.8), (1.0, 0.0)], 28, |k| if k == 3 || k == 4 { grey } else { white() });
    for i in 0..12 {
        let out = Quat::from_rotation_y(i as f32 * TAU / 12.0) * Vec3::Z;
        let p = foot + out * 6.65 + Vec3::Y * (1.0 + (NECK - 1.0) * 0.9);
        glow.cuboid(Transform::from_translation(p).looking_to(out, Vec3::Y), Vec3::new(0.7, 0.35, 0.12), LinearRgba::WHITE);
    }
    for i in 0..4 {
        let turn = Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(i as f32 * TAU / 4.0 + 0.4));
        solid.cuboid(turn * Transform::from_xyz(0.0, 2.6, 7.2), Vec3::new(2.2, 3.2, 1.4), painted(0.16, 0.20, 0.24));
        solid.cuboid(turn * Transform::from_xyz(0.0, 4.4, 7.4), Vec3::new(2.8, 0.25, 2.2), on(coral(), Skin::Painted));
        solid.tube(turn * Vec3::new(3.0, 1.0, 7.4), turn * Vec3::new(2.2, 20.0, 6.0), 0.10, steel());
    }
}

/// The part that turns, with the middle of its joint at 0. It looks up and to +z.
fn dish() -> Shape {
    let mut shape = Shape::default();
    let grey = painted(0.60, 0.61, 0.62);
    let tilt = 0.84f32;
    let axis = Vec3::new(0.0, tilt.sin(), tilt.cos());
    let (right, high) = (Vec3::X, Vec3::new(0.0, tilt.cos(), -tilt.sin()));
    let vertex = Vec3::new(0.0, 14.0, 0.0);
    let focus = 27.0f32;
    let bowl = |r: f32, a: f32, back: f32| vertex + axis * (r * r / (4.0 * focus) - back) + (right * a.cos() + high * a.sin()) * r;
    let (rings, around) = (6usize, 36usize);
    for (side, back, color) in [(-1.0f32, 0.0, white()), (1.0, 0.6, grey)] {
        let points: Vec<_> = (0..=rings)
            .flat_map(|j| (0..=around).map(move |i| (i, j)))
            .map(|(i, j)| {
                let (r, a) = (DISH * j as f32 / rings as f32, side * i as f32 / around as f32 * TAU);
                let n = (axis - (right * a.cos() + high * a.sin()) * r / (2.0 * focus)).normalize();
                (bowl(r, a, back), -n * side, color, Vec2::ZERO)
            })
            .collect();
        shape.net(&points, around + 1, |_| true);
    }
    for i in 0..around {
        let (a, b) = (i as f32 / around as f32 * TAU, (i + 1) as f32 / around as f32 * TAU);
        shape.quad([bowl(DISH, a, 0.6), bowl(DISH, b, 0.6), bowl(DISH, b, 0.0), bowl(DISH, a, 0.0)], painted(0.86, 0.30, 0.20));
    }
    // Ribs and a ring behind the dish, down to the hub.
    let hub = vertex - axis * 7.0;
    for i in 0..12 {
        let (a, b) = (i as f32 / 12.0 * TAU, (i + 1) as f32 / 12.0 * TAU);
        shape.tube(bowl(DISH * 0.9, a, 0.7), bowl(DISH * 0.5, a, 2.6), 0.20, grey);
        shape.tube(bowl(DISH * 0.5, a, 2.6), hub, 0.26, grey);
        shape.tube(bowl(DISH * 0.5, a, 2.6), bowl(DISH * 0.5, b, 2.6), 0.16, grey);
    }
    shape.lathe(hub - axis * 3.0, vertex, &[(0.0, 0.0), (0.0, 2.6), (0.6, 2.6), (1.0, 4.2)], 14, |_| grey);
    // The fork that carries it, and a weight behind.
    shape.lathe(Vec3::NEG_Y * 0.6, Vec3::Y * 1.4, &[(0.0, 5.4), (1.0, 5.4), (1.0, 0.0)], 24, |_| grey);
    for s in [-1.0f32, 1.0] {
        beam(&mut shape, Vec3::new(s * 4.4, 1.0, 0.0), Vec3::new(s * 3.4, 12.0, -4.5), 0.85, white());
        beam(&mut shape, Vec3::new(s * 4.4, 1.0, -4.0), Vec3::new(s * 3.4, 9.0, -5.0), 0.5, white());
    }
    shape.cuboid(Transform::from_translation(hub - axis * 4.5).looking_to(axis, Vec3::Y), Vec3::new(7.0, 3.6, 3.0), white());
    // Four legs carry the ear.
    let ear = vertex + axis * focus;
    for i in 0..4 {
        shape.tube(bowl(DISH * 0.62, i as f32 * TAU / 4.0 + 0.785, 0.0), ear - axis * 1.6, 0.22, white());
    }
    shape.lathe(ear - axis * 2.4, ear + axis * 1.4, &[(0.0, 0.0), (0.0, 1.0), (0.4, 1.9), (0.9, 1.9), (1.0, 0.0)], 14, |_| grey);
    shape
}

/// A line of old poles that goes away over the salt. The wire is gone where it would cross the road.
fn poles(solid: &mut Shape, finder: &mut Finder, dishes: &[Vec3]) {
    let wood = on(LinearRgba::rgb(0.105, 0.075, 0.055), Skin::Painted);
    let nodes = &finder.track.nodes;
    for share in [3usize, 7] {
        let n = &nodes[nodes.len() * share / 10];
        let way = (n.fwd.as_vec3().xz() + n.right().as_vec3().xz() * 0.35).normalize_or(Vec2::X);
        let from = n.pos.as_vec3().xz() + n.right().as_vec3().xz() * 24.0 - way * 200.0;
        let turn = Transform::IDENTITY.looking_to(Vec3::new(way.x, 0.0, way.y), Vec3::Y).rotation;
        let mut last: Option<[Vec3; 2]> = None;
        for k in 0..22 {
            let p = from + way * k as f32 * 21.0;
            let ground = finder.high(p);
            if finder.road(p) < 20.0 || ground > 3.0 || dishes.iter().any(|d| d.xz().distance(p) < 40.0) || !finder.free(p, 1.0) {
                last = None;
                continue;
            }
            let lean = Vec3::new(finder.dice.f32() - 0.5, 0.0, finder.dice.f32() - 0.5) * 0.9;
            let foot = Vec3::new(p.x, ground - 1.0, p.y);
            let top = foot + Vec3::Y * 8.2 + lean;
            solid.lathe(foot, top, &[(0.0, 0.20), (0.98, 0.13), (1.0, 0.0)], 7, |_| wood);
            let arm = Transform::from_translation(top - Vec3::Y * 0.9).with_rotation(turn);
            solid.cuboid(arm, Vec3::new(2.4, 0.16, 0.16), wood);
            let ends = [-1.1f32, 1.1].map(|x| arm * Vec3::new(x, 0.25, 0.0));
            if let Some(old) = last.filter(|_| finder.road(p - way * 10.5) > 20.0) {
                for (a, b) in old.into_iter().zip(ends) {
                    let hang = |t: f32| a.lerp(b, t) - Vec3::Y * 3.6 * t * (1.0 - t);
                    for i in 0..4 {
                        solid.tube(hang(i as f32 / 4.0), hang((i + 1) as f32 / 4.0), 0.025, wood);
                    }
                }
            }
            last = Some(ends);
        }
    }
}

/// An old train that the salt has taken up to its axles.
fn train(solid: &mut Shape, finder: &mut Finder, dishes: &[Vec3]) {
    let spot = finder.best(0.0, 9.0, |f, p, _, road| {
        let apart = dishes.iter().all(|d| d.xz().distance(p) > 60.0);
        (road > 36.0 && apart && f.uneven(p, 24.0) < 1.0).then_some(-road)
    });
    let Some(place) = spot else { return };
    let from = place.xz();
    let Some(near) = finder.track.nodes.iter().min_by(|a, b| a.pos.as_vec3().xz().distance(from).total_cmp(&b.pos.as_vec3().xz().distance(from))) else { return };
    let way = near.fwd.as_vec3().with_y(0.0).normalize_or(Vec3::Z);
    let (rust, old, dark) = (painted(0.46, 0.22, 0.12), painted(0.33, 0.17, 0.12), painted(0.14, 0.10, 0.09));
    for k in 0..5 {
        let p = place + way * (2.0 - k as f32) * 12.4;
        if finder.road(p.xz()) < 24.0 || !finder.free(p.xz(), 6.0) {
            continue;
        }
        let tip = Quat::from_rotation_z((finder.dice.f32() - 0.5) * 0.24) * Quat::from_rotation_x((finder.dice.f32() - 0.5) * 0.08);
        let turn = Transform::from_xyz(p.x, finder.high(p.xz()) - 0.75 - finder.dice.f32() * 0.4, p.z).with_rotation(Transform::IDENTITY.looking_to(way, Vec3::Y).rotation * tip);
        let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z);
        let block = |solid: &mut Shape, x: f32, y: f32, z: f32, size: Vec3, color: LinearRgba| solid.cuboid(turn * Transform::from_xyz(x, y, z), size, color);
        for z in [-3.9f32, -2.1, 2.1, 3.9] {
            for s in [-1.0f32, 1.0] {
                solid.lathe(v(s * 0.75, 0.55, z), v(s * 0.95, 0.55, z), &[(0.0, 0.0), (0.0, 0.62), (1.0, 0.55), (1.0, 0.0)], 12, |_| dark);
            }
        }
        block(solid, 0.0, 1.15, 0.0, Vec3::new(2.5, 0.4, 11.0), dark);
        match k {
            0 => {
                solid.lathe(v(0.0, 2.5, 1.6), v(0.0, 2.5, -5.2), &[(0.0, 1.15), (0.9, 1.15), (0.9, 1.22), (1.0, 1.1), (1.0, 0.0)], 16, |i| if i == 2 { dark } else { rust });
                solid.lathe(v(0.0, 3.4, -4.4), v(0.0, 5.2, -4.4), &[(0.0, 0.34), (0.7, 0.36), (0.75, 0.62), (1.0, 0.66), (1.0, 0.4)], 12, |_| old);
                solid.lathe(v(0.0, 3.4, -1.8), v(0.0, 4.3, -1.8), &[(0.0, 0.5), (0.6, 0.5), (1.0, 0.0)], 12, |_| old);
                for x in [-1.2f32, 1.2] {
                    for z in [1.8f32, 4.6] {
                        block(solid, x, 3.0, z, Vec3::new(0.2, 3.4, 0.3), old);
                    }
                    block(solid, x, 2.1, 3.2, Vec3::new(0.12, 1.6, 3.0), rust);
                }
                block(solid, 0.0, 2.1, 1.8, Vec3::new(2.4, 1.6, 0.12), rust);
                block(solid, 0.0, 4.75, 3.2, Vec3::new(2.9, 0.16, 3.8), old);
            }
            2 => {
                solid.lathe(v(0.0, 2.6, -5.0), v(0.0, 2.6, 5.0), &[(0.0, 0.0), (0.0, 0.9), (0.04, 1.2), (0.32, 1.2), (0.33, 1.26), (0.66, 1.26), (0.67, 1.2), (0.96, 1.2), (1.0, 0.9), (1.0, 0.0)], 16, |i| if i % 5 == 4 { old } else { rust });
                solid.lathe(v(0.0, 3.6, 0.0), v(0.0, 4.2, 0.0), &[(0.0, 0.45), (1.0, 0.45), (1.0, 0.0)], 10, |_| old);
            }
            3 => {
                block(solid, 0.0, 2.75, 0.0, Vec3::new(2.6, 2.8, 10.6), on(rgb(0.45, 0.22, 0.13), Skin::Folded));
                block(solid, 0.0, 4.22, 0.0, Vec3::new(2.8, 0.14, 10.8), old);
                block(solid, 0.0, 2.6, 0.0, Vec3::new(2.7, 2.3, 2.4), dark);
            }
            _ => {
                // An open wagon that lost some of its boards.
                for x in [-1.2f32, 1.2] {
                    for i in 0..6 {
                        if finder.dice.f32() < 0.78 {
                            block(solid, x, 2.0, i as f32 * 1.8 - 4.5, Vec3::new(0.12, 1.4, 1.7), if i % 2 == 0 { rust } else { old });
                        }
                    }
                }
                for z in [-5.4f32, 5.4] {
                    block(solid, 0.0, 2.0, z, Vec3::new(2.5, 1.4, 0.12), old);
                }
                heap(solid, v(0.0, 1.2, 1.0), 1.15, 1.2);
            }
        }
        for s in [-1.0f32, 1.0] {
            let drift = v(s * 1.9, 0.0, finder.dice.f32() * 6.0 - 3.0);
            heap(solid, drift.with_y(finder.high(drift.xz()) - 0.05), 2.6, 0.9);
        }
    }
}

fn flamingos(land: &mut land::Land, finder: &mut Finder) {
    let nodes = &finder.track.nodes;
    let mut birds = Vec::new();
    for share in [2usize, 5, 8] {
        let from = nodes.len() * share / 10;
        let spot = (from..(from + 160).min(nodes.len())).step_by(8).find_map(|i| {
            let n = &nodes[i];
            [1.0f32, -1.0].into_iter().find_map(|side| {
                let p = n.pos.as_vec3().xz() + n.right().as_vec3().xz() * side * (n.half as f32 + 19.0);
                (finder.high(p) < 2.6 && finder.uneven(p, 7.0) < 1.0 && finder.road(p) > n.half as f32 + 17.0 && finder.free(p, 6.0)).then(|| (p, n.fwd.as_vec3().with_y(0.0).normalize_or(Vec3::Z) * side))
            })
        });
        let Some((middle, way)) = spot else { continue };
        for _ in 0..13 {
            let p = middle + Vec2::from_angle(finder.dice.f32() * TAU) * finder.dice.f32().sqrt() * 8.5;
            let home = Vec3::new(p.x, finder.high(p) - 0.04, p.y);
            birds.push(Bird { home, way, late: finder.dice.f32() * 1.3, part: Part::Standing, since: None });
        }
    }
    for (shape, part) in [(standing(), Part::Standing), (flying(), Part::Flying), (wings(), Part::Wings)] {
        land.sights.push((shape, birds.iter().map(|b| Act::Bird(Bird { part, ..*b })).collect()));
    }
}

fn pink() -> LinearRgba {
    painted(0.96, 0.50, 0.50)
}

/// A flamingo with its feet at 0 that looks to -z.
fn standing() -> Shape {
    let mut shape = Shape::default();
    let (legs, beak) = (painted(0.80, 0.36, 0.38), painted(0.10, 0.08, 0.08));
    let thin = |shape: &mut Shape, a: Vec3, b: Vec3, r: f32, color: LinearRgba| shape.lathe(a, b, &[(0.0, r), (1.0, r)], 5, |_| color);
    for x in [-0.07f32, 0.07] {
        thin(&mut shape, Vec3::new(x, -0.1, 0.0), Vec3::new(x, 0.82, 0.03), 0.018, legs);
    }
    shape.lathe(Vec3::new(0.0, 1.00, -0.30), Vec3::new(0.0, 0.80, 0.46), &[(0.0, 0.0), (0.15, 0.13), (0.45, 0.19), (0.8, 0.10), (1.0, 0.0)], 8, |_| pink());
    let neck = [(0.98, -0.24), (1.12, -0.42), (1.32, -0.40), (1.50, -0.30), (1.60, -0.38)].map(|(y, z)| Vec3::new(0.0, y, z));
    for p in neck.windows(2) {
        thin(&mut shape, p[0], p[1], 0.038, pink());
    }
    shape.lathe(Vec3::new(0.0, 1.62, -0.32), Vec3::new(0.0, 1.50, -0.58), &[(0.0, 0.0), (0.25, 0.065), (0.6, 0.045), (1.0, 0.0)], 6, |k| if k > 1 { beak } else { pink() });
    shape
}

/// The same in the air, without its wings.
fn flying() -> Shape {
    let mut shape = Shape::default();
    let color = |k: usize| if k == 0 || k == 7 { painted(0.10, 0.08, 0.08) } else { pink() };
    shape.lathe(Vec3::new(0.0, 0.02, -1.15), Vec3::new(0.0, 0.0, 1.05), &[(0.0, 0.0), (0.06, 0.055), (0.12, 0.034), (0.36, 0.04), (0.44, 0.14), (0.54, 0.17), (0.66, 0.05), (1.0, 0.015)], 7, color);
    shape
}

/// Wings at the top of their beat. They are turned over to go down.
fn wings() -> Shape {
    let mut shape = Shape::default();
    for s in [-1.0f32, 1.0] {
        let v = |x: f32, y: f32, z: f32| Vec3::new(x * s, y, z);
        let parts = [
            ([v(0.05, 0.04, -0.20), v(0.05, 0.04, 0.24), v(0.62, 0.34, 0.20), v(0.62, 0.34, -0.26)], pink()),
            ([v(0.62, 0.34, -0.26), v(0.62, 0.34, 0.20), v(1.15, 0.58, 0.14), v(1.15, 0.58, -0.08)], painted(0.12, 0.09, 0.10)),
        ];
        for (q, color) in parts {
            shape.quad(q, color);
            shape.quad([q[3], q[2], q[1], q[0]], color);
        }
    }
    shape
}

// Summit

fn summit(land: &mut land::Land, finder: &mut Finder) {
    let middle = finder.middle();
    let house = finder.best(40.0, 3.0, |_, _, high, road| (road > 46.0 && high > 20.0).then(|| high - (road - 120.0).max(0.0) * 0.5));
    if let Some(foot) = house {
        observatory(&mut land.things, &mut land.glow, foot, middle);
        for i in 0..5 {
            let out = Vec2::from_angle(i as f32 * TAU / 5.0 + 0.5) * 32.0;
            let p = foot.xz() + out;
            let end = Vec3::new(p.x, finder.high(p).max(foot.y - 24.0) + 1.6, p.y);
            land.things.tube(end - Vec3::Y * 3.0, end + Vec3::Y * 0.2, 0.10, painted(0.35, 0.24, 0.17));
            pennants(&mut land.things, foot + Vec3::Y * 9.5 + Vec3::new(out.x, 0.0, out.y).normalize() * 13.4, end, 2.4, 16);
        }
    }
    let mut mills: Vec<Vec2> = house.iter().map(|h| h.xz()).collect();
    for _ in 0..5 {
        let spot = finder.best(120.0, 5.0, |_, p, high, road| {
            let apart = mills.iter().all(|m| m.distance(p) > 85.0);
            (apart && road > 48.0 && high > 14.0).then(|| high - (road - 90.0).max(0.0) * 0.35)
        });
        let Some(foot) = spot else { break };
        mills.push(foot.xz());
        land::turbine(land, foot - Vec3::Y * 2.5);
    }
    cable_cars(land, finder, &mills);

    let colors = [[rgb(0.90, 0.28, 0.16), rgb(0.96, 0.92, 0.82)], [rgb(0.10, 0.36, 0.52), rgb(0.96, 0.78, 0.28)], [rgb(0.95, 0.62, 0.16), rgb(0.70, 0.16, 0.24)]];
    let reach = (finder.hi - finder.lo).max_element() * 0.5;
    for (k, pair) in colors.into_iter().enumerate() {
        let mut shape = Shape::default();
        balloon(&mut shape, Vec3::ZERO, 17.0, pair);
        let mut all = Vec::new();
        for i in 0..3 {
            let turn = (i * 3 + k) as f32 / 9.0 * TAU + finder.dice.f32() * 0.4;
            let p = middle + Vec2::from_angle(turn) * (reach * 0.55 + finder.dice.f32() * (reach * 0.6 + 190.0));
            // Over a road only high up.
            let high = 58.0 + finder.dice.f32() * 70.0 + if finder.road(p) < 60.0 { 75.0 } else { 0.0 };
            all.push(Act::Drift(Vec3::new(p.x, high.max(finder.high(p) + 40.0), p.y), turn));
        }
        land.sights.push((shape, all));
    }
}

/// A round house with an open dome, a golden telescope that looks out of it and a low wing. The slit looks at the track.
fn observatory(solid: &mut Shape, glow: &mut Shape, foot: Vec3, to: Vec2) {
    let look = Vec3::new(to.x - foot.x, 0.0, to.y - foot.z).normalize_or(Vec3::Z);
    // +z is where the slit is.
    let turn = Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(look.x.atan2(look.z)));
    let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z);
    let stone = on(LinearRgba::rgb(0.42, 0.40, 0.37), Skin::Concrete);
    let gold = on(LinearRgba::rgb(0.95, 0.60, 0.16), Skin::Steel);
    let (dark, copper) = (painted(0.10, 0.12, 0.16), painted(0.30, 0.50, 0.46));
    solid.lathe(v(0.0, -22.0, 0.0), v(0.0, 0.8, 0.0), &[(0.0, 15.5), (1.0, 14.6), (1.0, 0.0)], 32, |_| stone);
    solid.lathe(v(0.0, 0.8, 0.0), v(0.0, 9.0, 0.0), &[(0.0, 12.6), (0.9, 12.6), (0.9, 13.4), (1.0, 13.4), (1.0, 0.0)], 32, |k| if k > 1 { copper } else { white() });
    for i in 0..12 {
        let face = turn * Transform::from_rotation(Quat::from_rotation_y((i as f32 + 0.5) / 12.0 * TAU));
        solid.cuboid(face * Transform::from_xyz(0.0, 4.6, 12.5), Vec3::new(1.5, 4.0, 0.5), copper);
        solid.cuboid(face * Transform::from_xyz(0.0, 4.6, 12.6), Vec3::new(1.1, 3.6, 0.5), on(rgb(0.30, 0.38, 0.44), Skin::Pane));
        solid.tube(face * Vec3::new(3.4, 0.8, 14.2), face * Vec3::new(3.4, 1.9, 14.2), 0.05, steel());
    }
    // The dome in strips from side to side. The middle one is open in front.
    let (r, open) = (12.7f32, 0.21f32);
    let on_dome = |b: f32, a: f32, r: f32| v(r * b.sin(), 9.0 + r * b.cos() * a.sin(), r * b.cos() * a.cos());
    let strips: Vec<f32> = (0..=6).map(|i| -TAU / 4.0 + i as f32 / 6.0 * (TAU / 4.0 - open)).chain((0..=6).map(|i| open + i as f32 / 6.0 * (TAU / 4.0 - open))).collect();
    let arcs = 14;
    for (k, pair) in strips.windows(2).enumerate() {
        for j in 0..arcs {
            let (a, b) = (j as f32 / arcs as f32 * TAU / 2.0, (j + 1) as f32 / arcs as f32 * TAU / 2.0);
            if k == 6 && j > 0 && j < 9 {
                continue;
            }
            let out = [on_dome(pair[0], a, r), on_dome(pair[1], a, r), on_dome(pair[1], b, r), on_dome(pair[0], b, r)];
            solid.quad(out, white());
            let inner = [on_dome(pair[0], b, r - 0.3), on_dome(pair[1], b, r - 0.3), on_dome(pair[1], a, r - 0.3), on_dome(pair[0], a, r - 0.3)];
            solid.quad(inner, dark);
        }
    }
    for s in [-open, open] {
        for j in 0..arcs {
            let (a, b) = (j as f32 / arcs as f32 * TAU / 2.0, (j + 1) as f32 / arcs as f32 * TAU / 2.0);
            solid.tube(on_dome(s, a, r + 0.1), on_dome(s, b, r + 0.1), 0.24, copper);
        }
    }
    let way = Vec3::new(0.0, 0.70, 0.714);
    let base = Vec3::new(0.0, 10.4, -3.0);
    let p = |along: f32| turn * (base + way * along);
    solid.lathe(p(-3.4), p(15.5), &[(0.0, 0.0), (0.0, 0.9), (0.10, 1.1), (0.38, 1.1), (0.40, 1.6), (0.55, 1.6), (0.56, 1.45), (0.94, 1.45), (0.95, 1.7), (1.0, 1.7), (1.0, 1.35), (0.97, 0.0)], 20, |k| if k > 9 { dark } else { gold });
    solid.lathe(p(-5.0), p(-3.2), &[(0.0, 0.0), (0.0, 0.3), (1.0, 0.45)], 10, |_| gold);
    for s in [-1.0f32, 1.0] {
        beam(solid, v(s * 2.3, 2.0, -2.0), v(s * 2.0, 12.4, -1.6), 0.4, dark);
    }
    glow.lathe(v(0.0, 8.8, -6.0), v(0.0, 9.0, -6.0), &[(0.0, 0.0), (0.0, 1.6), (1.0, 1.6), (1.0, 0.0)], 12, |_| LinearRgba::WHITE);
    solid.cuboid(turn * Transform::from_xyz(-17.5, -9.0, -4.0), Vec3::new(14.0, 25.6, 8.0), white());
    solid.cuboid(turn * Transform::from_xyz(-17.5, 4.0, -4.0), Vec3::new(14.8, 0.5, 8.8), copper);
    solid.cuboid(turn * Transform::from_xyz(-18.0, 1.8, 0.05), Vec3::new(10.0, 1.6, 0.2), on(rgb(0.30, 0.38, 0.44), Skin::Pane));
}

/// Up to two lines with cabins that cross high over the road. Their towers may stand in the clouds.
fn cable_cars(land: &mut land::Land, finder: &Finder, taken: &[Vec2]) {
    let nodes = &finder.track.nodes;
    let mut lines: Vec<(Vec3, Vec3)> = Vec::new();
    for _ in 0..2 {
        let mut best: Option<(f32, [Vec3; 4])> = None;
        for n in nodes.iter().step_by(9) {
            let p = n.pos.as_vec3();
            if n.up.y < 0.9 || lines.iter().any(|(a, b)| a.lerp(*b, 0.5).distance(p) < 260.0) {
                continue;
            }
            for (angle, long) in [(0.0f32, 105.0f32), (0.45, 105.0), (-0.45, 105.0), (0.0, 145.0), (0.45, 145.0), (-0.45, 145.0)] {
                let way = Vec2::from_angle(angle).rotate(n.right().as_vec3().xz().normalize_or(Vec2::X));
                let feet = [p.xz() - way * long, p.xz() + way * long].map(|q| Vec3::new(q.x, finder.high(q).max(-16.0), q.y));
                if feet.iter().any(|f| finder.road(f.xz()) < 26.0 || taken.iter().any(|t| t.distance(f.xz()) < 34.0)) {
                    continue;
                }
                let tops = feet.map(|f| f.with_y((f.y + 13.0).max(p.y + 27.0)));
                let cost = tops[0].y - feet[0].y + tops[1].y - feet[1].y;
                if best.is_some_and(|b| b.0 <= cost) {
                    continue;
                }
                let line = tops[1].xz() - tops[0].xz();
                let blocked = nodes.iter().step_by(3).any(|o| {
                    let d = o.pos.as_vec3().xz() - tops[0].xz();
                    let t = d.dot(line) / line.length_squared();
                    let beside = d.perp_dot(line).abs() / line.length();
                    (0.0..1.0).contains(&t) && beside < 19.0 && rope(tops[0], tops[1], t, 0.0).y - 5.0 < o.pos.y as f32 + 10.0
                });
                if !blocked {
                    best = Some((cost, [feet[0], feet[1], tops[0], tops[1]]));
                }
            }
        }
        let Some((_, [a, b, from, to])) = best else { break };
        lines.push((from, to));
        for (foot, top, out) in [(a, from, from - to), (b, to, to - from)] {
            station(&mut land.things, foot, top, out.with_y(0.0).normalize());
        }
        for side in [-1.0f32, 1.0] {
            for k in 0..16 {
                land.things.tube(rope(from, to, k as f32 / 16.0, side), rope(from, to, (k + 1) as f32 / 16.0, side), 0.06, painted(0.08, 0.08, 0.09));
            }
        }
    }
    let cabins = lines.iter().flat_map(|(a, b)| (0..6).map(move |i| Act::Glide(*a, *b, i as f32 / 3.0))).collect();
    land.sights.push((cabin(), cabins));
}

/// Four legs with a house on top, open to the side the ropes come from. `out` is away from the other end.
fn station(solid: &mut Shape, foot: Vec3, top: Vec3, out: Vec3) {
    let turn = Transform::from_translation(top).looking_to(-out, Vec3::Y);
    let red = on(coral(), Skin::Painted);
    let ground = foot.y - top.y - 5.0;
    for (x, z) in [(-1.0f32, 0.0f32), (1.0, 0.0), (1.0, 7.0), (-1.0, 7.0)] {
        beam(solid, turn * Vec3::new(x * 6.0, ground, z * 1.3 - 1.0), turn * Vec3::new(x * 4.2, -5.5, z), 0.45, steel());
    }
    let bays = ((-5.5 - ground) / 9.0) as usize;
    for k in 0..bays {
        let y = -5.5 - (k as f32 + 0.5) * 9.0;
        for z in [0.0f32, 7.0] {
            solid.tube(turn * Vec3::new(-4.8, y - 4.0, z), turn * Vec3::new(4.8, y + 4.0, z), 0.16, steel());
            solid.tube(turn * Vec3::new(4.8, y - 4.0, z), turn * Vec3::new(-4.8, y + 4.0, z), 0.16, steel());
        }
    }
    let slab = |solid: &mut Shape, x: f32, y: f32, z: f32, size: Vec3, color: LinearRgba| solid.cuboid(turn * Transform::from_xyz(x, y, z), size, color);
    slab(solid, 0.0, -5.4, 3.5, Vec3::new(11.0, 0.6, 9.4), white());
    slab(solid, 0.0, 1.9, 3.5, Vec3::new(12.0, 0.5, 11.0), red);
    slab(solid, 0.0, -1.8, 7.6, Vec3::new(10.6, 7.0, 0.4), white());
    for s in [-1.0f32, 1.0] {
        slab(solid, s * 5.3, -3.4, 3.5, Vec3::new(0.3, 3.4, 8.4), white());
        slab(solid, s * 5.3, -0.2, 3.5, Vec3::new(0.2, 3.2, 8.2), on(rgb(0.16, 0.24, 0.30), Skin::Steel));
    }
    solid.lathe(turn * Vec3::new(0.0, -0.1, 1.6), turn * Vec3::new(0.0, 0.3, 1.6), &[(0.0, 0.0), (0.0, APART), (0.5, APART - 0.15), (1.0, APART), (1.0, 0.0)], 22, |_| painted(0.88, 0.66, 0.16));
}

/// A cabin that hangs under a rope at 0.
fn cabin() -> Shape {
    let mut shape = Shape::default();
    let red = on(coral(), Skin::Painted);
    let slab = |shape: &mut Shape, y: f32, size: Vec3, color: LinearRgba| shape.cuboid(Transform::from_xyz(0.0, y, 0.0), size, color);
    slab(&mut shape, 0.05, Vec3::new(0.3, 0.3, 1.6), steel());
    shape.tube(Vec3::ZERO, Vec3::NEG_Y * 1.7, 0.09, steel());
    slab(&mut shape, -1.75, Vec3::new(2.3, 0.18, 3.0), white());
    slab(&mut shape, -2.45, Vec3::new(2.1, 1.3, 2.8), on(rgb(0.13, 0.20, 0.25), Skin::Steel));
    for x in [-1.06f32, 1.06] {
        for z in [-1.4f32, 0.0, 1.4] {
            shape.cuboid(Transform::from_xyz(x, -2.45, z), Vec3::new(0.12, 1.3, 0.14), white());
        }
    }
    slab(&mut shape, -3.55, Vec3::new(2.3, 1.0, 3.0), red);
    slab(&mut shape, -4.1, Vec3::new(1.9, 0.14, 2.6), white());
    shape
}

/// Small flags in five colours on a cord.
fn pennants(shape: &mut Shape, from: Vec3, to: Vec3, sag: f32, count: usize) {
    let colors = [LinearRgba::rgb(0.04, 0.14, 0.55), LinearRgba::rgb(0.82, 0.80, 0.76), LinearRgba::rgb(0.72, 0.05, 0.04), LinearRgba::rgb(0.05, 0.34, 0.12), LinearRgba::rgb(0.86, 0.56, 0.05)];
    let hang = |t: f32| from.lerp(to, t) - Vec3::Y * sag * 4.0 * t * (1.0 - t);
    let n = (to - from).with_y(0.0).normalize_or(Vec3::X).cross(Vec3::Y);
    for k in 0..count {
        let t = |part: f32| (k as f32 + part) / count as f32;
        shape.tube(hang(t(0.0)), hang(t(1.0)), 0.018, painted(0.75, 0.72, 0.66));
        let (a, b) = (hang(t(0.08)), hang(t(0.92)));
        let q = [a - Vec3::Y * 0.62, b - Vec3::Y * 0.62, b, a];
        let phase = k as f32 * 1.3 + from.x;
        let uv = [Vec2::new(0.62, phase), Vec2::new(0.62, phase), Vec2::new(0.0, phase), Vec2::new(0.0, phase)];
        let color = on(colors[k % 5], Skin::Flag);
        shape.smooth_quad(q, [n; 4], uv, color);
        shape.smooth_quad([q[3], q[2], q[1], q[0]], [n; 4], [uv[3], uv[2], uv[1], uv[0]], color);
    }
}

// What hangs over the road

/// Whether something can stand on both sides of the road here and hang over it.
fn calm(track: &Track, i: usize) -> bool {
    let nodes = &track.nodes;
    let level = |n: &Node| n.road && n.fly.is_none() && n.up.y > 0.95 && n.water.is_none() && n.dish == [0.0; 2];
    let p = nodes[i].pos;
    nodes[i - 20..i + 11].iter().all(level)
        // Nobody comes flying into it.
        && nodes[i.saturating_sub(120)..i].iter().all(|n| n.road)
        && track.gates.iter().chain([&track.start]).all(|g| g.pos.distance(p) > 40.0)
        && nodes.iter().step_by(3).all(|o| {
            let d = o.pos - p;
            !(2.0..24.0).contains(&d.y) || d.x * d.x + d.z * d.z > 18.0 * 18.0
        })
}

/// Lanterns and red gates over the road of one land, small flags over that of another.
pub fn dress(road: &mut Road, track: &Track) {
    let land = track.ground.land;
    if !matches!(land, Land::Blossom | Land::Summit) {
        return;
    }
    let mut last = 0;
    let mut count = 0;
    for i in (30..track.nodes.len().saturating_sub(24)).step_by(5) {
        if land == Land::Blossom && i % 25 == 0 {
            post(road, track, i);
        }
        if i < last + 70 || !calm(track, i) {
            continue;
        }
        last = i;
        count += 1;
        let n = &track.nodes[i];
        let side = |k: usize| n.half as f32 + 0.32 + if n.walls[k] { tenths_sim::collide::WALL_THICKNESS as f32 } else { 0.0 };
        let (left, right) = (-side(0), side(1));
        let wood = if land == Land::Blossom { painted(0.55, 0.12, 0.09) } else { painted(0.35, 0.24, 0.17) };
        if land == Land::Blossom && count % 4 == 2 {
            for k in 0..6 {
                gate(&mut road.solid, &track.nodes[i - 20 + k * 6]);
            }
            continue;
        }
        for x in [left, right] {
            road.solid.lathe(at(n, x, -0.5), at(n, x, 8.8), &[(0.0, 0.15), (0.97, 0.11), (0.98, 0.20), (1.0, 0.0)], 7, |_| wood);
        }
        if land == Land::Summit {
            pennants(&mut road.solid, at(n, left, 8.6), at(n, right, 8.6), 1.3, 22);
            continue;
        }
        let hang = |t: f32| at(n, left + (right - left) * t, 8.6 - 5.2 * t * (1.0 - t));
        let parts = 9;
        for k in 0..parts {
            road.solid.tube(hang(k as f32 / parts as f32), hang((k + 1) as f32 / parts as f32), 0.022, painted(0.08, 0.06, 0.05));
            if k > 0 {
                lantern(&mut road.solid, hang(k as f32 / parts as f32), 1.5, k % 2 == 0);
            }
        }
    }
}

/// A post with one lantern beside the road.
fn post(road: &mut Road, track: &Track, i: usize) {
    let n = &track.nodes[i];
    let k = (i / 25) % 2;
    if !n.road || n.fly.is_some() || n.up.y < 0.9 || n.dish[k] > 0.0 || track.gates.iter().chain([&track.start]).any(|g| g.node.abs_diff(i) < 14) {
        return;
    }
    let s = if k == 0 { -1.0f32 } else { 1.0 };
    let x = s * (n.half as f32 + 0.32 + if n.walls[k] { tenths_sim::collide::WALL_THICKNESS as f32 } else { 0.0 });
    let wood = painted(0.26, 0.16, 0.11);
    road.solid.lathe(at(n, x, -0.5), at(n, x, 3.5), &[(0.0, 0.11), (0.98, 0.09), (1.0, 0.0)], 6, |_| wood);
    road.solid.tube(at(n, x + s * 0.25, 3.25), at(n, x - s * 0.55, 3.25), 0.05, wood);
    lantern(&mut road.solid, at(n, x - s * 0.42, 3.2), 1.05, i % 50 < 25);
}

/// A red gate over the road with a dark beam that bends up at its ends.
fn gate(solid: &mut Shape, n: &Node) {
    let (red, dark) = (painted(0.74, 0.13, 0.07), painted(0.07, 0.06, 0.07));
    let half = n.half as f32 + 0.95;
    for s in [-1.0f32, 1.0] {
        solid.lathe(at(n, s * half, -1.6), at(n, s * (half - 0.25), 7.4), &[(0.0, 0.48), (0.24, 0.48), (0.25, 0.36), (1.0, 0.31)], 10, |k| if k < 2 { dark } else { red });
    }
    let f = n.fwd.as_vec3();
    let mut bar = |a: Vec3, b: Vec3, tall: f32, deep: f32, color: LinearRgba| {
        let (up, out) = (n.up.as_vec3() * tall / 2.0, f * deep / 2.0);
        // From left to right.
        solid.hexa([a - up - out, b - up - out, b - up + out, a - up + out, a + up - out, b + up - out, b + up + out, a + up + out], color);
    };
    bar(at(n, -half - 0.5, 6.2), at(n, half + 0.5, 6.2), 0.5, 0.42, red);
    bar(at(n, -half * 0.6, 7.6), at(n, half * 0.6, 7.6), 0.6, 0.62, red);
    bar(at(n, -half * 0.6, 8.05), at(n, half * 0.6, 8.05), 0.3, 0.86, dark);
    for s in [-1.0f32, 1.0] {
        let (low, high) = ((at(n, s * half * 0.6, 7.6), at(n, s * (half + 1.5), 7.95)), (at(n, s * half * 0.6, 8.05), at(n, s * (half + 1.7), 8.42)));
        let ends = |(a, b): (Vec3, Vec3)| if s > 0.0 { (a, b) } else { (b, a) };
        let (a, b) = ends(low);
        bar(a, b, 0.6, 0.62, red);
        let (a, b) = ends(high);
        bar(a, b, 0.3, 0.86, dark);
    }
}

// The start of a circuit

/// The pits on the other side of the line than the people: a wall, a lane and a row of garages with glass above them.
pub fn pits(land: &mut land::Land, track: &Track, side: f32) {
    let start = &track.start;
    let (f, r) = (start.fwd.as_vec3(), start.right().as_vec3() * side);
    let middle = start.pos.as_vec3() + f * 14.0;
    let edge = start.half as f32 + 1.2;
    let v = |x: f32, y: f32, z: f32| middle + r * (edge + x) + Vec3::Y * y + f * z;
    let long = 40.0f32;
    let deep = 21.0;
    let room = [-17.0f32, 0.0, 17.0].into_iter().all(|z| {
        let q = v(deep / 2.0 + 2.0, 0.0, z).xz();
        track.nodes.iter().step_by(3).all(|n| n.pos.as_vec3().xz().distance(q) > deep / 2.0 + 1.5)
    });
    if !room {
        return;
    }
    let turn = Transform::IDENTITY.looking_to(f, Vec3::Y).rotation;
    let solid = &mut land.things;
    let slab = |solid: &mut Shape, x: f32, y: f32, z: f32, size: Vec3, color: LinearRgba| solid.cuboid(Transform::from_translation(v(x, y, z)).with_rotation(turn), size, color);
    let grey = on(LinearRgba::rgb(0.30, 0.295, 0.285), Skin::Concrete);
    let (dark, red, cream) = (painted(0.13, 0.15, 0.17), on(coral(), Skin::Painted), painted(0.90, 0.89, 0.85));
    slab(solid, deep / 2.0, -0.55, 0.0, Vec3::new(deep, 1.0, long), grey);
    for x in [2.0f32, deep / 2.0, deep - 2.0] {
        for k in 0..5 {
            let top = v(x, -0.9, (k as f32 - 2.0) * long / 4.6);
            solid.lathe(top.with_y(-3.0), top, &[(0.0, 0.8), (1.0, 0.8)], 12, |_| grey);
        }
    }
    // The wall with the stands where a crew holds out its boards.
    let tall = WALL_HEIGHT as f32;
    for k in 0..10 {
        let z = (k as f32 - 4.5) * long / 10.0;
        slab(solid, 0.6, tall / 2.0, z, Vec3::new(0.35, tall, long / 10.0), if k % 2 == 0 { red } else { cream });
    }
    for z in [-13.0f32, -4.5, 4.5, 13.0] {
        for (x, dz) in [(1.1f32, -1.3f32), (1.1, 1.3), (2.9, -1.3), (2.9, 1.3)] {
            solid.tube(v(x, 0.0, z + dz), v(x, 2.7, z + dz), 0.05, steel());
        }
        slab(solid, 1.9, 2.75, z, Vec3::new(2.6, 0.12, 3.2), dark);
        slab(solid, 1.6, 1.0, z, Vec3::new(0.7, 0.1, 2.6), dark);
        for dz in [-0.8f32, 0.0, 0.8] {
            slab(solid, 1.35, 1.45, z + dz, Vec3::new(0.08, 0.55, 0.72), dark);
            land.glow.cuboid(Transform::from_translation(v(1.41, 1.45, z + dz)).with_rotation(turn), Vec3::new(0.02, 0.42, 0.60), LinearRgba::WHITE);
        }
    }
    for x in [3.6f32, 9.4] {
        slab(solid, x, -0.04, 0.0, Vec3::new(0.14, 0.02, long - 1.0), cream);
    }
    // Garages: a floor of open doors, then a lounge behind glass under a roof that reaches over the lane.
    let front = 11.0;
    let back = deep - 0.4;
    let wide = back - front;
    slab(solid, back - 0.15, 2.3, 0.0, Vec3::new(0.3, 4.6, long), cream);
    slab(solid, (front + back) / 2.0, 4.5, 0.0, Vec3::new(wide + 1.6, 0.5, long), cream);
    slab(solid, front - 0.82, 4.5, 0.0, Vec3::new(0.06, 0.5, long), red);
    for k in 0..=8 {
        let z = (k as f32 - 4.0) * (long - 0.4) / 8.0;
        slab(solid, (front + back) / 2.0, 2.1, z, Vec3::new(wide, 4.3, 0.36), cream);
        if k == 8 {
            break;
        }
        let z = z + (long - 0.4) / 16.0;
        // Some doors are half down.
        let shut = [0.7f32, 2.6, 0.7, 0.7, 3.9, 0.7, 1.9, 0.7][k];
        slab(solid, front + 0.2, 4.25 - shut / 2.0, z, Vec3::new(0.1, shut, 4.5), if k % 2 == 0 { dark } else { red });
        slab(solid, back - 0.5, 1.2, z, Vec3::new(0.7, 1.1, 3.8), if k % 2 == 0 { red } else { dark });
        land.glow.cuboid(Transform::from_translation(v(front + 3.0, 4.15, z)).with_rotation(turn), Vec3::new(0.2, 0.06, 3.6), LinearRgba::WHITE);
    }
    slab(solid, (front + back) / 2.0 + 0.6, 6.2, 0.0, Vec3::new(wide - 1.2, 3.0, long - 1.0), on(rgb(0.16, 0.22, 0.27), Skin::Pane));
    for k in 0..=16 {
        slab(solid, (front + back) / 2.0 + 0.6, 6.2, (k as f32 - 8.0) * (long - 1.1) / 16.0, Vec3::new(wide - 1.1, 3.0, 0.14), cream);
    }
    slab(solid, (front + back) / 2.0 - 1.2, 7.9, 0.0, Vec3::new(wide + 4.0, 0.35, long + 1.0), cream);
    slab(solid, front - 3.24, 7.9, 0.0, Vec3::new(0.08, 0.55, long + 1.0), red);
    for k in 0..6 {
        flag(solid, v(back - 1.0, 8.0, (k as f32 - 2.5) * 7.2), 4.6, f, FLAGS[k % 4]);
    }
}
