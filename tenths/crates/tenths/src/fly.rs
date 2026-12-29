//! From page to page the camera flies: over the same track it goes from where it was to where the next page wants it. The
//! garage is a place of its own, so on the way there it dives through a short dark moment.
//! Nobody waits for it: a race starts at once, and R never comes through here.

use bevy::camera::CameraUpdateSystems;
use bevy::prelude::*;
use bevy::state::state::StateTransitionSystems;
use tenths_sim::ground::Ground;

use crate::camera::Eye;
use crate::game::Screen;
use crate::hud::night;
use crate::library::Library;
use crate::noise::smoothstep;
use crate::shot::Shot;
use crate::world::Now;

/// Seconds down into the dark and up again.
const DOWN: f32 = 0.12;
const UP: f32 = 0.30;
/// No longer than this in the dark, even when a track takes its time.
const MOST: f32 = 1.2;
/// Seconds of a flight, and how many metres make it one longer.
const LONG: f32 = 0.85;
const FAR: f32 = 1800.0;

pub struct FlyPlugin;

impl Plugin for FlyPlugin {
    fn build(&self, app: &mut App) {
        // Pictures count their frames. A script may look at the way from page to page.
        if app.world().get_resource::<Shot>().is_some_and(|s| s.script.is_none()) {
            return;
        }
        app.init_resource::<Fly>()
            .add_systems(Startup, hang)
            .add_systems(StateTransition, hold.before(StateTransitionSystems::DependentTransitions))
            .add_systems(PostUpdate, (steer.before(TransformSystems::Propagate).before(CameraUpdateSystems), draw).chain());
    }
}

/// A place of the camera and how wide it looks, in radians.
type Sight = (Transform, f32);

#[derive(Resource, Default)]
struct Fly {
    /// The page that waits for the dark.
    to: Option<Screen>,
    /// 1 is all dark.
    dark: f32,
    /// Seconds and frames since the page changed.
    since: f32,
    frames: u32,
    /// The page of the last frame.
    was: Screen,
    /// Where the flight started, and over which track.
    from: Option<Sight>,
    track: String,
    /// What the page wanted in the last frame, and what was seen.
    wanted: Option<Sight>,
    seen: Option<Sight>,
}

#[derive(Component)]
struct Curtain;

fn hang(mut commands: Commands) {
    commands.spawn((
        Curtain,
        Pickable::IGNORE,
        // Over everything but the frame rate.
        GlobalZIndex(25),
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        BackgroundColor(Color::NONE),
        Visibility::Hidden,
    ));
}

/// Pages with a world of their own.
fn apart(screen: Screen) -> bool {
    screen == Screen::Garage
}

/// Keeps the next page back until it is dark, where it lies in another world. A race never waits.
fn hold(screen: Res<State<Screen>>, mut next: ResMut<NextState<Screen>>, mut fly: ResMut<Fly>) {
    let asked = match &*next {
        NextState::Pending(to) | NextState::PendingIfDifferent(to) => Some(*to),
        NextState::Unchanged => None,
    };
    if let Some(asked) = asked {
        let here = *screen.get();
        if asked == here || matches!(asked, Screen::Race | Screen::Party) || !(apart(here) || apart(asked)) {
            fly.to = None;
            return;
        }
        fly.to = Some(asked);
    }
    let Some(to) = fly.to else { return };
    if fly.dark < 1.0 {
        next.reset();
    } else {
        next.set(to);
        fly.to = None;
    }
}

fn steer(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    now: Res<Now>,
    library: Res<Library>,
    mut fly: ResMut<Fly>,
    mut eyes: Query<(&Eye, &mut Transform, &mut Projection)>,
) {
    let Some((_, mut place, mut projection)) = eyes.iter_mut().find(|e| e.0.0 == 0) else { return };
    let Projection::Perspective(lens) = &mut *projection else { return };
    let dt = time.delta_secs().min(0.05);
    let here = *screen.get();
    let fly = &mut *fly;
    // A page that waits for its track leaves the camera alone, and then it still wants what it wanted.
    let found = (*place, lens.fov);
    let want = fly.wanted.filter(|_| fly.seen == Some(found)).unwrap_or(found);
    if here != fly.was {
        let leap = apart(here) || apart(fly.was);
        let cut = leap || Screen::Party == here || Screen::Party == fly.was;
        fly.from = fly.seen.filter(|_| !cut);
        fly.track.clone_from(&now.track);
        (fly.was, fly.since, fly.frames) = (here, 0.0, 0);
        if leap {
            fly.dark = 1.0;
        }
    }
    fly.since += dt;
    fly.frames += 1;
    if fly.to.is_some() {
        fly.dark = (fly.dark + dt / DOWN).min(1.0);
    } else if fly.dark > 0.0 {
        let own = apart(here) || here.flies();
        let stands = own || library.current().is_none_or(|e| e.track.id == now.track);
        if fly.frames > 2 && (stands || fly.since > MOST) {
            fly.dark = (fly.dark - dt / UP).max(0.0);
        }
    }
    let mut sight = want;
    if let Some((from, wide)) = fly.from {
        let far = from.translation.distance(want.0.translation);
        let part = fly.since / (LONG + (far / FAR).min(0.6));
        if part >= 1.0 || now.track != fly.track {
            fly.from = None;
        } else {
            let part = smoothstep(0.0, 1.0, part);
            let ground = library.current().map(|e| &e.track.ground);
            sight = (between(&from, &want.0, part, far, ground), wide + (want.1 - wide) * part);
        }
    }
    // Into the dark it looks closer, and out of it the picture settles.
    sight.1 *= if fly.to.is_some() { 1.0 - 0.22 * fly.dark } else { 1.0 + 0.20 * fly.dark * fly.dark };
    fly.wanted = Some(want);
    fly.seen = Some(sight);
    if sight != found {
        *place = sight.0;
        lens.fov = sight.1;
    }
}

/// On the way from one place to another. The further it is the higher it goes, and never through a hill.
fn between(from: &Transform, to: &Transform, part: f32, far: f32, ground: Option<&Ground>) -> Transform {
    let mut eye = from.translation.lerp(to.translation, part);
    eye.y += (far * 0.16).min(70.0) * (part * std::f32::consts::PI).sin();
    if let Some(ground) = ground.filter(|_| far > 25.0) {
        // Close to both ends the page knows better.
        let free = 4.0 * (part * std::f32::consts::PI).sin();
        eye.y = eye.y.max(ground.high(eye.x as f64, eye.z as f64) as f32 + free);
    }
    Transform { translation: eye, rotation: from.rotation.slerp(to.rotation, part), scale: to.scale }
}

fn draw(fly: Res<Fly>, curtain: Single<(&mut BackgroundColor, &mut Visibility), With<Curtain>>) {
    let (mut back, mut visible) = curtain.into_inner();
    back.set_if_neq(BackgroundColor(night(smoothstep(0.0, 1.0, fly.dark))));
    visible.set_if_neq(if fly.dark > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
}
