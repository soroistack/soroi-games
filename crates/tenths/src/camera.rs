//! A camera behind every car, and the slow circle around the only one in the menu.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Exposure, Hdr, MsaaWriteback, Viewport};
use bevy::post_process::bloom::Bloom;
use bevy::post_process::effect_stack::{ChromaticAberration, Vignette};
use bevy::prelude::*;
use bevy::render::view::{NoIndirectDrawing, Tonemapping};

use tenths_sim::ground::Ground;

use crate::game::{Drive, Moved, Screen, Seat, Seen};
use crate::library::Library;
use crate::shot::Shot;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(crate::hud::night(1.0)))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn((eye(0), IsDefaultUiCamera));
            })
            .add_systems(PreUpdate, split.after(Moved))
            .add_systems(Update, follow);
    }
}

/// Looks after the car with the same number. Things only it should see are on the layer one above that number.
#[derive(Component)]
pub struct Eye(pub usize);

/// Where the view points, following the car with some lag.
#[derive(Component, Default)]
struct View {
    /// Follows the car. `dir` follows this, so the view starts and stops turning softly.
    aim: Vec3,
    dir: Vec3,
    up: Vec3,
    fov: f32,
    shake: f32,
    /// Jumps up when something pushes the car and sinks back slowly.
    kick: f32,
    /// Leans into the corner.
    roll: f32,
    starts: u32,
    screen: Screen,
}

fn eye(no: usize) -> impl Bundle {
    (
        Eye(no),
        View::default(),
        RenderLayers::layer(0).with(no + 1),
        Camera { order: no as isize, msaa_writeback: MsaaWriteback::Off, ..default() },
        Camera3d::default(),
        // Letting the graphics card sort out what to draw takes twice as long with so few things.
        NoIndirectDrawing,
        Projection::Perspective(PerspectiveProjection {
            near: 0.2,
            far: 5000.0,
            ..default()
        }),
        Hdr,
        Msaa::Sample4,
        Tonemapping::TonyMcMapface,
        Exposure { ev100: 10.9 },
        bloom(),
        Transform::from_xyz(0.0, 20.0, 20.0).looking_at(Vec3::new(0.0, 12.0, 0.0), Vec3::Y),
    )
}

fn bloom() -> Bloom {
    Bloom { intensity: 0.10, ..Bloom::NATURAL }
}

/// The place of one of the views on the screen: two lie on top of each other, more take a quarter each.
fn place(no: usize, count: usize, size: UVec2) -> Viewport {
    const GAP: u32 = 4;
    let half = (size - GAP) / 2;
    let (at, part) = match count {
        2 => (UVec2::new(0, no as u32), UVec2::new(size.x, half.y)),
        _ => (UVec2::new(no as u32 % 2, no as u32 / 2), half),
    };
    Viewport { physical_position: at * (part + GAP), physical_size: part.max(UVec2::ONE), ..default() }
}

fn split(
    mut commands: Commands,
    seats: Query<&Seat>,
    mut eyes: Query<(Entity, &Eye, &mut Camera)>,
    mut was: Local<(usize, UVec2)>,
) {
    let count = seats.iter().len().max(1);
    let size = eyes.iter().find_map(|(_, _, c)| c.physical_target_size()).unwrap_or(UVec2::splat(64));
    if *was == (count, size) {
        return;
    }
    let there = eyes.iter().len();
    for no in there..count {
        commands.spawn(eye(no));
    }
    for (entity, eye, mut camera) in &mut eyes {
        if eye.0 >= count {
            commands.entity(entity).despawn();
            continue;
        }
        camera.viewport = (count > 1).then(|| place(eye.0, count, size));
        // Four views are four times the work, so each gets less of it.
        if count > 2 {
            commands.entity(entity).remove::<Bloom>();
        } else {
            commands.entity(entity).insert(bloom());
        }
        // The dark corners belong to the whole picture.
        if count > 1 {
            commands.entity(entity).remove::<(Vignette, ChromaticAberration)>();
        } else {
            commands.entity(entity).insert((
                Vignette { intensity: 0.28, radius: 0.85, smoothness: 1.6, ..default() },
                ChromaticAberration { intensity: 0.0, ..default() },
            ));
        }
    }
    // New ones get their place next frame.
    if there >= count {
        *was = (count, size);
    }
}

fn follow(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    seats: Query<(&Seat, &Seen)>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    shot: Option<Res<Shot>>,
    mut eyes: Query<(&Eye, &mut View, &mut Transform, &mut Projection, Option<&mut ChromaticAberration>)>,
) {
    let count = seats.iter().len();
    let entry = drive.as_ref().and_then(|d| library.entries[d.index].as_ref());
    let Some(ground) = entry.map(|e| &e.track.ground) else { return };
    let arriving = drive.as_ref().filter(|_| *screen.get() == Screen::Race).map_or(0.0, |d| d.arriving());
    for (eye, mut view, mut transform, mut projection, split) in &mut eyes {
        if let Some((seat, seen)) = seats.iter().find(|(s, _)| s.no == eye.0) {
            chase(&time, *screen.get(), seat, seen, ground, shot.as_deref(), count, arriving, (&mut view, &mut transform, &mut projection));
        }
        if let Some(mut split) = split {
            split.intensity = view.kick * 0.010;
        }
    }
}

fn chase(
    time: &Time,
    screen: Screen,
    seat: &Seat,
    seen: &Seen,
    ground: &Ground,
    shot: Option<&Shot>,
    count: usize,
    arriving: f32,
    (view, transform, projection): (&mut View, &mut Transform, &mut Projection),
) {
    let dt = time.delta_secs();
    let jump = view.starts != seat.starts || view.dir == Vec3::ZERO || view.screen != screen;
    view.starts = seat.starts;
    view.screen = screen;
    let car = &seat.race.car;
    let (fwd, up) = (seen.rot * Vec3::NEG_Z, seen.rot * Vec3::Y);

    if matches!(screen, Screen::Menu | Screen::Lobby) {
        // Around the auto driver's car, which sits right of the track list.
        let a = time.elapsed_secs() * 0.16 + 0.6;
        let out = Vec3::new(a.sin(), 0.0, a.cos());
        let mut eye = seen.pos + out * 11.0 + Vec3::Y * 3.6;
        eye.y = eye.y.max(over(ground, eye) + 1.0);
        let side = out.cross(Vec3::Y);
        *transform = Transform::from_translation(eye)
            .looking_at(seen.pos + side * 3.6 + Vec3::Y * 0.4, Vec3::Y);
        set_fov(projection, 52.0);
        return;
    }

    let grounded = car.grounded() > 0;
    let speed = seen.speed;
    // Between where the car points and where it goes: in a slide you see both the nose and the way out.
    let going = if speed > 3.0 && seen.vel.dot(fwd) > 0.0 {
        seen.vel / speed
    } else {
        fwd
    };
    let mut want_dir = (fwd * 0.38 + going * 0.62).normalize_or(fwd);
    let want_up = if grounded { up } else { Vec3::Y };
    if !grounded {
        // Do not stare into the sea on the way down.
        want_dir.y *= 0.6;
        want_dir = want_dir.normalize_or(fwd);
    }
    if jump {
        view.aim = want_dir;
        view.dir = want_dir;
        view.up = want_up;
        view.shake = 0.0;
        view.kick = 0.0;
        view.roll = 0.0;
        view.fov = 64.0;
    }
    // The tighter the road turns over the car, the quicker the view has to keep up.
    let quick = 1.0 - (-if up.y < 0.6 { 26.0f32 } else { 14.0 } * dt).exp();
    view.aim = view.aim.lerp(want_dir, quick).normalize_or(want_dir);
    view.dir = view.dir.lerp(view.aim, quick).normalize_or(want_dir);
    view.up = view
        .up
        .lerp(
            want_up,
            1.0 - (-if grounded { 8.0f32 } else { 2.0 } * dt).exp(),
        )
        .normalize_or(want_up);
    let side = view.dir.cross(view.up).normalize_or(seen.rot * Vec3::X);
    let high = side.cross(view.dir);

    let fast = (speed / 75.0).clamp(0.0, 1.3);
    let push = (car.boost as f32 * 4.0).min(1.0).max(car.shove as f32 * 0.45);
    let quick = if push > view.kick { 14.0 } else { 2.4 };
    view.kick += (push - view.kick) * (1.0 - (-quick * dt).exp());
    let want_fov = 64.0 + 17.0 * fast * fast;
    view.fov += (want_fov - view.fov) * (1.0 - (-5.0 * dt).exp());
    let back = 5.8 + 0.5 * fast + 0.7 * view.kick;
    let turn = (seen.rot.inverse() * ((going - fwd) * car.drift as f32)).x * 0.10 - car.steer as f32 * 0.022 * fast.min(1.0);
    view.roll += (turn - view.roll) * (1.0 - (-6.0 * dt).exp());
    view.shake = (view.shake + seen.hit * 0.018).min(0.5) * (-7.0 * dt).exp();
    let rumble = view.shake + fast.powi(3) * 0.008 + push * 0.02;
    let shake = Vec3::new(fastrand::f32() - 0.5, fastrand::f32() - 0.5, 0.0) * rumble;

    // Before the first start it comes around the car from the front.
    let round = arriving * arriving * (3.0 - 2.0 * arriving);
    let from = Quat::from_axis_angle(high, round * 2.6) * view.dir;
    let mut eye = seen.pos - from * (back + round * 0.4) + high * (2.15 - 1.1 * round);
    // Never under water or in the ground.
    eye.y = eye.y.max(1.2).max(over(ground, eye) + 0.7);
    let target = seen.pos + view.dir * 6.0 * (1.0 - round) + high * (0.75 - 0.35 * round);
    *transform = Transform::from_translation(eye).looking_at(target, view.up);
    transform.rotate_local_z(view.roll);
    let shake = transform.rotation * shake;
    transform.translation += shake;
    // Two views are twice as wide as they are high.
    let fov = view.fov + 10.0 * view.kick;
    set_fov(projection, if count == 2 { fov * 0.8 } else { fov });

    if let Some(orbit) = shot.and_then(|s| s.orbit) {
        let out = Quat::from_rotation_y(orbit.x.to_radians()) * Vec3::Z;
        let eye = seen.pos + out * orbit.z + Vec3::Y * orbit.y;
        *transform = Transform::from_translation(eye).looking_at(seen.pos, Vec3::Y);
        set_fov(projection, 55.0);
    }
}

fn over(ground: &Ground, p: Vec3) -> f32 {
    ground.high(p.x as f64, p.z as f64) as f32
}

fn set_fov(projection: &mut Projection, degrees: f32) {
    if let Projection::Perspective(p) = projection {
        p.fov = degrees.to_radians();
    }
}
