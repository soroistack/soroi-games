//! What all cars are made with: curved panels bent from a few cross-sections, like the clay model of a real one.

mod badger;
mod bison;
pub mod bones;
pub mod cockpit;
pub mod driver;
mod heron;
pub mod kite;
mod lynx;
mod needle;
pub mod skin;
mod swift;
mod trim;
mod wasp;
pub mod wheel;

use std::ops::{Index, IndexMut};

use bevy::prelude::*;
use tenths_sim::car::{RIDE, WHEEL_R, WHEEL_Z};

pub use cockpit::DRIVER;
use skin::{Ink, Spot};

use crate::garage::CARS;
use crate::noise::smoothstep;
use crate::shape::Shape;

/// What a part is made of, as in `car.wesl`.
#[derive(Clone, Copy)]
pub enum Stuff {
    Paint,
    Carbon,
    Trim,
    Rubber,
    Metal,
    Chrome,
    Cloth,
    Head,
    Tail,
    Brake,
    Disc,
    Rim,
    Helmet,
    Screen,
    Pipe,
    Grille,
    Glass,
    Lens,
    Veil,
    /// Red plastic that does not shine by itself.
    Red,
}
use Stuff::*;

const STUFFS: usize = 20;

/// A part of the car, a shape for each thing it is made of.
#[derive(Default)]
pub struct Clay([Shape; STUFFS]);

impl Index<Stuff> for Clay {
    type Output = Shape;
    fn index(&self, stuff: Stuff) -> &Shape {
        &self.0[stuff as usize]
    }
}

impl IndexMut<Stuff> for Clay {
    fn index_mut(&mut self, stuff: Stuff) -> &mut Shape {
        &mut self.0[stuff as usize]
    }
}

impl Clay {
    pub fn fire(self) -> Shape {
        let mut all = Shape::default();
        for (kind, shape) in self.0.into_iter().enumerate() {
            all.add(shape.stuff(kind), Transform::IDENTITY);
        }
        all
    }
}

/// The parts of a car that can move on their own.
#[derive(Default)]
pub struct Model {
    pub body: Clay,
    pub front: Clay,
    pub rear: Clay,
    pub wing: Clay,
    /// The right one. The left one is its mirror image.
    pub mirror: Clay,
    /// A wing that swings out in the air. The same goes for it.
    pub fin: Clay,
    /// Drawn last, as you look through it.
    pub glass: Clay,
}

pub const HUB: f32 = (WHEEL_R - RIDE) as f32;

/// A smooth line through values at given places.
fn curve<const N: usize>(keys: &[[f32; N]], z: f32) -> [f32; N] {
    let last = keys.len() - 1;
    let i = keys.iter().rposition(|k| k[0] <= z).unwrap_or(0).min(last - 1);
    let (a, b) = (keys[i], keys[i + 1]);
    let (before, after) = (keys[i.saturating_sub(1)], keys[(i + 2).min(last)]);
    let wide = b[0] - a[0];
    let t = ((z - a[0]) / wide).clamp(0.0, 1.0);
    std::array::from_fn(|k| {
        if k == 0 {
            return z;
        }
        let m0 = (b[k] - before[k]) / (b[0] - before[0]) * wide;
        let m1 = (after[k] - a[k]) / (after[0] - a[0]) * wide;
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * a[k] + (t3 - 2.0 * t2 + t) * m0 + (3.0 * t2 - 2.0 * t3) * b[k] + (t3 - t2) * m1
    })
}

/// A piece of a bent surface, `lift` metres above it. It is made on both sides of the car.
pub struct Patch<'a> {
    pub form: &'a dyn Fn(f32, f32) -> Vec3,
    /// Where the light falls as if the surface had this form.
    pub shade: &'a dyn Fn(f32, f32) -> Vec3,
    pub u: (f32, f32),
    pub v: (f32, f32),
    pub steps: (usize, usize),
    pub lift: f32,
    pub inside: bool,
}

pub fn patch(shape: &mut Shape, piece: Patch, color: LinearRgba) {
    let Patch { form, shade, u, v, steps: (nu, nv), lift, inside } = piece;
    for mirror in [false, true] {
        let mut points = Vec::with_capacity((nu + 1) * (nv + 1));
        for j in 0..=nv {
            for i in 0..=nu {
                let i = if mirror != inside { nu - i } else { i };
                let (a, b) = (u.0 + (u.1 - u.0) * i as f32 / nu as f32, v.0 + (v.1 - v.0) * j as f32 / nv as f32);
                let e = 0.004;
                let du = shade(a + e, b) - shade(a - e, b);
                let dv = shade(a, b + e) - shade(a, b - e);
                let mut n = du.cross(dv).normalize_or(Vec3::Y);
                let mut p = form(a, b) + n * lift;
                if inside {
                    n = -n;
                }
                if mirror {
                    p.x = -p.x;
                    n.x = -n.x;
                }
                points.push((p, n, color, Vec2::ZERO));
            }
        }
        shape.net(&points, nu + 1, |_| true);
    }
}

pub fn whole<'a>(form: &'a dyn Fn(f32, f32) -> Vec3, steps: (usize, usize)) -> Patch<'a> {
    Patch { form, shade: form, u: (0.0, 1.0), v: (0.0, 1.0), steps, lift: 0.0, inside: false }
}

/// Radius of the openings for the wheels.
pub const ARCH: f32 = 0.405;

pub const BLACK: LinearRgba = LinearRgba::rgb(0.010, 0.011, 0.013);
pub const DARK: LinearRgba = LinearRgba::rgb(0.0025, 0.0025, 0.003);
pub const CARBON: LinearRgba = LinearRgba::rgb(0.020, 0.021, 0.024);
pub const STEEL: LinearRgba = LinearRgba::rgb(0.50, 0.49, 0.47);
pub const SILVER: LinearRgba = LinearRgba::rgb(0.82, 0.82, 0.80);
const ANY: LinearRgba = LinearRgba::WHITE;

/// Where the exhausts of each car end, on the right side.
pub const EXHAUST: [Vec3; CARS] = [
    Vec3::new(0.12, 0.045, 2.20), Vec3::new(0.10, 0.06, 2.10), Vec3::new(0.50, -0.27, 2.06), Vec3::new(0.34, -0.25, 2.16),
    Vec3::new(0.26, 0.17, 1.86), Vec3::new(0.58, -0.255, 2.36), Vec3::new(0.10, -0.06, 2.00), Vec3::new(0.12, -0.05, 2.66),
];
/// The outer end of the tail lamps. They leave a trail at speed.
pub const LAMP: [Vec3; CARS] = [
    Vec3::new(0.89, 0.21, 2.02), Vec3::new(0.63, 0.30, 2.24), Vec3::new(0.80, 0.24, 2.00), Vec3::new(0.62, 0.13, 2.10),
    Vec3::new(0.82, 0.04, 1.76), Vec3::new(0.80, 0.17, 2.30), Vec3::new(0.69, 0.18, 1.92), Vec3::new(0.46, 0.11, 2.62),
];

/// Cars where the driver sits in the open, in the middle.
pub fn open(design: usize) -> bool {
    design == 1 || design == 4
}

pub fn form(design: usize) -> &'static Form {
    [&swift::FORM, &needle::FORM, &badger::FORM, &heron::FORM, &wasp::FORM, &bison::FORM, &lynx::FORM, &kite::FORM][design]
}

pub fn car(design: usize) -> Model {
    [swift::car, needle::car, badger::car, heron::car, wasp::car, bison::car, lynx::car, kite::car][design]()
}

/// A simple shell for cars made of light.
pub fn shell(design: usize) -> Shape {
    let form = form(design);
    let mut m = Clay::default();
    let zs: Vec<f32> = (0..=60).map(|i| form.nose() + (form.tail() - form.nose()) * i as f32 / 60.0).collect();
    form.panel(&mut m[Paint], &zs, (0.0, 1.0), 18, 0.0, &|_| true);
    let (a, b) = form.over_z;
    form.on_over(&mut m[Paint], (0.0, 1.0), (a, b), (12, 26), 0.0, ANY);
    let car = car(design);
    let mut all = m.fire();
    all.add(car.wing.fire(), Transform::IDENTITY);
    all
}

/// The skin of a car as cross-sections: the place along the car, then points from the sill over the waist, the outer
/// shoulder (4) and its ridge (5) to the middle. The cabin goes from the foot of the window over the edge of the roof.
pub struct Form {
    pub hull: &'static [[f32; 17]],
    pub cabin: &'static [[f32; 11]],
    /// How round the nose and the tail are, seen from above.
    pub round: (f32, f32),
    /// The dark opening of the nose: how high its middle is.
    pub mouth: f32,
    /// Where the bumpers end.
    pub cuts: (f32, f32),
    /// The second skin: a cabin, or the pods of a single seater. And where it starts and ends.
    pub over: fn(&Form, f32, f32) -> Vec3,
    pub over_z: (f32, f32),
    /// Where the hull is open below the cabin.
    pub hole: (f32, f32),
    /// Where the start number stands: z, y and size on the door, x, z and size on top.
    pub door: Vec3,
    pub top: Vec3,
    /// Panel gaps, vents and windows.
    pub marks: fn(&mut Ink, &Spot),
}

/// The point at `u` on the smooth line through a cross-section. It arrives level in the middle of the car.
fn ring<const N: usize>(row: &[f32; N], u: f32) -> Vec2 {
    let count = (N - 1) / 2;
    let p = |i: i32| {
        let k = if i >= count as i32 { 2 * count as i32 - 2 - i } else { i.max(0) } as usize;
        let side = if i >= count as i32 { -1.0 } else { 1.0 };
        Vec2::new(row[1 + 2 * k] * side, row[2 + 2 * k])
    };
    let t = u * (count - 1) as f32;
    let i = (t.floor() as i32).clamp(0, count as i32 - 2);
    let t = t - i as f32;
    let (a, b) = (p(i), p(i + 1));
    let (m0, m1) = ((b - p(i - 1)) / 2.0, (p(i + 2) - a) / 2.0);
    let (t2, t3) = (t * t, t * t * t);
    a * (2.0 * t3 - 3.0 * t2 + 1.0) + m0 * (t3 - 2.0 * t2 + t) + b * (3.0 * t2 - 2.0 * t3) + m1 * (t3 - t2)
}

const RIDGE: f32 = 4.0 / 7.0;

/// Shares of the skin map for the hull and what is over it.
const HULL_SHARE: f32 = 0.66;
const OVER_AT: f32 = 0.70;

impl Form {
    pub fn nose(&self) -> f32 {
        self.hull[0][0]
    }

    pub fn tail(&self) -> f32 {
        self.hull[self.hull.len() - 1][0]
    }

    pub fn bow(&self, x: f32, z: f32) -> f32 {
        let (nose, tail) = (self.nose(), self.tail());
        x * x * (self.round.0 * (1.0 - smoothstep(nose, nose + 0.52, z)) - self.round.1 * smoothstep(tail - 0.42, tail, z))
    }

    pub fn hull(&self, u: f32, z: f32) -> Vec3 {
        let p = ring(&curve(self.hull, z), u);
        Vec3::new(p.x, p.y, z + self.bow(p.x, z))
    }

    pub fn cabin(&self, u: f32, z: f32) -> Vec3 {
        let p = ring(&curve(self.cabin, z), u);
        Vec3::new(p.x, p.y, z)
    }

    /// The body with the wheels cut out: over a wheel the side starts at the opening.
    fn cut_hull(&self, u: f32, z: f32) -> Vec3 {
        let mut p = self.hull(u, z);
        let row = curve(self.hull, z);
        let off = (z.abs() - WHEEL_Z as f32).abs();
        if !self.cabin.is_empty() && u < RIDGE && off < ARCH {
            let (sill, ridge) = (row[2], row[10]);
            let low = HUB + (ARCH * ARCH - off * off).sqrt();
            p.y = low + (p.y - sill) / (ridge - sill) * (ridge - low);
        }
        p
    }

    /// A strip of the body between places along the car.
    pub fn panel(&self, to: &mut Shape, zs: &[f32], u: (f32, f32), steps: usize, lift: f32, keep: &dyn Fn(Vec3) -> bool) {
        let e = 0.004;
        for mirror in [false, true] {
            let mut points = Vec::with_capacity((steps + 1) * zs.len());
            for &z in zs {
                for i in 0..=steps {
                    let i = if mirror { steps - i } else { i };
                    let a = u.0 + (u.1 - u.0) * i as f32 / steps as f32;
                    let n = (self.hull(a + e, z) - self.hull(a - e, z)).cross(self.hull(a, z + e) - self.hull(a, z - e)).normalize_or(Vec3::Y);
                    let p = self.cut_hull(a, z) + n * lift;
                    let flip = Vec3::new(if mirror { -1.0 } else { 1.0 }, 1.0, 1.0);
                    points.push((p * flip, n * flip, ANY, Vec2::new(1.0 + a * HULL_SHARE, z)));
                }
            }
            let row = steps + 1;
            to.net(&points, row, |i| {
                let middle = (points[i].0 + points[i + 1].0 + points[i + row].0 + points[i + row + 1].0) / 4.0;
                keep(Vec3::new(middle.x.abs(), middle.y, middle.z))
            });
        }
    }

    /// Whether this spot of the hull is under the cabin, where people sit.
    fn covered(&self, p: Vec3) -> bool {
        !self.cabin.is_empty() && p.y > 0.05 && p.z > self.hole.0 && p.z < self.hole.1 && p.x < curve(self.cabin, p.z)[1] - 0.05
    }

    /// The body in panels, with houses for the wheels and closed ends.
    pub fn shell(&self, m: &mut Model) {
        let w = WHEEL_Z as f32;
        let (nose, tail) = (self.nose(), self.tail());
        let even = |a: f32, b: f32, n: usize| (0..=n).map(move |i| a + (b - a) * i as f32 / n as f32);
        // Close together where the openings for the wheels start and end.
        let arch = |c: f32| (0..=30).map(move |i| c - (i as f32 / 30.0 * std::f32::consts::PI).cos() * (ARCH - 1e-4));
        let (front, rear) = self.cuts;
        let middle: Vec<f32> = even(front, -w - ARCH, 6).chain(arch(-w)).chain(even(-w + ARCH, w - ARCH, 40)).chain(arch(w)).chain(even(w + ARCH, rear, 6)).collect();
        self.panel(&mut m.body[Paint], &middle, (0.0, 1.0), 52, 0.0, &|p| !self.covered(p));
        self.panel(&mut m.front[Paint], &even(nose, front, 16).collect::<Vec<_>>(), (0.0, 1.0), 52, 0.0, &|_| true);
        self.panel(&mut m.rear[Paint], &even(rear, tail, 10).collect::<Vec<_>>(), (0.0, 1.0), 52, 0.0, &|_| true);
        for w in [-w, w] {
            let house = move |u: f32, v: f32| {
                let a = (v * 1.3 - 0.15) * std::f32::consts::PI;
                Vec3::new(0.62 + 0.355 * u, HUB + a.sin() * (ARCH + 0.004), w - a.cos() * (ARCH + 0.004))
            };
            patch(&mut m.body[Trim], whole(&house, (1, 28)), BLACK);
            // A rolled edge, so the metal looks as thick as it is.
            let lip = move |u: f32, v: f32| {
                let a = v * std::f32::consts::PI;
                let z = w - a.cos() * ARCH;
                let edge = self.cut_hull(0.0, z.clamp(w - ARCH + 1e-3, w + ARCH - 1e-3));
                let round = u * std::f32::consts::PI;
                Vec3::new(edge.x - 0.004 + 0.013 * round.sin(), HUB + a.sin() * (ARCH - 0.004 + 0.022 * u), z + a.cos() * (0.004 - 0.022 * u))
            };
            patch(&mut m.body[Trim], Patch { lift: 0.001, ..whole(&lip, (6, 32)) }, BLACK);
        }
        // What is under the skin, so nobody sees through the car over a wheel or in a vent.
        let tub = |u: f32, v: f32| {
            let z = nose + 0.14 + (tail - nose - 0.30) * v;
            let p = self.hull(u, z);
            // Deeper behind the bumpers, which may hang loose.
            let deep = 0.15 * ((front - z).max(z - rear) / 0.08 + 0.5).clamp(0.0, 1.0);
            Vec3::new((p.x - 0.05 - deep).clamp(0.0, 0.655), p.y - 0.055 - deep, z + self.bow(p.x.min(0.655), z))
        };
        const WIDE: usize = 13;
        let zs: Vec<(Vec3, Vec3)> = (0..=34).flat_map(|j| (0..WIDE).map(move |i| (i, j))).map(|(i, j)| (tub(i as f32 / (WIDE - 1) as f32, j as f32 / 34.0), Vec3::Y)).collect();
        for side in [1.0f32, -1.0] {
            let points: Vec<_> = zs.chunks(WIDE).flat_map(|row| {
                let row: Vec<_> = if side > 0.0 { row.to_vec() } else { row.iter().rev().copied().collect() };
                row.into_iter().map(move |(p, n)| (Vec3::new(p.x * side, p.y, p.z), n, DARK, Vec2::ZERO))
            }).collect();
            m.body[Trim].net(&points, WIDE, |i| {
                let q = (points[i].0 + points[i + 1].0 + points[i + WIDE].0 + points[i + WIDE + 1].0) / 4.0;
                !self.covered(Vec3::new(q.x.abs(), q.y + 0.055, q.z))
            });
        }
        // The nose is closed by a honeycomb with a painted rim.
        let mouth = |u: f32, v: f32| {
            let p = self.hull(1.0 - u, nose);
            let to = Vec3::new(p.x.min(0.60) * 0.9, self.mouth, nose + 0.05);
            let mid = p.lerp(to, v);
            Vec3::new(mid.x, mid.y, nose + self.bow(mid.x, nose) + if v > 0.2 { 0.06 } else { -0.012 * (v * 5.0 * std::f32::consts::PI).sin() + 0.06 * (v * 5.0) })
        };
        patch(&mut m.front[Paint], Patch { v: (0.0, 0.20), ..whole(&mouth, (40, 6)) }, ANY);
        patch(&mut m.front[Grille], Patch { v: (0.2, 1.0), ..whole(&mouth, (40, 5)) }, BLACK);
        // A nose that ends high above the road needs the lower half of its mouth, and a chin that closes it from below.
        let low = self.hull(0.0, nose);
        if low.y > -0.32 {
            let jaw = |u: f32, v: f32| {
                let x = low.x * (1.0 - u);
                Vec3::new(x, low.y + (self.mouth + 0.02 - low.y) * v, nose + self.bow(x, nose) + 0.058)
            };
            patch(&mut m.front[Grille], whole(&jaw, (12, 3)), BLACK);
            let chin = |u: f32, v: f32| {
                let z = nose + (front - nose) * v;
                let p = self.hull(0.0, z);
                Vec3::new(p.x * (1.0 - u), p.y, z + self.bow(p.x * (1.0 - u), z))
            };
            patch(&mut m.front[Paint], Patch { inside: true, ..whole(&chin, (12, 8)) }, ANY);
        }
        let back = |u: f32, v: f32| {
            let p = self.hull(u, tail);
            let to = Vec3::new(p.x.min(0.80), 0.10, 0.0);
            let mid = p.lerp(to, v);
            let t = (v / 0.16).min(1.0);
            Vec3::new(mid.x, mid.y, tail - 0.008 * (1.0 - t) + self.bow(mid.x, tail) + 0.022 * (t * std::f32::consts::PI).sin() - 0.05 * t * t)
        };
        patch(&mut m.rear[Paint], Patch { v: (0.0, 0.16), ..whole(&back, (44, 6)) }, ANY);
        patch(&mut m.rear[Trim], Patch { v: (0.16, 1.0), ..whole(&back, (44, 5)) }, BLACK);
        let wide = self.hull(0.0, tail - 0.1).x.min(0.86) - 0.05;
        // Below the tail it gets narrower and leans forward, down to the fins.
        let panel = |y: f32, half: f32, z: f32| [Vec3::new(-half, y, z), Vec3::new(half, y, z)];
        let ([a, b], [c, d], [e, f]) = (panel(0.14, wide, tail - 0.09), panel(-0.20, wide * 0.93, tail - 0.12), panel(-0.36, 0.64, tail - 0.40));
        m.rear[Grille].quad([c, d, b, a], BLACK);
        m.rear[Trim].quad([e, f, d, c], BLACK);
    }

    /// A piece of the second skin that takes its map.
    pub fn on_over(&self, to: &mut Shape, u: (f32, f32), z: (f32, f32), steps: (usize, usize), lift: f32, color: LinearRgba) {
        let before = to.count();
        patch(to, Patch { u, v: z, lift, ..whole(&|u, z| (self.over)(self, u, z), steps) }, color);
        // As `patch` lays them: row by row, the right side first, the left one the other way around.
        let (nu, nv) = steps;
        let uv = [false, true].into_iter().flat_map(|mirror| {
            (0..=nv).flat_map(move |j| (0..=nu).map(move |i| {
                let i = if mirror { nu - i } else { i };
                Vec2::new(1.0 + OVER_AT + (1.0 - OVER_AT) * (u.0 + (u.1 - u.0) * i as f32 / nu as f32), z.0 + (z.1 - z.0) * j as f32 / nv as f32)
            }))
        });
        to.lay(before, uv);
    }

    /// Mirrors on thin arms.
    pub fn mirrors(&self, m: &mut Model, p: Vec3, stuff: Stuff) {
        let m = &mut m.mirror;
        m[Trim].tube(p + Vec3::new(-0.26, -0.085, 0.10), p + Vec3::new(-0.02, -0.01, 0.04), 0.012, BLACK);
        let shell: Vec<(f32, f32)> = (0..=10).map(|i| i as f32 / 10.0).map(|t| (t, 0.064 * (1.0 - (1.0 - t).powi(3)).sqrt().max(0.05))).collect();
        m[stuff].lathe(p - Vec3::Z * 0.085, p + Vec3::Z * 0.062, &shell, 20, |_| if matches!(stuff, Paint) { ANY } else { SILVER });
        m[Trim].lathe(p + Vec3::Z * 0.061, p + Vec3::Z * 0.070, &[(0.0, 0.0645), (1.0, 0.062), (1.0, 0.054)], 20, |_| BLACK);
        m[Chrome].lathe(p + Vec3::Z * 0.064, p + Vec3::Z * 0.066, &[(0.0, 0.056), (1.0, 0.0)], 20, |_| SILVER);
    }
}

/// Two pipes with a dark inside that glows after a boost.
pub fn pipes(m: &mut Clay, at: Vec3, wide: f32) {
    for s in [-1.0f32, 1.0] {
        let end = at * Vec3::new(s, 1.0, 1.0);
        m[Chrome].lathe(end - Vec3::Z * 0.16, end, &[(0.0, wide * 0.96), (0.9, wide), (0.98, wide * 1.02), (1.0, wide * 0.97), (0.98, wide * 0.86)], 28, |_| STEEL);
        m[Pipe].lathe(end - Vec3::Z * 0.16, end, &[(0.98, wide * 0.87), (0.2, wide * 0.80), (0.21, 0.0)], 28, |_| DARK);
    }
}

/// A blade across the car: its middle, half its width, how long it is and how much it stands up. The ends come forward.
pub struct Blade {
    pub at: Vec3,
    pub half: f32,
    pub long: f32,
    pub rise: f32,
    pub droop: f32,
    pub sweep: f32,
}

impl Blade {
    fn point(&self, u: f32, v: f32) -> Vec3 {
        let x = self.half * (1.0 - u);
        let a = v * std::f32::consts::TAU;
        let back = 0.5 - 0.5 * a.cos();
        let thick = self.long * 0.16;
        let y = thick * back.sqrt() * (1.0 - back) * a.sin().signum() - thick * 0.45 * (1.0 - (2.0 * back - 1.0).powi(2)) + self.rise * back;
        let drop = self.droop * smoothstep(self.half * 0.78, self.half, x);
        self.at + Vec3::new(x, y - drop, self.long * back - self.sweep * x * x)
    }

    pub fn build(&self, to: &mut Shape, color: LinearRgba) {
        patch(to, whole(&|u, v| self.point(u, v), (24, 28)), color);
    }

    /// A bright line along the back.
    pub fn edge(&self, to: &mut Shape, color: LinearRgba) {
        let edge = |u: f32, v: f32| self.point(u, 0.5) + Vec3::Y * (0.5 - v) * 0.014 + Vec3::Z * 0.004;
        patch(to, whole(&edge, (24, 1)), color);
    }
}

/// A thin upright plate: four corners seen from the side, as (y, z), counted from the low front.
pub fn plate(to: &mut Shape, x: f32, p: [(f32, f32); 4], color: LinearRgba) {
    let v = |x: f32, k: usize| Vec3::new(x, p[k].0, p[k].1);
    for s in [-1.0f32, 1.0] {
        let (l, r) = (s * x - 0.009, s * x + 0.009);
        to.hexa([v(l, 1), v(r, 1), v(r, 0), v(l, 0), v(l, 2), v(r, 2), v(r, 3), v(l, 3)], color);
    }
}

/// The lip under the nose and the floor behind it.
pub fn lip(m: &mut Model, front: f32, round: f32) {
    let plate = |u: f32, v: f32| {
        let x = 0.93 * (1.0 - u);
        Vec3::new(x, -0.385 + 0.010 * (1.0 - v), front + round * x * x + v * (0.53 - round * x * x))
    };
    patch(&mut m.front[Carbon], whole(&plate, (18, 4)), CARBON);
    patch(&mut m.front[Carbon], Patch { lift: -0.022, inside: true, ..whole(&plate, (18, 4)) }, CARBON);
    let rim = |u: f32, v: f32| plate(u, 0.0) + Vec3::Y * (v - 0.5) * 0.024;
    patch(&mut m.front[Rim], Patch { lift: 0.002, ..whole(&rim, (18, 1)) }, ANY);
    m.body[Carbon].cuboid(Transform::from_xyz(0.0, -0.385, 0.0), Vec3::new(1.70, 0.03, 3.4), CARBON);
    for s in [-1.0f32, 1.0] {
        m.body[Carbon].cuboid(Transform::from_xyz(s * 0.915, -0.375, 0.0), Vec3::new(0.10, 0.022, 1.74), CARBON);
        // Stays hold the lip.
        m.front[Metal].tube(Vec3::new(s * 0.42, -0.38, front + round * 0.18 + 0.03), Vec3::new(s * 0.40, -0.27, front + round * 0.18 + 0.10), 0.006, STEEL);
    }
}

/// The floor rises to the tail between upright fins.
pub fn diffuser(m: &mut Model, tail: f32) {
    let ramp = [Vec3::new(-0.62, -0.38, 1.45), Vec3::new(0.62, -0.38, 1.45), Vec3::new(0.62, -0.115, tail - 0.04), Vec3::new(-0.62, -0.115, tail - 0.04)];
    m.rear[Carbon].quad(ramp, CARBON);
    m.rear[Carbon].quad([ramp[3], ramp[2], ramp[1], ramp[0]], CARBON);
    for x in [0.122, 0.366, 0.61] {
        plate(&mut m.rear[Carbon], x, [(-0.385, 1.50), (-0.235, tail - 0.08), (-0.10, tail), (-0.34, 1.50)], CARBON);
    }
    // A rain lamp in the middle and a hook to pull it out of the gravel.
    m.rear[Brake].cuboid(Transform::from_xyz(0.0, -0.17, tail - 0.015), Vec3::new(0.10, 0.045, 0.02), ANY);
    m.rear[Red].lathe(Vec3::new(0.50, -0.05, tail - 0.02), Vec3::new(0.50, -0.05, tail + 0.05), &[(0.0, 0.020), (0.8, 0.020), (1.0, 0.014), (1.0, 0.0)], 12, |_| LinearRgba::rgb(0.7, 0.03, 0.02));
}

/// A round lamp that looks along `way`: a steel ring, a bowl that mirrors, its light and glass over it.
pub fn lamp(m: &mut Clay, glass: &mut Clay, at: Vec3, way: Vec3, wide: f32, front: bool) {
    for s in [-1.0f32, 1.0] {
        let flip = Vec3::new(s, 1.0, 1.0);
        let (at, way) = (at * flip, (way * flip).normalize());
        m[Trim].lathe(at - way * wide * 0.8, at + way * 0.004, &[(0.0, wide * 0.55), (0.5, wide * 0.98), (1.0, wide * 1.02)], 28, |_| BLACK);
        m[Chrome].lathe(at, at + way * 0.016, &[(0.0, wide * 1.02), (0.6, wide * 1.03), (1.0, wide * 0.98), (0.9, wide * 0.90)], 32, |_| SILVER);
        m[Chrome].lathe(at - way * wide * 0.5, at + way * 0.010, &[(1.0, wide * 0.90), (0.35, wide * 0.62), (0.0, wide * 0.22), (0.0, 0.0)], 28, |_| SILVER * 0.8);
        if front {
            m[Head].lathe(at - way * wide * 0.42, at - way * wide * 0.1, &[(0.0, wide * 0.30), (0.7, wide * 0.27), (1.0, wide * 0.14), (1.0, 0.0)], 20, |_| ANY);
            m[Head].lathe(at - way * 0.004, at + way * 0.004, &[(0.0, wide * 0.86), (1.0, wide * 0.85), (1.0, wide * 0.77), (0.0, wide * 0.76)], 32, |_| ANY * 0.8);
        } else {
            m[Tail].lathe(at - way * 0.012, at - way * 0.004, &[(0.0, wide * 0.84), (1.0, wide * 0.83), (1.0, wide * 0.62), (0.0, wide * 0.61)], 32, |_| ANY);
            m[Brake].lathe(at - way * 0.03, at - way * 0.012, &[(0.0, wide * 0.42), (1.0, wide * 0.36), (1.0, 0.0)], 20, |_| ANY);
        }
        let dome: Vec<(f32, f32)> = (0..=6).map(|i| (i as f32 / 6.0 * std::f32::consts::FRAC_PI_2).sin_cos()).map(|(s, c)| (s, c * wide * 0.92)).collect();
        glass[Lens].lathe(at + way * 0.006, at + way * (0.006 + wide * 0.16), &dome, 28, |_| if front { LinearRgba::BLACK } else { LinearRgba::rgb(0.45, 0.01, 0.01) });
    }
}
