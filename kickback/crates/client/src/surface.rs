//! The body of the water: the surface back to its far shore, the cut through it in front, and the veil over who is in
//! it. The screen pass mirrors the picture in it, see `WaterLine`.

use bevy::{
    asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path},
    camera::visibility::NoFrustumCulling,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    prelude::*,
    render::render_resource::{AsBindGroup, BlendComponent, BlendState, ColorWrites, RenderPipelineDescriptor, SpecializedMeshPipelineError},
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin},
};

use crate::z;

/// Width of one slice of the drawn water.
pub(crate) const STEP: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Part {
    /// Behind the ground, so the ground cuts its edges.
    Back,
    /// Over the soldiers.
    Veil,
    /// Writes only how much each pixel mirrors, into the alpha of the picture.
    Mask,
}

const PARTS: [(Part, f32); 3] = [(Part::Back, z::TERRAIN - 1.0), (Part::Veil, z::SOLDIERS + 8.5), (Part::Mask, z::SOLDIERS + 8.55)];

/// One slice across the water at `x`.
#[derive(Clone, Copy)]
pub(crate) struct Slice {
    pub x: f32,
    /// The water line with its waves, the far shore over it, and the bed.
    pub line: f32,
    pub far: f32,
    pub bed: f32,
    pub sky: Vec3,
    pub mud: f32,
    pub foam: f32,
    /// 0 at a dry shore.
    pub full: f32,
}

/// The water line across the view, for the reflections of the screen pass: height of the line and of the far shore.
#[derive(Resource, Default)]
pub struct WaterLine {
    pub from: f32,
    pub lines: Vec<Vec2>,
}

impl WaterLine {
    pub fn at(&self, x: f32) -> Vec2 {
        let f = ((x - self.from) / STEP).clamp(0.0, self.lines.len().saturating_sub(1) as f32);
        let get = |i: usize| self.lines.get(i).copied().unwrap_or(Vec2::splat(-1e5));
        let i = f as usize;
        get(i).lerp(get((i + 1).min(self.lines.len().saturating_sub(1))), f.fract())
    }
}

/// Rain, day, wind.
#[derive(Resource, Default)]
pub(crate) struct Air(pub Vec4);

/// The slices of this frame. A gap between two of them is dry ground.
#[derive(Resource, Default)]
pub(crate) struct Slices(pub Vec<Slice>);

pub struct SurfacePlugin;

impl Plugin for SurfacePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "surface.wesl");
        app.add_plugins(Material2dPlugin::<WaterMaterial>::default())
            .init_resource::<WaterLine>()
            .init_resource::<Air>()
            .init_resource::<Slices>()
            .add_systems(Startup, setup)
            .add_systems(PostUpdate, draw);
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(Part)]
struct WaterMaterial {
    #[uniform(0)]
    air: Vec4,
    part: Part,
}

impl From<&WaterMaterial> for Part {
    fn from(m: &WaterMaterial) -> Part {
        m.part
    }
}

fn shader() -> ShaderRef {
    ShaderRef::Path(AssetPath::from_path_buf(embedded_path!("surface.wesl")).with_source("embedded"))
}

impl Material2d for WaterMaterial {
    fn vertex_shader() -> ShaderRef {
        shader()
    }

    fn fragment_shader() -> ShaderRef {
        shader()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    fn specialize(
        _pipeline: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let part = key.bind_group_data;
        let fragment = descriptor.fragment.as_mut().expect("has a fragment shader");
        fragment.shader_defs.push(match part { Part::Back => "BACK", Part::Veil => "VEIL", Part::Mask => "MASK" }.into());
        let target = fragment.targets[0].as_mut().expect("draws to the picture");
        match part {
            // Solid, and its alpha says how much it mirrors.
            Part::Back => {
                target.blend = Some(BlendState { color: BlendComponent::REPLACE, alpha: BlendComponent::REPLACE });
                descriptor.depth_stencil.as_mut().expect("2D meshes test depth").depth_write_enabled = Some(true);
            }
            Part::Veil => {}
            Part::Mask => {
                target.blend = Some(BlendState { color: BlendComponent::REPLACE, alpha: BlendComponent::REPLACE });
                target.write_mask = ColorWrites::ALPHA;
            }
        }
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
            Mesh::ATTRIBUTE_TANGENT.at_shader_location(3),
        ])?];
        Ok(())
    }
}

#[derive(Resource)]
struct Sheets {
    back: Handle<Mesh>,
    front: Handle<Mesh>,
}

#[derive(Default)]
struct Sheet {
    positions: Vec<[f32; 3]>,
    skies: Vec<[f32; 3]>,
    places: Vec<[f32; 2]>,
    water: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Sheet {
    fn vertex(&mut self, s: &Slice, y: f32, place: [f32; 2]) {
        self.positions.push([s.x, y, 0.0]);
        self.skies.push(s.sky.to_array());
        self.places.push(place);
        self.water.push([s.mud, s.foam, s.line - s.bed, s.full]);
    }

    /// Joins the last `rows` points of this slice to those of the one before it.
    fn join(&mut self, rows: u32) {
        let n = self.positions.len() as u32;
        for k in 0..rows - 1 {
            let (a, b) = (n - 2 * rows + k, n - rows + k);
            self.indices.extend_from_slice(&[a, b, b + 1, a, b + 1, a + 1]);
        }
    }

    fn write(mut self, mesh: &mut Mesh) {
        if self.indices.is_empty() {
            // Empty buffers are invalid on some backends, so keep one invisible triangle.
            let none = Slice { x: 0.0, line: -1e6, far: -1e6, bed: -1e6, sky: Vec3::ZERO, mud: 0.0, foam: 0.0, full: 0.0 };
            for _ in 0..3 {
                self.vertex(&none, -1e6, [0.0, 1.0]);
            }
            self.indices.extend_from_slice(&[0, 1, 2]);
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.skies);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.places);
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, self.water);
        mesh.insert_indices(Indices::U32(self.indices));
    }
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<WaterMaterial>>) {
    let mut empty = || {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        Sheet::default().write(&mut mesh);
        meshes.add(mesh)
    };
    let sheets = Sheets { back: empty(), front: empty() };
    for (part, z) in PARTS {
        let mesh = if part == Part::Back { sheets.back.clone() } else { sheets.front.clone() };
        commands.spawn((Mesh2d(mesh), MeshMaterial2d(materials.add(WaterMaterial { air: Vec4::ZERO, part })), Transform::from_xyz(0.0, 0.0, z), NoFrustumCulling));
    }
    commands.insert_resource(sheets);
}

fn draw(slices: Res<Slices>, air: Res<Air>, sheets: Res<Sheets>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<WaterMaterial>>, mut line: ResMut<WaterLine>) {
    let (mut back, mut front) = (Sheet::default(), Sheet::default());
    let mut last = f32::MIN;
    for s in &slices.0 {
        let joined = s.x - last < STEP * 1.5;
        last = s.x;
        for (sheet, plane) in [(&mut back, true), (&mut front, false)] {
            if plane {
                sheet.vertex(s, s.far, [1.0, 0.0]);
                sheet.vertex(s, s.line, [0.0, 0.0]);
                sheet.vertex(s, s.line, [0.0, 0.01]);
                sheet.vertex(s, s.bed.min(s.line) - 2.0, [0.0, (s.line - s.bed).max(0.0) + 2.0]);
            } else {
                sheet.vertex(s, s.line + 0.6, [0.0, 0.0]);
                sheet.vertex(s, s.bed.min(s.line), [0.0, (s.line - s.bed).max(0.0)]);
            }
            if joined {
                sheet.join(if plane { 4 } else { 2 });
            }
        }
    }
    for (sheet, handle) in [(back, &sheets.back), (front, &sheets.front)] {
        if let Some(mut mesh) = meshes.get_mut(handle) {
            sheet.write(&mut mesh);
        }
    }
    for (_, m) in materials.iter_mut() {
        m.air = air.0;
    }
    // Dry stretches keep the line of the water next to them, so nothing jumps at a shore.
    line.lines.clear();
    if let (Some(first), Some(end)) = (slices.0.first(), slices.0.last()) {
        line.from = first.x;
        let mut k = 0;
        for i in 0..=((end.x - first.x) / STEP).round() as usize {
            let x = first.x + i as f32 * STEP;
            while k + 1 < slices.0.len() && slices.0[k + 1].x <= x + 0.5 {
                k += 1;
            }
            line.lines.push(Vec2::new(slices.0[k].line, slices.0[k].far));
        }
    }
}
