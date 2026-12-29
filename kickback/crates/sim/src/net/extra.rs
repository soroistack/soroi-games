//! The part of a snapshot that came with the trades of the soldiers and the thanks at the end of a round.

use super::*;
use crate::roles::Role;
use crate::tally::{Deeds, Tally};

/// Ticks between two tallies. Even, as snapshots go out on even ticks.
const TALLY_EVERY: u64 = 6;

#[derive(Clone, Debug, Default)]
pub struct Extra {
    /// The bots with a trade, and how far each is with what it is about to do.
    pub roles: Vec<(PlayerId, Role, f32)>,
    /// What everyone did. Only between two rounds, now and then.
    pub tally: Option<Tally>,
}

impl Extra {
    pub(super) fn of(world: &World) -> Extra {
        Extra {
            roles: world.soldiers.iter().filter(|s| s.role != Role::Rifleman).map(|s| (s.id, s.role, s.cue)).collect(),
            tally: (world.round_over_in > 0.0 && world.tick % TALLY_EVERY == 0).then(|| world.tally.clone()),
        }
    }

    pub(super) fn apply(&self, world: &mut World) {
        for s in &mut world.soldiers {
            (s.role, s.cue) = self.roles.iter().find(|q| q.0 == s.id).map_or((Role::Rifleman, 0.0), |q| (q.1, q.2));
        }
        if let Some(t) = &self.tally {
            world.tally = t.clone();
        } else if world.round_over_in <= 0.0 {
            world.tally = Tally::default();
        }
    }

    pub(super) fn write(&self, w: &mut Writer) {
        let n = w.len(self.roles.len(), MAX_SOLDIERS);
        for (id, role, cue) in &self.roles[..n] {
            w.var(*id);
            w.u8(*role as u8);
            w.share(*cue);
        }
        w.u8(self.tally.is_some() as u8);
        if let Some(t) = &self.tally {
            write_tally(w, t);
        }
    }

    pub(super) fn read(r: &mut Reader) -> Res<Extra> {
        let n = r.len(MAX_SOLDIERS)?;
        let mut roles = Vec::with_capacity(n);
        for _ in 0..n {
            roles.push((r.var()?, *Role::ALL.get(r.u8()? as usize).ok_or(DecodeError)?, r.share()?));
        }
        let tally = if r.u8()? != 0 { Some(read_tally(r)?) } else { None };
        Ok(Extra { roles, tally })
    }
}

fn write_tally(w: &mut Writer, t: &Tally) {
    let n = w.len(t.men.len(), MAX_SOLDIERS);
    for (id, d) in &t.men[..n] {
        w.var(*id);
        for v in [d.kills, d.heads, d.streak, d.farthest as u32, d.captures, d.revives, d.healed as u32] {
            w.var(v);
        }
    }
    w.u8(t.won_at.is_some() as u8);
    if let Some(p) = t.won_at {
        w.pos(p);
    }
    w.u8(t.gathered as u8);
    let n = w.len(t.best.len(), MAX_SOLDIERS);
    for id in &t.best[..n] {
        w.var(*id);
    }
}

fn read_tally(r: &mut Reader) -> Res<Tally> {
    let n = r.len(MAX_SOLDIERS)?;
    let mut men = Vec::with_capacity(n);
    for _ in 0..n {
        let id = r.var()?;
        let mut d = Deeds::default();
        (d.kills, d.heads, d.streak) = (r.var()?, r.var()?, r.var()?);
        d.farthest = r.var()? as f32;
        (d.captures, d.revives) = (r.var()?, r.var()?);
        d.healed = r.var()? as f32;
        men.push((id, d));
    }
    let won_at = if r.u8()? != 0 { Some(r.pos()?) } else { None };
    let gathered = r.u8()? != 0;
    let mut best = Vec::new();
    for _ in 0..r.len(MAX_SOLDIERS)? {
        best.push(r.var()?);
    }
    let mut t = Tally { men, won_at, best, ..Tally::default() };
    t.gathered = gathered;
    Ok(t)
}
