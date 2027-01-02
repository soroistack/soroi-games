//! One short line of help the first time you are somewhere. Each is seen once and then never again.

use bevy::prelude::*;
use tenths_sim::car::HZ;

use crate::controls::Page;
use crate::game::{Drive, Screen, Seat};
use crate::home::Place;
use crate::hud::{Fonts, INK, night};
use crate::parts::Holds;
use crate::pause::{Pause, stopped};
use crate::settings::Settings;
use crate::shot::Shot;

/// Seconds a hint stays, and how long it has to be there to count as seen.
const STAYS: f32 = 9.0;
const SEEN: f32 = 2.5;
/// Seconds it takes to slide in.
const IN: f32 = 0.3;

pub struct HintsPlugin;

impl Plugin for HintsPlugin {
    fn build(&self, app: &mut App) {
        if app.world().get_resource::<Shot>().is_none_or(|s| s.fresh) {
            app.add_systems(Update, (turn, rise).chain());
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hint {
    Home,
    Tracks,
    Slide,
    Again,
}

impl Hint {
    fn bit(self) -> u32 {
        1 << self as u32
    }

    fn words(self, holds: Holds) -> String {
        match self {
            Hint::Home if holds == Holds::Keys => "Choose with Up and Down, then press Enter".into(),
            Hint::Home => format!("Choose with the stick, then press {}", holds.name("", "A")),
            Hint::Tracks if holds == Holds::Keys => "Choose a track with the arrows, then press Enter".into(),
            Hint::Tracks => format!("Choose a track with the stick, then press {}", holds.name("", "A")),
            Hint::Slide => format!("Tap {} while you steer to slide around a corner", holds.name("S", "LT")),
            Hint::Again => format!("{} starts over at once. Try as often as you like", holds.name("R", "Y")),
        }
    }

    /// Pixels from the bottom, where the page has room.
    fn bottom(self) -> f32 {
        match self {
            Hint::Home | Hint::Tracks => 40.0,
            // Under the car, between the time and the speed.
            Hint::Slide | Hint::Again => 36.0,
        }
    }
}

/// Seconds since it came.
#[derive(Component)]
#[require(UiTransform)]
struct Line(f32);

fn turn(
    mut commands: Commands,
    time: Res<Time<Real>>,
    screen: Res<State<Screen>>,
    place: Res<Place>,
    (pause, page): (Option<Res<Pause>>, Option<Res<Page>>),
    fonts: Res<Fonts>,
    pads: Query<&Gamepad>,
    drive: Option<Res<Drive>>,
    seats: Query<&Seat>,
    mut settings: ResMut<Settings>,
    lines: Query<Entity, With<Line>>,
    mut now: Local<Option<(Hint, f32)>>,
) {
    let new = |hint: Hint| settings.hints & hint.bit() == 0;
    let waits = stopped(pause, page);
    let mut want = match screen.get() {
        _ if waits => None,
        Screen::Menu if *place == Place::Home => Some(Hint::Home),
        Screen::Menu => Some(Hint::Tracks),
        Screen::Race => drive
            .filter(|d| !d.auto && d.outcome.is_none())
            .and_then(|_| seats.iter().next())
            .filter(|s| s.race.started)
            .and_then(|s| match s.race.ticks / HZ {
                3..12 if new(Hint::Slide) => Some(Hint::Slide),
                3..30 if !new(Hint::Slide) => Some(Hint::Again),
                _ => None,
            }),
        _ => None,
    }
    .filter(|h| new(*h));
    if let Some((hint, since)) = *now {
        let since = since + time.delta_secs();
        *now = Some((hint, since));
        if want == Some(hint) && since < STAYS {
            return;
        }
        if since > SEEN {
            settings.hints |= hint.bit();
            want = want.filter(|w| *w != hint);
        }
        *now = None;
        for e in &lines {
            commands.entity(e).despawn();
        }
    }
    let Some(hint) = want else { return };
    *now = Some((hint, 0.0));
    commands
        .spawn((
            Line(0.0),
            Pickable::IGNORE,
            GlobalZIndex(15),
            Node { position_type: PositionType::Absolute, width: percent(100), bottom: px(hint.bottom()), justify_content: JustifyContent::Center, ..default() },
        ))
        .with_children(|p| {
            p.spawn((Pickable::IGNORE, Node { padding: UiRect::axes(px(24), px(12)), border_radius: BorderRadius::all(px(8)), ..default() }, BackgroundColor(night(0.82))))
                .with_child((fonts.strong(hint.words(Holds::of(&pads)), 22.0, INK), Pickable::IGNORE));
        });
}

fn rise(time: Res<Time<Real>>, mut lines: Query<(&mut Line, &mut UiTransform)>) {
    for (mut line, mut transform) in &mut lines {
        line.0 += time.delta_secs();
        let left = 1.0 - (line.0 / IN).min(1.0);
        transform.set_if_neq(UiTransform::from_translation(Val2::px(0.0, 260.0 * left.powi(3))));
    }
}
