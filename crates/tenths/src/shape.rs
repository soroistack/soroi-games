//! Puts meshes together from coloured faces. Everything in the game is modelled in code with this.

use bevy::asset::RenderAssetUsages;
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

    fn vertex(&mut self, p: Vec3, n: Vec3, color: LinearRgba, uv: Vec2) {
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

    /// Joins two rings of the same length, the lower one first, both counter-clockwise from above.
    pub fn band(&mut self, low: &[Vec3], high: &[Vec3], color: impl Fn(usize) -> LinearRgba) {
        for i in 0..low.len() {
            let j = (i + 1) % low.len();
            self.quad([low[i], low[j], high[j], high[i]], color(i));
        }
    }

    pub fn fan(&mut self, ring: &[Vec3], tip: Vec3, color: impl Fn(usize) -> LinearRgba) {
        for i in 0..ring.len() {
            self.triangle([ring[i], ring[(i + 1) % ring.len()], tip], color(i));
        }
    }

    pub fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normal)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.color)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
        .with_inserted_indices(Indices::U32(self.index))
    }
}

/// Points around a circle in the ground plane, counter-clockwise from above.
pub fn ring(center: Vec3, radius: f32, count: usize, turn: f32) -> Vec<Vec3> {
    (0..count)
        .map(|i| {
            let a = turn + i as f32 / count as f32 * std::f32::consts::TAU;
            center + Vec3::new(a.cos(), 0.0, -a.sin()) * radius
        })
        .collect()
}
