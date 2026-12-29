//! Cows on the pasture behind the fight.

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum CowMood {
    Graze,
    Rest,
    /// Head up, it listens.
    Look,
    Trot,
}

/// How far it lies down, the angles of neck and head, ears back.
type CowPose = [f32; 4];
pub(super) const GRAZING: CowPose = [0.0, -1.2, -1.1, 0.0];
pub(super) const LYING: CowPose = [1.0, 0.55, -0.3, 0.0];
const LISTENING: CowPose = [0.0, 0.72, -0.28, 0.3];
const TROTTING: CowPose = [0.0, 0.34, -0.3, 1.0];

pub(super) struct Cow {
    pub pos: Vec2,
    pub vel: f32,
    pub facing: f32,
    pub way: f32,
    pub phase: f32,
    pub pose: Springs<4>,
    pub mood: CowMood,
    pub left: f32,
    pub goal: f32,
    pub range: (f32, f32),
    /// Where the last noise came from.
    pub noise: f32,
    /// The tail is a pendulum: its angle and speed.
    pub tail: f32,
    pub tail_vel: f32,
    pub swish_in: f32,
    /// 1 as it starts to moo, then it fades.
    pub moo: f32,
    pub coat: usize,
    pub bell: bool,
    pub size: f32,
    pub seed: f32,
}

const COW_STRIDE: f32 = 26.0;

pub(super) fn run_cows(sim: Res<Sim>, time: Res<Time>, stir: Res<Stir>, mut animals: ResMut<Animals>, mut voices: MessageWriter<Voice>) {
    let (dt, t) = (time.delta_secs().min(0.033), time.elapsed_secs());
    let map = &sim.0.map;
    for c in &mut animals.cows {
        c.left -= dt;
        c.moo = (c.moo - dt * 0.6).max(0.0);
        let at = c.pos + Vec2::Y * 30.0;
        if let Some(from) = loud(&stir, at, 620.0) {
            c.noise = from.x;
            let close = from.distance(at) < 420.0;
            if close && c.mood != CowMood::Trot {
                c.goal = (c.pos.x + (c.pos.x - from.x).signum() * rand(200.0, 420.0)).clamp(c.range.0, c.range.1);
                c.mood = CowMood::Trot;
                c.left = rand(3.0, 5.5);
                if fastrand::f32() < 0.3 {
                    c.moo = 1.0;
                    voices.write(Voice { kind: Sound::Moo, pos: at, volume: 0.45 });
                }
                if c.bell {
                    voices.write(Voice { kind: Sound::CowBell, pos: at, volume: 0.3 });
                }
            } else if c.mood == CowMood::Graze {
                c.mood = CowMood::Look;
                c.left = rand(2.5, 5.0);
            }
        }
        let (mut want, mut speed, mut stiff, mut grip) = (GRAZING, 0.0, 9.0, 40.0);
        match c.mood {
            CowMood::Graze => {
                // It tears off grass with small swings, step by step.
                want[1] += 0.05 * (t * 1.7 + c.seed).sin();
                want[2] += 0.1 * (t * 3.1 + c.seed).sin();
                speed = if (t * 0.35 + c.seed).sin() > 0.35 { 9.0 } else { 0.0 };
                if (c.goal - c.pos.x).abs() < 5.0 {
                    c.goal = (c.pos.x + rand(-130.0, 130.0)).clamp(c.range.0, c.range.1);
                }
                if c.left <= 0.0 {
                    let r = fastrand::f32();
                    c.mood = if r < 0.55 { CowMood::Look } else if r < 0.7 { CowMood::Rest } else { CowMood::Graze };
                    c.left = if c.mood == CowMood::Rest { rand(20.0, 45.0) } else { rand(4.0, 12.0) };
                    if c.mood == CowMood::Look && fastrand::f32() < 0.12 {
                        c.moo = 1.0;
                        voices.write(Voice { kind: Sound::Moo, pos: at, volume: 0.3 });
                    }
                }
            }
            CowMood::Rest => {
                (want, stiff) = (LYING, 5.0);
                // It chews the cud.
                want[2] += 0.05 * (t * 5.2 + c.seed).sin();
                if c.left <= 0.0 {
                    c.mood = CowMood::Graze;
                    c.left = rand(8.0, 20.0);
                }
            }
            CowMood::Look => {
                (want, stiff) = (LISTENING, 22.0);
                if c.left <= 0.0 {
                    c.mood = CowMood::Graze;
                    c.left = rand(8.0, 22.0);
                }
            }
            CowMood::Trot => {
                (want, stiff, grip) = (TROTTING, 26.0, 190.0);
                speed = if c.pose.x[0] > 0.3 { 0.0 } else { 98.0 };
                if c.left <= 0.0 || (c.goal - c.pos.x).abs() < 6.0 {
                    c.mood = CowMood::Look;
                    c.left = rand(3.0, 6.0);
                }
            }
        }
        want[1] += 0.45 * ease(c.moo * 1.6) * (1.0 - want[1]).clamp(0.0, 1.0);
        c.pose.pull(want, stiff, dt);
        c.pose.x[0] = c.pose.x[0].clamp(0.0, 1.0);
        let goal = c.goal.clamp(c.range.0, c.range.1);
        walk(&mut c.pos.x, &mut c.vel, &mut c.way, goal, speed, grip, dt);
        if c.mood == CowMood::Look && c.vel.abs() < 2.0 && (c.noise - c.pos.x).abs() < 900.0 && (c.noise - c.pos.x).abs() > 40.0 {
            c.way = (c.noise - c.pos.x).signum();
        }
        c.facing = toward(c.facing, c.way, dt * 2.2);
        c.phase = (c.phase + c.vel * c.way * dt / (COW_STRIDE * c.size * (1.0 + c.vel.abs() * 0.012))).rem_euclid(1.0);
        c.pos.y += (map.ground_height(c.pos.x) - c.pos.y) * (dt * 12.0).min(1.0);
        c.swish_in -= dt;
        if c.swish_in <= 0.0 {
            c.swish_in = rand(1.4, 5.0);
            c.tail_vel += if c.tail > 0.0 { -5.5 } else { 5.5 };
        }
        c.tail_vel += (-c.tail * 13.0 - c.tail_vel * 1.7 - c.vel.abs() * 0.06) * dt;
        c.tail += c.tail_vel * dt;
    }
}

pub(super) fn draw_cow(batch: &mut Batch, pen: Pen, map: &Map, c: &Cow, t: f32) {
    let (back, belly, face, sock) = match c.coat {
        0 => (srgb(0.13, 0.12, 0.12), srgb(0.6, 0.57, 0.52), srgb(0.13, 0.12, 0.12), srgb(0.58, 0.54, 0.48)),
        1 => (srgb(0.43, 0.2, 0.11), srgb(0.36, 0.18, 0.1), srgb(0.66, 0.6, 0.52), srgb(0.5, 0.42, 0.34)),
        _ => (srgb(0.6, 0.48, 0.32), srgb(0.66, 0.57, 0.42), srgb(0.5, 0.38, 0.25), srgb(0.62, 0.53, 0.4)),
    };
    let p = &c.pose.x;
    let lie = ease(p[0]);
    let gait = Gait::at(c.vel, 70.0, 260.0, COW_STRIDE * (1.0 + c.vel.abs() * 0.012), 3.6);
    let beat = c.phase * TAU;
    let bob = gait.amount * 0.8 * (beat * 2.0).sin() - lie * 16.5;
    let breath = (t * 1.3 + c.seed).sin() * 0.25;
    // A cow gets up with its hind legs first.
    let sag = 5.0 * (lie * PI).sin();
    let hip = Vec2::new(-19.0, 29.5 + bob);
    let chest = Vec2::new(16.0, 28.6 + bob - sag);
    let slack = 1.0 - ease(lie * 1.3);
    let leg = |k: usize| {
        let (foot, fold) = gait.foot(c.phase, k);
        let near = if k < 2 { 0.0 } else { 2.2 };
        if k % 2 == 0 {
            let hip = hip + Vec2::new(-0.5 + near, -3.0);
            let x = hip.x - 1.4 + foot.x;
            Leg { hip, foot: Vec2::new(x, foot.y + pen.ground(map, x)), bones: [10.0, 10.0, 9.4], bend: 1.0, tilt: 0.16 + fold * 0.7, thick: [4.6, 2.7, 1.35, 1.25].map(|w| w * slack), toe: 2.0 * slack }
        } else {
            let hip = chest + Vec2::new(-0.6 + near, -4.0);
            let x = hip.x + 0.3 + foot.x;
            Leg { hip, foot: Vec2::new(x, foot.y + pen.ground(map, x)), bones: [9.0, 9.4, 7.0], bend: -1.0, tilt: -0.04 + fold * 1.1, thick: [3.5, 2.2, 1.35, 1.25].map(|w| w * slack), toe: 2.0 * slack }
        }
    };
    if slack > 0.05 {
        for k in [2, 3] {
            leg(k).draw(&pen, batch, tone(back, 0.55), tone(sock, 0.55));
        }
    }

    let root = hip + Vec2::new(-5.6, 5.6);
    let sway = Vec2::from_angle(-1.62 + c.tail * 0.5);
    let bend = root + Vec2::new(-1.6, -3.0) + sway * 6.0 * (1.0 - 0.5 * lie);
    let end = bend + Vec2::from_angle(-1.55 + c.tail * 1.1) * 8.0 * (1.0 - 0.6 * lie);
    pen.hull(batch, &[(root, 1.0, 1.0), (root + Vec2::new(-1.6, -3.0), 0.75, 0.75), (bend, 0.6, 0.6), (end, 0.5, 0.5)], 2, |_, _| tone(back, 0.85));
    pen.hull(batch, &[(end, 0.6, 0.6), (end + sway * 2.4, 1.3, 1.3), (end + sway * 5.0, 0.3, 0.3)], 1, |_, _| tone(back, 0.6));

    if lie < 0.5 {
        pen.hull(batch, &[(hip + Vec2::new(3.0, -7.4), 1.6, 1.8), (hip + Vec2::new(6.5, -8.0), 2.2, 2.4), (hip + Vec2::new(10.0, -7.2), 1.4, 1.2)], 1, |_, _| srgb(0.62, 0.42, 0.36));
    }
    let mid = hip.lerp(chest, 0.5);
    let body = [
        (hip + Vec2::new(-6.4, 1.6), 3.2, 4.4),
        (hip + Vec2::new(-2.0, 0.6), 6.0, 7.2),
        (mid + Vec2::new(-6.0, -0.4), 5.6, 8.6 + breath),
        (mid + Vec2::new(5.0, -0.5), 5.9, 9.2 + breath),
        (chest + Vec2::new(0.0, 0.2), 6.8, 8.8),
        (chest + Vec2::new(5.4, 0.8), 5.0, 6.6),
    ];
    let skin = pen.hull(batch, &body, 3, |_, v| belly.lerp(back, ease((v + 0.85) / 0.5)));
    if c.coat == 0 {
        let white = srgb(0.64, 0.61, 0.56);
        for (at, size, seed) in [(Vec2::new(0.22, 0.35), Vec2::new(0.1, 0.6), 1.0), (Vec2::new(0.52, 0.1), Vec2::new(0.09, 0.8), 2.6), (Vec2::new(0.8, 0.45), Vec2::new(0.06, 0.5), 4.1)] {
            pen.patch(batch, &skin, at, size, c.seed + seed, white);
        }
    }
    if slack > 0.05 {
        for k in [0, 1] {
            leg(k).draw(&pen, batch, belly.lerp(back, 0.85), sock);
        }
    }
    if lie > 0.4 {
        // The legs are folded under it.
        let k = ease((lie - 0.4) / 0.6);
        pen.hull(batch, &[(hip + Vec2::new(1.0, -7.0), 4.4 * k, 4.6 * k), (hip + Vec2::new(8.0, -9.5), 3.0 * k, 2.6 * k), (hip + Vec2::new(12.5, -11.0), 1.4 * k, 1.2 * k)], 2, |_, _| belly.lerp(back, 0.8));
        pen.hull(batch, &[(chest + Vec2::new(4.0, -8.2), 2.0 * k, 2.4 * k), (chest + Vec2::new(10.0, -10.2), 1.7 * k, 1.5 * k), (chest + Vec2::new(4.6, -11.3), 1.2 * k, 1.0 * k)], 2, |u, _| if u > 0.6 { sock } else { belly.lerp(back, 0.9) });
    }

    let nape = chest + Vec2::new(6.0, 3.4);
    let nod = gait.amount * 0.05 * (beat * 2.0 + 0.8).sin();
    let head = nape + Vec2::from_angle(p[1] + nod) * 17.5;
    let bow = nape.lerp(head, 0.5) + Vec2::new(-0.5, 0.7);
    pen.hull(batch, &[(chest + Vec2::new(1.5, 1.8), 4.6, 6.4), (nape, 3.8, 5.8), (bow, 3.1, 4.0), (head, 2.8, 2.9)], 2, |_, v| belly.lerp(back, ease((v + 1.1) / 0.5)));
    if c.bell && lie < 0.9 {
        let at = nape.lerp(head, 0.55) - Vec2::Y * 4.4;
        let swing = Vec2::from_angle(-PI * 0.5 + gait.amount * 0.35 * (beat * 2.0).sin()) * 2.6;
        pen.shape(batch, [at + swing + Vec2::new(-1.4, 0.0), at + swing + Vec2::new(1.4, 0.0), at + Vec2::new(0.8, 0.6), at + Vec2::new(-0.8, 0.6)], srgb(0.44, 0.32, 0.14), [0.8, 1.2, 1.0, 0.8]);
    }

    let skull = pen.part(head, 1.0, p[2] + 0.35 * ease(c.moo * 1.6));
    let flick = 0.3 * ((t * 1.1 + c.seed).sin() * 7.0 - 6.0).max(0.0) - 0.5 * p[3];
    let ear = |batch: &mut Batch, x: f32, c: Vec4| {
        let root = Vec2::new(x, 2.2);
        let tip = root + Vec2::from_angle(2.75 + flick) * 5.0;
        skull.hull(batch, &[(root, 0.6, 0.6), (root.lerp(tip, 0.55), 1.3, 1.3), (tip, 0.3, 0.3)], 1, |_, _| c);
    };
    ear(batch, 0.6, tone(back, 0.55));
    let gape = 2.2 * ease(c.moo * 1.6) + if c.mood == CowMood::Rest { 0.35 * (t * 5.2 + c.seed).sin().max(0.0) } else { 0.0 };
    skull.hull(batch, &[n(1.0, -2.0, 1.4, 1.2), (Vec2::new(6.0, -2.4 - gape * 0.6), 1.0, 0.9), (Vec2::new(10.0, -2.1 - gape), 0.9, 0.8)], 1, |_, _| tone(face, 0.8));
    skull.hull(batch, &[n(-1.4, 0.3, 2.4, 2.6), n(1.6, 0.4, 2.7, 2.9), n(6.0, -0.4, 2.0, 2.0), n(9.6, -0.7, 1.9, 1.6), n(11.0, -0.8, 1.4, 1.3)], 2, |u, _| if u > 0.78 { srgb(0.5, 0.36, 0.32) } else { face });
    let horn = srgb(0.62, 0.56, 0.44);
    skull.line(batch, Vec2::new(0.2, 2.6), Vec2::new(-0.2, 4.6), 1.0, horn);
    skull.line(batch, Vec2::new(-0.2, 4.6), Vec2::new(0.9, 6.0), 0.65, horn);
    ear(batch, -0.6, tone(back, 0.85));
    let dark = srgb(0.04, 0.035, 0.03);
    skull.shape(batch, [Vec2::new(2.6, 0.9), Vec2::new(3.7, 0.8), Vec2::new(3.6, 1.6), Vec2::new(2.8, 1.6)], dark, [1.0; 4]);
    skull.shape(batch, [Vec2::new(10.4, -0.6), Vec2::new(11.2, -0.6), Vec2::new(11.1, 0.0), Vec2::new(10.5, 0.0)], dark, [1.0; 4]);
}
