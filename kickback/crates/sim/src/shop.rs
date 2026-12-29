use crate::{Mods, PlayerId, WeaponKind, WeaponState, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuyError {
    NoPlayer,
    AlreadyOwned,
    UnknownItem,
    NotBuyTime,
}

/// Puts the weapon in hand at once, in place of the primary or the pistol. Only alive and on safe ground.
/// Every weapon is free and kept in the kit for every later spawn. A dead player can pick gear for the next life.
pub fn buy_weapon(world: &mut World, id: PlayerId, kind: WeaponKind) -> Result<(), BuyError> {
    if !kind.is_secondary() && !WeaponKind::PRIMARIES.contains(&kind) {
        return Err(BuyError::UnknownItem);
    }
    let s = world.soldier(id).ok_or(BuyError::NoPlayer)?;
    if s.alive && !crate::rules::can_buy(world, s) {
        return Err(BuyError::NotBuyTime);
    }
    let s = world.soldier_mut(id).unwrap();
    *if kind.is_secondary() { &mut s.kit.secondary } else { &mut s.kit.primary } = kind;
    if !s.alive {
        return Ok(());
    }
    let owned = if kind.is_secondary() { s.secondary.kind } else { s.weapon.kind };
    if owned == kind {
        return Err(BuyError::AlreadyOwned);
    }
    if kind.is_secondary() {
        s.secondary = WeaponState::fitted(kind, &s.fits);
        s.using_secondary = !s.has_primary();
    } else {
        s.weapon = WeaponState::fitted(kind, &s.fits);
        s.using_secondary = false;
    }
    Ok(())
}

/// Remembers the parts for this gun. The gun in hand gets them at once on safe ground, else with the next one.
pub fn fit(world: &mut World, id: PlayerId, kind: WeaponKind, mods: Mods) -> Result<(), BuyError> {
    if Mods::EVERY.iter().any(|&m| mods.has(m) && !kind.takes(m)) || (mods.has(Mods::BARREL) && mods.has(Mods::SUPPRESSOR)) {
        return Err(BuyError::UnknownItem);
    }
    let now = world.soldier(id).is_some_and(|s| crate::rules::can_buy(world, s));
    let s = world.soldier_mut(id).ok_or(BuyError::NoPlayer)?;
    s.fits[kind as usize] = mods;
    for w in [&mut s.weapon, &mut s.secondary].into_iter().filter(|w| now && w.kind == kind) {
        w.mods = mods;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gun_is_free() {
        let mut world = World::new(1);
        let id = world.add_player("h0", false);
        world.soldier_mut(id).unwrap().alive = true;
        assert_eq!(buy_weapon(&mut world, id, WeaponKind::Minigun), Err(BuyError::UnknownItem), "it stands at the FOBs");
        assert_eq!(buy_weapon(&mut world, id, WeaponKind::Lmg), Ok(()));
        let s = world.soldier(id).unwrap();
        assert_eq!(s.held().kind, WeaponKind::Lmg);
        assert_eq!(buy_weapon(&mut world, id, WeaponKind::Lmg), Err(BuyError::AlreadyOwned));
    }
}
