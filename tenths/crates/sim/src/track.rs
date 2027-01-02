//! A track is a list of blocks. Building it lays the blocks end to end into a centre line of nodes about a metre
//! apart, and turns those into the triangles the car drives on.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::challenge::Twist;
use crate::collide::Collider;
use crate::edge::Edges;
use crate::ground::{Ground, Land};
use crate::make::Make;
use crate::math::{cos, ease_ends, sin, smooth};
use crate::ring;
use crate::weather::{Chart, Weather};
use crate::yards::{self, Here, Yard};

pub const HALF_WIDTH: f64 = 12.0;
pub const WALL_HEIGHT: f64 = 1.1;
pub const THICKNESS: f64 = 0.6;
/// Most tracks start this high above the sea at y = 0.
pub const START_HEIGHT: f64 = 12.0;
/// How tightly the side of a dish curls up.
pub const DISH: f64 = 7.0;
/// How deep the land dips under a jump, for each metre of its gap.
const DIP: f64 = 0.08;
/// A gate also counts this far beside the road, so a wide slide over the dirt does not miss it.
const BESIDE: f64 = 15.0;
/// How far behind a field its gate stands.
const BEHIND: usize = 18;

/// What the wheels stand on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Surface {
    #[default]
    Road,
    Ice,
    /// Standing water: the faster, the less grip.
    Wet,
    /// The bottom of a ford.
    Water,
    /// Pulls the car down harder the faster it goes, so it can drive upside down.
    Deck,
    /// Loose stones: a little less grip at any speed, and slides that come easily.
    Gravel,
    /// Packed earth: quicker than gravel, and it lets go a little later.
    Dirt,
    /// Short grass, as a lane of its own or inside a corner.
    Grass,
    /// The painted edge of a corner.
    Kerb,
}

/// Every block starts and ends level, so any block can follow any other. Lengths in metres, angles in degrees,
/// positive turns go right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Block {
    Straight(f64),
    Curve {
        turn: f64,
        radius: f64,
        bank: f64,
        climb: f64,
    },
    Slope {
        len: f64,
        climb: f64,
    },
    /// A kicker of length `ramp` that ends `lift` high, then `gap` metres of open land in a shallow dip, then a landing
    /// that comes down `fall` metres over `land` metres and ends `level` metres above the start.
    Jump {
        ramp: f64,
        lift: f64,
        gap: f64,
        land: f64,
        fall: f64,
        level: f64,
    },
    Boost,
    /// Comes down `shift` metres to the side of where it went up.
    Loop {
        radius: f64,
        shift: f64,
    },
    /// Half as wide in the middle, without walls.
    Narrow(f64),
    Checkpoint,
    /// All blocks after it have this surface.
    On(Surface),
    /// All blocks after it are this many metres wider on each side, or narrower below 0.
    Wide(f64),
    /// A low wall in the middle splits all blocks after it into two lanes. This is half its width, 0 ends it.
    Island(f64),
    /// All blocks after it run under a roof, until it is false.
    Under(bool),
    /// A boost pad this many metres to the right of the middle.
    Pad(f64),
    /// A corner that opens: it starts with this radius and ends with one `open` times as large.
    Sweep {
        turn: f64,
        radius: f64,
        open: f64,
        bank: f64,
        climb: f64,
    },
    /// All blocks after it follow the hills of the land, this many times as high as usual. 0 is the height of the plan.
    Hills(f64),
    /// Short grass beside all blocks after it, this many metres wide, right of the road or left of it below 0.
    Lawn(f64),
    /// A straight bridge with rails over a ravine this deep.
    Bridge {
        len: f64,
        deep: f64,
    },
    /// Something worth seeing, this many metres to the right of here, or to the left below 0. It takes no road.
    View {
        sight: Sight,
        side: f64,
    },
    /// Rolls once around over this length, to the right with a positive `radius`.
    Corkscrew {
        len: f64,
        radius: f64,
    },
    /// A corner that tips over until it is a wall. Its low edge stays where it is.
    Wall {
        turn: f64,
        radius: f64,
        bank: f64,
        climb: f64,
    },
    /// A corner with a flat floor whose outside curls up this many degrees, so everyone picks how high to climb.
    Dish {
        turn: f64,
        radius: f64,
        high: f64,
        climb: f64,
    },
    /// A straight that curls up on both sides.
    Pipe {
        len: f64,
        high: f64,
        climb: f64,
    },
    /// The road dips under water.
    Ford(f64),
    /// The road opens into a field that everybody crosses in their own way.
    Yard(Yard),
}

/// What the land does beside the road, so there is something to drive towards and around. Sizes in metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Sight {
    /// A lone mountain.
    Peak { wide: f64, high: f64 },
    /// A flat hill with steep sides.
    Mesa { wide: f64, high: f64 },
    /// Water, or whatever fills the holes of this land.
    Lake(f64),
    /// A ring of rock with a hole in it.
    Crater { wide: f64, high: f64 },
}

/// A sight in its place, at the height of the road beside it.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Landmark {
    pub sight: Sight,
    pub at: DVec3,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Node {
    pub pos: DVec3,
    pub fwd: DVec3,
    pub up: DVec3,
    pub half: f64,
    /// Left and right wall between the node before and this one.
    pub walls: [bool; 2],
    /// False in the gap of a jump, where only land is.
    pub road: bool,
    pub block: usize,
    /// The speed a jump wants to be left at, for the auto driver.
    pub fly: Option<f64>,
    pub skin: Surface,
    /// How far the road curls up beyond its left and right edge, in radians.
    pub dish: [f64; 2],
    /// The height of the water that stands here.
    pub water: Option<f64>,
    /// Half the width of the island in the middle, 0 without one.
    pub split: f64,
    /// Whether the plan puts a roof over it.
    pub roof: bool,
    /// How wide the kerb is at the left and the right edge.
    pub kerb: [f64; 2],
    /// How wide the short grass is beside the left and the right edge.
    pub lawn: [f64; 2],
    /// Whether it is a bridge, and how deep the ravine under it is.
    pub span: f64,
    /// Only on a field.
    pub yard: Option<Here>,
}

impl Node {
    /// Where most cars pass: the middle of a road, and the best way over a field.
    pub fn way(&self) -> DVec3 {
        self.at(self.yard.map_or(0.0, |y| y.way), 0.0)
    }

    pub fn right(&self) -> DVec3 {
        self.fwd.cross(self.up)
    }

    /// Metres along the surface from the middle to where the road ends, left or right.
    pub fn edge(&self, side: usize) -> f64 {
        self.half + self.dish[side] * DISH
    }

    /// How far the surface has curled up here, in radians.
    fn curl(&self, side: f64) -> f64 {
        ((side.abs() - self.half) / DISH).clamp(0.0, self.dish[(side > 0.0) as usize])
    }

    /// The place `side` metres along the surface from the middle and `high` over it.
    pub fn at(&self, side: f64, high: f64) -> DVec3 {
        let curl = self.curl(side);
        if curl == 0.0 {
            return self.pos + self.right() * side + self.up * high;
        }
        let out = self.right() * side.signum();
        let (s, c) = (sin(curl), cos(curl));
        let rest = side.abs() - self.half - curl * DISH;
        let edge = self.pos + out * (self.half + DISH * s) + self.up * (DISH * (1.0 - c));
        edge + (out * c + self.up * s) * rest + (self.up * c - out * s) * high
    }

    /// Up and right on the surface there.
    pub fn frame(&self, side: f64) -> (DVec3, DVec3) {
        let curl = self.curl(side) * side.signum();
        if curl == 0.0 {
            return (self.up, self.right());
        }
        let (s, c) = (sin(curl), cos(curl));
        (self.up * c - self.right() * s, self.right() * c + self.up * s)
    }
}

/// A flat rectangle on the road: the line of a checkpoint or a boost pad.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Spot {
    pub pos: DVec3,
    pub fwd: DVec3,
    pub up: DVec3,
    pub half: f64,
    pub node: usize,
}

impl Spot {
    pub fn right(&self) -> DVec3 {
        self.fwd.cross(self.up)
    }

    /// How far between `from` and `to` this line was crossed forwards, 0 to 1.
    pub fn crossed(&self, from: DVec3, to: DVec3) -> Option<f64> {
        let (a, b) = (
            (from - self.pos).dot(self.fwd),
            (to - self.pos).dot(self.fwd),
        );
        if a >= 0.0 || b < 0.0 {
            return None;
        }
        let t = a / (a - b);
        let at = from.lerp(to, t) - self.pos;
        let high = at.dot(self.up);
        (at.dot(self.right()).abs() < self.half + BESIDE && high > -2.0 && high < 9.0).then_some(t)
    }

    pub fn on_pad(&self, p: DVec3) -> bool {
        let d = p - self.pos;
        let high = d.dot(self.up);
        d.dot(self.fwd).abs() < PAD_LEN / 2.0
            && d.dot(self.right()).abs() < PAD_HALF
            && high > -0.5
            && high < 1.5
    }
}

pub const PAD_LEN: f64 = 12.0;
pub const PAD_HALF: f64 = 3.5;

#[derive(Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub seed: u64,
    pub nodes: Vec<Node>,
    pub start: Spot,
    /// In driving order. The last one is the finish.
    pub gates: Vec<Spot>,
    pub pads: Vec<Spot>,
    pub views: Vec<Landmark>,
    /// How high the hills are that the road follows, 0 without any.
    pub hills: f64,
    /// Banks and rails between road and land. Empty until the track settles.
    pub edges: Edges,
    pub collider: Collider,
    /// Which light it is built for. None leaves it to the land.
    pub hour: Option<usize>,
    pub land: Land,
    /// Empty until the track settles.
    pub ground: Ground,
    /// None is its usual state, which changes nothing about the driving.
    pub weather: Option<Weather>,
    /// Only there when the track has weather.
    pub chart: Option<Chart>,
    /// How often a circuit goes around. 0 is a road from a start to a finish. The last node of a circuit is the first
    /// one again.
    pub laps: usize,
    /// The car it is meant for: times and ghosts belong to one make.
    pub make: Make,
    /// What is different in the challenge of a day.
    pub twist: Option<Twist>,
}

struct Point {
    pos: DVec3,
    up: DVec3,
    half: f64,
    walls: [bool; 2],
    road: bool,
    block: usize,
    fly: Option<f64>,
    skin: Surface,
    dish: [f64; 2],
    water: Option<f64>,
    more: f64,
    split: f64,
    roof: bool,
    hills: f64,
    lawn: f64,
    span: f64,
    /// On a field, and the level way that all its nodes look.
    yard: Option<(Here, DVec3)>,
}

/// `rails` puts a wall on both sides of everything except jumps and narrow blocks. Without it only curves and loops
/// have walls.
pub struct Plan<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub seed: u64,
    pub land: Land,
    pub rails: bool,
    /// How high it starts.
    pub high: f64,
    pub blocks: &'a [Block],
    /// Closes the road into a circuit when it can. 0 leaves it open.
    pub laps: usize,
}

impl Track {
    pub fn build(plan: Plan) -> Track {
        // A circuit starts as wide as its first piece, so the line looks the same from both sides.
        let wide = match plan.blocks.first() {
            Some(Block::Wide(more)) if plan.laps > 0 => *more,
            _ => 0.0,
        };
        let mut pen = Pen {
            pos: DVec3::new(0.0, plan.high, 0.0),
            yaw: 0.0,
            points: Vec::new(),
            rails: plan.rails,
            skin: Surface::Road,
            more: wide,
            split: 0.0,
            roof: false,
            hills: 0.0,
            lawn: 0.0,
            span: 0.0,
            views: Vec::new(),
        };
        pen.points.push(Point {
            pos: pen.pos,
            up: DVec3::Y,
            half: HALF_WIDTH,
            walls: [false; 2],
            road: true,
            block: 0,
            fly: None,
            skin: Surface::Road,
            dish: [0.0; 2],
            water: None,
            more: wide,
            split: 0.0,
            roof: false,
            hills: 0.0,
            lawn: 0.0,
            span: 0.0,
            yard: None,
        });
        // A few metres of road behind the car, then the start line.
        pen.straight(0, 14.0);
        let start = pen.points.len() - 1;
        pen.straight(0, 26.0);
        let mut gates = Vec::new();
        let mut pads = Vec::new();
        for (i, block) in plan.blocks.iter().enumerate() {
            let at = pen.points.len();
            pen.place(i + 1, *block);
            let middle = (at + pen.points.len()) / 2;
            match block {
                Block::Checkpoint => gates.push(middle),
                Block::Boost => pads.push((middle, 0.0)),
                Block::Pad(side) => pads.push((middle, *side)),
                _ => {}
            }
        }
        let last = plan.blocks.len() + 1;
        let back = if plan.laps > 0 { ring::close(pen.pos, pen.yaw, plan.high) } else { None };
        let laps = if back.is_some() { plan.laps } else { 0 };
        if let Some(back) = back {
            (pen.skin, pen.more, pen.lawn) = (Surface::Road, wide, 0.0);
            for block in back {
                pen.place(last, block);
            }
            pen.points.last_mut().unwrap().pos = pen.points[0].pos;
            gates.push(start);
        } else {
            pen.straight(last, 10.0);
            gates.push(pen.points.len() - 1);
            pen.straight(last, 110.0);
        }
        widen(&mut pen.points);
        ease_wide(&mut pen.points);
        shape_islands(&mut pen.points);
        for p in pen.points.iter_mut().filter(|p| p.roof) {
            p.walls = [true; 2];
        }

        let hills = pen.points.iter().map(|p| p.hills).fold(0.0, f64::max);
        if hills > 0.0 {
            let level = |block: usize| match block.checked_sub(1) {
                None => true,
                Some(i) => plan.blocks.get(i).is_some_and(|b| b.level()),
            };
            roll(&mut pen.points, plan.seed, laps > 0, level);
        }
        let mut nodes = finish_nodes(&pen.points);
        yards::find_ways(&mut nodes);
        if !plan.rails {
            // Only a road with nothing beside it to drive on has walls.
            let on_land = crate::ground::verges(plan.land, plan.seed, &nodes, &pen.views, hills);
            for (i, (n, land)) in nodes.iter_mut().zip(on_land).enumerate() {
                if !land && n.yard.is_none() {
                    n.walls = [n.road; 2];
                } else if n.up.y > 0.90 && n.dish == [0.0; 2] && !pen.points[i].roof {
                    n.walls = [false; 2];
                }
            }
        }
        kerbs(&mut nodes);
        if laps > 0 {
            join(&mut nodes);
        }
        let spot = |i: usize| {
            let n = nodes[i];
            Spot {
                pos: n.pos,
                fwd: n.fwd,
                up: n.up,
                half: n.half,
                node: i,
            }
        };
        Track {
            id: plan.id.into(),
            name: plan.name.into(),
            seed: plan.seed,
            start: spot(start),
            gates: gates.into_iter().map(spot).collect(),
            pads: pads.into_iter().map(|(i, side)| if side == 0.0 { spot(i) } else { Spot { pos: nodes[i].at(side, 0.0), ..spot(i) } }).collect(),
            views: pen.views,
            hills,
            collider: Collider::new(&nodes, &Edges::default()),
            edges: Edges::default(),
            hour: None,
            land: plan.land,
            ground: Ground::bare(plan.land),
            nodes,
            weather: None,
            chart: None,
            laps,
            make: Make::Usual,
            twist: None,
        }
    }

    /// Metres once around a circuit, or from end to end.
    pub fn round(&self) -> usize {
        self.nodes.len() - 1
    }

    /// The road as it is driven, one lap after the other.
    pub fn unrolled(&self, laps: usize) -> Vec<Node> {
        let all = self.nodes.iter().copied();
        if self.laps == 0 { all.collect() } else { all.take(self.round()).cycle().take(self.round() * laps + self.start.node + 120).collect() }
    }

    /// The node for a way that goes on from lap to lap.
    pub fn on_ring(&self, way: usize) -> usize {
        if self.laps > 0 { way % self.round() } else { way.min(self.nodes.len() - 1) }
    }

    /// Puts checkpoints at even distances from the start to the finish, each on flat and open road near its place.
    pub fn spread_gates(&mut self) {
        let finish = *self.gates.last().unwrap();
        let from = self.start.node;
        let far = if self.laps > 0 { self.round() } else { finish.node - from };
        let count = (far / 330).clamp(3, 6);
        let part = far / (count + 1);
        // One gate stands right behind each field, so you see from afar where the road goes on.
        let fields: Vec<usize> = yards::runs(&self.nodes).into_iter().map(|(_, to)| to + BEHIND).filter(|i| i + 24 < finish.node).collect();
        // Room to look around after a respawn: what is behind and ahead of the gate.
        let open = |i: usize| {
            self.nodes[i - 8..i + 24].iter().all(|n| n.road && n.fly.is_none() && n.up.y > 0.985 && n.yard.is_none() && n.half > 5.0 && n.dish == [0.0; 2] && matches!(n.skin, Surface::Road | Surface::Gravel | Surface::Dirt) && n.split == 0.0 && !n.roof && n.span == 0.0)
                // Who cuts over the grass must not miss it.
                && self.nodes[i.saturating_sub(24)..(i + 40).min(self.nodes.len())].iter().all(|n| n.lawn == [0.0; 2])
        };
        let bend = |i: usize| self.nodes[i - 8].fwd.distance(self.nodes[i + 24].fwd);
        // A car that still flies goes over the gate and misses it.
        let landing = |i: usize| self.nodes[i.saturating_sub(130)..i].iter().any(|n| !n.road);
        let spots = (1..=count).filter_map(|k| {
            let ideal = from + part * k;
            let cost = |i: usize| i.abs_diff(ideal) as f64 + 60.0 * bend(i) + if landing(i) { 1000.0 } else { 0.0 };
            (ideal - part * 2 / 5..ideal + part * 2 / 5).filter(|&i| i + 24 < self.nodes.len() && open(i)).min_by(|&a, &b| cost(a).total_cmp(&cost(b)))
        });
        // The gate of a field replaces the ones near it.
        let mut spots: Vec<usize> = spots.filter(|i| fields.iter().all(|f| f.abs_diff(*i) > part * 11 / 20)).chain(fields.iter().copied()).collect();
        spots.sort_unstable();
        let gates = spots.into_iter().map(|i| {
            let n = self.nodes[i];
            Spot { pos: n.pos, fwd: n.fwd, up: n.up, half: n.half, node: i }
        });
        self.gates = gates.chain([finish]).collect();
    }

    /// Puts the land under the road. It takes a moment, so only tracks that are kept get one.
    pub fn settle(&mut self) {
        self.ground = Ground::new(self.land, self.seed, &self.nodes, &self.views, self.hills);
        // Only a road high over the land has walls, all the way to where the land carries it again.
        let closed = crate::edge::closed(&self.nodes, &self.ground);
        for (n, closed) in self.nodes.iter_mut().zip(closed).filter(|(n, _)| n.up.y > 0.9 && n.dish == [0.0; 2] && !n.roof) {
            n.walls = [n.road && !closed; 2];
        }
        crate::edge::mend(&mut self.nodes);
        self.edges = Edges::new(&self.nodes, &self.ground, self.laps > 0);
        self.collider = Collider::new(&self.nodes, &self.edges);
    }

    /// The first place where the road runs into itself or comes too close to the sea.
    pub fn clash(&self) -> Option<(usize, usize)> {
        let step = 4;
        for i in (0..self.nodes.len()).step_by(step) {
            let a = &self.nodes[i];
            if a.pos.y < 4.5 {
                return Some((i, i));
            }
            for j in (i + step..self.nodes.len()).step_by(step) {
                let b = &self.nodes[j];
                if j - i < 60 || (b.block <= a.block + 1 && j - i < 200) {
                    continue;
                }
                if self.laps > 0 && self.round() - (j - i) < 150 {
                    continue;
                }
                let d = b.pos - a.pos;
                // A field is as wide as it is, but no longer than its nodes.
                let beside = |field: &Node, road: &Node| d.dot(field.fwd).abs() > road.half + 8.0 || d.dot(field.right()).abs() > field.half + road.half + 6.0;
                if (a.yard.is_some() && beside(a, b)) || (b.yard.is_some() && beside(b, a)) {
                    continue;
                }
                // Room for the dirt beside both.
                let room = if a.road && b.road { a.half + b.half + 6.0 } else { 24.0 };
                if d.x * d.x + d.z * d.z < room * room && d.y.abs() < 10.0 {
                    return Some((i, j));
                }
            }
        }
        None
    }
}

struct Pen {
    pos: DVec3,
    yaw: f64,
    points: Vec<Point>,
    rails: bool,
    skin: Surface,
    more: f64,
    split: f64,
    roof: bool,
    hills: f64,
    lawn: f64,
    span: f64,
    views: Vec<Landmark>,
}

fn heading(yaw: f64) -> (DVec3, DVec3) {
    let a = yaw.to_radians();
    (
        DVec3::new(sin(a), 0.0, -cos(a)),
        DVec3::new(cos(a), 0.0, sin(a)),
    )
}

impl Pen {
    fn push(&mut self, block: usize, pos: DVec3, up: DVec3, walls: [bool; 2]) -> &mut Point {
        self.points.push(Point {
            pos,
            up,
            half: HALF_WIDTH,
            walls,
            road: true,
            block,
            fly: None,
            skin: self.skin,
            dish: [0.0; 2],
            water: None,
            more: self.more,
            split: self.split,
            roof: self.roof,
            hills: self.hills,
            lawn: self.lawn,
            span: self.span,
            yard: None,
        });
        self.points.last_mut().unwrap()
    }

    fn straight(&mut self, block: usize, len: f64) {
        let (fwd, _) = heading(self.yaw);
        let steps = len.ceil() as usize;
        for i in 1..=steps {
            self.push(
                block,
                self.pos + fwd * (len * i as f64 / steps as f64),
                DVec3::Y,
                [self.rails; 2],
            );
        }
        self.pos += fwd * len;
    }

    fn place(&mut self, block: usize, kind: Block) {
        let start = self.pos;
        let (fwd, right) = heading(self.yaw);
        match kind {
            Block::Straight(len) => self.straight(block, len),
            Block::Boost | Block::Pad(_) => self.straight(block, 20.0),
            Block::Checkpoint => self.straight(block, 16.0),
            Block::Narrow(len) => {
                let steps = len.ceil() as usize;
                for i in 1..=steps {
                    let s = len * i as f64 / steps as f64;
                    let pinch = smooth(s.min(len - s) / 20.0);
                    self.push(block, start + fwd * s, DVec3::Y, [false; 2]).half =
                        HALF_WIDTH * (1.0 - 0.5 * pinch);
                }
                self.pos += fwd * len;
            }
            Block::Curve {
                turn,
                radius,
                bank,
                climb,
            } => {
                let side = turn.signum();
                let len = turn.abs().to_radians() * radius;
                let steps = len.ceil() as usize;
                // Rolling faster than this throws a quick car off the outer edge.
                let ease = (len / 2.0).min(20.0 + bank * 1.2);
                // Too short to lean over gently: it leans less.
                let bank = bank * smooth(ease / (20.0 + bank * 1.2));
                let center = start + right * side * radius;
                let walls = [self.rails || side > 0.0, self.rails || side < 0.0];
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let (f, r) = heading(self.yaw + turn * t);
                    let s = len * t;
                    let roll = bank.to_radians() * smooth(s.min(len - s) / ease);
                    let lift = climb * smooth(t);
                    let up = DVec3::Y * cos(roll) + r * side * sin(roll);
                    debug_assert!(up.dot(f).abs() < 1e-9);
                    self.push(
                        block,
                        center - r * side * radius + DVec3::Y * lift,
                        up,
                        walls,
                    );
                }
                self.yaw += turn;
                self.pos = center - heading(self.yaw).1 * side * radius + DVec3::Y * climb;
            }
            Block::Slope { len, climb } => {
                let steps = len.ceil() as usize;
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let pos = start + fwd * len * t + DVec3::Y * climb * ease_ends(t, 0.35);
                    self.push(block, pos, DVec3::Y, [self.rails; 2]);
                }
                self.pos += fwd * len + DVec3::Y * climb;
            }
            Block::Jump {
                ramp,
                lift,
                gap,
                land,
                fall,
                level,
            } => {
                let steps = ramp.ceil() as usize;
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    self.push(
                        block,
                        start + fwd * ramp * t + DVec3::Y * lift * t * t,
                        DVec3::Y,
                        [false; 2],
                    );
                }
                let lip = start + fwd * ramp + DVec3::Y * lift;
                self.points.last_mut().unwrap().fly =
                    Some(jump_speed(ramp, lift, gap, land, fall, level));
                let landing = start + fwd * (ramp + gap) + DVec3::Y * (level + fall);
                let steps = gap.ceil() as usize;
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    self.push(
                        block,
                        lip.lerp(landing, t) - DVec3::Y * gap * DIP * 4.0 * t * (1.0 - t),
                        DVec3::Y,
                        [false; 2],
                    )
                    .road = false;
                }
                let steps = land.ceil() as usize;
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let y = level + fall * (1.0 - t) * (1.0 - t);
                    self.push(
                        block,
                        start + fwd * (ramp + gap + land * t) + DVec3::Y * y,
                        DVec3::Y,
                        [false; 2],
                    );
                }
                self.pos += fwd * (ramp + gap + land) + DVec3::Y * level;
            }
            Block::Loop { radius, shift } => {
                // A teardrop: twice as wide at the bottom as at the top, so the car does not slam into it.
                let steps = 180;
                let (mut x, mut y) = (0.0, 0.0);
                for i in 1..=steps {
                    let turn = |k: f64| k / steps as f64 * std::f64::consts::TAU;
                    let mid = turn(i as f64 - 0.5);
                    let low = (1.0 + cos(mid)) / 2.0;
                    let r = radius * (1.0 + low);
                    let step = turn(1.0);
                    x += r * cos(mid) * step;
                    y += r * sin(mid) * step;
                    let a = turn(i as f64);
                    let t = i as f64 / steps as f64;
                    let pos = start + fwd * x + DVec3::Y * y + right * shift * ease_ends(t, 0.25);
                    self.push(block, pos, DVec3::Y * cos(a) - fwd * sin(a), [true; 2]);
                }
                self.pos += fwd * x + right * shift;
            }
            Block::On(skin) => self.skin = skin,
            Block::Wide(more) => self.more = more,
            Block::Island(half) => self.split = half,
            Block::Under(roof) => self.roof = roof,
            Block::Hills(high) => self.hills = high,
            Block::Lawn(wide) => self.lawn = wide,
            Block::View { sight, side } => self.views.push(Landmark { sight, at: start + right * side }),
            Block::Yard(yard) => {
                let field = yard.field();
                let before = std::mem::replace(&mut self.skin, field.skin);
                let own = HALF_WIDTH + self.more;
                let steps = field.len.ceil() as usize;
                for i in 1..=steps {
                    let along = field.len * i as f64 / steps as f64;
                    let (left, right_edge) = yard.edges(along, own);
                    let mid = (left + right_edge) / 2.0;
                    let point = self.push(block, start + fwd * along + right * mid + DVec3::Y * yard.high(along), DVec3::Y, [false; 2]);
                    // The width of the road is added later.
                    point.half = (right_edge - left) / 2.0 - point.more;
                    point.lawn = 0.0;
                    point.yard = Some((Here { yard, along, mid, way: -mid }, fwd));
                }
                self.skin = before;
                self.pos += fwd * field.len + right * yard.out() + DVec3::Y * field.rise;
            }
            Block::Bridge { len, deep } => {
                self.span = deep;
                self.straight(block, len);
                self.span = 0.0;
                for p in self.points.iter_mut().rev().take_while(|p| p.block == block) {
                    p.walls = [true; 2];
                }
            }
            Block::Sweep { turn, radius, open, bank, climb } => {
                let side = turn.signum();
                // How sharp it is along the way, against its sharpest: in quickly, then opening, and out softly.
                let sharp = |t: f64| (1.0 + (1.0 / open - 1.0) * t) * smooth(t.min(1.0 - t) / 0.14);
                let mean = (0..200).map(|i| sharp((i as f64 + 0.5) / 200.0)).sum::<f64>() / 200.0;
                let len = turn.abs().to_radians() * radius / mean;
                let steps = len.ceil() as usize;
                let ease = (len / 2.0).min(24.0 + bank * 1.2);
                let bank = bank * smooth(ease / (24.0 + bank * 1.2));
                let total: f64 = (0..steps).map(|i| sharp((i as f64 + 0.5) / steps as f64)).sum();
                let (mut done, mut pos) = (0.0, start);
                for i in 0..steps {
                    let part = sharp((i as f64 + 0.5) / steps as f64) / total;
                    pos += heading(self.yaw + turn * (done + part / 2.0)).0 * (len / steps as f64);
                    done += part;
                    let t = (i + 1) as f64 / steps as f64;
                    let r = heading(self.yaw + turn * done).1;
                    let roll = bank.to_radians() * smooth((len * t).min(len * (1.0 - t)) / ease);
                    let up = DVec3::Y * cos(roll) + r * side * sin(roll);
                    let walls = [self.rails || side > 0.0, self.rails || side < 0.0];
                    self.push(block, pos + DVec3::Y * climb * smooth(t), up, walls);
                }
                self.yaw += turn;
                self.pos = pos + DVec3::Y * climb;
            }
            Block::Corkscrew { len, radius } => {
                let steps = len.ceil() as usize;
                let side = radius.signum();
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let a = std::f64::consts::TAU * ease_ends(t, 0.35);
                    let up = DVec3::Y * cos(a) + right * side * sin(a);
                    let pos = start + fwd * len * t + (DVec3::Y - up) * radius.abs();
                    self.push(block, pos, up, [true; 2]).half = HALF_WIDTH - 4.0 * smooth(len * t.min(1.0 - t) / 24.0);
                }
                self.pos += fwd * len;
            }
            Block::Wall { turn, radius, bank, climb } => {
                let side = turn.signum();
                let len = turn.abs().to_radians() * radius;
                let steps = len.ceil() as usize;
                let ease = (len / 2.0).min(52.0);
                let center = start + right * side * radius;
                let half = HALF_WIDTH + self.more;
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let r = heading(self.yaw + turn * t).1;
                    let s = len * t;
                    let roll = bank.to_radians() * smooth(s.min(len - s) / ease);
                    let up = DVec3::Y * cos(roll) + r * side * sin(roll);
                    let out = radius - half * (1.0 - cos(roll));
                    let lift = climb * smooth(t) + half * sin(roll);
                    self.push(block, center - r * side * out + DVec3::Y * lift, up, [true; 2]);
                }
                self.yaw += turn;
                self.pos = center - heading(self.yaw).1 * side * radius + DVec3::Y * climb;
            }
            Block::Dish { turn, radius, high, climb } => {
                let side = turn.signum();
                let len = turn.abs().to_radians() * radius;
                let steps = len.ceil() as usize;
                let center = start + right * side * radius;
                let outside = (side < 0.0) as usize;
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let r = heading(self.yaw + turn * t).1;
                    let s = len * t;
                    let mut walls = [self.rails; 2];
                    walls[outside] = true;
                    let pos = center - r * side * radius + DVec3::Y * climb * smooth(t);
                    let curl = high.to_radians() * smooth(s.min(len - s) / (len / 2.0).min(30.0));
                    self.push(block, pos, DVec3::Y, walls).dish[outside] = curl;
                }
                self.yaw += turn;
                self.pos = center - heading(self.yaw).1 * side * radius + DVec3::Y * climb;
            }
            Block::Pipe { len, high, climb } => {
                let steps = len.ceil() as usize;
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let pos = start + fwd * len * t + DVec3::Y * climb * ease_ends(t, 0.35);
                    let curl = high.to_radians() * smooth(len * t.min(1.0 - t) / 26.0);
                    self.push(block, pos, DVec3::Y, [true; 2]).dish = [curl; 2];
                }
                self.pos += fwd * len + DVec3::Y * climb;
            }
            Block::Ford(len) => {
                let steps = len.ceil() as usize;
                let level = start.y - 0.40;
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let down = 0.9 * smooth(len * t.min(1.0 - t) / 20.0);
                    let point = self.push(block, start + fwd * len * t - DVec3::Y * down, DVec3::Y, [true; 2]);
                    point.water = Some(level);
                    if down > 0.44 {
                        point.skin = Surface::Water;
                    }
                }
                self.pos += fwd * len;
            }
        }
    }
}

/// Ice is wider than other road, because a car needs the room there.
fn widen(points: &mut [Point]) {
    let more: Vec<f64> = (0..points.len())
        .map(|i| {
            if points[i].skin != Surface::Ice {
                return 0.0;
            }
            let other = |j: usize| points.get(j).is_none_or(|p| p.skin != Surface::Ice);
            let far = (1..24).find(|k| i < *k || other(i - k) || other(i + k)).unwrap_or(24);
            4.0 * smooth(far as f64 / 24.0)
        })
        .collect();
    for (p, more) in points.iter_mut().zip(more) {
        p.half += more;
    }
}

/// Goes from one width to the next inside the piece that is further from the usual one.
fn ease_wide(points: &mut [Point]) {
    if points.iter().all(|p| p.more == 0.0) {
        return;
    }
    let eased: Vec<f64> = (0..points.len())
        .map(|i| {
            let own = points[i].more;
            (i.saturating_sub(24)..(i + 25).min(points.len())).fold(own, |now, j| {
                let other = if own < 0.0 { points[j].more.min(0.0) } else { points[j].more.max(0.0) };
                let there = other + (own - other) * smooth(i.abs_diff(j) as f64 / 24.0);
                if own < 0.0 { now.max(there) } else { now.min(there) }
            })
        })
        .collect();
    for (p, more) in points.iter_mut().zip(eased) {
        p.half += more;
    }
}

impl Block {
    /// Whether it needs the exact heights of the plan.
    fn level(&self) -> bool {
        matches!(
            self,
            Block::Jump { .. }
                | Block::Loop { .. }
                | Block::Corkscrew { .. }
                | Block::Wall { .. }
                | Block::Dish { .. }
                | Block::Pipe { .. }
                | Block::Ford(_)
                | Block::Bridge { .. }
                | Block::Yard(_)
        )
    }
}

/// The mean over this many places on both sides.
fn blur(list: &[f64], reach: usize) -> Vec<f64> {
    (0..list.len())
        .map(|i| {
            let part = &list[i.saturating_sub(reach)..(i + reach + 1).min(list.len())];
            part.iter().sum::<f64>() / part.len() as f64
        })
        .collect()
}

/// Metres of road from a place with the height of the plan to one that lies on the hills.
const EASE_HILLS: usize = 90;

/// Lays the road on the hills of the land, up and down and a little to the side. Short grass gets soft ends too.
fn roll(points: &mut [Point], seed: u64, ring: bool, level: impl Fn(usize) -> bool) {
    let count = points.len();
    let flat: Vec<bool> = points.iter().map(|p| level(p.block)).collect();
    let mut far = vec![EASE_HILLS; count];
    for i in 0..count {
        let before = if i > 0 { far[i - 1] + 1 } else if ring { 0 } else { EASE_HILLS };
        far[i] = if flat[i] { 0 } else { before.min(EASE_HILLS) };
    }
    for i in (0..count).rev() {
        let after = if i + 1 < count { far[i + 1] + 1 } else if ring { 0 } else { EASE_HILLS };
        far[i] = far[i].min(after);
    }
    let high = blur(&blur(&points.iter().map(|p| p.hills).collect::<Vec<_>>(), 40), 40);
    let places: Vec<DVec3> = points.iter().map(|p| p.pos).collect();
    for (i, p) in points.iter_mut().enumerate() {
        let share = high[i] * smooth(far[i] as f64 / EASE_HILLS as f64);
        let way = places[(i + 1).min(count - 1)] - places[i.saturating_sub(1)];
        let right = DVec3::new(-way.z, 0.0, way.x).normalize_or_zero();
        let hill = |side: f64| crate::ground::swell(places[i].x + right.x * side, places[i].z + right.z * side, seed);
        p.pos.y += hill(0.0) * share;
        p.up = (p.up - right * ((hill(7.0) - hill(-7.0)) / 14.0 * 0.6 * share)).normalize();
    }
    let lawn = blur(&points.iter().map(|p| p.lawn).collect::<Vec<_>>(), 12);
    for (p, lawn) in points.iter_mut().zip(lawn) {
        p.lawn = lawn;
    }
}

pub const KERB: f64 = 1.5;

/// Corners of tar get kerbs on both sides, a little before they begin and after they end.
fn kerbs(nodes: &mut [Node]) {
    let bent: Vec<bool> = (0..nodes.len())
        .map(|i| {
            let (a, b) = (&nodes[i.saturating_sub(4)], &nodes[(i + 4).min(nodes.len() - 1)]);
            let n = &nodes[i];
            let open = n.road && n.skin == Surface::Road && n.dish == [0.0; 2] && n.up.y > 0.9 && n.half > 6.0 && n.span == 0.0 && n.water.is_none() && n.yard.is_none();
            open && a.fwd.cross(b.fwd).dot(n.up).abs() > 0.026
        })
        .collect();
    let wide: Vec<f64> = (0..nodes.len())
        .map(|i| {
            let near = (0..18).find(|k| bent.get(i + k) == Some(&true) || i.checked_sub(*k).is_some_and(|j| bent[j]));
            near.map_or(0.0, |k| KERB * smooth((18 - k) as f64 / 10.0))
        })
        .collect();
    for (n, wide) in nodes.iter_mut().zip(wide) {
        if n.road && n.skin == Surface::Road && n.dish == [0.0; 2] && n.span == 0.0 && n.fly.is_none() && n.yard.is_none() {
            n.kerb = n.walls.map(|wall| if wall { 0.0 } else { wide });
        }
    }
}

/// An island begins and ends in a point, so a car that meets it slides along it.
fn shape_islands(points: &mut [Point]) {
    if points.iter().all(|p| p.split == 0.0) {
        return;
    }
    let long = 18;
    let eased: Vec<f64> = (0..points.len())
        .map(|i| {
            let ends = |j: Option<usize>| j.and_then(|j| points.get(j)).is_none_or(|p| p.split == 0.0);
            let far = (1..long).find(|k| ends(i.checked_sub(*k)) || ends(Some(i + k))).unwrap_or(long);
            points[i].split * smooth(far as f64 / long as f64)
        })
        .collect();
    for (p, split) in points.iter_mut().zip(eased) {
        p.split = split;
    }
}

/// The speed that lands a third of the way down the landing.
fn jump_speed(ramp: f64, lift: f64, gap: f64, land: f64, fall: f64, level: f64) -> f64 {
    let t = 0.35;
    let x = gap + land * t;
    let y = level + fall * (1.0 - t) * (1.0 - t) - lift;
    let slope = 2.0 * lift / ramp;
    // y = slope x - g x^2 / (2 vx^2)
    let vx = (crate::car::GRAVITY * x * x / (2.0 * (slope * x - y))).sqrt();
    vx * (1.0 + slope * slope).sqrt()
}

/// The two ends of a circuit are one place and look the same way.
fn join(nodes: &mut [Node]) {
    let last = nodes.len() - 1;
    let fwd = (nodes[1].pos - nodes[last - 1].pos).normalize();
    for i in [0, last] {
        nodes[i].fwd = fwd;
        nodes[i].up = (DVec3::Y - fwd * fwd.y).normalize();
    }
}

fn finish_nodes(points: &[Point]) -> Vec<Node> {
    (0..points.len())
        .map(|i| {
            let p = &points[i];
            let before = i > 0 && p.road;
            let after = points.get(i + 1).is_some_and(|n| n.road);
            let (from, to) = match (before, after) {
                (true, false) => (i - 1, i),
                (false, true) => (i, i + 1),
                _ => (i.saturating_sub(1), (i + 1).min(points.len() - 1)),
            };
            let way = points[to].pos - points[from].pos;
            // The middle of a field moves sideways where it opens, but all its nodes look the same way.
            let fwd = p.yard.map_or(way, |(_, ahead)| ahead * way.dot(ahead) + DVec3::Y * way.y).normalize();
            let up = (p.up - fwd * p.up.dot(fwd)).normalize();
            Node {
                pos: p.pos,
                fwd,
                up,
                half: p.half,
                walls: p.walls,
                road: p.road,
                block: p.block,
                fly: p.fly,
                skin: p.skin,
                dish: p.dish,
                water: p.water,
                split: p.split,
                roof: p.roof,
                kerb: [0.0; 2],
                lawn: [(-p.lawn).max(0.0), p.lawn.max(0.0)],
                span: p.span,
                yard: p.yard.map(|(here, _)| here),
            }
        })
        .collect()
}
