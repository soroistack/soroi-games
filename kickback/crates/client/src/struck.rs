//! What a bullet struck, for everything that answers it, so that the look, the light and the sound of a hit agree.

use bevy::prelude::*;
use kickback_sim::map::{Map, Material, bags_at};

/// The player's own bullet reached an enemy on this screen. Only the server knows whether it counts, so this is a puff
/// out of the cloth and a soft slap, never a hit mark.
#[derive(Message, Clone, Copy, Debug)]
pub struct Touch {
    pub pos: Vec2,
    pub dir: Vec2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Struck {
    Bag,
    Of(Material),
}

impl Struck {
    /// Hard enough for sparks and for a bullet that glances off.
    pub fn hard(self) -> bool {
        matches!(self, Struck::Of(Material::Metal | Material::Concrete | Material::Brick))
    }
}

/// `pos` and `normal` are those of the `Impact`.
pub fn struck(map: &Map, pos: Vec2, normal: Vec2) -> Struck {
    let inside = pos - normal * 2.0;
    if bags_at(map, inside) {
        return Struck::Bag;
    }
    match map.material_at(inside) {
        // Nothing is left there: the bullet broke the crate it hit.
        Material::Earth if pos.y > map.ground_height(pos.x) + 12.0 => Struck::Of(Material::Wood),
        m => Struck::Of(m),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crate_the_bullet_broke_is_still_wood_and_the_ground_is_earth() {
        let map = Map::flat(2000.0, 0.0);
        assert_eq!(struck(&map, Vec2::new(900.0, 0.0), Vec2::Y), Struck::Of(Material::Earth));
        assert_eq!(struck(&map, Vec2::new(900.0, 30.0), Vec2::NEG_X), Struck::Of(Material::Wood));
    }
}
