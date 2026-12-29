// No console window next to the game on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod around;
mod bits;
mod bends;
mod boost;
mod cabin;
mod camera;
mod canvas;
mod car_model;
mod car_view;
mod chalk;
mod challenge;
mod circuits;
mod cliffs;
mod climate;
mod clouds;
mod coach;
mod codriver;
mod conditions;
mod confetti;
mod controls;
mod count;
mod crags;
mod crew;
mod debrief;
mod debris;
mod director;
mod driver;
mod far;
mod field;
mod flight;
mod flora;
mod flora_art;
mod fly;
mod folk;
mod fx;
mod game;
mod garage;
mod garage_ui;
mod ghosts;
mod graphics;
mod guide;
mod hints;
mod home;
mod hud;
mod journeys;
mod land;
mod lens;
mod library;
mod list;
mod livery;
mod lobby;
mod map;
mod mastery;
mod menu;
mod mist;
mod mode_fx;
mod mode_ui;
mod modes;
mod moments;
mod motion;
mod motor;
mod moving;
mod music;
mod noise;
mod online;
mod parts;
mod party;
mod party_ui;
mod pause;
mod phones;
mod places;
mod plane;
mod pointer;
mod practice;
mod practice_ui;
mod qr;
mod rain;
mod remote;
mod replay;
mod replay_ui;
mod results;
mod ring;
mod river;
mod road;
mod roadside;
mod rumble;
mod scenery;
mod school;
mod school_ui;
mod screens;
mod settings;
mod shape;
mod shot;
mod sights;
mod show;
mod showroom;
mod sky;
mod sound;
mod sprung;
mod stands;
mod startlights;
mod streetlife;
mod style;
mod synth;
mod terrain;
mod textures;
mod thumbs;
mod titles;
mod town;
mod undergrowth;
mod wear;
mod weather;
mod winner;
mod world;

use bevy::prelude::*;
use tenths_sim::make::Make;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--bake") {
        sky::bake(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets")));
        return;
    }
    let shot = shot::Shot::from_args();
    let mut app = App::new();
    shot::add_default_plugins(&mut app, shot.as_ref());
    let mut library = library::Library::new(
        shot.is_some(),
        shot.as_ref().is_none_or(|s| s.menu),
        shot.as_ref().map_or(0, |s| s.track),
        shot.as_ref().and_then(|s| s.day),
    );
    // Checks never touch the settings of the player.
    let kept = shot.as_ref().is_none_or(|s| s.fresh && std::env::var_os("TENTHS_DATA").is_some());
    let mut settings = if kept { settings::Settings::load() } else { settings::Settings::default() };
    if shot.is_none() {
        library.selected = settings.last_track();
        (library.weather, library.hour) = (settings.weather, settings.hour);
    }
    if let Some(shot) = &shot {
        library.weather = shot.weather;
        library.make = Make::of(shot.car);
        library.receive();
        if shot.fresh {
            for entry in library.entries.iter_mut().flatten() {
                (entry.best, entry.best_lap) = (None, None);
                entry.tries.clear();
            }
        }
        if let Some(level) = shot.graphics {
            settings.level = level;
        }
        if shot.challenge {
            library.selected = library::CHALLENGE;
        }
    }
    app.insert_resource(library).insert_resource(settings).insert_resource(match &shot {
        Some(shot) => shot.garage(),
        None => garage::Garage::load(),
    })
    .insert_resource(online::Online::new(shot.is_some()))
    .add_plugins((
        game::GamePlugin,
        sky::SkyPlugin,
        world::WorldPlugin,
        boost::BoostPlugin,
        car_view::CarViewPlugin,
        camera::CameraPlugin,
        motor::MotorPlugin,
        moving::MovingPlugin,
        sound::SoundPlugin,
        fx::FxPlugin,
        hud::HudPlugin,
        menu::MenuPlugin,
        flight::FlightPlugin,
        results::ResultsPlugin,
        garage::GaragePlugin,
    ))
    .add_plugins((showroom::ShowroomPlugin, garage_ui::GarageUiPlugin, controls::ControlsPlugin, rumble::RumblePlugin, online::OnlinePlugin))
    .add_plugins((party::PartyPlugin, party_ui::PartyUiPlugin, ghosts::GhostsPlugin, lens::LensPlugin, replay::ReplayPlugin, replay_ui::ReplayUiPlugin))
    .add_plugins((lobby::LobbyPlugin, mode_ui::ModeUiPlugin, mode_fx::ModeFxPlugin, winner::WinnerPlugin))
    .add_plugins((bits::BitsPlugin, weather::WeatherPlugin, mist::MistPlugin, rain::RainPlugin, school::SchoolPlugin, school_ui::SchoolUiPlugin, chalk::ChalkPlugin, circuits::CircuitsPlugin, river::RiverPlugin, streetlife::StreetlifePlugin))
    .add_plugins((crew::CrewPlugin, music::MusicPlugin, screens::ScreensPlugin, confetti::ConfettiPlugin, startlights::StartLightsPlugin, titles::TitlesPlugin))
    .add_plugins((home::HomePlugin, settings::SettingsPlugin, hints::HintsPlugin, remote::RemotePlugin, challenge::ChallengePlugin, conditions::ConditionsPlugin, pointer::PointerPlugin))
    .add_plugins((style::StylePlugin, count::CountPlugin, ring::RingPlugin, fly::FlyPlugin, list::ListPlugin, pause::PausePlugin, thumbs::ThumbsPlugin))
    .add_plugins((practice::PracticePlugin, practice_ui::PracticeUiPlugin, guide::GuidePlugin, debrief::DebriefPlugin))
    .add_plugins((plane::PlanePlugin, cabin::CabinPlugin, codriver::CoDriverPlugin, moments::MomentsPlugin, mastery::MasteryPlugin))
    .add_plugins((graphics::GraphicsPlugin, canvas::CanvasPlugin));
    match shot {
        Some(shot) => {
            if shot.party > 0 || shot.live.is_some() {
                app.insert_state(game::Screen::Lobby);
            } else if shot.school || shot.lesson.is_some() {
                app.insert_state(game::Screen::School);
            } else if shot.hall {
                app.insert_state(game::Screen::Garage);
            } else if shot.replay.is_some() {
                app.insert_state(game::Screen::Replay);
            } else if shot.menu && shot.challenge {
                app.insert_state(game::Screen::Challenge);
            } else if !shot.menu {
                app.insert_state(game::Screen::Race);
            }
            app.add_systems(PreUpdate, (shot::press, shot::play).chain().after(bevy::input::InputSystems).before(ring::walk))
                .add_systems(PreUpdate, shot::pretend.after(game::Moved));
        }
        None => {
            if std::env::args().any(|a| a == "--lobby") {
                app.insert_state(game::Screen::Lobby);
            }
        }
    }
    app.run();
}
