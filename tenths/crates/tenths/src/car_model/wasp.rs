//! Next to nothing: a tub, an engine out of a motorbike, four mudguards and two big eyes.

use bevy::prelude::*;

use super::Stuff::*;
use super::cockpit::{HIDE, sit};
use super::needle::arms;
use super::skin::{area, block, path};
use super::*;

const TUB: [[f32; 17]; 10] = [
    [-2.02, 0.16, -0.30, 0.22, -0.28, 0.25, -0.23, 0.24, -0.17, 0.20, -0.135, 0.14, -0.125, 0.07, -0.12, 0.0, -0.12],
    [-1.80, 0.20, -0.33, 0.27, -0.29, 0.30, -0.20, 0.29, -0.10, 0.24, -0.05, 0.17, -0.035, 0.085, -0.03, 0.0, -0.03],
    [-1.30, 0.24, -0.36, 0.32, -0.31, 0.36, -0.17, 0.35, 0.00, 0.30, 0.070, 0.21, 0.095, 0.10, 0.105, 0.0, 0.107],
    [-0.80, 0.30, -0.37, 0.39, -0.31, 0.43, -0.13, 0.42, 0.08, 0.36, 0.165, 0.25, 0.190, 0.12, 0.200, 0.0, 0.202],
    [-0.40, 0.34, -0.37, 0.44, -0.31, 0.48, -0.11, 0.47, 0.12, 0.41, 0.210, 0.29, 0.235, 0.14, 0.240, 0.0, 0.242],
    [0.10, 0.36, -0.37, 0.46, -0.31, 0.50, -0.09, 0.49, 0.15, 0.43, 0.245, 0.31, 0.265, 0.15, 0.265, 0.0, 0.265],
    [0.45, 0.36, -0.37, 0.46, -0.31, 0.50, -0.07, 0.48, 0.18, 0.41, 0.300, 0.29, 0.350, 0.15, 0.370, 0.0, 0.375],
    [0.80, 0.34, -0.36, 0.43, -0.30, 0.465, -0.06, 0.44, 0.15, 0.36, 0.235, 0.25, 0.265, 0.12, 0.275, 0.0, 0.277],
    [1.30, 0.28, -0.33, 0.35, -0.27, 0.38, -0.08, 0.36, 0.08, 0.29, 0.150, 0.20, 0.180, 0.10, 0.190, 0.0, 0.192],
    [1.80, 0.13, -0.22, 0.17, -0.18, 0.185, -0.08, 0.175, 0.02, 0.14, 0.070, 0.10, 0.090, 0.05, 0.098, 0.0, 0.100],
];

pub static FORM: Form = Form {
    hull: &TUB,
    cabin: &[],
    round: (0.0, 0.0),
    mouth: 0.0,
    cuts: (-1.40, 1.60),
    over: |_, u, z| pod(u, z),
    over_z: (-0.30, 1.02),
    hole: (0.0, 0.0),
    door: Vec3::new(-0.66, -0.05, 0.19),
    top: Vec3::new(0.0, -1.02, 0.19),
    marks,
};

/// A cooler on each side, low enough to step over.
fn pod(u: f32, z: f32) -> Vec3 {
    let v = (z + 0.30) / 1.32;
    let shut = smoothstep(0.35, 1.0, v);
    let a = u * std::f32::consts::FRAC_PI_2;
    let (wide, high) = (0.79 - 0.30 * shut, 0.40 - 0.17 * shut);
    Vec3::new(0.30 + (wide - 0.30) * a.cos().max(0.0).powf(0.35), -0.375 + high * a.sin().powf(0.55), z + 0.10 * a.sin() * (1.0 - v))
}

const COCKPIT: [(f32, f32); 5] = [(-0.1, -0.52), (0.20, -0.50), (0.315, -0.14), (0.300, 0.33), (-0.1, 0.35)];

fn marks(ink: &mut Ink, s: &Spot) {
    if s.over {
        let q = Vec2::new(s.p.x, s.z);
        if s.u > 0.45 {
            ink.vent(area(q, &[(0.48, 0.02), (0.68, 0.06), (0.60, 0.50), (0.48, 0.50)], 0.015), q.y - q.x * 0.4, 0.050);
        }
        ink.gap(s.z - 0.62);
        for z in [-0.20, 0.55, 0.70] {
            ink.bolt(Vec2::new((s.u - 0.20) * 0.6, s.z - z).length(), 0.011);
        }
        return;
    }
    let (side, top) = (s.side(), s.top());
    if s.u > 0.45 {
        let open = area(top, &COCKPIT, 0.03);
        ink.hole(open);
        ink.fold(open - 0.02, 0.010, 0.022);
        ink.gap(path(top, &[(0.10, -1.36), (0.15, -1.00), (0.20, -0.72), (0.0, -0.70)]));
        ink.vent(area(top, &[(-0.1, -1.62), (0.10, -1.62), (0.14, -1.46), (-0.1, -1.46)], 0.012), top.y, 0.045);
        // The cover behind the seat lets the heat out.
        ink.vent(area(top, &[(0.04, 0.92), (0.17, 0.92), (0.12, 1.42), (0.04, 1.42)], 0.012), top.y - top.x * 0.4, 0.062);
        for p in [(0.105, -1.28), (0.165, -0.78)] {
            ink.bolt((top - Vec2::from(p)).length(), 0.010);
        }
    } else {
        // The bare frame shows between two sheets of metal.
        ink.hole(area(side, &[(-1.20, -0.02), (-0.86, 0.03), (-0.90, -0.20), (-1.18, -0.20)], 0.02));
        ink.hole(area(side, &[(1.06, 0.02), (1.42, -0.02), (1.40, -0.18), (1.06, -0.20)], 0.02));
        ink.fold(path(side, &[(-1.30, 0.045), (0.90, 0.17)]), 0.004, 0.025);
        ink.step(block(side - Vec2::new(-0.40, -0.30), Vec2::new(0.40, 0.03), 0.02), 0.008, 0.012);
    }
    ink.gap(s.z - FORM.cuts.0);
    ink.gap(s.z - 0.62);
}

/// A mudguard, as it curves over a wheel: `u` from the outside in, `v` from the front to the back.
fn guard(u: f32, v: f32, z: f32) -> Vec3 {
    let a = 0.42 + 2.36 * v;
    let edge = (2.0 * u - 1.0).abs();
    let r = 0.438 + 0.022 * (1.0 - edge.powi(2)) - 0.030 * edge.powi(6);
    let half = 0.172 - 0.045 * smoothstep(0.72, 1.0, v) - 0.030 * (1.0 - smoothstep(0.0, 0.20, v));
    Vec3::new(0.825 + half * (1.0 - 2.0 * u), HUB + r * a.sin(), z - r * a.cos())
}

pub fn car() -> Model {
    let mut m = Model::default();
    let form = &FORM;
    let (nose, tail) = (form.nose(), form.tail());
    let even = |a: f32, b: f32, n: usize| (0..=n).map(|i| a + (b - a) * i as f32 / n as f32).collect::<Vec<_>>();
    form.panel(&mut m.front[Paint], &even(nose, form.cuts.0, 18), (0.0, 1.0), 34, 0.0, &|_| true);
    form.panel(&mut m.body[Paint], &even(form.cuts.0, tail, 90), (0.0, 1.0), 34, 0.0, &|_| true);
    let mouth = |u: f32, v: f32| form.hull(1.0 - u, nose).lerp(Vec3::new(0.0, -0.21, nose + 0.05), v);
    patch(&mut m.front[Paint], Patch { v: (0.0, 0.22), ..whole(&mouth, (30, 3)) }, ANY);
    patch(&mut m.front[Grille], Patch { v: (0.22, 1.0), ..whole(&mouth, (30, 3)) }, BLACK);
    let end = |u: f32, v: f32| form.hull(u, tail).lerp(Vec3::new(0.0, -0.06, tail), v);
    patch(&mut m.body[Trim], whole(&end, (30, 2)), BLACK);
    // What you see through the open sides.
    let core = |u: f32, v: f32| {
        let p = form.hull(u, -1.30 + 0.72 * v);
        Vec3::new((p.x - 0.07).max(0.0), p.y - 0.05, p.z)
    };
    patch(&mut m.body[Trim], whole(&core, (12, 6)), DARK);
    let core = |u: f32, v: f32| {
        let p = form.hull(u, 0.62 + 1.0 * v);
        Vec3::new((p.x - 0.07).max(0.0), p.y - 0.05, p.z)
    };
    patch(&mut m.body[Metal], whole(&core, (12, 6)), STEEL * 0.25);

    let tub = |u: f32, v: f32| {
        let p = form.hull(u, -0.58 + 1.00 * v);
        Vec3::new((p.x - 0.025).max(0.0), p.y.min(0.17) - 0.012, p.z)
    };
    patch(&mut m.body[Cloth], Patch { u: (0.0, 0.72), inside: true, ..whole(&tub, (12, 12)) }, HIDE);
    m.body[Cloth].cuboid(Transform::from_xyz(0.0, -0.31, -0.05), Vec3::new(0.70, 0.02, 1.00), BLACK);
    sit(&mut m.body, DRIVER[4], -0.31);
    // A low screen around the front of the cockpit, on a painted rim.
    let screen = |u: f32, v: f32| {
        let a = (1.0 - u) * 1.45;
        Vec3::new(a.sin() * (0.325 - 0.035 * v), 0.205 + 0.150 * v * (0.45 + 0.55 * a.cos()), -0.16 - a.cos() * (0.41 - 0.13 * v))
    };
    patch(&mut m.glass[Lens], Patch { inside: true, ..whole(&screen, (18, 6)) }, LinearRgba::rgb(0.16, 0.12, 0.05));
    let rim: Vec<Vec3> = (0..=20).map(|i| screen(i as f32 / 20.0, 0.0)).collect();
    for s in [-1.0f32, 1.0] {
        for pair in rim.windows(2) {
            m.body[Trim].tube(pair[0] * Vec3::new(s, 1.0, 1.0), pair[1] * Vec3::new(s, 1.0, 1.0), 0.010, BLACK);
        }
    }
    // Two hoops, one behind each shoulder, with stays down to the engine.
    let hoop: Vec<Vec3> = (0..=16)
        .map(|i| {
            let a = i as f32 / 16.0 * std::f32::consts::PI;
            Vec3::new(0.205 - 0.115 * a.cos(), 0.22 + 0.365 * a.sin().powf(0.6), 0.42)
        })
        .collect();
    for s in [-1.0f32, 1.0] {
        let flip = Vec3::new(s, 1.0, 1.0);
        for pair in hoop.windows(2) {
            m.body[Rim].lathe(pair[0] * flip, pair[1] * flip, &[(0.0, 0.021), (1.0, 0.021)], 12, |_| ANY);
        }
        m.body[Rim].tube(Vec3::new(s * 0.205, 0.575, 0.42), Vec3::new(s * 0.20, 0.13, 1.05), 0.015, ANY);
        m.body[Cloth].cuboid(Transform::from_xyz(s * 0.205, 0.40, 0.44), Vec3::new(0.18, 0.22, 0.035), CARBON);
    }
    m.body[Cloth].cuboid(Transform::from_xyz(0.0, 0.40, 0.33), Vec3::new(0.20, 0.13, 0.05), BLACK);
    motor(&mut m.body);

    form.on_over(&mut m.body[Paint], (0.0, 1.0), form.over_z, (24, 40), 0.0, ANY);
    // The cap of the tank on each pod.
    for s in [-1.0f32, 1.0] {
        let at = pod(0.80, 0.80) * Vec3::new(s, 1.0, 1.0);
        m.body[Chrome].lathe(at - Vec3::Y * 0.012, at + Vec3::Y * 0.026, &[(0.0, 0.050), (0.45, 0.050), (0.5, 0.042), (0.9, 0.040), (1.0, 0.030), (1.0, 0.0)], 22, |_| SILVER);
        m.body[Chrome].cuboid(Transform::from_translation(at + Vec3::Y * 0.030), Vec3::new(0.074, 0.010, 0.012), SILVER);
    }
    let inlet = |u: f32, v: f32| pod(u, -0.30).lerp(Vec3::new(0.52, -0.18, -0.20), v);
    patch(&mut m.body[Rim], Patch { v: (0.0, 0.12), inside: true, ..whole(&inlet, (22, 2)) }, ANY);
    patch(&mut m.body[Grille], Patch { v: (0.12, 1.0), inside: true, ..whole(&inlet, (22, 3)) }, BLACK);
    let back = |u: f32, v: f32| pod(u, 1.02).lerp(Vec3::new(0.38, -0.26, 1.00), v);
    patch(&mut m.body[Grille], whole(&back, (18, 2)), BLACK);
    m.body[Carbon].cuboid(Transform::from_xyz(0.0, -0.385, 0.20), Vec3::new(1.52, 0.022, 1.62), CARBON);
    m.body[Carbon].cuboid(Transform::from_xyz(0.0, -0.385, -1.15), Vec3::new(0.52, 0.022, 1.20), CARBON);
    arms(&mut m.body, (0.30, 0.32));

    for (z, front) in [(-WHEEL_Z as f32, true), (WHEEL_Z as f32, false)] {
        let form = |u: f32, v: f32| guard(u, v, z);
        patch(&mut m.body[Paint], whole(&form, (14, 30)), ANY);
        patch(&mut m.body[Trim], Patch { lift: -0.010, inside: true, ..whole(&form, (14, 30)) }, BLACK);
        // A dark edge shows how thin they are.
        for u in [0.0, 1.0] {
            let lip = |k: f32, v: f32| guard(u, v, z) + Vec3::new(if u == 0.0 { 0.002 } else { -0.002 }, -0.012 * k, 0.0);
            patch(&mut m.body[Rim], Patch { inside: u == 1.0, ..whole(&lip, (1, 30)) }, ANY);
        }
        for s in [-1.0f32, 1.0] {
            for v in [0.30, 0.62] {
                let p = guard(1.0, v, z) * Vec3::new(s, 1.0, 1.0);
                m.body[Metal].tube(Vec3::new(s * 0.63, HUB + 0.02, z), p, 0.010, STEEL * 0.6);
            }
            if !front {
                let p = guard(0.5, 0.985, z) * Vec3::new(s, 1.0, 1.0);
                m.rear[Trim].cuboid(Transform::from_translation(p + Vec3::new(0.0, 0.010, 0.012)), Vec3::new(0.20, 0.090, 0.03), BLACK);
                m.rear[Tail].cuboid(Transform::from_translation(p + Vec3::new(0.0, 0.032, 0.030)), Vec3::new(0.17, 0.018, 0.010), ANY);
                m.rear[Brake].cuboid(Transform::from_translation(p + Vec3::new(0.0, -0.006, 0.030)), Vec3::new(0.13, 0.034, 0.010), ANY);
            }
        }
    }

    // Eyes on stalks.
    let eye = Vec3::new(0.375, 0.085, -1.74);
    lamp(&mut m.front, &mut m.glass, eye, Vec3::new(0.10, -0.03, -1.0), 0.128, true);
    for s in [-1.0f32, 1.0] {
        let flip = Vec3::new(s, 1.0, 1.0);
        let shell: Vec<(f32, f32)> = (0..=12).map(|i| i as f32 / 12.0).map(|t| (t, 0.130 * (1.0 - t.powi(2)).sqrt().max(0.02))).collect();
        m.front[Paint].lathe(eye * flip, eye * flip + Vec3::new(s * -0.02, 0.015, 0.24), &shell, 24, |_| ANY);
        m.front[Metal].tube(eye * flip + Vec3::new(s * -0.02, -0.03, 0.09), Vec3::new(s * 0.24, -0.08, -1.60), 0.016, STEEL * 0.5);
    }
    // Jaws: a small wing in two halves under the snout.
    for (at, half, long, rise) in [(Vec3::new(0.0, -0.350, -2.16), 0.80, 0.26, 0.04), (Vec3::new(0.0, -0.300, -2.00), 0.76, 0.15, 0.07)] {
        let blade = Blade { at, half, long, rise, droop: 0.0, sweep: -0.26 };
        blade.build(&mut m.front[Carbon], CARBON);
        blade.edge(&mut m.front[Rim], ANY);
    }
    plate(&mut m.front[Paint], 0.80, [(-0.38, -1.96), (-0.38, -1.70), (-0.24, -1.72), (-0.27, -1.88)], ANY);
    for s in [-1.0f32, 1.0] {
        m.front[Carbon].tube(Vec3::new(s * 0.17, -0.34, -2.02), Vec3::new(s * 0.16, -0.26, -1.88), 0.012, CARBON);
        // Feelers with the turn lamps.
        m.front[Trim].tube(Vec3::new(s * 0.20, -0.02, -1.72), Vec3::new(s * 0.30, 0.30, -1.90), 0.0035, BLACK);
    }

    // The sting: a slim tail with one lamp at its tip, and a lip that is hardly a wing.
    m.body[Brake].lathe(Vec3::new(0.0, -0.05, tail), Vec3::new(0.0, -0.045, tail + 0.13), &[(0.0, 0.052), (0.35, 0.046), (0.75, 0.024), (1.0, 0.0)], 18, |_| ANY);
    let lip = Blade { at: Vec3::new(0.0, 0.235, 1.66), half: 0.50, long: 0.20, rise: 0.06, droop: 0.03, sweep: 0.20 };
    lip.build(&mut m.wing[Paint], ANY);
    lip.edge(&mut m.wing[Rim], ANY);
    plate(&mut m.wing[Carbon], 0.10, [(0.08, 1.58), (0.06, 1.74), (0.24, 1.82), (0.24, 1.70)], CARBON);
    pipes(&mut m.body, EXHAUST[4], 0.046);
    for s in [-1.0f32, 1.0] {
        let bend = [Vec3::new(0.20, -0.02, 0.98), Vec3::new(0.27, 0.05, 1.20), Vec3::new(0.27, 0.125, 1.48), EXHAUST[4] - Vec3::Z * 0.15];
        for pair in bend.windows(2) {
            m.body[Metal].tube(pair[0] * Vec3::new(s, 1.0, 1.0), pair[1] * Vec3::new(s, 1.0, 1.0), 0.036, STEEL * 0.8);
        }
    }
    form.mirrors(&mut m, Vec3::new(0.56, 0.37, -0.46), Paint);
    m
}

/// Four throttles in a row, open to the sky.
fn motor(m: &mut Clay) {
    m[Metal].cuboid(Transform::from_xyz(0.0, 0.22, 0.66), Vec3::new(0.44, 0.16, 0.26), STEEL * 0.35);
    m[Rim].cuboid(Transform::from_xyz(0.0, 0.315, 0.68), Vec3::new(0.42, 0.045, 0.19), ANY);
    for k in 0..4 {
        let at = Vec3::new(-0.15 + 0.10 * k as f32, 0.30, 0.58);
        m[Chrome].lathe(at, at + Vec3::new(0.0, 0.135, -0.045), &[(0.0, 0.028), (0.7, 0.030), (0.92, 0.040), (1.0, 0.047), (0.96, 0.036), (0.2, 0.026), (0.2, 0.0)], 18, |k| if k > 5 { DARK } else { SILVER });
        m[Rubber].tube(at + Vec3::new(0.0, 0.04, 0.12), at + Vec3::new(0.03, 0.02, 0.24), 0.008, LinearRgba::rgb(0.5, 0.03, 0.02));
    }
}
