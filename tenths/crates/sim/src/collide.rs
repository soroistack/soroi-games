//! The triangles of a track in a flat grid of cells, so a car only looks at the few around it.

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use crate::edge::{Edges, Kind};
use crate::track::{DISH, Node, Surface, THICKNESS, WALL_HEIGHT};
use crate::yards;

const CELL: f64 = 6.0;
/// A field is cut into strips this wide, or its long thin triangles would lie in too many cells.
const FIELD_STRIP: f64 = 8.0;
pub const WALL_THICKNESS: f64 = 0.35;
/// The hump between two lanes from left to right: the way out from the middle, and how high.
pub const HUMP: [(f64, f64); 6] = [(-1.0, 0.0), (-0.65, 0.22), (-0.3, 0.42), (0.3, 0.42), (0.65, 0.22), (1.0, 0.0)];

#[derive(Clone, Serialize, Deserialize)]
pub struct Tri {
    pub p: [DVec3; 3],
    pub n: DVec3,
    /// Per corner on the road surface: blended over the triangle, the small facets drive like a smooth curve.
    corner_n: [DVec3; 3],
    lo: DVec3,
    hi: DVec3,
    pub road: bool,
    skin: Surface,
    /// Loose earth beside the road.
    soft: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Collider {
    pub tris: Vec<Tri>,
    cells: Vec<Vec<u32>>,
    lo: DVec2,
    size: (usize, usize),
}

pub struct Hit {
    pub dist: f64,
    pub n: DVec3,
    pub skin: Surface,
    /// The land beside the road.
    pub soft: bool,
}

impl Collider {
    pub fn new(nodes: &[Node], edges: &Edges) -> Collider {
        let mut tris = Vec::new();
        for (i, pair) in nodes.windows(2).enumerate() {
            if pair[1].road {
                segment(&mut tris, &pair[0], &pair[1], edges.closed.get(i + 1) == Some(&true));
                for k in 0..2 {
                    let wall = |n: Option<&Node>| n.is_some_and(|n| n.road && n.walls[k]);
                    if wall(Some(&pair[1])) && !(i > 0 && wall(Some(&pair[0]))) {
                        cap(&mut tris, &pair[0], k, -1.0);
                    }
                    if wall(Some(&pair[1])) && !wall(nodes.get(i + 2)) {
                        cap(&mut tris, &pair[1], k, 1.0);
                    }
                }
            }
        }
        for f in &edges.faces {
            let from = tris.len();
            let (n, skin) = match f.kind {
                Kind::Bank => (Some(f.n), Surface::Road),
                Kind::Grass => (Some(f.n), Surface::Grass),
                Kind::Front | Kind::Rail => (None, Surface::Road),
            };
            quad(&mut tris, f.p, n, skin);
            for t in &mut tris[from..] {
                t.road = false;
                t.soft = f.kind == Kind::Bank;
            }
        }
        let (mut lo, mut hi) = (DVec2::MAX, DVec2::MIN);
        for t in &tris {
            lo = lo.min(DVec2::new(t.lo.x, t.lo.z));
            hi = hi.max(DVec2::new(t.hi.x, t.hi.z));
        }
        let size = (
            ((hi.x - lo.x) / CELL) as usize + 1,
            ((hi.y - lo.y) / CELL) as usize + 1,
        );
        let mut grid = Collider {
            tris,
            cells: vec![Vec::new(); size.0 * size.1],
            lo,
            size,
        };
        for i in 0..grid.tris.len() {
            let (from, to) = (grid.tris[i].lo, grid.tris[i].hi);
            if let Some((x0, x1, z0, z1)) = grid.range(from, to) {
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        grid.cells[z * size.0 + x].push(i as u32);
                    }
                }
            }
        }
        grid
    }

    fn range(&self, lo: DVec3, hi: DVec3) -> Option<(usize, usize, usize, usize)> {
        let cell = |v: f64, from: f64| ((v - from) / CELL).floor();
        let (x0, x1) = (cell(lo.x, self.lo.x), cell(hi.x, self.lo.x));
        let (z0, z1) = (cell(lo.z, self.lo.y), cell(hi.z, self.lo.y));
        if x1 < 0.0 || z1 < 0.0 || x0 >= self.size.0 as f64 || z0 >= self.size.1 as f64 {
            return None;
        }
        Some((
            x0.max(0.0) as usize,
            (x1 as usize).min(self.size.0 - 1),
            z0.max(0.0) as usize,
            (z1 as usize).min(self.size.1 - 1),
        ))
    }

    /// The triangles whose boxes touch this box. One can be in the list twice.
    pub fn near(&self, lo: DVec3, hi: DVec3) -> Vec<&Tri> {
        let mut found = Vec::with_capacity(64);
        if let Some((x0, x1, z0, z1)) = self.range(lo, hi) {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    for &i in &self.cells[z * self.size.0 + x] {
                        let t = &self.tris[i as usize];
                        if t.lo.cmple(hi).all() && t.hi.cmpge(lo).all() {
                            found.push(t);
                        }
                    }
                }
            }
        }
        found
    }
}

/// The nearest front face along the ray.
pub fn ray(tris: &[&Tri], from: DVec3, dir: DVec3, len: f64) -> Option<Hit> {
    let mut best: Option<Hit> = None;
    for t in tris {
        if t.n.dot(dir) >= 0.0 {
            continue;
        }
        let (e1, e2) = (t.p[1] - t.p[0], t.p[2] - t.p[0]);
        let h = dir.cross(e2);
        let det = e1.dot(h);
        if det.abs() < 1e-12 {
            continue;
        }
        let s = from - t.p[0];
        let u = s.dot(h) / det;
        let q = s.cross(e1);
        let v = dir.dot(q) / det;
        // A hair of overlap, so a ray cannot slip between two triangles.
        if u < -1e-6 || v < -1e-6 || u + v > 1.0 + 1e-6 {
            continue;
        }
        let dist = e2.dot(q) / det;
        if dist < 0.0 || dist > best.as_ref().map_or(len, |b| b.dist) {
            continue;
        }
        let n = (t.corner_n[0] * (1.0 - u - v) + t.corner_n[1] * u + t.corner_n[2] * v).normalize();
        best = Some(Hit { dist, n, skin: t.skin, soft: t.soft });
    }
    best
}

/// The deepest triangle inside a ball: how deep, and which way is out.
pub fn ball(tris: &[&Tri], at: DVec3, r: f64) -> Option<Hit> {
    let mut best: Option<Hit> = None;
    for t in tris {
        let side = (at - t.p[0]).dot(t.n);
        if side < 0.0 || side > r {
            continue;
        }
        let away = at - closest(t, at);
        let d = away.length();
        if d < r && best.as_ref().is_none_or(|b| r - d > b.dist) {
            best = Some(Hit {
                dist: r - d,
                n: if d > 1e-9 { away / d } else { t.n },
                skin: t.skin,
                soft: t.soft,
            });
        }
    }
    best
}

fn closest(t: &Tri, p: DVec3) -> DVec3 {
    let [a, b, c] = t.p;
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let k = 1.0 / (va + vb + vc);
    a + ab * (vb * k) + ac * (vc * k)
}

/// The end of a wall. Without it a corner of the car gets caught inside.
fn cap(tris: &mut Vec<Tri>, n: &Node, k: usize, way: f64) {
    let side = k as f64 * 2.0 - 1.0;
    let (inner, outer) = (side * n.edge(k), side * (n.edge(k) + WALL_THICKNESS));
    let p = [n.at(inner, 0.0), n.at(outer, 0.0), n.at(outer, WALL_HEIGHT), n.at(inner, WALL_HEIGHT)];
    let looks = (p[1] - p[0]).cross(p[2] - p[0]).dot(n.fwd * way);
    quad(tris, if looks < 0.0 { [p[3], p[2], p[1], p[0]] } else { p }, None, Surface::Road);
}

fn quad(tris: &mut Vec<Tri>, p: [DVec3; 4], n: Option<[DVec3; 4]>, skin: Surface) {
    for [i, j, k] in [[0, 1, 2], [0, 2, 3]] {
        let corners = [p[i], p[j], p[k]];
        let cross = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
        if cross.length_squared() < 1e-12 {
            continue;
        }
        let flat = cross.normalize();
        tris.push(Tri {
            p: corners,
            n: flat,
            corner_n: n.map_or([flat; 3], |n| [n[i], n[j], n[k]]),
            lo: corners[0].min(corners[1]).min(corners[2]),
            hi: corners[0].max(corners[1]).max(corners[2]),
            road: n.is_some(),
            skin,
            soft: false,
        });
    }
}

/// The road between two nodes: the top, the underside and the walls. Corners go counter-clockwise seen from the
/// free side. A road that is closed below has no underside.
fn segment(tris: &mut Vec<Tri>, a: &Node, b: &Node, closed: bool) {
    let at = |n: &Node, side: f64, high: f64| n.at(side, high);
    let skin = b.skin;
    if a.yard.is_some() || b.yard.is_some() {
        for s in yards::strips(a, b, FIELD_STRIP) {
            let corners = [at(a, s.a.0, 0.0), at(a, s.a.1, 0.0), at(b, s.b.1, 0.0), at(b, s.b.0, 0.0)];
            quad(tris, corners, Some([a.up, a.up, b.up, b.up]), s.skin);
        }
        if !closed {
            quad(tris, [at(a, a.half, -THICKNESS), at(a, -a.half, -THICKNESS), at(b, -b.half, -THICKNESS), at(b, b.half, -THICKNESS)], None, skin);
        }
        return;
    }
    // Twisted road needs strips, or its two triangles make a ridge.
    let strips = if a.up.dot(b.up) > 0.999_999 { 1 } else { 4 };
    let mut strip = |a_from: f64, a_to: f64, b_from: f64, b_to: f64, skin: Surface| {
        let corners = [at(a, a_from, 0.0), at(a, a_to, 0.0), at(b, b_to, 0.0), at(b, b_from, 0.0)];
        quad(tris, corners, Some([a.up, a.up, b.up, b.up]), skin);
    };
    // The road lies between the kerbs.
    let inner = |n: &Node, t: f64| t * n.half - if t < 0.0 { t * n.kerb[0] } else { t * n.kerb[1] };
    for i in 0..strips {
        let l = -1.0 + 2.0 * i as f64 / strips as f64;
        let r = -1.0 + 2.0 * (i + 1) as f64 / strips as f64;
        strip(inner(a, l), inner(a, r), inner(b, l), inner(b, r), skin);
    }
    if a.kerb[0] + b.kerb[0] > 0.0 {
        strip(-a.half, inner(a, -1.0), -b.half, inner(b, -1.0), Surface::Kerb);
    }
    if a.kerb[1] + b.kerb[1] > 0.0 {
        strip(inner(a, 1.0), a.half, inner(b, 1.0), b.half, Surface::Kerb);
    }
    for (k, side) in [-1.0, 1.0].into_iter().enumerate() {
        if a.dish[k] == 0.0 && b.dish[k] == 0.0 {
            continue;
        }
        let parts = 7;
        for i in 0..parts {
            let along = |n: &Node, i: usize| side * (n.half + n.dish[k] * DISH * i as f64 / parts as f64);
            let (mut near, mut far) = ((along(a, i), along(b, i)), (along(a, i + 1), along(b, i + 1)));
            if side < 0.0 {
                std::mem::swap(&mut near, &mut far);
            }
            let line = [(a, near.0), (a, far.0), (b, far.1), (b, near.1)];
            quad(tris, line.map(|(n, s)| at(n, s, 0.0)), Some(line.map(|(n, s)| n.frame(s).0)), skin);
            if !closed {
                let [p, q, r, s] = line.map(|(n, s)| at(n, s, -THICKNESS));
                quad(tris, [q, p, s, r], None, skin);
            }
        }
    }
    let d = -THICKNESS;
    if !closed {
        quad(tris, [at(a, a.half, d), at(a, -a.half, d), at(b, -b.half, d), at(b, b.half, d)], None, skin);
    }
    if a.split > 0.0 || b.split > 0.0 {
        // A long low hump that parts the lanes and that a car can cross.
        for i in 0..HUMP.len() - 1 {
            let line = |n: &Node, i: usize| at(n, HUMP[i].0 * n.split * 2.0, HUMP[i].1 * n.split.min(1.0));
            quad(tris, [line(a, i), line(a, i + 1), line(b, i + 1), line(b, i)], None, skin);
        }
    }
    for (k, (wall, side)) in b.walls.into_iter().zip([-1.0, 1.0]).enumerate() {
        let (h, inner_a, inner_b) = (
            if wall { WALL_HEIGHT } else { 0.0 },
            side * a.edge(k),
            side * b.edge(k),
        );
        let (outer_a, outer_b) = (
            inner_a + side * WALL_THICKNESS,
            inner_b + side * WALL_THICKNESS,
        );
        let mut face = |p: [DVec3; 4]| {
            quad(
                tris,
                if side < 0.0 {
                    p
                } else {
                    [p[3], p[2], p[1], p[0]]
                },
                None,
                skin,
            )
        };
        if wall {
            // It leans in, so a car that gets on top of it slides back onto the road.
            let top = h + 0.25;
            face([
                at(a, inner_a, 0.0),
                at(b, inner_b, 0.0),
                at(b, inner_b, h),
                at(a, inner_a, h),
            ]);
            face([
                at(a, inner_a, h),
                at(b, inner_b, h),
                at(b, outer_b, top),
                at(a, outer_a, top),
            ]);
            face([
                at(a, outer_a, top),
                at(b, outer_b, top),
                at(b, outer_b, d),
                at(a, outer_a, d),
            ]);
        } else if !closed {
            face([
                at(a, inner_a, 0.0),
                at(b, inner_b, 0.0),
                at(b, inner_b, d),
                at(a, inner_a, d),
            ]);
        }
    }
}
