//! What you see after the finish: your time, the gap to your best and what comes next.

use bevy::prelude::*;

use crate::challenge::Days;
use crate::coach::{Tip, tip};
use crate::conditions::way_in;
use crate::controls::Behind;
use crate::count::{Chime, Roll};
use crate::debrief::Debrief;
use crate::game::{Drive, Lap, Screen, Seat};
use crate::garage::News;
use crate::ghosts::{Ghost, gap_words, lost_here, won_ink};
use crate::home::Place;
use crate::hud::{BEST_LAP, DIM, FASTER, Fonts, INK, Pop, SLOWER};
use crate::library::{CHALLENGE, Entry, Library, TRACKS, Trace, clock};
use crate::map::draw;
use crate::mastery::Mastery;
use crate::online::Online;
use crate::parts::{Holds, button, foot, goal, ladder};
use crate::practice::{begin, part_name, weak};
use crate::replay::Watch;
use crate::style;
use crate::thumbs::Thumbs;

pub struct ResultsPlugin;

impl Plugin for ResultsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (show, opened, world).chain().run_if(in_state(Screen::Race))).add_systems(OnExit(Screen::Race), clear);
    }
}

#[derive(Component)]
pub struct Results;

fn clear(mut commands: Commands, old: Query<Entity, With<Results>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
}

fn show(
    mut commands: Commands,
    fonts: Res<Fonts>,
    drive: Option<Res<Drive>>,
    (library, thumbs): (Res<Library>, Res<Thumbs>),
    pads: Query<&Gamepad>,
    old: Query<Entity, With<Results>>,
    place: Res<Place>,
    mut images: ResMut<Assets<Image>>,
    days: Option<Res<Days>>,
) {
    let outcome = drive.as_ref().and_then(|d| d.outcome);
    if outcome.is_some() != old.is_empty() {
        return;
    }
    let (Some(outcome), Some(entry)) = (outcome, library.current()) else {
        clear(commands, old);
        return;
    };
    let before = outcome.delta.map(|gap| (outcome.time as i64 - gap) as u32);
    let best = before.map_or(outcome.time, |b| b.min(outcome.time));
    // The one large number: what you won or lost, or your time when there is nothing to compare it with.
    let (title, large, words, ink, tone): (&str, u32, fn(u32) -> String, Color, f32) = match outcome.delta {
        None => ("Your first time here", outcome.time, clock, INK, 196.0),
        Some(0) => ("Exactly your best", 0, clock, INK, 196.0),
        Some(gap) if gap < 0 => ("New best", -gap as u32, |ms| format!("-{}", clock(ms)), FASTER, 392.0),
        Some(gap) => ("Slower than your best", gap as u32, |ms| format!("+{}", clock(ms)), SLOWER, 146.8),
    };
    let won = outcome.medal.filter(|_| outcome.medal > before.and_then(|b| entry.medal(b)));
    let next = goal(entry, Some(best));
    let holds = Holds::of(&pads);
    let tip = tip(entry, Some((&entry.pilot, "the auto driver")));
    let mut hints = hints(entry, best, tip.as_ref(), drive.as_ref().and_then(|d| d.drill.sum()));
    let challenge = library.selected == CHALLENGE;
    hints.extend(days.filter(|_| challenge).and_then(|d| d.row()));
    let page = Screen::of(library.selected);
    let away = match *place {
        _ if challenge => "All days",
        Place::Home => "Home",
        Place::Tracks => "All tracks",
    };
    let against = drive.as_ref().and_then(|d| d.against.as_ref()).zip(entry.tries.front());
    let laps = drive.as_ref().map(|d| &d.laps).filter(|l| !l.is_empty());
    commands
        .spawn((
            Results,
            Behind,
            GlobalZIndex(-1),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: style::page(),
                ..default()
            },
            style::result(),
        ))
        .with_children(|p| {
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|p| {
                p.spawn(Node { width: px(560), flex_shrink: 0.0, flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                    p.spawn(fonts.strong(title, style::TITLE, ink));
                    p.spawn((Roll::new(0, large, words).after(0.0, tone), fonts.number(words(0), 110.0, ink)));
                    if outcome.delta.is_some() {
                        p.spawn(Node { align_items: AlignItems::Baseline, column_gap: px(12), ..default() }).with_children(|p| {
                            p.spawn(fonts.number(clock(outcome.time), 48.0, INK));
                            p.spawn(fonts.label("Your time", 22.0, DIM));
                        });
                    }
                    p.spawn(Node { height: px(24), ..default() });
                    ladder(p, &fonts, entry, 520.0, before, Some(outcome.time));
                    p.spawn(Node { height: px(16), ..default() });
                    if let Some(medal) = won {
                        p.spawn((Pop(1.3), Chime(1.3, 261.6), fonts.strong(format!("You won {medal:?}"), 36.0, medal.color())));
                    }
                    p.spawn(Node { align_items: AlignItems::Baseline, column_gap: px(12), ..default() }).with_children(|p| {
                        p.spawn(fonts.label("Next goal", 22.0, DIM));
                        p.spawn(fonts.strong(next, 28.0, INK));
                    });
                    for (words, time) in hints {
                        // A long one takes a second line and does not run over the road.
                        p.spawn((fonts.label(format!("{words}  {time}").trim_end(), 22.0, INK), Node { max_width: px(540), margin: UiRect::top(px(8)), ..default() })).insert(TextLayout::default());
                    }
                });
                p.spawn((Side, Node { width: px(508), flex_shrink: 0.0, flex_direction: FlexDirection::Column, row_gap: px(24), ..default() })).with_children(|p| {
                    if let Some((against, mine)) = against {
                        compare(p, &fonts, &mut images, entry, mine, against, tip.map(|t| t.spot));
                    }
                    if let Some(laps) = laps {
                        list_laps(p, &fonts, entry, laps);
                    }
                });
            });
            foot(
                p,
                |p| {
                    button(p, &fonts, holds.name("Esc", "Start"), away, false)
                        .observe(move |_: On<PointerPress>, mut next: ResMut<NextState<Screen>>| next.set(page));
                    button(p, &fonts, holds.name("V", "Up"), "Watch the replay", false).observe(
                        |_: On<PointerPress>, mut commands: Commands, library: Res<Library>, mut next: ResMut<NextState<Screen>>| {
                            if let Some(watch) = Watch::newest(&library) {
                                commands.insert_resource(watch);
                                next.set(Screen::Replay);
                            }
                        },
                    );
                    if library.selected < TRACKS {
                        way_in(p, &fonts, holds, "Time and weather");
                    }
                    // The first time only the next try matters.
                    if outcome.delta.is_none() {
                        return;
                    }
                    button(p, &fonts, holds.name("E", "Down"), "Where the time is", false).observe(|_: On<PointerPress>, mut page: ResMut<Debrief>| page.0 = true);
                    button(p, &fonts, holds.name("B", "R3"), "Your corners", false).observe(|_: On<PointerPress>, mut mastery: ResMut<Mastery>| mastery.open = true);
                    if let Some(part) = weak(entry).first().map(|r| r.part) {
                        button(p, &fonts, holds.name("P", "RB"), &format!("Practise {}", part_name(&entry.track, part).to_lowercase()), false).observe(
                            move |_: On<PointerPress>, mut drive: ResMut<Drive>, mut seat: Single<&mut Seat>, library: Res<Library>| {
                                if let Some(entry) = &library.entries[drive.index] {
                                    begin(&mut drive, &mut seat, entry, part, true);
                                }
                            },
                        );
                    }
                },
                |p| {
                    if library.selected < TRACKS {
                        let above = Node { position_type: PositionType::Absolute, right: px(0), bottom: px(68), width: px(480), justify_content: JustifyContent::End, ..default() };
                        p.spawn((above, Pickable::IGNORE)).with_children(|p| {
                            let mut next = button(p, &fonts, holds.name("N", "X"), "", false);
                            next.observe(|_: On<PointerPress>, mut library: ResMut<Library>| library.step(1));
                            next.with_children(|p| next_track(p, &fonts, &library, &thumbs));
                        });
                    }
                    button(p, &fonts, holds.name("Enter", "A"), "Again", true)
                        .observe(|_: On<PointerPress>, mut drive: ResMut<Drive>, mut seat: Single<&mut Seat>| drive.restart(&mut seat));
                },
            );
        });
}

/// What comes after this track in the list.
fn next_track(p: &mut ChildSpawnerCommands, fonts: &Fonts, library: &Library, thumbs: &Thumbs) {
    let entry = library.in_usual_state((library.selected + 1) % TRACKS);
    let name = match entry {
        _ if library.selected + 1 == TRACKS => "Today's track",
        Some(entry) => &entry.track.name,
        None => "Laying the road",
    };
    p.spawn((Node { flex_direction: FlexDirection::Column, ..default() }, Pickable::IGNORE)).with_children(|p| {
        p.spawn((fonts.label("Next track", 18.0, INK), Pickable::IGNORE));
        p.spawn((fonts.strong(name, 28.0, INK), Pickable::IGNORE));
    });
    if let Some(image) = entry.and_then(|e| thumbs.get(&e.track)) {
        p.spawn((Node { width: px(128), height: px(57), border_radius: BorderRadius::all(px(style::ROUND)), ..default() }, ImageNode::new(image), Pickable::IGNORE));
    }
}

/// The right side of the page. Your place in the world and new looks join it later.
#[derive(Component)]
struct Side;

/// How long each lap took, how far it was off the quickest one, and your best lap ever.
fn list_laps(p: &mut ChildSpawnerCommands, fonts: &Fonts, entry: &Entry, laps: &[Lap]) {
    let best = laps.iter().map(|l| l.time).min().unwrap_or(0);
    let row = || Node { align_items: AlignItems::Baseline, column_gap: px(12), ..default() };
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(8), ..default() })
        .with_children(|p| {
            for (i, lap) in laps.iter().enumerate() {
                let (note, ink) = match lap.time - best {
                    0 if lap.is_best() => ("New best lap".into(), BEST_LAP),
                    0 => ("Quickest lap".into(), INK),
                    more => (gap_words(more as f32 / 1000.0), DIM),
                };
                p.spawn(row()).with_children(|p| {
                    p.spawn((Node { flex_grow: 1.0, ..default() }, fonts.strong(format!("Lap {}", i + 1), 22.0, INK)));
                    p.spawn(fonts.label(note, 18.0, ink));
                    p.spawn(fonts.number(clock(lap.time), 22.0, if ink == DIM { INK } else { ink }));
                });
            }
            if let Some(ever) = entry.best_lap {
                p.spawn(row()).with_children(|p| {
                    p.spawn((Node { flex_grow: 1.0, ..default() }, fonts.label("Your best lap ever", 22.0, DIM)));
                    p.spawn(fonts.number(clock(ever), 22.0, BEST_LAP));
                });
            }
        });
}

/// Where there is time to find: the part that cost most, and what your best parts make together.
fn hints(entry: &Entry, best: u32, tip: Option<&Tip>, together: Option<u32>) -> Vec<(String, String)> {
    let mut hints = Vec::new();
    if let Some(tip) = tip {
        let gates = entry.track.gates.len();
        let lap = if entry.track.laps > 0 { format!(" of lap {}", tip.part / gates + 1) } else { String::new() };
        hints.push((format!("Part {}{lap} cost {}. {}", tip.part % gates + 1, clock(tip.cost), tip.words), String::new()));
    }
    if let Some(together) = together.filter(|t| *t < best) {
        hints.push(("Your best parts together make".into(), clock(together)));
    }
    hints
}

/// Looks that opened with this run.
fn opened(
    mut commands: Commands,
    fonts: Res<Fonts>,
    news: Res<News>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    side: Option<Single<Entity, With<Side>>>,
    mut next: ResMut<NextState<Screen>>,
    mut told: Local<usize>,
) {
    let Some(side) = side.filter(|_| !news.0.is_empty()) else {
        *told = 0;
        return;
    };
    if keys.just_pressed(KeyCode::KeyT) || pads.iter().any(|p| p.just_pressed(GamepadButton::LeftThumb)) {
        next.set(Screen::Garage);
    }
    if *told == news.0.len() {
        return;
    }
    *told = news.0.len();
    let mut names = news.0.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if news.0.len() > 3 {
        names += &format!(" and {} more", news.0.len() - 3);
    }
    let new = commands
        .spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Start, row_gap: px(8), ..default() })
        .with_children(|p| {
            p.spawn((Pop(0.9), fonts.label("New in the garage", 22.0, DIM)));
            p.spawn((Pop(1.0), fonts.strong(names, 28.0, INK)));
            button(p, &fonts, Holds::of(&pads).name("T", "L3"), "Try it on", false)
                .insert(Pop(1.1))
                .observe(|_: On<PointerPress>, mut next: ResMut<NextState<Screen>>| next.set(Screen::Garage));
        })
        .id();
    commands.entity(*side).add_child(new);
}

#[derive(Component)]
struct World;

/// Your place among everybody, once the site has seen the run.
fn world(
    mut commands: Commands,
    fonts: Res<Fonts>,
    online: Option<Res<Online>>,
    library: Res<Library>,
    drive: Option<Res<Drive>>,
    side: Option<Single<Entity, With<Side>>>,
    old: Query<(), With<World>>,
) {
    let (Some(side), Some(outcome)) = (side, drive.and_then(|d| d.outcome).filter(|_| old.is_empty())) else { return };
    let board = online.as_ref().zip(library.current()).and_then(|(o, e)| o.board(&e.track.id));
    let Some(board) = board.filter(|b| b.mine == outcome.time) else { return };
    let place = commands
        .spawn((World, Node { align_items: AlignItems::Baseline, column_gap: px(12), ..default() }))
        .with_children(|p| {
            p.spawn((Pop(0.0), fonts.strong(format!("Place {}", board.place), 48.0, INK)));
            p.spawn(fonts.label(format!("of {} in the world", board.drivers), 22.0, DIM));
        })
        .id();
    commands.entity(*side).add_child(place);
}

/// The track, green where you won time and red where you lost it, and the gap in each part between two checkpoints.
/// `spot` is the place that cost most, in white.
fn compare(p: &mut ChildSpawnerCommands, fonts: &Fonts, images: &mut Assets<Image>, entry: &Entry, mine: &Trace, against: &Ghost, spot: Option<usize>) {
    let other = &against.trace;
    let track = &entry.track;
    let ink = |node: usize| {
        if spot.is_some_and(|s| s.abs_diff(node) < 14) {
            return [255; 3];
        }
        let lost: f32 = (0..=track.laps).map(|lap| lost_here(mine, other, (node + lap * track.round()) as f32)).sum();
        let c = won_ink(lost).to_srgba();
        [c.red, c.green, c.blue].map(|v| (v * 255.0) as u8)
    };
    let picture = images.add(draw(track, Vec2::new(760.0, 420.0), 5.5, ink));
    let ends = |t: &Trace| -> Vec<i64> { [0].into_iter().chain(t.splits.iter().map(|s| *s as i64)).collect() };
    let (a, b) = (ends(mine), ends(other));
    // The same part of all laps together.
    let count = a.len().min(b.len());
    let mut parts = vec![0; track.gates.len().min(count - 1)];
    for i in 1..count {
        parts[(i - 1) % track.gates.len()] += (a[i] - a[i - 1]) - (b[i] - b[i - 1]);
    }
    let whole = (mine.run.time as i64 - other.run.time as i64) as f32 / 1000.0;
    let tone = |gap: f32| if gap <= 0.0 { FASTER } else { SLOWER };
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(16), ..default() })
        .with_children(|p| {
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Baseline, ..default() }).with_children(|p| {
                p.spawn(fonts.strong(format!("Against {}", if against.name == "Your best" { "your best" } else { &against.name }), 28.0, INK));
                p.spawn(fonts.number(gap_words(whole), 28.0, tone(whole)));
            });
            p.spawn((Node { width: px(508), height: px(281), ..default() }, ImageNode::new(picture)));
            // Up to seven parts share a line. More take two even ones.
            let line = if parts.len() > 7 { parts.len().div_ceil(2) } else { parts.len() };
            p.spawn(Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::flex(line as u16, 1.0), column_gap: px(8), row_gap: px(8), ..default() }).with_children(|p| {
                for (i, part) in parts.iter().enumerate() {
                    let part = *part as f32 / 1000.0;
                    p.spawn((
                        Node { min_width: px(0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, padding: UiRect::top(px(8)), border: UiRect::top(px(4)), ..default() },
                        BorderColor::all(tone(part)),
                    ))
                    .with_children(|p| {
                        p.spawn(fonts.number(gap_words(part), 18.0, INK));
                        p.spawn(fonts.label(if i + 1 == parts.len() { "Finish".into() } else { format!("Part {}", i + 1) }, 18.0, DIM));
                    });
                }
            });
        });
}
