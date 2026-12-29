//! The kinds of rounds. `World::play` holds the kind and its state, both are about the trench lines of the map.
//! Two-leg kinds are played twice on the same ground, so each team attacks once, and the better attack wins.

pub mod stages;
pub mod vote;
pub(crate) mod wire;

use glam::Vec2;

use crate::map::{DEEP, Map};
use crate::rules::{self, FOBS};
use crate::{DT, Event, STAND_HEIGHT, Team, World};

/// The break between the two attacks.
pub const SWITCH_SECONDS: f32 = 9.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Both sides hold two trenches. Only the trench next to the front can be taken.
    #[default]
    Fobs,
    /// One team takes the trenches one after the other from left to right, the other holds them.
    Stages,
}

pub const ALL: [Mode; 2] = [Mode::Fobs, Mode::Stages];

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Fobs => "FRONT LINE",
            Mode::Stages => "BREAKTHROUGH",
        }
    }

    /// One line for the vote.
    pub fn rule(self) -> &'static str {
        match self {
            Mode::Fobs => "Two trenches each. Take theirs, hold yours",
            Mode::Stages => "Take the trenches one by one, then defend them",
        }
    }

    /// Both teams attack once.
    pub fn two_legs(self) -> bool {
        self == Mode::Stages
    }
}

/// The second leg has the seed of the first one with this bit set: the same ground, fresh again.
pub const SECOND_LEG: u64 = 1 << 63;

/// How far an attack came.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mark {
    /// Trenches the attack holds, with the one it began in.
    pub count: u8,
    /// Seconds until it had the last of them, 0 when it took none.
    pub took: f32,
    /// How far its best man got from the first trench.
    pub far: f32,
}

impl Mark {
    /// More trenches, then the faster way to the last one. With none taken: who got farther.
    pub fn beats(&self, other: &Mark) -> bool {
        let last = |m: &Mark| if m.count > 1 { -m.took } else { m.far };
        (self.count, last(self)) > (other.count, last(other))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Play {
    pub mode: Mode,
    /// 0, or 1 when the second team attacks.
    pub leg: u8,
    /// How far the first team came, in the second leg.
    pub mark: Option<Mark>,
    /// Seconds this attack has gone on.
    pub spent: f32,
    /// `Mark::took` and `Mark::far` of this attack until now.
    pub took: f32,
    pub far: f32,
    /// Seconds left of the break between the legs. 0 = no break.
    pub switch_in: f32,
    /// The trench under attack in `Stages`.
    pub active: u8,
    /// Time is up, but the attack still runs. On the front line: the overtime is over too, so kills decide.
    pub overtime: bool,
}

/// What happened in the round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// The attackers took this trench, the front moves on.
    StageTaken(u8),
    Overtime,
    /// The first attack is over, the teams change places.
    LegOver,
}

/// Only the round kinds with an attacking team: true for the team that attacks now.
pub fn attacks(world: &World, team: Team) -> bool {
    world.play.mode.two_legs() && team == world.attackers
}

/// True while soldiers may fight: no freeze, no break, no round end.
pub fn runs(world: &World) -> bool {
    world.freeze_left <= 0.0 && world.round_over_in <= 0.0 && world.play.switch_in <= 0.0
}

/// Starts a round of this kind on the ground of this seed.
pub fn start(world: &mut World, mode: Mode, seed: u64) {
    world.play = Play { mode, ..Play::default() };
    rules::fresh_ground(world, Map::generate(seed));
}

/// Sets the goals of the round out on the fresh ground, before the soldiers come in.
pub(crate) fn line_up(world: &mut World) {
    match world.play.mode {
        Mode::Fobs => rules::give_lines(world, FOBS / 2),
        Mode::Stages => stages::line_up(world),
    }
}

/// One tick of BREAKTHROUGH.
pub(crate) fn step(world: &mut World) {
    if world.play.switch_in > 0.0 {
        world.play.switch_in -= DT;
        if world.play.switch_in <= 0.0 {
            second_leg(world);
        }
        return;
    }
    world.play.spent += DT;
    world.round_left = (world.round_left - DT).max(0.0);
    stages::step(world);
}

pub(crate) fn tell(world: &mut World, news: News) {
    world.events.push(Event::Mode(news));
}

/// The second attack has already won, or can no longer win.
pub(crate) fn settled(world: &World) -> bool {
    let now = stages::mark(world);
    world.play.mark.is_some_and(|first| (now.count > 1 && now.beats(&first)) || (first.count as usize == FOBS && world.play.spent > first.took))
}

/// The attack is over. The teams change places, or the round is decided.
pub(crate) fn end_leg(world: &mut World) {
    let now = stages::mark(world);
    let Some(first) = world.play.mark else {
        world.play.mark = Some(now);
        (world.play.switch_in, world.play.overtime) = (SWITCH_SECONDS, false);
        tell(world, News::LegOver);
        return;
    };
    let winner = if now.beats(&first) { world.attackers } else { world.attackers.other() };
    rules::finish(world, winner);
}

fn second_leg(world: &mut World) {
    world.attackers = world.attackers.other();
    world.play = Play { mode: world.play.mode, leg: 1, mark: world.play.mark, ..Play::default() };
    let map = Map::generate(world.map.seed | SECOND_LEG);
    rules::fresh_ground(world, map);
}

/// The time is up. While the attackers still fight for the place the attack goes on.
pub(crate) fn overtime(world: &mut World, fights: bool) {
    if !fights {
        end_leg(world);
    } else if !world.play.overtime {
        world.play.overtime = true;
        tell(world, News::Overtime);
    }
}

/// The trench where the team comes back: the one behind the front. None = its base.
pub fn rally(world: &World, team: Team) -> Option<usize> {
    let lines = rules::lines(world, team);
    let behind = match world.play.mode {
        // Nobody can take a trench of the attackers back, so they start their next run from their front.
        Mode::Stages if attacks(world, team) => 1,
        // While the trench at the front belongs to nobody, the one behind it is the first of the row.
        _ if lines + rules::lines(world, team.other()) < FOBS => 1,
        _ => 2,
    };
    lines.checked_sub(behind).map(|n| rules::line(world, team, n))
}

/// Where one soldier comes in. None = in the base. A round starts with both teams in their front trench.
pub(crate) fn spawn_place(world: &mut World, team: Team) -> Option<Vec2> {
    let k = if world.freeze_left > 0.0 { rules::front(world, team) } else { rally(world, team) }?;
    let World { map, rng, .. } = &mut *world;
    let foot = map.fobs[k];
    // Down in the trench, never up on its bank.
    let x = (0..12).map(|_| foot.x + (rng.f32() - 0.5) * 460.0).find(|&x| map.ground_height(x) < foot.y + DEEP * 0.7).unwrap_or(foot.x);
    Some(stand(world, x))
}

/// The free place on the ground nearest to `x`.
fn stand(world: &World, x: f32) -> Vec2 {
    let map = &world.map;
    let at = |x: f32| Vec2::new(x, map.ground_height(x) + 1.0);
    let free = |x: &f32| {
        let level = (map.ground_height(x - 18.0) - map.ground_height(x + 18.0)).abs() < 22.0;
        level && crate::movement::has_room(map, at(*x), STAND_HEIGHT) && crate::water::water_at(map, &world.water, *x).is_none()
    };
    (0..24).flat_map(|k| [x + 25.0 * k as f32, x - 25.0 * k as f32]).find(free).map_or(at(x), at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_trenches_win_then_the_faster_attack_then_the_one_that_got_farther() {
        let mark = |count, took, far| Mark { count, took, far };
        assert!(mark(3, 120.0, 0.0).beats(&mark(2, 20.0, 9000.0)));
        assert!(mark(2, 40.0, 0.0).beats(&mark(2, 41.0, 9000.0)));
        assert!(mark(1, 0.0, 800.0).beats(&mark(1, 0.0, 799.0)));
        assert!(!mark(1, 0.0, 800.0).beats(&mark(1, 0.0, 800.0)));
    }
}
