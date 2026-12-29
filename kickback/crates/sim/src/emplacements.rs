//! Fixed machine guns: one in each trench line and some at upstairs windows. E next to one mans it, E again leaves it.
//! While manned the gun moves into the soldier, so `Soldier::held` and everything that reads it see that gun.

use crate::{Event, Map, Vec2, WeaponKind, WeaponState, World, map::FOBS};

/// How far from the gun a soldier may stand to man it.
pub const MAN_REACH: f32 = 45.0;
/// From the middle of the line to the gun in the bay toward the enemy.
const SPOT: f32 = 250.0;
/// Guns of the trench lines. After them come the ones at the windows.
pub const COUNT: usize = FOBS;
pub const MOST: usize = COUNT + 4;

#[derive(Clone, Debug)]
pub struct Emplacement {
    pub kind: WeaponKind,
    pub x: f32,
    /// Where the feet stand at a gun high up in a building, and how much higher the gunner sits, to see over the sill.
    pub spot: Option<(Vec2, f32)>,
    /// The gun while nobody mans it. It keeps its heat and magazine between crews.
    pub gun: Option<WeaponState>,
}

impl Emplacement {
    pub fn pos(&self, map: &Map) -> Vec2 {
        if self.x < 0.0 {
            return Vec2::new(self.x, -1e5);
        }
        self.spot.map_or_else(|| Vec2::new(self.x, map.ground_height(self.x)), |s| s.0)
    }
}

/// The gun a soldier mans and which emplacement it belongs to.
#[derive(Clone, Debug)]
pub struct Mount {
    pub at: u8,
    pub gun: WeaponState,
}

pub fn build(map: &Map) -> Vec<Emplacement> {
    if crate::horde::here(map.seed) {
        return crate::horde::map::guns(map);
    }
    let nest = |f: &Vec2| Emplacement { kind: WeaponKind::Lmg, x: f.x + if f.x < map.width * 0.5 { SPOT } else { -SPOT }, spot: None, gun: Some(WeaponState::new(WeaponKind::Lmg)) };
    map.fobs.iter().map(nest).chain(upstairs(map)).collect()
}

/// A machine gun at an upstairs window behind each trench. It looks toward the middle.
fn upstairs(map: &Map) -> impl Iterator<Item = Emplacement> {
    let middle = map.width * 0.5;
    map.fobs.iter().filter_map(move |f| {
        let window = |b: &crate::map::Building| {
            let (lo, hi) = b.backdrop;
            Vec2::new(if f.x < middle { hi.x - 34.0 } else { lo.x + 34.0 }, b.levels[1])
        };
        let near = |p: &Vec2| (p.x - f.x).abs();
        let at = map.buildings.iter().filter(|b| b.storeys > 1).map(window).filter(|p| near(p) < 1000.0 && (p.x < f.x) == (f.x < middle) && floor_at(map, *p)).min_by(|a, b| near(a).total_cmp(&near(b)))?;
        let kind = WeaponKind::Lmg;
        Some(Emplacement { kind, x: at.x, spot: Some((at, 26.0)), gun: Some(WeaponState::new(kind)) })
    })
}

pub(crate) fn floor_at(map: &Map, at: Vec2) -> bool {
    map.floor_ray(at + Vec2::Y * 20.0, at - Vec2::Y * 14.0).is_some()
}

/// A gun high up is gone when the floor under it is.
pub(crate) fn settle(world: &mut World) {
    for k in 0..world.emplacements.len() {
        let Some((at, _)) = world.emplacements[k].spot else { continue };
        let stands = floor_at(&world.map, at);
        world.emplacements[k].x = if stands { at.x } else { -9000.0 };
        if !stands && let Some(i) = world.soldiers.iter().position(|s| s.mount.as_ref().is_some_and(|m| m.at as usize == k)) {
            leave(world, i);
        }
    }
}

/// Puts a manned gun back, as when its crew dies or leaves.
pub fn leave(world: &mut World, i: usize) {
    if let Some(m) = world.soldiers[i].mount.take() {
        world.emplacements[m.at as usize].gun = Some(m.gun);
    }
}

pub fn step(world: &mut World) {
    settle(world);
    for i in 0..world.soldiers.len() {
        // Outside the farm there is always another belt at the gun.
        if world.horde.is_none()
            && let Some(m) = &mut world.soldiers[i].mount
            && m.gun.spare == 0
        {
            m.gun.spare = m.gun.kind.full_spare();
        }
        let s = &world.soldiers[i];
        if !(s.input.use_key && !s.prev_input.use_key) || !s.alive || s.climb.is_some() {
            continue;
        }
        if s.mount.is_some() {
            leave(world, i);
            continue;
        }
        // E also picks up guns and revives. Those win when one is in reach.
        let busy = crate::rules::patient_of(world, s).is_some()
            || crate::horde::hammers(world, s)
            || world.drops.iter().any(|d| d.pos.distance(s.pos + Vec2::Y * 10.0) < crate::drops::PICKUP_REACH);
        let near = |e: &Emplacement| e.gun.is_some() && e.pos(&world.map).distance(s.pos) < MAN_REACH;
        let Some(at) = world.emplacements.iter().position(near).filter(|_| s.grounded && !busy && !s.hands_busy()) else { continue };
        let pos = world.emplacements[at].pos(&world.map);
        let mut gun = world.emplacements[at].gun.take().expect("near() checked it");
        // On the farm somebody has to bring the belts.
        if world.horde.is_none() {
            gun.spare = gun.kind.full_spare();
        }
        let pos = pos + Vec2::Y * world.emplacements[at].spot.map_or(0.0, |s| s.1);
        let s = &mut world.soldiers[i];
        (s.pos, s.vel, s.holding, s.prone, s.crouching) = (pos, Vec2::ZERO, None, false, false);
        s.mount = Some(Mount { at: at as u8, gun });
        world.events.push(Event::GunPickedUp { id: s.id });
    }
}
