//! What guns do to the air, the ground and the things they hit: smoke at the barrel, earth that spurts, sand that runs.

use bevy::prelude::*;
use kickback_sim::{Map, WeaponKind, map::Material};

use crate::{
    fx::{Bit, Fx, Glow, GlowKind, MAX_CHIPS, Puff, push, rand, soil},
    smoke::Shape,
};

const SAND: Vec4 = Vec4::new(0.46, 0.38, 0.26, 1.0);
const CANVAS: Vec4 = Vec4::new(0.27, 0.23, 0.15, 1.0);
const SPLINTER: Vec4 = Vec4::new(0.5, 0.37, 0.21, 1.0);

fn chip(fx: &mut Fx, pos: Vec2, vel: Vec2, size: Vec2, color: Vec4) {
    push(&mut fx.chips, MAX_CHIPS, Bit {
        pos,
        vel,
        angle: rand(0.0, 6.28),
        spin: rand(-24.0, 24.0),
        size,
        color: (color * rand(0.7, 1.1)).with_w(1.0),
        bounces: 1,
        resting: false,
        life: rand(0.8, 2.0),
        fade: 1.0,
    });
}

fn puff(fx: &mut Fx, p: Puff) {
    let cap = fx.max_puffs;
    push(&mut fx.puffs, cap, p);
}

/// Smoke at the barrel. It thins out fast and climbs out of the line of fire, so the man you aim at stays visible.
pub(crate) fn breath(fx: &mut Fx, map: &Map, muzzle: Vec2, dir: Vec2, weapon: WeaponKind) {
    let (wisps, big, blow) = match weapon {
        WeaponKind::Shotgun | WeaponKind::SawnOff => (4, 1.3, 0.8),
        WeaponKind::Sniper => (3, 1.2, 1.0),
        WeaponKind::Revolver => (2, 1.0, 0.2),
        WeaponKind::Rifle | WeaponKind::Ak | WeaponKind::Aug | WeaponKind::Dmr | WeaponKind::Lmg => (1, 1.0, 0.35),
        // 33 shots a second would fill the puff budget.
        WeaponKind::Minigun => ((fastrand::f32() < 0.3) as usize, 1.0, 0.05),
        _ => (1, 0.85, 0.0),
    };
    for _ in 0..wisps {
        let life = rand(0.6, 1.25);
        puff(fx, Puff {
            pos: muzzle + dir * rand(4.0, 12.0),
            vel: dir * rand(50.0, 150.0) + Vec2::new(rand(-8.0, 8.0), rand(14.0, 34.0)),
            size: rand(6.0, 10.0) * big,
            grow: rand(20.0, 32.0) * big,
            drift: Vec2::new(0.0, 34.0),
            color: Vec4::new(0.42, 0.41, 0.4, rand(0.11, 0.18)),
            life,
            max_life: life,
            shape: if fastrand::f32() < 0.7 { Shape::Wisp } else { Shape::Torn(fastrand::u8(..4)) },
            stretch: Vec2::new(1.5, if fastrand::bool() { 0.62 } else { -0.62 }),
            angle: dir.to_angle() + rand(-0.25, 0.25),
            ..default()
        });
    }
    // The brake of a heavy barrel throws its gas to both sides.
    if weapon == WeaponKind::Sniper {
        for side in [-1.9, 1.9] {
            let life = rand(0.3, 0.5);
            let out = Vec2::from_angle(side).rotate(dir);
            puff(fx, Puff { pos: muzzle + out * 4.0, vel: out * rand(150.0, 230.0), size: 5.0, grow: 42.0, color: Vec4::new(0.45, 0.44, 0.42, 0.22), life, max_life: life, ..default() });
        }
    }
    // A shot low over the ground blows the dust off it.
    if fastrand::f32() < blow
        && let Some(hit) = map.raycast(muzzle, muzzle - Vec2::Y * 30.0).filter(|h| h.normal.y > 0.5)
        && map.material_at(hit.point - hit.normal * 3.0) == Material::Earth
    {
        let dust = soil(map, hit.point.x);
        for side in [-1.0, 1.0] {
            let life = rand(0.5, 0.9);
            puff(fx, Puff {
                pos: hit.point + Vec2::new(side * rand(2.0, 9.0), 3.0),
                vel: Vec2::new(side * rand(50.0, 120.0) + dir.x * 40.0, rand(6.0, 22.0)),
                size: rand(6.0, 10.0),
                grow: rand(22.0, 34.0),
                drift: Vec2::new(0.0, 4.0),
                color: (dust * 1.2).with_w(0.12 + 0.2 * blow),
                life,
                max_life: life,
                stretch: Vec2::new(1.5, 0.7),
                angle: 0.0,
                ..default()
            });
        }
    }
}

/// A sandbag swallows the bullet: a short jet of sand, shreds of canvas, and grains that run out of the hole.
pub(crate) fn bag_hit(fx: &mut Fx, pos: Vec2, normal: Vec2, power: f32) {
    for i in 0..(4.0 * power).ceil() as usize {
        let fast = i % 2 == 0;
        let life = if fast { rand(0.25, 0.5) } else { rand(0.7, 1.2) };
        puff(fx, Puff {
            pos: pos + normal * rand(1.0, 5.0),
            vel: Vec2::from_angle(rand(-0.45, 0.45)).rotate(normal) * if fast { rand(130.0, 270.0) } else { rand(20.0, 60.0) },
            size: rand(5.0, 9.0),
            grow: if fast { rand(44.0, 70.0) } else { rand(20.0, 32.0) },
            drift: Vec2::new(0.0, if fast { -90.0 } else { 3.0 }),
            color: (SAND * rand(0.8, 1.05)).with_w(if fast { rand(0.42, 0.58) } else { rand(0.2, 0.32) }),
            life,
            max_life: life,
            ..default()
        });
    }
    for i in 0..(16.0 * power) as usize {
        // Half of the grains fly, the other half only fall.
        let vel = if i % 2 == 0 { Vec2::from_angle(rand(-0.8, 0.8)).rotate(normal) * rand(90.0, 260.0) } else { normal * rand(8.0, 40.0) + Vec2::Y * rand(-30.0, 40.0) };
        chip(fx, pos + normal * 1.5, vel, Vec2::splat(rand(0.9, 1.7)), SAND);
    }
    for _ in 0..(2.0 * power).round() as usize {
        chip(fx, pos + normal * 2.0, Vec2::from_angle(rand(-1.0, 1.0)).rotate(normal) * rand(80.0, 190.0), Vec2::new(rand(2.4, 4.2), rand(0.8, 1.2)), CANVAS);
    }
}

/// The first sign of an own bullet at a man, before the server has answered: cloth jumps, a little dust on both sides.
pub(crate) fn touch(fx: &mut Fx, pos: Vec2, dir: Vec2) {
    cloth(fx, pos, dir);
    for _ in 0..2 {
        let life = rand(0.2, 0.35);
        puff(fx, Puff { pos, vel: -dir * rand(30.0, 90.0) + Vec2::Y * rand(5.0, 40.0), size: rand(3.0, 4.5), grow: rand(16.0, 26.0), color: Vec4::new(0.46, 0.41, 0.33, 0.42), life, max_life: life, ..default() });
    }
    for _ in 0..2 {
        chip(fx, pos, -dir * rand(40.0, 120.0) + Vec2::Y * rand(20.0, 90.0), Vec2::new(rand(1.6, 2.8), rand(0.7, 1.1)), CANVAS);
    }
}

/// What makes one ground differ from another, on top of the dust that every bullet raises.
pub(crate) fn answer(fx: &mut Fx, material: Material, pos: Vec2, normal: Vec2, dust: Vec4, power: f32) {
    match material {
        // Earth jumps up in a thin column and falls back.
        Material::Earth if normal.y > 0.35 => {
            for _ in 0..(3.0 * power).ceil() as usize {
                let life = rand(0.26, 0.42);
                puff(fx, Puff {
                    pos: pos + Vec2::new(rand(-2.0, 2.0), 4.0),
                    vel: Vec2::new(rand(-18.0, 18.0), rand(120.0, 230.0) * power.sqrt()),
                    size: rand(4.0, 6.5),
                    grow: rand(10.0, 18.0),
                    drift: Vec2::new(0.0, -380.0),
                    color: (dust * rand(0.6, 0.8)).with_w(rand(0.5, 0.7)),
                    life,
                    max_life: life,
                    stretch: Vec2::new(0.6, 1.6),
                    angle: rand(-0.15, 0.15),
                    spin: 0.0,
                    ..default()
                });
            }
            for _ in 0..(5.0 * power) as usize {
                let s = rand(2.2, 4.4);
                chip(fx, pos + normal * 2.0, Vec2::new(rand(-90.0, 90.0), rand(210.0, 430.0)), Vec2::new(s, s * rand(0.6, 0.9)), dust * 0.75);
            }
        }
        // Long splinters of clean wood.
        Material::Wood => {
            for _ in 0..(5.0 * power) as usize {
                chip(fx, pos + normal, Vec2::from_angle(rand(-1.1, 1.1)).rotate(normal) * rand(120.0, 340.0), Vec2::new(rand(4.0, 8.5), rand(0.7, 1.1)), SPLINTER);
            }
        }
        // The bullet breaks up and its pieces skid along the plate.
        Material::Metal => {
            let cap = fx.max_sparks;
            for i in 0..(6.0 * power).round() as usize {
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let life = rand(0.15, 0.4);
                push(&mut fx.glows, cap, Glow {
                    kind: GlowKind::Spark,
                    pos: pos + normal,
                    vel: normal.perp() * side * rand(260.0, 620.0) + normal * rand(20.0, 130.0),
                    dir: normal,
                    scale: rand(0.6, 1.0),
                    life,
                    max_life: life,
                });
            }
        }
        _ => {}
    }
}

/// Dust out of a uniform where a bullet goes through. Small, so the man stays visible.
pub(crate) fn cloth(fx: &mut Fx, pos: Vec2, dir: Vec2) {
    for _ in 0..2 {
        let life = rand(0.3, 0.55);
        puff(fx, Puff { pos: pos + dir * 3.0, vel: dir * rand(40.0, 130.0) + Vec2::Y * rand(-10.0, 25.0), size: rand(3.5, 5.5), grow: rand(14.0, 22.0), color: Vec4::new(0.4, 0.36, 0.29, 0.3), life, max_life: life, ..default() });
    }
}
