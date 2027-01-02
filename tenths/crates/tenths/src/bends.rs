//! Splits a track into its corners. The co-driver calls them and the mastery map grades them.

use tenths_sim::track::{Node, Track};

/// A corner, in nodes of one lap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    pub from: usize,
    /// Where it is tightest.
    pub apex: usize,
    pub to: usize,
    /// Degrees from its start to its end, right above 0.
    pub turn: f32,
    /// Gets clearly tighter towards its end.
    pub closes: bool,
}

/// Nodes to each side that count for how much the road bends here.
const REACH: usize = 5;
/// A road that bends less than this, for each metre, is straight.
const STRAIGHT: f32 = 1.0 / 260.0;
/// A straight piece shorter than this belongs to the corner around it.
const PAUSE: usize = 10;
/// Fewer degrees are no corner.
const LEAST: f32 = 14.0;

/// How much the road turns to the right at a node, in radians for each metre. 0 where it hangs over or is not there.
fn bend_at(track: &Track, i: usize) -> f32 {
    let last = track.nodes.len() - 1;
    let ends = if track.laps > 0 {
        [track.on_ring(i + track.round() - REACH), track.on_ring(i + REACH)]
    } else {
        [i.saturating_sub(REACH), (i + REACH).min(last)]
    };
    let [a, b] = ends.map(|k| &track.nodes[k]);
    let here = &track.nodes[i];
    let flat = |n: &Node| n.road && n.up.y > 0.45;
    let long = a.pos.distance(b.pos);
    if !(flat(a) && flat(b) && flat(here)) || long < 1.0 {
        return 0.0;
    }
    ((b.fwd - a.fwd).dot(here.right()) / long) as f32
}

/// All corners in driving order.
pub fn bends(track: &Track) -> Vec<Bend> {
    let last = track.nodes.len() - 1;
    let turns: Vec<f32> = (0..=last).map(|i| bend_at(track, i)).collect();
    let mut all = Vec::new();
    let mut i = track.start.node;
    while i <= last {
        if turns[i].abs() < STRAIGHT {
            i += 1;
            continue;
        }
        let side = turns[i].signum();
        let (from, mut to) = (i, i);
        while i <= last && i - to <= PAUSE && turns[i] * side > -STRAIGHT {
            if turns[i] * side >= STRAIGHT {
                to = i;
            }
            i += 1;
        }
        i = to + 1;
        let long = |n: usize| if n == 0 { 0.0 } else { track.nodes[n].pos.distance(track.nodes[n - 1].pos) as f32 };
        let turn: f32 = (from..=to).map(|n| turns[n] * long(n)).sum::<f32>().to_degrees();
        if turn.abs() < LEAST {
            continue;
        }
        let apex = (from..=to).max_by(|&a, &b| turns[a].abs().total_cmp(&turns[b].abs())).unwrap_or(from);
        let first = from..from + (to - from) / 2 + 1;
        let mean = first.clone().map(|n| turns[n].abs()).sum::<f32>() / first.len() as f32;
        let closes = apex > from + (to - from) * 6 / 10 && turns[apex].abs() > mean * 1.5;
        // A corner of even width is called at its middle.
        let even = turns[apex].abs() < mean * 1.15;
        all.push(Bend { from, apex: if even { (from + to) / 2 } else { apex }, to, turn, closes });
    }
    all
}

#[cfg(test)]
mod tests {
    use tenths_sim::ground::Land;
    use tenths_sim::track::{Block, Plan};

    use super::*;

    #[test]
    fn corners_come_in_order_with_their_side() {
        let curve = |turn: f64| Block::Curve { turn, radius: 40.0, bank: 0.0, climb: 0.0 };
        let blocks = [Block::Straight(60.0), curve(90.0), Block::Straight(60.0), curve(-60.0), Block::Straight(60.0)];
        let track = Track::build(Plan { id: "t", name: "T", seed: 1, land: Land::Coast, rails: false, high: 12.0, blocks: &blocks, laps: 0 });
        let all = bends(&track);
        assert_eq!(all.len(), 2);
        assert!((all[0].turn - 90.0).abs() < 8.0 && (all[1].turn + 60.0).abs() < 8.0, "{all:?}");
        assert!(all[0].to < all[1].from);
    }
}
