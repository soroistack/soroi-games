//! How a body answers to bullets, hits and blasts, and how it carries fear, wounds and the aim. Pure numbers, added on top of the pose.

use std::collections::HashMap;

use bevy::prelude::*;
use kickback_sim::{DT, HitZone, MAX_HEALTH, PlayerId, Soldier, Team, World};

use super::{bump, lerp, smooth};

/// A bullet further than this from the skin goes unnoticed.
const MISS_REACH: f32 = 60.0;
/// The rig is drawn smaller than its own units.
const RIG_SCALE: f32 = 0.84;
const STEP_SECONDS: f32 = 0.55;
const DODGE_SECONDS: f32 = 0.3;

pub struct Miss {
    /// The closest point of its path in the world.
    pub at: Vec2,
    pub dir: Vec2,
    /// 1 at the skin, 0 at `MISS_REACH`.
    pub near: f32,
}

pub struct Blow {
    pub at: Vec2,
    pub dir: Vec2,
    pub zone: HitZone,
    pub damage: f32,
}

pub struct Bang {
    pub at: Vec2,
    pub force: f32,
}

struct Track {
    pos: Vec2,
    vel: Vec2,
    /// None while nobody fits as the shooter.
    team: Option<Team>,
    passed: Vec<PlayerId>,
    alive: bool,
}

/// The bullets in the air, kept between frames, and whom they passed closely in this one.
#[derive(Default)]
pub struct Whizz {
    tracks: HashMap<u32, Track>,
    misses: HashMap<PlayerId, Vec<Miss>>,
}

impl Whizz {
    /// Call once per frame, before the soldiers.
    pub fn gather(&mut self, world: &World) {
        for list in self.misses.values_mut() {
            list.clear();
        }
        for track in self.tracks.values_mut() {
            track.alive = false;
        }
        for b in &world.bullets {
            let track = self.tracks.entry(b.id).or_insert_with(|| Track { pos: b.pos - b.vel * DT, vel: b.vel, team: None, passed: Vec::new(), alive: true });
            if track.team.is_none() {
                // Snapshots do not name the shooter: online the owner is 0 and the team is a guess.
                track.team = if b.owner != 0 { Some(b.team) } else { shooter_team(world, b.pos, b.vel) };
            }
            let from = track.pos;
            (track.pos, track.vel, track.alive) = (b.pos, b.vel, true);
            pass(&mut self.misses, world, track, from, b.pos);
        }
        // A bullet that is gone flew on for a part of a tick.
        let misses = &mut self.misses;
        self.tracks.retain(|_, track| {
            if !track.alive {
                let (from, to) = (track.pos, track.pos + track.vel * DT);
                pass(misses, world, track, from, to);
            }
            track.alive
        });
    }

    pub fn misses(&self, id: PlayerId) -> &[Miss] {
        self.misses.get(&id).map(Vec::as_slice).unwrap_or_default()
    }
}

/// The team of the soldier who aims along this path from behind the bullet.
fn shooter_team(world: &World, pos: Vec2, vel: Vec2) -> Option<Team> {
    let dir = vel.normalize_or_zero();
    let behind = |s: &Soldier| (pos - s.shoulder()).dot(dir);
    let fits = |s: &&Soldier| s.alive && behind(s) > -5.0 && (pos - s.shoulder()).perp_dot(dir).abs() < 12.0 + 0.06 * behind(s) && s.aim_dir().dot(dir) > 0.96;
    world.soldiers.iter().filter(fits).min_by(|a, b| behind(a).total_cmp(&behind(b))).map(|s| s.team)
}

fn pass(misses: &mut HashMap<PlayerId, Vec<Miss>>, world: &World, track: &mut Track, from: Vec2, to: Vec2) {
    let path = to - from;
    let long = path.length_squared();
    let Some(team) = track.team else { return };
    if long < 1.0 || path.dot(track.vel) <= 0.0 {
        return;
    }
    let along = |v: Vec2| (v - from).dot(path) / long;
    for s in world.soldiers.iter().filter(|s| s.alive && s.team != team) {
        let (feet, head) = (s.pos + Vec2::Y * 4.0, s.head_center());
        let middle = (feet + head) * 0.5;
        let u = along(middle);
        if !(0.0..1.0).contains(&u) || (from + path * u).distance_squared(middle) > 90.0 * 90.0 || track.passed.contains(&s.id) {
            continue;
        }
        let body = head - feet;
        let skin = |p: Vec2| feet + body * ((p - feet).dot(body) / body.length_squared().max(1.0)).clamp(0.0, 1.0);
        let at = from + path * along(skin(from + path * u)).clamp(0.0, 1.0);
        let near = 1.0 - (at.distance(skin(at)) - 5.0).max(0.0) / MISS_REACH;
        if near > 0.0 {
            track.passed.push(s.id);
            misses.entry(s.id).or_default().push(Miss { at, dir: path / long.sqrt(), near });
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Spring {
    x: f32,
    v: f32,
}

impl Spring {
    fn step(&mut self, speed: f32, damp: f32, dt: f32) {
        self.v -= (self.x * speed * speed + 2.0 * damp * speed * self.v) * dt;
        self.x += self.v * dt;
    }

    fn mirror(&mut self) {
        (self.x, self.v) = (-self.x, -self.v);
    }
}

/// What the soldier code knows of one soldier in this frame.
pub struct Feel<'a> {
    pub f: f32,
    pub pos: Vec2,
    pub vel: Vec2,
    pub grounded: bool,
    pub crouch: f32,
    pub prone: f32,
    pub run: f32,
    pub ads: f32,
    /// Local, up is positive.
    pub aim: f32,
    pub health: f32,
    pub bleed: f32,
    pub pinned: f32,
    pub seed: u32,
    pub misses: &'a [Miss],
    pub blows: &'a [Blow],
    pub bangs: &'a [Bang],
}

/// Offsets in local facing space, to add on top of the pose.
#[derive(Default, Clone, Copy)]
pub struct Twist {
    pub lean: f32,
    pub head: f32,
    pub hip: Vec2,
    pub shoulder: Vec2,
    pub gun: Vec2,
    pub gun_angle: f32,
    pub ankles: [Vec2; 2],
    /// The far hand goes to this spot from the hip, with this weight.
    pub hold: Option<(Vec2, f32)>,
    /// 0..1, the near hand lets go of the gun.
    pub arm_off: f32,
}

#[derive(Default, Clone)]
pub struct React {
    f: f32,
    lean: Spring,
    head: Spring,
    hip: [Spring; 2],
    gun: Spring,
    recoil: Spring,
    /// Slow rocking after a blast.
    sway: Spring,
    duck: f32,
    duck_to: f32,
    duck_left: f32,
    /// How used the soldier is to the bullets by now. A long burst no longer makes it jump.
    habit: f32,
    dread: f32,
    fear: f32,
    dodge_left: [f32; 2],
    dodge_way: f32,
    step_left: f32,
    step_foot: usize,
    step_way: f32,
    buckle: f32,
    buckle_left: f32,
    buckle_leg: usize,
    arm_off: f32,
    arm_left: f32,
    brace: f32,
    brace_to: f32,
    brace_left: f32,
    cover_left: f32,
    wound: Vec2,
    press_wait: f32,
    press_left: f32,
    hand: f32,
    hand_at: Vec2,
    /// While over 0 a hit has the body, near misses do nothing.
    shock_left: f32,
    weak: f32,
    aim: f32,
    calm: f32,
    ground: f32,
    breath: f32,
}

impl React {
    pub fn fear(&self) -> f32 {
        self.fear
    }

    pub fn step(&mut self, feel: &Feel, dt: f32) -> Twist {
        let dt = dt.min(0.05);
        // The push goes on in the same direction of the world when the soldier turns.
        if self.f * feel.f < 0.0 {
            self.hip[0].mirror();
            self.sway.mirror();
            self.step_way = -self.step_way;
            self.dodge_way = -self.dodge_way;
        }
        self.f = feel.f;
        for left in [&mut self.duck_left, &mut self.step_left, &mut self.buckle_left, &mut self.arm_left, &mut self.brace_left, &mut self.cover_left, &mut self.shock_left] {
            *left = (*left - dt).max(0.0);
        }
        for left in &mut self.dodge_left {
            *left = (*left - dt).max(0.0);
        }
        if self.press_wait > 0.0 {
            self.press_wait -= dt;
        } else {
            self.press_left = (self.press_left - dt).max(0.0);
        }

        let still = (1.0 - feel.run) * (1.0 - feel.vel.x.abs() / 160.0).max(0.0);
        for blow in feel.blows {
            self.take(blow, feel, still);
        }
        if self.shock_left <= 0.0 {
            for miss in feel.misses {
                self.dodge(miss, feel, still);
            }
        }
        for bang in feel.bangs {
            self.shake(bang, feel);
        }
        self.settle(feel, dt);
        self.pose(feel, still)
    }

    fn take(&mut self, blow: &Blow, feel: &Feel, still: f32) {
        let k = (blow.damage / 42.0).clamp(0.35, 1.6);
        let push = blow.dir.x * feel.f;
        let way = if push < 0.0 { -1.0 } else { 1.0 };
        let local = vec2((blow.at.x - feel.pos.x) * feel.f, blow.at.y - feel.pos.y) / RIG_SCALE;
        let from_hip = local.y - lerp(23.0, 13.0, feel.crouch);
        self.shock_left = 0.3;
        self.dread = (self.dread + 0.3 * k).min(1.0);
        match blow.zone {
            HitZone::Head => {
                self.head.v -= 13.0 * push * k;
                self.lean.v -= 3.4 * push * k;
                self.hip[0].v += 22.0 * push * k;
                self.wound = vec2(3.6, 14.5);
            }
            HitZone::Torso => {
                // From the front the chest folds round the hit while the hips go back. From behind the hips are thrown forward and the head stays behind.
                self.hip[0].v += 62.0 * push * k;
                self.hip[1].v -= 16.0 * k;
                self.lean.v -= if push < 0.0 { 4.2 * k } else { 3.4 * k };
                self.head.v += if push < 0.0 { -5.5 * k } else { 6.0 * k };
                self.gun.v -= 3.0 * k;
                self.wound = vec2(if push < 0.0 { 3.8 } else { 1.0 }, from_hip.clamp(2.0, 8.5));
                // High on the side the gun is held: the arm or the gun took it.
                if push < 0.0 && from_hip > 5.5 {
                    self.gun.v += if from_hip > 8.0 { -11.0 } else { 11.0 } * k;
                    self.recoil.v -= 48.0 * k;
                    if blow.damage > 45.0 {
                        self.arm_left = 0.3;
                    }
                }
            }
            HitZone::Legs => {
                if self.buckle < 0.1 {
                    self.buckle_leg = 1 - self.buckle_leg;
                }
                self.buckle_left = 0.14 + 0.1 * k;
                self.hip[0].v += 26.0 * push * k;
                self.hip[1].v -= 52.0 * k;
                self.lean.v -= 2.4 * k;
                self.wound = vec2(3.0, -5.0);
            }
        }
        if self.step_left <= 0.0 && still > 0.2 && blow.damage > 12.0 {
            self.step_left = STEP_SECONDS;
            self.step_way = way * k.min(1.2);
            self.step_foot = if blow.zone == HitZone::Legs { 1 - self.buckle_leg } else { 1 - self.step_foot };
        }
        if blow.damage > 12.0 {
            (self.press_wait, self.press_left) = (0.24, 0.8);
        }
    }

    fn dodge(&mut self, miss: &Miss, feel: &Feel, still: f32) {
        let top = lerp(40.0, 27.0, feel.crouch);
        let height = (miss.at.y - feel.pos.y) / top;
        let fresh = miss.near * (1.0 - 0.72 * self.habit);
        self.habit = (self.habit + 0.2 * miss.near).min(1.0);
        self.dread = (self.dread + 0.22 * miss.near).min(1.0);
        if height < 0.38 && feel.prone < 0.3 {
            let foot = (miss.at.x as i32 as u32).wrapping_add(feel.seed) as usize % 2;
            if self.dodge_left == [0.0; 2] && still > 0.3 && miss.near > 0.4 {
                self.dodge_left[foot] = DODGE_SECONDS;
                self.dodge_way = miss.dir.x.signum() * feel.f;
            }
            self.duck_to = self.duck_to.max(0.3 * fresh);
        } else {
            let deep = if height > 0.68 { 1.0 } else { 0.62 };
            self.duck_to = (0.5 * self.duck_to + deep * fresh).max(self.duck_to).min(1.0);
        }
        self.duck_left = self.duck_left.max(0.16 + 0.34 * fresh);
        self.lean.v -= 0.8 * fresh * miss.dir.x * feel.f;
    }

    fn shake(&mut self, bang: &Bang, feel: &Feel) {
        let from = feel.pos + Vec2::Y * 20.0 - bang.at;
        let k = smooth(1.0 - from.length() / (320.0 * bang.force)) * bang.force.min(1.3);
        if k < 0.03 {
            return;
        }
        let side = if from.x * feel.f < 0.0 { -1.0 } else { 1.0 };
        self.lean.v -= 2.6 * side * k;
        self.hip[0].v += 34.0 * side * k;
        self.sway.v -= 0.42 * side * k;
        self.brace_to = self.brace_to.max(k.min(1.0));
        self.brace_left = self.brace_left.max(0.25 + 0.45 * k);
        self.dread = (self.dread + 0.7 * k).min(1.0);
        if k > 0.4 {
            self.cover_left = 0.35 + 0.35 * k;
        }
    }

    fn settle(&mut self, feel: &Feel, dt: f32) {
        self.lean.v = self.lean.v.clamp(-9.0, 9.0);
        self.head.v = self.head.v.clamp(-20.0, 20.0);
        self.gun.v = self.gun.v.clamp(-18.0, 18.0);
        self.recoil.v = self.recoil.v.clamp(-80.0, 80.0);
        for hip in &mut self.hip {
            hip.v = hip.v.clamp(-110.0, 110.0);
        }
        let parts = (dt / 0.008).ceil().max(1.0);
        let h = dt / parts;
        for _ in 0..parts as u32 {
            self.lean.step(9.5, 0.55, h);
            self.head.step(15.0, 0.5, h);
            self.hip[0].step(10.0, 0.65, h);
            self.hip[1].step(11.0, 0.6, h);
            self.gun.step(14.0, 0.42, h);
            self.recoil.step(14.0, 0.6, h);
            self.sway.step(3.4, 0.16, h);
        }

        let ease = |v: &mut f32, to: f32, rate: f32| *v += (to - *v) * (1.0 - (-rate * dt).exp());
        // Down at once, up slowly and with care.
        if self.duck_left <= 0.0 {
            self.duck_to = (self.duck_to - 0.9 * dt).max(0.0);
        }
        let rate = if self.duck_to > self.duck { 27.0 } else { 5.0 };
        ease(&mut self.duck, self.duck_to, rate);
        if self.brace_left <= 0.0 {
            self.brace_to = (self.brace_to - 1.1 * dt).max(0.0);
        }
        let rate = if self.brace_to > self.brace { 24.0 } else { 6.0 };
        ease(&mut self.brace, self.brace_to, rate);
        self.habit = (self.habit - 0.14 * dt).max(0.0);
        self.dread = (self.dread - 0.24 * dt).max(0.0);
        ease(&mut self.fear, self.dread.max(0.9 * feel.pinned.clamp(0.0, 1.0)), 6.0);

        let limping = if self.buckle_left > 0.0 { (1.0, 24.0) } else { (0.0, 5.5) };
        ease(&mut self.buckle, limping.0, limping.1);
        ease(&mut self.arm_off, (self.arm_left > 0.0) as u8 as f32, if self.arm_left > 0.0 { 20.0 } else { 7.0 });

        let hurt = smooth(1.0 - feel.health / (0.55 * MAX_HEALTH)).max(if feel.bleed > 0.0 { 0.35 } else { 0.0 });
        ease(&mut self.weak, hurt, 1.8);
        ease(&mut self.aim, feel.aim, lerp(9.0, 4.0, self.weak));
        let rate = if feel.ads > self.calm { 1.3 } else { 5.0 };
        ease(&mut self.calm, feel.ads, rate);
        ease(&mut self.ground, feel.grounded as u8 as f32, 16.0);
        self.breath = (self.breath + (1.5 + 1.8 * self.fear + 2.0 * self.weak) * dt) % std::f32::consts::TAU;

        let covering = self.cover_left > 0.0;
        let pressing = self.press_wait <= 0.0 && self.press_left > 0.0 && feel.ads < 0.4;
        let spot = if covering { vec2(6.0, 16.0) } else { self.wound };
        if covering || pressing {
            self.hand_at = if self.hand < 0.03 { spot } else { self.hand_at.lerp(spot, 1.0 - (-18.0 * dt).exp()) };
            ease(&mut self.hand, 1.0, 15.0);
        } else {
            ease(&mut self.hand, 0.0, 6.5);
        }
    }

    fn pose(&self, feel: &Feel, still: f32) -> Twist {
        let (duck, fear, weak, brace) = (self.duck, self.fear, self.weak, self.brace);
        let up = 1.0 - feel.prone;
        let held = up * self.ground;
        let slow = 1.0 - 0.7 * feel.run;
        let raised = self.aim.clamp(0.0, 1.2) * slow;
        let lowered = (-self.aim).clamp(0.0, 1.2) * slow;

        let depth = (0.35 + 0.45 * fear + 1.1 * weak) * (1.0 - 0.75 * self.calm) * slow;
        let phase = self.breath + (feel.seed % 64) as f32 * 1.7;
        let (chest, muzzle) = (phase.sin() * depth, (phase - 0.7).sin() * depth);

        let lean = self.lean.x + self.sway.x - 0.2 * duck - 0.06 * fear - 0.17 * weak - 0.2 * brace - 0.1 * self.buckle + 0.05 * raised - 0.08 * lowered - 0.05 * feel.ads * slow + 0.012 * chest;
        let head = self.head.x - 0.4 * duck - 0.05 * fear - 0.13 * weak - 0.32 * brace + 0.02 * chest + (self.aim - feel.aim).clamp(-0.6, 0.6) * 0.5 * weak;

        // The knees only give so far, less in a crouch. The rest of the drop is lost softly.
        let room = lerp(9.0, 3.2, feel.crouch);
        let drop = 3.6 * duck + 1.1 * fear + 1.5 * weak + 3.6 * brace + 4.4 * self.buckle + 1.7 * raised + 2.4 * lowered + 0.9 * feel.ads * slow - self.hip[1].x;
        let drop = if drop > 0.0 { room * (1.0 - (-drop / room).exp()) } else { drop.max(-1.0) };
        let shift = self.hip[0].x + 7.0 * self.sway.x - 2.6 * raised + 1.7 * lowered + 1.6 * feel.ads * slow;

        let mut ankles = [Vec2::ZERO; 2];
        let t = 1.0 - self.step_left / STEP_SECONDS;
        let out = smooth(t / 0.32) * (1.0 - smooth((t - 0.6) / 0.4));
        ankles[self.step_foot] += vec2(6.5 * self.step_way * out, 2.8 * bump(t, 0.0, 0.32) + 1.6 * bump(t, 0.6, 1.0)) * still;
        ankles[self.buckle_leg] += vec2(-2.6, 1.4) * self.buckle * still;
        for (ankle, left) in ankles.iter_mut().zip(self.dodge_left) {
            *ankle += vec2(2.4 * self.dodge_way, 5.0) * bump(1.0 - left / DODGE_SECONDS, 0.0, 1.0);
        }

        let lean = lean.clamp(-0.7, 0.45) * up;
        let hand = self.hand * up * if self.cover_left > 0.0 { 1.0 } else { 1.0 - feel.ads };
        let free = 1.0 - 0.7 * feel.ads;
        Twist {
            lean,
            head: head.clamp(-0.65, 0.6) * lerp(1.0, 0.4, feel.prone),
            hip: vec2(shift.clamp(-6.0, 6.0) * held, -drop * up * lerp(0.35, 1.0, self.ground)),
            shoulder: vec2(0.5 * duck + 0.4 * brace, 1.3 * duck + 0.5 * fear + 1.4 * brace + 0.35 * chest) * up,
            gun: vec2(self.recoil.x.clamp(-4.0, 4.0) - (0.8 * duck + 1.6 * brace) * free, 0.3 * muzzle - (0.8 * duck + 0.7 * weak) * free) * up,
            gun_angle: (self.gun.x + 0.22 * brace * free - 0.06 * weak * free + 0.009 * muzzle).clamp(-0.7, 0.7) * lerp(1.0, 0.25, feel.prone),
            ankles: ankles.map(|a| vec2(a.x, a.y.max(0.0)) * held),
            // Spots over the hip go along with the chest.
            hold: (hand > 0.01).then(|| (if self.hand_at.y > 0.0 { Vec2::from_angle(lean).rotate(self.hand_at) } else { self.hand_at }, hand)),
            arm_off: self.arm_off * up,
        }
    }
}
