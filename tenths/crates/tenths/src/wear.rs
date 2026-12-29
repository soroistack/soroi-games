//! What a race does to a car: dust, snow, water, scratches and parts that come loose. Only for the eye. It follows from
//! where the car has been, so a replay shows the same at the same place, also after a jump in time.

use bevy::prelude::*;
use tenths_sim::car::{Car, DT, HZ, WHEELS};
use tenths_sim::ground::Land;
use tenths_sim::track::Surface;

/// The car at the moment something came off it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lost {
    pub tick: u32,
    pub pos: Vec3,
    pub rot: Quat,
    pub vel: Vec3,
    /// Where the knock was, as the car sees it.
    pub at: Vec3,
}

#[derive(Component, Clone, Copy, Default, PartialEq, Debug)]
pub struct Wear {
    pub dirt: f32,
    pub snow: f32,
    pub wet: f32,
    /// How loose the bumpers are, 0 to 1, and on which side they hang.
    pub front: f32,
    pub rear: f32,
    pub sides: Vec2,
    /// How much each mirror took, the left one first.
    pub mirrors: Vec2,
    pub knocks: [Vec4; 8],
    /// How bent each wheel is, as in `WHEELS`.
    pub bent: [f32; 4],
    /// Windscreen, left, right and rear window: cracks up to 0.7, gone from 1.
    pub panes: Vec4,
    /// Head lamps, the left one first.
    pub lamps: Vec2,
    pub broken: [Option<Lost>; 4],
    /// The last hard knocks, the newest first.
    pub scars: [Option<Lost>; 4],
    /// Front and rear bumper, wing, left and right mirror.
    pub lost: [Option<Lost>; 5],
}

/// What the car met since the last look at it.
pub struct Met {
    pub metres: f32,
    pub seconds: f32,
    /// Shares of the wheels on land beside the road and in water.
    pub soft: f32,
    pub water: f32,
    /// The hardest knock, and where, as the car sees it.
    pub hit: f32,
    pub at: Vec3,
    /// The car at that moment. `Lost::at` is not filled in yet.
    car: Lost,
}

impl Met {
    pub fn of(car: &Car, seconds: f32, hit: f32, hit_at: Vec3) -> Met {
        let soft = car.wheels.iter().filter(|w| w.touching && w.soft).count() as f32 / 4.0;
        Met {
            metres: if car.grounded() > 0 { car.vel.length() as f32 * seconds } else { 0.0 },
            seconds,
            soft,
            water: car.on(Surface::Water) as f32,
            hit,
            at: car.rot.as_quat().inverse() * (hit_at - car.pos.as_vec3()),
            car: Lost { tick: car.tick, pos: car.pos.as_vec3(), rot: car.rot.as_quat(), vel: car.vel.as_vec3(), at: Vec3::ZERO },
        }
    }
}

impl Wear {
    pub fn new() -> Wear {
        Wear { dirt: 0.04, ..default() }
    }

    pub fn meet(&mut self, met: &Met, land: Land, rain: f32) {
        let gain = |have: f32, most: f32, over: f32| (have + met.metres / over * (1.0 + met.soft * 7.0)).min(most.max(have));
        let snowy = land == Land::Winter;
        let dry = match land {
            Land::City | Land::Port | Land::Metro => 6500.0,
            Land::Canyon | Land::Volcano | Land::Timber | Land::Gorge => 2600.0,
            _ => 4200.0,
        };
        if snowy {
            self.snow = gain(self.snow, 0.55, 1900.0);
        }
        // Never so much that you do not see your own paint.
        self.dirt = gain(self.dirt, if snowy { 0.35 } else { 0.60 }, if snowy { 9000.0 } else { dry });
        // A ford washes it all off.
        let washed = (-(met.water * 4.5 + (rain - 0.3).max(0.0) * 0.10) * met.seconds).exp();
        self.dirt *= washed;
        self.snow *= washed;
        self.wet = (self.wet * (-met.seconds * 0.12).exp()).max(rain).max(if met.water > 0.2 { 1.0 } else { 0.0 });

        self.knock(met.hit, met.at, Some(met.car));
    }

    /// Damage of about this size, for pictures: 1 is a wreck. Nothing has come off.
    pub fn wrecked(k: f32) -> Wear {
        let mut wear = Wear { dirt: 0.3 * k, ..default() };
        for (hit, at) in [
            (16.0, Vec3::new(0.75, 0.0, -2.0)),
            (12.0, Vec3::new(-0.95, 0.15, 0.1)),
            (9.0, Vec3::new(-0.7, 0.1, 2.0)),
            (10.0, Vec3::new(0.9, 0.1, -1.1)),
            (7.0, Vec3::new(0.3, 0.7, -0.4)),
        ] {
            wear.knock(1.6 + hit * k, at, None);
        }
        wear
    }

    /// How battered the whole car is.
    pub fn hurt(&self) -> f32 {
        (self.knocks.iter().map(|k| k.w).sum::<f32>() / 4.0).min(1.0)
    }

    fn knock(&mut self, hit: f32, at: Vec3, car: Option<Lost>) {
        let hard = ((hit - 1.6) / 13.0).clamp(0.0, 1.0);
        if hard <= 0.0 {
            return;
        }
        let at = at.clamp(Vec3::new(-1.0, -0.35, -2.2), Vec3::new(1.0, 0.8, 2.1));
        let near = self.knocks.iter().position(|k| k.w > 0.0 && k.truncate().distance(at) < 0.55);
        let slot = near.unwrap_or_else(|| (0..8).min_by(|&a, &b| self.knocks[a].w.total_cmp(&self.knocks[b].w)).unwrap_or(0));
        let old = self.knocks[slot];
        self.knocks[slot] = if near.is_some() {
            old.truncate().lerp(at, 0.4).extend((old.w + hard * 0.45).min(1.0))
        } else {
            at.extend((0.22 + hard * 0.78).max(old.w))
        };
        let off = |lost: &mut Option<Lost>| *lost = lost.or(car.map(|c| Lost { at, ..c }));
        if hard > 0.22 && car.is_some() {
            self.scars.rotate_right(1);
            self.scars[0] = None;
            off(&mut self.scars[0]);
        }
        let side = at.x.signum();
        let (front, rear) = (self.front + hard * 0.85, self.rear + hard * 0.85);
        if at.z < -1.1 {
            self.front = front.min(1.0);
            if front >= 1.05 {
                off(&mut self.lost[0]);
            }
            if at.x > -0.3 {
                self.lamps.y = (self.lamps.y + hard * 0.9).min(1.0);
            }
            if at.x < 0.3 {
                self.lamps.x = (self.lamps.x + hard * 0.9).min(1.0);
            }
            self.sides.x = if self.sides.x == 0.0 { side } else { self.sides.x };
        } else if at.z > 1.1 {
            self.rear = rear.min(1.0);
            if rear >= 1.05 {
                off(&mut self.lost[1]);
            }
            if rear >= 1.45 || (hard > 0.3 && at.y > 0.3) {
                off(&mut self.lost[2]);
            }
            self.sides.y = if self.sides.y == 0.0 { side } else { self.sides.y };
        }
        if at.x.abs() > 0.6 && at.z < 0.6 {
            let mirror = if side < 0.0 { &mut self.mirrors.x } else { &mut self.mirrors.y };
            *mirror = (*mirror + hard * 0.8).min(1.0);
            if *mirror > 0.85 {
                off(&mut self.lost[if side < 0.0 { 3 } else { 4 }]);
            }
        }
        for (bent, mount) in self.bent.iter_mut().zip(WHEELS) {
            let gap = Vec2::new(at.x - mount.x as f32, at.z - mount.z as f32).length();
            *bent = (*bent + hard * 0.8 * (1.0 - gap / 1.1).max(0.0)).min(1.0);
        }
        // The roof takes all windows with it, the nose only sends a shake through the windscreen.
        let high = ((at.y - 0.1) / 0.3).clamp(0.0, 1.0);
        let flank = if at.x.abs() > 0.6 && at.z.abs() < 1.4 { 0.75 } else { 0.10 };
        let share = Vec4::new(
            if at.z < 0.3 { 0.40 + high } else { high * 0.5 },
            (if side < 0.0 { flank } else { 0.05 }) + high * 0.5,
            (if side > 0.0 { flank } else { 0.05 }) + high * 0.5,
            if at.z > 0.9 { 0.55 + high } else { high * 0.5 },
        );
        for i in 0..4 {
            self.panes[i] = (self.panes[i] + hard * share[i]).min(1.0);
            if self.panes[i] >= 1.0 {
                off(&mut self.broken[i]);
            }
        }
    }
}

/// The wear along a whole run, a mark every quarter of a second.
pub struct Ageing(Vec<Wear>);

const EVERY: usize = HZ as usize / 4;

impl Ageing {
    pub fn new<'a>(count: usize, car: impl Fn(usize) -> &'a Car, land: Land, rain: f32) -> Ageing {
        let mut now = Wear::new();
        let mut marks = vec![now];
        for i in 1..count {
            now.meet(&step(car(i)), land, rain);
            if i % EVERY == 0 {
                marks.push(now);
            }
        }
        Ageing(marks)
    }

    pub fn at<'a>(&self, i: usize, car: impl Fn(usize) -> &'a Car, land: Land, rain: f32) -> Wear {
        let mark = (i / EVERY).min(self.0.len() - 1);
        let mut now = self.0[mark];
        for k in mark * EVERY + 1..=i {
            now.meet(&step(car(k)), land, rain);
        }
        now
    }
}

fn step(car: &Car) -> Met {
    Met::of(car, DT as f32, car.hit as f32, car.hit_at.as_vec3())
}
