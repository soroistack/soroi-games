//! The land a track lies in: a net of heights that carries the road, falls away under jumps and rises around it, and
//! what stands on it. Cars that leave the road drive on.

use glam::{DVec2, DVec3};

use crate::collide::Hit;
use crate::math::{Dice, atan2, smooth};
use crate::track::Node;

/// What a region looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Land {
    /// Cliffs and meadows that end at the sea.
    #[default]
    Coast,
    /// A valley under high mountains.
    Alps,
    /// Red rock in steps.
    Canyon,
    /// Low hills with woods and lakes.
    Autumn,
    /// Mountains under snow.
    Winter,
    /// Streets and towers around a harbour.
    City,
}

pub const LANDS: [Land; 6] = [Land::Coast, Land::Alps, Land::Canyon, Land::Autumn, Land::Winter, Land::City];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Tree,
    Rock,
    House,
}

/// Something that stands on the land. A car that hits it bounces off a round post of this radius.
#[derive(Clone, Copy, Debug)]
pub struct Thing {
    pub kind: Kind,
    pub foot: DVec3,
    pub radius: f64,
    pub tall: f64,
    /// Houses look at the road.
    pub turn: f64,
}

const CELL: f64 = 2.5;
/// How far the net goes beyond the road.
const REACH: f64 = 170.0;
/// The land lies this far under the edge of the road.
const STEP: f64 = 0.08;
const BLOCK: f64 = 16.0;

#[derive(Default)]
pub struct Ground {
    pub land: Land,
    lo: DVec2,
    size: (usize, usize),
    high: Vec<f32>,
    /// Metres to the edge of the nearest road.
    away: Vec<f32>,
    shape: Shape,
    pub things: Vec<Thing>,
    /// The things in each block of the net.
    blocks: Vec<Vec<u32>>,
}

/// The land as it would be without the road.
#[derive(Default)]
struct Shape {
    land: Land,
    seed: u64,
    /// A few places on the road.
    marks: Vec<DVec3>,
    middle: DVec2,
    /// Which way the sea is.
    sea: DVec2,
}

fn hash(x: i64, z: i64, seed: u64) -> f64 {
    let mut h = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (z as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f) ^ seed.wrapping_mul(0x1656_67b1_9e37_79f9);
    h = (h ^ (h >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 29;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Smooth random heights, 0 to 1.
fn noise(p: DVec2, seed: u64) -> f64 {
    let base = p.floor();
    let f = p - base;
    let (x, z) = (base.x as i64, base.y as i64);
    let (u, v) = (f.x * f.x * f.x * (f.x * (f.x * 6.0 - 15.0) + 10.0), f.y * f.y * f.y * (f.y * (f.y * 6.0 - 15.0) + 10.0));
    let row = |z: i64| hash(x, z, seed) * (1.0 - u) + hash(x + 1, z, seed) * u;
    row(z) * (1.0 - v) + row(z + 1) * v
}

fn fbm(mut p: DVec2, octaves: u64, seed: u64) -> f64 {
    let (mut sum, mut size, mut total) = (0.0, 0.5, 0.0);
    for i in 0..octaves {
        sum += noise(p, seed + i * 101) * size;
        total += size;
        size *= 0.5;
        // Turned a little each time, so the grid does not show.
        p = DVec2::new(p.x * 1.62 + p.y * 1.18, p.y * 1.62 - p.x * 1.18);
    }
    sum / total
}

fn step(from: f64, to: f64, v: f64) -> f64 {
    smooth((v - from) / (to - from))
}

impl Shape {
    fn new(land: Land, seed: u64, nodes: &[Node]) -> Shape {
        let marks: Vec<DVec3> = nodes.iter().step_by(36).filter(|n| n.up.y > 0.5).map(|n| n.pos).collect();
        let sum: DVec3 = marks.iter().sum();
        let middle = sum / marks.len() as f64;
        let turn = (seed % 8) as f64 * std::f64::consts::FRAC_PI_4;
        Shape {
            land,
            seed,
            marks,
            middle: DVec2::new(middle.x, middle.z),
            sea: DVec2::new(libm::cos(turn), libm::sin(turn)),
        }
    }

    fn high(&self, p: DVec2) -> f64 {
        // The height of the road around here, and how far away it is.
        let (mut sum, mut weight, mut close) = (0.0, 0.0, 0.0);
        for m in &self.marks {
            let d = (m.x - p.x) * (m.x - p.x) + (m.z - p.y) * (m.z - p.y);
            let w = 1.0 / (d + 700.0);
            sum += m.y * w * w;
            weight += w * w;
            let c = 1.0 / (d + 40.0);
            close += c * c * c;
        }
        let base = sum / weight;
        let far = (1.0 / libm::cbrt(close)).sqrt();
        let s = self.seed;
        let rough = (fbm(p / 26.0, 3, s + 5) - 0.5) * 2.0;
        let wide = fbm(p / 95.0, 3, s + 9);
        let hills = |low: f64, high: f64, reach: f64| {
            let ridge = 1.0 - (fbm(p / 210.0, 5, s + 21) - 0.5).abs() * 2.6;
            step(35.0, reach, far) * (low + (high - low) * ridge.max(0.0) * ridge.max(0.0))
        };
        match self.land {
            Land::Coast => {
                let out = (p - self.middle).dot(self.sea) + (fbm(p / 80.0, 4, s + 3) - 0.5) * 130.0;
                // Two cliffs down to the beach.
                let down = step(-10.0, 24.0, out) * 0.55 + step(40.0, 62.0, out) * 0.45;
                let dry = base - 1.0 + rough * 2.2 + (wide - 0.42) * 13.0 + hills(4.0, 46.0, 420.0);
                dry + (-6.5 - dry) * down
            }
            Land::Alps => {
                let dip = step(0.52, 0.64, fbm(p / 120.0, 2, s + 31)) * 15.0;
                base - 0.5 + rough * 2.6 + (wide - 0.45) * 12.0 - dip + hills(16.0, 235.0, 330.0)
            }
            Land::Canyon => {
                let up = fbm(p / 100.0, 4, s + 13) + rough * 0.018;
                let steps = step(0.36, 0.40, up) * 8.0 + step(0.50, 0.535, up) * 11.0 + step(0.59, 0.62, up) * 13.0 + step(0.68, 0.71, up) * 14.0;
                base - 12.0 + steps + rough * 1.1 + step(90.0, 420.0, far) * step(0.42, 0.52, fbm(p / 170.0, 4, s + 17)) * 58.0
            }
            Land::Autumn => {
                let lake = step(0.55, 0.66, fbm(p / 130.0, 2, s + 41)) * 24.0;
                base - 0.5 + rough * 1.8 + (wide - 0.45) * 14.0 - lake + hills(3.0, 62.0, 460.0)
            }
            Land::Winter => {
                let dip = step(0.54, 0.66, fbm(p / 110.0, 2, s + 51)) * 17.0;
                base - 0.5 + rough * 2.0 + (wide - 0.45) * 15.0 - dip + hills(12.0, 190.0, 360.0)
            }
            Land::City => {
                let out = (p - self.middle).dot(self.sea) + (fbm(p / 120.0, 2, s + 3) - 0.5) * 60.0;
                let flat = base - 0.4 + (wide - 0.5) * 3.0 + step(120.0, 500.0, far) * 6.0;
                // The quay is a wall.
                flat + (-7.0 - flat) * step(34.0, 37.0, out)
            }
        }
    }
}

impl Ground {
    pub fn new(land: Land, seed: u64, nodes: &[Node]) -> Ground {
        let shape = Shape::new(land, seed, nodes);
        let (mut lo, mut hi) = (DVec2::MAX, DVec2::MIN);
        for n in nodes {
            lo = lo.min(DVec2::new(n.pos.x, n.pos.z));
            hi = hi.max(DVec2::new(n.pos.x, n.pos.z));
        }
        let lo = lo - REACH;
        let size = (((hi.x + REACH - lo.x) / CELL) as usize + 2, ((hi.y + REACH - lo.y) / CELL) as usize + 2);
        let count = size.0 * size.1;
        let place = |i: usize| lo + DVec2::new((i % size.0) as f64, (i / size.0) as f64) * CELL;
        let free: Vec<f64> = (0..count).map(|i| shape.high(place(i))).collect();

        // Each piece of road holds the land up to its edges and keeps it from growing over them.
        let (mut low, mut high, mut away) = (vec![f64::MIN; count], vec![f64::MAX; count], vec![f64::MAX; count]);
        let (rise, reach) = match land {
            Land::Canyon => (2.4, 46.0),
            Land::City => (1.6, 40.0),
            Land::Alps | Land::Winter => (1.1, 56.0),
            _ => (0.62, 56.0),
        };
        for (i, n) in nodes.iter().enumerate().step_by(2) {
            // The land stays low beside the start, where the grandstand is.
            let shoulder = if i < 60 { 24.0 } else { 4.5 };
            let right = n.right();
            let across = DVec2::new(right.x, right.z);
            let flat = across.length();
            if flat < 0.3 {
                continue;
            }
            let across = across / flat;
            let along = DVec2::new(-across.y, across.x);
            let half = n.half * flat;
            // A road far above the land stands on pillars instead.
            let gap = n.pos.y - shape.high(DVec2::new(n.pos.x, n.pos.z));
            let bank = if n.road && n.up.y > 0.6 && n.fwd.y.abs() < 0.36 { step(6.0, 10.0, gap) * 60.0 } else { 900.0 };
            let drop = if n.road { STEP } else { 8.0 };
            let at = DVec2::new(n.pos.x, n.pos.z);
            let cell = |v: f64, most: usize| (v / CELL).clamp(0.0, most as f64 - 1.0) as usize;
            let (from, to) = (at - lo - reach, at - lo + reach);
            for z in cell(from.y, size.1)..=cell(to.y, size.1) {
                for x in cell(from.x, size.0)..=cell(to.x, size.0) {
                    let i = z * size.0 + x;
                    let p = place(i) - at;
                    let (s, a) = (p.dot(across), p.dot(along));
                    let d = (s.abs() - half).max(0.0).hypot((a.abs() - 1.0).max(0.0));
                    if d > reach {
                        continue;
                    }
                    let edge = n.pos.y + s.clamp(-half, half) * right.y / flat - drop;
                    low[i] = low[i].max(edge - (d - 3.0).max(0.0) * 0.45 - bank);
                    high[i] = high[i].min(edge + (d - shoulder).max(0.0) * rise);
                    away[i] = away[i].min(d);
                }
            }
        }
        let mut net: Vec<f64> = (0..count).map(|i| free[i].max(low[i]).min(high[i])).collect();
        for _ in 0..2 {
            let was = net.clone();
            for z in 1..size.1 - 1 {
                for x in 1..size.0 - 1 {
                    let i = z * size.0 + x;
                    if away[i] > 2.6 {
                        let around = was[i - 1] + was[i + 1] + was[i - size.0] + was[i + size.0];
                        net[i] = (was[i] * 0.4 + around * 0.15).min(high[i]);
                    }
                }
            }
        }
        let mut ground = Ground {
            land,
            lo,
            size,
            high: net.into_iter().map(|h| h as f32).collect(),
            away: away.into_iter().map(|d| d.min(999.0) as f32).collect(),
            shape,
            things: Vec::new(),
            blocks: Vec::new(),
        };
        ground.plant(seed, nodes);
        ground
    }

    /// The corner of the net and its size in metres.
    pub fn area(&self) -> (DVec2, DVec2) {
        (self.lo, DVec2::new(self.size.0 as f64 - 1.0, self.size.1 as f64 - 1.0) * CELL)
    }

    fn look(&self, net: &[f32], x: f64, z: f64) -> Option<f64> {
        let p = (DVec2::new(x, z) - self.lo) / CELL;
        if net.is_empty() || p.x < 0.0 || p.y < 0.0 || p.x >= self.size.0 as f64 - 1.0 || p.y >= self.size.1 as f64 - 1.0 {
            return None;
        }
        let (i, j) = (p.x as usize, p.y as usize);
        let (u, v) = (p.x - i as f64, p.y - j as f64);
        let at = |i: usize, j: usize| net[j * self.size.0 + i] as f64;
        Some((at(i, j) * (1.0 - u) + at(i + 1, j) * u) * (1.0 - v) + (at(i, j + 1) * (1.0 - u) + at(i + 1, j + 1) * u) * v)
    }

    /// How high the land is. Everywhere, also far outside the net.
    pub fn high(&self, x: f64, z: f64) -> f64 {
        self.look(&self.high, x, z).unwrap_or_else(|| if self.high.is_empty() { -99.0 } else { self.shape.high(DVec2::new(x, z)) })
    }

    /// Metres to the edge of the nearest road, at most about sixty.
    pub fn away(&self, x: f64, z: f64) -> f64 {
        self.look(&self.away, x, z).unwrap_or(999.0)
    }

    pub fn normal(&self, x: f64, z: f64) -> DVec3 {
        let e = 1.2;
        let dx = self.high(x + e, z) - self.high(x - e, z);
        let dz = self.high(x, z + e) - self.high(x, z - e);
        DVec3::new(-dx, 2.0 * e, -dz).normalize()
    }

    /// Where a wheel meets the land.
    pub fn ray(&self, from: DVec3, dir: DVec3, len: f64) -> Option<Hit> {
        if self.high.is_empty() || dir.y > -0.25 {
            return None;
        }
        let mut dist = 0.0;
        for _ in 0..3 {
            let p = from + dir * dist;
            dist += (p.y - self.high(p.x, p.z)) / -dir.y;
        }
        let p = from + dir * dist;
        (dist > -1.5 && dist < len).then(|| Hit { dist: dist.max(0.0), n: self.normal(p.x, p.z) })
    }

    /// How deep a ball is in the land or in something that stands on it.
    pub fn ball(&self, at: DVec3, r: f64) -> Option<Hit> {
        if self.high.is_empty() {
            return None;
        }
        let over = at.y - self.high(at.x, at.z);
        if over < r * 3.0 {
            let n = self.normal(at.x, at.z);
            let dist = r - over * n.y;
            if dist > 0.0 {
                return Some(Hit { dist, n });
            }
        }
        let cell = (DVec2::new(at.x, at.z) - self.lo) / BLOCK;
        let wide = self.wide();
        if cell.x < 0.0 || cell.y < 0.0 || cell.x as usize >= wide {
            return None;
        }
        for &i in self.blocks.get(cell.y as usize * wide + cell.x as usize)? {
            let t = &self.things[i as usize];
            let d = DVec3::new(at.x - t.foot.x, 0.0, at.z - t.foot.z);
            let far = d.length();
            if far < t.radius + r && far > 1e-6 && at.y < t.foot.y + t.tall {
                return Some(Hit { dist: t.radius + r - far, n: d / far });
            }
        }
        None
    }

    fn wide(&self) -> usize {
        (self.size.0 as f64 * CELL / BLOCK) as usize + 1
    }

    fn plant(&mut self, seed: u64, nodes: &[Node]) {
        let mut dice = Dice(seed ^ 0x7ab5_33d1);
        let deep = (self.size.1 as f64 * CELL / BLOCK) as usize + 1;
        self.blocks = vec![Vec::new(); self.wide() * deep];
        let (lo, area) = self.area();
        // Kind, tries, room to the road, radius, height, and the noise a place needs, so woods have clearings.
        let list: &[(Kind, usize, f64, (f64, f64), (f64, f64), f64)] = match self.land {
            Land::Coast => &[(Kind::House, 420, 14.0, (6.0, 6.0), (6.0, 7.5), 0.50), (Kind::Rock, 900, 9.0, (0.7, 2.6), (1.0, 3.0), 0.0), (Kind::Tree, 5200, 8.0, (0.35, 0.35), (6.0, 14.0), 0.53)],
            Land::Alps => &[(Kind::House, 500, 14.0, (6.5, 6.5), (7.0, 8.5), 0.49), (Kind::Rock, 1500, 8.5, (0.8, 3.4), (1.2, 3.6), 0.0), (Kind::Tree, 9000, 8.0, (0.4, 0.4), (8.0, 19.0), 0.46)],
            Land::Canyon => &[(Kind::Rock, 2600, 9.0, (0.8, 4.2), (1.2, 5.0), 0.0), (Kind::Tree, 2600, 8.0, (0.3, 0.3), (2.6, 5.5), 0.52)],
            Land::Autumn => &[(Kind::House, 420, 14.0, (6.5, 6.5), (6.5, 8.0), 0.51), (Kind::Rock, 500, 9.0, (0.6, 1.8), (0.8, 1.8), 0.0), (Kind::Tree, 9000, 8.0, (0.4, 0.4), (7.0, 15.0), 0.45)],
            Land::Winter => &[(Kind::House, 500, 14.0, (6.5, 6.5), (7.0, 8.5), 0.49), (Kind::Rock, 1000, 9.0, (0.8, 3.0), (1.0, 3.0), 0.0), (Kind::Tree, 8000, 8.0, (0.4, 0.4), (7.0, 17.0), 0.47)],
            Land::City => &[(Kind::House, 2600, 15.0, (9.0, 13.0), (12.0, 58.0), 0.0), (Kind::Tree, 2600, 5.0, (0.3, 0.3), (5.0, 8.0), 0.0)],
        };
        for &(kind, tries, room, wide, tall, wood) in list {
            for _ in 0..tries {
                let (x, z) = (lo.x + area.x * dice.share(), lo.y + area.y * dice.share());
                let (size, more) = (dice.share(), dice.share());
                let radius = wide.0 + (wide.1 - wide.0) * size * size;
                let away = self.away(x, z);
                // The grandstand needs room beside the start.
                let start = nodes[nodes.len().min(29) - 1].pos;
                if (start.x - x).hypot(start.z - z) < 36.0 + radius {
                    continue;
                }
                if away < room + radius || (kind != Kind::Tree && away > 900.0 && self.land != Land::City) {
                    continue;
                }
                let grown = fbm(DVec2::new(x, z) / 44.0, 3, seed + 77 + kind as u64);
                let foot = self.high(x, z);
                let level = self.normal(x, z).y;
                let steep = match kind {
                    Kind::House => 0.95,
                    Kind::Tree => 0.80,
                    Kind::Rock => 0.70,
                };
                if grown < wood || foot < 1.6 || level < steep {
                    continue;
                }
                let gap = if kind == Kind::Tree { 2.2 } else { radius + 1.5 };
                let taken = self.things.iter().rev().any(|t| {
                    let far = t.radius.max(if t.kind == Kind::Tree { 2.0 } else { t.radius }) + gap;
                    (t.foot.x - x).abs() < far && (t.foot.z - z).abs() < far
                });
                if taken {
                    continue;
                }
                let turn = if kind == Kind::House {
                    let near = nodes.iter().step_by(4).min_by(|a, b| {
                        let d = |n: &Node| (n.pos.x - x) * (n.pos.x - x) + (n.pos.z - z) * (n.pos.z - z);
                        d(a).total_cmp(&d(b))
                    });
                    near.map_or(0.0, |n| atan2(n.pos.x - x, n.pos.z - z))
                } else {
                    dice.share() * std::f64::consts::TAU
                };
                let tall = tall.0 + (tall.1 - tall.0) * more * if self.land == Land::City { more } else { 1.0 };
                self.things.push(Thing { kind, foot: DVec3::new(x, foot, z), radius, tall, turn });
                let i = self.things.len() as u32 - 1;
                let block = |v: f64| (v / BLOCK).max(0.0) as usize;
                let (x, z) = (x - lo.x, z - lo.y);
                let r = radius + 1.0;
                for bz in block(z - r)..=block(z + r).min(deep - 1) {
                    for bx in block(x - r)..=block(x + r).min(self.wide() - 1) {
                        let wide = self.wide();
                        self.blocks[bz * wide + bx].push(i);
                    }
                }
            }
        }
    }
}
