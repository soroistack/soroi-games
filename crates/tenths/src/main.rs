// No console window next to the game on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod camera;
mod car_view;
mod fx;
mod game;
mod hud;
mod library;
mod menu;
mod shape;
mod shot;
mod sound;
mod world;

use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};

fn main() {
    let shot = shot::Shot::from_args();
    let mut app = App::new();
    shot::add_default_plugins(&mut app, shot.as_ref());
    app.insert_resource(library::Library::new(
        shot.is_some(),
        shot.as_ref().map_or(1, |s| s.track),
    ))
    .add_plugins((
        game::GamePlugin,
        world::WorldPlugin,
        car_view::CarViewPlugin,
        camera::CameraPlugin,
        fx::FxPlugin,
        hud::HudPlugin,
        menu::MenuPlugin,
    ));
    match shot {
        Some(shot) => {
            if !shot.menu {
                app.insert_state(game::Screen::Race);
            }
        }
        // Pictures and checks never make a sound.
        None => {
            app.add_plugins(sound::SoundPlugin)
                .add_systems(Update, full_screen);
        }
    }
    app.run();
}

fn full_screen(
    keys: Res<ButtonInput<KeyCode>>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    if keys.just_pressed(KeyCode::F11) {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
}
