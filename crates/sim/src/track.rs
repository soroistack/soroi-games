//! A track is a list of blocks. Building it lays the blocks end to end into a centre line of nodes about a metre
//! apart, and turns those into the triangles the car drives on.

use glam::DVec3;

use crate::collide::Collider;
use crate::ground::{Ground, Land};
use crate::math::{cos, ease_ends, sin, smooth};

pub const HALF_WIDTH: f64 = 8.0;
pub const WALL_HEIGHT: f64 = 1.1;
pub const THICKNESS: f64 = 0.6;
/// The track starts this high above the sea at y = 0.
const START_HEIGHT: f64 = 12.0;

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
    /// A kicker of length `ramp` that ends `lift` high, then `gap` metres of nothing, then a landing that comes down
    /// `fall` metres over `land` metres and ends `level` metres above the start.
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
}

#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub pos: DVec3,
    pub fwd: DVec3,
    pub up: DVec3,
    pub half: f64,
    /// Left and right wall between the node before and this one.
    pub walls: [bool; 2],
    /// False over the gap of a jump.
    pub road: bool,
    pub block: usize,
    /// The speed a jump wants to be left at, for the auto driver.
    pub fly: Option<f64>,
}

impl Node {
    pub fn right(&self) -> DVec3 {
        self.fwd.cross(self.up)
    }
}

/// A flat rectangle on the road: the line of a checkpoint or a boost pad.
#[derive(Clone, Copy, Debug)]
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
        (at.dot(self.right()).abs() < self.half + 1.0 && high > -1.0 && high < 9.0).then_some(t)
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

pub struct Track {
    pub id: String,
    pub name: String,
    pub seed: u64,
    pub nodes: Vec<Node>,
    pub start: Spot,
    /// In driving order. The last one is the finish.
    pub gates: Vec<Spot>,
    pub pads: Vec<Spot>,
    pub collider: Collider,
    land: Land,
    /// Empty until the track settles.
    pub ground: Ground,
}

struct Point {
    pos: DVec3,
    up: DVec3,
    half: f64,
    walls: [bool; 2],
    road: bool,
    block: usize,
    fly: Option<f64>,
}

/// `rails` puts a wall on both sides of everything except jumps and narrow blocks. Without it only curves and loops
/// have walls.
pub struct Plan<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub seed: u64,
    pub land: Land,
    pub rails: bool,
    pub blocks: &'a [Block],
}

impl Track {
    pub fn build(plan: Plan) -> Track {
        let mut pen = Pen {
            pos: DVec3::new(0.0, START_HEIGHT, 0.0),
            yaw: 0.0,
            points: Vec::new(),
            rails: plan.rails,
        };
        pen.points.push(Point {
            pos: pen.pos,
            up: DVec3::Y,
            half: HALF_WIDTH,
            walls: [false; 2],
            road: true,
            block: 0,
            fly: None,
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
                Block::Boost => pads.push(middle),
                _ => {}
            }
        }
        let last = plan.blocks.len() + 1;
        pen.straight(last, 10.0);
        gates.push(pen.points.len() - 1);
        pen.straight(last, 110.0);

        let nodes = finish_nodes(&pen.points);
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
            pads: pads.into_iter().map(spot).collect(),
            collider: Collider::new(&nodes),
            land: plan.land,
            ground: Ground::default(),
            nodes,
        }
    }

    /// Puts the land under the road. It takes a moment, so only tracks that are kept get one.
    pub fn settle(&mut self) {
        self.ground = Ground::new(self.land, self.seed, &self.nodes);
    }

    /// The first place where the road runs into itself or comes too close to the sea.
    pub fn clash(&self) -> Option<(usize, usize)> {
        let step = 4;
        for i in (0..self.nodes.len()).step_by(step) {
            let a = &self.nodes[i];
            if a.pos.y < 6.0 {
                return Some((i, i));
            }
            for j in (i + step..self.nodes.len()).step_by(step) {
                let b = &self.nodes[j];
                if j - i < 60 || (b.block <= a.block + 1 && j - i < 200) {
                    continue;
                }
                let d = b.pos - a.pos;
                if d.x * d.x + d.z * d.z < 21.0 * 21.0 && d.y.abs() < 10.0 {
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
            Block::Boost => self.straight(block, 20.0),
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
                    self.push(
                        block,
                        lip.lerp(landing, i as f64 / steps as f64),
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
        }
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
            let fwd = (points[to].pos - points[from].pos).normalize();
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
            }
        })
        .collect()
}
