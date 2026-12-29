//! The standing wheat of the two fields. The meshes are built once, `wheat.wesl` moves them: gusts roll over them, blasts
//! lay them flat for good and whoever walks through parts them.

use bevy::{
    asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path},
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    prelude::*,
    render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError},
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin},
};
use kickback_sim::{horde::map::FIELDS, map::Map};

use super::scene::Farm;
use crate::{
    Sim,
    camera::MainCamera,
    fx::{srgb, tone},
    terrain::blasts,
    weather::{Daylight, Weather},
    z,
};

const SPOTS: usize = 32;
/// The last of the spots are for soldiers.
const WALKERS: usize = 12;
const CHUNK: f32 = 300.0;
const BACK: f32 = z::BACKDROPS + 3.9;
/// In front of every soldier, but only as high as the knee.
const FRONT: f32 = z::SOLDIERS + 9.3;

pub struct WheatPlugin;

impl Plugin for WheatPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "wheat.wesl");
        app.add_plugins(Material2dPlugin::<WheatMaterial>::default()).add_systems(Update, (sow, sway).chain().run_if(super::playing));
    }
}

#[derive(ShaderType, Clone, Copy, PartialEq)]
struct WheatData {
    sun: Vec4,
    sky: Vec4,
    spots: [Vec4; SPOTS],
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct WheatMaterial {
    #[uniform(0)]
    data: WheatData,
}

impl Material2d for WheatMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(AssetPath::from_path_buf(embedded_path!("wheat.wesl")).with_source("embedded"))
    }

    fn fragment_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Opaque
    }

    fn specialize(
        _pipeline: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
            Mesh::ATTRIBUTE_COLOR.at_shader_location(3),
        ])?];
        Ok(())
    }
}

#[derive(Component)]
struct Wheat;

#[derive(Default)]
struct Sheaf {
    position: Vec<[f32; 3]>,
    root: Vec<[f32; 3]>,
    tag: Vec<[f32; 2]>,
    color: Vec<[f32; 4]>,
    index: Vec<u32>,
}

impl Sheaf {
    /// One convex piece. Each corner is its place, its root, how much sky it sees and its colour.
    fn piece(&mut self, luck: f32, corners: &[(Vec2, Vec2, f32, Vec4)]) {
        let first = self.position.len() as u32;
        for &(at, root, sky, c) in corners {
            self.position.push(at.extend(0.0).to_array());
            self.root.push(root.extend(0.0).to_array());
            self.tag.push([luck, sky]);
            self.color.push(c.to_array());
        }
        for i in 1..corners.len() as u32 - 1 {
            self.index.extend([first, first + i, first + i + 1]);
        }
    }

    fn stalk(&mut self, rng: &mut fastrand::Rng, root: Vec2, tall: f32, shade: f32) {
        let luck = rng.f32();
        let hue = shade * (0.8 + 0.4 * rng.f32());
        let (straw, ear) = (tone(srgb(0.56, 0.44, 0.22), hue), tone(srgb(0.76, 0.6, 0.3), hue));
        let tip = root + Vec2::new((luck - 0.5) * tall * 0.22, tall);
        let half = Vec2::X * 0.55;
        self.piece(luck, &[(root - half, root, 0.1, tone(straw, 0.4)), (root + half, root, 0.1, tone(straw, 0.4)), (tip + half, root, 0.7, straw), (tip - half, root, 0.7, straw)]);
        // The ear nods over, with a few awns.
        let nod = Vec2::new(0.35 + 0.5 * rng.f32(), 0.8).normalize() * tall * 0.19;
        let wide = nod.perp().normalize() * 1.7;
        let (belly, end) = (tip + nod * 0.4, tip + nod);
        self.piece(luck, &[(tip, root, 0.6, tone(ear, 0.7)), (belly - wide, root, 0.8, tone(ear, 0.8)), (end, root, 1.0, tone(ear, 1.25)), (belly + wide, root, 1.0, ear)]);
        for k in [-0.35f32, 0.3] {
            let awn = end + Vec2::from_angle(k).rotate(nod) * 0.75;
            self.piece(luck, &[(belly, root, 0.8, ear), (belly + wide * 0.5, root, 0.8, ear), (awn, root, 1.0, ear)]);
        }
        if rng.f32() < 0.55 {
            let from = root.lerp(tip, 0.3 + 0.3 * rng.f32());
            let side = if rng.bool() { 1.0 } else { -1.0 };
            let leaf = from + Vec2::new(side * tall * 0.17, tall * 0.1);
            self.piece(luck, &[(from, root, 0.3, tone(straw, 0.7)), (from + Vec2::Y * 2.0, root, 0.4, straw), (leaf, root, 0.6, tone(straw, 1.1))]);
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.position)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.root)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.tag)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.color)
            .with_inserted_indices(Indices::U32(self.index))
    }
}

/// How high it stands at `x`: thin and low at the edges of the field.
fn height(field: (f32, f32), x: f32) -> f32 {
    let edge = ((x - field.0).min(field.1 - x) / 90.0).clamp(0.0, 1.0);
    (0.45 + 0.55 * edge) * (0.94 + 0.06 * (x * 0.031).sin())
}

fn chunk(map: &Map, field: (f32, f32), from: f32, front: bool) -> Mesh {
    let mut rng = fastrand::Rng::with_seed(from.to_bits() as u64 ^ front as u64);
    let mut sheaf = Sheaf::default();
    let to = (from + CHUNK).min(field.1);
    let foot = |x: f32| Vec2::new(x, map.ground_height(x) - 3.0);
    if front {
        let mut x = from;
        while x < to {
            // Loose tufts with gaps, so it frames a fight and does not hide it.
            if (x * 0.019).sin() + (x * 0.047 + 2.0).sin() > -0.5 {
                let tall = 23.0 * height(field, x) * (0.8 + 0.4 * rng.f32());
                sheaf.stalk(&mut rng, foot(x), tall, 0.62);
            }
            x += 2.6 + 3.4 * rng.f32();
        }
        return sheaf.mesh();
    }
    for (shade, tall, every) in [(0.5, 54.0, 4.6), (0.74, 48.0, 4.0), (1.0, 40.0, 4.4)] {
        // The mass of stalks behind each row.
        let steps = ((to - from) / 12.0).ceil() as usize;
        for k in 0..steps {
            let [a, b] = [k, k + 1].map(|k| (from + k as f32 * 12.0).min(to));
            let top = |x: f32| foot(x) + Vec2::Y * tall * height(field, x) * (0.7 + 0.05 * (x * 0.7).sin());
            let (low, high) = (tone(srgb(0.2, 0.15, 0.08), shade), tone(srgb(0.5, 0.39, 0.19), shade));
            sheaf.piece(0.5, &[(foot(a), foot(a), 0.0, low), (foot(b), foot(b), 0.0, low), (top(b), foot(b), 0.4, high), (top(a), foot(a), 0.4, high)]);
        }
        let mut x = from;
        while x < to {
            let high = tall * height(field, x) * (0.86 + 0.24 * rng.f32());
            sheaf.stalk(&mut rng, foot(x), high, shade);
            x += every * (0.6 + 0.8 * rng.f32());
        }
    }
    sheaf.mesh()
}

fn sow(
    mut commands: Commands,
    sim: Res<Sim>,
    mut sown: Local<Option<u64>>,
    old: Query<Entity, With<Wheat>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<WheatMaterial>>,
) {
    let map = &sim.0.map;
    if sown.replace(map.seed) == Some(map.seed) {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    let material = materials.add(WheatMaterial { data: WheatData { sun: Vec4::ZERO, sky: Vec4::ZERO, spots: [Vec4::ZERO; SPOTS] } });
    for field in FIELDS {
        for k in 0..((field.1 - field.0) / CHUNK).ceil() as usize {
            for (front, depth) in [(false, BACK), (true, FRONT)] {
                let mesh = meshes.add(chunk(map, field, field.0 + k as f32 * CHUNK, front));
                commands.spawn((Wheat, Farm, Mesh2d(mesh), MeshMaterial2d(material.clone()), Transform::from_xyz(0.0, 0.0, depth)));
            }
        }
    }
}

fn sway(
    sim: Res<Sim>,
    time: Res<Time>,
    weather: Res<Weather>,
    daylight: Res<Daylight>,
    camera: Single<&Transform, With<MainCamera>>,
    // Each blast in a field: x, reach, how flat it has pressed the wheat by now.
    mut laid: Local<Vec<Vec3>>,
    field: Query<&MeshMaterial2d<WheatMaterial>, With<Wheat>>,
    mut materials: ResMut<Assets<WheatMaterial>>,
) {
    let Some(mut material) = field.iter().next().and_then(|m| materials.get_mut(&m.0)) else { return };
    let inside = |x: f32| FIELDS.iter().any(|f| (f.0..f.1).contains(&x));
    let hits: Vec<Vec3> = blasts(&sim.0.map).filter(|b| inside(b.0.x)).map(|(at, r)| Vec3::new(at.x, r * 1.5 + 24.0, 0.0)).collect();
    let most = SPOTS - WALKERS;
    let last = &hits[hits.len().saturating_sub(most)..];
    laid.retain(|l| last.iter().any(|h| h.x == l.x && h.y == l.y));
    for h in last {
        if !laid.iter().any(|l| l.x == h.x && l.y == h.y) {
            laid.push(*h);
        }
    }
    for l in laid.iter_mut() {
        l.z += (1.0 - l.z) * (1.0 - (-11.0 * time.delta_secs()).exp());
    }
    let mut spots = [Vec4::ZERO; SPOTS];
    for (spot, l) in spots.iter_mut().zip(laid.iter()) {
        *spot = l.extend(0.0);
    }
    let mut walkers: Vec<f32> = sim.0.soldiers.iter().filter(|s| s.alive && inside(s.pos.x)).map(|s| s.pos.x).collect();
    let center = camera.translation.x;
    walkers.sort_by(|a, b| (a - center).abs().total_cmp(&(b - center).abs()));
    for (spot, x) in spots[most..].iter_mut().zip(walkers) {
        *spot = Vec4::new(x, 24.0, 0.4, 0.0);
    }
    material.data = WheatData { sun: daylight.sun().extend(0.0), sky: daylight.sky().extend(weather.wind), spots };
}
