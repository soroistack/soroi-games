//! BREAKTHROUGH: the attackers hold the first trench and take the others one after the other, each against its own clock.
//! More trenches win. For the same number the faster attack wins, and with none taken the one that got farther out.

use crate::modes::{self, Mark, News};
use crate::rules::{self, FOBS};
use crate::World;

const STAGE: f32 = 130.0;

pub(crate) fn line_up(world: &mut World) {
    rules::give_lines(world, 1);
    world.play.active = 1;
    world.round_left = STAGE;
}

pub(crate) fn step(world: &mut World) {
    let k = world.play.active as usize;
    rules::capture(world, &[k]);
    if rules::owner(world, k) == Some(world.attackers) {
        modes::tell(world, News::StageTaken(k as u8));
        world.play.overtime = false;
        world.play.took = world.play.spent;
        world.play.active = (k + 1).min(FOBS - 1) as u8;
        world.round_left = STAGE;
        if k + 1 == FOBS || modes::settled(world) {
            modes::end_leg(world);
        }
        return;
    }
    let start = world.map.fobs[0].x;
    let out = world.soldiers.iter().filter(|s| s.alive && s.team == world.attackers).map(|s| s.pos.x - start).fold(0.0, f32::max);
    world.play.far = world.play.far.max(out);
    if world.round_left <= 0.0 {
        let inside = world.soldiers.iter().any(|s| s.alive && s.team == world.attackers && rules::fob_at(&world.map, s.pos) == Some(k));
        modes::overtime(world, inside);
    } else if modes::settled(world) {
        modes::end_leg(world);
    }
}

pub fn mark(world: &World) -> Mark {
    let ours = rules::sign(world.attackers);
    Mark { count: world.territory.iter().filter(|&&t| t == ours).count() as u8, took: world.play.took, far: world.play.far }
}
