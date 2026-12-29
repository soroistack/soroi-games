//! The page where you choose the time of day and the weather. The world behind it follows at once, and the choice stays
//! for all tracks until you change it.

use bevy::prelude::*;
use tenths_sim::weather::Weather;

use crate::controls::Page;
use crate::game::{Drive, Screen};
use crate::hud::{DIM, Fonts, INK};
use crate::library::{Library, TRACKS, clock};
use crate::parts::{Holds, MARK, button, foot, light_up};
use crate::pause::Pause;
use crate::settings::Settings;
use crate::shot::Shot;
use crate::style;
use crate::weather::{TIMES, title, turn};
use crate::world::mood_of;

pub struct ConditionsPlugin;

impl Plugin for ConditionsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Side>().add_systems(Update, keep.run_if(resource_changed::<Library>.and_then(not(resource_exists::<Shot>))));
    }
}

/// The list the arrows move in: 0 the time of day, 1 the weather.
#[derive(Resource, Default)]
pub struct Side(usize);

fn keep(library: Res<Library>, mut settings: ResMut<Settings>) {
    if (settings.weather, settings.hour) != (library.weather, library.hour) {
        (settings.weather, settings.hour) = (library.weather, library.hour);
    }
}

/// What is chosen, in a few words.
pub fn words(library: &Library) -> String {
    let hour = TIMES.iter().find(|t| Some(t.0) == library.hour).map(|t| t.1.to_lowercase());
    let all: Vec<String> = hour.into_iter().chain(library.weather.map(|w| title(w).to_lowercase())).collect();
    if all.is_empty() { "as the track".into() } else { all.join(", ") }
}

/// The way to the page, for all pages that have a track.
pub fn way_in(p: &mut ChildSpawnerCommands, fonts: &Fonts, holds: Holds, does: &str) {
    button(p, fonts, holds.name("Z", "LT"), does, false).observe(|_: On<PointerPress>, mut page: ResMut<Page>| page.open_sky());
}

fn about_weather(weather: Option<Weather>) -> &'static str {
    match weather {
        None => "The weather that the medals are made for.",
        Some(Weather::Clear) => "Blue sky and a dry road. Your usual times count.",
        Some(Weather::Clouds) => "Grey sky and a dry road. Your usual times count.",
        Some(Weather::Fog) => "You see less, the car feels nothing. Your usual times count.",
        Some(Weather::Shower) => "The road gets wet and dries again. It has its own best times and ghosts.",
        Some(Weather::Rain) => "Less grip and puddles. It has its own best times and ghosts.",
        Some(Weather::Storm) => "The least grip, wind and lightning. It has its own best times and ghosts.",
        Some(Weather::Snow) => "Snow covers the road more and more. It has its own best times and ghosts.",
        Some(Weather::Wind) => "Gusts push the car in the air. It has its own best times and ghosts.",
    }
}

fn step(library: &mut Library, side: usize, by: isize) {
    if side == 0 {
        library.hour = turn(library.hour, &TIMES.map(|t| t.0), by);
    } else {
        library.weather = turn(library.weather, &Weather::ALL, by);
    }
}

fn surprise(library: &mut Library) {
    library.hour = fastrand::choice(TIMES).map(|t| t.0);
    library.weather = fastrand::choice(Weather::ALL);
}

pub fn keys(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    pause: Res<Pause>,
    (mut page, mut side): (ResMut<Page>, ResMut<Side>),
    mut library: ResMut<Library>,
) {
    let pressed = |keys: &ButtonInput<KeyCode>, codes: &[KeyCode], buttons: &[GamepadButton]| {
        keys.any_just_pressed(codes.iter().copied()) || pads.iter().any(|p| p.any_just_pressed(buttons.iter().copied()))
    };
    if !page.open {
        let here = match screen.get() {
            Screen::Menu | Screen::Lobby => true,
            Screen::Race => pause.on || drive.is_some_and(|d| d.outcome.is_some()),
            _ => false,
        };
        if here && library.selected < TRACKS && pressed(&keys, &[KeyCode::KeyZ], &[GamepadButton::LeftTrigger2]) {
            page.open_sky();
        }
        return;
    }
    // The key that opened it is still down in this frame.
    if !page.sky || page.is_changed() {
        return;
    }
    let ends = [KeyCode::Escape, KeyCode::Enter, KeyCode::Space, KeyCode::KeyZ, KeyCode::KeyC];
    if pressed(&keys, &ends, &[GamepadButton::East, GamepadButton::South, GamepadButton::Start, GamepadButton::LeftTrigger2]) {
        page.close();
        // Held a little longer, these would put the car back on the road.
        for key in ends {
            keys.reset(key);
        }
        return;
    }
    if pressed(&keys, &[KeyCode::ArrowLeft, KeyCode::KeyA], &[GamepadButton::DPadLeft]) {
        side.0 = 0;
    }
    if pressed(&keys, &[KeyCode::ArrowRight, KeyCode::KeyD], &[GamepadButton::DPadRight]) {
        side.0 = 1;
    }
    if pressed(&keys, &[KeyCode::ArrowDown, KeyCode::KeyS], &[GamepadButton::DPadDown]) {
        step(&mut library, side.0, 1);
    }
    if pressed(&keys, &[KeyCode::ArrowUp, KeyCode::KeyW], &[GamepadButton::DPadUp]) {
        step(&mut library, side.0, -1);
    }
    if pressed(&keys, &[KeyCode::KeyX], &[GamepadButton::West]) {
        surprise(&mut library);
    }
    if pressed(&keys, &[KeyCode::Backspace], &[GamepadButton::North]) {
        (library.hour, library.weather) = (None, None);
    }
}

#[derive(Component)]
pub struct Over;

pub fn show(
    mut commands: Commands,
    page: Res<Page>,
    side: Res<Side>,
    library: Res<Library>,
    fonts: Res<Fonts>,
    pads: Query<&Gamepad>,
    old: Query<Entity, With<Over>>,
    mut was: Local<Option<(usize, Option<usize>, Option<Weather>, Holds, usize, bool, Option<u32>)>>,
) {
    let holds = Holds::of(&pads);
    let ready = library.current().is_some();
    let best = library.best_time(library.selected);
    let now = (page.open && page.sky).then(|| (side.0, library.hour, library.weather, holds, library.selected, ready, best));
    if *was == now {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    *was = now;
    if now.is_none() {
        return;
    }
    let own = library.in_usual_state(library.selected).map(|e| mood_of(&e.track, None));
    let own = TIMES.iter().find(|t| Some(t.0) == own).map_or("", |t| t.1);
    let column = |gap: f32| Node { flex_direction: FlexDirection::Column, row_gap: px(gap), ..default() };
    commands
        .spawn((
            Over,
            GlobalZIndex(20),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Start,
                padding: style::page(),
                ..column(0.0)
            },
            style::settings(),
        ))
        .with_children(|p| {
            p.spawn(column(12.0)).with_children(|p| {
                p.spawn(fonts.strong("Time and weather", style::TITLE, INK));
                p.spawn(Node { column_gap: px(32), margin: UiRect::left(px(-12)), ..default() }).with_children(|p| {
                    p.spawn(Node { width: px(290), ..column(2.0) }).with_children(|p| {
                        head(p, &fonts, "Time of day", side.0 == 0);
                        line(p, &fonts, "As the track", own, library.hour.is_none(), side.0 == 0, |l| l.hour = None, 0);
                        for (hour, name) in TIMES {
                            line(p, &fonts, name, "", library.hour == Some(hour), side.0 == 0, move |l| l.hour = Some(hour), 0);
                        }
                    });
                    p.spawn(Node { width: px(290), ..column(2.0) }).with_children(|p| {
                        head(p, &fonts, "Weather", side.0 == 1);
                        line(p, &fonts, "As the track", "", library.weather.is_none(), side.0 == 1, |l| l.weather = None, 1);
                        for weather in Weather::ALL {
                            let more = if weather.is_felt() { "own times" } else { "" };
                            line(p, &fonts, title(weather), more, library.weather == Some(weather), side.0 == 1, move |l| l.weather = Some(weather), 1);
                        }
                    });
                });
            });
            p.spawn(column(4.0)).with_children(|p| {
                p.spawn(fonts.label("The time of day only changes the look. Your times stay the same.", 22.0, INK));
                p.spawn(fonts.label(about_weather(library.weather), 22.0, INK));
                let best = match best {
                    _ if !ready => "The auto driver tries the road first".into(),
                    Some(best) => format!("Your best here: {}", clock(best)),
                    None => "Not driven yet".into(),
                };
                p.spawn(fonts.label(best, 22.0, DIM));
                p.spawn(Node { height: px(8), ..default() });
                foot(
                    p,
                    |p| {
                        button(p, &fonts, holds.name("Enter", "A"), "Done", false).observe(|_: On<PointerPress>, mut page: ResMut<Page>| page.close());
                        button(p, &fonts, holds.name("X", "X"), "Surprise me", false).observe(|_: On<PointerPress>, mut library: ResMut<Library>| surprise(&mut library));
                        if (library.hour, library.weather) != (None, None) {
                            button(p, &fonts, holds.name("Back", "Y"), "As the track", false)
                                .observe(|_: On<PointerPress>, mut library: ResMut<Library>| (library.hour, library.weather) = (None, None));
                        }
                    },
                    |_| {},
                );
            });
        });
}

fn head(p: &mut ChildSpawnerCommands, fonts: &Fonts, words: &str, here: bool) {
    p.spawn(Node { padding: UiRect { left: px(12), bottom: px(6), ..default() }, ..default() }).with_child(fonts.strong(words, 22.0, if here { INK } else { DIM }));
}

/// One choice. The mark shows what is taken.
fn line(p: &mut ChildSpawnerCommands, fonts: &Fonts, words: &str, more: &str, on: bool, here: bool, take: impl Fn(&mut Library) + Send + Sync + 'static, side: usize) {
    let rest = style::lit(match (on, here) {
        (true, true) => 1.0,
        (true, false) => 0.5,
        _ => 0.0,
    });
    let mut line = p.spawn((
        Node {
            height: px(36),
            align_items: AlignItems::Center,
            column_gap: px(12),
            padding: UiRect::axes(px(12), px(0)),
            border: UiRect::left(px(4)),
            border_radius: BorderRadius::all(px(style::ROUND)),
            ..default()
        },
        BorderColor::all(if on { MARK } else { Color::NONE }),
        BackgroundColor(rest),
    ));
    line.observe(move |_: On<PointerPress>, mut library: ResMut<Library>, mut now: ResMut<Side>| {
        take(&mut library);
        now.0 = side;
    })
    .with_children(|p| {
        p.spawn((Node { flex_grow: 1.0, ..default() }, fonts.strong(words, 22.0, INK), Pickable::IGNORE));
        if !more.is_empty() {
            p.spawn((fonts.label(more, 18.0, DIM), Pickable::IGNORE));
        }
    });
    light_up(&mut line, rest, style::lit(1.0));
}
