//! The score board on Tab and after a match: two teams side by side, and for each player only the rank, the name, the score,
//! kills and deaths.

use std::cmp::Reverse;

use bevy::prelude::*;
use kickback_sim::{
    PlayerId, Soldier, Team, World,
    rules::{self, FOBS, ROUNDS_TO_WIN},
};

use crate::{
    LocalPlayer, Sim,
    career::Profile,
    highlights::{Highlight, Highlights},
    medal_art::MedalArt,
    progress,
    round::Round,
    ui::{self, DIM, FAINT, GOLD, INK, Icon, PANEL, RUST, SHADE, SLATE, caps, icon, plate, text},
};

const COLUMN_WIDTH: f32 = 540.0;
const SCORE_WIDTH: f32 = 128.0;
const STAT_WIDTH: f32 = 44.0;
const OPEN_TIME: f32 = 0.16;
const CLOSE_TIME: f32 = 0.12;
/// The clock and the counting XP move this often after a round.
const REFRESH: f32 = 12.0;

pub struct ScoreboardPlugin;

impl Plugin for ScoreboardPlugin {
    fn build(&self, app: &mut App) {
        let demo = std::env::var("KICKBACK_SCOREBOARD_DEMO").is_ok_and(|v| v == "1");
        app.insert_resource(Demo(demo)).init_resource::<ScoreboardOpen>().add_systems(Startup, setup).add_systems(Update, (show, fade).chain());
    }
}

/// `KICKBACK_SCOREBOARD_DEMO=1` keeps the board open, for `--shot` (no keyboard there).
#[derive(Resource)]
struct Demo(bool);

#[derive(Resource, Default)]
pub struct ScoreboardOpen(pub bool);

/// How far the board has faded in, 0 to 1.
#[derive(Component)]
struct Board(f32);

fn setup(mut commands: Commands) {
    commands.spawn((
        Board(0.0),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            row_gap: px(18),
            display: Display::None,
            ..default()
        },
        BackgroundColor(Color::NONE),
        GlobalZIndex(145),
    ));
}

/// Everything on the board that can change. The board is built again only when this does.
#[derive(PartialEq)]
struct Shown {
    players: Vec<(PlayerId, u32, u32, u32, bool, u16)>,
    score: [u32; 2],
    fobs: [Option<Team>; FOBS],
    best: Vec<(PlayerId, Icon)>,
    tick: u32,
}

#[allow(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    demo: Res<Demo>,
    time: Res<Time>,
    mut board_open: ResMut<ScoreboardOpen>,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    (profile, round, medals, highlights): (Res<Profile>, Res<Round>, Res<MedalArt>, Res<Highlights>),
    board: Single<(Entity, &mut Board, &mut Node, &mut BackgroundColor)>,
    mut last: Local<Option<Shown>>,
) {
    let (entity, mut board, mut node, mut backdrop) = board.into_inner();
    let w = &sim.0;
    let over = w.round_over_in > 0.0;
    // Tab picks the flag style while the panel is open.
    let open = demo.0 || (keys.pressed(KeyCode::Tab) && !rules::making(w, me.0));
    board_open.0 = open;
    let step = time.delta_secs() / if open { OPEN_TIME } else { -CLOSE_TIME };
    board.0 = (board.0 + step).clamp(0.0, 1.0);
    let display = if board.0 > 0.0 { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
    if board.0 == 0.0 {
        *last = None;
        return;
    }
    let a = ui::ease(board.0);
    backdrop.0 = SHADE.with_alpha(0.66 * a);
    let best = crate::highlights::best(w, &highlights, true, |t| color_of(w, t));
    let shown = Shown {
        players: w.soldiers.iter().map(|s| (s.id, s.score, s.kills, s.deaths, s.alive, s.rank)).collect(),
        score: w.score,
        fobs: std::array::from_fn(|k| rules::owner(w, k)),
        best: best.iter().map(|b| (b.id, b.icon)).collect(),
        tick: if over { (time.elapsed_secs() * REFRESH) as u32 } else { 0 },
    };
    // While it fades it needs fresh colours in each frame.
    if board.0 < 1.0 {
        *last = None;
    } else if last.as_ref() == Some(&shown) {
        return;
    } else {
        *last = Some(shown);
    }

    let rise = Val2::px(0.0, 18.0 * (1.0 - a));
    commands.entity(entity).despawn_children().with_children(|p| {
        if over {
            p.spawn((Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(14), ..default() }, UiTransform::from_translation(rise))).with_children(|p| {
                result(p, w, w.soldier(me.0).map(|s| s.team));
                crate::highlights::cards(p, &best);
            });
        }
        p.spawn((Node { column_gap: px(28), ..default() }, UiTransform::from_translation(rise))).with_children(|p| {
            for team in [Team::Red, Team::Blue] {
                p.spawn(Node { width: px(COLUMN_WIDTH), flex_direction: FlexDirection::Column, row_gap: px(3), ..default() }).with_children(|p| column(p, w, team, me.0, &best, over));
            }
        });
        // The round's XP card sits under the teams, not on top of them.
        if over {
            p.spawn((Node::default(), UiTransform::from_translation(rise))).with_children(|p| crate::debrief::card(p, &profile, &round, &medals));
        }
    });
}

/// Runs after `show` has rebuilt the board, so the colours it fades are fresh.
fn fade(board: Single<(Entity, &Board)>, children: Query<&Children>, mut colors: crate::Paints) {
    let (entity, board) = *board;
    if board.0 > 0.0 && board.0 < 1.0 {
        crate::fade_tree(entity, ui::ease(board.0), &children, &mut colors);
    }
}

fn color_of(world: &World, team: Team) -> Color {
    if team == world.attackers { RUST } else { SLATE }
}

/// Who won, over the player lists.
fn result(p: &mut ChildSpawnerCommands, world: &World, mine: Option<Team>) {
    let winner = kickback_sim::tally::winner(world);
    let title = match mine {
        Some(t) if rules::match_decided(world) => if t == winner { "VICTORY" } else { "DEFEAT" }.to_string(),
        Some(t) => if t == winner { "ROUND WON" } else { "ROUND LOST" }.to_string(),
        None => crate::modes::words::won(world, winner),
    };
    let ours = mine.unwrap_or(winner);
    let (a, b) = (world.score[ours.index()], world.score[ours.other().index()]);
    p.spawn((Node { align_items: AlignItems::Center, column_gap: px(34), padding: UiRect::new(px(34), px(44), px(4), px(6)), ..default() }, plate(color_of(world, winner)))).with_children(|p| {
        p.spawn((caps(title, 44.0, INK), TextLayout::no_wrap()));
        p.spawn((text(format!("{a} : {b}"), 40.0, INK), TextLayout::no_wrap()));
    });
}

fn column(p: &mut ChildSpawnerCommands, world: &World, team: Team, me: PlayerId, best: &[Highlight], short: bool) {
    let color = color_of(world, team);
    let mut players: Vec<&Soldier> = world.soldiers.iter().filter(|s| s.team == team).collect();
    players.sort_by_key(|s| (Reverse(s.score), s.deaths));
    p.spawn((Node { flex_direction: FlexDirection::Column, padding: UiRect::new(px(18), px(24), px(10), px(14)), row_gap: px(8), margin: UiRect::bottom(px(5)), ..default() }, plate(color.mix(&SHADE, 0.45)))).with_children(|p| {
        p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }).with_children(|p| {
            p.spawn((caps(rules::team_name(world, team), 28.0, INK), TextLayout::no_wrap()));
            p.spawn(Node { column_gap: px(5), align_items: AlignItems::Center, ..default() }).with_children(|p| {
                for _ in (0..FOBS).filter(|&k| rules::owner(world, k) == Some(team)) {
                    p.spawn((Node { width: px(26), height: px(26), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() }, plate(INK))).with_child(icon(Icon::Flag, 16.0, SHADE));
                }
            });
        });
        p.spawn(Node { align_items: AlignItems::Center, column_gap: px(12), ..default() }).with_children(|p| {
            for i in 0..ROUNDS_TO_WIN {
                let won = i < world.score[team.index()];
                p.spawn((Node { width: px(12), height: px(12), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(if won { GOLD } else { SHADE.with_alpha(0.6) })));
            }
        });
    });
    p.spawn(Node { padding: UiRect::right(px(14)), justify_content: JustifyContent::FlexEnd, align_items: AlignItems::Center, ..default() }).with_children(|p| {
        for (kind, width) in [(Icon::Star, SCORE_WIDTH), (Icon::Skull, STAT_WIDTH), (Icon::Down, STAT_WIDTH)] {
            p.spawn(Node { width: px(width), justify_content: JustifyContent::FlexEnd, ..default() }).with_child(icon(kind, 15.0, DIM));
        }
    });
    let top = world.soldiers.iter().map(|s| s.score).max().unwrap_or(0).max(1) as f32;
    // After a match the medals take the room of the last rows. The player always stays on the list.
    let rows = if short { 8 } else { players.len() };
    for (_, s) in players.iter().enumerate().filter(|(i, s)| *i < rows || s.id == me) {
        row(p, s, s.id == me, color, top, best);
    }
}

fn row(p: &mut ChildSpawnerCommands, s: &Soldier, mine: bool, color: Color, top: f32, best: &[Highlight]) {
    let ink = match (mine, s.alive) {
        (true, true) => GOLD,
        (true, false) => GOLD.with_alpha(0.6),
        (_, true) => INK,
        _ => INK.with_alpha(0.42),
    };
    let back = if mine { PANEL.mix(&GOLD, 0.16) } else { PANEL };
    p.spawn((Node { height: px(28), align_items: AlignItems::Center, column_gap: px(9), padding: UiRect::new(px(9), px(14), px(0), px(0)), ..default() }, BackgroundColor(back))).with_children(|p| {
        p.spawn(Node { width: px(30), justify_content: JustifyContent::Center, ..default() }).with_children(|p| {
            if s.rank > 0 {
                p.spawn(progress::rank_badge(s.rank, 11.0));
            }
        });
        p.spawn((text(s.name.clone(), 17.0, ink), TextLayout::no_wrap()));
        if !s.alive {
            p.spawn(icon(Icon::Down, 16.0, ink));
        }
        for medal in best.iter().filter(|b| b.id == s.id) {
            p.spawn(icon(medal.icon, 16.0, GOLD));
        }
        p.spawn(Node { flex_grow: 1.0, ..default() });
        p.spawn(Node { width: px(SCORE_WIDTH - 40.0), flex_shrink: 0.0, justify_content: JustifyContent::FlexEnd, ..default() })
            .with_child((Node { width: percent(100.0 * s.score as f32 / top), height: px(5), ..default() }, BackgroundColor(if mine { GOLD } else { color.with_alpha(if s.alive { 0.9 } else { 0.4 }) })));
        for (value, width, ink) in [(s.score, 31.0, ink), (s.kills, STAT_WIDTH - 9.0, ink), (s.deaths, STAT_WIDTH - 9.0, if s.alive { DIM } else { FAINT.with_alpha(0.4) })] {
            p.spawn(Node { width: px(width), flex_shrink: 0.0, justify_content: JustifyContent::FlexEnd, ..default() }).with_child(text(value.to_string(), 17.0, ink));
        }
    });
}
