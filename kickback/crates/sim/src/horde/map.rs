//! The farm, made by hand: the yard with the radio in the middle, a field on each side, woods at the ends.
//! The client uses the names here to dress it.

use glam::Vec2;

use super::{BuildKind, dead::{Level, Link, Ways}};
use crate::{
    WeaponKind, WeaponState,
    decks::Deck,
    emplacements::Emplacement,
    map::{self, GARDEN_WALL, GROUND_STEP, Half, Ladder, Map, SURFACE, WRECK},
};

pub const WIDTH: f32 = 9000.0;
/// The mast of the radio.
pub const RADIO: f32 = 4500.0;
/// Left edge and width of the farmhouse, two storeys, and of the barn. The walls of the barn are only a picture behind the
/// soldiers. Its loft and the watchtower are floors to stand on: left end, right end and height over the ground.
pub const HOUSE: (f32, f32) = (3860.0, 330.0);
pub const BARN: (f32, f32) = (4760.0, 520.0);
pub const LOFT: (f32, f32, f32) = (4800.0, 5236.0, 180.0);
pub const TOWER: (f32, f32, f32) = (5318.0, 5428.0, 240.0);
/// The drums with fuel, in the barn.
pub const FUEL: f32 = 5160.0;
/// The brick silo: middle and height. Blown at its foot it falls over the road.
pub const SILO: (f32, f32) = (5560.0, 430.0);
/// The wind pump behind the yard.
pub const PUMP: f32 = 3560.0;
/// Standing crops behind and in front of the soldiers.
pub const FIELDS: [(f32, f32); 2] = [(1250.0, 2750.0), (6250.0, 7750.0)];

/// A place where something can be built. Nothing else can, so nobody has to think about where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    pub kind: BuildKind,
    /// The middle, on the ground.
    pub x: f32,
    /// -1 when it guards the left, 1 the right, 0 the middle.
    pub side: f32,
    pub width: f32,
}

const fn site(kind: BuildKind, x: f32, side: f32, width: f32) -> Site {
    Site { kind, x, side, width }
}

pub const SITES: [Site; 13] = [
    site(BuildKind::Radio, RADIO, 0.0, 60.0),
    site(BuildKind::Bags, 3380.0, -1.0, 70.0),
    site(BuildKind::Bags, 5760.0, 1.0, 70.0),
    site(BuildKind::Wire, 3000.0, -1.0, 150.0),
    site(BuildKind::Wire, 6120.0, 1.0, 150.0),
    site(BuildKind::Gun, 3480.0, -1.0, 70.0),
    site(BuildKind::Gun, 5650.0, 1.0, 70.0),
    site(BuildKind::Mines, 2760.0, -1.0, 170.0),
    site(BuildKind::Mines, 6360.0, 1.0, 170.0),
    site(BuildKind::Lamp, 3700.0, -1.0, 40.0),
    site(BuildKind::Lamp, 5490.0, 1.0, 40.0),
    site(BuildKind::Boards, 3868.0, -1.0, 34.0),
    site(BuildKind::Boards, 5272.0, 1.0, 34.0),
];

/// Where the feet stand at `x` in the open.
pub fn ground(map: &crate::Map, x: f32) -> Vec2 {
    Vec2::new(x, map.ground_height(x))
}

/// Height of the ground over `SURFACE`, straight lines between the points: hollows at the ends, the farm on a low rise.
const RELIEF: [(f32, f32); 10] = [(0.0, 40.0), (700.0, 10.0), (1900.0, -40.0), (2900.0, -10.0), (3500.0, 40.0), (5600.0, 40.0), (6200.0, -10.0), (7100.0, -40.0), (8300.0, 10.0), (9000.0, 40.0)];
/// Garden walls out in the fields: left edge. The enemy hides there too.
const WALLS: [f32; 4] = [2180.0, 2560.0, 6480.0, 6860.0];
const WRECKS: [(f32, f32); 2] = [(1560.0, 1.0), (7350.0, -1.0)];

pub(crate) fn build(seed: u64) -> Map {
    let mut rng = fastrand::Rng::with_seed(super::SEED);
    let mut half = Half::default();
    let mut surface: Vec<f32> = (0..=(WIDTH / GROUND_STEP) as usize)
        .map(|i| {
            let x = i as f32 * GROUND_STEP;
            let k = RELIEF.partition_point(|p| p.0 <= x).clamp(1, RELIEF.len() - 1);
            let (a, b) = (RELIEF[k - 1], RELIEF[k]);
            let yard = (3300.0..5900.0).contains(&x);
            (SURFACE + a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0) + if yard { 2.0 } else { 10.0 } * (x / 171.0).sin()).round()
        })
        .collect();
    let flat = SITES.iter().map(|s| (s.x - s.width * 0.5, s.width)).chain([HOUSE, BARN, (5300.0, 140.0)]).chain(WALLS.map(|x| (x, GARDEN_WALL))).chain(WRECKS.map(|w| (w.0, WRECK.x)));
    for (x, w) in flat {
        map::level(&mut surface, x - 10.0, x + w + 10.0);
    }
    let at = |x: f32| surface[((x / GROUND_STEP).round() as usize).min(surface.len() - 1)];
    let left = rng.bool();
    map::building(&mut half, &mut rng, HOUSE.0, HOUSE.1, 2, left, &at);
    for x in WALLS {
        half.bricks(x, at(x) - 6.0, x + GARDEN_WALL, at(x) + 42.0);
    }
    for (x, facing) in WRECKS {
        half.wreck(Vec2::new(x, at(x)), facing);
    }
    for (a, _, high) in [LOFT, TOWER] {
        let x = a - 9.0;
        half.ladders.push(Ladder { foot: Vec2::new(x, at(x)), top: at(a) + high, wall: 1.0 });
    }
    let decks = [LOFT, TOWER].map(|(a, b, high)| Deck { a, b, y: at(a) + high });
    let mut map = Map::one_way(seed, surface, half, &[SILO]);
    map.decks.extend(decks);
    map
}

/// A gun with a place of its own.
pub struct Post {
    pub name: &'static str,
    /// -1 and 1 when it points only that way, 0 when it turns.
    pub side: f32,
    /// The lowest and the highest aim, in radians over the horizon.
    low: f32,
    high: f32,
}

const fn post(name: &'static str, side: f32, low: f32, high: f32) -> Post {
    Post { name, side, low, high }
}

/// In step with the emplacements of the farm. The first two stand on the ground and must be built.
pub const POSTS: [Post; 7] = [
    post("WEST PIT", -1.0, -0.2, 0.7),
    post("EAST PIT", 1.0, -0.2, 0.7),
    post("WEST WINDOW", -1.0, -0.48, 0.5),
    post("EAST WINDOW", 1.0, -0.48, 0.5),
    post("ROOF", 0.0, -0.5, 0.9),
    post("LOFT", 1.0, -0.65, 0.4),
    post("TOWER", 0.0, -0.8, 0.9),
];
/// The site of each gun that must be built.
pub const PITS: [usize; 2] = [5, 6];
/// The sites of the floodlights, left and right.
pub const LAMPS: [usize; 2] = [9, 10];

/// Where the feet stand at the guns over the ground, and how much higher the gunner sits, to see over the edge.
fn high_posts(map: &Map) -> [(Vec2, f32); 5] {
    let (up, roof) = (map.stairs[0].top.y, map.stairs[1].top);
    let toward = if roof.x < HOUSE.0 + HOUSE.1 * 0.5 { 1.0 } else { -1.0 };
    [
        (Vec2::new(HOUSE.0 + 46.0, up), 26.0),
        (Vec2::new(HOUSE.0 + HOUSE.1 - 46.0, up), 26.0),
        (Vec2::new(roof.x + 44.0 * toward, roof.y), 42.0),
        (Vec2::new(LOFT.1 - 14.0, ground(map, LOFT.0).y + LOFT.2), 12.0),
        (Vec2::new((TOWER.0 + TOWER.1) * 0.5 + 14.0, ground(map, TOWER.0).y + TOWER.2), 14.0),
    ]
}

pub(crate) fn guns(map: &Map) -> Vec<Emplacement> {
    let new = |kind, x, spot| Emplacement { kind, x, spot, gun: Some(WeaponState::new(kind)) };
    let pits = PITS.map(|_| new(WeaponKind::Minigun, -9000.0, None));
    let kinds = [WeaponKind::Lmg, WeaponKind::Lmg, WeaponKind::Minigun, WeaponKind::Lmg, WeaponKind::Minigun];
    pits.into_iter().chain(kinds.into_iter().zip(high_posts(map)).map(|(kind, spot)| new(kind, spot.0.x, Some(spot)))).collect()
}

/// Keeps the aim of the gunner inside the field of the gun.
pub(super) fn field(gun: usize, facing: &mut f32, angle: &mut f32) {
    let Some(p) = POSTS.get(gun) else { return };
    if p.side != 0.0 {
        *facing = p.side;
    }
    let way = Vec2::from_angle(*angle);
    let up = way.y.atan2((way.x * *facing).max(0.001)).clamp(p.low, p.high);
    *angle = Vec2::new(up.cos() * *facing, up.sin()).to_angle();
}

/// The floors the dead can reach, and the stairs and ladders between them.
pub(super) fn ways(map: &Map) -> Ways {
    let (up, roof) = (map.stairs[0], map.stairs[1]);
    let (left, right) = (HOUSE.0, HOUSE.0 + HOUSE.1);
    let stands = |x: f32| map.floor_ray(Vec2::new(x, roof.top.y + 20.0), Vec2::new(x, roof.top.y - 12.0)).is_some();
    let edge = |side: f32| {
        let mut x = roof.top.x;
        while (left..right).contains(&x) && (stands(x + side * 12.0) || (x - roof.top.x).abs() < 100.0) {
            x += side * 12.0;
        }
        x.clamp(left, right)
    };
    let deck = |(a, b, high): (f32, f32, f32)| Level { a: a + 6.0, b: b - 6.0, y: ground(map, a).y + high };
    let levels = [
        Level { a: 20.0, b: WIDTH - 20.0, y: 0.0 },
        Level { a: left + 34.0, b: right - 34.0, y: up.top.y },
        Level { a: edge(-1.0), b: edge(1.0), y: roof.top.y },
        deck(LOFT),
        deck(TOWER),
    ];
    let link = |low: u8, high: u8, foot: Vec2, top: Vec2| Link { low, high, foot, top };
    let mut links = vec![link(0, 1, up.foot, up.top), link(1, 2, roof.foot, roof.top)];
    // The ladders outside end at the windows.
    for (x, into) in [(left - 9.0, left + 40.0), (right + 9.0, right - 40.0)] {
        links.push(link(0, 1, ground(map, x), Vec2::new(into, up.top.y)));
    }
    for (high, (a, _, _)) in [(3, LOFT), (4, TOWER)] {
        links.push(link(0, high, ground(map, a - 9.0), Vec2::new(a + 12.0, levels[high as usize].y)));
    }
    Ways { levels, links }
}

/// Walls and wrecks out in the fields that the dead climb over: how high they are at `x`.
pub(super) fn bump(x: f32) -> f32 {
    let wall = WALLS.iter().any(|w| (w - 12.0..w + GARDEN_WALL + 12.0).contains(&x));
    let wreck = WRECKS.iter().find(|w| (w.0..w.0 + WRECK.x).contains(&x)).map(|_| WRECK.y * 0.8);
    wreck.unwrap_or(if wall { 42.0 } else { 0.0 })
}
