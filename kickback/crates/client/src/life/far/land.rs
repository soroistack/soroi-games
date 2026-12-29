//! The hill itself: its fields, farms, church and mills.

use super::*;

#[derive(Clone, Copy, PartialEq)]
enum House {
    Farm,
    Barn,
    Church,
    Mill,
    Tree,
}

pub(super) struct Farm {
    pub x: f32,
    house: House,
    size: f32,
    seed: f32,
}

/// Farms along the hill, now and then a village with a church.
pub(super) fn settle(world: &SimWorld) -> Vec<Farm> {
    let mut rng = fastrand::Rng::with_seed(world.map.seed ^ 0xFA_12);
    let mut out = Vec::new();
    let mut put = |rng: &mut fastrand::Rng, x: f32, house: House| out.push(Farm { x, house, size: 0.85 + 0.35 * rng.f32(), seed: rng.f32() * 60.0 });
    let mut x = -1700.0;
    let end = world.map.width * PARALLAX + 1700.0;
    let mut village = 1;
    while x < end {
        x += 330.0 + rng.f32() * 520.0;
        village += 1;
        if village % 4 == 0 {
            put(&mut rng, x, House::Church);
            for k in 0..5 {
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                let at = x + side * (62.0 + k as f32 * 24.0 + rng.f32() * 12.0);
                let house = if rng.f32() < 0.75 { House::Farm } else { House::Tree };
                put(&mut rng, at, house);
            }
            x += 220.0;
        } else {
            if rng.f32() < 0.34 {
                put(&mut rng, x - 95.0, House::Mill);
            }
            put(&mut rng, x, House::Farm);
            if rng.f32() < 0.7 {
                put(&mut rng, x + 62.0, House::Barn);
            }
            for _ in 0..1 + rng.usize(..3) {
                let at = x + (rng.f32() * 2.0 - 1.0) * 130.0;
                put(&mut rng, at, House::Tree);
            }
        }
    }
    out
}

fn hash(k: i32, j: f32) -> f32 {
    ((k as f32 * 12.9898 + j * 78.233).sin() * 43758.547).fract().abs()
}

/// Smoke of a kitchen stove: a thin ribbon that curls, leans with the wind and thins out.
fn smoke(batch: &mut Batch, air: &Air, from: Vec2, seed: f32) {
    let wind = air.gust(from.x);
    let grey = air.on(srgb(0.62, 0.6, 0.58)).lerp(air.haze.extend(1.0), 0.35);
    let spot = |k: usize| {
        let u = k as f32 / 12.0;
        let curl = (u * 7.5 - air.t * 1.1 + seed).sin() * 5.0 * u + (u * 15.0 - air.t * 1.7 + seed * 2.0).sin() * 1.8 * u;
        let at = from + Vec2::new(wind * 62.0 * u.powf(1.4) + curl, 64.0 * u);
        (at, 0.9 + 6.5 * u, grey.with_w(0.42 * (1.0 - u).powf(1.3) * (u * 9.0).min(1.0)))
    };
    for k in 0..12 {
        let ((a, wide_a, color_a), (b, wide_b, color_b)) = (spot(k), spot(k + 1));
        let side = (b - a).normalize_or(Vec2::Y).perp();
        let clear = |c: Vec4| c.with_w(0.0);
        batch.quad([a, b, b + side * wide_b, a + side * wide_a], FLAT, [color_a, color_b, clear(color_b), clear(color_a)]);
        batch.quad([a - side * wide_a, b - side * wide_b, b, a], FLAT, [clear(color_a), clear(color_b), color_b, color_a]);
    }
}

/// `snow` is the share of winter here, 0..1.
pub(super) fn draw_farm(batch: &mut Batch, air: &Air, f: &Farm, snow: f32, sails: f32, clock: f32) {
    let foot = Vec2::new(f.x, crest(f.x) - 3.0);
    let s = f.size;
    let at = |x: f32, y: f32| foot + Vec2::new(x, y) * s;
    let mut plate = |corners: [Vec2; 4], c: Vec4, low: f32, high: f32| {
        let (a, b) = (air.on(tone(c, low)), air.on(tone(c, high)));
        batch.quad(corners, FLAT, [a, a, b, b]);
    };
    let (wall, roof, white) = (srgb(0.4, 0.36, 0.31), srgb(0.27, 0.19, 0.17).lerp(srgb(0.8, 0.84, 0.9), snow), srgb(0.62, 0.6, 0.56));
    // People go to bed one after the other.
    let awake = clock % 900.0 < 160.0 + 740.0 * (f.seed * 3.7).fract();
    let glow = Vec4::new(1.0, 0.56, 0.2, 1.0) * (0.2 + 0.65 * air.dark);
    let mut panes: Vec<(f32, f32, f32, f32)> = Vec::new();
    match f.house {
        House::Farm => {
            plate([at(-20.0, 0.0), at(20.0, 0.0), at(20.0, 14.0), at(-20.0, 14.0)], wall, 0.8, 1.0);
            plate([at(-22.5, 13.0), at(22.5, 13.0), at(16.0, 27.0), at(-16.0, 27.0)], roof, 0.85, 1.15);
            plate([at(8.0, 24.0), at(11.5, 24.0), at(11.5, 32.0), at(8.0, 32.0)], wall, 0.7, 0.9);
            panes.extend([(-13.0, 5.0, 3.6, 5.0), (-4.0, 5.0, 3.6, 5.0), (12.0, 5.0, 3.6, 5.0)]);
        }
        House::Barn => {
            plate([at(-24.0, 0.0), at(24.0, 0.0), at(24.0, 12.0), at(-24.0, 12.0)], srgb(0.3, 0.22, 0.17), 0.8, 1.0);
            plate([at(-26.0, 11.0), at(26.0, 11.0), at(21.0, 26.0), at(-21.0, 26.0)], roof, 0.75, 1.0);
            plate([at(-5.0, 0.0), at(5.0, 0.0), at(5.0, 10.0), at(-5.0, 10.0)], srgb(0.12, 0.1, 0.09), 1.0, 1.0);
        }
        House::Church => {
            plate([at(-6.0, 0.0), at(34.0, 0.0), at(34.0, 21.0), at(-6.0, 21.0)], white, 0.8, 1.0);
            plate([at(-6.0, 20.0), at(36.0, 20.0), at(31.0, 37.0), at(-6.0, 37.0)], roof, 0.85, 1.1);
            plate([at(-20.0, 0.0), at(-4.0, 0.0), at(-4.0, 44.0), at(-20.0, 44.0)], white, 0.75, 1.05);
            plate([at(-21.5, 43.5), at(-2.5, 43.5), at(-9.5, 58.0), at(-14.5, 58.0)], roof, 0.8, 1.0);
            plate([at(-14.5, 58.0), at(-9.5, 58.0), at(-11.8, 84.0), at(-12.2, 84.0)], roof, 0.9, 1.2);
            plate([at(-12.4, 84.0), at(-11.6, 84.0), at(-11.6, 91.0), at(-12.4, 91.0)], roof, 1.0, 1.0);
            plate([at(-14.4, 87.2), at(-9.6, 87.2), at(-9.6, 88.2), at(-14.4, 88.2)], roof, 1.0, 1.0);
            plate([at(-14.0, 31.0), at(-10.0, 31.0), at(-10.0, 39.0), at(-14.0, 39.0)], srgb(0.1, 0.09, 0.09), 1.0, 1.0);
            panes.extend([(4.0, 6.0, 3.0, 10.0), (14.0, 6.0, 3.0, 10.0), (24.0, 6.0, 3.0, 10.0)]);
        }
        House::Mill => {
            plate([at(-12.0, 0.0), at(12.0, 0.0), at(7.5, 34.0), at(-7.5, 34.0)], srgb(0.33, 0.25, 0.2), 0.75, 1.05);
            plate([at(-8.5, 33.0), at(8.5, 33.0), at(3.0, 42.0), at(-3.0, 42.0)], roof, 0.9, 1.15);
            for k in 0..4 {
                let way = Vec2::from_angle(sails + f.seed + k as f32 * PI * 0.5);
                let (hub, side) = (at(0.0, 35.0), way.perp() * s);
                let way = way * s;
                plate(stroke(hub, hub + way * 33.0, 1.4 * s), srgb(0.24, 0.18, 0.14), 1.0, 1.0);
                // The cloth is on one side of the arm, with the ribs showing.
                plate([hub + way * 8.0, hub + way * 32.0, hub + way * 32.0 + side * 6.5, hub + way * 8.0 + side * 6.5], srgb(0.55, 0.5, 0.42).with_w(0.8), 0.9, 1.0);
                for j in 0..5 {
                    let p = hub + way * (10.0 + 5.0 * j as f32);
                    plate(stroke(p, p + side * 6.8, 0.7 * s), srgb(0.24, 0.18, 0.14), 1.0, 1.0);
                }
            }
        }
        House::Tree => {
            let bare = srgb(0.2, 0.16, 0.14);
            plate([at(-1.6, 0.0), at(1.6, 0.0), at(0.9, 17.0), at(-0.9, 17.0)], bare, 0.9, 1.0);
            let sway = air.gust(f.x) * 1.8 * (air.t * 1.5 + f.seed).sin();
            for k in 0..9 {
                let a = PI * (0.06 + 0.11 * k as f32);
                let long = 15.0 + 9.0 * (f.seed + k as f32 * 1.9).sin().abs();
                let from = at(0.0, 9.0 + 1.0 * k as f32 % 5.0);
                let mid = from + Vec2::from_angle(a) * long * 0.55 * s;
                let tip = mid + (Vec2::from_angle(a * 0.8 + PI * 0.1) * long * 0.6 + Vec2::X * sway) * s;
                plate(stroke(from, mid, 1.2 * s), bare, 1.0, 1.0);
                plate(stroke(mid, tip, 0.7 * s), bare, 1.0, 1.0);
                plate(stroke(mid, mid + Vec2::from_angle(a + 0.6) * long * 0.4 * s, 0.6 * s), bare, 1.0, 1.0);
            }
        }
    }
    for (k, (x, y, w, h)) in panes.into_iter().enumerate() {
        let lit = awake && air.dark > 0.25 && (f.seed * (2.1 + k as f32)).fract() < 0.62;
        let c = if lit { glow } else { air.on(srgb(0.13, 0.13, 0.15)) };
        batch.quad([at(x, y), at(x + w, y), at(x + w, y + h), at(x, y + h)], FLAT, [c.with_w(1.0); 4]);
    }
    if f.house == House::Farm && (f.seed * 5.1).fract() < 0.7 {
        smoke(batch, air, at(9.7, 32.0), f.seed);
    }
}

/// The land of a stretch of the hill: a lit rim, the colour of the season, and what stands on the fields.
pub(super) fn draw_hill(batch: &mut Batch, air: &Air, world: &SimWorld, from: f32, to: f32) {
    const STEP: f32 = 16.0;
    let map = &world.map;
    let share = |x: f32| biome::weights(map, (x + air.shift).clamp(0.0, map.width));
    // Leaves and ploughed earth, snow, stubble, young green.
    let soils = [srgb(0.3, 0.2, 0.14), srgb(0.74, 0.79, 0.86), srgb(0.52, 0.42, 0.23), srgb(0.24, 0.33, 0.17)];
    let soil = |x: f32| share(x).into_iter().zip(soils).map(|(w, c)| c * w).sum::<Vec4>().with_w(1.0);
    let column = |k: i32| {
        let x = k as f32 * STEP;
        let c = soil(x);
        (Vec2::new(x, crest(x)), air.on(tone(c, 1.12)), air.on(tone(c, 0.72)), air.on(tone(c, 0.42)))
    };
    let (first, last) = ((from / STEP).floor() as i32, (to / STEP).ceil() as i32);
    let mut left = column(first);
    for k in first..last {
        let right = column(k + 1);
        let (a, b) = (left.0, right.0);
        let down = |p: Vec2, y: f32| p - Vec2::Y * y;
        batch.quad([down(a, 3.0), down(b, 3.0), b, a], FLAT, [left.2, right.2, right.1, left.1]);
        batch.quad([down(a, 26.0), down(b, 26.0), down(b, 3.0), down(a, 3.0)], FLAT, [left.3, right.3, right.2, left.2]);
        batch.quad([Vec2::new(a.x, 70.0), Vec2::new(b.x, 70.0), down(b, 26.0), down(a, 26.0)], FLAT, [left.3, right.3, right.3, left.3]);

        let r = |j: f32| hash(k, j);
        let x = a.x + r(1.0) * STEP;
        let foot = Vec2::new(x, crest(x) - 0.6);
        let [autumn, winter, steppe, marsh] = share(x);
        // Each field runs over some columns, so its rows stand together.
        let field = hash(k.div_euclid(16), 5.0);
        let pick = r(2.0);
        if pick < steppe && field < 0.6 && k % 2 == 0 {
            // Stooks of straw.
            let straw = srgb(0.6, 0.48, 0.25);
            let (low, high) = (air.on(tone(straw, 0.6)), air.on(tone(straw, 1.05)));
            batch.quad([foot + Vec2::new(-3.6, 0.0), foot + Vec2::new(3.6, 0.0), foot + Vec2::new(0.8, 8.0), foot + Vec2::new(-0.8, 8.0)], FLAT, [low, low, high, high]);
            batch.quad([foot + Vec2::new(-0.8, 8.0), foot + Vec2::new(0.8, 8.0), foot + Vec2::new(2.6, 10.4), foot + Vec2::new(-2.4, 10.6)], FLAT, [high, high, low, low]);
        } else if pick < steppe + winter && pick >= steppe {
            // Fence posts with caps of snow.
            let post = air.on(srgb(0.2, 0.17, 0.16));
            let up = Vec2::new((r(3.0) - 0.5) * 1.6, 9.0);
            batch.quad(stroke(foot, foot + up, 1.1), FLAT, [post; 4]);
            batch.quad(stroke(foot + up, foot + up + Vec2::Y * 1.3, 1.9), FLAT, [air.on(srgb(0.85, 0.88, 0.92)); 4]);
        } else if pick < steppe + winter + autumn && pick >= steppe + winter {
            // Furrows down the slope, and crows that look for worms.
            let earth = air.on(srgb(0.19, 0.12, 0.09));
            for j in 0..3 {
                let p = foot + Vec2::new(j as f32 * 5.0, -1.4);
                batch.quad(stroke(p, p + Vec2::new(-5.0, -17.0), 0.9), FLAT, [earth.with_w(0.75), earth.with_w(0.0), earth.with_w(0.0), earth.with_w(0.75)]);
            }
            if field < 0.35 && r(4.0) < 0.5 {
                let crow = air.on(srgb(0.06, 0.06, 0.07));
                let peck = if (air.t * 0.9 + r(6.0) * 20.0).sin() > 0.4 { -1.6 } else { 0.9 };
                let way = if r(7.0) < 0.5 { 1.0 } else { -1.0 };
                batch.quad([foot + Vec2::new(-3.0 * way, 1.8), foot + Vec2::new(0.6 * way, 0.8), foot + Vec2::new(1.6 * way, 2.6), foot + Vec2::new(-0.4 * way, 3.2)], FLAT, [crow; 4]);
                batch.quad(stroke(foot + Vec2::new(1.0 * way, 2.4), foot + Vec2::new(3.0 * way, 2.6 + peck), 1.2), FLAT, [crow; 4]);
            }
        } else if marsh > 0.3 {
            if field < 0.4 {
                // A puddle holds the colour of the sky.
                let sky = air.haze.extend(0.75);
                let mid = foot - Vec2::Y * (7.0 + 8.0 * r(8.0));
                let long = 5.0 + 6.0 * r(9.0);
                batch.quad([mid - Vec2::X * long, mid - Vec2::Y * 1.1, mid + Vec2::X * long, mid + Vec2::Y * 0.9], FLAT, [sky.with_w(0.0), sky, sky.with_w(0.0), sky]);
            }
            let green = air.on(srgb(0.32, 0.46, 0.2));
            for j in 0..4 {
                let p = foot + Vec2::X * (j as f32 * 3.7);
                let lean = air.gust(p.x) * 1.4;
                batch.quad(stroke(p, p + Vec2::new(lean, 2.6 + 1.6 * hash(k * 4 + j, 3.0)), 0.7), FLAT, [green; 4]);
            }
        }
        left = right;
    }
}
