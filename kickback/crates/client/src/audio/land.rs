//! What never stops: wind, crickets, frogs, fire, the war beyond the hills, water at a shore, and rain on whatever it
//! falls on: open ground, roofs, leaves, a pond, or the steel over your head.

use super::{
    studio::{Made, Recipe, recording},
    *,
};
use crate::voice::{OPEN, Rank};

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Layer {
    Wind,
    Night,
    Marsh,
    Fire,
    Battle,
    /// Low and slow, under a fight.
    Tension,
    Rain,
    Roof,
    Leaves,
    /// The dead on the farm, as one voice.
    Crowd,
}

pub(super) const LAYERS: [Layer; 10] = [Layer::Wind, Layer::Night, Layer::Marsh, Layer::Fire, Layer::Battle, Layer::Tension, Layer::Rain, Layer::Roof, Layer::Leaves, Layer::Crowd];

/// The volume of a layer now.
#[derive(Component)]
pub(super) struct Level(f32);

/// The end of a loop runs into its start over this long.
const JOIN: f32 = 0.7;

pub(super) fn recipes(list: &mut Vec<Recipe>) {
    for layer in LAYERS {
        list.push(Box::new(move |rng: &mut Rng| Made::Bed(layer, make(rng, layer))));
    }
}

pub(super) fn lay(commands: &mut Commands, heard: &mut Assets<Heard>, layer: Layer, bytes: Vec<u8>) {
    let space = Space { inner: layer == Layer::Tension, looped: true, rank: Rank::Ground, live: Some(&OPEN[layer as usize]), ..Space::CLEAR };
    let bed = heard.add(Heard { source: AudioSource { bytes: bytes.into() }, space });
    commands.spawn((layer, Level(0.0), AudioPlayer(bed), PlaybackSettings::ONCE.with_volume(Volume::SILENT)));
}

/// Moves each layer toward how loud it is here and now, and the ears back from deafness.
#[allow(clippy::too_many_arguments)]
pub(super) fn beds(
    sim: Res<Sim>,
    #[cfg(feature = "menu")] menu: Res<crate::menu::MenuOpen>,
    #[cfg(feature = "fx")] (blazes, trees, scene_fires): (Res<crate::fixtures::Blazes>, Res<crate::fixtures::TreeFires>, Res<crate::fixtures::SceneFires>),
    camera: Single<&Transform, With<MainCamera>>,
    (weather, daylight): (Res<Weather>, Res<Daylight>),
    settings: Res<Settings>,
    time: Res<Time<Real>>,
    (sup, me): (Res<Suppression>, Res<LocalPlayer>),
    mut scene: ResMut<Scene>,
    // How much roof is over the ear, eased.
    mut shelter: Local<f32>,
    mut beds: Query<(&Layer, &mut Level, &mut AudioSink)>,
) {
    let dt = time.delta_secs();
    let map = &sim.0.map;
    let ear = camera.translation.truncate();
    let scene = &mut *scene;
    scene.hush = (scene.hush - dt / 9.0).max(0.0);
    scene.deaf = (scene.deaf - dt / DEAF_SECONDS).max(0.0);
    // Bullets close by dull the rest of the world.
    EARS.set(settings.sound, scene.deaf.max(0.4 * sup.level));
    scene.fires.retain_mut(|f| {
        f.1 -= dt;
        f.1 > 0.0
    });
    let [autumn, winter, steppe, marsh] = biome::weights(map, ear.x);
    let dark = (1.0 - daylight.day - 0.5 * daylight.dawn).clamp(0.15, 1.0);
    let calm = (1.0 - 0.85 * scene.hush) * (1.0 - weather.rain);
    let fire = scene.fires.iter().map(|(p, left)| (1.0 - p.distance(ear) / 1100.0).max(0.0) * (left / 8.0).min(1.0)).fold(0.0f32, f32::max);
    // Barrels and wrecks burn all round, but softer than a fallen house.
    #[cfg(feature = "fx")]
    let fire = blazes.0.iter().copied().chain(trees.0.iter().map(|f| f.at)).chain(scene_fires.0.iter().map(|f| f.at)).map(|p| 0.6 * (1.0 - p.distance(ear) / 620.0).max(0.0)).fold(fire, f32::max);
    #[cfg(feature = "menu")]
    let fighting = !menu.0;
    #[cfg(not(feature = "menu"))]
    let fighting = true;

    let hurt = sim.0.soldier(me.0).filter(|s| s.alive).map_or(0.0, |s| (1.0 - s.health / kickback_sim::MAX_HEALTH).max(0.0));
    let danger = (0.5 * scene.hush + 0.5 * sup.level + 0.4 * hurt).min(1.0);
    let goal = if indoors(map, ear) { 1.0 } else { 0.0 };
    let over = *shelter + (goal - *shelter) * (dt * 5.0).min(1.0);
    *shelter = over;
    let out = 1.0 - 0.5 * over;
    // Under the eaves the rain on the roof is heard from outside too.
    let eaves = map.backdrops.iter().map(|(lo, hi)| ear.distance(ear.clamp(*lo, *hi))).fold(f32::MAX, f32::min);
    let eaves = (1.0 - eaves / 420.0).max(0.0);
    let (_, woods) = mix::around(map, ear);
    let rain = weather.rain;

    // Far away it is a hum in the ground, close by one hears the throats.
    let dead = || sim.0.horde.iter().flat_map(|h| &h.dead).map(|z| z.pos.distance(ear));
    let crowd = (dead().map(|d| (-d / 520.0).exp()).sum::<f32>() / 22.0).min(1.0).powf(0.6);
    let clear = 380.0 + 7000.0 * (-dead().fold(f32::MAX, f32::min) / 420.0).exp();

    let goal = |layer: Layer| match layer {
        Layer::Wind => (0.1 + 0.3 * winter + 0.26 * steppe + 0.25 * weather.wind) * out,
        Layer::Night => (0.8 * autumn + steppe) * dark * calm * 0.2 * out,
        Layer::Marsh => marsh * (0.4 + 0.6 * dark) * calm * 0.32 * out,
        Layer::Fire => fire * 0.7,
        Layer::Battle if fighting && sim.0.horde.is_none() => 0.3 * out,
        Layer::Battle => 0.0,
        Layer::Tension if fighting => (0.05 + 0.3 * danger) * settings.music,
        Layer::Tension => 0.0,
        Layer::Rain => rain * 0.42 * out,
        Layer::Roof => rain * (0.5 * over).max(0.2 * eaves),
        Layer::Leaves => rain * woods * 0.45 * out,
        Layer::Crowd => 0.62 * crowd * (1.0 - 0.3 * over),
    };
    for (layer, mut level, mut sink) in &mut beds {
        level.0 += (goal(*layer) - level.0) * (dt * 1.6).min(1.0);
        sink.set_volume(Volume::Linear(level.0));
        // A silent loop costs as much to mix as a loud one.
        if level.0 < 0.001 { sink.pause() } else { sink.play() }
        // Walls keep out the high notes of what is outside, not of what falls on them.
        let inside = matches!(*layer, Layer::Roof | Layer::Tension);
        let bright = if *layer == Layer::Crowd { clear } else { 20000.0 };
        mix::open(*layer as usize, if inside { 20000.0 } else { bright * (-3.0 * over).exp() });
    }
}

/// A loop without a seam: its last `JOIN` seconds fade into its first.
fn round(mut b: Vec<f32>, peak: f32) -> Vec<f32> {
    let join = idx(JOIN);
    let n = b.len() - join;
    for i in 0..join {
        let k = i as f32 / join as f32;
        b[i] = b[i] * k.sqrt() + b[n + i] * (1.0 - k).sqrt();
    }
    b.truncate(n);
    let max = b.iter().fold(1e-6f32, |m, x| m.max(x.abs()));
    b.iter_mut().for_each(|x| *x *= peak / max);
    b
}

/// Drops that fall anywhere in the loop: each a click through its own band.
fn drops(b: &mut [f32], rng: &mut Rng, per_second: f32, (low, high): (f32, f32), q: f32, decay: f32, amp: f32) {
    let len = b.len() as f32 / SR;
    for _ in 0..(per_second * len) as usize {
        let t = rng.f32() * len;
        let mut hit = Biquad::new(Pass::Band, low + (high - low) * rng.f32(), q);
        let loud = amp * (0.25 + 0.75 * rng.f32().powi(2));
        noise(b, rng, t, loud, 0.0002, decay, |x| hit.run(x));
    }
}

/// Steady noise through one band. `sway` is how much it swells and sinks, in whole swings of the loop.
#[allow(clippy::too_many_arguments)]
fn hiss(b: &mut [f32], rng: &mut Rng, pass: Pass, freq: f32, q: f32, amp: f32, sway: f32, swings: f32) {
    let mut band = Biquad::new(pass, freq, q);
    let n = b.len() as f32;
    let at = rng.f32() * TAU;
    for (j, x) in b.iter_mut().enumerate() {
        let u = j as f32 / n;
        let swell = 1.0 - sway + sway * (0.5 + 0.3 * (TAU * swings * u + at).sin() + 0.2 * (TAU * swings * 2.7 * u).sin());
        *x += band.run(rng.f32() * 2.0 - 1.0) * amp * swell;
    }
}

pub(super) fn make(rng: &mut Rng, layer: Layer) -> Vec<f32> {
    let recorded: Option<&[u8]> = match layer {
        Layer::Wind => Some(include_bytes!("../../sounds/bed_wind.ogg")),
        Layer::Night => Some(include_bytes!("../../sounds/bed_night.ogg")),
        Layer::Marsh => Some(include_bytes!("../../sounds/bed_marsh.ogg")),
        Layer::Fire => Some(include_bytes!("../../sounds/bed_fire.ogg")),
        Layer::Battle => Some(include_bytes!("../../sounds/bed_battle.ogg")),
        Layer::Tension => Some(include_bytes!("../../sounds/bed_tension.ogg")),
        _ => None,
    };
    if let Some(file) = recorded {
        return recording(file, 1.0);
    }
    let seconds = if layer == Layer::Crowd { 8.0 } else { 4.5 };
    let mut b = vec![0.0; idx(seconds + JOIN)];
    let len = seconds + JOIN;
    match layer {
        Layer::Rain => {
            hiss(&mut b, rng, Pass::Band, 5200.0, 0.4, 0.55, 0.2, 2.0);
            hiss(&mut b, rng, Pass::Band, 1500.0, 0.5, 0.18, 0.3, 3.0);
            drops(&mut b, rng, 120.0, (1300.0, 3600.0), 0.9, 0.003, 1.3);
        }
        Layer::Roof => {
            // Tiles over your head: a dense drumming with the hollow of the attic in it.
            drops(&mut b, rng, 190.0, (420.0, 1500.0), 1.8, 0.0055, 1.6);
            drops(&mut b, rng, 40.0, (240.0, 520.0), 1.6, 0.013, 2.2);
            hiss(&mut b, rng, Pass::Low, 480.0, 0.7, 0.5, 0.3, 3.0);
        }
        Layer::Leaves => {
            hiss(&mut b, rng, Pass::Band, 2900.0, 0.5, 0.3, 0.5, 3.0);
            drops(&mut b, rng, 95.0, (1700.0, 3300.0), 0.8, 0.007, 1.2);
            drops(&mut b, rng, 14.0, (650.0, 1200.0), 1.0, 0.012, 1.8);
        }
        Layer::Crowd => {
            // Many throats, each with its own tone, that never breathe together.
            for _ in 0..26 {
                let (from, long) = (rng.f32() * (len - 1.6), 1.0 + 1.6 * rng.f32());
                let (tone, bend, loud) = (52.0 + 75.0 * rng.f32(), rng.f32() * 0.4 - 0.25, 0.3 + 0.7 * rng.f32());
                let mut throat = Biquad::new(Pass::Band, 330.0 + 260.0 * rng.f32(), 2.2);
                let mut mouth = Biquad::new(Pass::Band, 850.0 + 500.0 * rng.f32(), 2.6);
                let (mut phase, rough) = (rng.f32(), 21.0 + 12.0 * rng.f32());
                for (j, x) in b[idx(from)..].iter_mut().take(idx(long)).enumerate() {
                    let (t, k) = (j as f32 / SR, j as f32 / SR / long);
                    phase = (phase + tone * (1.0 + bend * k) / SR).fract();
                    let voice = (phase * 2.0 - 1.0) * (0.6 + 0.4 * (t * rough * TAU).sin()) + (rng.f32() * 2.0 - 1.0) * 0.4;
                    *x += (throat.run(voice) * 1.5 + mouth.run(voice) * 0.5) * (k / 0.3).min(1.0) * ((1.0 - k) / 0.4).min(1.0) * loud;
                }
            }
            // Feet in the grass.
            hiss(&mut b, rng, Pass::Band, 700.0, 0.5, 0.12, 0.7, 5.0);
            hiss(&mut b, rng, Pass::Low, 150.0, 0.7, 0.35, 0.5, 3.0);
        }
        _ => {}
    }
    round(b, 0.75)
}
