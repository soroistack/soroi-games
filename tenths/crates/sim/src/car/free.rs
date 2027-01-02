//! The last help for a car that hangs beside the road: after a moment on the gas it hops back onto the road by itself.

use glam::{DQuat, DVec3};

use super::{Car, DT, RAY_LEN, RAY_UP, RIDE, Wheel};
use crate::Input;
use crate::math::look;
use crate::track::{Node, Track};

/// A car slower than this gets nowhere.
const SLOW: f64 = 2.0;
/// Seconds it may try, and seconds the hop takes.
const PATIENCE: f64 = 0.45;
const LONG: f64 = 0.7;
/// How fast it rolls when it is back.
const ROLLS: f64 = 8.0;
/// The road has to be this near, along the land and up.
const REACH: (f64, f64) = (28.0, 9.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hop {
    from: DVec3,
    to: DVec3,
    /// The speed at the end.
    way: DVec3,
    high: f64,
    turn: [DQuat; 2],
    done: f64,
}

impl Car {
    /// Whether it is on its way back to the road through the air.
    pub fn hops(&self) -> bool {
        self.hop.is_some()
    }

    /// Counts how long the car tries in vain. The usual run never gets here.
    pub(super) fn hangs(&mut self, input: Input, track: &Track) {
        if input.gas == input.brake || self.vel.length() > SLOW || self.pos.y < 0.3 {
            self.held = 0.0;
            return;
        }
        self.held += DT;
        if self.held > PATIENCE {
            self.held = 0.0;
            self.hop = self.way_back(track);
        }
    }

    fn way_back(&self, track: &Track) -> Option<Hop> {
        let nodes = &track.nodes;
        let fit = |i: &usize| nodes[*i].road && nodes[*i].up.y > 0.85;
        let far = |i: usize| nodes[i].pos.distance(self.pos);
        let nearest = |from: usize, to: usize| (from..to).filter(fit).min_by(|&a, &b| far(a).total_cmp(&far(b)));
        let mut near = nearest(0, nodes.len())?;
        // Beside a loop the road out of it is as near as the road into it. Nobody gets around the loop like this.
        let from = near.saturating_sub(190);
        if let Some(over) = (from..near).rev().find(|i| nodes[*i].up.y < -0.5)
            && let Some(into) = nearest(from, over)
            && far(into) < far(near) + 7.0
        {
            near = into;
        }
        let d = nodes[near].pos - self.pos;
        if d.with_y(0.0).length() > nodes[near].half + REACH.0 || d.y.abs() > REACH.1 {
            return None;
        }
        let ahead = (0..=6).rev().map(|k| track.on_ring(near + k)).find(fit).unwrap_or(near);
        let n: &Node = &nodes[ahead];
        let room = (n.half - 2.5).max(0.0);
        let side = (self.pos - n.pos).dot(n.right()).clamp(-room, room);
        // On a field something may stand there: then it comes down beside it.
        let free = |side: &f64| track.ground.things.iter().all(|t| t.off(n.at(*side, 0.0)).length() > t.radius + 3.0);
        let side = if n.yard.is_some() { (0..24).flat_map(|k| [side + k as f64, side - k as f64]).filter(|s| s.abs() <= room).find(free).unwrap_or(side) } else { side };
        let to = n.at(side, RIDE);
        Some(Hop {
            from: self.pos,
            to,
            way: n.fwd * ROLLS,
            high: 1.5 + 0.08 * to.distance(self.pos) + 0.25 * (to.y - self.pos.y).abs(),
            turn: [self.rot, look(n.fwd, n.up)],
            done: 0.0,
        })
    }

    /// One step of the way through the air. Nothing holds the car here.
    pub(super) fn hop_on(&mut self, mut hop: Hop) {
        hop.done += DT;
        let t = (hop.done / LONG).min(1.0);
        let share = t * t * (3.0 - 2.0 * t);
        let arc = 16.0 * t * t * (1.0 - t) * (1.0 - t);
        let at = hop.from.lerp(hop.to, share) + hop.way * (t * t * (t - 1.0) * LONG) + DVec3::Y * (hop.high * arc);
        self.vel = if t < 1.0 { (at - self.pos) / DT } else { hop.way };
        self.pos = at;
        let [from, to] = hop.turn;
        let to = if from.dot(to) < 0.0 { -to } else { to };
        self.rot = (from * (1.0 - share) + to * share).normalize();
        self.spin = DVec3::ZERO;
        self.wheels = [Wheel { squeeze: RIDE - (RAY_LEN - RAY_UP), ..Wheel::default() }; 4];
        self.air_time = hop.done;
        (self.drift, self.aim, self.grab, self.side) = (0.0, 0.0, 0.0, 0.0);
        self.hop = (t < 1.0).then_some(hop);
    }
}
