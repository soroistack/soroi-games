//! The round kind, its state and the vote as bytes. `net` puts them into each snapshot.

use crate::modes::vote::{Ballot, CHOICES, Choice};
use crate::modes::{ALL, Mark, Mode, News, Play};
use crate::rules::FOBS;

/// More voters than a server lets in.
const MAX_VOTES: usize = 64;
/// The longest `pack` there is.
pub(crate) const MAX: usize = 600;

pub(crate) fn pack(play: &Play, ballot: Option<&Ballot>) -> Vec<u8> {
    let mut out = vec![play.mode as u8 | play.leg << 2 | (play.overtime as u8) << 3 | (play.mark.is_some() as u8) << 4 | (ballot.is_some() as u8) << 5];
    let f = |out: &mut Vec<u8>, v: f32| out.extend_from_slice(&v.to_le_bytes());
    if play.mode != Mode::Fobs {
        out.push(play.active);
        for v in [play.spent, play.switch_in, play.took, play.far] {
            f(&mut out, v);
        }
        if let Some(m) = play.mark {
            out.push(m.count);
            f(&mut out, m.took);
            f(&mut out, m.far);
        }
    }
    if let Some(b) = ballot {
        for c in &b.choices {
            out.push(c.mode as u8);
            out.extend_from_slice(&c.seed.to_le_bytes());
        }
        let votes = &b.votes[..b.votes.len().min(MAX_VOTES)];
        out.push(votes.len() as u8);
        for (id, k) in votes {
            out.extend_from_slice(&id.to_le_bytes());
            out.push(*k);
        }
    }
    out
}

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take::<1>()?[0])
    }
    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take()?)).filter(|v| v.is_finite())
    }
}

/// None when the bytes are no round.
pub(crate) fn unpack(bytes: &[u8]) -> Option<(Play, Option<Ballot>)> {
    let mut r = Bytes(bytes);
    let bits = r.u8()?;
    let mut play = Play { mode: *ALL.get(bits as usize & 3)?, leg: bits >> 2 & 1, overtime: bits & 8 != 0, ..Play::default() };
    if play.mode != Mode::Fobs {
        play.active = r.u8()?;
        if play.active as usize >= FOBS {
            return None;
        }
        (play.spent, play.switch_in, play.took, play.far) = (r.f32()?, r.f32()?, r.f32()?, r.f32()?);
        if bits & 16 != 0 {
            play.mark = Some(Mark { count: r.u8()?, took: r.f32()?, far: r.f32()? });
        }
    }
    let mut ballot = None;
    if bits & 32 != 0 {
        let mut choices = [Choice { mode: Mode::Fobs, seed: 0 }; CHOICES];
        for c in &mut choices {
            *c = Choice { mode: *ALL.get(r.u8()? as usize)?, seed: u64::from_le_bytes(r.take()?) };
        }
        let n = r.u8()?;
        let mut votes = Vec::with_capacity(n as usize);
        for _ in 0..n {
            votes.push((u32::from_le_bytes(r.take()?), r.u8()?));
        }
        ballot = Some(Ballot { choices, votes });
    }
    r.0.is_empty().then_some((play, ballot))
}

pub(crate) fn pack_news(news: News) -> [u8; 2] {
    match news {
        News::StageTaken(k) => [0, k],
        News::Overtime => [1, 0],
        News::LegOver => [2, 0],
    }
}

pub(crate) fn unpack_news(bytes: [u8; 2]) -> Option<News> {
    let k = bytes[1];
    // Views index the FOBs with it.
    let fob = (k as usize) < FOBS;
    Some(match bytes[0] {
        0 if fob => News::StageTaken(k),
        1 => News::Overtime,
        2 => News::LegOver,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_and_its_vote_come_back_the_same_and_broken_bytes_do_not() {
        let mark = Some(Mark { count: 2, took: 47.5, far: 1900.0 });
        let play = Play { mode: Mode::Stages, leg: 1, mark, spent: 61.0, took: 30.0, far: 700.0, overtime: true, ..Play::default() };
        let choices = [Choice { mode: Mode::Fobs, seed: 12 }, Choice { mode: Mode::Stages, seed: u64::MAX >> 1 }, Choice { mode: Mode::Fobs, seed: 3 }];
        let ballot = Ballot { choices, votes: vec![(7, 2), (900, 0)] };
        let bytes = pack(&play, Some(&ballot));
        let (p, b) = unpack(&bytes).unwrap();
        assert_eq!((p.mode, p.leg, p.mark, p.spent, p.took, p.far, p.overtime), (play.mode, 1, mark, 61.0, 30.0, 700.0, true));
        assert_eq!(b, Some(ballot));
        assert!((0..bytes.len()).all(|n| unpack(&bytes[..n]).is_none()));
        assert!(unpack(&pack(&Play::default(), None)).is_some_and(|(p, b)| p.mode == Mode::Fobs && b.is_none()));
    }
}
