//! The triangles of a track in a flat grid of cells, so a car only looks at the few around it.

use glam::{DVec2, DVec3};

use crate::track::{Node, THICKNESS, WALL_HEIGHT};

const CELL: f64 = 6.0;
pub const WALL_THICKNESS: f64 = 0.35;

pub struct Tri {
    pub p: [DVec3; 3],
    pub n: DVec3,
    /// Per corner on the road surface: blended over the triangle, the small facets drive like a smooth curve.
    corner_n: [DVec3; 3],
    lo: DVec3,
    hi: DVec3,
    pub road: bool,
}

pub struct Collider {
    pub tris: Vec<Tri>,
    cells: Vec<Vec<u32>>,
    lo: DVec2,
    size: (usize, usize),
}

pub struct Hit {
    pub dist: f64,
    pub n: DVec3,
}

impl Collider {
    pub fn new(nodes: &[Node]) -> Collider {
        let mut tris = Vec::new();
        for pair in nodes.windows(2) {
            if pair[1].road {
                segment(&mut tris, &pair[0], &pair[1]);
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
        best = Some(Hit { dist, n });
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

fn quad(tris: &mut Vec<Tri>, p: [DVec3; 4], n: Option<[DVec3; 4]>) {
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
        });
    }
}

/// The road between two nodes: the top, the underside and the walls. Corners go counter-clockwise seen from the
/// free side.
fn segment(tris: &mut Vec<Tri>, a: &Node, b: &Node) {
    let at = |n: &Node, side: f64, high: f64| n.pos + n.right() * side + n.up * high;
    // Twisted road needs strips, or its two triangles make a ridge.
    let strips = if a.up.dot(b.up) > 0.999_999 { 1 } else { 4 };
    for i in 0..strips {
        let l = -1.0 + 2.0 * i as f64 / strips as f64;
        let r = -1.0 + 2.0 * (i + 1) as f64 / strips as f64;
        quad(
            tris,
            [
                at(a, l * a.half, 0.0),
                at(a, r * a.half, 0.0),
                at(b, r * b.half, 0.0),
                at(b, l * b.half, 0.0),
            ],
            Some([a.up, a.up, b.up, b.up]),
        );
    }
    let d = -THICKNESS;
    quad(
        tris,
        [
            at(a, a.half, d),
            at(a, -a.half, d),
            at(b, -b.half, d),
            at(b, b.half, d),
        ],
        None,
    );
    for (wall, side) in b.walls.into_iter().zip([-1.0, 1.0]) {
        let (h, inner_a, inner_b) = (
            if wall { WALL_HEIGHT } else { 0.0 },
            side * a.half,
            side * b.half,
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
            )
        };
        if wall {
            face([
                at(a, inner_a, 0.0),
                at(b, inner_b, 0.0),
                at(b, inner_b, h),
                at(a, inner_a, h),
            ]);
            face([
                at(a, inner_a, h),
                at(b, inner_b, h),
                at(b, outer_b, h),
                at(a, outer_a, h),
            ]);
            face([
                at(a, outer_a, h),
                at(b, outer_b, h),
                at(b, outer_b, d),
                at(a, outer_a, d),
            ]);
        } else {
            face([
                at(a, inner_a, 0.0),
                at(b, inner_b, 0.0),
                at(b, inner_b, d),
                at(a, inner_a, d),
            ]);
        }
    }
}
