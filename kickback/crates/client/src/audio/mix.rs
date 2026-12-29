//! What is heard over what. A shout, a shell on its way down or a bullet at the head always comes through: the rest of the
//! battle gives way for a moment, and all of it backs off when too much sounds at once.

use std::sync::atomic::Ordering::Relaxed;

use kickback_sim::collapse::Stage;

use super::*;
use crate::voice::{OPEN, Rank};

/// Far guns carry over the whole field.
const FAR_RANGE: f32 = 3400.0;
/// Closer than this a sound comes from your own hands.
const OWN: f32 = 90.0;

#[derive(Resource)]
pub(super) struct Mix {
    /// Seconds in which a warning still pushes the rest down.
    warn: f32,
    /// How much of each `Rank` comes through.
    share: [f32; 3],
    /// The take each sound had last.
    last: HashMap<Sfx, usize>,
}

impl Default for Mix {
    fn default() -> Mix {
        Mix { warn: 0.0, share: [1.0; 3], last: HashMap::new() }
    }
}

impl Mix {
    /// A sound that starts now, `far` from the ear.
    pub(super) fn heard(&mut self, key: Sfx, far: f32) {
        let seconds = match key {
            Sfx::Callout(_) => 1.4,
            Sfx::Victory | Sfx::Defeat => 3.5,
            Sfx::Shout(_) => 0.8,
            Sfx::Creak | Sfx::Horn if far < 420.0 => 0.9,
            Sfx::Clunk | Sfx::Tick if far < 320.0 => 0.35,
            _ => 0.0,
        };
        self.warn = self.warn.max(seconds);
    }

    /// Which of `count` takes plays now: never the same one twice in a row.
    pub(super) fn pick(&mut self, key: Sfx, count: usize) -> usize {
        let last = self.last.get(&key).copied();
        let mut take = fastrand::usize(..count);
        if count > 1 && last == Some(take) {
            take = (take + 1 + fastrand::usize(..count - 1)) % count;
        }
        self.last.insert(key, take);
        take
    }
}

pub(super) fn rank(key: Sfx, far: f32) -> Rank {
    match key {
        Sfx::Shout(_) | Sfx::Callout(_) | Sfx::Snap | Sfx::Shower | Sfx::Empty | Sfx::Confirm | Sfx::Heart | Sfx::Count | Sfx::Roll | Sfx::Signal | Sfx::Tick | Sfx::Hiss | Sfx::Victory | Sfx::Defeat => Rank::Vital,
        Sfx::Clunk | Sfx::Creak | Sfx::Horn if far < 420.0 => Rank::Vital,
        Sfx::Shot(_) | Sfx::Muffled | Sfx::Reload(..) | Sfx::Pin if far < OWN => Rank::Vital,
        Sfx::Far(_) | Sfx::Distant | Sfx::Siren | Sfx::Crow | Sfx::Flock | Sfx::Rustle | Sfx::Brass | Sfx::Breath => Rank::Ground,
        _ => Rank::Fight,
    }
}

/// How much louder a sound counts when there are too many and the least one has to go.
pub(super) fn worth(rank: Rank) -> f32 {
    match rank {
        Rank::Vital => 4.0,
        Rank::Fight => 1.0,
        Rank::Ground => 0.4,
    }
}

/// A gun far off is another sound than the same gun near by. In between both play.
pub(super) fn layers(key: Sfx, far: f32) -> [(Sfx, f32); 2] {
    let k = ((far - 380.0) / 800.0).clamp(0.0, 1.0);
    let away = k * k * (3.0 - 2.0 * k);
    match key {
        Sfx::Shot(kind) => [(key, 1.0 - away), (Sfx::Far(kind), 0.55 * away)],
        Sfx::Blast => [(key, 1.0 - 0.8 * away), (Sfx::FarBlast, 0.75 * away)],
        _ => [(key, 1.0), (key, 0.0)],
    }
}

/// Seconds a shot comes late. The sim fires on whole ticks, men on one word do not: a volley is many cracks, not one.
pub(super) fn ragged(key: Sfx, far: f32) -> f32 {
    if matches!(key, Sfx::Shot(_)) && far >= OWN { fastrand::f32() * 0.03 } else { 0.0 }
}

/// Beyond this it is not heard at all.
pub(super) fn reach(key: Sfx) -> f32 {
    if matches!(key, Sfx::Far(_) | Sfx::FarBlast) { FAR_RANGE } else { HEARING_RANGE }
}

/// How much street and how much wood there is around `pos`: (street, woods), 0..1 each.
pub(super) fn around(map: &Map, pos: Vec2) -> (f32, f32) {
    let mut walls = [false; 2];
    for (lo, hi) in map.backdrops.iter().filter(|(_, hi)| hi.y > pos.y + 60.0) {
        walls[0] |= hi.x < pos.x && pos.x - hi.x < 480.0;
        walls[1] |= lo.x > pos.x && lo.x - pos.x < 480.0;
    }
    let trunks = map.structure.trees.iter().filter(|t| (t.foot.x - pos.x).abs() < 460.0 && t.stage == Stage::Standing).count();
    (walls.iter().filter(|w| **w).count() as f32 * 0.35, (trunks as f32 / 9.0).min(1.0) * 0.7)
}

/// A cutoff for a sound that never ends.
pub(super) fn open(slot: usize, cutoff: f32) {
    OPEN[slot].store(cutoff.to_bits(), Relaxed);
}

pub(super) fn balance(real: Res<Time<Real>>, time: Res<Time>, mut mix: ResMut<Mix>, voices: Query<(&Voice, &Rank)>) {
    let mix = &mut *mix;
    let (dt, now) = (real.delta_secs(), time.elapsed_secs());
    mix.warn = (mix.warn - dt).max(0.0);
    let mut loud = [0.0f32; 3];
    for (v, rank) in voices.iter().filter(|(v, _)| now < v.1) {
        loud[*rank as usize] += v.0 * v.0;
    }
    // Many sounds together get no louder than two big ones.
    let room = 1.0 / (0.7 * loud.iter().sum::<f32>().sqrt()).max(1.0);
    let (fight, ground) = if mix.warn > 0.0 { (0.6, 0.45) } else { (1.0, 1.0) };
    let goal = [room.max(0.75), room * fight, room * ground * (1.0 - 0.45 * loud[1].sqrt().min(1.0))];
    for (share, goal) in mix.share.iter_mut().zip(goal) {
        // Gives way at once, comes back slowly.
        let rate = if goal < *share { 18.0 } else { 1.8 };
        *share += (goal - *share) * (rate * dt).min(1.0);
    }
    EARS.mix(mix.share);
}
