use bevy::prelude::*;
use kickback_sim::{TICK_HZ, biome, weather};

use crate::{Sim, camera::MainCamera};

/// The weather where the camera is. See `kickback_sim::weather`.
#[derive(Resource, Default, Deref, PartialEq)]
pub struct Weather(pub weather::Weather);

/// The map's biomes and the weather of each, so shaders can blend them per pixel like `kickback_sim::biome`.
/// 0..3: the share of each biome (autumn, winter, steppe, marsh) in the end, middle and centre bands.
/// 3: where the middle and the centre bands start, the blend width and the map width.
/// 4: the width of a column, then the front on its way: its x, how dark it is and the lightning in it.
/// From `FALLS`: rain, snow, dust and fog in columns across the map. From `LIES`: how wet the ground is, the fresh snow
/// on it, gloom and wind in the same columns.
#[derive(Resource, Deref, PartialEq)]
pub struct Biomes(pub [Vec4; SHADED]);

impl Default for Biomes {
    fn default() -> Biomes {
        Biomes([Vec4::ZERO; SHADED])
    }
}

/// Must match `across` in the shaders.
const COLUMNS: usize = 24;
const FALLS: usize = 5;
const LIES: usize = FALLS + COLUMNS;
pub const SHADED: usize = LIES + COLUMNS;

impl Biomes {
    /// What lies on the ground at `x`: how wet it is and how much fresh snow.
    pub fn ground(&self, x: f32) -> weather::Ground {
        let f = (x / self.0[4].x.max(1.0)).clamp(0.0, COLUMNS as f32 - 1.001);
        let i = f as usize;
        let v = self.0[LIES + i].lerp(self.0[LIES + i + 1], f.fract());
        weather::Ground { wet: v.x, snow: v.y }
    }
}

/// How hard it blows at `x` now, about 0.1 to 1.4. Gusts roll over the field with the wind, to the right.
pub fn gust(wind: f32, x: f32, t: f32) -> f32 {
    let roll = (t * 0.9 - x * 0.0021).sin() * 0.5 + (t * 2.3 - x * 0.0047 + 1.3).sin() * 0.3 + (t * 0.31 - x * 0.0008 + 4.0).sin() * 0.4;
    0.12 + (0.15 + wind) * (0.75 + 0.45 * roll)
}

pub struct WeatherPlugin;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Weather>().init_resource::<Biomes>().init_resource::<Daylight>().add_systems(PreUpdate, (update, time_of_day));
    }
}

/// How dark the night round is. The shaders divide `Daylight::night` by it.
pub const DARKEST: f32 = 0.62;

/// The time of day this round, eased: day 1 is noon, night `DARKEST` is midnight, dawn 1 is sunrise. All 0 is dusk.
#[derive(Resource, Default, Clone, Copy, PartialEq)]
pub struct Daylight {
    pub day: f32,
    pub night: f32,
    pub dawn: f32,
}

impl Daylight {
    pub(crate) fn mix(self, dusk: Vec3, day: Vec3, night: Vec3, dawn: Vec3) -> Vec3 {
        dusk + (day - dusk) * self.day + (night - dusk) * (self.night / DARKEST).min(1.0) + (dawn - dusk) * self.dawn
    }

    /// How much it is dusk, 0 to 1. The dawn counts half.
    pub fn dusk(self) -> f32 {
        (1.0 - self.day.max(self.night / DARKEST).max(0.5 * self.dawn)).clamp(0.0, 1.0)
    }

    /// The light of the low sun, or of the moon. The rim on soldiers, ground and window sills takes it.
    pub fn sun(self) -> Vec3 {
        self.mix(vec3(1.25, 0.62, 0.3), vec3(1.45, 1.35, 1.15), vec3(0.48, 0.63, 0.95), vec3(1.35, 0.72, 0.62))
    }

    /// The light of the open sky on the side away from the sun.
    pub fn sky(self) -> Vec3 {
        self.mix(vec3(0.2, 0.22, 0.3), vec3(0.4, 0.5, 0.68), vec3(0.1, 0.135, 0.21), vec3(0.3, 0.27, 0.42))
    }
}

// Each round plays at another time of day, see `weather::hour`.
fn time_of_day(sim: Res<Sim>, time: Res<Time>, mut light: ResMut<Daylight>, mut eased: Local<Option<Daylight>>, mut start: Local<Option<u64>>) {
    let (day, night, dawn) = [(0.0, DARKEST, 0.0), (0.0, 0.0, 0.0), (0.0, 0.0, 1.0), (1.0, 0.0, 0.0)][weather::hour(&sim.0)];
    let mut wanted = Daylight { day, night, dawn };
    if let Some(h) = &sim.0.horde {
        wanted = crate::horde::light(h);
    }
    if sim.0.drill.is_some() {
        wanted = crate::drill::light();
    }
    // The farm starts in its own light at once.
    if start.replace(sim.0.map.seed) != Some(sim.0.map.seed) && sim.0.scripted() {
        *eased = None;
    }
    let now = eased.get_or_insert(wanted);
    let Daylight { day, night, dawn } = wanted;
    now.day.smooth_nudge(&day, 0.8, time.delta_secs());
    now.night.smooth_nudge(&night, 0.8, time.delta_secs());
    now.dawn.smooth_nudge(&dawn, 0.8, time.delta_secs());
    // Skips tiny steps, so the backdrop materials are not rewritten every frame.
    if (now.day - light.day).abs() > 2e-3 || (now.night - light.night).abs() > 2e-3 || (now.dawn - light.dawn).abs() > 2e-3 {
        *light = *now;
    }
}

/// The ground columns are worked out again this often.
const GROUND_SECONDS: f32 = 0.4;

fn update(
    sim: Res<Sim>,
    time: Res<Time>,
    camera: Query<&Transform, With<MainCamera>>,
    mut now: ResMut<Weather>,
    mut biomes: ResMut<Biomes>,
    mut start: Local<Option<u64>>,
    (mut soaked, mut lies, mut due): (Local<f32>, Local<[weather::Ground; COLUMNS]>, Local<f32>),
) {
    let map = &sim.0.map;
    let t = sim.0.tick as f32 / TICK_HZ as f32;
    let x = camera.iter().next().map_or(map.width * 0.5, |tf| tf.translation.x);
    let fresh = start.replace(map.seed) != Some(map.seed);
    let wide = map.width / (COLUMNS - 1) as f32;
    let scripted = sim.0.horde.as_deref().map(crate::horde::sky).or_else(|| sim.0.drill.as_ref().map(|_| crate::drill::sky()));
    let skies: [weather::Weather; COLUMNS];
    let mut front = Vec4::new(wide, 0.0, 0.0, 0.0);
    *due -= time.delta_secs();
    if let Some(to) = scripted {
        let k = if fresh { 1.0 } else { 1.0 - (-0.35 * time.delta_secs()).exp() };
        let ease = |a: f32, b: f32| a + (b - a) * k;
        let w = &now.0;
        let next = weather::Weather { rain: ease(w.rain, to.rain), snow: ease(w.snow, to.snow), fog: ease(w.fog, to.fog), gloom: ease(w.gloom, to.gloom), wind: ease(w.wind, to.wind), ..to };
        // Its ground gets wet over some seconds of rain and dries slower after it.
        let rate = if next.rain > *soaked { 0.12 } else { 0.03 };
        *soaked = if fresh { next.rain } else { *soaked + (next.rain - *soaked) * (rate * time.delta_secs()).min(1.0) };
        *lies = [weather::Ground { wet: *soaked, snow: 0.3 * next.snow }; COLUMNS];
        skies = [next; COLUMNS];
        now.set_if_neq(Weather(next));
    } else {
        skies = std::array::from_fn(|k| weather::air(map, t, k as f32 * wide));
        if fresh || *due <= 0.0 {
            *due = GROUND_SECONDS;
            *lies = std::array::from_fn(|k| weather::ground(map, t, k as f32 * wide));
        }
        let here = weather::at(map, t, x);
        if let Some(f) = weather::front(map, t, x) {
            let dark = (f.to.gloom * 1.5 + 0.35 * f.to.harsh()).min(1.0);
            // It rises out of the haze.
            let near = ((weather::WARNING - f.left) / 5.0).clamp(0.0, 1.0) * ((f.left + weather::PASSED) / 25.0).clamp(0.0, 1.0);
            front = Vec4::new(wide, f.x, dark * near, here.flash);
        }
        now.set_if_neq(Weather(here));
    }
    let share = |b: biome::Biome| Vec4::from_array(std::array::from_fn(|k| (biome::ALL[k] == b) as u8 as f32));
    let [end, middle, centre] = biome::bands(map).map(share);
    // One mood for each map: the outer bands lean toward the look of the centre. Snow keeps its own land.
    let lean = |s: Vec4| if s.y + centre.y > 0.0 { s } else { s.lerp(centre, 0.45) };
    let (end, middle) = (lean(end), lean(middle));
    let mut out = Biomes::default();
    out.0[..5].copy_from_slice(&[
        end,
        middle,
        centre,
        {
            let [middle, centre, width] = biome::span(map);
            Vec4::new(middle, centre, biome::BLEND, width)
        },
        front,
    ]);
    // In small steps, so the materials are not written again while nothing changes.
    let step = |v: Vec4| (v * 250.0).round() / 250.0;
    for (k, w) in skies.iter().enumerate() {
        out.0[FALLS + k] = step(Vec4::new(w.rain, w.snow, w.dust, w.fog));
        out.0[LIES + k] = step(Vec4::new(lies[k].wet, lies[k].snow, w.gloom, w.wind));
    }
    biomes.set_if_neq(out);
}
