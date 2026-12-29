//! The work round the yard, for everybody who does not stand at a wall: the
//! generator for lamps and sentry guns, the store, the bench, the radio and the medic. Each is played with the hands and
//! shows its own crew something the others can not see. Things are carried from one to the other, one at a time.

use glam::Vec2;

use super::{
    dead::{Kind, News, What},
    *,
};
use crate::Input;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Station {
    Medic,
    Radio,
    Power,
    Store,
    Bench,
}

impl Station {
    /// In enum order, so `station as usize` indexes it.
    pub const ALL: [Station; 5] = [Station::Medic, Station::Radio, Station::Power, Station::Store, Station::Bench];

    pub fn name(self) -> &'static str {
        ["MEDIC", "RADIO SET", "GENERATOR", "AMMO STORE", "WORKBENCH"][self as usize]
    }

    /// What there is to do, in one line.
    pub fn task(self) -> &'static str {
        [
            "Stitch bites and pack medkits",
            "Hear who comes next, call supplies",
            "Pour fuel and start the engine",
            "Pack belts for the guns",
            "Make boards, sentry guns and gears",
        ][self as usize]
    }

    pub const fn x(self) -> f32 {
        [4250.0, 4595.0, 4680.0, 4860.0, 5010.0][self as usize]
    }
}

/// What one pair of hands can carry.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Load {
    Belts,
    Fuel,
    Medkit,
    Boards,
    Gears,
    Sentry,
}

impl Load {
    pub const ALL: [Load; 6] = [Load::Belts, Load::Fuel, Load::Medkit, Load::Boards, Load::Gears, Load::Sentry];

    pub fn name(self) -> &'static str {
        ["AMMO BELTS", "FUEL CAN", "MEDKIT", "BOARDS", "GEARS", "SENTRY GUN"][self as usize]
    }

    /// Where it has to go.
    pub fn goes(self) -> &'static str {
        [
            "Bring it to a mounted gun or a sentry gun",
            "Bring it to the generator",
            "Bring it to a mate who is hurt or down",
            "Build or repair one thing with it",
            "Bring it to a sentry gun",
            "Put it down where it sees far",
        ][self as usize]
    }
}

/// What the bench makes, and the scrap for it.
pub const MAKES: [(Load, u32); 3] = [(Load::Boards, 12), (Load::Sentry, 60), (Load::Gears, 35)];
/// How many good strokes a job at each station takes.
pub const STROKES: [u8; 5] = [3, 0, 3, 2, 4];

/// The hands at one station. What the fields mean depends on the station.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Crew {
    /// 0 when nobody is there.
    pub who: PlayerId,
    /// Drives the needle. Radio: seconds on the right frequency. Generator with a can
    /// in the hands: how much of it is poured out.
    pub clock: f32,
    /// What to make. Radio: 0 listens, 1 calls supplies.
    pub pick: u8,
    /// Radio: the dial. Generator: how far the can is tilted. Bench: 1 when it is paid.
    pub part: f32,
    /// Good strokes so far. Radio: counts the messages.
    pub step: u8,
}

/// The needle swings over and back in this many seconds.
const SWING: f32 = 1.7;
/// Half the width of the green part.
pub const GREEN: f32 = 0.12;

/// Where the needle stands, 0..1.
pub fn needle(clock: f32) -> f32 {
    1.0 - (2.0 * (clock.max(0.0) / SWING).fract() - 1.0).abs()
}

/// The middle of the green part. It jumps with every good stroke.
pub fn green(station: Station, step: u8) -> f32 {
    0.2 + 0.6 * (step as f32 * 0.618 + station as usize as f32 * 0.37).fract()
}

pub const TOP_SENTRY: u8 = 3;
pub const SENTRY_BELT: u16 = 220;

/// Rounds that one load of belts brings to a mounted gun.
pub fn belt(gun: WeaponKind) -> u16 {
    if gun == WeaponKind::Minigun { 320 } else { 170 }
}

pub const MOST_SENTRIES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sentry {
    pub at: Vec2,
    pub facing: f32,
    /// From 1. Gears from the bench make it faster and rarer to jam.
    pub level: u8,
    pub ammo: u16,
    pub hp: f32,
    pub jam: bool,
    /// Drives the lamp of a jammed one.
    pub clock: f32,
    pub aim: f32,
    /// Only for the side that runs the rules.
    pub(super) cool: f32,
    pub(super) prey: Option<u16>,
}

impl Sentry {
    pub(super) fn new(at: Vec2, facing: f32) -> Sentry {
        Sentry { at, facing, level: 1, ammo: SENTRY_BELT, hp: 1.0, jam: false, clock: 0.0, aim: 0.0, cool: 0.0, prey: None }
    }

    /// The bolt comes free only while the lamp is on.
    pub fn lit(&self) -> bool {
        (self.clock * 0.85).fract() < 0.34 && self.clock >= 0.0
    }

    pub fn muzzle(&self) -> Vec2 {
        self.at + Vec2::Y * 30.0 + Vec2::from_angle(self.aim) * 22.0
    }
}

/// A load that somebody put down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pile {
    pub load: Load,
    pub at: Vec2,
}

/// Who comes next, as the radio hears it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub side: f32,
    pub count: u8,
    pub worst: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Jobs {
    /// By `Station as usize`.
    pub crews: [Crew; 5],
    /// In the store: belts and cans of fuel, by `Load as usize`.
    pub stock: [u8; 2],
    /// The tank of the generator, 0..1.
    pub fuel: f32,
    pub on: bool,
    /// How hot the engine is, 0..1. At 1 it stops.
    pub strain: f32,
    pub sentries: Vec<Sentry>,
    pub piles: Vec<Pile>,
    /// Only the crew of the radio gets to read it.
    pub news: Option<Report>,
    /// Supplies were asked for in this wave, and seconds until they land.
    pub called: bool,
    pub drop_in: f32,
}

pub(super) const FIRST_STOCK: [u8; 2] = [5, 2];
const SUPPLIES: [u8; 2] = [4, 1];
const SUPPLY_SECONDS: f32 = 14.0;
const MOST_PILES: usize = 12;
/// How near the hands must be to a station or to a thing.
pub const HANDS_REACH: f32 = 32.0;

impl Jobs {
    pub(super) fn new() -> Jobs {
        Jobs {
            crews: Default::default(),
            stock: FIRST_STOCK,
            fuel: 0.6,
            on: true,
            strain: 0.0,
            sentries: Vec::new(),
            piles: Vec::new(),
            news: None,
            called: false,
            drop_in: 0.0,
        }
    }

    /// The station this one works at.
    pub fn of(&self, id: PlayerId) -> Option<Station> {
        Station::ALL.into_iter().find(|s| self.crews[*s as usize].who == id && id != 0)
    }

    pub fn crew(&self, station: Station) -> &Crew {
        &self.crews[station as usize]
    }

    /// Where the dial of the radio must stand now. The station drifts a little.
    pub fn frequency(&self, wave: u32, seconds: f32) -> f32 {
        let c = self.crew(Station::Radio);
        let base = (wave as f32 * 0.381 + c.step as f32 * 0.618 + c.pick as f32 * 0.27).fract();
        0.12 + 0.76 * base + 0.03 * (seconds * 0.6).sin()
    }

    fn leave(&mut self, id: PlayerId) {
        for (k, c) in self.crews.iter_mut().enumerate().filter(|(_, c)| c.who == id) {
            // A paid piece of work waits on the bench.
            let keeps = k == Station::Radio as usize || c.part > 0.0 && k == Station::Bench as usize;
            *c = if keeps { Crew { who: 0, ..*c } } else { Crew::default() };
        }
    }
}

/// Within this of the right frequency the radio hears it.
pub const TUNED: f32 = 0.035;
/// Seconds on it until the message is through.
pub const LISTEN: f32 = 3.0;

fn say(world: &mut World, what: What, id: PlayerId, pos: Vec2) {
    world.events.push(Event::Farm(News { what, id, kind: Kind::Walker, lost: 0, pos, dir: 1.0 }));
}

/// Reads the hands of all of ours: E at a station, a load or a sentry gun, then the keys of the station. What is used up here
/// is taken out of the input, so nobody walks or shoots with it.
pub(super) fn hands(world: &mut World, h: &mut Horde) {
    // Whoever left the game leaves the place free.
    for k in 0..h.jobs.crews.len() {
        let who = h.jobs.crews[k].who;
        if who != 0 && h.farmer(who).is_none() {
            h.jobs.leave(who);
        }
    }
    for i in 0..world.soldiers.len() {
        let s = &world.soldiers[i];
        if s.team != Team::Red {
            continue;
        }
        let (id, raw, at) = (s.id, s.input, s.pos);
        let delay = s.view_delay_ticks as f32 * DT;
        let was = world.host.last.insert(id, raw).unwrap_or_default();
        if !s.alive {
            h.jobs.leave(id);
            if let Some(load) = h.farmers.iter_mut().find(|f| f.id == id).and_then(|f| f.load.take()) {
                lay(h, load, at);
            }
            continue;
        }
        if !raw.use_key {
            world.host.spent.retain(|x| *x != id);
        }
        let press = raw.use_key && !was.use_key;
        let mut input = raw;
        if let Some(k) = h.jobs.of(id) {
            if press || (at.x - k.x()).abs() > 60.0 || h.over() {
                // A can that was opened does not last for later.
                if k == Station::Power && h.jobs.crew(k).clock > 0.15
                    && let Some(f) = h.farmers.iter_mut().find(|f| f.id == id)
                {
                    f.load = None;
                }
                h.jobs.leave(id);
                world.host.spent.push(id);
            } else {
                play(world, h, k, i, &raw, &was, delay);
            }
            input = Input { aim: raw.aim, ..Input::default() };
        } else if press && !h.over() && take_or_give(world, h, i) {
            world.host.spent.push(id);
        }
        if world.host.spent.contains(&id) {
            input.use_key = false;
        }
        if h.farmer(id).is_some_and(|f| f.load.is_some()) {
            input = Input { aim: input.aim, move_x: input.move_x, jump: input.jump, crouch: input.crouch, use_key: input.use_key, ..Input::default() };
        }
        world.soldiers[i].input = input;
    }
}

fn lay(h: &mut Horde, load: Load, at: Vec2) {
    if h.jobs.piles.len() >= MOST_PILES {
        h.jobs.piles.remove(0);
    }
    h.jobs.piles.push(Pile { load, at });
}

fn give(h: &mut Horde, id: PlayerId, load: Load) {
    if let Some(f) = h.farmers.iter_mut().find(|f| f.id == id) {
        f.load = Some(load);
    }
}

/// E was pressed. True when it did something here, so it does not also pick up a gun or man one.
fn take_or_give(world: &mut World, h: &mut Horde, i: usize) -> bool {
    let s = &world.soldiers[i];
    if !s.grounded || s.mount.is_some() || s.hands_busy() {
        return false;
    }
    let (id, at) = (s.id, s.pos);
    if let Some(load) = h.farmer(id).and_then(|f| f.load) {
        if !deliver(world, h, i, load) {
            // What stands there already is full, or there is no place for it: it goes to the ground.
            lay(h, load, at);
        }
        let pours = load == Load::Fuel && h.jobs.of(id) == Some(Station::Power);
        if !pours && let Some(f) = h.farmers.iter_mut().find(|f| f.id == id) {
            f.load = None;
        }
        return true;
    }
    if rules::patient_of(world, s).is_some() {
        return false;
    }
    if let Some(k) = h.jobs.sentries.iter().position(|q| q.at.distance(at) < HANDS_REACH) {
        let q = &mut h.jobs.sentries[k];
        if q.jam {
            let free = q.lit();
            (q.jam, q.clock) = (!free, if free { 0.0 } else { -0.8 });
            say(world, if free { What::Done } else { What::Slip }, id, at);
            return true;
        }
        if h.phase == Phase::Build {
            let q = h.jobs.sentries.remove(k);
            world.host.lifted.insert(id, q);
            give(h, id, Load::Sentry);
            return true;
        }
    }
    // The nearer one of a load on the ground and a free place of work.
    let desk = Station::ALL.into_iter().filter(|k| h.jobs.crew(*k).who == 0).map(|k| (at.x - k.x()).abs()).fold(HANDS_REACH, f32::min);
    if let Some(k) = h.jobs.piles.iter().position(|p| p.at.distance(at) < desk) {
        let load = h.jobs.piles.remove(k).load;
        give(h, id, load);
        return true;
    }
    if (at.y - world.map.ground_height(at.x)).abs() > 30.0 {
        return false;
    }
    if (at.x - map::FUEL).abs() < HANDS_REACH && h.jobs.stock[Load::Fuel as usize] > 0 {
        h.jobs.stock[Load::Fuel as usize] -= 1;
        give(h, id, Load::Fuel);
        return true;
    }
    let near = Station::ALL.into_iter().find(|k| (at.x - k.x()).abs() < HANDS_REACH && h.jobs.crew(*k).who == 0);
    let Some(k) = near else { return false };
    h.jobs.crews[k as usize].who = id;
    true
}

/// True when the load found its place. A can of fuel stays in the hands until it is poured.
fn deliver(world: &mut World, h: &mut Horde, i: usize, load: Load) -> bool {
    let s = &world.soldiers[i];
    let (id, at, facing) = (s.id, s.pos, s.facing);
    let level = (at.y - world.map.ground_height(at.x)).abs() < 30.0;
    let sentry = h.jobs.sentries.iter().position(|q| q.at.distance(at) < HANDS_REACH + 10.0);
    let done = match load {
        Load::Belts => {
            let gun = (0..world.emplacements.len()).find(|&g| world.emplacements[g].pos(&world.map).distance(at) < 62.0);
            if let Some(g) = gun {
                let belt = belt(world.emplacements[g].kind);
                let more = |w: &mut WeaponState| w.spare = (w.spare + belt).min(belt * 3);
                if let Some(w) = world.emplacements[g].gun.as_mut() {
                    more(w);
                } else if let Some(m) = world.soldiers.iter_mut().filter_map(|s| s.mount.as_mut()).find(|m| m.at as usize == g) {
                    more(&mut m.gun);
                }
            } else if let Some(k) = sentry {
                h.jobs.sentries[k].ammo = (h.jobs.sentries[k].ammo + SENTRY_BELT).min(SENTRY_BELT * 2);
            }
            gun.is_some() || sentry.is_some()
        }
        Load::Gears => {
            let fits = sentry.filter(|&k| h.jobs.sentries[k].level < TOP_SENTRY);
            if let Some(k) = fits {
                let q = &mut h.jobs.sentries[k];
                (q.level, q.hp, q.jam) = (q.level + 1, 1.0, false);
            }
            fits.is_some()
        }
        Load::Fuel => {
            let c = &mut h.jobs.crews[Station::Power as usize];
            if level && (at.x - Station::Power.x()).abs() < 45.0 && (c.who == 0 || c.who == id) {
                *c = Crew { who: id, ..Crew::default() };
                return true;
            }
            false
        }
        Load::Medkit => {
            let most = |id: PlayerId| h.most_health(id);
            let hurt = |s: &&Soldier| s.team == Team::Red && !s.new_joiner && (!s.alive || s.health < most(s.id) || h.farmer(s.id).is_some_and(|f| f.bites > 0));
            let reach = |s: &&Soldier| s.pos.distance(at) < 55.0;
            // A mate first, then the one who carries it.
            let to = world.soldiers.iter().filter(|s| s.id != id).filter(reach).filter(hurt).min_by_key(|s| s.alive).or_else(|| world.soldiers.iter().find(|s| s.id == id).filter(hurt)).map(|s| s.id);
            if let Some(to) = to {
                heal(world, h, to);
            }
            to.is_some()
        }
        Load::Boards => {
            let site = site_at(at.x).filter(|_| level);
            if let Some(k) = site {
                let b = h.builds[k];
                let up = if b.level == 0 || b.hp > 0.9 { 1 } else { 0 };
                h.builds[k] = Build { level: (b.level + up).min(TOP_LEVEL), hp: 1.0, work: 0.0 };
            }
            site.is_some()
        }
        Load::Sentry => {
            let free = h.jobs.sentries.len() < MOST_SENTRIES && !h.jobs.sentries.iter().any(|q| q.at.distance(at) < 60.0);
            if free {
                let kept = world.host.lifted.remove(&id);
                h.jobs.sentries.push(Sentry { at, facing, ..kept.unwrap_or(Sentry::new(at, facing)) });
            }
            free
        }
    };
    if done {
        say(world, What::Done, id, at);
    }
    done
}

/// Closes wounds and bites, and gets the fallen back up.
fn heal(world: &mut World, h: &mut Horde, id: PlayerId) {
    if let Some(f) = h.farmers.iter_mut().find(|f| f.id == id) {
        (f.bites, f.out) = (0, false);
    }
    let Some(s) = world.soldier_mut(id) else { return };
    let rose = !s.alive;
    (s.alive, s.health, s.bleed, s.limp, s.revive, s.respawn_in) = (true, MAX_HEALTH, 0.0, 0.0, 0.0, 0.0);
    let pos = s.pos;
    if rose {
        world.events.push(Event::Spawned { id, pos });
    }
}

fn play(world: &mut World, h: &mut Horde, k: Station, i: usize, raw: &Input, was: &Input, delay: f32) {
    let id = world.soldiers[i].id;
    let at = map::ground(&world.map, k.x()) + Vec2::Y * 24.0;
    let click = raw.fire && !was.fire;
    let before = h.jobs.crews[k as usize];
    // Judged by where the player saw the needle.
    let hit = click.then(|| (needle(before.clock - delay) - green(k, before.step)).abs() < GREEN);
    let next = (raw.crouch && !was.crouch) as i8 - (raw.jump && !was.jump) as i8;
    let turn = raw.move_x as f32;
    let turned = |pick: u8, n: i8| (pick as i8 + next).rem_euclid(n) as u8;
    let pours = h.farmer(id).is_some_and(|f| f.load == Some(Load::Fuel));
    let quick = h.perk(id, Perk::Carpenter) > 0;
    let (wave, seconds) = (h.wave, h.seconds);
    let tune = h.jobs.frequency(wave, seconds);
    let c = &mut h.jobs.crews[k as usize];
    if !(k == Station::Radio || k == Station::Power && pours) {
        c.clock += DT;
    }
    let mut what = None;
    match k {
        Station::Power if pours => {
            c.part = (c.part + if raw.fire { 0.8 } else { -1.3 } * DT).clamp(0.0, 1.0);
            let flow = c.part * 0.3 * DT;
            c.clock += flow;
            // Tilted too far it runs over and is lost.
            if c.part < 0.72 {
                h.jobs.fuel = (h.jobs.fuel + flow * 0.65).min(1.0);
            }
            if c.clock >= 1.0 {
                *c = Crew { who: id, ..Crew::default() };
                what = Some(What::Done);
                if let Some(f) = h.farmers.iter_mut().find(|f| f.id == id) {
                    f.load = None;
                }
            }
        }
        Station::Power => match hit {
            Some(true) if h.jobs.on => {
                // Lets the steam out of the engine.
                h.jobs.strain = (h.jobs.strain - 0.3).max(0.0);
                c.step = (c.step + 1) % 8;
                what = Some(What::Good);
            }
            Some(true) => {
                c.step += 1;
                what = Some(What::Good);
                if c.step >= STROKES[k as usize] {
                    c.step = 0;
                    if h.jobs.fuel > 0.01 {
                        (h.jobs.on, h.jobs.strain) = (true, 0.0);
                        what = Some(What::PowerOn);
                    } else {
                        what = Some(What::Slip);
                    }
                }
            }
            Some(false) => {
                c.step = if h.jobs.on { c.step } else { c.step.saturating_sub(1) };
                what = Some(What::Slip);
            }
            None => {}
        },
        Station::Store => {
            match hit {
                Some(true) if h.jobs.stock[Load::Belts as usize] > 0 => {
                    c.step += 1;
                    what = Some(What::Good);
                    if c.step >= STROKES[k as usize] {
                        h.jobs.stock[Load::Belts as usize] -= 1;
                        *c = Crew::default();
                        give(h, id, Load::Belts);
                        what = Some(What::Done);
                    }
                }
                Some(_) => what = Some(What::Slip),
                None => {}
            }
        }
        Station::Bench => {
            if next != 0 && c.part == 0.0 {
                (c.pick, c.step) = (turned(c.pick, 3), 0);
            }
            let (load, price) = MAKES[c.pick as usize];
            let paid = c.part > 0.0;
            match hit {
                Some(true) if paid || h.scrap >= price => {
                    if !paid {
                        h.scrap -= price;
                        c.part = 1.0;
                    }
                    c.step += if quick { 2 } else { 1 };
                    what = Some(What::Good);
                    if c.step >= STROKES[k as usize] {
                        *c = Crew::default();
                        give(h, id, load);
                        what = Some(What::Done);
                    }
                }
                Some(_) => {
                    c.step = c.step.saturating_sub(1);
                    what = Some(What::Slip);
                }
                None => {}
            }
        }
        Station::Radio => {
            if next != 0 {
                (c.pick, c.clock) = (turned(c.pick, 2), 0.0);
            }
            c.part = (c.part + turn * 0.3 * if raw.sprint { 0.25 } else { 1.0 } * DT).clamp(0.0, 1.0);
            let heard = (c.part - tune).abs() < TUNED && !(c.pick == 1 && h.jobs.called);
            c.clock = if heard { c.clock + DT } else { (c.clock - 2.0 * DT).max(0.0) };
            if c.clock >= LISTEN {
                (c.clock, c.step) = (0.0, c.step.wrapping_add(1));
                what = Some(What::Done);
                if c.pick == 1 {
                    (h.jobs.called, h.jobs.drop_in) = (true, SUPPLY_SECONDS);
                } else {
                    h.jobs.news = waves::next_group(&world.host);
                }
            }
        }
        Station::Medic => match hit {
            Some(true) => {
                c.step += 1;
                what = Some(What::Good);
                if c.step >= STROKES[k as usize] {
                    let hurt = world.soldiers.iter().filter(|s| s.alive && s.team == Team::Red && s.id != id && (s.pos.x - k.x()).abs() < 75.0 && (s.pos.y - at.y).abs() < 60.0);
                    let patient = hurt.map(|s| (h.farmer(s.id).map_or(0, |f| f.bites), s.health, s.id)).filter(|(b, health, _)| *b > 0 || *health < MAX_HEALTH * 0.7).max_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1))).map(|p| p.2);
                    what = Some(What::Done);
                    h.jobs.crews[k as usize] = Crew { who: if patient.is_some() { id } else { 0 }, ..Crew::default() };
                    match patient {
                        Some(p) => heal(world, h, p),
                        None => give(h, id, Load::Medkit),
                    }
                }
            }
            Some(false) => {
                c.step = c.step.saturating_sub(1);
                what = Some(What::Slip);
            }
            None => {}
        },
    }
    if let Some(what) = what {
        say(world, what, id, at);
    }
}

/// How far a sentry gun sees, by its level.
const SEES: [f32; 4] = [0.0, 760.0, 900.0, 1050.0];

/// Engine, sentry guns and supplies of this tick.
pub(super) fn update(world: &mut World, h: &mut Horde) {
    for (g, left) in h.guns.iter_mut().enumerate() {
        let gun = world.emplacements[g].gun.as_ref().or_else(|| world.soldiers.iter().filter_map(|s| s.mount.as_ref()).find(|m| m.at as usize == g).map(|m| &m.gun));
        *left = gun.map_or(0, |w| w.ammo + w.spare);
    }
    let jobs = &mut h.jobs;
    if jobs.on && !matches!(h.phase, Phase::Won | Phase::Lost) {
        let hungry = 1.0 + 0.25 * jobs.sentries.len() as f32;
        // The quiet between two waves costs little.
        jobs.fuel = (jobs.fuel - DT / 260.0 * hungry * if h.phase == Phase::Fight { 1.0 } else { 0.3 }).max(0.0);
        jobs.strain = (jobs.strain - DT / 70.0).max(0.0);
        if jobs.fuel == 0.0 || jobs.strain >= 1.0 {
            jobs.on = false;
            say(world, What::PowerOff, 0, map::ground(&world.map, Station::Power.x()) + Vec2::Y * 24.0);
        }
    }
    if jobs.drop_in > 0.0 {
        jobs.drop_in -= DT;
        if jobs.drop_in <= 0.0 {
            jobs.drop_in = 0.0;
            for (have, more) in jobs.stock.iter_mut().zip(SUPPLIES) {
                *have = (*have + more).min(20);
            }
            say(world, What::Supplies, 0, map::ground(&world.map, Station::Store.x()));
        }
    }
    sentries(world, h);
}

fn sentries(world: &mut World, h: &mut Horde) {
    let on = h.jobs.on;
    let mut strain = 0.0;
    let mut lost = Vec::new();
    for (k, q) in h.jobs.sentries.iter_mut().enumerate() {
        if q.hp <= 0.0 {
            lost.push(k);
            continue;
        }
        q.clock += DT;
        q.cool -= DT;
        if !on || q.jam || q.ammo == 0 {
            q.prey = None;
            continue;
        }
        let eye = q.at + Vec2::Y * 30.0;
        let far = SEES[q.level as usize];
        if (world.tick + k as u64 * 3).is_multiple_of(12) {
            let sees = |z: &&dead::Zombie| {
                let off = z.chest() - eye;
                off.x * q.facing > 10.0 && off.length() < far && world.map.line_of_sight(eye, z.chest())
            };
            q.prey = h.dead.iter().filter(sees).min_by(|a, b| a.pos.distance(q.at).total_cmp(&b.pos.distance(q.at))).map(|z| z.id);
        }
        let Some(z) = q.prey.and_then(|id| h.dead.iter().find(|z| z.id == id)) else { continue };
        let head = z.pos + if z.low() { Vec2::new(z.facing * 14.0, 10.0) } else { Vec2::Y * 36.0 * z.kind.size() };
        q.aim = (head - eye).to_angle();
        if q.cool > 0.0 {
            continue;
        }
        q.cool = [0.0, 0.15, 0.11, 0.08][q.level as usize];
        q.ammo -= 1;
        strain += 1.0 / 650.0;
        let muzzle = q.muzzle();
        let dir = Vec2::from_angle(q.aim + (world.rng.f32() - 0.5) * 0.05);
        let kind = WeaponKind::Rifle;
        world.bullets.push(Bullet { id: world.next_id, owner: 0, team: Team::Red, kind, pos: muzzle, vel: dir * 2300.0, damage: kind.stats().damage * 1.35, life: 1.2, view_delay_ticks: 0, full_for: 1.0 });
        world.next_id += 1;
        world.events.push(Event::Shot { shooter: 0, muzzle, dir, weapon: kind });
        if world.rng.f32() < [0.0, 0.011, 0.006, 0.003][q.level as usize] {
            (q.jam, q.clock) = (true, 0.0);
            say(world, What::Jam, 0, q.at);
        }
    }
    h.jobs.strain += strain;
    for k in lost.into_iter().rev() {
        let q = h.jobs.sentries.remove(k);
        say(world, What::SentryLost, 0, q.at);
    }
}

/// What a bot does with its hands at a station. `want` is the thing it is there for.
pub(super) fn bot(h: &mut Horde, k: Station, id: PlayerId, want: u8, was: &Input) -> Input {
    let carries = h.farmer(id).is_some_and(|f| f.load.is_some());
    let tune = h.jobs.frequency(h.wave, h.seconds);
    let c = &mut h.jobs.crews[k as usize];
    let mut input = Input::default();
    match k {
        Station::Power if carries => input.fire = c.part < 0.5,
        Station::Radio => {
            c.pick = want;
            let off = tune - c.part;
            input.move_x = if off.abs() > 0.012 { off.signum() as i8 } else { 0 };
            input.sprint = off.abs() < 0.06;
        }
        _ => {
            if c.part == 0.0 && k == Station::Bench {
                c.pick = want;
            }
            input.fire = (needle(c.clock) - green(k, c.step)).abs() < 0.05 && !was.fire;
        }
    }
    input
}
