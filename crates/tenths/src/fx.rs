//! Smoke, sparks, spray, streaks of air and the marks tyres leave.

use std::collections::VecDeque;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use tenths_sim::Event;
use tenths_sim::car::{GRAVITY, RIDE, WHEELS};

use crate::game::{Drive, Happened, Screen, Seen, TrackChanged};
use crate::shape::rgb;

const MARKS: usize = 700;

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Marks>()
            .add_systems(Startup, setup)
            .add_systems(Update, (emit, fly, mark_road, wipe_marks));
    }
}

#[derive(Resource)]
struct Stuff {
    ball: Handle<Mesh>,
    bit: Handle<Mesh>,
    smoke: Handle<StandardMaterial>,
    spray: Handle<StandardMaterial>,
    spark: Handle<StandardMaterial>,
    air: Handle<StandardMaterial>,
}

/// Grows, then shrinks away.
#[derive(Component)]
struct Puff {
    vel: Vec3,
    age: f32,
    life: f32,
    size: Vec3,
    fall: f32,
}

#[derive(Component)]
struct MarksView;

#[derive(Resource, Default)]
struct Marks {
    quads: VecDeque<[Vec3; 4]>,
    /// Left and right edge of each rear wheel's mark where it last was.
    last: [Option<(Vec3, Vec3)>; 2],
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut matte = |color: LinearRgba, glow: f32| {
        materials.add(StandardMaterial {
            base_color: color.into(),
            emissive: color * glow,
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        })
    };
    let stuff = Stuff {
        ball: meshes.add(Sphere::new(0.5).mesh().ico(1).expect("a small ball")),
        bit: meshes.add(Cuboid::from_length(1.0)),
        smoke: matte(rgb(0.86, 0.86, 0.86), 0.15),
        spray: matte(rgb(0.90, 0.97, 0.98), 0.5),
        spark: matte(rgb(1.0, 0.62, 0.22), 12.0),
        air: matte(rgb(0.95, 0.98, 1.0), 1.0),
    };
    commands.insert_resource(stuff);
    let material = materials.add(StandardMaterial {
        base_color: Color::srgba(0.03, 0.03, 0.04, 0.55),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    });
    commands.spawn((
        MarksView,
        Mesh3d(meshes.add(marks_mesh(&Marks::default()))),
        MeshMaterial3d(material),
        NoFrustumCulling,
        NotShadowCaster,
    ));
}

fn wheel_contact(seen: &Seen, drive: &Drive, i: usize) -> Vec3 {
    let mount = WHEELS[i].as_vec3();
    let down = RIDE + GRAVITY / (4.0 * 62.0) - drive.race.car.wheels[i].squeeze;
    seen.pos + seen.rot * (mount - Vec3::Y * down as f32)
}

fn scatter(size: f32) -> Vec3 {
    Vec3::new(
        fastrand::f32() - 0.5,
        fastrand::f32() - 0.5,
        fastrand::f32() - 0.5,
    ) * size
}

fn emit(
    mut commands: Commands,
    time: Res<Time>,
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    seen: Res<Seen>,
    stuff: Res<Stuff>,
    mut happened: MessageReader<Happened>,
    mut due: Local<f32>,
    mut was_flying: Local<f32>,
) {
    let Some(drive) = drive else { return };
    let car = &drive.race.car;
    let mut puff =
        |mesh: &Handle<Mesh>, material: &Handle<StandardMaterial>, at: Transform, puff: Puff| {
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                at.with_scale(Vec3::splat(0.01)),
                NotShadowCaster,
                puff,
            ));
        };
    let up = seen.rot * Vec3::Y;

    *due += time.delta_secs() * 60.0;
    while *due >= 1.0 {
        *due -= 1.0;
        if car.sliding && seen.speed > 8.0 {
            for i in [2, 3, 2, 3] {
                if car.wheels[i].touching {
                    // Spread over the way since the last one, or fast smoke turns into a string of beads.
                    let back = seen.vel * fastrand::f32() / 60.0;
                    puff(
                        &stuff.ball,
                        &stuff.smoke,
                        Transform::from_translation(
                            wheel_contact(&seen, &drive, i) - back + scatter(0.4) + up * 0.15,
                        ),
                        Puff {
                            vel: seen.vel * (0.1 + 0.3 * fastrand::f32())
                                + up * (0.6 + 1.6 * fastrand::f32())
                                + scatter(3.0),
                            age: 0.0,
                            life: 0.25 + fastrand::f32() * 0.3,
                            size: Vec3::splat(0.25 + fastrand::f32() * 0.5),
                            fall: 0.0,
                        },
                    );
                }
            }
        }
        let quick = seen.speed > 58.0 || car.boost > 0.0;
        if quick && *screen.get() == Screen::Race {
            let ahead = seen.vel.normalize_or(seen.rot * Vec3::NEG_Z);
            let a = fastrand::f32() * std::f32::consts::TAU;
            let out =
                seen.rot * Vec3::new(a.cos(), a.sin().abs(), 0.0) * (3.6 + fastrand::f32() * 4.0);
            puff(
                &stuff.bit,
                &stuff.air,
                Transform::from_translation(seen.pos + ahead * 32.0 + out)
                    .looking_to(ahead, Vec3::Y),
                Puff {
                    vel: Vec3::ZERO,
                    age: 0.0,
                    life: 0.45,
                    size: Vec3::new(0.016, 0.016, 3.4),
                    fall: 0.0,
                },
            );
        }
    }

    if seen.hit > 2.0 {
        for _ in 0..(seen.hit * 1.5).min(24.0) as usize {
            let size = 0.04 + fastrand::f32() * 0.05;
            puff(
                &stuff.bit,
                &stuff.spark,
                Transform::from_translation(seen.hit_at),
                Puff {
                    vel: seen.vel * 0.6 + up * 2.0 + scatter(9.0),
                    age: 0.0,
                    life: 0.25 + fastrand::f32() * 0.3,
                    size: Vec3::splat(size),
                    fall: 14.0,
                },
            );
        }
    }
    // Dust where the wheels come down after a jump.
    if car.grounded() == 0 {
        *was_flying = car.air_time as f32;
    } else if *was_flying > 0.0 {
        if *was_flying > 0.35 {
            for i in 0..16 {
                puff(
                    &stuff.ball,
                    &stuff.smoke,
                    Transform::from_translation(wheel_contact(&seen, &drive, i % 4)),
                    Puff {
                        vel: seen.vel * 0.5 + scatter(7.0) + up,
                        age: 0.0,
                        life: 0.3 + fastrand::f32() * 0.3,
                        size: Vec3::splat(0.4 + fastrand::f32() * 0.5),
                        fall: 0.0,
                    },
                );
            }
        }
        *was_flying = 0.0;
    }
    for Happened(event) in happened.read() {
        if *event == Event::Splash {
            for _ in 0..46 {
                puff(
                    &stuff.ball,
                    &stuff.spray,
                    Transform::from_translation(
                        Vec3::new(seen.pos.x, 0.2, seen.pos.z) + scatter(2.0),
                    ),
                    Puff {
                        vel: scatter(11.0)
                            + Vec3::Y * (4.0 + fastrand::f32() * 11.0)
                            + seen.vel.with_y(0.0) * 0.15,
                        age: 0.0,
                        life: 0.8 + fastrand::f32() * 0.6,
                        size: Vec3::splat(0.3 + fastrand::f32() * 0.9),
                        fall: 20.0,
                    },
                );
            }
        }
    }
}

fn fly(
    mut commands: Commands,
    time: Res<Time>,
    camera: Single<&Transform, (With<Camera3d>, Without<Puff>)>,
    mut puffs: Query<(Entity, &mut Puff, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (e, mut puff, mut transform) in &mut puffs {
        puff.age += dt;
        let t = puff.age / puff.life;
        if t >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        puff.vel.y -= puff.fall * dt;
        transform.translation += puff.vel * dt;
        // Close to the camera a puff would hide the clock.
        let room =
            ((camera.translation.distance(transform.translation) - 2.4) / 2.0).clamp(0.0, 1.0);
        transform.scale = puff.size * (t * 5.0).min(1.0) * (1.0 - t * t) * room;
    }
}

fn mark_road(
    drive: Option<Res<Drive>>,
    seen: Res<Seen>,
    mut marks: ResMut<Marks>,
    view: Single<&Mesh3d, With<MarksView>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(drive) = drive else { return };
    let car = &drive.race.car;
    let hard = seen.brake && seen.speed > 8.0;
    let mut changed = false;
    for (slot, i) in [2usize, 3].into_iter().enumerate() {
        if !car.wheels[i].touching || !(car.sliding || hard) {
            marks.last[slot] = None;
            continue;
        }
        let at = wheel_contact(&seen, &drive, i) + seen.rot * Vec3::Y * 0.02;
        let side = (seen.vel.cross(seen.rot * Vec3::Y)).normalize_or(seen.rot * Vec3::X) * 0.14;
        let edge = (at - side, at + side);
        if let Some(last) = marks.last[slot] {
            let moved = last.0.distance(edge.0);
            if moved < 0.25 {
                continue;
            }
            // A longer step is a respawn, not a slide.
            if moved < 6.0 {
                marks.quads.push_back([last.0, last.1, edge.1, edge.0]);
                changed = true;
            }
        }
        marks.last[slot] = Some(edge);
    }
    while marks.quads.len() > MARKS {
        marks.quads.pop_front();
    }
    if changed && let Some(mut mesh) = meshes.get_mut(&view.0) {
        *mesh = marks_mesh(&marks);
    }
}

fn wipe_marks(
    mut changed: MessageReader<TrackChanged>,
    mut marks: ResMut<Marks>,
    view: Single<&Mesh3d, With<MarksView>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if changed.read().last().is_some() {
        *marks = Marks::default();
        if let Some(mut mesh) = meshes.get_mut(&view.0) {
            *mesh = marks_mesh(&marks);
        }
    }
}

fn marks_mesh(marks: &Marks) -> Mesh {
    let mut pos: Vec<[f32; 3]> = marks.quads.iter().flatten().map(|p| p.to_array()).collect();
    let mut index: Vec<u32> = (0..marks.quads.len() as u32)
        .flat_map(|q| [0, 1, 2, 0, 2, 3].map(|k| q * 4 + k))
        .collect();
    if pos.is_empty() {
        // The renderer wants at least one triangle.
        pos = vec![[0.0, -50.0, 0.0]; 3];
        index = vec![0, 1, 2];
    }
    let normal = vec![[0.0, 1.0, 0.0]; pos.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normal)
    .with_inserted_indices(Indices::U32(index))
}
