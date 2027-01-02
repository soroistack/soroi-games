//! Who won the round, and how the evening stands.

use super::*;
use crate::hud::dot;
use crate::library::{Library, clock, delta};
use crate::modes::ROUNDS;
use crate::parts::{Holds, button, foot};
use crate::style;

#[derive(Component)]
pub(super) struct Panel;

/// A number that runs up to its value after some seconds.
#[derive(Component)]
pub(super) struct Count {
    from: u32,
    to: u32,
    wait: f32,
    before: &'static str,
    after: &'static str,
}

pub(super) fn panel(
    mut commands: Commands,
    fonts: Res<Fonts>,
    party: Res<Party>,
    round: Res<Round>,
    library: Res<Library>,
    pads: Query<&Gamepad>,
    cameras: Flat,
    old: Query<Entity, With<Panel>>,
) {
    let show = party.phase == Phase::Results && !party.finale && !party.results.is_empty();
    if show != old.is_empty() {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    let Some(camera) = flat(&cameras).filter(|_| show) else { return };
    let race = round.mode == Mode::Race;
    let best: Vec<usize> = party.results.iter().filter(|r| r.points == party.results[0].points).map(|r| r.player).collect();
    let (title, color) = match best[..] {
        [one] => (format!("{} wins", name(&party, one)), PLAYERS[one]),
        [a, b] => (format!("{} and {} win", name(&party, a), name(&party, b)), INK),
        _ => ("It is a tie".into(), INK),
    };
    let first = party.results[0].time;
    let node = Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: percent(100),
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::SpaceBetween,
        padding: style::page(),
        ..default()
    };
    // Nothing shows through, or the edges of the views would cut through the words. The light is the colour of who won.
    let glow = color.mix(&night(1.0), 0.45).to_srgba().with_alpha(1.0);
    let light = LinearGradient::new(-2.4, vec![ColorStop::percent(night(1.0), 38), ColorStop::percent(glow, 100)]);
    commands.spawn((Panel, UiTargetCamera(camera), node, BackgroundColor(night(1.0)), BackgroundGradient::from(light))).with_children(|p| {
        p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Start, ..default() }).with_children(|p| {
            let track = library.current().filter(|_| race).map(|e| format!(" on {}", crate::weather::name(&e.track))).unwrap_or_default();
            p.spawn(fonts.strong(format!("{}{track}, round {} of {ROUNDS}", round.mode.name(), party.played), 28.0, INK));
            p.spawn((Pop(0.0), fonts.strong(title, 110.0, color)));
            p.spawn(Node { height: px(24), ..default() });
            for (n, line) in party.results.iter().enumerate() {
                let Some(player) = &party.players[line.player] else { continue };
                let wait = 0.35 + 0.16 * n as f32;
                let gap = line.time.zip(first).filter(|(t, b)| race && t > b).map(|(t, b)| format!("{}   ", delta(t as i64 - b as i64)));
                let time = line.time.map_or("Not in".into(), clock);
                let note = if line.note.is_empty() { gap.unwrap_or_default() + &time } else { line.note.clone() };
                let cell = |width: f32| Node { width: px(width), justify_content: JustifyContent::End, ..default() };
                let count = |from: u32, to: u32, wait: f32, before: &'static str, after: &'static str| Count { from, to, wait, before, after };
                let place = Node { height: px(66), margin: UiRect::left(px(-18)), padding: UiRect::horizontal(px(18)), border_radius: BorderRadius::all(px(style::ROUND)), align_items: AlignItems::Center, column_gap: px(20), ..default() };
                let ahead = if best.contains(&line.player) { style::lit(1.0) } else { Color::NONE };
                p.spawn((place, BackgroundColor(ahead))).with_children(|p| {
                    p.spawn((Pop(wait), dot(PLAYERS[line.player], 30.0)));
                    p.spawn(Node { width: px(240), ..default() }).with_child((Pop(wait), fonts.strong(&player.name, 36.0, INK)));
                    p.spawn(cell(350.0)).with_child((Pop(wait), fonts.number(note, 28.0, INK)));
                    p.spawn(cell(110.0)).with_child((Pop(wait), count(0, line.points, wait + 0.3, "+", ""), fonts.number("", 28.0, FASTER)));
                    let total = count(player.points.saturating_sub(line.points), player.points, 1.7, "", " points");
                    p.spawn(cell(230.0)).with_child((Pop(wait), total, fonts.strong("", 28.0, INK)));
                });
            }
        });
        let holds = Holds::of(&pads);
        foot(
            p,
            |p| {
                button(p, &fonts, holds.name("Esc", "Start"), "Players", false).observe(|_: On<PointerPress>, mut party: ResMut<Party>| party.clicks[2] = true);
                let again = if race { "Same track again" } else { "Same game again" };
                button(p, &fonts, holds.name("R", "Y"), again, false).observe(|_: On<PointerPress>, mut party: ResMut<Party>| party.clicks[1] = true);
            },
            |p| {
                let on = if race { "Next track" } else { "Next round" };
                button(p, &fonts, holds.name("Enter", "A"), on, true).observe(|_: On<PointerPress>, mut party: ResMut<Party>| party.clicks[0] = true);
            },
        );
    });
}

pub(super) fn count(time: Res<Time>, mut numbers: Query<(&Count, &mut Text)>, mut age: Local<f32>, new: Query<(), Added<Panel>>) {
    *age = if new.is_empty() { *age + time.delta_secs() } else { 0.0 };
    for (count, mut text) in &mut numbers {
        let part = ((*age - count.wait) / 0.6).clamp(0.0, 1.0);
        let now = count.from as f32 + (count.to - count.from) as f32 * (1.0 - (1.0 - part).powi(3));
        text.set_if_neq(Text(format!("{}{now:.0}{}", count.before, count.after)));
    }
}
