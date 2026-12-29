//! Small things a soldier does with the free hand, the head and the shoulders while nobody shoots at it.

use bevy::prelude::*;

use super::{bump, face::noise, smooth};

/// What the gestures need to know about the soldier. Points are in local space, from the shoulder.
pub struct Mood {
    /// Standing with nothing to do for a while.
    pub calm: bool,
    /// Seconds standing still.
    pub still: f32,
    pub seed: u32,
    /// The team just took a base or the round.
    pub won: bool,
    pub killed: bool,
    /// The trigger is pulled on an empty gun.
    pub dry: bool,
    /// The fight ended some seconds ago.
    pub after_fight: bool,
    /// Out of breath, and cold through.
    pub tired: bool,
    pub cold: bool,
    /// The nearest teammate, only when near.
    pub mate: Option<Vec2>,
    /// Shooting, reloading or climbing: stop at once.
    pub busy: bool,
}

/// What a gesture adds to the pose. Hands are from the shoulder with a weight each, the rest is added.
#[derive(Default, Clone, Copy)]
pub struct Move {
    pub hand: Vec2,
    pub hand_w: f32,
    pub near: Vec2,
    pub near_w: f32,
    pub lean: f32,
    pub head: f32,
    pub hip: Vec2,
    pub gun_angle: f32,
    pub gun: Vec2,
}

impl Move {
    fn faded(self, k: f32) -> Move {
        Move {
            hand_w: self.hand_w * k,
            near_w: self.near_w * k,
            lean: self.lean * k,
            head: self.head * k,
            hip: self.hip * k,
            gun_angle: self.gun_angle * k,
            gun: self.gun * k,
            ..self
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    WipeBrow,
    Straighten,
    CheckMag,
    RollShoulders,
    LookBack,
    ScratchNeck,
    ShakeHand,
    TapMate,
    ThumbUp,
    FistPump,
    Nod,
    CatchBreath,
    WarmHand,
}

const IDLE: [Kind; 7] = [Kind::WipeBrow, Kind::LookBack, Kind::CheckMag, Kind::RollShoulders, Kind::Straighten, Kind::ScratchNeck, Kind::ShakeHand];
/// How far the hand goes to a mate, a bit less than the whole arm.
const TAP_REACH: f32 = 18.5;

#[derive(Default, Clone)]
pub struct Gestures {
    now: Option<Kind>,
    /// Seconds into the gesture, and its pace for this one time.
    age: f32,
    pace: f32,
    last: Option<Kind>,
    /// The next one, and the seconds until it starts. Soldiers of a squad do not move as one.
    next: Option<(Kind, f32)>,
    /// Seconds until the next idle one.
    wait: f32,
    count: u32,
    /// Where the mate stood at the start, so the hand does not chase it.
    mate: Vec2,
    /// won, killed, dry and after_fight of the last frame.
    was: [bool; 4],
    out: Move,
}

impl Gestures {
    pub fn step(&mut self, mood: &Mood, dt: f32) -> Move {
        let news = [mood.won, mood.killed, mood.dry, mood.after_fight];
        let began: [bool; 4] = std::array::from_fn(|i| news[i] && !self.was[i]);
        self.was = news;
        if mood.busy {
            (self.now, self.next) = (None, None);
            self.wait = 1.5;
            return self.rest(dt);
        }

        let luck = noise(mood.seed, self.count.wrapping_add(self.last.map_or(0, |k| k as u32 * 31)));
        let fresh = |picks: [Kind; 2]| if Some(picks[0]) == self.last { picks[1] } else { picks[0] };
        let answer = match began {
            [true, ..] => Some((fresh([Kind::FistPump, Kind::ThumbUp]), 0.1 + 0.4 * luck)),
            [_, _, true, _] => Some((fresh([Kind::CheckMag, Kind::Nod]), 0.15)),
            [_, true, ..] => Some((fresh([Kind::Nod, Kind::RollShoulders]), 0.35 + 0.3 * luck)),
            [.., true] => {
                let relief = [[Kind::WipeBrow, Kind::ShakeHand], [Kind::ShakeHand, Kind::Straighten], [Kind::RollShoulders, Kind::WipeBrow]];
                Some((fresh(relief[(luck * 2.99) as usize]), 0.2 + 2.2 * luck))
            }
            _ => None,
        };
        if let Some(answer) = answer {
            self.next = Some(answer);
            if mood.won && self.now != Some(Kind::FistPump) {
                self.now = None;
            }
        }

        if !mood.calm {
            self.wait = 0.8 + 5.0 * luck;
        } else if self.now.is_none() && self.next.is_none() {
            // Someone who has stood for long has settled and fidgets less.
            self.wait -= dt * if mood.still > 30.0 { 0.6 } else { 1.0 };
            if self.wait <= 0.0 {
                self.next = Some((self.idle(mood, luck), 0.0));
            }
        }

        if let Some((kind, left)) = &mut self.next {
            *left -= dt;
            if *left <= 0.0 && self.now.is_none() && self.out.hand_w.max(self.out.near_w) < 0.05 {
                (self.now, self.last) = (Some(*kind), Some(*kind));
                self.next = None;
                self.age = 0.0;
                self.count = self.count.wrapping_add(1);
                self.pace = 0.88 + 0.26 * noise(mood.seed, self.count + 700);
                self.wait = 5.0 + 7.0 * noise(mood.seed, self.count + 900);
                self.mate = mood.mate.unwrap_or(vec2(14.0, 0.0));
            }
        }

        let Some(kind) = self.now else { return self.rest(dt) };
        self.age += dt * self.pace;
        let u = self.age / seconds(kind);
        if u >= 1.0 {
            self.now = None;
            return self.rest(dt);
        }
        self.out = pose(kind, u, self.age, self.mate);
        self.out
    }

    fn rest(&mut self, dt: f32) -> Move {
        self.out = self.out.faded((-25.0 * dt).exp());
        self.out
    }

    fn idle(&self, mood: &Mood, luck: f32) -> Kind {
        if mood.tired && self.last != Some(Kind::CatchBreath) {
            return Kind::CatchBreath;
        }
        if mood.cold && self.last != Some(Kind::WarmHand) && noise(mood.seed, self.count + 500) < 0.5 {
            return Kind::WarmHand;
        }
        if let Some(mate) = mood.mate
            && noise(mood.seed, self.count + 300) < 0.45
        {
            let kind = match mate {
                m if m.x < 0.0 => Kind::LookBack,
                m if m.length() < TAP_REACH + 3.0 && m.y.abs() < 10.0 => Kind::TapMate,
                _ => Kind::ThumbUp,
            };
            if Some(kind) != self.last {
                return kind;
            }
        }
        let i = (luck * 6.99) as usize;
        if Some(IDLE[i]) == self.last { IDLE[(i + 1) % IDLE.len()] } else { IDLE[i] }
    }
}

fn seconds(kind: Kind) -> f32 {
    match kind {
        Kind::WipeBrow => 2.1,
        Kind::Straighten => 1.8,
        Kind::CheckMag => 2.3,
        Kind::RollShoulders => 2.0,
        Kind::LookBack => 2.6,
        Kind::ScratchNeck => 2.2,
        Kind::ShakeHand => 1.9,
        Kind::TapMate => 1.5,
        Kind::ThumbUp => 1.6,
        Kind::FistPump => 1.4,
        Kind::Nod => 1.1,
        Kind::CatchBreath => 3.2,
        Kind::WarmHand => 2.4,
    }
}

/// 0 at both ends, 1 between `a` and `b`.
fn hold(u: f32, a: f32, b: f32) -> f32 {
    smooth(u / a) * (1.0 - smooth((u - b) / (1.0 - b)))
}

/// `u` is 0..1 through the gesture, `t` its seconds. The first fifth is a small move the other way.
fn pose(kind: Kind, u: f32, t: f32, mate: Vec2) -> Move {
    let ready = bump(u, 0.0, 0.24);
    match kind {
        Kind::WipeBrow => {
            let w = hold(u, 0.3, 0.72);
            let wipe = smooth((u - 0.34) / 0.32);
            Move {
                hand: vec2(7.4, 6.8).lerp(vec2(2.6, 8.2), wipe) + vec2(0.0, 0.8 * bump(u, 0.34, 0.66)),
                hand_w: w,
                head: 0.14 * w - 0.06 * ready,
                lean: 0.04 * w,
                gun_angle: -0.28 * w,
                gun: vec2(0.0, -1.4) * w,
                ..default()
            }
        }
        Kind::Straighten => {
            let w = hold(u, 0.28, 0.74);
            let tug = bump(u, 0.34, 0.5) + 0.7 * bump(u, 0.52, 0.68);
            Move { hand: vec2(6.4, 8.6 - 1.3 * tug), hand_w: w, head: 0.05 * w - 0.13 * tug, gun_angle: -0.2 * w, gun: vec2(0.0, -1.0) * w, ..default() }
        }
        Kind::CheckMag => {
            let w = hold(u, 0.26, 0.78);
            let tap = bump(u, 0.58, 0.68) + bump(u, 0.68, 0.78);
            Move {
                hand: vec2(9.0, -4.6 + 1.5 * tap),
                hand_w: w,
                head: -0.24 * w + 0.05 * ready,
                lean: -0.04 * w,
                gun_angle: 0.34 * w + 0.03 * tap,
                gun: vec2(-1.0, 0.4) * w + vec2(0.0, 0.4) * tap,
                ..default()
            }
        }
        Kind::RollShoulders => {
            let (up, back) = (bump(u, 0.08, 0.6), bump(u, 0.3, 0.95));
            Move { lean: 0.09 * back - 0.05 * up, head: 0.1 * back - 0.12 * up, hip: vec2(0.0, 0.4) * up, gun: vec2(-1.2 * back, 1.6 * up - 0.6 * back), gun_angle: -0.1 * back, ..default() }
        }
        Kind::LookBack => {
            let w = hold(u, 0.26, 0.72);
            let twist = 0.05 * bump(u, 0.4, 0.7);
            Move { lean: 0.09 * w - 0.03 * ready, head: (0.3 + twist) * w - 0.08 * ready, hip: vec2(-0.7, 0.0) * w, gun_angle: -0.22 * w, gun: vec2(-0.8, -0.8) * w, ..default() }
        }
        Kind::ScratchNeck => {
            let w = hold(u, 0.28, 0.76);
            let scratch = (t * 19.0).sin() * hold(((u - 0.3) / 0.44).clamp(0.0, 1.0), 0.2, 0.8);
            Move { hand: vec2(-0.9, 4.6) + vec2(0.4, 0.9) * scratch, hand_w: w, head: -0.2 * w + 0.06 * ready, lean: -0.03 * w, gun_angle: -0.26 * w, gun: vec2(0.0, -1.2) * w, ..default() }
        }
        Kind::ShakeHand => {
            let w = hold(u, 0.24, 0.76);
            let shake = (t * 24.0).sin() * hold(((u - 0.24) / 0.42).clamp(0.0, 1.0), 0.15, 0.4);
            Move { near: vec2(6.5, -11.0) + vec2(0.7, 1.7) * shake, near_w: w, head: -0.14 * w, lean: -0.02 * w, gun_angle: -0.3 * w, gun: vec2(0.0, -1.0) * w, ..default() }
        }
        Kind::TapMate => {
            let w = hold(u, 0.3, 0.7);
            let tap = bump(u, 0.36, 0.5) + bump(u, 0.52, 0.66);
            let to = (mate + vec2(-2.0, 1.5)).clamp_length_max(TAP_REACH);
            Move { hand: to + vec2(-1.6, 1.8) * tap, hand_w: w, lean: 0.03 * ready - 0.07 * w, head: 0.06 * w, hip: vec2(0.8, 0.0) * w, gun_angle: -0.3 * w, gun: vec2(0.0, -1.2) * w, ..default() }
        }
        Kind::ThumbUp => {
            let w = hold(u, 0.24, 0.72);
            let push = bump(u, 0.26, 0.48);
            Move { hand: vec2(12.5 + 1.6 * push, 8.0 + 0.8 * push), hand_w: w, head: 0.05 * w - 0.09 * bump(u, 0.4, 0.64), gun_angle: -0.22 * w, gun: vec2(0.0, -0.8) * w, ..default() }
        }
        Kind::FistPump => {
            let w = hold(u, 0.2, 0.7);
            // Out in front, then pulled in hard beside the hip.
            let pull = smooth((u - 0.24) / 0.13);
            let dig = bump(u, 0.26, 0.56);
            Move {
                hand: vec2(11.5, 1.5).lerp(vec2(3.6, -7.0), pull) + vec2(0.0, 1.0 * bump(u, 0.46, 0.64)),
                hand_w: w,
                lean: 0.04 * ready - 0.08 * dig,
                head: 0.05 * ready - 0.1 * dig,
                hip: vec2(0.0, -1.1) * dig,
                gun_angle: -0.2 * w,
                gun: vec2(0.0, -0.8) * w,
                ..default()
            }
        }
        Kind::CatchBreath => {
            // Bent over with a hand on the knee, the back goes up and down.
            let w = hold(u, 0.22, 0.78);
            let heave = (t * 5.4).sin() * w;
            Move {
                hand: vec2(9.0, -14.5) + vec2(0.0, 0.5) * heave,
                hand_w: w,
                lean: 0.05 * ready - 0.4 * w + 0.035 * heave,
                head: -0.12 * w + 0.07 * heave,
                hip: vec2(-1.6, -2.6) * w,
                gun_angle: -0.5 * w,
                gun: vec2(-1.0, -2.6) * w,
                ..default()
            }
        }
        Kind::WarmHand => {
            // The fist at the mouth, and two breaths into it.
            let w = hold(u, 0.24, 0.76);
            let blow = bump(u, 0.3, 0.5) + bump(u, 0.52, 0.72);
            let rub = (t * 15.0).sin() * (1.0 - blow.min(1.0));
            Move { hand: vec2(7.4, 4.6) + vec2(0.35, 0.2) * rub, hand_w: w, lean: -0.05 * w, head: -0.16 * w - 0.04 * blow, gun_angle: -0.3 * w, gun: vec2(0.0, -1.3) * w, ..default() }
        }
        Kind::Nod => {
            let (breath, nod) = (bump(u, 0.0, 0.5), bump(u, 0.35, 0.9));
            Move { head: 0.05 * breath - 0.14 * nod, lean: 0.02 * breath - 0.02 * nod, gun: vec2(0.0, 0.6 * breath - 0.8 * nod), gun_angle: -0.06 * nod, ..default() }
        }
    }
}
