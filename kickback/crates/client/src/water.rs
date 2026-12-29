//! How the water looks: waves, ripples, splashes, bubbles, rain on wet ground. Where the water is comes from
//! the sim (`kickback_sim::water`).

use std::{collections::HashMap, f32::consts::PI};

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use kickback_sim::{
    Event, GrenadeKind, PlayerId, biome,
    map::Map,
    water::{SHOWS, frozen, ice_at, water_at},
};

use crate::{
    Sim, SimEvent,
    camera::MainCamera,
    spout::Spout,
    surface::{Air, STEP, Slice, Slices},
    weather::{Biomes, Daylight, Weather},
    z,
};

const GRAVITY: f32 = 900.0;
const MAX_DROPS: usize = 1500;
/// How fast a wave runs along the surface, in px per second.
const WAVE_SPEED: f32 = 110.0;
/// Pull of each spring back to the water line, and how fast its motion dies.
const RESTORE: f32 = 40.0;
const DAMPING: f32 = 7.0;
const MAX_WAVE: f32 = 3.0;
/// Open water lets a wave run on and stand higher.
/// The fog of each biome, as in atmosphere.wesl. The water mirrors it.
const FOG: [Vec3; 4] = [vec3(0.3, 0.29, 0.28), vec3(0.42, 0.42, 0.45), vec3(0.4, 0.29, 0.18), vec3(0.24, 0.27, 0.22)];
/// Wet mud on the ground, at its foot and its top.
const MUD_LOW: Vec4 = vec4(0.03, 0.021, 0.013, 0.98);
const MUD_HIGH: Vec4 = vec4(0.062, 0.044, 0.027, 0.98);
/// Seconds for stirred-up mud to settle back to the pool's own murk.
const SETTLE_SECONDS: f32 = 25.0;

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, water);
    }
}

struct Drop {
    pos: Vec2,
    vel: Vec2,
    life: f32,
    size: f32,
    /// Drips off roofs stop on floors and ledges, not only on the ground.
    solid: bool,
    /// A clump of mud, not water.
    brown: bool,
}

#[derive(Default)]
struct Water {
    /// One spring every `STEP` along the map: height over the water line and its speed.
    waves: Vec<Vec2>,
    /// Mud in the water at each spring: 0 clear, 1 brown. `clarity` is what it settles back to there.
    silt: Vec<f32>,
    clarity: Vec<f32>,
    drops: Vec<Drop>,
    /// Whether each soldier stood in water last frame.
    wading: HashMap<PlayerId, bool>,
    mesh: Option<Handle<Mesh>>,
    /// Flashes that light up the water and wet edges: where, seconds since, how bright, how long it lasts.
    lights: Vec<(Vec2, f32, f32, f32)>,
    /// The water as drawn. It eases toward the sim's, so a correction from the server does not jump.
    shown: Vec<f32>,
    /// Air rising from soldiers under water: where, seconds left.
    bubbles: Vec<(Vec2, f32)>,
    /// Fine spray over a splash: where, speed, radius, seconds left and at the start.
    mist: Vec<(Vec2, Vec2, f32, f32, f32)>,
    /// White water churned up on the surface at each spring, 0..1.
    foam: Vec<f32>,
    /// Sheets of water thrown up where something broke the surface: where, how hard, seconds since.
    crowns: Vec<(Vec2, f32, f32)>,
    /// Ice thrown up by a blast: where, speed, turn, seconds left.
    shards: Vec<(Vec2, Vec2, f32, f32)>,
    /// Star cracks a blast left in the ice: where on the ice top, and a seed for their shape.
    cracks: Vec<(Vec2, u32)>,
    /// Pressure waves of grenades going off under water: where, seconds since, how strong.
    bursts: Vec<(Vec2, f32, f32)>,
    /// Hand grenades already in the water, so each splashes in once.
    dunked: Vec<u32>,
    front: Option<Handle<Mesh>>,
    /// Roof and ledge corners that rain drips off, for this map and revision.
    drips: (Option<(u64, u32)>, Vec<Vec2>),
    spouts: Vec<Spout>,
    /// Seconds each soldier still drips.
    soaked: HashMap<PlayerId, f32>,
}

fn rand(lo: f32, hi: f32) -> f32 {
    lo + fastrand::f32() * (hi - lo)
}

/// Ends of the tops of roofs, slabs and ledges with nothing under them: where rain runs off.
fn drip_points(map: &Map) -> Vec<Vec2> {
    let ground = map.ground.len() - 1;
    let mut out = Vec::new();
    for s in map.segments.iter().skip(ground).filter(|s| s.normal.y > 0.7) {
        let along = (s.b - s.a).normalize_or_zero();
        for (p, out_dir) in [(s.a, -along), (s.b, along)] {
            let edge = p + out_dir * 2.0;
            if map.raycast(edge + Vec2::new(0.0, -1.0), edge + Vec2::new(0.0, -12.0)).is_none() {
                out.push(edge - Vec2::Y * 2.0);
            }
        }
    }
    out
}

/// Height of the water surface over its level: a slow swell, wind chop and the springs.
fn surface(x: f32, t: f32, rough: f32, waves: &[Vec2]) -> f32 {
    let swell = (x * 0.021 + t * 1.6).sin() * 0.25 + (x * 0.057 - t * 2.3).sin() * 0.15 * rough + (x * 0.13 + t * 3.1).sin() * 0.08 * rough;
    let f = (x / STEP).max(0.0);
    let j = f as usize;
    let h = |j: usize| waves.get(j).map_or(0.0, |p| p.x);
    swell + h(j) + (h(j + 1) - h(j)) * f.fract()
}

/// Pushes the surface at `x`. A push down dents it and sends a wave out both ways.
fn kick(w: &mut Water, x: f32, push: f32) {
    let j = (x / STEP).round() as isize;
    for (k, share) in [(-2, 0.25), (-1, 0.6), (0, 1.0), (1, 0.6), (2, 0.25)] {
        if let Some(p) = usize::try_from(j + k).ok().and_then(|i| w.waves.get_mut(i)) {
            p.y += push * share;
        }
    }
}

/// Stirs up mud around `x`.
fn stir(w: &mut Water, x: f32, amount: f32, reach: f32) {
    let (a, b) = (((x - reach) / STEP).max(0.0) as usize, ((x + reach) / STEP) as usize);
    for s in w.silt.iter_mut().take(b + 1).skip(a) {
        *s = (*s + amount).min(1.0);
    }
}

/// How murky each stretch of water is when left alone: some pools clear, some brown, marsh water browner, snow melt clearer.
fn clarity(map: &Map, springs: usize) -> Vec<f32> {
    let seed = (map.seed % 1000) as f32;
    (0..springs)
        .map(|j| {
            let x = j as f32 * STEP;
            let n = ((x * 0.0011 + seed).sin() + (x * 0.0029 + seed * 1.7).sin() * 0.6) / 1.6;
            let [_, winter, _, marsh] = biome::weights(map, x);
            (0.3 + 0.35 * n + 0.3 * marsh - 0.2 * winter).clamp(0.0, 0.9)
        })
        .collect()
}

/// Mud spreads to the water next to it and slowly settles.
fn settle(silt: &mut [f32], clarity: &[f32], wet: &[bool], dt: f32) {
    let old = silt.to_vec();
    for j in 0..silt.len() {
        if !wet[j] {
            silt[j] = clarity[j];
            continue;
        }
        let side = |k: Option<usize>| k.filter(|&k| k < wet.len() && wet[k]).map_or(old[j], |k| old[k]);
        let spread = (side(j.checked_sub(1)) + side(Some(j + 1)) - 2.0 * old[j]) * (dt * 3.0).min(0.3);
        silt[j] = old[j] + spread + (clarity[j] - old[j]) * (dt / SETTLE_SECONDS);
    }
}

/// Moves the springs: each pulls on its neighbours, so a dent runs out as waves and bounces off the shores.
fn ripple(waves: &mut [Vec2], wet: &[bool], dt: f32) {
    let steps = 4;
    let h = dt / steps as f32;
    let mut heights = vec![0.0; waves.len()];
    for _ in 0..steps {
        for (y, p) in heights.iter_mut().zip(waves.iter()) {
            *y = p.x;
        }
        for (j, p) in waves.iter_mut().enumerate() {
            if !wet[j] {
                *p = Vec2::ZERO;
                continue;
            }
            let c2 = (WAVE_SPEED / STEP).powi(2);
            // A dry neighbour is a wall: the wave reflects.
            let side = |k: Option<usize>| k.filter(|&k| k < wet.len() && wet[k]).map_or(heights[j], |k| heights[k]);
            let a = c2 * (side(j.checked_sub(1)) + side(Some(j + 1)) - 2.0 * heights[j]) - RESTORE * heights[j] - DAMPING * p.y;
            p.y += a * h;
            p.x = (p.x + p.y * h).clamp(-MAX_WAVE, MAX_WAVE);
        }
    }
}

/// Something hits the water: a thin spout straight up, a crown thrown out to both sides, a puff of fine spray
/// and white water on the surface.
fn splash(w: &mut Water, at: Vec2, count: usize, speed: f32, ring: f32) {
    for k in 0..count {
        let (angle, v, size) = if k % 3 == 0 {
            (rand(-0.1, 0.1), speed * rand(0.55, 1.0), rand(1.0, 2.0))
        } else {
            let side = if fastrand::bool() { 1.0 } else { -1.0 };
            (side * rand(0.3, 0.85), speed * rand(0.2, 0.5), rand(1.2, 2.4))
        };
        let vel = Vec2::Y.rotate(Vec2::from_angle(angle)) * v;
        let pos = at + Vec2::new(rand(-1.5, 1.5), 0.5) + vel.normalize_or_zero() * rand(0.0, 3.0);
        add_drop(w, Drop { pos, vel, life: 3.0, size, solid: false, brown: false });
    }
    for _ in 0..(count / 5).max(1) {
        let life = rand(0.4, 0.8) * (0.7 + ring * 0.08);
        w.mist.push((at + Vec2::new(rand(-3.0, 3.0), rand(0.0, 4.0)), Vec2::new(rand(-25.0, 25.0), speed * rand(0.04, 0.14)), 2.0 + ring * 0.8, life, life));
    }
    foam(w, at.x, (ring * 0.12).min(1.0), 1 + (ring * 0.4) as isize);
    kick(w, at.x, -ring * 8.0);
    w.crowns.push((at, ring, 0.0));
}

fn crown_life(ring: f32) -> f32 {
    0.28 + ring * 0.035
}

/// Shins pushing through the water heap a low sheet of it up ahead of them, no loose drops.
fn wake(w: &mut Water, at: Vec2, run: f32) {
    w.crowns.push((at + Vec2::new(run.signum() * 5.0, 0.0), rand(1.4, 2.0), 0.0));
    foam(w, at.x, 0.12, 1);
    kick(w, at.x, -5.0);
}

fn add_drop(w: &mut Water, d: Drop) {
    if w.drops.len() >= MAX_DROPS {
        w.drops.remove(0);
    }
    w.drops.push(d);
}

fn foam(w: &mut Water, x: f32, amount: f32, reach: isize) {
    let j = (x / STEP).round() as isize;
    for k in -reach..=reach {
        if let Some(f) = usize::try_from(j + k).ok().and_then(|i| w.foam.get_mut(i)) {
            *f = (*f + amount * (1.0 - k.abs() as f32 / (reach + 1) as f32)).min(1.0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn water(
    mut commands: Commands,
    time: Res<Time>,
    sim: Res<Sim>,
    weather: Res<Weather>,
    cameras: Query<(&Transform, &Projection), With<MainCamera>>,
    mut events: MessageReader<SimEvent>,
    light: Res<Daylight>,
    mut state: Local<Water>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    (mut slices, mut air, soaked): (ResMut<Slices>, ResMut<Air>, Res<Biomes>),
) {
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    let map = &sim.0.map;
    let w = &mut *state;
    if w.shown.len() != sim.0.water.len() {
        w.shown = sim.0.water.clone();
    }
    let ease = (dt * 3.0).min(1.0);
    for (shown, &d) in w.shown.iter_mut().zip(&sim.0.water) {
        *shown += (d - *shown) * ease;
    }
    let depth = std::mem::take(&mut w.shown);
    let at = |x: f32| water_at(map, &depth, x);
    let springs = (map.width / STEP) as usize + 2;
    if w.waves.len() != springs {
        w.waves = vec![Vec2::ZERO; springs];
        w.clarity = clarity(map, springs);
        w.silt = w.clarity.clone();
        w.foam = vec![0.0; springs];
    }

    for SimEvent(event) in events.read() {
        match *event {
            Event::Shot { muzzle, .. } => w.lights.push((muzzle, 0.0, 1.2, 0.06)),
            Event::Explosion { pos, .. } => w.lights.push((pos, 0.0, 5.0, 0.5)),
            _ => {}
        }
        match *event {
            Event::Impact { pos, .. } => {
                if let Some(level) = at(pos.x).filter(|&l| pos.y <= l + 4.0) {
                    splash(w, Vec2::new(pos.x, level), 10, 380.0, 3.0);
                    stir(w, pos.x, 0.08, 10.0);
                }
            }
            Event::Explosion { pos, .. } => {
                let size = if let Event::Explosion { kind, .. } = *event { crate::blast::size(kind) } else { 2.1 };
                if let Some(level) = at(pos.x).filter(|&l| pos.y < l + 14.0 && l - map.ground_height(pos.x) > 14.0) {
                    let top = Vec2::new(pos.x, level);
                    if w.spouts.len() < 10 {
                        w.spouts.push(Spout::new(top, size));
                    }
                    splash(w, top, 60, 900.0 * size.sqrt(), 12.0);
                    foam(w, pos.x, 1.0, (9.0 * size) as isize);
                    kick(w, pos.x, -260.0 * size);
                    stir(w, pos.x, 0.8, 90.0 * size);
                    for s in sim.0.soldiers.iter().filter(|s| s.pos.distance(pos) < 170.0 * size) {
                        w.soaked.insert(s.id, 6.0);
                    }
                    continue;
                }
                // The nearest water within reach throws up a column.
                let near = (-12..=12).map(|k| pos.x + k as f32 * 20.0).filter_map(|x| at(x).map(|l| Vec2::new(x, l))).filter(|p| p.distance(pos) < 260.0).min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)));
                if let Some(p) = near {
                    splash(w, p, 70, 900.0, 9.0);
                    stir(w, p.x, 0.8, 90.0);
                }
                // The ice breaks once where a blast hits it: a burst of shards and a crack that stays. A later blast
                // on the same broken spot only throws up a few chips.
                let ice = (-6..=6).map(|k| pos.x + k as f32 * 20.0).filter_map(|x| ice_at(map, &depth, x).map(|l| Vec2::new(x, l))).filter(|p| p.distance(pos) < 140.0).min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)));
                if let Some(p) = ice {
                    let broken = w.cracks.iter().any(|c| (c.0.x - p.x).abs() < 60.0);
                    for _ in 0..if broken { 5 } else { 22 } {
                        let vel = Vec2::Y.rotate(Vec2::from_angle(rand(-0.9, 0.9))) * rand(120.0, 480.0);
                        w.shards.push((p + Vec2::new(rand(-10.0, 10.0), 1.0), vel, rand(0.0, PI), rand(0.6, 1.2)));
                    }
                    if !broken {
                        w.cracks.push((p, fastrand::u32(..)));
                        if w.cracks.len() > 40 {
                            w.cracks.remove(0);
                        }
                    }
                }
            }
            // A grenade that sinks before it goes off: a frag lifts a dome of water, a smoke fizzes out in steam,
            // a flash lights the pool from inside. All of them boil the water with bubbles.
            Event::Doused { pos, kind } => {
                let level = at(pos.x).unwrap_or(pos.y + 10.0);
                let top = Vec2::new(pos.x, level);
                for _ in 0..30 {
                    w.bubbles.push((pos + Vec2::new(rand(-14.0, 14.0), rand(0.0, 8.0)), rand(1.0, 3.0)));
                }
                // Every kind goes off with a poof: a pressure wave through the pool and water thrown up.
                match kind {
                    GrenadeKind::Frag => {
                        splash(w, top, 90, 1100.0, 12.0);
                        stir(w, pos.x, 0.9, 80.0);
                        w.lights.push((pos, 0.0, 2.0, 0.12));
                        w.bursts.push((pos, 0.0, 1.0));
                    }
                    GrenadeKind::Smoke => {
                        splash(w, top, 45, 700.0, 7.0);
                        w.bursts.push((pos, 0.0, 0.6));
                        for _ in 0..16 {
                            let life = rand(1.2, 2.6);
                            w.mist.push((top + Vec2::new(rand(-10.0, 10.0), rand(0.0, 6.0)), Vec2::new(rand(-15.0, 15.0), rand(25.0, 70.0)), rand(5.0, 10.0), life, life));
                        }
                        foam(w, pos.x, 0.8, 3);
                    }
                    GrenadeKind::Flash => {
                        splash(w, top, 45, 750.0, 7.0);
                        w.lights.push((pos, 0.0, 8.0, 0.35));
                        w.bursts.push((pos, 0.0, 0.8));
                    }
                }
            }
            _ => {}
        }
    }

    // Boots throw clumps back out of the mud.
    for s in sim.0.soldiers.iter().filter(|s| s.alive) {
        let sink = kickback_sim::movement::in_mud(map, s);
        if sink > 0.2 && s.vel.x.abs() > 40.0 && fastrand::f32() < s.vel.x.abs() * dt * 0.05 {
            for _ in 0..3 {
                if w.drops.len() < MAX_DROPS {
                    let vel = Vec2::new(-s.vel.x.signum() * rand(40.0, 140.0), rand(90.0, 220.0));
                    w.drops.push(Drop { pos: s.pos + Vec2::Y * 4.0, vel, life: 1.0, size: rand(1.2, 2.4), solid: false, brown: true });
                }
            }
        }
    }
    // A hand grenade landing in water throws up a small crown.
    w.dunked.retain(|id| sim.0.grenades.iter().any(|g| g.id == *id));
    for g in sim.0.grenades.iter().filter(|g| g.weapon.is_none()) {
        if let Some(l) = at(g.pos.x).filter(|&l| g.pos.y < l)
            && !w.dunked.contains(&g.id)
        {
            w.dunked.push(g.id);
            splash(w, Vec2::new(g.pos.x, l), 16, (g.vel.length() * 0.6).min(600.0), 3.5);
        }
    }
    // Soldiers kick up water as they run through it, and throw up a sheet when they land in it.
    for s in sim.0.soldiers.iter().filter(|s| s.alive) {
        let head = s.head_center();
        if at(head.x).is_some_and(|l| head.y < l) && fastrand::f32() < dt * 8.0 {
            w.bubbles.push((head + Vec2::new(rand(-4.0, 4.0), 4.0), 3.0));
        }
        let level = at(s.pos.x).filter(|&l| s.pos.y < l + 2.0);
        let was = w.wading.insert(s.id, level.is_some()).unwrap_or(false);
        let Some(level) = level else { continue };
        let at = Vec2::new(s.pos.x, level);
        // A body moving through the water heaps it up in front and leaves a trough behind.
        if s.vel.x.abs() > 20.0 {
            let ahead = s.vel.x.signum() * 10.0;
            let push = s.vel.x.abs() * dt * 0.5;
            kick(w, s.pos.x + ahead, push);
            kick(w, s.pos.x - ahead, -push);
        }
        // Boots and bodies churn the mud on the bottom.
        stir(w, s.pos.x, (s.vel.x.abs() * 0.004 + if s.prone { 0.3 } else { 0.0 }) * dt, 16.0);
        if !was && s.vel.y < -250.0 {
            splash(w, at, 40, (-s.vel.y).min(900.0) * 0.8, 6.0);
            stir(w, s.pos.x, 0.35, 24.0);
        } else if s.vel.x.abs() > 60.0 && fastrand::f32() < s.vel.x.abs() * dt * 0.04 {
            wake(w, at, s.vel.x);
        }
    }
    w.wading.retain(|id, _| sim.0.soldier(*id).is_some());
    // Water runs off whoever climbs out.
    for s in sim.0.soldiers.iter().filter(|s| s.alive) {
        if at(s.pos.x).is_some_and(|l| l - s.pos.y > 26.0) {
            w.soaked.insert(s.id, 7.0);
            continue;
        }
        let Some(left) = w.soaked.get_mut(&s.id).filter(|left| **left > 0.0) else { continue };
        *left -= dt;
        if fastrand::f32() < *left * 9.0 * dt {
            let from = s.pos + Vec2::new(rand(-7.0, 7.0), rand(6.0, 34.0));
            add_drop(w, Drop { pos: from, vel: Vec2::new(s.vel.x * 0.6 + rand(-12.0, 12.0), rand(-30.0, 10.0)), life: 2.0, size: rand(1.0, 1.9), solid: true, brown: false });
        }
    }
    // Rain: rings on the pools, tiny splashes on the ground and the roofs.
    let view = cameras.iter().next().and_then(|(tf, p)| match p {
        Projection::Orthographic(o) => Some((tf.translation.truncate() + o.area.min, tf.translation.truncate() + o.area.max)),
        _ => None,
    });
    if let Some((lo, hi)) = view
        && weather.rain > 0.02
    {
        let count = weather.rain * (hi.x - lo.x) * 0.12 * dt;
        let whole = count.floor() as usize + usize::from(fastrand::f32() < count.fract());
        for _ in 0..whole {
            let x = rand(lo.x, hi.x);
            if at(x).is_some() {
                kick(w, x, -4.0);
                continue;
            }
            let Some(hit) = map.raycast(Vec2::new(x, hi.y + 50.0), Vec2::new(x, lo.y - 50.0)) else { continue };
            for _ in 0..2 {
                if w.drops.len() >= MAX_DROPS {
                    break;
                }
                w.drops.push(Drop { pos: hit.point + Vec2::Y * 1.5, vel: Vec2::new(rand(-55.0, 55.0) + weather.wind * 40.0, rand(50.0, 120.0)), life: rand(0.15, 0.3), size: rand(1.0, 1.8), solid: false, brown: false });
            }
        }
    }

    let key = (map.seed, map.revision);
    if w.drips.0 != Some(key) {
        w.drips = (Some(key), drip_points(map));
    }
    if let Some((lo, hi)) = view {
        for &p in w.drips.1.iter().filter(|p| p.x > lo.x && p.x < hi.x && p.y > lo.y && p.y < hi.y + 200.0) {
            if fastrand::f32() < weather.rain * dt * 2.5 && w.drops.len() < MAX_DROPS {
                w.drops.push(Drop { pos: p, vel: Vec2::new(weather.wind * 10.0, -10.0), life: 4.0, size: rand(1.2, 1.9), solid: true, brown: false });
            }
        }
    }

    for l in &mut w.lights {
        l.1 += dt;
    }
    w.lights.retain(|l| l.1 < l.3 * 4.0);
    if w.lights.len() > 64 {
        let extra = w.lights.len() - 64;
        w.lights.drain(..extra);
    }
    let mut rings = Vec::new();
    let mut pops = Vec::new();
    w.drops.retain_mut(|d| {
        d.life -= dt;
        d.vel.y -= GRAVITY * dt;
        let next = d.pos + d.vel * dt;
        if d.solid && let Some(hit) = map.raycast(d.pos, next) {
            for _ in 0..2 {
                pops.push(Drop { pos: hit.point + Vec2::Y, vel: Vec2::new(rand(-40.0, 40.0), rand(40.0, 90.0)), life: 0.2, size: 1.1, solid: false, brown: false });
            }
            return false;
        }
        d.pos = next;
        let level = at(d.pos.x);
        let floor = level.unwrap_or_else(|| map.ground_height(d.pos.x));
        if d.vel.y < 0.0 && d.pos.y < floor {
            // A big drop falling back into the water kicks up a tiny spout of its own.
            if let Some(l) = level.filter(|_| !d.brown && d.size > 1.1 && d.vel.y < -220.0) {
                rings.push(d.pos.x);
                for _ in 0..2 {
                    pops.push(Drop { pos: Vec2::new(d.pos.x, l + 0.5), vel: Vec2::new(rand(-25.0, 25.0), rand(50.0, 110.0)), life: 3.0, size: d.size * 0.5, solid: false, brown: false });
                }
            }
            return false;
        }
        d.life > 0.0
    });
    for x in rings {
        kick(w, x, -3.0);
    }
    w.shards.retain_mut(|s| {
        s.1.y -= GRAVITY * dt;
        let next = s.0 + s.1 * dt;
        let floor = ice_at(map, &depth, next.x).unwrap_or_else(|| map.ground_height(next.x));
        if next.y < floor && s.1.y < 0.0 {
            s.1 = Vec2::new(s.1.x * 0.3, -s.1.y * 0.15);
            s.0.y = floor + 0.5;
        } else {
            s.0 = next;
        }
        s.2 += s.1.x * dt * 0.05;
        s.3 -= dt;
        s.3 > 0.0
    });
    w.bursts.retain_mut(|b| {
        b.1 += dt;
        b.1 < 0.4
    });
    w.crowns.retain_mut(|c| {
        c.2 += dt;
        c.2 < crown_life(c.1)
    });
    w.mist.retain_mut(|m| {
        m.0 += m.1 * dt;
        m.1 *= 1.0 - (dt * 3.0).min(1.0);
        m.2 += dt * 14.0;
        m.3 -= dt;
        m.3 > 0.0
    });
    let fell: Vec<(Vec2, f32)> = w.spouts.iter_mut().filter_map(|s| s.step(dt).then_some((s.at, s.size))).collect();
    w.spouts.retain(|s| !s.over());
    for (p, size) in fell {
        for side in [-26.0, 0.0, 26.0] {
            splash(w, p + Vec2::X * side * size, 8, 260.0, 4.5);
        }
        foam(w, p.x, 0.9, (8.0 * size) as isize);
        kick(w, p.x, -110.0 * size);
    }
    for (j, f) in w.foam.iter_mut().enumerate() {
        *f = if at(j as f32 * STEP).is_some() { (*f - dt * 0.5).max(0.0) } else { 0.0 };
    }
    w.drops.extend(pops);
    let wet: Vec<bool> = (0..w.waves.len()).map(|j| at(j as f32 * STEP).is_some()).collect();
    ripple(&mut w.waves, &wet, dt);
    settle(&mut w.silt, &w.clarity, &wet, dt);

    w.bubbles.retain_mut(|b| {
        b.0 += Vec2::new((t * 9.0 + b.0.y * 0.3).sin() * 12.0, 70.0) * dt;
        b.1 -= dt;
        b.1 > 0.0 && at(b.0.x).is_some_and(|l| b.0.y < l - 1.0)
    });

    let bright = 0.55 + 0.45 * light.day - 0.5 * light.night;
    air.0 = Vec4::new(weather.rain, light.day, weather.wind, 0.0);
    slices.0.clear();
    if let Some((lo, hi)) = view {
        slice(map, &depth, w, t, weather.rain, bright, lo.x - 60.0, hi.x + 60.0, &mut slices.0);
    }
    // Everything outside shines while it rains, and for a while after.
    let shine = view.map_or(0.0, |(lo, hi)| 0.7 * soaked.ground((lo.x + hi.x) * 0.5).wet).max(weather.rain);
    let (back, front) = build(map, &depth, w, shine, bright, view);
    w.shown = depth;
    // The water behind the ground, so the ground hides its edges. A thin veil of it in front of the soldiers,
    // so who wades in it is in it, with the drops and the wet edges.
    for (mesh, slot, z) in [(back, &mut w.mesh, z::TERRAIN - 0.9), (front, &mut w.front, z::SOLDIERS + 8.5)] {
        match slot {
            Some(handle) => {
                meshes.insert(handle.id(), mesh).ok();
            }
            None => {
                let handle = meshes.add(mesh);
                commands.spawn((Mesh2d(handle.clone()), MeshMaterial2d(materials.add(ColorMaterial::default())), Transform::from_xyz(0.0, 0.0, z)));
                *slot = Some(handle);
            }
        }
    }
}

#[derive(Default)]
struct Quads {
    pos: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Quads {
    fn quad(&mut self, p: [Vec2; 4], c: [Vec4; 4]) {
        let base = self.pos.len() as u32;
        for (p, c) in p.iter().zip(c) {
            self.pos.push([p.x, p.y, 0.0]);
            self.col.push(c.to_array());
        }
        self.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// The haze over this part of the map, which the water mirrors.
fn haze(map: &Map, x: f32) -> Vec3 {
    biome::weights(map, x).iter().zip(FOG).map(|(&k, c)| c * k).sum()
}

/// Cuts all open water between `x0` and `x1` into slices.
#[allow(clippy::too_many_arguments)]
fn slice(map: &Map, depth: &[f32], w: &Water, t: f32, rain: f32, bright: f32, x0: f32, x1: f32, out: &mut Vec<Slice>) {
    let step = map.ground_step;
    let wet = |i: usize| depth[i] >= SHOWS && !frozen(map, i as f32 * step);
    let mut i = 0;
    while i < depth.len() {
        if !wet(i) {
            i += 1;
            continue;
        }
        let first = i;
        while i < depth.len() && wet(i) {
            i += 1;
        }
        let last = i - 1;
        // Past its last wet column the water runs on at the same height to where the bank comes up.
        let height = |k: usize| map.ground[k.clamp(first, last)] + depth[k.clamp(first, last)];
        let line = |x: f32| {
            let f = (x / step).clamp(0.0, (depth.len() - 1) as f32);
            let k = (f as usize).min(depth.len() - 2);
            height(k) + (height(k + 1) - height(k)) * (f - k as f32)
        };
        let deep = |x: f32| line(x) - map.ground_height(x);
        let shore = |k: usize, way: f32| {
            let mut x = k as f32 * step;
            while deep(x) > 0.0 && (x - k as f32 * step).abs() < step {
                x += way;
            }
            x.clamp(0.0, map.width)
        };
        let (a, b) = (shore(first, -1.0), shore(last, 1.0));
        if b < x0 - 90.0 || a > x1 + 90.0 {
            continue;
        }
        let mut cut = |x: f32| {
            let d = deep(x).max(0.0);
            let j = (x / STEP) as usize;
            let part = |list: &[f32]| list.get(j).copied().unwrap_or(0.0) * (1.0 - (x / STEP).fract()) + list.get(j + 1).copied().unwrap_or(0.0) * (x / STEP).fract();
            // Calm in the shallows and at the shores.
            let wave = surface(x, t, 1.0 + rain * 1.5, &w.waves) * (d / 12.0).clamp(0.0, 1.0);
            let edge = (x - a).min(b - x);
            let far = ((b - a) * 0.016).min(5.0) * (edge / 24.0).clamp(0.0, 1.0);
            let line = line(x) + wave;
            out.push(Slice {
                x,
                line,
                far: line - wave * 0.8 + far,
                bed: map.ground_height(x),
                sky: haze(map, x) * bright,
                mud: part(&w.silt),
                foam: part(&w.foam),
                full: (d / 2.0).clamp(0.0, 1.0),
            });
        };
        let mut x = ((a.max(x0) / STEP).ceil()) * STEP;
        if a >= x0 {
            cut(a);
        }
        while x < b.min(x1) {
            cut(x);
            x += STEP;
        }
        if b <= x1 {
            cut(b);
        }
    }
}

/// The ice behind the ground, and what goes in front of the soldiers. `bright` scales the mirrored sky with the time of day.
#[allow(clippy::too_many_arguments)]
fn build(map: &Map, depth: &[f32], w: &Water, shine: f32, bright: f32, view: Option<(Vec2, Vec2)>) -> (Mesh, Mesh) {
    let mut back_quads = Quads::default();
    let mut front_quads = Quads::default();
    let mut quad = |p: [Vec2; 4], c: [Vec4; 4]| back_quads.quad(p, c);
    let mut front = |p: [Vec2; 4], c: [Vec4; 4]| front_quads.quad(p, c);
    let (lo, hi) = view.unwrap_or((Vec2::splat(-1e9), Vec2::splat(1e9)));
    let lit = |p: Vec2| w.lights.iter().map(|&(at, age, power, last)| power * (-age / last).exp() * (-at.distance(p) / 260.0).exp()).sum::<f32>().min(3.0);
    let flash = Vec4::new(1.0, 0.62, 0.3, 0.0);
    // What the surface mirrors: the haze over this part of the map.
    let sky = |x: f32| haze(map, x) * bright;
    let step = map.ground_step;
    let first = ((lo.x / step).floor().max(0.0)) as usize;
    let last = ((hi.x / step).ceil() as usize + 1).min(depth.len() - 1);
    for i in first..last {
        let (d0, d1) = (depth[i], depth[i + 1]);
        if d0.max(d1) < SHOWS {
            continue;
        }
        let (h0, h1) = (map.ground[i], map.ground[i + 1]);
        // A wet column next to a dry one holds its own water line up to the shore.
        let (s0, s1) = match (d0 >= SHOWS, d1 >= SHOWS) {
            (true, true) => (h0 + d0, h1 + d1),
            (true, false) => (h0 + d0, h0 + d0),
            _ => (h1 + d1, h1 + d1),
        };
        let x0 = i as f32 * step;
        let mirror = sky(x0);
        if !frozen(map, x0) {
            continue;
        }
        let parts = (step / STEP).ceil() as usize;
        for k in 0..parts {
            let (mut x, mut nx) = (x0 + step * k as f32 / parts as f32, x0 + step * (k + 1) as f32 / parts as f32);
            let f = |x: f32| (x - x0) / step;
            let ground = |x: f32| h0 + (h1 - h0) * f(x);
            let level = |x: f32| s0 + (s1 - s0) * f(x);
            let (da, db) = (level(x) - ground(x), level(nx) - ground(nx));
            if da.max(db) <= 0.3 {
                continue;
            }
            // Ends the slice where the ground comes up out of the water, so every layer meets the bank there.
            let shore = x + (nx - x) * da / (da - db);
            if da < 0.0 {
                x = shore;
            } else if db < 0.0 {
                nx = shore;
            }
            let (dep0, dep1) = ((level(x) - ground(x)).max(0.0), (level(nx) - ground(nx)).max(0.0));
            // Winter water is a flat sheet of ice: pale at the top, dark blue below, with a glassy rim.
            let (y0, y1) = (level(x), level(nx));
            let (b0, b1) = (ground(x).min(y0), ground(nx).min(y1));
            let pale = (mirror * 0.55 + Vec3::new(0.05, 0.1, 0.14) * bright).extend(0.93);
            let dark = Vec4::new(0.008, 0.02, 0.035, 0.97);
            let body = |b: f32, y: f32| pale.lerp(dark, ((y - b) / 26.0).clamp(0.0, 1.0));
            quad([Vec2::new(x, b0), Vec2::new(nx, b1), Vec2::new(nx, y1), Vec2::new(x, y0)], [body(b0, y0), body(b1, y1), pale, pale]);
            // A hard glassy top edge, and slanted glints where the sheet catches the sky.
            let rim = (mirror * 1.5 + Vec3::new(0.08, 0.1, 0.12)).extend(0.85);
            quad([Vec2::new(x, y0 - 0.8), Vec2::new(nx, y1 - 0.8), Vec2::new(nx, y1 + 0.6), Vec2::new(x, y0 + 0.6)], [rim; 4]);
            let glint = (x / 70.0).fract();
            if glint < 0.25 && dep0.min(dep1) > 5.0 {
                let g = (mirror * 1.4 + Vec3::splat(0.08)).extend(0.22);
                let h = (dep0 * 0.7).min(12.0);
                quad([Vec2::new(x, y0 - 2.0 - h), Vec2::new(nx, y1 - 2.0 - h), Vec2::new(nx + h * 0.6, y1 - 2.0), Vec2::new(x + h * 0.6, y0 - 2.0)], [g.with_w(0.0), g.with_w(0.0), g, g]);
            }
        }
    }
    // Wet tops of the ground, roofs and ledges catch the sky.
    if shine > 0.05 {
        for s in map.segments.iter().filter(|s| s.normal.y > 0.6 && s.a.x.max(s.b.x) > lo.x && s.a.x.min(s.b.x) < hi.x && s.a.y < hi.y && s.a.y > lo.y - 100.0) {
            if water_at(map, depth, (s.a.x + s.b.x) * 0.5).is_some_and(|l| s.a.y.max(s.b.y) < l) {
                continue;
            }
            let wet = (sky(s.a.x) * 1.3).extend(0.25 * shine);
            let d = -s.normal * 1.6;
            let (wa, wb) = (wet + flash * lit(s.a) * 0.35, wet + flash * lit(s.b) * 0.35);
            front([s.a + d, s.b + d, s.b, s.a], [wa.with_w(0.0), wb.with_w(0.0), wb, wa]);
        }
    }
    // Mud in front of the soldiers, so their feet sink into it.
    let first_col = ((lo.x / step).floor().max(0.0)) as usize;
    let last_col = ((hi.x / step).ceil() as usize + 1).min(map.mud.len() - 1);
    for i in first_col..last_col {
        let (m0, m1) = (map.mud[i], map.mud[i + 1]);
        if m0.max(m1) < 0.3 || water_at(map, depth, i as f32 * step).is_some() {
            continue;
        }
        let x0 = i as f32 * step;
        let parts = (step / STEP).ceil() as usize;
        for k in 0..parts {
            let (x, nx) = (x0 + step * k as f32 / parts as f32, x0 + step * (k + 1) as f32 / parts as f32);
            let (g0, g1) = (map.ground_height(x), map.ground_height(nx));
            let (d0, d1) = (map.mud_at(x), map.mud_at(nx));
            // Lumpy, not a flat sheet.
            let lump = |x: f32| (x * 0.31).sin() * 0.5 + (x * 0.83).sin() * 0.3;
            let (t0, t1) = (g0 + d0 + lump(x) * (d0 / 10.0), g1 + d1 + lump(nx) * (d1 / 10.0));
            let top = |d: f32| MUD_HIGH.with_w(MUD_HIGH.w * (d / 2.0).clamp(0.0, 1.0));
            let low = |d: f32| MUD_LOW.with_w(MUD_LOW.w * (d / 2.0).clamp(0.0, 1.0));
            front([Vec2::new(x, g0 - 1.0), Vec2::new(nx, g1 - 1.0), Vec2::new(nx, t1), Vec2::new(x, t0)], [low(d0), low(d1), top(d1), top(d0)]);
            // A wet shine on top.
            let shine = |d: f32| (sky(x) * 0.7).extend(0.35 * (d / 3.0).clamp(0.0, 1.0));
            front([Vec2::new(x, t0 - 0.8), Vec2::new(nx, t1 - 0.8), Vec2::new(nx, t1 + 0.3), Vec2::new(x, t0 + 0.3)], [shine(d0), shine(d1), shine(d1), shine(d0)]);
        }
    }
    for s in &w.spouts {
        s.draw(|p| sky(p.x) * 1.15 + Vec3::splat(0.13 * bright) + Vec3::splat(flash.truncate().element_sum() / 3.0) * lit(p) * 0.06, &mut front);
    }
    for d in &w.drops {
        let drop = if d.brown { MUD_HIGH.with_w(0.95) } else { (sky(d.pos.x) * 1.4 + Vec3::splat(0.08)).extend(0.65) };
        let along = d.vel.normalize_or(Vec2::Y) * (d.size + d.vel.length() * (if d.brown { 0.004 } else { 0.0035 }));
        let side = along.perp().normalize_or_zero() * d.size * 0.55;
        let c = drop.with_w(drop.w * (d.life * 4.0).min(1.0));
        // Round at its head, with a tail that thins out.
        let head = d.pos + along * 0.45;
        front([d.pos - along * 1.3, head - side, d.pos + along, head + side], [c.with_w(0.0), c, (c * 1.25).with_w(c.w), c]);
    }
    // A crown: thin tongues of water fan out round the hole and fall back. A hard hit then throws a jet up the middle
    // as the hole closes.
    let mut tongue = |path: [(Vec2, f32, f32); 4], c: Vec3| {
        for k in 0..3 {
            let ((a, wa, fa), (b, wb, fb)) = (path[k], path[k + 1]);
            let n = (b - a).normalize_or(Vec2::Y).perp();
            let (ca, cb) = (c * (0.8 + 0.12 * k as f32), c * (0.92 + 0.12 * k as f32));
            front([a - n * wa, b - n * wb, b, a], [ca.extend(0.0), cb.extend(0.0), cb.extend(fb), ca.extend(fa)]);
            front([a, b, b + n * wb, a + n * wa], [ca.extend(fa), cb.extend(fb), cb.extend(0.0), ca.extend(0.0)]);
        }
    };
    for &(p, ring, age) in &w.crowns {
        let t = age / crown_life(ring);
        let water = sky(p.x) * 0.85 + Vec3::splat(0.18 * bright);
        let height = ring * 10.0 * (PI * t.powf(0.55)).sin().max(0.0);
        let fade = (1.0 - t).powf(0.7);
        for i in 0..7 {
            let lean = i as f32 / 3.0 - 1.0 + 0.16 * (p.x * 0.7 + i as f32 * 2.4).sin();
            let tall = height * (1.0 - 0.45 * lean.abs()) * (0.75 + 0.35 * (p.x * 1.3 + i as f32 * 4.1).sin());
            let wide = ring * (0.5 + 0.35 * t) * 0.9;
            let at = |s: f32| p + Vec2::new(lean * ring * (1.0 + (2.0 + 5.0 * t) * s.powf(1.3)), tall * s * (1.6 - 0.6 * s) - 1.0);
            tongue([(at(0.0), wide, 0.2 * fade), (at(0.4), wide * 0.8, 0.5 * fade), (at(0.75), wide * 0.55, 0.6 * fade), (at(1.0), wide * 0.2, 0.0)], water);
        }
        if ring >= 5.0 && t > 0.3 {
            let jt = (t - 0.3) / 0.7;
            let top = ring * 12.0 * (PI * jt).sin();
            let at = |s: f32| p + Vec2::Y * top * s;
            let f = 0.65 * (1.0 - jt);
            tongue([(at(0.0), 4.5, f * 0.4), (at(0.4), 3.4, f), (at(0.8), 2.6, f), (at(1.0), 1.6, 0.0)], water);
        }
    }
    // A pressure wave: a pale ring that races out from the grenade and fades, kept under the water line.
    for &(p, age, power) in &w.bursts {
        let level = water_at(map, depth, p.x).unwrap_or(p.y + 20.0);
        let k = age / 0.4;
        let r = 6.0 + 60.0 * power * k.sqrt();
        let c = (sky(p.x) * 1.4 + Vec3::splat(0.1)).extend(0.45 * (1.0 - k) * power.min(1.0));
        let rim = c.with_w(0.0);
        // A soft flash of churned water, kept between the pool floor and its top.
        let clip = |q: Vec2| Vec2::new(q.x, q.y.min(level - 0.5).max(map.ground_height(q.x) + 0.5));
        for j in 0..16 {
            let (a, b) = (Vec2::from_angle(j as f32 * PI / 8.0), Vec2::from_angle((j + 1) as f32 * PI / 8.0));
            front([clip(p), clip(p + a * r), clip(p + b * r), clip(p)], [c, rim, rim, c]);
        }
    }
    for &(p, seed) in &w.cracks {
        let Some(level) = ice_at(map, depth, p.x) else { continue };
        let deep = level - map.ground_height(p.x);
        let white = (sky(p.x) * 1.3 + Vec3::splat(0.06)).extend(0.3);
        let mut rng = fastrand::Rng::with_seed(seed as u64);
        for _ in 0..4 {
            let dir = Vec2::from_angle(rng.f32() * (PI - 0.8) + PI + 0.4);
            let end = Vec2::new(p.x, level - 1.0) + dir * (6.0 + rng.f32() * 14.0).min(deep / dir.y.abs().max(0.2));
            let side = dir.perp() * 0.3;
            let start = Vec2::new(p.x, level - 1.0);
            quad([start - side, end - side, end + side, start + side], [white, white.with_w(0.15), white.with_w(0.15), white]);
        }
    }
    for &(p, _, turn, left) in &w.shards {
        let c = (sky(p.x) * 1.6 + Vec3::new(0.08, 0.1, 0.12)).extend(0.85 * left.min(1.0));
        let (x, y) = (Vec2::from_angle(turn) * 1.4, Vec2::from_angle(turn).perp() * 0.7);
        front([p - x - y, p + x - y * 0.4, p + x + y, p - x * 0.6 + y], [c; 4]);
    }
    for &(p, _, r, left, life) in &w.mist {
        let c = (sky(p.x) * 1.5 + Vec3::splat(0.05)).extend(0.22 * left / life);
        let rim = c.with_w(0.0);
        for k in 0..8 {
            let (a, b) = (Vec2::from_angle(k as f32 * PI / 4.0) * r, Vec2::from_angle((k + 1) as f32 * PI / 4.0) * r);
            front([p, p + a, p + b, p], [c, rim, rim, c]);
        }
    }
    for &(p, left) in &w.bubbles {
        let bubble = (sky(p.x) * 1.3).extend(0.45);
        let r = 1.2 + (3.0 - left) * 0.4;
        let c = bubble.with_w(bubble.w * left.min(1.0));
        front([p + Vec2::new(-r, 0.0), p + Vec2::new(0.0, -r), p + Vec2::new(r, 0.0), p + Vec2::new(0.0, r)], [c; 4]);
    }
    (back_quads.mesh(), front_quads.mesh())
}
