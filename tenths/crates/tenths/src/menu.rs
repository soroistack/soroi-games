//! The track list, over the auto driver on the selected track.

use bevy::prelude::*;

use crate::game::Screen;
use crate::garage::{CARS, Garage, NAMES};
use crate::hud::{DIM, Fonts, INK, dot, keys, medals, night};
use crate::library::{Library, clock, until_next_day};
use crate::shot::Shot;

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Menu), spawn)
            .add_systems(OnExit(Screen::Menu), despawn)
            .add_systems(
                Update,
                (pick, spawn.run_if(resource_exists_and_changed::<Library>.or_else(resource_changed::<Garage>)))
                    .chain()
                    .run_if(in_state(Screen::Menu)),
            );
    }
}

#[derive(Component)]
struct Menu;

const MARK: Color = Color::srgb(0.93, 0.33, 0.24);

fn despawn(mut commands: Commands, menu: Query<Entity, With<Menu>>) {
    for e in &menu {
        commands.entity(e).despawn();
    }
}

fn spawn(
    mut commands: Commands,
    old: Query<Entity, With<Menu>>,
    fonts: Res<Fonts>,
    library: Res<Library>,
    garage: Res<Garage>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    commands
        .spawn((
            Menu,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Start,
                padding: UiRect::left(px(84)),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_right(vec![
                ColorStop::percent(night(0.86), 0),
                ColorStop::percent(night(0.74), 34),
                ColorStop::percent(night(0.0), 70),
            ])),
        ))
        .with_children(|p| {
            p.spawn(fonts.strong("Tenths", 92.0, INK));
            p.spawn(Node {
                height: px(26),
                ..default()
            });
            for i in 0..library.entries.len() {
                row(p, &fonts, &library, i);
                if i == 0 {
                    p.spawn(Node {
                        height: px(16),
                        ..default()
                    });
                }
            }
            p.spawn(Node {
                height: px(30),
                ..default()
            });
            if let Some(entry) = library.current() {
                let have = entry.best.as_ref().and_then(|b| entry.medal(b.run.time));
                p.spawn(medals(&fonts, entry, have));
            }
            p.spawn(Node {
                height: px(22),
                ..default()
            });
            p.spawn(Node {
                column_gap: px(6),
                margin: UiRect::left(px(-14)),
                ..default()
            })
            .with_children(|p| {
                for (i, name) in NAMES.into_iter().enumerate() {
                    let on = garage.car == i;
                    p.spawn((
                        Node {
                            padding: UiRect::axes(px(14), px(7)),
                            border_radius: BorderRadius::all(px(6)),
                            ..default()
                        },
                        BackgroundColor(if on { MARK } else { Color::NONE }),
                    ))
                    .observe(move |_: On<PointerPress>, mut garage: ResMut<Garage>| garage.pick(i))
                    .with_child(fonts.strong(name, 23.0, if on { INK } else { DIM }));
                }
            });
            p.spawn(Node {
                height: px(22),
                ..default()
            });
            p.spawn(keys(
                &fonts,
                &[
                    ("Up Down", "pick a track"),
                    ("Left Right", "pick a car"),
                    ("Enter", "drive"),
                    ("T", "race together"),
                    ("F11", "full screen"),
                    ("Q", "quit"),
                ],
            ));
        });
}

fn row(p: &mut ChildSpawnerCommands, fonts: &Fonts, library: &Library, i: usize) {
    let on = library.selected == i;
    let entry = library.entries[i].as_ref();
    p.spawn((
        Node {
            width: px(520),
            height: px(if i == 0 { 62 } else { 46 }),
            align_items: AlignItems::Center,
            column_gap: px(14),
            padding: UiRect::horizontal(px(14)),
            margin: UiRect::left(px(-14)),
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        BackgroundColor(if on { MARK } else { Color::NONE }),
    ))
    .observe(
        move |_: On<PointerPress>,
              mut library: ResMut<Library>,
              mut next: ResMut<NextState<Screen>>| {
            if library.selected != i {
                library.selected = i;
            } else if library.current().is_some() {
                next.set(Screen::Race);
            }
        },
    )
    .with_children(|p| {
        let best = entry.and_then(|e| e.best.as_ref().map(|b| b.run.time));
        let medal = entry.zip(best).and_then(|(e, t)| e.medal(t));
        p.spawn(dot(
            medal.map_or(Color::srgba(1.0, 1.0, 1.0, 0.14), |m| m.color()),
            18.0,
        ));
        p.spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            ..default()
        })
        .with_children(|p| {
            let ink = if entry.is_some() { INK } else { DIM };
            if i == 0 {
                p.spawn(fonts.strong(format!("Today, {}", library.date.name()), 25.0, ink));
                let (h, m) = until_next_day();
                let words = if entry.is_some() {
                    format!("New track in {h} h {m} min")
                } else {
                    "Laying today's track".into()
                };
                p.spawn(fonts.label(words, 16.0, if on { INK } else { DIM }));
            } else {
                let name = entry.map_or("", |e| &e.track.name);
                p.spawn(fonts.strong(name, 25.0, ink));
            }
        });
        p.spawn(fonts.number(best.map_or(String::new(), clock), 23.0, INK));
    });
}

fn pick(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    shot: Option<Res<Shot>>,
    mut library: ResMut<Library>,
    mut garage: ResMut<Garage>,
    mut next: ResMut<NextState<Screen>>,
    mut exit: MessageWriter<AppExit>,
) {
    if shot.is_some() {
        return;
    }
    let pad = |button| pads.iter().any(|p| p.just_pressed(button));
    let count = library.entries.len();
    let go = keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Space)
        || pad(GamepadButton::South);
    let mut want = library.selected;
    if keys.just_pressed(KeyCode::ArrowDown)
        || keys.just_pressed(KeyCode::KeyS)
        || pad(GamepadButton::DPadDown)
    {
        want = (want + 1) % count;
    }
    if keys.just_pressed(KeyCode::ArrowUp)
        || keys.just_pressed(KeyCode::KeyW)
        || pad(GamepadButton::DPadUp)
    {
        want = (want + count - 1) % count;
    }
    if want != library.selected {
        library.selected = want;
    }
    if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD) || pad(GamepadButton::DPadRight) {
        let car = garage.car + 1;
        garage.pick(car);
    }
    if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA) || pad(GamepadButton::DPadLeft) {
        let car = garage.car + CARS - 1;
        garage.pick(car);
    }
    if go && library.current().is_some() {
        next.set(Screen::Race);
    }
    if keys.just_pressed(KeyCode::KeyT) || pad(GamepadButton::West) {
        next.set(Screen::Lobby);
    }
    if keys.just_pressed(KeyCode::KeyQ) {
        exit.write(AppExit::Success);
    }
}
