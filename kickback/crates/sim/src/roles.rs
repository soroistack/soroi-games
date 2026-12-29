//! The trades of the bots in a match: officer, machine gunner, sniper, medic and engineer. Each one helps the others, shows
//! what it is about to do before it does it, and has one weak side.

use glam::Vec2;

use crate::bots::Brain;
use crate::map::Map;
use crate::{DT, Event, Input, MAX_HEALTH, PlayerId, Soldier, Team, WeaponKind, WeaponState, World};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Role {
    #[default]
    Rifleman,
    /// Near him the others aim better, and his whistle sends them forward. Without him they lose their nerve.
    Officer,
    /// Long bursts, but only from one place, to one side and after a moment to set the gun up.
    Gunner,
    /// One bullet from far off. His scope glints before it.
    Sniper,
    /// Heals and brings back the others. He runs to the fallen even in the open.
    Medic,
    /// Digs, lays sandbags and puts up wire in front of the trench. See `sappers`.
    Engineer,
}

impl Role {
    pub const ALL: [Role; 6] = [Role::Rifleman, Role::Officer, Role::Gunner, Role::Sniper, Role::Medic, Role::Engineer];

    pub fn name(self) -> &'static str {
        match self {
            Role::Rifleman => "Rifleman",
            Role::Officer => "Officer",
            Role::Gunner => "Machine gunner",
            Role::Sniper => "Sniper",
            Role::Medic => "Medic",
            Role::Engineer => "Engineer",
        }
    }

    /// How to beat him, in one short line.
    pub fn answer(self) -> &'static str {
        match self {
            Role::Rifleman => "",
            Role::Officer => "SHOOT HIM FIRST: THE OTHERS LOSE THEIR NERVE",
            Role::Gunner => "GO ROUND HIM: HE CAN NOT TURN THE GUN FAST",
            Role::Sniper => "GET INTO COVER WHEN HIS SCOPE GLINTS",
            Role::Medic => "STOP HIM, OR THE OTHERS GET UP AGAIN",
            Role::Engineer => "STOP HIM: HE BUILDS THE COVER FOR THEIR NEXT ATTACK",
        }
    }
}

/// What one of them just did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    /// The officer sends the others forward.
    Whistle,
    /// The officer fell, and the others near him are shaken.
    Shaken,
    /// The sniper raised his rifle.
    Glint,
    /// The medic has put a bandage on somebody.
    Bandaged,
}

impl Act {
    pub const ALL: [Act; 4] = [Act::Whistle, Act::Shaken, Act::Glint, Act::Bandaged];
}

#[derive(Clone, Debug, Default)]
pub struct Book {
    /// Who was called out to a team, and for how long nobody calls it again.
    calls: Vec<(Team, PlayerId, f32)>,
    /// Seconds each team keeps quiet after a call.
    hush: [f32; 2],
}

/// What a bot remembers for its trade.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Trade {
    shots: u8,
    clock: f32,
    /// Seconds until the next whistle.
    wait: f32,
    /// Seconds left of the push after a whistle.
    rally: f32,
    /// The whistle blew this tick.
    done: bool,
}

/// The officer steadies the others up to here.
const LED: f32 = 520.0;
const RALLY: f32 = 800.0;
const RALLY_SECONDS: f32 = 6.0;
const WHISTLE_SECONDS: f32 = 1.1;
const WHISTLE_EVERY: f32 = 17.0;
const SETUP_SECONDS: f32 = 0.9;
/// The gun on its legs follows a target at this many radians a second.
const SWING: f32 = 1.0;
/// The glint is there for this long before the shot.
pub const GLINT_SECONDS: f32 = 1.4;
const HEAL: f32 = 16.0;
const CALL_AGAIN: f32 = 16.0;

/// The trade of a bot for this life: the bots of a team go round the list, a step on in every round.
pub(crate) fn cast(world: &World, i: usize) -> Role {
    const MIX: [Role; 8] = [Role::Officer, Role::Gunner, Role::Medic, Role::Rifleman, Role::Engineer, Role::Sniper, Role::Rifleman, Role::Rifleman];
    let me = &world.soldiers[i];
    let place = world.soldiers.iter().filter(|s| s.is_bot && s.team == me.team && s.id < me.id).count();
    let round = (world.score[0] + world.score[1]) as usize;
    MIX[(place + round + crate::trench::lot(world, me.team) * 2) % MIX.len()]
}

/// Puts the gun of the trade in his hands.
pub(crate) fn arm(s: &mut Soldier, role: Role) {
    s.role = role;
    s.cue = 0.0;
    let gun = match role {
        Role::Officer | Role::Medic => WeaponKind::Smg,
        Role::Gunner => WeaponKind::Lmg,
        Role::Sniper => WeaponKind::Sniper,
        // The heavy guns belong to those who show it.
        _ if matches!(s.weapon.kind, WeaponKind::Lmg | WeaponKind::Sniper | WeaponKind::Smg) => WeaponKind::Rifle,
        _ => return,
    };
    if s.weapon.kind != gun {
        s.weapon = WeaponState::fitted(gun, &s.fits);
        s.using_secondary = false;
    }
}

/// Bends the input of a bot on foot to its trade. Returns how far it is with what it shows, 0..1. See `Soldier::cue`.
pub(crate) fn act(soldiers: &[Soldier], map: &Map, i: usize, b: &mut Brain, input: &mut Input) -> f32 {
    let me = &soldiers[i];
    b.trade.wait = (b.trade.wait - DT).max(0.0);
    b.trade.rally = (b.trade.rally - DT).max(0.0);
    let target = b.target.and_then(|t| soldiers.iter().find(|s| s.id == t && s.alive));
    let gap = target.map(|t| t.pos.distance(me.pos));
    let mates = || soldiers.iter().filter(|m| m.id != me.id && m.alive && m.team == me.team);
    if b.trade.rally > 0.0 || mates().any(|m| m.role == Role::Officer && m.pos.distance(me.pos) < LED) {
        b.aim_error *= (-1.6 * DT).exp();
    }
    if me.mount.is_some() || me.climb.is_some() || me.stagger > 0.0 || me.on_ladder || me.on_stairs {
        return 0.0;
    }
    let free = me.grounded && b.job.help.is_none();
    if b.trade.rally > 0.0 && free && input.move_x != 0 && gap.is_none_or(|d| d > 260.0) && !matches!(me.role, Role::Gunner | Role::Sniper) {
        (input.sprint, input.crouch, input.fire) = (true, false, false);
    }
    match me.role {
        Role::Rifleman => 0.0,
        Role::Officer => {
            let busy = me.cue > 0.0 || (b.trade.wait == 0.0 && b.job.whistle);
            if !busy || !free || me.pinned >= 1.0 {
                return 0.0;
            }
            (input.move_x, input.fire, input.sprint, input.jump, input.crouch) = (0, false, false, false, false);
            let cue = me.cue + DT / WHISTLE_SECONDS;
            if cue < 1.0 {
                return cue;
            }
            (b.trade.wait, b.trade.done) = (WHISTLE_EVERY, true);
            0.0
        }
        Role::Gunner if me.held().kind == WeaponKind::Lmg => {
            let works = gap.map_or(b.job.suppress.is_some() && b.in_place > 0.0, |d| d > 190.0);
            if !works || !free || me.held().reload_left > 0.0 {
                // Too much to carry for a run, but for the long way from the base.
                input.sprint &= (b.job.to.x - me.pos.x).abs() > 900.0;
                return (me.cue - 3.0 * DT).max(0.0);
            }
            (input.move_x, input.sprint, input.jump) = (0, false, false);
            input.crouch |= !me.prone && !b.job.low;
            let shoulder = me.shoulder();
            let (now, want) = (me.prev_input.aim - shoulder, input.aim - shoulder);
            if now.x * want.x < 0.0 {
                // Behind him: he has to pick the gun up and set it down again.
                input.fire = false;
                return 0.0;
            }
            if me.cue > 0.0 {
                let (from, to) = (now.to_angle(), want.to_angle());
                let turn = (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                input.aim = shoulder + Vec2::from_angle(from + turn.clamp(-SWING * DT, SWING * DT)) * want.length().max(60.0);
                input.fire &= turn.abs() < 0.2;
            }
            if me.cue < 1.0 {
                input.fire = false;
            } else {
                b.pause = b.pause.min(0.12);
            }
            (me.cue + DT / SETUP_SECONDS).min(1.0)
        }
        Role::Sniper if me.held().kind == WeaponKind::Sniper => {
            if b.trade.clock > 0.0 {
                // Off to another place after two shots.
                b.trade.clock -= DT;
                (input.fire, input.sprint) = (false, input.move_x != 0);
                return 0.0;
            }
            if gap.is_none_or(|d| d < 300.0) || !free {
                return (me.cue - 2.0 * DT).max(0.0);
            }
            let w = me.held();
            (input.move_x, input.sprint, input.jump, input.fire, input.crouch, input.aim_down) = (0, false, false, false, input.crouch || !(me.prone || b.job.low), true);
            if w.reload_left > 0.0 || w.ammo == 0 || w.cooldown > 0.0 || me.pinned >= 1.0 {
                return (me.cue - 2.0 * DT).max(0.0);
            }
            let cue = me.cue + DT / GLINT_SECONDS;
            if cue < 1.0 || b.aim_error.abs() > 0.02 {
                return cue.min(1.0);
            }
            input.fire = true;
            b.trade.shots += 1;
            if b.trade.shots >= 2 {
                (b.trade.shots, b.trade.clock) = (0, 3.0);
            }
            0.0
        }
        Role::Medic => {
            // Everywhere at a run.
            input.sprint |= input.move_x != 0 && target.is_none();
            let enough = if me.cue > 0.0 { 1.0 } else { 0.75 };
            let hurt = mates().filter(|m| m.health < MAX_HEALTH * enough && m.pos.distance(me.pos) < 380.0 && (m.pos.y - me.pos.y).abs() < 40.0);
            let Some(p) = hurt.min_by(|a, c| a.pos.distance(me.pos).total_cmp(&c.pos.distance(me.pos))).filter(|_| free && gap.is_none_or(|d| d > 420.0)) else { return 0.0 };
            let to = p.pos.x - me.pos.x;
            if to.abs() > 40.0 {
                crate::bots::travel(me, map, b, p.pos, input);
                (input.sprint, input.fire, input.crouch) = (true, false, false);
                return 0.0;
            }
            (input.move_x, input.fire, input.sprint, input.jump, input.crouch) = (0, false, false, false, true);
            input.aim = p.pos + Vec2::Y * 24.0;
            (me.cue + DT / 0.6).min(1.0)
        }
        _ => 0.0,
    }
}

/// What the trades do to the others, once everybody has moved and fired.
pub(crate) fn step(world: &mut World) {
    fallen(world);
    for i in 0..world.soldiers.len() {
        let s = &world.soldiers[i];
        if !s.alive || s.role == Role::Rifleman {
            continue;
        }
        let (id, role, team, pos, cue) = (s.id, s.role, s.team, s.pos, s.cue);
        let done = world.bot_brains.get_mut(&id).is_some_and(|b| std::mem::take(&mut b.trade.done));
        match role {
            Role::Officer if done => {
                world.events.push(Event::Cue { id, what: Act::Whistle });
                for m in world.soldiers.iter().filter(|m| m.is_bot && m.alive && m.team == team && m.pos.distance(pos) < RALLY) {
                    world.bot_brains.entry(m.id).or_default().trade.rally = RALLY_SECONDS;
                }
            }
            Role::Sniper if cue > 0.0 && cue <= DT / GLINT_SECONDS + 1e-4 => world.events.push(Event::Cue { id, what: Act::Glint }),
            Role::Medic if cue >= 1.0 => heal(world, id, team, pos),
            _ => {}
        }
    }
    call(world);
}

fn heal(world: &mut World, id: PlayerId, team: Team, pos: Vec2) {
    let near = world.soldiers.iter_mut().filter(|m| m.alive && m.id != id && m.team == team && m.health < MAX_HEALTH && m.pos.distance(pos) < 70.0);
    let Some(m) = near.min_by(|a, b| a.health.total_cmp(&b.health)) else { return };
    let gain = (HEAL * DT).min(MAX_HEALTH - m.health);
    m.health += gain;
    m.bleed = 0.0;
    let whole = m.health >= MAX_HEALTH;
    world.tally.of(id).healed += gain;
    if whole {
        world.events.push(Event::Cue { id, what: Act::Bandaged });
    }
}

/// The others near an officer are shaken when he falls.
fn fallen(world: &mut World) {
    let dead: Vec<PlayerId> = world.events.iter().filter_map(|e| if let Event::Killed { victim, .. } = e { Some(*victim) } else { None }).collect();
    for id in dead {
        let Some(s) = world.soldier(id) else { continue };
        let (role, team, pos) = (s.role, s.team, s.pos);
        if role == Role::Officer {
            for m in world.soldiers.iter_mut().filter(|m| m.is_bot && m.alive && m.team == team && m.pos.distance(pos) < RALLY) {
                m.pinned = 2.0;
                let b = world.bot_brains.entry(m.id).or_default();
                b.trade.rally = 0.0;
                b.aim_error += 0.12;
            }
            world.events.push(Event::Cue { id, what: Act::Shaken });
        }
    }
}

/// A bot that sees one of them tells its team, once in a while for each.
fn call(world: &mut World) {
    let World { soldiers, bot_brains, roles, events, .. } = world;
    roles.calls.retain_mut(|c| {
        c.2 -= DT;
        c.2 > 0.0
    });
    for h in &mut roles.hush {
        *h = (*h - DT).max(0.0);
    }
    for s in soldiers.iter().filter(|s| s.is_bot && s.alive) {
        let Some(foe) = bot_brains.get(&s.id).and_then(|b| b.target) else { continue };
        let special = soldiers.iter().any(|f| f.id == foe && f.alive && f.role != Role::Rifleman);
        if !special || roles.hush[s.team.index()] > 0.0 || roles.calls.iter().any(|c| c.0 == s.team && c.1 == foe) {
            continue;
        }
        roles.hush[s.team.index()] = 3.5;
        roles.calls.push((s.team, foe, CALL_AGAIN));
        events.push(Event::Spotted { by: s.id, foe });
    }
}
