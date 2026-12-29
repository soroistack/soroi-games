//! The end of a round, under the scores: its best moments, what it paid, the medals, and how far the career and the goals are.

use bevy::{prelude::*, text::LetterSpacing};

use crate::{
    career::{Profile, grade, rank, title},
    medal_art::MedalArt,
    round::Round,
    ui::{GOLD, INK, PANEL, caps, plate, text},
};
use crate::ui::DIM;

const TRACK: Color = Color::srgba(0.93, 0.92, 0.88, 0.16);
const INSET: Color = Color::srgba(0.93, 0.92, 0.88, 0.035);

/// The card waits until the word who won has landed.
const WAIT: f32 = 1.1;
const LINES: usize = 6;
const COLUMN: f32 = 296.0;

/// 0..1, how far something that starts `after` seconds has come in.
fn come(round: &Round, after: f32) -> f32 {
    1.0 - (1.0 - ((round.age - WAIT - after) / 0.35).clamp(0.0, 1.0)).powi(3)
}

fn counted(round: &Round) -> f32 {
    1.0 - (1.0 - ((round.age - WAIT - 0.3) / 1.8).clamp(0.0, 1.0)).powi(3)
}

pub fn card(p: &mut ChildSpawnerCommands, profile: &Profile, round: &Round, art: &MedalArt) {
    let a = come(round, 0.0);
    p.spawn((
        Node { column_gap: px(26), padding: UiRect::new(px(26), px(26), px(10), px(12)), ..default() },
        plate(PANEL.with_alpha(0.82 * a)),
        UiTransform::from_translation(Val2::px(0.0, 22.0 * (1.0 - a))),
    ))
    .with_children(|p| {
        p.spawn(column()).with_children(|p| moments(p, round));
        p.spawn(column()).with_children(|p| earned(p, round, art));
        p.spawn(column()).with_children(|p| career(p, profile, round, art));
    });
}

fn column() -> Node {
    Node { width: px(COLUMN), flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }
}

fn heading(p: &mut ChildSpawnerCommands, label: &str, value: String, a: f32) {
    p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Baseline, height: px(28), margin: UiRect::bottom(px(2)), ..default() }).with_children(|p| {
        p.spawn((text(label, 13.0, GOLD.with_alpha(a)), LetterSpacing::Px(2.5), TextLayout::no_wrap()));
        p.spawn((text(value, 24.0, INK.with_alpha(a)), TextLayout::no_wrap()));
    });
}

fn moments(p: &mut ChildSpawnerCommands, round: &Round) {
    heading(p, "BEST MOMENTS", String::new(), come(round, 0.0));
    let best = round.best();
    if best.is_empty() {
        p.spawn(text("Nothing to tell this time. Revive someone or take a trench, and it lands here.", 14.0, DIM));
    }
    for (i, m) in best.into_iter().enumerate() {
        let a = come(round, 0.25 + 0.35 * i as f32);
        p.spawn((
            Node { align_items: AlignItems::Center, column_gap: px(12), padding: UiRect::new(px(12), px(10), px(6), px(6)), border: UiRect::left(px(2)), ..default() },
            BackgroundColor(INSET.with_alpha(0.035 * a)),
            BorderColor::all(GOLD.with_alpha(a)),
            UiTransform::from_translation(Val2::px(-30.0 * (1.0 - a), 0.0)),
        ))
        .with_children(|p| {
            let at = m.at as u32;
            p.spawn((Node { width: px(38), ..default() }, text(format!("{}:{:02}", at / 60, at % 60), 14.0, DIM.with_alpha(0.55 * a))));
            p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                p.spawn((text(m.title.clone(), 18.0, INK.with_alpha(a)), LetterSpacing::Px(1.0), TextLayout::no_wrap()));
                p.spawn((caps(m.detail.clone(), 10.5, DIM.with_alpha(0.7 * a)), TextLayout::no_wrap()));
            });
        });
    }
}

fn earned(p: &mut ChildSpawnerCommands, round: &Round, art: &MedalArt) {
    heading(p, "EARNED", format!("+{:.0} XP", round.xp as f32 * counted(round)), come(round, 0.0));
    medals(p, round, art, 36.0, 6);
    for (i, (label, times, xp)) in round.best_paid(if round.medals.is_empty() { LINES + 2 } else { LINES }).into_iter().enumerate() {
        let a = come(round, 0.4 + 0.12 * i as f32);
        p.spawn(Node { justify_content: JustifyContent::SpaceBetween, column_gap: px(10), ..default() }).with_children(|p| {
            let label = if times > 1 { format!("{label}  x{times}") } else { label };
            p.spawn((Node { flex_shrink: 1.0, min_width: px(0), overflow: Overflow::clip(), ..default() }, children![(caps(label, 11.0, INK.with_alpha(0.85 * a)), TextLayout::no_wrap())]));
            p.spawn((text(format!("+{xp}"), 13.0, GOLD.with_alpha(a)), TextLayout::no_wrap()));
        });
    }
}

/// The medals of the round in a row. Each drops into its place.
fn medals(p: &mut ChildSpawnerCommands, round: &Round, art: &MedalArt, size: f32, most: usize) {
    if round.medals.is_empty() {
        return;
    }
    p.spawn(Node { column_gap: px(10), margin: UiRect::bottom(px(4)), ..default() }).with_children(|p| {
        for (i, (medal, times)) in round.medals.iter().rev().take(most).enumerate() {
            let a = come(round, 0.5 + 0.16 * i as f32);
            p.spawn(Node { align_items: AlignItems::FlexEnd, ..default() }).with_children(|p| {
                p.spawn((
                    ImageNode { image: art.medal(*medal), color: Color::WHITE.with_alpha(a), ..default() },
                    Node { width: px(size), height: px(size * 4.0 / 3.0), ..default() },
                    UiTransform::from_scale(Vec2::splat(1.0 + 0.8 * (1.0 - a))),
                ));
                if *times > 1 {
                    p.spawn(text(format!("x{times}"), 12.0, INK.with_alpha(a)));
                }
            });
        }
    });
}

fn career(p: &mut ChildSpawnerCommands, profile: &Profile, round: &Round, art: &MedalArt) {
    let a = come(round, 0.15);
    standing(p, profile, round, art, a);
    p.spawn((caps("GOALS OF THE DAY", 10.0, GOLD.with_alpha(a)), Node { margin: UiRect::top(px(6)), ..default() }));
    for g in profile.daily() {
        let color = if g.done() { GOLD } else { INK };
        p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(3), ..default() }).with_children(|p| {
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|p| {
                p.spawn((caps(g.name, 11.0, color.with_alpha(a)), TextLayout::no_wrap()));
                p.spawn(caps(if g.done() { "DONE".to_string() } else { format!("{} / {}", g.have, g.target) }, 11.0, color.with_alpha(0.75 * a)));
            });
            meter(p, g.share() * a, color.with_alpha(0.85 * a), 2.0);
        });
    }
    if let Some(name) = round.opened.first() {
        let more = if round.opened.len() > 1 { format!("  AND {} MORE", round.opened.len() - 1) } else { String::new() };
        p.spawn((caps(format!("NEW: {name}{more}"), 11.0, GOLD.with_alpha(come(round, 1.6))), Node { margin: UiRect::top(px(4)), ..default() }, TextLayout::no_wrap()));
    }
}

/// The badge, the title and the bar to the next rank, filling up with the XP of the round.
fn standing(p: &mut ChildSpawnerCommands, profile: &Profile, round: &Round, art: &MedalArt, a: f32) {
    let xp = profile.xp.saturating_sub(u64::from(round.xp)) + (f64::from(round.xp) * f64::from(counted(round))) as u64;
    let (r, into, need) = rank(xp);
    p.spawn(Node { column_gap: px(14), align_items: AlignItems::Center, ..default() }).with_children(|p| {
        p.spawn((ImageNode { image: art.grade(grade(r)), color: Color::WHITE.with_alpha(a), ..default() }, Node { width: px(54), height: px(54), ..default() }));
        p.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, row_gap: px(3), ..default() }).with_children(|p| {
            p.spawn((text(title(r), 20.0, INK.with_alpha(a)), LetterSpacing::Px(1.2), TextLayout::no_wrap()));
            meter(p, into as f32 / need as f32, GOLD.with_alpha(a), 4.0);
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|p| {
                p.spawn(caps(format!("RANK {r}"), 10.0, GOLD.with_alpha(a)));
                p.spawn(caps(format!("{} XP TO GO", need - into), 10.0, DIM.with_alpha(0.55 * a)));
            });
        });
    });
    if let Some((at, name)) = profile.next_opening() {
        p.spawn((caps(format!("NEXT: {name} AT RANK {at}"), 10.0, DIM.with_alpha(0.7 * a)), TextLayout::no_wrap()));
    }
}

pub fn meter(p: &mut ChildSpawnerCommands, share: f32, color: Color, height: f32) {
    p.spawn((Node { width: percent(100), height: px(height), ..default() }, BackgroundColor(TRACK)))
        .with_child((Node { width: percent(100.0 * share.clamp(0.0, 1.0)), height: percent(100), ..default() }, BackgroundColor(color)));
}
