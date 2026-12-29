//! The farm in bytes. Up to 120 of the dead go out in every snapshot, so each one takes ten bytes.

use glam::Vec2;

use super::{
    dead::{self, News, What},
    jobs::{Crew, Pile, Report, Station},
    *,
};

/// Most bytes of one farm.
pub(crate) const MAX: usize = 4096;
const MOST_DEAD: usize = 160;
const MOST_PERKS: usize = 24;
/// Most of each other kind of thing in one list.
const MOST: usize = 24;
const POS: f32 = 4.0;
const PHASES: [Phase; 4] = [Phase::Build, Phase::Fight, Phase::Won, Phase::Lost];

#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.u32(v.to_bits());
    }
    /// 0..1. Never 0 for something that is still there.
    fn share(&mut self, v: f32) {
        self.u8(if v > 0.0 { (v * 255.0).round().clamp(1.0, 255.0) as u8 } else { 0 });
    }
    fn x(&mut self, v: f32) {
        self.u16((v * POS).round().clamp(0.0, 65535.0) as u16);
    }
    /// Heights go below 0 too.
    fn pos(&mut self, p: Vec2) {
        self.x(p.x);
        self.x(p.y + 4000.0);
    }
    fn time(&mut self, v: f32) {
        self.u16((v.max(0.0) * crate::TICK_HZ as f32).round().min(65535.0) as u16);
    }
    fn list<T>(&mut self, all: &[T], most: usize, mut one: impl FnMut(&mut Out, &T)) {
        let n = all.len().min(most);
        self.u8(n as u8);
        for v in &all[..n] {
            one(self, v);
        }
    }
}

struct In<'a>(&'a [u8]);

impl In<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
    fn f32(&mut self) -> Option<f32> {
        self.u32().map(f32::from_bits).filter(|v| v.is_finite())
    }
    fn share(&mut self) -> Option<f32> {
        Some(self.u8()? as f32 / 255.0)
    }
    fn x(&mut self) -> Option<f32> {
        Some(self.u16()? as f32 / POS)
    }
    fn pos(&mut self) -> Option<Vec2> {
        Some(Vec2::new(self.x()?, self.x()? - 4000.0))
    }
    fn time(&mut self) -> Option<f32> {
        Some(self.u16()? as f32 / crate::TICK_HZ as f32)
    }
    fn one<T: Copy>(&mut self, all: &[T]) -> Option<T> {
        all.get(self.u8()? as usize).copied()
    }
    fn list<T>(&mut self, most: usize, mut one: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let n = self.u8()? as usize;
        if n > most {
            return None;
        }
        (0..n).map(|_| one(self)).collect()
    }
}

fn side(v: f32) -> u8 {
    (v < 0.0) as u8
}

fn way(bit: u8) -> f32 {
    if bit != 0 { -1.0 } else { 1.0 }
}

pub(crate) fn pack(h: &Horde) -> Vec<u8> {
    let mut w = Out::default();
    let j = &h.jobs;
    w.u8(h.phase as u8);
    w.u8(h.night.min(255) as u8);
    w.u8(h.wave as u8);
    for t in [h.left, h.seconds, h.since] {
        w.f32(t);
    }
    for n in [h.scrap, h.score, h.kills, h.to_come] {
        w.u32(n);
    }
    w.list(&h.dead, MOST_DEAD, |w, z| {
        w.u16(z.id);
        w.u8(z.kind as u8 | (z.act as u8) << 2 | side(z.facing) << 5 | ((z.burn > 0.0) as u8) << 6);
        w.u8(z.lost);
        w.pos(z.pos);
        w.share(z.hp);
    });
    w.list(&h.builds, SITES.len(), |w, b| {
        w.u8(b.level);
        w.share(b.hp);
        w.share(b.work);
    });
    w.list(&h.farmers, PLAYERS, |w, f| {
        w.u32(f.id);
        w.u8(f.ready as u8 | (f.out as u8) << 1 | (f.wind as u8) << 2 | (f.offer.is_some() as u8) << 3 | f.bites.min(3) << 4);
        for p in f.offer.iter().flatten() {
            w.u8(*p as u8);
        }
        w.list(&f.perks, MOST_PERKS, |w, p| w.u8(*p as u8));
        w.u8(f.load.map_or(0, |l| l as u8 + 1));
        w.u8(f.held);
    });
    for left in h.guns {
        w.u16(left);
    }
    for c in &j.crews {
        w.u32(c.who);
        // To the full bit: the client moves the needle and the wheel on by itself.
        w.f32(c.clock);
        w.f32(c.part);
        w.u8(c.pick);
        w.u8(c.step);
    }
    for n in &j.stock {
        w.u8(*n);
    }
    w.share(j.fuel);
    w.share(j.strain);
    w.u8(j.on as u8 | (j.called as u8) << 1 | (j.news.is_some() as u8) << 2);
    if let Some(n) = j.news {
        w.u8(side(n.side) | (n.worst as u8) << 1);
        w.u8(n.count);
    }
    w.time(j.drop_in);
    w.list(&j.sentries, MOST, |w, q| {
        w.pos(q.at);
        w.u8(side(q.facing) | (q.jam as u8) << 1 | q.level << 2);
        w.u16(q.ammo);
        w.share(q.hp);
        w.f32(q.clock);
        w.f32(q.aim);
    });
    w.list(&j.piles, MOST, |w, p| {
        w.u8(p.load as u8);
        w.pos(p.at);
    });
    w.0
}

pub(crate) fn unpack(bytes: &[u8]) -> Option<Horde> {
    let mut r = In(bytes);
    let phase = r.one(&PHASES)?;
    let (night, wave) = (r.u8()? as u32, r.u8()? as u32);
    let (left, seconds, since) = (r.f32()?, r.f32()?, r.f32()?);
    let (scrap, score, kills, to_come) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
    let dead = r.list(MOST_DEAD, |r| {
        let (id, bits, lost) = (r.u16()?, r.u8()?, r.u8()?);
        let act = *dead::Act::ALL.get((bits >> 2 & 7) as usize)?;
        let (pos, hp) = (r.pos()?, r.share()?);
        let burn = if bits & 64 != 0 { 1.0 } else { 0.0 };
        Some(Zombie { act, lost, hp, burn, ..Zombie::new(id, Kind::ALL[(bits & 3) as usize], pos, way(bits >> 5 & 1)) })
    })?;
    let builds = r.list(SITES.len(), |r| Some(Build { level: r.u8().filter(|l| *l <= TOP_LEVEL)?, hp: r.share()?, work: r.share()? }))?;
    let farmers = r.list(PLAYERS, |r| {
        let (id, bits) = (r.u32()?, r.u8()?);
        let offer = if bits & 8 != 0 { Some([r.one(&Perk::ALL)?, r.one(&Perk::ALL)?, r.one(&Perk::ALL)?]) } else { None };
        let perks = r.list(MOST_PERKS, |r| r.one(&Perk::ALL))?;
        let load = match r.u8()? {
            0 => None,
            k => Some(*Load::ALL.get(k as usize - 1)?),
        };
        Some(Farmer { id, perks, offer, ready: bits & 1 != 0, out: bits & 2 != 0, wind: bits & 4 != 0, load, bites: bits >> 4 & 3, held: r.u8()? })
    })?;
    // Every other place in the code trusts that the two are in step.
    if builds.len() != SITES.len() {
        return None;
    }
    let mut guns = [0; map::POSTS.len()];
    for left in &mut guns {
        *left = r.u16()?;
    }
    let mut crews = [Crew::default(); Station::ALL.len()];
    for c in &mut crews {
        *c = Crew { who: r.u32()?, clock: r.f32()?, part: r.f32()?, pick: r.u8()?, step: r.u8()? };
    }
    let most_pick = [1, 2, 1, 1, 3];
    if crews.iter().zip(most_pick).any(|(c, most)| c.pick >= most) {
        return None;
    }
    let stock: [u8; 2] = r.take()?;
    let (fuel, strain, bits) = (r.share()?, r.share()?, r.u8()?);
    let news = if bits & 4 != 0 {
        let b = r.u8()?;
        Some(Report { side: way(b & 1), worst: Kind::ALL[(b >> 1 & 3) as usize], count: r.u8()? })
    } else {
        None
    };
    let drop_in = r.time()?;
    let sentries = r.list(MOST, |r| {
        let (at, bits) = (r.pos()?, r.u8()?);
        let level = (bits >> 2).clamp(1, jobs::TOP_SENTRY);
        Some(Sentry { level, jam: bits & 2 != 0, ammo: r.u16()?, hp: r.share()?, clock: r.f32()?, aim: r.f32()?, ..Sentry::new(at, way(bits & 1)) })
    })?;
    let piles = r.list(MOST, |r| Some(Pile { load: r.one(&Load::ALL)?, at: r.pos()? }))?;
    let jobs = Jobs { crews, stock, fuel, on: bits & 1 != 0, strain, sentries, piles, news, called: bits & 2 != 0, drop_in };
    Some(Horde { phase, night, wave, left, seconds, since, scrap, score, kills, to_come, dead, builds, farmers, guns, jobs })
}

pub(crate) const NEWS: usize = 11;

pub(crate) fn pack_news(n: News) -> [u8; NEWS] {
    let mut w = Out::default();
    w.u8(n.what as u8);
    w.u32(n.id);
    w.u8(n.kind as u8 | side(n.dir) << 2);
    w.u8(n.lost);
    w.pos(n.pos);
    w.0.try_into().expect("as long as NEWS")
}

pub(crate) fn unpack_news(bytes: [u8; NEWS]) -> Option<News> {
    let mut r = In(&bytes);
    let (what, id, bits, lost) = (r.one(&What::ALL)?, r.u32()?, r.u8()?, r.u8()?);
    Some(News { what, id, kind: Kind::ALL[(bits & 3) as usize], lost, pos: r.pos()?, dir: way(bits >> 2 & 1) })
}
