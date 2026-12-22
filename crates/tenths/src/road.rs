//! The track as you see it: the road and its paint, the bridge under it, walls, signs, lamps and gates.

use bevy::prelude::*;
use tenths_sim::track::{HALF_WIDTH, Node, PAD_HALF, PAD_LEN, Spot, Track, WALL_HEIGHT};

use crate::shape::{Shape, Skin, on, rgb};

const WALL: f32 = tenths_sim::collide::WALL_THICKNESS as f32;

fn cream() -> LinearRgba {
    rgb(0.90, 0.89, 0.85)
}

pub fn coral() -> LinearRgba {
    rgb(0.90, 0.22, 0.14)
}

fn concrete() -> LinearRgba {
    on(LinearRgba::rgb(0.36, 0.35, 0.33), Skin::Concrete)
}

fn steel() -> LinearRgba {
    on(LinearRgba::rgb(0.36, 0.38, 0.40), Skin::Steel)
}

fn dark() -> LinearRgba {
    on(LinearRgba::rgb(0.030, 0.034, 0.040), Skin::Painted)
}

/// The meshes of a track, by what they are made of.
#[derive(Default)]
pub struct Road {
    pub solid: Shape,
    /// White light: the edges of the road and the lamps.
    pub lamps: Shape,
    /// Red light: the arrows on the outside of corners.
    pub arrows: Shape,
    /// The light boards of each gate.
    pub gates: Vec<Shape>,
    /// The arrows on the boost pads, by when they flash.
    pub pads: [Shape; 4],
}

pub fn at(n: &Node, side: f32, high: f32) -> Vec3 {
    (n.pos + n.right() * side as f64 + n.up * high as f64).as_vec3()
}

/// How sharply the road turns here, in turns per metre. Positive to the right.
fn bend(track: &Track, node: usize) -> f32 {
    let n = &track.nodes;
    let (a, b) = (&n[node.saturating_sub(4)], &n[(node + 4).min(n.len() - 1)]);
    let turn = (b.fwd - a.fwd).dot(n[node].right()) as f32;
    turn / a.pos.distance(b.pos).max(1.0) as f32
}

pub fn build(track: &Track) -> Road {
    let mut road = Road::default();
    surface(&mut road.solid, track);
    bridge(&mut road, track);
    pillars(&mut road.solid, track);
    signs(&mut road, track);
    lamps(&mut road, track);
    let last = track.gates.len() - 1;
    for (i, gate) in track.gates.iter().enumerate() {
        let mut board = Shape::default();
        gantry(&mut road.solid, &mut board, gate, if i == last { "FINISH" } else { "CHECKPOINT" });
        road.gates.push(board);
    }
    let mut start = Shape::default();
    gantry(&mut road.solid, &mut start, &track.start, "TENTHS");
    road.gates.push(start);
    for pad in &track.pads {
        boost(&mut road, pad);
    }
    road
}

fn surface(shape: &mut Shape, track: &Track) {
    let kerb = 0.62;
    let mut length = 0.0;
    let asphalt = on(LinearRgba::rgb(0.105, 0.107, 0.112), Skin::Asphalt);
    let white = on(LinearRgba::rgb(0.62, 0.62, 0.60), Skin::Marking);
    let red = on(LinearRgba::rgb(0.52, 0.030, 0.018), Skin::Marking);
    let yellow = on(LinearRgba::rgb(0.72, 0.42, 0.03), Skin::Marking);
    let black = on(LinearRgba::rgb(0.035, 0.035, 0.037), Skin::Marking);
    for (i, pair) in track.nodes.windows(2).enumerate() {
        let (a, b) = (&pair[0], &pair[1]);
        let step = a.pos.distance(b.pos) as f32;
        length += step;
        if !b.road {
            continue;
        }
        let (na, nb) = (a.up.as_vec3(), b.up.as_vec3());
        let (ha, hb) = (a.half as f32, b.half as f32);
        // Left and right edge at both ends, and how high above the road.
        let mut strip = |a_from: f32, a_to: f32, b_from: f32, b_to: f32, high: f32, color: LinearRgba| {
            shape.smooth_quad(
                [at(a, a_from, high), at(a, a_to, high), at(b, b_to, high), at(b, b_from, high)],
                [na, na, nb, nb],
                [
                    Vec2::new(a_from, length - step),
                    Vec2::new(a_to, length - step),
                    Vec2::new(b_to, length),
                    Vec2::new(b_from, length),
                ],
                color,
            );
        };
        let ahead = track.nodes[i + 1..(i + 22).min(track.nodes.len())].iter().any(|n| n.fly.is_some());
        let (ia, ib) = (ha - kerb, hb - kerb);
        if ahead {
            // Yellow arrows on the way up to a jump.
            for s in 0..8 {
                let (l, r) = (-1.0 + s as f32 / 4.0, -1.0 + (s + 1) as f32 / 4.0);
                let row = ((length + (l + r).abs() * ia * 0.5) / 2.6) as i32;
                strip(l * ia, r * ia, l * ib, r * ib, 0.0, if row % 2 == 0 { yellow } else { black });
            }
        } else {
            for s in 0..4 {
                let (l, r) = (-1.0 + s as f32 / 2.0, -1.0 + (s + 1) as f32 / 2.0);
                strip(l * ia, r * ia, l * ib, r * ib, 0.0, asphalt);
            }
            if length % 12.0 < 4.0 {
                strip(-0.08, 0.08, -0.08, 0.08, 0.012, white);
            }
            for side in [-1.0f32, 1.0] {
                let (x, y) = (side * (ia - 0.42), side * (ib - 0.42));
                strip(x - 0.09, x + 0.09, y - 0.09, y + 0.09, 0.012, white);
            }
        }
        let turning = bend(track, i).abs() > 0.004 || b.half < HALF_WIDTH - 0.2;
        let color = if !turning || (length / 1.8) as i32 % 2 == 0 { white } else { red };
        strip(-ha, -ia, -hb, -ib, 0.0, color);
        strip(ia, ha, ib, hb, 0.0, color);
    }
    checkers(shape, &track.start, 2);
    checkers(shape, &track.gates[track.gates.len() - 1], 5);
}

fn checkers(shape: &mut Shape, line: &Spot, rows: usize) {
    let (p, f, r, u) = (line.pos.as_vec3(), line.fwd.as_vec3(), line.right().as_vec3(), line.up.as_vec3());
    let columns = 24;
    let w = (line.half as f32 - 0.62) * 2.0 / columns as f32;
    for row in 0..rows {
        for c in 0..columns {
            let shade = if (row + c) % 2 == 0 { 0.62 } else { 0.03 };
            let across = (c as f32 - columns as f32 / 2.0) * w;
            let q = p + u * 0.02 + f * (row as f32 - rows as f32 / 2.0) * w + r * across;
            shape.smooth_quad(
                [q, q + r * w, q + r * w + f * w, q + f * w],
                [u; 4],
                [Vec2::new(across, 0.0), Vec2::new(across + w, 0.0), Vec2::new(across + w, 1.0), Vec2::new(across, 1.0)],
                on(LinearRgba::rgb(shade, shade, shade), Skin::Marking),
            );
        }
    }
}

/// Joins a line of points across the road at one node to the same line at the next.
fn skirt(shape: &mut Shape, (a, b): (&Node, &Node), line: &[(f32, f32, f32, f32)], length: f32, color: impl Fn(usize) -> LinearRgba) {
    for (k, pair) in line.windows(2).enumerate() {
        let ((xa, xb, y0, _), (wa, wb, y1, _)) = (pair[0], pair[1]);
        let p = [at(a, xa, y0), at(a, wa, y1), at(b, wb, y1), at(b, xb, y0)];
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Y);
        let uv = [Vec2::new(0.0, length - 1.0), Vec2::new(1.0, length - 1.0), Vec2::new(1.0, length), Vec2::new(0.0, length)];
        shape.smooth_quad(p, [n; 4], uv, color(k));
    }
}

fn bridge(road: &mut Road, track: &Track) {
    let nodes = &track.nodes;
    let mut length = 10.0;
    for (i, pair) in nodes.windows(2).enumerate() {
        let (a, b) = (&pair[0], &pair[1]);
        length += a.pos.distance(b.pos) as f32;
        if !b.road {
            continue;
        }
        let (ha, hb) = (a.half as f32, b.half as f32);
        let shape = &mut road.solid;
        // Half of a box beam with wide shoulders, from the edge of the road to its middle.
        let side_line = |s: f32| {
            let x = |out: f32, share: f32, y: f32| (s * (ha * share + out), s * (hb * share + out), y, 0.0);
            [
                x(0.0, 1.0, 0.0),
                x(0.16, 1.0, -0.05),
                x(0.16, 1.0, -0.62),
                x(0.0, 0.72, -0.86),
                x(0.0, 0.42, -1.75),
                x(0.0, 0.0, -1.85),
            ]
        };
        let (left, right) = (side_line(-1.0), side_line(1.0));
        let turned: Vec<_> = left.iter().rev().copied().collect();
        skirt(shape, (a, b), &turned, length, |_| concrete());
        skirt(shape, (a, b), &right, length, |_| concrete());
        let ends = i + 2 == nodes.len() || !nodes[i + 2].road;
        if i == 0 || !a.road || ends {
            let (n, front) = if ends { (b, true) } else { (a, false) };
            for k in 0..5 {
                let (l0, l1) = (left[k], left[k + 1]);
                let q = [at(n, l0.0, l0.2), at(n, l1.0, l1.2), at(n, -l1.0, l1.2), at(n, -l0.0, l0.2)];
                let q = if front { q } else { [q[3], q[2], q[1], q[0]] };
                shape.quad(q, if k < 2 { on(coral(), Skin::Painted) } else { concrete() });
            }
        }

        let turn = bend(track, i);
        for (s, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            let x = |out: f32, y: f32| (side * (ha + out), side * (hb + out), y, 0.0);
            let glow = |lamps: &mut Shape, low: f32, high: f32, out: f32| {
                let p = [at(a, side * (ha + out), low), at(b, side * (hb + out), low), at(b, side * (hb + out), high), at(a, side * (ha + out), high)];
                lamps.quad(if side < 0.0 { [p[1], p[0], p[3], p[2]] } else { p }, LinearRgba::WHITE);
            };
            if !b.walls[s] {
                glow(&mut road.lamps, -0.26, -0.14, 0.17);
                continue;
            }
            let h = WALL_HEIGHT as f32;
            // Dashes on the outside of a corner, so its shape reads from far away.
            let outside = turn.abs() > 0.004 && (turn > 0.0) == (side < 0.0);
            let dash = outside && (length / 4.0) as i32 % 2 == 0;
            let band = on(if dash { coral() } else { cream() }, Skin::Painted);
            let line = [
                x(0.0, 0.0),
                x(0.012, 0.16),
                x(0.02, 0.62),
                x(0.03, h - 0.07),
                x(0.08, h),
                x(WALL - 0.07, h),
                x(WALL, h - 0.08),
                x(WALL, -0.5),
                x(0.10, -0.7),
            ];
            let paint = |k: usize| match k {
                2..=5 => band,
                _ => concrete(),
            };
            if side < 0.0 {
                let turned: Vec<_> = line.iter().rev().copied().collect();
                skirt(shape, (a, b), &turned, length, |k| paint(7 - k));
            } else {
                skirt(shape, (a, b), &line, length, paint);
            }
            glow(&mut road.lamps, 0.70, 0.78, WALL + 0.01);
            let had = i > 0 && a.road && a.walls[s];
            let has = nodes.get(i + 2).is_some_and(|n| n.road && n.walls[s]);
            for (n, half, open, front) in [(a, ha, !had, false), (b, hb, !has, true)] {
                if open {
                    let (l, r) = (half, half + WALL);
                    let (l, r) = if side < 0.0 { (-r, -l) } else { (l, r) };
                    let p = [at(n, l, -0.5), at(n, r, -0.5), at(n, r, h), at(n, l, h)];
                    shape.quad(if front { [p[1], p[0], p[3], p[2]] } else { p }, band);
                }
            }
        }
    }
}

fn pillars(shape: &mut Shape, track: &Track) {
    for i in pillar_nodes(track) {
        let n = &track.nodes[i];
        let top = at(n, 0.0, -1.80);
        let foot = Vec3::new(top.x, -3.0, top.z);
        let tall = top.y - foot.y;
        let share = |down: f32| 1.0 - (down / tall).min(0.8);
        let rings = [
            (0.0, 2.3),
            (3.2 / tall, 2.25),
            (3.6 / tall, 1.5),
            (share(4.5), 1.12),
            (share(2.4), 1.25),
            (share(1.2), 1.75),
            (share(0.45), 2.9),
            (share(0.0), 3.5),
        ];
        let mut rings: Vec<(f32, f32)> = rings.to_vec();
        for k in 1..rings.len() {
            rings[k].0 = rings[k].0.max(rings[k - 1].0 + 0.002);
        }
        shape.lathe(foot, top, &rings, 22, |_| concrete());
    }
}

/// Where the bridge has a foot. The sea foams there.
pub fn pillar_nodes(track: &Track) -> Vec<usize> {
    let nodes = &track.nodes;
    (12..nodes.len())
        .step_by(34)
        .filter(|&i| {
            let n = &nodes[i];
            let free = nodes.iter().all(|o| {
                let d = o.pos - n.pos;
                d.y > -4.0 || d.x * d.x + d.z * d.z > 12.5 * 12.5
            });
            n.road && n.up.y > 0.72 && n.fly.is_none() && free
        })
        .collect()
}

/// Boards with arrows on the outside of tight corners.
fn signs(road: &mut Road, track: &Track) {
    let mut since = 0.0;
    for (i, pair) in track.nodes.windows(2).enumerate() {
        since += pair[0].pos.distance(pair[1].pos) as f32;
        let n = &pair[1];
        let turn = bend(track, i);
        let outside = if turn > 0.0 { 0 } else { 1 };
        if turn.abs() < 0.013 || !n.road || !n.walls[outside] || n.up.y < 0.9 || since < 7.5 {
            continue;
        }
        since = 0.0;
        let side = if outside == 0 { -1.0 } else { 1.0 };
        let (right, up) = (n.right().as_vec3(), n.up.as_vec3());
        // Turned halfway between the road and the cars that come.
        let face = (-right * side * 0.75 - n.fwd.as_vec3()).normalize();
        let middle = at(n, side * (n.half as f32 + WALL * 0.5), WALL_HEIGHT as f32 + 0.95);
        let wide = up.cross(face).normalize();
        let place = Transform::from_matrix(Mat4::from_cols(wide.extend(0.0), up.extend(0.0), face.extend(0.0), middle.extend(1.0)));
        road.solid.cuboid(place, Vec3::new(2.9, 1.25, 0.10), dark());
        for x in [-1.0, 1.0] {
            let foot = middle + wide * x * 0.9 - face * 0.10;
            road.solid.tube(foot - up * 1.05, foot + up * 0.5, 0.05, steel());
        }
        // Seen from the front, right on the board is +x.
        let way = if turn > 0.0 { 1.0 } else { -1.0 };
        for k in 0..3 {
            let x = (k as f32 - 1.0) * 0.86;
            for half in [-1.0f32, 1.0] {
                let p = |along: f32, high: f32| place * Vec3::new((x + along) * way, high * half * 0.44, 0.062);
                let q = [p(-0.34, 1.0), p(-0.02, 1.0), p(0.34, 0.0), p(0.02, 0.0)];
                road.arrows.quad(if half * way > 0.0 { [q[3], q[2], q[1], q[0]] } else { q }, LinearRgba::WHITE);
            }
        }
    }
}

fn lamps(road: &mut Road, track: &Track) {
    let nodes = &track.nodes;
    let mut last: Option<Vec3> = None;
    let mut side = 1.0;
    for i in (16..nodes.len() - 8).step_by(4) {
        let n = &nodes[i];
        let p = n.pos.as_vec3();
        let straight = bend(track, i).abs() < 0.003 && n.up.y > 0.985 && n.half > HALF_WIDTH - 0.1;
        let whole = nodes[i.saturating_sub(12)..(i + 12).min(nodes.len())].iter().all(|n| n.road && n.fly.is_none());
        let gate = track.gates.iter().chain([&track.start]).any(|g| g.pos.as_vec3().distance(p) < 17.0);
        if !straight || !whole || gate || last.is_some_and(|l| l.distance(p) < 44.0) {
            continue;
        }
        let blocked = nodes.iter().any(|o| {
            let d = o.pos - n.pos;
            d.y > 3.0 && d.y < 16.0 && d.x * d.x + d.z * d.z < 14.0 * 14.0
        });
        if blocked {
            continue;
        }
        last = Some(p);
        side = -side;
        let wall = if n.walls[(side > 0.0) as usize] { WALL } else { 0.0 };
        let x = side * (n.half as f32 + 0.32 + wall);
        let points = [(x, -0.5), (x, 7.0), (x - side * 0.35, 8.0), (x - side * 1.2, 8.55), (x - side * 2.9, 8.75)];
        for pair in points.windows(2) {
            road.solid.tube(at(n, pair[0].0, pair[0].1), at(n, pair[1].0, pair[1].1), 0.085, steel());
        }
        let head = at(n, x - side * 3.3, 8.74);
        let turn = Transform::from_translation(head).looking_to(n.fwd.as_vec3(), Vec3::Y);
        road.solid.cuboid(turn, Vec3::new(1.15, 0.10, 0.34), dark());
        road.lamps.cuboid(turn * Transform::from_xyz(0.0, -0.06, 0.0), Vec3::new(1.0, 0.03, 0.24), LinearRgba::WHITE);
    }
}

/// Letters as rows of five dots, top row first.
fn glyph(c: char) -> [u8; 7] {
    match c {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'N' => [17, 25, 21, 21, 19, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        _ => [0; 7],
    }
}

/// Two lattice towers with a beam between them that carries a board of lights.
fn gantry(solid: &mut Shape, board: &mut Shape, gate: &Spot, words: &str) {
    let turn = Transform::from_translation(gate.pos.as_vec3()).looking_to(gate.fwd.as_vec3(), gate.up.as_vec3());
    let p = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z);
    let half = gate.half as f32 + 1.25;
    let (top, deep) = (8.6, 0.55);
    let lattice = |solid: &mut Shape, from: Vec3, to: Vec3, a: Vec3, b: Vec3| {
        let bays = (from.distance(to) / 1.25).round() as usize;
        let corners = [a + b, a - b, -a - b, -a + b];
        for c in corners {
            solid.tube(from + c, to + c, 0.065, steel());
        }
        for i in 0..bays {
            let (low, high) = (from.lerp(to, i as f32 / bays as f32), from.lerp(to, (i + 1) as f32 / bays as f32));
            for k in 0..4 {
                let (c, d) = (corners[k], corners[(k + 1) % 4]);
                let (c, d) = if i % 2 == 0 { (c, d) } else { (d, c) };
                solid.tube(low + c, high + d, 0.032, steel());
            }
        }
    };
    let (x, y, z) = (turn.rotation * Vec3::X, turn.rotation * Vec3::Y, turn.rotation * Vec3::Z);
    for side in [-1.0, 1.0] {
        lattice(solid, p(side * half, -1.0, 0.0), p(side * half, top, 0.0), x * 0.42, z * deep);
        solid.cuboid(turn * Transform::from_xyz(side * half, -0.75, 0.0), Vec3::new(1.5, 0.7, 1.9), concrete());
        // A strip of light on the inside of each tower.
        let at = turn * Transform::from_xyz(side * (half - 0.50), 3.4, 0.0);
        solid.cuboid(at, Vec3::new(0.06, 6.6, 0.42), dark());
        board.cuboid(turn * Transform::from_xyz(side * (half - 0.54), 3.4, 0.0), Vec3::new(0.03, 6.2, 0.10), LinearRgba::WHITE);
    }
    lattice(solid, p(-half, top - 0.6, 0.0), p(half, top - 0.6, 0.0), y * 0.6, z * deep);

    let dot = 0.17;
    let columns = words.len() * 6 - 1;
    let wide = columns as f32 * dot;
    solid.cuboid(turn * Transform::from_xyz(0.0, top - 0.75, deep + 0.16), Vec3::new(wide + 1.5, 7.0 * dot + 0.65, 0.16), dark());
    for (i, c) in words.chars().enumerate() {
        for (row, bits) in glyph(c).into_iter().enumerate() {
            for col in 0..5 {
                if bits >> (4 - col) & 1 == 1 {
                    let left = ((i * 6 + col) as f32 - columns as f32 / 2.0) * dot;
                    let low = top - 0.75 + (3.5 - row as f32 - 1.0) * dot;
                    let (r, z) = (dot * 0.84, deep + 0.25);
                    board.quad([p(left, low, z), p(left + r, low, z), p(left + r, low + r, z), p(left, low + r, z)], LinearRgba::WHITE);
                }
            }
        }
    }
}

fn boost(road: &mut Road, pad: &Spot) {
    let (p, f, r, u) = (pad.pos.as_vec3(), pad.fwd.as_vec3(), pad.right().as_vec3(), pad.up.as_vec3());
    let (half, len) = (PAD_HALF as f32, PAD_LEN as f32);
    let flat = |x: f32, z: f32, high: f32| p + r * x + f * z + u * high;
    let (w, l) = (half + 0.25, len / 2.0 + 0.3);
    road.solid.quad([flat(-w, -l, 0.022), flat(w, -l, 0.022), flat(w, l, 0.022), flat(-w, l, 0.022)], dark());
    for side in [-1.0, 1.0] {
        let (x0, x1) = (side * w - 0.07, side * w + 0.07);
        road.pads[0].quad([flat(x0, -l, 0.03), flat(x1, -l, 0.03), flat(x1, l, 0.03), flat(x0, l, 0.03)], LinearRgba::WHITE);
    }
    for i in 0..8 {
        let back = -len / 2.0 + i as f32 * len / 8.0;
        for side in [-1.0f32, 1.0] {
            let (outer, inner) = (side * (half - 0.25), 0.0);
            let q = [flat(outer, back, 0.034), flat(inner, back + 1.35, 0.034), flat(inner, back + 1.95, 0.034), flat(outer, back + 0.6, 0.034)];
            road.pads[i % 4].quad(if side < 0.0 { q } else { [q[1], q[0], q[3], q[2]] }, LinearRgba::WHITE);
        }
    }
}
