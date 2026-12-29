//! A low coupe with its engine in the middle, under glass.

use bevy::prelude::*;

use super::Stuff::*;
use super::cockpit::furnish;
use super::skin::{area, block, path};
use super::*;

const NOSE: f32 = -2.24;
const TAIL: f32 = 2.14;

const HULL: [[f32; 17]; 14] = [
    [-2.24, 0.80, -0.37, 0.83, -0.33, 0.84, -0.28, 0.82, -0.20, 0.70, -0.150, 0.50, -0.135, 0.26, -0.130, 0.0, -0.125],
    [-2.14, 0.86, -0.37, 0.89, -0.29, 0.90, -0.18, 0.87, -0.090, 0.75, -0.035, 0.52, -0.065, 0.27, -0.080, 0.0, -0.075],
    [-1.90, 0.90, -0.37, 0.93, -0.24, 0.955, -0.07, 0.935, 0.085, 0.81, 0.140, 0.55, 0.020, 0.28, -0.015, 0.0, -0.005],
    [-1.62, 0.93, -0.37, 0.97, -0.20, 0.99, 0.04, 0.970, 0.215, 0.83, 0.275, 0.57, 0.140, 0.29, 0.065, 0.0, 0.075],
    [-1.30, 0.94, -0.37, 0.98, -0.18, 1.00, 0.10, 0.980, 0.265, 0.84, 0.325, 0.58, 0.215, 0.30, 0.130, 0.0, 0.140],
    [-0.95, 0.93, -0.37, 0.96, -0.20, 0.985, 0.05, 0.965, 0.225, 0.83, 0.285, 0.59, 0.210, 0.30, 0.185, 0.0, 0.195],
    [-0.50, 0.89, -0.37, 0.88, -0.22, 0.925, 0.00, 0.950, 0.165, 0.83, 0.225, 0.60, 0.230, 0.30, 0.240, 0.0, 0.240],
    [0.10, 0.87, -0.37, 0.85, -0.22, 0.905, 0.02, 0.955, 0.185, 0.85, 0.240, 0.62, 0.250, 0.30, 0.260, 0.0, 0.260],
    [0.60, 0.90, -0.37, 0.90, -0.20, 0.965, 0.06, 1.005, 0.255, 0.87, 0.325, 0.64, 0.280, 0.30, 0.280, 0.0, 0.280],
    [1.00, 0.93, -0.37, 0.97, -0.18, 1.010, 0.12, 1.025, 0.315, 0.88, 0.380, 0.65, 0.300, 0.30, 0.290, 0.0, 0.290],
    [1.35, 0.94, -0.36, 0.98, -0.16, 1.020, 0.14, 1.025, 0.335, 0.88, 0.395, 0.65, 0.310, 0.30, 0.290, 0.0, 0.290],
    [1.75, 0.93, -0.28, 0.97, -0.10, 1.010, 0.15, 1.005, 0.320, 0.87, 0.380, 0.64, 0.310, 0.30, 0.290, 0.0, 0.290],
    [2.05, 0.90, -0.16, 0.94, -0.02, 0.975, 0.16, 0.970, 0.310, 0.85, 0.370, 0.62, 0.345, 0.30, 0.335, 0.0, 0.335],
    [2.14, 0.885, -0.12, 0.92, 0.00, 0.955, 0.16, 0.955, 0.305, 0.84, 0.368, 0.61, 0.360, 0.30, 0.355, 0.0, 0.355],
];
const CABIN: [[f32; 11]; 9] = [
    [-0.98, 0.50, 0.150, 0.46, 0.170, 0.36, 0.185, 0.20, 0.190, 0.0, 0.192],
    [-0.75, 0.56, 0.190, 0.50, 0.240, 0.41, 0.290, 0.22, 0.312, 0.0, 0.318],
    [-0.35, 0.615, 0.210, 0.56, 0.355, 0.46, 0.475, 0.25, 0.512, 0.0, 0.522],
    [0.00, 0.63, 0.220, 0.575, 0.400, 0.475, 0.550, 0.26, 0.592, 0.0, 0.602],
    [0.35, 0.63, 0.230, 0.57, 0.410, 0.465, 0.565, 0.25, 0.608, 0.0, 0.618],
    [0.80, 0.60, 0.250, 0.54, 0.390, 0.43, 0.515, 0.24, 0.560, 0.0, 0.572],
    [1.30, 0.52, 0.260, 0.45, 0.345, 0.35, 0.425, 0.20, 0.462, 0.0, 0.472],
    [1.75, 0.42, 0.270, 0.35, 0.310, 0.27, 0.345, 0.15, 0.362, 0.0, 0.368],
    [2.05, 0.34, 0.310, 0.28, 0.325, 0.20, 0.340, 0.10, 0.346, 0.0, 0.348],
];

pub static FORM: Form = Form {
    hull: &HULL,
    cabin: &CABIN,
    round: (0.30, 0.15),
    mouth: -0.275,
    cuts: (-1.74, 1.76),
    over: Form::cabin,
    over_z: (-0.98, 2.05),
    hole: (-0.80, 1.66),
    door: Vec3::new(-0.20, -0.055, 0.245),
    top: Vec3::new(0.0, 0.40, 0.33),
    marks,
};

/// The opening for a lamp on the shoulder, seen from above on the unrolled skin.
const LAMP_HOLE: [(f32, f32); 4] = [(0.70, -2.075), (1.01, -1.985), (1.02, -1.86), (0.72, -1.80)];

fn marks(ink: &mut Ink, s: &Spot) {
    if s.over {
        let q = Vec2::new(s.u, s.z);
        ink.window(area(q, &[(0.575, -0.76), (1.4, -0.90), (1.4, -0.02), (0.585, 0.00)], 0.012), 0.016);
        ink.window(area(q, &[(0.10, -0.66), (0.10, 0.34), (0.36, 0.44), (0.375, -0.52)], 0.012), 0.013);
        ink.window(area(q, &[(0.11, 0.42), (0.35, 0.52), (0.29, 0.78), (0.13, 0.62)], 0.010), 0.012);
        // Glass over the engine with blades across it, and the cover it sits in.
        let glass = area(q, &[(0.60, 0.96), (1.4, 0.94), (1.4, 1.50), (0.64, 1.46)], 0.02);
        ink.window(glass, 0.014);
        ink.gap(area(q, &[(0.53, 0.88), (1.4, 0.87), (1.4, 1.66), (0.58, 1.62)], 0.02));
        for i in 0..4 {
            ink.hole(block(q - Vec2::new(0.90, 1.76 + i as f32 * 0.055), Vec2::new(0.20, 0.012), 0.010));
        }
        ink.gap(if q.x > 0.52 { q.y - 0.86 } else { 9.0 });
        // A flap for air on the roof.
        ink.step(block(q - Vec2::new(1.0, 0.70), Vec2::new(0.13, 0.055), 0.02), 0.012, 0.02);
        ink.hole(block(q - Vec2::new(1.0, 0.640), Vec2::new(0.11, 0.009), 0.006));
        return;
    }
    let (side, top) = (s.side(), s.top());
    let q = Vec2::new(s.u * 1.6, s.z);
    ink.gap(s.z - FORM.cuts.0);
    ink.gap(s.z - FORM.cuts.1);
    if s.u < 0.60 {
        ink.gap(path(side, &[(-0.72, 0.30), (-0.755, 0.02), (-0.70, -0.24), (-0.62, -0.300), (0.16, -0.300), (0.24, -0.25), (0.36, 0.00), (0.40, 0.34)]));
        ink.handle(side - Vec2::new(0.235, 0.105));
        ink.vent(area(side, &[(0.47, 0.085), (0.70, 0.125), (0.64, -0.17), (0.55, -0.17)], 0.015), side.x - side.y * 0.35, 0.052);
        ink.hole(area(side, &[(-0.835, 0.055), (-0.785, 0.060), (-0.800, -0.215), (-0.835, -0.215)], 0.010));
        ink.fold(path(side, &[(-0.88, 0.045), (0.0, 0.035), (0.50, 0.135), (0.90, 0.20)]), 0.0045, 0.030);
        ink.gap(if side.x > -0.86 && side.x < 0.86 { side.y + 0.322 } else { 9.0 });
        ink.cap(side - Vec2::new(0.80, 0.255), 0.058);
        ink.trim(block(side - Vec2::new(-1.80, 0.02), Vec2::new(0.040, 0.011), 0.010));
        ink.hole(block(side - Vec2::new(1.89, -0.05), Vec2::new(0.045, 0.075), 0.02));
    } else {
        ink.gap(path(top, &[(0.665, -1.74), (0.630, -1.40), (0.560, -1.10), (0.50, -1.035), (0.0, -1.030)]));
        ink.vent(area(top, &[(0.13, -1.56), (0.40, -1.53), (0.36, -1.30), (0.17, -1.31)], 0.015), top.y + top.x * 0.2, 0.052);
        ink.fold(path(top, &[(0.46, -2.05), (0.47, -1.60), (0.43, -1.05)]), 0.005, 0.045);
        for p in [(0.575, -1.66), (0.50, -1.12)] {
            ink.bolt((top - Vec2::from(p)).length(), 0.013);
        }
        for i in 0..5 {
            ink.hole(block(top - Vec2::new(0.80 + 0.008 * i as f32, -1.44 + i as f32 * 0.062), Vec2::new(0.075, 0.013), 0.010));
        }
        ink.fold(path(top, &[(0.92, 0.30), (0.90, 1.70)]), 0.004, 0.05);
        ink.gap(path(top, &[(0.74, 1.76), (0.70, 1.10), (0.68, 0.70)]));
    }
    ink.hole(area(q, &LAMP_HOLE, 0.012));
    ink.gap(area(q, &LAMP_HOLE, 0.012) - 0.008);
}

pub fn car() -> Model {
    let mut m = Model::default();
    let form = &FORM;
    form.shell(&mut m);
    let bow = |x: f32, z: f32| form.bow(x, z);
    for (y, back) in [(-0.315, 0.02), (-0.215, 0.02)] {
        let slat = |u: f32, v: f32| {
            let x = 0.76 * (1.0 - u);
            Vec3::new(x, y + 0.012 * v, NOSE + 0.030 + bow(x, NOSE) + back * v)
        };
        patch(&mut m.front[Carbon], Patch { inside: true, ..whole(&slat, (16, 1)) }, CARBON);
    }
    form.on_over(&mut m.body[Paint], (0.0, 1.0), form.over_z, (30, 90), 0.0, ANY);
    form.on_over(&mut m.glass[Glass], (0.0, 1.0), (-0.98, 1.60), (15, 36), -0.004, ANY);
    furnish(&mut m, form, 0, 0.66);
    trim::wipers(&mut m, form);
    trim::dives(&mut m, Vec3::new(0.965, -0.215, -1.87));
    engine(&mut m.body);

    // Lamps lie deep in the shoulders: a dark bowl, three lenses and a line of light that hooks down.
    let deep = |u: f32, z: f32| {
        let p = form.hull(u, z);
        Vec3::new(p.x - 0.03, p.y - 0.085, p.z + 0.01)
    };
    patch(&mut m.front[Trim], Patch { u: (0.42, 0.66), v: (-2.12, -1.77), ..whole(&deep, (10, 12)) }, BLACK);
    let hull = |u: f32, z: f32| form.hull(u, z);
    let lamp = |u: f32, v: f32| hull(0.44 + 0.195 * u, (-2.070 + 0.085 * u) + (0.262 - 0.125 * u) * v);
    let brow = |u: f32, v: f32| lamp(0.03 + 0.94 * u, 0.80 + 0.10 * v) - Vec3::Y * 0.010;
    patch(&mut m.front[Head], whole(&brow, (14, 1)), ANY);
    let hook = |u: f32, v: f32| lamp(0.03 + 0.10 * u, 0.06 + 0.88 * v) - Vec3::Y * 0.010;
    patch(&mut m.front[Head], whole(&hook, (1, 12)), ANY);
    patch(&mut m.glass[Lens], Patch { u: (-0.04, 1.04), v: (-0.05, 1.05), lift: -0.003, ..whole(&lamp, (12, 12)) }, LinearRgba::BLACK);
    for s in [-1.0f32, 1.0] {
        for (u, v, wide) in [(0.26, 0.42, 0.024), (0.50, 0.42, 0.022), (0.72, 0.43, 0.019)] {
            let at = (lamp(u, v) - Vec3::new(0.01, 0.040, 0.0)) * Vec3::new(s, 1.0, 1.0);
            let way = Vec3::new(s * 0.10, 0.10, -1.0).normalize();
            m.front[Chrome].lathe(at - way * 0.05, at + way * 0.012, &[(0.0, wide * 0.7), (0.8, wide * 1.2), (1.0, wide * 1.12), (0.9, wide)], 20, |_| SILVER * 0.5);
            m.front[Head].lathe(at, at + way * 0.014, &[(0.0, wide), (0.6, wide * 0.75), (1.0, 0.0)], 20, |_| ANY * 0.8);
        }
    }

    // One line of light across the tail, with hooks at its ends and the brakes inside them.
    let tail = |x: f32, y: f32| Vec3::new(x, y, TAIL + bow(x, TAIL) - 0.016);
    let bar = |u: f32, v: f32| tail(0.90 * (1.0 - v), 0.236 + 0.020 * u);
    patch(&mut m.rear[Tail], whole(&bar, (1, 24)), ANY);
    let hooks = |u: f32, v: f32| tail(0.90 - 0.022 * v, 0.095 + 0.16 * u);
    patch(&mut m.rear[Tail], whole(&hooks, (4, 1)), ANY);
    for k in 0..3 {
        let stop = |u: f32, v: f32| tail(0.855 - k as f32 * 0.105 - 0.085 * v, 0.125 + 0.082 * u);
        patch(&mut m.rear[Brake], whole(&stop, (2, 3)), ANY);
    }
    m.rear[Trim].cuboid(Transform::from_xyz(0.0, 0.165, TAIL - 0.028), Vec3::new(0.62, 0.075, 0.02), BLACK);

    lip(&mut m, -2.27, 0.30);
    form.mirrors(&mut m, Vec3::new(0.86, 0.385, -0.60), Paint);
    pipes(&mut m.rear, EXHAUST[0], 0.072);
    diffuser(&mut m, 2.14);

    // A slim blade over the tail on two necks. It stays below the roof, so it hides nothing from behind.
    let wing = Blade { at: Vec3::new(0.0, 0.545, 1.86), half: 0.90, long: 0.25, rise: 0.035, droop: 0.10, sweep: 0.13 };
    wing.build(&mut m.wing[Carbon], CARBON);
    wing.edge(&mut m.wing[Rim], ANY);
    plate(&mut m.wing[Carbon], 0.56, [(0.30, 1.72), (0.30, 2.05), (0.545, 2.02), (0.545, 1.86)], CARBON);
    // Upright ends, so you know it from far behind.
    plate(&mut m.wing[Paint], 0.905, [(0.375, 1.76), (0.385, 2.02), (0.565, 2.07), (0.525, 1.73)], ANY);
    m
}

/// Eight trumpets between two covers.
fn engine(m: &mut Clay) {
    m[Trim].cuboid(Transform::from_xyz(0.0, 0.10, 1.20), Vec3::new(1.05, 0.05, 0.90), DARK);
    for s in [-1.0f32, 1.0] {
        let lean = Transform::from_xyz(s * 0.225, 0.215, 1.20).with_rotation(Quat::from_rotation_z(-s * 0.5));
        m[Rim].cuboid(lean, Vec3::new(0.15, 0.075, 0.56), ANY);
        for k in 0..5 {
            m[Metal].cuboid(lean * Transform::from_xyz(0.0, 0.040, -0.22 + k as f32 * 0.11), Vec3::new(0.11, 0.008, 0.020), STEEL);
        }
        for k in 0..4 {
            let at = Vec3::new(s * 0.062, 0.20, 1.02 + k as f32 * 0.12);
            m[Chrome].lathe(at, at + Vec3::new(s * 0.004, 0.125, 0.0), &[(0.0, 0.026), (0.7, 0.028), (0.92, 0.038), (1.0, 0.044), (0.96, 0.034), (0.2, 0.024), (0.2, 0.0)], 18, |k| if k > 5 { DARK } else { SILVER });
        }
        m[Rubber].tube(Vec3::new(s * 0.32, 0.20, 0.96), Vec3::new(s * 0.36, 0.17, 1.46), 0.016, BLACK);
    }
}
