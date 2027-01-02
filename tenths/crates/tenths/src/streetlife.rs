//! What lives and moves beside the road: traffic, walkers, animals on the meadows, birds, and wheels in the wind. All of
//! it follows the clock alone, so it stands still when the game does.

use std::f32::consts::TAU;
use std::sync::Arc;

use bevy::camera::visibility::VisibilityRange;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use fastrand::Rng;
use tenths_sim::ground::Land;
use tenths_sim::track::Track;

use crate::places::{Town, car, van};
use crate::shape::{Shape, Skin, on, rgb};
use crate::town::{bar, dark, glass, paint, panel, slab, steel, taper};

pub struct StreetlifePlugin;

impl Plugin for StreetlifePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (go, fly, swing));
    }
}

/// The meshes of all bodies. The numbers say which is which; a head or a wing comes right after its body.
pub struct Bodies(Vec<Handle<Mesh>>);

const VAN: usize = 3;
const TRAM: usize = 4;
/// Four people without legs.
const WALKER: usize = 5;
const WALKERS: usize = 4;
const LEG: usize = 9;
const COW: usize = 10;
const SHEEP: usize = 12;
const DEER: usize = 14;
const GULL: usize = 16;
const CROW: usize = 18;
const EAGLE: usize = 20;
const WEED: usize = 22;

/// Goes round a closed way.
#[derive(Component)]
pub struct Goes {
    way: Arc<[Vec3]>,
    speed: f32,
    from: f32,
    /// How much it goes up and down with each step.
    bob: f32,
}

/// Circles in the air.
#[derive(Component)]
pub struct Flies {
    middle: Vec3,
    radius: f32,
    speed: f32,
    from: f32,
}

/// Turns to and fro around a line through its own middle.
#[derive(Component)]
pub struct Swings {
    axis: Vec3,
    rest: f32,
    far: f32,
    speed: f32,
    from: f32,
}

/// One being of a track, not yet on the screen.
#[derive(Clone, Serialize, Deserialize)]
enum Being {
    Rides { body: usize, way: Arc<[Vec3]>, speed: f32, from: f32 },
    Walks { body: usize, way: Arc<[Vec3]>, speed: f32, from: f32 },
    Grazes { body: usize, at: Vec3, turn: f32, from: f32 },
    Flies { body: usize, middle: Vec3, radius: f32, speed: f32, from: f32, flap: f32 },
    Rolls { way: Arc<[Vec3]>, speed: f32, from: f32 },
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Life(Vec<Being>);

/// Who lives beside this track.
pub fn plan(track: &Track, town: &Town) -> Life {
    let land = track.ground.land;
    let mut dice = Rng::with_seed(track.seed ^ 0x57_4e_e7);
    let mut all = Vec::new();
    for path in &town.paths {
        let way: Arc<[Vec3]> = path.as_slice().into();
        let long = length(&way);
        let count = ((long / 55.0) as usize).clamp(1, 2);
        let tram = matches!(land, Land::City | Land::Metro) && dice.f32() < 0.3;
        for i in 0..count {
            let body = if land == Land::Port || dice.f32() < 0.25 { VAN } else { dice.usize(0..VAN) };
            all.push(Being::Rides { body: if tram { TRAM } else { body }, way: way.clone(), speed: if tram { 5.0 } else { 6.5 }, from: long * i as f32 / count as f32 });
            if tram {
                break;
            }
        }
    }
    for &(a, b) in &town.walks {
        // There on the one side, back on the other.
        let side = (b - a).cross(Vec3::Y).normalize_or(Vec3::X) * 0.45;
        let line = |s: f32, back: bool| (0..=6).map(move |i| a.lerp(b, (if back { 6 - i } else { i }) as f32 / 6.0) + side * s);
        let way: Arc<[Vec3]> = line(1.0, false).chain(line(-1.0, true)).map(|p| p.with_y(track.ground.high(p.x as f64, p.z as f64) as f32)).collect();
        for _ in 0..if matches!(land, Land::City | Land::Metro) { 2 } else { 1 } {
            all.push(Being::Walks { body: WALKER + dice.usize(0..WALKERS), way: way.clone(), speed: 1.0 + dice.f32() * 0.6, from: dice.f32() * length(&way) });
        }
    }
    let beast = match land {
        Land::Alps => COW,
        Land::Coast | Land::Autumn | Land::Airfield => SHEEP,
        _ => DEER,
    };
    for &(middle, radius) in town.meadows.iter().take(9) {
        for i in 0..4 {
            let a = (i as f32 + dice.f32() * 0.7) / 4.0 * TAU;
            let p = middle + Vec3::new(a.cos(), 0.0, a.sin()) * radius * (0.35 + dice.f32() * 0.6);
            let at = p.with_y(track.ground.high(p.x as f64, p.z as f64) as f32);
            all.push(Being::Grazes { body: beast, at, turn: dice.f32() * TAU, from: dice.f32() * 9.0 });
        }
    }
    let (bird, count, radius, high, speed, flap) = match land {
        Land::Coast | Land::Port | Land::Lagoon => (GULL, 12, 17.0, 20.0, 8.5, 0.35),
        Land::Autumn | Land::Winter | Land::Blossom | Land::Timber | Land::Airfield => (CROW, 10, 13.0, 21.0, 8.0, 0.75),
        Land::City | Land::Metro => (GULL, 9, 15.0, 34.0, 8.0, 0.45),
        Land::Alps | Land::Canyon | Land::Gorge | Land::Summit => (EAGLE, 3, 32.0, 42.0, 9.0, 0.12),
        Land::Volcano | Land::Salt => return Life(all),
    };
    for i in 0..count {
        // Three flocks along the way.
        let flock = i % 3;
        let node = &track.nodes[track.nodes.len() * (flock * 2 + 1) / 6];
        let out = node.right().as_vec3() * if flock == 1 { -38.0 } else { 38.0 };
        let middle = node.pos.as_vec3() + out + Vec3::Y * (high + dice.f32() * 5.0) + Vec3::new(dice.f32() - 0.5, 0.0, dice.f32() - 0.5) * 9.0;
        let radius = radius * (0.8 + dice.f32() * 0.5);
        all.push(Being::Flies { body: bird, middle, radius, speed: speed / radius * (0.9 + dice.f32() * 0.2), from: dice.f32() * TAU, flap });
    }
    if land == Land::Canyon {
        for _ in 0..7 {
            let node = &track.nodes[dice.usize(0..track.nodes.len())];
            let (right, ahead) = (node.right().as_vec3().with_y(0.0).normalize_or(Vec3::X), node.fwd.as_vec3().with_y(0.0).normalize_or(Vec3::Z));
            let middle = node.pos.as_vec3() + right * (node.half as f32 + 16.0) * if dice.bool() { 1.0 } else { -1.0 };
            let line = |back: bool| (0..=12).map(move |i| middle + ahead * ((if back { 12 - i } else { i }) as f32 * 3.0 - 18.0) + right * if back { 0.8 } else { -0.8 });
            let ground = |p: Vec3| p.with_y(track.ground.high(p.x as f64, p.z as f64) as f32 + 0.42);
            let way: Arc<[Vec3]> = line(false).chain(line(true)).map(ground).collect();
            // Only on open ground.
            let steep = way.windows(2).any(|p| (p[0].y - p[1].y).abs() > 1.4) || way.iter().any(|p| track.ground.away(p.x as f64, p.z as f64) < 5.0);
            if !steep {
                all.push(Being::Rolls { way, speed: 1.6 + dice.f32() * 1.6, from: dice.f32() * 60.0 });
            }
        }
    }
    Life(all)
}

fn length(way: &[Vec3]) -> f32 {
    (0..way.len()).map(|i| way[i].distance(way[(i + 1) % way.len()])).sum()
}

/// The place and the direction after that many metres.
fn along(way: &[Vec3], far: f32) -> (Vec3, Vec3) {
    let mut left = far.rem_euclid(length(way).max(0.1));
    for i in 0..way.len() {
        let (a, b) = (way[i], way[(i + 1) % way.len()]);
        let long = a.distance(b);
        if left <= long && long > 0.0 {
            return (a.lerp(b, left / long), (b - a) / long);
        }
        left -= long;
    }
    (way[0], Vec3::NEG_Z)
}

/// Puts them on the screen. `mark` is on all that have no parent.
pub fn spawn(commands: &mut Commands, life: &Life, bodies: &Bodies, material: impl Bundle + Clone, mark: impl Bundle + Clone) {
    let mesh = |body: usize| Mesh3d(bodies.0[body].clone());
    let small = || (NotShadowCaster, VisibilityRange::abrupt(0.0, 190.0));
    for being in &life.0 {
        match being.clone() {
            Being::Rides { body, way, speed, from } => {
                let at = Transform::from_translation(way[0]);
                commands.spawn((mark.clone(), mesh(body), material.clone(), at, Goes { way, speed, from, bob: 0.0 }));
            }
            Being::Walks { body, way, speed, from } => {
                let at = Transform::from_translation(way[0]);
                let id = commands.spawn((mark.clone(), mesh(body), material.clone(), at, small(), Goes { way, speed, from, bob: 0.035 })).id();
                for s in [-1.0f32, 1.0] {
                    commands.spawn((
                        ChildOf(id),
                        mesh(LEG),
                        material.clone(),
                        small(),
                        Transform::from_xyz(0.09 * s, 0.86, 0.0),
                        Swings { axis: Vec3::X, rest: 0.0, far: 0.46, speed: speed * 4.4, from: from * 4.4 + if s > 0.0 { std::f32::consts::PI } else { 0.0 } },
                    ));
                }
            }
            Being::Grazes { body, at, turn, from } => {
                let place = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(turn));
                let id = commands.spawn((mark.clone(), mesh(body), material.clone(), place, VisibilityRange::abrupt(0.0, 190.0))).id();
                let neck = if body == COW {
                    Vec3::new(0.0, 1.22, -0.80)
                } else if body == SHEEP {
                    Vec3::new(0.0, 0.74, -0.46)
                } else {
                    Vec3::new(0.0, 1.10, -0.52)
                };
                // The head is most of the time at the grass and comes up now and then.
                commands.spawn((
                    ChildOf(id),
                    mesh(body + 1),
                    material.clone(),
                    small(),
                    Transform::from_translation(neck),
                    Swings { axis: Vec3::X, rest: -0.85, far: 0.80, speed: 0.42, from },
                ));
            }
            Being::Flies { body, middle, radius, speed, from, flap } => {
                let id = commands
                    .spawn((mark.clone(), mesh(body), material.clone(), Transform::from_translation(middle), NotShadowCaster, Flies { middle, radius, speed, from }))
                    .id();
                for s in [-1.0f32, 1.0] {
                    // The left wing is the right one turned over.
                    let turn = if s > 0.0 { Quat::IDENTITY } else { Quat::from_rotation_y(std::f32::consts::PI) };
                    let hinge = commands.spawn((ChildOf(id), Transform::from_rotation(turn), Visibility::default())).id();
                    commands.spawn((
                        ChildOf(hinge),
                        mesh(body + 1),
                        material.clone(),
                        NotShadowCaster,
                        Transform::default(),
                        Swings { axis: Vec3::Z, rest: 0.14, far: flap, speed: if flap < 0.2 { 1.6 } else { 9.0 }, from: from * 3.0 },
                    ));
                }
            }
            Being::Rolls { way, speed, from } => {
                let at = Transform::from_translation(way[0]);
                let id = commands.spawn((mark.clone(), at, Visibility::default(), Goes { way, speed, from, bob: 0.0 })).id();
                commands.spawn((ChildOf(id), mesh(WEED), material.clone(), small(), Transform::default(), Swings { axis: Vec3::NEG_X, rest: 0.0, far: 0.0, speed: speed / 0.42, from }));
            }
        }
    }
}

fn go(time: Res<Time>, mut all: Query<(&Goes, &mut Transform)>) {
    for (goes, mut t) in &mut all {
        let far = time.elapsed_secs() * goes.speed + goes.from;
        let (at, _) = along(&goes.way, far);
        let (before, _) = along(&goes.way, far - 0.9);
        let (after, _) = along(&goes.way, far + 0.9);
        t.translation = at + Vec3::Y * goes.bob * (far * 8.8).sin().abs();
        let way = (after - before).normalize_or(Vec3::NEG_Z);
        t.look_to(way, Vec3::Y);
    }
}

fn fly(time: Res<Time>, mut all: Query<(&Flies, &mut Transform)>) {
    for (f, mut t) in &mut all {
        let a = time.elapsed_secs() * f.speed + f.from;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        t.translation = f.middle + out * f.radius * (1.0 + 0.18 * (a * 0.53).sin()) + Vec3::Y * 2.2 * (a * 0.71 + f.from).sin();
        // It leans into its circle.
        t.look_to(Vec3::new(-a.sin(), 0.05 * (a * 0.71).cos(), a.cos()), Vec3::Y);
        t.rotate_local_z(-0.42);
    }
}

fn swing(time: Res<Time>, mut all: Query<(&Swings, &mut Transform)>) {
    for (s, mut t) in &mut all {
        let at = time.elapsed_secs() * s.speed + s.from;
        // Without a limit it goes round and round.
        let turn = if s.far > 0.0 { s.rest + s.far * at.sin() } else { at.rem_euclid(TAU) };
        t.rotation = Quat::from_axis_angle(s.axis, turn);
    }
}

fn tram(shape: &mut Shape) {
    let at = &Transform::IDENTITY;
    let (red, cream) = (paint(0.62, 0.13, 0.11), paint(0.92, 0.88, 0.76));
    for z in [-4.3f32, 4.3] {
        slab(shape, at, (0.0, 0.32, z), (2.3, 1.05, 8.2), red);
        slab(shape, at, (0.0, 1.37, z), (2.24, 1.15, 8.1), glass());
        for i in 0..6 {
            slab(shape, at, (0.0, 1.37, z - 3.95 + i as f32 * 1.58), (2.3, 1.15, 0.16), cream);
        }
        taper(shape, &Transform::from_xyz(0.0, 0.0, z), (2.52, 2.95), (2.32, 8.2), (1.7, 7.6), cream);
        for w in [-2.4f32, 2.4] {
            slab(shape, at, (0.0, 0.05, z + w), (1.9, 0.32, 1.5), dark());
        }
    }
    slab(shape, at, (0.0, 0.35, 0.0), (2.0, 2.3, 0.5), dark());
    for (a, b) in [(Vec3::new(0.0, 2.95, -3.0), Vec3::new(0.0, 3.7, -4.2)), (Vec3::new(0.0, 3.7, -4.2), Vec3::new(0.0, 4.5, -3.0))] {
        bar(shape, a, b, 0.05, steel());
    }
    bar(shape, Vec3::new(-0.8, 4.5, -3.0), Vec3::new(0.8, 4.5, -3.0), 0.04, steel());
}

/// Somebody who goes for a walk, without legs.
fn walker(dice: &mut Rng) -> Shape {
    let mut shape = Shape::default();
    let shirts = [rgb(0.72, 0.24, 0.18), rgb(0.88, 0.85, 0.78), rgb(0.18, 0.32, 0.46), rgb(0.86, 0.64, 0.24), rgb(0.26, 0.44, 0.36)];
    let shirt = on(shirts[dice.usize(0..5)], Skin::Folk);
    let skin = on([rgb(0.90, 0.72, 0.60), rgb(0.55, 0.38, 0.28), rgb(0.80, 0.60, 0.47)][dice.usize(0..3)], Skin::Folk);
    let hair = on([rgb(0.14, 0.10, 0.07), rgb(0.42, 0.28, 0.14), rgb(0.62, 0.52, 0.34)][dice.usize(0..3)], Skin::Folk);
    let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    shape.lathe(v(0.0, 0.78, 0.0), v(0.0, 1.46, 0.0), &[(0.0, 0.16), (0.7, 0.21), (0.95, 0.15), (1.0, 0.05)], 8, |_| shirt);
    shape.lathe(v(0.0, 1.45, 0.0), v(0.0, 1.78, 0.0), &[(0.0, 0.05), (0.25, 0.10), (0.65, 0.115), (1.0, 0.02)], 8, |_| skin);
    shape.lathe(v(0.0, 1.60, 0.025), v(0.0, 1.83, 0.02), &[(0.0, 0.115), (0.6, 0.12), (1.0, 0.0)], 8, |_| hair);
    for s in [-1.0f32, 1.0] {
        shape.lathe(v(0.20 * s, 1.38, 0.0), v(0.26 * s, 1.08, 0.04 * s), &[(0.0, 0.055), (1.0, 0.045)], 5, |_| shirt);
        shape.lathe(v(0.26 * s, 1.08, 0.04 * s), v(0.24 * s, 0.82, -0.08 * s), &[(0.0, 0.043), (1.0, 0.035)], 5, |_| skin);
    }
    if dice.bool() {
        slab(&mut shape, &Transform::IDENTITY, (0.31, 0.52, 0.0), (0.10, 0.30, 0.34), on(rgb(0.46, 0.28, 0.16), Skin::Folk));
    }
    shape
}

/// An animal on four legs, without its head. `size` is half as wide, how high its back is, and how long it is.
fn beast(size: Vec3, leg: f32, body: LinearRgba, foot: LinearRgba, tail: f32) -> Shape {
    let mut shape = Shape::default();
    let thick = (size.y - leg) / 2.0 + 0.02;
    let middle = leg + thick - 0.02;
    let squash = Transform::from_xyz(0.0, middle, 0.0).with_scale(Vec3::new(size.x / thick, 1.0, 1.0));
    let mut round = Shape::default();
    round.lathe(Vec3::Z * size.z * 0.5, Vec3::NEG_Z * size.z * 0.5, &[(0.0, 0.0), (0.04, thick * 0.62), (0.16, thick * 0.96), (0.5, thick), (0.85, thick * 0.90), (0.96, thick * 0.55), (1.0, 0.0)], 10, |_| body);
    shape.add(round, squash);
    for x in [-0.62f32, 0.62] {
        for z in [-0.36f32, 0.36] {
            let hip = Vec3::new(x * size.x, middle, z * size.z);
            let knee = Vec3::new(x * size.x, leg * 0.5, z * size.z + 0.02);
            shape.lathe(hip, knee, &[(0.0, leg * 0.17), (1.0, leg * 0.085)], 6, |_| foot);
            shape.lathe(knee, Vec3::new(x * size.x, -0.02, z * size.z), &[(0.0, leg * 0.085), (1.0, leg * 0.08)], 5, |_| foot);
        }
    }
    let root = Vec3::new(0.0, middle + thick * 0.55, size.z * 0.49);
    bar(&mut shape, root, root + Vec3::new(0.0, -tail, 0.08), 0.03, foot);
    shape
}

/// A neck and a head that hang from the shoulders towards -z.
fn head(long: f32, thick: f32, face: LinearRgba, neck: LinearRgba, horns: usize) -> Shape {
    let mut shape = Shape::default();
    let end = Vec3::new(0.0, long * 0.55, -long * 0.80);
    shape.lathe(Vec3::new(0.0, -0.05, 0.12), end, &[(0.0, thick * 1.5), (1.0, thick * 0.95)], 8, |_| neck);
    let nose = end + Vec3::new(0.0, -long * 0.30, -long * 0.62);
    shape.lathe(end + Vec3::new(0.0, 0.05, 0.08), nose, &[(0.0, thick * 0.4), (0.18, thick * 1.02), (0.6, thick * 0.72), (0.95, thick * 0.58), (1.0, 0.0)], 8, |_| face);
    let pale = paint(0.78, 0.72, 0.60);
    for s in [-1.0f32, 1.0] {
        let ear = end + Vec3::new(s * thick * 0.8, 0.06, 0.02);
        shape.lathe(ear, ear + Vec3::new(s * thick * 1.3, 0.02, 0.04), &[(0.0, thick * 0.12), (0.5, thick * 0.34), (1.0, 0.0)], 5, |_| face);
        let mut root = end + Vec3::new(s * thick * 0.45, thick * 0.8, 0.0);
        for k in 0..horns {
            let tip = root + Vec3::new(s * 0.09, 0.13, if k % 2 == 0 { 0.05 } else { -0.03 });
            bar(&mut shape, root, tip, 0.018, pale);
            if horns > 1 && k > 0 {
                bar(&mut shape, root, root + Vec3::new(0.0, 0.11, -0.10), 0.014, pale);
            }
            root = tip;
        }
    }
    shape
}

fn bird(long: f32, body: LinearRgba, beak: LinearRgba, tail: LinearRgba) -> Shape {
    let mut shape = Shape::default();
    shape.lathe(Vec3::Z * long * 0.45, Vec3::NEG_Z * long * 0.5, &[(0.0, 0.0), (0.15, long * 0.07), (0.5, long * 0.13), (0.78, long * 0.10), (0.90, long * 0.085), (1.0, 0.0)], 7, |_| body);
    shape.lathe(Vec3::NEG_Z * long * 0.47, Vec3::new(0.0, -long * 0.02, -long * 0.62), &[(0.0, long * 0.03), (1.0, 0.0)], 4, |_| beak);
    let v = |x: f32, z: f32| Vec3::new(x * long, 0.0, z * long);
    let q = [v(-0.05, 0.36), v(-0.13, 0.66), v(0.13, 0.66), v(0.05, 0.36)];
    shape.quad(q, tail);
    shape.quad([q[3], q[2], q[1], q[0]], tail);
    shape
}

/// The right wing, out along +x. It is as deep before the shoulder as behind it, so it fits both sides.
fn wing(span: f32, deep: f32, color: LinearRgba, tip: LinearRgba) -> Shape {
    let mut shape = Shape::default();
    let line = [(0.0, 0.0, 1.0), (0.45, 0.05, 0.95), (0.78, 0.03, 0.62), (1.0, -0.02, 0.12)];
    for (k, pair) in line.windows(2).enumerate() {
        let ((x0, y0, d0), (x1, y1, d1)) = (pair[0], pair[1]);
        let v = |x: f32, y: f32, z: f32| Vec3::new(x * span, y * span, z * deep * 0.5);
        let q = [v(x0, y0, d0), v(x1, y1, d1), v(x1, y1, -d1), v(x0, y0, -d0)];
        let color = if k == 2 { tip } else { color };
        shape.quad(q, color);
        shape.quad([q[3], q[2], q[1], q[0]], color);
    }
    shape
}

/// A ball of dry twigs.
fn weed() -> Shape {
    let mut dice = Rng::with_seed(8);
    let mut shape = Shape::default();
    for i in 0..46 {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / 46.0;
        let a = i as f32 * 2.399_963;
        let out = Vec3::new((1.0 - y * y).sqrt() * a.cos(), y, (1.0 - y * y).sqrt() * a.sin());
        let next = Quat::from_axis_angle(out.any_orthonormal_vector(), 0.9 + dice.f32() * 0.6) * out;
        let color = paint(0.50 + dice.f32() * 0.12, 0.38 + dice.f32() * 0.08, 0.22);
        shape.lathe(out * 0.40, next * (0.30 + dice.f32() * 0.12), &[(0.0, 0.010), (1.0, 0.008)], 3, |_| color);
    }
    shape
}

fn shapes() -> Vec<Shape> {
    let mut dice = Rng::with_seed(4);
    let one = Transform::IDENTITY;
    let mut all: Vec<Shape> = [(0.66, 0.15, 0.12), (0.88, 0.87, 0.83), (0.16, 0.28, 0.42)]
        .into_iter()
        .map(|color| {
            let mut shape = Shape::default();
            car(&mut shape, &one, color);
            shape
        })
        .collect();
    let mut shape = Shape::default();
    van(&mut shape, &one, (0.20, 0.42, 0.42));
    panel(&mut shape, &(one * Transform::from_xyz(0.0, 0.0, 2.9)), (-0.9, 0.9), (0.7, 2.5), 0.01, paint(0.80, 0.79, 0.74));
    all.push(shape);
    let mut shape = Shape::default();
    tram(&mut shape);
    all.push(shape);
    all.extend((0..WALKERS).map(|_| walker(&mut dice)));
    let mut leg = Shape::default();
    leg.lathe(Vec3::Y * 0.02, Vec3::Y * -0.82, &[(0.0, 0.09), (1.0, 0.06)], 6, |_| on(rgb(0.17, 0.20, 0.28), Skin::Folk));
    slab(&mut leg, &one, (0.0, -0.87, -0.05), (0.10, 0.09, 0.26), on(rgb(0.12, 0.10, 0.09), Skin::Folk));
    all.push(leg);

    let hide = |r: f32, g: f32, b: f32| on(LinearRgba::rgb(r, g, b), Skin::Folk);
    let brown = hide(0.23, 0.10, 0.050);
    all.push(beast(Vec3::new(0.34, 1.42, 1.75), 0.68, brown, hide(0.17, 0.080, 0.045), 0.62));
    all.push(head(0.72, 0.17, hide(0.62, 0.54, 0.44), brown, 1));
    let (wool, face) = (hide(0.62, 0.57, 0.48), hide(0.055, 0.048, 0.042));
    all.push(beast(Vec3::new(0.30, 0.92, 1.05), 0.36, wool, face, 0.12));
    all.push(head(0.34, 0.105, face, wool, 0));
    let fur = hide(0.26, 0.155, 0.085);
    all.push(beast(Vec3::new(0.22, 1.16, 1.20), 0.68, fur, hide(0.17, 0.105, 0.065), 0.14));
    all.push(head(0.60, 0.095, fur, fur, 3));

    let white = paint(0.90, 0.90, 0.87);
    let black = paint(0.06, 0.06, 0.07);
    let earth = paint(0.25, 0.17, 0.11);
    let yellow = paint(0.88, 0.62, 0.14);
    all.push(bird(0.62, white, yellow, white));
    all.push(wing(0.72, 0.24, paint(0.70, 0.73, 0.76), black));
    all.push(bird(0.50, black, black, black));
    all.push(wing(0.48, 0.24, black, black));
    all.push(bird(0.95, earth, yellow, paint(0.80, 0.76, 0.68)));
    all.push(wing(1.15, 0.48, earth, black));
    all.push(weed());
    all
}

pub fn bodies(meshes: &mut Assets<Mesh>) -> Bodies {
    Bodies(shapes().into_iter().map(|shape| meshes.add(shape.mesh())).collect())
}
