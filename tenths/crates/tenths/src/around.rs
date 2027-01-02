//! What is around the car, for the ear: rock and houses that send the sound back, roofs that keep it in, and everything
//! that goes by. Worked out once for a track, so asking is cheap.

use std::collections::HashMap;

use bevy::prelude::*;
use tenths_sim::ground::{Kind, Land};
use tenths_sim::track::{Surface, Track};

use crate::road::boards;
use crate::scenery::{covers, spare};
use crate::synth::air::{BESIDE, Pass, Post};

/// Metres to a wall that is not there.
const OPEN: f32 = 60.0;
const CELL: f32 = 24.0;
/// Things further beside the road than this go by without a sound.
const REACH: f32 = 14.0;

/// One node of the road.
struct Place {
    pos: Vec3,
    fwd: Vec3,
    right: Vec3,
    half: f32,
    /// The low walls of the road.
    rails: [bool; 2],
    /// Metres from the middle of the road to what stands high on the left and on the right.
    walls: [f32; 2],
    roof: f32,
    hollow: f32,
}

struct Thing {
    node: usize,
    at: Vec3,
    post: Post,
    /// Half its width.
    wide: f32,
    loud: f32,
}

pub struct Around {
    places: Vec<Place>,
    /// Sorted by node, and where the things of each node start.
    things: Vec<Thing>,
    from: Vec<usize>,
    land: Land,
}

/// What the synth has to know about one place.
pub struct Space {
    pub roof: f32,
    pub walls: [f32; 2],
    pub hollow: f32,
    /// Grass, sand, snow and gravel, together 1.
    pub earth: [f32; 4],
}

/// Which things a car has passed already, and how many more may sound right now.
#[derive(Default)]
pub struct Heard {
    told: Vec<usize>,
    room: f32,
}

type Grid = HashMap<(i32, i32), Vec<usize>>;

fn cell(p: Vec3) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.z / CELL).floor() as i32)
}

/// The nodes in the cells around a place.
fn near(grid: &Grid, p: Vec3, reach: i32) -> Vec<usize> {
    let (x, z) = cell(p);
    let mut found = Vec::new();
    for x in x - reach..=x + reach {
        for z in z - reach..=z + reach {
            if let Some(nodes) = grid.get(&(x, z)) {
                found.extend_from_slice(nodes);
            }
        }
    }
    found
}

fn nearest(grid: &Grid, places: &[Place], p: Vec3) -> Option<usize> {
    let far = |i: usize| places[i].pos.distance_squared(p);
    near(grid, p, 1).into_iter().min_by(|a, b| far(*a).total_cmp(&far(*b)))
}

fn rise(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Around {
    /// `lamps` is where the lamps along the road hang.
    pub fn new(track: &Track, lamps: &[Vec3]) -> Around {
        let nodes = &track.nodes;
        let count = nodes.len();
        let mut places: Vec<Place> = nodes
            .iter()
            .map(|n| {
                let high = (n.pos.y - track.ground.high(n.pos.x, n.pos.z)) as f32;
                Place {
                    pos: n.pos.as_vec3(),
                    fwd: n.fwd.as_vec3(),
                    right: n.right().as_vec3(),
                    half: n.half as f32,
                    rails: n.walls,
                    walls: [OPEN; 2],
                    roof: 0.0,
                    hollow: if n.road && n.up.y > 0.5 { rise(2.5, 6.0, high) } else { 0.0 },
                }
            })
            .collect();
        let mut grid = Grid::new();
        for (i, place) in places.iter().enumerate().step_by(2) {
            grid.entry(cell(place.pos)).or_default().push(i);
        }
        let mut things: Vec<Thing> = Vec::new();

        // Land that stands up beside the road.
        for i in (0..count).step_by(4) {
            let n = &nodes[i];
            if n.up.y < 0.5 {
                continue;
            }
            for side in 0..2 {
                let out = n.right() * (side as f64 * 2.0 - 1.0);
                let rock = [3.0f64, 6.0, 10.0, 15.0, 21.0, 28.0, 37.0].into_iter().find(|&d| {
                    let p = n.pos + out * (n.half + d);
                    track.ground.high(p.x, p.z) > n.pos.y + 2.5 + d * 0.55
                });
                if let Some(d) = rock {
                    for place in &mut places[i..(i + 4).min(count)] {
                        place.walls[side] = (n.half + d) as f32;
                    }
                }
            }
        }
        // A road that curls up holds the sound between its sides.
        for (n, place) in nodes.iter().zip(&mut places) {
            for side in 0..2 {
                if n.dish[side] > 0.7 {
                    place.walls[side] = place.walls[side].min(n.half as f32 + 6.0);
                }
            }
            place.roof = (n.dish[0].min(n.dish[1]) as f32 * 0.16).min(0.25);
        }

        for t in &track.ground.things {
            let away = track.ground.away(t.foot.x, t.foot.z) as f32;
            if away > 44.0 || t.kind == Kind::Crowd {
                continue;
            }
            let (foot, wide) = (t.foot.as_vec3(), t.radius as f32);
            let top = foot.y + t.tall as f32;
            if t.kind == Kind::House {
                for i in near(&grid, foot, 2) {
                    let (d, half) = (foot - places[i].pos, places[i].half);
                    let across = d.dot(places[i].right);
                    let gap = across.abs() - wide;
                    if d.dot(places[i].fwd).abs() < wide + 1.0 && gap > half - 1.0 && gap < 45.0 && top - foot.y + d.y > 3.0 && d.y < 4.0 {
                        for place in &mut places[i..(i + 2).min(count)] {
                            let wall = &mut place.walls[(across > 0.0) as usize];
                            *wall = wall.min(gap);
                        }
                    }
                }
            }
            if away > REACH {
                continue;
            }
            let Some(node) = nearest(&grid, &places, foot) else { continue };
            // Nothing under a bridge or high up on a rock.
            let road = places[node].pos.y;
            if top < road + 0.5 || foot.y > road + 6.0 {
                continue;
            }
            let post = match t.kind {
                Kind::Tree => Post::Tree,
                Kind::House => Post::House,
                Kind::Rock if wide > 0.9 => Post::Pillar,
                Kind::Lamp | Kind::Sign => Post::Lamp,
                _ => continue,
            };
            things.push(Thing { node, at: foot, post, wide, loud: 1.0 });
        }
        for &at in lamps {
            if let Some(node) = nearest(&grid, &places, at) {
                things.push(Thing { node, at, post: Post::Lamp, wide: 0.0, loud: 1.0 });
            }
        }
        for (board, _) in boards(track) {
            if let Some(node) = nearest(&grid, &places, board.translation) {
                // There are many of them in a row.
                things.push(Thing { node, at: board.translation, post: Post::Lamp, wide: 0.6, loud: 0.5 });
            }
        }

        let gate = |node: usize, loud: f32| Thing { node, at: nodes[node].pos.as_vec3(), post: Post::Gate, wide: nodes[node].half as f32 + 2.0, loud };
        things.extend(track.gates.iter().chain([&track.start]).map(|g| gate(g.node, 1.0)));

        for (from, to) in covers(track) {
            let middle = &nodes[(from + to) / 2];
            let high = |s: f64| {
                let p = middle.pos + middle.right() * s * 22.0;
                track.ground.high(p.x, p.z)
            };
            // How closed it is, its walls, and where its pillars stand.
            let (closed, walls, pillars, every): (f32, [f32; 2], &[f32], usize) = match track.ground.land {
                Land::Canyon | Land::Gorge | Land::Volcano => (0.35, [16.5; 2], &[], 1),
                Land::City | Land::Metro => (0.35, [OPEN; 2], &[-12.9, 12.9], 9),
                Land::Autumn => (0.65, [12.2; 2], &[-12.2, 12.2], 8),
                Land::Winter if track.base() == "thin-ice" => (1.0, [14.0; 2], &[], 1),
                // One side is the mountain, the other is open between pillars.
                _ if high(1.0) > high(-1.0) => (0.80, [OPEN, 12.1], &[-12.55], 8),
                _ => (0.80, [12.1, OPEN], &[12.55], 8),
            };
            let more = spare(track, from, to);
            for i in from..=to {
                let place = &mut places[i];
                // It closes behind the car over the first metres.
                place.roof = place.roof.max(closed * (0.30 + 0.70 * rise(0.0, 14.0, (i - from).min(to - i) as f32)));
                for side in 0..2 {
                    if walls[side] < OPEN {
                        place.walls[side] = place.walls[side].min(walls[side] + more);
                    }
                }
                if (i - from) % every == 0 {
                    for x in pillars {
                        things.push(Thing { node: i, at: place.pos + place.right * (x + x.signum() * more), post: Post::Pillar, wide: 0.4, loud: 0.8 });
                    }
                }
            }
            if to - from < 20 {
                things.push(gate((from + to) / 2, 1.0));
            } else {
                things.push(gate(from, 1.0));
                things.push(gate(to, 0.8));
            }
        }

        // The hoops around a corkscrew.
        let mut first = 0;
        for part in nodes.chunk_by(|a, b| a.block == b.block) {
            if part[0].skin == Surface::Deck && part.iter().any(|n| n.up.y < -0.5) {
                things.extend((0..part.len()).step_by(15).map(|k| gate(first + k, 0.6)));
            }
            first += part.len();
        }
        // Another piece of the road passes over this one.
        let mut under = false;
        for i in (0..count).step_by(4) {
            let n = &nodes[i];
            let over = n.up.y > 0.5
                && nodes.iter().step_by(3).any(|o| {
                    let d = o.pos - n.pos;
                    o.road && d.y > 4.0 && d.y < 14.0 && d.x * d.x + d.z * d.z < 64.0
                });
            if over {
                for place in &mut places[i..(i + 4).min(count)] {
                    place.roof = place.roof.max(0.35);
                }
                if !under {
                    things.push(gate(i, 0.9));
                }
            }
            under = over;
        }

        things.sort_by_key(|t| t.node);
        let from = (0..=count).map(|i| things.partition_point(|t| t.node < i)).collect();
        Around { places, things, from, land: track.ground.land }
    }

    /// The node of the road a car is at.
    pub fn node(&self, p: Vec3) -> usize {
        let far = |i: usize| self.places[i].pos.distance_squared(p);
        (0..self.places.len()).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(0)
    }

    pub fn space(&self, node: usize, pos: Vec3, rot: Quat) -> Space {
        let place = &self.places[node];
        let d = pos - place.pos;
        let aside = d.dot(place.right);
        let mut walls = [-1.0f32, 1.0].map(|way| {
            let side = (way > 0.0) as usize;
            let high = place.walls[side] - aside * way;
            let high = if place.walls[side] < OPEN && high > 0.0 { high } else { OPEN };
            // A low wall only sends back what comes from close by.
            let rail = place.half + 0.4 - aside * way;
            let rail = if place.rails[side] && rail > 0.0 { rail + (rail - 3.0).max(0.0) * 2.5 } else { OPEN };
            high.min(rail).clamp(1.0, OPEN)
        });
        if (rot * Vec3::X).dot(place.right) < 0.0 {
            walls.swap(0, 1);
        }
        let on = if d.length() < 20.0 { 1.0 } else { 0.0 };
        let earth = match self.land {
            // The beach.
            Land::Coast if pos.y < 2.5 => [0.0, 1.0, 0.0, 0.0],
            Land::Autumn => [0.8, 0.0, 0.0, 0.2],
            Land::Winter => [0.0, 0.0, 1.0, 0.0],
            Land::Lagoon => [0.0, 1.0, 0.0, 0.0],
            Land::Canyon | Land::Gorge => [0.0, 0.6, 0.0, 0.4],
            Land::City | Land::Port | Land::Metro => [0.0, 0.3, 0.0, 0.7],
            Land::Volcano => [0.0, 0.0, 0.0, 1.0],
            Land::Salt => [0.0, 0.0, 0.6, 0.4],
            Land::Summit => [0.5, 0.0, 0.0, 0.5],
            _ => [1.0, 0.0, 0.0, 0.0],
        };
        Space { roof: place.roof * on, walls, hollow: place.hollow * on, earth }
    }

    /// Tells about each thing once, just before the car is beside it: what it is, how loud, how many seconds it still
    /// takes to start, and on which side it is.
    pub fn passed(&self, node: usize, (pos, vel, rot): (Vec3, Vec3, Quat), dt: f32, heard: &mut Heard, mut tell: impl FnMut(Pass, f32, f32, f32)) {
        heard.room = (heard.room + dt * 9.0).min(3.0);
        heard.told.retain(|i| self.things.get(*i).is_some_and(|t| t.at.distance(pos) < 60.0));
        let speed = vel.length();
        if speed < 12.0 {
            return;
        }
        let (way, up, right) = (vel / speed, rot * Vec3::Y, rot * Vec3::X);
        let reach = (speed * 0.18) as usize + 8;
        let (from, to) = (node.saturating_sub(reach), (node + reach).min(self.places.len()));
        for i in self.from[from]..self.from[to] {
            let t = &self.things[i];
            let d = t.at - pos;
            let wait = d.dot(way) / speed - BESIDE;
            if wait < -0.06 || wait > dt || heard.told.contains(&i) {
                continue;
            }
            let across = d - way * d.dot(way);
            let across = across - up * across.dot(up);
            let far = across.length();
            let near = (1.0 - (far - t.wide).max(0.0) / 16.0).max(0.0).powi(2);
            // In a dense wood only the closest trees count.
            if heard.room < 1.0 || near < 0.30 - 0.08 * heard.room {
                continue;
            }
            heard.room -= 1.0;
            heard.told.push(i);
            let pan = if t.post == Post::Gate { 0.0 } else { across.dot(right) / (far + 1.0) };
            tell(Pass { post: t.post, quick: (speed / 60.0).min(1.3), near }, t.loud, wait.max(0.0), pan);
        }
    }
}
