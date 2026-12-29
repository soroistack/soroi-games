//! Who comes when, and what happens between two waves.

use super::{jobs::Report, *};

/// Walkers, runners, crawlers, brutes. Each wave brings at most one new kind.
const WAVE: [[u32; 4]; WAVES as usize] = [[24, 0, 0, 0], [36, 6, 0, 0], [50, 12, 8, 0], [66, 16, 14, 1], [82, 26, 18, 2], [98, 34, 24, 3], [118, 44, 30, 4], [150, 58, 38, 6]];
/// More or fewer of them for one to eight players. The bots do their part too.
const CROWD: [f32; PLAYERS] = [1.14, 1.12, 0.98, 0.88, 0.82, 0.77, 0.7, 0.65];
/// Most that are on the map at once, by players.
const MOST: [usize; PLAYERS] = [90, 95, 100, 105, 110, 114, 117, 120];

/// They come in crowds, each from one side.
pub(super) struct Crowd {
    side: f32,
    kinds: Vec<Kind>,
}

pub(super) fn next_group(host: &Host) -> Option<Report> {
    let c = host.roster.last()?;
    let worst = c.kinds.iter().copied().max_by_key(|k| *k as u8)?;
    Some(Report { side: c.side, count: c.kinds.len().min(255) as u8, worst })
}

/// The side of the crowds of a wave. The first two waves come from one side only.
fn side_of(wave: u32, k: usize) -> f32 {
    match wave {
        1 => -1.0,
        2 => 1.0,
        _ if (k + wave as usize).is_multiple_of(2) => 1.0,
        _ => -1.0,
    }
}

fn players(world: &World) -> usize {
    world.soldiers.iter().filter(|s| !s.is_bot).count().clamp(1, PLAYERS)
}

fn muster(world: &mut World, wave: u32, night: u32) -> Vec<Crowd> {
    let harder = 1.0 + 0.2 * (night - 1) as f32;
    let size = CROWD[players(world) - 1] * harder;
    let mut all: Vec<Kind> = Kind::ALL.into_iter().flat_map(|k| std::iter::repeat_n(k, (WAVE[wave as usize - 1][k as usize] as f32 * size).ceil() as usize)).collect();
    world.rng.shuffle(&mut all);
    let crowds = (3 + wave as usize / 2).min(all.len());
    let per = all.len().div_ceil(crowds);
    let mut out: Vec<Crowd> = all.chunks(per).enumerate().map(|(k, c)| Crowd { side: side_of(wave, k), kinds: c.to_vec() }).collect();
    out.reverse();
    out
}

pub(super) fn update(world: &mut World) {
    let mut h = world.horde.take().unwrap();
    match h.phase {
        Phase::Build => {
            h.left = (h.left - DT).max(0.0);
            // Bots take a moment to choose, so the player's own cards are what moves first.
            if h.since > 2.0 {
                let bots: Vec<PlayerId> = world.soldiers.iter().filter(|s| s.is_bot).map(|s| s.id).collect();
                for f in h.farmers.iter_mut().filter(|f| bots.contains(&f.id)) {
                    if let Some(o) = f.offer.take() {
                        let perk = o[world.rng.usize(..3)];
                        f.wind |= perk == Perk::SecondWind;
                        f.perks.push(perk);
                        take(world.soldiers.iter_mut().find(|s| s.id == f.id).unwrap(), perk);
                    }
                }
            }
            let humans: Vec<PlayerId> = world.soldiers.iter().filter(|s| !s.is_bot).map(|s| s.id).collect();
            let ready = !humans.is_empty() && h.farmers.iter().filter(|f| humans.contains(&f.id)).all(|f| f.ready);
            if h.left <= 0.0 || ready {
                (h.phase, h.since, h.left) = (Phase::Fight, 0.0, 0.0);
                world.host.roster = muster(world, h.wave, h.night);
                world.host.next_in = 1.0;
            }
        }
        Phase::Fight => {
            come(world, &mut h);
            let ours = world.soldiers.iter().any(|s| s.alive && s.team == Team::Red);
            if h.radio().level == 0 || !ours {
                (h.phase, h.since) = (Phase::Lost, 0.0);
            } else if world.host.roster.is_empty() && world.host.line.is_empty() && h.dead.is_empty() {
                won(world, &mut h);
            }
        }
        Phase::Won | Phase::Lost => {}
    }
    h.to_come = (world.host.roster.iter().map(|c| c.kinds.len()).sum::<usize>() + world.host.line.len()) as u32;
    world.horde = Some(h);
}

fn won(world: &mut World, h: &mut Horde) {
    h.score += 100 * h.wave;
    h.scrap += 40 + 12 * h.wave;
    for f in &mut h.farmers {
        (f.ready, f.out, f.bites) = (false, false, f.bites.saturating_sub(1));
        f.wind = f.perks.contains(&Perk::SecondWind);
    }
    let ids: Vec<PlayerId> = h.farmers.iter().map(|f| f.id).collect();
    for id in ids {
        if !world.soldier(id).is_some_and(|s| s.alive) {
            raise(world, id);
        }
        let more = 3 * h.perk(id, Perk::Grenadier) as u8;
        let s = world.soldier_mut(id).unwrap();
        s.grenades = s.grenades.map(|n| n.max(1));
        s.grenades[0] = (s.grenades[0] + more).min(9);
    }
    (h.since, h.jobs.called, h.jobs.news) = (0.0, false, None);
    if h.wave == WAVES {
        h.score += (h.radio().hp * 500.0) as u32 + 1000;
        h.phase = Phase::Won;
        return;
    }
    for (have, more) in h.jobs.stock.iter_mut().zip([2, 1, 1, 1, 1]) {
        *have = (*have + more).min(20);
    }
    (h.phase, h.left, h.wave) = (Phase::Build, BUILD_SECONDS, h.wave + 1);
    for f in &mut h.farmers {
        f.offer = Some(offer(&mut world.rng, f));
    }
}

/// A crowd walks out of the woods, then there is a breath. The next one does not wait for the last of it.
fn come(world: &mut World, h: &mut Horde) {
    world.host.next_in -= DT;
    let room = h.dead.len() < MOST[players(world) - 1];
    if world.host.next_in > 0.0 || !room {
        return;
    }
    if world.host.line.is_empty() {
        let Some(c) = world.host.roster.pop() else { return };
        world.host.line = c.kinds.into_iter().map(|k| (k, c.side)).collect();
        h.jobs.news = None;
    }
    let Some((kind, side)) = world.host.line.pop() else { return };
    world.host.next_in = if world.host.line.is_empty() { 12.0 - h.wave as f32 * 0.8 } else { 0.05 + world.rng.f32() * 0.13 };
    let x = 980.0 + world.rng.f32() * 170.0;
    let x = if side < 0.0 { x } else { map::WIDTH - x };
    world.host.count = world.host.count.wrapping_add(1);
    let mut z = Zombie::new(world.host.count, kind, map::ground(&world.map, x), -side);
    z.mind.tough = (0.86 + 0.07 * h.wave as f32) * (0.88 + 0.12 * h.night as f32);
    h.dead.push(z);
}
