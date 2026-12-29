//! Bots with the engineer's tools. In front of the trench their team holds they put up wire, lay sandbags and dig holes:
//! the first steps of cover for the next attack. The fight comes first: one man a team digs at a time, and he takes his
//! gun as soon as he sees somebody.

use glam::Vec2;

use crate::bots::Brain;
use crate::engineer::{self, Why, Work};
use crate::map::FOB_REACH;
use crate::squads::Job;
use crate::{DT, Input, PlayerId, Soldier, WeaponKind, World, rules};

/// Nobody digs this early in a round.
const FIRST: f32 = 12.0;
/// How far from the place he stands while he works.
const STAND: f32 = 60.0;
/// A held trench this near is worth the work.
const NEAR: f32 = 1000.0;
/// Seconds between two looks for work.
const LOOK: f32 = 0.5;
const WALK_SECONDS: f32 = 14.0;
/// Seconds without progress until he gives up, and when the place turned out bad.
const PATIENCE: f32 = 6.0;
const BAD_PLACE: f32 = 1.2;
/// Nothing he builds stands higher than this over the edge of the trench, or his own team could not shoot over it.
const OVER: f32 = 10.0;

#[derive(Clone, Copy, Debug)]
struct Task {
    work: Work,
    aim: Vec2,
    stand: Vec2,
    there: bool,
    /// Seconds on the way, then seconds since the last progress.
    time: f32,
    /// Strokes done and supplies left when he last looked.
    mark: (u8, u16),
}

/// What a bot with the tools remembers.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sapper {
    task: Option<Task>,
    wait: f32,
    /// Places that did not work out.
    failed: Vec<(Work, f32)>,
}

impl Sapper {
    fn give_up(&mut self) {
        if let Some(t) = self.task.take() {
            if self.failed.len() > 24 {
                self.failed.clear();
            }
            self.failed.push((t.work, t.aim.x));
        }
    }
}

/// Picks work and sends the sapper there. Called after the squads gave out their jobs and before the bots think.
pub(crate) fn plan(world: &mut World) {
    let ids: Vec<PlayerId> = world.soldiers.iter().filter(|s| s.is_bot && s.alive && s.secondary.kind == WeaponKind::Tools).map(|s| s.id).collect();
    for id in ids {
        let mut b = world.bot_brains.remove(&id).unwrap_or_default();
        if let Some(s) = world.soldier(id) {
            send(world, s, &mut b);
        }
        world.bot_brains.insert(id, b);
    }
}

fn send(world: &World, s: &Soldier, b: &mut Brain) {
    let busy = b.target.is_some() || b.job.help.is_some() || b.job.man.is_some() || b.job.toss.is_some();
    let tied = s.mount.is_some() || s.pinned > 0.5 || world.freeze_left > 0.0 || world.round_over_in > 0.0;
    let team = &world.fronts[s.team.index()];
    if busy || tied || team.attacks() || world.map.flee(s.pos).is_some() || s.health < crate::MAX_HEALTH * 0.6 {
        b.sapper.task = None;
        return;
    }
    if b.sapper.task.is_none() {
        b.sapper.wait -= DT;
        if b.sapper.wait > 0.0 || rules::ROUND_SECONDS - world.round_left < FIRST {
            return;
        }
        b.sapper.wait = LOOK;
        let digs = |o: &Soldier| o.id != s.id && o.team == s.team && world.bot_brains.get(&o.id).is_some_and(|b| b.sapper.task.is_some());
        if world.soldiers.iter().any(digs) {
            return;
        }
        b.sapper.task = pick(world, s, b);
    }
    if let Some(t) = b.sapper.task {
        b.set_job(Job { to: t.stand, run: (t.stand.x - s.pos.x).abs() > 200.0, wary: true, ..Job::default() });
    }
}

/// The most wanted piece that can stand near here.
fn pick(world: &World, s: &Soldier, b: &Brain) -> Option<Task> {
    let map = &world.map;
    let front = if s.team == world.attackers { 1.0 } else { -1.0 };
    let ground = |x: f32| Vec2::new(x, map.ground_height(x));
    let mut ghost = s.clone();
    (ghost.using_secondary, ghost.grounded) = (true, true);
    let mut fits = |work: Work, aim: Vec2, stand: Vec2| {
        if b.sapper.failed.iter().any(|&(w, x)| w == work && (x - aim.x).abs() < 40.0) {
            return None;
        }
        ghost.pos = stand;
        ghost.facing = if aim.x < stand.x { -1.0 } else { 1.0 };
        let ok = engineer::plan(world, &ghost, work, aim).no.is_none();
        ok.then_some(Task { work, aim, stand, there: false, time: 0.0, mark: (0, u16::MAX) })
    };

    let begun = world.sites.iter().filter(|q| q.team == s.team && q.at.distance(s.pos) < NEAR).min_by(|a, c| a.at.distance(s.pos).total_cmp(&c.at.distance(s.pos)));
    if let Some(q) = begun
        && let Some(t) = fits(q.work, q.at, ground(q.at.x - front * STAND))
    {
        return Some(t);
    }
    let held = (0..rules::FOBS).filter(|&k| rules::owner(world, k) == Some(s.team)).map(|k| map.fobs[k]).filter(|f| (f.x - s.pos.x).abs() < NEAR);
    let flag = held.min_by(|a, c| (a.x - s.pos.x).abs().total_cmp(&(c.x - s.pos.x).abs()))?;
    let at = |d: f32| flag.x + front * d;
    let near = |list: &[(Vec2, Vec2)], x: f32, r: f32| list.iter().any(|(lo, hi)| x > lo.x - r && x < hi.x + r);
    let along = |from: f32, to: f32, step: f32| (0..=((to - from) / step) as usize).map(move |k| from + step * k as f32);
    let mut lay = |work: Work, d: f32| fits(work, ground(at(d)), ground(at(d - STAND)));

    let edge = map.first_height(at(FOB_REACH));
    let low = |d: f32| map.ground_height(at(d)) + 30.0 < edge + OVER;
    if !along(400.0, 560.0, 20.0).any(|d| near(&map.wires, at(d), 0.0))
        && let Some(t) = along(430.0, 550.0, 20.0).find_map(|d| lay(Work::Wire, d))
    {
        return Some(t);
    }
    if let Some(t) = along(600.0, 800.0, 40.0).filter(|&d| low(d) && !near(&map.covers, at(d), 150.0)).find_map(|d| lay(Work::Bags, d)) {
        return Some(t);
    }
    let dip = |x: f32| map.ground_height(x - 100.0).min(map.ground_height(x + 100.0)) - map.ground_height(x);
    if along(560.0, 860.0, 20.0).any(|d| dip(at(d)) > 20.0) {
        return None;
    }
    along(620.0, 780.0, 40.0).filter(|&d| !near(&map.wires, at(d), 70.0) && !near(&map.covers, at(d), 70.0)).find_map(|d| lay(Work::Trench, d))
}

/// Puts the tools to work. Called after the bots thought.
pub(crate) fn work(world: &mut World) {
    for i in 0..world.soldiers.len() {
        let s = &world.soldiers[i];
        if !s.is_bot || !s.alive {
            continue;
        }
        let (id, mut input) = (s.id, s.input);
        if s.secondary.kind == WeaponKind::Tools
            && s.mount.is_none()
            && let Some(mut b) = world.bot_brains.remove(&id)
        {
            dig(world, &world.soldiers[i], &mut b.sapper, &mut input);
            world.bot_brains.insert(id, b);
            world.soldiers[i].input = input;
        }
    }
}

/// A key only counts on the press.
fn press(s: &Soldier, key: u8) -> u8 {
    if s.prev_input.select == key { 0 } else { key }
}

fn dig(world: &World, s: &Soldier, sapper: &mut Sapper, input: &mut Input) {
    let in_hand = s.held().kind == WeaponKind::Tools;
    if in_hand {
        (input.fire, input.reload, input.aim_down) = (false, false, false);
    }
    let Some(t) = &mut sapper.task else {
        if in_hand {
            input.select = press(s, 1);
        }
        return;
    };
    t.time += DT;
    if !t.there {
        t.there = (t.stand.x - s.pos.x).abs() < 22.0 && (t.stand.y - s.pos.y).abs() < 70.0;
        if t.there {
            t.time = 0.0;
        } else if t.time > WALK_SECONDS {
            sapper.give_up();
        }
        return;
    }
    if s.climb.is_some() || s.stagger > 0.0 {
        return;
    }
    if !s.grounded {
        (input.move_x, input.jump) = (0, false);
        return;
    }
    *input = Input { aim: t.aim, work: t.work, ..Input::default() };
    if !in_hand {
        input.select = press(s, 2);
        if t.time > PATIENCE {
            sapper.give_up();
        }
        return;
    }
    let p = engineer::plan(world, s, t.work, t.aim);
    let mark = (p.done, s.secondary.ammo);
    // The last stroke takes the piece off the list of begun ones.
    if t.mark.0 > 0 && p.done == 0 {
        sapper.task = None;
        return;
    }
    if mark.0 > t.mark.0 || mark.1 < t.mark.1 {
        t.time = 0.0;
    }
    t.mark = mark;
    if t.time > if p.no.is_some() { BAD_PLACE } else { PATIENCE } {
        sapper.give_up();
        return;
    }
    let gap = t.aim.x - s.pos.x;
    if p.no == Some(Why::TooFar) && gap.abs() > 30.0 {
        input.move_x = gap.signum() as i8;
    }
    input.fire = p.no.is_none();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WeaponState;

    #[test]
    fn a_sapper_at_a_quiet_fob_lays_sandbags_within_a_minute() {
        let mut world = World::new(1);
        let bot = world.add_player("bot", true);
        rules::give_lines(&mut world, rules::FOBS);
        world.freeze_left = 0.0;
        world.round_left = rules::ROUND_SECONDS - FIRST - 1.0;
        let flag = world.map.fobs[1];
        world.map.covers.clear();
        let s = world.soldier_mut(bot).unwrap();
        (s.pos, s.alive, s.new_joiner, s.health, s.grounded) = (flag, true, false, 100.0, true);
        s.weapon = WeaponState::new(WeaponKind::Rifle);
        s.secondary = WeaponState::new(WeaponKind::Tools);
        for _ in 0..60 * 60 {
            world.events.clear();
            crate::bots::think(&mut world);
            crate::movement::step(&mut world);
            crate::combat::step(&mut world);
            engineer::step(&mut world);
            for s in &mut world.soldiers {
                s.prev_input = s.input;
            }
            world.tick += 1;
            if !world.map.covers.is_empty() && !world.sites.iter().any(|q| q.work == Work::Bags) {
                return;
            }
        }
        panic!("no sandbags after a minute: {:?}", world.bot_brains[&bot].sapper);
    }
}
