//! Puts meshes together from coloured faces. Everything in the game is modelled in code with this.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::shape::Aabb3d;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

#[derive(Default)]
pub struct Shape {
    pos: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
    color: Vec<[f32; 4]>,
    uv: Vec<[f32; 2]>,
    index: Vec<u32>,
}

/// Colours are written as they look on screen.
pub fn rgb(r: f32, g: f32, b: f32) -> LinearRgba {
    Color::srgb(r, g, b).to_linear()
}

/// What a face is made of. The surface shader reads it from the alpha of the colour.
#[derive(Clone, Copy)]
pub enum Skin {
    Asphalt = 0,
    /// Paint on the road.
    Marking = 1,
    Concrete = 2,
    Snow = 3,
    Land = 4,
    Painted = 5,
    Steel = 6,
    Leaf = 7,
    /// The front of a tower.
    Windows = 8,
    Roof = 9,
    Ice = 11,
    /// A road that never dries.
    Wet = 12,
    /// Panels that hold a car on its head.
    Deck = 13,
    /// The side of a bowl.
    Bowl = 14,
    /// The wet skin of a whale.
    Hide = 16,
    /// Somebody who jumps and waves.
    Folk = 17,
    /// Cloth on a pole.
    Flag = 18,
    /// The folded walls of a container.
    Folded = 19,
    Grass = 20,
    /// Old blue ice.
    Frozen = 21,
    /// Yellow arrows on black, the way the road goes.
    Arrows = 22,
    /// A window with somebody at home when it is dark.
    Pane = 23,
    /// Paper with a light in it.
    Paper = 24,
    /// A road without tar. Red says what it is: 0 dirt, 1 gravel, 2 short grass. Green is dry clay with cracks. Blue is how
    /// wide the road is, or nothing on an open field.
    Loose = 25,
    /// The floors of open fields, and the paint on them: tar, concrete slabs and paving stones.
    OpenTar = 26,
    Slabs = 27,
    Paving = 28,
    OpenPaint = 29,
}

pub fn on(color: LinearRgba, skin: Skin) -> LinearRgba {
    color.with_alpha(skin as i32 as f32 / 10.0)
}

impl Shape {
    /// Corners counter-clockwise seen from outside.
    pub fn quad(&mut self, p: [Vec3; 4], color: LinearRgba) {
        self.triangle([p[0], p[1], p[2]], color);
        self.triangle([p[0], p[2], p[3]], color);
    }

    pub fn triangle(&mut self, p: [Vec3; 3], color: LinearRgba) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Y);
        let at = self.pos.len() as u32;
        for v in p {
            self.vertex(v, n, color, Vec2::ZERO);
        }
        self.index.extend([at, at + 1, at + 2]);
    }

    /// A face with its own normals and texture places, for the road.
    pub fn smooth_quad(&mut self, p: [Vec3; 4], n: [Vec3; 4], uv: [Vec2; 4], color: LinearRgba) {
        let at = self.pos.len() as u32;
        for i in 0..4 {
            self.vertex(p[i], n[i], color, uv[i]);
        }
        self.index.extend([at, at + 1, at + 2, at, at + 2, at + 3]);
    }

    pub fn count(&self) -> u32 {
        self.pos.len() as u32
    }

    /// A face between four corners that are there already.
    pub fn face(&mut self, c: [u32; 4]) {
        self.index.extend([c[0], c[1], c[2], c[0], c[2], c[3]]);
    }

    pub fn vertex(&mut self, p: Vec3, n: Vec3, color: LinearRgba, uv: Vec2) {
        self.pos.push(p.to_array());
        self.normal.push(n.to_array());
        self.color.push(color.to_f32_array());
        self.uv.push(uv.to_array());
    }

    /// Eight corners: the bottom four counter-clockwise from above, then the top four above them.
    pub fn hexa(&mut self, c: [Vec3; 8], color: LinearRgba) {
        self.quad([c[3], c[2], c[1], c[0]], color);
        self.quad([c[4], c[5], c[6], c[7]], color);
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.quad([c[i], c[j], c[j + 4], c[i + 4]], color);
        }
    }

    pub fn cuboid(&mut self, at: Transform, size: Vec3, color: LinearRgba) {
        let h = size / 2.0;
        let c = [
            Vec3::new(-h.x, -h.y, h.z),
            Vec3::new(h.x, -h.y, h.z),
            Vec3::new(h.x, -h.y, -h.z),
            Vec3::new(-h.x, -h.y, -h.z),
            Vec3::new(-h.x, h.y, h.z),
            Vec3::new(h.x, h.y, h.z),
            Vec3::new(h.x, h.y, -h.z),
            Vec3::new(-h.x, h.y, -h.z),
        ];
        self.hexa(c.map(|p| at * p), color);
    }

    /// A round thing around the line from `from` to `to`: how far along and how wide, ring by ring.
    pub fn lathe(&mut self, from: Vec3, to: Vec3, rings: &[(f32, f32)], count: usize, color: impl Fn(usize) -> LinearRgba) {
        let axis = (to - from).normalize();
        let (a, b) = axis.any_orthonormal_pair();
        let long = from.distance(to);
        let base = self.pos.len() as u32;
        for (k, (t, r)) in rings.iter().enumerate() {
            let (before, after) = (rings[k.saturating_sub(1)], rings[(k + 1).min(rings.len() - 1)]);
            let lean = (before.1 - after.1) / ((after.0 - before.0) * long).max(1e-3);
            for i in 0..=count {
                let turn = i as f32 / count as f32 * std::f32::consts::TAU;
                let out = a * turn.cos() + b * turn.sin();
                let n = (out + axis * lean).normalize();
                self.vertex(from + axis * long * t + out * r, n, color(k), Vec2::ZERO);
            }
        }
        let row = count as u32 + 1;
        for k in 0..rings.len() as u32 - 1 {
            for i in 0..count as u32 {
                let p = base + k * row + i;
                self.index.extend([p, p + 1, p + row + 1, p, p + row + 1, p + row]);
            }
        }
    }

    pub fn tube(&mut self, from: Vec3, to: Vec3, radius: f32, color: LinearRgba) {
        self.lathe(from, to, &[(0.0, radius), (1.0, radius)], 8, |_| color);
    }

    /// A net of points, row by row, each with its own normal. Faces point to where rows go up and columns go right.
    pub fn net(&mut self, points: &[(Vec3, Vec3, LinearRgba, Vec2)], columns: usize, keep: impl Fn(usize) -> bool) {
        let base = self.pos.len() as u32;
        for (p, n, c, uv) in points {
            self.vertex(*p, *n, *c, *uv);
        }
        let rows = points.len() / columns;
        for y in 0..rows - 1 {
            for x in 0..columns - 1 {
                let i = y * columns + x;
                if keep(i) {
                    let (a, w) = (base + i as u32, columns as u32);
                    self.index.extend([a, a + 1, a + w + 1, a, a + w + 1, a + w]);
                }
            }
        }
    }

    /// All corners so far take the same spot of a picture.
    pub fn dip(&mut self, uv: Vec2) {
        self.uv.fill(uv.to_array());
    }

    /// All corners since `from` take the same spot.
    pub fn stamp(&mut self, from: u32, uv: Vec2) {
        self.uv[from as usize..].fill(uv.to_array());
    }

    /// Everything since `from` is one plant that stands at this height. It gets the skin of grass, and `sway.wesl` lets it
    /// sink into the ground far away: small ones first, and each with its own luck from 0 to 15.
    pub fn root(&mut self, from: u32, foot: f32, luck: u32, large: bool) {
        for i in from as usize..self.pos.len() {
            if (self.color[i][3] * 10.0).round() as i32 != Skin::Grass as i32 {
                self.color[i][3] = Skin::Grass as i32 as f32 / 10.0;
                self.uv[i][0] = 0.6;
            }
            let high = (self.pos[i][1] - foot).clamp(0.001, 3.9) + luck.min(15) as f32 * 4.0;
            self.uv[i][1] = if large { -high } else { high };
        }
    }

    /// The corners from `from` on take these spots, one after the other.
    pub fn lay(&mut self, from: u32, uv: impl Iterator<Item = Vec2>) {
        for (old, new) in self.uv[from as usize..].iter_mut().zip(uv) {
            *old = new.to_array();
        }
    }

    /// Cut into squares of the ground plane, so what is out of view is not drawn.
    pub fn squares(self, size: f32) -> Vec<(Shape, bool)> {
        let mut parts: HashMap<(i32, i32, bool), (Shape, HashMap<u32, u32>)> = HashMap::new();
        for t in self.index.chunks_exact(3) {
            let p = self.pos[t[0] as usize];
            let land = (self.color[t[0] as usize][3] * 10.0).round() as i32 == Skin::Land as i32;
            let (part, known) = parts.entry(((p[0] / size).floor() as i32, (p[2] / size).floor() as i32, land)).or_default();
            for &i in t {
                let new = *known.entry(i).or_insert_with(|| {
                    let i = i as usize;
                    part.pos.push(self.pos[i]);
                    part.normal.push(self.normal[i]);
                    part.color.push(self.color[i]);
                    part.uv.push(self.uv[i]);
                    part.pos.len() as u32 - 1
                });
                part.index.push(new);
            }
        }
        parts.into_iter().map(|((.., land), (part, _))| (part, land)).collect()
    }

    /// The same on the other side of the car.
    pub fn mirrored(&self) -> Shape {
        let flip = |v: &[f32; 3]| [-v[0], v[1], v[2]];
        Shape {
            pos: self.pos.iter().map(flip).collect(),
            normal: self.normal.iter().map(flip).collect(),
            color: self.color.clone(),
            uv: self.uv.clone(),
            index: self.index.chunks_exact(3).flat_map(|t| [t[0], t[2], t[1]]).collect(),
        }
    }

    /// The same upside down.
    pub fn flipped(mut self) -> Shape {
        self.pos.iter_mut().chain(&mut self.normal).for_each(|v| v[1] = -v[1]);
        self
    }

    /// All corners are made of this.
    pub fn stuff(mut self, kind: usize) -> Shape {
        self.color.iter_mut().for_each(|c| c[3] = kind as f32 / 32.0);
        self
    }

    /// A part of a car. Every corner knows its place on the car, also when the part hangs loose. `turned` is for the
    /// picture of it in a floor.
    pub fn car_mesh(mut self, turned: bool) -> Mesh {
        for (uv, p) in self.uv.iter_mut().zip(&self.pos) {
            if uv[0] < 1.0 {
                uv[1] = p[2];
            }
        }
        if turned {
            self.index.chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
        }
        let xy: Vec<[f32; 2]> = self.pos.iter().map(|p| [p[0], p[1]]).collect();
        self.mesh().with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, xy)
    }

    /// Another one, first made flatter or wider.
    pub fn add_flat(&mut self, mut other: Shape, at: Vec3, scale: Vec3) {
        other.pos.iter_mut().for_each(|p| *p = (Vec3::from(*p) * scale).to_array());
        other.normal.iter_mut().for_each(|n| *n = (Vec3::from(*n) / scale).normalize_or(Vec3::Y).to_array());
        self.add(other, Transform::from_translation(at));
    }

    /// Places, normals, colours and faces.
    pub fn take(self) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 4]>, Vec<u32>) {
        (self.pos, self.normal, self.color, self.index)
    }

    /// Everything of another one, put in its place.
    pub fn add(&mut self, other: Shape, at: Transform) {
        let base = self.count();
        self.pos.extend(other.pos.into_iter().map(|p| (at * Vec3::from(p)).to_array()));
        self.normal.extend(other.normal.into_iter().map(|n| (at.rotation * Vec3::from(n)).to_array()));
        self.color.extend(other.color);
        self.uv.extend(other.uv);
        self.index.extend(other.index.into_iter().map(|i| i + base));
    }

    /// None when there is nothing to show.
    pub fn some_mesh(self) -> Option<Mesh> {
        (!self.index.is_empty()).then(|| self.mesh())
    }

    pub fn mesh(self) -> Mesh {
        let (lo, hi) = self.pos.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(Vec3::from(*p)), hi.max(Vec3::from(*p))));
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normal)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.color)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
        .with_inserted_indices(Indices::U32(self.index));
        // Else the game looks for the bounds of a whole land in one frame.
        if lo.cmple(hi).all() {
            mesh.final_aabb = Some(Aabb3d { min: lo.into(), max: hi.into() });
        }
        mesh
    }
}
