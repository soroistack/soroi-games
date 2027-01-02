//! What stands on and over the four long roads: islands, tunnels, bridges, neon, log gates and an airfield.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use tenths_sim::collide::HUMP;
use tenths_sim::ground::Land;
use tenths_sim::track::{Node, Surface, Track};

use crate::circuits::Act;
use crate::land;
use crate::noise::noise;
use crate::plane;
use crate::road::{Road, at, coral, glyph};
use crate::shape::{Shape, Skin, on, rgb};

/// Where the roof of a tunnel is, over the road.
const ROOF: f32 = 7.6;

fn painted(r: f32, g: f32, b: f32) -> LinearRgba {
    on(rgb(r, g, b), Skin::Painted)
}

fn concrete() -> LinearRgba {
    on(LinearRgba::rgb(0.30, 0.295, 0.285), Skin::Concrete)
}

fn steel() -> LinearRgba {
    on(LinearRgba::rgb(0.36, 0.38, 0.40), Skin::Steel)
}

fn dark() -> LinearRgba {
    on(LinearRgba::rgb(0.030, 0.034, 0.040), Skin::Painted)
}

fn wood() -> LinearRgba {
    painted(0.47, 0.33, 0.21)
}

const CYAN: (f32, f32, f32) = (0.05, 0.85, 1.0);
const PINK: (f32, f32, f32) = (1.0, 0.10, 0.55);
const AMBER: (f32, f32, f32) = (1.0, 0.55, 0.08);

fn neon((r, g, b): (f32, f32, f32)) -> LinearRgba {
    on(rgb(r, g, b), Skin::Paper)
}

fn turn_of(n: &Node) -> Quat {
    Transform::default().looking_to(n.fwd.as_vec3(), n.up.as_vec3()).rotation
}

/// First and last node of each stretch where something holds for all nodes.
fn runs(track: &Track, is: impl Fn(&Node) -> bool) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, n) in track.nodes.iter().enumerate() {
        if !is(n) {
            continue;
        }
        match out.last_mut() {
            Some(run) if run.1 + 1 == i => run.1 = i,
            _ => out.push((i, i)),
        }
    }
    out.retain(|run| run.1 > run.0 + 4);
    out
}

/// Where the plan puts a roof over the road.
pub fn roofed(track: &Track) -> Vec<(usize, usize)> {
    runs(track, |n| n.roof)
}

/// Stretches a line of points across the road along some nodes. The line may be another one at each node. From left to
/// right it faces up.
fn ribbon(shape: &mut Shape, track: &Track, (from, to): (usize, usize), step: usize, line: impl Fn(&Node) -> Vec<(f32, f32)>, color: LinearRgba) {
    for i in (from..to).step_by(step) {
        let (a, b) = (&track.nodes[i], &track.nodes[(i + step).min(to)]);
        let (p, q) = (line(a), line(b));
        for k in 0..p.len().min(q.len()).saturating_sub(1) {
            shape.quad([at(a, p[k].0, p[k].1), at(a, p[k + 1].0, p[k + 1].1), at(b, q[k + 1].0, q[k + 1].1), at(b, q[k].0, q[k].1)], color);
        }
    }
}

/// Puts the roof over a stretch. The lamps in it go into the second shape.
pub fn roof(solid: &mut Shape, glow: &mut Shape, track: &Track, from: usize, to: usize) {
    match track.ground.land {
        Land::Gorge => rock_tunnel(solid, glow, track, from, to),
        Land::Airfield => hangar(solid, glow, track, from, to),
        _ => tube(solid, glow, track, from, to),
    }
}

/// How far the walls of a tunnel are from the middle.
fn wide(n: &Node) -> f32 {
    n.half as f32 + 0.40
}

/// A tunnel under the city: pale tiles, two lines of neon and lamps over each lane.
fn tube(solid: &mut Shape, glow: &mut Shape, track: &Track, from: usize, to: usize) {
    let all = (from, to);
    let h = ROOF;
    let tiles = painted(0.62, 0.64, 0.66);
    ribbon(solid, track, all, 4, |n| vec![(wide(n), -0.6), (wide(n), 4.2)], tiles);
    ribbon(solid, track, all, 4, |n| vec![(-wide(n), 4.2), (-wide(n), -0.6)], tiles);
    ribbon(solid, track, all, 4, |n| vec![(wide(n), 4.2), (wide(n), h - 1.3), (wide(n) - 1.3, h), (-wide(n) + 1.3, h), (-wide(n), h - 1.3), (-wide(n), 4.2)], concrete());
    // The outside, with a strip of green on top.
    ribbon(solid, track, all, 4, |n| vec![(-wide(n) - 1.2, -5.0), (-wide(n) - 1.2, h + 1.0), (wide(n) + 1.2, h + 1.0), (wide(n) + 1.2, -5.0)], concrete());
    ribbon(solid, track, all, 4, |n| vec![(-wide(n) + 1.0, h + 1.25), (wide(n) - 1.0, h + 1.25)], on(LinearRgba::rgb(0.045, 0.080, 0.022), Skin::Leaf));
    for (i, way) in [(from, false), (to, true)] {
        let n = &track.nodes[i];
        let w = wide(n);
        let inside = [(w, -0.6), (w, h - 1.3), (w - 1.3, h), (-w + 1.3, h), (-w, h - 1.3), (-w, -0.6)];
        let outside = [(w + 1.2, -0.6), (w + 1.2, h - 0.6), (w + 0.2, h + 1.0), (-w - 0.2, h + 1.0), (-w - 1.2, h - 0.6), (-w - 1.2, -0.6)];
        for k in 0..5 {
            let q = [inside[k], outside[k], outside[k + 1], inside[k + 1]].map(|(x, y)| at(n, x, y));
            solid.quad(q, concrete());
            solid.quad([q[3], q[2], q[1], q[0]], concrete());
            // A hoop of light around the mouth.
            let out = n.fwd.as_vec3() * if way { 0.12 } else { -0.12 };
            solid.tube(at(n, inside[k].0, inside[k].1) + out, at(n, inside[k + 1].0, inside[k + 1].1) + out, 0.11, neon(if way { CYAN } else { PINK }));
        }
    }
    for i in (from..to).step_by(6) {
        let (a, b) = (&track.nodes[i], &track.nodes[(i + 6).min(to)]);
        for (side, color) in [(-1.0f32, PINK), (1.0, CYAN)] {
            solid.tube(at(a, side * (wide(a) - 0.12), 3.1), at(b, side * (wide(b) - 0.12), 3.1), 0.07, neon(color));
        }
        if (i - from) % 12 == 6 {
            for x in lanes(a) {
                glow.cuboid(Transform::from_translation(at(a, x, h - 0.12)).with_rotation(turn_of(a)), Vec3::new(0.34, 0.08, 3.6), LinearRgba::WHITE);
            }
        }
    }
}

/// The middle of each lane.
fn lanes(n: &Node) -> Vec<f32> {
    let lane = ((n.split + n.half) / 2.0) as f32;
    if n.split > 0.0 { vec![-lane, lane] } else { vec![0.0] }
}

/// A hole through a red rock.
fn rock_tunnel(solid: &mut Shape, glow: &mut Shape, track: &Track, from: usize, to: usize) {
    let stone = on(LinearRgba::BLACK, Skin::Land);
    let around = 26usize;
    let rows = (to - from) / 3;
    let node = |j: usize| &track.nodes[(from + j * 3).min(to)];
    let inside = |i: usize, j: usize| {
        let a = -0.22 + i as f32 / around as f32 * (PI + 0.44);
        let n = node(j);
        let p = n.pos.as_vec3() * 0.08 + Vec3::new(a.cos(), a.sin(), 0.0) * 1.7;
        let bump = (noise(p, 0) - 0.5) * 4.2 + (noise(p * 3.1, 0) - 0.5) * 1.4;
        let half = n.half as f32;
        at(n, a.cos() * (half + 3.0 + bump).max(half + 1.1), a.sin() * (9.4 + bump).max(7.0) - 1.0)
    };
    let row = around + 1;
    let points: Vec<_> = (0..=rows)
        .flat_map(|j| (0..row).map(move |i| (i, j)))
        .map(|(i, j)| {
            let p = inside(i, j);
            let across = inside((i + 1).min(around), j) - inside(i.saturating_sub(1), j);
            let along = inside(i, (j + 1).min(rows)) - inside(i, j.saturating_sub(1));
            let n = across.cross(along).normalize_or(Vec3::Y);
            let to = at(node(j), 0.0, 3.0) - p;
            (p, if n.dot(to) > 0.0 { n } else { -n }, stone, Vec2::ZERO)
        })
        .collect();
    solid.net(&points, row, |_| true);
    // The rock around it: thick over the road and down into the ground on both sides.
    let back: Vec<_> = (0..=rows)
        .flat_map(|j| (0..row).rev().map(move |i| j * row + i))
        .map(|k| {
            let (p, n, ..) = points[k];
            let (i, j) = (k % row, k / row);
            let middle = at(node(j), 0.0, 1.0);
            let out = (p - middle).normalize_or(Vec3::Y);
            let thick = 6.0 + noise(p * 0.11, 0) * 11.0;
            let edge = i < 3 || i > around - 3;
            (p + out * thick - Vec3::Y * if edge { 12.0 } else { 0.0 }, -n, stone, Vec2::ZERO)
        })
        .collect();
    solid.net(&back, row, |_| true);
    for (j, way) in [(0usize, true), (rows, false)] {
        for i in 0..around {
            let (a, b) = (points[j * row + i].0, points[j * row + i + 1].0);
            let (c, d) = (back[j * row + around - i].0, back[j * row + around - i - 1].0);
            solid.quad(if way { [b, a, c, d] } else { [a, b, d, c] }, stone);
        }
    }
    for i in (from + 8..to).step_by(16) {
        let n = &track.nodes[i];
        let side = if (i - from) / 16 % 2 == 0 { -0.5f32 } else { 0.5 };
        let x = side * n.half as f32;
        glow.cuboid(Transform::from_translation(at(n, x, 6.1)).with_rotation(turn_of(n)), Vec3::new(0.30, 0.10, 1.4), LinearRgba::WHITE);
        solid.tube(at(n, x, 6.1), at(n, x, 9.0), 0.035, dark());
    }
}

/// A hangar with both doors open, and the road right through it.
fn hangar(solid: &mut Shape, glow: &mut Shape, track: &Track, from: usize, to: usize) {
    let skin = on(rgb(0.70, 0.73, 0.74), Skin::Roof);
    let inner = painted(0.46, 0.49, 0.51);
    let count = 14usize;
    let point = |n: &Node, k: usize, more: f32| {
        let a = k as f32 / count as f32 * PI;
        (a.cos() * (n.half as f32 + 9.0 + more), a.sin() * (13.0 + more) - 0.6)
    };
    ribbon(solid, track, (from, to), 6, |n| (0..=count).map(|k| point(n, k, 0.0)).collect(), inner);
    ribbon(solid, track, (from, to), 6, |n| (0..=count).rev().map(|k| point(n, k, 0.5)).collect(), skin);
    for i in (from..=to).step_by(12).chain([to]) {
        let n = &track.nodes[i];
        for k in 0..count {
            let (p, q) = (point(n, k, -0.35), point(n, k + 1, -0.35));
            solid.tube(at(n, p.0, p.1), at(n, q.0, q.1), 0.22, steel());
        }
    }
    for i in [from, to] {
        let n = &track.nodes[i];
        for k in 0..count {
            let q = [point(n, k, 0.0), point(n, k, 0.5), point(n, k + 1, 0.5), point(n, k + 1, 0.0)].map(|(x, y)| at(n, x, y));
            solid.quad(q, on(coral(), Skin::Painted));
            solid.quad([q[3], q[2], q[1], q[0]], on(coral(), Skin::Painted));
        }
    }
    for i in (from + 6..to).step_by(12) {
        let n = &track.nodes[i];
        for x in [-0.45f32, 0.45] {
            glow.cuboid(Transform::from_translation(at(n, x * n.half as f32, 10.6)).with_rotation(turn_of(n)), Vec3::new(1.5, 0.10, 0.5), LinearRgba::WHITE);
        }
    }
    for i in (from + 10..to.saturating_sub(8)).step_by(22) {
        let n = &track.nodes[i];
        for side in [-1.0f32, 1.0] {
            let place = Transform::from_translation(at(n, side * (n.half as f32 + 4.4), 0.9)).with_rotation(turn_of(n));
            solid.cuboid(place, Vec3::new(2.6, 2.2, 3.4), if side > 0.0 { wood() } else { painted(0.20, 0.36, 0.46) });
            solid.cuboid(place * Transform::from_xyz(0.2, 1.7, 0.3), Vec3::new(1.7, 1.2, 1.9), wood());
        }
    }
}

/// Everything that belongs to the road itself.
pub fn dress(road: &mut Road, track: &Track) {
    islands(road, track);
    for (from, to) in roofed(track) {
        for i in (from + 8..to).step_by(20) {
            let n = &track.nodes[i];
            road.heads.extend(lanes(n).into_iter().map(|x| at(n, x, ROOF - 0.7)));
        }
    }
    match track.ground.land {
        Land::Metro => arcs(road, track),
        Land::Timber => trail(road, track),
        Land::Gorge => arches(&mut road.solid, track),
        _ => {}
    }
}

/// The low humps between two lanes. A car can cross them, so nothing stands on them.
fn islands(road: &mut Road, track: &Track) {
    for (from, to) in runs(track, |n| n.split > 0.0) {
        let line = |n: &Node| HUMP.iter().map(|(out, high)| ((out * n.split * 2.0) as f32, (high * n.split.min(1.0)) as f32)).collect();
        for (k, i) in (from.saturating_sub(1)..to).step_by(3).enumerate() {
            let paint = if k % 2 == 0 { painted(0.95, 0.72, 0.06) } else { painted(0.93, 0.92, 0.88) };
            ribbon(&mut road.solid, track, (i, (i + 3).min(to + 1)), 1, line, paint);
        }
    }
}

/// Whether something can stand on both sides here and hang over the road.
fn calm(track: &Track, i: usize) -> bool {
    let nodes = &track.nodes;
    let p = nodes[i].pos;
    nodes[i.saturating_sub(16)..(i + 16).min(nodes.len())].iter().all(|n| n.road && n.fly.is_none() && n.up.y > 0.96 && !n.roof && n.split == 0.0 && n.dish == [0.0; 2] && n.water.is_none())
        && nodes[i.saturating_sub(120)..i].iter().all(|n| n.road)
        && track.gates.iter().chain([&track.start]).all(|g| g.pos.distance(p) > 40.0)
        && nodes.iter().enumerate().step_by(3).all(|(k, o)| k.abs_diff(i) < 30 || o.pos.distance(p) > 40.0)
}

/// Hoops of neon over the streets.
fn arcs(road: &mut Road, track: &Track) {
    let mut last = 0;
    let mut count = 0;
    for i in (70..track.nodes.len().saturating_sub(40)).step_by(4) {
        if i < last + 62 || !calm(track, i) {
            continue;
        }
        last = i;
        let color = neon([CYAN, PINK, AMBER][count % 3]);
        count += 1;
        for k in 0..2 {
            let n = &track.nodes[i + k * 7];
            let w = n.half as f32 + 1.1;
            let line = [(-w, -0.8), (-w, 5.2), (-w + 2.6, 8.4), (w - 2.6, 8.4), (w, 5.2), (w, -0.8)];
            for pair in line.windows(2) {
                let (p, q) = (at(n, pair[0].0, pair[0].1), at(n, pair[1].0, pair[1].1));
                road.solid.tube(p, q, 0.26, dark());
                let inside = (at(n, 0.0, 3.0) - (p + q) / 2.0).normalize_or(Vec3::Y) * 0.27;
                road.solid.tube(p + inside, q + inside, 0.075, color);
            }
        }
    }
}

/// Posts beside a gravel road, and a gate of trunks before each jump.
fn trail(road: &mut Road, track: &Track) {
    let nodes = &track.nodes;
    let bark = on(LinearRgba::rgb(0.075, 0.048, 0.030), Skin::Painted);
    for i in (20..nodes.len().saturating_sub(8)).step_by(13) {
        let n = &nodes[i];
        if !matches!(n.skin, Surface::Gravel | Surface::Dirt) || !n.road || n.fly.is_some() || n.up.y < 0.95 {
            continue;
        }
        for (k, side) in [(0usize, -1.0f32), (1, 1.0)] {
            let foot = at(n, side * (n.half as f32 + 0.75), 0.0);
            if n.walls[k] || track.ground.high(foot.x as f64, foot.z as f64) < foot.y as f64 - 1.2 {
                continue;
            }
            road.solid.lathe(foot - Vec3::Y * 0.5, foot + Vec3::Y * 0.95, &[(0.0, 0.07), (0.98, 0.065), (1.0, 0.0)], 7, |_| wood());
            road.solid.cuboid(Transform::from_translation(foot + Vec3::Y * 0.78), Vec3::new(0.15, 0.13, 0.15), painted(0.93, 0.30, 0.10));
        }
    }
    for (i, _) in nodes.iter().enumerate().skip(1).filter(|(i, n)| n.fly.is_some() && nodes[i - 1].fly.is_none()) {
        let Some(at_node) = i.checked_sub(44).filter(|&k| calm(track, k)) else { continue };
        let n = &nodes[at_node];
        let w = n.half as f32 + 1.0;
        for x in [-w, w] {
            road.solid.lathe(at(n, x, -0.8), at(n, x, 7.6), &[(0.0, 0.34), (0.99, 0.27), (1.0, 0.0)], 10, |_| bark);
        }
        for (y, r) in [(6.1, 0.24), (7.2, 0.28)] {
            road.solid.lathe(at(n, -w - 0.9, y), at(n, w + 0.9, y), &[(0.0, 0.0), (0.0, r), (1.0, r * 0.9), (1.0, 0.0)], 10, |k| if k == 0 || k == 3 { painted(0.72, 0.56, 0.36) } else { bark });
        }
        let place = Transform::from_translation(at(n, 0.0, 6.65)).with_rotation(turn_of(n));
        road.solid.cuboid(place, Vec3::new(5.2, 0.9, 0.14), wood());
        // Three arrows that point up: here you fly.
        for k in 0..3 {
            for half in [-1.0f32, 1.0] {
                let p = |x: f32, y: f32| place * Vec3::new((k as f32 - 1.0) * 1.5 + x * half, y, 0.09);
                let q = [p(0.46, -0.30), p(0.46, -0.02), p(0.0, 0.32), p(0.0, 0.04)];
                road.arrows.quad(if half > 0.0 { q } else { [q[3], q[2], q[1], q[0]] }, LinearRgba::WHITE);
            }
        }
    }
}

/// Steel arches under every bridge over the gorge.
fn arches(solid: &mut Shape, track: &Track) {
    let nodes = &track.nodes;
    let gap = |n: &Node| n.pos.y - track.ground.high(n.pos.x, n.pos.z);
    let red = painted(0.62, 0.20, 0.12);
    for (from, to) in runs(track, |n| n.road && n.up.y > 0.9 && gap(n) > 13.0) {
        let long = to - from;
        if long < 30 {
            continue;
        }
        let spans = long.div_ceil(130);
        for span in 0..spans {
            let (a, b) = (from + long * span / spans, from + long * (span + 1) / spans);
            // No steel through a road that runs below.
            let above = nodes.iter().enumerate().step_by(3).any(|(k, o)| {
                (k + 25 < a || k > b + 25) && o.pos.y < nodes[a].pos.y && nodes[a..=b].iter().step_by(6).any(|n| (n.pos - o.pos).as_vec3().xz().length() < 30.0)
            });
            if above {
                continue;
            }
            let deepest = nodes[(a + b) / 2].pos.y - track.ground.high(nodes[(a + b) / 2].pos.x, nodes[(a + b) / 2].pos.z);
            let depth = ((b - a) as f32 * 0.24).min(deepest as f32 - 3.0).max(4.0);
            let parts = ((b - a) / 7).max(4);
            let node = |k: usize| &nodes[a + (b - a) * k / parts];
            let place = |k: usize, side: f32| {
                let t = k as f32 / parts as f32 * 2.0 - 1.0;
                at(node(k), side * (node(k).half as f32 - 1.2), -1.4 - depth * t * t)
            };
            for k in 0..=parts {
                let (l, r) = (place(k, -1.0), place(k, 1.0));
                solid.tube(l, r, 0.14, red);
                for (side, p) in [(-1.0f32, l), (1.0, r)] {
                    let top = at(node(k), side * (node(k).half as f32 - 1.2), -0.7);
                    if top.distance(p) > 1.0 {
                        solid.tube(p, top, 0.13, red);
                    }
                    if k < parts {
                        solid.tube(p, place(k + 1, side), 0.34, red);
                    }
                }
            }
        }
    }
}

/// The big things that stand on the land.
pub fn build(land: &mut land::Land, track: &Track) {
    match track.ground.land {
        Land::Metro => signs(land, track),
        Land::Timber => logging(land, track),
        Land::Airfield => airfield(land, track),
        _ => {}
    }
}

/// A free and level place beside the road, this far from its edge.
fn beside(track: &Track, i: usize, side: f32, out: f32, room: f32) -> Option<Vec3> {
    let n = &track.nodes[i];
    let p = at(n, side * (n.half as f32 + out), 0.0);
    let high = |q: Vec3| track.ground.high(q.x as f64, q.z as f64) as f32;
    let foot = p.with_y(high(p));
    let level = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z].into_iter().all(|d| (high(p + d * room * 0.7) - foot.y).abs() < 1.2);
    let alone = track.nodes.iter().step_by(4).all(|o| o.pos.as_vec3().xz().distance(p.xz()) > o.half as f32 + room.min(out - 0.5));
    let free = track.ground.things.iter().all(|t| t.foot.as_vec3().xz().distance(p.xz()) > room + t.radius as f32);
    let start = track.start.pos.as_vec3().distance(p) > 70.0;
    (n.road && (foot.y - p.y).abs() < 3.0 && foot.y > 1.5 && level && alone && free && start).then_some(foot)
}

/// Neon words on tall boards beside the streets, one letter over the other.
fn signs(land: &mut land::Land, track: &Track) {
    const WORDS: [&str; 6] = ["HOTEL", "OPEN", "CAFE", "SALON", "SHOP", "PASTA"];
    let mut count = 0;
    let mut last = 0;
    for i in (60..track.nodes.len().saturating_sub(30)).step_by(6) {
        if i < last + 48 || track.nodes[i].roof {
            continue;
        }
        let side = if count % 2 == 0 { 1.0f32 } else { -1.0 };
        let Some(foot) = beside(track, i, side, 5.2, 2.4) else { continue };
        last = i;
        let word = WORDS[count % WORDS.len()];
        let color = neon([PINK, CYAN, AMBER][count % 3]);
        count += 1;
        let ahead = track.nodes[i].fwd.as_vec3().with_y(0.0).normalize_or(Vec3::NEG_Z);
        // Its front looks at the cars that come.
        let place = Transform::from_translation(foot).looking_to(ahead, Vec3::Y);
        let (size, dot) = (word.len() as f32 * 2.1, 0.25f32);
        let low = 4.2;
        land.things.tube(foot - Vec3::Y * 0.5, foot + Vec3::Y * (low + size + 0.6), 0.16, steel());
        land.things.cuboid(place * Transform::from_xyz(0.0, low + size / 2.0, 0.30), Vec3::new(2.0, size + 0.5, 0.34), dark());
        for x in [-1.06f32, 1.06] {
            land.things.cuboid(place * Transform::from_xyz(x, low + size / 2.0, 0.30), Vec3::new(0.09, size + 0.6, 0.40), color);
        }
        for (k, c) in word.chars().enumerate() {
            for (row, bits) in glyph(c).into_iter().enumerate() {
                for col in 0..5u8 {
                    if bits >> (4 - col) & 1 == 1 {
                        let x = (col as f32 - 2.0) * dot;
                        let y = low + size - (k as f32 * 2.1 + 0.25 + row as f32 * dot);
                        land.things.cuboid(place * Transform::from_xyz(x, y, 0.50), Vec3::new(dot * 0.86, dot * 0.86, 0.07), color);
                    }
                }
            }
        }
    }
}

/// Stacks of trunks beside the road, and one tower to look out for fires.
fn logging(land: &mut land::Land, track: &Track) {
    let bark = on(LinearRgba::rgb(0.080, 0.050, 0.030), Skin::Painted);
    let cut = painted(0.74, 0.57, 0.36);
    let mut last = 0;
    let mut count = 0;
    for i in (90..track.nodes.len().saturating_sub(40)).step_by(9) {
        if i < last + 150 {
            continue;
        }
        let side = if count % 2 == 0 { 1.0f32 } else { -1.0 };
        let Some(foot) = beside(track, i, side, 8.5, 5.0) else { continue };
        last = i;
        count += 1;
        let place = Transform::from_translation(foot).looking_to(track.nodes[i].fwd.as_vec3().with_y(0.0).normalize_or(Vec3::NEG_Z), Vec3::Y);
        for row in 0..4 {
            for k in 0..6 - row {
                let (x, y) = ((k as f32 - (5 - row) as f32 / 2.0) * 0.92, 0.42 + row as f32 * 0.78);
                let long = 3.6 + ((k * 3 + row * 5) % 4) as f32 * 0.22;
                land.things.lathe(place * Vec3::new(x, y, long), place * Vec3::new(x, y, -long), &[(0.0, 0.0), (0.0, 0.45), (1.0, 0.41), (1.0, 0.0)], 9, |k| if k == 0 || k == 3 { cut } else { bark });
            }
        }
    }
    // The tower stands where the road can be seen best: high, near and free.
    let mut dice = fastrand::Rng::with_seed(track.seed ^ 0x70e4);
    let mut best: Option<(f32, Vec3)> = None;
    for _ in 0..500 {
        let i = dice.usize(120..track.nodes.len() - 60);
        let side = if dice.bool() { 1.0f32 } else { -1.0 };
        let Some(foot) = beside(track, i, side, 16.0 + dice.f32() * 10.0, 4.5) else { continue };
        if best.is_none_or(|b| foot.y > b.0) {
            best = Some((foot.y, foot));
        }
    }
    let Some((_, foot)) = best else { return };
    let v = |x: f32, y: f32, z: f32| foot + Vec3::new(x, y, z);
    let high = 17.0;
    let corners = [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for (k, (x, z)) in corners.into_iter().enumerate() {
        let (nx, nz) = corners[(k + 1) % 4];
        let leg = |x: f32, z: f32, y: f32| v(x * (3.4 - y * 0.10), y, z * (3.4 - y * 0.10));
        land.things.tube(leg(x, z, -0.6), leg(x, z, high), 0.17, wood());
        for y in [0.5f32, 6.0, 11.5] {
            land.things.tube(leg(x, z, y), leg(nx, nz, y + 5.4), 0.08, wood());
            land.things.tube(leg(nx, nz, y), leg(x, z, y + 5.4), 0.08, wood());
        }
    }
    land.things.cuboid(Transform::from_translation(v(0.0, high, 0.0)), Vec3::new(5.6, 0.25, 5.6), wood());
    land.things.cuboid(Transform::from_translation(v(0.0, high + 0.8, 0.0)), Vec3::new(4.4, 1.5, 4.4), painted(0.52, 0.17, 0.11));
    land.things.cuboid(Transform::from_translation(v(0.0, high + 2.2, 0.0)), Vec3::new(4.2, 1.4, 4.2), on(rgb(0.20, 0.27, 0.32), Skin::Pane));
    let (eaves, top) = (high + 2.9, v(0.0, high + 4.8, 0.0));
    let slate = on(rgb(0.25, 0.24, 0.25), Skin::Roof);
    for (k, (x, z)) in corners.into_iter().enumerate() {
        let (nx, nz) = corners[(k + 1) % 4];
        let (a, b) = (v(x * 3.1, eaves, z * 3.1), v(nx * 3.1, eaves, nz * 3.1));
        land.things.triangle([b, a, top], slate);
        land.things.triangle([a, b, top], slate);
    }
}

/// Where the middle of the runway is, seen from the start.
const RUNWAY: f32 = -50.0;

/// A runway beside the first straight with the plane on it, a taxiway, hangars, the tower and the radar.
fn airfield(land: &mut land::Land, track: &Track) {
    let start = track.nodes[0].pos.as_vec3();
    // The land is this level here, see ground.rs.
    let v = |x: f32, y: f32, z: f32| Vec3::new(start.x + x, start.y - 0.45 + y, start.z + z);
    let shape = &mut land.things;
    let mut flat = |(x0, x1): (f32, f32), (z0, z1): (f32, f32), y: f32, color: LinearRgba| {
        let parts = ((z1 - z0) / 24.0).ceil().max(1.0) as usize;
        for k in 0..parts {
            let z = |k: usize| z1 + (z0 - z1) * k as f32 / parts as f32;
            shape.quad([v(x0, y, z(k)), v(x1, y, z(k)), v(x1, y, z(k + 1)), v(x0, y, z(k + 1))], color);
        }
    };
    let tar = on(LinearRgba::rgb(0.085, 0.087, 0.092), Skin::Concrete);
    let slabs = on(LinearRgba::rgb(0.26, 0.26, 0.25), Skin::Concrete);
    let white = painted(0.90, 0.90, 0.88);
    let yellow = painted(0.95, 0.72, 0.06);
    let (south, north) = (120.0f32, -940.0f32);
    flat((RUNWAY - 17.0, RUNWAY + 17.0), (north, south), 0.10, tar);
    flat((-112.0, -98.0), (north + 60.0, south - 30.0), 0.10, tar);
    flat((-160.0, -112.0), (-640.0, -60.0), 0.09, slabs);
    for z in [north + 80.0, -520.0, -120.0, south - 60.0] {
        flat((-98.0, RUNWAY - 17.0), (z - 9.0, z + 9.0), 0.10, tar);
        flat((-98.0, RUNWAY - 19.0), (z - 0.15, z + 0.15), 0.17, yellow);
    }
    flat((-105.2, -104.8), (north + 64.0, south - 34.0), 0.17, yellow);
    for side in [-15.8f32, 15.4] {
        flat((RUNWAY + side, RUNWAY + side + 0.45), (north + 4.0, south - 4.0), 0.17, white);
    }
    let mut z = south - 60.0;
    while z > north + 70.0 {
        flat((RUNWAY - 0.45, RUNWAY + 0.45), (z - 30.0, z), 0.17, white);
        z -= 50.0;
    }
    for end in [south - 34.0, north + 8.0] {
        for k in 0..8 {
            let x = RUNWAY + (k as f32 - 3.5) * 3.6 + if k > 3 { 0.9 } else { -0.9 };
            flat((x - 0.9, x + 0.9), (end, end + 26.0), 0.17, white);
        }
    }
    // Lights along both edges, green ones where it begins and red ones where it ends.
    for k in 0..=((south - north) / 30.0) as usize {
        for x in [-18.2f32, 18.2] {
            shape.cuboid(Transform::from_translation(v(RUNWAY + x, 0.30, south - k as f32 * 30.0)), Vec3::new(0.22, 0.24, 0.22), neon((1.0, 0.86, 0.62)));
        }
    }
    for k in 0..12 {
        let x = RUNWAY - 16.5 + k as f32 * 3.0;
        shape.cuboid(Transform::from_translation(v(x, 0.30, south + 1.0)), Vec3::new(0.26, 0.24, 0.26), neon((0.10, 1.0, 0.35)));
        shape.cuboid(Transform::from_translation(v(x, 0.30, north - 1.0)), Vec3::new(0.26, 0.24, 0.26), neon((1.0, 0.08, 0.04)));
    }
    for (k, z) in [-590.0f32, -480.0, -370.0, -260.0].into_iter().enumerate() {
        hall(shape, v(-182.0, 0.0, z), k);
    }
    tower(shape, v(-176.0, 0.0, -110.0));
    for (z, turn, paint) in [(-430.0f32, -1.35f32, rgb(0.12, 0.35, 0.62)), (-200.0, -1.75, rgb(0.93, 0.66, 0.14))] {
        let place = Transform::from_translation(v(-134.0, 0.10, z)).with_rotation(Quat::from_rotation_y(turn));
        plane::body(shape, place, paint);
        plane::wheels(shape, place);
    }
    sock(shape, v(-26.5, 0.0, -90.0));
    land.sights.push((radar(), vec![Act::Turn(v(-190.0, 0.0, -30.0))]));
    land.sights.extend(plane::sights(v(RUNWAY, 0.12, -6.0)));
}

/// A hangar with its open side to the runway.
pub fn hall(shape: &mut Shape, foot: Vec3, no: usize) {
    let v = |x: f32, y: f32, z: f32| foot + Vec3::new(x, y, z);
    let (long, half, tall) = (22.0f32, 21.0f32, 13.5f32);
    let skin = on([rgb(0.62, 0.66, 0.68), rgb(0.44, 0.52, 0.48)][no % 2], Skin::Roof);
    let inner = painted(0.32, 0.35, 0.37);
    let count = 14usize;
    let point = |k: usize, x: f32| {
        let a = k as f32 / count as f32 * PI;
        v(x, a.sin() * tall, a.cos() * half)
    };
    for k in 0..count {
        // From the back wall at -x to the door at +x.
        let q = [point(k, -long), point(k, long), point(k + 1, long), point(k + 1, -long)];
        shape.quad([q[3], q[2], q[1], q[0]], inner);
        shape.quad(q.map(|p| p + (p - v(p.x - foot.x, 0.0, 0.0)).normalize_or(Vec3::Y) * 0.35), skin);
        shape.triangle([v(-long, 0.0, 0.0), point(k, -long), point(k + 1, -long)], skin);
        shape.triangle([v(-long + 0.2, 0.0, 0.0), point(k + 1, -long + 0.2), point(k, -long + 0.2)], inner);
        // A frame around the door.
        shape.tube(point(k, long), point(k + 1, long), 0.35, on(coral(), Skin::Painted));
    }
    for z in [-9.0f32, 0.0, 9.0] {
        shape.cuboid(Transform::from_translation(v(6.0, 9.4, z)), Vec3::new(3.0, 0.12, 0.6), neon((1.0, 0.88, 0.66)));
    }
}

pub fn tower(shape: &mut Shape, foot: Vec3) {
    let v = |y: f32| foot + Vec3::Y * y;
    let pale = on(LinearRgba::rgb(0.62, 0.61, 0.58), Skin::Concrete);
    let glass = on(rgb(0.20, 0.27, 0.32), Skin::Pane);
    shape.lathe(v(-1.0), v(27.0), &[(0.0, 4.2), (0.12, 3.0), (0.86, 2.6), (1.0, 4.8)], 16, |_| pale);
    shape.lathe(v(27.0), v(31.2), &[(0.0, 4.8), (0.06, 5.0), (0.07, 4.6), (0.9, 5.5), (1.0, 5.6)], 8, |k| if (2..4).contains(&k) { glass } else { pale });
    shape.lathe(v(31.2), v(32.6), &[(0.0, 5.7), (0.3, 5.7), (1.0, 0.0)], 8, |_| dark());
    shape.tube(v(32.0), v(39.0), 0.09, steel());
    shape.cuboid(Transform::from_translation(v(39.1)), Vec3::splat(0.45), neon((1.0, 0.08, 0.04)));
    shape.cuboid(Transform::from_translation(foot + Vec3::new(-7.0, 2.6, 0.0)), Vec3::new(12.0, 5.8, 16.0), pale);
    shape.cuboid(Transform::from_translation(foot + Vec3::new(-0.9, 3.0, 0.0)), Vec3::new(0.12, 1.6, 14.0), glass);
}

/// A striped sock that shows the wind.
fn sock(shape: &mut Shape, foot: Vec3) {
    let top = foot + Vec3::Y * 6.2;
    shape.tube(foot - Vec3::Y * 0.4, top, 0.07, steel());
    let way = Vec3::new(0.35, -0.16, 0.92).normalize();
    for k in 0..5 {
        let (a, b) = (k as f32 * 0.62, (k + 1) as f32 * 0.62);
        let r = |s: f32| 0.46 - s * 0.075;
        let color = if k % 2 == 0 { painted(0.95, 0.36, 0.08) } else { painted(0.92, 0.91, 0.88) };
        shape.lathe(top + way * a, top + way * b, &[(0.0, r(a)), (1.0, r(b))], 12, |_| color);
    }
}

/// A dish that looks around all day.
fn radar() -> Shape {
    let mut shape = Shape::default();
    let red = on(coral(), Skin::Painted);
    shape.lathe(Vec3::NEG_Y, Vec3::Y * 11.0, &[(0.0, 1.8), (0.9, 1.0), (1.0, 1.3)], 12, |_| painted(0.90, 0.90, 0.88));
    let count = 12;
    for k in 0..count {
        let place = |k: usize, y: f32| {
            let a = (k as f32 / count as f32 - 0.5) * TAU * 0.20;
            Vec3::new(a.sin() * 9.0, 13.4 + y, 7.0 - a.cos() * 9.0 + (y * 0.45).powi(2) * 0.25)
        };
        for row in 0..3 {
            let (y, z) = (row as f32 * 1.1 - 1.65, (row + 1) as f32 * 1.1 - 1.65);
            let q = [place(k, y), place(k + 1, y), place(k + 1, z), place(k, z)];
            shape.quad(q, red);
            shape.quad([q[3], q[2], q[1], q[0]], red);
        }
    }
    shape.tube(Vec3::Y * 11.0, Vec3::new(0.0, 13.2, -1.8), 0.24, steel());
    shape.tube(Vec3::Y * 11.0, Vec3::new(0.0, 12.6, 2.6), 0.12, steel());
    shape
}
