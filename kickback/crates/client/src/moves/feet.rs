//! Feet that stay where they stand. The clips say where a foot wants to be, this keeps it on its spot in the world,
//! puts it on the real ground under it and takes a step when the body has moved away from it.

use bevy::prelude::*;

use super::{lerp, smooth};

/// Height of the ankle over the sole.
const SOLE: f32 = 1.5;
/// A standing foot steps when it is this far from its place.
const STEP_FROM: f32 = 5.5;
/// A planted foot lets go when the clip has moved this far from it.
const LET_GO: f32 = 7.5;

#[derive(Clone, Copy, Default)]
struct Foot {
    /// Where it is drawn: x in the world, y over the ground under it.
    at: Vec2,
    /// World x of the spot it stands on.
    spot: Option<f32>,
    /// How far a foot that let go still is from the clip.
    off: f32,
    /// A step on the spot: where it started and how far it is, 0..1.
    step: Option<(Vec2, f32)>,
    /// The ground under it from the body's feet, and its slope, both eased.
    ground: f32,
    slope: f32,
    /// How high the clip holds the ankle of a standing foot, as on the toes of a knelt leg.
    rest: f32,
}

#[derive(Clone, Default)]
pub struct Feet {
    feet: [Foot; 2],
    /// How far the hips sink so that the lower foot reaches the ground.
    drop: f32,
    /// How far they dip while a foot is off the ground on the spot.
    dip: f32,
}

/// Where the walk wants the feet, in the space of the rig on flat ground.
pub struct Walk {
    pub face: f32,
    /// The rig's origin in the world, and how far something underfoot carried it this frame.
    pub at: Vec2,
    pub carried: f32,
    pub ankles: [Vec2; 2],
    pub boots: [f32; 2],
    pub run: f32,
    /// Slope of the ground under the body, along +X of the world.
    pub slope: f32,
    /// Nothing to keep from the frame before.
    pub fresh: bool,
}

pub struct Stand {
    pub ankles: [Vec2; 2],
    pub boots: [f32; 2],
    pub hip: f32,
}

impl Feet {
    /// `ground` gives the height and the slope of the floor at a world x, or nothing over a hole.
    pub fn step(&mut self, walk: &Walk, ground: impl Fn(f32) -> Option<(f32, f32)>, dt: f32) -> Stand {
        let moving = walk.run > 0.4;
        let mut stand = Stand { ankles: walk.ankles, boots: walk.boots, hip: 0.0 };
        let mut lifted = 0.0f32;
        for i in 0..2 {
            let other_steps = self.feet[1 - i].step.is_some();
            let other_off = (self.feet[1 - i].at.x - walk.at.x - walk.ankles[1 - i].x * walk.face).abs();
            let foot = &mut self.feet[i];
            let want = vec2(walk.at.x + walk.ankles[i].x * walk.face, (walk.ankles[i].y - SOLE).max(0.0));
            if walk.fresh || (foot.at.x - want.x).abs() > 45.0 {
                *foot = Foot { at: want, ..default() };
            }
            foot.at.x += walk.carried;
            if let Some(spot) = &mut foot.spot {
                *spot += walk.carried;
            }
            if moving {
                if foot.step.take().is_some() {
                    foot.off = foot.at.x - want.x;
                }
                let down = want.y < 1.3;
                match foot.spot {
                    Some(spot) if down && (spot - want.x).abs() < LET_GO => foot.at.x = spot,
                    Some(_) => {
                        foot.spot = None;
                        foot.off = foot.at.x - want.x;
                    }
                    None => {
                        foot.off *= (-15.0 * dt).exp();
                        foot.at.x = want.x + foot.off;
                        if down && foot.off.abs() < 3.0 {
                            foot.spot = Some(foot.at.x);
                        }
                    }
                }
                foot.at.y += (want.y - foot.at.y) * (1.0 - (-40.0 * dt).exp());
            } else {
                foot.spot = Some(foot.at.x);
                let far = (foot.at.x - want.x).abs();
                if foot.step.is_none() && (foot.at.y > 1.0 || (far > STEP_FROM && !other_steps && far >= other_off - 0.5) || far > 17.0) {
                    foot.step = Some((foot.at, 0.0));
                }
                if let Some((from, t)) = foot.step {
                    let way = (from.x - want.x).abs();
                    let t = t + dt / (0.17 + way * 0.006);
                    let u = smooth(t);
                    let up = (1.6 + way * 0.16).min(5.0) * (t.min(1.0) * std::f32::consts::PI).sin();
                    foot.at = vec2(lerp(from.x, want.x, u), lerp(from.y, 0.0, smooth(t * 1.4)) + up);
                    foot.step = (t < 1.0).then_some((from, t));
                    // The toes point down while it is up and the heel lands first.
                    stand.boots[i] += 0.5 * (t.min(1.0) * std::f32::consts::TAU).sin() * -(up / 5.0).min(1.0);
                    lifted = lifted.max(up / 5.0);
                    if foot.step.is_none() {
                        foot.at.y = 0.0;
                    }
                }
            }
            let (height, slope) = ground(foot.at.x).unwrap_or(((foot.at.x - walk.at.x) * walk.slope + walk.at.y, walk.slope));
            let height = (height - walk.at.y).clamp(-15.0, 13.0);
            foot.rest += (if moving { 0.0 } else { want.y } - foot.rest) * (1.0 - (-14.0 * dt).exp());
            let ease = if walk.fresh { 1.0 } else { 1.0 - (-28.0 * dt).exp() };
            foot.ground += (height - foot.ground) * ease;
            foot.slope += (slope.clamp(-1.2, 1.2) - foot.slope) * ease;
            // A foot in the air turns with the ground only when it comes near it.
            let near = 1.0 - smooth(foot.at.y / 9.0);
            stand.ankles[i] = vec2((foot.at.x - walk.at.x) * walk.face, foot.at.y + foot.rest + SOLE + foot.ground);
            stand.boots[i] += (foot.slope * walk.face).atan() * lerp(0.35, 1.0, near);
        }
        let low = self.feet[0].ground.min(self.feet[1].ground).clamp(-9.0, 0.0);
        let ease = |v: &mut f32, to: f32, rate: f32| *v += (to - *v) * if walk.fresh { 1.0 } else { 1.0 - (-rate * dt).exp() };
        ease(&mut self.drop, low, 14.0);
        ease(&mut self.dip, -1.3 * lifted, 18.0);
        stand.hip = self.drop + self.dip;
        stand
    }
}
