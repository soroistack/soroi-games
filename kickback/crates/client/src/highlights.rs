//! Who did best at what in a round and in a match, counted on every client from the sim events.

use std::collections::HashMap;

use bevy::prelude::*;
use kickback_sim::{Event, HitZone, PlayerId, STAND_HEIGHT, Team, World, rules};

use crate::{
    Sim,
    replay::Fact,
    ui::{self, Icon},
};

/// A soldier is about 1.8 m tall.
const UNITS_PER_METRE: f32 = STAND_HEIGHT / 1.8;

pub struct HighlightsPlugin;

impl Plugin for HighlightsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Highlights>().add_systems(Update, tally.run_if(not(crate::replay::filming)));
    }
}

#[derive(Clone, Copy, Default)]
struct Deeds {
    kills: u32,
    headshots: u32,
    damage: f32,
    longest: f32,
    streak: u32,
    best_streak: u32,
    captures: u32,
    pinned: u32,
}

#[derive(Resource, Default)]
pub struct Highlights {
    round: HashMap<PlayerId, Deeds>,
    game: HashMap<PlayerId, Deeds>,
}

/// One card: who was best at what.
#[derive(Clone)]
pub struct Highlight {
    pub id: PlayerId,
    pub icon: Icon,
    name: String,
    value: String,
    color: Color,
}

fn tally(mut events: MessageReader<Fact>, sim: Res<Sim>, mut h: ResMut<Highlights>, mut was_over: Local<(bool, bool)>) {
    let w = &sim.0;
    // The break after a round ends with a new round: its count starts over, and after a match the match's too.
    let over = w.round_over_in > 0.0;
    if was_over.0 && !over {
        h.round.clear();
        if was_over.1 {
            h.game.clear();
        }
    }
    *was_over = (over, over && rules::match_decided(w));
    for Fact(event) in events.read() {
        let mut add = |id: PlayerId, f: &dyn Fn(&mut Deeds)| {
            f(h.round.entry(id).or_default());
            f(h.game.entry(id).or_default());
        };
        match *event {
            Event::Hit { victim, attacker, damage, .. } if victim != attacker => add(attacker, &|d| d.damage += damage),
            Event::Killed { victim, killer, weapon, zone, pos, .. } => {
                add(victim, &|d| d.streak = 0);
                let Some(by) = killer.filter(|&k| k != victim) else { continue };
                let far = w.soldier(by).filter(|_| weapon.is_some()).map_or(0.0, |s| s.pos.distance(pos));
                add(by, &|d| {
                    d.kills += 1;
                    d.headshots += u32::from(zone == Some(HitZone::Head));
                    d.streak += 1;
                    d.best_streak = d.best_streak.max(d.streak);
                    d.longest = d.longest.max(far);
                });
            }
            Event::Captured { fob, team } => {
                for s in w.soldiers.iter().filter(|s| s.alive && s.team == team && rules::fob_at(&w.map, s.pos) == Some(fob as usize)) {
                    add(s.id, &|d| d.captures += 1);
                }
            }
            Event::Suppressed { by, .. } => add(by, &|d| d.pinned += 1),
            _ => {}
        }
    }
}

fn plural(n: f32, one: &str) -> String {
    format!("{n:.0} {one}{}", if n.round() == 1.0 { "" } else { "S" })
}

/// The best player at each thing in this round, or in the whole match. Players who left are skipped.
pub fn best(world: &World, h: &Highlights, game: bool, color: impl Fn(Team) -> Color) -> Vec<Highlight> {
    type Pick = (Icon, fn(&Deeds) -> f32, fn(f32) -> String);
    let picks: [Pick; 7] = [
        (Icon::Skull, |d| d.kills as f32, |v| plural(v, "KILL")),
        (Icon::Aim, |d| d.headshots as f32, |v| plural(v, "HEADSHOT")),
        (Icon::Bullet, |d| d.damage, |v| format!("{v:.0} DAMAGE")),
        (Icon::Eye, |d| d.longest / UNITS_PER_METRE, |v| format!("{v:.0} M SHOT")),
        (Icon::Spree, |d| if d.best_streak >= 3 { d.best_streak as f32 } else { 0.0 }, |v| format!("{v:.0} IN A ROW")),
        (Icon::Flag, |d| d.captures as f32, |v| plural(v, "CAPTURE")),
        (Icon::Danger, |d| d.pinned as f32, |v| format!("{v:.0} PINNED")),
    ];
    let deeds = if game { &h.game } else { &h.round };
    picks
        .iter()
        .filter_map(|&(icon, value, show)| {
            let (s, v) = world
                .soldiers
                .iter()
                .filter_map(|s| deeds.get(&s.id).map(|d| (s, value(d))))
                .filter(|&(_, v)| v >= 1.0)
                .max_by(|a, b| a.1.total_cmp(&b.1))?;
            Some(Highlight { id: s.id, icon, name: s.name.clone(), value: show(v), color: color(s.team) })
        })
        .collect()
}

/// Medal plates: the picture in the team's colour, who it was and how much.
pub fn cards(p: &mut ChildSpawnerCommands, list: &[Highlight]) {
    p.spawn(Node { flex_wrap: FlexWrap::Wrap, justify_content: JustifyContent::Center, column_gap: px(10), row_gap: px(10), max_width: px(1160), ..default() }).with_children(|p| {
        for h in list {
            p.spawn((Node { align_items: AlignItems::Center, column_gap: px(12), padding: UiRect::new(px(8), px(20), px(8), px(8)), ..default() }, ui::plate(ui::PANEL))).with_children(|p| {
                p.spawn(ui::badge(h.icon, 44.0, h.color));
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(1), ..default() }).with_children(|p| {
                    p.spawn((ui::text(h.name.clone(), 18.0, ui::INK), TextLayout::no_wrap()));
                    p.spawn((ui::caps(h.value.clone(), 11.0, ui::DIM), TextLayout::no_wrap()));
                });
            });
        }
    });
}
