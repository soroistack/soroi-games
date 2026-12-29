//! Closing a road into a circuit: a corner, a straight and a corner that lead from where the road ends back to the
//! start.

use glam::{DVec2, DVec3};

use crate::math::{atan2, cos, sin};
use crate::track::Block;

/// Metres up for each metre of road.
const STEEPEST: f64 = 0.15;
const RADII: [f64; 6] = [90.0, 70.0, 55.0, 42.0, 32.0, 24.0];
/// Degrees that one corner may turn.
const MOST_TURN: f64 = 235.0;

struct Way {
    turns: [f64; 2],
    radius: f64,
    straight: f64,
}

impl Way {
    fn arcs(&self) -> [f64; 2] {
        self.turns.map(|t| t.abs().to_radians() * self.radius)
    }

    fn long(&self) -> f64 {
        self.arcs()[0] + self.straight + self.arcs()[1]
    }

    /// Short is good, wide corners are better.
    fn cost(&self) -> f64 {
        self.long() + (self.turns[0].abs() + self.turns[1].abs()) * 0.6 + (90.0 - self.radius) * 3.0
    }

    fn blocks(&self, climb: f64) -> Vec<Block> {
        let [first, last] = self.arcs();
        let parts = [first, self.straight, last];
        // One slope is nicer than three, when it does not get steep.
        let long = parts.into_iter().fold(0.0, f64::max);
        let share = |part: f64| {
            if climb.abs() / long > 0.10 { climb * part / self.long() } else if part == long { climb } else { 0.0 }
        };
        let bank = if self.radius < 80.0 { 12.0 } else { 7.0 };
        let curve = |i: usize, part: f64| Block::Curve { turn: self.turns[i], radius: self.radius, bank, climb: share(part) };
        let middle = if share(self.straight) == 0.0 {
            Block::Straight(self.straight)
        } else {
            Block::Slope { len: self.straight, climb: share(self.straight) }
        };
        let all = [(first, curve(0, first)), (self.straight, middle), (last, curve(1, last))];
        all.into_iter().filter(|(part, _)| *part > 1e-3).map(|(_, block)| block).collect()
    }
}

/// The way from a place and a heading in degrees to the start at `high` metres over the middle, heading 0.
pub fn close(pos: DVec3, yaw: f64, high: f64) -> Option<Vec<Block>> {
    let climb = high - pos.y;
    let from = DVec2::new(pos.x, pos.z);
    let mut best: Option<Way> = None;
    for radius in RADII {
        for (a, b) in [(1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
            let Some(way) = around(from, yaw, radius, a, b) else { continue };
            let steep = climb.abs() > way.long() * STEEPEST;
            if way.turns.iter().all(|t| t.abs() <= MOST_TURN) && !steep && best.as_ref().is_none_or(|w| way.cost() < w.cost()) {
                best = Some(way);
            }
        }
    }
    best.map(|way| way.blocks(climb))
}

/// Two circles of one radius, on the side `a` of the end and on the side `b` of the start, and the line between them.
fn around(from: DVec2, yaw: f64, radius: f64, a: f64, b: f64) -> Option<Way> {
    let angle = yaw.to_radians();
    let centre = from + DVec2::new(cos(angle), sin(angle)) * a * radius;
    let d = DVec2::new(b * radius, 0.0) - centre;
    let (mut heading, mut straight) = (atan2(d.x, -d.y), d.length());
    if a != b {
        let left = d.length_squared() - 4.0 * radius * radius;
        if left < 0.0 {
            return None;
        }
        straight = left.sqrt();
        heading += atan2(2.0 * radius * a, straight);
    }
    let heading = heading.to_degrees();
    let turn = |side: f64, by: f64| {
        let t = (side * by).rem_euclid(360.0);
        // A digit below 0 is no full circle.
        side * if t > 359.999 { 0.0 } else { t }
    };
    Some(Way { turns: [turn(a, heading - yaw), turn(b, -heading)], radius, straight })
}
