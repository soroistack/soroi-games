//! No state jumps into the next. Whatever moves faster than a body can, in one frame, becomes an offset that fades away.
//! It does not matter where the jump comes from: a cut-short clip, a late snapshot, or a man who is on his feet again.

use bevy::prelude::*;

/// How fast an offset fades, per second, and how fast right after a man was helped up.
const FADE: f32 = 13.0;
const FADE_SOFT: f32 = 4.5;
const SOFT_SECONDS: f32 = 0.7;

/// Top speeds of the parts, in units and radians per second. Runs, recoil and blows stay below them.
const HIP: f32 = 260.0;
const LEAN: f32 = 16.0;
const HEAD: f32 = 24.0;
const ANKLE: f32 = 900.0;
const BOOT: f32 = 34.0;
const GUN: f32 = 330.0;
const GUN_TURN: f32 = 18.0;
const HAND: f32 = 650.0;

#[derive(Clone, Copy, Default)]
struct Angle {
    last: f32,
    /// The same angle seen from something it may be tied to.
    tied: f32,
    off: f32,
}

#[derive(Clone, Copy, Default)]
struct Point {
    last: Vec2,
    tied: Vec2,
    off: Vec2,
}

/// The numbers of one frame that decide how fast is too fast.
#[derive(Clone, Copy, Default)]
struct Pace {
    dt: f32,
    keep: f32,
    fresh: bool,
}

impl Angle {
    /// Only the part of a move that shows in both views counts, so a gun that follows the mouse never lags.
    fn step(&mut self, now: f32, tied: f32, fastest: f32, pace: Pace) -> f32 {
        let (a, b) = (now - self.last, tied - self.tied);
        let d = if a.abs() < b.abs() { a } else { b };
        let most = fastest * pace.dt;
        self.off = if pace.fresh { 0.0 } else { (self.off - (d - d.clamp(-most, most))) * pace.keep };
        (self.last, self.tied) = (now, tied);
        now + self.off
    }

    fn mirror(&mut self) {
        (self.last, self.tied, self.off) = (-self.last, -self.tied, -self.off);
    }
}

impl Point {
    /// `tied` is the point in a frame that is turned by `turn`.
    fn step(&mut self, now: Vec2, tied: Vec2, turn: Vec2, fastest: f32, pace: Pace) -> Vec2 {
        let (a, b) = (now - self.last, turn.rotate(tied - self.tied));
        let d = if a.length_squared() < b.length_squared() { a } else { b };
        self.off = if pace.fresh { Vec2::ZERO } else { (self.off - (d - d.clamp_length_max(fastest * pace.dt))) * pace.keep };
        (self.last, self.tied) = (now, tied);
        now + self.off
    }

    fn free(&mut self, now: Vec2, fastest: f32, pace: Pace) -> Vec2 {
        self.step(now, now, Vec2::X, fastest, pace)
    }

    fn mirror(&mut self) {
        for v in [&mut self.last, &mut self.tied, &mut self.off] {
            v.x = -v.x;
        }
    }
}

/// A body on the ground, in the space of the rig. The gun is left out: it lies beside him.
#[derive(Clone, Copy)]
pub struct Lying {
    pub hip: Vec2,
    pub lean: f32,
    pub head: f32,
    pub ankles: [Vec2; 2],
    /// From the shoulder.
    pub hand: Vec2,
}

#[derive(Clone, Default)]
pub struct Flow {
    hip: Point,
    lean: Angle,
    head: Angle,
    ankles: [Point; 2],
    boots: [Angle; 2],
    gun: Point,
    gun_turn: Angle,
    hand: Point,
    pace: Pace,
    soft: f32,
}

impl Flow {
    /// First of all, once per frame. `fresh`: a new life or a jump over the map, so nothing carries over.
    pub fn begin(&mut self, fresh: bool, dt: f32) {
        // A paused game must not count every small move as a jump.
        let dt = dt.max(0.004);
        self.soft = (self.soft - dt).max(0.0);
        let fade = if self.soft > 0.0 { FADE_SOFT } else { FADE };
        self.pace = Pace { dt, keep: (-fade * dt).exp(), fresh };
    }

    /// The body turned round. It keeps its place in the world, so everything swaps sides.
    pub fn turn(&mut self) {
        self.hip.mirror();
        self.lean.mirror();
        self.head.mirror();
        self.ankles.iter_mut().for_each(Point::mirror);
    }

    /// He gets up from exactly where he lay.
    pub fn rise(&mut self, from: &Lying) {
        let at = |v: Vec2| Point { last: v, tied: v, off: Vec2::ZERO };
        let angle = |v: f32| Angle { last: v, tied: v, off: 0.0 };
        (self.hip, self.lean, self.head) = (at(from.hip), angle(from.lean), angle(from.head));
        (self.ankles, self.hand) = (from.ankles.map(at), at(from.hand));
        self.soft = SOFT_SECONDS;
        self.pace.fresh = false;
    }

    pub fn body(&mut self, hip: Vec2, lean: f32) -> (Vec2, f32) {
        (self.hip.free(hip, HIP, self.pace), self.lean.step(lean, lean, LEAN, self.pace))
    }

    pub fn legs(&mut self, ankles: [Vec2; 2], boots: [f32; 2]) -> ([Vec2; 2], [f32; 2]) {
        let pace = self.pace;
        (
            [0, 1].map(|i| self.ankles[i].free(ankles[i], ANKLE, pace)),
            [0, 1].map(|i| self.boots[i].step(boots[i], boots[i], BOOT, pace)),
        )
    }

    pub fn head(&mut self, angle: f32, aim: f32) -> f32 {
        self.head.step(angle, angle - 0.5 * aim, HEAD, self.pace)
    }

    pub fn gun_turn(&mut self, angle: f32, aim: f32) -> f32 {
        self.gun_turn.step(angle, angle - aim, GUN_TURN, self.pace)
    }

    /// The gun from the shoulder.
    pub fn gun(&mut self, at: Vec2) -> Vec2 {
        self.gun.free(at, GUN, self.pace)
    }

    /// The free hand from the shoulder. It may go with the gun, which points along `gun`.
    pub fn hand(&mut self, at: Vec2, gun: Vec2) -> Vec2 {
        self.hand.step(at, vec2(gun.x, -gun.y).rotate(at), gun, HAND, self.pace)
    }
}

/// Online the others move by snapshots. A late one puts them a bit away from where they ran to, and this hides that step.
#[derive(Clone, Default)]
pub struct Glide {
    last: Option<Vec2>,
    /// The part of the speed that something underfoot adds all the time.
    carried: f32,
    off: f32,
}

impl Glide {
    /// How far along x the drawn body is from `pos`.
    pub fn step(&mut self, pos: Vec2, vel: Vec2, dt: f32) -> f32 {
        let Some(last) = self.last.replace(pos) else { return 0.0 };
        let extra = pos.x - last.x - vel.x * dt;
        if extra.abs() > 40.0 {
            (self.carried, self.off) = (0.0, 0.0);
            return 0.0;
        }
        let odd = extra - self.carried;
        self.carried += odd * (1.0 - (-5.0 * dt).exp());
        if odd.abs() > 0.8 {
            self.off -= odd;
        }
        self.off = (self.off * (-12.0 * dt).exp()).clamp(-14.0, 14.0);
        self.off
    }

    pub fn forget(&mut self) {
        *self = Glide::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jump_becomes_a_glide_and_the_mouse_never_lags() {
        let dt = 1.0 / 60.0;
        let mut flow = Flow::default();
        flow.begin(true, dt);
        assert_eq!(flow.body(Vec2::ZERO, 0.0).0, Vec2::ZERO);
        assert_eq!(flow.gun_turn(0.0, 0.0), 0.0);
        let mut last = Vec2::ZERO;
        for i in 0..60 {
            flow.begin(false, dt);
            let hip = flow.body(vec2(0.0, 20.0), 0.0).0;
            assert!(hip.distance(last) < 8.0, "frame {i} went from {last} to {hip}");
            last = hip;
        }
        assert!(last.distance(vec2(0.0, 20.0)) < 0.01);
        // The whole gun turns with the aim in one frame.
        flow.begin(false, dt);
        flow.gun_turn(0.0, 0.0);
        flow.begin(false, dt);
        assert!((flow.gun_turn(1.4, 1.4) - 1.4).abs() < 1e-3);
    }
}
