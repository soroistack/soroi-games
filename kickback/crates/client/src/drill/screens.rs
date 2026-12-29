//! The pages of the training: the list of stations over the main menu, the pause, and the end of the first battle.

use bevy::prelude::*;
use kickback_sim::drill::{Kind, Medal, STATIONS, medal};

use super::{Medals, again, begin, first_battle, join, open, read};
use crate::{
    LocalPlayer, Sim,
    focus::{Chosen, Place, Stop},
    pages::{COLUMN, Look, PANEL, Page, button, column, head, leave, row, section, sheet, show},
    ui::{DIM, INK, RUST, caps, plate, text},
};

pub struct ScreensPlugin;

impl Plugin for ScreensPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (press, build.run_if(resource_changed::<Page>)).chain());
    }
}

#[derive(Component)]
struct Sheet;

#[derive(Component, Clone, Copy)]
enum Press {
    Station(usize),
    Battle,
    Resume,
    Again,
    Stations,
    Join,
    Back,
}

fn press(mut chosen: MessageReader<Chosen>, buttons: Query<&Press>, mut commands: Commands) {
    let Some(&press) = chosen.read().filter_map(|c| buttons.get(c.0).ok()).last() else { return };
    commands.queue(move |ecs: &mut World| match press {
        Press::Station(k) => begin(ecs, k),
        Press::Battle => first_battle(ecs),
        Press::Resume => show(ecs, Page::None),
        Press::Again => again(ecs),
        Press::Stations => open(ecs),
        Press::Join => join(ecs),
        Press::Back => leave(ecs),
    });
}

pub fn metal(m: Medal) -> (&'static str, Color) {
    match m {
        Medal::Gold => ("GOLD", Color::srgb(0.96, 0.76, 0.32)),
        Medal::Silver => ("SILVER", Color::srgb(0.78, 0.81, 0.85)),
        Medal::Bronze => ("BRONZE", Color::srgb(0.8, 0.5, 0.31)),
    }
}

fn stations(p: &mut ChildSpawnerCommands, medals: &Medals) {
    section(p, "SEVEN STATIONS");
    for (k, s) in STATIONS.iter().enumerate() {
        let node = Node { width: px(COLUMN + 60.0), padding: UiRect::axes(px(10), px(8)), border: UiRect::left(px(3)), align_items: AlignItems::Baseline, column_gap: px(14), ..default() };
        p.spawn((Press::Station(k), Stop(Place::Page, 10 + k as u32), Look { idle: Color::NONE, hot: INK.with_alpha(0.08) }, node, BorderColor::all(Color::NONE), BackgroundColor(Color::NONE))).with_children(|p| {
            p.spawn((Node { width: px(18), ..default() }, text((k + 1).to_string(), 15.0, DIM)));
            p.spawn((Node { flex_grow: 1.0, ..default() }, text(s.name, 18.0, INK)));
            match medals.best[k] {
                Some(best) => {
                    let (name, color) = metal(medal(k, best));
                    p.spawn((text(read(k, best), 15.0, DIM), TextLayout::no_wrap()));
                    p.spawn(Node { width: px(76), justify_content: JustifyContent::FlexEnd, ..default() }).with_child((caps(name, 13.0, color), TextLayout::no_wrap()));
                }
                None => {
                    let goal = if s.kind == Kind::Range { format!("GOLD FROM {}", read(k, s.gold)) } else { format!("GOLD UNDER {}", read(k, s.gold)) };
                    p.spawn((caps(goal, 11.0, DIM), TextLayout::no_wrap()));
                }
            }
        });
    }
}

fn build(mut commands: Commands, page: Res<Page>, medals: Res<Medals>, sim: Res<Sim>, me: Res<LocalPlayer>, old: Query<Entity, With<Sheet>>, camera: Single<Entity, With<IsDefaultUiCamera>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
    if !matches!(*page, Page::Training | Page::TrainingPause | Page::FirstBattle) {
        return;
    }
    commands.spawn((Sheet, sheet(*camera, *page == Page::TrainingPause))).with_children(|p| match *page {
        Page::Training => {
            p.spawn(column(6.0)).with_children(|p| {
                head(p, "TRAINING", "Walk from one short station to the next. Nothing can hurt you here, and every medal can be won again.");
                let next = medals.next();
                let started = medals.best.iter().any(Option::is_some);
                button(p, 0, Press::Station(next), if started { "GO ON" } else { "START" }, STATIONS[next].name, true);
                button(p, 1, Press::Battle, "FIRST BATTLE", "PATIENT BOTS, NO NETWORK", false);
                button(p, 2, Press::Back, "BACK", "ESC", false);
            });
            p.spawn((Node { padding: UiRect::new(px(18), px(24), px(18), px(20)), ..column(0.0) }, plate(PANEL))).with_children(|p| stations(p, &medals));
        }
        Page::TrainingPause => {
            p.spawn(column(6.0)).with_children(|p| {
                head(p, "PAUSED", "The clock of the station stands still too.");
                button(p, 0, Press::Resume, "GO ON", "ESC", true);
                button(p, 1, Press::Again, "THIS STATION AGAIN", "", false);
                button(p, 2, Press::Stations, "ALL STATIONS", "", false);
                button(p, 3, Press::Back, "LEAVE THE TRAINING", "MAIN MENU", false);
            });
        }
        _ => {
            let w = &sim.0;
            let Some(s) = w.soldier(me.0) else { return };
            let won = w.score[s.team.index()] > 0;
            p.spawn(column(0.0)).with_children(|p| {
                let line = if won { "Your team took the round. The others are waiting on the server." } else { "They took this one. Hold your trench a little longer next time." };
                head(p, if won { "FIRST BATTLE WON" } else { "FIRST BATTLE OVER" }, line);
                row(p, "ENEMIES DOWN", s.kills.to_string(), INK);
                row(p, "TIMES YOU WERE DOWN", s.deaths.to_string(), INK);
                row(p, "YOUR POINTS", s.score.to_string(), RUST);
                let held = (0..kickback_sim::rules::FOBS).filter(|&f| kickback_sim::rules::owner(w, f) == Some(s.team)).count();
                row(p, "TRENCHES YOU HOLD", format!("{held} OF {}", kickback_sim::rules::FOBS), INK);
                p.spawn(Node { height: px(22), ..default() });
                button(p, 0, Press::Join, "PLAY WITH OTHERS", "ON THE SERVER", true);
                p.spawn(Node { height: px(6), ..default() });
                button(p, 1, Press::Battle, "ONE MORE LIKE THIS", "PATIENT BOTS", false);
                p.spawn(Node { height: px(6), ..default() });
                button(p, 2, Press::Back, "BACK", "MAIN MENU", false);
            });
        }
    });
}
