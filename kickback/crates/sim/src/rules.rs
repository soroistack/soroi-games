use crate::modes::{self, Mode};
use crate::place::Place;
use crate::{Bounds, DT, Event, Map, Mods, PlayerId, Team, Vec2, WeaponKind, WeaponState, World};

/// Bots fill the game up to this many soldiers, eight a side: two squads. Each human who joins takes a bot's place.
const MIN_SOLDIERS: usize = 16;
const HEAL_PER_SECOND: f32 = 6.0;
const HEAL_REACH: f32 = 45.0;
const SUPPLY_HEAL_PER_SECOND: f32 = 20.0;
pub(crate) const BOT_NAMES: [&str; 16] = ["Miller", "Carter", "Hayes", "Brooks", "Parker", "Reed", "Cole", "Turner", "Bennett", "Foster", "Walsh", "Grant", "Doyle", "Harper", "Ellis", "Shaw"];
/// The line holds with rifles.
const BOT_RIFLES: [WeaponKind; 4] = [WeaponKind::Rifle, WeaponKind::Ak, WeaponKind::Aug, WeaponKind::Dmr];

pub const MAX_PER_TEAM: usize = 16;
pub const FREEZE_SECONDS: f32 = 7.0;
pub const ROUND_SECONDS: f32 = 480.0;
/// An even round goes on this long for the next trench. Then more kills win.
pub const OVERTIME_SECONDS: f32 = 90.0;
/// The break after a round: who won and why, then the vote, then what was picked, then the name of the next battlefield.
pub const RESULT_SECONDS: f32 = 12.5;
pub const VOTE_SECONDS: f32 = 25.0;
pub const PICKED_SECONDS: f32 = 3.0;
pub const NEXT_SECONDS: f32 = 2.5;
pub const BREAK_SECONDS: f32 = RESULT_SECONDS + VOTE_SECONDS + PICKED_SECONDS + NEXT_SECONDS;
/// The result ends with the best three. They stand there from when this many seconds of the break are left.
pub const PODIUM_FROM: f32 = BREAK_SECONDS - RESULT_SECONDS + 4.2;
pub const ROUNDS_TO_WIN: u32 = 2;
/// Teams swap sides after this many rounds.
pub const HALF_ROUNDS: u32 = 1;
pub const RESPAWN_SECONDS: f32 = 7.0;
pub use crate::map::{FOB_REACH, FOBS};
/// Seconds one soldier needs to take a neutral trench, or to make an enemy one neutral.
/// Each extra soldier over the enemy count goes faster, up to `MAX_CAPTURERS`.
const CAPTURE_SECONDS: f32 = 5.5;
const MAX_CAPTURERS: i32 = 3;
/// A trench that the attackers left goes back to its holder this much slower than one soldier takes it.
const WIN_BACK: f32 = 0.5;
pub const KILL_SCORE: u32 = 1;
/// Each soldier in the area when the trench turns gets this many points.
pub const CAPTURE_SCORE: u32 = 3;
/// Flag patterns a round winner picks from. Pattern 0 is the side's own sign.
pub const FLAG_STYLES: u8 = 8;
/// Colours the pattern can take on the team's cloth.
pub const FLAG_COLORS: u8 = 6;

/// A team's flag: a premade pattern in one of a few colours, always on the team's own cloth.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Banner {
    pub style: u8,
    pub color: u8,
}
pub const REVIVE_SECONDS: f32 = 4.0;
/// A medic is this much faster.
const NURSE_PACE: f32 = 1.6;
pub const REVIVE_REACH: f32 = 45.0;
/// How far from the hands the body trails.
const DRAG_ARM: f32 = 22.0;
const REVIVE_HEALTH: f32 = crate::MAX_HEALTH * 0.5;
/// A revived soldier takes back its own gun if it lies this close to the body.
const OWN_GUN_REACH: f32 = 150.0;

/// Match rules that run before anything moves: bots, sectors, round ends and spawns.
pub fn update(world: &mut World) {
    if world.scripted() {
        revive(world);
        drag(world);
        return;
    }
    fill_bots(world);
    if world.round_over_in > 0.0 {
        world.round_over_in -= DT;
        if world.round_over_in <= 0.0 {
            new_round(world)
        } else if world.round_over_in <= PODIUM_FROM && !world.tally.gathered {
            crate::tally::gather(world);
        }
        return;
    }
    if world.freeze_left > 0.0 {
        world.freeze_left = (world.freeze_left - DT).max(0.0);
    } else {
        if world.play.mode == Mode::Fobs {
            world.round_left = (world.round_left - DT).max(0.0);
            world.play.spent += DT;
            let open = [Team::Red, Team::Blue].map(|t| next(world, t));
            capture(world, &open);
            hold(world);
        } else {
            modes::step(world);
        }
        revive(world);
        drag(world);
    }
    heal(world);
    resupply(world);
    if world.play.mode == Mode::Fobs {
        end_round_if_decided(world);
    }
    respawn(world);
}

/// The future server asks this before it adds a human.
pub fn can_join(world: &World) -> bool {
    world.soldiers.iter().filter(|s| !s.is_bot).count() < MAX_PER_TEAM * 2
}

fn team_size(world: &World, team: Team) -> usize {
    world.soldiers.iter().filter(|s| s.team == team).count()
}

fn fill_bots(world: &mut World) {
    let humans = world.soldiers.iter().filter(|s| !s.is_bot).count();
    let wanted = MIN_SOLDIERS.saturating_sub(humans);
    let mut bots = world.soldiers.len() - humans;
    while bots > wanted {
        let bigger = if team_size(world, Team::Red) >= team_size(world, Team::Blue) { Team::Red } else { Team::Blue };
        let id = world
            .soldiers
            .iter()
            .filter(|s| s.is_bot)
            .max_by_key(|s| s.team == bigger)
            .map(|s| s.id)
            .unwrap();
        world.remove_player(id);
        bots -= 1;
    }
    while bots < wanted {
        let name = BOT_NAMES
            .iter()
            .find(|n| !world.soldiers.iter().any(|s| s.name == **n))
            .copied()
            .unwrap_or("Bot");
        world.add_player(name, true);
        bots += 1;
    }
    loop {
        let (red, blue) = (team_size(world, Team::Red), team_size(world, Team::Blue));
        if red.abs_diff(blue) <= 1 {
            break;
        }
        let bigger = if red > blue { Team::Red } else { Team::Blue };
        // Moves a bot first, else the newest human. The moved soldier respawns on the new side next tick.
        let moved = world
            .soldiers
            .iter_mut()
            .filter(|s| s.team == bigger)
            .max_by_key(|s| (s.is_bot, s.id))
            .unwrap();
        moved.team = bigger.other();
        moved.alive = false;
        moved.new_joiner = true;
    }
}

/// +1 for Red, -1 for Blue: the end of `World::territory` each team pushes toward.
pub(crate) fn sign(team: Team) -> f32 {
    match team {
        Team::Red => 1.0,
        Team::Blue => -1.0,
    }
}

/// The trench line this point lies in.
pub fn fob_at(map: &Map, pos: Vec2) -> Option<usize> {
    map.fobs.iter().position(|f| (f.x - pos.x).abs() < FOB_REACH)
}

/// The team that holds the trench, if one does.
pub fn owner(world: &World, k: usize) -> Option<Team> {
    [Team::Red, Team::Blue].into_iter().find(|&t| world.territory[k] == sign(t))
}

/// The trench at this place in the team's row. It counts from the team's own end of the map.
pub fn line(world: &World, team: Team, n: usize) -> usize {
    if team == world.attackers { n } else { FOBS - 1 - n }
}

/// How many trenches the team holds in a row from its own end.
pub fn lines(world: &World, team: Team) -> usize {
    (0..FOBS).take_while(|&n| world.taken[line(world, team, n)] == Some(team)).count()
}

/// The trench the team holds nearest to the enemy.
pub fn front(world: &World, team: Team) -> Option<usize> {
    lines(world, team).checked_sub(1).map(|n| line(world, team, n))
}

/// The only trench the team can take now. The last one when it holds them all.
pub fn next(world: &World, team: Team) -> usize {
    line(world, team, lines(world, team).min(FOBS - 1))
}

/// The first trenches from the left belong to the attackers, the others to their enemy.
pub(crate) fn give_lines(world: &mut World, left: usize) {
    let team = |k: usize| if k < left { world.attackers } else { world.attackers.other() };
    world.taken = std::array::from_fn(|k| Some(team(k)));
    world.territory = std::array::from_fn(|k| sign(team(k)));
}

/// Clients know the owners from the state of each trench.
pub(crate) fn settle_owners(world: &mut World) {
    for k in 0..FOBS {
        match owner(world, k) {
            Some(team) => world.taken[k] = Some(team),
            None if world.taken[k].is_some_and(|t| world.territory[k] * sign(t) <= 0.0) => world.taken[k] = None,
            None => {}
        }
    }
}

fn enemy_at(world: &World, k: usize, team: Team) -> bool {
    world.soldiers.iter().any(|s| s.alive && s.team != team && fob_at(&world.map, s.pos) == Some(k))
}

fn at_home(world: &World, s: &crate::Soldier) -> bool {
    let (min, max) = world.map.bases[base_side(world, s.team).index()];
    s.pos.x > min.x - 100.0 && s.pos.x < max.x + 100.0
}

/// In a trench of the own team with no enemy in it. Soldiers rearm there.
pub fn in_own_trench(world: &World, s: &crate::Soldier) -> bool {
    fob_at(&world.map, s.pos).is_some_and(|k| owner(world, k) == Some(s.team) && !enemy_at(world, k, s.team))
}

/// Behind the front: in the own base or in a held trench other than the front one. Soldiers heal and change their gear
/// there. Before a round starts and between two attacks the front trench will do.
pub fn can_buy(world: &World, s: &crate::Soldier) -> bool {
    if let Some(h) = &world.horde {
        return s.alive && h.phase == crate::horde::Phase::Build;
    }
    let k = fob_at(&world.map, s.pos);
    let behind = k != front(world, s.team) || k == modes::rally(world, s.team) || !modes::runs(world);
    s.alive && (at_home(world, s) || (behind && in_own_trench(world, s)))
}

/// Trenches and the base fill up the spare ammo of everyone who stands in them, and heal him behind the front.
fn resupply(world: &mut World) {
    let supplied: Vec<[bool; 2]> = world.soldiers.iter().map(|s| [can_buy(world, s), s.alive && in_own_trench(world, s)]).collect();
    for (s, [heals, rearms]) in world.soldiers.iter_mut().zip(supplied) {
        if heals {
            s.health = (s.health + SUPPLY_HEAL_PER_SECOND * DT).min(crate::MAX_HEALTH);
            (s.bleed, s.limp) = (0.0, 0.0);
        }
        if heals || rearms {
            for w in [&mut s.weapon, &mut s.secondary] {
                w.spare = w.kind.full_spare();
            }
        }
    }
}

/// The attackers' home is the left side, the Red base.
fn base_side(world: &World, team: Team) -> Team {
    if team == world.attackers { Team::Red } else { Team::Blue }
}

/// The side with more soldiers in a trench moves it toward their team. Even numbers hold it still, and a trench that
/// the attackers left goes back to its holder. Only the `open` ones can change.
pub(crate) fn capture(world: &mut World, open: &[usize]) {
    let mut men = [[0i32; 2]; FOBS];
    for s in world.soldiers.iter().filter(|s| s.alive) {
        if let Some(k) = fob_at(&world.map, s.pos) {
            men[k][s.team.index()] += 1;
        }
    }
    for (k, [red, blue]) in men.into_iter().enumerate().filter(|(k, _)| open.contains(k)) {
        if red + blue == 0
            && let Some(holder) = world.taken[k]
        {
            let back = sign(holder) * DT / CAPTURE_SECONDS * WIN_BACK;
            world.territory[k] = (world.territory[k] + back).clamp(-1.0, 1.0);
        }
        let lead = red - blue;
        if lead == 0 {
            continue;
        }
        let team = if lead > 0 { Team::Red } else { Team::Blue };
        let before = world.territory[k];
        let push = lead.clamp(-MAX_CAPTURERS, MAX_CAPTURERS) as f32 * DT / CAPTURE_SECONDS;
        world.territory[k] = (before + push).clamp(-1.0, 1.0);
        if world.taken[k].is_some_and(|t| world.territory[k] * sign(t) <= 0.0) {
            world.taken[k] = None;
        }
        // An owner who only wins back the last bit has not taken it again.
        if world.territory[k] == sign(team) && world.taken[k] != Some(team) {
            world.taken[k] = Some(team);
            for s in world.soldiers.iter_mut().filter(|s| s.alive && s.team == team && fob_at(&world.map, s.pos) == Some(k)) {
                s.score += CAPTURE_SCORE;
            }
            world.events.push(Event::Captured { fob: k as u8, team });
        }
    }
}

/// The ground under a point.
pub(crate) fn resting_point(map: &Map, pos: Vec2) -> Vec2 {
    map.floor_ray(pos + Vec2::Y * 4.0, pos - Vec2::Y * 4000.0).map_or(pos, |h| h.point)
}

/// The nearest dead teammate `s` can revive.
pub fn patient_of(world: &World, s: &crate::Soldier) -> Option<PlayerId> {
    world
        .soldiers
        .iter()
        .filter(|d| !d.alive && !d.new_joiner && d.team == s.team && d.pos.distance(s.pos) < REVIVE_REACH)
        .min_by(|a, b| a.pos.distance(s.pos).total_cmp(&b.pos.distance(s.pos)))
        .map(|d| d.id)
}

/// Who is reviving whom now: (reviver, patient). Clients can tell it from a snapshot too.
pub fn revivals(world: &World) -> Vec<(PlayerId, PlayerId)> {
    world
        .soldiers
        .iter()
        .filter(|s| s.alive && s.grounded)
        .filter_map(|s| patient_of(world, s).filter(|&p| world.soldier(p).is_some_and(|d| d.revive > 0.0)).map(|p| (s.id, p)))
        .collect()
}

/// Holding E on the move pulls the body along, so a wounded mate can be helped up behind cover.
fn drag(world: &mut World) {
    let pulls: Vec<(Vec2, PlayerId)> = world
        .soldiers
        .iter()
        .filter(|s| crate::movement::drags(&world.soldiers, s))
        .filter_map(|s| patient_of(world, s).map(|p| (s.pos, p)))
        .collect();
    for (at, id) in pulls {
        let body = world.soldiers.iter().position(|d| d.id == id).unwrap();
        let from = world.soldiers[body].pos;
        let x = at.x + (from.x - at.x).clamp(-DRAG_ARM, DRAG_ARM);
        if x != from.x {
            world.soldiers[body].pos = resting_point(&world.map, Vec2::new(x, from.y.max(at.y) + 14.0));
        }
    }
}

/// A teammate holding E next to a body for `REVIVE_SECONDS` brings it back with half health.
fn revive(world: &mut World) {
    let helping: Vec<(PlayerId, PlayerId)> = world
        .soldiers
        .iter()
        .filter(|s| s.alive && s.grounded && s.input.use_key && s.input.move_x == 0)
        .filter_map(|s| patient_of(world, s).map(|p| (s.id, p)))
        .collect();
    let nurses: Vec<PlayerId> = world.soldiers.iter().filter(|s| s.role == crate::roles::Role::Medic).map(|s| s.id).collect();
    for i in 0..world.soldiers.len() {
        let d = &mut world.soldiers[i];
        if d.alive {
            continue;
        }
        if !helping.iter().any(|&(_, p)| p == d.id) {
            d.revive = 0.0;
            continue;
        }
        let nurse = helping.iter().any(|h| h.1 == d.id && nurses.contains(&h.0));
        d.revive += DT / REVIVE_SECONDS * if nurse { NURSE_PACE } else { 1.0 };
        if d.revive < 1.0 {
            continue;
        }
        d.alive = true;
        d.health = REVIVE_HEALTH;
        (d.revive, d.waited) = (0.0, 0.0);
        d.vel = Vec2::ZERO;
        (d.bleed, d.limp) = (0.0, 0.0);
        d.flashed = 0.0;
        d.on_stairs = false;
        let (id, pos) = (d.id, d.pos);
        if !d.has_primary()
            && let Some(j) = (0..world.drops.len())
                .filter(|&j| !world.drops[j].weapon.kind.is_secondary() && world.drops[j].pos.distance(pos) < OWN_GUN_REACH)
                .min_by(|&a, &b| world.drops[a].pos.distance(pos).total_cmp(&world.drops[b].pos.distance(pos)))
        {
            let d = &mut world.soldiers[i];
            d.weapon = world.drops.remove(j).weapon;
            d.using_secondary = false;
        }
        world.events.push(Event::Spawned { id, pos });
        for &(by, _) in helping.iter().filter(|h| h.1 == id) {
            crate::tally::revived(world, by);
        }
    }
}

fn heal(world: &mut World) {
    let spots = &world.map.heal_spots;
    for s in world.soldiers.iter_mut().filter(|s| s.alive) {
        if spots.iter().any(|&p| s.pos.distance(p) < HEAL_REACH) {
            s.health = (s.health + HEAL_PER_SECOND * DT).min(crate::MAX_HEALTH);
        }
    }
}

/// Seconds in which the team held more trenches than the enemy. They decide a round that ends even.
fn hold(world: &mut World) {
    let lead = [Team::Red, Team::Blue].map(|t| lines(world, t));
    if lead[0] != lead[1] {
        world.round_points[(lead[1] > lead[0]) as usize] += DT;
    }
}

/// Who takes the last trench of the enemy wins at once. When the time is up the team with more trenches wins, then the
/// one that held more for longer. An exact tie plays on for the next trench, and after `OVERTIME_SECONDS` more kills win.
fn end_round_if_decided(world: &mut World) {
    world.play.overtime = world.play.spent > ROUND_SECONDS + OVERTIME_SECONDS;
    let late = world.play.overtime;
    let kills = |t: Team| world.tally.men.iter().filter(|m| late && world.soldier(m.0).is_some_and(|s| s.team == t)).map(|m| m.1.kills).sum::<u32>();
    let [red, blue] = [Team::Red, Team::Blue].map(|t| (lines(world, t), world.round_points[t.index()], kills(t)));
    if red.0.max(blue.0) < FOBS && (world.round_left > 0.0 || red == blue) {
        return;
    }
    finish(world, if red > blue { Team::Red } else { Team::Blue });
}

/// Ends the round and opens the vote for the next one.
pub(crate) fn finish(world: &mut World, winner: Team) {
    world.score[winner.index()] += 1;
    // The scene after the round reads the winner from them.
    let [red, blue] = world.round_points;
    world.round_points[winner.index()] = red.max(blue) + 1.0;
    world.round_over_in = BREAK_SECONDS;
    // The winners' best human picks their flag. With no human on the team the old one stays.
    world.maker = world.soldiers.iter().filter(|s| s.team == winner && !s.is_bot).min_by_key(|s| std::cmp::Reverse(s.score)).map(|s| s.id);
    modes::vote::open(world);
    world.events.push(Event::RoundOver { winner });
}

/// What everybody sees between two rounds. The clock of the server tells it, so somebody who joins late is in step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Break {
    Result,
    Vote,
    /// The vote is closed and the choice stands out.
    Picked,
    Next,
}

/// The part of the break now, and how many seconds are left of it.
pub fn break_now(world: &World) -> Option<(Break, f32)> {
    let left = world.round_over_in;
    match () {
        _ if left <= 0.0 => None,
        _ if left <= NEXT_SECONDS => Some((Break::Next, left)),
        _ if left <= NEXT_SECONDS + PICKED_SECONDS => Some((Break::Picked, left - NEXT_SECONDS)),
        _ if left <= BREAK_SECONDS - RESULT_SECONDS => Some((Break::Vote, left - NEXT_SECONDS - PICKED_SECONDS)),
        _ => Some((Break::Result, left - (BREAK_SECONDS - RESULT_SECONDS))),
    }
}

/// True while `id` picks the team flag: before the round starts.
pub fn making(world: &World, id: PlayerId) -> bool {
    world.maker == Some(id) && world.freeze_left > 0.0
}

/// Sets the maker's team flag. False when `id` may not pick it now.
pub fn edit_banner(world: &mut World, id: PlayerId, banner: Banner) -> bool {
    let Some(team) = world.soldier(id).map(|s| s.team).filter(|_| making(world, id)) else { return false };
    world.banners[team.index()] = Banner { style: banner.style % FLAG_STYLES, color: banner.color % FLAG_COLORS };
    true
}

/// The name of the team's side.
pub fn team_name(world: &World, team: Team) -> &'static str {
    if team == world.attackers { "RED TEAM" } else { "BLUE TEAM" }
}

/// A team has won the match. True from the last round end until the next match starts.
pub fn match_decided(world: &World) -> bool {
    world.score.iter().any(|&s| s >= ROUNDS_TO_WIN)
}

/// The rounds of the first half are played. True from the half's last round end until the round after the switch ends.
pub fn half_time(world: &World) -> bool {
    world.score[0] + world.score[1] == HALF_ROUNDS
}

/// A fresh map. Survivors keep their weapons, the dead start with a pistol.
fn new_round(world: &mut World) {
    let match_over = match_decided(world);
    let half = half_time(world);
    if match_over {
        world.score = [0, 0];
        world.attackers = Team::Red;
        for s in &mut world.soldiers {
            s.kills = 0;
            s.deaths = 0;
            s.score = 0;
        }
    } else if half {
        world.attackers = world.attackers.other();
    }
    if match_over || half {
        for s in &mut world.soldiers {
            s.alive = false;
        }
    }
    if let Some(ballot) = world.ballot.take() {
        let next = ballot.choices[ballot.leader()];
        modes::start(world, next.mode, next.seed);
        return;
    }
    // Never the same battlefield twice in a row.
    let last = Place::of(world.map.seed);
    let seed = std::iter::repeat_with(|| world.rng.u64(..)).find(|&s| Place::of(s) != last).unwrap();
    modes::start(world, Mode::Fobs, seed);
}

/// Puts everyone at the start of a round on this ground.
pub(crate) fn fresh_ground(world: &mut World, map: Map) {
    world.map = map;
    world.emplacements = crate::emplacements::build(&world.map);
    for s in &mut world.soldiers {
        (s.mount, s.climb) = (None, None);
    }
    world.tally = Default::default();
    world.roles = Default::default();
    world.fronts = Default::default();
    world.water = crate::water::initial_depth(&world.map);
    world.bounds = Bounds { left: 0.0, right: world.map.width, target_left: 0.0, target_right: world.map.width };
    world.bullets.clear();
    world.drops.clear();
    world.grenades.clear();
    world.smokes.clear();
    // What the bots knew belongs to the old ground.
    world.bot_brains.clear();
    world.sites.clear();
    world.pending.clear();
    world.freeze_left = FREEZE_SECONDS;
    world.round_left = ROUND_SECONDS;
    world.round_over_in = 0.0;
    world.territory = [0.0; FOBS];
    world.taken = [None; FOBS];
    world.round_points = [0.0; 2];
    modes::line_up(world);
    for i in 0..world.soldiers.len() {
        let s = &mut world.soldiers[i];
        if s.alive {
            s.weapon = WeaponState::fitted(s.weapon.kind, &s.fits);
            s.secondary = WeaponState::fitted(s.secondary.kind, &s.fits);
        } else {
            s.strip();
        }
        spawn(world, i);
    }
}

/// New players spawn at once. The dead come back behind the front after `RESPAWN_SECONDS`: bots by themselves, players on a click.
fn respawn(world: &mut World) {
    for i in 0..world.soldiers.len() {
        let s = &mut world.soldiers[i];
        if s.alive {
            continue;
        }
        s.respawn_in = (s.respawn_in - DT).max(0.0);
        let clicked = s.input.fire && !s.prev_input.fire;
        if s.new_joiner || (s.respawn_in <= 0.0 && (s.is_bot || clicked)) {
            s.fire_locked = clicked;
            s.strip();
            spawn(world, i);
        }
    }
}

fn spawn(world: &mut World, i: usize) {
    world.soldiers[i].new_joiner = false;
    let team = world.soldiers[i].team;
    let side = base_side(world, team);
    let pos = match modes::spawn_place(world, team) {
        Some(pos) => pos,
        None => world.map.spawn_point(side, &mut world.rng),
    };
    // One bot of each team is its engineer.
    let digs = world.soldiers.iter().filter(|s| s.is_bot && s.team == team).map(|s| s.id).min() == Some(world.soldiers[i].id);
    let role = crate::roles::cast(world, i);
    let s = &mut world.soldiers[i];
    s.pos = pos;
    s.vel = Vec2::ZERO;
    s.health = crate::MAX_HEALTH;
    s.alive = true;
    (s.bleed, s.limp) = (0.0, 0.0);
    (s.revive, s.waited) = (0.0, 0.0);
    s.recoil = 0.0;
    s.on_stairs = false;
    if s.is_bot {
        bot_buys(s, &mut world.rng);
        crate::roles::arm(s, role);
        if digs {
            s.secondary = WeaponState::new(WeaponKind::Tools);
        } else if s.secondary.kind == WeaponKind::Tools {
            s.secondary = WeaponState::new(WeaponKind::Pistol);
        }
    } else {
        let kit = s.kit;
        if kit.primary != WeaponKind::Pistol && !s.has_primary() {
            s.weapon = WeaponState::fitted(kit.primary, &s.fits);
        }
        if kit.secondary != s.secondary.kind {
            s.secondary = WeaponState::fitted(kit.secondary, &s.fits);
        }
    }
    // Everyone gets one grenade of each kind. They are not bought.
    for n in &mut s.grenades {
        *n = (*n).max(1);
    }
    s.using_secondary = !s.has_primary();
    world.events.push(Event::Spawned { id: s.id, pos: s.pos });
}

/// Bots pick a primary and its parts at random.
fn bot_buys(s: &mut crate::Soldier, rng: &mut fastrand::Rng) {
    if !s.has_primary() {
        let kind = BOT_RIFLES[rng.usize(..BOT_RIFLES.len())];
        // Parts change nothing in the luck of the round.
        let mut own = fastrand::Rng::with_seed(s.id as u64 * 31 + s.deaths as u64);
        s.fits[kind as usize] = Mods::EVERY.iter().filter(|&&m| kind.takes(m)).fold(Mods::NONE, |all, &m| if own.f32() < 0.35 { all.toggle(m) } else { all });
        s.weapon = WeaponState::fitted(kind, &s.fits);
        s.using_secondary = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bots(world: &World) -> usize {
        world.soldiers.iter().filter(|s| s.is_bot).count()
    }

    #[test]
    fn bots_fill_eight_a_side_and_each_human_takes_a_bots_place() {
        let mut world = World::new(1);
        world.add_player("Morgan", false);
        update(&mut world);
        assert_eq!(bots(&world), 15);
        assert_eq!((team_size(&world, Team::Red), team_size(&world, Team::Blue)), (8, 8));
        for n in 0..3 {
            world.add_player(&format!("h{n}"), false);
            update(&mut world);
        }
        assert_eq!(bots(&world), 12);
        assert_eq!((team_size(&world, Team::Red), team_size(&world, Team::Blue)), (8, 8));
        for n in 3..16 {
            world.add_player(&format!("h{n}"), false);
            update(&mut world);
        }
        assert_eq!(bots(&world), 0);
        assert_eq!(world.soldiers.len(), 17);
    }

    /// A 1 v 1 after the freeze: A is Red on the left, D is Blue on the right.
    #[test]
    fn picked_gear_comes_back_after_death_and_can_be_changed_while_dead() {
        let (mut world, a, _) = duel();
        put_at_fob(&mut world, a, 0);
        assert_eq!(crate::shop::buy_weapon(&mut world, a, WeaponKind::Ak), Ok(()));
        let i = world.soldiers.iter().position(|s| s.id == a).unwrap();
        crate::combat::kill(&mut world, i, None, None, None, None, Vec2::ZERO);
        spawn(&mut world, i);
        assert_eq!(world.soldiers[i].weapon.kind, WeaponKind::Ak, "the dropped gun comes back");
        crate::combat::kill(&mut world, i, None, None, None, None, Vec2::ZERO);
        assert_eq!(crate::shop::buy_weapon(&mut world, a, WeaponKind::Sniper), Ok(()));
        spawn(&mut world, i);
        assert_eq!(world.soldiers[i].weapon.kind, WeaponKind::Sniper);
    }

    fn duel() -> (World, crate::PlayerId, crate::PlayerId) {
        let mut world = World::new(3);
        let a = world.add_player("A", false);
        let d = world.add_player("D", false);
        world.round_over_in = DT;
        update(&mut world);
        world.freeze_left = 0.0;
        // The bots stay out of it.
        let homes = world.map.bases.map(|b| b.0.x + 100.0);
        for s in &mut world.soldiers {
            s.grounded = true;
            if s.is_bot {
                s.pos.x = homes[s.team.index()];
            }
        }
        (world, a, d)
    }

    fn hold_e(world: &mut World, id: crate::PlayerId, seconds: f32) {
        for _ in 0..(seconds / DT).ceil() as u32 + 1 {
            world.soldier_mut(id).unwrap().input.use_key = true;
            update(world);
        }
    }

    fn put_at_fob(world: &mut World, id: crate::PlayerId, k: usize) {
        world.soldier_mut(id).unwrap().pos.x = world.map.fobs[k].x;
    }

    #[test]
    fn only_the_trench_at_the_front_falls_and_the_last_one_wins_the_round() {
        let (mut world, a, d) = duel();
        world.soldier_mut(d).unwrap().pos.x = world.map.bases[1].0.x;
        assert_eq!((next(&world, Team::Red), next(&world, Team::Blue)), (2, 1));
        put_at_fob(&mut world, a, 3);
        update(&mut world);
        assert_eq!(world.territory, [1.0, 1.0, -1.0, -1.0], "the trench behind the front is out of reach");
        put_at_fob(&mut world, a, 2);
        for _ in 0..(CAPTURE_SECONDS * 2.0 / DT) as u32 + 4 {
            update(&mut world);
        }
        assert_eq!((lines(&world, Team::Red), front(&world, Team::Blue)), (3, Some(3)));
        assert_eq!(world.soldier(a).unwrap().score, CAPTURE_SCORE);
        assert_eq!((modes::rally(&world, Team::Red), modes::rally(&world, Team::Blue)), (Some(1), None), "they come back behind the front");
        assert_eq!(world.score, [0, 0], "a lost trench is not a lost round");
        put_at_fob(&mut world, a, 3);
        for _ in 0..(CAPTURE_SECONDS * 2.0 / DT) as u32 + 4 {
            update(&mut world);
        }
        assert_eq!(world.score, [1, 0]);
    }

    #[test]
    fn even_numbers_hold_a_trench_still_and_a_left_one_goes_back() {
        let (mut world, a, d) = duel();
        put_at_fob(&mut world, a, 2);
        put_at_fob(&mut world, d, 2);
        world.territory[2] = -0.5;
        update(&mut world);
        assert_eq!(world.territory[2], -0.5);
        put_at_fob(&mut world, a, 1);
        put_at_fob(&mut world, d, 3);
        update(&mut world);
        assert!(world.territory[2] < -0.5);
    }

    #[test]
    fn an_even_round_waits_for_the_next_trench_and_then_more_kills_win() {
        let (mut world, a, _) = duel();
        world.tally.of(a).kills = 1;
        world.round_left = 0.0;
        world.play.spent = ROUND_SECONDS;
        update(&mut world);
        assert_eq!(world.score, [0, 0]);
        world.play.spent = ROUND_SECONDS + OVERTIME_SECONDS;
        update(&mut world);
        assert_eq!(world.score, [1, 0]);
    }

    #[test]
    fn when_time_is_up_more_trenches_win_then_the_longer_hold_and_a_tie_plays_on() {
        let (mut world, a, d) = duel();
        world.round_left = DT;
        update(&mut world);
        assert_eq!(world.score, [0, 0], "even plays on");
        world.round_points = [10.0, 40.0];
        update(&mut world);
        assert_eq!(world.score, [0, 1]);
        let flag = Banner { style: 3, color: 9 };
        (world.round_over_in, world.freeze_left) = (0.0, FREEZE_SECONDS);
        assert!(!edit_banner(&mut world, a, flag), "the losers do not pick");
        assert!(edit_banner(&mut world, d, flag));
        let team = world.soldier(d).unwrap().team;
        assert_eq!(world.banners[team.index()], Banner { style: 3, color: 9 % FLAG_COLORS });
        world.freeze_left = 0.0;
        assert!(!edit_banner(&mut world, d, flag), "not once the next round is on");
    }

    #[test]
    fn the_dead_respawn_on_a_click_in_the_trench_behind_the_front_without_their_primary() {
        let (mut world, a, d) = duel();
        world.soldier_mut(a).unwrap().weapon = WeaponState::new(WeaponKind::Rifle);
        let i = world.soldiers.iter().position(|s| s.id == a).unwrap();
        crate::combat::kill(&mut world, i, Some(d), None, None, None, Vec2::ZERO);
        world.soldier_mut(a).unwrap().input.fire = true;
        for _ in 0..(RESPAWN_SECONDS / DT) as u32 - 1 {
            update(&mut world);
        }
        assert!(!world.soldier(a).unwrap().alive, "not before the delay");
        world.soldier_mut(a).unwrap().input.fire = false;
        for _ in 0..30 {
            update(&mut world);
        }
        assert!(!world.soldier(a).unwrap().alive, "only on a click");
        world.soldier_mut(a).unwrap().input = crate::Input { fire: true, select: 1, ..Default::default() };
        update(&mut world);
        let s = world.soldier(a).unwrap();
        assert!(s.alive && !s.has_primary());
        assert_eq!(fob_at(&world.map, s.pos), Some(0));
        let ammo = s.secondary.ammo;
        let fire = crate::Input { fire: true, ..Default::default() };
        for _ in 0..30 {
            world.set_input(a, fire);
            world.step();
        }
        assert_eq!(world.soldier(a).unwrap().secondary.ammo, ammo, "the respawn click does not shoot");
        world.set_input(a, crate::Input::default());
        world.step();
        world.set_input(a, fire);
        world.step();
        assert!(world.soldier(a).unwrap().secondary.ammo < ammo, "the next click does");
    }

    #[test]
    fn the_trench_behind_the_front_heals_the_front_one_only_rearms_and_an_enemy_stops_both() {
        let (mut world, a, d) = duel();
        let mut visit = |k: usize, foe: usize| {
            put_at_fob(&mut world, d, foe);
            put_at_fob(&mut world, a, k);
            let s = world.soldier_mut(a).unwrap();
            (s.health, s.secondary.spare) = (50.0, 0);
            update(&mut world);
            let s = world.soldier(a).unwrap();
            (s.health > 50.0, s.secondary.spare == WeaponKind::Pistol.full_spare())
        };
        assert_eq!(visit(0, 3), (true, true));
        assert_eq!(visit(1, 3), (false, true));
        assert_eq!(visit(1, 1), (false, false));
    }

    #[test]
    fn at_the_half_teams_swap_sides() {
        let (mut world, a, d) = duel();
        let middle = world.map.width / 2.0;
        assert!(world.soldier(a).unwrap().pos.x < middle && world.soldier(d).unwrap().pos.x > middle);
        world.score = [HALF_ROUNDS - 1, 0];
        give_lines(&mut world, FOBS);
        update(&mut world);
        assert!(half_time(&world));
        assert_eq!(world.round_over_in, BREAK_SECONDS);
        world.ballot = None;
        for _ in 0..(BREAK_SECONDS / DT) as u32 + 2 {
            update(&mut world);
        }
        assert_eq!(world.attackers, Team::Blue);
        assert!(world.soldier(a).unwrap().pos.x > middle, "Red starts on the right now");
        assert!(world.soldier(d).unwrap().pos.x < middle);
    }

    #[test]
    fn holding_e_at_a_fallen_teammate_revives_them_with_their_gun() {
        let (mut world, a, _) = duel();
        let mate = world.add_player("M", false);
        world.soldier_mut(mate).unwrap().team = world.soldier(a).unwrap().team;
        let at = world.soldier(a).unwrap().pos;
        let m = world.soldier_mut(mate).unwrap();
        (m.alive, m.new_joiner, m.pos, m.grounded) = (true, false, at + Vec2::new(20.0, 0.0), true);
        world.soldier_mut(a).unwrap().weapon = WeaponState::new(WeaponKind::Ak);
        let i = world.soldiers.iter().position(|s| s.id == a).unwrap();
        crate::combat::kill(&mut world, i, None, None, None, None, Vec2::ZERO);
        for _ in 0..30 {
            crate::drops::step(&mut world);
        }
        hold_e(&mut world, mate, REVIVE_SECONDS);
        let s = world.soldier(a).unwrap();
        assert!(s.alive);
        assert!((s.health - REVIVE_HEALTH).abs() < 1.0, "the base heals a little in the same tick");
        assert_eq!(s.weapon.kind, WeaponKind::Ak);
    }
}
