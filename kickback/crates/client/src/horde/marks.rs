//! What helps to find the way: painted ladders and stairs, arrows over the places where the load in the arms goes, and a word
//! that rises where a job is done, for everybody to see.

use bevy::prelude::*;
use kickback_sim::{
    Event, MAX_HEALTH, PlayerId, World as SimWorld,
    horde::{
        self, Horde, Phase, SITES,
        dead::{News, What},
        jobs::{Load, Station, TOP_SENTRY},
        map as land,
    },
    map::Map,
};

use super::scene::Farm;
use crate::{
    Sim, SimEvent, ui_font,
    fx::{Batch, srgb},
    ui::{GOLD, GOOD, RUST},
    z,
};

/// From here on the arrows of a ladder show.
const FINDS: f32 = 420.0;
const WORD_SECONDS: f32 = 1.8;
/// A mounted gun with fewer rounds asks for a belt.
pub(super) const FEW: u16 = 60;

/// An arrow head. `dir` is where it points.
fn arrow(glow: &mut Batch, tip: Vec2, dir: Vec2, size: f32, color: Vec4) {
    for side in [-1.0f32, 1.0] {
        let end = tip - dir * size + dir.perp() * side * size;
        glow.streak(tip, end, size * 0.2, color, color);
    }
}

/// Paint on what leads up, a lantern at its foot, and arrows that run up it while the player is below.
pub(super) fn ways(back: &mut Batch, glow: &mut Batch, map: &Map, me: Option<Vec2>, near: &dyn Fn(f32, f32) -> bool, t: f32) {
    let paint = srgb(0.74, 0.7, 0.56);
    let mut way = |foot: Vec2, top: Vec2, post: Vec2, lamp: Vec2| {
        let lit = Vec4::new(1.0, 0.72, 0.36, 1.0);
        back.bar(post, lamp + Vec2::Y * 4.0, 2.2, srgb(0.2, 0.16, 0.11));
        back.prop(lamp, Vec2::new(5.0, 8.0), 0.0, srgb(0.16, 0.15, 0.14));
        glow.sprite(lamp, 8.0, (lit * 4.0).with_w(0.9));
        glow.sprite(lamp, 90.0, lit.with_w(0.32));
        let below = me.is_some_and(|m| (m.x - foot.x).abs() < FINDS && m.y < top.y - 40.0 && m.y > foot.y - 60.0);
        if below {
            let (dir, long) = ((top - foot).normalize(), top.distance(foot));
            for k in 0..3 {
                let a = (t * 0.45 + k as f32 / 3.0).fract();
                let color = Vec4::new(3.0, 2.3, 1.0, 0.75 * (a * 3.1416).sin());
                arrow(glow, foot + dir * (20.0 + (long - 24.0) * a), dir, 8.0, color);
            }
        }
    };
    for l in map.ladders.iter().filter(|l| near(l.foot.x, 80.0)) {
        way(l.foot - Vec2::X * l.wall * 4.0, Vec2::new(l.foot.x - l.wall * 4.0, l.top), l.foot + Vec2::X * l.wall * 11.0, l.foot + Vec2::new(l.wall * 11.0, 46.0));
    }
    for s in map.stairs.iter().filter(|s| near((s.foot.x + s.top.x) * 0.5, 160.0)) {
        way(s.foot + Vec2::Y * 14.0, s.top + Vec2::Y * 14.0, s.foot + Vec2::Y * 36.0, s.foot + Vec2::Y * 48.0);
    }
    for l in map.ladders.iter().filter(|l| near(l.foot.x, 80.0)) {
        let (a, b) = (l.foot.x + l.wall * 3.2, l.foot.x + l.wall * 8.2);
        for x in [a, b] {
            back.bar(Vec2::new(x, l.foot.y - 4.0), Vec2::new(x, l.top + 9.0), 2.2, paint);
        }
        for k in 0..((l.top - l.foot.y) / 14.0) as usize {
            let y = l.foot.y + 13.5 + k as f32 * 14.0;
            back.bar(Vec2::new(a, y), Vec2::new(b, y + 1.0), 2.0, paint);
        }
    }
}

/// The places where this load is of use now.
fn wanted(w: &SimWorld, h: &Horde, me: PlayerId, load: Load) -> Vec<Vec2> {
    let guns = || w.emplacements.iter().zip(h.guns).filter(|(e, _)| e.x > 0.0);
    match load {
        Load::Belts => {
            let mut to: Vec<Vec2> = guns().filter(|(e, n)| (*n as u32) < horde::jobs::belt(e.kind) as u32 * 2).map(|(e, _)| e.pos(&w.map) + Vec2::Y * 72.0).collect();
            to.extend(h.jobs.sentries.iter().filter(|q| q.ammo < horde::jobs::SENTRY_BELT).map(|q| q.at + Vec2::Y * 60.0));
            to
        }
        Load::Fuel => vec![land::ground(&w.map, Station::Power.x()) + Vec2::Y * 82.0],
        Load::Medkit => {
            let hurt = |id: PlayerId| w.soldier(id).filter(|s| id != me && (!s.alive || s.health < MAX_HEALTH * 0.8 || h.farmer(id).is_some_and(|f| f.bites > 0)));
            h.farmers.iter().filter_map(|f| hurt(f.id)).map(|s| s.pos + Vec2::Y * if s.alive { 72.0 } else { 40.0 }).collect()
        }
        Load::Boards => SITES.iter().zip(&h.builds).filter(|(_, b)| b.level > 0 && b.hp < 0.7).map(|(s, _)| land::ground(&w.map, s.x) + Vec2::Y * 84.0).collect(),
        Load::Gears => h.jobs.sentries.iter().filter(|q| q.level < TOP_SENTRY).map(|q| q.at + Vec2::Y * 60.0).collect(),
        Load::Sentry => Vec::new(),
    }
}

/// Arrows over what needs the load of this player, or beside the player when all of it is out of the picture.
pub(super) fn targets(glow: &mut Batch, w: &SimWorld, h: &Horde, me: PlayerId, near: &dyn Fn(f32, f32) -> bool, t: f32) {
    let gold = Vec4::new(3.2, 2.2, 0.7, 0.95);
    let bob = 5.0 * (t * 5.0).sin();
    if let Some((s, load)) = w.soldier(me).filter(|s| s.alive).zip(h.farmer(me).and_then(|f| f.load)) {
        let to = wanted(w, h, me, load);
        for at in to.iter().filter(|at| near(at.x, -40.0)) {
            arrow(glow, *at + Vec2::Y * bob, Vec2::NEG_Y, 17.0, gold);
            arrow(glow, *at + Vec2::Y * (bob + 13.0), Vec2::NEG_Y, 17.0, gold.with_w(0.45));
        }
        let next = to.iter().min_by(|a, b| a.distance(s.pos).total_cmp(&b.distance(s.pos)));
        if let Some(at) = next.filter(|_| !to.iter().any(|at| near(at.x, -40.0))) {
            let side = Vec2::X * (at.x - s.pos.x).signum();
            arrow(glow, s.pos + Vec2::Y * 40.0 + side * (62.0 + bob), side, 15.0, gold);
        }
    }
    // A gun that runs dry calls everybody.
    if h.phase == Phase::Fight && (t * 3.0).sin() > -0.3 {
        for (e, _) in w.emplacements.iter().zip(h.guns).filter(|(e, n)| e.x > 0.0 && *n < FEW && near(e.x, 0.0)) {
            let at = e.pos(&w.map) + Vec2::Y * 92.0;
            let red = Vec4::new(3.4, 0.7, 0.3, 0.9);
            for k in [-1.0f32, 0.0, 1.0] {
                glow.rect(at + Vec2::new(k * 6.0 - 1.6, -6.0), at + Vec2::new(k * 6.0 + 1.6, 6.0), red, red);
            }
        }
    }
}

/// A word that rises and fades.
#[derive(Component)]
pub(super) struct Word {
    left: f32,
}

pub(super) fn words(
    mut commands: Commands,
    sim: Res<Sim>,
    time: Res<Time>,
    mut events: MessageReader<SimEvent>,
    mut words: Query<(Entity, &mut Word, &mut Transform, &mut TextColor)>,
    mut had: Local<Vec<(u32, Load)>>,
) {
    for (entity, mut word, mut at, mut tint) in &mut words {
        word.left -= time.delta_secs();
        at.translation.y += 26.0 * time.delta_secs();
        tint.0 = tint.0.with_alpha((word.left / 0.6).clamp(0.0, 1.0));
        if word.left <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
    let h = sim.0.horde.as_deref().unwrap();
    for SimEvent(event) in events.read() {
        let Event::Farm(News { what, id, pos, .. }) = *event else { continue };
        let holds = h.farmer(id as PlayerId).and_then(|f| f.load);
        let gave = had.iter().find(|l| l.0 == id).map(|l| l.1);
        let at = |k: Station| (pos.x - k.x()).abs() < 20.0;
        let (word, color) = match what {
            What::PowerOn => ("POWER ON".into(), GOOD),
            What::PowerOff => ("POWER OFF".into(), RUST),
            What::Jam => ("JAMMED".into(), RUST),
            What::Supplies => ("SUPPLIES".into(), GOOD),
            What::Done => match (gave, holds) {
                // Belts come off the shelf all the time.
                (None, Some(Load::Belts)) => continue,
                (None, Some(l)) => (l.name().into(), GOLD),
                (Some(Load::Belts), _) => ("BELT LOADED".into(), GOOD),
                (Some(Load::Fuel), _) => ("FUEL IN".into(), GOOD),
                (Some(Load::Medkit), _) => ("HEALED".into(), GOOD),
                (Some(Load::Boards), _) => ("REPAIRED".into(), GOOD),
                (Some(Load::Gears), _) => ("SENTRY IMPROVED".into(), GOOD),
                (Some(Load::Sentry), _) => ("SENTRY READY".into(), GOOD),
                _ if at(Station::Radio) && h.jobs.drop_in > 0.0 && h.jobs.crew(Station::Radio).pick == 1 => ("SUPPLIES CALLED".into(), GOOD),
                _ if at(Station::Radio) => match h.jobs.news {
                    Some(n) => (format!("{} FROM THE {}", n.count, if n.side < 0.0 { "LEFT" } else { "RIGHT" }), GOLD),
                    None => continue,
                },
                _ if at(Station::Medic) => ("HEALED".into(), GOOD),
                _ => ("FREE AGAIN".into(), GOOD),
            },
            _ => continue,
        };
        let from = pos + Vec2::Y * 78.0;
        commands.spawn((Farm, Word { left: WORD_SECONDS }, Text2d::new(word), ui_font(24.0), TextColor(color.mix(&Color::WHITE, 0.35)), bevy::sprite::Text2dShadow { offset: Vec2::new(0.0, -1.5), color: Color::BLACK.with_alpha(0.8) }, Transform::from_translation(from.extend(z::FOREGROUND + 2.0))));
    }
    had.clear();
    had.extend(h.farmers.iter().filter_map(|f| Some((f.id as u32, f.load?))));
}
