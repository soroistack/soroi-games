//! What the bots of a team think of above their squads: who goes to a player on his own. `lead` picks the men, `jobs`
//! changes what their squad told them to do, and `feel` makes each one a little different and none of them perfect.

use glam::Vec2;

use crate::{DT, PlayerId, Soldier, Team, World};

mod feel;
mod jobs;
mod lead;

pub(crate) use feel::{human, temper};
pub(crate) use jobs::{shape, stay_with};

const STEP: u64 = 12;
/// Kills a gun makes in about half a minute until the other team takes it seriously.
const HOT: f32 = 2.0;
/// Heat falls by half in this many seconds.
const COOL: f32 = 28.0;

/// A fixed gun with somebody at it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Nest {
    pub team: Team,
    pub pos: Vec2,
    /// How many it killed lately.
    pub heat: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Wits {
    /// `World::round_left` of the last tick, to find a new round.
    clock: f32,
    pub(crate) nests: Vec<Nest>,
    heat: Vec<(u8, f32)>,
    kills: Vec<(PlayerId, u32)>,
    /// Seconds each player has had no mate near.
    alone: Vec<(PlayerId, f32)>,
}

/// What a bot remembers of all this. A part of its `Brain`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Mood {
    /// The player it stays with, for how long, and whether it got there.
    pub escort: Option<PlayerId>,
    pub escort_for: f32,
    pub met: bool,
    /// Where it was sent last, and how long it still makes up its mind.
    to: Vec2,
    wait: f32,
    health: f32,
    /// Seconds left of a jump aside after a hit, and which way.
    jolt: f32,
    jolt_dir: i8,
    fidget: f32,
    /// How far off the next rocket goes.
    sway: f32,
}

impl Wits {
    /// Kills made at a gun heat it up.
    fn count(&mut self, world: &World) {
        for s in &world.soldiers {
            let before = match self.kills.iter().position(|k| k.0 == s.id) {
                Some(at) => std::mem::replace(&mut self.kills[at].1, s.kills),
                None => {
                    self.kills.push((s.id, s.kills));
                    s.kills
                }
            };
            let more = s.kills.saturating_sub(before) as f32;
            if more > 0.0
                && let Some(key) = s.mount.as_ref().map(|m| m.at)
            {
                match self.heat.iter().position(|h| h.0 == key) {
                    Some(at) => self.heat[at].1 += more,
                    None => self.heat.push((key, more)),
                }
            }
        }
    }

    fn look(&mut self, world: &World) {
        let cool = 0.5f32.powf(STEP as f32 * DT / COOL);
        for h in &mut self.heat {
            h.1 *= cool;
        }
        self.nests.clear();
        for s in world.soldiers.iter().filter(|s| s.alive) {
            let Some(at) = s.mount.as_ref().map(|m| m.at) else { continue };
            let heat = self.heat.iter().find(|h| h.0 == at).map_or(0.0, |h| h.1);
            self.nests.push(Nest { team: s.team, pos: s.pos, heat });
        }
    }
}

/// Called every tick before the squads plan.
pub(crate) fn update(world: &mut World) {
    if world.scripted() {
        return;
    }
    let mut w = std::mem::take(&mut world.wits);
    if world.round_left > w.clock + 1.0 {
        w = Wits::default();
        for b in world.bot_brains.values_mut() {
            b.mood = Mood::default();
        }
    }
    w.clock = world.round_left;
    w.count(world);
    if world.tick.is_multiple_of(STEP) {
        w.look(world);
        lead::lonely(world, &mut w);
    }
    world.wits = w;
}

/// The nearest enemy that a bot of the team sees now.
fn foe(world: &World, team: Team, at: Vec2, range: f32) -> Option<&Soldier> {
    let seen = |id: PlayerId| world.soldiers.iter().any(|m| m.is_bot && m.team == team && world.bot_brains.get(&m.id).is_some_and(|b| b.target == Some(id)));
    let near = world.soldiers.iter().filter(|e| e.alive && e.team != team && e.pos.distance(at) < range && seen(e.id));
    near.min_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{WeaponKind, WeaponState};

    fn stand(world: &mut World, id: PlayerId, team: Team, x: f32) {
        let pos = Vec2::new(x, world.map.ground_height(x));
        let s = world.soldier_mut(id).unwrap();
        (s.pos, s.team, s.alive, s.new_joiner, s.grounded, s.health) = (pos, team, true, false, true, crate::MAX_HEALTH);
        s.weapon = WeaponState::new(WeaponKind::Rifle);
        s.using_secondary = false;
    }

    #[test]
    fn a_player_on_his_own_gets_two_mates() {
        let mut world = World::new(7);
        let me = world.add_player("me", false);
        let bots: Vec<PlayerId> = (0..4).map(|k| world.add_player(&format!("bot{k}"), true)).collect();
        let mid = world.map.width * 0.5;
        stand(&mut world, me, Team::Red, mid);
        for (k, &id) in bots.iter().enumerate() {
            stand(&mut world, id, Team::Red, mid - 1200.0 - 60.0 * k as f32);
        }
        for _ in 0..60 * 4 {
            update(&mut world);
            world.tick += 1;
        }
        let with = world.bot_brains.values().filter(|b| b.mood.escort == Some(me)).count();
        assert_eq!(with, 2);
    }
}
