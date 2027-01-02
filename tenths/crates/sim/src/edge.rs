//! What joins the road to the land: banks beside it, slopes at its open ends, and rails that lead back onto it. The wheels
//! and the picture use the same shapes, so nothing lies between road and ground.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::collide::WALL_THICKNESS;
use crate::ground::Ground;
use crate::track::{Node, WALL_HEIGHT};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// Packed earth from the edge of the road down to the land.
    Bank,
    /// The same where short grass grows beside the road.
    Grass,
    /// A steep wall under a road that rises off the land.
    Front,
    /// A rail that comes in from the land and leads onto the road.
    Rail,
}

/// Four corners, counter-clockwise seen from the free side.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Face {
    pub p: [DVec3; 4],
    pub n: [DVec3; 4],
    pub kind: Kind,
    /// The node of the road it belongs to.
    pub node: usize,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Edges {
    pub faces: Vec<Face>,
    /// Whether nothing can get under the road between the node before and this one.
    pub closed: Vec<bool>,
}

/// A road lower than this over the land is closed below. A car fits under a higher one.
const CLOSED: f64 = 4.5;
/// How far a bank reaches beyond the edge of a road that lies on the land, and how much more for each metre of height.
const BANK: f64 = 3.5;
const BANK_MORE: f64 = 1.6;
/// How deep the foot of a bank lies in the land.
const FOOT: f64 = 0.12;
/// Metres along the road and to the side where a rail comes in, and where it ends.
const LEAD_IN: (usize, f64) = (30, 9.0);
const LEAD_OUT: (usize, f64) = (12, 3.0);
/// Beside a tunnel or a hall there is no way back for a long time, so its rail catches more.
const LEAD_ROOF: (usize, f64) = (46, 15.0);
/// Where a loop comes down again beside its own foot, the rail reaches this far out, or cars run into the end of it.
const LEAD_LOOP: (usize, f64) = (56, 24.0);

/// How far before the wall that rail may leave the road.
const LOOP_BACK: usize = 40;

/// How wide the earth behind such a rail is, and over how many metres it grows out of the land.
const BERM: f64 = 7.0;
const BERM_RISE: f64 = 10.0;
/// High enough to turn a car, low enough to drop off without falling on the side.
const BERM_HIGH: f64 = 0.6;
const BERM_LOOP: f64 = 0.9;
/// A wall that would stop for fewer metres than this goes on.
const GAP: usize = 12;

/// The edge of a bank at one node: where it leaves the road and where it meets the land.
#[derive(Clone, Copy)]
struct Bank {
    top: DVec3,
    foot: DVec3,
    n: DVec3,
}

fn side_of(k: usize) -> f64 {
    k as f64 * 2.0 - 1.0
}

/// Level, to the right of the way of the road.
fn across(n: &Node) -> DVec3 {
    DVec3::new(-n.fwd.z, 0.0, n.fwd.x).normalize_or(n.right())
}

fn down_to(ground: &Ground, p: DVec3) -> DVec3 {
    p.with_y(ground.high(p.x, p.z) - FOOT)
}

/// Where the outside of the road is on this side, behind its wall when it has one.
fn rim(n: &Node, k: usize) -> DVec3 {
    n.at(side_of(k) * (n.edge(k) + if n.walls[k] { WALL_THICKNESS } else { 0.0 }), 0.0)
}

fn low(n: &Node, ground: &Ground) -> bool {
    // Below a road that tips over is where the car drives.
    n.up.y > 0.4 && [rim(n, 0), n.pos, rim(n, 1)].into_iter().any(|p| p.y - ground.high(p.x, p.z) < CLOSED)
}

fn banks(nodes: &[Node], i: usize, ground: &Ground) -> [Bank; 2] {
    let n = &nodes[i];
    let out = across(n);
    // Another piece of the road right beside this one: a bank must not spill over it.
    let near: Vec<&Node> = nodes.iter().enumerate().step_by(2).filter(|(j, o)| j.abs_diff(i) > 60 && o.road && (o.pos - n.pos).with_y(0.0).length() < o.half + n.half + 22.0).map(|(_, o)| o).collect();
    let free = |p: DVec3| near.iter().all(|o| (o.pos - p).with_y(0.0).length_squared() > (o.half + 0.6).powi(2) || o.pos.y > p.y + 6.0);
    let rims = [rim(n, 0), rim(n, 1)];
    [0, 1].map(|k| {
        let (top, s) = (rims[k], side_of(k));
        let high = (top.y - ground.high(top.x, top.z)).max(0.0);
        // A road that leans over does not reach through its own bank.
        let over = ((rims[1 - k] - top).dot(out) * s).max(0.0);
        let most = over + BANK + BANK_MORE * high.min(9.0);
        let reach = (0..12).map(|k| most * (1.0 - k as f64 / 12.0)).find(|r| free(top + out * s * *r)).unwrap_or(0.2);
        let foot = down_to(ground, top + out * s * reach);
        let slope = foot - top;
        let n = n.fwd.cross(slope).normalize_or(DVec3::Y);
        Bank { top, foot, n: if n.dot(DVec3::Y * 0.5 + out * s) < 0.0 { -n } else { n } }
    })
}

/// Turns the corners so that the face looks this way.
fn face(p: [DVec3; 4], n: [DVec3; 4], toward: DVec3, kind: Kind, node: usize) -> Face {
    let looks = (p[2] - p[0]).cross(p[3] - p[1]);
    if looks.dot(toward) < 0.0 { Face { p: [p[3], p[2], p[1], p[0]], n: [n[3], n[2], n[1], n[0]], kind, node } } else { Face { p, n, kind, node } }
}

fn flat(p: [DVec3; 4], toward: DVec3, kind: Kind, node: usize) -> Face {
    let n = (p[2] - p[0]).cross(p[3] - p[1]).normalize_or(DVec3::Y);
    face(p, [if n.dot(toward) < 0.0 { -n } else { n }; 4], toward, kind, node)
}

/// A short gap in a wall only catches cars.
pub fn mend(nodes: &mut [Node]) {
    for k in 0..2 {
        let mut last: Option<usize> = None;
        for i in 0..nodes.len() {
            if !nodes[i].road {
                last = None;
            } else if nodes[i].walls[k] {
                if let Some(from) = last.filter(|from| i - from <= GAP) {
                    for n in &mut nodes[from + 1..i] {
                        n.walls[k] = true;
                    }
                }
                last = Some(i);
            }
        }
    }
}

/// On which side of its own foot a loop comes down again. None when this node is not in a loop.
fn comes_down(nodes: &[Node], i: usize) -> Option<usize> {
    let n = &nodes[i];
    let block = n.block;
    let own = || nodes.iter().filter(move |o| o.block == block);
    let over = own().any(|o| o.up.y < -0.5 && o.fwd.dot(n.fwd) < -0.5);
    let end = own().last().filter(|_| over)?;
    Some(((end.pos - n.pos).dot(across(n)) > 0.0) as usize)
}

/// Whether nothing can get under the road between the node before and each one.
pub fn closed(nodes: &[Node], ground: &Ground) -> Vec<bool> {
    let shut: Vec<bool> = nodes.iter().map(|n| low(n, ground)).collect();
    (0..nodes.len()).map(|i| i > 0 && nodes[i].road && shut[i] && shut[i - 1]).collect()
}

impl Edges {
    pub fn new(nodes: &[Node], ground: &Ground, ring: bool) -> Edges {
        let closed = closed(nodes, ground);
        let mut faces = Vec::new();
        let sides: Vec<[Bank; 2]> = (0..nodes.len()).map(|i| banks(nodes, i, ground)).collect();
        for i in (1..nodes.len()).filter(|i| closed[*i]) {
            for k in 0..2 {
                let (a, b) = (sides[i - 1][k], sides[i][k]);
                let kind = if nodes[i].lawn[k] > 0.5 { Kind::Grass } else { Kind::Bank };
                let toward = DVec3::Y * 0.5 + across(&nodes[i]) * side_of(k);
                faces.push(face([a.top, a.foot, b.foot, b.top], [a.n, a.n, b.n, b.n], toward, kind, i));
            }
        }
        for i in 0..nodes.len() {
            let (before, after) = (closed[i], closed.get(i + 1) == Some(&true));
            if before == after || (ring && (i == 0 || i + 1 == nodes.len())) {
                continue;
            }
            let n = &nodes[i];
            let way = DVec3::new(n.fwd.x, 0.0, n.fwd.z).normalize_or(n.fwd) * if before { 1.0 } else { -1.0 };
            let [l, r] = sides[i];
            let goes_on = if before { nodes.get(i + 1).is_some_and(|n| n.road) } else { n.road && i > 0 };
            if goes_on {
                // The road goes on over the land: a wall under it that nobody can drive into.
                let (ld, rd) = (down_to(ground, l.top), down_to(ground, r.top));
                faces.push(flat([l.top, r.top, rd, ld], way, Kind::Front, i));
                faces.push(flat([l.foot, l.top, ld, ld], way, Kind::Front, i));
                faces.push(flat([r.top, r.foot, rd, rd], way, Kind::Front, i));
            } else {
                // The road ends here: a slope down to the land.
                let toe = |p: DVec3| down_to(ground, p + way * BANK);
                let points = [l.foot, l.top, r.top, r.foot];
                for w in points.windows(2) {
                    faces.push(flat([w[0], w[1], toe(w[1]), toe(w[0])], DVec3::Y + way, Kind::Bank, i));
                }
            }
        }
        let mut edges = Edges { faces, closed };
        for i in 1..nodes.len() {
            for k in 0..2 {
                let (was, is) = (nodes[i - 1].walls[k] && nodes[i - 1].road, nodes[i].walls[k] && nodes[i].road);
                if is && !was {
                    edges.lead(nodes, &sides, ground, i - 1, k, false);
                }
                if was && !is && i > 1 {
                    edges.lead(nodes, &sides, ground, i - 1, k, true);
                }
            }
        }
        edges
    }

    /// A rail from the end of a wall at this node out over the land, so a car beside the road glides along it.
    fn lead(&mut self, nodes: &[Node], sides: &[[Bank; 2]], ground: &Ground, from: usize, k: usize, on: bool) {
        let far_out = !on && comes_down(nodes, from + 1) == Some(k);
        let (long, wide) = if on {
            LEAD_OUT
        } else if far_out {
            LEAD_LOOP
        } else if nodes[from + 1].roof {
            LEAD_ROOF
        } else {
            LEAD_IN
        };
        let least = if far_out { BERM_LOOP } else { BERM_HIGH };
        let place = |step: usize| if on { Some(from + step) } else { from.checked_sub(step) };
        let free = |i: usize| {
            let part = if on { i } else { i + 1 };
            nodes.get(part).is_some_and(|n| n.road && !n.walls[k] && self.closed[part])
        };
        let most = if far_out { long + LOOP_BACK } else { long };
        let count = (1..=most).take_while(|s| place(*s).is_some_and(free)).count();
        let s = side_of(k);
        let spot = |step: usize, skip: usize| {
            let i = place(step).unwrap();
            let n = &nodes[i];
            let t = step.saturating_sub(skip) as f64 / long as f64;
            let out = across(n) * s;
            let rim = n.at(s * n.edge(k), 0.0);
            let off = wide * t * (0.35 + 0.65 * t);
            let p = rim + out * off;
            let bank = &sides[i][k];
            let reach = (bank.foot - bank.top).dot(out).max(0.1);
            let land = ground.high(p.x, p.z);
            let on_bank = bank.top.y + (bank.foot.y - bank.top.y) * (off / reach);
            (p.with_y(if off < reach { land.max(on_bank) } else { land }), out, i)
        };
        // It stops before it reaches another piece of the road.
        let clear = |step: usize, skip: usize| {
            let (p, _, i) = spot(step, skip);
            nodes.iter().enumerate().step_by(3).all(|(j, n)| {
                let d = n.pos - p;
                j.abs_diff(i) < 60 || !n.road || d.y.abs() > 8.0 || d.x * d.x + d.z * d.z > (n.half + 2.5).powi(2)
            })
        };
        let reach = |skip: usize| (skip + 1..=count).take_while(|s| clear(*s, skip)).last();
        // The foot of a loop can stand beside the start of the wall. Then the rail follows the road until it is past it.
        let skip = if far_out { (0..=LOOP_BACK).find(|k| reach(*k).is_some_and(|far| far >= (k + 30).min(count))).unwrap_or(0) } else { 0 };
        let count = reach(skip).unwrap_or(0);
        for step in 0..count {
            let ((a, out_a, i), (b, out_b, _)) = (spot(step, skip), spot(step + 1, skip));
            // As high as the wall where it meets it, also when there is only room for a short one.
            let rise = |step: usize| DVec3::Y * (WALL_HEIGHT - 0.12 * step.saturating_sub(skip) as f64).max(least).min(WALL_HEIGHT * (count - step) as f64 / BERM_RISE.min(count as f64));
            let (high_a, high_b, deep) = (rise(step), rise(step + 1), DVec3::Y * -0.5);
            self.faces.push(flat([a + deep, b + deep, b + high_b, a + high_a], -out_a, Kind::Rail, i));
            // From outside it is a hump that a car drives over, so nobody gets caught behind it.
            let foot = |p: DVec3, out: DVec3| {
                let free = |far: &f64| nodes.iter().enumerate().step_by(3).all(|(j, n)| j.abs_diff(i) < 60 || !n.road || (n.pos - p - out * *far).with_y(0.0).length_squared() > (n.half + 0.6).powi(2));
                down_to(ground, p + out * (1..=9).rev().map(|k| BERM * k as f64 / 9.0).find(free).unwrap_or(0.5))
            };
            let out = out_a + DVec3::Y;
            // As thick as the wall where it meets it, or its end would stick out.
            let thick = |step: usize| WALL_THICKNESS * (1.0 - step as f64 / 4.0).max(0.0);
            let (top_a, top_b) = (a + high_a + out_a * thick(step), b + high_b + out_b * thick(step + 1));
            if step < 4 {
                self.faces.push(flat([a + high_a, b + high_b, top_b, top_a], DVec3::Y, Kind::Bank, i));
            }
            self.faces.push(flat([top_a, top_b, foot(b, out_b), foot(a, out_a)], out, Kind::Bank, i));
        }
    }
}
