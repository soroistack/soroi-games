//! What the bots of a team do together when no player gives them an order: they hold the trench at the front and fire in
//! volleys, one half up and the other down. The hurt go to the trench behind it and come back. When enough men are
//! there, somebody throws smoke, the officer blows his whistle, and a part of the team goes for the next trench: one
//! half runs to the next cover while the other half and the men in the trench fire. The last stretch they all run.

use glam::Vec2;

use crate::calls::{self, CallKind};
use crate::map::FOB_REACH;
use crate::roles::Role;
use crate::squads::{self, Job};
use crate::{DT, GrenadeKind, MAX_HEALTH, PlayerId, Soldier, Team, World, emplacements, grenades, modes, rules};

const PLAN_TICKS: u64 = 24;
const STEP: f32 = PLAN_TICKS as f32 * DT;
/// Houses with a floor this near to the middle of a line belong to its defence.
const HOUSE_REACH: f32 = 820.0;
/// Where men stand in a line, from its middle toward the enemy: in the bays and on the fire steps, best places first.
const SLOTS: [f32; 9] = [305.0, 195.0, 118.0, 80.0, -195.0, -305.0, -118.0, -80.0, -250.0];
/// Seconds one half of the line stays up. The two teams keep different time.
const VOLLEY: [f32; 2] = [2.6, 2.9];
/// The most men who go at once, and the fewest.
const PUSH_MEN: usize = 7;
const PUSH_FEWEST: usize = 3;
/// Seconds from the call to the first runner: the smoke needs them to stand and to grow.
const READY: f32 = 3.4;
/// How far each half goes past the other one, and the longest it takes.
const LEG: f32 = 240.0;
const LEG_SECONDS: f32 = 3.4;
/// From here on they all run in.
const RUSH: f32 = 320.0;
const PUSH_SECONDS: f32 = 50.0;
/// Seconds between two attacks of a team, at least and at most.
const REST: (f32, f32) = (24.0, 42.0);
/// A team rests this much longer when a beginner plays against it.
const GENTLE: f32 = 1.4;
/// Under the first share of his health a man goes back, over the second one he returns.
const HURT: f32 = 0.42;
const WELL: f32 = 0.85;
const HELPERS: usize = 2;
/// The most men of a team who watch from upstairs, and with how few men in all it is only one.
const LOOKOUTS: usize = 2;
const SMALL_TEAM: usize = 5;
/// Seconds an upstairs place stays empty after its man fell.
const RELIEF: f32 = 9.0;
/// Shot at, a lookout goes to another window. With no other one he keeps back from it this long and this far.
const KEEP_BACK: f32 = 4.0;
const BACK: f32 = 70.0;
/// After that he stands it this long.
const STAND_IT: f32 = 6.0;
/// Near misses and the health a lookout loses until he has enough of his window.
const TOO_HOT: f32 = 1.0;
const STUNG: f32 = 12.0;
/// How far ahead of himself a man throws smoke. Farther an arc does not carry.
const SMOKE_THROW: f32 = 540.0;
/// Where the frags before the last stretch land: from the middle of the trench toward the men who come.
const FRAG_BAYS: [f32; 3] = [305.0, 195.0, 100.0];
/// Seconds after which nobody fires into smoke at an enemy he lost in it.
const LOST_IN_SMOKE: f32 = 1.5;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stage {
    Ready,
    Run,
    Rush,
}

#[derive(Clone, Copy, Debug)]
struct Man {
    id: PlayerId,
    to: Vec2,
    low: bool,
}

#[derive(Clone, Debug)]
struct Push {
    goal: usize,
    men: Vec<Man>,
    stage: Stage,
    /// Which stretch it is. The halves take turns.
    leg: usize,
    leg_for: f32,
    time: f32,
}

/// A place upstairs: where the feet stand, and the fixed gun there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Window {
    at: Vec2,
    gun: Option<u8>,
}

/// A man at a window behind the line.
#[derive(Clone, Copy, Debug)]
struct Lookout {
    id: PlayerId,
    window: Window,
    /// Seconds left in which he keeps back from it. Below 0 he is there again, up to `STAND_IT`.
    back: f32,
    health: f32,
}

/// What a team is up to.
#[derive(Clone, Debug, Default)]
pub struct Front {
    lookouts: Vec<Lookout>,
    /// Seconds until somebody goes up for a man who fell there.
    relief: f32,
    /// Seconds until the next attack.
    wait: f32,
    push: Option<Push>,
    hurt: Vec<PlayerId>,
}

impl Front {
    /// Some of its men are on their way to the next trench, or about to go.
    pub fn attacks(&self) -> bool {
        self.push.is_some()
    }
}

/// Which part a team plays: 0 goes over first and fires faster. The map draws it, so no colour is always better off.
/// In Breakthrough the attackers have it, so both attacks run under the same conditions.
pub(crate) fn lot(world: &World, team: Team) -> usize {
    if world.play.mode.two_legs() { usize::from(team != world.attackers) } else { (world.map.seed >> 2) as usize & 1 ^ team.index() }
}

pub(crate) fn update(world: &mut World) {
    for team in [Team::Red, Team::Blue] {
        if (world.tick + lot(world, team) as u64 * 12).is_multiple_of(PLAN_TICKS) {
            let mut front = std::mem::take(&mut world.fronts[team.index()]);
            plan(world, team, &mut front);
            world.fronts[team.index()] = front;
        }
    }
}

fn floor(world: &World, x: f32) -> Vec2 {
    let x = x.clamp(60.0, world.map.width - 60.0);
    Vec2::new(x, world.map.ground_height(x))
}

/// The trench the team fights for now: its front one, or the one that changes hands while its men are in it.
fn post(world: &World, team: Team) -> usize {
    let next = rules::next(world, team);
    let inside = world.soldiers.iter().any(|s| s.alive && s.team == team && rules::fob_at(&world.map, s.pos) == Some(next));
    match rules::front(world, team) {
        Some(_) if world.taken[next].is_none() && inside => next,
        Some(k) => k,
        None => next,
    }
}

fn plan(world: &mut World, team: Team, f: &mut Front) {
    let w = &*world;
    let free = |s: &&Soldier| s.is_bot && s.alive && s.team == team && squads::squad_of(w, s.id).is_none_or(|q| q.order.is_none());
    let crew: Vec<&Soldier> = w.soldiers.iter().filter(free).collect();
    if crew.is_empty() || !modes::runs(w) {
        f.push = None;
        f.wait = f.wait.max(16.0 + 14.0 * lot(world, team) as f32);
    }
    let way = squads::home_side(w, team);
    let post = post(w, team);
    let line = w.map.fobs[post];
    let foes: Vec<(Vec2, f32)> = w.squads.iter().filter(|q| q.team == team).flat_map(squads::known).collect();
    let ahead = |p: Vec2| (p.x - line.x) * way;
    // The enemy is on his way over.
    let raid = foes.iter().filter(|(p, age)| *age < 2.0 && (-FOB_REACH..FOB_REACH + 700.0).contains(&ahead(*p))).count();

    f.hurt.retain(|&id| w.soldier(id).is_some_and(|s| s.alive && s.health < MAX_HEALTH * WELL));
    for s in crew.iter().filter(|s| s.health < MAX_HEALTH * HURT) {
        if !f.hurt.contains(&s.id) {
            f.hurt.push(s.id);
        }
    }
    let mut rng = fastrand::Rng::with_seed(w.map.seed ^ w.tick ^ team.index() as u64);
    let mut calls: Vec<(PlayerId, CallKind, Vec2)> = Vec::new();
    // A player of the team who is out in front: the line fires for him. With smoke before him the bots come along.
    let lead = w.soldiers.iter().find(|s| !s.is_bot && s.alive && s.team == team && (FOB_REACH + 60.0..FOB_REACH + 1100.0).contains(&ahead(s.pos)));
    if lead.is_some_and(|s| w.smokes.iter().any(|c| ahead(c.pos) > ahead(s.pos))) {
        f.wait = f.wait.min(0.0);
    }
    let before = f.push.is_some();
    lookouts(w, f, &crew, line, way, raid);
    let high: Vec<Lookout> = f.lookouts.clone();
    let below: Vec<&Soldier> = crew.iter().copied().filter(|s| high.iter().all(|l| l.id != s.id)).collect();
    push(w, team, f, &below, post, raid, &mut rng, &mut calls);
    let starts = !before && f.push.is_some();

    let lost = |s: &Soldier, at: Vec2, age: f32| age > LOST_IN_SMOKE && grenades::smoke_blocks(&w.smokes, s.shoulder(), at + Vec2::Y * 30.0);
    let nearest = |s: &Soldier| foes.iter().filter(|f| f.1 < 5.0 && !lost(s, f.0, f.1)).min_by(|a, b| (a.0.x - s.pos.x).abs().total_cmp(&(b.0.x - s.pos.x).abs())).map(|f| f.0);
    // While men are out in the open the line stays up and fires, each man at a bay of his own.
    let goal = f.push.as_ref().map_or_else(|| rules::next(w, team), |p| p.goal);
    let covers = (f.attacks() || lead.is_some()) && goal != post;
    let bay = |s: &Soldier| floor(w, w.map.fobs[goal].x - way * SLOTS[s.place() % 4]) + Vec2::Y * 28.0;
    let enemy_line = f.push.as_ref().map_or_else(|| line.x + way * 1700.0, |p| w.map.fobs[p.goal].x - way * 250.0);
    let clock = w.tick as f32 * DT / VOLLEY[lot(w, team)];
    let up = |half: usize| (clock as usize + half).is_multiple_of(2);
    let mut taken: Vec<Vec2> = w.soldiers.iter().filter(|s| !s.is_bot && s.alive && s.team == team).map(|s| s.pos).collect();
    let mut jobs: Vec<(PlayerId, Job)> = Vec::new();
    let mut patients: Vec<PlayerId> = Vec::new();
    let smoke = f.push.as_ref().filter(|p| p.leg_for == 0.0 && match p.stage {
        Stage::Ready => true,
        Stage::Run => p.leg == 1 || p.leg == 2,
        Stage::Rush => false,
    });
    // The man farthest ahead throws it, so that each cloud stands in front of all the runners.
    let smoker = smoke.and_then(|p| {
        let has = |s: &&Soldier| s.role != Role::Officer && (starts || s.grenades[GrenadeKind::Smoke as usize] > 0);
        p.men.iter().filter_map(|m| w.soldier(m.id)).filter(has).max_by(|a, b| ahead(a.pos).total_cmp(&ahead(b.pos))).map(|s| s.id)
    });
    let mut frags = if f.push.as_ref().is_some_and(|p| p.stage == Stage::Rush && p.leg_for < 1.0) { 3 } else { 0 };

    // Men who keep their place choose first.
    let mut order: Vec<&&Soldier> = crew.iter().collect();
    let old = |s: &Soldier| w.bot_brains.get(&s.id).map(|b| b.job.clone()).unwrap_or_default();
    order.sort_by_key(|s| (ahead(old(s).to).abs() > FOB_REACH, s.role == Role::Officer, s.id));
    for s in order {
        let mine = old(s);
        let target = nearest(s);
        let watch = Some(target.unwrap_or(Vec2::new(enemy_line, line.y)) + Vec2::Y * 28.0);
        let mut job = Job { watch, ..Job::default() };
        if let Some(l) = high.iter().find(|l| l.id == s.id) {
            let seen = target.map(|t| t + Vec2::Y * 34.0);
            job.to = l.window.at;
            if l.back > 0.0 {
                job.to.x -= way * BACK;
                job.volley = Some(false);
            } else {
                job.man = l.window.gun;
                job.suppress = if covers { seen.or_else(|| Some(bay(s))) } else { seen };
            }
            (job.low, job.run) = (true, job.to.distance(s.pos) > 60.0);
            jobs.push((s.id, job));
            continue;
        }
        if let Some((id, at)) = patients.len().lt(&HELPERS).then(|| fallen(w, s, &crew, &patients, line, raid)).flatten() {
            patients.push(id);
            (job.to, job.run, job.help) = (at, true, Some((id, at)));
            jobs.push((s.id, job));
            continue;
        }
        if let Some((man, stage, half, p)) = f.push.as_ref().and_then(|p| p.men.iter().position(|m| m.id == s.id).map(|k| (p.men[k], p.stage, k % 2, p))) {
            (job.to, job.low) = (man.to, man.low);
            let moves = stage == Stage::Rush || half == p.leg % 2;
            job.run = moves && stage != Stage::Ready;
            job.volley = Some(!moves || up(half));
            job.suppress = Some(target.unwrap_or(Vec2::new(enemy_line, w.map.fobs[p.goal].y)) + Vec2::Y * 34.0).filter(|_| !moves);
            job.whistle = stage == Stage::Ready && s.role == Role::Officer && p.time > READY - 1.5;
            if smoker == Some(s.id) {
                job.toss = Some((GrenadeKind::Smoke, floor(w, s.pos.x + way * SMOKE_THROW) + Vec2::Y * 10.0));
            } else if frags > 0 && s.grenades[GrenadeKind::Frag as usize] > 0 && (150.0..560.0).contains(&(enemy_line - s.pos.x).abs()) {
                frags -= 1;
                job.toss = Some((GrenadeKind::Frag, floor(w, w.map.fobs[p.goal].x - way * FRAG_BAYS[frags])));
            }
            taken.push(job.to);
            jobs.push((s.id, job));
            continue;
        }
        if f.hurt.contains(&s.id) && raid < 3 {
            let behind = modes::rally(w, team).filter(|&k| k != post);
            let x = behind.map_or_else(|| if way > 0.0 { w.map.bases[0].1.x - 200.0 } else { w.map.bases[1].0.x + 200.0 }, |k| w.map.fobs[k].x);
            (job.to, job.run) = (floor(w, x + (s.id % 5) as f32 * 40.0 - 80.0), true);
            jobs.push((s.id, job));
            continue;
        }
        if let Some((at, e)) = gun(w, s, line, &mine, &jobs) {
            (job.man, job.to) = (Some(at), e);
            job.suppress = if covers { target.or_else(|| Some(bay(s))) } else { target };
            jobs.push((s.id, job));
            continue;
        }
        // The medic waits where nobody hits him.
        let slots: &[f32] = match s.role {
            Role::Medic => &[0.0, -40.0],
            Role::Sniper => &SLOTS[4..],
            _ => &SLOTS,
        };
        let at = |d: f32| floor(w, line.x + way * d);
        let open = |p: &Vec2| taken.iter().all(|t| (t.x - p.x).abs() > 30.0);
        let kept = slots.iter().map(|&d| at(d)).find(|p| (p.x - mine.to.x).abs() < 2.0 && open(p));
        job.to = kept.or_else(|| slots.iter().map(|&d| at(d)).find(open)).unwrap_or(at((s.id % 9) as f32 * 16.0 - 64.0));
        job.low = s.role != Role::Medic;
        job.run = (job.to.x - s.pos.x).abs() > 150.0;
        // He stops for an enemy who is close.
        job.wary = target.is_some_and(|t| (t.x - s.pos.x).abs() < 700.0);
        let half = slots.iter().position(|&d| (at(d).x - job.to.x).abs() < 2.0).unwrap_or(0);
        job.volley = Some(up(half) || (raid > 0 || covers) && s.pinned < 0.5);
        let seen = target.map(|t| t + Vec2::Y * 34.0);
        job.suppress = if covers { seen.or_else(|| Some(bay(s))) } else { seen };
        // One of them meets a raid with a grenade.
        if raid > 1 && s.grenades[GrenadeKind::Frag as usize] > 0 && jobs.iter().all(|j| j.1.toss.is_none()) && (w.tick / PLAN_TICKS).is_multiple_of(4) {
            job.toss = target.filter(|t| (200.0..540.0).contains(&(t.x - s.pos.x).abs())).map(|t| (GrenadeKind::Frag, t));
        }
        taken.push(job.to);
        jobs.push((s.id, job));
    }
    for (id, mut job) in jobs {
        if high.iter().all(|l| l.id != id) {
            crate::wits::stay_with(world, id, &mut job);
            calls::answer(world, id, team, &mut job);
        }
        world.bot_brains.entry(id).or_default().set_job(job);
    }
    // Nobody goes over the top without smoke: who fought for long has thrown his.
    if starts && let Some(p) = &f.push {
        for m in &p.men {
            if let Some(s) = world.soldier_mut(m.id) {
                let n = &mut s.grenades[GrenadeKind::Smoke as usize];
                *n = (*n).max(1);
            }
        }
    }
    for id in patients {
        squads::wait_for_help(world, id, STEP);
    }
    for (id, kind, at) in calls {
        calls::make(world, id, kind, at);
    }
}

/// Starts an attack, moves it on or gives it up.
#[allow(clippy::too_many_arguments)]
fn push(w: &World, team: Team, f: &mut Front, crew: &[&Soldier], post: usize, raid: usize, rng: &mut fastrand::Rng, calls: &mut Vec<(PlayerId, CallKind, Vec2)>) {
    let way = squads::home_side(w, team);
    let gentle = if w.soldiers.iter().any(|s| s.team != team && crate::bots::rookie(s, w.easy())) { GENTLE } else { 1.0 };
    let mut rest = || (REST.0 + rng.f32() * (REST.1 - REST.0)) * gentle;
    let caller = |men: &[PlayerId]| crew.iter().filter(|s| men.contains(&s.id)).max_by_key(|s| s.role == Role::Officer).map(|s| s.id);
    if let Some(p) = &mut f.push {
        let all = p.men.len();
        p.men.retain(|m| w.soldier(m.id).is_some_and(|s| s.alive));
        p.time += STEP;
        p.leg_for += STEP;
        let ids: Vec<PlayerId> = p.men.iter().map(|m| m.id).collect();
        if rules::front(w, team) == Some(p.goal) {
            calls.extend(caller(&ids).map(|id| (id, CallKind::Hold, w.map.fobs[p.goal])));
            (f.push, f.wait) = (None, rest() + 6.0);
            return;
        }
        // Once one is in, the rest of the line follows.
        let inside = |s: &Soldier| rules::fob_at(&w.map, s.pos) == Some(p.goal);
        if p.stage == Stage::Rush && crew.iter().any(|s| inside(s)) {
            for (k, s) in crew.iter().enumerate().filter(|(_, s)| !ids.contains(&s.id) && !f.hurt.contains(&s.id) && !matches!(s.role, Role::Gunner | Role::Sniper)) {
                p.men.push(Man { id: s.id, to: floor(w, w.map.fobs[p.goal].x - way * (60.0 * k as f32 - 60.0)), low: false });
            }
        }
        let few = p.men.len() < if p.stage == Stage::Rush { 1 } else { 2 };
        if few || p.time > PUSH_SECONDS || (raid > 1 && p.stage == Stage::Ready) {
            (f.push, f.wait) = (None, rest());
            return;
        }
        let lip = w.map.fobs[post].x + way * FOB_REACH;
        let wide = (w.map.fobs[p.goal].x - w.map.fobs[post].x).abs() - 2.0 * FOB_REACH;
        let there = |half: usize| p.men.iter().enumerate().filter(|(k, _)| k % 2 == half).all(|(_, m)| w.soldier(m.id).is_some_and(|s| (s.pos.x - m.to.x).abs() < 50.0));
        let on = match p.stage {
            Stage::Ready => p.time >= READY,
            Stage::Run => p.leg_for > LEG_SECONDS || (p.leg_for > 1.0 && there(p.leg % 2)) || p.men.len() < all.min(3),
            Stage::Rush => false,
        };
        if !on {
            return;
        }
        let leg = if p.stage == Stage::Ready { 0 } else { p.leg + 1 };
        (p.leg, p.leg_for) = (leg, 0.0);
        let far = LEG * (leg + 1) as f32;
        if far > wide - RUSH || p.men.len() < 2 {
            p.stage = Stage::Rush;
            for (k, m) in p.men.iter_mut().enumerate() {
                m.to = floor(w, w.map.fobs[p.goal].x - way * [250.0, 110.0, 0.0, 190.0, 60.0, 300.0, 150.0][k % PUSH_MEN]);
                m.low = false;
            }
            return;
        }
        p.stage = Stage::Run;
        let x = lip + way * far;
        let eye = Vec2::new(w.map.fobs[p.goal].x - way * 250.0, w.map.fobs[p.goal].y + 40.0);
        let mut taken: Vec<Vec2> = p.men.iter().enumerate().filter(|(k, _)| k % 2 != leg % 2).map(|(_, m)| m.to).collect();
        for (k, m) in p.men.iter_mut().enumerate().filter(|(k, _)| k % 2 == leg % 2) {
            let spot = squads::shelter(w, Vec2::new(x, w.map.ground_height(x)), x - 130.0, x + 130.0, eye, true, &taken);
            (m.to, m.low) = spot.unwrap_or_else(|| (floor(w, x + (k as f32 - 2.0) * 45.0), false));
            taken.push(m.to);
        }
        return;
    }

    let may = w.play.mode == modes::Mode::Fobs || modes::attacks(w, team);
    if !may || !modes::runs(w) || crew.is_empty() {
        return;
    }
    // A failed attack leaves the other line thin: its men go at once.
    let down = w.soldiers.iter().filter(|s| !s.alive && s.team != team).count();
    f.wait -= STEP * (1 + down.saturating_sub(1)) as f32;
    let goal = rules::next(w, team);
    // One side runs while the other one holds.
    if f.wait > 0.0 || raid > 0 || goal == post || w.fronts[1 - team.index()].attacks() {
        return;
    }
    let ready: Vec<&&Soldier> = crew.iter().filter(|s| (s.pos.x - w.map.fobs[post].x).abs() < FOB_REACH + 60.0 && !f.hurt.contains(&s.id)).collect();
    // The longer they wait, the fewer have to be there.
    let need = (crew.len() * 2 / 3).max(PUSH_FEWEST + 1).saturating_sub((-f.wait / 10.0) as usize).max(PUSH_FEWEST);
    if ready.len() < need {
        return;
    }
    let mut go: Vec<&&&Soldier> = ready.iter().filter(|s| s.mount.is_none() && !matches!(s.role, Role::Gunner | Role::Sniper)).collect();
    go.sort_by_key(|s| (matches!(s.role, Role::Engineer | Role::Medic), s.id));
    let men: Vec<Man> = go.into_iter().take(PUSH_MEN.min(ready.len() - 1)).map(|s| Man { id: s.id, to: w.bot_brains.get(&s.id).map_or(s.pos, |b| b.job.to), low: true }).collect();
    if men.len() < PUSH_FEWEST.min(crew.len()) {
        return;
    }
    let ids: Vec<PlayerId> = men.iter().map(|m| m.id).collect();
    calls.extend(caller(&ids).map(|id| (id, CallKind::Go, w.map.fobs[goal])));
    f.push = Some(Push { goal, men, stage: Stage::Ready, leg: 0, leg_for: 0.0, time: 0.0 });
}

/// The gun in the bay of the line, for the nearest rifleman, who then stays at it.
fn gun(w: &World, s: &Soldier, line: Vec2, mine: &Job, jobs: &[(PlayerId, Job)]) -> Option<(u8, Vec2)> {
    if !matches!(s.role, Role::Rifleman) {
        return None;
    }
    w.emplacements.iter().enumerate().find_map(|(k, e)| {
        let at = k as u8;
        let free = e.gun.is_some() || s.mount.as_ref().is_some_and(|m| m.at == at);
        if e.spot.is_some() || (e.x - line.x).abs() > FOB_REACH || !free || jobs.iter().any(|j| j.1.man == Some(at)) {
            return None;
        }
        let pos = e.pos(&w.map);
        (mine.man == Some(at) || (s.pos.x - pos.x).abs() < 420.0).then_some((at, pos))
    })
}

/// Who watches from upstairs. A man stays until he falls, is hurt, or the line moves away from the house.
fn lookouts(w: &World, f: &mut Front, crew: &[&Soldier], line: Vec2, way: f32, raid: usize) {
    let windows = windows(w, f, line, way);
    let fell = |l: &Lookout| w.soldier(l.id).is_none_or(|s| !s.alive);
    f.relief = if f.lookouts.iter().any(fell) { RELIEF } else { (f.relief - STEP).max(0.0) };
    let hurt = &f.hurt;
    f.lookouts.retain(|l| crew.iter().any(|s| s.id == l.id) && !hurt.contains(&l.id) && windows.contains(&l.window));
    for k in 0..f.lookouts.len() {
        let mut l = f.lookouts[k];
        let s = w.soldier(l.id).expect("retain() checked it");
        l.back = (l.back - STEP).max(-STAND_IT);
        let up = (s.pos.y - l.window.at.y).abs() < 45.0;
        if up && l.back <= -STAND_IT && (s.pinned >= TOO_HOT || l.health - s.health > STUNG) {
            match windows.iter().find(|p| f.lookouts.iter().all(|o| o.window != **p)) {
                Some(&other) => (l.window, l.back) = (other, 0.0),
                None => l.back = KEEP_BACK,
            }
        }
        l.health = s.health;
        f.lookouts[k] = l;
    }
    let most = if crew.len() <= SMALL_TEAM { 1 } else { LOOKOUTS };
    if f.lookouts.len() >= most || f.relief > 0.0 || raid > 1 {
        return;
    }
    let Some(&window) = windows.iter().find(|p| f.lookouts.iter().all(|o| o.window != **p)) else { return };
    let runs = |s: &Soldier| f.push.as_ref().is_some_and(|p| p.men.iter().any(|m| m.id == s.id));
    let may = |s: &&&Soldier| matches!(s.role, Role::Sniper | Role::Gunner | Role::Rifleman) && s.mount.is_none() && !hurt.contains(&s.id) && !runs(s) && f.lookouts.iter().all(|l| l.id != s.id);
    // Men who are on their way from the back go first, and a man with a long gun before all of them.
    let rank = |s: &Soldier| (s.role != Role::Sniper, (line.x - s.pos.x) * way < FOB_REACH, (s.pos.x - window.at.x).abs());
    let best = crew.iter().filter(may).min_by(|a, b| rank(a).partial_cmp(&rank(b)).unwrap());
    if let Some(s) = best {
        f.lookouts.push(Lookout { id: s.id, window, back: -STAND_IT, health: s.health });
    }
}

/// Upstairs places behind the line that look at the enemy: the fixed guns first, then the windows from the first floor up.
/// The higher the floor, the less of the ground its window shows.
fn windows(w: &World, f: &Front, line: Vec2, way: f32) -> Vec<Window> {
    let near = |p: Vec2| (0.0..HOUSE_REACH).contains(&((line.x - p.x) * way));
    let ours = |k: usize| w.soldiers.iter().any(|s| s.mount.as_ref().is_some_and(|m| m.at as usize == k) && f.lookouts.iter().any(|l| l.id == s.id));
    let guns = w.emplacements.iter().enumerate().filter(|&(k, e)| e.spot.is_some() && (e.gun.is_some() || ours(k)));
    let guns = guns.map(|(k, e)| Window { at: e.pos(&w.map), gun: Some(k as u8) }).filter(|p| near(p.at));
    let mut all: Vec<Vec2> = Vec::new();
    for b in w.map.buildings.iter().filter(|b| b.storeys > 1) {
        let wall = if way > 0.0 { b.backdrop.1.x } else { b.backdrop.0.x };
        // The gun stands at the window of the first floor. With no floor above it there is room for a second man behind it.
        let floors = b.storeys as usize;
        let places = if floors == 2 { vec![Vec2::new(wall - way * 100.0, b.levels[1])] } else { b.levels[2..floors].iter().map(|&y| Vec2::new(wall - way * 22.0, y)).collect() };
        all.extend(places.into_iter().filter(|p| near(*p) && [0.0, 25.0].iter().all(|back| emplacements::floor_at(&w.map, *p - Vec2::X * way * back))));
    }
    all.sort_by(|a, b| a.y.total_cmp(&b.y));
    guns.chain(all.into_iter().map(|at| Window { at, gun: None })).collect()
}

/// A mate who is down in the trench and can be helped up. The medic goes first, and never into the open.
fn fallen(w: &World, s: &Soldier, crew: &[&Soldier], patients: &[PlayerId], line: Vec2, raid: usize) -> Option<(PlayerId, Vec2)> {
    if raid > 1 || s.mount.is_some() {
        return None;
    }
    let near = |d: &&Soldier| (d.pos.x - s.pos.x).abs() < 650.0 && ((d.pos.x - line.x).abs() < FOB_REACH || (d.pos.x - s.pos.x).abs() < 120.0);
    let nursed = |d: &Soldier| s.role != Role::Medic && crew.iter().any(|m| m.role == Role::Medic && (m.pos.x - d.pos.x).abs() < 650.0);
    let down = w.soldiers.iter().filter(|d| !d.alive && !d.new_joiner && d.team == s.team && (d.revive > 0.0 || d.respawn_in > 1.0) && !patients.contains(&d.id));
    let d = down.filter(near).filter(|d| !nursed(d)).min_by(|a, b| (a.pos.x - s.pos.x).abs().total_cmp(&(b.pos.x - s.pos.x).abs()))?;
    Some((d.id, d.pos))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The teams fill in turn: a rule by odd and even ids gave red all the frags and most of the wins.
    #[test]
    fn both_colours_get_the_same_men() {
        let mut world = World::new(3);
        world.step();
        let men = |team: Team| {
            let mut places: Vec<usize> = world.soldiers.iter().filter(|s| s.team == team).map(|s| s.place()).collect();
            places.sort_unstable();
            places
        };
        assert!(men(Team::Red).len() > 3);
        assert_eq!(men(Team::Red), men(Team::Blue));
    }

    #[test]
    fn a_team_holds_its_trench_then_goes_for_the_next_one_and_the_hurt_go_back() {
        let mut world = World::new(0);
        world.step();
        modes::start(&mut world, modes::Mode::Fobs, 0);
        let line = |world: &World, team: Team, k: usize| world.soldiers.iter().filter(|s| s.alive && s.team == team && rules::fob_at(&world.map, s.pos) == Some(k)).count();
        for _ in 0..60 * 12 {
            world.step();
        }
        assert!(line(&world, Team::Red, 1) >= 5 && line(&world, Team::Blue, 2) >= 5, "both teams man their front trench");
        assert!(!world.fronts.iter().any(Front::attacks));
        let hurt = world.soldiers.iter().find(|s| s.alive && s.team == Team::Red && s.mount.is_none()).unwrap().id;
        world.soldier_mut(hurt).unwrap().health = MAX_HEALTH * 0.3;
        let (mut near, mut healed) = (0.0f32, false);
        for _ in 0..60 * 140 {
            world.step();
            let lip = world.map.fobs[1].x + FOB_REACH;
            near = world.soldiers.iter().filter(|s| s.alive && s.team == Team::Red).map(|s| s.pos.x - lip).fold(near, f32::max);
            healed |= world.soldier(hurt).is_some_and(|s| s.alive && s.health > MAX_HEALTH * WELL);
        }
        assert!(near > 700.0, "nobody went far over the top: {near}");
        assert!(healed);
    }
}
