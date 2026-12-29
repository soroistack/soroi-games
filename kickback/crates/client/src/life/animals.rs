//! Animals that live between the lines: stray dogs, sparrows, crows, geese and cows. Client only. They flee,
//! hide and come back. Nothing ever hurts them, and nothing they do changes the fight.

use std::f32::consts::{PI, TAU};

use bevy::{camera::visibility::NoFrustumCulling, prelude::*};
use kickback_sim::{World as SimWorld, biome::{self, Biome}, map::{Map, WRECK}, place::Place, water::water_at};

use super::{Sound, Stir, Voice, view};
use crate::{
    LocalPlayer, Sim,
    camera::MainCamera,
    fixtures::open,
    fx::{Batch, empty_mesh, srgb, tone},
    lighting::{PropMaterial, WritesDepth},
    street::{Snapped, poles},
    terrain::stroke,
    weather::Daylight,
    z,
};

mod birds;
mod farm;

use birds::{Crow, Flock, Perch, Skein, Sparrow, Spot, run_crows, run_geese, run_sparrows};
use farm::{Cow, CowMood, GRAZING, LYING, run_cows};

pub struct AnimalsPlugin;

impl Plugin for AnimalsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Animals>()
            .add_systems(Startup, setup)
            .add_systems(Update, (place, run_dogs, run_sparrows, run_crows, run_geese, run_cows, draw).chain());
    }
}

/// Which of the three meshes: the street, the pasture behind it, or the high sky.
#[derive(Component, Clone, Copy, PartialEq)]
enum Layer {
    Street,
    Pasture,
    Sky,
}

#[derive(Resource, Default)]
struct Animals {
    key: Option<u64>,
    revision: u32,
    /// Seconds until the free ground is measured again after the map changed.
    measure_in: f32,
    dogs: Vec<Dog>,
    flocks: Vec<Flock>,
    spots: Vec<Spot>,
    crows: Vec<Crow>,
    perches: Vec<Perch>,
    skein: Option<Skein>,
    skein_in: f32,
    cows: Vec<Cow>,
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut props: ResMut<Assets<PropMaterial>>) {
    for (layer, z) in [(Layer::Street, z::SOLDIERS - 2.0), (Layer::Pasture, z::BACKDROPS + 1.05), (Layer::Sky, z::BACKDROPS - 1.0)] {
        commands.spawn((
            layer,
            Mesh2d(meshes.add(empty_mesh())),
            MeshMaterial2d(props.add(PropMaterial { base: ColorMaterial::default(), extension: WritesDepth {} })),
            Transform::from_xyz(0.0, 0.0, z),
            NoFrustumCulling,
        ));
    }
}

fn rand(a: f32, b: f32) -> f32 {
    a + (b - a) * fastrand::f32()
}

fn ease(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn toward(from: f32, to: f32, step: f32) -> f32 {
    from + (to - from).clamp(-step, step)
}

/// The nearest blast, shot or passing bullet that scares somebody at `at`. Steps do not count.
fn loud(stir: &Stir, at: Vec2, reach: f32) -> Option<Vec2> {
    if let Some((p, _)) = stir.hit(at - Vec2::new(45.0, 30.0), at + Vec2::new(45.0, 45.0)) {
        return Some(p);
    }
    let blasts = stir.blasts.iter().map(|&p| (p, p.distance(at) / 2.6));
    let shots = stir.shots.iter().map(|&p| (p, p.distance(at)));
    blasts.chain(shots).filter(|s| s.1 < reach).min_by(|a, b| a.1.total_cmp(&b.1)).map(|s| s.0)
}

/// The free ground round x: up to the next house, cliff or water, at most `limit` to each side.
fn stretch(world: &SimWorld, x: f32, limit: f32) -> (f32, f32) {
    const STEP: f32 = 12.0;
    let map = &world.map;
    let walled = |x: f32| map.backdrops.iter().chain(&map.bases).any(|(lo, hi)| x > lo.x - 16.0 && x < hi.x + 16.0);
    let wet = |x: f32| !world.water.is_empty() && water_at(map, &world.water, x).is_some_and(|top| top > map.ground_height(x) + 5.0);
    let mut ends = [x; 2];
    for (end, way) in ends.iter_mut().zip([-STEP, STEP]) {
        while (*end - x).abs() < limit {
            let next = *end + way;
            if next < 60.0 || next > map.width - 60.0 || walled(next) || wet(next) || (map.ground_height(next) - map.ground_height(*end)).abs() > STEP * 1.1 {
                break;
            }
            *end = next;
        }
    }
    (ends[0], ends[1])
}

/// The first solid thing below `at`.
fn top(map: &Map, at: Vec2) -> f32 {
    let ground = map.ground_height(at.x);
    map.raycast(at + Vec2::Y * 30.0, Vec2::new(at.x, ground - 5.0)).map_or(ground, |h| h.point.y.max(ground))
}

/// Values that swing to their goals like weights on springs, with a small overshoot.
struct Springs<const N: usize> {
    x: [f32; N],
    v: [f32; N],
}

impl<const N: usize> Springs<N> {
    fn new(x: [f32; N]) -> Self {
        Springs { x, v: [0.0; N] }
    }

    fn pull(&mut self, goal: [f32; N], stiff: f32, dt: f32) {
        let damp = stiff.sqrt() * 1.6;
        for i in 0..N {
            self.v[i] += ((goal[i] - self.x[i]) * stiff - self.v[i] * damp) * dt;
            self.x[i] += self.v[i] * dt;
        }
    }
}

/// How four legs share the ground at one speed.
struct Gait {
    /// Left hind, left fore, right hind, right fore.
    beats: [f32; 4],
    /// Share of the stride a foot stands on the ground.
    duty: f32,
    stride: f32,
    lift: f32,
    /// 0 when it stands still.
    amount: f32,
    /// 0..1, how much of a gallop it is.
    gallop: f32,
}

impl Gait {
    fn at(speed: f32, trot: f32, gallop: f32, stride: f32, lift: f32) -> Gait {
        let speed = speed.abs();
        let (a, b) = (ease((speed - trot * 0.7) / (trot * 0.5)), ease((speed - gallop * 0.8) / (gallop * 0.35)));
        let blend = |w: f32, t: f32, g: f32| mix(mix(w, t, a), g, b);
        Gait {
            beats: [0.0, blend(0.25, 0.5, 0.5), blend(0.5, 0.5, 0.12), blend(0.75, 1.0, 0.63)],
            duty: blend(0.64, 0.47, 0.32),
            stride,
            lift: lift * blend(0.7, 1.0, 1.35),
            amount: ease(speed / 11.0),
            gallop: b,
        }
    }

    /// Where a foot is from its resting place, and how far it folds back in the air.
    fn foot(&self, phase: f32, leg: usize) -> (Vec2, f32) {
        let p = (phase + self.beats[leg]).rem_euclid(1.0);
        let travel = self.stride * self.duty;
        if p < self.duty {
            return (Vec2::X * travel * (0.5 - p / self.duty) * self.amount, 0.0);
        }
        let s = (p - self.duty) / (1.0 - self.duty);
        let air = (PI * s).sin();
        (Vec2::new(travel * (ease(s) - 0.5), self.lift * air) * self.amount, (PI * s.powf(0.7)).sin() * self.amount)
    }
}

/// The middle joint of a limb from `a` to `b`. `side` 1 bends a hanging limb forward.
fn joint(a: Vec2, b: Vec2, upper: f32, lower: f32, side: f32) -> Vec2 {
    let way = (b - a).normalize_or(-Vec2::Y);
    let long = a.distance(b).clamp(0.1, upper + lower);
    let cos = ((upper * upper + long * long - lower * lower) / (2.0 * upper * long)).clamp(-1.0, 1.0);
    a + (way * cos + way.perp() * side * (1.0 - cos * cos).sqrt()) * upper
}

/// A place on the middle line of a body part, with its thickness over and under it.
type Node = (Vec2, f32, f32);

const fn n(x: f32, y: f32, up: f32, down: f32) -> Node {
    (Vec2::new(x, y), up, down)
}

fn blend<const N: usize>(a: [Node; N], b: [Node; N], k: f32) -> [Node; N] {
    std::array::from_fn(|i| (a[i].0.lerp(b[i].0, k), mix(a[i].1, b[i].1, k), mix(a[i].2, b[i].2, k)))
}

const FLAT: [[f32; 2]; 4] = [[0.5, 0.5]; 4];
const LANES: [f32; 5] = [-1.0, -0.5, 0.1, 0.65, 1.0];
const ROWS: usize = 34;

/// Draws in the space of one animal: x runs to its nose, y up from its feet.
#[derive(Clone, Copy)]
struct Pen {
    origin: Vec2,
    /// 1 faces right, -1 left, between while it turns round.
    dir: f32,
    scale: f32,
    /// Rise of the ground under it.
    slope: f32,
    turn: Vec2,
    pivot: Vec2,
    sun: Vec3,
    /// How far it fades into the air.
    haze: f32,
    /// The first pass draws only a dark edge round everything.
    ink: bool,
}

/// The surface of a drawn body part, to paint patches on.
struct Skin {
    rows: [(Vec2, Vec2, f32, f32); ROWS],
    len: usize,
}

impl Skin {
    fn push(&mut self, row: (Vec2, Vec2, f32, f32)) {
        if self.len < ROWS {
            self.rows[self.len] = row;
            self.len += 1;
        }
    }

    fn spot(row: &(Vec2, Vec2, f32, f32), v: f32) -> Vec2 {
        row.0 + row.1 * v * if v > 0.0 { row.2 } else { row.3 }
    }

    fn at(&self, u: f32, v: f32) -> Vec2 {
        let f = u.clamp(0.0, 1.0) * (self.len - 1) as f32;
        let i = (f as usize).min(self.len - 2);
        Skin::spot(&self.rows[i], v).lerp(Skin::spot(&self.rows[i + 1], v), f - i as f32)
    }
}

impl Pen {
    fn at(&self, p: Vec2) -> Vec2 {
        let p = self.turn.rotate(p - self.pivot) + self.pivot;
        let x = p.x * self.dir * self.scale;
        self.origin + Vec2::new(x, p.y * self.scale + x * self.slope)
    }

    fn side(&self) -> f32 {
        if self.dir < 0.0 { -1.0 } else { 1.0 }
    }

    /// The same animal with a part turned round `pivot`.
    fn turned(self, pivot: Vec2, angle: f32) -> Pen {
        Pen { pivot, turn: Vec2::from_angle(angle), ..self }
    }

    /// A part that hangs on `joint`, like a head. `face` -1 looks back.
    fn part(self, joint: Vec2, face: f32, angle: f32) -> Pen {
        Pen { origin: self.at(joint), dir: self.dir * face, slope: 0.0, pivot: Vec2::ZERO, turn: Vec2::from_angle(angle), ..self }
    }

    /// The height of the ground under a foot, in the space of the animal.
    fn ground(&self, map: &Map, x: f32) -> f32 {
        let x = x * self.dir * self.scale;
        ((map.ground_height(self.origin.x + x) - self.origin.y - x * self.slope) / self.scale).clamp(-6.0, 5.0)
    }

    fn color(&self, c: Vec4, light: f32, rim: f32) -> Vec4 {
        let lit = c.truncate() * (Vec3::splat(light) + self.sun * rim);
        lit.lerp(Vec3::new(0.12, 0.135, 0.15) * (0.5 + 0.5 * self.sun), self.haze).extend(c.w)
    }

    /// Light from the sky on a surface that looks up by `up`, with the sun on its upper edge.
    fn lit(&self, c: Vec4, up: f32) -> Vec4 {
        self.color(c, 0.74 + 0.36 * up, 0.42 * ((up - 0.5) * 2.0).clamp(0.0, 1.0))
    }

    /// A smooth round part along its middle line. `paint` gives the coat from end to end and from belly to back.
    fn hull(&self, batch: &mut Batch, nodes: &[Node], fine: usize, paint: impl Fn(f32, f32) -> Vec4) -> Skin {
        let mut skin = Skin { rows: [(Vec2::ZERO, Vec2::Y, 0.0, 0.0); ROWS], len: 0 };
        let last = nodes.len() - 1;
        let get = |i: usize| (self.at(nodes[i].0), nodes[i].1 * self.scale, nodes[i].2 * self.scale);
        let edge = if self.ink { 0.5 } else { 0.0 };
        for i in 0..=last * fine {
            let seg = (i / fine).min(last - 1);
            let f = (i - seg * fine) as f32 / fine as f32;
            let [a, b, c, d] = [seg.saturating_sub(1), seg, seg + 1, (seg + 2).min(last)].map(get);
            let bow = [c.0 - a.0, a.0 * 2.0 - b.0 * 5.0 + c.0 * 4.0 - d.0, b.0 * 3.0 - a.0 - c.0 * 3.0 + d.0];
            let mid = b.0 + (bow[0] * f + bow[1] * f * f + bow[2] * f * f * f) * 0.5;
            let along = (bow[0] + bow[1] * 2.0 * f + bow[2] * 3.0 * f * f).normalize_or(Vec2::X);
            let normal = along.perp() * self.side();
            let (up, down) = (mix(b.1, c.1, ease(f)) + edge, mix(b.2, c.2, ease(f)) + edge);
            let cap = |way: f32| (mid + along * way * (up + down) * 0.3, normal, up * 0.5, down * 0.5);
            if i == 0 {
                skin.push(cap(-1.0));
            }
            skin.push((mid, normal, up, down));
            if i == last * fine {
                skin.push(cap(1.0));
            }
        }
        for r in 1..skin.len {
            let (from, to) = (&skin.rows[r - 1], &skin.rows[r]);
            if self.ink {
                let c = self.color(srgb(0.075, 0.065, 0.06), 1.0, 0.0);
                batch.quad([Skin::spot(from, -1.0), Skin::spot(to, -1.0), Skin::spot(to, 1.0), Skin::spot(from, 1.0)], FLAT, [c; 4]);
                continue;
            }
            let u = [(r - 1) as f32, r as f32].map(|k| k / (skin.len - 1) as f32);
            for l in 1..LANES.len() {
                let (low, high) = (LANES[l - 1], LANES[l]);
                let color = |row: &(Vec2, Vec2, f32, f32), u: f32, v: f32| self.lit(paint(u, v), row.1.y * v);
                batch.quad(
                    [Skin::spot(from, low), Skin::spot(to, low), Skin::spot(to, high), Skin::spot(from, high)],
                    FLAT,
                    [color(from, u[0], low), color(to, u[1], low), color(to, u[1], high), color(from, u[0], high)],
                );
            }
        }
        skin
    }

    /// A patch of another colour that follows the skin.
    fn patch(&self, batch: &mut Batch, skin: &Skin, at: Vec2, size: Vec2, seed: f32, c: Vec4) {
        if self.ink {
            return;
        }
        let rim = |k: usize| {
            let a = k as f32 / 12.0 * TAU;
            let r = 0.82 + 0.2 * (a * 2.0 + seed).sin() + 0.13 * (a * 3.0 + seed * 2.7).sin();
            let p = at + Vec2::from_angle(a) * size * r;
            Vec2::new(p.x.clamp(0.02, 0.98), p.y.clamp(-0.97, 0.97))
        };
        for k in (0..12).step_by(2) {
            let p = [at, rim(k), rim(k + 1), rim(k + 2)];
            batch.quad(p.map(|p| skin.at(p.x, p.y)), FLAT, p.map(|p| self.lit(c, p.y)));
        }
    }

    fn shape(&self, batch: &mut Batch, corners: [Vec2; 4], c: Vec4, light: [f32; 4]) {
        if !self.ink {
            batch.quad(corners.map(|p| self.at(p)), FLAT, light.map(|l| self.color(c, l, 0.0)));
        }
    }

    fn line(&self, batch: &mut Batch, a: Vec2, b: Vec2, width: f32, c: Vec4) {
        if !self.ink {
            batch.quad(stroke(self.at(a), self.at(b), width * self.scale), FLAT, [self.color(c, 1.0, 0.0); 4]);
        }
    }

    fn shadow(&self, batch: &mut Batch, map: &Map, half: f32) {
        let spot = |k: f32| {
            let x = self.origin.x + half * self.scale * k;
            Vec2::new(x, map.ground_height(x) + 0.3)
        };
        for (a, b) in [(-1.0, -0.5), (-0.5, 0.0), (0.0, 0.5), (0.5, 1.0f32)] {
            let dark = |k: f32| Vec4::new(0.01, 0.01, 0.015, 0.34 * (1.0 - k.abs()));
            let (p, q) = (spot(a), spot(b));
            batch.quad([p - Vec2::Y * 1.6, q - Vec2::Y * 1.6, q + Vec2::Y * 0.6, p + Vec2::Y * 0.6], FLAT, [dark(a), dark(b), dark(b), dark(a)]);
        }
    }
}

/// A leg with a hip, a knee, a hock and a foot.
struct Leg {
    hip: Vec2,
    foot: Vec2,
    bones: [f32; 3],
    bend: f32,
    /// How far the last bone leans back from upright.
    tilt: f32,
    /// Half the thickness at the four joints.
    thick: [f32; 4],
    toe: f32,
}

impl Leg {
    fn draw(&self, pen: &Pen, batch: &mut Batch, coat: Vec4, sock: Vec4) {
        let [upper, lower, last] = self.bones;
        let up = Vec2::new(-self.tilt.sin(), self.tilt.cos()) * last;
        let hock = self.hip + (self.foot + up - self.hip).clamp_length_max((upper + lower) * 0.995);
        let foot = hock - up;
        let knee = joint(self.hip, hock, upper, lower, self.bend);
        let nodes = [self.hip, knee, hock, foot];
        let nodes: [Node; 4] = std::array::from_fn(|i| (nodes[i], self.thick[i], self.thick[i]));
        pen.hull(batch, &nodes, 3, |u, _| if u > 0.66 { sock } else { coat });
        let t = self.thick[3];
        pen.hull(batch, &[(foot + Vec2::new(-t * 0.4, t * 0.6), t * 0.8, t * 0.6), (foot + Vec2::new(self.toe, t * 0.45), t * 0.55, t * 0.45)], 1, |_, _| tone(sock, 0.8));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum DogMood {
    Sleep,
    Sit,
    Sniff,
    Follow,
    Bark,
    Startle,
    Flee,
    Hide,
    /// On the way home again, low and careful.
    Back,
}

const HIP: usize = 0;
const CHEST: usize = 1;
const LONG: usize = 2;
const NECK: usize = 3;
const NOD: usize = 4;
const FACE: usize = 5;
const TAIL: usize = 6;
const EARS: usize = 7;
const CURL: usize = 8;

/// Heights of hip and chest, length, angles of neck and head, which way it looks, tail, ears back, curled up.
type DogPose = [f32; 9];
const SIT: DogPose = [5.0, 12.4, 0.66, 1.12, -0.08, 1.0, 3.2, 0.0, 0.0];
const NOSE_DOWN: DogPose = [13.8, 11.8, 1.0, -1.0, -0.85, 1.0, 2.9, 0.15, 0.0];
const PROUD: DogPose = [14.2, 14.0, 1.0, 0.85, -0.05, 1.0, 2.2, 0.0, 0.0];
const STIFF: DogPose = [14.6, 12.9, 1.02, 0.42, 0.05, 1.0, 2.35, 0.45, 0.0];
const FLINCH: DogPose = [9.5, 8.4, 0.9, 0.1, 0.1, 1.0, 4.3, 1.0, 0.0];
const BOLT: DogPose = [12.8, 12.0, 1.08, 0.22, -0.1, 1.0, 3.75, 1.0, 0.0];
const COWER: DogPose = [5.8, 5.0, 0.86, -0.05, 0.02, 1.0, 4.6, 1.0, 0.0];
const WARY: DogPose = [12.4, 11.0, 1.0, -0.05, -0.1, 1.0, 4.0, 0.7, 0.0];
const ASLEEP: DogPose = [4.0, 4.0, 0.8, 0.0, -0.12, -1.0, 3.2, 0.3, 1.0];

struct Coat {
    back: (f32, f32, f32),
    belly: (f32, f32, f32),
    legs: (f32, f32, f32),
    /// Ears that hang.
    soft: bool,
    /// How bushy the tail is.
    brush: f32,
}

const COATS: [Coat; 5] = [
    Coat { back: (0.24, 0.19, 0.15), belly: (0.58, 0.42, 0.26), legs: (0.55, 0.4, 0.25), soft: false, brush: 1.35 },
    Coat { back: (0.6, 0.44, 0.27), belly: (0.74, 0.62, 0.46), legs: (0.7, 0.57, 0.4), soft: true, brush: 0.85 },
    Coat { back: (0.13, 0.12, 0.125), belly: (0.2, 0.18, 0.17), legs: (0.66, 0.62, 0.56), soft: true, brush: 1.2 },
    Coat { back: (0.47, 0.46, 0.45), belly: (0.68, 0.65, 0.6), legs: (0.6, 0.57, 0.53), soft: false, brush: 1.5 },
    Coat { back: (0.46, 0.25, 0.14), belly: (0.6, 0.36, 0.2), legs: (0.5, 0.29, 0.16), soft: true, brush: 0.7 },
];

struct Dog {
    pos: Vec2,
    vel: f32,
    facing: f32,
    way: f32,
    phase: f32,
    pose: Springs<9>,
    mood: DogMood,
    left: f32,
    goal: f32,
    home: f32,
    range: (f32, f32),
    threat: f32,
    /// Seconds since the last loud noise.
    calm: f32,
    /// Seconds until it takes interest in people again.
    shy: f32,
    /// 1 right at a bark, then it fades.
    bark: f32,
    bark_in: f32,
    coat: usize,
    size: f32,
    collar: bool,
    seed: f32,
}

impl Dog {
    fn set(&mut self, mood: DogMood, left: f32) {
        self.mood = mood;
        self.left = left;
    }

    fn rest(&mut self) {
        let r = fastrand::f32();
        if self.calm > 22.0 && r < 0.3 {
            self.set(DogMood::Sleep, rand(25.0, 60.0));
        } else if r < 0.72 {
            self.goal = (self.home + rand(-260.0, 260.0)).clamp(self.range.0, self.range.1);
            self.set(DogMood::Sniff, rand(8.0, 16.0));
        } else {
            self.set(DogMood::Sit, rand(5.0, 12.0));
        }
    }

    /// Beside a wall or a wreck, away from the noise and not past it.
    fn shelter(&self, map: &Map) -> f32 {
        let (lo, hi) = self.range;
        let wrecks = map.wrecks.iter().flat_map(|w| [w.foot.x - 13.0, w.foot.x + WRECK.x + 13.0]);
        let x = self.pos.x;
        let worth = |c: f32| {
            let past = (c - x) * (self.threat - x) > 0.0 && (c - x).abs() > (self.threat - x).abs() * 0.5;
            (c - self.threat).abs().min(1100.0) - (c - x).abs() * 0.45 - if past { 900.0 } else { 0.0 }
        };
        wrecks.filter(|c| *c > lo && *c < hi).chain([lo, hi]).max_by(|a, b| worth(*a).total_cmp(&worth(*b))).unwrap_or(x)
    }

    fn stride(&self) -> f32 {
        (15.0 + self.vel.abs() * 0.2) * self.size
    }
}

/// Goes to `goal` and slows down in time. Says whether it is there.
fn walk(x: &mut f32, vel: &mut f32, way: &mut f32, goal: f32, speed: f32, grip: f32, dt: f32) -> bool {
    let off = goal - *x;
    let there = off.abs() < 3.0;
    let wish = if there { 0.0 } else { off.signum() * speed.min((off.abs() * grip).sqrt()) };
    *vel = toward(*vel, wish, grip * dt);
    *x += *vel * dt;
    if wish.abs() > 4.0 {
        *way = wish.signum();
    }
    there
}

/// Finds homes for the animals of a new map, and measures the free ground again when the map changes.
fn place(sim: Res<Sim>, time: Res<Time>, snapped: Res<Snapped>, mut animals: ResMut<Animals>) {
    let world = &sim.0;
    let map = &world.map;
    let key = map.seed;
    if animals.key != Some(key) {
        *animals = populate(world);
        animals.key = Some(key);
        animals.revision = map.revision;
        return;
    }
    let animals = &mut *animals;
    animals.perches.retain(|p| p.pole.is_none_or(|foot| !snapped.0.contains(&foot)));
    animals.measure_in -= time.delta_secs();
    if animals.revision == map.revision || animals.measure_in > 0.0 {
        return;
    }
    animals.revision = map.revision;
    animals.measure_in = 1.5;
    for d in &mut animals.dogs {
        d.range = stretch(world, d.pos.x, 1100.0);
    }
    for c in &mut animals.cows {
        c.range = stretch(world, c.pos.x, 420.0);
    }
    for p in animals.perches.iter_mut().filter(|p| p.pole.is_none()) {
        p.at.y = top(map, p.at);
    }
    for s in &mut animals.spots {
        s.at.y = top(map, s.at);
    }
}

fn populate(world: &SimWorld) -> Animals {
    let map = &world.map;
    let place = Place::of(map.seed);
    let mut rng = fastrand::Rng::with_seed(map.seed ^ 0xD06_CA7);
    let mut out = Animals { skein_in: 14.0 + rng.f32() * 30.0, ..default() };
    let beside = |rng: &mut fastrand::Rng, reach: f32| {
        let (lo, hi) = map.buildings[rng.usize(..map.buildings.len())].backdrop;
        let off = 30.0 + rng.f32() * reach;
        if rng.bool() { hi.x + off } else { lo.x - off }
    };
    let homely = !map.buildings.is_empty();

    let dogs = match place {
        Place::Farm => 1,
        _ => 0,
    };
    let first = rng.usize(..COATS.len());
    let tries = if homely { dogs * 5 } else { 0 };
    for k in 0..tries {
        if out.dogs.len() == dogs {
            break;
        }
        let x = beside(&mut rng, 180.0);
        if x < 900.0 || x > map.width - 900.0 || !open(map, x, 8.0) || out.dogs.iter().any(|d| (d.home - x).abs() < 900.0) {
            continue;
        }
        let range = stretch(world, x, 1100.0);
        if range.1 - range.0 < 150.0 {
            continue;
        }
        let mood = [DogMood::Sleep, DogMood::Sit, DogMood::Sniff][rng.usize(..3)];
        let way = if rng.bool() { 1.0 } else { -1.0 };
        out.dogs.push(Dog {
            pos: Vec2::new(x, map.ground_height(x)),
            vel: 0.0,
            facing: way,
            way,
            phase: 0.0,
            pose: Springs::new(if mood == DogMood::Sleep { ASLEEP } else { SIT }),
            mood,
            left: 6.0 + rng.f32() * 20.0,
            goal: x,
            home: x,
            range,
            threat: x,
            calm: 30.0,
            shy: 3.0,
            bark: 0.0,
            bark_in: 0.0,
            coat: (first + k) % COATS.len(),
            size: 0.95 + rng.f32() * 0.22,
            collar: rng.f32() < 0.4,
            seed: rng.f32() * 50.0,
        });
    }

    let mut x = 700.0;
    while x < map.width - 700.0 {
        x += 260.0 + rng.f32() * 420.0;
        if open(map, x, 45.0) {
            let (lo, hi) = stretch(world, x, 60.0);
            if hi - lo > 70.0 {
                out.spots.push(Spot { at: Vec2::new((lo + hi) * 0.5, map.ground_height((lo + hi) * 0.5)), half: 38.0 });
            }
        }
    }
    for b in &map.buildings {
        let (lo, hi) = b.backdrop;
        if let Some(&y) = b.levels.get(b.storeys as usize).filter(|_| hi.x - lo.x > 120.0) {
            let at = Vec2::new(mix(lo.x + 45.0, hi.x - 45.0, rng.f32()), y);
            out.spots.push(Spot { at: Vec2::new(at.x, top(map, at)), half: 34.0 });
            for x in [lo.x + 6.0, hi.x - 6.0] {
                if rng.f32() < 0.6 {
                    out.perches.push(Perch { at: Vec2::new(x, top(map, Vec2::new(x, y + 20.0))), pole: None });
                }
            }
        }
    }
    let mut order: Vec<usize> = (0..out.spots.len()).collect();
    rng.shuffle(&mut order);
    let flocks = if place == Place::Trenches { 2 } else { 4 };
    for &i in order.iter().take(flocks) {
        let spot = out.spots[i];
        let birds = (0..6 + rng.usize(..6))
            .map(|_| {
                let x = spot.at.x + (rng.f32() * 2.0 - 1.0) * spot.half;
                let pos = Vec2::new(x, top(map, Vec2::new(x, spot.at.y)));
                Sparrow { pos, vel: Vec2::ZERO, facing: if rng.bool() { 1.0 } else { -1.0 }, up: false, wait: 0.0, act: rng.f32() * 2.0, peck: 0.0, hop: None, phase: rng.f32(), seed: rng.f32() * 60.0 }
            })
            .collect();
        out.flocks.push(Flock { birds, spot, air: None });
    }

    out.perches.extend(poles(map).into_iter().map(|p| Perch { at: p.top, pole: Some(p.foot) }));
    out.perches.extend(map.wrecks.iter().map(|w| {
        let at = w.foot + WRECK * Vec2::new(0.45, 1.0);
        Perch { at: Vec2::new(at.x, top(map, at)), pole: None }
    }));
    let mut order: Vec<usize> = (0..out.perches.len()).collect();
    rng.shuffle(&mut order);
    for &i in order.iter().take(8) {
        let at = out.perches[i].at;
        out.crows.push(Crow { pos: at, vel: Vec2::ZERO, facing: if rng.bool() { 1.0 } else { -1.0 }, goal: at, fly: None, wait: None, act: rng.f32() * 4.0, look: 0.0, caw: 0.0, phase: 0.0, beat: 0.0, seed: rng.f32() * 60.0 });
    }

    let grass = |x: f32| {
        let w = biome::weights(map, x);
        w[Biome::Steppe as usize] + w[Biome::Marsh as usize] + if matches!(place, Place::Hill | Place::Village) { w[Biome::Autumn as usize] } else { 0.0 }
    };
    let pastures = if place == Place::Farm { 2 } else { 0 };
    let mut herds: Vec<f32> = Vec::new();
    for _ in 0..40 {
        if herds.len() == pastures {
            break;
        }
        let x = 1000.0 + rng.f32() * (map.width - 2000.0).max(1.0);
        let range = stretch(world, x, 420.0);
        if grass(x) < 0.7 || range.1 - range.0 < 330.0 || herds.iter().any(|h| (h - x).abs() < 2200.0) {
            continue;
        }
        herds.push(x);
        let herd = 2 + rng.usize(..if herds.len() == 1 { 3 } else { 2 });
        let coat = rng.usize(..3);
        for k in 0..herd {
            let at = mix(range.0, range.1, (k as f32 + 0.25 + 0.5 * rng.f32()) / herd as f32);
            let mood = if rng.f32() < 0.28 { CowMood::Rest } else { CowMood::Graze };
            out.cows.push(Cow {
                pos: Vec2::new(at, map.ground_height(at)),
                vel: 0.0,
                facing: 1.0,
                way: if rng.bool() { 1.0 } else { -1.0 },
                phase: rng.f32(),
                pose: Springs::new(if mood == CowMood::Rest { LYING } else { GRAZING }),
                mood,
                left: 4.0 + rng.f32() * 14.0,
                goal: at,
                range,
                noise: at,
                tail: 0.0,
                tail_vel: 0.0,
                swish_in: rng.f32() * 4.0,
                moo: 0.0,
                coat: if rng.f32() < 0.25 { rng.usize(..3) } else { coat },
                bell: k == 0,
                size: 0.8 + rng.f32() * 0.1,
                seed: rng.f32() * 30.0,
            });
        }
    }
    out
}

fn run_dogs(sim: Res<Sim>, me: Res<LocalPlayer>, time: Res<Time>, stir: Res<Stir>, mut animals: ResMut<Animals>, mut voices: MessageWriter<Voice>) {
    let (dt, t) = (time.delta_secs().min(0.033), time.elapsed_secs());
    let map = &sim.0.map;
    let team = sim.0.soldiers.iter().find(|s| s.id == me.0).map(|s| s.team);
    for d in &mut animals.dogs {
        d.left -= dt;
        d.shy -= dt;
        d.calm += dt;
        d.bark = (d.bark - dt * 4.5).max(0.0);
        let nose = d.pos + Vec2::Y * 10.0;
        let mut speak = |kind: Sound, volume: f32| {
            voices.write(Voice { kind, pos: nose, volume });
        };
        if let Some(from) = loud(&stir, nose, 430.0) {
            d.calm = 0.0;
            let close = (from.x - d.pos.x).abs() < 230.0;
            match d.mood {
                DogMood::Startle | DogMood::Flee => {}
                DogMood::Hide if !close => d.left = d.left.max(rand(4.0, 8.0)),
                _ => d.set(DogMood::Startle, rand(0.09, 0.2)),
            }
            d.threat = from.x;
        }
        let near = |friend: bool, reach: f32| {
            sim.0
                .soldiers
                .iter()
                .filter(|s| s.alive && (Some(s.team) == team) == friend && (s.pos.y - d.pos.y).abs() < 80.0 && (s.pos.x - d.pos.x).abs() < reach)
                .min_by(|a, b| (a.pos.x - d.pos.x).abs().total_cmp(&(b.pos.x - d.pos.x).abs()))
                .map(|s| (s.pos.x, s.vel.x))
        };
        let (friend, stranger) = (near(true, 330.0), near(false, 330.0));
        let nearest = [friend, stranger].into_iter().flatten().min_by(|a, b| (a.0 - d.pos.x).abs().total_cmp(&(b.0 - d.pos.x).abs()));
        if matches!(d.mood, DogMood::Sit | DogMood::Sniff) && d.shy <= 0.0 {
            if stranger.is_some_and(|s| (s.0 - d.pos.x).abs() < 190.0) {
                d.set(DogMood::Bark, rand(2.4, 4.2));
                d.bark_in = 0.45;
                speak(Sound::Growl, 0.35);
            } else if friend.is_some_and(|s| (s.0 - d.pos.x).abs() < 120.0 && s.1.abs() > 15.0) {
                d.set(DogMood::Follow, rand(6.0, 12.0));
            }
        }

        let mut want;
        let (mut goal, mut speed, mut stiff, mut grip) = (d.pos.x, 0.0, 60.0, 200.0);
        let mut look = None;
        match d.mood {
            DogMood::Sleep => {
                (want, stiff) = (ASLEEP, 11.0);
                if d.left <= 0.0 || nearest.is_some_and(|s| (s.0 - d.pos.x).abs() < 140.0 && s.1.abs() > 40.0) {
                    d.set(DogMood::Sit, rand(4.0, 8.0));
                    d.shy = d.shy.max(2.0);
                }
            }
            DogMood::Sit => {
                (want, stiff, look) = (SIT, 26.0, nearest);
                // Now and then it tilts its head.
                want[NOD] += 0.16 * ((t * 0.5 + d.seed).sin() * 4.0).clamp(-1.0, 1.0);
                if d.left <= 0.0 {
                    d.rest();
                }
            }
            DogMood::Sniff => {
                want = NOSE_DOWN;
                goal = d.goal;
                let pause = (t * 0.6 + d.seed).sin() > 0.45;
                speed = if pause { 0.0 } else { 30.0 };
                want[NECK] += 0.1 * (t * 2.3 + d.seed).sin();
                want[NOD] += 0.07 * (t * 9.0).sin();
                if d.left <= 0.0 || (goal - d.pos.x).abs() < 4.0 {
                    d.rest();
                }
            }
            DogMood::Follow => {
                want = PROUD;
                look = friend;
                if let Some((x, vel)) = friend {
                    let heel = x - if vel.abs() > 15.0 { vel.signum() } else { d.way } * 40.0;
                    if (heel - d.pos.x).abs() > 16.0 {
                        (goal, speed, grip) = (heel, (vel.abs() + (heel - d.pos.x).abs() * 0.5).clamp(45.0, 190.0), 330.0);
                    }
                }
                if d.left <= 0.0 || friend.is_none() {
                    d.set(DogMood::Sit, rand(4.0, 7.0));
                    d.shy = 18.0;
                }
            }
            DogMood::Bark => {
                (want, stiff, look) = (STIFF, 110.0, stranger);
                if let Some((x, _)) = stranger {
                    d.way = (x - d.pos.x).signum();
                }
                d.bark_in -= dt;
                if d.bark_in <= 0.0 {
                    d.bark = 1.0;
                    d.bark_in = if fastrand::f32() < 0.55 { rand(0.3, 0.42) } else { rand(0.8, 1.3) };
                    // The bark throws the chest up and back.
                    d.pose.v[CHEST] += 26.0;
                    d.pose.v[HIP] -= 12.0;
                    d.pose.v[NECK] += 3.0;
                    speak(Sound::Bark, 0.55);
                }
                if d.left <= 0.0 {
                    d.set(DogMood::Sit, rand(3.0, 6.0));
                    d.shy = 14.0;
                }
            }
            DogMood::Startle => {
                (want, stiff) = (FLINCH, 190.0);
                if d.left <= 0.0 {
                    d.goal = d.shelter(map);
                    if fastrand::f32() < 0.35 {
                        speak(Sound::Whine, 0.4);
                    }
                    d.set(DogMood::Flee, 9.0);
                }
            }
            DogMood::Flee => {
                (want, goal, speed, stiff, grip) = (BOLT, d.goal, 250.0, 90.0, 620.0);
                if d.left <= 0.0 || (goal - d.pos.x).abs() < 4.0 {
                    d.set(DogMood::Hide, rand(6.0, 11.0));
                }
            }
            DogMood::Hide => {
                (want, stiff) = (COWER, 45.0);
                look = Some((d.threat, 0.0));
                if d.calm < 4.0 && fastrand::f32() < dt * 0.12 {
                    speak(Sound::Whine, 0.3);
                }
                if d.left <= 0.0 {
                    d.set(DogMood::Back, 40.0);
                }
            }
            DogMood::Back => {
                (want, goal, look) = (WARY, d.home, nearest);
                // A few steps, then it stops and listens with one paw ready.
                speed = if (t * 0.9 + d.seed).sin() > 0.2 { 0.0 } else { 36.0 };
                if speed == 0.0 {
                    want[NECK] = 0.55;
                    want[EARS] = 0.2;
                }
                if d.left <= 0.0 || (goal.clamp(d.range.0, d.range.1) - d.pos.x).abs() < 5.0 {
                    d.home = d.pos.x;
                    d.set(DogMood::Sit, rand(5.0, 9.0));
                }
            }
        }
        if let Some((x, _)) = look {
            want[FACE] = if (x - d.pos.x) * d.way < -14.0 { -1.0 } else { 1.0 };
        }
        d.pose.pull(want, stiff, dt);
        let goal = goal.clamp(d.range.0, d.range.1);
        walk(&mut d.pos.x, &mut d.vel, &mut d.way, goal, speed, grip, dt);
        d.facing = toward(d.facing, d.way, dt * 8.0);
        d.phase = (d.phase + d.vel * d.way * dt / d.stride()).rem_euclid(1.0);
        d.pos.y += (map.ground_height(d.pos.x) - d.pos.y) * (dt * 20.0).min(1.0);
    }
}

fn draw_dog(batch: &mut Batch, pen: Pen, map: &Map, d: &Dog, t: f32) {
    let coat = &COATS[d.coat];
    let [back, belly, legs] = [coat.back, coat.belly, coat.legs].map(|c| srgb(c.0, c.1, c.2));
    let p = &d.pose.x;
    let curl = p[CURL].clamp(0.0, 1.0);
    let gait = Gait::at(d.vel, 85.0, 170.0, d.stride() / d.size, 3.4);
    let beat = d.phase * TAU;
    let bob = gait.amount * mix(0.45 * (beat * 2.0).sin(), 1.5 * beat.sin(), gait.gallop);
    let flex = gait.gallop * (beat + 0.9).sin();
    let rock = gait.gallop * 1.5 * (beat + 1.6).sin();
    let breath = (t * if d.calm < 8.0 { 11.0 } else { 2.0 } + d.seed).sin() * if d.calm < 8.0 { 0.24 } else { 0.16 };
    let shiver = if d.mood == DogMood::Hide { (t * 71.0).sin() * 0.16 + (t * 53.0).sin() * 0.1 } else { 0.0 };

    let hip = Vec2::new((-7.0 + flex * 0.9) * p[LONG] + shiver, p[HIP] + bob - rock);
    let chest = Vec2::new((6.2 - flex * 0.8) * p[LONG] + shiver, p[CHEST] + bob + rock);
    let along = (chest - hip).normalize_or(Vec2::X);
    let up = along.perp();
    let mid = |k: f32, lift: f32| hip.lerp(chest, k) + up * lift;
    let body = [
        (hip - along * 1.9 - up * 0.3, 1.1, 1.5),
        (hip, 2.2, 2.9),
        (mid(0.33, 0.35 + flex * 1.3), 2.0, 2.0),
        (mid(0.68, 0.1 + flex * 0.8), 2.5 + breath * 0.4, 3.4 + breath),
        (chest, 2.7, 3.9 + breath * 0.5),
        (chest + along * 2.3 + up * 0.5, 1.6, 2.3),
    ];
    let heap = [n(-6.0, 3.0, 2.1, 2.5), n(-4.3, 4.1, 3.3, 3.8), n(-1.4, 4.9, 3.4 + breath, 4.5), n(1.9, 4.8, 3.2 + breath, 4.4), n(4.8, 3.9, 2.8, 3.6), n(6.6, 2.9, 1.5, 2.3)];
    let body = blend(body, heap, ease(curl));

    let slack = 1.0 - ease(curl * 1.4);
    let leg = |k: usize| {
        let (foot, fold) = gait.foot(d.phase, k);
        let near = if k < 2 { 0.0 } else { 0.9 };
        if k % 2 == 0 {
            let low = ((10.5 - p[HIP]) / 5.5).clamp(0.0, 1.0);
            let hip = hip + Vec2::new(0.3 + near, -0.7);
            let x = hip.x - 0.6 + low * 3.6 + foot.x;
            Leg { hip, foot: Vec2::new(x, foot.y + pen.ground(map, x)), bones: [6.0, 6.1, 4.4], bend: 1.0, tilt: 0.28 + fold * 0.85 + low * 1.05, thick: [2.3, 1.45, 0.72, 0.62].map(|w| w * slack), toe: 1.5 * slack }
        } else {
            let low = ((9.5 - p[CHEST]) / 4.5).clamp(0.0, 1.0);
            let hip = chest + Vec2::new(0.1 + near, -1.3);
            let ready = if d.mood == DogMood::Back && k == 1 { (1.0 - gait.amount) * 1.8 } else { 0.0 };
            let x = hip.x + 0.4 + low * 3.6 + ready * 0.8 + foot.x;
            Leg { hip, foot: Vec2::new(x, foot.y + ready + pen.ground(map, x)), bones: [5.4, 5.6, 2.5], bend: -1.0, tilt: -0.08 + fold * 1.25 + low * 1.3, thick: [2.0, 1.15, 0.7, 0.6].map(|w| w * slack), toe: 1.5 * slack }
        }
    };

    let wag = match d.mood {
        DogMood::Follow => 0.5 * (t * 13.0).sin(),
        DogMood::Sit => 0.16 * (t * 7.0).sin() * (0.5 + 0.5 * (t * 0.8 + d.seed).sin()),
        DogMood::Bark => 0.12 * (t * 16.0).sin(),
        _ => 0.08 * (t * 2.2 + d.seed).sin(),
    };
    let around = [Vec2::new(-6.0, 2.4), Vec2::new(-5.0, 1.2), Vec2::new(-3.0, 0.95), Vec2::new(-0.9, 1.1), Vec2::new(0.9, 1.7)];
    let mut at = hip - along * 2.2 + up * 0.8;
    let tail: [Node; 5] = std::array::from_fn(|i| {
        let k = i as f32;
        let own = at;
        // Each joint follows the one before it a bit later.
        let angle = p[TAIL] - k * mix(0.24, 0.05, p[EARS].clamp(0.0, 1.0)) + wag * (0.4 + 0.3 * k) + gait.amount * 0.14 * (beat * 2.0 - k * 0.8).sin();
        at += Vec2::from_angle(angle) * 2.7;
        at.y = at.y.max(0.7);
        let wide = [0.8, 1.0, 1.05, 0.85, 0.25][i] * mix(0.8, coat.brush, (k * 0.5).min(1.0));
        (own.lerp(around[i], ease(curl)), wide, wide)
    });
    let draw_tail = |batch: &mut Batch| {
        pen.hull(batch, &tail, 3, |u, v| if u > 0.8 || v < -0.4 { belly } else { back });
    };

    let far = |c: Vec4| tone(c, 0.52);
    if slack > 0.05 {
        for k in [2, 3] {
            leg(k).draw(&pen, batch, far(back), far(legs));
        }
    }
    if curl < 0.5 {
        draw_tail(batch);
    }
    let skin = pen.hull(batch, &body, 3, |_, v| belly.lerp(back, ease((v + 0.45) / 0.6)));
    if d.coat == 2 {
        pen.patch(batch, &skin, Vec2::new(0.93, -0.35), Vec2::new(0.1, 0.55), d.seed, legs);
    }
    if slack > 0.05 {
        for k in [0, 1] {
            leg(k).draw(&pen, batch, belly.lerp(back, 0.72), legs);
        }
    }

    let thrust = d.bark * Vec2::new(1.5, 0.7);
    let nape = chest + along * 1.5 + up * 1.2;
    let nod_bob = gait.amount * (1.0 - gait.gallop) * 0.05 * (beat * 2.0 + 1.0).sin();
    let head = nape + Vec2::from_angle(p[NECK] + nod_bob) * 5.4 + thrust;
    let nape = nape.lerp(Vec2::new(5.0, 4.4), ease(curl));
    let head = head.lerp(Vec2::new(4.4, 2.9 + breath * 0.4), ease(curl));
    pen.hull(batch, &[(nape - along * 1.4, 2.0 * mix(1.0, 0.8, curl), 2.7 * mix(1.0, 0.7, curl)), (nape.lerp(head, 0.5), 1.75, 1.95), (head, 1.45, 1.5)], 3, |_, v| belly.lerp(back, ease((v + 0.5) / 0.7)));
    if d.collar && curl < 0.5 {
        let (at, across) = (nape.lerp(head, 0.55), (head - nape).normalize_or(Vec2::Y).perp());
        pen.line(batch, at - across * 1.9, at + across * 1.75, 0.8, srgb(0.42, 0.09, 0.07));
    }

    let face = p[FACE].clamp(-1.0, 1.0);
    let face = if face.abs() < 0.3 { 0.3 * if face < 0.0 { -1.0 } else { 1.0 } } else { face };
    let skull = pen.part(head, face, p[NOD] + d.bark * 0.22);
    let ears = p[EARS].clamp(0.0, 1.0);
    let ear = |pen: &Pen, batch: &mut Batch, x: f32, c: Vec4| {
        let flick = 0.12 * ((t * 0.9 + d.seed + x).sin() * 9.0 - 8.0).max(0.0);
        let root = Vec2::new(x, 1.5);
        if coat.soft {
            let tip = root + Vec2::from_angle(mix(-1.75, -2.7, ears) + flick) * 3.1;
            pen.hull(batch, &[(root, 0.5, 0.5), (root.lerp(tip, 0.55) + Vec2::new(0.1, 0.5), 0.95, 0.95), (tip, 0.45, 0.45)], 2, |_, _| c);
        } else {
            let tip = root + Vec2::from_angle(mix(1.75, 2.95, ears) + flick) * 3.0;
            pen.hull(batch, &[(root, 0.95, 0.95), (root.lerp(tip, 0.5), 0.7, 0.7), (tip, 0.12, 0.12)], 2, |_, _| c);
        }
    };
    ear(&skull, batch, 0.7, far(back));
    if d.bark > 0.05 {
        let drop = d.bark * 1.9;
        skull.shape(batch, [Vec2::new(1.6, -0.6), Vec2::new(5.4, -0.2), Vec2::new(5.0, -0.7 - drop * 0.5), Vec2::new(1.6, -1.0)], srgb(0.35, 0.1, 0.09), [0.7; 4]);
        skull.hull(batch, &[n(1.2, -0.9, 0.5, 0.5), (Vec2::new(4.9, -0.8 - drop), 0.32, 0.4)], 2, |_, _| belly);
    }
    skull.hull(batch, &[n(-0.9, 0.1, 1.45, 1.5), n(0.9, 0.35, 1.75, 1.75), n(2.5, 0.05, 1.3, 1.25), n(4.4, -0.3, 0.8, 0.85), n(5.9, -0.35, 0.62, 0.55)], 3, |u, v| if v < -0.1 || u > 0.72 { belly } else { back });
    ear(&skull, batch, -0.2, tone(back, 0.82));
    let dark = srgb(0.05, 0.045, 0.045);
    skull.shape(batch, [Vec2::new(5.7, -0.35), Vec2::new(6.6, -0.35), Vec2::new(6.5, 0.4), Vec2::new(5.6, 0.45)], dark, [1.0; 4]);
    if curl > 0.6 {
        skull.line(batch, Vec2::new(1.8, 0.4), Vec2::new(2.7, 0.25), 0.3, dark);
    } else {
        skull.shape(batch, [Vec2::new(1.85, 0.3), Vec2::new(2.65, 0.2), Vec2::new(2.6, 0.85), Vec2::new(2.0, 0.95)], dark, [1.0; 4]);
        skull.shape(batch, [Vec2::new(2.3, 0.6), Vec2::new(2.55, 0.6), Vec2::new(2.55, 0.85), Vec2::new(2.3, 0.85)], srgb(0.6, 0.58, 0.52), [1.0; 4]);
    }
    if curl >= 0.5 {
        draw_tail(batch);
    }
}

fn draw(sim: Res<Sim>, time: Res<Time>, daylight: Res<Daylight>, camera: Single<(&Transform, &Projection), With<MainCamera>>, animals: Res<Animals>, layers: Query<(&Layer, &Mesh2d)>, mut meshes: ResMut<Assets<Mesh>>) {
    let t = time.elapsed_secs();
    let map = &sim.0.map;
    let (mid, half) = view(*camera);
    let seen = |x: f32| (x - mid).abs() < half + 70.0;
    let rise = |x: f32, reach: f32| (map.ground_height(x + reach) - map.ground_height(x - reach)) / (2.0 * reach);
    let pen = |origin: Vec2, dir: f32, scale: f32| Pen { origin, dir, scale, slope: 0.0, turn: Vec2::X, pivot: Vec2::ZERO, sun: daylight.sun(), haze: 0.0, ink: false };
    let (mut street, mut pasture, mut sky) = (Batch::default(), Batch::default(), Batch::default());

    for c in animals.cows.iter().filter(|c| seen(c.pos.x)) {
        let pen = Pen { slope: rise(c.pos.x, 18.0), haze: 0.24, ..pen(c.pos, c.facing, c.size) };
        pen.shadow(&mut pasture, map, 34.0);
        for ink in [true, false] {
            farm::draw_cow(&mut pasture, Pen { ink, ..pen }, map, c, t);
        }
    }
    for d in animals.dogs.iter().filter(|d| seen(d.pos.x)) {
        let pen = Pen { slope: rise(d.pos.x, 8.0), ..pen(d.pos, d.facing, d.size) };
        pen.shadow(&mut street, map, 13.0);
        for ink in [true, false] {
            draw_dog(&mut street, Pen { ink, ..pen }, map, d, t);
        }
    }
    for b in animals.flocks.iter().flat_map(|f| &f.birds).filter(|b| seen(b.pos.x)) {
        birds::draw_sparrow(&mut street, pen(b.pos, b.facing, 1.0), b);
    }
    for c in animals.crows.iter().filter(|c| seen(c.pos.x)) {
        birds::draw_crow(&mut street, pen(c.pos, c.facing, 1.9), c);
    }
    if let Some(skein) = &animals.skein {
        birds::draw_skein(&mut sky, Pen { haze: 0.55, ..pen(skein.at, skein.way, 0.8) }, skein, t);
    }
    let mut batches = [Some(street), Some(pasture), Some(sky)];
    for (layer, mesh) in &layers {
        if let Some(batch) = batches[*layer as usize].take()
            && let Some(mut mesh) = meshes.get_mut(mesh)
        {
            batch.write(&mut mesh);
        }
    }
}
