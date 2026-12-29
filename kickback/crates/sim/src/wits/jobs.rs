//! Changes the job a squad gave a bot, so that it stays with a lonely player, uses trenches and walls,
//! gets out of the flood, and shoots while a mate cannot.

use glam::Vec2;

use super::feel::Temper;
use super::{HOT, foe, temper};
use crate::bots::Brain;
use crate::squads::{self, Job};
use crate::{GrenadeKind, MAX_HEALTH, PlayerId, Soldier, World};

/// Trenches, craters and banks this deep hide a crouched man.
const DEEP: f32 = 24.0;

const EYE: Vec2 = Vec2::new(0.0, 36.0);

/// Sends a bot to the player it looks after, away from the job it has in the trench.
pub(crate) fn stay_with(world: &World, id: PlayerId, job: &mut Job) {
    if job.help.is_none()
        && let (Some(s), Some(b)) = (world.soldier(id), world.bot_brains.get(&id))
    {
        escort(world, s, b, job);
    }
}

/// Called for each bot when its squad plans what a player told it to do.
pub(crate) fn shape(world: &World, id: PlayerId, k: usize, job: &mut Job) {
    if world.scripted() {
        return;
    }
    let Some(s) = world.soldier(id).filter(|s| s.alive) else { return };
    let Some(b) = world.bot_brains.get(&id) else { return };
    let t = temper(id, world.map.seed);
    if job.help.is_some() || keep_the_gun(world, s, job) {
        return;
    }
    if job.man.is_some() {
        return;
    }
    if duck(world, s, b, &t, k, job) {
        return;
    }
    into_the_trench(world, s, job);
    back_up(world, s, job);
}

fn floor(world: &World, x: f32) -> Vec2 {
    let x = x.clamp(60.0, world.map.width - 60.0);
    Vec2::new(x, world.map.ground_height(x))
}

/// Where the mates of a bot are headed, so that two do not want one place.
fn taken(world: &World, s: &Soldier) -> Vec<Vec2> {
    let mates = world.soldiers.iter().filter(|m| m.alive && m.team == s.team && m.id != s.id && m.pos.distance(s.pos) < 1500.0);
    mates.map(|m| world.bot_brains.get(&m.id).map_or(m.pos, |b| b.job.to)).collect()
}

/// The deepest ground near a man: a trench or a crater.
fn hollow(world: &World, s: &Soldier, reach: f32) -> Option<Vec2> {
    let map = &world.map;
    if (s.pos.y - map.ground_height(s.pos.x)).abs() > 40.0 {
        return None;
    }
    let near = |p: &Vec2| (p.x - s.pos.x).abs() < reach;
    let y = |x: f32| map.ground_height(x);
    let rim = |x: f32, side: f32| [45.0, 80.0, 120.0].into_iter().map(|d| y(x + side * d)).fold(f32::MIN, f32::max);
    let n = (reach / 20.0) as i32;
    let spots = (-n..=n).map(|i| s.pos.x + i as f32 * 20.0).filter(|&x| x > 150.0 && x < map.width - 150.0);
    let deep = spots.filter(|&x| rim(x, -1.0).min(rim(x, 1.0)) - y(x) > DEEP).map(|x| Vec2::new(x, y(x))).filter(near);
    deep.min_by(|a, b| (a.x - s.pos.x).abs().total_cmp(&(b.x - s.pos.x).abs()))
}

/// A man at a machine gun does not walk off while he has somebody to shoot at.
fn keep_the_gun(world: &World, s: &Soldier, job: &mut Job) -> bool {
    let Some(m) = &s.mount else { return false };
    let gun = &world.emplacements[m.at as usize];
    let Some(e) = foe(world, s.team, s.pos, 1600.0).filter(|e| e.pos.distance(s.pos) > 230.0) else { return false };
    (job.man, job.to, job.watch) = (Some(m.at), gun.pos(&world.map), Some(e.pos + Vec2::Y * 28.0));
    job.suppress = Some(e.pos + Vec2::Y * 34.0);
    true
}

/// Beside the player: one between him and home with a gun ready, one a little farther back who looks round. When the
/// player is hurt or pinned the first one goes in front, with smoke. When he falls they get him up.
fn escort(world: &World, s: &Soldier, b: &Brain, job: &mut Job) {
    let Some(h) = b.mood.escort.and_then(|id| world.soldier(id)) else { return };
    if !h.alive {
        let near = (h.pos.x - s.pos.x).abs() < 900.0 && (h.pos.y - s.pos.y).abs() < 90.0;
        let other = world.bot_brains.iter().any(|(id, o)| *id != s.id && o.job.help.is_some_and(|p| p.0 == h.id));
        if h.new_joiner || !near || other {
            return;
        }
        *job = Job { to: h.pos, run: true, help: Some((h.id, h.pos)), watch: job.watch, ..Job::default() };
        return;
    }
    let first = world.bot_brains.iter().filter(|(_, o)| o.mood.escort == Some(h.id)).map(|(id, _)| *id).min() == Some(s.id);
    let e = foe(world, s.team, h.pos, 1400.0);
    let way = e.map_or_else(|| squads::home_side(world, s.team), |e| (e.pos.x - h.pos.x).signum());
    let hurt = h.health < MAX_HEALTH * 0.4 || h.pinned >= 1.0;
    let x = h.pos.x + way * if !first { -150.0 } else if hurt { 70.0 } else { -75.0 };
    let old = b.job.to;
    let upstairs = h.pos.y - world.map.ground_height(h.pos.x) > 60.0;
    let (to, low) = if upstairs {
        (h.pos + Vec2::X * if first { 45.0 } else { -45.0 }, false)
    } else if (old.x - x).abs() < 130.0 && (e.is_none() || b.job.low) {
        (old, b.job.low)
    } else {
        let spot = e.and_then(|e| squads::shelter(world, s.pos, x - 130.0, x + 130.0, e.pos + Vec2::Y * 30.0, true, &taken(world, s)));
        spot.unwrap_or((floor(world, x), false))
    };
    let far = (to.x - s.pos.x).abs();
    *job = Job { to, low, run: far > 200.0, wary: far < 500.0, ..Job::default() };
    job.watch = match e {
        Some(e) => Some(e.pos + Vec2::Y * 28.0),
        None => (!first).then(|| s.pos + Vec2::new(-way * 600.0, 30.0)),
    };
    let Some(e) = e else { return };
    if first || hurt {
        job.suppress = Some(e.pos + Vec2::Y * 34.0);
    }
    let gap = (e.pos.x - h.pos.x).abs();
    let smoked = world.smokes.iter().any(|c| c.pos.distance(h.pos) < 380.0);
    if first && hurt && gap > 300.0 && !smoked && far < 500.0 && s.grenades[GrenadeKind::Smoke as usize] > 0 {
        job.toss = Some((GrenadeKind::Smoke, h.pos + Vec2::new(way * (gap * 0.4).min(260.0), 15.0)));
    }
}

/// A gun that kills a lot looks this way: out of its sight for a while, with smoke in front. The bold ones do not care.
fn duck(world: &World, s: &Soldier, b: &Brain, t: &Temper, k: usize, job: &mut Job) -> bool {
    let map = &world.map;
    let hot = world.wits.nests.iter().filter(|m| m.team != s.team && m.heat >= HOT && m.pos.distance(s.pos) < 1500.0 && map.line_of_sight(m.pos + Vec2::Y * 40.0, s.pos + EYE));
    let Some(m) = hot.max_by(|a, b| a.heat.total_cmp(&b.heat)) else { return false };
    // Not for ever, and not all at once.
    let waits = (world.tick / 60 + s.id as u64 * 5) % 15 < 9;
    if t.bold > 0.8 || !waits {
        return false;
    }
    let side = (m.pos.x - s.pos.x).signum();
    let gap = (m.pos.x - s.pos.x).abs();
    let old = b.job.to;
    let hidden = |p: Vec2| !map.line_of_sight(m.pos + Vec2::Y * 40.0, p + Vec2::Y * 24.0);
    let spot = if (old.x - s.pos.x).abs() < 320.0 && hidden(old) {
        Some((old, b.job.low))
    } else {
        squads::shelter(world, s.pos, s.pos.x - 280.0, s.pos.x + 280.0, m.pos + Vec2::Y * 40.0, false, &taken(world, s)).filter(|c| hidden(c.0))
    };
    let Some((to, low)) = spot else { return false };
    let toss = job.toss;
    *job = Job { to, low, run: (to.x - s.pos.x).abs() > 50.0, watch: Some(m.pos + Vec2::Y * 28.0), toss, ..Job::default() };
    let smoked = world.smokes.iter().any(|c| (c.pos.x - s.pos.x) * side > 0.0 && c.pos.distance(s.pos) < 600.0);
    if k == 0 && toss.is_none() && !smoked && gap > 380.0 && s.grenades[GrenadeKind::Smoke as usize] > 0 {
        job.toss = Some((GrenadeKind::Smoke, s.pos + Vec2::new(side * (gap * 0.45).min(420.0), 20.0)));
    }
    true
}

/// Who would fight in the open near a trench or a crater fights out of it.
fn into_the_trench(world: &World, s: &Soldier, job: &mut Job) {
    let open = !job.low && !job.run && job.watch.is_some() && (job.to.y - world.map.ground_height(job.to.x)).abs() < 10.0;
    if !open || foe(world, s.team, s.pos, 1300.0).is_none() {
        return;
    }
    let mates = taken(world, s);
    if let Some(to) = hollow(world, s, 170.0).filter(|p| mates.iter().all(|m| (m.x - p.x).abs() > 34.0)) {
        (job.to, job.low) = (to, true);
    }
}

/// A mate close by is pinned, hurt or loads: fire for him until he is back.
fn back_up(world: &World, s: &Soldier, job: &mut Job) {
    if job.suppress.is_some() || s.pinned >= 1.0 || (world.tick / 96 + s.id as u64).is_multiple_of(3) {
        return;
    }
    let weak = |m: &Soldier| m.pinned >= 1.0 || m.held().reload_left > 0.6 || (!m.is_bot && m.health < MAX_HEALTH * 0.45);
    if !world.soldiers.iter().any(|m| m.alive && m.team == s.team && m.id != s.id && m.pos.distance(s.pos) < 520.0 && weak(m)) {
        return;
    }
    if let Some(e) = foe(world, s.team, s.pos, 1100.0) {
        job.suppress = Some(e.pos + Vec2::Y * 34.0);
        job.run &= (job.to.x - s.pos.x).abs() > 260.0;
    }
}
