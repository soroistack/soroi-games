//! The farm: one to eight players and bots against eight waves of the dead. It starts from the menu and runs offline in this
//! client or in a room of the server. The rules are in `kickback_sim::horde`. Here `screens` holds the pages, `hud` what is
//! written over the game, `panel` what the hands work with, `scene` the farm, `builds` what the players build, `jobs` the places
//! of work, `posts` the guns high up, `dead` the enemy.

mod builds;
mod dead;
mod figure;
mod hud;
mod jobs;
mod marks;
mod panel;
mod posts;
mod save;
mod scene;
mod screens;
mod wheat;

use bevy::{
    prelude::*,
    window::{CursorOptions, PrimaryWindow},
};
use kickback_sim::{
    PlayerId, World as SimWorld,
    horde::{self, Act, Phase},
    net::ClientMsg,
};

use crate::{
    LocalPlayer, PrevPositions, Sim,
    menu::{MenuOpen, PlayerName, swallow_input},
    net_client::{NetStatus, ToServer},
};
pub use scene::{light, sky};

/// Seconds the player sees how the night ended before the page comes.
const LAST_LOOK: [f32; 2] = [15.0, 5.0];

pub struct HordePlugin;

impl Plugin for HordePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Screen>()
            .init_resource::<Take>()
            .add_systems(PreUpdate, keys.after(bevy::input::InputSystems).before(swallow_input).run_if(playing))
            .add_systems(Update, end.run_if(playing))
            .add_plugins((screens::ScreensPlugin, hud::HudPlugin, panel::PanelPlugin, scene::ScenePlugin, builds::BuildsPlugin))
            .add_plugins((jobs::JobsPlugin, posts::PostsPlugin, dead::DeadPlugin, wheat::WheatPlugin));
    }
}

/// The farm is the game that runs now.
pub fn playing(sim: Res<Sim>) -> bool {
    sim.0.horde.is_some()
}

#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Screen {
    #[default]
    None,
    /// The farm's own page over the main menu.
    Lobby,
    Pause,
    End,
}

/// Counts the starts, so every night gets a map of its own to draw.
#[derive(Resource, Default)]
struct Take(u8);

/// No tick runs under the title page.
pub fn runs(screen: Res<Screen>) -> bool {
    *screen != Screen::Lobby
}

/// A page lies over the game.
pub fn covered(screen: Res<Screen>) -> bool {
    *screen != Screen::None
}

/// Minutes and seconds.
fn clock(seconds: f32) -> String {
    format!("{}:{:02}", seconds as u32 / 60, seconds as u32 % 60)
}

fn name(ecs: &World) -> String {
    let name = ecs.resource::<PlayerName>().0.trim();
    if name.is_empty() { "You".into() } else { name.into() }
}

fn night(ecs: &mut World) -> (SimWorld, PlayerId) {
    let mut take = ecs.resource_mut::<Take>();
    take.0 = take.0.wrapping_add(1);
    let mut world = horde::host(take.0);
    let me = world.add_player(&name(ecs), false);
    horde::join(&mut world, me);
    (world, me)
}

/// The title page, over the farm before the night.
pub fn open(ecs: &mut World) {
    let new = night(ecs);
    put(ecs, new, Screen::Lobby);
}

fn begin(ecs: &mut World, online: bool) {
    let new = night(ecs);
    put(ecs, new, Screen::None);
    if online {
        let name = name(ecs);
        crate::net_client::join_farm(ecs, name);
    }
}

/// Back to the main menu and the battle behind it.
pub fn leave(ecs: &mut World) {
    let mut world = SimWorld::new(fastrand::u64(..));
    let me = world.add_player("You", false);
    put(ecs, (world, me), Screen::None);
}

fn put(ecs: &mut World, (world, me): (SimWorld, PlayerId), screen: Screen) {
    crate::net_client::leave(ecs);
    let menu = screen == Screen::Lobby || world.horde.is_none();
    ecs.insert_resource(Sim(world));
    ecs.insert_resource(LocalPlayer(me));
    ecs.insert_resource(PrevPositions::default());
    ecs.resource_mut::<MenuOpen>().0 = menu;
    show(ecs, screen);
}

/// The game stands still under the pause, unless others play too.
fn show(ecs: &mut World, screen: Screen) {
    *ecs.resource_mut::<Screen>() = screen;
    let stop = screen == Screen::Pause && !ecs.contains_resource::<NetStatus>();
    let mut time = ecs.resource_mut::<Time<Virtual>>();
    if stop { time.pause() } else { time.unpause() }
    let menu = ecs.resource::<MenuOpen>().0;
    let mut cursors = ecs.query_filtered::<&mut CursorOptions, With<PrimaryWindow>>();
    for mut cursor in cursors.iter_mut(ecs) {
        cursor.visible = menu || screen != Screen::None;
    }
}

fn act(commands: &mut Commands, act: Act) {
    commands.queue(move |ecs: &mut World| {
        if ecs.contains_resource::<NetStatus>() {
            ecs.write_message(ToServer(ClientMsg::Farm(act)));
        } else {
            let me = ecs.resource::<LocalPlayer>().0;
            horde::act(&mut ecs.resource_mut::<Sim>().0, me, act);
        }
    });
}

fn keys(mut keys: ResMut<ButtonInput<KeyCode>>, screen: Res<Screen>, sim: Res<Sim>, me: Res<LocalPlayer>, mut commands: Commands) {
    let h = sim.0.horde.as_deref().unwrap();
    let escape = keys.just_pressed(KeyCode::Escape);
    let enter = keys.just_pressed(KeyCode::Enter);
    match *screen {
        Screen::None if escape => commands.queue(|ecs: &mut World| show(ecs, Screen::Pause)),
        Screen::None if enter && h.phase == Phase::Build => act(&mut commands, Act::Ready),
        Screen::Pause if escape => commands.queue(|ecs: &mut World| show(ecs, Screen::None)),
        Screen::Lobby | Screen::End if escape => commands.queue(leave),
        Screen::Lobby if enter => commands.queue(|ecs: &mut World| begin(ecs, false)),
        Screen::End if enter => act(&mut commands, Act::Again),
        _ => {}
    }
    // The number keys pick an upgrade as long as there is one to pick, and do not change the gun.
    if *screen == Screen::None && h.farmer(me.0).is_some_and(|f| f.offer.is_some()) {
        for (k, key) in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3].into_iter().enumerate() {
            if keys.just_pressed(key) {
                act(&mut commands, Act::Pick(k as u8));
            }
            keys.reset(key);
        }
    }
    // Esc must not open the main menu, Tab no scores and B no shop.
    for key in [KeyCode::Escape, KeyCode::Tab, KeyCode::KeyB, KeyCode::KeyT] {
        keys.reset(key);
    }
}

fn end(sim: Res<Sim>, screen: Res<Screen>, mut over: Local<f32>, time: Res<Time>, mut commands: Commands) {
    let phase = sim.0.horde.as_deref().unwrap().phase;
    *over = if matches!(phase, Phase::Won | Phase::Lost) { *over + time.delta_secs() } else { 0.0 };
    if *over > LAST_LOOK[(phase == Phase::Lost) as usize] && *screen == Screen::None {
        commands.queue(|ecs: &mut World| show(ecs, Screen::End));
    }
}
