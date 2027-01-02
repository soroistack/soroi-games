//! Where the parts go that come off a car: through the air, over the road, and to rest on one of their sides. The whole
//! way is worked out when a part comes off, so a replay can jump to any moment of it.

use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;
use tenths_sim::car::HZ;
use tenths_sim::collide::{ball, ray};
use tenths_sim::track::Track;

use crate::car_model::form;
use crate::car_view::HINGES;
use crate::garage::CARS;
use crate::wear::Lost;

/// Sim steps between two places that are kept, and small steps between those.
const EVERY: u32 = 4;
const SMALL: u32 = 2;
/// Seconds until even a part that still slides stays where it is.
const LONG: u32 = 9;
const FALL: f64 = 14.0;
const BOUNCE: f64 = 0.28;
const RUB: f64 = 0.55;

const MIRRORS: [Vec3; CARS] = [Vec3::new(0.86, 0.385, -0.60), Vec3::new(0.50, 0.30, -0.42), Vec3::new(0.95, 0.47, -0.46), Vec3::new(0.80, 0.42, -0.62), Vec3::new(0.56, 0.37, -0.46), Vec3::new(0.93, 0.455, -0.40), Vec3::new(0.94, 0.42, -0.52), Vec3::new(0.78, 0.40, -0.58)];

#[derive(Clone, Copy)]
struct Place {
    /// The middle of the part.
    at: Vec3,
    turn: Quat,
    /// How fast it scrapes along the ground.
    scrape: f32,
}

pub struct Path {
    from: u32,
    /// The middle of the part on the car.
    middle: Vec3,
    /// How far the middle is over the ground when it scrapes.
    low: f32,
    places: Vec<Place>,
}

/// The middle of a part on the car, and half its size.
pub fn block(piece: usize, design: usize) -> (Vec3, Vec3) {
    let form = form(design);
    let along = |a: f32, b: f32| ((a + b) / 2.0, (b - a).abs() / 2.0);
    match (piece, design) {
        (0, 1) => (Vec3::new(0.0, -0.24, -2.02), Vec3::new(0.93, 0.13, 0.42)),
        (0, 4) => (Vec3::new(0.0, -0.22, -1.74), Vec3::new(0.84, 0.13, 0.36)),
        (0, _) => {
            let (z, half) = along(form.nose(), form.cuts.0);
            (Vec3::new(0.0, -0.17, z + 0.04), Vec3::new(0.90, 0.20, half))
        }
        (1, _) => {
            let (z, half) = along(form.cuts.1, form.tail());
            (Vec3::new(0.0, 0.02, z), Vec3::new(0.90, 0.28, half))
        }
        (2, 1) => (Vec3::new(0.0, 0.38, 2.06), Vec3::new(0.66, 0.26, 0.20)),
        (2, _) => (HINGES[design][2] + Vec3::new(0.0, -0.04, 0.08), Vec3::new(0.80, 0.13, 0.16)),
        _ => (MIRRORS[design] * Vec3::new(if piece == 3 { -1.0 } else { 1.0 }, 1.0, 1.0) - Vec3::Y * 0.02, Vec3::new(0.09, 0.07, 0.08)),
    }
}

/// The road or the land under a place, up to this far below: a point on it and which way is up there.
pub fn ground(track: &Track, at: DVec3, deep: f64) -> Option<(DVec3, DVec3)> {
    let from = at + DVec3::Y * 0.6;
    let tris = track.collider.near(from - DVec3::new(0.5, deep + 0.6, 0.5), from + DVec3::splat(0.5));
    let road = ray(&tris, from, DVec3::NEG_Y, deep + 0.6).map(|hit| (from - DVec3::Y * hit.dist, hit.n));
    let high = track.ground.high(at.x, at.z);
    // In a tunnel the land is overhead.
    let land = high < from.y && high > at.y - deep && road.is_none_or(|(p, _)| p.y < high);
    if land { Some((DVec3::new(at.x, high, at.z), track.ground.normal(at.x, at.z))) } else { road }
}

pub fn path(lost: &Lost, piece: usize, design: usize, track: &Track) -> Path {
    let (middle, half) = block(piece, design);
    let mut dice = fastrand::Rng::with_seed(lost.tick as u64 * 8 + piece as u64);
    let mut luck = |from: f64, to: f64| from + (to - from) * dice.f64();
    let half = half.as_dvec3();
    let mut turn = lost.rot.as_dquat();
    let mut at = lost.pos.as_dvec3() + turn * middle.as_dvec3();

    // It goes on where the car was going, up and to the side that was not hit, so the car does not drive over it.
    let side: f64 = if piece == 3 || (piece < 3 && lost.at.x > 0.0) { -1.0 } else { 1.0 };
    let kick = DVec3::new(side * luck(1.5, 4.0), luck(3.5, 6.0), if piece == 0 { -luck(1.0, 4.0) } else { luck(1.0, 3.5) });
    let mut vel = lost.vel.as_dvec3() * luck(0.72, 0.92) + turn * kick;
    let mut spin = turn * DVec3::new(luck(-7.0, 7.0), luck(-5.0, 5.0), side * luck(-6.0, 1.0));
    // As heavy to turn on every axis. For the eye that is enough.
    let lazy = 0.22 * half.length_squared().max(0.03);
    let corners: [DVec3; 8] = std::array::from_fn(|i| {
        let sign = |bit: usize| if i >> bit & 1 == 1 { 1.0 } else { -1.0 };
        half * DVec3::new(sign(0), sign(1), sign(2))
    });

    let count = LONG * HZ / EVERY;
    let mut places = Vec::with_capacity(count as usize + 1);
    places.push(Place { at: at.as_vec3(), turn: turn.as_quat(), scrape: 0.0 });
    let dt = EVERY as f64 / SMALL as f64 / HZ as f64;
    let mut calm = 0;
    for _ in 0..count {
        let mut scrape = 0.0f64;
        for _ in 0..SMALL {
            vel.y -= FALL * dt;
            at += vel * dt;
            turn = (DQuat::from_scaled_axis(spin * dt) * turn).normalize();
            spin *= 1.0 - 0.5 * dt;
            let round = half.length();
            // Walls along the road throw it back.
            let reach = half.min_element() + 0.15;
            let tris = track.collider.near(at - DVec3::splat(reach), at + DVec3::splat(reach));
            if let Some(wall) = ball(&tris, at, reach).filter(|w| w.n.y.abs() < 0.5) {
                at += wall.n * wall.dist;
                let into = vel.dot(wall.n);
                if into < 0.0 {
                    vel -= wall.n * into * (1.0 + BOUNCE);
                    spin += wall.n.cross(vel) * 0.2;
                }
            }
            let Some((floor, up)) = ground(track, at, round + 0.5) else { continue };
            let arms = corners.map(|c| turn * c);
            let below = |arm: DVec3, at: DVec3| (floor - at - arm).dot(up);
            let mut touching = 0;
            for arm in arms {
                if below(arm, at) < -0.004 {
                    continue;
                }
                touching += 1;
                let there = vel + spin.cross(arm);
                let into = there.dot(up);
                if into >= 0.0 {
                    continue;
                }
                let lever = arm.cross(up);
                let bounce = if into < -1.2 { BOUNCE } else { 0.0 };
                let hold = -(1.0 + bounce) * into / (1.0 + lever.length_squared() / lazy);
                let slide = there - up * into;
                let fast = slide.length();
                let mut push = up * hold;
                if fast > 1e-4 {
                    let along = slide / fast;
                    let stop = fast / (1.0 + arm.cross(along).length_squared() / lazy);
                    push -= along * stop.min(hold * RUB);
                    scrape = scrape.max(fast);
                }
                vel += push;
                spin += arm.cross(push) / lazy;
            }
            // Never in the road, also not for a moment.
            let deepest = arms.iter().map(|arm| below(*arm, at)).fold(0.0, f64::max);
            at += up * deepest;
            if touching > 0 {
                spin *= 1.0 - 2.5 * dt;
            }
            calm = if touching > 2 && vel.length() < 0.25 && spin.length() < 0.5 { calm + 1 } else { 0 };
        }
        places.push(Place { at: at.as_vec3(), turn: turn.as_quat(), scrape: scrape as f32 });
        if calm > 24 || !at.is_finite() {
            break;
        }
    }
    if places.last().is_some_and(|p| !p.at.is_finite()) {
        places.pop();
    }
    Path { from: lost.tick, middle, low: half.min_element() as f32, places }
}

impl Path {
    fn place(&self, tick: f32) -> Place {
        let t = ((tick - self.from as f32) / EVERY as f32).clamp(0.0, (self.places.len() - 1) as f32);
        let (a, b) = (self.places[t as usize], self.places[(t as usize + 1).min(self.places.len() - 1)]);
        Place { at: a.at.lerp(b.at, t.fract()), turn: a.turn.slerp(b.turn, t.fract()), scrape: if t.fract() < 0.5 { a.scrape } else { b.scrape } }
    }

    /// Where the car would stand if the part was still on it.
    pub fn at(&self, tick: f32) -> Transform {
        let place = self.place(tick);
        Transform::from_translation(place.at - place.turn * self.middle).with_rotation(place.turn)
    }

    /// Where it scrapes along the ground, when it is fast enough for sparks.
    pub fn scrapes(&self, tick: f32) -> Option<Vec3> {
        let end = self.from + self.places.len() as u32 * EVERY;
        let place = self.place(tick);
        (tick < end as f32 && place.scrape > 5.0).then(|| place.at - Vec3::Y * self.low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every part of every car comes to rest on the road, and starts exactly where it was on the car.
    #[test]
    fn parts_come_to_rest_on_the_road() {
        let track = tenths_sim::tracks::build(1);
        let start = &track.start;
        let rot = Quat::from_rotation_arc(Vec3::NEG_Z, start.fwd.as_vec3());
        let lost = Lost { tick: 100, pos: start.pos.as_vec3() + Vec3::Y * 0.5, rot, vel: start.fwd.as_vec3() * 30.0, at: Vec3::new(0.7, 0.0, -2.0) };
        for design in 0..CARS {
            for piece in 0..5 {
                let path = path(&lost, piece, design, &track);
                assert!(path.at(100.0).translation.distance(lost.pos) < 1e-3);
                let end = path.places.last().unwrap().at.as_dvec3();
                let (floor, up) = ground(&track, end, 3.0).expect("something under it");
                let over = (end - floor).dot(up);
                assert!((0.0..1.0).contains(&over), "car {design} part {piece} is {over} over the road");
            }
        }
    }
}
