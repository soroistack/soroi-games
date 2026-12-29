//! The ground as a mesh: fine near the road, coarser the further away it is.

use bevy::prelude::*;
use tenths_sim::edge;
use tenths_sim::ground::{Kind, Land};
use tenths_sim::track::Track;

use crate::noise::{rows, smoothstep};
use crate::river::Rivers;
use crate::shape::{Shape, Skin};

/// Squares on each side of a piece.
const PARTS: usize = 16;
/// The whole land is a square this wide, cut into squares of `LARGEST` and those into halves down to `FINEST`.
const WIDE: f32 = 3840.0;
const LARGEST: f32 = 1280.0;
/// Its cells are those of the sim, 2.5 m wide.
const FINEST: f32 = 40.0;
/// How far from the road the land is marked for the wheels beside it. The same number is in soil.wesl.txt.
const DIRT: f32 = 14.0;

struct Piece {
    corner: Vec2,
    size: f32,
    /// Heights with one more row on every side, for the slopes at the edges.
    high: Vec<f32>,
    worn: Vec<f32>,
    /// How much lies under the trees, or how wet it is, below zero.
    cover: Vec<f32>,
}

/// Where leaves and needles lie: around every tree, in small squares.
struct Litter {
    corner: Vec2,
    columns: usize,
    cells: Vec<f32>,
}

impl Litter {
    const CELL: f32 = 2.5;

    fn new(track: &Track) -> Litter {
        let ground = &track.ground;
        let (corner, size) = (ground.area().0.as_vec2(), ground.area().1.as_vec2());
        if matches!(ground.land, Land::Canyon | Land::Gorge | Land::City | Land::Metro | Land::Port | Land::Volcano) {
            return Litter { corner, columns: 0, cells: Vec::new() };
        }
        let (columns, lines) = ((size.x / Self::CELL) as usize + 1, (size.y / Self::CELL) as usize + 1);
        let mut cells = vec![0.0f32; columns * lines];
        for t in ground.things.iter().filter(|t| t.kind == Kind::Tree) {
            let p = (Vec2::new(t.foot.x as f32, t.foot.z as f32) - corner) / Self::CELL;
            for (dx, dz) in (-2..=2).flat_map(|x| (-2..=2).map(move |z| (x, z))) {
                let (x, z) = (p.x.round() as i32 + dx, p.y.round() as i32 + dz);
                if x < 0 || z < 0 || x >= columns as i32 || z >= lines as i32 {
                    continue;
                }
                let cell = &mut cells[z as usize * columns + x as usize];
                *cell = cell.max(1.0 - smoothstep(0.6, 2.1, Vec2::new(x as f32, z as f32).distance(p)));
            }
        }
        Litter { corner, columns, cells }
    }

    fn at(&self, p: Vec2) -> f32 {
        let q = ((p - self.corner) / Self::CELL).round();
        if q.x < 0.0 || q.y < 0.0 || q.x >= self.columns as f32 {
            return 0.0;
        }
        self.cells.get(q.y as usize * self.columns + q.x as usize).copied().unwrap_or(0.0)
    }
}

/// The squares the land is drawn in. Far from the road they are coarse, so the land you see is not quite the land of the
/// sim there.
pub struct Net<'a> {
    track: &'a Track,
    rivers: &'a Rivers,
    corner: Vec2,
    /// Corner and size of each square.
    squares: Vec<(Vec2, f32)>,
    /// Which square lies over each cell of the finest size.
    cells: Vec<u32>,
}

impl<'a> Net<'a> {
    const SIDE: usize = (WIDE / FINEST) as usize;

    pub fn new(track: &'a Track, rivers: &'a Rivers) -> Net<'a> {
        let ground = &track.ground;
        // The land is fine along the road and along the water.
        let road: Vec<Vec2> = track.nodes.iter().step_by(8).map(|n| Vec2::new(n.pos.x as f32, n.pos.z as f32)).chain(rivers.line()).collect();
        let (lo, size) = ground.area();
        let middle = (lo + size / 2.0).as_vec2();
        // On the net of the sim, so the mesh is where the wheels are. Only the beds of the streams are lower.
        let from = lo.as_vec2();
        let corner = from + ((middle - WIDE / 2.0 - from) / FINEST).round() * FINEST;
        let mut squares = Vec::new();
        let count = (WIDE / LARGEST) as usize;
        for i in 0..count * count {
            cut(corner + Vec2::new((i % count) as f32, (i / count) as f32) * LARGEST, LARGEST, &road, &mut squares);
        }
        let mut cells = vec![0u32; Self::SIDE * Self::SIDE];
        for (k, (at, size)) in squares.iter().enumerate() {
            let from = ((*at - corner) / FINEST).round();
            let (x, z, count) = (from.x as usize, from.y as usize, (size / FINEST).round() as usize);
            for i in 0..count * count {
                cells[(z + i / count) * Self::SIDE + x + i % count] = k as u32;
            }
        }
        Net { track, rivers, corner, squares, cells }
    }

    /// The land without the squares it is drawn in.
    fn true_high(&self, p: Vec2) -> f32 {
        self.track.ground.high(p.x as f64, p.y as f64) as f32 - self.rivers.bed(p.x, p.y)
    }

    /// How high the drawn land is.
    pub fn high(&self, p: Vec2) -> f32 {
        let q = (p - self.corner) / FINEST;
        if q.min_element() < 0.0 || q.max_element() >= Self::SIDE as f32 {
            return self.true_high(p);
        }
        let (corner, size) = self.squares[self.cells[q.y as usize * Self::SIDE + q.x as usize] as usize];
        let cell = size / PARTS as f32;
        let q = (p - corner) / cell;
        let (at, t) = (q.floor(), q - q.floor());
        let high = |x: f32, z: f32| self.true_high(corner + (at + Vec2::new(x, z)) * cell);
        let (a, b) = (high(1.0, 0.0), high(0.0, 1.0));
        // Each cell is two faces that meet between these two corners.
        if t.x + t.y < 1.0 {
            let c = high(0.0, 0.0);
            c + (a - c) * t.x + (b - c) * t.y
        } else {
            let c = high(1.0, 1.0);
            c + (b - c) * (1.0 - t.x) + (a - c) * (1.0 - t.y)
        }
    }
}

fn cut(corner: Vec2, size: f32, road: &[Vec2], out: &mut Vec<(Vec2, f32)>) {
    let middle = corner + size / 2.0;
    let far = road.iter().map(|p| ((*p - middle).abs() - size / 2.0).max(Vec2::ZERO).length_squared()).fold(f32::MAX, f32::min).sqrt();
    if size > FINEST && far < (size - FINEST) * 0.9 + 6.0 {
        for i in 0..4 {
            cut(corner + Vec2::new((i % 2) as f32, (i / 2) as f32) * size / 2.0, size / 2.0, road, out);
        }
    } else {
        out.push((corner, size));
    }
}

pub fn build(net: &Net) -> Shape {
    let (ground, rivers) = (&net.track.ground, net.rivers);
    let litter = Litter::new(net.track);
    let new = |&(corner, size): &(Vec2, f32)| Piece { corner, size, high: Vec::new(), worn: Vec::new(), cover: Vec::new() };
    let mut pieces: Vec<Piece> = net.squares.iter().map(new).collect();
    let columns = PARTS + 3;
    rows(&mut pieces, 1, |_, piece| {
        let piece = &mut piece[0];
        let cell = piece.size / PARTS as f32;
        for i in 0..columns * columns {
            let p = piece.corner + Vec2::new((i % columns) as f32 - 1.0, (i / columns) as f32 - 1.0) * cell;
            piece.high.push(net.true_high(p));
            let wet = rivers.wet(p.x, p.y);
            piece.cover.push(if wet > 0.0 { -wet } else { litter.at(p) });
            let (x, z) = (p.x as f64, p.y as f64);
            // Under zero is short grass.
            piece.worn.push(if ground.short(x, z) { -1.0 } else { (1.0 - ground.away(x, z) as f32 / DIRT).clamp(0.0, 1.0) });
        }
    });

    let mut shape = Shape::default();
    for piece in &pieces {
        if piece.high.iter().all(|h| *h < -4.0) {
            continue;
        }
        let cell = piece.size / PARTS as f32;
        // The outer rows hang down like a curtain, so no gap shows where fine and coarse pieces meet.
        let points: Vec<_> = (0..columns * columns)
            .map(|i| {
                // From right to left, so the faces look up.
                let (x, z) = (columns - 1 - i % columns, i / columns);
                let (inx, inz) = (x.clamp(1, columns - 2), z.clamp(1, columns - 2));
                let at = |x: usize, z: usize| piece.high[z * columns + x];
                let k = inz * columns + inx;
                let n = Vec3::new(at(inx - 1, inz) - at(inx + 1, inz), 2.0 * cell, at(inx, inz - 1) - at(inx, inz + 1)).normalize();
                let p = piece.corner + Vec2::new(inx as f32 - 1.0, inz as f32 - 1.0) * cell;
                let hang = if (inx, inz) == (x, z) { 0.0 } else { cell * 0.7 };
                let color = LinearRgba::new(piece.worn[k], 0.0, piece.cover[k], Skin::Land as i32 as f32 / 10.0);
                (Vec3::new(p.x, piece.high[k] - hang, p.y), n, color, Vec2::ZERO)
            })
            .collect();
        shape.net(&points, columns, |i| {
            let at = |i: usize| points[i].0.y;
            at(i).max(at(i + 1)).max(at(i + columns)).max(at(i + columns + 1)) > -4.0
        });
    }
    // The banks beside the road are the same earth.
    for face in net.track.edges.faces.iter().filter(|f| matches!(f.kind, edge::Kind::Bank | edge::Kind::Grass)) {
        let first = shape.count();
        for (p, n) in face.p.into_iter().zip(face.n) {
            let worn = if face.kind == edge::Kind::Grass { -1.0 } else { (1.0 - ground.away(p.x, p.z) as f32 / DIRT).clamp(0.05, 1.0) };
            shape.vertex(p.as_vec3(), n.as_vec3(), LinearRgba::new(worn, 0.0, 0.0, Skin::Land as i32 as f32 / 10.0), Vec2::ZERO);
        }
        shape.face([first, first + 1, first + 2, first + 3]);
    }
    shape
}
