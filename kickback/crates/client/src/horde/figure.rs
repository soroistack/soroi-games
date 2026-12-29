//! How one of the dead looks: a pose made of a few bones, and the flesh and cloth over them.

use std::f32::consts::TAU;

use bevy::prelude::*;
use kickback_sim::horde::dead::{ARM, ARMS, Act, HEAD, Kind, LEG};

use crate::fx::{Batch, srgb, tone};

const PLAIN: [[f32; 2]; 4] = [[0.5, 0.5]; 4];
/// Half of a leg or an arm.
const SHIN: f32 = 10.3;
const FOREARM: f32 = 8.6;

pub(super) fn luck(k: i32) -> f32 {
    ((k as f32 * 12.9898).sin() * 43758.547).fract().abs()
}

/// Bones of a body, x to the front and y up from the feet, for a body of size 1. The far side comes first.
#[derive(Clone, Copy)]
pub(super) struct Pose {
    hip: Vec2,
    neck: Vec2,
    head: Vec2,
    nod: f32,
    feet: [Vec2; 2],
    hands: [Vec2; 2],
}

/// Farthest a foot gets to the front, and the part of a stride it stands on the ground.
fn gait(kind: Kind) -> (f32, f32) {
    match kind {
        Kind::Runner => (12.5, 0.4),
        Kind::Brute => (9.5, 0.64),
        _ => (7.0, 0.62),
    }
}

/// How far a body of size 1 gets with one stride of both legs. With this the foot on the ground stays where it is.
pub(super) fn stride(kind: Kind, low: bool) -> f32 {
    let (reach, stands) = gait(kind);
    if low { 24.0 } else { reach * 2.0 / stands }
}

pub(super) struct Moves {
    pub kind: Kind,
    pub act: Act,
    pub low: bool,
    /// Strides so far.
    pub phase: f32,
    /// 0 when it stands, 1 when it walks.
    pub go: f32,
    pub seed: i32,
    pub t: f32,
}

impl Moves {
    pub(super) fn pose(&self) -> Pose {
        if self.low { self.crawls() } else { self.stands() }
    }

    fn foot(&self, part: f32, lift: f32) -> Vec2 {
        let (reach, stands) = gait(self.kind);
        let p = part.rem_euclid(1.0);
        if p < stands {
            return Vec2::new(reach - 2.0 * reach * p / stands, 0.0);
        }
        let q = (p - stands) / (1.0 - stands);
        Vec2::new(reach * (2.0 * q * q * (3.0 - 2.0 * q) - 1.0), lift * (q * 3.1416).sin() * self.go)
    }

    fn stands(&self) -> Pose {
        let (seed, t, wave) = (self.seed, self.t, (self.phase * TAU).sin());
        let slow = (t * 1.7 + seed as f32).sin();
        let (runs, brute) = (self.kind == Kind::Runner, self.kind == Kind::Brute);
        let lift = if runs { 9.0 } else { 4.5 };
        // A walker drags its far leg and throws its weight on the other one.
        let drags = if self.kind == Kind::Walker { 0.25 } else { 1.0 };
        let mut feet = [self.foot(self.phase + 0.5, lift * drags), self.foot(self.phase, lift)];
        let lurch = if self.kind == Kind::Walker { wave } else { 0.4 * wave };
        let bob = 0.8 * (self.phase * TAU * 2.0).cos() * self.go;
        let mut hip = Vec2::new(-1.0, if runs { 19.4 } else { 21.0 } + bob);
        let lean = match self.kind {
            Kind::Runner => 11.5,
            Kind::Brute => 6.0,
            _ => 4.0 + 5.0 * luck(seed + 31),
        };
        let mut spine = Vec2::new(lean + lurch * 2.2 * self.go + slow * 0.7, 14.4);
        let mut nod = -0.22 + 0.16 * (t * 2.3 + seed as f32).sin() - 0.1 * lurch;
        let style = luck(seed + 41);
        let swing = |side: f32| (self.phase * TAU + if side > 0.0 { 3.1416 } else { 0.0 }).sin() * self.go;
        let mut reach = [-1.0f32, 1.0].map(|side| {
            let own = (t * 1.9 + seed as f32 * 1.7 + side * 1.3).sin();
            if runs {
                let s = swing(side);
                Vec2::new(4.0 + 11.0 * s, -8.0 + 7.0 * s.abs())
            } else if brute {
                Vec2::new(5.0 + 6.0 * swing(side), -15.0 + own)
            } else if style < 0.45 || style < 0.75 && side > 0.0 {
                // Arms out to the front, never at the same height.
                Vec2::new(14.5 + own, 1.0 - 5.0 * luck(seed + 43 + side as i32) + 2.2 * own + lurch)
            } else {
                Vec2::new(4.0 + 3.5 * swing(side) + own, -14.5)
            }
        });
        match self.act {
            Act::Walk => {}
            Act::Claw => {
                let beat = |side: f32| (t * 8.0 + seed as f32 + side * 1.6).sin();
                feet = [Vec2::new(-7.0, 0.0), Vec2::new(5.0, 0.0)];
                spine = Vec2::new(lean + 3.5 + 2.5 * beat(0.0), 13.8);
                nod = -0.05 + 0.25 * beat(0.6);
                reach = [-1.0, 1.0].map(|side| Vec2::new(13.0 + 3.0 * beat(side), 3.0 + 11.0 * beat(side)));
            }
            Act::Climb | Act::Pile => {
                let s = wave;
                hip = Vec2::new(-2.0, 20.0);
                spine = Vec2::new(if self.act == Act::Pile { 9.0 } else { 4.0 }, 15.0 + s * 0.8);
                feet = [Vec2::new(4.0, 4.5 + 4.5 * s), Vec2::new(4.0, 4.5 - 4.5 * s)];
                reach = [Vec2::new(8.5, 8.0 - 7.0 * s), Vec2::new(8.5, 8.0 + 7.0 * s)];
                nod = 0.35;
            }
            Act::Reel => {
                feet = [Vec2::new(-9.0, 0.0), Vec2::new(4.0, 0.0)];
                hip = Vec2::new(-3.0, 19.8);
                spine = Vec2::new(-5.5, 14.8);
                nod = 0.55;
                reach = [Vec2::new(9.0, 7.0), Vec2::new(4.0, 11.0)];
            }
        }
        let neck = hip + spine;
        Pose { hip, neck, head: neck + spine.normalize() * 3.5 + Vec2::new(2.6, 2.6), nod, feet, hands: reach.map(|r| neck - spine.normalize() * 2.0 + r) }
    }

    /// On its belly: one hand holds the ground while the other reaches out.
    fn crawls(&self) -> Pose {
        let hand = |part: f32| {
            let p = part.rem_euclid(1.0);
            let q = (p - 0.5) * 2.0;
            if p < 0.5 { Vec2::new(24.0 - 24.0 * p, 1.4) } else { Vec2::new(12.0 + 12.0 * q * q * (3.0 - 2.0 * q), 1.4 + 5.0 * (q * 3.1416).sin() * self.go) }
        };
        let pull = (self.phase * TAU * 2.0).sin() * self.go;
        let claws = self.act == Act::Claw;
        let rise = if claws { 4.0 + 2.5 * (self.t * 8.0 + self.seed as f32).sin() } else { 0.0 };
        let (hip, neck) = (Vec2::new(-9.0, 4.8), Vec2::new(6.5 + pull * 0.6, 8.2 + pull * 0.6 + rise));
        let mut hands = [hand(self.phase + 0.5), hand(self.phase)];
        if claws {
            hands[1] = neck + Vec2::new(13.0, 1.0 + 6.0 * (self.t * 8.0 + self.seed as f32).sin());
        }
        let nod = 0.12 + 0.14 * (self.t * 2.1 + self.seed as f32).sin();
        Pose { hip, neck, head: neck + Vec2::new(6.8, 3.0), nod, feet: [Vec2::new(-28.0, 0.4), Vec2::new(-25.0, 0.0)], hands }
    }
}

/// The ways to go down.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Fall {
    /// Thrown on its back.
    Back,
    /// On its knees, then on its face.
    Knees,
    /// As if somebody cut the strings.
    Crumple,
    /// Head over heels in the middle of a run.
    Tumble,
    /// Already on the ground.
    Slump,
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

impl Fall {
    fn keys(self, from: Pose) -> (Option<(f32, Pose)>, f32, Pose) {
        let face = |x: f32| Pose {
            hip: v(x + 3.0, 4.4),
            neck: v(x + 19.0, 4.6),
            head: v(x + 25.6, 4.0),
            nod: -1.0,
            feet: [v(x - 17.0, 0.6), v(x - 13.0, 0.2)],
            hands: [v(x + 32.0, 1.4), v(x + 12.0, 1.2)],
        };
        match self {
            Fall::Back => {
                let lies = Pose { hip: v(-16.0, 4.4), neck: v(-32.0, 4.6), head: v(-38.6, 4.6), nod: 1.4, feet: [v(4.0, 0.6), v(-1.0, 0.2)], hands: [v(-42.0, 1.4), v(-19.0, 1.2)] };
                (None, 0.46, lies)
            }
            Fall::Knees => {
                let kneels = Pose { hip: v(-3.0, 10.0), neck: v(1.5, 25.0), head: v(4.0, 30.0), nod: -0.7, feet: [v(-14.0, 0.4), v(-11.0, 0.0)], hands: [v(6.0, 11.0), v(3.0, 9.0)] };
                (Some((0.36, kneels)), 0.42, face(0.0))
            }
            Fall::Crumple => {
                let folds = Pose { hip: v(-3.0, 10.0), neck: v(5.0, 22.0), head: v(10.5, 24.0), nod: -1.0, feet: [v(-3.0, 0.4), v(5.0, 0.0)], hands: [v(9.0, 7.0), v(3.0, 6.0)] };
                let lies = Pose { hip: v(-7.0, 4.4), neck: v(8.0, 5.2), head: v(14.4, 4.2), nod: -0.8, feet: [v(8.0, 0.6), v(1.0, 0.2)], hands: [v(17.0, 1.4), v(3.0, 1.2)] };
                (Some((0.26, folds)), 0.26, lies)
            }
            Fall::Tumble => {
                let dives = Pose { hip: v(9.0, 16.0), neck: v(21.0, 7.0), head: v(26.0, 4.6), nod: -1.5, feet: [v(-7.0, 12.0), v(-3.0, 18.0)], hands: [v(34.0, 4.0), v(29.0, 2.0)] };
                (Some((0.24, dives)), 0.36, face(24.0))
            }
            Fall::Slump => {
                let lies = Pose { neck: v(from.neck.x + 1.0, 4.4), head: v(from.neck.x + 7.6, 3.8), nod: -0.6, hands: from.hands.map(|h| v(h.x, 1.2)), ..from };
                (None, 0.3, lies)
            }
        }
    }

    /// The pose `age` seconds after the end, and 0..1 how far down it is.
    pub(super) fn pose(self, from: Pose, age: f32) -> (Pose, f32) {
        let (mid, second, lies) = self.keys(from);
        let (start, age, first) = match mid {
            Some((time, mid)) if age < time => {
                let k = age / time;
                return (from.mix(mid, k * (2.0 - k)), 0.3 * k);
            }
            Some((time, mid)) => (mid, age - time, 0.3),
            None => (from, age, 0.0),
        };
        let k = (age / second).min(1.0);
        let mut pose = start.mix(lies, k * k);
        // It hits the ground with its weight.
        let bounce = 2.6 * ((age - second).max(0.0) * 16.0).sin().max(0.0) * (-(age - second).max(0.0) * 9.0).exp();
        pose.neck.y += bounce;
        pose.head.y += bounce * 1.4;
        (pose, first + (1.0 - first) * k)
    }
}

impl Pose {
    pub(super) fn mix(self, to: Pose, k: f32) -> Pose {
        // Bones turn, they do not get shorter.
        let turn = |a: Vec2, b: Vec2| a.lerp(b, k).normalize_or(Vec2::Y) * a.length().lerp(b.length(), k);
        let hip = self.hip.lerp(to.hip, k);
        let neck = hip + turn(self.neck - self.hip, to.neck - to.hip);
        Pose {
            hip,
            neck,
            head: neck + turn(self.head - self.neck, to.head - to.neck),
            nod: self.nod.lerp(to.nod, k),
            feet: [0, 1].map(|n| self.feet[n].lerp(to.feet[n], k)),
            hands: [0, 1].map(|n| self.hands[n].lerp(to.hands[n], k)),
        }
    }

    /// A hit throws the upper body to one side.
    pub(super) fn jolt(&mut self, by: f32) {
        self.hip.x += by * 1.2;
        self.neck += v(by * 5.0, -by.abs());
        self.head += v(by * 7.5, -by.abs() * 1.5);
        self.nod -= by * 0.5;
        for hand in &mut self.hands {
            *hand += v(by * 3.0, by.abs() * 5.0);
        }
    }
}

/// Where the middle bone goes between `a` and `b`.
fn bend(a: Vec2, b: Vec2, bone: f32, side: f32) -> Vec2 {
    let off = b - a;
    let half = (off.length() * 0.5).min(bone);
    a + off * 0.5 + off.normalize_or(Vec2::NEG_Y).perp() * (bone * bone - half * half).sqrt() * side
}

fn lit(color: Vec4, side: Vec2) -> Vec4 {
    tone(color, 0.86 + 0.52 * side.dot(Vec2::new(-0.35, 0.94)).max(-0.8))
}

/// A round shape along some bones, each with half its thickness: light from above, round at both ends.
fn flesh(b: &mut Batch, bones: &[(Vec2, f32)], color: Vec4) {
    let last = bones.len() - 1;
    let along = |i: usize| (bones[(i + 1).min(last)].0 - bones[i.saturating_sub(1)].0).normalize_or(Vec2::Y);
    let rim = |i: usize| {
        let ((at, r), side) = (bones[i], along(i).perp());
        ([at + side * r, at - side * r], [lit(color, side), lit(color, -side)])
    };
    for i in 0..last {
        let ((p, c), (q, d)) = (rim(i), rim(i + 1));
        b.quad([p[0], q[0], q[1], p[1]], PLAIN, [c[0], d[0], d[1], c[1]]);
    }
    for (i, out) in [(0, -1.0), (last, 1.0)] {
        let ((p, c), (at, r), way) = (rim(i), bones[i], along(i));
        let tip = |side: f32| at + (way.perp() * 0.55 * side + way * 0.83 * out) * r;
        b.quad([p[0], tip(1.0), tip(-1.0), p[1]], PLAIN, [c[0], c[0], c[1], c[1]]);
    }
}

/// The same with a dark edge, so bodies stay apart in a crowd.
fn inked(b: &mut Batch, bones: &[(Vec2, f32)], color: Vec4) {
    let mut fat = [(Vec2::ZERO, 0.0); 4];
    for (f, (at, r)) in fat.iter_mut().zip(bones) {
        *f = (*at, r + 0.9);
    }
    flesh(b, &fat[..bones.len()], tone(color, 0.16));
    flesh(b, bones, color);
}

/// An uneven flat spot. Soft spots would cut holes into what is drawn behind the body.
fn spot(b: &mut Batch, at: Vec2, r: f32, seed: i32, color: Vec4) {
    let rim = |i: i32| at + Vec2::from_angle(i as f32 / 8.0 * TAU) * r * (0.75 + 0.35 * luck(seed + i % 8));
    for i in [1, 3, 5] {
        b.quad([rim(0), rim(i), rim(i + 1), rim(i + 2)], PLAIN, [color; 4]);
    }
}

/// Blood on the ground under a body.
pub(super) fn pool(b: &mut Batch, at: Vec2, half: Vec2, alpha: f32) {
    let wet = srgb(0.2, 0.015, 0.012).with_w(alpha);
    for side in [-1.0f32, 1.0] {
        let end = |x: f32, y: f32| at + Vec2::new(half.x * x * side, half.y * y);
        b.quad([end(0.0, 1.0), end(0.7, 0.8), end(1.0, 0.0), end(0.0, 0.0)], PLAIN, [wet; 4]);
        b.quad([end(0.0, -1.0), end(0.6, -1.0), end(1.0, 0.0), end(0.0, 0.0)], PLAIN, [wet; 4]);
    }
}

/// A part that came off, bloody at the end where it was torn.
pub(super) fn limb(b: &mut Batch, torn: Vec2, end: Vec2, half: f32, color: Vec4, blood: Vec4) {
    inked(b, &[(torn, half), (end, half * 0.7)], color);
    flesh(b, &[(torn, half * 0.8), (torn.lerp(end, 0.12), half * 0.8)], blood);
}

/// Skin, shirt and trousers.
pub(super) fn colors(kind: Kind, seed: i32) -> (Vec4, Vec4, Vec4) {
    let skin = match kind {
        Kind::Walker => [srgb(0.4, 0.44, 0.34), srgb(0.45, 0.43, 0.38), srgb(0.36, 0.42, 0.4)][seed.rem_euclid(3) as usize],
        Kind::Runner => srgb(0.62, 0.56, 0.49),
        Kind::Crawler => srgb(0.36, 0.36, 0.28),
        Kind::Brute => srgb(0.46, 0.36, 0.31),
    };
    let shirts = [srgb(0.2, 0.25, 0.34), srgb(0.36, 0.17, 0.13), srgb(0.25, 0.29, 0.18), srgb(0.42, 0.38, 0.29), srgb(0.17, 0.16, 0.19), srgb(0.47, 0.43, 0.38), srgb(0.34, 0.26, 0.14)];
    let trousers = [srgb(0.16, 0.19, 0.27), srgb(0.22, 0.17, 0.12), srgb(0.17, 0.17, 0.16)];
    let shade = 0.8 + 0.4 * luck(seed + 7);
    (tone(skin, shade), tone(shirts[seed.rem_euclid(7) as usize], shade), tone(trousers[(seed / 7).rem_euclid(3) as usize], shade))
}

/// A little taller or shorter than the next one.
pub(super) fn size(kind: Kind, seed: i32) -> f32 {
    kind.size() * (0.93 + 0.13 * luck(seed + 17))
}

#[derive(Clone, Copy)]
pub(super) struct Figure {
    pub foot: Vec2,
    /// -1 to 1, in between while it turns round.
    pub facing: f32,
    pub kind: Kind,
    pub lost: u8,
    pub seed: i32,
    /// 0 in front, 2 at the back of the crowd.
    pub row: u16,
    pub alpha: f32,
    pub tilt: f32,
    /// 0..1, how much of it is gone.
    pub hurt: f32,
    pub burnt: f32,
    pub claws: bool,
    pub eyes: bool,
}

impl Figure {
    fn low(&self) -> bool {
        self.kind == Kind::Crawler || self.lost & LEG != 0
    }

    pub(super) fn draw(&self, pose: &Pose, b: &mut Batch, glow: &mut Batch, t: f32) {
        let (kind, seed) = (self.kind, self.seed);
        let k = size(kind, seed);
        let turn = Vec2::from_angle(self.tilt);
        let at = |p: Vec2| self.foot + turn.rotate(v(p.x * self.facing, p.y)) * k;
        let depth = [1.0, 0.68, 0.46][self.row.min(2) as usize];
        let paint = |c: Vec4| (c.truncate() * depth * (1.0 - 0.85 * self.burnt)).extend(self.alpha);
        let (skin, shirt, trousers) = colors(kind, seed);
        let [skin, shirt, trousers, blood, bone, shoe, pit] =
            [skin, shirt, trousers, srgb(0.34, 0.03, 0.02), srgb(0.66, 0.61, 0.5), srgb(0.12, 0.09, 0.07), srgb(0.05, 0.015, 0.015)].map(paint);
        let far = |c: Vec4| tone(c, 0.6);
        let thick = match kind {
            Kind::Runner => 0.78,
            Kind::Brute => 1.32,
            _ => 0.92 + 0.2 * luck(seed + 19),
        } * k;

        let spine = (pose.neck - pose.hip).normalize_or(Vec2::Y);
        let back = spine.perp();
        let shoulder = pose.neck - spine * 2.2 + back * 0.6;
        let arm = |b: &mut Batch, n: usize| {
            if self.lost & ARMS != 0 || self.lost & ARM != 0 && n == 1 {
                inked(b, &[(at(shoulder), 2.7 * thick), (at(shoulder - spine * 3.6), 2.0 * thick)], blood);
                return;
            }
            let shade = |c: Vec4| if n == 0 { far(c) } else { c };
            let hand = shoulder + (pose.hands[n] - shoulder).clamp_length_max(FOREARM * 2.0 - 0.3);
            let elbow = bend(shoulder, hand, FOREARM, -1.0);
            let heavy = if kind == Kind::Brute { 1.25 } else { 1.0 } * thick;
            let sleeve = if luck(seed + 23 + n as i32) > 0.3 { shirt } else { skin };
            inked(b, &[(at(elbow), 1.9 * heavy), (at(hand), 1.35 * heavy)], shade(skin));
            inked(b, &[(at(shoulder), 2.9 * heavy), (at(elbow), 2.2 * heavy)], shade(sleeve));
            let (palm, way) = (at(hand), (at(hand) - at(elbow)).normalize_or(Vec2::X));
            for turn in [-0.55f32, 0.0, 0.55] {
                let way = Vec2::from_angle(turn).rotate(way);
                let side = way.perp() * 0.75 * heavy;
                let tip = palm + way * 5.2 * heavy;
                b.quad([palm + side, tip, tip, palm - side], PLAIN, [shade(skin), shade(pit), shade(pit), shade(skin)]);
            }
        };
        let leg = |b: &mut Batch, n: usize| {
            let shade = |c: Vec4| if n == 0 { far(c) } else { c };
            let hip = pose.hip - spine * 0.6;
            if kind == Kind::Crawler || self.lost & LEG != 0 && n == 1 {
                // What is left of it drags behind.
                let end = hip + (pose.feet[n] - hip) * 0.5;
                inked(b, &[(at(hip), 3.6 * thick), (at(end), 2.0 * thick)], shade(trousers));
                flesh(b, &[(at(end), 1.7 * thick), (at(end.lerp(pose.feet[n], 0.5)), 0.6 * thick)], shade(blood));
                return;
            }
            let ankle = hip + (pose.feet[n] + Vec2::Y * 2.4 - hip).clamp_length_max(SHIN * 2.0 - 0.1);
            let knee = bend(hip, ankle, SHIN, 1.0);
            let bare = luck(seed + 27 + n as i32) > 0.7;
            inked(b, &[(at(knee), 2.7 * thick), (at(ankle), 1.9 * thick)], shade(if bare { skin } else { trousers }));
            inked(b, &[(at(hip), 3.7 * thick), (at(knee), 2.8 * thick)], shade(trousers));
            let toe = (ankle - knee).normalize_or(Vec2::NEG_Y).perp();
            inked(b, &[(at(ankle - toe * 0.8 - v(0.0, 0.9)), 1.5 * thick), (at(ankle + toe * 4.4 - v(0.0, 1.1)), 1.15 * thick)], shade(shoe));
        };

        arm(b, 0);
        leg(b, 0);
        if self.low() {
            leg(b, 1);
        }
        let along = |part: f32, out: f32| at(pose.hip.lerp(pose.neck, part) + back * out);
        let (belly, hump) = if kind == Kind::Brute { (-2.6, 4.2) } else { (0.6, 1.4 + 2.0 * luck(seed + 13)) };
        inked(b, &[(at(pose.neck + back * 0.5), 2.6 * thick), (at(pose.head - spine * 1.5), 2.3 * thick)], tone(skin, 0.8));
        // A long coat or a skirt.
        let coat = kind == Kind::Walker && !self.low() && luck(seed + 29) > 0.68;
        if coat {
            let hem = pose.hip.lerp(pose.feet[0].lerp(pose.feet[1], 0.5), 0.52);
            inked(b, &[(at(pose.hip), 5.0 * thick), (at(hem), 6.2 * thick)], tone(shirt, 0.8));
        }
        inked(b, &[(along(0.0, 0.0), 4.7 * thick), (along(0.36, belly), 5.3 * thick), (along(0.74, hump), 5.9 * thick), (along(1.0, 1.0), 3.9 * thick)], shirt);
        if !coat && kind != Kind::Runner && luck(seed + 33) > 0.6 {
            // Dungarees.
            flesh(b, &[(along(0.0, -0.4), 4.4 * thick), (along(0.5, belly - 1.0), 4.0 * thick)], trousers);
            b.streak(along(0.5, 1.5), along(0.98, 2.4), 0.8 * k, trousers, trousers);
        }
        // Old wounds, and one more for every part that is shot away.
        let wounds = 1 + (self.hurt * 4.5) as i32;
        for n in 0..wounds {
            let (part, out) = (0.16 + 0.66 * luck(seed + 50 + n), 3.6 * luck(seed + 60 + n) - 1.6);
            let size = (2.6 + 1.4 * luck(seed + 70 + n) + 0.8 * self.hurt) * thick;
            spot(b, along(part, out), size * 1.05, seed + n, tone(blood, 0.7));
            spot(b, along(part, out), size * 0.65, seed + n + 3, blood);
            if n == 0 && luck(seed + 9) > 0.5 || n == 2 {
                flesh(b, &[(along(part - 0.12, out), size * 0.42), (along(part + 0.12, out), size * 0.42)], pit);
                for r in [-0.1f32, 0.0, 0.1] {
                    b.streak(along(part + r - 0.02, out - 2.0), along(part + r + 0.02, out + 2.0), 0.55 * k, bone, bone);
                }
            }
        }
        if !self.low() {
            leg(b, 1);
        }
        self.head(b, glow, at(pose.head), pose.nod * self.facing.signum() + self.tilt, k, [skin, blood, bone, pit, paint(srgb(0.16, 0.12, 0.09))], t);
        arm(b, 1);
    }

    fn head(&self, b: &mut Batch, glow: &mut Batch, middle: Vec2, nod: f32, k: f32, [skin, blood, bone, pit, hair]: [Vec4; 5], t: f32) {
        let seed = self.seed;
        let turn = Vec2::from_angle(nod);
        let on = |x: f32, y: f32| middle + turn.rotate(v(self.facing * x, y)) * k;
        if self.lost & HEAD != 0 {
            flesh(b, &[(on(-3.4, -5.6), 2.4 * k), (on(-2.0, -3.4), 1.7 * k)], blood);
            b.streak(on(-1.4, -1.2), on(-2.8, -4.6), 0.8 * k, bone, bone);
            return;
        }
        let gape = if self.claws { 0.34 + 0.2 * (t * 9.0 + seed as f32).sin() } else { 0.12 + 0.14 * luck(seed + 37) };
        // The jaw hangs from the ear.
        let jaw = |x: f32, y: f32| on(-1.6 + x * gape.cos() + y * gape.sin(), -2.2 - x * gape.sin() + y * gape.cos());
        let dark = tone(skin, 0.6);
        let ink = tone(skin, 0.14);
        b.quad([jaw(-1.0, 1.0), jaw(6.6, 0.6), jaw(6.0, -3.6), jaw(0.4, -3.4)], PLAIN, [ink; 4]);
        b.quad([on(-1.4, -1.0), on(4.4, -1.6), jaw(5.4, -0.6), jaw(0.4, -0.8)], PLAIN, [pit; 4]);
        b.quad([jaw(-0.6, 0.0), jaw(5.8, -0.4), jaw(5.3, -2.8), jaw(0.8, -2.6)], PLAIN, [tone(skin, 0.75), tone(skin, 0.75), dark, dark]);
        b.quad([jaw(3.4, 0.6), jaw(5.4, 0.4), jaw(5.4, -0.5), jaw(3.4, -0.4)], PLAIN, [bone; 4]);
        const SKULL: [(f32, f32); 8] = [(-3.0, -3.6), (-5.2, -0.4), (-4.6, 3.4), (-1.0, 5.6), (2.8, 4.9), (4.5, 2.2), (5.0, -0.2), (4.0, -2.2)];
        for (grow, color) in [(1.18, ink), (1.0, skin)] {
            let p = |i: usize| on(SKULL[i].0 * grow, SKULL[i].1 * grow);
            let c = |i: usize| if grow > 1.0 { color } else { tone(color, 0.86 + 0.06 * SKULL[i].1) };
            for [i, j, l] in [[1, 2, 3], [3, 4, 5], [5, 6, 7]] {
                b.quad([p(0), p(i), p(j), p(l)], PLAIN, [c(0), c(i), c(j), c(l)]);
            }
        }
        b.quad([on(2.2, -1.6), on(4.3, -1.7), on(4.1, -2.8), on(2.2, -2.7)], PLAIN, [bone; 4]);
        spot(b, on(2.6, 1.1), 1.8 * k, seed, pit);
        if luck(seed + 3) > 0.45 {
            spot(b, on(-1.8, 0.6), 2.4 * k, seed + 5, blood);
        }
        match (luck(seed + 21) * 5.0) as i32 {
            _ if self.kind == Kind::Runner => {}
            0 | 1 => b.quad([on(-5.4, 0.4), on(-5.2, 4.4), on(-0.8, 6.6), on(2.6, 5.0)], PLAIN, [tone(hair, 0.6), hair, tone(hair, 1.6), hair]),
            2 => {
                b.quad([on(-5.6, 0.0), on(-5.2, 4.6), on(-0.6, 6.7), on(3.4, 4.6)], PLAIN, [tone(hair, 0.6), hair, tone(hair, 1.6), hair]);
                for n in 0..3 {
                    let x = -5.8 + 1.7 * n as f32;
                    b.streak(on(x - 1.2, -7.0 - 2.0 * luck(seed + n)), on(x, 1.6), 1.0 * k, tone(hair, 0.5), hair);
                }
            }
            3 if self.eyes => {
                // A farmer's cap.
                let cap = tone(hair, 1.7);
                b.quad([on(-5.4, 2.2), on(-4.6, 6.0), on(1.6, 7.2), on(4.4, 3.4)], PLAIN, [tone(cap, 0.6), cap, tone(cap, 1.4), cap]);
                b.streak(on(8.2, 2.6), on(2.0, 3.6), 0.9 * k, tone(cap, 0.7), tone(cap, 0.7));
            }
            _ => {}
        }
        // Not every eye catches the light.
        if self.eyes && (self.kind != Kind::Walker || luck(seed + 11) > 0.35) {
            let hot = if self.kind == Kind::Runner { Vec4::new(3.0, 0.4, 0.16, 0.9) } else { Vec4::new(1.5, 1.25, 0.55, 0.8) };
            let far = [1.0, 0.8, 0.6][self.row.min(2) as usize] * self.alpha;
            glow.sprite(on(3.1, 1.2), 2.3 * k, hot.with_w(hot.w * far));
            glow.sprite(on(3.1, 1.2), 8.0 * k, hot.with_w(0.07 * far));
        }
    }
}
