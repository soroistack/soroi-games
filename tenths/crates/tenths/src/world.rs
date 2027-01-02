//! Puts the world of a track on the screen. The meshes are made on another thread and kept, so a track you have seen
//! before is there at once.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use bevy::asset::uuid_handle;
#[cfg(target_arch = "wasm32")]
use bevy::{
    mesh::PrimitiveTopology,
    render::{Render, RenderApp, RenderSystems, mesh::{RenderMesh, allocator::allocate_and_free_meshes}, render_asset::ExtractedAssets},
};
use bevy::camera::visibility::{RenderLayers, VisibilityRange};
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError, TextureFormat};
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use bevy::shader::ShaderRef;
use tenths_sim::ground::Land;
use tenths_sim::track::Track;
use tenths_sim::weather::Weather;

use crate::boost::{Glow, Pads, amber};
use crate::camera::Eye;
use crate::circuits::{self, Act};
use crate::climate::{climate, usual};
use crate::flora;
use crate::flora_art;
use crate::game::{Drive, Moved, Screen, Seat, Seen};
use crate::land::{self, CHART};
use crate::library::{Library, TRACKS};
use crate::mist::Around;
use crate::moving;
use crate::noise::smoothstep;
use crate::parcel::{Drawn, Sewn};
use crate::river::River;
use crate::road;
use crate::scenery::palm;
use crate::settings::Settings;
use crate::shape::{Shape, rgb};
use crate::shot::Shot;
use crate::sky::{EXPOSURE, LANTERN, Lid, MOODS, NEON, NIGHT, Sky, SkyLook, add_shader, picture, wrap_around};
use crate::streetlife::{self, Bodies, Life};
use crate::textures;
use crate::weather::{Air, Brush, Skin, Weathering, puddles, tone, under_roofs};

const SURFACE_SHADER: Handle<Shader> = uuid_handle!("0b0a4a52-8f1d-4b57-9d55-0c2b6f0e7a21");
const SEA_SHADER: Handle<Shader> = uuid_handle!("f1c06a1e-3a0c-4c40-a4b2-5d0f8b9f2c37");
const SWAY_SHADER: Handle<Shader> = uuid_handle!("6d8c1f52-07b4-4d39-8c5e-1b7a90e2d6f4");
const POND_SHADER: Handle<Shader> = uuid_handle!("a27e40b9-5c1d-4f86-93ab-c40d7e18f5b3");

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        let surface = include_str!("surface.wesl").replace("//#soil", include_str!("soil.wesl.txt"));
        #[cfg(target_arch = "wasm32")]
        let surface = surface.replace("(detail, smooth_", "(detail, tiles");
        add_shader(app, &SURFACE_SHADER, &surface, "tenths/surface.wesl");
        add_shader(app, &SEA_SHADER, include_str!("sea.wesl"), "tenths/sea.wesl");
        add_shader(app, &SWAY_SHADER, include_str!("sway.wesl"), "tenths/sway.wesl");
        add_shader(app, &POND_SHADER, include_str!("pond.wesl"), "tenths/pond.wesl");
        // They take a second, so they are made while the window opens.
        let (send, pictures) = channel();
        for i in 0..3 {
            let send = send.clone();
            crate::threads::errands(0, |i: usize| Drawn([textures::detail, flora_art::leaves, textures::twig][i]()), vec![i], move |one| {
                let _ = send.send((i, one));
            });
        }
        app.insert_resource(Pictures(Mutex::new(pictures)));
        #[cfg(target_arch = "wasm32")]
        app.add_systems(PreUpdate, hang).sub_app_mut(RenderApp).add_systems(Render, unbound.in_set(RenderSystems::PrepareAssets).before(allocate_and_free_meshes));
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(Startup, hang.after(prepare));
        let hour = app.world().get_resource::<Shot>().and_then(|s| s.hour);
        app.add_plugins((MaterialPlugin::<Ground>::default(), MaterialPlugin::<Sea>::default(), MaterialPlugin::<Pond>::default()))
            .init_resource::<Builder>()
            .init_resource::<Stands>()
            .init_resource::<Floods>()
            .init_resource::<Now>()
            .insert_resource(Hour(hour))
            .add_systems(Startup, prepare)
            .add_systems(PreUpdate, (receive, show, sprout).chain().after(Moved))
            .add_systems(PreUpdate, breathe.after(show))
            .add_systems(Update, (light_gates, float_along, turn_rotors, tint.run_if(not(in_state(Screen::Garage))), shadows, reach));
    }
}

/// The surface, the leaves and the twig, on their way.
#[derive(Resource)]
struct Pictures(Mutex<Receiver<(usize, Drawn)>>);

/// The most players on one screen.
pub const SEATS: usize = 4;

/// Everything solid out there: the engine's own light on surfaces of ours.
pub type Ground = ExtendedMaterial<StandardMaterial, Surface>;

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
#[bind_group_data(Bare)]
pub struct Surface {
    /// Wetness, haze per metre, which land it is and how bright lamps look.
    #[uniform(100)]
    look: Vec4,
    #[texture(101)]
    #[sampler(102)]
    air: Handle<Image>,
    #[texture(103, dimension = "2d_array")]
    #[sampler(104)]
    detail: Handle<Image>,
    #[uniform(106)]
    air_now: Weathering,
    /// Dips and tyre lines of the road.
    #[texture(107)]
    #[sampler(108)]
    puddles: Handle<Image>,
    /// The car people look at, and how they feel: now, a moment ago and about a new best time.
    #[uniform(109)]
    crowd: [Vec4; 2],
    /// Bare land of this kind, and nothing else.
    land: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Bare(Option<u8>);

impl From<&Surface> for Bare {
    fn from(surface: &Surface) -> Bare {
        Bare(surface.land)
    }
}

impl MaterialExtension for Surface {
    fn vertex_shader() -> ShaderRef {
        SWAY_SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SURFACE_SHADER.into()
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let (Some(land), Some(fragment)) = (key.bind_group_data.0, &mut descriptor.fragment) {
            fragment.shader_defs.extend(["SOIL".into(), format!("LAND_{land}").into()]);
        }
        Ok(())
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Sea {
    #[texture(0)]
    #[sampler(1)]
    air: Handle<Image>,
    #[texture(2)]
    clouds: Handle<Image>,
    #[uniform(3)]
    sun: LinearRgba,
    #[uniform(4)]
    sun_dir: Vec4,
    #[uniform(5)]
    deep: LinearRgba,
    #[uniform(6)]
    shallow: LinearRgba,
    #[uniform(7)]
    chart_at: Vec4,
    #[texture(8, dimension = "2d_array")]
    #[sampler(9)]
    detail: Handle<Image>,
    #[texture(10)]
    chart: Handle<Image>,
}

impl Material for Sea {
    fn fragment_shader() -> ShaderRef {
        SEA_SHADER.into()
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// Water that lies on the road or falls off it.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Pond {
    #[texture(0)]
    #[sampler(1)]
    air: Handle<Image>,
    #[texture(2)]
    clouds: Handle<Image>,
    #[uniform(3)]
    sun: LinearRgba,
    #[uniform(4)]
    sun_dir: Vec4,
    #[texture(5, dimension = "2d_array")]
    #[sampler(6)]
    detail: Handle<Image>,
}

impl Material for Pond {
    fn fragment_shader() -> ShaderRef {
        POND_SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn enable_shadows() -> bool {
        false
    }

    /// After the shade under a car, before smoke and spray.
    fn depth_bias(&self) -> f32 {
        100.0
    }

    /// Falls are seen from behind too.
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Where people stand and shout.
#[derive(Resource, Default)]
pub struct Stands(Vec<Vec3>);

impl Stands {
    /// The nearest place with people around here.
    pub fn close(&self, p: Vec3) -> Option<Vec3> {
        self.0.iter().copied().filter(|s| s.distance(p) < 48.0).min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
    }

    /// How loud they are here, from 0 to 1.
    pub fn near(&self, p: Vec3) -> f32 {
        self.0.iter().map(|s| 1.0 - s.distance(p) / 75.0).fold(0.0, f32::max)
    }

    /// Where the closest of them are for a car that stands like this: -1 left, 1 right.
    pub fn side(&self, p: Vec3, rot: Quat) -> f32 {
        let closest = self.0.iter().min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)));
        closest.map_or(0.0, |s| (rot.inverse() * (*s - p)).normalize_or_zero().x)
    }
}

/// The light in view, for everything else that wants to match it.
#[derive(Resource, Default)]
pub struct Now {
    pub sun: LinearRgba,
    pub sun_dir: Vec3,
    pub lamps: f32,
    pub wet: f32,
    /// What wheels throw up beside the road.
    pub dust: LinearRgba,
    pub air: Handle<Image>,
    /// The track in view, and which of the `MOODS` it is in.
    pub track: String,
    pub mood: usize,
    /// The sun, its strength and the lamps when no cloud is in the way.
    open: (LinearRgba, f32, f32),
    grading: ColorGrading,
    /// How rich the colours are under an open sky.
    rich: f32,
    around: EnvironmentMapLight,
}

/// Where the lamps along the road hang.
#[derive(Resource, Default)]
pub struct Heads(pub Vec<Vec3>);

/// Where the lamps over the stands hang.
#[derive(Resource, Default)]
pub struct Floods(pub Vec<Vec3>);

impl Now {
    /// What a view needs to see the track in its own light.
    pub fn eyes(&self) -> (ColorGrading, EnvironmentMapLight) {
        (self.grading.clone(), self.around.clone())
    }
}

/// How bright the picture is made at the end, in stops.
const STOPS: f32 = 0.45;

/// Everything that belongs to one track.
#[derive(Component, Clone)]
struct Scenery;

/// The part of it that is the road.
#[derive(Component, Clone)]
struct RoadPart;

/// The materials of the land in view.
#[derive(Resource)]
pub struct Soil {
    grounds: Vec<Handle<Ground>>,
    pond: Handle<Pond>,
    folk: Handle<Ground>,
    river: Handle<River>,
    sea: Handle<Sea>,
    dome: Handle<SkyLook>,
    solid: Handle<Ground>,
}

/// Metres up to where people have faces and hands.
const FACES: f32 = 48.0;

impl Soil {
    /// Crew and marshals wear the same cloth as the crowd.
    pub fn folk(&self) -> Handle<Ground> {
        self.folk.clone()
    }

    pub fn painted(&self) -> Handle<Ground> {
        self.solid.clone()
    }

    pub fn stir(&self, grounds: &mut Assets<Ground>, crowd: [Vec4; 2]) {
        if let Some(mut ground) = grounds.get_mut(&self.folk) {
            ground.extension.crowd = crowd;
        }
    }

}

/// The lights of a gate, as the player with that number sees them.
#[derive(Component)]
struct Board {
    gate: usize,
    seat: usize,
}

/// Stays around the camera: the sea and the sky.
#[derive(Component)]
struct FloatAlong;

#[derive(Component)]
struct Rotor;

#[derive(Clone)]
struct Light {
    sun: LinearRgba,
    lux: f32,
    air: Handle<Image>,
    clouds: Handle<Image>,
    diffuse: Handle<Image>,
    shiny: Handle<Image>,
}

/// Whether a mesh is bare land stands beside it.
type Lot = Vec<(Handle<Mesh>, bool)>;

/// Cuts a shape into squares.
fn sew(shape: Shape, size: f32) -> Vec<(Sewn, bool)> {
    shape.squares(size).into_iter().map(|(part, land)| (Sewn(part.mesh()), land)).collect()
}

/// How far you see grass, bushes and faces of rock.
const PLANTS: [f32; 3] = [80.0, 115.0, 260.0];
/// The sides of the squares they are drawn in. Small ones hold fewer plants that are too far to see.
const SQUARES: [f32; 3] = [24.0, 30.0, 60.0];

/// Meshes that get their handles now and go to the graphics card later, a few in each frame.
struct Freight<'a> {
    meshes: &'a Assets<Mesh>,
    waiting: Vec<(Handle<Mesh>, Mesh)>,
}

impl Freight<'_> {
    fn add(&mut self, Sewn(mesh): Sewn) -> Handle<Mesh> {
        let handle = self.meshes.reserve_handle();
        if mesh.count_vertices() > 0 {
            self.waiting.push((handle.clone(), mesh));
        }
        handle
    }
}

/// How many corners go to the graphics card in a frame while something else is in view, and while everybody waits.
const CALM: usize = 24_000;
const HURRY: usize = 160_000;
/// How many trees come into leaf in a frame. Until then their simple shapes stand there.
const SPROUT: usize = 200;

fn lay_out(sewn: Vec<(Sewn, bool)>, meshes: &mut Freight) -> Lot {
    sewn.into_iter().map(|(mesh, land)| (meshes.add(mesh), land)).collect()
}

/// A road as meshes that are not on the graphics card yet.
#[derive(Serialize, Deserialize)]
struct RoadCut {
    solid: Vec<(Sewn, bool)>,
    lamps: Sewn,
    arrows: Option<Sewn>,
    gates: Vec<Sewn>,
    pads: Option<Sewn>,
    water: Option<Sewn>,
    heads: Vec<Vec3>,
}

impl RoadCut {
    fn new(road: road::Road) -> RoadCut {
        RoadCut {
            solid: sew(road.solid, 90.0),
            lamps: Sewn(road.lamps.mesh()),
            arrows: road.arrows.some_mesh().map(Sewn),
            gates: road.gates.into_iter().map(|g| Sewn(g.mesh())).collect(),
            pads: road.pads.some_mesh().map(Sewn),
            water: road.water.some_mesh().map(Sewn),
            heads: road.heads,
        }
    }
}

#[derive(Clone)]
struct RoadSet {
    solid: Lot,
    lamps: Handle<Mesh>,
    arrows: Option<Handle<Mesh>>,
    gates: Vec<Handle<Mesh>>,
    pads: Option<Handle<Mesh>>,
    water: Option<Handle<Mesh>>,
    heads: Vec<Vec3>,
}

impl RoadSet {
    fn new(road: RoadCut, meshes: &mut Freight) -> RoadSet {
        RoadSet {
            solid: lay_out(road.solid, meshes),
            lamps: meshes.add(road.lamps),
            arrows: road.arrows.map(|m| meshes.add(m)),
            gates: road.gates.into_iter().map(|g| meshes.add(g)).collect(),
            pads: road.pads.map(|m| meshes.add(m)),
            water: road.water.map(|m| meshes.add(m)),
            heads: road.heads,
        }
    }

    fn spawn(&self, commands: &mut Commands, kit: &Kit, ground: &Handle<Ground>, pond: &Handle<Pond>) {
        for (mesh, _) in &self.solid {
            commands.spawn((Scenery, RoadPart, Mesh3d(mesh.clone()), MeshMaterial3d(ground.clone())));
        }
        commands.insert_resource(Heads(self.heads.clone()));
        let mut glowing = |mesh: &Handle<Mesh>, material: &Handle<StandardMaterial>| {
            commands.spawn((Scenery, RoadPart, Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), NotShadowCaster));
        };
        glowing(&self.lamps, &kit.lamps);
        if let Some(arrows) = &self.arrows {
            glowing(arrows, &kit.arrows);
        }
        if let Some(water) = &self.water {
            commands.spawn((Scenery, RoadPart, Mesh3d(water.clone()), MeshMaterial3d(pond.clone()), NotShadowCaster));
        }
        if let Some(pads) = &self.pads {
            commands.spawn((Scenery, RoadPart, Mesh3d(pads.clone()), MeshMaterial3d(kit.pads.clone()), NotShadowCaster));
        }
        for (gate, mesh) in self.gates.iter().enumerate() {
            for seat in 0..SEATS {
                commands.spawn((
                    Scenery,
                    RoadPart,
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(kit.open.clone()),
                    NotShadowCaster,
                    Board { gate, seat },
                    RenderLayers::layer(seat + 1),
                ));
            }
        }
    }
}

#[derive(Clone)]
struct Set {
    road: RoadSet,
    solid: Lot,
    ground: Lot,
    glow: Option<Handle<Mesh>>,
    heads: Vec<Vec3>,
    folk: Vec<[Handle<Mesh>; 2]>,
    river: Option<Handle<Mesh>>,
    /// Grass, bushes and faces of rock.
    plants: [Lot; 3],
    life: Life,
    stands: Vec<Vec3>,
    trees: Vec<land::Tree>,
    rotors: Vec<(Vec3, f32)>,
    sights: Vec<(Handle<Mesh>, Vec<Act>)>,
    chart: Handle<Image>,
    chart_at: Vec3,
    puddles: Handle<Image>,
}

#[derive(Serialize, Deserialize)]
enum Done {
    Lid(usize, Weather, Box<Sky>),
    Sky(usize, Box<Sky>),
    Set(String, Box<Raw>),
}

#[derive(Serialize, Deserialize)]
enum Job {
    Lid(usize, Weather, f32),
    Sky(usize),
    Set(Arc<Track>),
}

impl Job {
    fn done(self) -> Done {
        match self {
            Job::Lid(mood, weather, tone) => Done::Lid(mood, weather, Box::new(Sky::new(mood, Some(tone)))),
            Job::Sky(mood) => Done::Sky(mood, Box::new(Sky::new(mood, None))),
            Job::Set(track) => Done::Set(track.base().to_string(), Box::new(Raw::new(&track))),
        }
    }
}

/// A set as it comes from its thread.
#[derive(Serialize, Deserialize)]
struct Raw {
    road: RoadCut,
    solid: Vec<(Sewn, bool)>,
    ground: Vec<(Sewn, bool)>,
    folk: Vec<[Sewn; 2]>,
    plants: [Vec<(Sewn, bool)>; 3],
    glow: Option<Sewn>,
    heads: Vec<Vec3>,
    river: Option<Sewn>,
    life: Life,
    stands: Vec<Vec3>,
    trees: Vec<land::Tree>,
    rotors: Vec<(Vec3, f32)>,
    sights: Vec<(Sewn, Vec<Act>)>,
    chart: Drawn,
    chart_at: Vec3,
    puddles: Drawn,
}

impl Raw {
    fn new(track: &Track) -> Raw {
        crate::threads::scope(|scope| {
        let road = scope.spawn(|| RoadCut::new(road::build(track)));
        let puddles = scope.spawn(|| puddles(track));
        let land = land::build(track);
        let mut chart = picture((CHART, CHART), 1, TextureFormat::R8Unorm, land.chart, 1);
        chart.sampler = wrap_around();
        let [solid, woods, ground, far, grass, near, cliffs] = [
            (land.things, 90.0),
            (land.woods, 90.0),
            (land.ground, 260.0),
            (land.far, 1400.0),
            (land.grass, SQUARES[0]),
            (land.near, SQUARES[1]),
            (land.cliffs, SQUARES[2]),
        ]
        .map(|(shape, size)| scope.spawn(move || sew(shape, size)))
        .map(done);
        Raw {
            road: done(road),
            solid: [solid, woods].concat(),
            ground: [ground, far].concat(),
            plants: [grass, near, cliffs],
            folk: land.folk.meshes().into_iter().map(|two| two.map(Sewn)).collect(),
            glow: land.glow.some_mesh().map(Sewn),
            heads: land.heads,
            river: land.river.some_mesh().map(Sewn),
            life: land.life,
            stands: land.stands,
            trees: land.trees,
            rotors: land.rotors,
            sights: land.sights.into_iter().map(|(shape, acts)| (Sewn(shape.mesh()), acts)).collect(),
            chart: Drawn(chart),
            chart_at: land.chart_at,
            puddles: Drawn(done(puddles)),
        }
        })
    }
}

/// What a thread has made.
pub fn done<T>(work: crate::threads::ScopedJoinHandle<T>) -> T {
    work.join().expect("the land is made")
}

/// A set on its way to the graphics card.
struct Arriving {
    id: String,
    set: Set,
    waiting: Vec<(Handle<Mesh>, Mesh)>,
}

#[derive(Resource)]
struct Builder {
    send: Mutex<std::sync::mpsc::Sender<Done>>,
    incoming: Mutex<Receiver<Done>>,
    lights: [Option<Light>; MOODS.len()],
    /// The skies that are asked for.
    skies: [bool; MOODS.len()],
    /// The same for skies that can get grey. Only the last few stay.
    lids: Vec<((usize, Weather), Light, Skin)>,
    lids_asked: Vec<(usize, Weather)>,
    sets: HashMap<String, Set>,
    arriving: Vec<Arriving>,
    asked: Vec<String>,
    shown: (String, usize, Option<Weather>),
    /// Trees of the land in view that have no leaves yet, and what leaves are made of.
    bare: (Vec<land::Tree>, [Handle<Ground>; 2]),
}

impl Default for Builder {
    fn default() -> Builder {
        let (send, incoming) = channel();
        Builder {
            send: Mutex::new(send),
            incoming: Mutex::new(incoming),
            lights: default(),
            skies: default(),
            lids: default(),
            lids_asked: default(),
            sets: default(),
            arriving: default(),
            asked: default(),
            shown: default(),
            bare: default(),
        }
    }
}

impl Builder {
    fn light(&self, mood: usize, weather: Option<Weather>) -> Option<&Light> {
        match weather {
            Some(weather) => self.lids.iter().find(|l| l.0 == (mood, weather)).map(|l| &l.1),
            None => self.lights[mood].as_ref(),
        }
    }

    fn work(&self, job: Job) {
        let send = self.send.lock().unwrap().clone();
        crate::threads::errands(0, Job::done, vec![job], move |made| {
            // Nobody listens any more once the game closes.
            let _ = send.send(made);
        });
    }
}

#[derive(Resource)]
struct Kit {
    detail: Handle<Image>,
    leaves: Handle<Image>,
    twig: Handle<Image>,
    /// Everything of `flora`, then three palms.
    trees: Vec<Handle<Mesh>>,
    /// The same without the palms, for further away.
    middle: Vec<Handle<Mesh>>,
    bodies: Bodies,
    /// Made anew while it leaps.
    whale: Handle<Mesh>,
    rotor: Handle<Mesh>,
    sea: Handle<Mesh>,
    dome: Handle<Mesh>,
    open: Handle<StandardMaterial>,
    taken: Handle<StandardMaterial>,
    lamps: Handle<StandardMaterial>,
    arrows: Handle<StandardMaterial>,
    pads: Handle<Glow>,
}

/// Another time of day than the track's own.
#[derive(Resource, Default)]
pub struct Hour(pub Option<usize>);

impl Kit {
    fn light_up(&self, materials: &mut Assets<StandardMaterial>, lamps: f32) {
        for (handle, color) in [
            (&self.open, rgb(0.35, 0.80, 1.0) * 1.3),
            (&self.taken, rgb(0.30, 0.95, 0.60) * 0.35),
            (&self.lamps, rgb(1.0, 0.90, 0.74) * 1.2),
            (&self.arrows, rgb(1.0, 0.24, 0.10) * 1.5),
        ] {
            if let Some(mut material) = materials.get_mut(handle) {
                material.emissive = color * lamps;
            }
        }
    }
}

impl Light {
    fn new(sky: Sky, images: &mut Assets<Image>) -> (Light, Option<Lid>) {
        let light = Light {
            sun: sky.sun,
            lux: sky.lux,
            air: images.add(sky.air.0),
            clouds: images.add(sky.clouds.0),
            diffuse: images.add(sky.diffuse.0),
            shiny: images.add(sky.shiny.0),
        };
        (light, sky.lid)
    }
}

pub fn mood_of(track: &Track, hour: Option<usize>) -> usize {
    hour.or(track.hour).unwrap_or(match track.ground.land {
        _ if track.base() == "thin-ice" => NIGHT,
        // Some winter days are nights.
        Land::Winter if track.id.starts_with("daily") && track.seed % 2 == 0 => NIGHT,
        land => usual(land),
    })
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    images: Res<Assets<Image>>,
    mut glows: ResMut<Assets<Glow>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut glow = |color: LinearRgba| {
        materials.add(StandardMaterial { base_color: Color::BLACK, emissive: color, ..default() })
    };
    let [detail, leaves, twig] = std::array::from_fn(|_| images.reserve_handle());
    let pads = glows.add(Glow::new(amber().with_alpha(2.5)));
    commands.insert_resource(Kit {
        detail,
        leaves,
        twig,
        trees: flora::all(flora::near).into_iter().chain((0..3).map(palm)).map(|mesh| meshes.add(mesh)).collect(),
        middle: flora::all(flora::middle).into_iter().map(|mesh| meshes.add(mesh)).collect(),
        bodies: streetlife::bodies(&mut meshes),
        whale: meshes.add(Cuboid::default()),
        rotor: meshes.add(land::rotor()),
        sea: meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(4000.0))),
        dome: meshes.add(Sphere::new(3600.0).mesh().uv(48, 32)),
        open: glow(LinearRgba::WHITE),
        taken: glow(LinearRgba::WHITE),
        lamps: glow(LinearRgba::WHITE),
        arrows: glow(LinearRgba::WHITE),
        pads: pads.clone(),
    });
    commands.insert_resource(Pads(pads));
}

fn hang(mut pictures: ResMut<Pictures>, kit: Res<Kit>, mut images: ResMut<Assets<Image>>) {
    let pictures = pictures.0.get_mut().unwrap();
    while let Some((i, one)) = if cfg!(target_arch = "wasm32") { pictures.try_recv().ok() } else { pictures.recv().ok() } {
        images.insert([&kit.detail, &kit.leaves, &kit.twig][i], one.0).expect("its place is kept for it");
    }
}

fn receive(
    mut builder: ResMut<Builder>,
    shot: Option<Res<Shot>>,
    screen: Res<State<Screen>>,
    library: Res<Library>,
    drive: Option<Res<Drive>>,
    hour: Res<Hour>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
) {
    let done = drive.as_ref().is_some_and(|d| d.outcome.is_some());
    let Some((entry, hour)) = drive.and_then(|d| Some((library.entries[d.index].clone()?, hour.0.or(library.hour_of(d.index))))) else {
        return;
    };
    let mood = mood_of(&entry.track, hour);
    let weather = entry.track.weather;
    if let Some(weather) = weather.filter(|w| !builder.lids_asked.contains(&(mood, *w))) {
        builder.lids_asked.push((mood, weather));
        builder.work(Job::Lid(mood, weather, tone(weather) * if MOODS[mood].lamps > 5.0 { 2.3 } else { 1.0 }));
    }
    // The sky in view first, then those of the other tracks one by one while nobody waits.
    let waiting = (0..MOODS.len()).any(|i| builder.skies[i] && builder.lights[i].is_none());
    let usual = |i: usize| library.entries.iter().flatten().any(|e| mood_of(&e.track, None) == i);
    let next = if builder.skies[mood] || weather.is_some() {
        (0..MOODS.len()).find(|&i| !waiting && shot.is_none() && !cfg!(target_arch = "wasm32") && !builder.skies[i] && usual(i))
    } else {
        Some(mood)
    };
    if let Some(mood) = next {
        builder.skies[mood] = true;
        builder.work(Job::Sky(mood));
    }
    // The track in view first. In the menu and after a race the next ones come one by one, so they are there when you go on.
    let idle = shot.is_none() && !cfg!(target_arch = "wasm32") && (*screen.get() == Screen::Menu || done) && builder.asked.len() == builder.sets.len();
    let others = (1..TRACKS).filter(|_| idle).filter_map(|step| library.in_usual_state((library.selected + step) % TRACKS)).map(|e| &e.track);
    if let Some(track) = std::iter::once(&entry.track).chain(others).find(|t| !builder.asked.iter().any(|a| a == t.base())) {
        builder.asked.push(track.base().to_string());
        builder.work(Job::Set(Arc::clone(track)));
    }
    let builder = &mut *builder;
    // Pictures wait for the world, a game does not.
    let waits = shot.is_some_and(|s| s.waits());
    loop {
        let missing = builder.light(mood, weather).is_none()
            || !builder.sets.contains_key(entry.track.base());
        let next = {
            let incoming = builder.incoming.lock().unwrap();
            if waits && missing { incoming.recv().ok() } else { incoming.try_recv().ok() }
        };
        match next {
            Some(Done::Sky(i, sky)) => builder.lights[i] = Some(Light::new(*sky, &mut images).0),
            Some(Done::Lid(i, weather, sky)) => {
                let (light, lid) = Light::new(*sky, &mut images);
                let skin = Skin { lid: lid.expect("asked for"), images: [&light.air, &light.diffuse, &light.shiny].map(Handle::clone), at: 0.0 };
                if builder.lids.len() > 3 {
                    let ((old, weather), ..) = builder.lids.remove(0);
                    builder.lids_asked.retain(|a| *a != (old, weather));
                }
                builder.lids.push(((i, weather), light, skin));
            }
            Some(Done::Set(id, set)) => {
                // The challenges come and go, so only the last few stay.
                let old: Vec<String> = builder.asked.iter().filter(|a| cfg!(target_arch = "wasm32") || a.starts_with("challenge-")).cloned().collect();
                for one in old.iter().rev().skip(if cfg!(target_arch = "wasm32") { 1 } else { 4 }).filter(|a| Some(a.as_str()) != builder.shown.0.split('~').next()) {
                    builder.asked.retain(|a| a != one);
                    builder.sets.remove(one);
                }
                let mut freight = Freight { meshes: &meshes, waiting: Vec::new() };
                let set = Set {
                    road: RoadSet::new(set.road, &mut freight),
                    solid: lay_out(set.solid, &mut freight),
                    ground: lay_out(set.ground, &mut freight),
                    glow: set.glow.map(|m| freight.add(m)),
                    heads: set.heads,
                    folk: set.folk.into_iter().map(|two| two.map(|m| freight.add(m))).collect(),
                    river: set.river.map(|m| freight.add(m)),
                    plants: set.plants.map(|lot| lay_out(lot, &mut freight)),
                    life: set.life,
                    stands: set.stands,
                    trees: set.trees,
                    rotors: set.rotors,
                    sights: set.sights.into_iter().map(|(mesh, acts)| (freight.add(mesh), acts)).collect(),
                    chart: images.add(set.chart.0),
                    chart_at: set.chart_at,
                    puddles: images.add(set.puddles.0),
                };
                let waiting = freight.waiting;
                builder.arriving.push(Arriving { id, set, waiting });
                if waits {
                    unload(builder, &mut meshes, usize::MAX);
                }
            }
            None => break,
        }
    }
    let wanted = builder.arriving.iter().any(|a| a.id == entry.track.base());
    unload(builder, &mut meshes, if wanted { HURRY } else { CALM });
}

#[cfg(target_arch = "wasm32")]
fn unbound(mut fresh: ResMut<ExtractedAssets<RenderMesh>>) {
    for (_, mesh) in &mut fresh.extracted {
        if mesh.primitive_topology() == PrimitiveTopology::TriangleList {
            mesh.final_aabb = None;
        }
    }
}

/// Sends the next meshes to the graphics card, about this many corners. A set is there when all of its meshes are.
fn unload(builder: &mut Builder, meshes: &mut Assets<Mesh>, mut room: usize) {
    while let Some(next) = builder.arriving.first_mut() {
        while let Some((handle, mesh)) = next.waiting.pop() {
            room = room.saturating_sub(mesh.count_vertices());
            meshes.insert(&handle, mesh).expect("its place is kept for it");
            if room == 0 {
                return;
            }
        }
        let Arriving { id, set, .. } = builder.arriving.remove(0);
        builder.sets.insert(id, set);
    }
}

fn show(
    mut commands: Commands,
    mut builder: ResMut<Builder>,
    old: Query<Entity, With<Scenery>>,
    kit: Res<Kit>,
    library: Res<Library>,
    drive: Option<Res<Drive>>,
    hour: Res<Hour>,
    mut now: ResMut<Now>,
    mut grounds: ResMut<Assets<Ground>>,
    (mut seas, mut ponds, mut rivers): (ResMut<Assets<Sea>>, ResMut<Assets<Pond>>, ResMut<Assets<River>>),
    mut skies: ResMut<Assets<SkyLook>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some((entry, hour)) = drive.and_then(|d| Some((library.entries[d.index].clone()?, hour.0.or(library.hour_of(d.index))))) else {
        return;
    };
    let track = &*entry.track;
    let index = mood_of(track, hour);
    let wanted = (track.id.clone(), index, track.weather);
    if builder.shown == wanted {
        return;
    }
    let (Some(light), Some(set)) = (builder.light(index, track.weather).cloned(), builder.sets.get(track.base()).cloned()) else {
        return;
    };
    builder.shown = wanted;
    for e in &old {
        commands.entity(e).despawn();
    }
    let mood = &MOODS[index];
    let sun_dir = mood.sun_dir();
    let land = track.ground.land;
    // The eye gets used to warm light, so a low sun looks less orange than it is.
    let grey = light.sun.luminance();
    let air = climate(land);
    let haze = mood.haze * air.haze;
    let sun = air.tint(light.sun.mix(&LinearRgba::rgb(grey, grey, grey), 0.38));
    let curve = ColorGradingSection { gamma: 0.84, ..default() };
    *now = Now {
        sun: sun * (light.lux / EXPOSURE),
        sun_dir,
        lamps: mood.lamps,
        open: (sun * (light.lux / EXPOSURE), light.lux * std::f32::consts::PI * 0.62, mood.lamps),
        wet: mood.wet,
        dust: match track.ground.land {
            Land::Canyon | Land::Gorge => LinearRgba::rgb(0.66, 0.36, 0.20),
            Land::Winter => LinearRgba::rgb(0.86, 0.90, 0.96),
            Land::City | Land::Port | Land::Metro => LinearRgba::rgb(0.42, 0.40, 0.37),
            Land::Timber => LinearRgba::rgb(0.46, 0.38, 0.28),
            Land::Lagoon => LinearRgba::rgb(0.70, 0.62, 0.48),
            Land::Volcano => LinearRgba::rgb(0.10, 0.085, 0.08),
            Land::Salt => LinearRgba::rgb(0.80, 0.78, 0.78),
            Land::Summit => LinearRgba::rgb(0.46, 0.44, 0.42),
            _ => LinearRgba::rgb(0.40, 0.33, 0.23),
        },
        air: light.air.clone(),
        track: track.id.clone(),
        mood: index,
        grading: ColorGrading {
            global: ColorGradingGlobal { exposure: STOPS, post_saturation: 1.22 * air.rich, temperature: air.warm - mood.cool, ..default() },
            shadows: curve,
            midtones: curve,
            highlights: curve,
        },
        rich: air.rich,
        around: EnvironmentMapLight {
            diffuse_map: light.diffuse.clone(),
            specular_map: light.shiny.clone(),
            intensity: EXPOSURE,
            ..default()
        },
    };

    let mut next = Soil {
        grounds: Vec::new(),
        solid: Handle::default(),
        folk: Handle::default(),
        sea: Handle::default(),
        dome: Handle::default(),
        pond: ponds.add(Pond {
            air: light.air.clone(),
            clouds: light.clouds.clone(),
            sun: now.sun.with_alpha(0.0),
            sun_dir: sun_dir.extend(0.0),
            detail: kit.detail.clone(),
        }),
        river: rivers.add(River {
            air: light.air.clone(),
            clouds: light.clouds.clone(),
            sun: now.sun.with_alpha(0.0),
            sun_dir: sun_dir.extend(0.0),
            detail: kit.detail.clone(),
            look: Vec4::new(haze, land as i32 as f32, 0.0, 0.0),
        }),
    };
    let surface = Surface {
        look: Vec4::new(mood.wet, haze, land as i32 as f32, mood.lamps),
        air: light.air.clone(),
        detail: kit.detail.clone(),
        air_now: Weathering::default(),
        puddles: set.puddles.clone(),
        crowd: [Vec4::ZERO; 2],
        land: None,
    };
    let ground = grounds.add(Ground {
        base: StandardMaterial { perceptual_roughness: 0.7, reflectance: 0.45, fog_enabled: false, ..default() },
        extension: surface.clone(),
    });
    let soil = grounds.add(Ground {
        base: StandardMaterial { perceptual_roughness: 0.7, reflectance: 0.45, fog_enabled: false, ..default() },
        extension: Surface { land: Some(track.ground.land as u8), ..surface.clone() },
    });
    let leaves = [&kit.leaves, &kit.twig].map(|picture| {
        grounds.add(Ground {
            base: StandardMaterial {
                base_color_texture: Some(picture.clone()),
                alpha_mode: AlphaMode::AlphaToCoverage,
                cull_mode: None,
                reflectance: 0.2,
                fog_enabled: false,
                ..default()
            },
            extension: surface.clone(),
        })
    });
    next.grounds.extend(leaves.iter().chain([&ground, &soil]).cloned());
    next.solid = ground.clone();
    next.folk = grounds.add(Ground {
        base: StandardMaterial { perceptual_roughness: 0.85, reflectance: 0.3, cull_mode: None, fog_enabled: false, ..default() },
        extension: surface.clone(),
    });
    next.grounds.push(next.folk.clone());
    for [near, far] in &set.folk {
        let faces = if cfg!(target_arch = "wasm32") { 0.0 } else { FACES };
        for (mesh, from, to) in [(near, 0.0, faces), (far, faces, 900.0)] {
            commands.spawn((
                Scenery,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(next.folk.clone()),
                Reach(from, to, true, 0.0),
                VisibilityRange { use_aabb: true, ..VisibilityRange::abrupt(from, to) },
            ));
        }
    }
    let made_of = |land: bool| MeshMaterial3d(if land { soil.clone() } else { ground.clone() });
    for (mesh, land) in &set.solid {
        commands.spawn((Scenery, Mesh3d(mesh.clone()), made_of(*land)));
    }
    for (mesh, land) in &set.ground {
        commands.spawn((Scenery, Mesh3d(mesh.clone()), made_of(*land), NotShadowCaster));
    }
    builder.bare = (set.trees.clone(), leaves);
    for ((lot, far), size) in set.plants.iter().zip(PLANTS).zip(SQUARES) {
        for (mesh, land) in lot {
            commands.spawn((
                Scenery,
                Mesh3d(mesh.clone()),
                made_of(*land),
                Reach(0.0, far, true, size * 0.71),
                VisibilityRange { use_aabb: true, ..VisibilityRange::abrupt(0.0, far) },
                NotShadowCaster,
            ));
        }
    }
    if let Some(river) = &set.river {
        commands.spawn((Scenery, Mesh3d(river.clone()), MeshMaterial3d(next.river.clone()), NotShadowCaster));
    }
    streetlife::spawn(&mut commands, &set.life, &kit.bodies, MeshMaterial3d(ground.clone()), Scenery);
    moving::spawn(&mut commands, track, &kit.whale, MeshMaterial3d(ground.clone()), Scenery);
    circuits::spawn(&mut commands, &set.sights, MeshMaterial3d(ground.clone()), Scenery);
    commands.insert_resource(Stands(set.stands.clone()));
    commands.insert_resource(Floods(set.heads.clone()));
    for (at, turn) in &set.rotors {
        commands.spawn((
            Scenery,
            Rotor,
            Mesh3d(kit.rotor.clone()),
            MeshMaterial3d(ground.clone()),
            Transform::from_translation(*at).with_rotation(Quat::from_rotation_y(*turn)),
            NotShadowCaster,
        ));
    }

    kit.light_up(&mut materials, mood.lamps);
    if let Some(glow) = &set.glow {
        commands.spawn((Scenery, Mesh3d(glow.clone()), MeshMaterial3d(kit.lamps.clone()), NotShadowCaster));
    }
    set.road.spawn(&mut commands, &kit, &ground, &next.pond);
    next.sea = seas.add(Sea {
        air: light.air.clone(),
        clouds: light.clouds.clone(),
        sun: now.sun.with_alpha(0.0),
        sun_dir: sun_dir.extend(match land {
            Land::Volcano => 1.0,
            Land::Summit => 2.0,
            _ => 0.0,
        }),
        deep: if land == Land::Lagoon { LinearRgba::rgb(0.004, 0.125, 0.185) } else { mood.deep },
        shallow: if land == Land::Lagoon { LinearRgba::rgb(0.06, 0.58, 0.52) } else { mood.shallow },
        chart_at: set.chart_at.extend(haze),
        detail: kit.detail.clone(),
        chart: set.chart.clone(),
    });
    next.dome = skies.add(SkyLook {
        over: Vec4::new(0.0, 0.0, 1.0, 0.0),
        flash: Vec4::ZERO,
        air: light.air,
        clouds: light.clouds,
        sun: now.sun,
        sun_dir: sun_dir.extend(match index {
            NIGHT => 1.0,
            LANTERN | NEON => 0.4,
            _ => 0.0,
        }),
    });
    commands.spawn((
        Scenery,
        DirectionalLight {
            color: sun.into(),
            illuminance: light.lux * std::f32::consts::PI * 0.62,
            shadow_maps_enabled: true,
            shadow_normal_bias: 1.4,
            ..default()
        },
        RenderLayers::from_layers(&[0, 1, 2, 3, 4]),
        Transform::from_translation(sun_dir * 100.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.insert_resource(GlobalAmbientLight {
        // Sun that comes back up from the ground, so shadows are not only blue.
        color: sun.mix(&LinearRgba::WHITE, 0.7).into(),
        brightness: EXPOSURE * 0.09,
        ..default()
    });
    commands.spawn((
        Scenery,
        FloatAlong,
        Mesh3d(kit.sea.clone()),
        MeshMaterial3d(next.sea.clone()),
        NotShadowCaster,
    ));
    commands.spawn((
        Scenery,
        FloatAlong,
        Mesh3d(kit.dome.clone()),
        // Seen from the inside.
        Transform::from_scale(Vec3::new(-1.0, 1.0, 1.0)),
        MeshMaterial3d(next.dome.clone()),
        NotShadowCaster,
    ));
    commands.insert_resource(next);
}

fn sprout(mut commands: Commands, mut builder: ResMut<Builder>, kit: Res<Kit>, shot: Option<Res<Shot>>) {
    let (trees, leaves) = &mut builder.bare;
    let count = if shot.is_some_and(|s| s.waits()) { trees.len() } else { trees.len().min(SPROUT) };
    for tree in trees.drain(..count) {
        let place = Transform::from_translation(tree.foot).with_rotation(Quat::from_rotation_y(tree.turn)).with_scale(Vec3::splat(tree.tall));
        let palm = tree.which >= flora::COUNT;
        // The simple tree inside it is there at any distance and throws the shadow.
        let mut stand = |mesh: &Handle<Mesh>, from: f32, to: f32| {
            commands.spawn((
                Scenery,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(leaves[palm as usize].clone()),
                place,
                Reach(from, to, false, 0.0),
                VisibilityRange::abrupt(from, to),
                NotShadowCaster,
            ));
        };
        if tree.close {
            stand(&kit.trees[tree.which], 0.0, if palm { 70.0 } else { 60.0 });
        }
        if !palm {
            stand(&kit.middle[tree.which], 60.0, 170.0);
        }
    }
}

/// Lets the light, the lamps and all materials follow the weather.
fn breathe(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    library: Res<Library>,
    seats: Query<(&Seat, &Seen)>,
    kit: Res<Kit>,
    (mut air, mut now, mut brush, mut builder): (ResMut<Air>, ResMut<Now>, ResMut<Brush>, ResMut<Builder>),
    (soil, heads, floods): (Option<Res<Soil>>, Option<Res<Heads>>, Res<Floods>),
    (mut grounds, mut seas, mut ponds, mut rivers, mut skies): (ResMut<Assets<Ground>>, ResMut<Assets<Sea>>, ResMut<Assets<Pond>>, ResMut<Assets<River>>, ResMut<Assets<SkyLook>>),
    mut materials: ResMut<Assets<StandardMaterial>>,
    (settings, mut suns): (Res<Settings>, Query<&mut DirectionalLight, With<Scenery>>),
    (mut ambient, mut around): (ResMut<GlobalAmbientLight>, ResMut<Around>),
    (mut was, mut under): (Local<(f32, f32)>, Local<[f32; 4]>),
) {
    let (Some(soil), Some(heads)) = (soil, heads) else { return };
    air.look(&library, *screen.get(), &seats, &now, &time);
    let gloom = air.gloom();
    if let Some(weather) = air.kind {
        let mood = now.mood;
        if let Some((.., skin)) = builder.lids.iter_mut().find(|l| l.0 == (mood, weather)) {
            brush.paint(skin, gloom);
        }
    }
    if settings.is_changed() || suns.iter_mut().any(|s| s.is_added()) || (was.0 - gloom).abs() > 0.012 || (was.1 - air.flash.w).abs() > 0.01 {
        *was = (gloom, air.flash.w);
        let shine = air.shine();
        let (sun, lux, lamps) = now.open;
        now.sun = sun * shine;
        around.air = now.air.clone();
        around.detail = kit.detail.clone();
        now.lamps = lamps.max(lamps + (5.9 - lamps) * smoothstep(0.55, 0.92, gloom));
        now.grading.global.post_saturation = (1.22 - 0.07 * gloom) * now.rich;
        if air.kind.is_some() {
            now.wet = (air.sky.film.max(air.sky.rain)) as f32;
        }
        kit.light_up(&mut materials, now.lamps);
        for mut light in &mut suns {
            light.illuminance = lux * shine;
            light.shadow_maps_enabled = shine > 0.02 && settings.graphics().shadow().is_some();
        }
        ambient.brightness = EXPOSURE * (0.09 + air.flash.w * 0.9);
        let veil = now.sun.with_alpha(gloom);
        if let Some(mut sea) = seas.get_mut(&soil.sea) {
            sea.sun = veil;
        }
        if let Some(mut pond) = ponds.get_mut(&soil.pond) {
            pond.sun = veil;
        }
        if let Some(mut river) = rivers.get_mut(&soil.river) {
            river.sun = veil;
        }
        if let Some(mut dome) = skies.get_mut(&soil.dome) {
            dome.over = Vec4::new(gloom, air.luck, shine, 0.0);
            dome.flash = air.flash;
        }
    }
    under_roofs(&mut under, time.delta_secs(), library.current().map(|e| &*e.track), &seats);
    let mut look = Weathering::new(&air, &now, &heads, &floods, &seats, *under);
    look.wind.w = PLANTS[0] * settings.graphics().growth() * if seats.iter().len() > 2 { SMALL } else { 1.0 };
    for handle in &soil.grounds {
        if grounds.get(handle).is_some_and(|g| g.extension.air_now != look)
            && let Some(mut ground) = grounds.get_mut(handle)
        {
            ground.extension.air_now = look;
        }
    }
}

/// Gives every view the light and the colours of the track.
fn tint(mut commands: Commands, now: Res<Now>, eyes: Query<(Entity, Ref<Eye>)>) {
    for (e, eye) in &eyes {
        if (now.is_changed() || eye.is_added()) && !now.track.is_empty() {
            commands.entity(e).insert(now.eyes());
        }
    }
}

/// From where to where it is drawn when the view has the whole screen, whether it is grass or people and no tree, and
/// how far its plants stand from its middle. The plants sink into the ground at the end of their reach, see `sway.wesl`,
/// so the square goes only when all of them are gone.
#[derive(Component)]
struct Reach(f32, f32, bool, f32);

/// The share of that which is left with three or four views.
const SMALL: f32 = 0.4;

/// Faces, leaves and grass end where the settings say. Three or four views are small, and each draws the world again, so
/// there they end closer to the car.
fn reach(seats: Query<&Seat>, settings: Res<Settings>, mut all: Query<(Ref<Reach>, &mut VisibilityRange)>, mut was: Local<bool>) {
    let small = seats.iter().len() > 2;
    let graphics = settings.graphics();
    let same = small == *was && !settings.is_changed();
    for (reach, mut range) in &mut all {
        if same && !reach.is_added() {
            continue;
        }
        let grows = if reach.2 { graphics.growth() } else { graphics.sight() };
        let end = |at: f32| if grows > 0.0 && at >= 900.0 { at } else { at * grows * if small { SMALL } else { 1.0 } };
        let (from, to) = (end(reach.0), end(reach.1) + if grows > 0.0 { reach.3 } else { 0.0 });
        // One shape of a tree melts into the next.
        let soft = if reach.2 || cfg!(target_arch = "wasm32") { 1.0 } else { 1.14 };
        (range.start_margin, range.end_margin) = (from..from * soft, to..to * soft);
    }
    *was = small;
}

/// Every view draws its own shadows, so with several they reach less far.
fn shadows(
    mut commands: Commands,
    seats: Query<&Seat>,
    screen: Res<State<Screen>>,
    lights: Query<(Entity, Ref<DirectionalLight>)>,
    settings: Res<Settings>,
    mut was: Local<(usize, bool, Option<(f32, usize)>)>,
) {
    let count = seats.iter().len();
    // The flight in the menu looks at the whole track.
    let menu = screen.get().flies();
    let reach = settings.graphics().shadow();
    let (far, steps) = match reach {
        _ if menu => (700.0, if cfg!(target_arch = "wasm32") { 1 } else { 3 }),
        Some(reach) if count < 2 => reach,
        _ if count > 2 => (45.0, 1),
        _ => (70.0, 1),
    };
    for (e, light) in &lights {
        if *was != (count, menu, reach) || light.is_added() {
            commands.entity(e).insert(
                CascadeShadowConfigBuilder {
                    num_cascades: steps,
                    maximum_distance: far,
                    first_cascade_far_bound: if steps == 1 { far } else { 20.0 },
                    // Where two overlap, every pixel reads both.
                    overlap_proportion: 0.1,
                    ..default()
                }
                .build(),
            );
        }
    }
    *was = (count, menu, reach);
}

fn light_gates(
    drive: Option<Res<Drive>>,
    seats: Query<&Seat>,
    kit: Res<Kit>,
    mut boards: Query<(&Board, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let Some(drive) = drive else { return };
    for (board, mut material) in &mut boards {
        let Some(seat) = seats.iter().find(|s| s.no == board.seat) else { continue };
        // The board after the last gate is the one over the start.
        let taken = if board.gate < drive.gates() { seat.race.taken(board.gate) } else { seat.race.started };
        let want = if taken { &kit.taken } else { &kit.open };
        if material.0 != *want {
            material.0 = want.clone();
        }
    }
}

fn float_along(
    eyes: Query<(&Eye, &Transform), Without<FloatAlong>>,
    mut floats: Query<&mut Transform, With<FloatAlong>>,
) {
    // Both are so large that the other views are near enough to the first one.
    let Some((_, camera)) = eyes.iter().find(|(e, _)| e.0 == 0) else { return };
    for mut t in &mut floats {
        t.translation = Vec3::new(camera.translation.x, 0.0, camera.translation.z);
    }
}

fn turn_rotors(time: Res<Time>, mut rotors: Query<&mut Transform, With<Rotor>>) {
    for (i, mut t) in rotors.iter_mut().enumerate() {
        t.rotate_local_z(time.delta_secs() * (0.8 + i as f32 * 0.07));
    }
}
