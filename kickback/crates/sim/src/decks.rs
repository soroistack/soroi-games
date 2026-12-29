//! Floors that are not part of the solid terrain: the loft and the watchtower of the farm. Shots pass them.

use glam::Vec2;

use crate::map::{Map, RayHit};

/// One level floor. Feet land on it from above. Heads, bullets and eyes go through it.
#[derive(Clone, Copy, Debug)]
pub struct Deck {
    pub a: f32,
    pub b: f32,
    pub y: f32,
}

impl Deck {
    fn holds(&self, x: f32) -> bool {
        x >= self.a && x <= self.b
    }
}

impl Map {
    /// The walkway under `x` nearest below `y`.
    pub fn deck_under(&self, x: f32, y: f32) -> Option<f32> {
        self.decks.iter().filter(|d| d.holds(x) && d.y <= y).map(|d| d.y).max_by(f32::total_cmp)
    }

    /// Like `raycast`, for things that fall and stand: walkways crossed from above stop it too.
    pub fn floor_ray(&self, from: Vec2, to: Vec2) -> Option<RayHit> {
        let hit = self.raycast(from, to);
        let d = to - from;
        if d.y >= 0.0 {
            return hit;
        }
        let deck = self
            .decks
            .iter()
            .filter(|k| k.y <= from.y && k.y >= to.y)
            .map(|k| (k, (k.y - from.y) / d.y))
            .filter(|(k, t)| k.holds(from.x + d.x * t))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, t)| RayHit { point: Vec2::new(from.x + d.x * t, k.y), normal: Vec2::Y, t });
        match (hit, deck) {
            (Some(h), Some(k)) => Some(if k.t < h.t { k } else { h }),
            (h, k) => h.or(k),
        }
    }
}
