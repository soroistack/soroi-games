//! Finds the best moment of a round and directs the camera of the replay films.

use bevy::prelude::*;
use kickback_sim::net::SoldierState;
use kickback_sim::rules::FOBS;
use kickback_sim::{Cause, Event, HitZone, MAX_HEALTH, PlayerId, Team};

use crate::replay::{Frame, Kind, Look, Tape};

const SECOND: f32 = 60.0;
/// A run of kills ends after this many ticks with no new one, or this soon after the star dies.
const QUIET: u32 = 132;
const FALLEN: u32 = 72;
const LEAD_IN: u32 = 144;
const LEAD_OUT: u32 = 96;
const LONGEST: u32 = 12 * 60;

const NARROWEST: f32 = 560.0;
const WIDEST: f32 = 1900.0;
/// A victim farther away than this gets a cut, not a shared picture.
const FAR: f32 = 1600.0;
/// Room left and right of two soldiers in one picture.
const MARGIN: f32 = 300.0;
/// Fastest pan in units per second of screen time.
const PAN: f32 = 1100.0;
/// Width of the smoothing in tape frames.
const SIGMA: f32 = 12.0;
/// How far the middle of the picture is above the feet, as a share of the width. Keeps feet above the bottom third at 16:9.
const LIFT: f32 = 0.084;

/// A run of kills worth a film. Times are ticks.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub star: PlayerId,
    pub kills: u32,
    pub score: f32,
    pub from: u32,
    pub to: u32,
}

struct Run {
    star: PlayerId,
    /// Tick and worth of each kill.
    kills: Vec<(u32, f32)>,
    died: Option<u32>,
}

/// Reads the round tick by tick and finds the moments. Start a new one each round.
#[derive(Default)]
pub struct Scout {
    runs: Vec<Run>,
    territory: [f32; FOBS],
    tick: u32,
}

impl Scout {
    pub fn read(&mut self, frame: &Frame) -> Option<Moment> {
        self.tick = frame.snap.tick;
        for event in &frame.events {
            let Event::Killed { victim, killer, zone, cause, .. } = *event else { continue };
            if let Some(run) = self.runs.iter_mut().find(|r| r.star == victim) {
                run.died.get_or_insert(self.tick);
            }
            let Some(star) = killer.and_then(|id| soldier(frame, id)) else { continue };
            let Some(fallen) = soldier(frame, victim).filter(|v| v.team != star.team) else { continue };
            let worth = self.worth(frame, star, fallen, zone, cause);
            self.count(star.id, worth);
        }
        self.territory = frame.snap.territory;
        let tick = self.tick;
        let over = self.runs.iter().position(|r| {
            r.kills.last().is_some_and(|k| tick >= k.0 + QUIET) || r.died.is_some_and(|d| tick >= d + FALLEN)
        })?;
        let run = self.runs.swap_remove(over);
        Some(self.moment(&run))
    }

    /// The best run still open when the round ends.
    pub fn finish(&mut self) -> Option<Moment> {
        let runs = std::mem::take(&mut self.runs);
        runs.iter().map(|r| self.moment(r)).max_by(|a, b| a.score.total_cmp(&b.score))
    }

    fn worth(&self, frame: &Frame, star: &SoldierState, victim: &SoldierState, zone: Option<HitZone>, cause: Option<Cause>) -> f32 {
        let mut worth = 1.0;
        if zone == Some(HitZone::Head) {
            worth += 0.35;
        }
        if matches!(cause, Some(Cause::Butt | Cause::Knife)) {
            worth += 0.5;
        }
        worth += ((star.pos.distance(victim.pos) - 700.0) / 1500.0).clamp(0.0, 0.6);
        worth += 0.4 * (1.0 - star.health / (0.4 * MAX_HEALTH)).clamp(0.0, 1.0);
        let side = if star.team == Team::Red { 1.0 } else { -1.0 };
        if frame.snap.territory.iter().zip(&self.territory).any(|(now, before)| (now - before) * side > 0.0) {
            worth += 0.25;
        }
        let near = |team: Team| frame.snap.soldiers.iter().filter(|s| s.alive && s.team == team && s.pos.distance(star.pos) < 900.0).count() as f32;
        // The victim is dead by now but stood against the star.
        worth + (0.2 * (near(star.team.other()) + 1.0 - near(star.team))).clamp(0.0, 0.6)
    }

    fn count(&mut self, star: PlayerId, mut worth: f32) {
        let tick = self.tick;
        let at = self.runs.iter().position(|r| r.star == star).unwrap_or_else(|| {
            self.runs.push(Run { star, kills: Vec::new(), died: None });
            self.runs.len() - 1
        });
        let kills = &mut self.runs[at].kills;
        if kills.last().is_some_and(|k| k.0 == tick) {
            worth += 0.5;
        }
        kills.push((tick, worth));
        // Older kills do not fit in the film.
        kills.retain(|k| k.0 + LONGEST >= tick + LEAD_IN + LEAD_OUT);
    }

    fn moment(&self, run: &Run) -> Moment {
        let chain = |tick: u32| run.kills.iter().filter(|k| k.0 <= tick && k.0 + 300 >= tick).count() as f32;
        Moment {
            star: run.star,
            kills: run.kills.len() as u32,
            score: run.kills.iter().map(|k| k.1 * (0.4 + 0.6 * chain(k.0))).sum(),
            from: run.kills[0].0.saturating_sub(LEAD_IN),
            to: (run.kills[run.kills.len() - 1].0 + LEAD_OUT).min(self.tick),
        }
    }
}

fn soldier(frame: &Frame, id: PlayerId) -> Option<&SoldierState> {
    frame.snap.soldiers.iter().find(|s| s.id == id)
}

/// Where a soldier's feet are in each frame, for the life around `pivot`. Before and after that life the place holds still.
fn track(tape: &Tape, id: PlayerId, pivot: usize) -> Option<Vec<Vec2>> {
    let alive = |i: &usize| soldier(&tape[*i], id).is_some_and(|s| s.alive);
    let mid = (0..=pivot).rev().find(alive).unwrap_or(pivot);
    let first = (0..mid).rev().take_while(alive).last().unwrap_or(mid);
    let last = (mid + 1..tape.len()).take_while(alive).last().unwrap_or(mid);
    (0..tape.len()).map(|i| soldier(&tape[i.clamp(first, last)], id).map(|s| s.pos)).collect()
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// 1 between `from` and `to`, with soft edges outside them.
fn bump(t: f32, from: f32, to: f32, rise: f32, fall: f32) -> f32 {
    smooth((t - from) / rise + 1.0) * smooth(1.0 - (t - to) / fall)
}

/// One frame of the film before smoothing. `goal` is x, the height of the feet, and the width of the view.
struct Shot {
    goal: Vec3,
    speed: f32,
    drama: f32,
    cut: bool,
}

/// One look per frame of the tape. Empty when the star of the film is not on the tape.
pub fn direct(tape: &Tape, kind: Kind) -> Vec<Look> {
    let shots = match kind {
        Kind::Best { star, .. } => best(tape, star),
        Kind::Kill { killer, seen, .. } => death(tape, seen.then_some(killer)),
    };
    shots.map_or_else(Vec::new, |s| develop(&s))
}

/// The width that shows two soldiers, both above the bottom third.
fn room(a: Vec2, b: Vec2) -> f32 {
    ((a.x - b.x).abs() + MARGIN).max(2.7 * ((a.y - b.y).abs() + 86.0))
}

struct Kill {
    at: usize,
    spot: Vec<Vec2>,
    far: bool,
    /// Both soldiers fit in a close view.
    tight: bool,
    last: bool,
}

impl Kill {
    /// 0..1, how close the camera is.
    fn close(&self, t: f32) -> f32 {
        let at = self.at as f32;
        if self.last { bump(t, at - 10.0, at + 30.0, 22.0, 60.0) } else { bump(t, at - 10.0, at + 12.0, 22.0, 26.0) }
    }
    fn slow(&self, t: f32) -> f32 {
        let at = self.at as f32;
        if self.last { bump(t, at - 9.0, at + 26.0, 10.0, 26.0) } else { bump(t, at - 8.0, at + 13.0, 9.0, 14.0) }
    }
    /// How little this kill matters at frame `i`. The coming one counts more than the one before.
    fn distance(&self, i: usize) -> f32 {
        if i <= self.at {
            (self.at - i) as f32
        } else if self.last {
            0.0
        } else {
            (i - self.at) as f32 * 2.5
        }
    }
}

/// A stay with far victims, from a cut to a cut. Holds the kills `first..=last`.
struct Away {
    from: usize,
    to: usize,
    first: usize,
    last: usize,
}

fn best(tape: &Tape, star: PlayerId) -> Option<Vec<Shot>> {
    let mut found = Vec::new();
    for (i, frame) in tape.iter().enumerate() {
        for event in &frame.events {
            let Event::Killed { victim, killer: Some(killer), .. } = *event else { continue };
            let team = |id| soldier(frame, id).map(|s| s.team);
            if killer == star && team(victim) != team(star) {
                found.push((i, victim));
            }
        }
    }
    let hero = track(tape, star, found.first().map_or(0, |k| k.0))?;
    let count = found.len();
    let kills: Vec<Kill> = found
        .iter()
        .enumerate()
        .filter_map(|(n, &(at, victim))| {
            let spot = track(tape, victim, at)?;
            let need = room(hero[at], spot[at]);
            Some(Kill { at, far: need > FAR + MARGIN, tight: need <= 800.0, spot, last: n + 1 == count })
        })
        .collect();
    let away = cuts(&kills, tape.len());
    let opening = kills.first().map_or(tape.len(), |k| k.at).max(1) as f32;
    let stay = |i: usize| away.iter().position(|a| (a.from..a.to).contains(&i));
    let nearest = |kills: &[Kill], i: usize| (0..kills.len()).min_by(|&a, &b| kills[a].distance(i).total_cmp(&kills[b].distance(i)));

    let shots = (0..tape.len()).map(|i| {
        let t = i as f32;
        let me = hero[i];
        let goal = if let Some(a) = stay(i).map(|k| &away[k]) {
            let group = &kills[a.first..=a.last];
            let kill = &group[nearest(group, i).unwrap()];
            kill.spot[i].extend(1050.0f32.lerp(680.0, kill.close(t)))
        } else if let Some(kill) = nearest(&kills, i).map(|k| &kills[k]).filter(|k| !k.far && k.distance(i) < 100.0) {
            let foe = kill.spot[i];
            let need = room(me, foe);
            let both = Vec2::new((me.x + foe.x) * 0.5, me.y.min(foe.y));
            let wide = both.extend(need.clamp(if kill.last { 1050.0 } else { 850.0 }, WIDEST));
            let close = if kill.tight {
                both.extend(need.clamp(620.0, 800.0))
            } else {
                Vec3::new(foe.x + (both.x - foe.x).clamp(-250.0, 250.0), foe.y, 740.0)
            };
            wide.lerp(close, kill.close(t))
        } else {
            let ahead = soldier(&tape[i], star).map_or(0.0, |s| s.aim_angle.cos() * 180.0);
            Vec3::new(me.x + ahead, me.y, 1500.0f32.lerp(1050.0, smooth(t / opening)))
        };
        let slow = kills.iter().map(|k| k.slow(t)).fold(0.0, f32::max);
        let near = kills.iter().map(|k| bump(t, k.at as f32 - 16.0, k.at as f32 + 20.0, 26.0, 34.0)).fold(0.0, f32::max);
        let idle = kills
            .windows(2)
            .filter(|k| k[1].at - k[0].at > 90)
            .map(|k| bump(t, k[0].at as f32 + 46.0, k[1].at as f32 - 42.0, 16.0, 16.0))
            .fold(0.0, f32::max);
        Shot { goal, speed: 1.6f32.powf(idle) * 0.22f32.powf(slow), drama: 0.35 + 0.65 * near, cut: i == 0 || stay(i) != stay(i - 1) }
    });
    Some(shots.collect())
}

/// Plans the cuts to far victims so that no shot is only a flash.
fn cuts(kills: &[Kill], end: usize) -> Vec<Away> {
    let mut away: Vec<Away> = Vec::new();
    for (k, kill) in kills.iter().enumerate().filter(|(_, k)| k.far) {
        let to = kills.get(k + 1).map_or(end, |next| (kill.at + 45).min(next.at.saturating_sub(24)).max(kill.at + 20)).min(end);
        let mut from = kill.at.saturating_sub(24);
        if from < 40 {
            from = 0;
        }
        if let Some(before) = away.last_mut() {
            if before.last + 1 == k && from < before.to + 40 && kills[before.last].spot[kill.at].distance(kill.spot[kill.at]) < 900.0 {
                (before.to, before.last) = (to, k);
                continue;
            }
            from = from.max(before.to);
            if from + 6 > kill.at {
                continue;
            }
            if from < before.to + 40 {
                before.to = from;
            }
        }
        away.push(Away { from, to, first: k, last: k });
    }
    away
}

/// The last seconds of the player who gets these snapshots. An unseen killer is None, so nothing here can lean toward him.
fn death(tape: &Tape, killer: Option<PlayerId>) -> Option<Vec<Shot>> {
    let me = tape.last()?.snap.soldiers.iter().find(|s| s.own)?.id;
    let fell = |f: &Frame| f.events.iter().any(|e| matches!(e, Event::Killed { victim, .. } if *victim == me));
    let hit = tape.iter().rposition(|f| fell(f)).unwrap_or(tape.len() - 1);
    let mine = track(tape, me, hit)?;
    let theirs = killer.and_then(|id| track(tape, id, hit));
    let at = hit as f32;
    let shots = (0..tape.len()).map(|i| {
        let t = i as f32;
        let alone = mine[i].extend(1050.0f32.lerp(760.0, smooth(t / at.max(1.0))));
        let goal = theirs.as_ref().map_or(alone, |theirs| {
            let foe = theirs[i];
            let x = mine[i].x + ((foe.x - mine[i].x) * 0.5).clamp(-FAR * 0.5, FAR * 0.5);
            let both = Vec3::new(x, mine[i].y.min(foe.y), room(mine[i], foe).clamp(760.0, WIDEST));
            alone.lerp(both, smooth((t - at * 0.15) / (at * 0.6).max(1.0)))
        });
        let slow = bump(t, at - 6.0, at + 12.0, 16.0, 22.0);
        Shot { goal, speed: 0.3f32.powf(slow), drama: 0.25 + 0.6 * bump(t, at - 10.0, at + 24.0, 30.0, 40.0), cut: i == 0 }
    });
    Some(shots.collect())
}

/// Smooths each stretch between two cuts and makes the looks.
fn develop(shots: &[Shot]) -> Vec<Look> {
    let mut looks = Vec::with_capacity(shots.len());
    for part in shots.chunk_by(|_, next| !next.cut) {
        let path = blur(&steady(part));
        looks.extend(part.iter().zip(path).map(|(shot, p)| {
            let width = p.z.exp().clamp(NARROWEST, WIDEST);
            Look { at: Vec2::new(p.x, p.y + width * LIFT), width, speed: shot.speed, drama: shot.drama, cut: shot.cut }
        }));
    }
    looks
}

/// Limits the pan. The mean of a pass from each end leads the action as much as it lags. The width becomes its logarithm.
fn steady(part: &[Shot]) -> Vec<Vec3> {
    let walk = |order: &mut dyn Iterator<Item = usize>| {
        let mut path: Vec<Vec2> = part.iter().map(|s| s.goal.truncate()).collect();
        let mut last = None;
        for i in order {
            if let Some(last) = last {
                path[i] = Vec2::move_towards(last, path[i], PAN / (SECOND * part[i].speed));
            }
            last = Some(path[i]);
        }
        path
    };
    let (there, back) = (walk(&mut (0..part.len())), walk(&mut (0..part.len()).rev()));
    part.iter().zip(there.iter().zip(&back)).map(|(s, (a, b))| ((*a + *b) * 0.5).extend(s.goal.z.ln())).collect()
}

fn blur(path: &[Vec3]) -> Vec<Vec3> {
    let reach = (SIGMA * 2.5) as isize;
    let weights: Vec<f32> = (-reach..=reach).map(|d| (-0.5 * (d as f32 / SIGMA).powi(2)).exp()).collect();
    let total: f32 = weights.iter().sum();
    let at = |i: isize| path[i.clamp(0, path.len() as isize - 1) as usize];
    (0..path.len() as isize).map(|i| weights.iter().zip(-reach..).map(|(w, d)| at(i + d) * *w).sum::<Vec3>() / total).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kickback_sim::World;
    use kickback_sim::net::{Snapshot, make_snapshot};

    use super::*;

    /// Player 0 is Blue and gets the snapshots. The others are Red, 700 units away.
    fn scene() -> (Snapshot, Vec<PlayerId>) {
        let mut world = World::new(1);
        let ids: Vec<PlayerId> = (0..4).map(|_| world.add_player("", false)).collect();
        for (k, s) in world.soldiers.iter_mut().enumerate() {
            s.team = if k == 0 { Team::Blue } else { Team::Red };
            s.pos = Vec2::new(if k == 0 { 3000.0 } else { 3700.0 }, 100.0);
            (s.alive, s.health) = (true, MAX_HEALTH);
        }
        (make_snapshot(&world, ids[0], 0, 0), ids)
    }

    fn frame(snap: &Snapshot, tick: u32, kill: Option<(PlayerId, PlayerId)>) -> Frame {
        let events = kill.map(|(killer, victim)| Event::Killed { victim, killer: Some(killer), weapon: None, zone: None, cause: None, pos: Vec2::ZERO, vel: Vec2::ZERO });
        Frame { snap: Snapshot { tick, ..snap.clone() }, events: events.into_iter().collect() }
    }

    #[test]
    fn a_triple_kill_beats_a_single_kill() {
        let (snap, ids) = scene();
        let film = |kills: usize| {
            let mut scout = Scout::default();
            (0..600u32)
                .find_map(|t| {
                    let kill = (1..=kills).find(|&k| t == 200 + k as u32 * 60).map(|k| (ids[0], ids[k]));
                    scout.read(&frame(&snap, t, kill))
                })
                .unwrap()
        };
        let (one, three) = (film(1), film(3));
        assert_eq!((one.kills, three.kills), (1, 3));
        assert!(three.score > 3.0 * one.score);
        assert!(three.to - three.from <= LONGEST);
    }

    #[test]
    fn an_unseen_killer_never_moves_the_kill_camera() {
        let (mut snap, ids) = scene();
        let tape: Tape = (0..240)
            .map(|t| {
                snap.soldiers[0].alive = t < 180;
                Arc::new(frame(&snap, t, (t == 180).then_some((ids[1], ids[0]))))
            })
            .collect();
        let looks = direct(&tape, Kind::Kill { killer: ids[1], weapon: None, seen: false });
        assert_eq!(looks.len(), tape.len());
        assert!(looks.iter().all(|l| l.at.distance(snap.soldiers[0].pos) < 200.0));
    }
}
