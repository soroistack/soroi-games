//! The world around the fight: animals, the season on the ground and farms in the distance.
//! Client only and just for show. Everything is placed from the map seed and reacts to shots, blasts and steps.

mod animals;
mod far;
mod seasons;

use std::collections::HashMap;

use bevy::prelude::*;
use kickback_sim::Event;

use crate::{Sim, SimEvent};

pub struct LifePlugin;

impl Plugin for LifePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Stir>()
            .add_message::<Voice>()
            .add_systems(PreUpdate, stir)
            .add_plugins((animals::AnimalsPlugin, seasons::SeasonsPlugin, far::FarPlugin));
    }
}

/// What disturbs the world this frame.
#[derive(Resource, Default)]
pub struct Stir {
    pub blasts: Vec<Vec2>,
    /// The muzzles of this frame's shots.
    pub shots: Vec<Vec2>,
    /// The stretch each bullet flew.
    pub paths: Vec<(Vec2, Vec2)>,
    /// The feet of living soldiers who move on the ground, and how fast they go to the right.
    pub steps: Vec<(Vec2, f32)>,
    bullets: HashMap<u32, Vec2>,
}

impl Stir {
    /// The nearest thing that scares somebody at `at`: a shot within `reach`, a blast from three times as far, a
    /// runner from a quarter of it.
    pub fn fright(&self, at: Vec2, reach: f32) -> Option<Vec2> {
        let blasts = self.blasts.iter().map(|&p| (p, 3.0));
        let shots = self.shots.iter().map(|&p| (p, 1.0));
        let runners = self.steps.iter().filter(|s| s.1.abs() > 60.0).map(|s| (s.0, 0.25));
        blasts
            .chain(shots)
            .chain(runners)
            .map(|(p, k)| (p, p.distance(at) / (reach * k)))
            .filter(|s| s.1 < 1.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|s| s.0)
    }

    /// Where a bullet went into this box, and its direction.
    pub fn hit(&self, lo: Vec2, hi: Vec2) -> Option<(Vec2, Vec2)> {
        self.paths.iter().find_map(|&(a, b)| {
            let way = b - a;
            let (mut from, mut to) = (0.0f32, 1.0f32);
            for axis in 0..2 {
                if way[axis].abs() < 1e-3 {
                    if a[axis] < lo[axis] || a[axis] > hi[axis] {
                        return None;
                    }
                } else {
                    let (p, q) = ((lo[axis] - a[axis]) / way[axis], (hi[axis] - a[axis]) / way[axis]);
                    (from, to) = (from.max(p.min(q)), to.min(p.max(q)));
                }
            }
            (from <= to).then(|| (a + way * from, way.normalize_or(Vec2::X)))
        })
    }
}

fn stir(sim: Res<Sim>, mut events: MessageReader<SimEvent>, mut stir: ResMut<Stir>) {
    let Stir { blasts, shots, paths, steps, bullets } = &mut *stir;
    blasts.clear();
    shots.clear();
    for e in events.read() {
        match e.0 {
            Event::Explosion { pos, .. } => blasts.push(pos),
            Event::Shot { muzzle, .. } => shots.push(muzzle),
            _ => {}
        }
    }
    paths.clear();
    paths.extend(sim.0.bullets.iter().filter_map(|b| bullets.get(&b.id).filter(|p| p.distance_squared(b.pos) > 1.0).map(|&p| (p, b.pos))));
    bullets.clear();
    bullets.extend(sim.0.bullets.iter().map(|b| (b.id, b.pos)));
    steps.clear();
    steps.extend(sim.0.soldiers.iter().filter(|s| s.alive && s.grounded && s.vel.x.abs() > 12.0).map(|s| (s.pos, s.vel.x)));
}

#[derive(Message, Clone, Copy)]
pub struct Voice {
    pub kind: Sound,
    pub pos: Vec2,
    pub volume: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sound {
    Bark,
    Whine,
    Growl,
    Moo,
    CowBell,
    Flap,
    Caw,
    Chirp,
    SnowStep,
    MudStep,
    LeafStep,
}

/// The middle of the picture and half its width.
pub fn view((at, projection): (&Transform, &Projection)) -> (f32, f32) {
    let half = if let Projection::Orthographic(o) = projection { o.area.width() * 0.5 } else { 1200.0 };
    (at.translation.x, half)
}
