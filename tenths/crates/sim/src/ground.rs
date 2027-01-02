//! The land a track lies in: a net of heights that carries the road, falls away under jumps and rises around it, and
//! what stands on it. Cars that leave the road drive on.

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use crate::collide::{Hit, WALL_THICKNESS};
use crate::math::{Dice, atan2, cos, sin, smooth};
use crate::track::{Landmark, Node, Sight, Surface};
use crate::yards::{self, What};

/// What a region looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Palms on white sand, and towers of green rock in flat water.
    Lagoon,
    /// A quay full of containers.
    Port,
    /// Black rock around lakes of lava.
    Volcano,
    /// Green terraces with cherry trees and paper lanterns.
    Blossom,
    /// A white salt lake under a thin mirror of water.
    Salt,
    /// Peaks that stand in a sea of clouds.
    Summit,
    /// Towers, canals and neon.
    Metro,
    /// Deep spruce woods with gravel roads.
    Timber,
    /// Red walls high over a river.
    Gorge,
    /// Short grass, concrete and hangars.
    Airfield,
}

impl Land {
    /// Whether open water reaches the horizon.
    pub fn sea(self) -> bool {
        matches!(self, Land::Coast | Land::City | Land::Lagoon | Land::Port | Land::Summit)
    }
}

/// The part of an airfield that is as level as the start: from the runway to the hangars. Tracks start at x = 0 and
/// look to -z.
pub const APRON: (DVec2, DVec2) = (DVec2::new(-215.0, -1010.0), DVec2::new(-28.0, 210.0));

/// Metres from a place to the apron, 0 on it.
fn off_apron(p: DVec2) -> f64 {
    let (lo, hi) = APRON;
    (lo - p).max(p - hi).max(DVec2::ZERO).length()
}

/// Where the tracks of the day may lie.
pub const LANDS: [Land; 6] = [Land::Coast, Land::Alps, Land::Canyon, Land::Autumn, Land::Winter, Land::City];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Tree,
    Rock,
    House,
    /// People behind a fence.
    Crowd,
    Lamp,
    Sign,
    /// Something on a field.
    Prop(What),
}

/// Something that stands on the land. A car that hits it glides off a round post of this radius, or off a long one.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Thing {
    pub kind: Kind,
    pub foot: DVec3,
    pub radius: f64,
    pub tall: f64,
    /// Houses look at the road.
    pub turn: f64,
    /// Half the length of its middle line, which runs the way it looks.
    pub long: f64,
}

impl Thing {
    /// Level, from its middle line to this place.
    pub fn off(&self, p: DVec3) -> DVec3 {
        let to = DVec2::new(p.x - self.foot.x, p.z - self.foot.z);
        let d = if self.long > 0.0 { yards::off_line(to, DVec2::new(sin(self.turn), cos(self.turn)), self.long) } else { to };
        DVec3::new(d.x, 0.0, d.y)
    }
}

type Wild = (Kind, usize, f64, (f64, f64), (f64, f64), f64);

const CELL: f64 = 2.5;
/// How far the net goes beyond the road.
const REACH: f64 = 170.0;
/// The land lies this far under the edge of the road.
const STEP: f64 = 0.08;
/// This far beside the road the land lies level with it, and then it falls away gently.
const VERGE: f64 = 11.0;
const FALL: f64 = 0.36;
/// A road less than the first height over the wild land gets a bank of earth under it, over the second it is a bridge.
const BRIDGE: (f64, f64) = (17.0, 23.0);
/// Metres from the middle of a jump in the lagoon to the water beside it.
pub const SHORE: f64 = 32.0;
const BLOCK: f64 = 16.0;
/// How high the salt lies over the sea.
const SALT: f64 = 1.2;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Ground {
    pub land: Land,
    lo: DVec2,
    size: (usize, usize),
    high: Vec<f32>,
    /// Metres to the edge of the nearest road.
    away: Vec<f32>,
    /// Whether it is short grass.
    lawn: Vec<bool>,
    shape: Shape,
    pub things: Vec<Thing>,
    /// The things in each block of the net.
    blocks: Vec<Vec<u32>>,
}

/// The land as it would be without the road.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Shape {
    land: Land,
    seed: u64,
    /// A few places on the road.
    marks: Vec<DVec3>,
    middle: DVec2,
    /// Which way the sea is.
    sea: DVec2,
    /// How high the hills are that road and land share. 0 leaves the land to itself, as roads without hills need it.
    hills: f64,
    views: Vec<Landmark>,
    /// Bridges: the middle, the way of the road, half the length and how deep the ravine is.
    ravines: Vec<(DVec2, DVec2, f64, f64)>,
}

/// The hills under a road: long ones to roll over, and small ones between them that a quick car feels.
pub(crate) fn swell(x: f64, z: f64, seed: u64) -> f64 {
    let p = DVec2::new(x, z);
    (noise(p / 150.0, seed + 301) - 0.5) * 13.0 + (noise(p / 64.0, seed + 302) - 0.5) * 3.2
}

fn hash(x: i64, z: i64, seed: u64) -> f64 {
    let mut h = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (z as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f) ^ seed.wrapping_mul(0x1656_67b1_9e37_79f9);
    h = (h ^ (h >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 29;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Smooth random heights, 0 to 1.
pub(crate) fn noise(p: DVec2, seed: u64) -> f64 {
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
    fn new(land: Land, seed: u64, nodes: &[Node], views: &[Landmark], hills: f64) -> Shape {
        let marks: Vec<DVec3> = nodes.iter().step_by(36).filter(|n| n.up.y > 0.5).map(|n| n.pos).collect();
        let sum: DVec3 = marks.iter().sum();
        let middle = sum / marks.len() as f64;
        let turn = (seed % 8) as f64 * std::f64::consts::FRAC_PI_4;
        let sea = DVec2::new(libm::cos(turn), libm::sin(turn));
        let flat = |v: DVec3| DVec2::new(v.x, v.z);
        let mut ravines = Vec::new();
        let mut i = 0;
        while i < nodes.len() {
            let long = nodes[i..].iter().take_while(|n| n.span > 0.0).count();
            if long > 1 {
                let (a, b) = (&nodes[i], &nodes[i + long - 1]);
                ravines.push((flat(a.pos + b.pos) / 2.0, flat(b.pos - a.pos).normalize(), a.pos.distance(b.pos) / 2.0, a.span));
            }
            i += long.max(1);
        }
        Shape {
            land,
            seed,
            marks,
            middle: DVec2::new(middle.x, middle.z),
            sea,
            hills,
            views: views.to_vec(),
            ravines,
        }
    }

    fn high(&self, p: DVec2) -> f64 {
        let (wild, base, far) = self.wild(p);
        if self.hills == 0.0 {
            return wild;
        }
        // The hills under the road go on beside it, and only further out the land does what it wants.
        let rough = (fbm(p / 26.0, 3, self.seed + 5) - 0.5) * 2.0;
        let mut high = base - 0.7 + rough * 0.8;
        let own = if self.land == Land::Airfield { step(70.0, 16.0, off_apron(p)) } else { 0.0 };
        high += (wild - high) * step(24.0, 85.0, far).max(own);
        for v in &self.views {
            let d = p.distance(DVec2::new(v.at.x, v.at.z));
            // An edge that is never a clean circle.
            let ragged = |wide: f64| d + (fbm(p / (wide * 0.4), 3, self.seed + 91) - 0.5) * wide * 0.45;
            match v.sight {
                Sight::Peak { wide, high: tall } if d < wide * 1.3 => {
                    let up = (1.0 - ragged(wide) / wide).clamp(0.0, 1.0);
                    high += tall * up * up.sqrt() * (1.0 + rough * 0.10);
                }
                Sight::Mesa { wide, high: tall } if d < wide * 1.3 => {
                    let r = ragged(wide);
                    high += tall * (step(wide, wide * 0.86, r) * 0.62 + step(wide * 0.78, wide * 0.68, r) * 0.38);
                }
                Sight::Lake(wide) if d < wide * 1.3 => high += (-5.0 - high) * step(wide, wide * 0.62, ragged(wide)),
                Sight::Crater { wide, high: tall } if d < wide * 1.3 => {
                    let r = ragged(wide) / wide;
                    high += tall * step(1.0, 0.66, r);
                    high += (-6.0 - high) * step(0.58, 0.40, r);
                }
                _ => {}
            }
        }
        for &(middle, way, half, deep) in &self.ravines {
            let d = p - middle;
            let (a, s) = (d.dot(way).abs(), d.perp_dot(way).abs());
            let bend = (fbm(p / 34.0, 2, self.seed + 95) - 0.5) * 16.0 * step(16.0, 40.0, s);
            high -= deep * step(half + 1.0, half * 0.45, a + bend) * step(170.0, 90.0, s);
        }
        high
    }

    /// The land by itself, the height of the road around here and how far away that is.
    fn wild(&self, p: DVec2) -> (f64, f64, f64) {
        // The height of the road around here, and how far away it is.
        let (mut sum, mut weight, mut close) = (0.0, 0.0, 0.0);
        let apart = |m: &DVec3| (m.x - p.x) * (m.x - p.x) + (m.z - p.y) * (m.z - p.y);
            for m in &self.marks {
                let d = apart(m);
                let w = 1.0 / (d + 700.0);
                sum += (m.y - if self.hills > 0.0 { self.hills * swell(m.x, m.z, self.seed) } else { 0.0 }) * w * w;
                weight += w * w;
                let c = 1.0 / (d + 40.0);
                close += c * c * c;
            }
            let hill = if self.hills > 0.0 { self.hills * swell(p.x, p.y, self.seed) } else { 0.0 };
            let (base, far) = (sum / weight + hill, (1.0 / libm::cbrt(close)).sqrt());
        let s = self.seed;
        let rough = (fbm(p / 26.0, 3, s + 5) - 0.5) * 2.0;
        let wide = fbm(p / 95.0, 3, s + 9);
        let hills = |low: f64, high: f64, reach: f64| {
            let ridge = 1.0 - (fbm(p / 210.0, 5, s + 21) - 0.5).abs() * 2.6;
            step(35.0, reach, far) * (low + (high - low) * ridge.max(0.0) * ridge.max(0.0))
        };
        let high = match self.land {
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
            Land::Lagoon => {
                let shore = far + (fbm(p / 70.0, 3, s + 3) - 0.5) * 95.0;
                let dry = base - 1.2 + rough * 1.0 + (wide - 0.5) * 5.0;
                // Rock that stands straight up out of the water.
                let up = step(0.565, 0.60, fbm(p / 62.0, 3, s + 23) + rough * 0.012) * step(30.0, 52.0, far);
                let tall = 16.0 + 62.0 * noise(p / 88.0, s + 29) + rough * 7.0;
                let flat = dry + (-3.4 + rough * 0.8 - dry) * step(14.0, 46.0, shore);
                flat + (tall - flat) * up
            }
            Land::Port => {
                let out = (p - self.middle).dot(self.sea) + (fbm(p / 150.0, 2, s + 3) - 0.5) * 30.0;
                let flat = base - 0.5;
                flat + (-7.0 - flat) * step(52.0, 54.0, out)
            }
            Land::Volcano => {
                let lake = step(0.50, 0.565, fbm(p / 105.0, 3, s + 61)) * step(6.0, 30.0, far);
                let dry = base - 1.5 + rough * 3.4 + (wide - 0.45) * 22.0;
                dry + (-6.0 - dry) * lake + hills(20.0, 205.0, 330.0) * (1.0 - lake * step(430.0, 160.0, far))
            }
            Land::Blossom => {
                // Hills cut into steps, each with a short steep edge.
                let hill = base - 1.0 + (wide - 0.42) * 26.0 + hills(6.0, 84.0, 400.0);
                let (floor, part) = ((hill / 3.2).floor(), (hill / 3.2).rem_euclid(1.0));
                let dip = step(0.56, 0.66, fbm(p / 120.0, 2, s + 41)) * 20.0;
                (floor + step(0.80, 0.97, part)) * 3.2 + rough * 0.22 - dip
            }
            Land::Salt => {
                let island = step(0.60, 0.68, fbm(p / 90.0, 3, s + 23)) * step(40.0, 90.0, far) * 9.0;
                SALT + rough * 0.04 + island + step(420.0, 900.0, far) * 120.0 * (1.0 - (fbm(p / 260.0, 5, s + 21) - 0.5).abs() * 2.4).max(0.0)
            }
            Land::Summit => {
                // Steep on all sides, down into the clouds.
                let crag = 1.0 - (fbm(p / 74.0, 4, s + 27) - 0.5).abs() * 2.8;
                // Here and there the ridge is gone and the road goes over on pillars.
                let gap = step(0.53, 0.60, fbm(p / 85.0, 2, s + 39)) * 60.0;
                let ridge = base - 3.0 + rough * 3.0 + (wide - 0.45) * 20.0 - gap;
                let fall = step(8.0, 66.0, far) * (base + 14.0);
                let peaks = step(130.0, 230.0, far) * step(0.58, 0.72, fbm(p / 150.0, 3, s + 33)) * (base * 0.7 + 110.0 * crag.max(0.0));
                ridge - fall + crag.max(0.0) * 9.0 * step(8.0, 40.0, far) + peaks
            }
            Land::Metro => {
                let flat = base - 0.4 + (wide - 0.5) * 3.0 + step(140.0, 520.0, far) * 8.0;
                // Canals between straight walls.
                let canal = (fbm(p / 270.0, 2, s + 19) - 0.5).abs();
                flat + (-5.0 - flat) * step(0.080, 0.072, canal)
            }
            Land::Timber => {
                let lake = step(0.57, 0.67, fbm(p / 135.0, 2, s + 41)) * 27.0;
                base - 0.5 + rough * 1.6 + (wide - 0.45) * 17.0 - lake + hills(5.0, 96.0, 430.0)
            }
            Land::Gorge => {
                let up = fbm(p / 115.0, 4, s + 13) + rough * 0.016;
                let steps = step(0.38, 0.415, up) * 9.0 + step(0.50, 0.53, up) * 13.0 + step(0.585, 0.61, up) * 15.0 + step(0.67, 0.695, up) * 17.0;
                let mesa = step(80.0, 380.0, far) * step(0.44, 0.54, fbm(p / 180.0, 4, s + 17)) * 70.0;
                let dry = base - 11.0 + steps + rough + mesa;
                // The river has cut down to its bed in two steps.
                let river = (fbm(p / 290.0, 2, s + 19) - 0.5).abs() + rough * 0.004;
                dry + (-4.5 - dry) * (step(0.120, 0.106, river) * 0.45 + step(0.074, 0.058, river) * 0.55)
            }
            Land::Airfield => {
                let level = self.marks.first().map_or(base, |m| m.y) - 0.45;
                let field = base - 0.4 + rough * 0.25 + (wide - 0.5) * 2.6 + step(260.0, 700.0, far) * wide * 34.0;
                field + (level - field) * step(70.0, 16.0, off_apron(p))
            }
        };
        (high, base, far)
    }
}

/// Whether there is land beside the road at each node, and not the drop from a bridge.
pub(crate) fn verges(land: Land, seed: u64, nodes: &[Node], views: &[Landmark], hills: f64) -> Vec<bool> {
    let shape = Shape::new(land, seed, nodes, views, hills);
    held(nodes).into_iter().zip(jumped(nodes)).zip(nodes).map(|((held, jumped), n)| held && (jumped || n.pos.y - shape.high(DVec2::new(n.pos.x, n.pos.z)) < BRIDGE.0)).collect()
}

/// Whether the land can carry the road at each node: not on a bridge, a wall or a loop.
fn held(nodes: &[Node]) -> Vec<bool> {
    let mut over = vec![false; nodes.iter().map(|n| n.block).max().unwrap_or(0) + 1];
    for n in nodes.iter().filter(|n| n.up.y < 0.0) {
        over[n.block] = true;
    }
    nodes.iter().map(|n| n.span == 0.0 && n.up.y > 0.6 && n.fwd.y.abs() < if over[n.block] { 0.36 } else { 0.8 }).collect()
}

/// Whether a jump is so close that the land has to be there, however high the road is.
fn jumped(nodes: &[Node]) -> Vec<bool> {
    let mut near = vec![false; nodes.len()];
    for i in (0..nodes.len()).filter(|i| !nodes[*i].road) {
        near[i.saturating_sub(50)..(i + 50).min(nodes.len())].fill(true);
    }
    near
}

/// How rough the land is to drive on this far from the road: 0 on the dirt beside it, 1 out in the wild.
pub fn rough(away: f64) -> f64 {
    step(VERGE - 1.0, VERGE + 5.0, away)
}

impl Ground {
    pub fn new(land: Land, seed: u64, nodes: &[Node], views: &[Landmark], hills: f64) -> Ground {
        let shape = Shape::new(land, seed, nodes, views, hills);
        let (mut lo, mut hi) = (DVec2::MAX, DVec2::MIN);
        for n in nodes {
            lo = lo.min(DVec2::new(n.pos.x, n.pos.z));
            hi = hi.max(DVec2::new(n.pos.x, n.pos.z));
        }
        let lo = lo - REACH;
        let size = (((hi.x + REACH - lo.x) / CELL) as usize + 2, ((hi.y + REACH - lo.y) / CELL) as usize + 2);
        let count = size.0 * size.1;
        let place = |i: usize| lo + DVec2::new((i % size.0) as f64, (i / size.0) as f64) * CELL;
        let mut free = vec![0.0; count];
        std::thread::scope(|s| {
            let part = count.div_ceil(4);
            for (k, free) in free.chunks_mut(part).enumerate() {
                let (shape, place) = (&shape, &place);
                let mut fill = move || {
                    for (i, free) in free.iter_mut().enumerate() {
                        *free = shape.high(place(k * part + i));
                    }
                };
                // The web has no threads.
                if cfg!(target_arch = "wasm32") {
                    fill();
                } else {
                    s.spawn(fill);
                }
            }
        });

        // Each piece of road holds the land up to its edges and keeps it from growing over them.
        let (mut low, mut high, mut away) = (vec![f64::MIN; count], vec![f64::MAX; count], vec![f64::MAX; count]);
        // Short grass lies on the mean height of the road around it, the near parts counting most.
        let mut mown = vec![(0.0, 0.0); count];
        let mut lawn = vec![false; count];
        let mut bare = vec![f64::MAX; count];
        let (rise, reach) = match land {
            Land::Canyon | Land::Gorge => (2.4, 46.0),
            Land::City | Land::Metro => (1.6, 40.0),
            Land::Alps | Land::Winter | Land::Volcano => (1.1, 56.0),
            Land::Blossom => (0.9, 50.0),
            Land::Summit => (1.4, 50.0),
            Land::Lagoon => (1.5, 46.0),
            Land::Port => (1.6, 40.0),
            _ => (0.62, 56.0),
        };
        let (held, jumped) = (held(nodes), jumped(nodes));
        for (i, n) in nodes.iter().enumerate().step_by(2) {
            // The land stays low beside the start, where the grandstand is.
            let shoulder = if i < 60 { 24.0 } else { VERGE };
            let right = n.right();
            let across = DVec2::new(right.x, right.z);
            let flat = across.length();
            if flat < 0.3 {
                // A road that stands on its edge: the land stays under it.
                let low = n.at(-n.half, 0.0).y.min(n.at(n.half, 0.0).y) - 1.2;
                let (at, reach) = (DVec2::new(n.pos.x, n.pos.z), 40.0);
                let cell = |v: f64, most: usize| (v / CELL).clamp(0.0, most as f64 - 1.0) as usize;
                let (from, to) = (at - lo - reach, at - lo + reach);
                for z in cell(from.y, size.1)..=cell(to.y, size.1) {
                    for x in cell(from.x, size.0)..=cell(to.x, size.0) {
                        let i = z * size.0 + x;
                        let d = place(i).distance(at);
                        high[i] = high[i].min(low + (d - 11.0).max(0.0) * rise);
                        away[i] = away[i].min(d);
                    }
                }
                continue;
            }
            let across = across / flat;
            let along = DVec2::new(-across.y, across.x);
            let half = n.half * flat;
            // A road far above the land stands on pillars instead.
            let gap = n.pos.y - shape.high(DVec2::new(n.pos.x, n.pos.z));
            let bank = match held[i] {
                true if n.lawn == [0.0; 2] && !jumped[i] && n.yard.is_none() => step(BRIDGE.0, BRIDGE.1, gap) * 60.0,
                true => 0.0,
                false => 900.0,
            };
            // Under a jump the land itself is what a car drives on.
            let drop = if n.span > 0.0 { 8.0 } else if n.road { STEP } else { 0.0 };
            let slope = n.fwd.y.abs() * 1.3;
            let slack = if n.up.y > 0.97 { slope.max(0.25) } else { slope };
            let at = DVec2::new(n.pos.x, n.pos.z);
            let cell = |v: f64, most: usize| (v / CELL).clamp(0.0, most as f64 - 1.0) as usize;
            // Around a field it looks further than its middle.
            let far = if n.yard.is_some() { reach + half } else { reach };
            let (from, to) = (at - lo - far, at - lo + far);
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
                    bare[i] = bare[i].min(d);
                    let short = n.lawn[(s > 0.0) as usize];
                    if short > 0.0 {
                        let w = 1.0 / (d * d + 6.0);
                        mown[i] = (mown[i].0 + edge * w * w, mown[i].1 + w * w);
                        lawn[i] |= d > 0.0 && d < short;
                    }
                    // Only straight beside it, or a road on a slope would dig up the road further on.
                    let d = if a.abs() < 1.5 { (d - short).max(0.0) } else { d };
                    low[i] = low[i].max(edge - (d - VERGE).max(0.0) * FALL - bank);
                    // The road further on may lie lower without pulling the land down here.
                    // The land before a bridge stays up to its lip.
                    let slack = if n.span > 0.0 { 4.0 } else { slack };
                    high[i] = high[i].min(edge + (a.abs() - 1.0).max(0.0) * slack + (d - shoulder).max(0.0) * rise);
                    away[i] = away[i].min(d);
                }
            }
        }
        let mut net: Vec<f64> = (0..count).map(|i| free[i].max(low[i]).min(high[i])).collect();
        for i in (0..count).filter(|i| lawn[*i] && bare[*i] > 3.0) {
            net[i] = mown[i].0 / mown[i].1;
            high[i] = f64::MAX;
        }
        // In the lagoon a strait runs up to the jump from its right side, wide enough for what lives in it.
        if land == Land::Lagoon
            && let Some(from) = nodes.iter().position(|n| !n.road)
        {
            let gap = nodes[from..].iter().take_while(|n| !n.road).count();
            let (n, long) = (&nodes[from + gap / 2], nodes[from].pos.distance(nodes[from + gap].pos));
            let at = DVec2::new(n.pos.x, n.pos.z);
            let along = DVec2::new(n.fwd.x, n.fwd.z).normalize();
            for i in 0..count {
                let d = place(i) - at;
                let (a, s) = (d.dot(along).abs(), -d.perp_dot(along) - SHORE);
                if s < 0.0 {
                    continue;
                }
                let edge = long / 2.0 - 1.0 + step(14.0, 50.0, s) * (6.0 + 14.0 * fbm(place(i) / 30.0, 2, seed + 71));
                if s < 105.0 && a < edge + 3.0 {
                    let deep = net[i] + (-7.0 - net[i]) * step(edge + 3.0, edge - 2.0, a) * step(105.0, 85.0, s) * step(0.0, 9.0, s);
                    net[i] = net[i].min(deep);
                    high[i] = high[i].min(net[i]);
                }
            }
        }
        for _ in 0..2 {
            let was = net.clone();
            for z in 1..size.1 - 1 {
                for x in 1..size.0 - 1 {
                    let i = z * size.0 + x;
                    if away[i] > 2.6 || (lawn[i] && bare[i] > 3.0) {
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
            lawn,
            shape,
            things: Vec::new(),
            blocks: Vec::new(),
        };
        ground.clear(nodes);
        ground.plant(seed, nodes);
        ground
    }

    /// Presses the land down wherever it would stand out of the road.
    fn clear(&mut self, nodes: &[Node]) {
        for _ in 0..6 {
            for n in nodes.iter().filter(|n| n.road && n.up.y > 0.1) {
                let (l, r) = (n.edge(0) + WALL_THICKNESS, n.edge(1) + WALL_THICKNESS);
                let count = ((l + r) / 1.1).ceil();
                for k in 0..=count as usize {
                    let p = n.at((l + r) * k as f64 / count - l, 0.0);
                    let Some(parts) = self.corners(p.x, p.z) else { continue };
                    let over = parts.iter().map(|(i, part)| self.high[*i] as f64 * part).sum::<f64>() - (p.y - STEP * 0.8);
                    if over > 0.0 {
                        let all: f64 = parts.iter().map(|(_, part)| part * part).sum();
                        for (i, part) in parts {
                            self.high[i] -= (over * part / all) as f32;
                        }
                    }
                }
            }
        }
    }

    /// No land yet, only which one it will be.
    pub fn bare(land: Land) -> Ground {
        Ground { land, ..Ground::default() }
    }

    /// The corner of the net and its size in metres.
    pub fn area(&self) -> (DVec2, DVec2) {
        (self.lo, DVec2::new(self.size.0 as f64 - 1.0, self.size.1 as f64 - 1.0) * CELL)
    }

    /// The corners of the triangle of the net at this place and the share of each. The picture has the same triangles.
    fn corners(&self, x: f64, z: f64) -> Option<[(usize, f64); 3]> {
        let p = (DVec2::new(x, z) - self.lo) / CELL;
        if self.high.is_empty() || p.x < 0.0 || p.y < 0.0 || p.x >= self.size.0 as f64 - 1.0 || p.y >= self.size.1 as f64 - 1.0 {
            return None;
        }
        let (i, j) = (p.x as usize, p.y as usize);
        let (u, v) = (p.x - i as f64, p.y - j as f64);
        let at = j * self.size.0 + i;
        let (right, up) = (at + 1, at + self.size.0);
        Some(if u + v < 1.0 { [(at, 1.0 - u - v), (right, u), (up, v)] } else { [(up + 1, u + v - 1.0), (up, 1.0 - u), (right, 1.0 - v)] })
    }

    fn look(&self, net: &[f32], x: f64, z: f64) -> Option<f64> {
        Some(self.corners(x, z)?.into_iter().map(|(i, part)| net[i] as f64 * part).sum())
    }

    /// How high the land is. Everywhere, also far outside the net.
    pub fn high(&self, x: f64, z: f64) -> f64 {
        self.look(&self.high, x, z).unwrap_or_else(|| if self.high.is_empty() { -99.0 } else { self.shape.high(DVec2::new(x, z)) })
    }

    /// Metres to the edge of the nearest road, at most about sixty.
    pub fn away(&self, x: f64, z: f64) -> f64 {
        self.look(&self.away, x, z).unwrap_or(999.0)
    }

    /// Whether there is short grass here.
    pub fn short(&self, x: f64, z: f64) -> bool {
        let p = (DVec2::new(x, z) - self.lo) / CELL + 0.5;
        p.x >= 0.0 && p.y >= 0.0 && (p.x as usize) < self.size.0 && self.lawn.get(p.y as usize * self.size.0 + p.x as usize) == Some(&true)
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
        // On steep land beside a car on its side it finds nothing true.
        let found = (p.y - self.high(p.x, p.z)).abs() < 0.05;
        (found && dist > -1.5 && dist < len).then(|| Hit {
            dist: dist.max(0.0),
            n: self.normal(p.x, p.z),
            skin: if self.short(p.x, p.z) { Surface::Grass } else { Surface::Road },
            soft: !self.short(p.x, p.z),
        })
    }

    /// How deep a ball is in the land or in something that stands on it. `road` is the height of the road under the ball:
    /// where a bridge leaves the land, the steep bank below it must not push the car.
    pub fn ball(&self, at: DVec3, r: f64, road: Option<f64>) -> Option<Hit> {
        if self.high.is_empty() {
            return None;
        }
        let high = self.high(at.x, at.z);
        let over = at.y - high;
        if over < r * 3.0 && road.is_none_or(|y| y < high) {
            let n = self.normal(at.x, at.z);
            let dist = r - over * n.y;
            if dist > 0.0 {
                return Some(Hit { dist, n, skin: Surface::Road, soft: true });
            }
        }
        let cell = (DVec2::new(at.x, at.z) - self.lo) / BLOCK;
        let wide = self.wide();
        if cell.x < 0.0 || cell.y < 0.0 || cell.x as usize >= wide {
            return None;
        }
        for &i in self.blocks.get(cell.y as usize * wide + cell.x as usize)? {
            let t = &self.things[i as usize];
            let d = t.off(at);
            let far = d.length();
            if far < t.radius + r && far > 1e-6 && at.y < t.foot.y + t.tall {
                return Some(Hit { dist: t.radius + r - far, n: d / far, skin: Surface::Road, soft: true });
            }
        }
        None
    }

    fn wide(&self) -> usize {
        (self.size.0 as f64 * CELL / BLOCK) as usize + 1
    }

    /// Kind, tries, room to the road, radius, height, and the noise a place needs, so woods have clearings.
    fn wild(&self) -> &'static [Wild] {
        match self.land {
            Land::Coast => &[(Kind::House, 420, 14.0, (6.0, 6.0), (6.0, 7.5), 0.50), (Kind::Rock, 900, 9.0, (0.7, 2.6), (1.0, 3.0), 0.0), (Kind::Tree, 5200, 8.0, (0.35, 0.35), (6.0, 14.0), 0.53)],
            Land::Alps => &[(Kind::House, 500, 14.0, (6.5, 6.5), (7.0, 8.5), 0.49), (Kind::Rock, 1500, 8.5, (0.8, 3.4), (1.2, 3.6), 0.0), (Kind::Tree, 9000, 8.0, (0.4, 0.4), (8.0, 19.0), 0.46)],
            Land::Canyon => &[(Kind::Rock, 2600, 9.0, (0.8, 4.2), (1.2, 5.0), 0.0), (Kind::Tree, 2600, 8.0, (0.3, 0.3), (2.6, 5.5), 0.52)],
            Land::Autumn => &[(Kind::House, 420, 14.0, (6.5, 6.5), (6.5, 8.0), 0.51), (Kind::Rock, 500, 9.0, (0.6, 1.8), (0.8, 1.8), 0.0), (Kind::Tree, 9000, 8.0, (0.4, 0.4), (7.0, 15.0), 0.45)],
            Land::Winter => &[(Kind::House, 500, 14.0, (6.5, 6.5), (7.0, 8.5), 0.49), (Kind::Rock, 1000, 9.0, (0.8, 3.0), (1.0, 3.0), 0.0), (Kind::Tree, 8000, 8.0, (0.4, 0.4), (7.0, 17.0), 0.47)],
            Land::City => &[(Kind::House, 2600, 15.0, (9.0, 13.0), (12.0, 58.0), 0.0), (Kind::Tree, 2600, 5.0, (0.3, 0.3), (5.0, 8.0), 0.0)],
            Land::Lagoon => &[(Kind::House, 160, 11.0, (4.5, 4.5), (4.5, 5.5), 0.45), (Kind::Rock, 900, 8.5, (0.7, 2.8), (1.0, 3.2), 0.0), (Kind::Tree, 9000, 6.5, (0.3, 0.3), (6.5, 12.5), 0.44)],
            Land::Port => &[(Kind::House, 3200, 6.0, (7.2, 7.2), (2.6, 16.0), 0.36)],
            Land::Blossom => &[(Kind::House, 260, 14.0, (6.0, 6.0), (6.5, 8.0), 0.52), (Kind::Rock, 380, 9.0, (0.6, 1.8), (0.8, 1.8), 0.0), (Kind::Tree, 5600, 8.5, (0.4, 0.4), (6.5, 11.5), 0.47)],
            Land::Salt => &[(Kind::Rock, 420, 12.0, (1.2, 3.4), (1.0, 2.6), 0.50)],
            Land::Summit => &[(Kind::Rock, 2600, 8.5, (0.8, 4.2), (1.2, 5.5), 0.0), (Kind::Tree, 1500, 8.0, (0.35, 0.35), (4.0, 9.0), 0.50)],
            Land::Metro => &[(Kind::House, 3000, 16.0, (9.0, 13.0), (16.0, 88.0), 0.0), (Kind::Tree, 2200, 5.5, (0.3, 0.3), (5.0, 8.0), 0.0)],
            Land::Timber => &[(Kind::House, 90, 16.0, (6.5, 6.5), (6.5, 8.0), 0.50), (Kind::Rock, 800, 9.0, (0.6, 2.4), (0.8, 2.4), 0.0), (Kind::Tree, 11000, 8.0, (0.4, 0.4), (10.0, 23.0), 0.41)],
            Land::Gorge => &[(Kind::Rock, 2800, 9.0, (0.8, 4.4), (1.2, 5.4), 0.0), (Kind::Tree, 1800, 8.0, (0.3, 0.3), (2.6, 5.5), 0.52)],
            Land::Airfield => &[(Kind::House, 40, 60.0, (6.0, 6.0), (6.0, 7.5), 0.52), (Kind::Tree, 3600, 38.0, (0.4, 0.4), (7.0, 14.0), 0.53)],
            Land::Volcano => &[(Kind::Rock, 3400, 8.5, (0.7, 4.6), (1.0, 6.5), 0.0), (Kind::Tree, 1500, 8.0, (0.3, 0.3), (4.0, 9.0), 0.52)],
        }
    }

    fn plant(&mut self, seed: u64, nodes: &[Node]) {
        let mut dice = Dice(seed ^ 0x7ab5_33d1);
        let deep = (self.size.1 as f64 * CELL / BLOCK) as usize + 1;
        self.blocks = vec![Vec::new(); self.wide() * deep];
        for (_, what, foot, turn) in yards::standing(nodes) {
            let (long, radius, tall) = what.size();
            self.stand(Thing { kind: Kind::Prop(what), foot, radius, tall, turn, long });
        }
        let (lo, area) = self.area();
        let list = self.wild();
        for &(kind, tries, room, wide, tall, wood) in list {
            for _ in 0..tries {
                let (x, z) = (lo.x + area.x * dice.share(), lo.y + area.y * dice.share());
                let (size, more) = (dice.share(), dice.share());
                let salt = match kind {
                    Kind::Tree => 0,
                    Kind::Rock => 1,
                    _ => 2,
                };
                let radius = wide.0 + (wide.1 - wide.0) * size * size;
                let away = self.away(x, z);
                // The grandstand needs room beside the start.
                let start = nodes[nodes.len().min(29) - 1].pos;
                if (start.x - x).hypot(start.z - z) < 36.0 + radius {
                    continue;
                }
                // So does what stands on a sight.
                if self.shape.views.iter().any(|v| (v.at.x - x).hypot(v.at.z - z) < 20.0 + radius) {
                    continue;
                }
                let room = if matches!(self.land, Land::City | Land::Port) { room } else { room.max(VERGE + 1.0) };
                if self.land == Land::Airfield && off_apron(DVec2::new(x, z)) < 20.0 {
                    continue;
                }
                if away < room + radius || (kind != Kind::Tree && away > 900.0 && !matches!(self.land, Land::City | Land::Port | Land::Metro | Land::Airfield)) {
                    continue;
                }
                let grown = fbm(DVec2::new(x, z) / 44.0, 3, seed + 77 + salt);
                let foot = self.high(x, z);
                let level = self.normal(x, z).y;
                let steep = match kind {
                    Kind::House => 0.95,
                    Kind::Tree => 0.80,
                    _ => 0.70,
                };
                if grown < wood || foot < if self.land == Land::Lagoon { 0.9 } else { 1.6 } || level < steep {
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
                let tall = tall.0 + (tall.1 - tall.0) * more * if matches!(self.land, Land::City | Land::Metro) { more } else { 1.0 };
                self.stand(Thing { kind, foot: DVec3::new(x, foot, z), radius, tall, turn, long: 0.0 });
            }
        }
    }

    /// Puts it on the land, where cars find it.
    fn stand(&mut self, t: Thing) {
        let i = self.things.len() as u32;
        let block = |v: f64| (v / BLOCK).max(0.0) as usize;
        let (x, z) = (t.foot.x - self.lo.x, t.foot.z - self.lo.y);
        let r = t.radius + t.long + 1.0;
        let wide = self.wide();
        let deep = self.blocks.len() / wide;
        for bz in block(z - r)..=block(z + r).min(deep - 1) {
            for bx in block(x - r)..=block(x + r).min(wide - 1) {
                self.blocks[bz * wide + bx].push(i);
            }
        }
        self.things.push(t);
    }
}
