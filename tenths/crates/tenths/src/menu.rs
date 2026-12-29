//! The page with all tracks: a picture of each on the left, and everything about the chosen one on the right.

use bevy::input::InputSystems;
use bevy::input::gamepad::gamepad_event_processing_system;
use bevy::prelude::*;
use tenths_sim::ground::Land;

use crate::conditions;
use crate::controls::{Behind, Page, reading};
use crate::game::Screen;
use crate::garage::{Garage, NAMES};
use crate::home::{Place, at_home, at_tracks};
use crate::hud::{DIM, Fonts, INK, dot, night};
use crate::library::{Library, TRACKS, clock, until_next_day};
use crate::mastery::Mastery;
use crate::online::{Online, panel};
use crate::parts::{Holds, MARK, button, foot, goal, ladder, light_up};
use crate::pause::{Pause, stopped};
use crate::replay::Watch;
use crate::style::{self, Comes};
use crate::thumbs::Thumbs;

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Menu), spawn.run_if(at_tracks))
            .add_systems(OnExit(Screen::Menu), despawn)
            .add_systems(PreUpdate, flick.in_set(InputSystems).after(gamepad_event_processing_system))
            .add_systems(
                Update,
                (
                    ask,
                    despawn.run_if(at_home),
                    (
                        pick.run_if(not(reading)),
                        spawn.run_if(
                            resource_exists_and_changed::<Library>
                                .or_else(resource_changed::<Garage>)
                                .or_else(resource_changed::<Place>)
                                .or_else(resource_changed::<Thumbs>)
                                .or_else(resource_exists_and_changed::<Online>)
                                .or_else(any_match_filter::<Added<Gamepad>>),
                        ),
                    )
                        .chain()
                        .run_if(at_tracks),
                )
                    .run_if(in_state(Screen::Menu)),
            );
    }
}

/// Cards in a row.
const ROW: usize = 5;
/// Pixels of a card and of its picture.
const WIDE: f32 = 176.0;
const HIGH: f32 = 78.0;

#[derive(Component)]
struct Menu;

/// The pictures are drawn one after the other as soon as the tracks are there.
fn ask(library: Res<Library>, mut thumbs: ResMut<Thumbs>) {
    if !library.is_changed() {
        return;
    }
    let quiet = thumbs.bypass_change_detection();
    for entry in library.entries[..TRACKS].iter().flatten() {
        quiet.ask(&entry.track);
    }
}

fn despawn(mut commands: Commands, menu: Query<Entity, With<Menu>>) {
    for e in &menu {
        commands.entity(e).despawn();
    }
}

fn words(land: Land) -> &'static str {
    match land {
        Land::Coast => "Cliffs and meadows by the sea",
        Land::Alps => "A green valley under high mountains",
        Land::Canyon => "Red rock and hot dust",
        Land::Autumn => "Autumn woods and quiet lakes",
        Land::Winter => "Mountains under fresh snow",
        Land::City => "Streets around the harbour",
        Land::Lagoon => "White sand and warm water",
        Land::Port => "Boxes, cranes and one ferry",
        Land::Volcano => "Black rock over burning lakes",
        Land::Blossom => "Cherry trees and paper lanterns",
        Land::Salt => "A white lake that mirrors the sky",
        Land::Summit => "Peaks above the clouds",
        Land::Metro => "Tunnels and neon after midnight",
        Land::Timber => "Gravel and jumps through the woods",
        Land::Gorge => "Bridges and walls over a red gorge",
        Land::Airfield => "Can you beat the plane off the ground?",
    }
}

fn spawn(
    mut commands: Commands,
    old: Query<Entity, With<Menu>>,
    fonts: Res<Fonts>,
    library: Res<Library>,
    garage: Res<Garage>,
    (thumbs, online): (Res<Thumbs>, Res<Online>),
    pads: Query<&Gamepad>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    let holds = Holds::of(&pads);
    commands
        .spawn((
            Menu,
            Behind,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: style::page(),
                ..default()
            },
            style::sides(),
        ))
        .with_children(|p| {
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|p| {
                p.spawn((Comes::with_page(-80.0, 0.0), Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, row_gap: px(16), ..default() })).with_children(|p| {
                    p.spawn(fonts.strong("Tracks", style::TITLE, INK));
                    p.spawn(Node { width: px(ROW as f32 * (WIDE + 12.0)), flex_wrap: FlexWrap::Wrap, column_gap: px(12), row_gap: px(12), ..default() }).with_children(|p| {
                        for i in 0..TRACKS {
                            card(p, &fonts, &library, &thumbs, i);
                        }
                    });
                });
                chosen(p, &fonts, &library, &garage, &online, holds);
            });
            let entry = library.current();
            foot(
                p,
                |p| {
                    button(p, &fonts, holds.name("Esc", "B"), "Home", false).observe(|_: On<PointerPress>, mut place: ResMut<Place>| *place = Place::Home);
                    if let Some(entry) = entry {
                        let watch = if entry.best.is_some() { "Watch your best" } else { "Watch the auto driver" };
                        button(p, &fonts, holds.name("V", "Y"), watch, false).observe(
                            |_: On<PointerPress>, mut commands: Commands, library: Res<Library>, mut next: ResMut<NextState<Screen>>| {
                                if let Some(watch) = Watch::best(&library) {
                                    commands.insert_resource(watch);
                                    next.set(Screen::Replay);
                                }
                            },
                        );
                    }
                },
                |p| {
                    if entry.is_some() {
                        button(p, &fonts, holds.name("Enter", "A"), "Drive", true).observe(|_: On<PointerPress>, mut next: ResMut<NextState<Screen>>| next.set(Screen::Race));
                    }
                },
            );
        });
}

/// One track: its picture, its name, your medal and your best time.
fn card(p: &mut ChildSpawnerCommands, fonts: &Fonts, library: &Library, thumbs: &Thumbs, i: usize) {
    let on = library.selected == i;
    let entry = library.entries[i].as_ref().or(library.in_usual_state(i));
    let best = library.best_time(i);
    // Medal times belong to one weather, and only the track in view has those of another.
    let medal = entry.zip(best).filter(|(e, _)| library.is_as_wanted(i, &e.track)).and_then(|(e, t)| e.medal(t));
    let rest = night(if on { 0.95 } else { 0.62 });
    let mut card = p.spawn((
        Node {
            width: px(WIDE),
            flex_direction: FlexDirection::Column,
            border: px(3).all(),
            border_radius: BorderRadius::all(px(style::ROUND)),
            overflow: Overflow::clip(),
            ..default()
        },
        BorderColor::all(if on { MARK } else { Color::NONE }),
        BackgroundColor(rest),
    ));
    card.observe(move |_: On<PointerPress>, mut library: ResMut<Library>, mut next: ResMut<NextState<Screen>>| {
        if library.selected != i {
            library.selected = i;
        } else if library.current().is_some() {
            next.set(Screen::Race);
        }
    })
    .with_children(|p| {
        let picture = Node { width: percent(100), height: px(HIGH), ..default() };
        match entry.and_then(|e| thumbs.get(&e.track)) {
            Some(image) => p.spawn((picture, ImageNode::new(image).with_color(if on { Color::WHITE } else { Color::srgb(0.82, 0.82, 0.82) }), Pickable::IGNORE)),
            None => p.spawn((picture, BackgroundColor(night(0.5)), Pickable::IGNORE)),
        };
        p.spawn((Node { flex_direction: FlexDirection::Column, padding: UiRect::axes(px(10), px(4)), ..default() }, Pickable::IGNORE)).with_children(|p| {
            let ink = if on { INK } else { DIM };
            let name = if i == 0 { "Today's track" } else { entry.map(|e| e.track.name.as_str()).unwrap_or("Laying the road") };
            p.spawn((fonts.strong(name, if name.len() > 15 { 18.0 } else { 22.0 }, INK), Pickable::IGNORE));
            p.spawn((Node { align_items: AlignItems::Center, column_gap: px(8), height: px(24), ..default() }, Pickable::IGNORE)).with_children(|p| {
                if let Some(medal) = medal {
                    p.spawn((dot(medal.color(), 16.0), Pickable::IGNORE));
                }
                p.spawn((fonts.number(best.map_or("Not driven".into(), clock), 18.0, ink), Pickable::IGNORE));
            });
        });
    });
    light_up(&mut card, rest, night(0.95));
}

/// Everything about the track in view, and the way out onto the road.
fn chosen(p: &mut ChildSpawnerCommands, fonts: &Fonts, library: &Library, garage: &Garage, online: &Online, holds: Holds) {
    let entry = library.current();
    let usual = library.in_usual_state(library.selected);
    let any = entry.or(usual);
    let name = if library.selected == 0 { "Today's track" } else { any.map(|e| e.track.name.as_str()).unwrap_or("Laying the road") };
    let laps = any.map_or(0, |e| e.track.laps);
    let land = match entry {
        Some(entry) if laps > 0 => format!("{}, {laps} {}", words(entry.track.ground.land), if laps == 1 { "lap" } else { "laps" }),
        Some(entry) => words(entry.track.ground.land).into(),
        None => "The auto driver tries the road first".into(),
    };
    let column = |gap: f32| Node { flex_direction: FlexDirection::Column, row_gap: px(gap), ..default() };
    p.spawn((Comes::with_page(80.0, 0.0), Node { width: px(400), flex_shrink: 0.0, ..column(16.0) })).with_children(|p| {
        p.spawn((Comes::with_pick(50.0, 0.0), column(0.0))).with_children(|p| {
            // A long name stays on one line.
            p.spawn(fonts.strong(name, match name.len() { 0..=11 => style::NAME, 12..=15 => 48.0, _ => 36.0 }, INK));
            p.spawn(fonts.label(land, 22.0, INK));
            if library.selected == 0 {
                let (h, m) = until_next_day();
                p.spawn(fonts.label(format!("A new one comes in {h} h {m} min"), 22.0, DIM));
            }
        });
        if let Some(entry) = entry.filter(|e| e.proven) {
            let best = entry.best.as_ref().map(|b| b.run.time);
            p.spawn(column(0.0)).with_children(|p| {
                if let Some(best) = best {
                    p.spawn(Node { align_items: AlignItems::Baseline, column_gap: px(12), ..default() }).with_children(|p| {
                        p.spawn(fonts.number(clock(best), 48.0, INK));
                        p.spawn(fonts.label("Your best", 22.0, DIM));
                    });
                }
                p.spawn(fonts.strong(goal(entry, best), 28.0, INK));
                ladder(p, fonts, entry, 372.0, best, None);
            });
        }
        p.spawn(Node { align_items: AlignItems::Start, margin: UiRect::left(px(-12)), ..column(0.0) }).with_children(|p| {
            button(p, fonts, holds.name("G", "X"), &format!("Car: {}", NAMES[garage.car]), false)
                .observe(|_: On<PointerPress>, mut next: ResMut<NextState<Screen>>| next.set(Screen::Garage));
            conditions::way_in(p, fonts, holds, &format!("Time and weather: {}", conditions::words(library)));
            // There are grades once you have driven here.
            if entry.is_some_and(|e| e.proven && e.best.is_some()) {
                button(p, fonts, holds.name("B", "R3"), "Your corners", false).observe(|_: On<PointerPress>, mut mastery: ResMut<Mastery>| mastery.open = true);
            }
        });
        panel(p, fonts, online, library, holds);
    });
}

/// On every page and in the pause the left stick is a D-pad too.
fn flick(screen: Res<State<Screen>>, (pause, page): (Option<Res<Pause>>, Option<Res<Page>>), mut pads: Query<&mut Gamepad>) {
    let on = matches!(screen.get(), Screen::Menu | Screen::Lobby | Screen::Challenge | Screen::School) || stopped(pause, page);
    for mut pad in &mut pads {
        let stick = if on { pad.left_stick() } else { Vec2::ZERO };
        for (button, far) in [
            (GamepadButton::DPadRight, stick.x),
            (GamepadButton::DPadLeft, -stick.x),
            (GamepadButton::DPadUp, stick.y),
            (GamepadButton::DPadDown, -stick.y),
        ] {
            if far > 0.7 {
                pad.digital_mut().press(button);
            } else if far < 0.4 && pad.pressed(button) && pad.get(button).unwrap_or(0.0) < 0.5 {
                pad.digital_mut().release(button);
            }
        }
    }
}

fn pick(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut library: ResMut<Library>,
    (mut place, online): (ResMut<Place>, Res<Online>),
    sheet: Res<Mastery>,
    mut next: ResMut<NextState<Screen>>,
) {
    // The key that led here or closed the page with the corners is still down in the first frame.
    if place.is_changed() || sheet.open || sheet.is_changed() {
        return;
    }
    let pressed = |codes: [KeyCode; 2], button| keys.any_just_pressed(codes) || pads.iter().any(|p| p.just_pressed(button));
    for (codes, button, by) in [
        ([KeyCode::ArrowRight, KeyCode::KeyD], GamepadButton::DPadRight, 1),
        ([KeyCode::ArrowLeft, KeyCode::KeyA], GamepadButton::DPadLeft, -1),
        ([KeyCode::ArrowDown, KeyCode::KeyS], GamepadButton::DPadDown, ROW as isize),
        ([KeyCode::ArrowUp, KeyCode::KeyW], GamepadButton::DPadUp, -(ROW as isize)),
    ] {
        if pressed(codes, button) {
            library.step(by);
        }
    }
    if pressed([KeyCode::Enter, KeyCode::Space], GamepadButton::South)
        && library.current().is_some()
    {
        next.set(Screen::Race);
    }
    if pressed([KeyCode::KeyV; 2], GamepadButton::North)
        && let Some(watch) = Watch::best(&library)
    {
        commands.insert_resource(watch);
        next.set(Screen::Replay);
    }
    if pressed([KeyCode::KeyG; 2], GamepadButton::West) {
        next.set(Screen::Garage);
    }
    if pressed([KeyCode::Escape; 2], GamepadButton::East) {
        *place = Place::Home;
    }
    if keys.just_pressed(KeyCode::KeyO) {
        online.sign_in();
    }
}
