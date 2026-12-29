//! Picks who does what for the whole team, a few times a second.

use super::{STEP, Wits};
use crate::squads::{self, Signal};
use crate::{DT, PlayerId, Soldier, World};

/// A mate this near is company.
const COMPANY: f32 = 650.0;
/// A player is alone after this long without any.
const LONELY: f32 = 2.5;
/// Bots farther away than this do not come.
const COME: f32 = 2200.0;
/// A player this close to the base needs nobody.
const HOME: f32 = 700.0;
const ESCORTS: usize = 2;
/// They stay at least this long.
const STAY: f32 = 14.0;

fn free(world: &World, s: &Soldier) -> bool {
    let busy = world.bot_brains.get(&s.id).is_some_and(|b| b.job.help.is_some() || b.mood.escort.is_some());
    s.is_bot && s.alive && s.mount.is_none() && !busy
}

/// The player who leads its squad told it what to do.
fn ordered(world: &World, id: PlayerId) -> bool {
    squads::squad_of(world, id).is_some_and(|q| q.order.is_some())
}

/// Two bots go to a player who has no mate near, stay with them and wave when they arrive.
pub(super) fn lonely(world: &mut World, w: &mut Wits) {
    let step = STEP as f32 * DT;
    let people: Vec<PlayerId> = world.soldiers.iter().filter(|s| !s.is_bot).map(|s| s.id).collect();
    w.alone.retain(|a| people.contains(&a.0));
    for b in world.bot_brains.values_mut() {
        b.mood.escort_for += step;
        if b.mood.escort.is_some_and(|id| !people.contains(&id)) {
            b.mood.escort = None;
        }
    }
    let (left, right) = (world.map.bases[0].1.x + HOME, world.map.bases[1].0.x - HOME);
    for id in people {
        let Some(h) = world.soldier(id) else { continue };
        let (team, at, alive) = (h.team, h.pos, h.alive);
        let with: Vec<PlayerId> = world.bot_brains.iter().filter(|(_, b)| b.mood.escort == Some(id)).map(|(k, _)| *k).collect();
        let near = world.soldiers.iter().filter(|s| s.alive && s.team == team && s.id != id && !with.contains(&s.id) && s.pos.distance(at) < COMPANY).count();
        for g in &with {
            let gone = world.soldier(*g).is_none_or(|s| s.team != team || s.pos.distance(at) > COME * 1.3);
            if let Some(b) = world.bot_brains.get_mut(g)
                && (gone || (b.mood.escort_for > STAY && near >= 2))
            {
                b.mood.escort = None;
            }
        }
        let k = w.alone.iter().position(|a| a.0 == id).unwrap_or_else(|| {
            w.alone.push((id, 0.0));
            w.alone.len() - 1
        });
        w.alone[k].1 = if alive && near == 0 && with.is_empty() { w.alone[k].1 + step } else { 0.0 };
        if w.alone[k].1 < LONELY || at.x < left || at.x > right {
            continue;
        }
        let team_bots = world.soldiers.iter().filter(|s| s.is_bot && s.alive && s.team == team).count();
        let mut mates: Vec<(f32, PlayerId)> = world.soldiers.iter().filter(|s| s.team == team && free(world, s) && !ordered(world, s.id)).map(|s| (s.pos.distance(at), s.id)).filter(|m| m.0 < COME).collect();
        mates.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, mate) in mates.into_iter().take(ESCORTS.min(team_bots.div_ceil(2))) {
            let mood = &mut world.bot_brains.entry(mate).or_default().mood;
            (mood.escort, mood.escort_for, mood.met) = (Some(id), 0.0, false);
        }
    }
    let World { soldiers, bot_brains, .. } = world;
    let players: Vec<(PlayerId, glam::Vec2)> = soldiers.iter().filter(|s| !s.is_bot && s.alive).map(|s| (s.id, s.pos)).collect();
    for s in soldiers.iter_mut().filter(|s| s.is_bot && s.alive) {
        let Some(b) = bot_brains.get_mut(&s.id).filter(|b| !b.mood.met) else { continue };
        let here = b.mood.escort.is_some_and(|id| players.iter().any(|p| p.0 == id && p.1.distance(s.pos) < 200.0));
        if here {
            b.mood.met = true;
            (s.signal, s.signal_left) = (Signal::Yes, 1.6);
        }
    }
}
