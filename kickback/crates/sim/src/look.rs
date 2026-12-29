//! How a soldier looks: face, headgear, uniform, colours and the finish of each gun. Only for show, no style changes a number.
//! The client draws the styles and decides which are open. The server only passes them on.

use crate::{PlayerId, WeaponKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Skin,
    Face,
    Head,
    Eyes,
    Camo,
    Dye,
    Vest,
    Patch,
}

impl Part {
    /// In enum order, so `part as usize` indexes `Look::parts`.
    pub const ALL: [Part; 8] = [Part::Skin, Part::Face, Part::Head, Part::Eyes, Part::Camo, Part::Dye, Part::Vest, Part::Patch];

    pub fn name(self) -> &'static str {
        match self {
            Part::Skin => "Skin",
            Part::Face => "Face",
            Part::Head => "Headgear",
            Part::Eyes => "Eyes and mask",
            Part::Camo => "Camouflage",
            Part::Dye => "Cloth colour",
            Part::Vest => "Vest",
            Part::Patch => "Patch",
        }
    }

    pub fn styles(self) -> &'static [&'static str] {
        match self {
            Part::Skin => &["Light", "Fair", "Olive", "Tan", "Brown", "Dark"],
            Part::Face => &["Clean shaven", "Stubble", "Moustache", "Full beard", "Red beard", "Grey beard", "Scar", "Face paint"],
            Part::Head => &["Standard", "Field cap", "Boonie hat", "Beret", "Tactical", "Bush hat", "Night vision", "Steel helmet", "Fur hat", "Winged helmet"],
            Part::Eyes => &["Standard", "Bare face", "Dark glasses", "Dust goggles", "Scarf mask", "Gas mask", "Skull mask"],
            Part::Camo => &["Plain", "Woodland", "Desert", "Urban", "Arctic", "Tiger stripe", "Splinter", "Digital", "Flecktarn"],
            Part::Dye => &["Issue", "Dark", "Sun bleached", "Field green", "Ash grey", "Mud brown", "Night black"],
            Part::Vest => &["Issue", "Chest rig", "Plate carrier", "Bandolier", "Medic", "Officer coat"],
            Part::Patch => &["None", "Star", "Wolf", "Skull", "Anchor", "Crown", "Lightning", "Boar"],
        }
    }
}

/// One finish for each step of a gun's mastery, after the plain one.
pub const FINISHES: [&str; 7] = ["Factory", "Olive", "Tan", "Winter wrap", "Tiger stripe", "Carbon", "Gold"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    /// The style of each `Part`.
    pub parts: [u8; Part::ALL.len()],
    /// The finish of each gun, by `WeaponKind as usize`.
    pub finish: [u8; WeaponKind::EVERY.len()],
}

impl Look {
    pub fn style(&self, part: Part) -> u8 {
        self.parts[part as usize]
    }

    /// Styles a client does not know become plain, so nothing from outside can break the drawing.
    pub fn known(mut self) -> Look {
        for (part, style) in Part::ALL.into_iter().zip(&mut self.parts) {
            if usize::from(*style) >= part.styles().len() {
                *style = 0;
            }
        }
        for finish in &mut self.finish {
            if usize::from(*finish) >= FINISHES.len() {
                *finish = 0;
            }
        }
        self
    }

    /// Bots differ by id. The rarest things stay with the players.
    pub fn bot(id: PlayerId) -> Look {
        let mut rng = fastrand::Rng::with_seed(u64::from(id).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut look = Look::default();
        for (part, most) in Part::ALL.into_iter().zip([6, 8, 6, 5, 6, 6, 4, 1]) {
            look.parts[part as usize] = if matches!(part, Part::Skin | Part::Face) || rng.bool() { rng.u8(..most) } else { 0 };
        }
        for finish in &mut look.finish {
            *finish = if rng.u8(..3) == 0 { rng.u8(..4) } else { 0 };
        }
        look
    }
}
