//! A short wedge for ice and gravel, with a visor for a windscreen and a rack of lamps on its nose.

use bevy::prelude::*;

use super::Stuff::*;
use super::cockpit::furnish;
use super::skin::{area, block, path};
use super::*;

const HULL: [[f32; 17]; 13] = [
    [-1.98, 0.76, -0.36, 0.79, -0.31, 0.80, -0.24, 0.79, -0.15, 0.70, -0.095, 0.50, -0.080, 0.26, -0.075, 0.0, -0.070],
    [-1.86, 0.84, -0.37, 0.88, -0.27, 0.89, -0.14, 0.87, -0.02, 0.77, 0.045, 0.54, 0.010, 0.28, 0.000, 0.0, 0.005],
    [-1.62, 0.92, -0.37, 0.97, -0.20, 0.99, 0.03, 0.975, 0.20, 0.85, 0.265, 0.58, 0.140, 0.30, 0.100, 0.0, 0.105],
    [-1.30, 0.95, -0.37, 1.00, -0.15, 1.025, 0.12, 1.010, 0.30, 0.87, 0.355, 0.60, 0.235, 0.30, 0.195, 0.0, 0.195],
    [-0.92, 0.92, -0.37, 0.96, -0.19, 0.98, 0.06, 0.960, 0.25, 0.85, 0.310, 0.61, 0.275, 0.31, 0.265, 0.0, 0.265],
    [-0.55, 0.87, -0.37, 0.875, -0.22, 0.90, 0.01, 0.905, 0.22, 0.83, 0.285, 0.62, 0.300, 0.31, 0.300, 0.0, 0.300],
    [0.10, 0.86, -0.37, 0.870, -0.22, 0.90, 0.01, 0.915, 0.23, 0.84, 0.300, 0.63, 0.320, 0.32, 0.325, 0.0, 0.325],
    [0.60, 0.88, -0.37, 0.905, -0.21, 0.94, 0.05, 0.950, 0.28, 0.86, 0.350, 0.65, 0.345, 0.32, 0.345, 0.0, 0.345],
    [0.92, 0.93, -0.37, 0.970, -0.17, 1.005, 0.11, 0.995, 0.33, 0.875, 0.405, 0.66, 0.370, 0.33, 0.360, 0.0, 0.360],
    [1.30, 0.96, -0.37, 1.010, -0.14, 1.045, 0.15, 1.030, 0.365, 0.89, 0.440, 0.67, 0.405, 0.33, 0.390, 0.0, 0.390],
    [1.62, 0.94, -0.33, 0.980, -0.13, 1.010, 0.13, 0.995, 0.355, 0.87, 0.435, 0.65, 0.425, 0.32, 0.420, 0.0, 0.420],
    [1.84, 0.88, -0.26, 0.910, -0.10, 0.935, 0.11, 0.925, 0.325, 0.82, 0.420, 0.61, 0.435, 0.30, 0.435, 0.0, 0.435],
    [1.92, 0.85, -0.22, 0.880, -0.08, 0.900, 0.11, 0.890, 0.310, 0.79, 0.410, 0.59, 0.430, 0.29, 0.430, 0.0, 0.430],
];
const CABIN: [[f32; 11]; 8] = [
    [-0.86, 0.60, 0.255, 0.55, 0.265, 0.42, 0.275, 0.22, 0.280, 0.0, 0.282],
    [-0.62, 0.70, 0.275, 0.655, 0.360, 0.54, 0.425, 0.29, 0.450, 0.0, 0.455],
    [-0.22, 0.765, 0.295, 0.720, 0.500, 0.615, 0.640, 0.34, 0.682, 0.0, 0.690],
    [0.10, 0.780, 0.310, 0.735, 0.560, 0.635, 0.722, 0.35, 0.762, 0.0, 0.769],
    [0.42, 0.775, 0.330, 0.725, 0.555, 0.620, 0.718, 0.34, 0.757, 0.0, 0.764],
    [0.80, 0.740, 0.360, 0.665, 0.515, 0.550, 0.645, 0.30, 0.680, 0.0, 0.686],
    [1.25, 0.680, 0.400, 0.575, 0.478, 0.455, 0.545, 0.25, 0.566, 0.0, 0.570],
    [1.62, 0.600, 0.420, 0.490, 0.446, 0.380, 0.468, 0.21, 0.476, 0.0, 0.478],
];

pub static FORM: Form = Form {
    hull: &HULL,
    cabin: &CABIN,
    round: (0.24, 0.07),
    mouth: -0.24,
    cuts: (-1.74, 1.73),
    over: Form::cabin,
    over_z: (-0.86, 1.62),
    hole: (-0.70, 1.30),
    door: Vec3::new(-0.04, -0.060, 0.27),
    top: Vec3::new(0.0, 0.42, 0.34),
    marks,
};

fn marks(ink: &mut Ink, s: &Spot) {
    if s.over {
        let q = Vec2::new(s.u, s.z);
        ink.window(area(q, &[(0.575, -0.66), (1.4, -0.80), (1.4, -0.08), (0.585, -0.02)], 0.012), 0.018);
        // The door glass is cut to the line of the roof, and black posts make one visor of it all.
        ink.window(area(q, &[(0.10, -0.62), (0.10, 0.30), (0.24, 0.42), (0.40, 0.26), (0.40, -0.44)], 0.012), 0.012);
        ink.trim(area(q, &[(0.36, -0.70), (0.62, -0.80), (0.62, 0.00), (0.42, 0.30), (0.36, 0.30)], 0.012));
        // Broad slats over the engine.
        ink.vent(area(q, &[(0.52, 0.84), (1.4, 0.80), (1.4, 1.44), (0.56, 1.42)], 0.016), q.y, 0.110);
        ink.vent(area(q, &[(0.12, 0.62), (0.32, 0.70), (0.28, 1.06), (0.14, 0.98)], 0.012), q.y - q.x * 0.5, 0.062);
        ink.gap(if q.x < 0.46 { q.y - 0.50 } else { 9.0 });
        ink.gap(if q.x > 0.44 { q.y - 0.72 } else { 9.0 });
        return;
    }
    let (side, top) = (s.side(), s.top());
    ink.gap(s.z - FORM.cuts.0);
    ink.gap(s.z - FORM.cuts.1);
    if s.u < 0.60 {
        ink.gap(path(side, &[(-0.66, 0.34), (-0.69, 0.02), (-0.64, -0.24), (-0.58, -0.290), (0.34, -0.290), (0.42, -0.24), (0.48, 0.02), (0.50, 0.36)]));
        ink.handle(side - Vec2::new(0.34, 0.165));
        ink.vent(area(side, &[(0.56, 0.12), (0.82, 0.17), (0.80, -0.14), (0.62, -0.14)], 0.015), side.x - side.y * 0.4, 0.055);
        ink.fold(path(side, &[(-0.88, 0.09), (0.50, 0.075), (0.90, 0.20)]), 0.0050, 0.030);
        // Wide arches, bolted on.
        for w in [-WHEEL_Z as f32, WHEEL_Z as f32] {
            let q = side - Vec2::new(w, HUB);
            let r = q.length();
            if q.y > -0.03 {
                ink.step(r - 0.482, 0.015, 0.010);
                let a = q.y.atan2(q.x);
                let near = ((a / 0.36 - 0.5).round() + 0.5) * 0.36;
                ink.bolt((q - Vec2::from_angle(near) * 0.458).length(), 0.011);
            }
        }
        ink.step(block(side - Vec2::new(0.0, -0.235), Vec2::new(0.84, 0.040), 0.02), 0.014, 0.012);
    } else {
        ink.gap(path(top, &[(0.70, -1.74), (0.66, -1.30), (0.60, -0.96), (0.52, -0.90), (0.0, -0.89)]));
        ink.vent(area(top, &[(0.14, -1.20), (0.44, -1.17), (0.40, -0.99), (0.14, -1.00)], 0.015), top.y, 0.048);
        for p in [(0.61, -1.64), (0.53, -0.99)] {
            ink.bolt((top - Vec2::from(p)).length(), 0.015);
        }
        // Lids over the lamps that sleep in the nose.
        ink.gap(area(top, &[(0.42, -1.70), (0.62, -1.68), (0.60, -1.44), (0.42, -1.45)], 0.02));
        ink.gap(path(top, &[(0.70, 1.73), (0.70, 0.90)]));
    }
}

pub fn car() -> Model {
    let mut m = Model::default();
    let form = &FORM;
    form.shell(&mut m);
    let (nose, tail) = (form.nose(), form.tail());
    form.on_over(&mut m.body[Paint], (0.0, 1.0), form.over_z, (32, 76), 0.0, ANY);
    form.on_over(&mut m.glass[Glass], (0.0, 1.0), (-0.86, 0.60), (16, 25), -0.004, ANY);
    furnish(&mut m, form, 6, 0.66);
    trim::wipers(&mut m, form);
    trim::skid(&mut m, nose, -0.300);
    m.body[Trim].cuboid(Transform::from_xyz(0.0, 0.16, 1.08), Vec3::new(1.05, 0.05, 0.86), DARK);

    // Four big lamps in a painted box across the nose, which leans back like the car.
    let rack = |u: f32, v: f32| {
        let a = v * std::f32::consts::PI;
        let x = 0.60 * (1.0 - u);
        let low = form.hull(1.0 - x * 0.6, -1.66).y;
        let round = 1.0 - (x / 0.66).powi(8);
        Vec3::new(x, low - 0.015 + 0.245 * a.sin().max(0.0).powf(0.55) * round, -1.80 + 0.13 * x * x + 0.34 * v)
    };
    patch(&mut m.front[Paint], whole(&rack, (24, 18)), ANY);
    let end = |u: f32, v: f32| {
        let p = rack(0.0, v);
        Vec3::new(p.x, 0.02 + (p.y - 0.02) * (1.0 - u), p.z)
    };
    patch(&mut m.front[Paint], Patch { inside: true, ..whole(&end, (2, 18)) }, ANY);
    for x in [0.155, 0.455] {
        let at = Vec3::new(x, 0.105, -1.845 + 0.13 * x * x);
        lamp(&mut m.front, &mut m.glass, at, Vec3::new(x * 0.22, -0.02, -1.0), 0.128, true);
        // A cross of tape keeps the glass together when a stone hits it.
        for s in [-1.0f32, 1.0] {
            for turn in [0.785, -0.785] {
                let place = Transform::from_translation((at + Vec3::Z * -0.034) * Vec3::new(s, 1.0, 1.0)).with_rotation(Quat::from_rotation_z(turn));
                m.front[Trim].cuboid(place, Vec3::new(0.200, 0.009, 0.002), BLACK);
            }
        }
    }
    // Thin lamps in the bumper, a guard of tubes and two hooks.
    let slit = |u: f32, v: f32| {
        let x = 0.74 - 0.24 * u;
        Vec3::new(x, -0.215 + 0.040 * v, nose + form.bow(x, nose) - 0.016)
    };
    patch(&mut m.front[Head], Patch { inside: true, ..whole(&slit, (6, 1)) }, ANY);
    for s in [-1.0f32, 1.0] {
        let line = [Vec3::new(s * 0.62, -0.33, nose + 0.06), Vec3::new(s * 0.56, -0.31, nose - 0.07), Vec3::new(s * 0.40, -0.16, nose - 0.10), Vec3::new(0.0, -0.14, nose - 0.115)];
        for pair in line.windows(2) {
            m.front[Metal].tube(pair[0], pair[1], 0.019, STEEL * 0.35);
        }
        m.front[Metal].tube(Vec3::new(s * 0.56, -0.31, nose - 0.07), Vec3::new(0.0, -0.31, nose - 0.10), 0.019, STEEL * 0.35);
        m.front[Red].lathe(Vec3::new(s * 0.26, -0.235, nose - 0.02), Vec3::new(s * 0.26, -0.235, nose - 0.12), &[(0.0, 0.018), (0.8, 0.018), (1.0, 0.0)], 12, |_| LinearRgba::rgb(0.7, 0.03, 0.02));
    }

    // A snorkel on the roof feeds the engine.
    let scoop = |u: f32, v: f32| {
        let a = (1.0 - u) * std::f32::consts::FRAC_PI_2;
        let k = 1.0 - smoothstep(0.45, 1.0, v);
        let roof = curve(form.cabin, 0.34 + 0.50 * v)[10];
        Vec3::new(a.sin().powf(0.5) * (0.23 - 0.03 * v), roof - 0.012 + a.cos().max(0.0).powf(0.45) * (0.125 * k + 0.008), 0.34 + 0.50 * v)
    };
    patch(&mut m.body[Paint], whole(&scoop, (16, 16)), ANY);
    m.body[Grille].cuboid(Transform::from_xyz(0.0, 0.812, 0.365), Vec3::new(0.42, 0.090, 0.02), BLACK);
    let brow = |u: f32, v: f32| scoop(u, 0.0) + Vec3::Z * -0.012 * (v * std::f32::consts::PI).sin() - Vec3::Y * 0.012 * v;
    patch(&mut m.body[Rim], whole(&brow, (16, 3)), ANY);

    // Two round lamps on each side of a dark tail.
    let back = |x: f32, y: f32| Vec3::new(x, y, tail + form.bow(x, tail) - 0.012);
    let band = |u: f32, v: f32| back(0.84 * (1.0 - u), 0.060 + 0.235 * v);
    patch(&mut m.rear[Grille], whole(&band, (16, 3)), BLACK);
    for x in [0.455, 0.690] {
        lamp(&mut m.rear, &mut m.glass, back(x, 0.180) + Vec3::Z * 0.012, Vec3::new(x * 0.10, 0.0, 1.0), 0.094, false);
    }

    lip(&mut m, -2.00, 0.24);
    diffuser(&mut m, 1.92);
    form.mirrors(&mut m, Vec3::new(0.94, 0.420, -0.52), Paint);
    pipes(&mut m.rear, EXHAUST[6], 0.066);
    // Long flaps behind all wheels.
    for z in [-0.845, 1.755] {
        for s in [-1.0f32, 1.0] {
            m.body[Rim].cuboid(Transform::from_xyz(s * 0.885, -0.315, z).with_rotation(Quat::from_rotation_x(-0.14)), Vec3::new(0.25, 0.30, 0.008), ANY);
        }
    }
    // Two spades on the tail, for when the snow wins.
    for s in [-1.0f32, 1.0] {
        m.body[Metal].tube(Vec3::new(s * 0.60, 0.505, 0.98), Vec3::new(s * 0.62, 0.480, 1.40), 0.011, LinearRgba::rgb(0.42, 0.20, 0.06));
        m.body[Metal].cuboid(Transform::from_xyz(s * 0.625, 0.472, 1.49).with_rotation(Quat::from_rotation_x(0.10)), Vec3::new(0.115, 0.012, 0.19), STEEL * 0.7);
    }

    // The tail wing is a hoop: it grows out of the flanks and goes over the engine in one piece.
    let hoop = |u: f32, v: f32| {
        let a = (1.0 - u) * std::f32::consts::FRAC_PI_2;
        let x = 0.90 * a.sin().powf(0.42);
        let y = 0.36 + 0.385 * a.cos().max(0.0).powf(0.42);
        let c = v * std::f32::consts::TAU;
        let deep = 0.5 - 0.5 * c.cos();
        let thick = 0.020 * c.sin();
        Vec3::new(x + thick * a.sin(), y + thick * a.cos() + 0.055 * deep * a.cos(), 1.56 + 0.16 * a.cos() + 0.29 * deep)
    };
    patch(&mut m.wing[Paint], whole(&hoop, (28, 20)), ANY);
    let edge = |u: f32, v: f32| hoop(u, 0.5) + Vec3::Z * 0.004 + Vec3::Y * (0.5 - v) * 0.018;
    patch(&mut m.wing[Rim], whole(&edge, (28, 1)), ANY);
    m
}
