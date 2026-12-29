//! Calls: a soldier points at a place or says one short thing, and only its own team gets to know.

use glam::Vec2;

use crate::{DT, PlayerId, Team, World, squads::{self, Job, Signal}};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum CallKind {
    Enemy,
    Go,
    Hold,
    Help,
    Thanks,
    Yes,
    No,
    Nice,
    /// A gun lies here.
    Gun,
    /// A mate is down here.
    Down,
    /// Many of the enemy come here.
    Crowd,
    /// This one needs belts for the gun, or a medic. The engine needs fuel.
    Ammo,
    Medic,
    Fuel,
    /// Something is broken here.
    Repair,
}

impl CallKind {
    pub const ALL: [CallKind; 15] = [
        CallKind::Enemy, CallKind::Go, CallKind::Hold, CallKind::Help, CallKind::Thanks, CallKind::Yes, CallKind::No, CallKind::Nice, CallKind::Gun, CallKind::Down,
        CallKind::Crowd, CallKind::Ammo, CallKind::Medic, CallKind::Fuel, CallKind::Repair,
    ];

    /// Said by a soldier. It stays over that soldier and not at a place.
    pub fn talk(self) -> bool {
        matches!(self, CallKind::Help | CallKind::Thanks | CallKind::Yes | CallKind::No | CallKind::Nice | CallKind::Ammo | CallKind::Medic | CallKind::Fuel)
    }

    /// Seconds it stays up.
    pub fn life(self) -> f32 {
        match self {
            CallKind::Help | CallKind::Ammo | CallKind::Medic | CallKind::Fuel | CallKind::Repair => 8.0,
            CallKind::Crowd => 12.0,
            _ if self.talk() => 3.0,
            _ => 6.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Call {
    pub from: PlayerId,
    pub kind: CallKind,
    pub at: Vec2,
    pub age: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Calls {
    /// Oldest first.
    pub live: Vec<Call>,
    /// Seconds the bots of each team stay silent, by `Team::index`.
    quiet: [f32; 2],
}

const PER_PLAYER: usize = 2;
/// Seconds between two calls of one player.
pub const PAUSE: f32 = 0.8;
const BOTS_QUIET: f32 = 14.0;
/// A call at an enemy means the one within this of the point.
const NEAR_POINT: f32 = 140.0;
const HELP_REACH: f32 = 1400.0;

/// The live calls that the team of `id` made.
pub fn heard(world: &World, id: PlayerId) -> impl Iterator<Item = &Call> {
    let team = world.soldier(id).map(|s| s.team);
    world.calls.live.iter().filter(move |c| team.is_some() && world.soldier(c.from).map(|s| s.team) == team)
}

pub fn make(world: &mut World, id: PlayerId, kind: CallKind, at: Vec2) {
    let Some((pos, team)) = world.soldier(id).map(|s| (s.pos, s.team)) else { return };
    if !at.is_finite() || world.calls.live.iter().any(|c| c.from == id && c.age < PAUSE) {
        return;
    }
    let at = if kind.talk() { pos } else { Vec2::new(at.x.clamp(0.0, world.map.width), at.y.clamp(-2000.0, 6000.0)) };
    let at = if kind == CallKind::Crowd { Vec2::new(at.x, world.map.ground_height(at.x)) } else { at };
    let live = &mut world.calls.live;
    // The same thing said again takes the place of the first one.
    live.retain(|c| c.from != id || c.kind != kind);
    while live.iter().filter(|c| c.from == id).count() >= PER_PLAYER {
        let oldest = live.iter().position(|c| c.from == id).unwrap();
        live.remove(oldest);
    }
    live.push(Call { from: id, kind, at, age: 0.0 });
    match kind {
        CallKind::Enemy => {
            let enemy = world.soldiers.iter().filter(|e| e.alive && e.team != team && e.pos.distance(at) < NEAR_POINT).min_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)));
            if let Some((enemy, at)) = enemy.map(|e| (e.id, e.pos)) {
                squads::spotted(world, team, enemy, at);
            }
        }
        // The nearest bot gives a thumb up.
        CallKind::Thanks | CallKind::Help => {
            let near = world.soldiers.iter_mut().filter(|s| s.is_bot && s.alive && s.team == team && s.id != id && s.pos.distance(pos) < 700.0);
            if let Some(bot) = near.min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos))) {
                (bot.signal, bot.signal_left) = (Signal::Yes, 1.6);
            }
        }
        _ => {}
    }
}

/// Sends the nearest free bot to a mate who calls for help.
pub(crate) fn answer(world: &World, id: PlayerId, team: Team, job: &mut Job) {
    if job.help.is_some() || job.man.is_some() {
        return;
    }
    let Some(me) = world.soldier(id) else { return };
    for call in world.calls.live.iter().filter(|c| c.kind == CallKind::Help && c.from != id) {
        let Some(caller) = world.soldier(call.from).filter(|s| s.team == team) else { continue };
        let far = me.pos.distance(caller.pos);
        let nearest = !world.soldiers.iter().any(|s| s.is_bot && s.alive && s.team == team && s.id != id && s.id != caller.id && s.pos.distance(caller.pos) < far);
        if nearest && far > 90.0 && far < HELP_REACH {
            *job = Job { to: caller.pos, run: true, wary: true, low: false, ..job.clone() };
        }
    }
}

pub(crate) fn step(world: &mut World) {
    let calls = &mut world.calls;
    for c in &mut calls.live {
        c.age += DT;
    }
    // A new round has another map.
    let over = world.round_over_in > 0.0;
    calls.live.retain(|c| c.age < c.kind.life() && (c.kind.talk() || !over));
    for q in &mut calls.quiet {
        *q = (*q - DT).max(0.0);
    }
    if over || world.freeze_left > 0.0 || !world.tick.is_multiple_of(30) {
        return;
    }
    for team in [Team::Red, Team::Blue] {
        if world.calls.quiet[team.index()] > 0.0 {
            continue;
        }
        if let Some((id, kind, at)) = shout(world, team) {
            make(world, id, kind, at);
            world.calls.quiet[team.index()] = BOTS_QUIET;
        }
    }
}

/// What a bot near a player has to say now: a new enemy, or that it needs a medic.
fn shout(world: &World, team: Team) -> Option<(PlayerId, CallKind, Vec2)> {
    let players = || world.soldiers.iter().filter(|s| !s.is_bot && s.alive && s.team == team);
    let near = |at: Vec2, reach: f32| players().any(|p| p.pos.distance(at) < reach);
    let hurt = world.soldiers.iter().find(|s| s.is_bot && !s.alive && !s.new_joiner && s.team == team && s.respawn_in > 3.0 && near(s.pos, 800.0));
    if let Some(s) = hurt {
        return Some((s.id, CallKind::Help, s.pos));
    }
    world.squads.iter().filter(|q| q.team == team).find_map(|q| {
        let at = squads::sees_now(q).find(|&at| near(at, 1300.0))?;
        let bot = q.members.iter().filter_map(|&id| world.soldier(id)).filter(|s| s.is_bot && s.alive).min_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)))?;
        Some((bot.id, CallKind::Enemy, at))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net;

    #[test]
    fn a_call_reaches_the_team_and_never_the_enemy() {
        let mut world = World::new(7);
        let me = world.add_player("me", false);
        let foe = world.add_player("foe", false);
        let mate = world.add_player("mate", false);
        assert_eq!(world.soldier(me).unwrap().team, world.soldier(mate).unwrap().team);
        assert_ne!(world.soldier(me).unwrap().team, world.soldier(foe).unwrap().team);
        make(&mut world, me, CallKind::Enemy, Vec2::new(1200.0, 80.0));
        make(&mut world, me, CallKind::Go, Vec2::new(1300.0, 80.0));
        let got = |world: &World, id: PlayerId| {
            let bytes = net::encode_server(&net::ServerMsg::Snapshot(net::make_snapshot(world, id, 0, 0)));
            let Ok(net::ServerMsg::Snapshot(snap)) = net::decode_server(&bytes) else { panic!("decodes") };
            snap.calls
        };
        assert_eq!(got(&world, mate), vec![Call { from: me, kind: CallKind::Enemy, at: Vec2::new(1200.0, 80.0), age: 0.0 }], "the second one came too fast");
        assert!(got(&world, foe).is_empty());
        assert_eq!((heard(&world, mate).count(), heard(&world, foe).count()), (1, 0));
    }
}
