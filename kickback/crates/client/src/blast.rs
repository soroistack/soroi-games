//! What a blast looks like: a hard flash, fire that burns out inside dirty smoke, dust that runs along the ground
//! and a few pieces that trail smoke. The weapon sets how much of each, the ground sets the colour.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use kickback_sim::{Boom, Map, map::Material};

use crate::{
    fx::{Bit, Fx, Glow, GlowKind, Lit, MAX_CHIPS, MAX_SCORCHES, Puff, Scorch, debris, push, rand, soil},
    smoke::{Look, Shape, SmokeBatch},
};

/// A piece that flies off with a plume of smoke behind it.
pub(crate) struct Trail {
    points: Vec<Vec2>,
    vel: Vec2,
    /// Seconds it still flies.
    fly: f32,
    /// Seconds since it left.
    age: f32,
    width: f32,
    color: Vec4,
    hot: f32,
}

const TRAIL_LIFE: f32 = 0.9;
const TRAIL_POINTS: usize = 22;

/// How big it is next to a hand grenade.
pub(crate) fn size(kind: Boom) -> f32 {
    match kind {
        Boom::Round => 0.72,
        Boom::Frag => 1.0,
        Boom::Rocket => 1.1,
        Boom::Mine => 1.3,
    }
}

/// Lobes of fire, lumps of soot, dust banks to each side, trails and embers.
fn recipe(kind: Boom) -> [usize; 5] {
    match kind {
        Boom::Round => [4, 5, 3, 2, 14],
        Boom::Frag => [5, 7, 4, 4, 24],
        Boom::Rocket => [9, 7, 4, 3, 40],
        Boom::Mine => [6, 10, 6, 5, 26],
    }
}

pub(crate) fn burst(fx: &mut Fx, map: &Map, water: &[f32], pos: Vec2, kind: Boom) {
    if let Some(level) = kickback_sim::water::water_at(map, water, pos.x).filter(|&l| pos.y < l + 14.0 && l - map.ground_height(pos.x) > 14.0) {
        drench(fx, Vec2::new(pos.x, level), kind);
        return;
    }
    let k = size(kind);
    let [lobes, lumps, banks, trails, embers] = recipe(kind);
    let floor = map.raycast(pos + Vec2::Y * 12.0, pos - Vec2::Y * 75.0 * k);
    let wet = kickback_sim::water::water_at(map, water, pos.x).filter(|&l| pos.y < l + 14.0);
    let wall = [Vec2::X, -Vec2::X].into_iter().find_map(|d| map.raycast(pos, pos + d * 34.0));
    let near = floor.or(wall);
    let material = near.map(|h| map.material_at(h.point - h.normal * 3.0));
    let (sparks, mut ground, mut chip, ..) = debris(material.unwrap_or(Material::Earth));
    if material.is_none_or(|m| m == Material::Earth) {
        ground = soil(map, pos.x);
        chip = ground * 0.8;
    }
    if wet.is_some() {
        ground = Vec4::new(0.34, 0.37, 0.4, 1.0);
    }

    // Under the snow it is earth that flies.
    let earth = ground.lerp(Vec4::new(0.2, 0.15, 0.1, 1.0), ((ground.x - 0.4) * 5.0).clamp(0.0, 0.8));

    let glow = |kind, scale, life| Glow { kind, pos, vel: Vec2::ZERO, dir: Vec2::from_angle(rand(0.0, TAU)), scale, life, max_life: life };
    // The flash sits on the ground, not in it.
    let lift = floor.map_or(0.0, |h| (h.point.y + 26.0 * k - pos.y).max(0.0));
    fx.glows.push(Glow { pos: pos + Vec2::Y * lift, ..glow(GlowKind::Star(1150.0 * k.sqrt()), 118.0 * k, 0.085) });
    if k > 1.2 {
        fx.glows.push(Glow { pos: pos + Vec2::Y * (lift + 60.0 * k), ..glow(GlowKind::Ring, 210.0 * k, 0.2) });
    }
    fx.glows.push(glow(GlowKind::Light(620.0 * k), 1.0, 0.3 + 0.16 * k));

    // Straight up from the floor it is a fan, from a wall it is thrown back.
    let out = near.map_or(Vec2::Y, |h| (h.normal + Vec2::Y * 0.7).normalize());
    let fan = |wide: f32| Vec2::from_angle(rand(-wide, wide)).rotate(out);
    let mut puff = |p: Puff| push(&mut fx.puffs, fx.max_puffs, p);

    // The dirty core: ground and soot thrown up, low and ragged. It clears fast, so nobody hides in it.
    for i in 0..lumps {
        let life = rand(0.9, 1.9) * k.sqrt();
        let dirt = rand(0.0, 0.7);
        let soot = Vec4::splat(rand(0.035, 0.07));
        puff(Puff {
            pos: pos + fan(1.3) * rand(6.0, 34.0) * k,
            vel: fan(1.25) * rand(60.0, 300.0) * k.sqrt(),
            size: rand(22.0, 40.0) * k,
            grow: rand(26.0, 58.0) * k,
            drift: Vec2::new(rand(2.0, 12.0), rand(8.0, 34.0)),
            color: soot.lerp(earth * 0.55, dirt).with_w(rand(0.72, 0.92)),
            life,
            max_life: life,
            stretch: Vec2::new(rand(0.95, 1.35), rand(0.7, 1.0)),
            spin: rand(-1.1, 1.1),
            heat: if i % 3 == 0 { rand(0.35, 0.6) } else { 0.0 },
            cool: 1.6,
            ..default()
        });
    }
    // Fire rolls up in it and is out before the smoke is.
    for i in 0..lobes {
        let long = rand(0.55, 1.2);
        let burn = long * 0.4;
        let heat = rand(0.95, 1.35);
        puff(Puff {
            pos: pos + fan(1.4) * rand(0.0, 26.0) * k,
            vel: fan(1.1) * rand(90.0, 420.0) * k.sqrt(),
            size: rand(17.0, 34.0) * k,
            grow: rand(30.0, 70.0) * k,
            drift: Vec2::new(rand(0.0, 10.0), rand(20.0, 60.0)),
            color: Vec4::new(0.045, 0.04, 0.037, 0.8),
            life: long,
            max_life: long,
            spin: rand(-1.6, 1.6),
            heat,
            cool: heat / (burn * (0.6 + 0.6 * i as f32 / lobes as f32)),
            ..default()
        });
    }
    // Dust runs out along the ground on both sides, no higher than a knee.
    if let Some(hit) = floor.filter(|h| h.normal.y > 0.5) {
        for side in [-1.0, 1.0] {
            for i in 0..banks {
                let ahead = i as f32 / banks as f32;
                let life = rand(0.9, 1.7) * k.sqrt();
                let shade = rand(0.85, 1.2);
                puff(Puff {
                    pos: hit.point + Vec2::new(side * rand(4.0, 26.0) * k, 2.0),
                    vel: Vec2::new(side * (140.0 + 560.0 * ahead) * k.sqrt() * rand(0.85, 1.15), 0.0),
                    size: rand(13.0, 21.0) * k,
                    grow: rand(28.0, 46.0) * k,
                    color: (ground * 0.72 * shade).with_w(rand(0.3, 0.46)),
                    life,
                    max_life: life,
                    shape: Shape::Torn(i as u8),
                    stretch: Vec2::new(side * rand(1.4, 1.9), rand(0.6, 0.85)),
                    angle: 0.0,
                    spin: 0.0,
                    low: true,
                    ..default()
                });
            }
        }
    }
    // What is left drifts off with the wind, thin enough to see through.
    for _ in 0..(3.0 * k).round() as usize {
        let life = rand(3.5, 6.5);
        puff(Puff {
            pos: pos + Vec2::new(rand(-50.0, 50.0), rand(15.0, 70.0)) * k,
            vel: Vec2::new(rand(-20.0, 30.0), rand(15.0, 60.0)),
            size: rand(30.0, 52.0) * k,
            grow: rand(18.0, 34.0) * k,
            drift: Vec2::new(rand(4.0, 10.0), rand(2.0, 9.0)),
            color: (earth * 0.7 + Vec4::splat(0.05)).with_w(rand(0.1, 0.2)),
            life,
            max_life: life,
            stretch: Vec2::new(1.45, 0.75),
            angle: rand(-0.3, 0.3),
            ..default()
        });
    }

    for _ in 0..trails {
        let dir = fan(1.25);
        fx.trails.push(Trail {
            points: vec![pos + dir * rand(18.0, 46.0) * k],
            vel: dir * rand(330.0, 720.0) * k.sqrt(),
            fly: rand(0.25, 0.6),
            age: 0.0,
            width: rand(6.5, 10.5) * k.sqrt(),
            color: (earth * 0.35 + Vec4::splat(0.04)).with_w(rand(0.2, 0.36)),
            hot: rand(0.5, 1.0),
        });
    }
    for _ in 0..embers + (26.0 * sparks * k) as usize {
        let g = Glow { kind: GlowKind::Ember, pos, vel: fan(1.4) * rand(200.0, 900.0) * k.sqrt(), dir: Vec2::X, scale: rand(0.7, 1.5), life: rand(0.35, 1.3), max_life: 1.2 };
        push(&mut fx.glows, fx.max_sparks, g);
    }
    // Clods and stones that rain down after it.
    for _ in 0..(16.0 * k) as usize {
        let s = rand(1.6, 3.4) * k.sqrt();
        let bit = Bit {
            pos,
            vel: fan(1.35) * rand(150.0, 640.0) * k.sqrt(),
            angle: rand(0.0, TAU),
            spin: rand(-30.0, 30.0),
            size: Vec2::new(s, s * rand(0.5, 1.0)),
            color: (chip * rand(0.55, 1.0)).with_w(1.0),
            bounces: 1,
            resting: false,
            life: rand(2.0, 4.0),
            fade: 1.0,
        };
        push(&mut fx.chips, MAX_CHIPS, bit);
    }

    if let Some(hit) = near.filter(|_| wet.is_none()) {
        let along = hit.normal.perp();
        let blobs = (0..11)
            .map(|i| {
                let far = (i as f32 / 5.0 - 1.0) * 58.0 * k + rand(-8.0, 8.0);
                let dark = rand(0.018, 0.05);
                let fade = 1.0 - 0.6 * (far / (66.0 * k)).abs();
                (hit.point + along * far + hit.normal * rand(-5.0, 4.0), Vec2::splat(rand(18.0, 46.0) * k), 0.0, Vec4::new(dark, dark * 0.9, dark * 0.8, rand(0.6, 0.9) * fade))
            })
            .collect();
        push(&mut fx.scorches, MAX_SCORCHES, Scorch { blobs, age: 0.0 });
    }
}

/// A blast in the water: a short glow under it and torn white spray around the column, which `water` throws up.
fn drench(fx: &mut Fx, at: Vec2, kind: Boom) {
    let k = size(kind);
    let glow = |kind, scale, life| Glow { kind, pos: at - Vec2::Y * 6.0, vel: Vec2::ZERO, dir: Vec2::Y, scale, life, max_life: life };
    fx.glows.push(glow(GlowKind::Star(500.0 * k.sqrt()), 60.0 * k, 0.07));
    fx.glows.push(glow(GlowKind::Light(420.0 * k), 1.0, 0.25));
    let white = Vec4::new(0.4, 0.43, 0.45, 1.0);
    // It boils out low over the water to both sides,
    for i in 0..(9.0 * k) as usize {
        let (side, life) = (if i % 2 == 0 { 1.0 } else { -1.0 }, rand(0.9, 1.9) * k.sqrt());
        push(&mut fx.puffs, fx.max_puffs, Puff {
            pos: at + Vec2::new(side * rand(4.0, 30.0) * k, rand(2.0, 12.0)),
            vel: Vec2::new(side * rand(70.0, 260.0), rand(10.0, 90.0)) * k.sqrt(),
            size: rand(14.0, 26.0) * k,
            grow: rand(26.0, 48.0) * k,
            drift: Vec2::new(rand(2.0, 10.0), rand(-16.0, 4.0)),
            color: (white * rand(0.9, 1.15)).with_w(rand(0.13, 0.24)),
            life,
            max_life: life,
            stretch: Vec2::new(side * 1.6, 0.7),
            ..default()
        });
    }
    // and hangs in the air as mist where the column was.
    for _ in 0..(8.0 * k) as usize {
        let (up, life) = (rand(0.1, 1.0), rand(1.4, 3.2) * k.sqrt());
        push(&mut fx.puffs, fx.max_puffs, Puff {
            pos: at + Vec2::new(rand(-18.0, 18.0), 130.0 * up) * k,
            vel: Vec2::new(rand(-40.0, 40.0), rand(40.0, 210.0) * (1.2 - up)) * k.sqrt(),
            size: rand(12.0, 24.0) * k,
            grow: rand(16.0, 34.0) * k,
            drift: Vec2::new(rand(5.0, 16.0), rand(-34.0, -10.0)),
            color: (white * rand(0.85, 1.1)).with_w(rand(0.14, 0.28)),
            life,
            max_life: life,
            stretch: Vec2::new(rand(0.8, 1.1), rand(1.0, 1.5)),
            ..default()
        });
    }
}

/// A bank of dust keeps to the floor, slows down, and stops at a wall.
pub(crate) fn run_low(p: &mut Puff, map: &Map, dt: f32) {
    p.vel *= 1.0 - 3.4 * dt;
    p.size += p.grow * dt;
    p.grow *= 1.0 - 1.6 * dt;
    let next = p.pos.x + p.vel.x * dt;
    let head = Vec2::new(p.pos.x, p.pos.y + 14.0);
    if map.raycast(head, Vec2::new(next + p.vel.x.signum() * 6.0, head.y)).is_some() {
        p.vel.x = 0.0;
        return;
    }
    let Some(hit) = map.raycast(Vec2::new(next, head.y + 6.0), Vec2::new(next, head.y - 46.0)) else {
        // Over an edge.
        p.life = p.life.min(0.35);
        p.pos.x = next;
        return;
    };
    p.pos = Vec2::new(next, hit.point.y);
    let slope = hit.normal.perp().to_angle() - PI;
    let slope = (slope + PI).rem_euclid(TAU) - PI;
    p.angle += (slope.clamp(-0.8, 0.8) - p.angle) * (12.0 * dt).min(1.0);
}

pub(crate) fn step(fx: &mut Fx, map: &Map, dt: f32) {
    for t in &mut fx.trails {
        t.age += dt;
        if t.age > t.fly {
            continue;
        }
        t.vel.y -= 620.0 * dt;
        t.vel *= 1.0 - 1.3 * dt;
        let last = *t.points.last().expect("starts with one");
        let next = last + t.vel * dt;
        if map.raycast(last, next).is_some() {
            t.fly = t.age;
        } else if t.points.len() < 2 || t.points[t.points.len() - 2].distance(last) > 9.0 {
            if t.points.len() < TRAIL_POINTS {
                t.points.push(next);
            } else {
                t.fly = t.age;
            }
        } else {
            *t.points.last_mut().expect("checked") = next;
        }
    }
    fx.trails.retain(|t| t.age < t.fly + TRAIL_LIFE);
}

pub(crate) fn trails(list: &[Trail], air: &Lit, smoke: &mut SmokeBatch) {
    for t in list.iter().filter(|t| t.points.len() > 1) {
        let old = ((t.age - t.fly) / TRAIL_LIFE).max(0.0);
        let n = t.points.len();
        let at = |i: usize| {
            let along = i as f32 / (n - 1) as f32;
            let dir = (t.points[(i + 1).min(n - 1)] - t.points[i.saturating_sub(1)]).normalize_or(Vec2::Y);
            // The start is the oldest and widest, and the air pulls it out of line.
            let wide = t.width * (0.55 + (1.0 - along) * 1.7) * (1.0 + 1.6 * old);
            let pull = (i as f32 * 0.9 + t.hot * 40.0).sin() * (1.0 - along) * 11.0 * (t.age + old);
            (t.points[i] + dir.perp() * pull + Vec2::Y * (1.0 - along) * 12.0 * (t.age + old), dir.perp() * wide, along)
        };
        let (color, light) = air.on(t.points[n / 2], t.color * Vec4::new(1.0, 1.0, 1.0, (1.0 - old).max(0.0)));
        for i in 0..n - 1 {
            let ((a, sa, ua), (b, sb, ub)) = (at(i), at(i + 1));
            let heat = if t.age < t.fly { (t.hot * 1.4 * ((ub - 0.72) / 0.28)).max(0.0) } else { 0.0 };
            let look = Look { shape: Shape::Wisp, worn: 0.05 + 0.3 * old + 0.2 * (1.0 - ua), soft: 0.65, heat, color, light };
            let (ua, ub) = (0.2 + 0.6 * ua, 0.2 + 0.6 * ub);
            smoke.quad([a - sa, b - sb, b + sb, a + sa], [[ua, 0.75], [ub, 0.75], [ub, 0.25], [ua, 0.25]], light, &look);
        }
    }
}
