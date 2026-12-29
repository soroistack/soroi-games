//! The track as you see it: the road and its paint, the bridge under it, walls, signs, lamps and gates.

use bevy::prelude::*;
use tenths_sim::edge::Kind;
use tenths_sim::ground::Land;
use tenths_sim::track::{Node, Spot, Surface, Track, WALL_HEIGHT};

use crate::boost;
use crate::circuits;
use crate::field;
use crate::journeys;
use crate::moving;
use crate::roadside;
use crate::scenery::covers;
use crate::shape::{Shape, Skin, on, rgb};

/// A road with less than this on each side is a tight one: its edges are striped and no lamps stand there.
pub const NARROW: f64 = 5.8;
const WALL: f32 = tenths_sim::collide::WALL_THICKNESS as f32;

pub fn cream() -> LinearRgba {
    rgb(0.90, 0.89, 0.85)
}

pub fn coral() -> LinearRgba {
    rgb(0.90, 0.22, 0.14)
}

fn concrete() -> LinearRgba {
    on(LinearRgba::rgb(0.36, 0.35, 0.33), Skin::Concrete)
}

pub fn steel() -> LinearRgba {
    on(LinearRgba::rgb(0.36, 0.38, 0.40), Skin::Steel)
}

pub fn dark() -> LinearRgba {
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
    /// The light of the boost pads.
    pub pads: Shape,
    /// Water on the road, and what runs over its sides.
    pub water: Shape,
    /// Where the lamps along the road hang.
    pub heads: Vec<Vec3>,
}

pub fn at(n: &Node, side: f32, high: f32) -> Vec3 {
    n.at(side as f64, high as f64).as_vec3()
}

fn curls(n: &Node) -> bool {
    n.dish != [0.0; 2]
}

/// How sharply the road turns here, in turns per metre. Positive to the right.
pub fn bend(track: &Track, node: usize) -> f32 {
    let n = &track.nodes;
    let (a, b) = if track.laps > 0 {
        (&n[track.on_ring(node + track.round() - 4)], &n[track.on_ring(node + 4)])
    } else {
        (&n[node.saturating_sub(4)], &n[(node + 4).min(n.len() - 1)])
    };
    let turn = (b.fwd - a.fwd).dot(n[node].right()) as f32;
    turn / a.pos.distance(b.pos).max(1.0) as f32
}

/// Stretches the paint of a circuit by a little, so that its dashes and kerbs meet where the ring closes.
fn stretch(track: &Track) -> f32 {
    if track.laps == 0 {
        return 1.0;
    }
    // All patterns repeat after this many metres.
    let whole = 72.0;
    let long: f32 = track.nodes.windows(2).map(|w| w[0].pos.distance(w[1].pos) as f32).sum();
    (long / whole).round().max(1.0) * whole / long
}

pub fn build(track: &Track) -> Road {
    part(track, true)
}

/// A whole track, or a piece that was cut out of one and may have no start or finish.
pub fn part(track: &Track, finish: bool) -> Road {
    let mut road = Road::default();
    surface(&mut road.solid, track);
    bridge(&mut road, track);
    pillars(&mut road.solid, track);
    signs(&mut road, track);
    lamps(&mut road, track);
    roadside::dress(&mut road, track);
    water(&mut road.water, track);
    frames(&mut road, track);
    edges(&mut road.solid, track);
    if track.ground.land == Land::Port {
        moving::ferry(&mut road.solid, track);
    }
    circuits::dress(&mut road, track);
    journeys::dress(&mut road, track);
    field::dress(&mut road, track);
    let last = if finish { track.gates.len() - 1 } else { usize::MAX };
    // A circuit starts and ends on one line under one gantry.
    let ring = track.laps > 0;
    let start_here = !ring && track.nodes.get(track.start.node).is_some();
    let lines = start_here.then_some((&track.start, 2)).into_iter().chain(finish.then(|| track.gates.last()).flatten().map(|g| (g, 5)));
    for (line, rows) in lines {
        checkers(&mut road.solid, line, rows);
    }
    for (i, gate) in track.gates.iter().enumerate() {
        let mut board = Shape::default();
        if ring && i == last {
            gantry(&mut road.solid, &mut board, gate, &format!("{} LAP{}", track.laps, if track.laps > 1 { "S" } else { "" }));
            chequers(&mut road.solid, gate);
        } else {
            gantry(&mut road.solid, &mut board, gate, if i == last { "FINISH" } else { "CHECKPOINT" });
        }
        road.gates.push(board);
    }
    if start_here {
        let mut start = Shape::default();
        gantry(&mut road.solid, &mut start, &track.start, "TENTHS");
        for spot in [&track.start].into_iter().chain(track.gates.last()) {
            flood(&mut road, spot);
        }
        road.gates.push(start);
    }
    for pad in &track.pads {
        boost::pad(&mut road.solid, &mut road.pads, pad);
    }
    road
}

fn surface(shape: &mut Shape, track: &Track) {
    let mut length = 0.0;
    let asphalt = on(LinearRgba::rgb(0.105, 0.107, 0.112), Skin::Asphalt);
    let white = on(LinearRgba::rgb(0.62, 0.62, 0.60), Skin::Marking);
    let red = on(LinearRgba::rgb(0.52, 0.030, 0.018), Skin::Marking);
    let snow = on(LinearRgba::rgb(0.74, 0.79, 0.86), Skin::Snow);
    let stretch = stretch(track);
    for (i, pair) in track.nodes.windows(2).enumerate() {
        let (a, b) = (&pair[0], &pair[1]);
        let step = a.pos.distance(b.pos) as f32 * stretch;
        length += step;
        if !b.road {
            continue;
        }
        if a.yard.is_some() || b.yard.is_some() {
            field::floor(shape, (a, b), (length - step, length));
            continue;
        }
        for side in 0..2 {
            curl(shape, track.ground.land, (a, b), side, (length - step, length));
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
        // Paint as wide as the kerb the wheels feel, or a thin line without one.
        let rim = |n: &Node, side: usize| (n.kerb[side] as f32).max(0.62);
        // From the left rim to the right one.
        let inner = |n: &Node, t: f32| {
            let (l, r) = (rim(n, 0) - n.half as f32, n.half as f32 - rim(n, 1));
            l + (r - l) * t
        };
        // The last number says how wide the road is, for the dirt at its rim.
        let loose = |kind: f32| on(LinearRgba::rgb(kind, 0.0, hb / 20.0), Skin::Loose);
        let asphalt = match b.skin {
            Surface::Road => asphalt,
            Surface::Ice => on(LinearRgba::rgb(hb / 20.0, 0.0, 0.0), Skin::Ice),
            Surface::Wet | Surface::Water => on(LinearRgba::rgb(0.075, 0.078, 0.084), Skin::Wet),
            Surface::Deck => on(LinearRgba::rgb(hb / 20.0, 0.0, 0.0), Skin::Deck),
            Surface::Dirt => loose(0.0),
            Surface::Gravel => loose(1.0),
            Surface::Grass => loose(2.0),
            Surface::Kerb => asphalt,
        };
        if matches!(b.skin, Surface::Ice | Surface::Deck | Surface::Gravel | Surface::Dirt | Surface::Grass) {
            for s in 0..8 {
                let (l, r) = (s as f32 / 8.0, (s + 1) as f32 / 8.0);
                strip(inner(a, l), inner(a, r), inner(b, l), inner(b, r), 0.0, asphalt);
            }
            let edge = if b.skin == Surface::Ice { snow } else { asphalt };
            strip(-ha, inner(a, 0.0), -hb, inner(b, 0.0), 0.0, edge);
            strip(inner(a, 1.0), ha, inner(b, 1.0), hb, 0.0, edge);
            continue;
        }
        if ahead {
            // Yellow arrows on the way up to a jump.
            for (l, r) in [(0.0, 0.5), (0.5, 1.0)] {
                strip(inner(a, l), inner(a, r), inner(b, l), inner(b, r), 0.0, on(LinearRgba::BLACK, Skin::Arrows));
            }
        } else {
            for s in 0..4 {
                let (l, r) = (s as f32 / 4.0, (s + 1) as f32 / 4.0);
                strip(inner(a, l), inner(a, r), inner(b, l), inner(b, r), 0.0, asphalt);
            }
            if length % 12.0 < 4.0 {
                strip(-0.08, 0.08, -0.08, 0.08, 0.012, white);
            }
            for (t, side) in [(0.0, -1.0f32), (1.0, 1.0)] {
                let (x, y) = (inner(a, t) - side * 0.42, inner(b, t) - side * 0.42);
                strip(x - 0.09, x + 0.09, y - 0.09, y + 0.09, 0.012, white);
            }
        }
        let paint = |side: usize| {
            let striped = b.kerb[side] > 0.0 || b.half < NARROW;
            if striped && (length / 1.8) as i32 % 2 != 0 { red } else { white }
        };
        strip(-ha, inner(a, 0.0), -hb, inner(b, 0.0), 0.0, paint(0));
        strip(inner(a, 1.0), ha, inner(b, 1.0), hb, 0.0, paint(1));
    }
}

/// The part of the road that curls up beside its flat floor. The shader reads how far up it is from the texture place.
fn curl(shape: &mut Shape, land: Land, (a, b): (&Node, &Node), side: usize, (from, to): (f32, f32)) {
    if a.dish[side] == 0.0 && b.dish[side] == 0.0 {
        return;
    }
    let s = side as f64 * 2.0 - 1.0;
    let paint = match land {
        Land::Winter => rgb(0.10, 0.42, 0.62),
        Land::Metro => rgb(0.92, 0.10, 0.48),
        Land::Gorge => rgb(0.94, 0.64, 0.20),
        Land::Volcano => rgb(0.95, 0.30, 0.06),
        Land::Blossom => rgb(0.72, 0.13, 0.16),
        Land::Salt => rgb(0.88, 0.36, 0.42),
        Land::Summit => rgb(0.88, 0.58, 0.12),
        _ => rgb(0.05, 0.52, 0.52),
    };
    let paint = on(paint, Skin::Bowl);
    let parts = 10;
    let place = |n: &Node, k: usize| s * (n.half + (n.edge(side) - n.half) * k as f64 / parts as f64);
    for k in 0..parts {
        let (l, r) = if side == 0 { (k + 1, k) } else { (k, k + 1) };
        let q = [(a, l, from), (a, r, from), (b, r, to), (b, l, to)];
        shape.smooth_quad(
            q.map(|(n, k, _)| n.at(place(n, k), 0.0).as_vec3()),
            q.map(|(n, k, _)| n.frame(place(n, k)).0.as_vec3()),
            // Full height is 1 only where the curl is whole, so the stripes run out where it begins.
            q.map(|(n, k, along)| Vec2::new((n.dish[side] / 1.5) as f32 * k as f32 / parts as f32, along)),
            paint,
        );
    }
}

/// Still water in the dips of the road, and sheets of it that fall over both sides.
fn water(shape: &mut Shape, track: &Track) {
    let nodes = &track.nodes;
    let mut length = 0.0;
    for (i, pair) in nodes.windows(2).enumerate() {
        let (a, b) = (&pair[0], &pair[1]);
        length += a.pos.distance(b.pos) as f32;
        let (Some(from), Some(to)) = (a.water, b.water) else { continue };
        let deep = |n: &Node, level: f64| ((level - n.pos.y) as f32).max(0.0);
        let row = |n: &Node, level: f64, side: f32| at(n, side * n.half as f32, 0.0).with_y(level as f32);
        let (da, db) = (deep(a, from), deep(b, to));
        if da + db > 0.0 {
            for k in 0..4 {
                let (l, r) = (-1.0 + k as f32 * 0.5, -0.5 + k as f32 * 0.5);
                let w = b.half as f32;
                let at = shape.count();
                for (p, d, u, v) in [(row(a, from, l), da, l, length - 1.0), (row(a, from, r), da, r, length - 1.0), (row(b, to, r), db, r, length), (row(b, to, l), db, l, length)] {
                    shape.vertex(p, Vec3::Y, LinearRgba::rgb(0.0, d, 0.0), Vec2::new(u * w, v));
                }
                shape.face([at, at + 1, at + 2, at + 3]);
            }
        }
        // Through the gap in the wall every few metres, out and down.
        let first = nodes[..=i].iter().rposition(|n| n.water.is_none()).unwrap_or(0);
        let spill = db > 0.4 && (i - first) % 26 < 9;
        for side in if spill { [-1.0f32, 1.0].as_slice() } else { &[] } {
            let out = |n: &Node, t: f32| {
                let top = at(n, side * (n.half as f32 + WALL + 0.02), 0.0).with_y(to as f32 - 0.1);
                let foot = (track.ground.high(top.x as f64, top.z as f64) as f32).max(0.0);
                let fall = (top.y - foot).max(0.5);
                top + n.right().as_vec3() * *side * (0.4 + 2.2 * (t * fall / 7.0).sqrt()) * t.sqrt() - Vec3::Y * fall * t
            };
            for k in 0..6 {
                let (t, u) = (k as f32 / 6.0, (k + 1) as f32 / 6.0);
                let at = shape.count();
                let edge = |n: usize| if (n - first) % 26 == 0 || (n - first) % 26 == 9 { 0.0 } else { 1.0 };
                for (p, t, n) in [(out(a, u), u, i), (out(b, u), u, i + 1), (out(b, t), t, i + 1), (out(a, t), t, i)] {
                    shape.vertex(p, n_out(b, *side), LinearRgba::rgb(1.0, edge(n), t), Vec2::new(n as f32, p.y));
                }
                shape.face([at, at + 1, at + 2, at + 3]);
            }
        }
    }
}

fn n_out(n: &Node, side: f32) -> Vec3 {
    (n.right().as_vec3() * side + Vec3::Y * 0.4).normalize()
}

/// Steel that holds what stands on its edge or on its head: hoops around a corkscrew, legs behind a wall and a bowl.
fn frames(road: &mut Road, track: &Track) {
    let nodes = &track.nodes;
    let foot = |p: Vec3| p.with_y(track.ground.high(p.x as f64, p.z as f64) as f32 - 2.0);
    let red = on(coral(), Skin::Painted);
    let blocks = nodes.last().map_or(0, |n| n.block);
    for block in 0..=blocks {
        let Some(from) = nodes.iter().position(|n| n.block == block) else { continue };
        let part: Vec<&Node> = nodes[from..].iter().take_while(|n| n.block == block).collect();
        let lowest = part.iter().map(|n| n.up.y).fold(1.0, f64::min);
        if part[0].skin == Surface::Deck && lowest < -0.5 {
            // The road winds around a straight line that lies this far over its floor.
            let (first, last) = (part[0].pos, part[part.len() - 1].pos);
            let middle = part[part.len() / 2];
            let high = (middle.pos.y - first.y) / 2.0;
            let axis = |t: f32| first.as_vec3().lerp(last.as_vec3(), t) + Vec3::Y * high as f32;
            let along = (last - first).as_vec3().normalize();
            let side = along.cross(Vec3::Y).normalize();
            let hoops = (part.len() as f32 / 15.0).round() as usize;
            // Around the corners of the road where it is widest.
            let half = part.iter().map(|n| n.half).fold(0.0, f64::max);
            let radius = high.hypot(half) as f32 + 0.3;
            for k in 0..=hoops {
                let c = axis((k as f32 + 0.0) / hoops as f32);
                let spot = |a: f32, r: f32| c + side * a.sin() * r - Vec3::Y * a.cos() * r;
                let count = 28;
                for i in 0..count {
                    let turn = |i: usize| i as f32 / count as f32 * std::f32::consts::TAU;
                    // Open at the bottom, where the road comes in and goes out.
                    if (k == 0 || k == hoops) && (i < 5 || i >= count - 5) {
                        continue;
                    }
                    road.solid.tube(spot(turn(i), radius), spot(turn(i + 1), radius), 0.30, if k % 2 == 0 { red } else { steel() });
                    road.lamps.tube(spot(turn(i), radius - 0.34), spot(turn(i + 1), radius - 0.34), 0.05, LinearRgba::WHITE);
                }
                for s in [-1.0, 1.0] {
                    let hip = spot(s * 1.35, radius);
                    road.solid.tube(foot(hip + side * s * 3.5), hip, 0.34, steel());
                }
                if k > 0 {
                    let was = axis((k as f32 - 1.0) / hoops as f32) - c;
                    for a in [0.8f32, 2.3, 3.98, 5.48] {
                        road.solid.tube(spot(a, radius) + was, spot(a, radius), 0.12, steel());
                    }
                }
            }
            continue;
        }
        for (i, n) in part.iter().enumerate().filter(|(i, _)| i % 9 == 4) {
            let wall = n.skin == Surface::Deck && n.up.y < 0.72;
            if wall {
                let side = if n.right().y > 0.0 { 1.0 } else { -1.0 };
                let back = -n.up.as_vec3().with_y(0.0).normalize_or(Vec3::X);
                let rib = n.half as f32 * 0.82;
                for (x, out) in [(side * rib, 9.0), (side * 1.0, 5.0)] {
                    let top = at(n, x, -1.0);
                    road.solid.tube(foot(top + back * out), top, 0.30, if i % 2 == 0 { red } else { steel() });
                }
                road.solid.tube(at(n, side * rib, -0.95), at(n, side * -rib, -1.3), 0.26, steel());
            }
            for side in 0..2 {
                if n.dish[side] < 0.7 {
                    continue;
                }
                let s = side as f64 * 2.0 - 1.0;
                let on_shell = |k: f64, low: f64| n.at(s * (n.half + (n.edge(side) - n.half) * k), low).as_vec3();
                for k in 0..5 {
                    road.solid.tube(on_shell(k as f64 / 5.0, -0.75), on_shell((k + 1) as f64 / 5.0, -0.75), 0.17, steel());
                }
                let top = on_shell(0.96, -0.8);
                road.solid.tube(foot(top + n.right().as_vec3() * s as f32 * 2.5), top, 0.22, steel());
                road.solid.tube(foot(top + n.right().as_vec3() * s as f32 * 2.5), on_shell(0.5, -0.8), 0.14, steel());
            }
        }
    }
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

/// The walls under a road that rises off the land, and the rails that lead onto a bridge.
fn edges(shape: &mut Shape, track: &Track) {
    for face in &track.edges.faces {
        let color = match face.kind {
            Kind::Front => concrete(),
            Kind::Rail => on(if (face.node / 4) % 2 == 0 { coral() } else { cream() }, Skin::Painted),
            Kind::Bank | Kind::Grass => continue,
        };
        shape.quad(face.p.map(|p| p.as_vec3()), color);
    }
}

fn bridge(road: &mut Road, track: &Track) {
    let nodes = &track.nodes;
    let mut length = 10.0;
    let stretch = stretch(track);
    let ring = track.laps > 0;
    for (i, pair) in nodes.windows(2).enumerate() {
        let (a, b) = (&pair[0], &pair[1]);
        // The nodes that end the piece before this one and the piece after it. A circuit has them at its seam too.
        let before = if i > 0 { Some(a) } else { nodes.last().filter(|_| ring) };
        let after = nodes.get(i + 2).or(nodes.get(1).filter(|_| ring));
        length += a.pos.distance(b.pos) as f32 * stretch;
        if !b.road {
            continue;
        }
        let (ha, hb) = (a.half as f32, b.half as f32);
        let shape = &mut road.solid;
        // Half of a box beam with wide shoulders, from the edge of the road to its middle.
        let side_line = |s: f32| {
            let x = |out: f32, share: f32, y: f32| (s * (ha * share + out), s * (hb * share + out), y, 0.0);
            let k = (s > 0.0) as usize;
            if a.dish[k] + b.dish[k] > 0.0 {
                // The shell of a bowl, from its lip down to the floor.
                let (ea, eb) = (a.edge(k) as f32 - ha, b.edge(k) as f32 - hb);
                let shell = |share: f32, y: f32| (s * (ha + ea * share), s * (hb + eb * share), y, 0.0);
                return vec![shell(1.0, 0.0), shell(1.0, -0.42), shell(0.75, -0.45), shell(0.5, -0.45), shell(0.25, -0.5), shell(0.0, -0.62), x(0.0, 0.72, -0.86), x(0.0, 0.42, -1.75), x(0.0, 0.0, -1.85)];
            }
            vec![
                x(0.0, 1.0, 0.0),
                x(0.16, 1.0, -0.05),
                x(0.16, 1.0, -0.62),
                x(0.0, 0.72, -0.86),
                x(0.0, 0.42, -1.75),
                x(0.0, 0.0, -1.85),
            ]
        };
        let edge = |n: &Node, side: f32| n.edge((side > 0.0) as usize) as f32;
        let (left, right) = (side_line(-1.0), side_line(1.0));
        // Banks of earth close a road that lies on the land.
        let closed = track.edges.closed.get(i + 1) == Some(&true) && b.dish == [0.0; 2];
        if !closed {
            let turned: Vec<_> = left.iter().rev().copied().collect();
            skirt(shape, (a, b), &turned, length, |_| concrete());
            skirt(shape, (a, b), &right, length, |_| concrete());
        }
        let ends = after.is_none_or(|n| !n.road);
        if !closed && (before.is_none_or(|n| !n.road) || ends) {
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
            let (ha, hb) = (edge(a, side), edge(b, side));
            let x = |out: f32, y: f32| (side * (ha + out), side * (hb + out), y, 0.0);
            let glow = |lamps: &mut Shape, low: f32, high: f32, out: f32| {
                let p = [at(a, side * (ha + out), low), at(b, side * (hb + out), low), at(b, side * (hb + out), high), at(a, side * (ha + out), high)];
                lamps.quad(if side < 0.0 { [p[1], p[0], p[3], p[2]] } else { p }, LinearRgba::WHITE);
            };
            if !b.walls[s] {
                if !closed {
                    glow(&mut road.lamps, -0.26, -0.14, 0.17);
                }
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
                x(WALL - 0.07, h + 0.22),
                x(WALL, h + 0.14),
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
            let had = before.is_some_and(|n| n.road && n.walls[s]);
            let has = after.is_some_and(|n| n.road && n.walls[s]);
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
        let foot = Vec3::new(top.x, track.ground.high(top.x as f64, top.z as f64) as f32 - 2.6, top.z);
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
            // The land carries the rest.
            let high = n.pos.y - track.ground.high(n.pos.x, n.pos.z) > 2.6;
            n.road && n.up.y > 0.72 && n.fly.is_none() && free && high
        })
        .collect()
}

/// Where the boards on the outside of tight corners stand, with their front to +z, and which way they point.
pub fn boards(track: &Track) -> Vec<(Transform, f32)> {
    let mut found = Vec::new();
    let mut since = 0.0;
    for (i, pair) in track.nodes.windows(2).enumerate() {
        since += pair[0].pos.distance(pair[1].pos) as f32;
        let n = &pair[1];
        let turn = bend(track, i);
        let outside = if turn > 0.0 { 0 } else { 1 };
        if turn.abs() < 0.013 || curls(n) || n.skin == Surface::Deck || !n.road || n.up.y < 0.9 || since < 7.5 {
            continue;
        }
        let side = if outside == 0 { -1.0 } else { 1.0 };
        // Without a wall they stand on the land behind the dirt.
        let post = n.pos + n.right() * side as f64 * (n.half + 12.5);
        let high = track.ground.high(post.x, post.z);
        if !n.walls[outside] && ((high - n.pos.y).abs() > 1.6 || track.ground.away(post.x, post.z) < 12.0) {
            continue;
        }
        since = 0.0;
        let (right, up) = (n.right().as_vec3(), n.up.as_vec3());
        // Turned halfway between the road and the cars that come.
        let face = (-right * side * 0.75 - n.fwd.as_vec3()).normalize();
        let middle = if n.walls[outside] {
            at(n, side * (n.half as f32 + WALL * 0.5), WALL_HEIGHT as f32 + 0.95)
        } else {
            post.with_y(high + 1.0).as_vec3()
        };
        let wide = up.cross(face).normalize();
        let place = Transform::from_matrix(Mat4::from_cols(wide.extend(0.0), up.extend(0.0), face.extend(0.0), middle.extend(1.0)));
        found.push((place, if turn > 0.0 { 1.0 } else { -1.0 }));
    }
    found
}

/// Boards with arrows on the outside of tight corners.
fn signs(road: &mut Road, track: &Track) {
    for (place, way) in boards(track) {
        let (middle, wide, up, face) = (place.translation, place.rotation * Vec3::X, place.rotation * Vec3::Y, place.rotation * Vec3::Z);
        road.solid.cuboid(place, Vec3::new(2.9, 1.25, 0.10), dark());
        for x in [-1.0, 1.0] {
            let foot = middle + wide * x * 0.9 - face * 0.10;
            road.solid.tube(foot - up * 1.05, foot + up * 0.5, 0.05, steel());
        }
        // Seen from the front, right on the board is +x.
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
    let covers = covers(track);
    let mut last: Option<Vec3> = None;
    let mut side = 1.0;
    for i in (16..nodes.len() - 8).step_by(4) {
        let n = &nodes[i];
        let p = n.pos.as_vec3();
        let straight = bend(track, i).abs() < 0.003 && n.up.y > 0.985 && n.half > NARROW && !curls(n) && n.water.is_none() && n.skin != Surface::Deck;
        let whole = nodes[i.saturating_sub(12)..(i + 12).min(nodes.len())].iter().all(|n| n.road && n.fly.is_none());
        let gate = track.gates.iter().chain([&track.start]).any(|g| g.pos.as_vec3().distance(p) < 17.0);
        let covered = covers.iter().any(|(from, to)| (from - 14..to + 14).contains(&i));
        // The first lamp of the ring is near.
        if track.laps > 0 && i + 34 > nodes.len() {
            break;
        }
        if !straight || !whole || gate || covered || last.is_some_and(|l| l.distance(p) < 44.0) {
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
        road.heads.push(head);
        let turn = Transform::from_translation(head).looking_to(n.fwd.as_vec3(), Vec3::Y);
        road.solid.cuboid(turn, Vec3::new(1.15, 0.10, 0.34), dark());
        road.lamps.cuboid(turn * Transform::from_xyz(0.0, -0.06, 0.0), Vec3::new(1.0, 0.03, 0.24), LinearRgba::WHITE);
    }
}

/// Letters as rows of five dots, top row first.
pub fn glyph(c: char) -> [u8; 7] {
    match c {
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [31, 2, 4, 2, 1, 17, 14],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'L' => [16, 16, 16, 16, 16, 16, 31],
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

    let columns = words.len() * 6 - 1;
    // Large enough to read a second before you are there, but never wider than the road.
    let dot = (2.0 * half - 3.0).min(columns as f32 * 0.24) / columns as f32;
    let wide = columns as f32 * dot;
    solid.cuboid(turn * Transform::from_xyz(0.0, top - 0.75, deep + 0.16), Vec3::new(wide + 1.5, 7.0 * dot + 0.65, 0.16), dark());
    for (i, c) in words.chars().enumerate() {
        for (row, bits) in glyph(c).into_iter().enumerate() {
            for col in 0..5 {
                if bits >> (4 - col) & 1 == 1 {
                    let left = ((i * 6 + col) as f32 - columns as f32 / 2.0) * dot;
                    let low = top - 0.75 + (3.5 - row as f32 - 1.0) * dot;
                    // A dim plate closes the gaps between the dots, or far letters lose their thin strokes.
                    let (r, z) = (dot * 1.02, deep + 0.245);
                    board.quad([p(left, low, z), p(left + r, low, z), p(left + r, low + r, z), p(left, low + r, z)], LinearRgba::rgb(0.42, 0.42, 0.42));
                    let (r, z) = (dot * 0.84, deep + 0.27);
                    board.quad([p(left, low, z), p(left + r, low, z), p(left + r, low + r, z), p(left, low + r, z)], LinearRgba::WHITE);
                }
            }
        }
    }
}

/// Two lamps under a gantry that light the line at night.
fn flood(road: &mut Road, gate: &Spot) {
    let turn = Transform::from_translation(gate.pos.as_vec3()).looking_to(gate.fwd.as_vec3(), gate.up.as_vec3());
    for side in [-1.0, 1.0] {
        let at = turn * Transform::from_xyz(side * gate.half as f32 * 0.66, 7.22, 0.75);
        road.solid.cuboid(at, Vec3::new(1.3, 0.16, 0.40), dark());
        road.lamps.cuboid(at * Transform::from_xyz(0.0, -0.10, 0.0), Vec3::new(1.15, 0.04, 0.30), LinearRgba::WHITE);
        road.heads.push(at.translation - Vec3::Y * 0.1);
    }
}

/// Black and white boards on both sides of the words over the line of a circuit, for both ways to look.
fn chequers(solid: &mut Shape, gate: &Spot) {
    let turn = Transform::from_translation(gate.pos.as_vec3()).looking_to(gate.fwd.as_vec3(), gate.up.as_vec3());
    let half = gate.half as f32 + 0.6;
    let (inner, size) = (5.1, 0.46);
    let columns = ((half - inner) / size) as usize;
    let white = on(cream(), Skin::Painted);
    for side in [-1.0f32, 1.0] {
        for c in 0..columns {
            for row in 0..3 {
                let at = turn * Transform::from_xyz(side * (inner + (c as f32 + 0.5) * size), 7.85 + (row as f32 - 1.0) * size, 0.0);
                solid.cuboid(at, Vec3::new(size, size, 1.42), if (row + c) % 2 == 0 { white } else { dark() });
            }
        }
    }
}
