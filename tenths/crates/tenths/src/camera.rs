//! A camera behind every car, and the slow circle around the only one while phones join.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Exposure, Hdr, MsaaWriteback, Viewport};
use bevy::anti_alias::fxaa::Fxaa;
use bevy::post_process::bloom::Bloom;
use bevy::post_process::effect_stack::{ChromaticAberration, Vignette};
use bevy::prelude::*;
use bevy::render::render_resource::TextureUsages;
use bevy::render::view::{NoIndirectDrawing, Tonemapping};

use tenths_sim::ground::Ground;
use tenths_sim::track::{Surface, Track};

use crate::cabin::Sight;
use crate::canvas::Quarters;
use crate::car_view::{Posed, Stance};
use crate::game::{Drive, Moved, Screen, Seat, Seen};
use crate::library::Library;
use crate::modes::Round;
use crate::motion::{Felt, Sway};
use crate::noise::smoothstep;
use crate::settings::Settings;
use crate::shot::Shot;
use crate::show::{SHOW, film};
use crate::sprung::kerbs;
use crate::world::Stands;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(crate::hud::night(1.0)))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn((eye(0), IsDefaultUiCamera));
            })
            .add_systems(PreUpdate, split.after(Moved))
            .add_systems(Update, follow.in_set(Followed).after(Posed).run_if(not(in_state(Screen::Menu)).and_then(not(in_state(Screen::Challenge))).and_then(not(in_state(Screen::Replay))).and_then(not(in_state(Screen::Garage)))));
    }
}

/// The race cameras are where they look from in this frame.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Followed;

/// Looks after the car with the same number. Things only it should see are on the layer one above that number.
#[derive(Component)]
pub struct Eye(pub usize);

/// Where the view points, following the car with some lag.
#[derive(Component, Default)]
struct View {
    dir: Vec3,
    up: Vec3,
    fov: f32,
    /// The camera has weight: it runs on when the car is stopped, and sinks when the car lands.
    lag: Vec3,
    lag_speed: Vec3,
    /// How fast the car went a frame ago.
    was: Vec3,
    shake: f32,
    /// 0 on the wheels, 1 in the air. It moves slowly, so neither a jump nor a bump jerks the view.
    air: f32,
    /// The side the camera goes around at the finish, 1 right or -1 left.
    side: f32,
    /// Jumps up when something pushes the car and sinks back slowly.
    kick: f32,
    sway: Sway,
    /// How much of the car is on a deck, on ice and in water, eased.
    on: Vec3,
    starts: u32,
    slow: u32,
    screen: Screen,
}

fn eye(no: usize) -> impl Bundle {
    (
        Eye(no),
        View::default(),
        // The big screens are on a layer of their own, because the camera for them must not see them.
        RenderLayers::layer(0).with(no + 1).with(crate::screens::LAYER),
        Camera { order: no as isize, msaa_writeback: MsaaWriteback::Off, ..default() },
        // The passes after the picture read how far away things are.
        Camera3d { depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING).into(), ..default() },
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
pub fn place(no: usize, count: usize, size: UVec2) -> Viewport {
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
    settings: Res<Settings>,
    quarters: Option<Res<Quarters>>,
    mut eyes: Query<(Entity, &Eye, &mut Camera)>,
    mut was: Local<(usize, UVec2, usize, bool, bool)>,
) {
    let graphics = settings.graphics();
    let (smooth, glow) = (graphics.smooth, graphics.glow == 1);
    let count = seats.iter().len().max(1);
    let size = eyes.iter().find_map(|(_, _, c)| c.physical_target_size()).unwrap_or(UVec2::splat(64));
    // Each view may have a small picture of its own.
    let own = quarters.is_some_and(|q| q.on());
    if *was == (count, size, smooth, glow, own) {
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
        camera.viewport = (count > 1 && !own).then(|| place(eye.0, count, size));
        // Four views are four times the work, so each gets less of it. With `Msaa` each would also smooth the whole
        // picture again.
        let mut entity = commands.entity(entity);
        match if count > 2 { 1 } else { smooth } {
            0 => entity.remove::<Fxaa>().insert(Msaa::Off),
            1 => entity.insert((Msaa::Off, Fxaa::default())),
            _ => entity.remove::<Fxaa>().insert(Msaa::Sample4),
        };
        if count > 2 || !glow {
            entity.remove::<Bloom>();
        } else {
            entity.insert(bloom());
        }
        // The dark corners belong to the whole picture.
        if count > 1 {
            entity.remove::<(Vignette, ChromaticAberration)>();
        } else {
            entity.insert((
                Vignette { intensity: 0.28, radius: 0.85, smoothness: 1.6, ..default() },
                ChromaticAberration { intensity: 0.0, ..default() },
            ));
        }
    }
    // New ones get their place next frame.
    if there >= count {
        *was = (count, size, smooth, glow, own);
    }
}

fn follow(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    seats: Query<(&Seat, &Seen)>,
    drive: Option<Res<Drive>>,
    (library, stands, round, settings): (Res<Library>, Res<Stands>, Res<Round>, Res<Settings>),
    shot: Option<Res<Shot>>,
    (mut sight, stances): (ResMut<Sight>, Query<&Stance, With<Seat>>),
    mut eyes: Query<(&Eye, &mut View, &mut Transform, &mut Projection, Option<&mut ChromaticAberration>)>,
) {
    let count = seats.iter().len();
    let entry = drive.as_ref().and_then(|d| library.entries[d.index].as_ref());
    let Some(track) = entry.map(|e| &e.track) else { return };
    let alone = drive.as_ref().filter(|_| matches!(screen.get(), Screen::Race | Screen::Lesson));
    let (arriving, done) = alone.map_or((0.0, 0.0), |d| (d.arriving(), d.done));
    let show = alone.filter(|d| d.show > 0.0).map(|d| film(SHOW - d.show, track, stands.close(track.start.pos.as_vec3())));
    let driver = seats.single().ok().map(|(_, seen)| seen).zip(stances.single().ok());
    let orbits = shot.as_ref().is_some_and(|s| s.orbit.is_some());
    let inside = sight.sits(alone.is_some() && show.is_none() && arriving == 0.0 && done < 0.45 && driver.is_some() && !orbits);
    for (eye, mut view, mut transform, mut projection, split) in &mut eyes {
        let who = if *screen.get() == Screen::Party { round.sees(eye.0) } else { eye.0 };
        if let Some((place, fov)) = show {
            *transform = place;
            set_fov(&mut projection, fov);
            continue;
        }
        if let Some((seat, seen)) = seats.iter().find(|(s, _)| s.no == who) {
            chase(&time, *screen.get(), seat, seen, track, shot.as_deref(), &settings, count, arriving, done, (&mut view, &mut transform, &mut projection));
        }
        if let Some((seen, stance)) = driver.filter(|_| inside) {
            let (place, fov) = sight.look(time.delta_secs(), seen, stance);
            *transform = place;
            set_fov(&mut projection, fov);
        }
        if let Some(mut split) = split {
            split.intensity = view.kick * 0.010 * settings.motion();
        }
    }
}

fn chase(
    time: &Time,
    screen: Screen,
    seat: &Seat,
    seen: &Seen,
    track: &Track,
    shot: Option<&Shot>,
    settings: &Settings,
    count: usize,
    arriving: f32,
    done: f32,
    (view, transform, projection): (&mut View, &mut Transform, &mut Projection),
) {
    let dt = time.delta_secs();
    let ground = &track.ground;
    let slow = seat.race.slow_left();
    let jump = view.starts != seat.starts || slow > view.slow || view.dir == Vec3::ZERO || view.screen != screen;
    view.starts = seat.starts;
    view.slow = slow;
    view.screen = screen;
    let car = &seat.race.car;
    let (fwd, up) = (seen.rot * Vec3::NEG_Z, seen.rot * Vec3::Y);

    if matches!(screen, Screen::Lobby | Screen::School) {
        // Around the auto driver's car, which sits right of the player list.
        let a = time.elapsed_secs() * 0.16 + 0.6;
        let out = Vec3::new(a.sin(), 0.0, a.cos());
        let mut eye = seen.pos + out * 8.2 + Vec3::Y * 2.9;
        eye.y = eye.y.max(over(ground, eye) + 1.0);
        let side = out.cross(Vec3::Y);
        *transform = Transform::from_translation(eye)
            .looking_at(seen.pos + side * 3.4 + Vec3::Y * 0.4, Vec3::Y);
        set_fov(projection, 63.0);
        return;
    }

    let grounded = car.grounded() > 0;
    let speed = seen.speed;
    let mut want_dir = course(seen.vel, fwd, up);
    let air = if grounded { 0.0 } else { 1.0 };
    view.air = if jump { air } else { view.air + (air - view.air) * (1.0 - (-if grounded { 7.0 } else { 4.0 } * dt).exp()) };
    let want_up = up.lerp(Vec3::Y, view.air).normalize_or(Vec3::Y);
    if view.air > 0.0 {
        // Do not stare into the sea on the way down, but into a crater.
        let deep = seen.pos.y - over(ground, seen.pos);
        want_dir.y *= 1.0 - view.air * (0.4 - 0.35 * smoothstep(14.0, 30.0, deep));
        want_dir = want_dir.normalize_or(fwd);
    }
    if jump {
        view.dir = want_dir;
        view.up = want_up;
        view.shake = 0.0;
        view.lag = Vec3::ZERO;
        view.lag_speed = Vec3::ZERO;
        view.was = seen.vel;
        view.kick = 0.0;
        view.sway = Sway::default();
        view.fov = 64.0;
        view.on = Vec3::ZERO;
    }
    let on = [Surface::Deck, Surface::Ice, Surface::Water].map(|s| car.on(s) as f32);
    // Between two pieces of a deck the car can be in the air for a moment.
    let ease = if grounded { 5.0 } else { 1.5 };
    view.on = view.on.lerp(Vec3::from_array(on), 1.0 - (-ease * dt).exp());
    let [deck, ice, water] = view.on.to_array();
    // The tighter the road turns over the car, the quicker the view has to keep up.
    view.dir = turned(view.dir, want_dir, if up.y < 0.6 { 26.0 } else { FOLLOWS - 10.0 * ice }, dt);
    view.up = view
        .up
        .lerp(
            want_up,
            1.0 - (-(8.0 + 14.0 * deck).lerp(2.0, view.air) * dt).exp(),
        )
        .normalize_or(want_up);
    let side = view.dir.cross(view.up).normalize_or(seen.rot * Vec3::X);
    let high = side.cross(view.dir);

    let fast = (speed / 75.0).clamp(0.0, 1.3);
    let push = (car.boost as f32 * 4.0).min(1.0);
    let quick = if push > view.kick { 14.0 } else { 2.4 };
    view.kick += (push - view.kick) * (1.0 - (-quick * dt).exp());
    let much = settings.motion();
    let want_fov = 64.0 + (11.0 + 10.0 * much) * fast.powf(1.6) + 7.0 * deck + 4.0 * ice + 5.0 * much * view.kick;
    view.fov += (want_fov - view.fov) * (1.0 - (-5.0 * dt).exp());
    let back = 5.8 + 0.5 * fast + 0.7 * view.kick + 0.5 * deck + 0.4 * ice;
    // The weight of the camera tells most of a knock. The rattle on top stays small, also while the car rubs along a wall.
    view.shake = view.shake.max((seen.hit * 0.0005 + seen.landed * 0.0006).min(0.009)) * (-7.0 * dt).exp();
    let rumble = view.shake + fast.powi(3) * 0.0006 + push * 0.0014 + water * fast * 0.0022;
    let t = time.elapsed_secs();
    let shake = ((t * 83.0).sin() + (t * 131.0).sin() * 0.5) * rumble * much;

    let push = (seen.vel - view.was).clamp_length_max(14.0);
    view.was = seen.vel;
    let [left, right] = kerbs(car, track);
    let felt = Felt {
        speed,
        ahead: push.dot(fwd) / dt.max(0.004),
        grounded,
        landed: seen.landed,
        kerb: left != right,
        soft: car.soft() as f32,
    };
    let nudge = view.sway.step(dt, &felt, much);
    view.lag_speed -= high * push.dot(high) * 0.55 + view.dir * push.dot(view.dir) * 0.80;
    let step = dt.min(0.03);
    let pull = view.lag * 70.0 + view.lag_speed * 9.5;
    view.lag_speed -= pull * step;
    view.lag = (view.lag + view.lag_speed * step).clamp_length_max(1.0);

    // Before the first start it comes around the car from the front.
    let round = arriving * arriving * (3.0 - 2.0 * arriving);
    // After the finish it swings around to the front, where there is more room, and never quite stops.
    if done == 0.0 {
        let near = track.nodes.iter().min_by(|a, b| a.pos.distance_squared(car.pos).total_cmp(&b.pos.distance_squared(car.pos)));
        view.side = if near.is_some_and(|n| (car.pos - n.pos).dot(n.right()) > 0.0) { -1.0 } else { 1.0 };
    }
    let swing = smoothstep(0.1, 2.6, done);
    let from = Quat::from_axis_angle(high, round * 2.6 + view.side * (swing * 2.45 + done * 0.04)) * view.dir;
    let near = seen.pos + view.lag * (0.3 + 0.7 * much);
    let mut eye = near - from * (back + nudge.back + round * 0.4 + swing * 1.2) + high * (2.15 + nudge.high - 0.22 * fast - 0.45 * water - 1.1 * round - 1.2 * swing);
    // Never under water or in the ground.
    eye.y = eye.y.max(1.2).max(over(ground, eye) + 0.7);
    let target = near + view.dir * 6.0 * (1.0 - round) * (1.0 - swing) + high * (0.75 - 0.35 * round + 0.75 * swing);
    *transform = Transform::from_translation(eye).looking_at(target, view.up);
    // The results stand on the left, so the car goes to the right.
    transform.rotate_local_y(0.20 * swing);
    let calm = 1.0 - swing;
    transform.rotate_local_x(shake + nudge.pitch * calm);
    // Two views are twice as wide as they are high.
    let fov = (view.fov + settings.wider() + 10.0 * view.kick * (0.3 + 0.7 * much) + nudge.fov).lerp(46.0, swing);
    set_fov(projection, if count == 2 { fov * 0.8 } else { fov });

    if let Some(orbit) = shot.and_then(|s| s.orbit) {
        let out = Quat::from_rotation_y(orbit.x.to_radians()) * Vec3::Z;
        let eye = seen.pos + out * orbit.z + Vec3::Y * orbit.y;
        *transform = Transform::from_translation(eye).looking_at(seen.pos, Vec3::Y);
        set_fov(projection, 55.0);
    }
}

/// How quickly the view turns to where the car goes: the share of the way per second.
const FOLLOWS: f32 = 20.0;

/// The way the car goes. In a slide the car turns in the picture, not the picture with the car.
fn course(vel: Vec3, fwd: Vec3, up: Vec3) -> Vec3 {
    // A bump moves the car up and down but should hardly move the view.
    let going = vel - up * vel.dot(up) * 0.3;
    fwd.lerp(going.normalize_or(fwd), smoothstep(3.0, 8.0, vel.dot(fwd))).normalize_or(fwd)
}

/// It only ever comes closer, so it cannot swing past.
fn turned(dir: Vec3, want: Vec3, quick: f32, dt: f32) -> Vec3 {
    dir.lerp(want, 1.0 - (-quick * dt).exp()).normalize_or(want)
}

fn over(ground: &Ground, p: Vec3) -> f32 {
    ground.high(p.x as f64, p.z as f64) as f32
}

fn set_fov(projection: &mut Projection, degrees: f32) {
    if let Projection::Perspective(p) = projection {
        p.fov = degrees.to_radians();
    }
}

#[cfg(test)]
mod tests {
    use tenths_sim::car::HZ;
    use tenths_sim::ground::Land;
    use tenths_sim::track::{Block, Plan};
    use tenths_sim::{Input, Race};

    use super::*;

    /// Degrees from `a` to `b`, to the right.
    fn between(a: Vec3, b: Vec3) -> f32 {
        a.cross(b).y.atan2(a.dot(b)).to_degrees()
    }

    #[test]
    fn the_view_goes_where_the_car_goes() {
        let track = Track::build(Plan { id: "plate", name: "Plate", seed: 0, land: Land::Coast, rails: false, high: 12.0, blocks: &[Block::Straight(1500.0)], laps: 0 });
        // Seconds, steering and brake: into a slide, hold it, let go, then a slide to the left and one to the right.
        let slide: &[(f32, i8, bool)] = &[(0.3, 127, true), (1.2, 127, false), (1.5, 0, false)];
        let both: &[(f32, i8, bool)] = &[(0.3, -127, true), (0.9, -127, false), (0.3, 127, true), (0.9, 127, false), (1.5, 0, false)];
        for (name, drive) in [("one slide", slide), ("left and right", both)] {
            let mut car = Race::new(&track).car;
            car.pos.z = -300.0;
            car.vel = car.fwd() * 45.0;
            let home = car.pos;
            let mut dir = car.fwd().as_vec3();
            let (mut apart, mut nose, mut turns, mut last) = (0.0f32, 0.0f32, 0, 0.0f32);
            for &(long, steer, brake) in drive {
                for tick in 0..(long * HZ as f32) as u32 {
                    car.step(Input { steer, gas: true, brake, respawn: false }, &track);
                    (car.pos.x, car.pos.z) = (home.x, home.z);
                    // Two steps of the car are one picture.
                    if tick % 2 == 1 {
                        let was = dir;
                        dir = turned(dir, course(car.vel.as_vec3(), car.fwd().as_vec3(), car.up().as_vec3()), FOLLOWS, 2.0 / HZ as f32);
                        apart = apart.max(between(dir, car.vel.as_vec3()).abs());
                        nose = nose.max(between(dir, car.fwd().as_vec3()).abs());
                        let turn = between(was, dir) * HZ as f32 / 2.0;
                        if turn.abs() > 2.0 {
                            turns += (turn * last < 0.0) as i32;
                            last = turn;
                        }
                    }
                }
            }
            println!("{name}: {apart:.1} degrees from the way of the car, nose {nose:.1}, {turns} changes of side");
            assert!(apart < 5.0 && nose > 15.0, "{name}: the view is {apart:.1} degrees off, the nose {nose:.1}");
            assert_eq!(turns, (drive.len() > 3) as i32, "{name}: the view swings");
        }
    }
}
