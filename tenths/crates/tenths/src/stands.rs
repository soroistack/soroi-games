//! Small stands of scaffolding right behind the wall, so there are people close to the road everywhere, also where it runs
//! over the sea.

use bevy::prelude::*;
use tenths_sim::ground::{Kind, Land as Region};
use tenths_sim::track::{Node, Track};

use crate::folk::Role;
use crate::land::{FLAGS, Land, flag};
use crate::road::bend;
use crate::screens;
use crate::shape::{Skin, on, rgb};

const ROWS: usize = 4;
/// Metres from the wall to the back.
const DEEP: f32 = 1.5 + ROWS as f32 * 0.95;
/// Nodes on each side of the middle. A node is a metre.
const HALF: usize = 8;
const MOST: usize = 12;

/// One stand: nodes from here to there, and the side of the road.
struct Stand {
    from: usize,
    to: usize,
    side: f32,
}

fn row(n: &Node, side: f32, out: f32, high: f32) -> Vec3 {
    let r = n.right().as_vec3().with_y(0.0).normalize();
    n.pos.as_vec3() + r * side * (n.half as f32 + 1.0 + out) + Vec3::Y * high
}

fn places(track: &Track, taken: &[Vec3]) -> Vec<Stand> {
    let nodes = &track.nodes;
    let screens = screens::sites(track);
    // What there is to see first: the finish, jumps, checkpoints, and then the rest of the road.
    let mut spots: Vec<usize> = track.gates.last().into_iter().flat_map(|g| [g.node + 12, g.node.saturating_sub(24)]).collect();
    for (i, pair) in nodes.windows(2).enumerate() {
        if pair[0].road != pair[1].road {
            spots.push(if pair[1].road { i + 26 } else { i.saturating_sub(16) });
        }
    }
    spots.extend(track.gates.iter().map(|g| g.node + 24));
    let road = track.start.node + 75..nodes.len().saturating_sub(20);
    let step = (road.len() / 9).max(47);
    spots.extend(road.step_by(step));
    let mut out: Vec<Stand> = Vec::new();
    let mut there = taken.to_vec();
    for spot in spots {
        if out.len() >= MOST {
            break;
        }
        let fits = |mid: usize, side: f32| {
            let (from, to) = (mid.saturating_sub(HALF), mid + HALF);
            if mid < HALF || to >= nodes.len() {
                return false;
            }
            let part = &nodes[from..=to];
            let level = part.iter().all(|n| n.road && n.yard.is_none() && n.up.y > 0.93 && n.dish == [0.0; 2] && n.water.is_none() && (n.pos.y - part[HALF].pos.y).abs() < 0.9);
            // Arrow boards stand on the outside of corners.
            let turn = bend(track, mid);
            let open = turn.abs() < 0.004 || turn * side > 0.0 && turn.abs() < 0.022;
            let middle = row(&nodes[mid], side, DEEP / 2.0, 0.0);
            level
                && open
                && track.gates.iter().all(|g| g.node < from || g.node > to)
                && there.iter().all(|p| p.distance(middle) > 40.0)
                && screens.iter().all(|s| s.at.xz().distance(middle.xz()) > 20.0)
                && nodes.iter().enumerate().all(|(k, n)| (from..=to).contains(&k) || n.pos.as_vec3().xz().distance(middle.xz()) > if k.abs_diff(mid) < 40 { 11.0 } else { n.half as f32 + 13.0 })
                && track.ground.things.iter().filter(|t| t.kind != Kind::Crowd).all(|t| t.foot.as_vec3().xz().distance(middle.xz()) > 9.5 + t.radius as f32)
                && [from, mid, to].into_iter().all(|k| [0.0, DEEP].into_iter().all(|out| {
                    let p = row(&nodes[k], side, out, 0.0);
                    (track.ground.high(p.x as f64, p.z as f64) as f32) < p.y + 0.3
                }))
        };
        let found = (0..16).step_by(3).flat_map(|k| [spot + k, spot.saturating_sub(k)]).find_map(|mid| [1.0f32, -1.0].into_iter().find(|s| fits(mid, *s)).map(|s| (mid, s)));
        if let Some((mid, side)) = found {
            there.push(row(&nodes[mid], side, 3.0, 0.0));
            out.push(Stand { from: mid - HALF, to: mid + HALF, side });
        }
    }
    out
}

pub fn build(land: &mut Land, dice: &mut fastrand::Rng, track: &Track) {
    let steel = on(LinearRgba::rgb(0.40, 0.42, 0.44), Skin::Steel);
    let plank = on(rgb(0.62, 0.53, 0.41), Skin::Painted);
    let cream = on(rgb(0.93, 0.91, 0.86), Skin::Painted);
    let cold = track.ground.land == Region::Winter;
    for stand in places(track, &land.stands) {
        let nodes = &track.nodes[stand.from..=stand.to];
        let side = stand.side;
        let shape = &mut land.things;
        // In front as high as the wall, so you see faces over it.
        let step = |r: usize| (0.15 + r as f32 * 0.95, 0.42 + r as f32 * 0.46);
        for (k, pair) in nodes.windows(2).enumerate() {
            let (a, b) = (&pair[0], &pair[1]);
            let mut slab = |out: f32, wide: f32, high: f32, thick: f32, color: LinearRgba| {
                let c = [(a, out), (b, out), (b, out + wide), (a, out + wide)];
                let low = c.map(|(n, o)| row(n, side, o, high - thick));
                let top = c.map(|(n, o)| row(n, side, o, high));
                let turn = |q: [Vec3; 4]| if side < 0.0 { q } else { [q[3], q[2], q[1], q[0]] };
                let (low, top) = (turn(low), turn(top));
                shape.hexa([low[0], low[1], low[2], low[3], top[0], top[1], top[2], top[3]], color);
            };
            for r in 0..ROWS {
                let (out, high) = step(r);
                slab(out, 0.88, high, 0.06, plank);
                slab(out + 0.60, 0.26, high + 0.44, 0.05, on(rgb(0.90, 0.22, 0.14), Skin::Painted));
            }
            // Boards in front, seen where there is no wall.
            let board = if (stand.from + k) / 4 % 2 == 0 { cream } else { on(rgb(0.90, 0.22, 0.14), Skin::Painted) };
            slab(0.06, 0.05, 1.0, 1.35, board);
            // A band along the back.
            slab(DEEP - 1.12, 0.04, step(ROWS - 1).1 + 1.15, 0.62, cream);
        }
        for (k, n) in nodes.iter().enumerate().step_by(4) {
            let ground = |p: Vec3| (track.ground.high(p.x as f64, p.z as f64) as f32).max(-3.0) - 0.4;
            let back = row(n, side, DEEP - 1.10, 0.0);
            let front = row(n, side, 0.2, 0.0);
            let top = step(ROWS - 1).1 + 1.2;
            for (p, high) in [(front, 0.36), (back, top)] {
                shape.tube(p.with_y(ground(p)), p + Vec3::Y * high, 0.045, steel);
            }
            shape.tube(front + Vec3::Y * 0.30, back + Vec3::Y * (top - 1.35), 0.035, steel);
            shape.tube(front - Vec3::Y * 0.9, back + Vec3::Y * 0.6, 0.028, steel);
            if let Some(next) = nodes.get(k + 4) {
                let after = row(next, side, DEEP - 1.10, 0.0);
                shape.tube(back - Vec3::Y * 1.5, after + Vec3::Y * 0.8, 0.028, steel);
                shape.tube(back + Vec3::Y * 0.8, after - Vec3::Y * 1.5, 0.028, steel);
            }
        }
        // A lamp over the seats.
        let (foot, out) = (row(&nodes[HALF], side, DEEP - 0.9, 0.0), row(&nodes[HALF], side, 0.6, 6.6));
        let bow = row(&nodes[HALF], side, DEEP - 1.4, 6.5);
        shape.tube(foot - Vec3::Y * 0.5, bow, 0.06, steel);
        shape.tube(bow, out, 0.05, steel);
        let turn = Transform::from_translation(out - Vec3::Y * 0.08).looking_to(nodes[HALF].fwd.as_vec3().with_y(0.0).normalize(), Vec3::Y);
        shape.cuboid(turn, Vec3::new(0.34, 0.10, 1.5), steel);
        land.glow.cuboid(turn * Transform::from_xyz(0.0, -0.07, 0.0), Vec3::new(0.24, 0.04, 1.4), LinearRgba::WHITE);
        land.heads.push(out);
        let colors = FLAGS[dice.usize(0..4)];
        for n in [&nodes[0], &nodes[nodes.len() - 1]] {
            let foot = row(n, side, DEEP - 0.9, 0.2);
            flag(shape, foot, 6.4 + dice.f32(), (n.fwd.as_vec3() + n.right().as_vec3() * side * 0.4).with_y(0.0).normalize(), colors);
        }
        for r in 0..ROWS {
            let (out, high) = step(r);
            let seats = (nodes.len() as f32 / 0.62) as usize;
            for s in 0..seats {
                if dice.f32() < 0.16 {
                    continue;
                }
                let at = (s as f32 + 0.5 + (dice.f32() - 0.5) * 0.3) / seats as f32 * (nodes.len() - 1) as f32;
                let (a, b) = (&nodes[at as usize], &nodes[(at as usize + 1).min(nodes.len() - 1)]);
                let feet = row(a, side, out + 0.28, high).lerp(row(b, side, out + 0.28, high), at.fract());
                let to = -a.right().as_vec3() * side;
                let role = if dice.f32() < 0.3 { Role::Stands } else { Role::Sits };
                land.folk.person(dice, feet, to.with_y(0.0), at / nodes.len() as f32, role, cold, false);
            }
        }
        land.stands.push(row(&nodes[HALF], side, 3.0, 1.0));
    }
}
