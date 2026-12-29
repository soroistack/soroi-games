//! What makes a bot a person: each has a temper of his own, thinks before he runs, jumps when he is hit, and misses.

use glam::Vec2;

use crate::bots::Brain;
use crate::{DT, Input, Map, PlayerId, Soldier, WeaponKind};

/// A sudden loss of this much health makes a man jump.
const SHOCK: f32 = 22.0;
/// A new place farther than this from the old one is a decision.
const DECISION: f32 = 220.0;
/// Loads again with less than this in the magazine when it is quiet, now and then.
const NERVOUS: f32 = 0.7;

/// How one man differs from the next. The same all round, another one on the next map.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Temper {
    /// 0..1, how long he thinks.
    pub doubt: f32,
    /// 0..1, how little he minds being shot at.
    pub bold: f32,
    /// How slowly he reacts and how loosely he aims. 1 is the old bot.
    pub slow: f32,
    pub loose: f32,
}

pub(crate) fn temper(id: PlayerId, seed: u64) -> Temper {
    let mut r = fastrand::Rng::with_seed(seed ^ (id as u64 * 7919));
    let (doubt, bold) = (r.f32(), r.f32());
    Temper { doubt, bold, slow: 0.88 + r.f32() * 0.4, loose: 0.85 + r.f32() * 0.45 }
}

/// The last word on what a bot on foot does this tick. `calm` is false while something bigger drives it: a falling
/// house.
pub(crate) fn human(me: &Soldier, map: &Map, tick: u64, b: &mut Brain, input: &mut Input, calm: bool) {
    let mut rng = fastrand::Rng::with_seed(map.seed ^ (tick << 12) ^ me.id as u64);
    let t = temper(me.id, map.seed);
    let hit = b.mood.health - me.health > SHOCK;
    b.mood.health = me.health;
    let moved = (b.job.to.x - b.mood.to.x).abs() > DECISION;
    b.mood.to = b.job.to;
    let on_feet = me.grounded && !me.on_stairs && !me.on_ladder && !me.prone && me.climb.is_none() && me.mount.is_none();
    if !calm || !on_feet {
        (b.mood.wait, b.mood.jolt) = (0.0, 0.0);
        return;
    }

    rockets(me, &t, &mut rng, b, input);

    // Hit: half of them jump aside, the others shoot back at once.
    if hit && b.mood.jolt <= 0.0 && rng.f32() > 0.3 + t.bold * 0.4 {
        b.mood.jolt = 0.3 + rng.f32() * 0.35;
        b.mood.jolt_dir = if rng.f32() < 0.65 { -me.facing as i8 } else { me.facing as i8 };
    }
    if b.mood.jolt > 0.0 {
        b.mood.jolt -= DT;
        (input.move_x, input.sprint, input.crouch) = (b.mood.jolt_dir, true, false);
        input.fire &= t.bold > 0.5;
        return;
    }

    // Sent somewhere else with the enemy about: a look first. Some look long.
    if moved && b.job.watch.is_some() && b.job.help.is_none() {
        let long = if rng.f32() < 0.12 { 2.0 } else { 1.0 };
        b.mood.wait = t.doubt * (0.15 + rng.f32() * 0.75) * long;
    }
    if b.mood.wait > 0.0 {
        b.mood.wait -= DT;
        (input.move_x, input.sprint, input.jump) = (0, false, false);
        input.crouch |= b.job.low;
        b.stuck_for = 0.0;
        return;
    }

    b.mood.fidget -= DT;
    let gun = me.held();
    if b.mood.fidget <= 0.0 && b.target.is_none() && !input.fire {
        b.mood.fidget = 9.0 + rng.f32() * 22.0;
        input.reload |= gun.spare > 0 && gun.reload_left <= 0.0 && (gun.ammo as f32) < gun.stats().mag as f32 * NERVOUS;
    }
}

/// Nobody aims a rocket perfectly, and nobody keeps the tube in hand when a man with a rifle comes.
fn rockets(me: &Soldier, t: &Temper, rng: &mut fastrand::Rng, b: &mut Brain, input: &mut Input) {
    if !me.using_secondary || me.secondary.kind != WeaponKind::Rocket {
        return;
    }
    if me.law_aim <= 0.0 {
        b.mood.sway = (rng.f32() - 0.5) * 0.09 * t.loose;
    }
    if input.fire {
        let arm = me.shoulder();
        input.aim = arm + Vec2::from_angle(b.mood.sway).rotate(input.aim - arm);
    } else if me.has_primary() && !input.reload && input.select == 0 {
        input.select = if me.prev_input.select == 1 { 0 } else { 1 };
    }
}
