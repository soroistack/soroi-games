//! Online the server answers a click only after a whole round trip. The player's own gun does not wait for that: the
//! flash, the sound, the kick and the bullet start here at once. Only the server decides what was hit.

use kickback_sim::{
    Bullet, DT, Event, Input, PlayerId, Vec2, WeaponKind, World,
    combat::{self, Flight},
};

use crate::struck::Touch;

/// Seconds the server has to confirm a shot. After that it did not count it.
const WAIT: f32 = 0.7;
/// A bullet hole of the server this close to one drawn here is the same one.
const SAME_HOLE: f32 = 110.0;
/// Far above the numbers the server gives its bullets.
const OWN_IDS: u32 = 0x8000_0000;

#[derive(Default)]
pub struct OwnShots {
    kind: Option<WeaponKind>,
    cooldown: f32,
    held: bool,
    recoil: f32,
    /// The age of each shot that the server has not confirmed yet.
    waiting: Vec<f32>,
    /// Where own bullets hit a wall here, and how long ago.
    holes: Vec<(Vec2, f32)>,
    bullets: Vec<Bullet>,
    /// Where they met an enemy since the last look.
    pub touched: Vec<Touch>,
    count: u32,
}

impl OwnShots {
    /// The kick so far, for the tick to come.
    pub fn recoil(&self) -> f32 {
        self.recoil
    }

    /// Fires and flies on for one tick. The soldier has moved and turned already.
    pub fn step(&mut self, world: &mut World, id: PlayerId, input: Option<Input>, out: &mut Vec<Event>) {
        for age in &mut self.waiting {
            *age += DT;
        }
        self.waiting.retain(|age| *age < WAIT);
        self.holes.iter_mut().for_each(|h| h.1 += DT);
        self.holes.retain(|h| h.1 < WAIT);
        self.recoil *= (-combat::RECOIL_FADE * DT).exp();
        if self.cooldown > 0.0 {
            self.cooldown -= DT;
        }
        if let (Some(s), Some(input)) = (world.soldier(id).filter(|s| s.alive), input) {
            let gun = s.held();
            let stats = gun.stats();
            if self.kind.replace(gun.kind).is_some_and(|k| k != gun.kind) {
                self.cooldown = self.cooldown.max(gun.kind.draw_seconds());
            }
            let pressed = !std::mem::replace(&mut self.held, input.fire) && input.fire;
            // What has to warm up first, and what flies as a grenade, waits for the server.
            let simple = stats.blast.is_none() && !matches!(gun.kind, WeaponKind::Tools | WeaponKind::Minigun);
            let free = !s.hands_busy() && s.holding.is_none() && !input.use_key && world.freeze_left <= 0.0 && !world.staged();
            let loaded = gun.ammo as usize > self.waiting.len() && (gun.reload_left <= 0.0 || gun.kind.shell_fed() && pressed);
            if simple && free && loaded && self.cooldown <= 1e-4 && if stats.automatic { input.fire } else { pressed } {
                self.cooldown += stats.fire_interval;
                self.waiting.push(0.0);
                let (muzzle, dir, weapon) = (s.muzzle(), s.aim_dir(), gun.kind);
                self.fire(world, id, muzzle, dir);
                out.push(Event::Shot { shooter: id, muzzle, dir, weapon });
            }
        } else {
            (self.kind, self.recoil) = (None, 0.0);
            self.held = input.is_some_and(|i| i.fire);
        }
        self.bullets.retain_mut(|b| {
            let flight = combat::fly(world, b);
            match flight {
                Flight::Wall(normal) => {
                    self.holes.push((b.pos, 0.0));
                    out.push(Event::Impact { pos: b.pos, normal, weapon: b.kind });
                }
                Flight::Man => self.touched.push(Touch { pos: b.pos, dir: b.vel.normalize_or_zero() }),
                Flight::On | Flight::Gone => {}
            }
            flight == Flight::On
        });
        if let Some(s) = world.soldier_mut(id) {
            let gun = if s.using_secondary { &mut s.secondary } else { &mut s.weapon };
            gun.cooldown = self.cooldown;
        }
        world.bullets.retain(|b| b.id < OWN_IDS);
        world.bullets.extend(self.bullets.iter().cloned());
    }

    fn fire(&mut self, world: &World, id: PlayerId, muzzle: Vec2, dir: Vec2) {
        let Some(s) = world.soldier(id) else { return };
        let stats = s.held().stats();
        let (spread, kick) = combat::steadiness(&world.map, s);
        self.recoil = (self.recoil + stats.kick * kick).min(combat::MAX_RECOIL);
        for _ in 0..stats.pellets * stats.blast.is_none() as u8 {
            let turn = (fastrand::f32() * 2.0 - 1.0) * stats.spread * spread;
            self.count += 1;
            self.bullets.push(Bullet {
                id: OWN_IDS + self.count,
                owner: id,
                team: s.team,
                kind: s.held().kind,
                pos: muzzle,
                vel: Vec2::from_angle(turn).rotate(dir) * stats.bullet_speed,
                damage: 0.0,
                life: 3.0,
                full_for: 1.0,
                view_delay_ticks: 0,
            });
        }
    }

    /// Whether an event of the server is news. What was shown here already is not.
    pub fn news(&mut self, world: &World, id: PlayerId, event: &Event) -> bool {
        match *event {
            Event::Shot { shooter, muzzle, dir, .. } if shooter == id => {
                let known = !self.waiting.is_empty();
                if known {
                    self.waiting.remove(0);
                } else {
                    self.fire(world, id, muzzle, dir);
                }
                !known
            }
            Event::Impact { pos, .. } => match self.holes.iter().position(|h| h.0.distance(pos) < SAME_HOLE) {
                Some(i) => {
                    self.holes.swap_remove(i);
                    false
                }
                None => true,
            },
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_fires_at_once_and_the_answer_of_the_server_does_not_fire_again() {
        let mut world = World::new(7);
        world.freeze_left = 0.0;
        let id = world.add_player("me", false);
        let up = Vec2::new(4680.0, world.map.ground_height(4680.0) + 400.0);
        let s = world.soldier_mut(id).unwrap();
        (s.alive, s.grounded, s.pos) = (true, true, up);
        s.weapon = kickback_sim::WeaponState::new(WeaponKind::Rifle);
        s.using_secondary = false;
        let mut own = OwnShots::default();
        let trigger = Some(Input { fire: true, ..Input::default() });
        let mut shots = Vec::new();
        let mut ticks = Vec::new();
        for tick in 0..12 {
            let mut out = Vec::new();
            own.step(&mut world, id, trigger, &mut out);
            if let Some(shot) = out.into_iter().find(|e| matches!(e, Event::Shot { .. })) {
                shots.push(shot);
                ticks.push(tick);
            }
        }
        assert_eq!(ticks, [0, 6], "the first tick of the click, then the rate of the rifle");
        assert_eq!(world.bullets.len(), 2);
        assert!(shots.iter().all(|e| !own.news(&world, id, e)), "the server only confirms them");
        assert!(own.news(&world, id, &shots[0]), "a shot nobody showed yet");

        let foe = world.add_player("foe", true);
        let team = world.soldier(id).unwrap().team.other();
        let f = world.soldier_mut(foe).unwrap();
        (f.alive, f.team, f.pos) = (true, team, up + Vec2::X * 400.0);
        let mut own = OwnShots::default();
        let s = world.soldier_mut(id).unwrap();
        (s.facing, s.aim_angle) = (1.0, 0.0);
        for _ in 0..40 {
            own.step(&mut world, id, trigger, &mut Vec::new());
        }
        assert!(own.touched.iter().any(|t| (t.pos.x - up.x - 400.0).abs() < 40.0), "a sign at once where it met an enemy");

        world.soldier_mut(id).unwrap().weapon = kickback_sim::WeaponState::new(WeaponKind::Pistol);
        let mut own = OwnShots::default();
        let mut clicks = 0;
        for tick in 0..80 {
            let mut out = Vec::new();
            let input = Input { fire: (tick + 1) % 45 < 5, ..Input::default() };
            own.step(&mut world, id, Some(input), &mut out);
            clicks += out.iter().filter(|e| matches!(e, Event::Shot { .. })).count();
        }
        assert_eq!(clicks, 2, "each click of a pistol fires");
    }
}
