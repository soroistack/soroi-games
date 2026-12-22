//! Builds what you see of a track: the road, its gates and pads, and the sea and islands around it.

use bevy::asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat};
use bevy::shader::ShaderRef;
use tenths_sim::track::{HALF_WIDTH, Node, PAD_HALF, PAD_LEN, Spot, THICKNESS, Track, WALL_HEIGHT};

use crate::game::{Drive, Moved, TrackChanged};
use crate::library::Library;
use crate::shape::{Shape, rgb, ring};

/// Metres of road one tile of the asphalt picture covers.
const GRAIN: f32 = 4.0;
const WALL: f32 = tenths_sim::collide::WALL_THICKNESS as f32;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "sea.wesl");
        app.add_plugins(MaterialPlugin::<Sea>::default())
            .add_systems(PreUpdate, build.after(Moved))
            .add_systems(Update, (light_gates, float_along));
    }
}

/// The light and colours of a time of day.
#[derive(Clone, Copy)]
pub struct Mood {
    pub horizon: LinearRgba,
    zenith: LinearRgba,
    sun: LinearRgba,
    lux: f32,
    /// Where the sun stands: turn and height in degrees.
    sun_at: (f32, f32),
    ambient: LinearRgba,
    ambient_light: f32,
    deep: LinearRgba,
    shallow: LinearRgba,
}

fn moods() -> [Mood; 5] {
    [
        // Clear morning.
        Mood {
            horizon: rgb(0.80, 0.90, 0.95),
            zenith: rgb(0.24, 0.52, 0.80),
            sun: rgb(1.0, 0.94, 0.84),
            lux: 9000.0,
            sun_at: (35.0, 38.0),
            ambient: rgb(0.84, 0.91, 1.0),
            ambient_light: 1710.0,
            deep: rgb(0.03, 0.27, 0.36),
            shallow: rgb(0.14, 0.52, 0.56),
        },
        // Low sun, long shadows.
        Mood {
            horizon: rgb(0.98, 0.80, 0.62),
            zenith: rgb(0.33, 0.47, 0.70),
            sun: rgb(1.0, 0.77, 0.52),
            lux: 9500.0,
            sun_at: (-50.0, 19.0),
            ambient: rgb(0.88, 0.87, 0.98),
            ambient_light: 1615.0,
            deep: rgb(0.06, 0.24, 0.34),
            shallow: rgb(0.24, 0.46, 0.52),
        },
        // Soft haze after rain.
        Mood {
            horizon: rgb(0.85, 0.88, 0.87),
            zenith: rgb(0.55, 0.66, 0.73),
            sun: rgb(1.0, 0.97, 0.92),
            lux: 6000.0,
            sun_at: (120.0, 48.0),
            ambient: rgb(0.88, 0.94, 1.0),
            ambient_light: 2470.0,
            deep: rgb(0.13, 0.31, 0.35),
            shallow: rgb(0.30, 0.50, 0.50),
        },
        // Northern summer night: the sun only just under way.
        Mood {
            horizon: rgb(0.96, 0.70, 0.66),
            zenith: rgb(0.28, 0.31, 0.56),
            sun: rgb(1.0, 0.70, 0.60),
            lux: 6500.0,
            sun_at: (15.0, 14.0),
            ambient: rgb(0.86, 0.83, 1.0),
            ambient_light: 1710.0,
            deep: rgb(0.10, 0.17, 0.33),
            shallow: rgb(0.30, 0.38, 0.54),
        },
        // Hard noon.
        Mood {
            horizon: rgb(0.70, 0.87, 0.93),
            zenith: rgb(0.11, 0.42, 0.74),
            sun: rgb(1.0, 0.98, 0.94),
            lux: 11000.0,
            sun_at: (-20.0, 58.0),
            ambient: rgb(0.82, 0.90, 1.0),
            ambient_light: 1615.0,
            deep: rgb(0.01, 0.26, 0.40),
            shallow: rgb(0.08, 0.56, 0.62),
        },
    ]
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Sea {
    #[uniform(0)]
    deep: LinearRgba,
    #[uniform(1)]
    shallow: LinearRgba,
    #[uniform(2)]
    horizon: LinearRgba,
    #[uniform(3)]
    zenith: LinearRgba,
    #[uniform(4)]
    sun: LinearRgba,
    /// Towards the sun.
    #[uniform(5)]
    sun_dir: Vec4,
}

impl Material for Sea {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("sea.wesl")).with_source("embedded"),
        )
    }
}

/// Everything that belongs to one track.
#[derive(Component)]
struct Scenery;

/// The lamps of the nth gate.
#[derive(Component)]
struct Lamps(usize);

/// Stays under or around the camera: the sea and the sky.
#[derive(Component)]
struct FloatAlong;

#[derive(Resource)]
struct GateLook {
    open: Handle<StandardMaterial>,
    taken: Handle<StandardMaterial>,
}

const CREAM: fn() -> LinearRgba = || rgb(0.93, 0.90, 0.83);
const CORAL: fn() -> LinearRgba = || rgb(0.93, 0.33, 0.24);
const CONCRETE: fn() -> LinearRgba = || rgb(0.66, 0.67, 0.67);

#[allow(clippy::too_many_arguments)]
fn build(
    mut commands: Commands,
    mut changed: MessageReader<TrackChanged>,
    old: Query<Entity, With<Scenery>>,
    library: Res<Library>,
    drive: Option<Res<Drive>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut seas: ResMut<Assets<Sea>>,
    mut images: ResMut<Assets<Image>>,
    mut fog: Query<(&mut DistanceFog, &mut Camera), With<Camera3d>>,
    mut asphalt: Local<Option<Handle<Image>>>,
) {
    if changed.read().last().is_none() {
        return;
    }
    let Some(entry) = drive.and_then(|d| library.entries[d.index].clone()) else {
        return;
    };
    for e in &old {
        commands.entity(e).despawn();
    }
    let track = &*entry.track;
    let mood = moods()[(track.seed + 4) as usize % 5];
    let paint = materials.add(StandardMaterial {
        perceptual_roughness: 0.85,
        reflectance: 0.3,
        ..default()
    });
    let road = materials.add(StandardMaterial {
        base_color_texture: Some(
            asphalt
                .get_or_insert_with(|| images.add(asphalt_image()))
                .clone(),
        ),
        perceptual_roughness: 0.78,
        reflectance: 0.35,
        ..default()
    });
    let glow = |color: LinearRgba, strength: f32| StandardMaterial {
        base_color: color.into(),
        emissive: color * strength,
        perceptual_roughness: 0.6,
        ..default()
    };

    commands.spawn((
        Scenery,
        Mesh3d(meshes.add(road_mesh(track))),
        MeshMaterial3d(road),
    ));
    commands.spawn((
        Scenery,
        Mesh3d(meshes.add(structure_mesh(track))),
        MeshMaterial3d(paint.clone()),
    ));
    let lime = materials.add(glow(rgb(0.80, 0.98, 0.22), 5.0));
    for pad in &track.pads {
        commands.spawn((
            Scenery,
            Mesh3d(meshes.add(pad_arrows(pad))),
            MeshMaterial3d(lime.clone()),
            NotShadowCaster,
        ));
    }

    let look = GateLook {
        open: materials.add(glow(rgb(0.35, 0.80, 1.0), 6.0)),
        taken: materials.add(glow(rgb(0.45, 0.50, 0.52), 0.0)),
    };
    let last = track.gates.len() - 1;
    for (i, gate) in track.gates.iter().enumerate() {
        let (frame, lamps) = arch(gate, i == last);
        commands.spawn((
            Scenery,
            Mesh3d(meshes.add(frame)),
            MeshMaterial3d(paint.clone()),
        ));
        commands.spawn((
            Scenery,
            Lamps(i),
            Mesh3d(meshes.add(lamps)),
            MeshMaterial3d(look.open.clone()),
            NotShadowCaster,
        ));
    }
    commands.insert_resource(look);

    commands.spawn((
        Scenery,
        Mesh3d(meshes.add(islands(track))),
        MeshMaterial3d(paint.clone()),
    ));
    commands.spawn((
        Scenery,
        Mesh3d(meshes.add(clouds(track.seed))),
        MeshMaterial3d(paint),
        NotShadowCaster,
    ));

    let (turn, height) = (mood.sun_at.0.to_radians(), mood.sun_at.1.to_radians());
    let sun_dir = Vec3::new(
        turn.sin() * height.cos(),
        height.sin(),
        -turn.cos() * height.cos(),
    );
    commands.spawn((
        Scenery,
        DirectionalLight {
            color: mood.sun.into(),
            illuminance: mood.lux,
            shadow_maps_enabled: true,
            shadow_normal_bias: 1.2,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            maximum_distance: 190.0,
            first_cascade_far_bound: 22.0,
            ..default()
        }
        .build(),
        Transform::from_translation(sun_dir * 100.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // Light the sea throws back up. Without it loops and undersides go black.
    commands.spawn((
        Scenery,
        DirectionalLight {
            color: mood.horizon.into(),
            illuminance: mood.lux * 0.22,
            ..default()
        },
        Transform::from_translation(Vec3::new(-sun_dir.x, -0.8, -sun_dir.z))
            .looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.insert_resource(GlobalAmbientLight {
        color: mood.ambient.into(),
        brightness: mood.ambient_light,
        ..default()
    });
    commands.spawn((
        Scenery,
        FloatAlong,
        Mesh3d(meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(4000.0)))),
        MeshMaterial3d(seas.add(Sea {
            deep: mood.deep,
            shallow: mood.shallow,
            horizon: mood.horizon,
            zenith: mood.zenith,
            sun: mood.sun,
            sun_dir: sun_dir.extend(0.0),
        })),
        NotShadowCaster,
        NotShadowReceiver,
    ));
    commands.spawn((
        Scenery,
        FloatAlong,
        Mesh3d(meshes.add(sky(&mood, sun_dir))),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            ..default()
        })),
        NotShadowCaster,
        NotShadowReceiver,
    ));
    for (mut fog, mut camera) in &mut fog {
        fog.color = mood.horizon.into();
        fog.directional_light_color = (mood.sun * 0.35).with_alpha(1.0).into();
        fog.directional_light_exponent = 12.0;
        fog.falloff = FogFalloff::ExponentialSquared { density: 0.00115 };
        camera.clear_color = ClearColorConfig::Custom(mood.horizon.into());
    }
}

fn light_gates(
    drive: Option<Res<Drive>>,
    look: Option<Res<GateLook>>,
    mut lamps: Query<(&Lamps, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let (Some(drive), Some(look)) = (drive, look) else {
        return;
    };
    for (lamp, mut material) in &mut lamps {
        let want = if drive.race.taken(lamp.0) {
            &look.taken
        } else {
            &look.open
        };
        if material.0 != *want {
            material.0 = want.clone();
        }
    }
}

fn float_along(
    camera: Single<&Transform, (With<Camera3d>, Without<FloatAlong>)>,
    mut floats: Query<&mut Transform, With<FloatAlong>>,
) {
    for mut t in &mut floats {
        t.translation = Vec3::new(camera.translation.x, 0.0, camera.translation.z);
    }
}

fn at(n: &Node, side: f32, high: f32) -> Vec3 {
    (n.pos + n.right() * side as f64 + n.up * high as f64).as_vec3()
}

fn is_curve(track: &Track, node: usize) -> bool {
    let n = &track.nodes;
    let (a, b) = (
        n[node.saturating_sub(3)].fwd,
        n[(node + 3).min(n.len() - 1)].fwd,
    );
    a.x * b.x + a.z * b.z < 0.9995 * (a.x * a.x + a.z * a.z).sqrt() * (b.x * b.x + b.z * b.z).sqrt()
}

/// The top of the road. Each block has its own shade of asphalt, so you see the track is made of blocks.
fn road_mesh(track: &Track) -> Mesh {
    let mut shape = Shape::default();
    let kerb = 0.55;
    let mut length = 0.0;
    for (i, pair) in track.nodes.windows(2).enumerate() {
        let (a, b) = (&pair[0], &pair[1]);
        let step = a.pos.distance(b.pos) as f32;
        length += step;
        if !b.road {
            continue;
        }
        let up = [
            a.up.as_vec3(),
            a.up.as_vec3(),
            b.up.as_vec3(),
            b.up.as_vec3(),
        ];
        let (ha, hb) = (a.half as f32, b.half as f32);
        let mut strip = |la: f32, ra: f32, lb: f32, rb: f32, high: f32, color: LinearRgba| {
            let v = [length - step, length].map(|l| l / GRAIN);
            shape.smooth_quad(
                [
                    at(a, la, high),
                    at(a, ra, high),
                    at(b, rb, high),
                    at(b, lb, high),
                ],
                up,
                [
                    Vec2::new(la / GRAIN, v[0]),
                    Vec2::new(ra / GRAIN, v[0]),
                    Vec2::new(rb / GRAIN, v[1]),
                    Vec2::new(lb / GRAIN, v[1]),
                ],
                color,
            );
        };
        let shade = [0.44, 0.47, 0.455][b.block % 3];
        let seam = a.block != b.block;
        let asphalt = if seam {
            rgb(0.30, 0.31, 0.33)
        } else {
            rgb(shade, shade + 0.012, shade + 0.03)
        };
        // Warning bars on the way up to a jump.
        let ahead = track.nodes[i + 1..(i + 22).min(track.nodes.len())]
            .iter()
            .any(|n| n.fly.is_some());
        let bar = ahead && (length / 3.0) as i32 % 2 == 0;
        let strips = 6;
        for s in 0..strips {
            let (l, r) = (
                -1.0 + 2.0 * s as f32 / strips as f32,
                -1.0 + 2.0 * (s + 1) as f32 / strips as f32,
            );
            let (ia, ib) = (ha - kerb, hb - kerb);
            let color = if bar { rgb(0.90, 0.72, 0.30) } else { asphalt };
            strip(l * ia, r * ia, l * ib, r * ib, 0.0, color);
        }
        if !ahead && length % 9.0 < 3.0 {
            strip(-0.13, 0.13, -0.13, 0.13, 0.03, CREAM());
        }
        let red =
            (is_curve(track, i) || b.half < HALF_WIDTH - 0.2) && (length / 2.4) as i32 % 2 == 0;
        let color = if red { CORAL() } else { CREAM() };
        strip(-ha, -ha + kerb, -hb, -hb + kerb, 0.0, color);
        strip(ha - kerb, ha, hb - kerb, hb, 0.0, color);
    }
    let start = &track.start;
    checkers(&mut shape, start, 2);
    checkers(&mut shape, &track.gates[track.gates.len() - 1], 4);
    shape.mesh()
}

fn checkers(shape: &mut Shape, line: &Spot, rows: usize) {
    let (p, f, r, u) = (
        line.pos.as_vec3(),
        line.fwd.as_vec3(),
        line.right().as_vec3(),
        line.up.as_vec3(),
    );
    let columns = 20;
    let w = (line.half as f32 - 0.55) * 2.0 / columns as f32;
    for row in 0..rows {
        for c in 0..columns {
            let color = if (row + c) % 2 == 0 {
                rgb(0.95, 0.94, 0.90)
            } else {
                rgb(0.10, 0.10, 0.12)
            };
            let q = p
                + u * 0.012
                + f * (row as f32 - rows as f32 / 2.0) * w
                + r * (c as f32 - columns as f32 / 2.0) * w;
            shape.smooth_quad(
                [q, q + r * w, q + r * w + f * w, q + f * w],
                [u; 4],
                [Vec2::splat(0.3); 4],
                color,
            );
        }
    }
}

/// Everything solid around the road surface: sides, underside, walls and pillars.
fn structure_mesh(track: &Track) -> Mesh {
    let mut shape = Shape::default();
    let d = -THICKNESS as f32;
    let nodes = &track.nodes;
    let mut length = 0.0;
    for (i, pair) in nodes.windows(2).enumerate() {
        let (a, b) = (&pair[0], &pair[1]);
        length += a.pos.distance(b.pos) as f32;
        if !b.road {
            continue;
        }
        let (ha, hb) = (a.half as f32, b.half as f32);
        // A keel under the middle, so the road looks like it can carry itself.
        let keel = [
            at(a, ha * 0.35, d - 0.9),
            at(a, -ha * 0.35, d - 0.9),
            at(b, -hb * 0.35, d - 0.9),
            at(b, hb * 0.35, d - 0.9),
        ];
        let dark = rgb(0.50, 0.52, 0.54);
        shape.quad(keel, dark);
        shape.quad([keel[1], at(a, -ha, d), at(b, -hb, d), keel[2]], dark);
        shape.quad([at(a, ha, d), keel[0], keel[3], at(b, hb, d)], dark);
        // The ends of the road at a jump.
        let starts = i == 0 || !a.road;
        let ends = i + 2 == nodes.len() || !nodes[i + 2].road;
        if starts {
            shape.quad(
                [at(a, -ha, d), at(a, ha, d), at(a, ha, 0.0), at(a, -ha, 0.0)],
                CORAL(),
            );
            shape.quad([keel[1], keel[0], at(a, ha, d), at(a, -ha, d)], dark);
        }
        if ends {
            shape.quad(
                [at(b, hb, d), at(b, -hb, d), at(b, -hb, 0.0), at(b, hb, 0.0)],
                CORAL(),
            );
            shape.quad([keel[3], keel[2], at(b, -hb, d), at(b, hb, d)], dark);
        }

        let curve = is_curve(track, i);
        for (w, side) in b.walls.into_iter().zip([-1.0f32, 1.0]) {
            let mut face = |p: [Vec3; 4], color: LinearRgba| {
                shape.quad(
                    if side < 0.0 {
                        p
                    } else {
                        [p[3], p[2], p[1], p[0]]
                    },
                    color,
                )
            };
            let (ia, ib) = (side * ha, side * hb);
            if !w {
                face(
                    [at(a, ia, 0.0), at(b, ib, 0.0), at(b, ib, d), at(a, ia, d)],
                    CONCRETE(),
                );
                continue;
            }
            let (oa, ob) = (ia + side * WALL, ib + side * WALL);
            let h = WALL_HEIGHT as f32;
            // Dashes on the walls of a corner, so its shape reads from far away.
            let dash = curve && (length / 4.0) as i32 % 2 == 0;
            let color = if dash { CORAL() } else { CREAM() };
            face(
                [at(a, ia, 0.0), at(b, ib, 0.0), at(b, ib, h), at(a, ia, h)],
                color,
            );
            face(
                [at(a, ia, h), at(b, ib, h), at(b, ob, h), at(a, oa, h)],
                color,
            );
            face(
                [at(a, oa, h), at(b, ob, h), at(b, ob, d), at(a, oa, d)],
                CONCRETE(),
            );
            let had = i > 0 && a.road && a.walls[(side > 0.0) as usize];
            if !had {
                shape.quad(end_cap(a, ia, oa, h, d, false), color);
            }
            let has = nodes
                .get(i + 2)
                .is_some_and(|n| n.road && n.walls[(side > 0.0) as usize]);
            if !has {
                shape.quad(end_cap(b, ib, ob, h, d, true), color);
            }
        }
    }
    pillars(&mut shape, track);
    shape.mesh()
}

fn end_cap(n: &Node, inner: f32, outer: f32, h: f32, d: f32, front: bool) -> [Vec3; 4] {
    let (l, r) = (inner.min(outer), inner.max(outer));
    let p = [at(n, l, d), at(n, r, d), at(n, r, h), at(n, l, h)];
    if front { [p[1], p[0], p[3], p[2]] } else { p }
}

fn pillars(shape: &mut Shape, track: &Track) {
    let nodes = &track.nodes;
    for i in (12..nodes.len()).step_by(30) {
        let n = &nodes[i];
        if !n.road || n.up.y < 0.75 || n.fly.is_some() {
            continue;
        }
        let in_the_way = nodes.iter().any(|o| {
            let d = o.pos - n.pos;
            d.y < -4.0 && d.x * d.x + d.z * d.z < 12.0 * 12.0
        });
        if in_the_way {
            continue;
        }
        let top = at(n, 0.0, -THICKNESS as f32 - 0.8);
        let foot = Vec3::new(top.x, -1.0, top.z);
        let wide = n.half as f32 * 0.34;
        let turn = -(n.fwd.x as f32).atan2(-n.fwd.z as f32);
        let rings: Vec<Vec<Vec3>> = [(0.0, 1.5), (0.55, 1.15), (0.9, 1.35), (1.0, wide)]
            .into_iter()
            .map(|(t, r)| ring(foot.lerp(top, t), r, 8, turn))
            .collect();
        for pair in rings.windows(2) {
            shape.band(&pair[0], &pair[1], |_| CONCRETE());
        }
        // Foam where it stands in the water.
        let foam = ring(Vec3::new(foot.x, 0.05, foot.z), 2.6, 10, i as f32);
        shape.fan(&foam, Vec3::new(foot.x, 0.12, foot.z), |_| {
            rgb(0.85, 0.93, 0.93)
        });
    }
}

/// Three arrows that point the way.
fn pad_arrows(pad: &Spot) -> Mesh {
    let mut shape = Shape::default();
    let (p, f, r, u) = (
        pad.pos.as_vec3(),
        pad.fwd.as_vec3(),
        pad.right().as_vec3(),
        pad.up.as_vec3(),
    );
    let (half, len) = (PAD_HALF as f32, PAD_LEN as f32);
    let white = LinearRgba::WHITE;
    for i in 0..4 {
        let back = p + u * 0.03 + f * (-len / 2.0 + i as f32 * len / 4.0);
        let (thick, tip) = (1.5, 1.4);
        for side in [-1.0, 1.0] {
            let (outer, inner) = (back + r * side * half, back + f * tip);
            let q = [outer, inner, inner + f * thick, outer + f * thick];
            shape.quad(
                if side < 0.0 {
                    q
                } else {
                    [q[1], q[0], q[3], q[2]]
                },
                white,
            );
        }
    }
    shape.mesh()
}

/// The frame of a gate and, apart from it, its lamps.
fn arch(gate: &Spot, finish: bool) -> (Mesh, Mesh) {
    let turn = Transform::from_translation(gate.pos.as_vec3())
        .looking_to(gate.fwd.as_vec3(), gate.up.as_vec3());
    let place = |x: f32, y: f32, z: f32| turn * Transform::from_xyz(x, y, z);
    let (mut frame, mut lamps) = (Shape::default(), Shape::default());
    let half = gate.half as f32 + 1.3;
    let steel = rgb(0.20, 0.23, 0.27);
    for side in [-1.0, 1.0] {
        let lean = Transform::from_rotation(Quat::from_rotation_z(side * 0.12));
        frame.cuboid(
            place(side * half, 2.9, 0.0) * lean,
            Vec3::new(0.55, 7.6, 1.1),
            steel,
        );
        lamps.cuboid(
            place(side * (half - 0.33), 2.9, 0.0) * lean,
            Vec3::new(0.12, 6.0, 0.5),
            LinearRgba::WHITE,
        );
    }
    let wide = half * 2.0 - 0.6;
    frame.cuboid(place(0.0, 6.9, 0.0), Vec3::new(wide, 1.5, 0.9), steel);
    if finish {
        let columns = 16;
        let w = (wide - 0.4) / columns as f32;
        for c in 0..columns {
            for row in 0..2 {
                let color = if (c + row) % 2 == 0 {
                    CREAM()
                } else {
                    rgb(0.08, 0.08, 0.10)
                };
                let x = (c as f32 + 0.5) * w - (wide - 0.4) / 2.0;
                frame.cuboid(
                    place(x, 6.6 + row as f32 * 0.6, 0.47),
                    Vec3::new(w, 0.6, 0.05),
                    color,
                );
            }
        }
        lamps.cuboid(
            place(0.0, 6.1, 0.35),
            Vec3::new(wide - 0.4, 0.12, 0.2),
            LinearRgba::WHITE,
        );
    } else {
        lamps.cuboid(
            place(0.0, 6.9, 0.47),
            Vec3::new(wide - 1.0, 0.4, 0.06),
            LinearRgba::WHITE,
        );
    }
    (frame.mesh(), lamps.mesh())
}

/// Limestone islands with grass and pines, clear of the road.
fn islands(track: &Track) -> Mesh {
    let mut dice = fastrand::Rng::with_seed(track.seed ^ 0x15_1a_4d);
    let mut shape = Shape::default();
    let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
    for n in &track.nodes {
        let p = Vec2::new(n.pos.x as f32, n.pos.z as f32);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let mut placed: Vec<(Vec2, f32)> = Vec::new();
    for tries in 0..600 {
        if placed.len() >= 26 {
            break;
        }
        // Near ones first, then a ring of bigger ones further out.
        let far = placed.len() >= 14;
        let reach = if far { 520.0 } else { 110.0 };
        let radius = if far {
            40.0 + dice.f32() * 70.0
        } else {
            9.0 + dice.f32() * 26.0
        };
        let p = lo - reach + (hi - lo + reach * 2.0) * Vec2::new(dice.f32(), dice.f32());
        let clear = track.nodes.iter().step_by(4).all(|n| {
            let gap = if n.pos.y < 26.0 { 20.0 } else { 14.0 };
            Vec2::new(n.pos.x as f32, n.pos.z as f32).distance(p) > radius * 1.25 + gap
        });
        let apart = placed
            .iter()
            .all(|(q, r)| q.distance(p) > (radius + r) * 1.1);
        if clear && apart && (tries > 300 || !far || placed.len() > 13) {
            placed.push((p, radius));
            let lighthouse = placed.len() == 3;
            island(
                &mut shape,
                &mut dice,
                Vec3::new(p.x, 0.0, p.y),
                radius,
                lighthouse,
            );
        }
    }
    for _ in 0..5 {
        let p = lo - 60.0 + (hi - lo + 120.0) * Vec2::new(dice.f32(), dice.f32());
        if placed.iter().all(|(q, r)| q.distance(p) > r * 1.3 + 8.0) {
            boat(
                &mut shape,
                Vec3::new(p.x, 0.0, p.y),
                dice.f32() * 6.0,
                if dice.bool() { CORAL() } else { CREAM() },
            );
        }
    }
    shape.mesh()
}

fn island(
    shape: &mut Shape,
    dice: &mut fastrand::Rng,
    center: Vec3,
    radius: f32,
    lighthouse: bool,
) {
    let count = 13 + (radius / 8.0) as usize;
    let edge: Vec<f32> = (0..count).map(|_| 0.78 + dice.f32() * 0.36).collect();
    let outline = |scale: f32, y: f32, jitter: &mut fastrand::Rng| -> Vec<Vec3> {
        ring(center, 1.0, count, 0.0)
            .into_iter()
            .zip(&edge)
            .map(|(p, e)| {
                let out = p - center;
                center + out * radius * scale * e * (0.985 + jitter.f32() * 0.03) + Vec3::Y * y
            })
            .collect()
    };
    let foam = outline(1.13, 0.06, dice);
    shape.fan(&foam, center + Vec3::Y * 0.1, |_| rgb(0.78, 0.90, 0.90));
    let layers = 2 + dice.usize(0..3);
    let mut y = -1.0;
    let mut scale = 1.04;
    let mut low = outline(scale, y, dice);
    for layer in 0..layers {
        let pale = if layer % 2 == 0 {
            rgb(0.80, 0.76, 0.67)
        } else {
            rgb(0.68, 0.64, 0.57)
        };
        y += 1.6 + dice.f32() * 2.4;
        let high = outline(scale - 0.03, y, dice);
        let tones: Vec<f32> = (0..count).map(|_| 0.9 + dice.f32() * 0.2).collect();
        shape.band(&low, &high, |i| (pale * tones[i]).with_alpha(1.0));
        scale -= 0.05 + dice.f32() * 0.05;
        let next = outline(scale, y + 0.15, dice);
        shape.band(&high, &next, |_| rgb(0.74, 0.72, 0.60));
        low = next;
    }
    let y = y + 0.15;
    let top = outline(scale - 0.12, y + 0.9, dice);
    let greens: Vec<f32> = (0..count).map(|_| 0.85 + dice.f32() * 0.3).collect();
    let grass = rgb(0.50, 0.62, 0.32);
    shape.band(&low, &top, |i| (grass * greens[i]).with_alpha(1.0));
    shape.fan(&top, center + Vec3::Y * (y + 1.4), |i| {
        (grass * greens[(i + 3) % count]).with_alpha(1.0)
    });
    let ground = y + 0.7;
    if lighthouse {
        tower(shape, center + Vec3::Y * ground);
    }
    let trees = (radius * 0.55) as usize;
    for _ in 0..trees {
        let (a, r) = (
            dice.f32() * 6.3,
            dice.f32().sqrt() * radius * (scale - 0.28) * 0.85,
        );
        let p = center + Vec3::new(a.cos() * r, ground, a.sin() * r);
        if !lighthouse || r > 5.0 {
            pine(shape, dice, p);
        }
    }
}

fn pine(shape: &mut Shape, dice: &mut fastrand::Rng, p: Vec3) {
    let tall = 4.5 + dice.f32() * 5.0;
    let tone = 0.75 + dice.f32() * 0.5;
    let green = (rgb(0.16, 0.36, 0.28) * tone).with_alpha(1.0);
    let trunk = ring(p - Vec3::Y * 0.6, 0.22, 5, 0.0);
    shape.fan(&trunk, p + Vec3::Y * tall * 0.6, |_| rgb(0.42, 0.29, 0.22));
    for (low, high, wide) in [(0.18, 0.62, 0.27), (0.42, 0.82, 0.20), (0.64, 1.0, 0.13)] {
        let skirt = ring(p + Vec3::Y * tall * low, tall * wide, 6, dice.f32());
        shape.fan(&skirt, p + Vec3::Y * tall * high, |_| green);
        let under: Vec<Vec3> = skirt.iter().rev().copied().collect();
        shape.fan(&under, p + Vec3::Y * tall * (low + 0.05), |_| {
            (green * 0.6).with_alpha(1.0)
        });
    }
}

fn tower(shape: &mut Shape, p: Vec3) {
    let mut low = ring(p - Vec3::Y, 2.6, 10, 0.0);
    for i in 1..=5 {
        let high = ring(p + Vec3::Y * i as f32 * 3.6, 2.6 - i as f32 * 0.22, 10, 0.0);
        shape.band(&low, &high, |_| if i % 2 == 0 { CORAL() } else { CREAM() });
        low = high;
    }
    let deck = p + Vec3::Y * 18.0;
    shape.band(
        &ring(deck, 2.1, 10, 0.0),
        &ring(deck + Vec3::Y * 0.4, 2.1, 10, 0.0),
        |_| rgb(0.2, 0.23, 0.27),
    );
    shape.fan(
        &ring(deck + Vec3::Y * 0.4, 2.1, 10, 0.0),
        deck + Vec3::Y * 0.4,
        |_| rgb(0.2, 0.23, 0.27),
    );
    shape.band(
        &ring(deck, 1.1, 8, 0.0),
        &ring(deck + Vec3::Y * 2.2, 1.1, 8, 0.0),
        |_| rgb(1.0, 0.95, 0.75),
    );
    shape.fan(
        &ring(deck + Vec3::Y * 2.2, 1.6, 8, 0.0),
        deck + Vec3::Y * 3.6,
        |_| CORAL(),
    );
}

fn boat(shape: &mut Shape, p: Vec3, turn: f32, sail: LinearRgba) {
    let t = Transform::from_translation(p).with_rotation(Quat::from_rotation_y(turn));
    let v = |x: f32, y: f32, z: f32| t * Vec3::new(x, y, z);
    let hull = [
        v(-0.7, -0.3, 2.2),
        v(0.7, -0.3, 2.2),
        v(0.25, -0.3, -2.4),
        v(-0.25, -0.3, -2.4),
        v(-1.1, 0.8, 2.6),
        v(1.1, 0.8, 2.6),
        v(0.2, 1.0, -3.4),
        v(-0.2, 1.0, -3.4),
    ];
    shape.hexa(hull, rgb(0.90, 0.88, 0.84));
    for (z0, z1, tall) in [(0.2, 2.3, 8.0), (-0.1, -3.0, 6.4)] {
        let cloth = [v(0.0, 1.4, z0), v(0.0, 1.4, z1), v(0.0, tall, z0)];
        shape.triangle(cloth, sail);
        shape.triangle([cloth[0], cloth[2], cloth[1]], sail);
    }
}

fn clouds(seed: u64) -> Mesh {
    let mut dice = fastrand::Rng::with_seed(seed ^ 0xc10d);
    let mut shape = Shape::default();
    for _ in 0..34 {
        let (a, r) = (dice.f32() * 6.3, 350.0 + dice.f32() * 1100.0);
        let base = Vec3::new(a.cos() * r, 130.0 + dice.f32() * 130.0, a.sin() * r);
        let turn = dice.f32() * 3.0;
        for i in 0..4 + dice.usize(0..3) {
            let along = (i as f32 - 2.5) * 17.0;
            let c = base + Vec3::new(turn.cos() * along, dice.f32() * 5.0, turn.sin() * along);
            let size = 13.0 + dice.f32() * 13.0;
            let rings: Vec<Vec<Vec3>> = [(-0.25, 0.75), (0.0, 1.0), (0.35, 0.85), (0.6, 0.45)]
                .into_iter()
                .map(|(h, w)| ring(c + Vec3::Y * size * h, size * w, 7, i as f32))
                .collect();
            let white = rgb(0.98, 0.98, 0.98);
            for pair in rings.windows(2) {
                shape.band(&pair[0], &pair[1], |_| white);
            }
            shape.fan(&rings[3], c + Vec3::Y * size * 0.68, |_| white);
            let under: Vec<Vec3> = rings[0].iter().rev().copied().collect();
            shape.fan(&under, c - Vec3::Y * size * 0.27, |_| white);
        }
    }
    shape.mesh()
}

fn sky(mood: &Mood, sun_dir: Vec3) -> Mesh {
    const R: f32 = 2600.0;
    let mut mesh = Sphere::new(R).mesh().uv(96, 64);
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        unreachable!("sphere meshes have positions");
    };
    let colors: Vec<[f32; 4]> = positions
        .iter()
        .map(|p| {
            let dir = Vec3::from_array(*p) / R;
            let sky = mood.horizon.mix(&mood.zenith, dir.y.max(0.0).powf(0.55));
            let near = dir.dot(sun_dir).max(0.0);
            let c = sky + mood.sun * (near.powi(6) * 0.22 + near.powi(60) * 0.8);
            c.with_alpha(1.0).to_f32_array()
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh
}

/// Fine grain with darker lanes where cars drive, in all sizes down to one pixel so it does not shimmer far away.
fn asphalt_image() -> Image {
    const SIZE: usize = 256;
    let mut dice = fastrand::Rng::with_seed(7);
    let mut level: Vec<f32> = (0..SIZE * SIZE).map(|_| 0.80 + dice.f32() * 0.17).collect();
    // Pebbles and long streaks along the road.
    for _ in 0..3000 {
        let (x, y, light) = (
            dice.usize(0..SIZE),
            dice.usize(0..SIZE),
            if dice.bool() { 1.0 } else { 0.70 },
        );
        for (dx, dy) in [(0, 0), (1, 0)] {
            level[(y + dy) % SIZE * SIZE + (x + dx) % SIZE] = light;
        }
    }
    for _ in 0..90 {
        let (x, y, len, dark) = (
            dice.usize(0..SIZE),
            dice.usize(0..SIZE),
            dice.usize(20..120),
            0.86 + dice.f32() * 0.1,
        );
        for k in 0..len {
            level[(y + k) % SIZE * SIZE + x] *= dark;
        }
    }
    let mut data = Vec::new();
    let (mut size, mut levels) = (SIZE, 0);
    loop {
        for v in &level {
            let b = (v.clamp(0.0, 1.0) * 255.0) as u8;
            data.extend([b, b, b, 255]);
        }
        levels += 1;
        if size == 1 {
            break;
        }
        let half = size / 2;
        level = (0..half * half)
            .map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                (level[y * size + x]
                    + level[y * size + x + 1]
                    + level[(y + 1) * size + x]
                    + level[(y + 1) * size + x + 1])
                    / 4.0
            })
            .collect();
        size = half;
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    image
}
