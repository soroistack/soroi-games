//! Smoke and dust with a shape of its own: torn edges, folds that catch the light, fire inside that burns out.
//! The shapes are made once at the start. A puff picks one, and as it ages it tears open and is gone.

use bevy::{
    asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path},
    camera::visibility::NoFrustumCulling,
    image::ImageSampler,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    prelude::*,
    render::render_resource::{AsBindGroup, BlendState, Extent3d, RenderPipelineDescriptor, SpecializedMeshPipelineError, TextureDimension, TextureFormat},
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin},
};

use kickback_sim::Map;

use crate::z;

const CELL: usize = 256;
const COLS: usize = 4;
const ROWS: usize = 2;
const MIPS: u32 = 7;

/// The shapes in the texture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Shape {
    /// A ragged lump, six kinds.
    Torn(u8),
    /// A long thin curl.
    Wisp,
    /// A burst of flame with uneven rays.
    Star,
}

impl Shape {
    fn cell(self) -> usize {
        match self {
            Shape::Torn(k) => (k % 6) as usize,
            Shape::Wisp => 6,
            Shape::Star => 7,
        }
    }
}

pub struct SmokePlugin;

impl Plugin for SmokePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "smoke.wesl");
        app.add_plugins(Material2dPlugin::<SmokeMaterial>::default()).add_systems(Startup, setup);
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct SmokeMaterial {
    #[texture(0)]
    #[sampler(1)]
    shapes: Handle<Image>,
}

fn shader() -> ShaderRef {
    ShaderRef::Path(AssetPath::from_path_buf(embedded_path!("smoke.wesl")).with_source("embedded"))
}

impl Material2d for SmokeMaterial {
    fn vertex_shader() -> ShaderRef {
        shader()
    }

    fn fragment_shader() -> ShaderRef {
        shader()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    // Premultiplied, so smoke covers and the fire in it adds.
    fn specialize(
        _pipeline: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(target) = descriptor.fragment.as_mut().and_then(|f| f.targets[0].as_mut()) {
            target.blend = Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        }
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
            Mesh::ATTRIBUTE_TANGENT.at_shader_location(3),
            Mesh::ATTRIBUTE_COLOR.at_shader_location(4),
        ])?];
        Ok(())
    }
}

/// Drawn after the light pass, which would light a cloud unevenly by what is behind it.
#[derive(Component)]
pub(crate) struct SmokeMesh;

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, mut materials: ResMut<Assets<SmokeMaterial>>) {
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    SmokeBatch::default().write(&mut mesh);
    commands.spawn((
        SmokeMesh,
        Mesh2d(meshes.add(mesh)),
        MeshMaterial2d(materials.add(SmokeMaterial { shapes: images.add(shapes()) })),
        Transform::from_xyz(0.0, 0.0, z::LIGHTS - 0.25),
        NoFrustumCulling,
    ));
}

/// How one quad of smoke looks now.
#[derive(Clone, Copy)]
pub(crate) struct Look {
    pub shape: Shape,
    /// 0 whole, 1 torn away.
    pub worn: f32,
    /// 0 a crisp edge, 1 a soft one.
    pub soft: f32,
    /// 0 cold, 1 on fire, more is white hot.
    pub heat: f32,
    pub color: Vec4,
    /// Which way its light comes from, as long as it is strong.
    pub light: Vec2,
}

#[derive(Default)]
pub(crate) struct SmokeBatch {
    positions: Vec<[f32; 3]>,
    lights: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    torn: Vec<[f32; 4]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
    ground: Vec<f32>,
    step: f32,
    middle: f32,
    /// How much of the picture it has covered, in square px of the world.
    area: f32,
}

/// Clouds farther from the camera than this are never in the picture.
const REACH: f32 = 2400.0;
/// About twenty full screens on top of each other. More would only cost the graphics chip time.
const MAX_AREA: f32 = 22.0e6;

impl SmokeBatch {
    /// Smoke over this ground ends where it meets it.
    pub(crate) fn over(map: &Map, middle: f32) -> SmokeBatch {
        SmokeBatch { ground: map.ground.clone(), step: map.ground_step, middle, ..default() }
    }

    fn above(&self, p: Vec2) -> f32 {
        let x = (p.x / self.step.max(1.0)).max(0.0);
        let at = |i: usize| self.ground.get(i).copied();
        let i = x as usize;
        at(i).zip(at(i + 1)).map_or(1000.0, |(a, b)| p.y - a - (b - a) * x.fract())
    }

    fn vertex(&mut self, p: Vec2, uv: [f32; 2], light: Vec2, look: &Look) {
        let cell = look.shape.cell();
        // A margin, so the smaller copies of the texture do not mix the shapes.
        let [u, v] = uv.map(|u| 0.015 + 0.97 * u);
        let above = self.above(p);
        self.positions.push(p.extend(0.0).to_array());
        self.lights.push([light.x, light.y, look.heat]);
        self.uvs.push([((cell % COLS) as f32 + u) / COLS as f32, ((cell / COLS) as f32 + v) / ROWS as f32]);
        self.torn.push([0.1 + 0.88 * look.worn, 0.07 + 0.6 * look.soft, above, 0.0]);
        self.colors.push(look.color.to_array());
    }

    /// A quad round `center`, `half` wide and high, turned by `angle`. A negative half width mirrors it.
    pub(crate) fn cloud(&mut self, center: Vec2, half: Vec2, angle: f32, look: &Look) {
        self.area += 4.0 * (half.x * half.y).abs();
        if (center.x - self.middle).abs() > REACH || self.area > MAX_AREA {
            return;
        }
        let turn = Vec2::from_angle(angle);
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| center + turn.rotate(Vec2::new(x, y) * half));
        let light = Vec2::from_angle(-angle).rotate(look.light) * half.signum();
        self.quad(corners, [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]], light, look);
        // Where the ground cuts it, it needs a point in the middle to follow the ground.
        if corners.iter().any(|&c| self.above(c) < 16.0) {
            let end = self.positions.len() as u32;
            self.vertex(center, [0.5, 0.5], light, look);
            self.indices.truncate(self.indices.len() - 6);
            for (a, b) in [(4, 3), (3, 2), (2, 1), (1, 4)] {
                self.indices.extend_from_slice(&[end - a, end - b, end]);
            }
        }
    }

    /// Four corners from bottom left round to top left, with their place in the shape.
    pub(crate) fn quad(&mut self, corners: [Vec2; 4], uvs: [[f32; 2]; 4], light: Vec2, look: &Look) {
        let base = self.positions.len() as u32;
        for i in 0..4 {
            self.vertex(corners[i], uvs[i], light, look);
        }
        self.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    pub(crate) fn write(mut self, mesh: &mut Mesh) {
        if self.indices.is_empty() {
            // Empty buffers are invalid on some backends, so keep one invisible triangle.
            let nothing = Look { shape: Shape::Wisp, worn: 1.0, soft: 0.0, heat: 0.0, color: Vec4::ZERO, light: Vec2::ZERO };
            self.quad([Vec2::ZERO; 4], [[0.0; 2]; 4], Vec2::ZERO, &nothing);
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.lights);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, self.torn);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_indices(Indices::U32(self.indices));
    }
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) & 0xff_ffff) as f32 / 0xff_ffff as f32
}

/// Smooth noise, -1..1.
fn noise(p: Vec2, seed: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let (x, y) = (i.x as i32, i.y as i32);
    let slope = |dx: i32, dy: i32| {
        let a = hash(x + dx, y + dy, seed) * std::f32::consts::TAU;
        Vec2::from_angle(a).dot(f - Vec2::new(dx as f32, dy as f32))
    };
    let top = slope(0, 0) + (slope(1, 0) - slope(0, 0)) * u.x;
    let low = slope(0, 1) + (slope(1, 1) - slope(0, 1)) * u.x;
    (top + (low - top) * u.y) * 1.5
}

fn layers(mut p: Vec2, seed: u32, count: u32) -> f32 {
    let (mut sum, mut k) = (0.0, 0.55);
    for i in 0..count {
        sum += noise(p, seed + i * 17) * k;
        p = Vec2::new(p.x * 1.6 - p.y * 1.2, p.x * 1.2 + p.y * 1.6) + 3.7;
        k *= 0.52;
    }
    sum
}

/// How thick a shape is at a point of its square, -1..1 both ways and y up, with and without its finest detail.
fn thickness(shape: Shape, p: Vec2) -> (f32, f32) {
    let seed = shape.cell() as u32 * 101 + 7;
    let rim = |d: f32| ((1.0 - d) * 7.0).clamp(0.0, 1.0);
    match shape {
        Shape::Torn(_) => {
            let warp = Vec2::new(layers(p * 1.5, seed + 1, 3), layers(p * 1.5 + 9.0, seed + 2, 3)) * 0.36;
            let q = p + warp;
            let lump = 1.0 - q.length() * 1.12;
            // Folds: round valleys between soft swells. A sharp one is drawn out into hair where the smoke stretches.
            let folds = ((noise(q * 2.1, seed + 3) * 1.3).powi(2) + 0.1).sqrt() * 2.2 - 0.75;
            let rough = lump + 0.2 * folds + 0.26 * layers(q * 3.2, seed + 4, 2);
            let fine = 0.12 * layers(q * 6.5, seed + 5, 2);
            let edge = rim(p.length());
            ((rough + fine).clamp(0.0, 1.0) * edge, rough.clamp(0.0, 1.2) * edge)
        }
        Shape::Wisp => {
            let curl = 0.26 * (p.x * 2.6 + 0.8).sin() * (0.4 + 0.6 * p.x.abs()) + 0.3 * layers(Vec2::new(p.x * 1.7, 0.3), seed, 2);
            let wide = 0.28 + 0.3 * (p.x * 0.5 + 0.5);
            let q = (p.y - curl) / wide;
            let strands = layers(Vec2::new(p.x * 1.6 + q * 0.7, q * 1.6), seed + 3, 2);
            let rough = 0.8 - q * q * 0.75 + 0.34 * strands;
            let fine = 0.1 * layers(Vec2::new(p.x * 5.0, q * 4.0), seed + 5, 2);
            let edge = rim(p.y.abs()) * ((1.0 - p.x.abs()) * 2.6).clamp(0.0, 1.0);
            ((rough + fine).clamp(0.0, 1.0) * edge, rough.clamp(0.0, 1.2) * edge)
        }
        Shape::Star => {
            let a = p.to_angle();
            let ray = |f: f32, s: u32| noise(Vec2::from_angle(a) * f, seed + s) * 0.5 + 0.5;
            let reach = 0.2 + 0.85 * (ray(2.3, 1) * 0.6 + ray(6.0, 2) * 0.55).powi(3);
            let d = 1.15 - p.length() / reach.min(0.98) + 0.12 * layers(p * 5.0, seed + 3, 2);
            let v = d.clamp(0.0, 1.0) * rim(p.length());
            (v, v)
        }
    }
}

/// All shapes side by side, with smaller copies for puffs far away.
fn shapes() -> Image {
    let all = [Shape::Torn(0), Shape::Torn(1), Shape::Torn(2), Shape::Torn(3), Shape::Torn(4), Shape::Torn(5), Shape::Wisp, Shape::Star];
    let (w, h) = (CELL * COLS, CELL * ROWS);
    let mut data = vec![0u8; w * h * 4];
    for (k, &shape) in all.iter().enumerate() {
        for (i, t) in cell(shape).iter().enumerate() {
            let at = ((k / COLS * CELL + i / CELL) * w + k % COLS * CELL + i % CELL) * 4;
            data[at..at + 4].copy_from_slice(t);
        }
    }
    let (mut from, mut mw, mut mh) = (0, w, h);
    for _ in 1..MIPS {
        let to = data.len();
        for y in 0..mh / 2 {
            for x in 0..mw / 2 {
                for c in 0..4 {
                    let px = |dx: usize, dy: usize| data[from + ((y * 2 + dy) * mw + x * 2 + dx) * 4 + c] as u32;
                    let mean = (px(0, 0) + px(1, 0) + px(0, 1) + px(1, 1) + 2) / 4;
                    data.push(mean as u8);
                }
            }
        }
        (from, mw, mh) = (to, mw / 2, mh / 2);
    }
    let mut image = Image::new_uninit(
        Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = MIPS;
    image.data = Some(data);
    image.sampler = ImageSampler::linear();
    image
}

fn cell(shape: Shape) -> Vec<[u8; 4]> {
    let at = |x: usize, y: usize| Vec2::new((x as f32 + 0.5) / CELL as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / CELL as f32 * 2.0);
    let both: Vec<(f32, f32)> = (0..CELL * CELL).map(|i| thickness(shape, at(i % CELL, i / CELL))).collect();
    let smooth = |x: isize, y: isize| both[y.clamp(0, CELL as isize - 1) as usize * CELL + x.clamp(0, CELL as isize - 1) as usize].1;
    let seed = shape.cell() as u32 * 77;
    (0..CELL * CELL)
        .map(|i| {
            let (x, y) = ((i % CELL) as isize, (i / CELL) as isize);
            let slope = Vec2::new(smooth(x - 4, y) - smooth(x + 4, y), smooth(x, y + 4) - smooth(x, y - 4)) * 5.0;
            let facing = slope / (1.0 + slope.length_squared()).sqrt();
            let grain = 0.5 + 0.62 * layers(at(i % CELL, i / CELL) * 3.1, seed, 4);
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            [byte(both[i].0), byte(facing.x * 0.5 + 0.5), byte(facing.y * 0.5 + 0.5), byte(grain)]
        })
        .collect()
}
