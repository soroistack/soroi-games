//! Places without a road: the road opens into a field that everybody crosses in their own way, and closes again behind it.

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use crate::math::smooth;
use crate::track::{Node, Surface};

/// Which field it is. Each lies on one track.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Place {
    Beach,
    Stadium,
    DryLake,
    Square,
    FrozenLake,
    Harbour,
    CarPark,
    Sawmill,
    Quarry,
    Apron,
}

/// Something that stands on a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum What {
    Boat,
    Rock,
    Boulder,
    Goal,
    Tyres,
    Wreck,
    Fountain,
    Planter,
    Stall,
    Hut,
    Mound,
    /// Containers in two rows, this many high.
    Boxes(u8),
    /// A row of parked cars side by side, this many.
    Cars(u8),
    Mast,
    Logs,
    Shed,
    Heap,
    Digger,
    Truck,
    Plane,
}

impl What {
    /// Its shape for a car: half the length of its middle line, how far around that it reaches, and its height.
    pub fn size(self) -> (f64, f64, f64) {
        match self {
            What::Boat => (2.6, 1.7, 3.0),
            What::Rock => (0.0, 2.4, 3.0),
            What::Boulder => (1.2, 4.2, 7.0),
            What::Goal => (3.6, 0.5, 2.6),
            What::Tyres => (4.0, 0.9, 1.3),
            What::Wreck => (4.4, 1.5, 3.2),
            What::Fountain => (0.0, 5.6, 3.0),
            What::Planter => (0.0, 1.7, 6.0),
            What::Stall => (1.2, 1.4, 3.0),
            What::Hut => (0.4, 1.8, 3.4),
            What::Mound => (1.0, 3.2, 2.4),
            What::Boxes(high) => (3.6, 2.6, high as f64 * 2.6),
            What::Cars(count) => ((count as f64 - 1.0) * 1.4 - 0.9, 2.3, 1.5),
            What::Mast => (0.0, 0.7, 20.0),
            What::Logs => (3.4, 2.5, 3.4),
            What::Shed => (3.0, 5.2, 6.0),
            What::Heap => (0.8, 4.6, 5.0),
            What::Digger => (1.4, 2.2, 4.0),
            What::Truck => (3.0, 1.5, 3.4),
            What::Plane => (6.6, 1.5, 5.0),
        }
    }
}

/// Metres from where the road comes in: along its way and to the right of it, and degrees to the right from that way.
#[derive(Clone, Copy, Debug)]
pub struct Prop {
    pub what: What,
    pub along: f64,
    pub side: f64,
    pub turn: f64,
}

/// A part with another surface: from and to along the way, then from left to right.
#[derive(Clone, Copy, Debug)]
pub struct Patch {
    pub along: (f64, f64),
    pub side: (f64, f64),
    pub skin: Surface,
}

pub struct Field {
    pub len: f64,
    /// Metres to the left and to the right of the road that comes in.
    pub left: f64,
    pub right: f64,
    /// Where the road goes on, to the right of where it came in.
    pub out: f64,
    /// How much higher it ends than it begins.
    pub rise: f64,
    /// Long low waves on the way: how high and how many.
    pub waves: (f64, f64),
    pub skin: Surface,
    pub props: &'static [Prop],
    pub patches: &'static [Patch],
}

const fn p(what: What, along: f64, side: f64, turn: f64) -> Prop {
    Prop { what, along, side, turn }
}

const fn lies(skin: Surface, along: (f64, f64), side: (f64, f64)) -> Patch {
    Patch { along, side, skin }
}

/// Metres in which the road opens and closes.
const OPENS: f64 = 30.0;
const CLOSES: f64 = 44.0;

const BEACH: Field = Field {
    len: 190.0,
    left: 58.0,
    right: 34.0,
    out: -22.0,
    rise: 0.0,
    waves: (0.35, 3.0),
    skin: Surface::Dirt,
    props: &[
        p(What::Boat, 62.0, 12.0, 25.0),
        p(What::Boat, 84.0, -14.0, -40.0),
        p(What::Boat, 112.0, 18.0, 70.0),
        p(What::Boat, 122.0, -40.0, 15.0),
        p(What::Rock, 100.0, -30.0, 0.0),
        p(What::Rock, 52.0, -34.0, 0.0),
        p(What::Rock, 141.0, -4.0, 0.0),
        p(What::Rock, 146.0, 0.5, 0.0),
    ],
    patches: &[lies(Surface::Wet, (68.0, 96.0), (-50.0, -26.0)), lies(Surface::Wet, (90.0, 124.0), (-4.0, 10.0))],
};

const STADIUM: Field = Field {
    len: 170.0,
    left: 44.0,
    right: 48.0,
    out: 14.0,
    rise: 0.0,
    waves: (0.0, 0.0),
    skin: Surface::Road,
    props: &[
        p(What::Goal, 50.0, 4.0, 90.0),
        p(What::Goal, 120.0, 4.0, 90.0),
        p(What::Tyres, 60.0, -24.0, 0.0),
        p(What::Tyres, 110.0, -24.0, 0.0),
        p(What::Tyres, 60.0, 32.0, 0.0),
        p(What::Tyres, 110.0, 32.0, 0.0),
        p(What::Mast, 44.0, -39.0, 0.0),
        p(What::Mast, 118.0, -39.0, 0.0),
        p(What::Mast, 44.0, 43.0, 0.0),
        p(What::Mast, 118.0, 43.0, 0.0),
    ],
    patches: &[lies(Surface::Grass, (48.0, 122.0), (-19.0, 27.0))],
};

const DRY_LAKE: Field = Field {
    len: 240.0,
    left: 62.0,
    right: 54.0,
    out: 26.0,
    rise: 0.0,
    waves: (0.5, 3.0),
    skin: Surface::Dirt,
    props: &[
        p(What::Boulder, 88.0, 5.0, 30.0),
        p(What::Boulder, 118.0, -34.0, 80.0),
        p(What::Boulder, 150.0, 22.0, 10.0),
        p(What::Rock, 97.0, 11.0, 0.0),
        p(What::Rock, 70.0, 32.0, 0.0),
        p(What::Rock, 157.0, 30.0, 0.0),
        p(What::Rock, 176.0, -10.0, 0.0),
        p(What::Rock, 60.0, -30.0, 0.0),
        p(What::Wreck, 126.0, -8.0, 55.0),
    ],
    patches: &[lies(Surface::Gravel, (100.0, 170.0), (36.0, 54.0)), lies(Surface::Gravel, (62.0, 140.0), (-62.0, -44.0))],
};

const SQUARE: Field = Field {
    len: 136.0,
    left: 36.0,
    right: 44.0,
    out: 14.0,
    rise: 0.0,
    waves: (0.0, 0.0),
    skin: Surface::Road,
    props: &[
        p(What::Fountain, 66.0, 7.0, 0.0),
        p(What::Planter, 46.0, -16.0, 0.0),
        p(What::Planter, 58.0, -16.0, 0.0),
        p(What::Planter, 70.0, -16.0, 0.0),
        p(What::Planter, 82.0, -16.0, 0.0),
        p(What::Planter, 54.0, 30.0, 0.0),
        p(What::Planter, 66.0, 30.0, 0.0),
        p(What::Planter, 78.0, 30.0, 0.0),
        p(What::Stall, 42.0, 38.0, 0.0),
        p(What::Stall, 50.0, 38.5, 0.0),
        p(What::Stall, 82.0, 38.0, 0.0),
        p(What::Stall, 52.0, -31.0, 0.0),
        p(What::Stall, 60.0, -31.0, 0.0),
        p(What::Stall, 68.0, -31.0, 0.0),
    ],
    patches: &[lies(Surface::Grass, (48.0, 80.0), (-33.0, -18.5))],
};

const FROZEN_LAKE: Field = Field {
    len: 220.0,
    left: 60.0,
    right: 60.0,
    out: -24.0,
    rise: 0.0,
    waves: (0.0, 0.0),
    skin: Surface::Ice,
    props: &[
        p(What::Mound, 78.0, -3.0, 20.0),
        p(What::Mound, 116.0, -42.0, 70.0),
        p(What::Mound, 146.0, 4.0, 110.0),
        p(What::Hut, 92.0, 24.0, 0.0),
        p(What::Hut, 101.0, 28.0, 40.0),
        p(What::Hut, 96.0, 35.0, 80.0),
        p(What::Hut, 124.0, -20.0, 30.0),
        p(What::Hut, 62.0, -36.0, 0.0),
    ],
    patches: &[lies(Surface::Gravel, (40.0, 168.0), (40.0, 54.0)), lies(Surface::Gravel, (40.0, 168.0), (-60.0, -47.0))],
};

const HARBOUR: Field = Field {
    len: 190.0,
    left: 42.0,
    right: 52.0,
    out: 22.0,
    rise: 0.0,
    waves: (0.0, 0.0),
    skin: Surface::Road,
    props: &[
        p(What::Boxes(3), 62.0, 0.0, 0.0),
        p(What::Boxes(2), 75.5, 0.0, 0.0),
        p(What::Boxes(2), 58.0, -22.0, 0.0),
        p(What::Boxes(4), 71.5, -22.0, 0.0),
        p(What::Boxes(3), 85.0, -22.0, 0.0),
        p(What::Boxes(4), 66.0, 40.0, 0.0),
        p(What::Boxes(3), 79.5, 40.0, 0.0),
        p(What::Boxes(3), 104.0, 26.0, 0.0),
        p(What::Boxes(4), 117.5, 26.0, 0.0),
        p(What::Boxes(1), 112.0, -5.0, 0.0),
        p(What::Boxes(2), 125.5, -5.0, 0.0),
        p(What::Boxes(3), 122.0, -33.0, 0.0),
    ],
    patches: &[lies(Surface::Wet, (82.0, 104.0), (-12.0, 12.0))],
};

const CAR_PARK: Field = Field {
    len: 156.0,
    left: 46.0,
    right: 36.0,
    out: -18.0,
    rise: 0.0,
    waves: (0.0, 0.0),
    skin: Surface::Road,
    props: &[
        p(What::Cars(11), 62.0, 14.0, 0.0),
        p(What::Cars(11), 62.0, -16.0, 0.0),
        p(What::Cars(9), 98.0, 8.0, 0.0),
        p(What::Cars(9), 98.0, -36.0, 0.0),
        p(What::Cars(6), 56.0, 30.0, 0.0),
        p(What::Mast, 84.0, 14.0, 0.0),
        p(What::Mast, 82.0, -16.0, 0.0),
    ],
    patches: &[],
};

const SAWMILL: Field = Field {
    len: 164.0,
    left: 34.0,
    right: 40.0,
    out: 16.0,
    rise: 0.0,
    waves: (0.3, 3.0),
    skin: Surface::Dirt,
    props: &[
        p(What::Logs, 52.0, 11.0, 8.0),
        p(What::Logs, 66.0, 13.0, 0.0),
        p(What::Logs, 74.0, -14.0, -10.0),
        p(What::Logs, 88.0, -16.0, 5.0),
        p(What::Shed, 100.0, 32.0, 0.0),
        p(What::Heap, 104.0, 8.0, 0.0),
        p(What::Truck, 58.0, -26.0, 10.0),
        p(What::Logs, 114.0, -20.0, 80.0),
    ],
    patches: &[lies(Surface::Gravel, (50.0, 110.0), (17.0, 26.0))],
};

const QUARRY: Field = Field {
    len: 200.0,
    left: 52.0,
    right: 48.0,
    out: -20.0,
    rise: -7.0,
    waves: (0.6, 3.0),
    skin: Surface::Gravel,
    props: &[
        p(What::Heap, 66.0, 9.0, 0.0),
        p(What::Heap, 76.0, 15.0, 0.0),
        p(What::Digger, 60.0, -30.0, 30.0),
        p(What::Truck, 98.0, -11.0, -20.0),
        p(What::Boulder, 112.0, 26.0, 40.0),
        p(What::Rock, 104.0, 33.0, 0.0),
        p(What::Heap, 124.0, -30.0, 0.0),
        p(What::Heap, 136.0, -34.0, 0.0),
        p(What::Rock, 140.0, 4.0, 0.0),
    ],
    patches: &[lies(Surface::Road, (44.0, 156.0), (-47.0, -38.0)), lies(Surface::Dirt, (44.0, 156.0), (36.0, 48.0))],
};

const APRON: Field = Field {
    len: 250.0,
    left: 58.0,
    right: 62.0,
    out: 28.0,
    rise: 0.0,
    waves: (0.0, 0.0),
    skin: Surface::Road,
    props: &[
        p(What::Plane, 84.0, 8.0, 28.0),
        p(What::Plane, 104.0, -34.0, -30.0),
        p(What::Plane, 126.0, 38.0, 28.0),
        p(What::Plane, 158.0, -4.0, -30.0),
        p(What::Truck, 108.0, 22.0, 80.0),
        p(What::Truck, 140.0, -28.0, 10.0),
        p(What::Mast, 60.0, 50.0, 0.0),
        p(What::Mast, 180.0, -44.0, 0.0),
    ],
    patches: &[lies(Surface::Grass, (170.0, 196.0), (-52.0, 6.0)), lies(Surface::Grass, (54.0, 78.0), (24.0, 48.0))],
};

impl Place {
    pub const ALL: [Place; 10] = [
        Place::Beach,
        Place::Stadium,
        Place::DryLake,
        Place::Square,
        Place::FrozenLake,
        Place::Harbour,
        Place::CarPark,
        Place::Sawmill,
        Place::Quarry,
        Place::Apron,
    ];

    pub fn field(self) -> &'static Field {
        match self {
            Place::Beach => &BEACH,
            Place::Stadium => &STADIUM,
            Place::DryLake => &DRY_LAKE,
            Place::Square => &SQUARE,
            Place::FrozenLake => &FROZEN_LAKE,
            Place::Harbour => &HARBOUR,
            Place::CarPark => &CAR_PARK,
            Place::Sawmill => &SAWMILL,
            Place::Quarry => &QUARRY,
            Place::Apron => &APRON,
        }
    }
}

/// A field in its place on a track.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Yard {
    pub place: Place,
    /// Left and right change places.
    pub flip: bool,
}

/// Where a node lies on a field.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Here {
    pub yard: Yard,
    pub along: f64,
    /// How far the middle of the field is to the right of where the road came in.
    pub mid: f64,
    /// The way that suits most: metres to the right of the node.
    pub way: f64,
}

impl Yard {
    pub fn field(self) -> &'static Field {
        self.place.field()
    }

    pub fn out(self) -> f64 {
        self.field().out * if self.flip { -1.0 } else { 1.0 }
    }

    /// Left and right edge at this place along the way, for a road of this half width.
    pub fn edges(self, along: f64, half: f64) -> (f64, f64) {
        let f = self.field();
        let (left, right) = if self.flip { (f.right, f.left) } else { (f.left, f.right) };
        let open = smooth((along / OPENS).clamp(0.0, 1.0));
        let shut = smooth(((f.len - along) / CLOSES).clamp(0.0, 1.0));
        let side = |far: f64, s: f64| {
            let (from, to) = (s * half, self.out() + s * half);
            let wide = from + (s * far - from) * open;
            to + (wide - to) * shut
        };
        (side(left, -1.0), side(right, 1.0))
    }

    /// How high it lies over where the road came in.
    pub fn high(self, along: f64) -> f64 {
        let f = self.field();
        let t = along / f.len;
        let calm = smooth((along.min(f.len - along) / 36.0).clamp(0.0, 1.0));
        let wave = (1.0 - crate::math::cos(t * f.waves.1 * std::f64::consts::TAU)) / 2.0;
        f.rise * smooth(t) + f.waves.0 * wave * calm
    }

    /// All that stands on it: what, along the way, to the right, and radians to the right.
    pub fn props(self) -> impl Iterator<Item = (What, f64, f64, f64)> {
        let s = if self.flip { -1.0 } else { 1.0 };
        self.field().props.iter().map(move |p| (p.what, p.along, p.side * s, p.turn.to_radians() * s))
    }

    /// The parts with another surface, from and to along the way and from left to right.
    pub fn patches(self) -> impl Iterator<Item = Patch> {
        let turned = move |(a, b): (f64, f64)| if self.flip { (-b, -a) } else { (a, b) };
        self.field().patches.iter().map(move |p| Patch { side: turned(p.side), ..*p })
    }

    /// The surface at this place.
    pub fn skin(self, along: f64, side: f64) -> Surface {
        let on = |p: &Patch| (p.along.0..p.along.1).contains(&along) && (p.side.0..p.side.1).contains(&side);
        self.patches().find(on).map_or(self.field().skin, |p| p.skin)
    }

    /// Metres to the nearest thing that stands there.
    fn room(self, along: f64, side: f64) -> f64 {
        let at = DVec2::new(along, side);
        self.props()
            .map(|(what, a, s, turn)| {
                let (long, wide, _) = what.size();
                off_line(at - DVec2::new(a, s), DVec2::new(crate::math::cos(turn), crate::math::sin(turn)), long).length() - wide
            })
            .fold(f64::MAX, f64::min)
    }
}

/// From the nearest place on a line around the middle to this place.
pub(crate) fn off_line(to: DVec2, way: DVec2, long: f64) -> DVec2 {
    to - way * to.dot(way).clamp(-long, long)
}

/// A piece across the field between two nodes: from and to at the first and at the second one.
pub struct Strip {
    pub a: (f64, f64),
    pub b: (f64, f64),
    pub skin: Surface,
}

/// Cuts the field between two nodes into strips of one surface, none wider than this.
pub fn strips(a: &Node, b: &Node, widest: f64) -> Vec<Strip> {
    let (Some(here), Some(next)) = (a.yard.or(b.yard), b.yard.or(a.yard)) else { return Vec::new() };
    let middle = (here.along + next.along) / 2.0;
    let (lo, hi) = ((here.mid - a.half).min(next.mid - b.half), (here.mid + a.half).max(next.mid + b.half));
    let mut cuts = vec![lo, hi];
    let mut at = (lo / widest).ceil() * widest;
    while at < hi {
        cuts.push(at);
        at += widest;
    }
    for p in here.yard.patches().filter(|p| (p.along.0..p.along.1).contains(&middle)) {
        cuts.extend([p.side.0, p.side.1].map(|s| s.clamp(lo, hi)));
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let place = |n: &Node, mid: f64, side: f64| (side - mid).clamp(-n.half, n.half);
    cuts.windows(2)
        .map(|c| Strip {
            a: (place(a, here.mid, c[0]), place(a, here.mid, c[1])),
            b: (place(b, next.mid, c[0]), place(b, next.mid, c[1])),
            skin: here.yard.skin(middle, (c[0] + c[1]) / 2.0),
        })
        .filter(|s| s.a.1 - s.a.0 > 1e-9 || s.b.1 - s.b.0 > 1e-9)
        .collect()
}

/// First and last node of each field.
pub fn runs(nodes: &[Node]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| n.yard.is_some()) {
        match out.last_mut() {
            Some(run) if run.1 + 1 == i && nodes[run.1].block == n.block => run.1 = i,
            _ => out.push((i, i)),
        }
    }
    out
}

/// What a way over a surface costs against tar.
fn toll(skin: Surface) -> f64 {
    match skin {
        Surface::Grass => 1.35,
        Surface::Wet => 1.3,
        Surface::Ice => 1.15,
        _ => 1.0,
    }
}

/// Finds a short way over each field that stays clear of what stands there.
pub fn find_ways(nodes: &mut [Node]) {
    /// Metres between two columns, and between two places in one.
    const COLUMN: usize = 3;
    const ROW: f64 = 1.5;
    const CLEAR: f64 = 4.6;
    for (from, to) in runs(nodes) {
        let yard = nodes[from].yard.unwrap().yard;
        let columns: Vec<usize> = (from..to).step_by(COLUMN).chain([to]).collect();
        let (low, high) = nodes[from..=to].iter().fold((0.0f64, 0.0f64), |(l, h), n| {
            let mid = n.yard.unwrap().mid;
            (l.min(mid - n.half), h.max(mid + n.half))
        });
        let rows = ((high - low) / ROW) as usize + 1;
        let side = |k: usize| low + k as f64 * ROW;
        let row = |side: f64| ((side - low) / ROW).round() as usize;
        let mut cost = vec![f64::MAX; rows];
        cost[row(0.0)] = 0.0;
        let mut came: Vec<Vec<usize>> = Vec::new();
        for &i in &columns[1..] {
            let (n, here) = (&nodes[i], nodes[i].yard.unwrap());
            let mut next = vec![f64::MAX; rows];
            let mut back = vec![0; rows];
            for k in 0..rows {
                let room = yard.room(here.along, side(k)).min(n.half - (side(k) - here.mid).abs() + 1.4);
                if room < 2.4 {
                    continue;
                }
                // Close to something costs, but a tight place is better than none.
                let near = (CLEAR - room).max(0.0) * 2.0;
                for j in k.saturating_sub(2)..(k + 3).min(rows) {
                    if cost[j] == f64::MAX {
                        continue;
                    }
                    let long = (COLUMN as f64).hypot((k as f64 - j as f64) * ROW) * toll(yard.skin(here.along, side(k)));
                    if cost[j] + long + near < next[k] {
                        (next[k], back[k]) = (cost[j] + long + near, j);
                    }
                }
            }
            cost = next;
            came.push(back);
        }
        let mut k = row(yard.out());
        let mut path = vec![side(k)];
        for back in came.iter().rev() {
            k = back[k];
            path.push(side(k));
        }
        path.reverse();
        let count = to - from + 1;
        let mut way: Vec<f64> = (0..count)
            .map(|i| {
                let c = (i / COLUMN).min(path.len() - 2);
                let long = (columns[c + 1] - columns[c]) as f64;
                let t = ((i + from - columns[c]) as f64 / long).min(1.0);
                path[c] + (path[c + 1] - path[c]) * t
            })
            .collect();
        // It leaves the road and comes back to it without a bend.
        for _ in 0..3 {
            let was = way.clone();
            let at = |i: isize| if i < 0 { 0.0 } else { was.get(i as usize).copied().unwrap_or(yard.out()) };
            for (i, w) in way.iter_mut().enumerate() {
                *w = (-9..=9).map(|k| at(i as isize + k)).sum::<f64>() / 19.0;
            }
        }
        for (n, way) in nodes[from..=to].iter_mut().zip(way) {
            let here = n.yard.as_mut().unwrap();
            here.way = way - here.mid;
        }
    }
}

/// How far left and right of the node the way may go before something stands there.
pub fn lane(n: &Node) -> Option<(f64, f64)> {
    let here = n.yard?;
    let free = |off: f64| off.abs() < n.half - 2.2 && here.yard.room(here.along, here.mid + off) > 2.0;
    let reach = |step: f64| (1..80).map(|k| here.way + step * k as f64).take_while(|off| free(*off)).last().unwrap_or(here.way);
    Some((reach(-1.0), reach(1.0)))
}

/// Everything on the fields of a track in the world: which field it belongs to, what it is, its foot and its turn around
/// the upright, as a car that looks along it has it.
pub fn standing(nodes: &[Node]) -> Vec<(Yard, What, DVec3, f64)> {
    let mut out = Vec::new();
    for (from, to) in runs(nodes) {
        let yard = nodes[from].yard.unwrap().yard;
        for (what, along, side, turn) in yard.props() {
            let near = |i: &usize| (nodes[*i].yard.unwrap().along - along).abs();
            let i = (from..=to).min_by(|a, b| near(a).total_cmp(&near(b))).unwrap();
            let n = &nodes[i];
            let here = n.yard.unwrap();
            let foot = n.at(side - here.mid, 0.0) + n.fwd * (along - here.along);
            let way = n.fwd * crate::math::cos(turn) + n.right() * crate::math::sin(turn);
            out.push((yard, what, foot, crate::math::atan2(-way.x, -way.z)));
        }
    }
    out
}
