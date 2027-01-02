//! The home of the game: one large button that drives the track of your last race, and every other way to play in a list
//! under it.

use bevy::prelude::*;

use crate::challenge::Days;
use crate::conditions;
use crate::controls::{Behind, Page, turn};
use crate::game::Screen;
use crate::garage::{Garage, NAMES};
use crate::hud::{DIM, Fonts, INK};
use crate::library::{Library, TRACKS};
use crate::list::{List, line};
use crate::lobby::{code_image, join};
use crate::parts::{Holds, button, goal};
use crate::party::Party;
use crate::phones::CAN_JOIN;
use crate::school::School;
use crate::settings::Settings;
use crate::shot::Shot;
use crate::sound::Loud;
use crate::style;

/// Which page of the menu is open.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    #[default]
    Home,
    /// All tracks, with their times, medals and boards.
    Tracks,
}

pub fn at_home(place: Res<Place>) -> bool {
    *place == Place::Home
}

pub fn at_tracks(place: Res<Place>) -> bool {
    *place == Place::Tracks
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Door {
    /// The track of the last race.
    Drive,
    Tracks,
    Challenge,
    Together,
    Garage,
    School,
    Settings,
    Quit,
}

const DOORS: &[Door] = {
    const ALL: &[Door] = &[Door::Drive, Door::Tracks, Door::Challenge, Door::Together, Door::Garage, Door::School, Door::Settings, Door::Quit];
    if cfg!(target_arch = "wasm32") { ALL.split_at(7).0 } else { ALL }
};

impl Door {
    fn name(self) -> &'static str {
        match self {
            Door::Drive => "Drive",
            Door::Tracks => "Tracks",
            Door::Challenge => "Today's challenge",
            Door::Together => "Race together",
            Door::Garage => "Garage",
            Door::School => "Driving school",
            Door::Settings => "Settings",
            Door::Quit => "Quit",
        }
    }

    /// One line about what is behind it.
    fn about(self) -> String {
        match self {
            Door::Drive => "Straight to the start line".into(),
            Door::Tracks if cfg!(target_arch = "wasm32") => format!("All {TRACKS} tracks, with medals and replays"),
            Door::Tracks => format!("All {TRACKS} tracks, with medals, replays and world times"),
            Door::Challenge => "One road and one rule, new every day".into(),
            Door::Together if !CAN_JOIN => "Up to four players on this screen, with controllers".into(),
            Door::Together => "Up to four players on this screen, with controllers or phones".into(),
            Door::Garage => "Pick a car and paint it".into(),
            Door::School => "Short lessons with a teacher".into(),
            Door::Settings => "Graphics, sound and controls".into(),
            Door::Quit => String::new(),
        }
    }
}

#[derive(Resource, Default)]
struct Home {
    /// The door you went through last.
    at: usize,
    /// The code for phones is open.
    code: bool,
}

pub struct HomePlugin;

impl Plugin for HomePlugin {
    fn build(&self, app: &mut App) {
        // Pictures of the menu show the tracks, unless they ask for the home.
        let home = !app.world().contains_resource::<Shot>() || std::env::args().any(|a| a == "--home");
        app.insert_resource(if home { Place::Home } else { Place::Tracks })
            .init_resource::<Home>()
            .add_systems(OnExit(Screen::Menu), clear)
            .add_systems(Update, (clear.run_if(at_tracks), (come_back, ring, write, tell).chain().run_if(at_home)).run_if(in_state(Screen::Menu)))
            // Late in the frame, so the key that opens the next page does nothing on it.
            .add_systems(PostUpdate, choose.run_if(not(state_changed::<Screen>)).before(turn).run_if(in_state(Screen::Menu)));
    }
}

fn track_words(library: &Library, i: usize) -> String {
    let Some(entry) = library.entries[i].as_ref().filter(|e| e.proven) else { return "Laying the track".into() };
    let name = if i == 0 { "Today's track" } else { &entry.track.name };
    format!("{name}, {}", goal(entry, entry.best.as_ref().map(|b| b.run.time)))
}

#[derive(Component)]
struct Front;

/// The line at the foot that belongs to the chosen door.
#[derive(Component)]
struct About;

fn clear(mut commands: Commands, old: Query<Entity, With<Front>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
}

/// The track of the large button is the one behind the page.
fn come_back(
    place: Res<Place>,
    screen: Res<State<Screen>>,
    settings: Res<Settings>,
    shot: Option<Res<Shot>>,
    home: Res<Home>,
    mut list: ResMut<List>,
    mut library: ResMut<Library>,
) {
    if !place.is_changed() && !screen.is_changed() {
        return;
    }
    *list = List::default();
    list.at = home.at;
    let last = settings.last_track();
    if shot.is_none() && library.selected != last {
        library.selected = last;
    }
}

/// Opens the line for phones once somebody asks for it. The address may change while the code is on the screen.
fn ring(time: Res<Time<Real>>, home: Res<Home>, shot: Option<Res<Shot>>, mut party: ResMut<Party>) {
    if !home.code || shot.is_some() {
        return;
    }
    if party.phones.is_none() {
        party.open_line();
    } else if time.elapsed_secs().fract() < time.delta_secs()
        && let Some(phones) = &mut party.phones
    {
        phones.find_address();
    }
}

fn write(
    mut commands: Commands,
    old: Query<Entity, With<Front>>,
    fonts: Res<Fonts>,
    (library, settings, days, school, garage): (Res<Library>, Res<Settings>, Res<Days>, Res<School>, Res<Garage>),
    party: Res<Party>,
    pads: Query<&Gamepad>,
    (home, list): (Res<Home>, Res<List>),
    mut images: ResMut<Assets<Image>>,
    mut code: Local<(String, Handle<Image>)>,
    mut was: Local<String>,
) {
    let holds = Holds::of(&pads);
    let more = |door: Door| match door {
        Door::Drive => track_words(&library, settings.last_track()),
        Door::Challenge if days.book.mark(days.today).medal > 0 => "Won".into(),
        Door::Garage => NAMES[garage.car].into(),
        Door::School if school.total() > 0 => format!("{} of 18", school.total()),
        _ => String::new(),
    };
    let lines: Vec<String> = DOORS.iter().copied().map(more).collect();
    let guest = party.waiting.first().map(|w| w.2.clone());
    let now = format!("{lines:?} {holds:?} {} {guest:?} {} {}", home.code, party.address(), conditions::words(&library));
    if *was == now && !old.is_empty() {
        return;
    }
    *was = now;
    // Only what is new on the screen slides in.
    let fresh = old.is_empty();
    for e in &old {
        commands.entity(e).despawn();
    }
    if home.code && code.0 != party.address() {
        *code = (party.address().into(), images.add(code_image(party.address())));
    }
    commands
        .spawn((
            Front,
            Behind,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: style::page(),
                ..default()
            },
            style::left(),
        ))
        .with_children(|p| {
            p.spawn((Node { flex_direction: FlexDirection::Column, ..default() }, Pickable::IGNORE)).with_children(|p| {
                p.spawn((fonts.strong("Tenths", style::NAME, INK), Pickable::IGNORE));
                p.spawn((Node { height: px(32), ..default() }, Pickable::IGNORE));
                for (no, (door, more)) in DOORS.iter().copied().zip(&lines).enumerate() {
                    line(p, &fonts, holds, list.at, no, (door.name(), more.as_str()), door == Door::Drive, fresh);
                }
            });
            p.spawn((About, fonts.label(DOORS[list.at].about(), 22.0, DIM), Pickable::IGNORE));
        });
    commands
        .spawn((Front, Behind, Pickable::IGNORE, Node { position_type: PositionType::Absolute, right: px(56), bottom: px(32), ..default() }))
        .with_children(|p| {
            if let Some(name) = guest {
                p.spawn((fonts.strong(format!("{name} leads with the phone"), 22.0, INK), Pickable::IGNORE));
            } else if home.code {
                join(p, &fonts, &party, code.1.clone());
            } else {
                p.spawn((Node { column_gap: px(12), ..default() }, Pickable::IGNORE)).with_children(|p| {
                    conditions::way_in(p, &fonts, holds, &format!("Time and weather: {}", conditions::words(&library)));
                    if CAN_JOIN {
                        button(p, &fonts, holds.name("P", "X"), "Play with your phone", false).observe(|_: On<PointerPress>, mut home: ResMut<Home>| home.code = true);
                    }
                });
            }
        });
}

fn tell(list: Res<List>, about: Option<Single<&mut Text, With<About>>>) {
    if let Some(mut about) = about {
        about.set_if_neq(Text(DOORS[list.at].about()));
    }
}

fn choose(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    settings: Res<Settings>,
    mut library: ResMut<Library>,
    mut place: ResMut<Place>,
    (mut home, mut list, mut page): (ResMut<Home>, ResMut<List>, ResMut<Page>),
    mut next: ResMut<NextState<Screen>>,
    mut exit: MessageWriter<AppExit>,
    mut loud: MessageWriter<Loud>,
) {
    // The key that led here is still down in the first frame.
    if place.is_changed() || *place != Place::Home || page.open {
        return;
    }
    let pressed = |code: KeyCode, button| keys.just_pressed(code) || pads.iter().any(|p| p.just_pressed(button));
    if CAN_JOIN && pressed(KeyCode::KeyP, GamepadButton::West) {
        home.code = !home.code;
    }
    if pressed(KeyCode::Escape, GamepadButton::East) {
        if home.code {
            home.code = false;
        } else {
            list.at = DOORS.len() - 1;
        }
    }
    let quick = pressed(KeyCode::KeyR, GamepadButton::North).then_some(0);
    let Some(no) = quick.or_else(|| list.walk(DOORS.len(), &keys, &pads, &mut loud)) else { return };
    home.at = no;
    match DOORS[no] {
        Door::Drive => {
            let last = settings.last_track();
            // A track that is still being laid is not ready to race.
            if library.entries[last].as_ref().is_some_and(|e| e.proven) {
                if library.selected != last {
                    library.selected = last;
                }
                next.set(Screen::Race);
            }
        }
        Door::Tracks => *place = Place::Tracks,
        Door::Challenge => next.set(Screen::Challenge),
        Door::Together => next.set(Screen::Lobby),
        Door::Garage => next.set(Screen::Garage),
        Door::School => next.set(Screen::School),
        Door::Settings => page.open = true,
        Door::Quit => {
            exit.write(AppExit::Success);
        }
    }
}
