//! Engineers. With the tools in hand a soldier digs, lays sandbags and puts up wire. Work goes stroke by stroke, and any
//! engineer of the team can go on with it.
//! What changes the terrain travels as a `TerrainHit` with radius 0, so every client gets the same ground.

use glam::Vec2;

use crate::collapse::Stage;
use crate::map::{self, Map, Material, Part, Platform, TerrainHit};
use crate::{DT, Event, Soldier, Team, WeaponKind, World};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Work {
    #[default]
    Bags,
    Trench,
    Wire,
}

impl Work {
    /// In enum order, so `work as usize` indexes it. The keys 1 to 3 pick them while the tools are in hand.
    pub const ALL: [Work; 3] = [Work::Bags, Work::Trench, Work::Wire];

    pub fn name(self) -> &'static str {
        match self {
            Work::Bags => "SANDBAGS",
            Work::Trench => "DIG",
            Work::Wire => "WIRE",
        }
    }

    /// Supplies one finished piece takes. They are the `ammo` of the tools and come back slowly by themselves.
    pub fn cost(self) -> u16 {
        match self {
            Work::Trench => 0,
            Work::Bags | Work::Wire => 2,
        }
    }

    /// Strokes of the spade or the hammer until it stands.
    pub fn strokes(self) -> u8 {
        match self {
            Work::Bags | Work::Trench => 4,
            Work::Wire => 3,
        }
    }
}

/// Why nothing can be built there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    TooFar,
    NoSupplies,
    Steep,
    InTheWay,
    House,
    Flag,
    Water,
    Done,
}

impl Why {
    pub fn text(self) -> &'static str {
        match self {
            Why::TooFar => "TOO FAR AWAY",
            Why::NoSupplies => "OUT OF SUPPLIES, WAIT OR GO TO A TRENCH",
            Why::Steep => "THE GROUND IS TOO STEEP",
            Why::InTheWay => "SOMETHING IS IN THE WAY",
            Why::House => "NOT INSIDE A HOUSE",
            Why::Flag => "TOO CLOSE TO THE TRENCH OR THE BASE",
            Why::Water => "NOT IN WATER",
            Why::Done => "THIS PIECE IS FINISHED, AIM BESIDE IT",
        }
    }
}

/// Where a piece would go for an engineer who aims at a point. The ghost and the bots use the same one as the game.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub work: Work,
    /// The middle of the piece on the ground.
    pub at: Vec2,
    /// Full width and height. A trench goes down by the height, all else goes up.
    pub size: Vec2,
    /// 1 when the enemy side is to the right, -1 to the left.
    pub dir: f32,
    /// Strokes done already, when it goes on with a piece that is begun.
    pub done: u8,
    pub no: Option<Why>,
}

/// A piece that is begun and not finished.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    pub work: Work,
    pub team: Team,
    pub at: Vec2,
    pub size: Vec2,
    pub dir: f32,
    pub done: u8,
    /// Seconds until it is given up. Each stroke starts them again.
    pub left: f32,
}

/// How far an engineer reaches with the tools.
pub const REACH: f32 = 130.0;
/// Seconds between two strokes.
pub const STROKE: f32 = 0.42;

/// Seconds a piece that is begun waits for the next stroke.
const SITE_SECONDS: f32 = 45.0;
/// Seconds until one more supply is at hand, out in the field and in a held trench or the base.
const REFILL: [f32; 2] = [5.0, 0.6];
/// Floors of trenches lie on a grid, so pieces side by side run into each other.
const CUT: f32 = 80.0;
const CUT_SLOPE: f32 = 60.0;
/// Four strokes make a hole a man shoots out of standing and hides in crouched.
const SPADE: f32 = 7.0;
const BAG_ROW: f32 = 7.5;
const BAG_ROWS: u8 = 4;
const BAG_WIDTH: f32 = 60.0;
/// A cover starts this far under the ground.
const SUNK: f32 = 4.0;
/// Hits with no radius from here on are strokes, below it are the steps of falling houses.
pub(crate) const STROKES: f32 = 65536.0;

fn code(p: &Plan, step: u8, right: bool) -> TerrainHit {
    let power = 65536 + p.work as u32 * 32 + right as u32 * 16 + step as u32;
    TerrainHit { pos: p.at, radius: 0.0, power: power as f32 }
}

impl Map {
    /// How far the ground at `x` lies under the ground the map began with. Below 0 where earth was heaped up.
    pub fn cut_depth(&self, x: f32) -> f32 {
        let k = (x / self.ground_step).round() as usize;
        self.first.get(k).map_or(0.0, |f| f - self.ground[k])
    }

    /// Every trench of the engineers with its middle and the strokes done.
    pub fn cuts(&self) -> Vec<(f32, u8)> {
        let mut all: Vec<(f32, u8)> = Vec::new();
        for h in self.hits.iter().filter(|h| h.radius == 0.0 && h.power >= STROKES) {
            let low = h.power as u32 % 65536;
            if low / 32 != Work::Trench as u32 {
                continue;
            }
            let done = (low % 16) as u8 + 1;
            match all.iter_mut().find(|c| c.0 == h.pos.x) {
                Some(c) => c.1 = c.1.max(done),
                None => all.push((h.pos.x, done)),
            }
        }
        all
    }

    /// One stroke of an engineer on the terrain. `at` and `power` may come from the net.
    pub(crate) fn stroke(&mut self, at: Vec2, power: f32) -> bool {
        let low = power as u32 % 65536;
        let (step, right) = ((low % 16) as u8, low & 16 != 0);
        if !at.is_finite() || at.x < 200.0 || at.x > self.width - 200.0 {
            return false;
        }
        match Work::ALL.get(low as usize / 32) {
            Some(Work::Trench) => {
                let depth = SPADE * (step + 1) as f32;
                let n = ((CUT * 0.5 + CUT_SLOPE) / self.ground_step) as isize + 2;
                let mid = (at.x / self.ground_step).round() as isize;
                for i in (mid - n).max(0)..=(mid + n).min(self.ground.len() as isize - 1) {
                    let i = i as usize;
                    let off = i as f32 * self.ground_step - at.x;
                    let share = ((CUT * 0.5 + CUT_SLOPE - off.abs()) / CUT_SLOPE).clamp(0.0, 1.0);
                    if share > 0.0 {
                        self.lower(i, self.first[i] - depth * share);
                    } else if (off > 0.0) == right && self.ground[i] >= self.first[i] - 1.0 {
                        // The earth goes on the lip towards the enemy.
                        self.ground[i] = self.ground[i].max(self.first[i] + step as f32 * 1.3);
                    }
                }
                true
            }
            Some(Work::Bags) => {
                match self.covers.iter().position(|c| lies_at(c, at)) {
                    Some(k) => self.covers[k].1.y += BAG_ROW,
                    None => {
                        let mut min = at - Vec2::new(BAG_WIDTH * 0.5, SUNK);
                        for _ in 0..64 {
                            if map::bags(min) {
                                break;
                            }
                            min.x += 0.125;
                        }
                        self.covers.push((min, min + Vec2::new(BAG_WIDTH, SUNK + BAG_ROW)));
                    }
                }
                true
            }
            Some(Work::Wire) => {
                let min = at - Vec2::X * map::WIRE.x * 0.5;
                self.wires.push((min, min + map::WIRE));
                true
            }
            None => false,
        }
    }

    /// Digs a column down to `y`. Later dents are measured from there.
    fn lower(&mut self, i: usize, y: f32) {
        self.ground[i] = self.ground[i].min(y);
        self.surface[i] = self.surface[i].min(y);
        self.mud[i] = 0.0;
    }
}

/// The sandbags of the cover `c` stand on the ground at `at`.
fn lies_at((min, max): &(Vec2, Vec2), at: Vec2) -> bool {
    ((min.x + max.x) * 0.5 - at.x).abs() < 6.0 && (min.y + SUNK - at.y).abs() < 6.0
}

/// How much room a piece needs round itself.
struct Room {
    x0: f32,
    x1: f32,
    /// It cuts into the ground.
    digs: bool,
    /// This far from a flag.
    flag: f32,
}

fn in_the_way(world: &World, r: &Room) -> Option<Why> {
    let map = &world.map;
    let (x0, x1) = (r.x0, r.x1);
    let on = |a: f32, b: f32, gap: f32| b + gap > x0 && a - gap < x1;
    if x0 < 300.0 || x1 > map.width - 300.0 || map.bases.iter().any(|(a, b)| on(a.x, b.x, 90.0)) || map.fobs.iter().any(|f| on(f.x, f.x, r.flag)) {
        return Some(Why::Flag);
    }
    let gap = if r.digs { 12.0 } else { 6.0 };
    if map.backdrops.iter().any(|(a, b)| on(a.x, b.x, gap)) {
        return Some(Why::House);
    }
    let columns = (x0 / map.ground_step) as usize..=((x1 / map.ground_step).ceil() as usize).min(map.ground.len() - 1);
    if columns.clone().any(|i| world.water.get(i).is_some_and(|&d| d > 2.0)) {
        return Some(Why::Water);
    }
    let solid = |p: &Platform| {
        let (lo, hi) = p.bounds();
        let y = map.ground_height(lo.x.max(x0).min(x1));
        p.building.is_none() && !matches!(p.part, Part::Tree(_)) && on(lo.x, hi.x, -2.0) && lo.y < y + 60.0 && hi.y > y - if r.digs { 100.0 } else { 4.0 } && !(p.material == Material::Earth && !r.digs)
    };
    let heap = columns.clone().any(|i| map.structure.heap.get(i).is_some_and(|&h| h > 1.0));
    let tree = map.structure.trees.iter().any(|t| t.stage == Stage::Standing && on(t.foot.x, t.foot.x, if r.digs { 10.0 } else { 0.0 }));
    let stack = map.structure.stacks.iter().any(|s| s.room.is_none() && s.stage == Stage::Standing && on(s.foot.x, s.foot.x, s.size.x));
    let cover = r.digs && (map.covers.iter().any(|(a, b)| on(a.x, b.x, 0.0)) || map.wires.iter().any(|(a, b)| on(a.x, b.x, 0.0)));
    let gun = world.emplacements.iter().any(|e| e.x > 0.0 && on(e.x, e.x, 24.0));
    (map.platforms.iter().any(solid) || heap || tree || stack || cover || gun).then_some(Why::InTheWay)
}

/// Where `work` would go for `s` who aims at `aim`.
pub fn plan(world: &World, s: &Soldier, work: Work, aim: Vec2) -> Plan {
    let map = &world.map;
    let dir = if s.team == world.attackers { 1.0 } else { -1.0 };
    let x = aim.x.clamp(s.pos.x - REACH, s.pos.x + REACH).clamp(20.0, map.width - 20.0);
    let mut p = match work {
        Work::Bags => bags(world, s, x),
        Work::Trench => {
            let x = (x / CUT).round() * CUT;
            let half = CUT * 0.5 + CUT_SLOPE;
            let depth = map.cut_depth(x);
            let steep = (map.ground_height(x - half) - map.ground_height(x + half)).abs() > 70.0;
            let no = if depth >= SPADE * work.strokes() as f32 - 1.0 { Some(Why::Done) } else { in_the_way(world, &Room { x0: x - CUT * 0.5 - 15.0, x1: x + CUT * 0.5 + 15.0, digs: true, flag: map::FOB_REACH + 20.0 }).or(steep.then_some(Why::Steep)) };
            let first = map.ground_height(x) + depth;
            Plan { work, at: Vec2::new(x, first), size: Vec2::new(half * 2.0, SPADE * work.strokes() as f32), dir, done: ((depth / SPADE + 0.05).max(0.0) as u8).min(work.strokes() - 1), no }
        }
        Work::Wire => {
            let half = map::WIRE.x * 0.5;
            let (l, r) = (map.ground_height(x - half), map.ground_height(x + half));
            let laid = map.wires.iter().any(|(a, b)| b.x > x - half + 8.0 && a.x < x + half - 8.0);
            let no = if laid { Some(Why::Done) } else { in_the_way(world, &Room { x0: x - half, x1: x + half, digs: false, flag: map::FOB_REACH }).or(((l - r).abs() > 26.0).then_some(Why::Steep)) };
            Plan { work, at: Vec2::new(x, l.min(r)), size: map::WIRE, dir, done: 0, no }
        }
    };
    let site = world.sites.iter().find(|q| belongs(q, &p, s.team));
    if let Some(q) = site {
        p.done = p.done.max(q.done).min(work.strokes() - 1);
    }
    if p.no.is_none() {
        let off = p.at - s.pos;
        if off.y.abs() > 150.0 || off.x.abs() > REACH + 90.0 {
            p.no = Some(Why::TooFar);
        } else if site.is_none() && s.secondary.ammo < work.cost() {
            p.no = Some(Why::NoSupplies);
        }
    }
    p
}

fn belongs(q: &Site, p: &Plan, team: Team) -> bool {
    q.work == p.work && q.team == team && q.at.distance(p.at) < 24.0
}

fn bags(world: &World, s: &Soldier, x: f32) -> Plan {
    let map = &world.map;
    let dir = if s.team == world.attackers { 1.0 } else { -1.0 };
    let half = BAG_WIDTH * 0.5;
    let rows = |c: &(Vec2, Vec2)| ((c.1.y - c.0.y - SUNK) / BAG_ROW).round().max(0.0) as u8;
    // On top of what lies there already.
    let old = map.covers.iter().filter(|c| map::bags(c.0) && (c.1.x - c.0.x - BAG_WIDTH).abs() < 1.0 && ((c.0.x + c.1.x) * 0.5 - x).abs() < 34.0).min_by(|a, b| ((a.0.x + a.1.x) * 0.5 - x).abs().total_cmp(&((b.0.x + b.1.x) * 0.5 - x).abs()));
    if let Some(c) = old {
        let n = rows(c);
        let at = Vec2::new((c.0.x + c.1.x) * 0.5, c.0.y + SUNK);
        let on_it = world.soldiers.iter().any(|o| o.alive && o.id != s.id && (o.pos.x - at.x).abs() < half + 9.0 && o.pos.y > at.y - 10.0 && o.pos.y < c.1.y + 20.0);
        let no = if n >= BAG_ROWS * 2 { Some(Why::Done) } else { on_it.then_some(Why::InTheWay) };
        return Plan { work: Work::Bags, at, size: Vec2::new(BAG_WIDTH, BAG_ROW * if n >= BAG_ROWS { BAG_ROWS as f32 * 2.0 } else { BAG_ROWS as f32 }), dir, done: n % BAG_ROWS, no };
    }
    // Never on the engineer's own feet.
    let side = if (x - s.pos.x).abs() > 1.0 { (x - s.pos.x).signum() } else { s.facing };
    let x = ((if (x - s.pos.x).abs() < half + 12.0 { s.pos.x + side * (half + 12.0) } else { x }) / 10.0).round() * 10.0;
    let (l, r) = (map.ground_height(x - half), map.ground_height(x + half));
    let at = Vec2::new(x, l.min(r));
    let taken = map.covers.iter().any(|(a, b)| b.x > x - half + 1.0 && a.x < x + half - 1.0);
    let stands = world.soldiers.iter().any(|o| o.alive && o.id != s.id && (o.pos.x - x).abs() < half + 9.0 && (o.pos.y - at.y).abs() < 40.0);
    let no = in_the_way(world, &Room { x0: x - half, x1: x + half, digs: false, flag: map::FOB_REACH }).or((taken || stands).then_some(Why::InTheWay)).or(((l - r).abs() > 26.0).then_some(Why::Steep));
    Plan { work: Work::Bags, at, size: Vec2::new(BAG_WIDTH, BAG_ROW * BAG_ROWS as f32), dir, done: 0, no }
}

pub fn step(world: &mut World) {
    for q in &mut world.sites {
        q.left -= DT;
    }
    world.sites.retain(|q| q.left > 0.0);
    for i in 0..world.soldiers.len() {
        refill(world, i);
        let s = &world.soldiers[i];
        let free = s.alive && s.held().kind == WeaponKind::Tools && s.holding.is_none() && s.grounded && !s.hands_busy();
        if free && s.input.fire && s.secondary.cooldown <= 1e-4 {
            work(world, i);
        }
    }
}

fn refill(world: &mut World, i: usize) {
    let s = &world.soldiers[i];
    if !s.alive || s.secondary.kind != WeaponKind::Tools || s.secondary.ammo >= s.secondary.kind.stats().mag {
        return;
    }
    let every = (REFILL[crate::rules::can_buy(world, s) as usize] / DT) as u64;
    if (world.tick + s.id as u64 * 13).is_multiple_of(every) {
        world.soldiers[i].secondary.ammo += 1;
    }
}

/// One stroke of the soldier `i`.
fn work(world: &mut World, i: usize) {
    let s = &world.soldiers[i];
    let (id, team) = (s.id, s.team);
    let p = plan(world, s, s.input.work, s.input.aim);
    if p.no.is_some() {
        return;
    }
    let done = p.done + 1 >= p.work.strokes();
    let at = world.sites.iter().position(|q| belongs(q, &p, team));
    let s = &mut world.soldiers[i];
    if at.is_none() {
        s.secondary.ammo -= p.work.cost();
    }
    s.secondary.cooldown = STROKE;
    // The next piece takes a new press.
    s.fire_locked = done;
    if done && p.work != Work::Trench {
        s.score += 1;
    }
    let site = Site { work: p.work, team, at: p.at, size: p.size, dir: p.dir, done: p.done + 1, left: SITE_SECONDS };
    match at {
        Some(k) if done => {
            world.sites.remove(k);
        }
        Some(k) => world.sites[k] = site,
        None if !done => world.sites.push(site),
        None => {}
    }
    world.events.push(Event::Stroke { id, pos: p.at, work: p.work, done });
    match p.work {
        Work::Bags | Work::Trench => world.map.hit(&[code(&p, p.done, p.dir > 0.0)]),
        Work::Wire if done => world.map.hit(&[code(&p, 0, true)]),
        Work::Wire => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Input, PlayerId, WeaponState};

    fn engineer(x: f32) -> (World, PlayerId) {
        let mut w = World::new(1);
        w.map = Map::flat(w.map.width, 300.0);
        w.map.fobs = [Vec2::new(12000.0, 300.0); map::FOBS];
        w.water = vec![0.0; w.map.ground.len()];
        w.freeze_left = 0.0;
        w.emplacements = crate::emplacements::build(&w.map);
        let id = w.add_player("A", false);
        let s = w.soldier_mut(id).unwrap();
        (s.alive, s.new_joiner, s.grounded, s.health, s.pos) = (true, false, true, 150.0, Vec2::new(x, 300.0));
        s.secondary = WeaponState::new(WeaponKind::Tools);
        s.using_secondary = true;
        (w, id)
    }

    /// Holds fire until the piece stands, then lets go.
    fn build(w: &mut World, id: PlayerId, work: Work, aim: Vec2) {
        for _ in 0..600 {
            w.set_input(id, Input { fire: true, work, aim, ..Input::default() });
            w.step();
            if w.events.iter().any(|e| matches!(e, Event::Stroke { done: true, .. })) {
                w.set_input(id, Input { aim, ..Input::default() });
                w.step();
                w.soldier_mut(id).unwrap().secondary.ammo = 12;
                return;
            }
        }
        panic!("{work:?} was never finished: {:?}", plan(w, w.soldier(id).unwrap(), work, aim));
    }

    #[test]
    fn everything_built_reaches_a_client_that_replays_the_hits() {
        let (mut w, id) = engineer(3000.0);
        let before = w.map.clone();
        build(&mut w, id, Work::Bags, Vec2::new(3080.0, 300.0));
        build(&mut w, id, Work::Bags, Vec2::new(3080.0, 300.0));
        assert!((w.map.covers[0].1.y - 360.0).abs() < 1.0, "the second piece goes on top");
        build(&mut w, id, Work::Trench, Vec2::new(2900.0, 300.0));
        assert!((w.map.ground_height(2880.0) - 272.0).abs() < 1.0, "a hole to stand and shoot in");
        w.soldier_mut(id).unwrap().pos = Vec2::new(5000.0, 300.0);
        build(&mut w, id, Work::Wire, Vec2::new(5090.0, 300.0));

        let mut client = before;
        for h in w.map.hits.clone() {
            client.hit(&[h]);
        }
        assert_eq!((&client.ground, &client.covers, &client.wires), (&w.map.ground, &w.map.covers, &w.map.wires));
    }
}
