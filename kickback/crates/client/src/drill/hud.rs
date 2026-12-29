//! What the instructor writes over the training: the station with its clock and medals, the line that says what to do now,
//! and the medal when a run is over.

use bevy::{prelude::*, text::LetterSpacing};
use kickback_sim::drill::{Kind, Medal, Phase, RANGE_SECONDS, STATIONS, Step, medal};

use super::{Medals, playing, read, screens::metal};
use crate::{
    Sim,
    hud::{DIM, GOLD, INK, PANEL, caps, keycap, text},
    menu::MenuOpen,
    pad::{Act, PadInUse},
    pages::Page,
};

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, setup).add_systems(Update, (frame, (words, clock).chain().run_if(playing)));
    }
}

#[derive(Component)]
struct Root;

#[derive(Component)]
struct Clock;

fn setup(mut commands: Commands, camera: Single<Entity, With<IsDefaultUiCamera>>) {
    commands.spawn((
        Root,
        Node { position_type: PositionType::Absolute, width: percent(100), top: px(16), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(8), ..default() },
        UiTargetCamera(*camera),
        GlobalZIndex(31),
        Visibility::Hidden,
    ));
}

fn frame(sim: Res<Sim>, page: Res<Page>, menu: Res<MenuOpen>, mut root: Single<&mut Visibility, With<Root>>) {
    let on = sim.0.drill.is_some() && *page == Page::None && !menu.0;
    root.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
}

/// The words are built again when this changes.
#[derive(PartialEq)]
struct Look {
    stage: usize,
    phase: Phase,
    line: Step,
    result: f32,
    record: bool,
    pad: bool,
}

/// The keys of a step as this player has them. On a gamepad one stick does the walking.
fn labels(keys: &str, pad: bool) -> Vec<&str> {
    let act = |key| {
        Some(match key {
            "A" | "D" => Act::Move,
            "W" => Act::Jump,
            "S" => Act::Crouch,
            "SHIFT" => Act::Sprint,
            "SPACE" => Act::Grenade,
            "E" => Act::Use,
            "Z" => Act::Follow,
            "C" => Act::Hold,
            "G" => Act::Attack,
            "LEFT MOUSE" => Act::Fire,
            "RIGHT MOUSE" => Act::Aim,
            _ => return None,
        })
    };
    let keys = keys.split('|').filter(|k| !k.is_empty());
    let mut list: Vec<&str> = if pad { keys.filter_map(act).map(|a| a.label(true)).collect() } else { keys.collect() };
    list.dedup();
    list
}

fn words(mut commands: Commands, sim: Res<Sim>, pad: Res<PadInUse>, medals: Res<Medals>, root: Single<Entity, With<Root>>, mut last: Local<Option<Look>>) {
    let d = sim.0.drill.as_ref().unwrap();
    let now = Look { stage: d.stage, phase: d.phase, line: d.line(), result: d.result, record: medals.record, pad: pad.0 };
    if last.as_ref() == Some(&now) {
        return;
    }
    let s = d.station();
    commands.entity(*root).despawn_related::<Children>().with_children(|p| {
        p.spawn((Node { width: px(560), align_items: AlignItems::Center, column_gap: px(14), padding: UiRect::axes(px(18), px(6)), ..default() }, BackgroundColor(PANEL))).with_children(|p| {
            p.spawn((caps(format!("{} OF {}", d.stage + 1, STATIONS.len()), 11.0, DIM), TextLayout::no_wrap()));
            p.spawn((Node { flex_grow: 1.0, ..default() }, text(s.name, 19.0, INK), LetterSpacing::Px(2.0), TextLayout::no_wrap()));
            for (m, mark) in [(Medal::Gold, s.gold), (Medal::Silver, s.silver)] {
                p.spawn((caps(read(d.stage, mark), 11.0, metal(m).1), TextLayout::no_wrap()));
            }
            p.spawn(Node { width: px(84), justify_content: JustifyContent::FlexEnd, ..default() }).with_child((Clock, text("", 26.0, INK), TextLayout::no_wrap()));
        });
        if d.phase == Phase::Done {
            over(p, d.stage, d.result, medals.record, pad.0);
            return;
        }
        let (keys, line) = d.line();
        p.spawn((Node { max_width: px(780), align_items: AlignItems::Center, column_gap: px(8), padding: UiRect::axes(px(16), px(9)), ..default() }, BackgroundColor(PANEL))).with_children(|p| {
            for key in labels(keys, pad.0) {
                p.spawn(keycap(key, GOLD));
            }
            p.spawn(text(line, 18.0, INK));
        });
        if s.kind == Kind::Range {
            p.spawn((Node { align_items: AlignItems::Center, column_gap: px(8), padding: UiRect::axes(px(12), px(5)), ..default() }, BackgroundColor(PANEL))).with_children(|p| {
                p.spawn(keycap(if pad.0 { "SELECT" } else { "ENTER" }, DIM));
                p.spawn(text("Enough? On to your first battle.", 15.0, DIM));
            });
        }
    });
    *last = Some(now);
}

fn over(p: &mut ChildSpawnerCommands, stage: usize, result: f32, record: bool, pad: bool) {
    let (name, color) = metal(medal(stage, result));
    p.spawn((text(format!("{name}  {}", read(stage, result)), 52.0, color), LetterSpacing::Px(4.0), Node { margin: UiRect::top(px(26)), ..default() }, TextLayout::no_wrap()));
    if record {
        p.spawn((caps("YOUR BEST SO FAR", 13.0, INK), TextLayout::no_wrap()));
    }
    p.spawn((Node { align_items: AlignItems::Center, column_gap: px(8), padding: UiRect::axes(px(16), px(9)), ..default() }, BackgroundColor(PANEL))).with_children(|p| match STATIONS.get(stage + 1) {
        Some(next) => {
            p.spawn(keycap(if pad { Act::Move.label(true) } else { "D" }, GOLD));
            p.spawn(text(format!("On to the right: {}. Or walk back and beat your time.", next.name.to_lowercase()), 17.0, INK));
        }
        None => {
            p.spawn(keycap(if pad { "SELECT" } else { "ENTER" }, GOLD));
            p.spawn(text("Your first battle, with patient bots", 17.0, INK));
            p.spawn(Node { width: px(14), ..default() });
            p.spawn(keycap(if pad { "LB UP" } else { "T" }, GOLD));
            p.spawn(text("The range once more", 17.0, INK));
        }
    });
}

fn clock(sim: Res<Sim>, mut clocks: Query<&mut Text, With<Clock>>) {
    let d = sim.0.drill.as_ref().unwrap();
    let range = d.station().kind == Kind::Range;
    let value = match d.phase {
        Phase::Wait => String::new(),
        Phase::Run if range => format!("{}  {:.0}", d.hits, (RANGE_SECONDS - d.clock).max(0.0).ceil()),
        Phase::Run => format!("{:.1}", d.clock),
        Phase::Done => read(d.stage, d.result),
    };
    for mut clock in &mut clocks {
        clock.set_if_neq(Text::new(value.clone()));
    }
}
