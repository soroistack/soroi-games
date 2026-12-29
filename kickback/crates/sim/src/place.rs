//! The battlefields. The map seed picks one, and varies what lies between its trenches.
//! Every one of them is a row of four trench lines, two for each side, with open ground between them. See `map::line`.

use crate::biome::Biome::{self, Autumn, Marsh, Steppe, Winter};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Trenches,
    Hill,
    Village,
    OldTown,
    HighRise,
    /// The farm of the co-op waves. No seed of a battle picks it.
    Farm,
}

pub const ALL: [Place; 5] = [Place::Trenches, Place::Hill, Place::Village, Place::OldTown, Place::HighRise];

/// Something to get down behind between two trench lines.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// A shell hole. Two men lie in it.
    Hole,
    /// The stump of a brick wall, low enough to shoot over.
    Wall,
    Bags,
    /// A burnt-out car, half sunk in a crater.
    Wreck,
}

/// The left half of a battlefield. Every x is a distance from the end of the map; the right half is its mirror.
pub struct Plan {
    pub name: &'static str,
    /// The land at the ends, between, and at the centre. None picks any three.
    pub bands: Option<[Biome; 3]>,
    /// Height of the ground over the base floor, straight lines between the points.
    pub relief: &'static [(f32, f32)],
    /// Left edge and storeys. They stand behind the last trench or between the two trenches of a side, never in no man's
    /// land. Between the lines keep them within 2290 and 3160, where the ground is level.
    pub houses: &'static [(f32, u8)],
    /// Concrete shelters that nothing breaks, behind the last trench too.
    pub bunkers: &'static [f32],
    /// The cover between the second trench and the front one.
    pub rear: [Step; 3],
    /// The cover in no man's land, from the front trench to the middle.
    pub front: [Step; 2],
    /// Tall brick chimneys: middle and height. A blast at the foot brings one down.
    pub stacks: &'static [(f32, f32)],
}

/// A map seed of this place.
pub fn seed(place: Place, rng: &mut fastrand::Rng) -> u64 {
    let n = ALL.len() as u64;
    let s = rng.u64(..1 << 60);
    s - s % n + ALL.iter().position(|p| *p == place).unwrap() as u64
}

impl Place {
    pub fn of(seed: u64) -> Place {
        if crate::horde::here(seed) {
            return Place::Farm;
        }
        if crate::drill::here(seed) {
            return Place::Hill;
        }
        ALL[((seed & !crate::modes::SECOND_LEG) % ALL.len() as u64) as usize]
    }

    pub fn plan(self) -> &'static Plan {
        match self {
            Place::Trenches => &TRENCHES,
            Place::Hill => &HILL,
            Place::Village => &VILLAGE,
            Place::OldTown => &OLD_TOWN,
            Place::HighRise => &HIGH_RISE,
            Place::Farm => &FARM,
        }
    }
}

/// Only the name and the land. `horde::map` builds the rest.
const FARM: Plan = Plan { name: "THE FARM", bands: Some([Autumn, Autumn, Steppe]), relief: &[], houses: &[], bunkers: &[], rear: [Step::Hole; 3], front: [Step::Hole; 2], stacks: &[] };

const TRENCHES: Plan = Plan {
    name: "NO MAN'S LAND",
    bands: Some([Autumn, Marsh, Marsh]),
    relief: &[],
    houses: &[],
    bunkers: &[820.0],
    rear: [Step::Hole, Step::Bags, Step::Hole], front: [Step::Hole, Step::Hole],
    stacks: &[],
};

/// The front trenches face each other over the flat top, the second ones lie at its foot.
const HILL: Plan = Plan {
    name: "THE HILL",
    bands: Some([Autumn, Steppe, Steppe]),
    relief: &[(2180.0, 0.0), (3280.0, 50.0)],
    houses: &[(860.0, 1), (2760.0, 2)],
    bunkers: &[],
    rear: [Step::Hole, Step::Wall, Step::Hole], front: [Step::Bags, Step::Hole],
    stacks: &[],
};

const VILLAGE: Plan = Plan {
    name: "WINTER VILLAGE",
    bands: Some([Winter, Winter, Winter]),
    relief: &[],
    houses: &[(670.0, 1), (1050.0, 1), (2290.0, 1), (2760.0, 2)],
    bunkers: &[],
    rear: [Step::Wall, Step::Hole, Step::Wall], front: [Step::Hole, Step::Wall],
    stacks: &[],
};

const OLD_TOWN: Plan = Plan {
    name: "OLD TOWN",
    bands: Some([Autumn, Autumn, Autumn]),
    relief: &[],
    houses: &[(680.0, 3), (2290.0, 1), (2760.0, 4)],
    bunkers: &[],
    rear: [Step::Wall, Step::Bags, Step::Wall], front: [Step::Wall, Step::Wreck],
    stacks: &[(1160.0, 380.0)],
};

/// The tall houses look over both trenches of a side.
const HIGH_RISE: Plan = Plan {
    name: "HIGH-RISE",
    bands: Some([Steppe, Autumn, Autumn]),
    relief: &[],
    houses: &[(680.0, 4), (2290.0, 3), (2760.0, 5)],
    bunkers: &[],
    rear: [Step::Wall, Step::Bags, Step::Wall], front: [Step::Bags, Step::Hole],
    stacks: &[(1260.0, 520.0)],
};
