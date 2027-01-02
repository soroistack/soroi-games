//! The plane that starts beside the cars on the airfield. Where it is depends only on the step of the race, so every try
//! races the same plane. After that it circles over the track.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use tenths_sim::car::HZ;

use crate::circuits::Act;
use crate::game::{Screen, Seen};
use crate::noise::smoothstep;
use crate::road::coral;
use crate::shape::{Shape, Skin, on, rgb};
use crate::sound::Loud;
use crate::synth::{Kind, Strike};

pub struct PlanePlugin;

impl Plugin for PlanePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, roar.run_if(in_state(Screen::Race)));
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Part {
    Body,
    /// They go in once it flies.
    Wheels,
    /// White lights that blink.
    Flash,
}

/// How hard it pulls, in m/s², and for how many seconds.
const PULL: f32 = 11.0;
const ROLL: f32 = 8.0;
/// Metres from where it stands to where it leaves the ground, and to where it turns right.
const LEAVES: f32 = 290.0;
const TURNS: f32 = 640.0;
const RADIUS: f32 = 430.0;
const HIGH: f32 = 118.0;

/// Metres it has gone after so many seconds.
fn way(t: f32) -> f32 {
    let roll = t.clamp(0.0, ROLL);
    PULL / 2.0 * roll * roll + PULL * ROLL * (t - ROLL).max(0.0)
}

fn height(s: f32) -> f32 {
    HIGH * smoothstep(LEAVES, LEAVES + 1100.0, s)
}

fn place_at(s: f32, foot: Vec3) -> Transform {
    let turn = ((s - TURNS) / RADIUS).max(0.0);
    let middle = foot + Vec3::new(RADIUS, 0.0, -TURNS);
    let flat = if turn > 0.0 { middle + Vec3::new(-turn.cos(), 0.0, -turn.sin()) * RADIUS } else { foot - Vec3::Z * s };
    let climb = (height(s + 2.0) - height(s - 2.0)) / 4.0;
    // The nose comes up a moment before the wheels do.
    let nose = 0.11 * smoothstep(LEAVES - 60.0, LEAVES + 20.0, s) * (1.0 - smoothstep(LEAVES + 200.0, LEAVES + 700.0, s));
    let ahead = Vec3::new(turn.sin(), climb + nose, -turn.cos());
    let mut place = Transform::from_translation(flat + Vec3::Y * height(s)).looking_to(ahead, Vec3::Y);
    place.rotate_local_z(-0.52 * smoothstep(TURNS - 80.0, TURNS + 140.0, s));
    place
}

pub fn fly(part: Part, foot: Vec3, tick: f64, t: f32, place: &mut Transform, shown: &mut Mut<Visibility>) {
    let s = way((tick / HZ as f64) as f32);
    *place = place_at(s, foot);
    let on = match part {
        Part::Body => true,
        Part::Wheels => height(s) < 16.0,
        Part::Flash => (t * 0.9).fract() < 0.07,
    };
    shown.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
}

/// Its engines when it starts, and each time it comes over the car.
fn roar(planes: Query<(&Act, &Transform)>, cars: Query<&Seen>, mut loud: MessageWriter<Loud>, mut was: Local<(f64, bool)>) {
    let Some(at) = planes.iter().find_map(|(act, place)| matches!(act, Act::Plane(Part::Body, _)).then_some(place.translation)) else { return };
    let Some(seen) = cars.iter().next() else { return };
    let close = seen.tick > 12.0 * HZ as f64 && at.distance(seen.pos) < 250.0;
    let pan = ((seen.rot.inverse() * (at - seen.pos)).normalize_or_zero().x * 0.8).clamp(-1.0, 1.0);
    if seen.tick > 0.0 && was.0 == 0.0 {
        loud.write(Loud(Strike { kind: Kind::Thunder(800.0), loud: 0.6, wait: 0.0, pan }));
    }
    if close && !was.1 {
        loud.write(Loud(Strike { kind: Kind::Thunder(600.0), loud: 0.8, wait: 0.0, pan }));
    }
    *was = (seen.tick, close);
}

fn white() -> LinearRgba {
    on(rgb(0.93, 0.94, 0.94), Skin::Painted)
}

fn dark() -> LinearRgba {
    on(LinearRgba::rgb(0.030, 0.034, 0.040), Skin::Painted)
}

/// Half a wing: where the front and the back edge are at its root and at its tip.
struct Wing {
    root: Vec3,
    tip: Vec3,
    root_wide: f32,
    tip_wide: f32,
    thick: f32,
}

fn wing(shape: &mut Shape, at: Transform, side: f32, w: &Wing, color: LinearRgba) {
    let v = |p: Vec3, back: f32, up: f32| at * Vec3::new(p.x * side, p.y + up, p.z + back);
    let four = |up: f32, thin: f32| {
        let q = [v(w.root, w.root_wide, up), v(w.tip, w.tip_wide, up * thin), v(w.tip, 0.0, up * thin), v(w.root, 0.0, up)];
        if side > 0.0 { q } else { [q[1], q[0], q[3], q[2]] }
    };
    let (low, top) = (four(-w.thick / 2.0, 0.4), four(w.thick / 2.0, 0.4));
    shape.hexa([low[0], low[1], low[2], low[3], top[0], top[1], top[2], top[3]], color);
}

/// A small airliner. Its nose looks to -z, and its wheels stand on y = 0.
pub fn body(shape: &mut Shape, at: Transform, paint: LinearRgba) {
    let v = |x: f32, y: f32, z: f32| at * Vec3::new(x, y, z);
    let paint = on(paint, Skin::Painted);
    let rings = [(0.0, 0.0), (0.03, 0.40), (0.16, 1.15), (0.30, 1.72), (0.36, 1.77), (0.36, 1.78), (0.41, 1.79), (0.41, 1.78), (0.82, 1.78), (0.90, 1.55), (0.96, 1.05), (0.99, 0.52), (1.0, 0.0)];
    shape.lathe(v(0.0, 3.7, 13.5), v(0.0, 3.2, -14.0), &rings, 22, |k| if k == 5 || k == 6 { paint } else { white() });
    for side in [-1.0f32, 1.0] {
        let main = Wing { root: Vec3::new(1.2, 2.45, -2.8), tip: Vec3::new(14.2, 3.4, 3.4), root_wide: 6.0, tip_wide: 1.6, thick: 0.46 };
        wing(shape, at, side, &main, white());
        let small = Wing { root: Vec3::new(0.4, 4.3, 9.6), tip: Vec3::new(5.2, 4.7, 12.4), root_wide: 3.0, tip_wide: 1.1, thick: 0.26 };
        wing(shape, at, side, &small, white());
        // The tip of the wing stands up.
        shape.cuboid(at * Transform::from_xyz(side * 14.2, 4.1, 4.3), Vec3::new(0.14, 1.5, 1.3), paint);
        let x = side * 5.0;
        shape.lathe(v(x, 1.65, 1.6), v(x, 1.65, -2.8), &[(0.0, 0.34), (0.16, 0.62), (0.72, 0.88), (1.0, 0.80)], 16, |k| if k > 2 { paint } else { white() });
        shape.lathe(v(x, 1.65, -2.70), v(x, 1.65, -3.0), &[(0.0, 0.80), (0.1, 0.70), (0.3, 0.16), (1.0, 0.0)], 16, |_| dark());
        shape.cuboid(at * Transform::from_xyz(x, 2.45, -0.4), Vec3::new(0.16, 0.7, 2.4), white());
        let glass = on(rgb(0.20, 0.27, 0.32), Skin::Pane);
        for i in 0..14 {
            shape.cuboid(at * Transform::from_xyz(side * 1.70, 3.95, -8.2 + i as f32 * 1.05), Vec3::new(0.08, 0.44, 0.32), glass);
        }
        let lamp = on(if side < 0.0 { rgb(1.0, 0.05, 0.03) } else { rgb(0.05, 1.0, 0.25) }, Skin::Paper);
        shape.cuboid(at * Transform::from_xyz(side * 14.2, 3.42, 3.36), Vec3::new(0.18, 0.12, 0.16), lamp);
    }
    // The tail, and the glass in front of the pilots.
    let fin = |x: f32, y: f32, z: f32| v(x, y, z);
    shape.hexa(
        [
            fin(-0.16, 4.6, 13.2), fin(0.16, 4.6, 13.2), fin(0.16, 4.9, 7.8), fin(-0.16, 4.9, 7.8),
            fin(-0.07, 9.6, 14.4), fin(0.07, 9.6, 14.4), fin(0.07, 9.6, 12.4), fin(-0.07, 9.6, 12.4),
        ],
        paint,
    );
    shape.cuboid(at * Transform::from_xyz(0.0, 4.38, -12.25).with_rotation(Quat::from_rotation_x(-0.32)), Vec3::new(1.3, 0.34, 1.1), dark());
}

pub fn wheels(shape: &mut Shape, at: Transform) {
    let v = |x: f32, y: f32, z: f32| at * Vec3::new(x, y, z);
    let steel = on(LinearRgba::rgb(0.40, 0.42, 0.44), Skin::Steel);
    for (x, z) in [(0.0f32, -9.6f32), (-2.3, 1.4), (2.3, 1.4)] {
        shape.tube(v(x, 0.4, z), v(x, 2.4, z), 0.10, steel);
        for side in [-0.32f32, 0.32] {
            shape.lathe(v(x + side - 0.13, 0.44, z), v(x + side + 0.13, 0.44, z), &[(0.0, 0.0), (0.0, 0.40), (0.2, 0.44), (0.8, 0.44), (1.0, 0.40), (1.0, 0.0)], 14, |_| dark());
        }
    }
}

/// A small plane with its wing on top, high enough for a car to go under it. Its nose looks to -z.
pub fn commuter(shape: &mut Shape, at: Transform, paint: LinearRgba) {
    let v = |x: f32, y: f32, z: f32| at * Vec3::new(x, y, z);
    let paint = on(paint, Skin::Painted);
    let glass = on(rgb(0.20, 0.27, 0.32), Skin::Pane);
    let steel = on(LinearRgba::rgb(0.40, 0.42, 0.44), Skin::Steel);
    let rings = [(0.0, 0.0), (0.02, 0.22), (0.30, 0.95), (0.45, 1.20), (0.50, 1.22), (0.50, 1.23), (0.56, 1.23), (0.56, 1.22), (0.86, 1.20), (0.94, 0.80), (0.99, 0.35), (1.0, 0.0)];
    shape.lathe(v(0.0, 3.0, 8.0), v(0.0, 2.1, -8.0), &rings, 18, |k| if k == 5 || k == 6 { paint } else { white() });
    for side in [-1.0f32, 1.0] {
        let main = Wing { root: Vec3::new(0.0, 3.62, -2.0), tip: Vec3::new(9.4, 3.85, -1.2), root_wide: 2.7, tip_wide: 1.4, thick: 0.34 };
        wing(shape, at, side, &main, white());
        let tail = Wing { root: Vec3::new(0.0, 6.35, 6.6), tip: Vec3::new(3.2, 6.45, 7.2), root_wide: 1.6, tip_wide: 0.9, thick: 0.18 };
        wing(shape, at, side, &tail, paint);
        shape.cuboid(at * Transform::from_xyz(side * 9.4, 3.95, -0.5), Vec3::new(0.12, 0.6, 1.4), paint);
        let x = side * 3.2;
        shape.lathe(v(x, 3.42, 1.0), v(x, 3.34, -3.6), &[(0.0, 0.10), (0.25, 0.40), (0.85, 0.46), (0.96, 0.30), (1.0, 0.0)], 12, |k| if k > 2 { paint } else { white() });
        for turn in [0.4f32, 0.4 + std::f32::consts::FRAC_PI_2] {
            shape.cuboid(at * Transform::from_xyz(x, 3.35, -3.5).with_rotation(Quat::from_rotation_z(turn)), Vec3::new(2.3, 0.16, 0.05), dark());
        }
        shape.tube(v(side * 0.9, 1.7, -0.8), v(side * 4.4, 3.65, -0.8), 0.06, steel);
        for i in 0..8 {
            shape.cuboid(at * Transform::from_xyz(side * 1.17, 2.55, -4.0 + i as f32 * 0.95), Vec3::new(0.10, 0.36, 0.40), glass);
        }
        shape.tube(v(side * 0.7, 1.5, 0.6), v(side * 1.25, 0.4, 0.6), 0.08, steel);
        shape.lathe(v(side * 1.25 - 0.12, 0.40, 0.6), v(side * 1.25 + 0.12, 0.40, 0.6), &[(0.0, 0.0), (0.0, 0.40), (1.0, 0.40), (1.0, 0.0)], 12, |_| dark());
    }
    shape.tube(v(0.0, 1.5, -5.8), v(0.0, 0.3, -5.8), 0.07, steel);
    shape.lathe(v(-0.10, 0.30, -5.8), v(0.10, 0.30, -5.8), &[(0.0, 0.0), (0.0, 0.30), (1.0, 0.30), (1.0, 0.0)], 12, |_| dark());
    shape.hexa(
        [
            v(-0.13, 3.5, 7.8), v(0.13, 3.5, 7.8), v(0.13, 3.7, 4.9), v(-0.13, 3.7, 4.9),
            v(-0.08, 6.4, 8.3), v(0.08, 6.4, 8.3), v(0.08, 6.4, 6.6), v(-0.08, 6.4, 6.6),
        ],
        paint,
    );
    shape.cuboid(at * Transform::from_xyz(0.0, 2.75, -6.45).with_rotation(Quat::from_rotation_x(-0.55)), Vec3::new(1.15, 0.30, 0.9), dark());
}

fn flash() -> Shape {
    let mut shape = Shape::default();
    let lamp = on(rgb(1.0, 1.0, 1.0), Skin::Paper);
    for (x, y, z) in [(-14.2, 4.9, 4.3), (14.2, 4.9, 4.3), (0.0, 9.75, 13.4), (0.0, 1.30, 0.0)] {
        shape.cuboid(Transform::from_xyz(x, y, z), Vec3::splat(0.34), lamp);
    }
    shape
}

/// The one that flies: its shapes, and what moves them.
pub fn sights(foot: Vec3) -> Vec<(Shape, Vec<Act>)> {
    let (mut plane, mut legs) = (Shape::default(), Shape::default());
    body(&mut plane, Transform::IDENTITY, coral());
    wheels(&mut legs, Transform::IDENTITY);
    vec![(plane, vec![Act::Plane(Part::Body, foot)]), (legs, vec![Act::Plane(Part::Wheels, foot)]), (flash(), vec![Act::Plane(Part::Flash, foot)])]
}
