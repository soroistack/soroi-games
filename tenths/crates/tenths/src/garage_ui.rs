//! The words in the garage: the cars, what can be changed, and what you still have to earn.

use bevy::prelude::*;

use crate::controls::{Behind, reading};
use crate::game::Screen;
use crate::garage::{CARS, Garage, NAMES, USUAL, talents, way};
use crate::hud::{DIM, Fonts, INK, night};
use crate::library::Library;
use crate::livery::{NEW, Need, Row};
use crate::parts::{Holds, MARK, button, foot, light_up};
use crate::ring::Stop;
use crate::showroom::Desk;
use crate::style::{self, Comes};

pub struct GarageUiPlugin;

impl Plugin for GarageUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Typed>()
            .add_systems(OnExit(Screen::Garage), clear)
            .add_systems(
                Update,
                (pick.run_if(not(reading)), spawn.run_if(state_changed::<Screen>.or_else(resource_changed::<Desk>).or_else(resource_changed::<Garage>)))
                    .chain()
                    .run_if(in_state(Screen::Garage)),
            );
    }
}

#[derive(Component)]
struct Panel;

/// Digits typed for the number, and how long ago the last one came.
#[derive(Resource, Default)]
struct Typed(usize, f32);

fn clear(mut commands: Commands, old: Query<Entity, With<Panel>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
}

/// The choice is made when you have it. Otherwise the car only tries it on.
fn choose(garage: &mut Garage, desk: &mut Desk, i: usize) {
    let Some(row) = desk.row() else {
        garage.pick(i);
        return;
    };
    if garage.has(row, i) {
        desk.trying = None;
        if garage.look(garage.car).get(row) != i {
            garage.choose(row, i);
        }
    } else {
        desk.trying = Some(i);
    }
}

fn go_to(desk: &mut Desk, row: usize) {
    if desk.row != row {
        *desk = Desk { row, ..default() };
    }
}

/// Draws lots among what you have.
fn surprise(garage: &mut Garage) {
    for (row, _) in Row::ALL {
        let own: Vec<usize> = (0..row.count())
            .filter(|i| garage.has(row, *i) && (row != Row::Second || *i != garage.look(garage.car).main as usize))
            .collect();
        garage.choose(row, own[fastrand::usize(..own.len())]);
    }
}

fn spawn(
    mut commands: Commands,
    old: Query<Entity, With<Panel>>,
    fonts: Res<Fonts>,
    garage: Res<Garage>,
    desk: Res<Desk>,
    pads: Query<&Gamepad>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    let holds = Holds::of(&pads);
    let look = garage.look(garage.car);
    commands
        .spawn((
            (Panel, Behind),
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
            style::garage(),
        ))
        .with_children(|p| {
            p.spawn((Node { justify_content: JustifyContent::SpaceBetween, ..default() }, Pickable::IGNORE)).with_children(|p| {
                p.spawn((Node { flex_direction: FlexDirection::Column, ..default() }, Pickable::IGNORE, Comes::with_page(-90.0, 0.0))).with_children(|p| {
                    p.spawn((fonts.strong("Garage", style::TITLE, INK), Pickable::IGNORE));
                    let line = Node { width: px(460), flex_wrap: FlexWrap::Wrap, margin: UiRect { left: px(-12), top: px(8), bottom: px(12), ..default() }, ..default() };
                    p.spawn((line, Pickable::IGNORE)).with_children(|p| {
                        for (i, name) in NAMES.into_iter().enumerate() {
                            let on = garage.car == i;
                            let ink = if on { INK } else { DIM };
                            let rest = style::lit(if on && desk.row == 0 { 1.0 } else { 0.0 });
                            let mut car = p.spawn((
                                Node { width: percent(100.0 / USUAL as f32), padding: UiRect::axes(px(12), px(4)), border: UiRect::bottom(px(3)), border_radius: BorderRadius::top(px(style::ROUND)), ..default() },
                                BorderColor::all(if on { MARK } else { Color::NONE }),
                                BackgroundColor(rest),
                            ));
                            car.observe(move |_: On<PointerPress>, mut garage: ResMut<Garage>, mut desk: ResMut<Desk>| {
                                go_to(&mut desk, 0);
                                garage.pick(i);
                            })
                            .with_child((fonts.strong(name, 24.0, ink), Pickable::IGNORE));
                            light_up(&mut car, rest, style::lit(1.0));
                        }
                    });
                    for (k, (row, name)) in Row::ALL.into_iter().enumerate() {
                        let on = desk.row == k + 1;
                        let now = desk.trying.filter(|_| on).unwrap_or(look.get(row));
                        let rest = style::lit(if on { 1.0 } else { 0.0 });
                        let mut line = p.spawn((
                            Node { align_items: AlignItems::Center, width: px(460), height: px(37), margin: UiRect::left(px(-12)), padding: UiRect::left(px(12)), border_radius: BorderRadius::all(px(style::ROUND)), ..default() },
                            BackgroundColor(rest),
                        ));
                        line.observe(move |_: On<PointerPress>, mut desk: ResMut<Desk>| go_to(&mut desk, k + 1)).with_children(|p| {
                            p.spawn((Node { width: px(150), ..default() }, Pickable::IGNORE)).with_child((fonts.strong(name, 18.0, if on { INK } else { DIM }), Pickable::IGNORE));
                            let (words, color, _) = row.choice(now);
                            if let Some(color) = color {
                                p.spawn((swatch(color, 16.0, None), Pickable::IGNORE));
                            }
                            p.spawn((
                                Node { margin: UiRect::left(px(if color.is_some() { 9 } else { 0 })), ..default() },
                                Pickable::IGNORE,
                            ))
                            .with_child((fonts.label(words, 18.0, if on { INK } else { DIM }), Pickable::IGNORE));
                        });
                        light_up(&mut line, rest, style::lit(1.0));
                        if on {
                            choices(p, &fonts, &garage, row, now);
                        }
                    }
                });
                p.spawn((Comes::with_pick(50.0, 0.0), Node { flex_direction: FlexDirection::Column, width: px(440), row_gap: px(8), ..default() }, Pickable::IGNORE)).with_children(|p| {
                    p.spawn((fonts.strong(NAMES[garage.car], style::NAME, INK), Pickable::IGNORE));
                    p.spawn((fonts.label(way(garage.car), 22.0, INK), Pickable::IGNORE));
                    for (name, share) in talents(garage.car) {
                        p.spawn((Node { align_items: AlignItems::Center, margin: UiRect::top(px(3)), ..default() }, Pickable::IGNORE)).with_children(|p| {
                            p.spawn((Node { width: px(140), ..default() }, Pickable::IGNORE)).with_child((fonts.label(name, 18.0, INK), Pickable::IGNORE));
                            p.spawn((Node { width: px(300), height: px(6), border_radius: BorderRadius::all(px(3)), ..default() }, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.16)), Pickable::IGNORE))
                                .with_child((Node { width: percent(share * 100.0), height: percent(100), border_radius: BorderRadius::all(px(3)), ..default() }, BackgroundColor(INK), Pickable::IGNORE));
                        });
                    }
                });
            });
            foot(
                p,
                |p| {
                    button(p, &fonts, holds.name("Esc", "B"), "Back", false)
                        .observe(|_: On<PointerPress>, library: Res<Library>, mut next: ResMut<NextState<Screen>>| next.set(back(&library)));
                    button(p, &fonts, holds.name("R", "Y"), "Surprise me", false)
                        .observe(|_: On<PointerPress>, mut garage: ResMut<Garage>| surprise(&mut garage));
                },
                |p| {
                    button(p, &fonts, holds.name("Enter", "A"), "Drive", true).observe(|_: On<PointerPress>, library: Res<Library>, mut next: ResMut<NextState<Screen>>| drive(&library, &mut next));
                },
            );
        });
}

/// A spot of colour, with a ring around the chosen one.
fn swatch(color: LinearRgba, size: f32, ring: Option<Color>) -> impl Bundle {
    (
        Node { width: px(size), height: px(size), border: px(if ring.is_some() { 3 } else { 1 }).all(), border_radius: BorderRadius::MAX, ..default() },
        BackgroundColor(color.into()),
        BorderColor::all(ring.unwrap_or(INK.with_alpha(0.25))),
    )
}

/// Everything there is in the open row, and what the chosen one still needs.
fn choices(p: &mut ChildSpawnerCommands, fonts: &Fonts, garage: &Garage, row: Row, now: usize) {
    p.spawn((Node { flex_direction: FlexDirection::Column, row_gap: px(9), margin: UiRect { top: px(3), bottom: px(9), ..default() }, ..default() }, Pickable::IGNORE)).with_children(|p| {
        p.spawn((
            Node { flex_wrap: FlexWrap::Wrap, column_gap: px(6), row_gap: px(6), width: px(456), align_items: AlignItems::Center, ..default() },
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            if row == Row::Number {
                p.spawn((Node { width: px(84), ..default() }, Pickable::IGNORE)).with_child((fonts.number(now.to_string(), 58.0, INK), Pickable::IGNORE));
                for (words, by) in [("-10", 90), ("-1", 99), ("+1", 1), ("+10", 10)] {
                    chip(p, fonts, words, false, true).observe(move |_: On<PointerPress>, mut garage: ResMut<Garage>, mut desk: ResMut<Desk>| {
                        let next = (garage.look(garage.car).get(Row::Number) + by) % 100;
                        choose(&mut garage, &mut desk, next);
                    });
                }
                return;
            }
            for i in 0..row.count() {
                let (name, color, _) = row.choice(i);
                let (on, has) = (i == now, garage.has(row, i));
                let pressed = move |_: On<PointerPress>, mut garage: ResMut<Garage>, mut desk: ResMut<Desk>| choose(&mut garage, &mut desk, i);
                match color {
                    Some(color) => {
                        // What is not open yet is only a dot.
                        let ring = on.then_some(INK);
                        p.spawn((
                            Stop,
                            Node { width: px(40), height: px(40), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
                            BackgroundColor(Color::NONE),
                        ))
                        .observe(pressed)
                        .with_child((swatch(color, if has { 36.0 } else if on { 26.0 } else { 15.0 }, ring), Pickable::IGNORE));
                    }
                    None => {
                        chip(p, fonts, &name, on, has).observe(pressed);
                    }
                }
            }
        });
        let need = row.choice(now).2;
        if need != Need::Free && !garage.has(row, now) {
            p.spawn((Node { align_items: AlignItems::Center, column_gap: px(9), ..default() }, Pickable::IGNORE)).with_children(|p| {
                p.spawn((lock(), Pickable::IGNORE)).with_child((
                    Node { position_type: PositionType::Absolute, left: px(1), top: px(-8), width: px(9), height: px(10), border: UiRect { left: px(2), right: px(2), top: px(2), bottom: px(0) }, border_radius: BorderRadius::top(px(5)), ..default() },
                    BorderColor::all(INK),
                    Pickable::IGNORE,
                ));
                p.spawn((fonts.strong(need.words(&garage.done), 17.0, INK), Pickable::IGNORE));
            });
        }
    });
}

fn lock() -> impl Bundle {
    (Node { width: px(15), height: px(11), margin: UiRect { top: px(6), left: px(2), ..default() }, border_radius: BorderRadius::all(px(2)), ..default() }, BackgroundColor(INK))
}

fn chip<'a>(p: &'a mut ChildSpawnerCommands, fonts: &Fonts, words: &str, on: bool, has: bool) -> EntityCommands<'a> {
    let rest = if on { INK } else { Color::srgba(1.0, 1.0, 1.0, if has { 0.10 } else { 0.03 }) };
    let ink = if on { night(1.0) } else if has { INK } else { DIM.with_alpha(0.50) };
    let mut chip = p.spawn((Node { padding: UiRect::axes(px(11), px(6)), border_radius: BorderRadius::all(px(5)), ..default() }, BackgroundColor(rest)));
    let (text, font, _, layout, _) = fonts.strong(words, 16.5, ink);
    chip.with_child((text, font, TextColor(ink), layout, Pickable::IGNORE));
    if !on {
        light_up(&mut chip, rest, Color::srgba(1.0, 1.0, 1.0, 0.22));
    }
    chip
}

/// To the page you came from.
fn back(library: &Library) -> Screen {
    Screen::of(library.selected)
}

fn drive(library: &Library, next: &mut NextState<Screen>) {
    if library.current().is_some_and(|e| e.proven) {
        next.set(Screen::Race);
    }
}

fn pick(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    library: Res<Library>,
    mut garage: ResMut<Garage>,
    mut desk: ResMut<Desk>,
    mut typed: ResMut<Typed>,
    mut held: Local<f32>,
    mut next: ResMut<NextState<Screen>>,
) {
    let pressed = |codes: [KeyCode; 2], button| keys.any_just_pressed(codes) || pads.iter().any(|p| p.just_pressed(button));
    let down = |codes: [KeyCode; 2], button| keys.any_pressed(codes) || pads.iter().any(|p| p.pressed(button));
    let rows = Row::ALL.len() + 1;
    if pressed([KeyCode::ArrowDown, KeyCode::KeyS], GamepadButton::DPadDown) {
        let row = (desk.row + 1) % rows;
        go_to(&mut desk, row);
    }
    if pressed([KeyCode::ArrowUp, KeyCode::KeyW], GamepadButton::DPadUp) {
        let row = (desk.row + rows - 1) % rows;
        go_to(&mut desk, row);
    }
    let sides = [([KeyCode::ArrowRight, KeyCode::KeyD], GamepadButton::DPadRight, 1), ([KeyCode::ArrowLeft, KeyCode::KeyA], GamepadButton::DPadLeft, -1)];
    let mut by = 0;
    for (codes, button, way) in sides {
        if pressed(codes, button) {
            (*held, by) = (-0.35, way);
        } else if down(codes, button) {
            // Held down it goes on, quickly for the many numbers.
            *held += time.delta_secs();
            let beat = if desk.row() == Some(Row::Number) { 0.045 } else { 0.16 };
            if *held > beat {
                (*held, by) = (0.0, way);
            }
        }
    }
    if by != 0 {
        let (now, count) = match desk.row() {
            Some(row) => (desk.trying.unwrap_or(garage.look(garage.car).get(row)), row.count()),
            None => (garage.car, CARS),
        };
        choose(&mut garage, &mut desk, (now as isize + by).rem_euclid(count as isize) as usize);
    }
    typed.1 += time.delta_secs();
    const DIGITS: [KeyCode; 10] = [
        KeyCode::Digit0, KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9,
    ];
    if let Some(digit) = DIGITS.iter().position(|k| keys.just_pressed(*k)) {
        // The second digit goes behind the first when it comes soon.
        let number = if typed.1 < 1.5 { typed.0 % 10 * 10 + digit } else { digit };
        *typed = Typed(number, 0.0);
        let row = Row::ALL.iter().position(|r| r.0 == Row::Number).map_or(0, |i| i + 1);
        go_to(&mut desk, row);
        choose(&mut garage, &mut desk, number);
        if garage.look(garage.car).get(Row::Plate) == 3 {
            let plate = NEW[garage.car].plate as usize;
            garage.choose(Row::Plate, plate);
        }
    }
    if pressed([KeyCode::KeyR; 2], GamepadButton::North) {
        desk.trying = None;
        surprise(&mut garage);
    }
    if pressed([KeyCode::Escape, KeyCode::KeyG], GamepadButton::East) {
        next.set(back(&library));
    }
    if pressed([KeyCode::Enter, KeyCode::Space], GamepadButton::South) {
        drive(&library, &mut next);
    }
}
