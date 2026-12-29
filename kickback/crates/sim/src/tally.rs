//! What each player did in the round, for the thanks at its end.

use crate::{Event, Input, MAX_HEALTH, Map, PlayerId, Team, Vec2, World, rules};

/// Where the best three stand, from the flag, and how high the step under each is.
pub const STEPS: [(f32, f32); 3] = [(0.0, 44.0), (-66.0, 29.0), (66.0, 17.0)];
/// From the flag to the first man of each team, and from man to man.
const FIRST: f32 = 150.0;
const NEXT: f32 = 36.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Deeds {
    pub kills: u32,
    pub heads: u32,
    /// The most kills in one life, and the ones of this life.
    pub streak: u32,
    run: u32,
    /// The farthest kill, in world units.
    pub farthest: f32,
    pub captures: u32,
    pub revives: u32,
    /// Health given to others.
    pub healed: f32,
}

impl Deeds {
    /// How much a man was worth to his team. Help counts as much as kills.
    pub fn worth(&self) -> f32 {
        self.kills as f32 * 10.0 + self.captures as f32 * 14.0 + self.revives as f32 * 13.0 + self.healed * 0.06 + self.heads as f32 * 2.0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    pub men: Vec<(PlayerId, Deeds)>,
    /// Where the round turned: the last flag the leading team took.
    pub won_at: Option<Vec2>,
    /// Both teams stand at the flag until the next round, and these are the best of all of them.
    pub gathered: bool,
    pub best: Vec<PlayerId>,
    /// Where each one stands, and which way he looks.
    pub(crate) spots: Vec<(PlayerId, Vec2, f32)>,
}

impl Tally {
    pub fn of(&mut self, id: PlayerId) -> &mut Deeds {
        let k = self.men.iter().position(|m| m.0 == id).unwrap_or_else(|| {
            self.men.push((id, Deeds::default()));
            self.men.len() - 1
        });
        &mut self.men[k].1
    }

    pub fn get(&self, id: PlayerId) -> Deeds {
        self.men.iter().find(|m| m.0 == id).map_or(Deeds::default(), |m| m.1)
    }
}

/// The team that won the round, once it is over.
pub fn winner(world: &World) -> Team {
    if world.round_points[0] > world.round_points[1] { Team::Red } else { Team::Blue }
}

/// The flag where the teams meet: the one of the winners closest to where the round turned.
pub fn place(world: &World) -> Vec2 {
    let turned = world.tally.won_at.unwrap_or(world.map.fobs[rules::FOBS / 2]);
    let won = winner(world);
    let theirs = (0..rules::FOBS).filter(|&f| rules::owner(world, f) == Some(won)).map(|f| world.map.fobs[f]);
    theirs.min_by(|a, b| a.distance(turned).total_cmp(&b.distance(turned))).unwrap_or(turned)
}

/// A free place to stand at `x`, about as high as `near`.
fn footing(map: &Map, x: f32, near: f32) -> Option<Vec2> {
    if !(60.0..map.width - 60.0).contains(&x) {
        return None;
    }
    let from = Vec2::new(x, map.ground_height(x).max(near) + 50.0);
    let at = map.raycast(from, from - Vec2::Y * 500.0)?.point + Vec2::Y;
    let free = |h: f32| map.raycast(at + Vec2::new(-13.0, h), at + Vec2::new(13.0, h)).is_none();
    (free(24.0) && free(50.0)).then_some(at)
}

/// Picks the best three and gives everybody a place. The winners stand on the side they came from.
pub(crate) fn gather(world: &mut World) {
    let flag = place(world);
    let mut best: Vec<(PlayerId, f32)> = world.soldiers.iter().map(|s| (s.id, world.tally.get(s.id).worth())).filter(|m| m.1 > 0.0).collect();
    best.sort_by(|a, b| b.1.total_cmp(&a.1));
    best.truncate(STEPS.len());
    let ground = footing(&world.map, flag.x, flag.y).unwrap_or(flag);
    let mut spots: Vec<(PlayerId, Vec2, f32)> = best.iter().zip(STEPS).map(|(m, (x, high))| (m.0, Vec2::new(ground.x + x, ground.y + high), if x > 0.0 { -1.0 } else { 1.0 })).collect();
    for team in [Team::Red, Team::Blue] {
        let side = if team == world.attackers { -1.0 } else { 1.0 };
        let mut free = (0..70).filter_map(|k| footing(&world.map, ground.x + side * (FIRST + NEXT * k as f32), flag.y));
        for s in world.soldiers.iter().filter(|s| s.team == team && !best.iter().any(|b| b.0 == s.id)) {
            let Some(at) = free.next() else { break };
            spots.push((s.id, at, -side));
        }
    }
    let fallen: Vec<PlayerId> = world.soldiers.iter().filter(|s| !s.alive).map(|s| s.id).collect();
    for (id, pos, _) in spots.iter().filter(|p| fallen.contains(&p.0)) {
        world.events.push(Event::Spawned { id: *id, pos: *pos });
    }
    world.bullets.clear();
    world.grenades.clear();
    let t = &mut world.tally;
    (t.gathered, t.best, t.spots) = (true, best.into_iter().map(|b| b.0).collect(), spots);
}

/// Everybody stands still on his place and may look around. Replaces the rest of the tick.
pub(crate) fn stand(world: &mut World) {
    for (id, at, side) in &world.tally.spots {
        let Some(s) = world.soldiers.iter_mut().find(|s| s.id == *id) else { continue };
        let aim = if s.is_bot { s.pos + Vec2::new(side * 200.0, -60.0) } else { s.input.aim };
        s.input = Input { aim, ..Input::default() };
        s.prev_input = s.input;
        (s.pos, s.vel, s.grounded, s.alive, s.new_joiner, s.health) = (*at, Vec2::ZERO, true, true, false, MAX_HEALTH);
        (s.mount, s.climb, s.holding) = (None, None, None);
        (s.crouching, s.prone, s.on_stairs, s.on_ladder, s.aiming) = (false, false, false, false, false);
        (s.roll_left, s.slide_left, s.swing_left, s.stagger, s.settle) = (0.0, 0.0, 0.0, 0.0, 0.0);
        (s.bleed, s.limp, s.flashed, s.revive, s.respawn_in) = (0.0, 0.0, 0.0, 0.0, 0.0);
        s.facing = if aim.x < at.x { -1.0 } else { 1.0 };
        s.aim_angle = (aim - s.shoulder()).to_angle();
    }
}

/// Reads the events of the tick. Runs last in it.
pub(crate) fn step(world: &mut World) {
    let events = std::mem::take(&mut world.events);
    for e in &events {
        match *e {
            Event::Killed { victim, killer, zone, pos, .. } => {
                world.tally.of(victim).run = 0;
                let Some(id) = killer.filter(|&id| id != victim) else { continue };
                let far = world.soldier(id).map_or(0.0, |s| s.pos.distance(pos));
                let d = world.tally.of(id);
                d.kills += 1;
                d.run += 1;
                d.streak = d.streak.max(d.run);
                d.farthest = d.farthest.max(far);
                d.heads += (zone == Some(crate::HitZone::Head)) as u32;
            }
            Event::Captured { fob, team } => {
                let men: Vec<PlayerId> = world.soldiers.iter().filter(|s| s.alive && s.team == team && rules::fob_at(&world.map, s.pos) == Some(fob as usize)).map(|s| s.id).collect();
                for id in men {
                    world.tally.of(id).captures += 1;
                }
                let lead = if world.round_points[0] >= world.round_points[1] { Team::Red } else { Team::Blue };
                if team == lead || world.tally.won_at.is_none() {
                    world.tally.won_at = Some(world.map.fobs[fob as usize]);
                }
            }
            _ => {}
        }
    }
    world.events = events;
}

/// A mate is back on his feet.
pub(crate) fn revived(world: &mut World, by: PlayerId) {
    world.tally.of(by).revives += 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{modes::vote::cast, rules::{Break, NEXT_SECONDS, PICKED_SECONDS, VOTE_SECONDS}};

    #[test]
    fn both_teams_meet_at_the_flag_and_the_vote_of_every_person_starts_the_next_round() {
        let mut w = World::new(3);
        let (me, mate) = (w.add_player("A", false), w.add_player("B", false));
        w.step();
        w.tally.of(me).revives = 4;
        w.round_points = [100.0, 40.0];
        rules::finish(&mut w, Team::Red);
        let (mut steps, mut seen) = (0, Vec::new());
        while rules::break_now(&w).is_some_and(|b| b.0 == Break::Result) {
            w.step();
        }
        assert!(w.staged() && w.tally.best == [me]);
        assert!(w.soldiers.iter().filter(|s| w.tally.spots.iter().any(|p| p.0 == s.id)).all(|s| s.alive));
        let seed = w.map.seed;
        // One vote changes nothing, with the second one nobody waits any longer.
        assert!(cast(&mut w, me, 2) && rules::break_now(&w).unwrap().1 > VOTE_SECONDS - 1.0);
        assert!(cast(&mut w, mate, 2) && !cast(&mut w, me, 0));
        let picked = w.ballot.clone().unwrap().choices[2].seed;
        while let Some((now, _)) = rules::break_now(&w) {
            if seen.last() != Some(&now) {
                seen.push(now);
            }
            steps += 1;
            w.step();
        }
        assert_eq!(seen, [Break::Picked, Break::Next]);
        assert!((steps as f32 * crate::DT - PICKED_SECONDS - NEXT_SECONDS).abs() < 0.1);
        assert!(!w.staged() && w.map.seed == picked && picked != seed);
    }
}
