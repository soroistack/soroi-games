//! The medals and the rank badges, painted once at the start. Every shape is a distance: below 0 is inside.

use std::f32::consts::{PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::career::Medal;

/// Width and height of a medal picture. The disc sits in the lower part, under its ribbon.
const MEDAL: (usize, usize) = (96, 128);
const DISC: Vec2 = Vec2::new(48.0, 43.0);
const BADGE: usize = 96;
/// How many grades have a badge, one for each title.
const GRADES: usize = 12;
/// The light falls from the upper left.
const LIGHT: Vec2 = Vec2::new(-0.55, 0.83);

const GOLD: Vec3 = Vec3::new(0.93, 0.72, 0.30);
const SILVER: Vec3 = Vec3::new(0.78, 0.81, 0.85);
const BRONZE: Vec3 = Vec3::new(0.76, 0.47, 0.27);

#[derive(Resource)]
pub struct MedalArt {
    medals: Vec<Handle<Image>>,
    grades: Vec<Handle<Image>>,
}

impl FromWorld for MedalArt {
    fn from_world(world: &mut World) -> MedalArt {
        let mut images = world.resource_mut::<Assets<Image>>();
        MedalArt { medals: Medal::ALL.into_iter().map(|m| images.add(medal(m))).collect(), grades: (0..GRADES).map(|g| images.add(badge(g))).collect() }
    }
}

impl MedalArt {
    pub fn medal(&self, medal: Medal) -> Handle<Image> {
        self.medals[medal as usize].clone()
    }

    /// The badge of a title, by `career::grade`.
    pub fn grade(&self, grade: usize) -> Handle<Image> {
        self.grades[grade.min(GRADES - 1)].clone()
    }
}

/// A picture with y up, like the shapes.
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<Vec4>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Canvas {
        Canvas { w, h, px: vec![Vec4::ZERO; w * h] }
    }

    /// Paints where `shape` is below 0, with an edge one pixel soft.
    fn fill(&mut self, shape: impl Fn(Vec2) -> f32, paint: impl Fn(Vec2) -> Vec3) {
        for y in 0..self.h {
            for x in 0..self.w {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let a = (0.5 - shape(p)).clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let under = self.px[y * self.w + x];
                let whole = a + under.w * (1.0 - a);
                let c = (paint(p) * a + under.truncate() * under.w * (1.0 - a)) / whole;
                self.px[y * self.w + x] = c.extend(whole);
            }
        }
    }

    /// The shape stamped in metal: a dark line around it, and an edge that is bright toward the light.
    fn emboss(&mut self, shape: &dyn Fn(Vec2) -> f32, metal: Vec3) {
        self.fill(|p| shape(p) - 1.1, |_| metal * 0.22);
        self.fill(shape, |p| {
            let slope = Vec2::new(shape(p + Vec2::X * 0.7) - shape(p - Vec2::X * 0.7), shape(p + Vec2::Y * 0.7) - shape(p - Vec2::Y * 0.7)).normalize_or_zero();
            let edge = (1.0 + shape(p) / 2.6).clamp(0.0, 1.0);
            metal * (1.12 + 0.55 * edge * slope.dot(LIGHT))
        });
    }

    fn image(self) -> Image {
        let mut data = Vec::with_capacity(self.w * self.h * 4);
        for y in (0..self.h).rev() {
            for x in 0..self.w {
                let c = self.px[y * self.w + x].clamp(Vec4::ZERO, Vec4::ONE) * 255.0;
                data.extend([c.x as u8, c.y as u8, c.z as u8, c.w as u8]);
            }
        }
        Image::new(
            Extent3d { width: self.w as u32, height: self.h as u32, depth_or_array_layers: 1 },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        )
    }
}

// ---- Shapes.

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn circle(p: Vec2, c: Vec2, r: f32) -> f32 {
    p.distance(c) - r
}

fn ring(p: Vec2, r: f32, half: f32) -> f32 {
    (p.length() - r).abs() - half
}

fn block(p: Vec2, c: Vec2, half: Vec2) -> f32 {
    let q = (p - c).abs() - half;
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0)
}

/// A bar with round ends.
fn bar(p: Vec2, a: Vec2, b: Vec2, r: f32) -> f32 {
    let along = b - a;
    let t = ((p - a).dot(along) / along.length_squared()).clamp(0.0, 1.0);
    p.distance(a + along * t) - r
}

fn poly(p: Vec2, pts: &[Vec2]) -> f32 {
    let mut d = f32::MAX;
    let mut inside = false;
    let mut b = pts[pts.len() - 1];
    for &a in pts {
        d = d.min(bar(p, a, b, 0.0));
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        b = a;
    }
    if inside { -d } else { d }
}

fn star(p: Vec2, c: Vec2, r: f32) -> f32 {
    let pts: [Vec2; 10] = std::array::from_fn(|i| c + Vec2::from_angle(PI / 2.0 + i as f32 * PI / 5.0) * if i % 2 == 0 { r } else { r * 0.42 });
    poly(p, &pts)
}

/// A chevron that points up, its tip at `tip`.
fn chevron(p: Vec2, tip: Vec2, wide: f32, thick: f32) -> f32 {
    let q = v((p.x - tip.x).abs(), p.y - tip.y);
    poly(q, &[v(-0.1, 0.0), v(wide, -wide * 0.55), v(wide, -wide * 0.55 - thick), v(-0.1, -thick)])
}

/// Two branches of leaves that meet at the bottom.
fn laurel(p: Vec2, r: f32) -> f32 {
    let q = v(p.x.abs(), p.y);
    let leaves = (0..6).map(|i| {
        let a = -PI / 2.0 + 0.28 + i as f32 * 0.42;
        let at = Vec2::from_angle(a) * r;
        let turn = Vec2::from_angle(a + PI / 2.0 - if i % 2 == 0 { 0.5 } else { -0.35 });
        bar(q, at - turn * r * 0.12, at + turn * r * 0.16, r * 0.1)
    });
    leaves.fold(f32::MAX, f32::min)
}

fn sword(p: Vec2, angle: f32, long: f32) -> f32 {
    let turn = Vec2::from_angle(angle);
    let q = v(p.dot(turn.perp()), p.dot(turn));
    let blade = poly(q, &[v(-1.9, -long * 0.45), v(1.9, -long * 0.45), v(1.9, long * 0.75), v(0.0, long), v(-1.9, long * 0.75)]);
    blade.min(block(q, v(0.0, -long * 0.48), v(5.6, 1.3))).min(bar(q, v(0.0, -long * 0.5), v(0.0, -long * 0.85), 1.3)).min(circle(q, v(0.0, -long * 0.92), 2.2))
}

fn bullet(p: Vec2, c: Vec2) -> f32 {
    let q = p - c;
    poly(q, &[v(-3.0, -11.0), v(3.0, -11.0), v(3.0, 3.0), v(2.2, 7.5), v(0.0, 12.0), v(-2.2, 7.5), v(-3.0, 3.0)]).max(1.0 - (q.y + 7.0).abs()).max(0.7 - (q.y - 2.0).abs())
}

/// What is stamped on each medal, around the middle of its disc.
fn emblem(medal: Medal, p: Vec2) -> f32 {
    match medal {
        Medal::Lifesaver => block(p, Vec2::ZERO, v(5.0, 15.0)).min(block(p, Vec2::ZERO, v(15.0, 5.0))),
        Medal::GuardianAngel => {
            let cross = block(p, Vec2::ZERO, v(2.8, 10.0)).min(block(p, v(0.0, 2.0), v(6.5, 2.8)));
            let q = v(p.x.abs(), p.y);
            let wings = (0..4).map(|i| {
                let i = i as f32;
                bar(q, v(9.5, 6.0 - 4.2 * i), v(20.0 - 2.6 * i, 10.0 - 5.6 * i), 1.7)
            });
            wings.fold(cross, f32::min)
        }
        Medal::FirstFlag => bar(p, v(-8.0, -15.0), v(-8.0, 16.0), 1.4).min(poly(p, &[v(-6.6, 15.0), v(13.0, 9.5), v(-6.6, 1.5)])),
        Medal::FlagBearer => {
            let flags = [v(-1.0, 13.5), v(3.0, 4.0), v(-1.0, -5.5)].map(|a| poly(p, &[v(-8.6, a.y + 3.4), v(a.x + 13.0, a.y), v(-8.6, a.y - 3.8)]));
            flags.into_iter().fold(bar(p, v(-10.0, -16.0), v(-10.0, 17.0), 1.4), f32::min)
        }
        Medal::HoldTheLine => {
            let shield = |s: f32| poly(p / s, &[v(-13.0, 13.0), v(0.0, 16.5), v(13.0, 13.0), v(12.0, -3.0), v(0.0, -17.0), v(-12.0, -3.0)]) * s;
            shield(1.0).max(-shield(0.78)).min(chevron(p, v(0.0, 8.0), 7.5, 4.0)).min(chevron(p, v(0.0, 0.5), 7.5, 4.0))
        }
        Medal::Suppressor => bullet(p, v(-9.0, -2.0)).min(bullet(p, v(0.0, 2.0))).min(bullet(p, v(9.0, -2.0))),
        Medal::SquadLeader => {
            let man = |c: Vec2, s: f32| circle(p, c + v(0.0, 4.6 * s), 3.3 * s).min(poly((p - c) / s, &[v(-5.0, -7.0), v(5.0, -7.0), v(3.8, 0.2), v(-3.8, 0.2)]) * s);
            man(v(0.0, 1.5), 1.35).min(man(v(-11.5, -4.0), 0.95)).min(man(v(11.5, -4.0), 0.95)).min(star(p, v(0.0, 16.5), 4.0))
        }
        Medal::Victory => laurel(p, 17.0).min(star(p, v(0.0, 1.0), 10.5)),
        Medal::Marksman => {
            let q = v(p.x.abs(), p.y.abs());
            ring(p, 11.0, 1.5).min(bar(q, v(7.0, 0.0), v(17.0, 0.0), 1.2)).min(bar(q, v(0.0, 7.0), v(0.0, 17.0), 1.2)).min(circle(p, Vec2::ZERO, 2.6))
        }
        Medal::Longshot => {
            let line = bar(p, v(-17.0, -8.0), v(6.0, 4.4), 1.2);
            let head = poly(p, &[v(5.0, 9.0), v(12.0, 7.6), v(8.8, 1.2)]);
            let tail = [0.0, 3.6].map(|o| bar(p, v(-16.0 + o, -8.0 + o * 0.54), v(-19.0 + o, -3.0 + o * 0.54), 1.0));
            line.min(head).min(tail[0]).min(tail[1]).min(ring(p - v(13.0, 8.5), 6.0, 1.0))
        }
        Medal::DoubleKill => sword(p, PI / 2.0 - 0.7, 18.0).min(sword(p, PI / 2.0 + 0.7, 18.0)),
        Medal::TripleKill => sword(p, PI / 2.0 - 0.85, 17.0).min(sword(p, PI / 2.0 + 0.85, 17.0)).min(sword(p, PI / 2.0, 19.0)),
        Medal::Unstoppable => poly(p, &[v(4.0, 18.0), v(-10.0, -2.0), v(-1.5, -0.5), v(-5.0, -18.0), v(10.0, 4.0), v(1.5, 2.5)]),
        Medal::Avenger => {
            let q = v(p.x.abs(), p.y);
            let wing = poly(q, &[v(3.0, -5.5), v(19.0, 6.0), v(13.5, -2.5), v(15.0, -3.5), v(9.5, -7.0), v(10.0, -8.5), v(3.0, -9.5)]);
            sword(p, -PI / 2.0, 19.0).min(wing)
        }
        Medal::Survivor => {
            let q = v(p.x.abs(), p.y);
            let heart = circle(q, v(5.4, 4.0), 6.2).min(poly(p, &[v(-10.6, 0.8), v(0.0, -12.5), v(10.6, 0.8), v(0.0, 8.0)]));
            let beat = poly(p, &[v(-12.0, 0.2), v(-4.5, 0.2), v(-1.8, 6.0), v(1.6, -5.5), v(3.6, 0.2), v(12.0, 0.2), v(12.0, -1.8), v(4.8, -1.8), v(1.8, -10.5), v(-1.8, 1.5), v(-3.4, -1.8), v(-12.0, -1.8)]);
            heart.max(-beat).min(laurel(p, 18.0).max(p.y + 4.0))
        }
    }
}

/// The ground and the stripe of the ribbon.
fn ribbon(medal: Medal) -> (Vec3, Vec3) {
    let c = |r: f32, g: f32, b: f32| Vec3::new(r, g, b);
    match medal {
        Medal::Lifesaver => (c(0.90, 0.89, 0.85), c(0.76, 0.14, 0.13)),
        Medal::GuardianAngel => (c(0.42, 0.62, 0.82), c(0.94, 0.93, 0.88)),
        Medal::FirstFlag => (c(0.17, 0.38, 0.27), c(0.93, 0.74, 0.36)),
        Medal::FlagBearer => (c(0.17, 0.38, 0.27), c(0.92, 0.91, 0.86)),
        Medal::HoldTheLine => (c(0.18, 0.27, 0.46), c(0.80, 0.68, 0.40)),
        Medal::Suppressor => (c(0.35, 0.36, 0.28), c(0.80, 0.48, 0.17)),
        Medal::SquadLeader => (c(0.15, 0.24, 0.44), c(0.90, 0.90, 0.86)),
        Medal::Victory => (c(0.62, 0.11, 0.14), c(0.95, 0.77, 0.36)),
        Medal::Marksman => (c(0.13, 0.32, 0.30), c(0.72, 0.18, 0.14)),
        Medal::Longshot => (c(0.28, 0.46, 0.58), c(0.14, 0.18, 0.24)),
        Medal::DoubleKill => (c(0.60, 0.14, 0.12), c(0.12, 0.11, 0.12)),
        Medal::TripleKill => (c(0.12, 0.11, 0.12), c(0.72, 0.16, 0.13)),
        Medal::Unstoppable => (c(0.84, 0.50, 0.13), c(0.13, 0.11, 0.11)),
        Medal::Avenger => (c(0.34, 0.17, 0.38), c(0.85, 0.82, 0.76)),
        Medal::Survivor => (c(0.47, 0.13, 0.20), c(0.62, 0.66, 0.42)),
    }
}

fn medal(medal: Medal) -> Image {
    let metal = match medal.xp() {
        300.. => GOLD,
        200.. => SILVER,
        _ => BRONZE,
    };
    let (ground, stripe) = ribbon(medal);
    let mut c = Canvas::new(MEDAL.0, MEDAL.1);
    let cloth = |p: Vec2| poly(p, &[v(24.0, 126.0), v(72.0, 126.0), v(72.0, 96.0), v(48.0, 80.0), v(24.0, 96.0)]);
    c.fill(|p| cloth(p) - 1.0, |_| ground * 0.3);
    c.fill(cloth, |p| {
        let x = (p.x - 48.0).abs();
        let color = if (5.0..11.0).contains(&x) || x > 20.5 { stripe } else { ground };
        // The weave, and a fold that catches light.
        color * (0.86 + 0.08 * (p.y * 2.2).sin() + 0.18 * (1.0 - ((p.x - 40.0) / 14.0).powi(2)).max(0.0))
    });
    c.emboss(&|p| ring(p - v(48.0, 82.0), 5.5, 1.6), metal);
    let at = |p: Vec2| p - DISC;
    c.fill(|p| at(p).length() - 41.0, |_| metal * 0.16);
    // The rim is a round moulding with small beads on it.
    c.fill(|p| at(p).length() - 39.8, |p| {
        let q = at(p);
        let across = (q.length() - 36.0) / 4.0;
        let bead = 0.10 * (q.to_angle() * 44.0).sin();
        metal * (0.80 + bead + 0.55 * across.clamp(-1.0, 1.0) * q.normalize_or_zero().dot(LIGHT))
    });
    c.fill(|p| at(p).length() - 32.0, |p| {
        let q = at(p) / 32.0;
        // The field is hollow, so it is bright on the side away from the light. Fine rays run out from the middle.
        let rays = 0.05 * (q.to_angle() / TAU * 72.0 * PI).sin() * q.length();
        metal * (0.44 - 0.20 * q.dot(LIGHT) + rays)
    });
    c.emboss(&|p| emblem(medal, at(p) / 1.16) * 1.16, metal);
    c.image()
}

/// Chevrons for the men, bars and stars for the officers.
fn badge(grade: usize) -> Image {
    let sign = move |p: Vec2| -> f32 {
        let chevrons = |n: usize, top: f32| (0..n).map(|i| chevron(p, v(0.0, top - 11.0 * i as f32), 21.0, 6.4)).fold(f32::MAX, f32::min);
        let stars = |n: usize, r: f32| (0..n).map(|i| star(p, v((i as f32 - (n as f32 - 1.0) / 2.0) * 2.05 * r, 0.0), r)).fold(f32::MAX, f32::min);
        match grade {
            0 => block(p, Vec2::ZERO, v(17.0, 3.2)),
            1 => chevrons(1, 9.0),
            2 => chevrons(2, 14.0),
            3 => chevrons(3, 20.0),
            4 => chevrons(3, 25.0).min(block(p, v(0.0, -23.5), v(17.0, 2.6))),
            5 => chevrons(3, 27.0).min(star(p, v(0.0, -22.0), 9.0)),
            6 => block(p, Vec2::ZERO, v(5.0, 18.0)),
            7 => block(v(p.x.abs(), p.y), v(9.5, 0.0), v(4.6, 18.0)),
            8 => star(p, Vec2::ZERO, 20.0),
            9 => stars(2, 14.0),
            10 => star(p, v(0.0, 12.0), 13.0).min(star(v(p.x.abs(), p.y), v(14.0, -10.0), 13.0)),
            _ => laurel(p, 27.0).min(star(p, v(0.0, 2.0), 16.0)),
        }
    };
    let metal = match grade {
        0..3 => BRONZE,
        3..6 => SILVER,
        _ => GOLD,
    };
    let at = |p: Vec2| p - BADGE as f32 / 2.0;
    let plate = |p: Vec2| poly(at(p), &[v(-36.0, 36.0), v(36.0, 36.0), v(36.0, -20.0), v(0.0, -42.0), v(-36.0, -20.0)]) - 4.0;
    let mut c = Canvas::new(BADGE, BADGE);
    c.fill(plate, |p| metal * (0.62 + 0.3 * at(p).normalize_or_zero().dot(LIGHT)));
    // Dark cloth with a fine weave.
    c.fill(|p| plate(p) + 2.4, |p| Vec3::new(0.085, 0.10, 0.115) * (1.0 + 0.12 * ((p.x + p.y) * 2.1).sin() + 0.35 * (at(p).y / 40.0)));
    c.emboss(&|p| sign(at(p) + v(0.0, -1.0)), metal);
    c.image()
}
