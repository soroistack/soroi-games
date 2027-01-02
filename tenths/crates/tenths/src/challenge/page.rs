//! The page of the challenge: what is different, the three medal times, and all days so far to go back to.

use bevy::prelude::*;
use tenths_sim::challenge::FIRST;
use tenths_sim::daily::Date;

use super::card::{about, row_words};
use super::{Days, date, weekday};
use crate::controls::{Behind, reading};
use crate::game::Screen;
use crate::hud::{DIM, Fonts, INK, dot, night};
use crate::library::{Entry, Library, Medal, clock, until_next_day};
use crate::parts::{Holds, MARK, button, cap, foot, goal, ladder, light_up};
use crate::replay::Watch;
use crate::sound::Loud;
use crate::style::{self, Comes};
use crate::synth::{Kind, Strike};

pub fn plugin(app: &mut App) {
    app.add_systems(OnExit(Screen::Challenge), clear).add_systems(
        Update,
        (
            // The key that led here from a race is still down in the first frame.
            keys.run_if(not(state_changed::<Screen>).and_then(not(reading))),
            write.run_if(
                state_changed::<Screen>
                    .or_else(resource_changed::<Days>)
                    .or_else(resource_changed::<Library>)
                    .or_else(any_match_filter::<Added<Gamepad>>),
            ),
        )
            .chain()
            .run_if(in_state(Screen::Challenge)),
    );
}

#[derive(Component)]
struct Page;

fn clear(mut commands: Commands, old: Query<Entity, With<Page>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
}

/// Weeks in view.
const WEEKS: i64 = 5;

fn keys(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    library: Res<Library>,
    mut days: ResMut<Days>,
    mut next: ResMut<NextState<Screen>>,
    mut loud: MessageWriter<Loud>,
) {
    let pressed = |codes: [KeyCode; 2], button| keys.any_just_pressed(codes) || pads.iter().any(|p| p.just_pressed(button));
    let by = [
        ([KeyCode::ArrowLeft, KeyCode::KeyA], GamepadButton::DPadLeft, -1),
        ([KeyCode::ArrowRight, KeyCode::KeyD], GamepadButton::DPadRight, 1),
        ([KeyCode::ArrowUp, KeyCode::KeyW], GamepadButton::DPadUp, -7),
        ([KeyCode::ArrowDown, KeyCode::KeyS], GamepadButton::DPadDown, 7),
    ]
    .into_iter()
    .find(|(codes, button, _)| pressed(*codes, *button))
    .map_or(0, |b| b.2);
    let to = (days.day + by).clamp(FIRST, days.today);
    if to != days.day {
        days.choose(to);
        loud.write(Loud(Strike { kind: Kind::Bell(660.0 + 22.0 * weekday(to) as f32), loud: 0.12, wait: 0.0, pan: 0.0 }));
    } else if pressed([KeyCode::Escape; 2], GamepadButton::East) {
        next.set(Screen::Menu);
    } else if pressed([KeyCode::Enter, KeyCode::Space], GamepadButton::South) && library.current().is_some() {
        next.set(Screen::Race);
    } else if pressed([KeyCode::KeyV; 2], GamepadButton::North)
        && let Some(watch) = Watch::best(&library)
    {
        commands.insert_resource(watch);
        next.set(Screen::Replay);
    }
}

fn write(mut commands: Commands, fonts: Res<Fonts>, days: Res<Days>, library: Res<Library>, pads: Query<&Gamepad>, old: Query<Entity, With<Page>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
    let holds = Holds::of(&pads);
    let full = Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() };
    commands
        .spawn((
            (Page, Behind),
            Node {
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: style::page(),
                ..full
            },
            style::sides(),
        ))
        .with_children(|p| {
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|p| {
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(32), ..default() }).with_children(|p| {
                    told(p, &fonts, &days);
                    if let Some(entry) = library.current() {
                        stands(p, &fonts, &days, entry);
                    }
                });
                calendar(p, &fonts, &days, holds);
            });
            let entry = library.current();
            foot(
                p,
                |p| {
                    button(p, &fonts, holds.name("Esc", "B"), "Home", false).observe(|_: On<PointerPress>, mut next: ResMut<NextState<Screen>>| next.set(Screen::Menu));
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

/// What this day is about.
fn told(p: &mut ChildSpawnerCommands, fonts: &Fonts, days: &Days) {
    let challenge = days.of(days.day);
    let title = if days.day == days.today { "Today's challenge".into() } else { date(days.day) };
    p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
        p.spawn(fonts.strong(title, style::TITLE, INK));
        p.spawn((Comes::with_pick(-70.0, 0.0), Node { flex_direction: FlexDirection::Column, row_gap: px(4), margin: UiRect::top(px(16)), ..default() })).with_children(|p| {
            p.spawn(fonts.strong(challenge.map_or("Laying the road", |c| c.twist.title()), style::NAME, INK));
            p.spawn(fonts.strong(challenge.map_or("The auto driver tries it first", |c| c.twist.words()), 28.0, INK));
            if let Some(challenge) = challenge {
                p.spawn(fonts.label(about(challenge), 22.0, INK));
            }
        });
        if days.day == days.today {
            let (h, m) = until_next_day();
            p.spawn(fonts.label(format!("A new one comes in {h} h {m} min"), 22.0, DIM));
        }
    });
}

/// Your best and the medals.
fn stands(p: &mut ChildSpawnerCommands, fonts: &Fonts, days: &Days, entry: &Entry) {
    let tries = days.book.mark(days.day).tries;
    let best = entry.best.as_ref().map(|b| b.run.time);
    p.spawn((Comes::with_page(-70.0, 0.0), Node { flex_direction: FlexDirection::Column, ..default() })).with_children(|p| {
        if let Some(best) = best {
            p.spawn(Node { align_items: AlignItems::Baseline, column_gap: px(12), ..default() }).with_children(|p| {
                p.spawn(fonts.number(clock(best), 48.0, INK));
                p.spawn(fonts.label(format!("Your best in {tries} {}", if tries == 1 { "try" } else { "tries" }), 22.0, DIM));
            });
        }
        p.spawn(fonts.strong(goal(entry, best), 28.0, INK));
        ladder(p, fonts, entry, 520.0, best, None);
    });
}

fn calendar(p: &mut ChildSpawnerCommands, fonts: &Fonts, days: &Days, holds: Holds) {
    const WIDE: f32 = 66.0;
    let monday = |day: i64| day - weekday(day) as i64;
    let first = (monday(days.today) - 7 * (WEEKS - 1)).min(monday(days.day));
    p.spawn((Comes::with_page(80.0, 0.0), Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() })).with_children(|p| {
        p.spawn(fonts.strong(row_words(days), 28.0, INK));
        let (won, longest) = (days.book.won(), days.book.longest());
        if won > 0 {
            p.spawn(fonts.label(format!("{won} {} with a medal, longest row {longest}", if won == 1 { "day" } else { "days" }), 22.0, DIM));
        }
        p.spawn(Node { margin: UiRect::top(px(14)), ..default() }).with_children(|p| {
            for name in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] {
                p.spawn(Node { width: px(WIDE), justify_content: JustifyContent::Center, ..default() }).with_child(fonts.label(name, 18.0, DIM));
            }
        });
        for week in 0..WEEKS {
            p.spawn(Node::default()).with_children(|p| {
                for day in (0..7).map(|i| first + week * 7 + i) {
                    cell(p, fonts, days, day, WIDE);
                }
            });
        }
        p.spawn(Node { column_gap: px(8), margin: UiRect::top(px(10)), align_items: AlignItems::Center, ..default() }).with_children(|p| {
            cap(p, fonts, if holds == Holds::Keys { "Left Right Up Down" } else { "D-pad" });
            p.spawn(fonts.label("Another day. Only today counts for the row", 18.0, DIM));
        });
    });
}

/// One day: its number, and the medal you have. A medal won later is a small one.
fn cell(p: &mut ChildSpawnerCommands, fonts: &Fonts, days: &Days, day: i64, wide: f32) {
    let node = Node {
        width: px(wide),
        height: px(62),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        row_gap: px(5),
        border: UiRect::all(px(3)),
        border_radius: BorderRadius::all(px(style::ROUND)),
        ..default()
    };
    let number = Date::from_days(day).day.to_string();
    if !(FIRST..=days.today).contains(&day) {
        p.spawn(node).with_child(fonts.number(number, 18.0, INK.with_alpha(0.22)));
        return;
    }
    let (on, mark) = (day == days.day, days.book.mark(day));
    let rest = if on { night(0.85) } else { Color::NONE };
    let line = if on { MARK } else if day == days.today { INK } else { Color::NONE };
    let mut cell = p.spawn((node, BorderColor::all(line), BackgroundColor(rest)));
    cell.observe(move |_: On<PointerPress>, mut days: ResMut<Days>| days.choose(day)).with_children(|p| {
        p.spawn((fonts.number(number, 18.0, if on || day == days.today { INK } else { DIM }), Pickable::IGNORE));
        let (color, size) = match mark.medal.checked_sub(1).map(|m| Medal::ALL[m as usize]) {
            Some(medal) => (medal.color(), if mark.own { 22.0 } else { 13.0 }),
            None => (INK.with_alpha(0.12), 13.0),
        };
        p.spawn((Node { height: px(24), align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_child((dot(color, size), Pickable::IGNORE));
    });
    light_up(&mut cell, rest, night(0.6));
}
