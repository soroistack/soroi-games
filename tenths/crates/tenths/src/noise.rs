//! Smooth random numbers in two and three dimensions. With `wrap` above zero the pattern repeats after that many cells.

use bevy::math::{IVec3, Vec2, Vec3};

fn hash(p: IVec3) -> u32 {
    let mut h = (p.x as u32).wrapping_mul(0x8da6_b343)
        ^ (p.y as u32).wrapping_mul(0xd816_3841)
        ^ (p.z as u32).wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_215.0
}

fn wrapped(p: IVec3, wrap: i32) -> IVec3 {
    if wrap > 0 { p.rem_euclid(IVec3::splat(wrap)) } else { p }
}

/// 0 to 1, around 0.5.
pub fn noise(p: Vec3, wrap: i32) -> f32 {
    let base = p.floor();
    let f = p - base;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let base = base.as_ivec3();
    let mut sum = 0.0;
    for corner in 0..8 {
        let step = IVec3::new(corner & 1, corner >> 1 & 1, corner >> 2);
        let h = hash(wrapped(base + step, wrap));
        // One of sixteen directions, so the pattern has no grid in it.
        let a = (h & 15) as f32 * 0.392_699;
        let y = unit(h) * 2.0 - 1.0;
        let flat = (1.0 - y * y).sqrt();
        let d = f - step.as_vec3();
        let pull = d.dot(Vec3::new(a.cos() * flat, y, a.sin() * flat));
        let s = step.as_vec3();
        let w = (1.0 - s + (s * 2.0 - 1.0) * u).element_product();
        sum += pull * w;
    }
    (0.5 + sum * 0.85).clamp(0.0, 1.0)
}

pub fn fbm(mut p: Vec3, octaves: u32, mut wrap: i32) -> f32 {
    let (mut sum, mut size, mut total) = (0.0, 0.5, 0.0);
    for _ in 0..octaves {
        sum += noise(p, wrap) * size;
        total += size;
        size *= 0.5;
        p *= 2.0;
        wrap *= 2;
    }
    sum / total
}

pub fn fbm2(p: Vec2, octaves: u32) -> f32 {
    fbm(Vec3::new(p.x, 0.37, p.y), octaves, 0)
}

/// Distance to the nearest and the second nearest of scattered points, about 0 to 1.
pub fn cells(p: Vec3, wrap: i32, flat: bool) -> (f32, f32) {
    let base = p.floor();
    let f = p - base;
    let base = base.as_ivec3();
    let (mut first, mut second) = (9.0f32, 9.0f32);
    let high = if flat { 0..1 } else { -1..2 };
    for y in high {
        for x in -1..2 {
            for z in -1..2 {
                let step = IVec3::new(x, y, z);
                let h = hash(wrapped(base + step, wrap));
                let point = Vec3::new(
                    unit(h),
                    if flat { f.y } else { unit(h.wrapping_mul(0x9e37_79b1)) },
                    unit(h.wrapping_mul(0x85eb_ca77)),
                );
                let d = (step.as_vec3() + point - f).length_squared();
                if d < first {
                    second = first;
                    first = d;
                } else if d < second {
                    second = d;
                }
            }
        }
    }
    (first.sqrt(), second.sqrt())
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Splits rows of work over the processor's cores.
pub fn rows<T: Send>(data: &mut [T], width: usize, work: impl Fn(usize, &mut [T]) + Sync) {
    let threads = crate::threads::available_parallelism().map_or(4, |n| n.get().clamp(2, 8));
    let next = std::sync::Mutex::new(data.chunks_mut(width).enumerate());
    crate::threads::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let Some((y, row)) = next.lock().unwrap().next() else { break };
                    work(y, row);
                }
            });
        }
    });
}
