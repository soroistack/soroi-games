//! The title card of the show before the first start: the track, how long it is, and what there is to beat.

use bevy::prelude::*;

use crate::game::{Drive, Screen};
use crate::hud::{DIM, Fonts, INK, dot, keys, night};
use crate::library::{Entry, Library, clock};
use crate::parts::Holds;
use crate::show::SHOW;

/// Seconds a line takes to come in, and the card to leave.
const IN: f32 = 0.6;
const OUT: f32 = 0.22;

pub struct TitlesPlugin;

impl Plugin for TitlesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (deal, slide).chain().run_if(in_state(Screen::Race))).add_systems(OnExit(Screen::Race), clear);
    }
}

#[derive(Component)]
struct Card {
    track: String,
    /// Seconds of the show it has seen, and seconds since the show ended.
    since: f32,
    left: f32,
}

/// Comes up from under its line this many seconds after the show began.
#[derive(Component)]
struct Slide(f32);

/// The dark behind the words.
#[derive(Component)]
struct Shade;

fn clear(mut commands: Commands, cards: Query<Entity, With<Card>>) {
    for e in &cards {
        commands.entity(e).despawn();
    }
}

fn deal(
    mut commands: Commands,
    time: Res<Time>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    fonts: Res<Fonts>,
    pads: Query<&Gamepad>,
    mut cards: Query<(Entity, &mut Card)>,
) {
    let Some(drive) = drive else { return };
    let Some(entry) = &library.entries[drive.index] else { return };
    let on = drive.show > 0.0;
    let mut there = false;
    for (e, mut card) in &mut cards {
        if on && card.track == entry.track.id && card.left == 0.0 {
            card.since = SHOW - drive.show;
            there = true;
            continue;
        }
        card.left += time.delta_secs();
        if on || card.left > OUT {
            commands.entity(e).despawn();
        }
    }
    if on && !there {
        spawn(&mut commands, &fonts, entry, Holds::of(&pads));
    }
}

/// From the start to the finish, along the road.
fn length(entry: &Entry) -> String {
    let track = &entry.track;
    let end = track.gates.last().map_or(track.nodes.len() - 1, |g| g.node);
    let metres: f64 = track.nodes[track.start.node..=end].windows(2).map(|n| n[0].pos.distance(n[1].pos)).sum();
    if metres < 1000.0 { format!("{metres:.0} m") } else { format!("{:.1} km", metres / 1000.0) }
}

fn spawn(commands: &mut Commands, fonts: &Fonts, entry: &Entry, holds: Holds) {
    let name = crate::weather::name(&entry.track);
    // A long name has to fit on one line.
    let size = (2050.0 / name.chars().count().max(1) as f32).clamp(40.0, 104.0);
    let best = entry.best.as_ref().map(|b| b.run.time);
    let next = entry.next_medal(best).filter(|_| entry.proven);
    // Hides what has not come up yet.
    let mask = |gap: f32| Node { column_gap: px(gap), overflow: Overflow::clip(), align_items: AlignItems::Center, ..default() };
    let at = |left: Val, right: Val, bottom: f32| Node {
        position_type: PositionType::Absolute,
        left,
        right,
        bottom: px(bottom),
        flex_direction: FlexDirection::Column,
        row_gap: px(6),
        ..default()
    };
    let full = Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() };
    commands.spawn((Card { track: entry.track.id.clone(), since: 0.0, left: 0.0 }, full)).with_children(|p| {
        p.spawn((
            Shade,
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(42), bottom: px(0), ..default() },
            shade(0.0),
        ));
        p.spawn(at(px(56), auto(), 48.0)).with_children(|p| {
            p.spawn(mask(0.0)).with_children(|p| {
                for (i, c) in name.chars().enumerate() {
                    if c == ' ' {
                        p.spawn(Node { width: px(size * 0.26), ..default() });
                    } else {
                        p.spawn((Slide(0.25 + i as f32 * 0.026), fonts.strong(c, size, INK)));
                    }
                }
            });
            p.spawn(mask(34.0)).with_children(|p| {
                let item = |i: usize| (Slide(0.70 + i as f32 * 0.09), Node { column_gap: px(9), align_items: AlignItems::Center, ..default() });
                p.spawn(item(0)).with_child(fonts.number(length(entry), 25.0, INK));
                p.spawn(item(1)).with_children(|p| match best {
                    Some(best) => {
                        p.spawn(fonts.label("Your best", 25.0, DIM));
                        p.spawn(fonts.number(clock(best), 25.0, INK));
                    }
                    None => _ = p.spawn(fonts.label("No time yet", 25.0, DIM)),
                });
                if let Some(medal) = next {
                    p.spawn(item(2)).with_children(|p| {
                        p.spawn(dot(medal.color(), 19.0));
                        p.spawn(fonts.label(format!("{medal:?} at"), 25.0, DIM));
                        p.spawn(fonts.number(clock(entry.medal_time(medal)), 25.0, INK));
                    });
                }
            });
        });
        p.spawn(at(auto(), px(56), 54.0)).with_children(|p| keys(p, fonts, &[(holds.name("Enter", "A"), "skip")]));
    });
}

fn shade(part: f32) -> BackgroundGradient {
    BackgroundGradient::from(LinearGradient::to_bottom(vec![ColorStop::percent(night(0.0), 0), ColorStop::percent(night(0.60 * part), 55), ColorStop::percent(night(0.86 * part), 100)]))
}

fn slide(
    cards: Query<&Card>,
    mut lines: Query<(&Slide, &mut UiTransform)>,
    mut shades: Query<&mut BackgroundGradient, With<Shade>>,
) {
    let Some(card) = cards.iter().next() else { return };
    let gone = (card.left / OUT).min(1.0);
    for (line, mut transform) in &mut lines {
        let wait = 1.0 - ((card.since - line.0) / IN).clamp(0.0, 1.0);
        // What is still on its way up when somebody skips goes back down.
        let below = if wait > 0.0 { 110.0 * wait.powi(4).max(gone * gone) } else { -110.0 * gone * gone };
        transform.set_if_neq(UiTransform::from_translation(Val2::percent(0.0, below)));
    }
    let want = shade((card.since / 0.5).clamp(0.0, 1.0) * (1.0 - gone));
    for mut back in &mut shades {
        back.set_if_neq(want.clone());
    }
}
