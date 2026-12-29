//! The training ground: one player and seven short stations from left to right on a map of its own. Whoever walks into a
//! station starts it, and whoever walks out of it leaves it. It runs only in the client, offline.

use glam::Vec2;

use crate::drops::DroppedGun;
use crate::map::{self, GROUND_STEP, Half, Map, Material, SURFACE};
use crate::squads::{self, OrderKind};
use crate::{Cause, DT, Event, Input, Kit, MAX_HEALTH, PlayerId, Soldier, Team, WeaponKind, WeaponState, World};

/// The map seeds that mean the training ground, as in `horde`: they differ in the last byte, one for each start.
const SEED: u64 = 0x4B49_434B_4452_4900;

pub fn here(seed: u64) -> bool {
    seed & !0xff == SEED
}

const WIDTH: f32 = 10700.0;
/// Height of the ground under all signs.
pub const FLOOR: f32 = SURFACE;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Move,
    Aim,
    Grenade,
    Cover,
    Help,
    Squad,
    Range,
}

/// The keys of a step, parted by |, and what the instructor says.
pub type Step = (&'static str, &'static str);

pub struct Station {
    pub kind: Kind,
    pub name: &'static str,
    /// Where its ground starts, where the clock starts, and where it ends.
    pub from: f32,
    pub start: f32,
    pub end: f32,
    /// Seconds for the medals. In the range the hits.
    pub gold: f32,
    pub silver: f32,
    pub steps: &'static [Step],
}

pub const COUNT: usize = 7;

pub static STATIONS: [Station; COUNT] = [
    Station {
        kind: Kind::Move,
        name: "RUN AND CLIMB",
        from: 0.0,
        start: 420.0,
        end: 1560.0,
        gold: 12.0,
        silver: 18.0,
        steps: &[
            ("A|D|SHIFT", "Run to the right, and sprint."),
            ("W", "Jump over the low walls. Hold it to climb the high one."),
            ("S", "Duck under the beam. At a sprint you slide."),
            ("W", "Hold it at the ladder. Then jump down to the flag."),
        ],
    },
    Station {
        kind: Kind::Aim,
        name: "AIM",
        from: 1660.0,
        start: 1800.0,
        end: 2900.0,
        gold: 14.0,
        silver: 24.0,
        steps: &[
            ("LEFT MOUSE", "Shoot each plate that stands up."),
            ("RIGHT MOUSE", "Hold it to look down the sights. Stand still for the far ones."),
            ("LEFT MOUSE", "The gun climbs while you hold the button. Fire short bursts."),
        ],
    },
    Station {
        kind: Kind::Grenade,
        name: "GRENADES",
        from: 2960.0,
        start: 3100.0,
        end: 4000.0,
        gold: 12.0,
        silver: 20.0,
        steps: &[
            ("SPACE", "Hold it and follow the dots. Let go to throw behind the wall."),
            ("SPACE", "It goes off after two seconds. Do not stand near your own."),
            ("3|SPACE", "Take a frag for the last wall. Flash and smoke do not knock plates down."),
        ],
    },
    Station {
        kind: Kind::Cover,
        name: "UNDER FIRE",
        from: 4060.0,
        start: 4200.0,
        end: 5120.0,
        gold: 17.0,
        silver: 26.0,
        steps: &[("S", "Stay down behind the wall while he fires. Each hit costs two seconds."), ("SHIFT", "He reloads. Run to the next wall!")],
    },
    Station {
        kind: Kind::Help,
        name: "HELP A MATE",
        from: 5200.0,
        start: 5380.0,
        end: 5900.0,
        gold: 7.5,
        silver: 11.0,
        steps: &[("A|D", "A mate is down. Run to him."), ("E", "Hold it beside him and stand still until he is up.")],
    },
    Station {
        kind: Kind::Squad,
        name: "LEAD THE SQUAD",
        from: 6000.0,
        start: 6150.0,
        end: 7350.0,
        gold: 28.0,
        silver: 42.0,
        steps: &[
            ("Z", "Call your two men. They follow you."),
            ("A|D", "Lead them to the flag."),
            ("C", "Tell them to hold this place."),
            ("G", "Point at the far flag and send them there."),
            ("", "Watch them go."),
        ],
    },
    Station {
        kind: Kind::Range,
        name: "THE RANGE",
        from: 7550.0,
        start: 7650.0,
        end: WIDTH,
        gold: 20.0,
        silver: 12.0,
        steps: &[
            ("E", "Every gun lies here. Walk to one and take it."),
            ("D", "Now walk on to the white line."),
            ("LEFT MOUSE", "Shoot the plates. Your thirty seconds start with the first hit."),
        ],
    },
];

pub const RANGE_SECONDS: f32 = 30.0;
/// Where the guns of the range lie, the primaries first, and the line to shoot from.
const STAND: f32 = 7720.0;
const STAND_GAP: f32 = 52.0;
pub const LINE: f32 = 8700.0;
/// The two flags of the squad.
pub const POSTS: [f32; 2] = [6700.0, 7250.0];
const NEST: f32 = 5300.0;
const PATIENT: f32 = 5720.0;
/// Seconds the gunner fires, and how long he needs to reload.
const BURST: f32 = 2.6;
const PAUSE: f32 = 2.4;
const HIT_COSTS: f32 = 2.0;

/// A steel plate: its foot on the ground at `x`, how high it hangs, how far and how fast it runs to and fro.
struct Plate(f32, f32, f32, f32);
static AIM: [Plate; 8] = [
    Plate(2140.0, 34.0, 0.0, 0.0),
    Plate(2300.0, 34.0, 0.0, 0.0),
    Plate(2230.0, 86.0, 0.0, 0.0),
    Plate(2470.0, 34.0, 0.0, 0.0),
    Plate(2620.0, 70.0, 0.0, 0.0),
    Plate(2520.0, 120.0, 0.0, 0.0),
    Plate(2760.0, 34.0, 0.0, 0.0),
    Plate(2700.0, 96.0, 0.0, 0.0),
];
static PITS: [Plate; 3] = [Plate(3440.0, 22.0, 0.0, 0.0), Plate(3650.0, 22.0, 0.0, 0.0), Plate(3860.0, 22.0, 0.0, 0.0)];
static FAR: [Plate; 7] = [
    Plate(9020.0, 34.0, 60.0, 0.8),
    Plate(9160.0, 90.0, 0.0, 0.0),
    Plate(9310.0, 34.0, 110.0, 1.1),
    Plate(9480.0, 130.0, 90.0, 0.7),
    Plate(9630.0, 34.0, 0.0, 0.0),
    Plate(9820.0, 80.0, 150.0, 1.3),
    Plate(10100.0, 34.0, 120.0, 0.6),
];
pub const PLATE_RADIUS: f32 = 17.0;

#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// Its foot and its middle now.
    pub foot: Vec2,
    pub at: Vec2,
    /// It can be hit.
    pub on: bool,
    /// How far it has turned up, 0..1.
    pub up: f32,
    /// Seconds until it comes back up. Only in the range.
    back: f32,
    down: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// The player has not crossed the start line yet.
    Wait,
    Run,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Medal {
    Bronze,
    Silver,
    Gold,
}

pub fn medal(stage: usize, result: f32) -> Medal {
    let s = &STATIONS[stage];
    let reaches = |mark: f32| if s.kind == Kind::Range { result >= mark } else { result <= mark };
    if reaches(s.gold) {
        Medal::Gold
    } else if reaches(s.silver) {
        Medal::Silver
    } else {
        Medal::Bronze
    }
}

pub struct Drill {
    pub me: PlayerId,
    pub stage: usize,
    pub phase: Phase,
    /// Seconds in this phase. In `Run` the time that counts, with what hits cost.
    pub clock: f32,
    pub step: usize,
    pub targets: Vec<Target>,
    /// Plates hit. Under fire the bullets that hit the player.
    pub hits: u32,
    /// The time or the hits of the run that just ended.
    pub result: f32,
    /// The gunner fires now.
    pub fires: bool,
    mates: [PlayerId; 2],
    patient: PlayerId,
    gunner: Option<PlayerId>,
    /// Seconds the player has been down.
    fell: f32,
    /// Seconds until the next bullet counts, so that a burst costs once.
    sting: f32,
    /// The player has stood behind the start line since the last run.
    ready: bool,
    /// He has taken a gun of the range.
    armed: bool,
}

impl Drill {
    pub fn station(&self) -> &'static Station {
        &STATIONS[self.stage]
    }

    /// What to do now.
    pub fn line(&self) -> Step {
        if self.phase == Phase::Wait && self.station().kind != Kind::Range {
            return if self.ready { ("D", "Walk over the start line. The clock starts there.") } else { ("A", "Go back to the left, behind the start line.") };
        }
        self.station().steps[self.step.min(self.station().steps.len() - 1)]
    }

    /// Where the player should go next.
    pub fn goal(&self) -> f32 {
        let s = self.station();
        match (s.kind, self.phase, self.step) {
            (Kind::Range, _, 0) => STAND + 3.0 * STAND_GAP,
            (Kind::Range, ..) => LINE,
            (_, Phase::Wait, _) => if self.ready { s.start + 40.0 } else { s.start - 60.0 },
            (_, Phase::Done, _) => STATIONS.get(self.stage + 1).map_or(LINE, |n| n.start),
            (Kind::Aim, ..) => s.start + 60.0,
            // As near as an arm throws.
            (Kind::Grenade, ..) => (PITS[(self.hits as usize).min(PITS.len() - 1)].0 - 540.0).max(s.start + 60.0),
            (Kind::Help, ..) => PATIENT,
            (Kind::Squad, _, 0..=2) => POSTS[0],
            (Kind::Squad, ..) => POSTS[1],
            _ => s.end,
        }
    }
}

/// The guns of the range and where each one lies.
pub fn stands() -> impl Iterator<Item = (WeaponKind, f32)> {
    WeaponKind::PRIMARIES.into_iter().chain(WeaponKind::SECONDARIES).enumerate().map(|(k, gun)| (gun, STAND + STAND_GAP * k as f32))
}

/// Height of the ground over `SURFACE`, straight lines between the points.
const RELIEF: [(f32, f32); 3] = [(0.0, 0.0), (9700.0, 0.0), (WIDTH, 60.0)];

pub(crate) fn build(seed: u64) -> Map {
    let mut half = Half::default();
    let surface: Vec<f32> = (0..=(WIDTH / GROUND_STEP) as usize)
        .map(|i| {
            let x = i as f32 * GROUND_STEP;
            let k = RELIEF.partition_point(|p| p.0 <= x).clamp(1, RELIEF.len() - 1);
            let (a, b) = (RELIEF[k - 1], RELIEF[k]);
            (SURFACE + a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)).round()
        })
        .collect();
    let y = SURFACE;
    let mut block = |x0: f32, x1: f32, low: f32, high: f32| half.solid(Material::Concrete, x0, y + low, x1, y + high);
    // Run and climb: two low walls, a high one, a beam to duck under and a tower with steps behind it.
    for (x, high) in [(660.0, 40.0), (760.0, 40.0), (880.0, 92.0)] {
        block(x, x + 18.0, -10.0, high);
    }
    block(1000.0, 1110.0, 36.0, 96.0);
    block(1210.0, 1300.0, -10.0, 210.0);
    block(1300.0, 1380.0, -10.0, 130.0);
    block(1380.0, 1450.0, -10.0, 60.0);
    for p in &PITS {
        block(p.0 - 66.0, p.0 - 48.0, -10.0, 52.0);
        // Keeps a grenade that came over the first wall.
        block(p.0 + 48.0, p.0 + 66.0, -10.0, 36.0);
    }
    for x in [4430.0, 4650.0, 4870.0] {
        block(x, x + 20.0, -10.0, 46.0);
    }
    block(NEST - 34.0, NEST + 34.0, -10.0, 60.0);
    block(5570.0, 5588.0, -10.0, 42.0);
    half.ladders.push(map::Ladder { foot: Vec2::new(1201.0, y), top: y + 210.0, wall: 1.0 });
    Map::one_way(seed, surface, half, &[])
}

fn stand(world: &mut World, id: PlayerId, x: f32) {
    let pos = Vec2::new(x, world.map.ground_height(x) + 1.0);
    let s = world.soldier_mut(id).unwrap();
    (s.pos, s.vel, s.health, s.alive, s.new_joiner) = (pos, Vec2::ZERO, MAX_HEALTH, true, false);
    (s.bleed, s.limp, s.revive, s.recoil, s.respawn_in) = (0.0, 0.0, 0.0, 0.0, 0.0);
    (s.mount, s.on_stairs) = (None, false);
    (s.facing, s.aim_angle, s.using_secondary) = (1.0, 0.0, false);
    s.weapon = WeaponState::new(s.kit.primary);
    s.secondary = WeaponState::new(s.kit.secondary);
    world.events.push(Event::Spawned { id, pos });
}

fn enlist(world: &mut World, name: &str, is_bot: bool, team: Team, x: f32, primary: WeaponKind) -> PlayerId {
    let id = world.add_player(name, is_bot);
    let s = world.soldier_mut(id).unwrap();
    (s.team, s.kit) = (team, Kit { primary, secondary: WeaponKind::Pistol });
    stand(world, id, x);
    id
}

/// The training ground with the player at a station. `take` counts the starts.
pub fn start(name: &str, stage: usize, take: u8) -> (World, PlayerId) {
    let mut world = World::new(SEED | take as u64);
    // Nobody shares a number with a soldier of an earlier start: the client would dress them in the old clothes.
    world.next_id += 1000 * (take as u32 + 1);
    world.freeze_left = 0.0;
    let me = enlist(&mut world, name, false, Team::Red, 200.0, WeaponKind::Rifle);
    let mates = [("Baker", WeaponKind::Lmg, 6230.0), ("Ellis", WeaponKind::Smg, 6290.0)].map(|(name, gun, x)| enlist(&mut world, name, true, Team::Red, x, gun));
    let patient = enlist(&mut world, "Harris", true, Team::Red, PATIENT, WeaponKind::Rifle);
    let mut d = Drill { me, stage, phase: Phase::Wait, clock: 0.0, step: 0, targets: Vec::new(), hits: 0, result: 0.0, fires: false, mates, patient, gunner: None, fell: 0.0, sting: 0.0, ready: false, armed: false };
    move_to(&mut world, &mut d, stage);
    world.drill = Some(Box::new(d));
    (world, me)
}

/// Puts the player at the start of a station.
pub fn go(world: &mut World, stage: usize) {
    let Some(mut d) = world.drill.take() else { return };
    move_to(world, &mut d, stage.min(STATIONS.len() - 1));
    world.drill = Some(d);
}

/// The range once more, from where the player stands.
pub fn range_again(world: &mut World) {
    if let Some(d) = world.drill.as_mut().filter(|d| d.station().kind == Kind::Range && d.phase == Phase::Done) {
        (d.phase, d.clock, d.hits, d.armed) = (Phase::Wait, 0.0, 0, true);
    }
}

fn move_to(world: &mut World, d: &mut Drill, stage: usize) {
    let s = &STATIONS[stage];
    stand(world, d.me, (s.from + 40.0).max(s.start - 160.0));
    enter(world, d, stage);
}

/// Everything in a station as it is before a run.
fn enter(world: &mut World, d: &mut Drill, stage: usize) {
    (d.stage, d.phase, d.clock, d.step, d.hits, d.fires) = (stage, Phase::Wait, 0.0, 0, 0, false);
    (d.sting, d.ready, d.armed) = (0.0, false, false);
    d.targets.clear();
    world.drops.clear();
    if let Some(id) = d.gunner.take() {
        world.remove_player(id);
    }
    let plates = match STATIONS[stage].kind {
        Kind::Aim => &AIM[..],
        Kind::Grenade => &PITS[..],
        Kind::Range => &FAR[..],
        Kind::Cover => {
            let id = enlist(world, "Gunner", true, Team::Blue, NEST, WeaponKind::Lmg);
            world.soldier_mut(id).unwrap().pos.y = SURFACE + 61.0;
            d.gunner = Some(id);
            &[]
        }
        Kind::Help => {
            stand(world, d.patient, PATIENT);
            let i = world.soldiers.iter().position(|s| s.id == d.patient).unwrap();
            crate::combat::kill(world, i, None, None, None, Some(Cause::Bleeding), Vec2::ZERO);
            &[]
        }
        Kind::Squad => {
            for (id, x) in d.mates.into_iter().zip([6230.0, 6290.0]) {
                stand(world, id, x);
            }
            squads::give_order(world, d.me, None);
            &[]
        }
        _ => &[],
    };
    for p in plates {
        let foot = Vec2::new(p.0, world.map.ground_height(p.0));
        d.targets.push(Target { foot, at: foot + Vec2::Y * p.1, on: false, up: 0.0, back: 0.0, down: false });
    }
}

/// After the bots have thought: only the squad works by itself, and only in its station.
pub(crate) fn steer(world: &mut World) {
    let Some(d) = world.drill.take() else { return };
    let led = d.station().kind == Kind::Squad && squads::squad_of(world, d.me).is_some_and(|q| q.order.is_some());
    let at = world.soldier(d.me).filter(|s| s.alive).map(|s| s.pos + Vec2::Y * (s.height() * 0.6));
    for s in world.soldiers.iter_mut().filter(|s| s.is_bot) {
        if led && d.mates.contains(&s.id) {
            (s.input.fire, s.input.throw) = (false, false);
            continue;
        }
        let gunner = Some(s.id) == d.gunner;
        let aim = at.filter(|_| gunner).unwrap_or(s.shoulder() + Vec2::X * 300.0);
        s.input = Input { aim, fire: gunner && d.fires && at.is_some(), ..Input::default() };
    }
    world.drill = Some(d);
}

/// Share of the damage of a bullet that gets through to soldier `i`. Nobody is hurt here, and people in an
/// easy battle only half.
pub(crate) fn harm(world: &World, i: usize) -> f32 {
    if world.drill.is_some() {
        0.0
    } else if world.easy() && !world.soldiers[i].is_bot {
        0.5
    } else {
        1.0
    }
}

/// At the end of a tick.
pub(crate) fn update(world: &mut World) {
    let Some(mut d) = world.drill.take() else { return };
    care(world, &mut d);
    if let Some(s) = world.soldier(d.me).filter(|s| s.alive) {
        let x = s.pos.x;
        let stage = STATIONS.iter().rposition(|t| x >= t.from).unwrap_or(0);
        // Back behind the line starts a run over.
        let again = d.phase != Phase::Wait && d.station().kind != Kind::Range && x < d.station().start - 30.0;
        if stage != d.stage || again {
            enter(world, &mut d, stage);
        }
    }
    plates(world, &mut d);
    d.clock += DT;
    let me = world.soldier(d.me).cloned();
    if let Some(s) = me.filter(|s| s.alive) {
        let range = d.station().kind == Kind::Range;
        match d.phase {
            Phase::Wait => {
                d.armed |= world.events.iter().any(|e| matches!(e, Event::GunPickedUp { id } if *id == d.me));
                d.step = if range && s.pos.x > LINE - 200.0 { 2 } else { (range && d.armed) as usize };
                d.ready |= s.pos.x <= d.station().start;
                let begins = if range { d.hits > 0 } else { d.ready && s.pos.x > d.station().start };
                if begins {
                    (d.phase, d.clock) = (Phase::Run, 0.0);
                }
            }
            Phase::Run => {
                if runs(world, &mut d, &s) {
                    d.result = if range { d.hits as f32 } else { d.clock };
                    (d.phase, d.clock, d.fires) = (Phase::Done, 0.0, false);
                }
            }
            // Until the player walks back, or asks for the range once more.
            Phase::Done => {}
        }
    }
    world.drill = Some(d);
}

/// Wounds close at once and pockets never get empty. Who falls to his own grenade or drowns stands up at the start.
fn care(world: &mut World, d: &mut Drill) {
    for s in world.soldiers.iter_mut().filter(|s| s.alive) {
        (s.health, s.bleed, s.limp) = (MAX_HEALTH, 0.0, 0.0);
        for w in [&mut s.weapon, &mut s.secondary] {
            w.spare = w.spare.max(w.kind.full_spare());
        }
        if s.id == d.me {
            s.grenades = s.grenades.map(|n| n.max(1));
        }
    }
    if world.soldier(d.me).is_some_and(|s| s.alive) {
        d.fell = 0.0;
    } else {
        d.fell += DT;
        if d.fell > 1.6 {
            let stage = d.stage;
            move_to(world, d, stage);
        }
    }
    let ranged = d.station().kind == Kind::Range;
    world.drops.retain(|g| ranged && stands().any(|(kind, x)| g.weapon.kind == kind && (g.pos.x - x).abs() < 12.0));
    if ranged {
        for (kind, x) in stands() {
            if !world.drops.iter().any(|g| g.weapon.kind == kind) {
                world.drops.push(DroppedGun { pos: Vec2::new(x, world.map.ground_height(x) + 3.0), vel: Vec2::ZERO, weapon: WeaponState::new(kind) });
            }
        }
    }
}

/// Moves the plates and finds the ones that were hit.
fn plates(world: &mut World, d: &mut Drill) {
    let kind = d.station().kind;
    let (list, t) = (if kind == Kind::Range { &FAR[..] } else { &[] }, world.tick as f32 * DT);
    for (target, p) in d.targets.iter_mut().zip(list) {
        let x = p.0 + p.2 * (t * p.3).sin();
        target.foot = Vec2::new(x, world.map.ground_height(x));
        target.at = target.foot + Vec2::Y * p.1;
    }
    let down = d.targets.iter().filter(|t| t.down).count();
    for (k, target) in d.targets.iter_mut().enumerate() {
        target.back = (target.back - DT).max(0.0);
        if kind == Kind::Range && target.back == 0.0 && d.phase != Phase::Done {
            target.down = false;
        }
        // The plates to aim at come one by one, the last ones in pairs.
        let turn = match kind {
            Kind::Range => true,
            Kind::Aim => d.phase == Phase::Run && k < down + if down < 5 { 1 } else { 2 },
            _ => d.phase == Phase::Run,
        };
        target.on = !target.down && turn;
        target.up = (target.up + if target.on { 6.0 } else { -8.0 } * DT).clamp(0.0, 1.0);
        if !target.on || target.up < 0.5 {
            continue;
        }
        let shot = kind != Kind::Grenade
            && world.bullets.iter().filter(|b| b.owner == d.me).any(|b| {
                let way = b.vel * DT;
                let from = b.pos - way;
                let k = ((target.at - from).dot(way) / way.length_squared().max(1e-6)).clamp(0.0, 1.0);
                (from + way * k).distance(target.at) < PLATE_RADIUS
            });
        let blast = world.events.iter().any(|e| matches!(e, Event::Explosion { owner, pos, .. } if *owner == d.me && pos.distance(target.at) < 95.0));
        if shot || blast {
            (target.down, target.back) = (true, 1.4);
            d.hits += 1;
            world.events.push(Event::Plate { pos: target.at, normal: Vec2::NEG_X });
        }
    }
}

/// One tick of a run. True when it is over.
fn runs(world: &mut World, d: &mut Drill, s: &Soldier) -> bool {
    let station = d.station();
    let x = s.pos.x;
    match station.kind {
        Kind::Move => {
            d.step = [600.0, 960.0, 1130.0].iter().filter(|m| x > **m).count();
            x > station.end && s.grounded
        }
        Kind::Aim => {
            d.step = (d.hits as usize / 2).min(2);
            d.hits as usize >= AIM.len()
        }
        Kind::Grenade => {
            d.step = (d.hits as usize).min(2);
            d.hits as usize >= PITS.len()
        }
        Kind::Cover => {
            d.sting = (d.sting - DT).max(0.0);
            if d.sting == 0.0 && world.events.iter().any(|e| matches!(e, Event::Hit { victim, .. } if *victim == d.me)) {
                (d.sting, d.hits) = (0.6, d.hits + 1);
                d.clock += HIT_COSTS;
            }
            d.fires = world.tick as f32 * DT % (BURST + PAUSE) < BURST;
            d.step = !d.fires as usize;
            x > station.end
        }
        Kind::Help => {
            d.step = ((x - PATIENT).abs() < 120.0) as usize;
            world.soldier(d.patient).is_some_and(|p| p.alive)
        }
        Kind::Squad => leads(world, d, s),
        Kind::Range => {
            d.step = 2;
            d.clock >= RANGE_SECONDS
        }
    }
}

fn leads(world: &World, d: &mut Drill, s: &Soldier) -> bool {
    let order = squads::squad_of(world, d.me).and_then(|q| q.order);
    let there = |x: f32, reach: f32| d.mates.iter().all(|&id| world.soldier(id).is_some_and(|m| (m.pos.x - x).abs() < reach));
    let wants = |kind: OrderKind| order.is_some_and(|o| o.kind == kind);
    let sent = order.is_some_and(|o| o.kind == OrderKind::Attack && (o.at.x - POSTS[1]).abs() < 260.0);
    // Another order in between takes him back to the step where it went wrong.
    d.step = match d.step {
        0 if wants(OrderKind::Follow) => 1,
        1 if !wants(OrderKind::Follow) => 0,
        1 if (s.pos.x - POSTS[0]).abs() < 160.0 && there(POSTS[0], 300.0) => 2,
        2 if wants(OrderKind::Hold) => 3,
        3 if sent => 4,
        4 if !sent => 3,
        4 => return there(POSTS[1], 260.0),
        same => same,
    };
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_station_starts_with_the_player_on_his_feet_and_stays_the_same_station() {
        for stage in 0..STATIONS.len() {
            let (mut world, me) = start("You", stage, stage as u8);
            for _ in 0..240 {
                world.step();
            }
            let s = world.soldier(me).unwrap();
            assert!(s.alive && s.grounded, "station {stage}");
            assert_eq!(world.drill.as_ref().unwrap().stage, stage);
        }
    }

    #[test]
    fn a_hit_plate_starts_the_clock_and_the_last_one_ends_the_run() {
        let (mut world, me) = start("You", 1, 0);
        world.soldier_mut(me).unwrap().pos.x = STATIONS[1].start - 5.0;
        for _ in 0..60 * 20 {
            let d = world.drill.as_ref().unwrap();
            if d.phase == Phase::Done {
                break;
            }
            let aim = d.targets.iter().find(|t| t.on).map_or(Vec2::ZERO, |t| t.at);
            let fire = world.tick % 12 < 6;
            let move_x = (d.phase == Phase::Wait) as i8;
            world.set_input(me, Input { move_x, aim, fire, ..Input::default() });
            world.step();
        }
        let d = world.drill.as_ref().unwrap();
        assert_eq!((d.phase, d.hits as usize), (Phase::Done, AIM.len()));
    }

    /// Does only what the instructor's keys and the arrow say, like somebody who plays for the first time.
    fn obey(world: &mut World, me: PlayerId, tick: u32) {
        let d = world.drill.as_ref().unwrap();
        let s = world.soldier(me).unwrap();
        let (keys, _) = d.line();
        let has = |key: &str| keys.split('|').any(|k| k == key);
        let (to, kind) = (d.goal() - s.pos.x, d.station().kind);
        let target = d.targets.iter().filter(|t| t.on).map(|t| t.at).next();
        let ahead = s.pos + Vec2::new(300.0, 30.0);
        // Everybody walks to the arrow, and jumps at what stands in the way.
        let walks = if kind == Kind::Cover && has("S") && s.pos.x > 4300.0 { 0 } else if to.abs() > 12.0 { to.signum() as i8 } else { 0 };
        let stuck = walks != 0 && s.vel.x.abs() < 20.0;
        let mut input = Input { move_x: walks, sprint: has("SHIFT"), aim: ahead, ..Input::default() };
        input.crouch = has("S") && (kind != Kind::Move || (940.0..1130.0).contains(&s.pos.x));
        input.jump = !input.crouch && (stuck || s.climb.is_some() || s.on_ladder || has("W") && s.pos.x > 1150.0);
        input.use_key = has("E") && (walks == 0 || kind == Kind::Range && tick % 40 == 0);
        if let Some(at) = target.filter(|_| has("LEFT MOUSE") || has("RIGHT MOUSE")) {
            (input.aim, input.fire) = (at, tick % 14 < 5);
        }
        if (has("SPACE") || has("3")) && let Some(at) = target {
            input.select = if has("3") { 3 } else { 0 };
            input.aim = at;
            input.throw = walks == 0 && tick % 150 < 30;
        }
        let order = |kind, x: f32| Some(squads::Order { kind, at: Vec2::new(x, FLOOR) });
        let (x, far) = (s.pos.x, POSTS[1]);
        world.set_input(me, input);
        if tick % 30 == 0 && kind == Kind::Squad && world.drill.as_ref().unwrap().phase == Phase::Run {
            for (key, call) in [("Z", order(OrderKind::Follow, x)), ("C", order(OrderKind::Hold, x)), ("G", order(OrderKind::Attack, far))] {
                if keys == key {
                    squads::give_order(world, me, call);
                }
            }
        }
    }

    #[test]
    fn who_does_what_the_text_says_gets_through_every_station() {
        let (mut world, me) = start("You", 0, 0);
        let mut took = [0u32; COUNT];
        for tick in 0..60 * 400 {
            let (stage, phase) = { let d = world.drill.as_ref().unwrap(); (d.stage, d.phase) };
            took[stage] += 1;
            assert!(took[stage] < 60 * 150, "stuck at {}: {:?} {:?}", STATIONS[stage].name, world.drill.as_ref().unwrap().line(), world.soldier(me).unwrap().pos);
            if stage + 1 == COUNT && phase == Phase::Done {
                break;
            }
            // He stands around for a minute, then runs back over the line, and falls once.
            match (stage, took[stage]) {
                (2, 1..3600) => world.set_input(me, Input::default()),
                (4, 300..420) => world.set_input(me, Input { move_x: -1, ..Input::default() }),
                (5, 900) => {
                    let i = world.soldiers.iter().position(|s| s.id == me).unwrap();
                    crate::combat::kill(&mut world, i, None, None, None, Some(Cause::Crushed), Vec2::ZERO);
                }
                _ => obey(&mut world, me, tick),
            }
            world.step();
        }
        let d = world.drill.as_ref().unwrap();
        assert_eq!((d.stage + 1, d.phase), (COUNT, Phase::Done), "{took:?}");
        assert!(d.result > 0.0);
        // The card stays until he decides.
        for _ in 0..60 * 60 {
            world.set_input(me, Input::default());
            world.step();
        }
        assert_eq!(world.drill.as_ref().unwrap().phase, Phase::Done);
        range_again(&mut world);
        assert_eq!(world.drill.as_ref().unwrap().phase, Phase::Wait);
    }

    #[test]
    fn a_patient_who_is_helped_up_ends_the_station() {
        let (mut world, me) = start("You", 4, 0);
        world.soldier_mut(me).unwrap().pos.x = STATIONS[4].start - 1.0;
        world.step();
        world.soldier_mut(me).unwrap().pos.x = PATIENT - 20.0;
        for _ in 0..60 * 7 {
            world.set_input(me, Input { use_key: true, aim: Vec2::new(PATIENT, 330.0), ..Input::default() });
            world.step();
        }
        assert_eq!(world.drill.as_ref().unwrap().phase, Phase::Done);
    }
}
