//! Co-op: one to eight players, with bots in the empty places, keep a farm and its radio alive from dusk to dawn.
//! Eight waves of the dead come over the fields from both sides. Between two waves the players repair, build and pick one of
//! three upgrades. It runs offline in the client or in a room of the server.
//! `map` is the farm, `waves` who comes when, `dead` how they move and die, `jobs` the work in the yard, `ours` the bots.

pub mod dead;
pub mod jobs;
pub mod map;
mod ours;
mod waves;
pub(crate) mod wire;

use std::collections::HashMap;

use glam::Vec2;

use crate::{Bullet, DT, Event, HitZone, Input, Kit, MAX_HEALTH, Map, PlayerId, Soldier, Team, WeaponKind, WeaponState, World, emplacements, rules};
use dead::{Kind, Ways, Zombie};
use jobs::{Jobs, Load, Sentry};
pub(crate) use dead::{in_the_way, meets, torn, touches};
pub use map::{SITES, Site};

/// The map seeds that mean the farm. Battles never draw them. They differ in the last byte, one for each start.
const SEED: u64 = 0x4B49_434B_4641_5200;

pub fn here(seed: u64) -> bool {
    seed & !0xff == SEED
}

pub const WAVES: u32 = 8;
pub const PLAYERS: usize = 8;
/// Seconds between two waves, and before the first one.
pub const BUILD_SECONDS: f32 = 40.0;
/// Seconds a player lies wounded before they are out until the wave ends.
pub const BLEED_OUT: f32 = 30.0;
pub const TOP_LEVEL: u8 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Build,
    Fight,
    /// The sun is up and the relief is here.
    Won,
    Lost,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BuildKind {
    /// Sandbags. They stop the dead until enough of them are there to climb over.
    Bags,
    /// Barbed wire: slows and cuts.
    Wire,
    /// A machine gun on a tripod.
    Gun,
    Mines,
    /// A floodlight on the current of the generator.
    Lamp,
    /// The radio in the yard. When it is gone the farm is lost.
    Radio,
    /// Boards over a door. Our own people get through.
    Boards,
}

impl BuildKind {
    pub const ALL: [BuildKind; 7] = [BuildKind::Bags, BuildKind::Wire, BuildKind::Gun, BuildKind::Mines, BuildKind::Lamp, BuildKind::Radio, BuildKind::Boards];

    pub fn name(self) -> &'static str {
        ["SANDBAGS", "BARBED WIRE", "MACHINE GUN", "MINES", "FLOODLIGHT", "RADIO", "BOARDS"][self as usize]
    }

    /// Scrap for the first level. The second costs half more. A repair costs its share of the price.
    pub fn price(self) -> u32 {
        [30, 20, 60, 25, 25, 40, 20][self as usize]
    }
}

/// One of the `SITES`, by the same index.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Build {
    /// 0: only a chalk line on the ground, up to `TOP_LEVEL`.
    pub level: u8,
    /// 0..1. At 0 the level is lost.
    pub hp: f32,
    /// How far the hammer has come with the next repair or level, 0..1.
    pub work: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Perk {
    ThickCoat,
    HeavyRounds,
    QuickHands,
    DeepPockets,
    FieldMedic,
    SecondWind,
    Carpenter,
    Scavenger,
    Grenadier,
    WarmBlood,
    HotRounds,
    LightBoots,
    MachineGun,
    Marksman,
}

impl Perk {
    pub const ALL: [Perk; 14] = [
        Perk::ThickCoat,
        Perk::HeavyRounds,
        Perk::QuickHands,
        Perk::DeepPockets,
        Perk::FieldMedic,
        Perk::SecondWind,
        Perk::Carpenter,
        Perk::Scavenger,
        Perk::Grenadier,
        Perk::WarmBlood,
        Perk::HotRounds,
        Perk::LightBoots,
        Perk::MachineGun,
        Perk::Marksman,
    ];

    pub fn name(self) -> &'static str {
        [
            "THICK COAT", "HEAVY ROUNDS", "QUICK HANDS", "DEEP POCKETS", "FIELD MEDIC", "SECOND WIND", "CARPENTER", "SCAVENGER", "GRENADIER", "WARM BLOOD", "HOT ROUNDS",
            "LIGHT BOOTS", "GRANDPA'S LMG", "POACHER'S RIFLE",
        ][self as usize]
    }

    pub fn text(self) -> &'static str {
        [
            "You take a quarter less damage.",
            "Your bullets hit a fifth harder.",
            "You reload in half the time.",
            "Every kill puts three rounds in your pocket.",
            "You help mates up twice as fast, with full health.",
            "Once in each wave you get up by yourself.",
            "You build and repair twice as fast, at half the price.",
            "Your kills bring double scrap.",
            "Three more frags now and after every wave.",
            "Every kill gives you some health back.",
            "Your hits keep burning for three seconds.",
            "You move faster, with full hands too.",
            "A heavy machine gun with a full belt.",
            "A long rifle that goes through a whole row of heads.",
        ][self as usize]
    }

    /// Pickable more than once.
    pub fn stacks(self) -> bool {
        matches!(self, Perk::ThickCoat | Perk::HeavyRounds | Perk::Grenadier | Perk::WarmBlood)
    }
}

/// One of ours, player or bot.
#[derive(Clone, Debug, PartialEq)]
pub struct Farmer {
    pub id: PlayerId,
    pub perks: Vec<Perk>,
    /// The three upgrades to pick one from.
    pub offer: Option<[Perk; 3]>,
    /// Wants the next wave now.
    pub ready: bool,
    /// Bled out: back when the wave is over.
    pub out: bool,
    /// Second wind is still there in this wave.
    pub wind: bool,
    /// What they carry. With full hands nobody shoots.
    pub load: Option<Load>,
    /// Each takes health away until a medic sees to it, up to 3.
    pub bites: u8,
    /// How many of the dead have their hands on them now.
    pub held: u8,
}

/// What a player can do besides `Input`. Online it goes as `ClientMsg::Farm`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    /// Takes one of the three upgrades.
    Pick(u8),
    Ready,
    /// Another night, after the end.
    Again,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Horde {
    pub phase: Phase,
    /// From 1. Each night that is won makes the next one harder.
    pub night: u32,
    /// From 1. In `Build` the wave that comes next.
    pub wave: u32,
    /// Seconds left to build. Counts down only in `Build`.
    pub left: f32,
    /// Seconds of the whole night so far, and seconds in this phase.
    pub seconds: f32,
    pub since: f32,
    /// Shared by all: from kills and waves, for building.
    pub scrap: u32,
    pub score: u32,
    pub kills: u32,
    /// Those of this wave who have not walked onto the map yet.
    pub to_come: u32,
    pub dead: Vec<Zombie>,
    /// In step with `SITES`.
    pub builds: Vec<Build>,
    pub farmers: Vec<Farmer>,
    /// Rounds left in each mounted gun, in step with `map::POSTS`.
    pub guns: [u16; map::POSTS.len()],
    pub jobs: Jobs,
}

impl Horde {
    pub fn farmer(&self, id: PlayerId) -> Option<&Farmer> {
        self.farmers.iter().find(|f| f.id == id)
    }

    /// How often this one of ours took an upgrade.
    pub fn perk(&self, id: PlayerId, perk: Perk) -> u32 {
        self.farmer(id).map_or(0, |f| f.perks.iter().filter(|p| **p == perk).count() as u32)
    }

    /// What bites have left of the full health.
    pub fn most_health(&self, id: PlayerId) -> f32 {
        MAX_HEALTH - 25.0 * self.farmer(id).map_or(0, |f| f.bites) as f32
    }

    pub fn radio(&self) -> &Build {
        &self.builds[0]
    }

    pub fn over(&self) -> bool {
        matches!(self.phase, Phase::Won | Phase::Lost)
    }

    /// The enemy breaks something. What was built twice holds twice as long.
    fn hurt(&mut self, site: usize, amount: f32) {
        let b = &mut self.builds[site];
        if b.level == 0 {
            return;
        }
        b.hp -= amount / b.level as f32;
        if b.hp <= 0.0 {
            *b = Build::default();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Work {
    Build,
    Repair,
    Upgrade,
}

/// What E does at this site now, and its price for this farmer.
pub fn work(h: &Horde, site: usize, id: PlayerId) -> Option<(Work, u32)> {
    let (b, price) = (&h.builds[site], SITES[site].kind.price() as f32);
    let (work, price) = match b.level {
        0 => (Work::Build, price),
        _ if b.hp < 0.95 => (Work::Repair, price * 0.6 * (1.0 - b.hp)),
        TOP_LEVEL.. => return None,
        _ => (Work::Upgrade, price * 1.5),
    };
    let share = if h.perk(id, Perk::Carpenter) > 0 { 0.5 } else { 1.0 };
    Some((work, (price * share).ceil() as u32))
}

/// The site in reach of the hands.
pub fn site_at(x: f32) -> Option<usize> {
    let near = |k: &usize| (SITES[*k].x - x).abs() - SITES[*k].width * 0.5;
    (0..SITES.len()).filter(|k| near(k) < 24.0).min_by(|a, b| near(a).total_cmp(&near(b)))
}

/// E works here on what is built, so it does not man the gun.
pub fn hammers(world: &World, s: &Soldier) -> bool {
    let Some(h) = world.horde.as_deref().filter(|h| h.phase == Phase::Build) else { return false };
    s.team == Team::Red && site_at(s.pos.x).and_then(|k| work(h, k, s.id)).is_some_and(|(_, price)| price <= h.scrap)
}

/// The pits stand where they are built.
pub fn place_guns(world: &mut World) {
    let Some(h) = world.horde.as_deref() else { return };
    let built = map::PITS.map(|k| h.builds[k].level > 0);
    for (gun, built) in built.into_iter().enumerate() {
        world.emplacements[gun].x = if built { SITES[map::PITS[gun]].x } else { -9000.0 };
        if !built && let Some(i) = world.soldiers.iter().position(|s| s.mount.as_ref().is_some_and(|m| m.at as usize == gun)) {
            emplacements::leave(world, i);
        }
    }
}

/// What only the side that runs the rules needs to know.
#[derive(Default)]
pub struct Host {
    take: u8,
    /// Seconds each of ours has been on the ground.
    down: HashMap<PlayerId, f32>,
    /// Must let go of E before the hammer starts again.
    tired: Vec<PlayerId>,
    /// Must let go of E before it does something else.
    spent: Vec<PlayerId>,
    /// The hands of each of ours in the last tick.
    last: HashMap<PlayerId, Input>,
    /// Seconds until the mines of a site can go off again.
    fuse: [f32; SITES.len()],
    /// The crowds that still come in this wave, the last one first, and the one that walks in now.
    roster: Vec<waves::Crowd>,
    line: Vec<(Kind, f32)>,
    next_in: f32,
    /// Numbers the dead.
    count: u16,
    ways: Ways,
    /// Seconds since each of ours was last hurt.
    whole: HashMap<PlayerId, f32>,
    /// A sentry gun on its way to another place, by who carries it.
    lifted: HashMap<PlayerId, Sentry>,
    blasts: Vec<crate::grenades::Burst>,
    bots: ours::Plan,
}

const BOTS: [&str; 8] = ["Miller", "Carter", "Hayes", "Brooks", "Parker", "Reed", "Walker", "Cole"];
/// Bots fill the farm up to this many.
const HANDS: usize = 6;
const START_SCRAP: u32 = 90;

/// The first night, with nobody in it yet. `take` counts the starts.
pub fn host(take: u8) -> World {
    night(take, 1)
}

fn night(take: u8, night: u32) -> World {
    let mut world = World::new(SEED | take as u64);
    world.next_id += 1000 * (take as u32 + 1);
    world.freeze_left = 0.0;
    let mut builds = vec![Build::default(); SITES.len()];
    // The radio, the sandbags and the lamps.
    for k in [0, 1, 2, 9, 10] {
        builds[k] = Build { level: 1, hp: 1.0, work: 0.0 };
    }
    world.horde = Some(Box::new(Horde {
        phase: Phase::Build,
        night,
        wave: 1,
        left: BUILD_SECONDS,
        seconds: 0.0,
        since: 0.0,
        scrap: START_SCRAP,
        score: 0,
        kills: 0,
        to_come: 0,
        dead: Vec::new(),
        builds,
        farmers: Vec::new(),
        guns: Default::default(),
        jobs: Jobs::new(),
    }));
    (world.host.take, world.host.ways) = (take, map::ways(&world.map));
    for e in &mut world.emplacements {
        if let Some(w) = &mut e.gun {
            w.spare = jobs::belt(e.kind);
        }
    }
    fill(&mut world);
    world
}

/// A player who was just added walks onto the farm.
pub fn join(world: &mut World, id: PlayerId) {
    let n = world.horde.as_ref().unwrap().farmers.len();
    let s = world.soldier_mut(id).unwrap();
    s.team = Team::Red;
    if s.kit.primary == WeaponKind::Pistol {
        s.kit = Kit { primary: if s.is_bot { [WeaponKind::Lmg, WeaponKind::Rifle, WeaponKind::Smg, WeaponKind::Ak, WeaponKind::Rifle][n % 5] } else { WeaponKind::Rifle }, secondary: s.kit.secondary };
    }
    raise(world, id);
    let farmer = Farmer { id, perks: Vec::new(), offer: None, ready: false, out: false, wind: false, load: None, bites: 0, held: 0 };
    world.horde.as_mut().unwrap().farmers.push(farmer);
}

/// Puts one of ours in the yard, whole and with full pockets.
fn raise(world: &mut World, id: PlayerId) {
    let x = map::RADIO - 130.0 + (id % 5) as f32 * 55.0;
    let pos = map::ground(&world.map, x) + Vec2::Y;
    let s = world.soldier_mut(id).unwrap();
    (s.pos, s.vel, s.health, s.alive, s.new_joiner) = (pos, Vec2::ZERO, MAX_HEALTH, true, false);
    (s.bleed, s.limp, s.revive, s.recoil, s.respawn_in, s.on_stairs) = (0.0, 0.0, 0.0, 0.0, 0.0, false);
    s.weapon = WeaponState::fitted(s.kit.primary, &s.fits);
    s.secondary = WeaponState::fitted(s.kit.secondary, &s.fits);
    s.using_secondary = false;
    s.grenades = s.grenades.map(|n| n.max(1));
    world.events.push(Event::Spawned { id, pos });
}

/// Bots take the empty places and leave them again for players.
fn fill(world: &mut World) {
    let count = |bot: bool| world.soldiers.iter().filter(|s| s.team == Team::Red && s.is_bot == bot).count();
    let (humans, bots) = (count(false), count(true));
    for _ in HANDS.max(humans)..humans + bots {
        let id = world.soldiers.iter().filter(|s| s.is_bot).map(|s| s.id).max().unwrap();
        world.remove_player(id);
    }
    world.horde.as_mut().unwrap().farmers.retain(|f| world.soldiers.iter().any(|s| s.id == f.id));
    for _ in humans + bots..HANDS {
        let name = BOTS.iter().find(|n| !world.soldiers.iter().any(|s| s.name == **n)).unwrap();
        let id = world.add_player(name, true);
        join(world, id);
    }
}

pub fn act(world: &mut World, id: PlayerId, act: Act) {
    let Some(h) = world.horde.as_deref_mut() else { return };
    let over = h.over();
    let Some(f) = h.farmers.iter_mut().find(|f| f.id == id) else { return };
    match act {
        Act::Ready if h.phase == Phase::Build => f.ready = !f.ready,
        Act::Pick(k) => {
            if let Some(perk) = f.offer.and_then(|o| o.get(k as usize).copied()) {
                (f.offer, f.wind) = (None, f.wind || perk == Perk::SecondWind);
                f.perks.push(perk);
                take(world.soldier_mut(id).unwrap(), perk);
            }
        }
        Act::Again if over => again(world),
        _ => {}
    }
}

/// What an upgrade gives at once.
fn take(s: &mut Soldier, perk: Perk) {
    let gun = match perk {
        Perk::Grenadier => {
            s.grenades[0] += 3;
            return;
        }
        Perk::MachineGun => WeaponKind::Lmg,
        Perk::Marksman => WeaponKind::Sniper,
        _ => return,
    };
    s.kit.primary = gun;
    if s.alive {
        s.weapon = WeaponState::fitted(gun, &s.fits);
        s.using_secondary = false;
    }
}

/// The same people, another night.
fn again(world: &mut World) {
    let people: Vec<Soldier> = world.soldiers.iter().filter(|s| !s.is_bot).cloned().collect();
    let h = world.horde.as_deref().unwrap();
    let next = h.night + (h.phase == Phase::Won) as u32;
    let mut new = night(world.host.take.wrapping_add(1), next);
    for old in people {
        let made = new.add_player(&old.name, false);
        let s = new.soldier_mut(made).unwrap();
        (s.id, s.kit, s.fits, s.look, s.rank, s.view_delay_ticks) = (old.id, old.kit, old.fits, old.look, old.rank, old.view_delay_ticks);
        join(&mut new, old.id);
    }
    let tick = world.tick;
    *world = new;
    world.tick = tick;
}

/// Three different upgrades this farmer can still take.
fn offer(rng: &mut fastrand::Rng, f: &Farmer) -> [Perk; 3] {
    let mut open: Vec<Perk> = Perk::ALL.into_iter().filter(|p| p.stacks() || !f.perks.contains(p)).collect();
    rng.shuffle(&mut open);
    [open[0], open[1], open[2]]
}

/// After the bots have thought: what they do here, then the hands of everybody at the places of work.
pub(crate) fn steer(world: &mut World) {
    let Some(mut h) = world.horde.take() else { return };
    ours::steer(world, &mut h);
    jobs::hands(world, &mut h);
    world.horde = Some(h);
}

/// At the end of a tick.
pub(crate) fn update(world: &mut World) {
    if world.horde.is_none() {
        return;
    }
    fill(world);
    let mut h = world.horde.take().unwrap();
    h.since += DT;
    if !h.over() {
        h.seconds += DT;
    }
    // A tick without a new packet from a player goes on with the same keys, so the hands must find them as they were.
    for s in &mut world.soldiers {
        s.input = world.host.last.get(&s.id).copied().unwrap_or(s.input);
    }
    for e in &world.events {
        if let Event::Hit { victim, .. } = e {
            world.host.whole.insert(*victim, 0.0);
        }
    }
    dead::clubbed(world, &mut h);
    dead::step(world, &mut h);
    jobs::update(world, &mut h);
    yard(world, &mut h);
    build(world, &mut h);
    wounded(world, &mut h);
    dead::sweep(world, &mut h);
    world.horde = Some(h);
    // Blasts wait until the farm is back in the world.
    for b in std::mem::take(&mut world.host.blasts) {
        crate::grenades::burst(world, b);
    }
    waves::update(world);
    place_guns(world);
}

/// The yard round the radio fills pockets, and wounds close when it is quiet for a while.
fn yard(world: &mut World, h: &mut Horde) {
    let calm = h.phase != Phase::Fight;
    for s in world.soldiers.iter_mut().filter(|s| s.alive && s.team == Team::Red) {
        let rest = world.host.whole.entry(s.id).or_insert(99.0);
        *rest += DT;
        if *rest > 5.0 || calm {
            s.health += if calm { 25.0 } else { 9.0 } * DT;
        }
        s.health = s.health.min(h.most_health(s.id));
        let home = (s.pos.x - map::RADIO).abs() < 240.0;
        if home || s.is_bot || calm {
            for w in [&mut s.weapon, &mut s.secondary] {
                w.spare = w.spare.max(w.kind.full_spare());
            }
        }
        if h.farmer(s.id).is_some_and(|f| f.perks.contains(&Perk::QuickHands)) {
            for w in [&mut s.weapon, &mut s.secondary].into_iter().filter(|w| w.reload_left > DT * 3.0) {
                w.reload_left -= DT;
            }
        }
    }
    // The guns of the fallen would lie knee deep, and E is needed for other things.
    let extra = world.drops.len().saturating_sub(5);
    world.drops.drain(..extra);
}

/// Hammers, and what wire and mines do to those who walk into them.
fn build(world: &mut World, h: &mut Horde) {
    let mut busy = [false; SITES.len()];
    world.host.tired.retain(|id| world.soldiers.iter().any(|s| s.id == *id && s.input.use_key));
    for i in 0..world.soldiers.len() {
        let s = &world.soldiers[i];
        let hands = s.alive && s.team == Team::Red && s.grounded && s.input.use_key && s.input.move_x == 0 && s.mount.is_none() && (s.pos.y - world.map.ground_height(s.pos.x)).abs() < 30.0;
        if !hands || h.over() || world.host.tired.contains(&s.id) || rules::patient_of(world, s).is_some() {
            continue;
        }
        let Some(k) = site_at(s.pos.x) else { continue };
        let Some((what, price)) = work(h, k, s.id).filter(|(_, price)| *price <= h.scrap) else { continue };
        busy[k] = true;
        let seconds = if what == Work::Repair { 1.2 } else { 2.0 };
        h.builds[k].work += DT / seconds * if h.perk(s.id, Perk::Carpenter) > 0 { 2.0 } else { 1.0 };
        if h.builds[k].work >= 1.0 {
            h.scrap -= price;
            let level = h.builds[k].level + (what != Work::Repair) as u8;
            h.builds[k] = Build { level, hp: 1.0, work: 0.0 };
            world.host.tired.push(s.id);
        }
    }
    for (b, _) in h.builds.iter_mut().zip(busy).filter(|(_, busy)| !busy) {
        b.work = (b.work - DT * 0.7).max(0.0);
    }
    for k in 0..SITES.len() {
        world.host.fuse[k] -= DT;
        let site = SITES[k];
        if h.builds[k].level == 0 {
            continue;
        }
        // The wire is in `dead`, where it also slows them.
        if site.kind == BuildKind::Mines && world.host.fuse[k] <= 0.0 {
            let on = |z: &&Zombie| z.mind.floor == 0 && (z.pos.x - site.x).abs() < site.width * 0.5;
            if let Some(at) = h.dead.iter().find(on).map(|z| z.pos) {
                world.host.fuse[k] = 0.7;
                h.hurt(k, 0.14);
                world.host.blasts.push(crate::grenades::Burst { pos: at + Vec2::Y * 5.0, kind: crate::Boom::Mine, radius: 170.0, damage: 210.0, owner: 0, team: Some(Team::Red), weapon: None });
            }
        }
    }
}

/// Ours on the ground: helped up by a mate, or out until the wave is over.
fn wounded(world: &mut World, h: &mut Horde) {
    for (by, id) in rules::revivals(world) {
        if h.perk(by, Perk::FieldMedic) > 0 && let Some(d) = world.soldier_mut(id) {
            d.revive += DT / rules::REVIVE_SECONDS;
        }
    }
    for f in &mut h.farmers {
        let Some(i) = world.soldiers.iter().position(|s| s.id == f.id) else { continue };
        // Three pairs of hands pull anybody off a gun.
        if f.held >= 3 {
            emplacements::leave(world, i);
        }
        let s = &mut world.soldiers[i];
        if s.alive {
            if world.host.down.remove(&s.id).is_some() {
                // The gun of the fallen is among the first things to be cleared away.
                if !s.has_primary() {
                    s.weapon = WeaponState::fitted(s.kit.primary, &s.fits);
                    s.using_secondary = false;
                }
                world.host.whole.insert(s.id, 0.0);
            }
            continue;
        }
        let down = world.host.down.entry(s.id).or_insert(0.0);
        if s.revive == 0.0 {
            *down += DT;
        }
        s.respawn_in = (BLEED_OUT - *down).max(0.0);
        if *down > BLEED_OUT {
            // Nobody can help this one up now.
            (f.out, s.new_joiner) = (true, true);
        } else if f.wind && *down > 2.5 {
            f.wind = false;
            (s.alive, s.health, s.revive, s.respawn_in) = (true, MAX_HEALTH * 0.6, 0.0, 0.0);
            world.events.push(Event::Spawned { id: s.id, pos: s.pos });
        }
    }
}

/// Share of a blast.
pub(crate) fn blast(world: &World, i: usize) -> f32 {
    match &world.horde {
        Some(h) if world.soldiers[i].team == Team::Red => 0.55 * 0.75f32.powi(h.perk(world.soldiers[i].id, Perk::ThickCoat) as i32),
        _ => 1.0,
    }
}

/// What one player gets to know: only their own upgrades, and only at the radio who comes next.
pub fn seen_by(h: &Horde, id: PlayerId) -> Horde {
    let farmers = h.farmers.iter().map(|f| Farmer { offer: f.offer.filter(|_| f.id == id), ..f.clone() }).collect();
    let news = h.jobs.news.filter(|_| h.jobs.of(id) == Some(jobs::Station::Radio));
    Horde { farmers, jobs: Jobs { news, ..h.jobs.clone() }, ..h.clone() }
}

/// What the farm does to the steps of a soldier: a gunner keeps to the field of the gun, hands at work stay where they are,
/// a load and the grip of the dead slow down. Clients predict their own soldier with it.
pub(crate) fn stride(h: Option<&Horde>, map: &Map, s: &mut Soldier) {
    let Some(h) = h.filter(|_| s.alive) else { return };
    if let Some(m) = &s.mount {
        map::field(m.at as usize, &mut s.facing, &mut s.aim_angle);
        return;
    }
    if let Some(station) = h.jobs.of(s.id) {
        (s.pos, s.vel, s.grounded) = (map::ground(map, station.x()), Vec2::ZERO, true);
        return;
    }
    let Some(f) = h.farmer(s.id).filter(|_| s.grounded) else { return };
    let grip = (0.3 * f.held as f32).min(0.85);
    let more = if f.perks.contains(&Perk::LightBoots) { 0.15 } else { 0.0 } - if f.load.is_some() { 0.22 } else { 0.0 } - grip;
    if more == 0.0 {
        return;
    }
    let step = s.vel.x * DT * more;
    let chest = s.pos + Vec2::Y * 20.0;
    if more < 0.0 || map.raycast(chest, chest + Vec2::X * (step + step.signum() * 14.0)).is_none() {
        s.pos.x += step;
    }
}
