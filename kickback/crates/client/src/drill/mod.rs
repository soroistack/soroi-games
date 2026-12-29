//! The training: seven short stations on a map of their own, and after them a first battle against patient bots. The rules
//! are in `kickback_sim::drill`. Here `screens` holds the pages, `hud` the instructor, `scene` the plates, flags and signs.

mod hud;
mod save;
mod scene;
mod screens;

use bevy::prelude::*;
use kickback_sim::{
    World as SimWorld,
    drill::{self, Kind, Phase, STATIONS},
    place,
    rules::Break,
    weather::Weather,
};
pub use save::Medals;

use crate::{
    LocalPlayer, Sim,
    menu::{JoinRequest, swallow_input},
    modes::vote::Recess,
    pad::PadInUse,
    pages::{self, Page, leave, put, show},
    weather::Daylight,
};

/// The first battle is on the plainest map, by day, and shorter than others.
const FIRST_SECONDS: f32 = 330.0;

pub struct DrillPlugin;

impl Plugin for DrillPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Take>()
            .insert_resource(Medals::load())
            .add_systems(PreUpdate, (keys.run_if(playing), first_keys.run_if(first)).after(bevy::input::InputSystems).before(swallow_input))
            .add_systems(Update, (keep.run_if(playing), over.run_if(first)))
            .add_plugins((screens::ScreensPlugin, hud::HudPlugin, scene::ScenePlugin));
    }
}

fn playing(sim: Res<Sim>) -> bool {
    sim.0.drill.is_some()
}

fn first(sim: Res<Sim>) -> bool {
    sim.0.gentle
}

/// Counts the starts, so every training gets soldiers of its own to draw.
#[derive(Resource, Default)]
struct Take(u8);

/// A clear afternoon.
pub fn light() -> Daylight {
    Daylight { day: 1.0, night: 0.0, dawn: 0.0 }
}

pub fn sky() -> Weather {
    Weather { wind: 0.22, ..Weather::default() }
}

fn ground(ecs: &mut World, stage: usize, page: Page) {
    let mut take = ecs.resource_mut::<Take>();
    take.0 = take.0.wrapping_add(1);
    let take = take.0;
    let new = drill::start(&pages::name(ecs), stage, take);
    put(ecs, new, page);
}

/// The title page, over the training ground.
pub fn open(ecs: &mut World) {
    ground(ecs, 0, Page::Training);
}

fn begin(ecs: &mut World, stage: usize) {
    ground(ecs, stage, Page::None);
}

/// Back to the start of a station without a new training ground.
fn again(ecs: &mut World) {
    let mut sim = ecs.resource_mut::<Sim>();
    let stage = sim.0.drill.as_ref().map_or(0, |d| d.stage);
    drill::go(&mut sim.0, stage);
    show(ecs, Page::None);
}

/// A round against bots that wait longer, aim worse and hurt less.
fn first_battle(ecs: &mut World) {
    let mut world = SimWorld::new(place::seed(place::Place::Hill, &mut fastrand::Rng::new()));
    (world.gentle, world.round_left) = (true, FIRST_SECONDS);
    let me = world.add_player(&pages::name(ecs), false);
    put(ecs, (world, me), Page::None);
}

/// To the server everybody plays on.
fn join(ecs: &mut World) {
    let name = pages::name(ecs);
    show(ecs, Page::None);
    ecs.insert_resource(JoinRequest { name, spectate: false });
}

fn keys(mut keys: ResMut<ButtonInput<KeyCode>>, pad: Res<PadInUse>, page: Res<Page>, sim: Res<Sim>, mut commands: Commands) {
    let escape = keys.just_pressed(KeyCode::Escape);
    // The scores have no use here, so their button on the gamepad goes on.
    let on = keys.just_pressed(KeyCode::Enter) || pad.0 && keys.just_pressed(KeyCode::Tab);
    match *page {
        Page::None if escape => commands.queue(|ecs: &mut World| show(ecs, Page::TrainingPause)),
        Page::None if on && last(&sim) => commands.queue(first_battle),
        Page::None if keys.just_pressed(KeyCode::KeyT) => commands.queue(|ecs: &mut World| drill::range_again(&mut ecs.resource_mut::<Sim>().0)),
        Page::TrainingPause if escape => commands.queue(|ecs: &mut World| show(ecs, Page::None)),
        Page::Training if escape => commands.queue(leave),
        _ => {}
    }
    // Esc must not open the main menu, Tab no scores, B no shop and T no radio.
    for key in [KeyCode::Escape, KeyCode::Tab, KeyCode::KeyB, KeyCode::KeyT] {
        keys.reset(key);
    }
}

fn first_keys(mut keys: ResMut<ButtonInput<KeyCode>>, page: Res<Page>, mut commands: Commands) {
    if *page != Page::FirstBattle {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        commands.queue(leave);
    }
    keys.reset(KeyCode::Escape);
}

/// At the last station the player may go on whenever he likes.
fn last(sim: &Sim) -> bool {
    sim.0.drill.as_ref().is_some_and(|d| d.stage + 1 == STATIONS.len())
}

/// Writes down a medal as soon as it is won.
fn keep(sim: Res<Sim>, mut medals: ResMut<Medals>, mut done: Local<bool>) {
    let d = sim.0.drill.as_ref().unwrap();
    if !std::mem::replace(&mut *done, d.phase == Phase::Done) && *done {
        medals.won(d.stage, d.result);
    }
}

fn over(sim: Res<Sim>, recess: Res<Recess>, page: Res<Page>, me: Res<LocalPlayer>, mut medals: ResMut<Medals>, mut commands: Commands) {
    let w = &sim.0;
    if *page == Page::None && recess.now.is_some_and(|b| b != Break::Result) && w.soldier(me.0).is_some() {
        medals.battle = true;
        medals.save();
        commands.queue(|ecs: &mut World| show(ecs, Page::FirstBattle));
    }
}

/// How a result reads: a time, or the plates hit on the range.
fn read(stage: usize, result: f32) -> String {
    if STATIONS[stage].kind == Kind::Range { format!("{result:.0} HITS") } else { format!("{result:.1} S") }
}
