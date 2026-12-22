//! The camera behind the car, and the slow circle around it in the menu.

use bevy::camera::{Exposure, Hdr};
use bevy::post_process::bloom::Bloom;
use bevy::post_process::effect_stack::Vignette;
use bevy::prelude::*;
use bevy::render::view::Tonemapping;

use crate::game::{Drive, Screen, Seen};
use crate::shot::Shot;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn).add_systems(Update, follow);
    }
}

/// Where the view points, following the car with some lag.
#[derive(Default)]
struct View {
    /// Follows the car. `dir` follows this, so the view starts and stops turning softly.
    aim: Vec3,
    dir: Vec3,
    up: Vec3,
    fov: f32,
    shake: f32,
    starts: u32,
    screen: Screen,
}

fn spawn(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        IsDefaultUiCamera,
        Projection::Perspective(PerspectiveProjection {
            near: 0.2,
            far: 5000.0,
            ..default()
        }),
        Hdr,
        Msaa::Sample4,
        Tonemapping::TonyMcMapface,
        Exposure { ev100: 10.9 },
        Vignette { intensity: 0.28, radius: 0.85, smoothness: 1.6, ..default() },
        Bloom {
            intensity: 0.10,
            ..Bloom::NATURAL
        },
        Transform::from_xyz(0.0, 20.0, 20.0).looking_at(Vec3::new(0.0, 12.0, 0.0), Vec3::Y),
    ));
}

fn follow(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    seen: Res<Seen>,
    shot: Option<Res<Shot>>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
    mut view: Local<View>,
) {
    let Some(drive) = drive else { return };
    let dt = time.delta_secs();
    let (transform, projection) = &mut *camera;
    let jump =
        view.starts != drive.starts || view.dir == Vec3::ZERO || view.screen != *screen.get();
    view.starts = drive.starts;
    view.screen = *screen.get();
    let car = &drive.race.car;
    let (fwd, up) = (seen.rot * Vec3::NEG_Z, seen.rot * Vec3::Y);

    if *screen.get() == Screen::Menu {
        // Around the auto driver's car, which sits right of the track list.
        let a = time.elapsed_secs() * 0.16 + 0.6;
        let out = Vec3::new(a.sin(), 0.0, a.cos());
        let eye = seen.pos + out * 11.0 + Vec3::Y * 3.6;
        let side = out.cross(Vec3::Y);
        **transform = Transform::from_translation(eye)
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
    let mut want_dir = (fwd * 0.45 + going * 0.55).normalize_or(fwd);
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
        view.fov = 64.0;
    }
    // The tighter the road turns over the car, the quicker the view has to keep up.
    let quick = 1.0 - (-if up.y < 0.6 { 26.0f32 } else { 17.0 } * dt).exp();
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
    let boost = (car.boost as f32 * 4.0).min(1.0);
    let want_fov = 64.0 + 17.0 * fast * fast + 6.0 * boost;
    view.fov += (want_fov - view.fov) * (1.0 - (-5.0 * dt).exp());
    let back = 5.9 + 0.5 * fast + 0.5 * boost;
    view.shake = (view.shake + seen.hit * 0.018).min(0.5) * (-7.0 * dt).exp();
    let rumble = view.shake + fast.powi(3) * 0.008;
    let shake = Vec3::new(fastrand::f32() - 0.5, fastrand::f32() - 0.5, 0.0) * rumble;

    let mut eye = seen.pos - view.dir * back + high * 2.15;
    // Never under water.
    eye.y = eye.y.max(1.2);
    let target = seen.pos + view.dir * 6.0 + high * 0.75;
    **transform = Transform::from_translation(eye).looking_at(target, view.up);
    let shake = transform.rotation * shake;
    transform.translation += shake;
    set_fov(projection, view.fov);

    if let Some(orbit) = shot.and_then(|s| s.orbit) {
        let out = Quat::from_rotation_y(orbit.x.to_radians()) * Vec3::Z;
        let eye = seen.pos + out * orbit.z + Vec3::Y * orbit.y;
        **transform = Transform::from_translation(eye).looking_at(seen.pos, Vec3::Y);
        set_fov(projection, 55.0);
    }
}

fn set_fov(projection: &mut Projection, degrees: f32) {
    if let Projection::Perspective(p) = projection {
        p.fov = degrees.to_radians();
    }
}
