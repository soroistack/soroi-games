//! Our bots: mates on the ground first, then what the farm needs most, else the guns and the walls. They take the work that no
//! player does, and say what they need.

use super::{
    jobs::Station,
    *,
};
use crate::calls::{self, CallKind};
use crate::squads::{Job, OrderKind};

/// One piece of work. It stays with a bot until the farm does not need it any more.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Duty {
    Hammer(usize),
    /// A can from the drums into the engine.
    Fuel,
    Crew(Station),
    /// Belts to a mounted gun, and to a sentry gun.
    Feed(usize),
    FeedSentry(usize),
    Fix(usize),
    Medic(PlayerId),
    /// A sentry gun from the bench to the wall.
    Sentry,
}

#[derive(Default)]
pub(super) struct Plan {
    duties: HashMap<PlayerId, Duty>,
    /// Who each of them shoots at, and how far off the aim is.
    aims: HashMap<PlayerId, (u16, f32)>,
    spots: HashMap<PlayerId, Spot>,
    /// The share of the guards for the left side.
    left: f32,
    quiet: f32,
}

/// Where a bot without other work stands: at a gun, or behind the sandbags of a side as the first, second...
#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    Gun(usize),
    Wall(f32, usize),
}

fn set(world: &mut World, id: PlayerId, job: Job) {
    world.bot_brains.entry(id).or_default().set_job(job);
}

pub(super) fn steer(world: &mut World, h: &mut Horde) {
    let mut bots: Vec<(PlayerId, f32)> = world.soldiers.iter().filter(|s| s.alive && s.is_bot && s.team == Team::Red).map(|s| (s.id, s.pos.x)).collect();
    if bots.is_empty() || h.over() {
        return;
    }
    bots.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut plan = std::mem::take(&mut world.host.bots);
    let helps = helps(world, h, &bots);
    share_out(world, h, &mut plan, &bots, &helps);
    let mut guards = Vec::new();
    for &(id, _) in &bots {
        if let Some(&(_, body, at)) = helps.iter().find(|b| b.0 == id) {
            if hands_free(world, h, id) {
                set(world, id, Job { to: at, run: true, help: Some((body, at)), ..Default::default() });
            }
        } else if let Some(&duty) = plan.duties.get(&id) {
            work(world, h, id, duty);
        } else if hands_free(world, h, id) {
            guards.push(id);
        }
    }
    guard(world, h, &mut plan, &guards);
    shoot(world, h, &mut plan, &bots);
    speak(world, h, &mut plan);
    world.host.bots = plan;
}

/// The nearest bot goes to each of ours on the ground: helper, body and place.
fn helps(world: &World, h: &Horde, bots: &[(PlayerId, f32)]) -> Vec<(PlayerId, PlayerId, Vec2)> {
    let mut out: Vec<(PlayerId, PlayerId, Vec2)> = Vec::new();
    for d in world.soldiers.iter().filter(|s| !s.alive && !s.new_joiner && s.team == Team::Red) {
        // Not into the middle of a crowd.
        if h.dead.iter().filter(|z| z.pos.distance(d.pos) < 130.0).count() > 5 {
            continue;
        }
        let free = bots.iter().filter(|b| !out.iter().any(|x| x.0 == b.0));
        if let Some(b) = free.min_by(|a, b| (a.1 - d.pos.x).abs().total_cmp(&(b.1 - d.pos.x).abs())) {
            out.push((b.0, d.id, d.pos));
        }
    }
    out
}

/// Presses E, and lets go of it in the next tick.
fn press(world: &mut World, id: PlayerId) {
    let held = world.host.last.get(&id).is_some_and(|i| i.use_key);
    if let Some(s) = world.soldier_mut(id) {
        // Nobody can do anything with the hands on a ladder.
        if s.on_ladder || s.on_stairs {
            s.input = Input { crouch: true, ..Input::default() };
            return;
        }
        s.input = Input { aim: s.pos + Vec2::new(s.facing * 60.0, 20.0), use_key: !held, ..Input::default() };
    }
}

/// Leaves a station, a gun or a load that is not wanted any more. True when the hands are free.
fn hands_free(world: &mut World, h: &mut Horde, id: PlayerId) -> bool {
    let load = h.farmers.iter_mut().find(|f| f.id == id).map(|f| &mut f.load);
    if let Some(load) = load
        && let Some(k @ (Load::Belts | Load::Fuel)) = *load
    {
        // Back to where it came from.
        *load = None;
        h.jobs.stock[k as usize] += 1;
    }
    if h.jobs.of(id).is_some() || h.farmer(id).is_some_and(|f| f.load.is_some()) {
        press(world, id);
        return false;
    }
    true
}

fn carried(world: &World, h: &Horde, load: Load) -> bool {
    h.farmers.iter().any(|f| f.load == Some(load) && world.soldier(f.id).is_some_and(|s| s.is_bot))
}

/// What the farm needs, the most needed first. Work that a player does already is not on it.
fn needs(world: &World, h: &Horde) -> Vec<Duty> {
    let mut out = Vec::new();
    let (fight, j) = (h.phase == Phase::Fight, &h.jobs);
    let player = |k: Station| world.soldier(j.crew(k).who).is_some_and(|s| !s.is_bot);
    let belts = j.stock[Load::Belts as usize] > 0 || carried(world, h, Load::Belts);
    if !player(Station::Power) {
        if (j.fuel < 0.25 && j.stock[Load::Fuel as usize] > 0) || carried(world, h, Load::Fuel) {
            out.push(Duty::Fuel);
        } else if !j.on && j.fuel > 0.02 || j.strain > 0.75 {
            out.push(Duty::Crew(Station::Power));
        }
    }
    if !fight && h.since > 6.0 {
        out.extend(chores(h).into_iter().map(Duty::Hammer));
        if (h.scrap > 110 && j.sentries.len() < 2 && !player(Station::Bench)) || carried(world, h, Load::Sentry) {
            out.push(Duty::Sentry);
        }
    }
    let mated = |g: usize| world.soldiers.iter().any(|s| s.mount.as_ref().is_some_and(|m| m.at as usize == g));
    let asks = |kind: CallKind, id: PlayerId| world.calls.live.iter().any(|c| c.kind == kind && c.from == id);
    let asked = |g: usize| world.soldiers.iter().any(|s| s.mount.as_ref().is_some_and(|m| m.at as usize == g) && asks(CallKind::Ammo, s.id));
    if belts && !player(Station::Store) {
        let low = |g: &usize| {
            let belt = jobs::belt(world.emplacements[*g].kind);
            let few = if asked(*g) { belt * 2 } else if fight { belt / 2 } else { belt + belt / 2 };
            world.emplacements[*g].x > 0.0 && h.guns[*g] < few && (mated(*g) || !fight)
        };
        out.extend((0..h.guns.len()).filter(low).map(Duty::Feed));
        // Guns with a man at them come first.
        out.extend((0..j.sentries.len()).filter(|&k| j.sentries[k].ammo < 80 && j.stock[Load::Belts as usize] + carried(world, h, Load::Belts) as u8 > 2).map(Duty::FeedSentry));
    }
    out.extend((0..j.sentries.len()).filter(|&k| j.sentries[k].jam).map(Duty::Fix));
    if !player(Station::Medic) {
        let hurt = |f: &&Farmer| world.soldier(f.id).is_some_and(|s| s.alive && (f.bites > 0 || asks(CallKind::Medic, f.id) && s.health < h.most_health(f.id) * 0.8));
        out.extend(h.farmers.iter().filter(hurt).max_by_key(|f| f.bites).map(|f| Duty::Medic(f.id)));
    }
    if h.wave > 1 && !j.called && j.stock[Load::Belts as usize] < 3 && !player(Station::Radio) {
        out.push(Duty::Crew(Station::Radio));
    }
    out
}

/// Gives the open work to the nearest bots. In a fight at most half of them leave the walls.
fn share_out(world: &World, h: &Horde, plan: &mut Plan, bots: &[(PlayerId, f32)], helps: &[(PlayerId, PlayerId, Vec2)]) {
    if !world.tick.is_multiple_of(12) {
        return;
    }
    let needs = needs(world, h);
    let free = |id: PlayerId| !helps.iter().any(|x| x.0 == id);
    plan.duties.retain(|id, d| needs.contains(d) && free(*id) && bots.iter().any(|b| b.0 == *id));
    let most = if h.phase == Phase::Fight { bots.len().div_ceil(2) } else { bots.len() };
    for duty in needs {
        if plan.duties.len() >= most {
            return;
        }
        if plan.duties.values().any(|d| *d == duty) {
            continue;
        }
        let x = match duty {
            Duty::Hammer(k) => SITES[k].x,
            Duty::Fix(k) => h.jobs.sentries[k].at.x,
            _ => map::RADIO,
        };
        let open = bots.iter().filter(|b| free(b.0) && !plan.duties.contains_key(&b.0));
        let Some(b) = open.min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())) else { return };
        plan.duties.insert(b.0, duty);
    }
}

/// Where to walk now to get to `to`: there, or to the stairs or the ladder to the next floor. On those the keys are set here.
fn way(world: &mut World, id: PlayerId, to: Vec2) -> Vec2 {
    let Some(i) = world.soldiers.iter().position(|s| s.id == id && s.mount.is_none()) else { return to };
    let (ways, s) = (&world.host.ways, &mut world.soldiers[i]);
    let (goal, off) = (ways.floor_of(to), to - s.pos);
    let aim = s.pos + Vec2::new(off.x.signum() * 60.0, 24.0);
    if s.on_ladder || s.on_stairs {
        let on = |l: &&dead::Link| {
            let (a, b) = (l.foot.x.min(l.top.x) - 16.0, l.foot.x.max(l.top.x) + 16.0);
            l.steep() == s.on_ladder && (a..b).contains(&s.pos.x) && (l.foot.y - 20.0..l.top.y + 20.0).contains(&s.pos.y)
        };
        let Some(l) = ways.links.iter().find(on) else { return to };
        let up = goal == l.high || l.high == 1 && goal == 2;
        s.input = if up && !l.steep() && goal == l.high && l.top.y - s.pos.y < 8.0 {
            // At the end of the stairs, off to the side they lead to.
            Input { aim, move_x: (l.top.x - l.foot.x).signum() as i8, ..Input::default() }
        } else {
            Input { aim, jump: up, crouch: !up, ..Input::default() }
        };
        return to;
    }
    let from = ways.floor_of(s.pos);
    let Some(l) = ways.link(from, goal, s.pos.x).filter(|_| from != goal).map(|l| ways.links[l]) else { return to };
    let up = l.low == from;
    let end = if up { l.foot } else { l.top };
    let gap = end.x - s.pos.x;
    if !s.grounded || gap.abs() > 34.0 {
        return end;
    }
    let step = if gap.abs() > 5.0 { gap.signum() as i8 } else { 0 };
    s.input = match (up, l.steep()) {
        (true, _) => Input { aim, move_x: step, jump: step == 0 && !s.prev_input.jump, ..Input::default() },
        // Backwards over the edge.
        (false, true) => Input { aim, move_x: (l.foot.x - l.top.x).signum() as i8, crouch: !s.prev_input.crouch, ..Input::default() },
        (false, false) => Input { aim, move_x: step, crouch: step == 0 && !s.prev_input.crouch, ..Input::default() },
    };
    end
}

/// Runs there. True once it stands in reach.
fn reach(world: &mut World, id: PlayerId, to: Vec2) -> bool {
    let next = way(world, id, to);
    set(world, id, Job { to: next, run: true, ..Default::default() });
    world.soldier(id).is_some_and(|s| s.grounded && s.mount.is_none() && (s.pos.x - to.x).abs() < 22.0 && (s.pos.y - to.y).abs() < 30.0)
}

fn work(world: &mut World, h: &mut Horde, id: PlayerId, duty: Duty) {
    if world.soldier(id).is_some_and(|s| s.mount.is_some()) {
        press(world, id);
        return;
    }
    let (load, at) = (h.farmer(id).and_then(|f| f.load), h.jobs.of(id));
    let foot = |world: &World, x: f32| map::ground(&world.map, x);
    // The station that makes the load, what to pick there, the load, and where it goes.
    let (station, pick, wanted, goal) = match duty {
        Duty::Hammer(k) => {
            if hands_free(world, h, id) {
                let to = foot(world, SITES[k].x);
                if reach(world, id, to) {
                    let s = world.soldier_mut(id).unwrap();
                    s.input = Input { aim: s.pos + Vec2::new(s.facing * 60.0, 6.0), crouch: true, use_key: true, ..Input::default() };
                }
            }
            return;
        }
        Duty::Fix(k) => {
            let Some(q) = h.jobs.sentries.get(k).copied() else { return };
            if hands_free(world, h, id) && reach(world, id, q.at) && q.lit() {
                press(world, id);
            }
            return;
        }
        Duty::Fuel => {
            if at == Some(Station::Power) {
                hand(world, h, id, Station::Power, 0);
            } else {
                let x = if load == Some(Load::Fuel) { Station::Power.x() } else { map::FUEL };
                if load.is_some_and(|l| l != Load::Fuel) || at.is_some() {
                    press(world, id);
                    return;
                }
                let to = foot(world, x);
                if reach(world, id, to) {
                    press(world, id);
                }
            }
            return;
        }
        Duty::Crew(k) => {
            if at == Some(k) {
                hand(world, h, id, k, (k == Station::Radio) as u8);
            } else if hands_free(world, h, id) {
                let to = foot(world, k.x());
                if reach(world, id, to) {
                    press(world, id);
                }
            }
            return;
        }
        Duty::Feed(g) => (Station::Store, 0, Load::Belts, world.emplacements[g].pos(&world.map)),
        Duty::FeedSentry(k) => {
            let Some(q) = h.jobs.sentries.get(k) else { return };
            (Station::Store, 0, Load::Belts, q.at)
        }
        Duty::Medic(who) => {
            let to = world.soldier(who).map_or(Vec2::ZERO, |s| s.pos);
            (Station::Medic, 0, Load::Medkit, to)
        }
        Duty::Sentry => {
            let west = h.jobs.sentries.iter().any(|q| q.at.x < map::RADIO);
            (Station::Bench, 1, Load::Sentry, foot(world, if west { 5690.0 } else { 3445.0 }))
        }
    };
    if load == Some(wanted) {
        if reach(world, id, goal) {
            if duty == Duty::Sentry
                && let Some(s) = world.soldier_mut(id)
            {
                s.facing = if goal.x < map::RADIO { -1.0 } else { 1.0 };
            }
            press(world, id);
        }
    } else if at == Some(station) {
        hand(world, h, id, station, pick);
    } else if hands_free(world, h, id) {
        let to = foot(world, station.x());
        if reach(world, id, to) {
            press(world, id);
        }
    }
}

fn hand(world: &mut World, h: &mut Horde, id: PlayerId, k: Station, want: u8) {
    let was = world.host.last.get(&id).copied().unwrap_or_default();
    let input = jobs::bot(h, k, id, want, &was);
    if let Some(s) = world.soldier_mut(id) {
        s.input = Input { aim: s.pos + Vec2::new(60.0, 24.0), ..input };
    }
}

/// Those without other work stand where most of the dead come: at the high guns and behind the sandbags. Who has a place keeps it.
fn guard(world: &mut World, h: &Horde, plan: &mut Plan, guards: &[PlayerId]) {
    let on = |side: f32| h.dead.iter().filter(|z| (z.pos.x - map::RADIO) * side > 0.0).count() as f32;
    if world.tick.is_multiple_of(240) || h.phase == Phase::Build {
        let (left, right) = (on(-1.0), on(1.0));
        plan.left = match h.wave {
            1 => 1.0,
            2 => 0.0,
            _ if left + right > 0.0 => (left / (left + right)).clamp(0.35, 0.65),
            _ => 0.5,
        };
    }
    let order = world.squads.iter().find(|q| q.team == Team::Red && world.soldier(q.leader).is_some_and(|s| !s.is_bot && s.alive)).and_then(|q| q.order.map(|o| (o, q.leader)));
    if let Some((o, leader)) = order {
        let at = if o.kind == OrderKind::Follow { world.soldier(leader).map_or(map::RADIO, |s| s.pos.x) } else { o.at.x };
        for (n, &id) in guards.iter().enumerate() {
            let to = map::ground(&world.map, at + (n as f32 - 1.0) * 52.0 + 26.0);
            stand(world, id, to, (to.x - map::RADIO).signum(), None);
        }
        return;
    }
    let taken: Vec<usize> = world.soldiers.iter().filter(|s| !guards.contains(&s.id)).filter_map(|s| s.mount.as_ref().map(|m| m.at as usize)).collect();
    let open = |g: usize| !taken.contains(&g) && world.emplacements[g].x > 0.0 && h.guns[g] > 0;
    let on_left = (guards.len() as f32 * plan.left).round() as usize;
    let mut wanted: Vec<Spot> = Vec::new();
    for (side, many, guns) in [(-1.0, on_left, [2, 4, 0]), (1.0, guards.len() - on_left, [5, 6, 1])] {
        let mut guns = guns.into_iter().filter(|g| open(*g));
        let mut walls = 0;
        for k in 0..many {
            // Every second one stays on the ground, so nobody walks up to the guns unseen.
            let gun = if k % 2 == 0 { guns.next() } else { None };
            wanted.push(gun.map_or_else(|| { walls += 1; Spot::Wall(side, walls - 1) }, Spot::Gun));
        }
    }
    plan.spots.retain(|id, spot| guards.contains(id) && wanted.contains(spot));
    let place = |world: &World, spot: Spot| match spot {
        Spot::Gun(g) => (world.emplacements[g].pos(&world.map), if matches!(g, 0 | 2 | 4) { -1.0 } else { 1.0 }),
        Spot::Wall(side, k) => (map::ground(&world.map, SITES[if side < 0.0 { 1 } else { 2 }].x - side * (34.0 + 48.0 * k as f32)), side),
    };
    for spot in wanted {
        if plan.spots.values().any(|s| *s == spot) {
            continue;
        }
        let to = place(world, spot).0;
        let far = |id: &&PlayerId| world.soldier(**id).map_or(9e9, |s| s.pos.distance(to));
        let Some(&id) = guards.iter().filter(|id| !plan.spots.contains_key(id)).min_by(|a, b| far(a).total_cmp(&far(b))) else { break };
        plan.spots.insert(id, spot);
    }
    for &id in guards {
        let Some(&spot) = plan.spots.get(&id) else { continue };
        let (to, side) = place(world, spot);
        stand(world, id, to, side, if let Spot::Gun(g) = spot { Some(g as u8) } else { None });
    }
}

/// Goes to a place, takes the gun there and looks out to its side.
fn stand(world: &mut World, id: PlayerId, to: Vec2, side: f32, man: Option<u8>) {
    let (x, mount) = world.soldier(id).map_or((0.0, None), |s| (s.pos.x, s.mount.as_ref().map(|m| m.at)));
    // Out of a gun when it is not wanted there any more.
    if mount.is_some() && mount != man {
        press(world, id);
        return;
    }
    let watch = Some(Vec2::new(to.x + side * 700.0, to.y + 30.0));
    let next = way(world, id, to);
    let man = man.filter(|_| next == to);
    set(world, id, Job { to: next, run: (x - to.x).abs() > 160.0, wary: false, low: false, watch, man, ..Default::default() });
}

/// Bots do not see the dead as soldiers, so their aim is set here.
fn shoot(world: &mut World, h: &Horde, plan: &mut Plan, bots: &[(PlayerId, f32)]) {
    for &(id, _) in bots {
        let busy = h.jobs.of(id).is_some() || h.farmer(id).is_some_and(|f| f.load.is_some());
        let Some(s) = world.soldier(id).filter(|s| !busy && s.climb.is_none() && !s.on_ladder && s.stagger == 0.0 && !s.input.use_key) else { continue };
        let (eye, pos, mounted) = (s.shoulder(), s.pos, s.mount.as_ref().map(|m| m.at as usize));
        let stats = s.held().kind.stats();
        // Without its floodlight a side is dark, and they shoot only at what is near.
        let lamp = map::LAMPS[(pos.x > map::RADIO) as usize];
        let dark = h.wave > 2 && !(h.jobs.on && h.builds[lamp].level > 0);
        let far = (stats.range * 1.1).clamp(320.0, 1500.0) * if dark { 0.5 } else { 1.0 };
        if (world.tick + id as u64 * 3).is_multiple_of(9) {
            let fits = |z: &&Zombie| {
                let off = z.chest() - eye;
                let mut angle = off.to_angle();
                let straight = angle;
                let mut facing = off.x.signum();
                if let Some(g) = mounted {
                    map::field(g, &mut facing, &mut angle);
                }
                off.length() < far && (angle - straight).abs() < 0.04
            };
            let mut near: Vec<&Zombie> = h.dead.iter().filter(fits).collect();
            near.sort_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos)));
            let seen = near.into_iter().take(6).find(|z| world.map.line_of_sight(eye, z.chest())).map(|z| z.id);
            match seen {
                Some(z) => {
                    let off = (world.rng.f32() - 0.5) * 2.0;
                    let aim = plan.aims.entry(id).or_insert((z, off));
                    aim.0 = z;
                    aim.1 = aim.1 * 0.7 + off * 0.3;
                }
                None => {
                    plan.aims.remove(&id);
                }
            }
        }
        let aim = plan.aims.get(&id).and_then(|&(z, off)| Some((h.dead.iter().find(|q| q.id == z)?, off)));
        let Some((z, off)) = aim else {
            world.soldier_mut(id).unwrap().input.fire = false;
            continue;
        };
        let gap = z.pos.distance(pos);
        // The head when it is near enough, a little off, and more so far away.
        // Only every third shot goes for the head: that is the player's work.
        let high = if (z.id as u64 + world.tick / 40).is_multiple_of(3) { 38.0 } else { 25.0 };
        let head = z.pos + if z.low() { Vec2::new(z.facing * 13.0, 9.0) } else { Vec2::Y * high * z.kind.size() };
        let time = gap / stats.bullet_speed;
        let drop = 0.5 * crate::combat::BULLET_GRAVITY * time * time;
        let aim = head + Vec2::Y * (drop + off * (4.0 + gap * 0.022)) + Vec2::X * z.mind.speed * time;
        let beat = (world.tick + id as u64 * 17) % 60;
        let fire = if stats.automatic { mounted.is_some() || beat < 34 } else { beat % 20 < 2 };
        let toward = (z.pos.x - pos.x).signum();
        let s = world.soldier_mut(id).unwrap();
        s.input.aim = aim;
        if mounted.is_none() && gap < 46.0 {
            let swing = !s.prev_input.melee;
            s.input = Input { aim: z.chest(), melee: swing, ..Input::default() };
        } else {
            s.input.fire = fire && s.held().reload_left <= 0.0;
            s.input.sprint &= !s.input.fire;
            if mounted.is_none() && gap < 130.0 && s.grounded {
                s.input.move_x = -toward as i8;
            }
        }
    }
}

/// The next pieces the bots build, the most needed first, as long as the scrap lasts. Players get the first pick of it.
fn chores(h: &Horde) -> Vec<usize> {
    let late = h.left < BUILD_SECONDS - 16.0;
    let mut scrap = h.scrap;
    let mut out = Vec::new();
    // The bags hold them in front of the guns, so those two come first.
    for k in [0, 1, 2, 5, 6, 11, 12, 9, 10, 3, 4, 7, 8] {
        let Some((what, price)) = super::work(h, k, 0) else { continue };
        if price <= scrap && (what == Work::Repair || late && what == Work::Build || h.left < 16.0) {
            scrap -= price;
            out.push(k);
        }
    }
    out
}

/// A bot at a high gun calls out a crowd, and all of them say what they lack.
fn speak(world: &mut World, h: &mut Horde, plan: &mut Plan) {
    plan.quiet -= DT;
    if plan.quiet > 0.0 || h.phase != Phase::Fight {
        return;
    }
    plan.quiet = 1.0;
    let bot = |s: &&Soldier| s.is_bot && s.alive && s.team == Team::Red;
    let gunners: Vec<(PlayerId, usize, Vec2, Vec2)> = world.soldiers.iter().filter(bot).filter_map(|s| s.mount.as_ref().map(|m| (s.id, m.at as usize, s.pos, s.head_center()))).collect();
    if !world.calls.live.iter().any(|c| c.kind == CallKind::Crowd) {
        let crowd = |x: f32| h.dead.iter().filter(|z| (z.pos.x - x).abs() < 190.0).map(|z| if z.kind == Kind::Brute { 8 } else { 1 }).sum::<u32>();
        for &(id, _, _, eye) in gunners.iter().filter(|g| g.1 > 1) {
            let sees = |z: &&Zombie| (z.pos.x - map::RADIO).abs() > 950.0 && world.map.line_of_sight(eye, z.chest());
            let best = h.dead.iter().step_by(4).filter(sees).map(|z| (crowd(z.pos.x), z.pos + Vec2::X * z.facing * 160.0)).max_by_key(|c| c.0);
            if let Some((_, at)) = best.filter(|c| c.0 >= 6) {
                calls::make(world, id, CallKind::Crowd, at);
                plan.quiet = 5.0;
                return;
            }
        }
    }
    let any = world.soldiers.iter().find(bot).map(|s| s.id);
    let dry = gunners.iter().find(|g| h.guns[g.1] < jobs::belt(world.emplacements[g.1].kind) / 4).map(|g| (g.0, CallKind::Ammo, g.2));
    let engine = any.filter(|_| !h.jobs.on || h.jobs.fuel < 0.1).map(|id| (id, CallKind::Fuel, map::ground(&world.map, Station::Power.x())));
    let bitten = h.farmers.iter().filter(|f| f.bites > 1).find_map(|f| world.soldier(f.id).filter(bot).map(|s| (s.id, CallKind::Medic, s.pos)));
    let broken = (1..SITES.len()).find(|&k| h.builds[k].level > 0 && h.builds[k].hp < 0.3 && matches!(SITES[k].kind, BuildKind::Bags | BuildKind::Boards));
    let wall = any.zip(broken).map(|(id, k)| (id, CallKind::Repair, map::ground(&world.map, SITES[k].x)));
    if let Some((id, kind, at)) = dry.or(engine).or(bitten).or(wall) {
        calls::make(world, id, kind, at);
        plan.quiet = 9.0;
    }
}
