//! Puts the world of a track on the screen. The meshes are made on another thread and kept, so a track you have seen
//! before is there at once.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use bevy::asset::uuid_handle;
use bevy::camera::visibility::{RenderLayers, VisibilityRange};
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, TextureFormat};
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use bevy::shader::ShaderRef;
use tenths_sim::ground::Land;
use tenths_sim::track::Track;

use crate::boost::Glow;
use crate::camera::Eye;
use crate::game::{Drive, Moved, Seat};
use crate::land::{self, CHART};
use crate::library::Library;
use crate::road;
use crate::scenery::{CROWNS, leafy};
use crate::shape::rgb;
use crate::shot::Shot;
use crate::sky::{EXPOSURE, MOODS, Sky, SkyLook, add_shader, picture, wrap_around};
use crate::textures;

const SURFACE_SHADER: Handle<Shader> = uuid_handle!("0b0a4a52-8f1d-4b57-9d55-0c2b6f0e7a21");
const SEA_SHADER: Handle<Shader> = uuid_handle!("f1c06a1e-3a0c-4c40-a4b2-5d0f8b9f2c37");

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SURFACE_SHADER, include_str!("surface.wesl"), "tenths/surface.wesl");
        add_shader(app, &SEA_SHADER, include_str!("sea.wesl"), "tenths/sea.wesl");
        app.add_plugins((MaterialPlugin::<Ground>::default(), MaterialPlugin::<Sea>::default()))
            .init_resource::<Builder>()
            .init_resource::<Now>()
            .add_systems(Startup, prepare)
            .add_systems(PreUpdate, (receive, show).chain().after(Moved))
            .add_systems(Update, (light_gates, float_along, turn_rotors, tint, shadows));
    }
}

/// The most players on one screen.
pub const SEATS: usize = 4;

/// Everything solid out there: the engine's own light on surfaces of ours.
pub type Ground = ExtendedMaterial<StandardMaterial, Surface>;

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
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
}

impl MaterialExtension for Surface {
    fn fragment_shader() -> ShaderRef {
        SURFACE_SHADER.into()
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
    /// The track in view.
    pub track: String,
    grading: ColorGrading,
    around: EnvironmentMapLight,
}

/// Everything that belongs to one track.
#[derive(Component)]
struct Scenery;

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

#[derive(Clone)]
struct Set {
    solid: Vec<Handle<Mesh>>,
    ground: Vec<Handle<Mesh>>,
    glow: Option<Handle<Mesh>>,
    lamps: Handle<Mesh>,
    arrows: Option<Handle<Mesh>>,
    gates: Vec<Handle<Mesh>>,
    pads: Option<Handle<Mesh>>,
    trees: Vec<(usize, Vec3, f32, f32)>,
    rotors: Vec<(Vec3, f32)>,
    chart: Handle<Image>,
    chart_at: Vec3,
}

enum Done {
    Sky(usize, Box<Sky>),
    Set(String, Box<(road::Road, land::Land)>),
}

#[derive(Resource)]
struct Builder {
    send: Mutex<std::sync::mpsc::Sender<Done>>,
    incoming: Mutex<Receiver<Done>>,
    lights: [Option<Light>; MOODS.len()],
    /// The skies that are asked for.
    skies: [bool; MOODS.len()],
    sets: HashMap<String, Set>,
    asked: Vec<String>,
    shown: String,
}

impl Default for Builder {
    fn default() -> Builder {
        let (send, incoming) = channel();
        Builder {
            send: Mutex::new(send),
            incoming: Mutex::new(incoming),
            lights: default(),
            skies: default(),
            sets: default(),
            asked: default(),
            shown: default(),
        }
    }
}

impl Builder {
    fn work(&self, job: impl FnOnce() -> Done + Send + 'static) {
        let send = self.send.lock().unwrap().clone();
        std::thread::spawn(move || {
            // Nobody listens any more once the game closes.
            let _ = send.send(job());
        });
    }
}

#[derive(Resource)]
struct Kit {
    detail: Handle<Image>,
    branch: Handle<Image>,
    twig: Handle<Image>,
    /// Three spruces, three green trees and three yellow and red ones.
    trees: Vec<Handle<Mesh>>,
    rotor: Handle<Mesh>,
    sea: Handle<Mesh>,
    dome: Handle<Mesh>,
    open: Handle<StandardMaterial>,
    taken: Handle<StandardMaterial>,
    lamps: Handle<StandardMaterial>,
    arrows: Handle<StandardMaterial>,
    pads: Handle<Glow>,
}

fn mood_of(track: &Track) -> usize {
    track.seed as usize % MOODS.len()
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut glows: ResMut<Assets<Glow>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut glow = |color: LinearRgba| {
        materials.add(StandardMaterial { base_color: Color::BLACK, emissive: color, ..default() })
    };
    commands.insert_resource(Kit {
        detail: images.add(textures::detail()),
        branch: images.add(textures::branch()),
        twig: images.add(textures::twig()),
        trees: (0..3)
            .map(land::spruce)
            .chain(CROWNS.into_iter().flatten().enumerate().map(|(i, color)| leafy(i as u64 % 3, color)))
            .map(|mesh| meshes.add(mesh))
            .collect(),
        rotor: meshes.add(land::rotor()),
        sea: meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(4000.0))),
        dome: meshes.add(Sphere::new(2900.0).mesh().uv(48, 32)),
        open: glow(LinearRgba::WHITE),
        taken: glow(LinearRgba::WHITE),
        lamps: glow(LinearRgba::WHITE),
        arrows: glow(LinearRgba::WHITE),
        pads: glows.add(Glow { color: rgb(0.02, 0.80, 1.0).with_alpha(1.4) }),
    });
}

fn receive(
    mut builder: ResMut<Builder>,
    shot: Option<Res<Shot>>,
    library: Res<Library>,
    drive: Option<Res<Drive>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(entry) = drive.and_then(|d| library.entries[d.index].clone()) else {
        return;
    };
    let mood = mood_of(&entry.track);
    // The sky in view first, then the others one by one while nobody waits.
    let waiting = (0..MOODS.len()).any(|i| builder.skies[i] && builder.lights[i].is_none());
    let next = if builder.skies[mood] {
        (0..MOODS.len()).find(|&i| !waiting && shot.is_none() && !builder.skies[i])
    } else {
        Some(mood)
    };
    if let Some(mood) = next {
        builder.skies[mood] = true;
        builder.work(move || Done::Sky(mood, Box::new(Sky::new(mood))));
    }
    if !builder.asked.contains(&entry.track.id) {
        builder.asked.push(entry.track.id.clone());
        let track = Arc::clone(&entry.track);
        builder.work(move || Done::Set(track.id.clone(), Box::new((road::build(&track), land::build(&track)))));
    }
    loop {
        let missing = builder.lights[mood].is_none() || !builder.sets.contains_key(&entry.track.id);
        let next = {
            let incoming = builder.incoming.lock().unwrap();
            // Pictures wait for the world, a game does not.
            if shot.is_some() && missing { incoming.recv().ok() } else { incoming.try_recv().ok() }
        };
        match next {
            Some(Done::Sky(i, sky)) => {
                let sky = *sky;
                builder.lights[i] = Some(Light {
                    sun: sky.sun,
                    lux: sky.lux,
                    air: images.add(sky.air),
                    clouds: images.add(sky.clouds),
                    diffuse: images.add(sky.diffuse),
                    shiny: images.add(sky.shiny),
                });
            }
            Some(Done::Set(id, set)) => {
                let (road, land) = *set;
                let mut chart = picture((CHART, CHART), 1, TextureFormat::R8Unorm, land.chart, 1);
                chart.sampler = wrap_around();
                builder.sets.insert(
                    id,
                    Set {
                        solid: [road.solid, land.things, land.woods].into_iter().flat_map(|s| s.squares(90.0)).map(|s| meshes.add(s.mesh())).collect(),
                        ground: land.ground.squares(260.0).into_iter().map(|s| meshes.add(s.mesh())).collect(),
                        glow: land.glow.some_mesh().map(|m| meshes.add(m)),
                        lamps: meshes.add(road.lamps.mesh()),
                        arrows: road.arrows.some_mesh().map(|m| meshes.add(m)),
                        gates: road.gates.into_iter().map(|g| meshes.add(g.mesh())).collect(),
                        pads: road.pads.some_mesh().map(|m| meshes.add(m)),
                        trees: land.trees,
                        rotors: land.rotors,
                        chart: images.add(chart),
                        chart_at: land.chart_at,
                    },
                );
            }
            None => break,
        }
    }
}

fn show(
    mut commands: Commands,
    mut builder: ResMut<Builder>,
    old: Query<Entity, With<Scenery>>,
    kit: Res<Kit>,
    library: Res<Library>,
    drive: Option<Res<Drive>>,
    mut now: ResMut<Now>,
    mut grounds: ResMut<Assets<Ground>>,
    mut seas: ResMut<Assets<Sea>>,
    mut skies: ResMut<Assets<SkyLook>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(entry) = drive.and_then(|d| library.entries[d.index].clone()) else {
        return;
    };
    let track = &*entry.track;
    if builder.shown == track.id {
        return;
    }
    let index = mood_of(track);
    let (Some(light), Some(set)) = (builder.lights[index].clone(), builder.sets.get(&track.id).cloned()) else {
        return;
    };
    builder.shown = track.id.clone();
    for e in &old {
        commands.entity(e).despawn();
    }
    let mood = &MOODS[index];
    let sun_dir = mood.sun_dir();
    // The eye gets used to warm light, so a low sun looks less orange than it is.
    let grey = light.sun.luminance();
    let sun = light.sun.mix(&LinearRgba::rgb(grey, grey, grey), 0.38);
    let curve = ColorGradingSection { gamma: 0.84, ..default() };
    *now = Now {
        sun: sun * (light.lux / EXPOSURE),
        sun_dir,
        lamps: mood.lamps,
        wet: mood.wet,
        dust: match track.ground.land {
            Land::Canyon => LinearRgba::rgb(0.66, 0.36, 0.20),
            Land::Winter => LinearRgba::rgb(0.86, 0.90, 0.96),
            Land::City => LinearRgba::rgb(0.42, 0.40, 0.37),
            _ => LinearRgba::rgb(0.40, 0.33, 0.23),
        },
        air: light.air.clone(),
        track: track.id.clone(),
        grading: ColorGrading {
            global: ColorGradingGlobal { exposure: 0.45, post_saturation: 1.22, temperature: -mood.cool, ..default() },
            shadows: curve,
            midtones: curve,
            highlights: curve,
        },
        around: EnvironmentMapLight {
            diffuse_map: light.diffuse.clone(),
            specular_map: light.shiny.clone(),
            intensity: EXPOSURE,
            ..default()
        },
    };

    let surface = Surface {
        look: Vec4::new(mood.wet, mood.haze, track.ground.land as i32 as f32, mood.lamps),
        air: light.air.clone(),
        detail: kit.detail.clone(),
    };
    let ground = grounds.add(Ground {
        base: StandardMaterial { perceptual_roughness: 0.7, reflectance: 0.45, fog_enabled: false, ..default() },
        extension: surface.clone(),
    });
    let leaves = [&kit.branch, &kit.twig].map(|picture| {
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
    for mesh in &set.solid {
        commands.spawn((Scenery, Mesh3d(mesh.clone()), MeshMaterial3d(ground.clone())));
    }
    for mesh in &set.ground {
        commands.spawn((Scenery, Mesh3d(mesh.clone()), MeshMaterial3d(ground.clone()), NotShadowCaster));
    }
    for (which, at, tall, turn) in &set.trees {
        commands.spawn((
            Scenery,
            Mesh3d(kit.trees[*which].clone()),
            MeshMaterial3d(leaves[(*which > 2) as usize].clone()),
            Transform::from_translation(*at).with_rotation(Quat::from_rotation_y(*turn)).with_scale(Vec3::splat(*tall)),
            // The simple tree inside it is there at any distance and throws the shadow.
            VisibilityRange::abrupt(0.0, 70.0),
            NotShadowCaster,
        ));
    }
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

    let mut set_glow = |handle: &Handle<StandardMaterial>, color: LinearRgba| {
        if let Some(mut material) = materials.get_mut(handle) {
            material.emissive = color * mood.lamps;
        }
    };
    set_glow(&kit.open, rgb(0.35, 0.80, 1.0) * 1.3);
    set_glow(&kit.taken, rgb(0.30, 0.95, 0.60) * 0.35);
    set_glow(&kit.lamps, rgb(1.0, 0.90, 0.74) * 1.2);
    set_glow(&kit.arrows, rgb(1.0, 0.24, 0.10) * 1.5);
    let mut glowing = |mesh: &Handle<Mesh>, material: &Handle<StandardMaterial>| {
        commands.spawn((Scenery, Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), NotShadowCaster)).id()
    };
    glowing(&set.lamps, &kit.lamps);
    if let Some(glow) = &set.glow {
        glowing(glow, &kit.lamps);
    }
    if let Some(arrows) = &set.arrows {
        glowing(arrows, &kit.arrows);
    }
    if let Some(pads) = &set.pads {
        commands.spawn((Scenery, Mesh3d(pads.clone()), MeshMaterial3d(kit.pads.clone()), NotShadowCaster));
    }
    for (gate, mesh) in set.gates.iter().enumerate() {
        for seat in 0..SEATS {
            commands.spawn((
                Scenery,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(kit.open.clone()),
                NotShadowCaster,
                Board { gate, seat },
                RenderLayers::layer(seat + 1),
            ));
        }
    }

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
        MeshMaterial3d(seas.add(Sea {
            air: light.air.clone(),
            clouds: light.clouds.clone(),
            sun: now.sun,
            sun_dir: sun_dir.extend(0.0),
            deep: mood.deep,
            shallow: mood.shallow,
            chart_at: set.chart_at.extend(mood.haze),
            detail: kit.detail.clone(),
            chart: set.chart.clone(),
        })),
        NotShadowCaster,
    ));
    commands.spawn((
        Scenery,
        FloatAlong,
        Mesh3d(kit.dome.clone()),
        // Seen from the inside.
        Transform::from_scale(Vec3::new(-1.0, 1.0, 1.0)),
        MeshMaterial3d(skies.add(SkyLook { air: light.air, clouds: light.clouds, sun: now.sun, sun_dir: sun_dir.extend(0.0) })),
        NotShadowCaster,
    ));
}

/// Gives every view the light and the colours of the track.
fn tint(mut commands: Commands, now: Res<Now>, eyes: Query<(Entity, Ref<Eye>)>) {
    for (e, eye) in &eyes {
        if (now.is_changed() || eye.is_added()) && !now.track.is_empty() {
            commands.entity(e).insert((now.grading.clone(), now.around.clone()));
        }
    }
}

/// Every view draws its own shadows, so with several they reach less far.
fn shadows(
    mut commands: Commands,
    seats: Query<&Seat>,
    lights: Query<(Entity, Ref<DirectionalLight>)>,
    mut was: Local<usize>,
) {
    let count = seats.iter().len();
    for (e, light) in &lights {
        if *was != count || light.is_added() {
            commands.entity(e).insert(
                CascadeShadowConfigBuilder {
                    num_cascades: if count > 1 { 1 } else { 2 },
                    maximum_distance: if count > 1 { 70.0 } else { 150.0 },
                    first_cascade_far_bound: if count > 1 { 70.0 } else { 20.0 },
                    ..default()
                }
                .build(),
            );
        }
    }
    *was = count;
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
