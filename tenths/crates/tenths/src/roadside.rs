//! Small things close to the road at even steps. They stand still, so the eye sees how fast they go by. Posts only stand
//! on walls, and the studs are flat, so no car can run into what the sim does not know.

use bevy::prelude::*;
use tenths_sim::track::{Surface, Track, WALL_HEIGHT};

use crate::road::{NARROW, Road, at, bend, coral};
use crate::scenery::covers;
use crate::shape::{Skin, on, rgb};

/// Metres between two posts on a wall, and between two studs.
const POSTS: f32 = 8.0;
const STUDS: f32 = 6.0;

const WALL: f32 = tenths_sim::collide::WALL_THICKNESS as f32;

pub fn dress(road: &mut Road, track: &Track) {
    let cream = on(rgb(0.90, 0.89, 0.85), Skin::Painted);
    let coral = on(coral(), Skin::Painted);
    let covers = covers(track);
    let (mut post, mut stud) = (0.0f32, 0.0f32);
    for (i, pair) in track.nodes.windows(2).enumerate() {
        let (a, n) = (&pair[0], &pair[1]);
        let step = a.pos.distance(n.pos) as f32;
        post += step;
        stud += step;
        let (stands, lies) = (post >= POSTS, stud >= STUDS);
        post %= POSTS;
        stud %= STUDS;
        if !n.road || !(stands || lies) {
            continue;
        }
        let (fwd, up, right) = (n.fwd.as_vec3(), n.up.as_vec3(), n.right().as_vec3());
        // Shines back at who comes.
        let mirror = |road: &mut Road, middle: Vec3, wide: f32, high: f32| {
            let (r, u) = (right * wide / 2.0, up * high / 2.0);
            road.lamps.quad([middle - r - u, middle + r - u, middle + r + u, middle - r + u], LinearRgba::WHITE);
        };
        let line = track.gates.iter().chain([&track.start]).any(|g| g.pos.distance(n.pos) < 7.0);
        if stands && !line && !covers.iter().any(|(from, to)| (*from..*to).contains(&i)) {
            let turn = bend(track, i);
            for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                if !n.walls[k] || !a.walls[k] {
                    continue;
                }
                let outside = turn.abs() > 0.004 && (turn > 0.0) == (side < 0.0);
                let foot = at(n, side * (n.edge(k) as f32 + WALL * 0.6), WALL_HEIGHT as f32);
                let body = Transform::from_translation(foot + up * 0.21).looking_to(fwd, up);
                road.solid.cuboid(body, Vec3::new(0.11, 0.46, 0.05), if outside { coral } else { cream });
                mirror(road, foot + up * 0.33 - fwd * 0.029, 0.07, 0.11);
            }
        }
        if lies && n.skin == Surface::Road && n.dish == [0.0; 2] && n.half > NARROW {
            for side in [-1.0f32, 1.0] {
                let middle = at(n, side * (n.half as f32 - 1.30), 0.0);
                let (r, f, u) = (right * 0.055, fwd * 0.07, up * 0.028);
                road.solid.quad([middle - r - f + u, middle + r - f + u, middle + r + f + u, middle - r + f + u], cream);
                mirror(road, middle - f + up * 0.014, 0.11, 0.028);
            }
        }
    }
}
