//! How a body uses the ground: bent over in a trench, close behind cover, up out of it to shoot, on all fours up a bank.
//! It only bends the picture. The sim still hits the soldier where he stands, so nothing here takes the head down by much.

use bevy::prelude::*;
use kickback_sim::{Map, climb::ClimbKind};

use super::{Posture, bump, lerp, smooth};

/// Seconds between two looks at the ground.
const LOOK_EVERY: f32 = 0.12;
/// How far to each side the walls of a trench count.
const SIDES: [f32; 4] = [20.0, 40.0, 62.0, 88.0];
/// The top of the head of a man who stands.
const HEAD_TOP: f32 = 46.0;
const CREST_SECONDS: f32 = 0.55;

pub struct Around<'a> {
    pub map: &'a Map,
    pub pos: Vec2,
    pub f: f32,
    pub seed: u32,
    pub run: f32,
    pub crouch: f32,
    pub prone: f32,
    pub grounded: bool,
    /// Of the ground, uphill ahead is over 0.
    pub slope: f32,
    /// Speed along the way he looks.
    pub ahead: f32,
    pub phase: f32,
    /// Aims, shoots or just did.
    pub ready: bool,
    /// Nothing to shoot at.
    pub calm: bool,
    pub climb: Option<ClimbKind>,
    pub fear: f32,
}

#[derive(Default, Clone)]
pub struct Ground {
    wait: f32,
    /// How deep he stands under the ground on both sides.
    sunk: f32,
    /// The world x of the face of low cover ahead, and its top.
    cover: Option<Vec2>,
    /// Nothing overhead.
    open: bool,
    /// How much each posture has the body, 0..1.
    trench: f32,
    behind: f32,
    up: f32,
    bank: f32,
    drop: f32,
    clock: f32,
    crest: f32,
    was: Option<ClimbKind>,
}

impl Ground {
    pub fn open(&self) -> bool {
        self.open
    }

    fn look(&mut self, a: &Around) {
        let side = |way: f32| SIDES.iter().map(|d| a.map.ground_height(a.pos.x + way * d)).fold(f32::MIN, f32::max) - a.pos.y;
        self.sunk = side(-1.0).min(side(1.0));
        let head = a.pos + Vec2::Y * 44.0;
        self.open = !a.map.indoors(a.pos.x) && a.map.raycast(head, head + Vec2::Y * 260.0).is_none();
        let chest = a.pos + Vec2::Y * 11.0;
        self.cover = a
            .map
            .raycast(chest, chest + Vec2::X * a.f * 32.0)
            .filter(|hit| hit.normal.y < 0.6 && a.map.raycast(head, head + Vec2::X * a.f * 38.0).is_none())
            .and_then(|hit| {
                let x = hit.point.x + a.f * 3.0;
                a.map.floor_ray(vec2(x, a.pos.y + 44.0), vec2(x, a.pos.y + 11.0)).map(|top| vec2(hit.point.x, top.point.y))
            });
    }

    pub fn step(&mut self, a: &Around, fresh: bool, dt: f32) -> Posture {
        self.wait -= dt;
        if fresh {
            *self = Ground { wait: 0.0, clock: a.seed as f32 * 2.3, ..default() };
        }
        if self.wait <= 0.0 {
            self.look(a);
            self.wait = LOOK_EVERY * (0.8 + 0.4 * ((a.seed % 7) as f32 / 7.0));
        }
        let ease = |v: &mut f32, to: f32, rate: f32| *v += (to - *v) * (1.0 - (-rate * dt).exp());
        let on = a.grounded as u8 as f32 * (1.0 - a.prone);

        // Heads down below the edge. In a deep one there is less need to.
        let deep = smooth((self.sunk - 14.0) / 12.0) * (1.0 - 0.5 * smooth((self.sunk - 52.0) / 20.0)) * (1.0 - smooth((self.sunk - 95.0) / 40.0));
        let bends = if a.ready { 0.5 * a.run } else { lerp(0.75, 1.0, a.run) };
        ease(&mut self.trench, deep * bends * on * (1.0 - 0.75 * a.crouch), if a.ready { 11.0 } else { 6.0 });

        let near = self.cover.map(|c| (smooth((30.0 - (c.x - a.pos.x) * a.f) / 12.0), c.y - a.pos.y)).filter(|c| (12.0..44.0).contains(&c.1));
        let (close, high) = near.unwrap_or((0.0, 0.0));
        ease(&mut self.behind, close * on * (1.0 - 0.85 * a.run), 8.0);
        ease(&mut self.up, if a.ready { 1.0 } else if a.calm { 0.0 } else { 0.55 }, if a.ready { 12.0 } else { 4.5 });
        if near.is_some() {
            ease(&mut self.drop, (HEAD_TOP - high).clamp(0.0, 7.0) * smooth((high - 17.0) / 9.0) * (1.0 - a.crouch), 9.0);
        }

        self.clock += dt;
        // Up for a short look now and then, less often under fire.
        let look = bump(self.clock % 6.5, 0.0, 1.7) * (1.0 - self.up) * (1.0 - 0.7 * a.fear.min(1.0));

        let climbs = smooth((a.slope - 0.5) / 0.45) * smooth(a.ahead / 60.0);
        ease(&mut self.bank, climbs * on * if a.ready { 0.35 } else { 1.0 }, 9.0);
        let down = smooth((-a.slope - 0.45) / 0.5) * smooth(a.ahead / 60.0) * on;

        // Over the edge of a trench he comes up low and only then stands.
        if self.was.is_some_and(|k| matches!(k, ClimbKind::Mount | ClimbKind::PullUp)) && a.climb.is_none() {
            self.crest = 1.0;
        }
        self.was = a.climb;
        self.crest = (self.crest - dt / CREST_SECONDS).max(0.0);
        let t = 1.0 - self.crest;
        let crest = smooth(t / 0.2) * (1.0 - smooth((t - 0.25) / 0.75)) * on * if a.ready { 0.5 } else { 1.0 };

        let (w, r) = (self.trench, a.run);
        let trench = Posture {
            hip: vec2(-0.6 * r, -2.4 - 1.8 * r) * w,
            lean: -(0.14 + 0.26 * r) * w,
            // Bent over he still looks ahead, not at his boots.
            head: (0.1 + 0.2 * r) * w,
            shoulder: vec2(0.3, 0.5) * w,
            gun: vec2(-1.2, -1.0) * w,
            ..default()
        };
        let (w, tucked) = (self.behind, 1.0 - self.up);
        let cover = Posture {
            hip: (vec2(1.6, -self.drop * (1.0 - 0.8 * look)) * tucked + vec2(2.2, 0.0) * self.up) * w,
            lean: (-0.2 * tucked * (1.0 - 0.5 * look) - 0.09 * self.up) * w,
            head: (-0.06 * tucked + 0.18 * look + 0.03 * self.up) * w,
            shoulder: vec2(0.4, 0.7) * tucked * w,
            // The barrel stands up along the wall and not through it.
            gun: vec2(-3.6, 0.6) * tucked * w,
            gun_angle: 0.75 * tucked * w,
            ..default()
        };
        // The free hand takes hold of the ground ahead, lets it pass, and reaches out again.
        let u = (a.phase * 2.0).rem_euclid(1.0);
        let hold = if u < 0.65 { lerp(18.0, 8.5, u / 0.65) } else { lerp(8.5, 18.0, smooth((u - 0.65) / 0.35)) };
        let lift = 4.0 * bump(u, 0.62, 1.0);
        let k = self.bank;
        let bank = Posture {
            hip: vec2(1.6, -3.0) * k + vec2(-1.2, -2.0) * down,
            lean: -0.36 * k + 0.15 * down,
            head: 0.24 * k - 0.05 * down,
            hand: Some((vec2(hold, hold * a.slope + 1.5 + lift), 0.95 * k)).filter(|h| h.1 > 0.02),
            ..default()
        };
        let over = Posture {
            hip: vec2(1.4, -6.0) * crest,
            lean: -0.46 * crest,
            head: 0.3 * crest,
            hand: Some((vec2(11.0, 11.0 * a.slope + 1.5), smooth((0.55 - t) / 0.2) * crest)).filter(|h| h.1 > 0.02),
            ..default()
        };
        trench + cover + bank + over
    }
}
