//! Sparrows that burst up together, crows on poles and walls, and geese high up in autumn.

use super::*;

/// A place where a flock lands.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub at: Vec2,
    pub half: f32,
}

pub(super) struct Sparrow {
    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: f32,
    pub up: bool,
    /// Seconds until it follows the others into the air.
    pub wait: f32,
    /// Seconds until it does something else on the ground.
    pub act: f32,
    /// 1 with the beak on the ground, then it comes up again.
    pub peck: f32,
    /// From where to where it hops, and how far it got.
    pub hop: Option<(f32, f32, f32)>,
    pub phase: f32,
    pub seed: f32,
}

pub(super) struct Flock {
    pub birds: Vec<Sparrow>,
    pub spot: Spot,
    pub air: Option<Air>,
}

pub(super) struct Air {
    centre: Vec2,
    goal: Spot,
    /// Seconds until they come down.
    left: f32,
}

pub(super) struct Perch {
    pub at: Vec2,
    /// The foot of the telegraph pole it is on.
    pub pole: Option<Vec2>,
}

pub(super) struct Crow {
    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: f32,
    pub goal: Vec2,
    /// Seconds in the air.
    pub fly: Option<f32>,
    /// Seconds until it leaves.
    pub wait: Option<f32>,
    pub act: f32,
    pub look: f32,
    pub caw: f32,
    pub phase: f32,
    /// How hard it beats its wings, 0 while it glides.
    pub beat: f32,
    pub seed: f32,
}

pub(super) struct Skein {
    pub at: Vec2,
    pub way: f32,
    birds: usize,
}

/// Where a sparrow of this flock comes down.
fn landing(map: &Map, spot: Spot, seed: f32) -> Vec2 {
    let x = spot.at.x + ((seed * 7.3).fract() * 2.0 - 1.0) * spot.half;
    Vec2::new(x, top(map, Vec2::new(x, spot.at.y)))
}

pub(super) fn run_sparrows(sim: Res<Sim>, time: Res<Time>, stir: Res<Stir>, mut animals: ResMut<Animals>, mut voices: MessageWriter<Voice>) {
    let dt = time.delta_secs().min(0.033);
    let t = time.elapsed_secs();
    let map = &sim.0.map;
    let Animals { flocks, spots, .. } = &mut *animals;
    for f in flocks.iter_mut() {
        if let Some(from) = stir.fright(f.spot.at, 330.0) {
            if let Some(air) = &mut f.air {
                air.left = air.left.max(2.5);
            } else if let Some(&goal) = spots.iter().filter(|s| (s.at.x - from.x).abs() > 420.0).min_by_key(|s| ((s.at.x - f.spot.at.x).abs() * rand(0.6, 1.8)) as i32) {
                for b in &mut f.birds {
                    b.wait = b.pos.distance(from).min(400.0) * 0.0004 + rand(0.0, 0.16);
                    b.hop = None;
                }
                f.air = Some(Air { centre: f.spot.at + Vec2::Y * 130.0, goal, left: rand(4.5, 8.0) });
                voices.write(Voice { kind: Sound::Flap, pos: f.spot.at, volume: 0.5 });
            }
        }
        let Some(air) = &mut f.air else {
            for b in &mut f.birds {
                b.peck = (b.peck - dt * 5.0).max(0.0);
                if let Some((from, to, k)) = &mut b.hop {
                    *k += dt * 7.0;
                    let k = k.min(1.0);
                    b.pos.x = mix(*from, *to, k);
                    b.pos.y = top(map, Vec2::new(b.pos.x, f.spot.at.y)) + (k * PI).sin() * 3.0;
                    if k >= 1.0 {
                        b.hop = None;
                    }
                    continue;
                }
                b.act -= dt;
                if b.act > 0.0 {
                    continue;
                }
                b.act = rand(0.15, 1.3);
                let r = fastrand::f32();
                if r < 0.55 {
                    b.peck = 1.0;
                } else if r < 0.93 {
                    let to = (b.pos.x + rand(-13.0, 13.0)).clamp(f.spot.at.x - f.spot.half, f.spot.at.x + f.spot.half);
                    b.facing = if to < b.pos.x { -1.0 } else { 1.0 };
                    b.hop = Some((b.pos.x, to, 0.0));
                } else if r < 0.95 {
                    voices.write(Voice { kind: Sound::Chirp, pos: b.pos, volume: 0.22 });
                }
            }
            continue;
        };
        air.left -= dt;
        let over = air.goal.at + Vec2::Y * if air.left > 0.0 { 190.0 } else { 60.0 };
        air.centre += (over - air.centre).clamp_length_max(230.0) * (dt * 0.9).min(1.0);
        let mut landed = true;
        for b in &mut f.birds {
            b.wait -= dt;
            if !b.up {
                // Those that already sit on the new spot wait for the last one.
                if air.left > 0.0 && b.wait <= 0.0 {
                    b.up = true;
                    b.vel = Vec2::new(rand(-90.0, 90.0), rand(120.0, 210.0));
                } else {
                    landed &= air.left <= 0.0;
                    continue;
                }
            }
            landed = false;
            let own = Vec2::new((t * 1.3 + b.seed).cos() * 95.0, (t * 1.9 + b.seed * 2.0).sin() * 36.0);
            let home = landing(map, air.goal, b.seed);
            let down = air.left <= 0.0 && (air.centre.x - air.goal.at.x).abs() < 160.0;
            let to = if down { home + Vec2::Y * (b.pos.x - home.x).abs().min(90.0) * 0.6 } else { air.centre + own };
            let pull = if down { 5.0 } else { 3.2 };
            b.vel += ((to - b.pos) * pull - b.vel * 2.1) * dt;
            b.vel = b.vel.clamp_length_max(330.0);
            b.pos += b.vel * dt;
            b.pos.y = b.pos.y.max(map.ground_height(b.pos.x) + 1.0);
            b.phase = (b.phase + dt * (9.0 + (b.seed * 3.1).fract() * 4.0)).fract();
            if b.vel.x.abs() > 12.0 {
                b.facing = b.vel.x.signum();
            }
            if down && b.pos.distance(home) < 7.0 {
                b.pos = home;
                b.vel = Vec2::ZERO;
                b.up = false;
                b.wait = 0.0;
                b.act = rand(0.2, 1.0);
            }
        }
        if landed {
            f.spot = air.goal;
            f.air = None;
        }
    }
}

pub(super) fn run_crows(time: Res<Time>, stir: Res<Stir>, mut animals: ResMut<Animals>, mut voices: MessageWriter<Voice>) {
    let dt = time.delta_secs().min(0.033);
    let Animals { crows, perches, .. } = &mut *animals;
    for c in crows.iter_mut() {
        c.caw = (c.caw - dt * 2.6).max(0.0);
        if let Some(age) = &mut c.fly {
            *age += dt;
            let off = c.goal - c.pos;
            let far = off.length();
            // It climbs first, then sinks to the perch and brakes.
            let to = off + Vec2::Y * (far * 0.32).min(150.0);
            let speed = 185.0 * (far / 110.0).clamp(0.25, 1.0);
            c.vel += (to.normalize_or_zero() * speed - c.vel) * (dt * 2.4).min(1.0);
            c.pos += c.vel * dt;
            if c.vel.x.abs() > 15.0 {
                c.facing = toward(c.facing, c.vel.x.signum(), dt * 7.0);
            }
            let work = if *age < 1.4 || c.vel.y > 12.0 || far < 90.0 { 1.0 } else { ((*age * 0.7 + c.seed).sin() * 3.0).clamp(0.0, 1.0) };
            c.beat = toward(c.beat, work, dt * 3.0);
            c.phase = (c.phase + dt * (2.7 + c.beat)).fract();
            if far < 8.0 || *age > 25.0 {
                c.pos = c.goal;
                c.vel = Vec2::ZERO;
                c.facing = if c.facing < 0.0 { -1.0 } else { 1.0 };
                c.fly = None;
                c.act = rand(2.0, 5.0);
            }
            continue;
        }
        c.beat = 0.0;
        let gone = !perches.iter().any(|p| p.at.distance_squared(c.pos) < 90.0);
        let scare = stir.fright(c.pos, 360.0);
        if c.wait.is_none() && (gone || scare.is_some()) {
            c.wait = Some(if gone { 0.0 } else { rand(0.05, 0.9) });
        }
        if let Some(wait) = &mut c.wait {
            *wait -= dt;
            if *wait <= 0.0 {
                c.wait = None;
                let free = perches.iter().map(|p| p.at).filter(|p| (300.0..2200.0).contains(&p.distance(c.pos)));
                if let Some(goal) = free.min_by_key(|p| (p.distance(c.pos) * rand(0.5, 2.0)) as i32) {
                    c.goal = goal;
                    c.fly = Some(0.0);
                    c.vel = Vec2::new((goal.x - c.pos.x).signum() * 40.0, 95.0);
                    voices.write(Voice { kind: if fastrand::f32() < 0.5 { Sound::Caw } else { Sound::Flap }, pos: c.pos, volume: 0.42 });
                }
            }
            continue;
        }
        c.act -= dt;
        if c.act <= 0.0 {
            c.act = rand(1.2, 6.0);
            c.look = rand(-0.4, 0.5);
            let r = fastrand::f32();
            if r < 0.12 {
                c.caw = 1.0;
                voices.write(Voice { kind: Sound::Caw, pos: c.pos, volume: 0.4 });
            } else if r < 0.4 {
                c.facing = -c.facing;
            }
        }
    }
}

pub(super) fn run_geese(sim: Res<Sim>, time: Res<Time>, camera: Single<(&Transform, &Projection), With<MainCamera>>, mut animals: ResMut<Animals>) {
    let dt = time.delta_secs().min(0.05);
    let (mid, half) = view(*camera);
    let height = camera.0.translation.y;
    let animals = &mut *animals;
    if let Some(s) = &mut animals.skein {
        s.at.x += s.way * 58.0 * dt;
        s.at.y += (time.elapsed_secs() * 0.3).sin() * 3.0 * dt;
        if (s.at.x - mid) * s.way > half + 700.0 || (s.at.x - mid).abs() > half + 2600.0 {
            animals.skein = None;
        }
        return;
    }
    animals.skein_in -= dt;
    if animals.skein_in <= 0.0 {
        animals.skein_in = rand(70.0, 160.0);
        if biome::weights(&sim.0.map, mid)[Biome::Autumn as usize] > 0.5 {
            let way = if fastrand::bool() { 1.0 } else { -1.0 };
            animals.skein = Some(Skein { at: Vec2::new(mid - way * (half + 60.0), height + half * rand(0.3, 0.42)), way, birds: 9 + 2 * fastrand::usize(..5) });
        }
    }
}

/// Two wings seen from the side. `lift` -1 is all the way down, 1 all the way up.
fn wings(pen: &Pen, batch: &mut Batch, root: Vec2, long: f32, chord: f32, lift: f32, back: Vec4, under: Vec4) {
    for (lift, dim) in [(lift * 0.92 + 0.1, 0.62), (lift, 1.0)] {
        // The outer half bends after the inner one.
        let elbow = root + Vec2::new(long * 0.06, lift * long * 0.5);
        let tip = elbow + Vec2::new(-long * 0.24, (lift * 1.25 - 0.18).clamp(-1.0, 1.0) * long * 0.52);
        let color = tone(if lift > 0.0 { under } else { back }, dim);
        let c = Vec2::X * chord;
        pen.shape(batch, [root - c, root + c * 0.8, elbow + c * 0.8, elbow - c * 0.9], color, [1.0, 1.0, 1.15, 0.9]);
        pen.shape(batch, [elbow - c * 0.9, elbow + c * 0.8, tip + c * 0.15, tip - c * 0.5], tone(color, 0.85), [0.9, 1.15, 0.9, 0.75]);
    }
}

pub(super) fn draw_sparrow(batch: &mut Batch, pen: Pen, b: &Sparrow) {
    let cock = b.seed.fract() < 0.5;
    let back = if cock { srgb(0.4, 0.26, 0.16) } else { srgb(0.44, 0.36, 0.27) };
    let belly = srgb(0.62, 0.57, 0.5);
    let lean = if b.up { (b.vel.y / b.vel.x.abs().max(60.0)).atan() * 0.6 } else { -0.85 * ease(b.peck) + 0.18 };
    let pen = pen.turned(Vec2::new(0.0, 1.6), lean);
    if !b.up {
        for x in [-0.2, 0.5] {
            pen.line(batch, Vec2::new(x, 1.4), Vec2::new(x + 0.3, 0.0), 0.35, srgb(0.3, 0.2, 0.15));
        }
    }
    pen.shape(batch, [Vec2::new(-4.7, 2.0), Vec2::new(-1.6, 1.7), Vec2::new(-1.6, 2.7), Vec2::new(-4.7, 2.8)], tone(back, 0.7), [0.9; 4]);
    pen.hull(batch, &[n(-2.1, 2.2, 0.6, 0.6), n(0.0, 2.3, 1.4, 1.4), n(1.7, 2.8, 1.0, 1.1)], 1, |_, v| if v < 0.0 { belly } else { back });
    pen.hull(batch, &[n(1.6, 3.5, 0.9, 0.9), n(2.7, 3.6, 0.8, 0.7)], 1, |_, v| if v < -0.3 { belly } else if cock { srgb(0.36, 0.33, 0.31) } else { back });
    pen.shape(batch, [Vec2::new(3.0, 3.2), Vec2::new(4.1, 3.4), Vec2::new(4.1, 3.5), Vec2::new(3.0, 3.9)], srgb(0.16, 0.14, 0.13), [1.0; 4]);
    if b.up {
        wings(&pen, batch, Vec2::new(0.4, 2.8), 6.2, 1.3, (b.phase * TAU).sin(), back, belly);
    } else {
        pen.shape(batch, [Vec2::new(-2.6, 2.2), Vec2::new(1.0, 2.0), Vec2::new(1.0, 3.2), Vec2::new(-2.0, 2.9)], tone(back, 0.78), [0.85, 0.85, 1.1, 1.0]);
    }
}

pub(super) fn draw_crow(batch: &mut Batch, pen: Pen, c: &Crow) {
    let (black, grey) = (srgb(0.09, 0.09, 0.105), srgb(0.36, 0.36, 0.37));
    let flies = c.fly.is_some();
    let lean = if flies { (c.vel.y / c.vel.x.abs().max(70.0)).atan() * 0.5 } else { 0.32 - 0.5 * ease(c.caw) };
    let pen = pen.turned(Vec2::new(0.0, 1.8), lean);
    if !flies {
        for x in [-0.1, 0.7] {
            pen.line(batch, Vec2::new(x, 1.4), Vec2::new(x + 0.2, -0.1), 0.4, black);
        }
    }
    pen.shape(batch, [Vec2::new(-5.2, 1.6), Vec2::new(-1.6, 1.5), Vec2::new(-1.6, 2.7), Vec2::new(-5.0, 2.5)], black, [0.9; 4]);
    pen.hull(batch, &[n(-2.4, 2.1, 0.6, 0.6), n(-0.2, 2.4, 1.35, 1.35), n(1.9, 2.9, 1.0, 1.1)], 2, |_, _| grey);
    let head = pen.part(Vec2::new(2.5, 3.6), 1.0, c.look * 0.6 + 0.35 * ease(c.caw));
    head.hull(batch, &[n(-0.5, -0.1, 0.8, 0.9), n(0.6, 0.0, 0.85, 0.75)], 1, |_, _| black);
    let gape = 0.7 * ease(c.caw);
    head.shape(batch, [Vec2::new(1.0, 0.0), Vec2::new(2.8, 0.05 + gape * 0.4), Vec2::new(2.7, 0.2 + gape * 0.5), Vec2::new(1.0, 0.55)], tone(black, 1.4), [1.0; 4]);
    head.shape(batch, [Vec2::new(1.0, -0.5), Vec2::new(2.5, -0.15 - gape), Vec2::new(2.6, 0.0 - gape * 0.8), Vec2::new(1.0, 0.0)], tone(black, 1.1), [1.0; 4]);
    if flies {
        // A glide holds the wings a little up.
        let lift = mix(0.28, (c.phase * TAU).sin(), c.beat);
        wings(&pen, batch, Vec2::new(0.6, 2.9), 8.2, 1.7, lift, black, tone(black, 1.6));
    } else {
        pen.shape(batch, [Vec2::new(-3.9, 1.7), Vec2::new(1.3, 1.9), Vec2::new(1.4, 3.3), Vec2::new(-2.4, 3.0)], black, [0.9, 0.9, 1.5, 1.3]);
    }
}

pub(super) fn draw_skein(batch: &mut Batch, pen: Pen, s: &Skein, t: f32) {
    let (back, belly) = (srgb(0.3, 0.27, 0.24), srgb(0.5, 0.47, 0.43));
    for k in 0..s.birds {
        let rank = k.div_ceil(2) as f32;
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let wave = (t * 0.7 + rank * 0.6).sin() * 2.5;
        let at = s.at + Vec2::new(-s.way * rank * 21.0, side * rank * if side > 0.0 { 6.5 } else { 11.0 } + wave);
        let pen = Pen { origin: at, ..pen };
        pen.hull(batch, &[n(-6.0, 0.3, 0.4, 0.4), n(-1.5, 0.0, 1.6, 1.7), n(3.0, 0.4, 1.1, 1.2), n(6.5, 1.0, 0.5, 0.5), n(9.8, 1.2, 0.65, 0.6)], 1, |_, v| if v < 0.0 { belly } else { back });
        wings(&pen, batch, Vec2::new(0.6, 0.8), 13.0, 2.0, (t * 9.5 - rank * 0.9 + side).sin(), back, belly);
    }
}
