//! The dead. They have no weapons: they come in numbers, claw, climb over each other and up the ladders, break what stands in
//! the way and pull people down. They are not soldiers but a light list of their own, so a hundred of them cost little.

use glam::Vec2;

use super::*;
use crate::{Cause, melee};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Walker,
    /// Thin and fast. It looks for people, not for the radio.
    Runner,
    /// It has no legs: low, slow and easy to miss in the grass.
    Crawler,
    /// As high as a door. It breaks walls, and only big guns, fire and blasts stop it.
    Brute,
}

impl Kind {
    /// In enum order, so `kind as usize` indexes it.
    pub const ALL: [Kind; 4] = [Kind::Walker, Kind::Runner, Kind::Crawler, Kind::Brute];

    pub fn name(self) -> &'static str {
        ["WALKER", "RUNNER", "CRAWLER", "BRUTE"][self as usize]
    }

    /// What to do about one, for the card that shows when it comes for the first time.
    pub fn advice(self) -> &'static str {
        [
            "Hits in the body only slow it. Aim at the head, or take the legs.",
            "Fast, and it goes for people. It comes up the ladders too.",
            "Low on the ground. Look down before it has your leg.",
            "Breaks walls. The big guns, mines and grenades stop it.",
        ][self as usize]
    }

    fn whole(self) -> f32 {
        [150.0, 90.0, 110.0, 2300.0][self as usize]
    }

    fn pace(self) -> f32 {
        [78.0, 205.0, 44.0, 58.0][self as usize]
    }

    /// How much taller than a soldier.
    pub fn size(self) -> f32 {
        [1.0, 0.96, 1.0, 1.62][self as usize]
    }

    /// Damage of one blow, and seconds between two of them.
    fn blow(self) -> (f32, f32) {
        [(11.0, 1.15), (8.0, 0.7), (9.0, 1.3), (42.0, 1.7)][self as usize]
    }

    fn worth(self) -> (u32, u32) {
        [(10, 1), (15, 2), (12, 1), (150, 14)][self as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Walk,
    /// Tears at a wall, a gun or a person.
    Claw,
    /// On stairs or a ladder.
    Climb,
    /// Up on the backs of the others, over the sandbags.
    Pile,
    /// Thrown back by a hit.
    Reel,
}

impl Act {
    pub const ALL: [Act; 5] = [Act::Walk, Act::Claw, Act::Climb, Act::Pile, Act::Reel];
}

/// Bits of `Zombie::lost`.
pub const ARM: u8 = 1;
pub const ARMS: u8 = 2;
pub const LEG: u8 = 4;
pub const HEAD: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zombie {
    pub id: u16,
    pub kind: Kind,
    /// The feet.
    pub pos: Vec2,
    pub facing: f32,
    pub act: Act,
    pub lost: u8,
    pub hp: f32,
    /// Seconds it still burns.
    pub burn: f32,
    /// The rest is only for the side that runs the rules.
    pub(super) mind: Mind,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mind {
    /// The floor it is on, and the floor and place it wants to get to.
    pub floor: u8,
    pub goal: u8,
    pub to: f32,
    /// The person it is after.
    pub prey: Option<PlayerId>,
    /// The stairs or ladder it climbs, how far it has come, and which way.
    pub link: Option<u8>,
    pub way: f32,
    pub up: bool,
    pub clock: f32,
    pub reel: f32,
    /// Seconds until a bullet can stagger it again.
    pub firm: f32,
    /// How far up the backs of the others, 0..1.
    pub pile: f32,
    pub speed: f32,
    /// Some are a little faster than others.
    pub pace: f32,
    /// The later in the night, the more they take.
    pub tough: f32,
    /// Who set it on fire.
    pub lit_by: PlayerId,
}

impl Zombie {
    pub fn new(id: u16, kind: Kind, pos: Vec2, facing: f32) -> Zombie {
        let mind = Mind { tough: 1.0, pace: 0.8 + 0.4 * (id as f32 * 0.618).fract(), to: map::RADIO, ..Mind::default() };
        Zombie { id, kind, pos, facing, act: Act::Walk, lost: 0, hp: 1.0, burn: 0.0, mind }
    }

    /// The damage it takes in all.
    fn whole(&self) -> f32 {
        self.kind.whole() * self.mind.tough
    }

    /// They walk three deep: 0 is the row nearest to the eye.
    pub fn row(&self) -> u16 {
        self.id % 3
    }

    /// Half of the room it takes in its row.
    fn girth(&self) -> f32 {
        if self.low() { 15.0 } else { 7.0 * self.kind.size() }
    }

    /// It drags itself along the ground.
    pub fn low(&self) -> bool {
        self.kind == Kind::Crawler || self.lost & LEG != 0
    }

    pub fn chest(&self) -> Vec2 {
        self.pos + Vec2::Y * if self.low() { 8.0 } else { 27.0 * self.kind.size() }
    }

    /// Head, chest, belly and legs.
    fn shapes(&self) -> [(HitZone, Vec2, f32); 4] {
        let k = self.kind.size();
        let at = |x: f32, y: f32| self.pos + Vec2::new(self.facing * x, y);
        if self.low() {
            return [(HitZone::Head, at(15.0, 10.0), 7.5), (HitZone::Torso, at(4.0, 8.0), 9.0), (HitZone::Torso, at(-7.0, 6.0), 8.0), (HitZone::Legs, at(-17.0, 5.0), 7.0)];
        }
        [(HitZone::Head, at(4.0 * k, 39.0 * k), 7.5 * k), (HitZone::Torso, at(2.0 * k, 27.0 * k), 9.5 * k), (HitZone::Torso, at(0.0, 18.0 * k), 9.0 * k), (HitZone::Legs, at(0.0, 9.0 * k), 9.0 * k)]
    }
}

/// A floor from `a` to `b`. The first one is the ground, which has no height of its own.
#[derive(Clone, Copy, Debug, Default)]
pub struct Level {
    pub a: f32,
    pub b: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub low: u8,
    pub high: u8,
    pub foot: Vec2,
    pub top: Vec2,
}

impl Link {
    /// A ladder and not stairs.
    pub fn steep(&self) -> bool {
        (self.top.x - self.foot.x).abs() < 60.0
    }
}

#[derive(Clone, Debug, Default)]
pub struct Ways {
    pub levels: [Level; 5],
    pub links: Vec<Link>,
}

impl Ways {
    /// The floor under a point.
    pub fn floor_of(&self, at: Vec2) -> u8 {
        (1..self.levels.len()).find(|&k| (at.y - self.levels[k].y).abs() < 46.0 && at.x > self.levels[k].a - 40.0 && at.x < self.levels[k].b + 40.0).unwrap_or(0) as u8
    }

    /// The next floor on the way. Only the roof lies behind another one.
    fn next(from: u8, to: u8) -> u8 {
        match (from, to) {
            (0, 2) | (2, _) => 1,
            (0, _) | (1, 2) => to,
            _ => 0,
        }
    }

    /// The nearest stairs or ladder to the next floor.
    pub(super) fn link(&self, from: u8, to: u8, x: f32) -> Option<usize> {
        let next = Ways::next(from, to);
        let end = |l: &Link| if l.low == from { l.foot.x } else { l.top.x };
        let fits = |l: &Link| (l.low, l.high) == (from.min(next), from.max(next));
        (0..self.links.len()).filter(|&k| fits(&self.links[k])).min_by(|&a, &b| (end(&self.links[a]) - x).abs().total_cmp(&(end(&self.links[b]) - x).abs()))
    }
}

/// How near the hands must be.
const REACH: f32 = 25.0;
/// This many in front of the sandbags of each level make a heap high enough to climb over.
const HEAP: [u16; 3] = [0, 11, 18];
/// How high the backs of the others carry one, up to the top of the bags.
const PILE: f32 = 33.0;
/// How far out they still push at the sandbags.
const PRESS: f32 = 130.0;
const CLIMB_SECONDS: f32 = 2.6;
/// Share of a ladder between two of them.
const STEP: f32 = 0.2;

struct Prey {
    /// Index in `world.soldiers`.
    i: usize,
    id: PlayerId,
    at: Vec2,
    floor: u8,
}

/// The way each one has in front of it until it runs into the back of the next one in its row. Less than nothing when two stand
/// in each other.
fn rooms(dead: &[Zombie]) -> Vec<f32> {
    let row = |z: &Zombie| match () {
        _ if z.kind == Kind::Brute => 5,
        _ if z.low() => 4,
        _ if z.mind.pile > 0.0 => 3,
        _ => z.row(),
    };
    let mut order: Vec<(u8, u16, f32, usize)> = dead.iter().enumerate().filter(|(_, z)| z.mind.link.is_none()).map(|(k, z)| (z.mind.floor, row(z), z.pos.x, k)).collect();
    order.sort_unstable_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
    let mut out = vec![f32::MAX; dead.len()];
    for w in order.windows(2) {
        let (a, b) = (&dead[w[0].3], &dead[w[1].3]);
        if (w[0].0, w[0].1) == (w[1].0, w[1].1) && a.facing == b.facing {
            out[w[if a.facing > 0.0 { 0 } else { 1 }].3] = w[1].2 - w[0].2 - a.girth() - b.girth();
        }
    }
    out
}

/// Moves all of them one tick.
pub(super) fn step(world: &mut World, h: &mut Horde) {
    let ways = std::mem::take(&mut world.host.ways);
    let prey: Vec<Prey> = (0..world.soldiers.len())
        .filter(|&i| world.soldiers[i].alive && world.soldiers[i].team == Team::Red)
        .map(|i| {
            let s = &world.soldiers[i];
            Prey { i, id: s.id, at: s.pos, floor: ways.floor_of(s.pos) }
        })
        .collect();
    for f in &mut h.farmers {
        f.held = 0;
    }
    let mut dead = std::mem::take(&mut h.dead);
    let rooms = rooms(&dead);
    let heaps = std::array::from_fn(|k| {
        let presses = |z: &&Zombie| z.mind.floor == 0 && !z.low() && (0.0..PRESS).contains(&((z.pos.x - SITES[k].x) * SITES[k].side));
        if SITES[k].kind == BuildKind::Bags { dead.iter().filter(presses).count() as u16 } else { 0 }
    });
    // How far each one on a ladder has come.
    let mut steps: Vec<(u8, f32)> = dead.iter().filter(|z| z.mind.up).filter_map(|z| Some((z.mind.link?, z.mind.way))).collect();
    let mut gone = Vec::new();
    for (k, z) in dead.iter_mut().enumerate() {
        z.mind.clock += DT;
        z.mind.firm -= DT;
        if z.burn > 0.0 {
            z.burn -= DT;
            z.hp -= if z.kind == Kind::Brute { 70.0 } else { 26.0 } / z.whole() * DT;
        }
        if z.mind.reel > 0.0 {
            z.mind.reel -= DT;
            z.act = Act::Reel;
            z.mind.speed = 0.0;
        } else if let Some(l) = z.mind.link {
            let next = steps.iter().filter(|s| s.0 == l && s.1 > z.mind.way).map(|s| s.1).fold(9.0, f32::min);
            if !z.mind.up || next - z.mind.way > STEP {
                climb(z, &ways.links[l as usize]);
            }
        } else {
            if (world.tick + z.id as u64).is_multiple_of(20) {
                choose(z, &prey, &ways, h);
            }
            walk(world, h, z, &prey, &ways, &heaps, rooms[k], &mut steps);
        }
        if z.hp <= 0.0 {
            gone.push(k);
        }
    }
    for k in gone.into_iter().rev() {
        let z = dead.swap_remove(k);
        let by = z.mind.lit_by;
        fall(world, h, &z, by, -z.facing, false);
    }
    h.dead = dead;
    world.host.ways = ways;
}

fn climb(z: &mut Zombie, l: &Link) {
    z.act = Act::Climb;
    let m = &mut z.mind;
    let seconds = CLIMB_SECONDS * (l.top.y - l.foot.y) / 200.0 * if z.kind == Kind::Runner { 0.5 } else { 1.0 };
    m.way += DT / seconds.max(0.4) * if m.up { 1.0 } else { -2.5 };
    // Along the stairs, but straight up a ladder and in at the top.
    let t = m.way.clamp(0.0, 1.0);
    z.pos = Vec2::new(l.foot.x + (l.top.x - l.foot.x) * if l.steep() { t.powi(6) } else { t }, l.foot.y + (l.top.y - l.foot.y) * t);
    z.facing = (l.top.x - l.foot.x).signum();
    if !(0.0..=1.0).contains(&m.way) {
        m.floor = if m.way > 1.0 { l.high } else { l.low };
        m.link = None;
    }
}

/// Who or what it goes for: people near by, the thin ones people far away, else the radio.
fn choose(z: &mut Zombie, prey: &[Prey], ways: &Ways, h: &Horde) {
    let steps = z.kind != Kind::Brute && !z.low();
    let far = if z.kind == Kind::Runner { 2600.0 } else { 620.0 };
    let climbs = if z.kind == Kind::Runner || z.id % 4 == 0 { 160.0 } else { 520.0 };
    let cost = |p: &Prey| (p.at.x - z.pos.x).abs() + if p.floor == z.mind.floor { 0.0 } else if steps { climbs } else { 9e9 };
    let best = prey.iter().map(|p| (cost(p), p)).filter(|(c, _)| *c < far).min_by(|a, b| a.0.total_cmp(&b.0));
    (z.mind.prey, z.mind.goal, z.mind.to) = match best {
        Some((_, p)) => (Some(p.id), p.floor, p.at.x),
        None => (None, 0, map::RADIO + if z.pos.x < map::RADIO { -26.0 } else { 26.0 }),
    };
    // Sentry guns are in the way of those who have nobody to chase.
    if z.mind.prey.is_none() {
        let ahead = |q: &&jobs::Sentry| ways.floor_of(q.at) == z.mind.floor && (q.at.x - z.pos.x).abs() < 300.0;
        if let Some(q) = h.jobs.sentries.iter().find(ahead) {
            (z.mind.goal, z.mind.to) = (z.mind.floor, q.at.x);
        }
    }
}

fn ground(map: &Map, ways: &Ways, floor: usize, x: f32) -> f32 {
    if floor == 0 { map.ground_height(x) + map::bump(x) } else { ways.levels[floor].y }
}

#[allow(clippy::too_many_arguments)]
fn walk(world: &mut World, h: &mut Horde, z: &mut Zombie, prey: &[Prey], ways: &Ways, heaps: &[u16; SITES.len()], room: f32, steps: &mut Vec<(u8, f32)>) {
    let floor = z.mind.floor as usize;
    let near = prey.iter().find(|p| Some(p.id) == z.mind.prey).or_else(|| prey.iter().find(|p| (p.at.x - z.pos.x).abs() < REACH));
    if let Some(p) = near.filter(|p| p.floor as usize == floor) {
        z.mind.to = p.at.x;
        let off = p.at - z.pos;
        if off.x.abs() < REACH && off.y.abs() < 46.0 {
            claw(world, h, z, p);
            return;
        }
    }
    let link = if z.mind.goal as usize == floor { None } else { ways.link(z.mind.floor, z.mind.goal, z.pos.x) };
    let to = match link {
        Some(l) => if ways.links[l].low as usize == floor { ways.links[l].foot.x } else { ways.links[l].top.x },
        None => z.mind.to,
    };
    let dx = to - z.pos.x;
    if let Some(l) = link
        && dx.abs() < 9.0
    {
        let up = ways.links[l].low as usize == floor;
        if up && steps.iter().any(|s| s.0 as usize == l && s.1 < STEP) {
            z.act = Act::Walk;
            z.mind.speed = 0.0;
            return;
        }
        z.mind.up = up;
        if up {
            steps.push((l as u8, 0.0));
        }
        z.mind.way = if z.mind.up { 0.0 } else { 1.0 };
        z.mind.link = Some(l as u8);
        return;
    }
    let packed = room <= 0.0 && dx.abs() < 60.0;
    if (dx.abs() < 14.0 || packed) && link.is_none() {
        // At the radio, or at a sentry gun.
        z.act = Act::Claw;
        z.mind.speed = 0.0;
        if let Some(q) = h.jobs.sentries.iter_mut().find(|q| (q.at.x - z.pos.x).abs() < 40.0 && (q.at.y - z.pos.y).abs() < 46.0) {
            q.hp -= 0.07 * DT * if z.kind == Kind::Brute { 6.0 } else { 1.0 };
        } else if floor == 0 && (z.pos.x - map::RADIO).abs() < 60.0 {
            h.hurt(0, if z.kind == Kind::Brute { 0.05 } else { 0.0045 } * DT);
        }
        z.pos.y = ground(&world.map, ways, floor, z.pos.x);
        return;
    }
    z.facing = dx.signum();
    let slow = if z.low() { 44.0 / z.kind.pace().max(44.0) } else { 1.0 };
    // The more is shot out of it, the slower it goes.
    let mut speed = z.kind.pace() * z.mind.pace * slow * if z.kind == Kind::Brute { 1.0 } else { 0.55 + 0.45 * z.hp.min(1.0) };
    z.act = Act::Walk;
    if floor == 0 {
        if let Some(k) = (0..SITES.len()).find(|&k| SITES[k].kind == BuildKind::Wire && h.builds[k].level > 0 && (z.pos.x - SITES[k].x).abs() < SITES[k].width * 0.5) {
            let bites = if z.kind == Kind::Brute { 0.7 } else { 0.35 };
            speed *= bites;
            z.hp -= 11.0 * h.builds[k].level as f32 / z.whole() * DT;
            h.hurt(k, if z.kind == Kind::Brute { 0.05 } else { 0.007 } * DT);
        }
        if let Some(k) = wall(h, z) {
            let site = SITES[k];
            if z.kind == Kind::Brute {
                z.act = Act::Claw;
                z.mind.speed = 0.0;
                if z.mind.clock > 1.5 {
                    z.mind.clock = 0.0;
                    h.hurt(k, 0.34);
                    tell(world, What::Smash, z, z.pos + Vec2::new(z.facing * 30.0, 40.0), z.facing);
                }
                return;
            }
            let heap = site.kind == BuildKind::Bags && heaps[k] >= HEAP[h.builds[k].level as usize] && !z.low() && (z.row() == 0 || z.mind.pile > 0.0);
            if heap {
                z.mind.pile = (z.mind.pile + DT * 0.8).min(1.0);
                z.act = Act::Pile;
            }
            if z.mind.pile < 1.0 {
                if !heap {
                    z.act = Act::Claw;
                    h.hurt(k, if site.kind == BuildKind::Bags { 0.0045 } else { 0.0065 } * DT);
                    if z.mind.clock > 1.2 {
                        z.mind.clock = 0.0;
                        tell(world, What::Scratch, z, z.chest(), z.facing);
                    }
                }
                z.mind.speed = 0.0;
                z.pos.y = ground(&world.map, ways, floor, z.pos.x) + PILE * z.mind.pile;
                return;
            }
            // Over the top.
            z.act = Act::Pile;
            speed = 60.0;
        } else if z.mind.pile > 0.0 {
            z.mind.pile = (z.mind.pile - DT * 1.6).max(0.0);
        }
    }
    // Nobody walks into the back of another one. Those who stand in each other part slowly.
    let step = (speed * DT).min(dx.abs()).min(room.max(-26.0 * DT));
    let speed = speed.min(step.max(0.0) / DT);
    z.pos.x = (z.pos.x + z.facing * step).clamp(ways.levels[floor].a, ways.levels[floor].b);
    z.mind.speed = z.facing * speed;
    let y = ground(&world.map, ways, floor, z.pos.x) + PILE * z.mind.pile;
    z.pos.y += (y - z.pos.y).clamp(-420.0 * DT, 190.0 * DT);
}

/// What was built and stands right in front of this one. The big ones stop at the guns and lamps too.
fn wall(h: &Horde, z: &Zombie) -> Option<usize> {
    let spread = (z.id % 7) as f32 * 7.0;
    (0..SITES.len()).find(|&k| {
        let site = SITES[k];
        let depth = match site.kind {
            BuildKind::Bags => 40.0,
            BuildKind::Boards => 20.0,
            BuildKind::Gun | BuildKind::Lamp if z.kind == Kind::Brute => 30.0,
            _ => return false,
        };
        let out = (z.pos.x - site.x) * site.side;
        // From behind they walk through, as through a door that opens outward.
        h.builds[k].level > 0 && z.facing == -site.side && out < depth + spread && out > if z.mind.pile >= 1.0 { -depth } else { 0.0 }
    })
}

fn claw(world: &mut World, h: &mut Horde, z: &mut Zombie, p: &Prey) {
    z.facing = if p.at.x < z.pos.x { -1.0 } else { 1.0 };
    z.act = Act::Claw;
    z.mind.speed = 0.0;
    if let Some(f) = h.farmers.iter_mut().find(|f| f.id == p.id) {
        f.held = f.held.saturating_add(if z.kind == Kind::Brute { 3 } else { 1 });
    }
    let (damage, every) = z.kind.blow();
    if z.mind.clock < every {
        return;
    }
    z.mind.clock = 0.0;
    let weak = if z.lost & ARMS != 0 { 0.4 } else if z.lost & ARM != 0 { 0.7 } else { 1.0 };
    let tougher = 1.0 + 0.1 * (h.night - 1) as f32;
    maul(world, h, p.i, damage * weak * tougher, z);
}

/// One blow on one of ours. It may be a bite, and a bite takes away health for good until a medic sees to it.
fn maul(world: &mut World, h: &mut Horde, i: usize, damage: f32, z: &Zombie) {
    let s = &mut world.soldiers[i];
    if !s.alive {
        return;
    }
    let coat = 0.8f32.powi(h.perk(s.id, Perk::ThickCoat) as i32);
    let damage = damage * coat * if s.is_bot { 0.6 } else { 1.0 };
    s.health -= damage;
    s.bleed = s.bleed.max(0.6);
    let (id, at, killed) = (s.id, s.pos + Vec2::Y * 28.0, s.health <= 0.0);
    world.host.whole.insert(id, 0.0);
    world.events.push(Event::Hit { victim: id, attacker: 0, pos: at, dir: Vec2::X * z.facing, zone: HitZone::Torso, damage });
    tell(world, What::Claw, z, at, z.facing);
    if world.rng.f32() < 0.16
        && let Some(f) = h.farmers.iter_mut().find(|f| f.id == id)
    {
        f.bites = (f.bites + 1).min(3);
    }
    if killed {
        crate::combat::kill(world, i, None, None, None, Some(Cause::Knife), Vec2::new(z.facing * 60.0, 20.0));
    }
}

/// What happens to the dead, and at the places of work. Clients make sounds and pictures of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    /// A hit in the body, one in the head, a limb that comes off.
    Hit,
    Head,
    Limb,
    /// It falls, or is torn to pieces.
    Fall,
    Torn,
    Claw,
    Scratch,
    Smash,
    /// A good stroke at a place of work, a bad one, and a thing that is finished.
    Good,
    Slip,
    Done,
    PowerOn,
    PowerOff,
    Jam,
    SentryLost,
    Supplies,
}

impl What {
    pub const ALL: [What; 16] = [
        What::Hit, What::Head, What::Limb, What::Fall, What::Torn, What::Claw, What::Scratch, What::Smash, What::Good, What::Slip, What::Done,
        What::PowerOn, What::PowerOff, What::Jam, What::SentryLost, What::Supplies,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct News {
    pub what: What,
    /// The one of the dead it is about, or the player at the place of work.
    pub id: u32,
    pub kind: Kind,
    pub lost: u8,
    pub pos: Vec2,
    /// -1 or 1.
    pub dir: f32,
}

fn tell(world: &mut World, what: What, z: &Zombie, pos: Vec2, dir: f32) {
    world.events.push(Event::Farm(News { what, id: z.id as u32, kind: z.kind, lost: z.lost, pos, dir: if dir < 0.0 { -1.0 } else { 1.0 } }));
}

/// The end of one. `torn` when a blast or a big gun leaves nothing whole.
fn fall(world: &mut World, h: &mut Horde, z: &Zombie, by: PlayerId, dir: f32, torn: bool) {
    let (score, scrap) = z.kind.worth();
    h.score += score;
    h.kills += 1;
    let ours = h.farmer(by).is_some();
    h.scrap += scrap * if ours && h.perk(by, Perk::Scavenger) > 0 { 2 } else { 1 };
    tell(world, if torn { What::Torn } else { What::Fall }, z, z.pos, dir);
    if !ours {
        return;
    }
    let (warm, deep) = (h.perk(by, Perk::WarmBlood), h.perk(by, Perk::DeepPockets));
    let most = h.most_health(by);
    if let Some(s) = world.soldier_mut(by).filter(|s| s.alive) {
        s.kills += 1;
        s.health = s.health.max((s.health + 4.0 * warm as f32).min(most));
        if deep > 0 {
            s.weapon.spare = (s.weapon.spare + 3).min(s.weapon.kind.full_spare() * 2);
        }
    }
}

/// How well a gun does against a body that feels no pain.
fn stops(gun: WeaponKind) -> f32 {
    match gun {
        WeaponKind::Minigun | WeaponKind::Lmg => 1.1,
        WeaponKind::Sniper | WeaponKind::Dmr | WeaponKind::Shotgun | WeaponKind::SawnOff | WeaponKind::Revolver => 1.9,
        _ => 1.0,
    }
}

/// True when a bullet on its way from `from` to `to` runs into one of the dead.
pub(crate) fn in_the_way(world: &World, from: Vec2, to: Vec2) -> bool {
    world.horde.as_ref().is_some_and(|h| h.dead.iter().any(|z| z.pos.distance(from) < 160.0 && z.shapes().into_iter().any(|(_, c, r)| crate::combat::ray_circle(from, to, c, r).is_some())))
}

/// A bullet of ours flies from `from` to `to`. True when it ends in one of the dead. Heavy rounds go through and on.
pub(crate) fn meets(world: &mut World, b: &mut Bullet, from: Vec2, to: Vec2) -> bool {
    let Some(mut h) = world.horde.take() else { return false };
    let (lo, hi) = (from.min(to) - Vec2::splat(80.0), from.max(to) + Vec2::splat(30.0));
    // The shooter saw them where they were a moment ago.
    let ago = b.view_delay_ticks as f32 * DT;
    let fresh = b.damage >= b.kind.stats().damage * 0.98;
    let mut hits: Vec<(f32, usize, HitZone)> = Vec::new();
    for (k, z) in h.dead.iter().enumerate() {
        let back = Vec2::X * z.mind.speed * ago;
        if (z.pos - back).cmplt(lo).any() || (z.pos - back).cmpgt(hi).any() {
            continue;
        }
        let first = z
            .shapes()
            .into_iter()
            .filter(|s| z.lost & HEAD == 0 || s.0 != HitZone::Head)
            .filter_map(|(zone, c, r)| Some((crate::combat::ray_circle(from, to, c - back, r)?, zone)))
            // A round that came out of a body does not hit it again.
            .filter(|(t, _)| *t > 0.0 || fresh)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((t, zone)) = first {
            hits.push((t, k, zone));
        }
    }
    let mut ends = false;
    if !hits.is_empty() {
        let wall = world.map.raycast(from, to).map_or(f32::MAX, |w| w.t);
        hits.retain(|x| x.0 < wall);
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let through = matches!(b.kind, WeaponKind::Minigun | WeaponKind::Lmg | WeaponKind::Sniper | WeaponKind::Dmr);
        let mut gone = Vec::new();
        for (t, k, zone) in hits {
            if wound(world, &mut h, k, zone, b, from.lerp(to, t)) {
                gone.push(k);
            }
            if !through || b.damage < b.kind.stats().damage * 0.35 {
                ends = true;
                break;
            }
            b.damage *= 0.65;
        }
        gone.sort_unstable();
        for k in gone.into_iter().rev() {
            h.dead.swap_remove(k);
        }
    }
    world.horde = Some(h);
    ends
}

/// True when it falls.
fn wound(world: &mut World, h: &mut Horde, k: usize, zone: HitZone, b: &Bullet, at: Vec2) -> bool {
    let brute = h.dead[k].kind == Kind::Brute;
    let power = b.damage * stops(b.kind) * (1.0 + 0.2 * h.perk(b.owner, Perk::HeavyRounds) as f32);
    let damage = power * match zone {
        HitZone::Head if brute => 1.4,
        HitZone::Head => 3.4,
        HitZone::Torso => 0.3,
        HitZone::Legs => 0.42,
    };
    let dir = if b.vel.x < 0.0 { -1.0 } else { 1.0 };
    let (luck, hot) = (world.rng.f32(), h.perk(b.owner, Perk::HotRounds) > 0);
    let z = &mut h.dead[k];
    z.hp -= damage / z.whole();
    if hot {
        (z.burn, z.mind.lit_by) = (z.burn.max(2.5), b.owner);
    }
    let mut what = if zone == HitZone::Head { What::Head } else { What::Hit };
    if !brute {
        // One hit staggers it. Those right after only tear at it: a crowd under fire keeps coming.
        if z.mind.firm <= 0.0 {
            z.mind.reel = z.mind.reel.max((0.08 + power * 0.006).min(0.5));
            z.mind.firm = z.mind.reel + 0.7;
        }
        if z.mind.link.is_none() && z.mind.pile == 0.0 {
            z.pos.x += dir * (power * 0.05).min(5.0);
        }
        z.mind.clock = z.mind.clock.min(0.3);
        match zone {
            HitZone::Legs if z.lost & LEG == 0 && z.kind != Kind::Crawler && luck < power / 105.0 => {
                z.lost |= LEG;
                (z.mind.reel, z.mind.pile) = (0.7, 0.0);
                what = What::Limb;
            }
            HitZone::Torso if z.lost & ARMS == 0 && luck < power / 260.0 => {
                z.lost |= if z.lost & ARM == 0 { ARM } else { ARMS };
                what = What::Limb;
            }
            _ => {}
        }
    }
    let falls = z.hp <= 0.0;
    if falls && zone == HitZone::Head {
        z.lost |= HEAD;
    }
    let z = *z;
    tell(world, what, &z, at, dir);
    if falls {
        // A big round leaves nothing whole of a thin one.
        fall(world, h, &z, b.owner, dir, !brute && zone != HitZone::Head && power > 75.0);
    }
    falls
}

/// A blast among them. `power` is the damage in its middle.
pub(crate) fn torn(world: &mut World, at: Vec2, radius: f32, power: f32, by: PlayerId) {
    let Some(mut h) = world.horde.take() else { return };
    let mut gone = Vec::new();
    for k in 0..h.dead.len() {
        let off = h.dead[k].chest() - at;
        let near = 1.0 - off.length() / radius;
        if near <= 0.0 || !world.map.line_of_sight(at, h.dead[k].chest()) {
            continue;
        }
        let damage = power * near * 1.5;
        let z = &mut h.dead[k];
        z.hp -= damage / z.whole();
        if z.kind != Kind::Brute {
            z.mind.reel = 0.5 + 0.8 * near;
            z.pos.x += off.x.signum() * 24.0 * near;
            if near > 0.35 && z.kind != Kind::Crawler {
                z.lost |= if world.rng.bool() { LEG } else { ARM };
            }
        } else {
            z.mind.reel = 0.5 * near;
        }
        if z.hp <= 0.0 {
            gone.push(k);
        } else {
            let z = *z;
            tell(world, What::Hit, &z, z.chest(), off.x);
        }
    }
    for k in gone.into_iter().rev() {
        let z = h.dead.swap_remove(k);
        fall(world, &mut h, &z, by, z.pos.x - at.x, true);
    }
    world.horde = Some(h);
}

/// Butts and knives. A blow throws back everybody in reach, so a mate who is held gets free.
pub(super) fn clubbed(world: &mut World, h: &mut Horde) {
    for i in 0..world.soldiers.len() {
        let s = &world.soldiers[i];
        let Some(t) = melee::swung_for(s).filter(|_| s.alive && s.team == Team::Red) else { continue };
        let b = melee::blow(s);
        if !(b.lands..b.lands + DT).contains(&(t + 1e-4)) {
            continue;
        }
        let (at, dir, id) = (s.pos, s.facing, s.id);
        let mut gone = Vec::new();
        for k in 0..h.dead.len() {
            let z = &mut h.dead[k];
            let off = z.pos - at;
            if !(-10.0..b.reach + 12.0).contains(&(off.x * dir)) || off.y.abs() > 40.0 {
                continue;
            }
            z.hp -= b.damage / z.whole();
            if z.kind != Kind::Brute {
                z.mind.reel = 0.8;
                z.pos.x += dir * 26.0;
            }
            let z = *z;
            tell(world, What::Hit, &z, z.chest(), dir);
            if z.hp <= 0.0 {
                gone.push(k);
            }
        }
        for k in gone.into_iter().rev() {
            let z = h.dead.swap_remove(k);
            fall(world, h, &z, id, dir, false);
        }
    }
}

/// A shell in the air bursts on one of them.
pub(crate) fn touches(h: Option<&Horde>, at: Vec2) -> bool {
    h.is_some_and(|h| h.dead.iter().any(|z| z.chest().distance(at) < 20.0 * z.kind.size()))
}

/// Takes the fallen out of the list, after wire, mines and fire.
pub(super) fn sweep(world: &mut World, h: &mut Horde) {
    for k in (0..h.dead.len()).rev() {
        if h.dead[k].hp <= 0.0 {
            let z = h.dead.swap_remove(k);
            fall(world, h, &z, z.mind.lit_by, -z.facing, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn farm() -> World {
        let mut w = host(1);
        w.horde.as_mut().unwrap().phase = Phase::Fight;
        w
    }

    fn put(w: &mut World, kind: Kind, x: f32) {
        let at = map::ground(&w.map, x);
        w.horde.as_mut().unwrap().dead.push(Zombie { ..Zombie::new(1, kind, at, 1.0) });
    }

    fn round(w: &World, at: Vec2, id: u32) -> Bullet {
        let vel = Vec2::new(2400.0, 0.0);
        Bullet { id, owner: w.soldiers[0].id, team: Team::Red, kind: WeaponKind::Rifle, pos: at, vel, damage: WeaponKind::Rifle.stats().damage, life: 5.0, view_delay_ticks: 0, full_for: 1.0 }
    }

    #[test]
    fn the_head_stops_a_walker_and_the_body_only_slows_it() {
        let shots = |high: f32| {
            let mut w = farm();
            put(&mut w, Kind::Walker, 2000.0);
            (1..60).find(|&n| {
                let foot = w.horde.as_ref().unwrap().dead[0].pos;
                let from = foot + Vec2::new(-20.0, high);
                let mut b = round(&w, from, n);
                meets(&mut w, &mut b, from, from + Vec2::X * 40.0);
                w.horde.as_ref().unwrap().dead.is_empty()
            })
        };
        let (head, body) = (shots(39.0).unwrap(), shots(20.0).unwrap());
        assert!(head <= 3 && body >= head * 4, "head {head}, body {body}");
    }

    #[test]
    fn they_reach_the_radio_and_break_it() {
        let mut w = farm();
        let ids: Vec<PlayerId> = w.soldiers.iter().map(|s| s.id).collect();
        for id in ids {
            w.remove_player(id);
        }
        let mut h = w.horde.take().unwrap();
        for k in 0..60 {
            let at = map::ground(&w.map, 3000.0 - k as f32 * 6.0);
            h.dead.push(Zombie { ..Zombie::new(k, Kind::Walker, at, 1.0) });
        }
        for _ in 0..60 * 240 {
            step(&mut w, &mut h);
            w.tick += 1;
            if h.radio().level == 0 {
                return;
            }
        }
        panic!("the radio still stands");
    }
}
