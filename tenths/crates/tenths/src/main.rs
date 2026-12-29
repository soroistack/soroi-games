// No console window next to the game on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod boost;
mod camera;
mod car_model;
mod car_view;
mod fx;
mod game;
mod garage;
mod hud;
mod land;
mod library;
mod menu;
mod motor;
mod noise;
mod party;
mod party_ui;
mod phones;
mod qr;
mod road;
mod scenery;
mod shape;
mod shot;
mod sky;
mod sound;
mod synth;
mod terrain;
mod textures;
mod world;

use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--bake") {
        sky::bake(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets")));
        return;
    }
    let shot = shot::Shot::from_args();
    let mut app = App::new();
    shot::add_default_plugins(&mut app, shot.as_ref());
    app.insert_resource(library::Library::new(
        shot.is_some(),
        shot.as_ref().map_or(1, |s| s.track),
    ))
    .insert_resource(match &shot {
        Some(shot) => garage::Garage { car: shot.car },
        None => garage::Garage::load(),
    })
    .add_plugins((
        game::GamePlugin,
        sky::SkyPlugin,
        world::WorldPlugin,
        boost::BoostPlugin,
        car_view::CarViewPlugin,
        camera::CameraPlugin,
        motor::MotorPlugin,
        sound::SoundPlugin,
        fx::FxPlugin,
        hud::HudPlugin,
        menu::MenuPlugin,
    ))
    .add_plugins((party::PartyPlugin, party_ui::PartyUiPlugin));
    match shot {
        Some(shot) => {
            if shot.party > 0 {
                app.insert_state(game::Screen::Lobby);
            } else if !shot.menu {
                app.insert_state(game::Screen::Race);
            }
        }
        None => {
            app.add_systems(Update, full_screen);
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
