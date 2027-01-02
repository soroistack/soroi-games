//! Finds where a run lost most, and says in one line what you did better there before.

use tenths_sim::car::HZ;

use crate::library::{Entry, Trace};

pub struct Tip {
    /// The part between two checkpoints, from 0, and what it cost in thousandths.
    pub part: usize,
    pub cost: u32,
    pub words: String,
    /// The place on the road, in nodes.
    pub spot: usize,
}

/// Metres for each second around a node.
pub fn speed(t: &Trace, node: usize) -> f32 {
    let (a, b) = (node.saturating_sub(3), (node + 3).min(t.when.len().saturating_sub(1)));
    if b <= a { return 0.0 }
    (b - a) as f32 / (t.when[b] - t.when[a]).max(0.001)
}

/// The slowest place of a stretch.
fn slowest(t: &Trace, from: usize, to: usize) -> (usize, f32) {
    (from..to.min(t.when.len())).map(|n| (n, speed(t, n))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((from, 0.0))
}

fn step_at(t: &Trace, node: usize) -> usize {
    t.when.get(node).map_or(0, |s| (s * HZ as f32) as usize)
}

/// Where it begins to brake for the slowest place.
fn brakes(t: &Trace, from: usize, to: usize) -> Option<usize> {
    (from..to).find(|n| t.run.inputs.get(step_at(t, *n)).is_some_and(|i| i.brake))
}

/// Seconds without gas in a stretch.
fn coasts(t: &Trace, from: usize, to: usize) -> f32 {
    let steps = step_at(t, from)..step_at(t, to).min(t.run.inputs.len());
    steps.filter(|i| !t.run.inputs[*i].gas).count() as f32 / HZ as f32
}

/// The place where one step takes most speed away: only a wall does that.
fn bump(t: &Trace, from: usize, to: usize) -> bool {
    let steps = step_at(t, from)..step_at(t, to).min(t.poses.len().saturating_sub(5));
    let fast = |i: usize| t.poses[i].pos.distance(t.poses[i + 2].pos) * HZ as f32 / 2.0;
    steps.step_by(2).any(|i| fast(i) - fast(i + 2) > 2.6)
}

/// What one run did better than another in a part of the road. `who` drove the better one.
pub fn why(mine: &Trace, other: &Trace, from: usize, to: usize, who: &str) -> Option<(usize, String)> {
    let to = to.min(mine.when.len().min(other.when.len()).saturating_sub(1));
    if to < from + 40 { return None }
    let gap = |n: usize| mine.when[n] - other.when[n];
    // The forty metres that cost most.
    let spot = (from..to - 40).step_by(2).max_by(|a, b| (gap(a + 40) - gap(*a)).total_cmp(&(gap(b + 40) - gap(*b))))? + 20;
    let (lo, hi) = (spot.saturating_sub(45).max(from), (spot + 45).min(to));
    let (at, slow) = slowest(mine, lo, hi);
    let (at_other, slow_other) = slowest(other, lo, hi);
    let kmh = ((slow_other - slow) * 3.6).round() as i32;
    let start = lo.saturating_sub(50);
    let early = brakes(mine, start, at).zip(brakes(other, start, at_other)).map(|(a, b)| b as i32 - a as i32);
    let coast = coasts(mine, lo, hi) - coasts(other, lo, hi);
    let words = if bump(mine, lo, hi) && !bump(other, lo, hi) {
        "You touched the wall here".to_string()
    } else if early.is_some_and(|e| e >= 5) && kmh < 12 {
        format!("You braked {} m earlier than {who}", early.unwrap())
    } else if early.is_some_and(|e| e <= -5) && kmh > 3 {
        format!("You braked {} m later than {who} and came out slower", -early.unwrap())
    } else if kmh >= 4 {
        format!("You were {kmh} km/h slower in the corner than {who}")
    } else if coast > 0.12 {
        format!("You were off the gas {coast:.1} s longer than {who}")
    } else {
        format!("You drove a longer way around than {who}")
    };
    Some((spot, words))
}

/// The part of your newest run that lost most, against the best you ever drove there. When this run has no weak part,
/// the one to learn from is `ahead`, with a name.
pub fn tip(entry: &Entry, ahead: Option<(&Trace, &str)>) -> Option<Tip> {
    let mine = entry.tries.front().filter(|t| t.run.time > 0)?;
    let (track, from) = (&entry.track, entry.track.start.node);
    let ends: Vec<usize> = if track.laps > 0 {
        // The last gate of a lap is the line itself.
        let inner = &track.gates[..track.gates.len() - 1];
        let lap = |l: usize| inner.iter().map(move |g| g.node + l * track.round()).chain([from + (l + 1) * track.round()]);
        std::iter::once(from).chain((0..track.laps).flat_map(lap)).collect()
    } else {
        std::iter::once(from).chain(track.gates.iter().map(|g| g.node)).chain([track.nodes.len()]).collect()
    };
    let parts = mine.parts();
    let own = || entry.tries.iter().skip(1).chain(&entry.best).filter(|t| t.run.time > 0 && !std::sync::Arc::ptr_eq(t, mine));
    let find = |others: &[(&Trace, &str)]| {
        let (part, cost, other) = parts
            .iter()
            .enumerate()
            .filter_map(|(i, time)| {
                let other = others.iter().filter_map(|o| Some((*o.0.parts().get(i)?, o))).min_by_key(|o| o.0)?;
                Some((i, *time as i64 - other.0 as i64, other.1))
            })
            .max_by_key(|p| p.1)?;
        if cost < 25 { return None }
        let (from, to) = (*ends.get(part)?, *ends.get(part + 1)?);
        let (spot, words) = why(mine, other.0, from, to, other.1)?;
        Some(Tip { part, cost: cost as u32, words, spot: track.on_ring(spot) })
    };
    let best: Vec<(&Trace, &str)> = own().map(|t| (&**t, "on your best run")).collect();
    find(&best).or_else(|| find(&[ahead?]))
}
