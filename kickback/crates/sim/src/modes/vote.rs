//! After a round every player votes for the next kind of round and its battlefield.

use crate::modes::{self, Mode};
use crate::place::Place;
use crate::rules::{self, Break, NEXT_SECONDS, PICKED_SECONDS};
use crate::{PlayerId, World};

pub const CHOICES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub mode: Mode,
    /// The map seed. `Place::of` tells the battlefield.
    pub seed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ballot {
    pub choices: [Choice; CHOICES],
    /// Who voted for which choice. A new vote replaces the old one.
    pub votes: Vec<(PlayerId, u8)>,
}

impl Ballot {
    pub fn count(&self, choice: usize) -> usize {
        self.votes.iter().filter(|v| v.1 as usize == choice).count()
    }

    pub fn of(&self, id: PlayerId) -> Option<u8> {
        self.votes.iter().find(|v| v.0 == id).map(|v| v.1)
    }

    /// The choice in front now. With equal votes the first one of them.
    pub fn leader(&self) -> usize {
        (0..CHOICES).rev().max_by_key(|&k| self.count(k)).unwrap()
    }
}

/// Three choices, each on another battlefield, none on the ground of the last round.
pub(crate) fn open(world: &mut World) {
    let last = Place::of(world.map.seed);
    let mut modes = modes::ALL.to_vec();
    world.rng.shuffle(&mut modes);
    let mut places = vec![last];
    let choices = std::array::from_fn(|k| {
        let mode = modes[k % modes.len()];
        let seed = std::iter::repeat_with(|| world.rng.u64(..) & !modes::SECOND_LEG)
            .find(|&s| !places.contains(&Place::of(s)))
            .unwrap();
        places.push(Place::of(seed));
        Choice { mode, seed }
    });
    world.ballot = Some(Ballot { choices, votes: Vec::new() });
}

/// False when there is no vote now. Once every person has voted nobody waits any longer.
pub fn cast(world: &mut World, id: PlayerId, choice: u8) -> bool {
    if !matches!(rules::break_now(world), Some((Break::Result | Break::Vote, _))) {
        return false;
    }
    let Some(ballot) = world.ballot.as_mut().filter(|_| (choice as usize) < CHOICES) else { return false };
    ballot.votes.retain(|v| v.0 != id);
    ballot.votes.push((id, choice));
    if world.soldiers.iter().filter(|s| !s.is_bot).all(|s| ballot.of(s.id).is_some()) {
        world.round_over_in = PICKED_SECONDS + NEXT_SECONDS;
    }
    true
}
