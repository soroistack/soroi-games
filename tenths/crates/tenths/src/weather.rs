//! The weather on the screen: how grey the sky is, how wet the road looks, what falls, and which lamps are on. What the
//! wheels feel comes from `tenths_sim::weather`; this only shows it.

use std::sync::Mutex;

use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{TextureFormat, Extent3d, Origin3d, ShaderType, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect};
use bevy::render::renderer::RenderQueue;
use bevy::render::texture::GpuImage;
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};
use tenths_sim::car::HZ;
use tenths_sim::ground::Land;
use tenths_sim::make::Make;
use tenths_sim::track::{Node, Surface, Track};
use tenths_sim::weather::{Chart, Skies, Weather};

use crate::cabin::Sight;
use crate::camera::Eye;
use crate::game::{Screen, Seat, Seen};
use crate::garage::NAMES;
use crate::library::Library;
use crate::livery::LAMPS;
use crate::moments::storm;
use crate::noise::smoothstep;
use crate::settings::Settings;
use crate::sound::Loud;
use crate::synth::{Kind, Strike};
use crate::sky::{FACE, LEVELS, Lid, MOODS, SKY_SIZE, picture};
use crate::textures;
use crate::world::{Floods, Heads, Now};

pub struct WeatherPlugin;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Air>().init_resource::<Brush>().add_systems(PostUpdate, (dress, roar).before(TransformSystems::Propagate));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .init_resource::<Wet>()
            .add_systems(ExtractSchedule, carry)
            .add_systems(Render, paint.in_set(RenderSystems::PrepareResources));
    }
}

/// As a person says it.
pub fn title(weather: Weather) -> &'static str {
    match weather {
        Weather::Clear => "Clear",
        Weather::Clouds => "Clouds",
        Weather::Shower => "Shower",
        Weather::Rain => "Rain",
        Weather::Storm => "Thunder",
        Weather::Fog => "Fog",
        Weather::Snow => "Snow",
        Weather::Wind => "Wind",
    }
}

/// The times of day to choose from, as places in the `MOODS`.
pub const TIMES: [(usize, &str); 6] = [(7, "Sunrise"), (1, "Morning"), (0, "Noon"), (2, "Golden hour"), (4, "Dusk"), (5, "Night")];

/// The name of a track with the weather on it. A challenge says first what is different.
pub fn name(track: &Track) -> String {
    let place = place(track);
    track.twist.map_or(place.clone(), |t| format!("{}, {place}", t.title()))
}

/// The same without the twist.
pub fn place(track: &Track) -> String {
    let name = match track.weather {
        Some(weather) => format!("{}, {}", track.name, title(weather).to_lowercase()),
        None => track.name.clone(),
    };
    match NAMES.iter().enumerate().find(|(car, _)| track.make != Make::Usual && Make::of(*car) == track.make) {
        Some((_, car)) => format!("{name}, {car}"),
        None => name,
    }
}

/// The next one of a list, where nothing at all comes before the first.
pub fn turn<T: Copy + PartialEq>(now: Option<T>, all: &[T], by: isize) -> Option<T> {
    let at = now.and_then(|n| all.iter().position(|a| *a == n)).map_or(0, |i| i + 1) as isize;
    let next = (at + by).rem_euclid(all.len() as isize + 1) as usize;
    next.checked_sub(1).map(|i| all[i])
}

/// How bright the lid of clouds is.
pub fn tone(weather: Weather) -> f32 {
    match weather {
        Weather::Clear | Weather::Clouds | Weather::Wind => 1.0,
        Weather::Shower => 0.72,
        Weather::Rain => 0.80,
        Weather::Storm => 0.62,
        Weather::Fog => 1.05,
        Weather::Snow => 1.15,
    }
}

/// The weather in view, right now.
#[derive(Resource, Default)]
pub struct Air {
    pub kind: Option<Weather>,
    pub sky: Skies,
    /// Seconds since the start of the race in view.
    pub seconds: f32,
    /// Where a flash is, and how bright.
    pub flash: Vec4,
    pub luck: f32,
    /// How much of a roof is over the first car.
    pub roof: f32,
    /// A storm that only shows in the sky: when it breaks and in which direction.
    pub front: Option<(f64, f64)>,
    /// A bolt that struck just now, and the side it is on.
    struck: Option<(f32, f32)>,
}

impl Air {
    pub fn gloom(&self) -> f32 {
        self.sky.gloom as f32
    }

    /// How much of the sun gets through.
    pub fn shine(&self) -> f32 {
        1.0 - smoothstep(0.30, 0.92, self.gloom())
    }

    pub fn wind(&self) -> Vec3 {
        self.sky.wind.as_vec3()
    }

    /// The step the race in view is at. The menu has a clock of its own.
    pub fn look(&mut self, library: &Library, screen: Screen, seats: &Query<(&Seat, &Seen)>, now: &Now, time: &Time) {
        let Some(entry) = library.current() else { return };
        let race = matches!(screen, Screen::Race | Screen::Party | Screen::Replay | Screen::Lesson);
        let tick = seats.iter().min_by_key(|(s, _)| s.no).filter(|_| race).map_or(time.elapsed_secs_f64() * HZ as f64, |(_, seen)| seen.tick.max(0.0));
        let before = self.seconds as f64;
        self.kind = entry.track.weather;
        self.sky = entry.track.skies(tick);
        self.seconds = (tick / HZ as f64) as f32;
        self.struck = None;
        let mood = &MOODS[now.mood];
        if self.kind.is_none() {
            self.sky.film = mood.wet as f64;
            self.sky.fill = mood.wet as f64 * 0.62;
        }
        self.flash = Vec4::ZERO;
        let second = tick / HZ as f64;
        let front = self.front.filter(|_| race).map(|f| storm(f, second));
        if let Some((dark, _)) = front {
            self.sky.gloom = self.sky.gloom.max(dark);
        }
        for bolt in self.kind.into_iter().flat_map(|w| w.bolts(entry.track.seed, second)).chain(front.into_iter().flat_map(|f| f.1)) {
            let t = (second - bolt.at) as f32;
            if t >= 0.0 && before < bolt.at && second - before < 0.5 {
                let to = Vec3::new(bolt.yaw.cos() as f32, 0.0, bolt.yaw.sin() as f32);
                let side = seats.iter().find(|(s, _)| s.no == 0).map_or(0.0, |(_, seen)| (seen.rot * Vec3::X).dot(to));
                self.struck = Some((bolt.far as f32, side));
            }
            if !(0.0..0.9).contains(&t) {
                continue;
            }
            // It flickers two or three times.
            let beat = [(0.0, 1.0), (0.11, 0.55), (0.23, 0.80)].iter().map(|(at, size)| if t < *at { 0.0 } else { size * (-(t - at) * 13.0).exp() }).fold(0.0, f32::max);
            let hard = beat * (1.0 - 0.6 * smoothstep(400.0, 2400.0, bolt.far as f32));
            if hard > self.flash.w {
                self.flash = Vec3::new(bolt.yaw.cos() as f32, 0.0, bolt.yaw.sin() as f32).extend(hard);
                self.luck = (bolt.seed % 1000) as f32;
            }
        }
    }
}

/// Everything a surface needs to know about the weather and the lamps around it.
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct Weathering {
    /// Film, puddles, how dry the line is, snow.
    pub road: Vec4,
    /// Rain, falling snow, gloom, how bright the street lamps are.
    pub fall: Vec4,
    pub beam: Vec4,
    pub wind: Vec4,
    /// Place, where it goes and its up side, for up to four cars. The first w tells whether the lamps are on, the
    /// second how bright the tail lamps are.
    pub cars: [Vec4; 12],
    /// The nearest lamps along the road and over the stands.
    pub lamps: [Vec4; 8],
}

impl Weathering {
    /// `under` says of each car how much it is under a roof, where the head lamps are on by day too.
    pub fn new(air: &Air, now: &Now, heads: &Heads, floods: &Floods, seats: &Query<(&Seat, &Seen)>, under: [f32; 4]) -> Weathering {
        let sky = &air.sky;
        let on = smoothstep(4.5, 5.6, now.lamps);
        let mut out = Weathering {
            road: Vec4::new(sky.film as f32, sky.fill as f32, sky.dry as f32, sky.cover as f32),
            fall: Vec4::new(sky.rain as f32, sky.snow as f32, sky.gloom as f32, on),
            wind: if air.kind.is_some() { air.wind().extend(0.0) } else { Vec4::ZERO },
            ..default()
        };
        let mut middle = Vec3::ZERO;
        for (seat, seen) in seats.iter().filter(|(s, _)| s.no < 4) {
            if seat.no == 0 {
                middle = seen.pos + seen.rot * Vec3::NEG_Z * 24.0;
                let lamps = LAMPS[seat.livery.lamps as usize].1;
                // By day the eye hardly sees them.
                let dark = match MOODS[now.mood].bright {
                    b if b < 0.2 => 0.90,
                    b if b < 0.3 => 0.38,
                    _ => 0.15,
                };
                // Grey tar takes the warmth out of a white lamp, and the pool of light would look like fog.
                out.beam = Vec4::new(lamps.red, lamps.green * 0.90, lamps.blue * 0.72, dark.lerp(1.5, under[0]));
            }
            let on = on.max(under[seat.no]);
            out.cars[seat.no * 3] = seen.pos.extend(on);
            // How much red the tail lamps throw on the road.
            let red = if seen.brake {
                0.16 + now.lamps * 0.09
            } else if now.lamps > 1.0 {
                now.lamps * 0.012
            } else {
                0.0
            };
            out.cars[seat.no * 3 + 1] = (seen.rot * Vec3::NEG_Z).extend(red);
            out.cars[seat.no * 3 + 2] = (seen.rot * Vec3::Y).extend(0.0);
        }
        if on > 0.0 {
            let mut near: Vec<Vec3> = heads.0.iter().chain(&floods.0).copied().filter(|h| h.distance_squared(middle) < 170.0 * 170.0).collect();
            near.sort_by(|a, b| a.distance_squared(middle).total_cmp(&b.distance_squared(middle)));
            for (lamp, head) in out.lamps.iter_mut().zip(near) {
                *lamp = head.extend(on);
            }
        }
        out
    }
}

/// For the pass over the finished picture: mirrors in the wet, fog and drops on the lens.
#[derive(Component, Clone, Copy, Default, ShaderType, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct Mist {
    /// How wet the road is, rain, snow, seconds.
    pub road: Vec4,
    /// Fog per metre, how high it reaches, how much of it is in banks, gloom.
    pub fog: Vec4,
    pub sun: Vec4,
    pub sun_dir: Vec4,
    pub flash: Vec4,
    /// Drops on the lens, how far they have run, speed of the car.
    pub drops: Vec4,
    pub wind: Vec4,
    pub beam: Vec4,
    pub cars: [Vec4; 12],
    pub lamps: [Vec4; 8],
}

/// How much each car is under a roof. It comes and goes softly.
pub fn under_roofs(under: &mut [f32; 4], dt: f32, track: Option<&Track>, seats: &Query<(&Seat, &Seen)>) {
    let track = track.filter(|t| t.nodes.iter().any(|n| n.roof));
    for (seat, seen) in seats.iter().filter(|(s, _)| s.no < 4) {
        let away = |n: &&Node| n.pos.as_vec3().distance_squared(seen.pos);
        let near = track.and_then(|t| t.nodes.iter().min_by(|a, b| away(a).total_cmp(&away(b))));
        let want = near.map_or(0.0, |n| n.roof as i32 as f32);
        let now = under[seat.no] + (want - under[seat.no]) * (1.0 - (-dt * 7.0).exp());
        under[seat.no] = if now < 0.01 { 0.0 } else { now };
    }
}

/// Gives every camera the pass when there is something for it to do.
fn dress(
    mut commands: Commands,
    air: Res<Air>,
    now: Res<Now>,
    (heads, floods): (Option<Res<Heads>>, Res<Floods>),
    (screen, sight): (Res<State<Screen>>, Res<Sight>),
    (library, settings): (Res<Library>, Res<Settings>),
    time: Res<Time>,
    seats: Query<(&Seat, &Seen)>,
    eyes: Query<(Entity, &Eye)>,
    mut run: Local<f32>,
    mut wet: Local<f32>,
) {
    let (Some(heads), sky) = (heads, &air.sky) else { return };
    let race = matches!(screen.get(), Screen::Race | Screen::Party | Screen::Lesson);
    let speed = seats.iter().find(|(s, _)| s.no == 0).map_or(0.0, |(_, seen)| seen.speed);
    let dt = time.delta_secs();
    *run += speed * dt;
    // Drops stay on the lens for a while.
    let falls = if race && !sight.dry() { (sky.rain as f32 * 1.1).min(1.0) } else { 0.0 };
    *wet += (falls - *wet) * (1.0 - (-dt * if falls > *wet { 1.2 } else { 0.45 }).exp());
    // The salt lake is a mirror in any weather.
    let film = (sky.film as f32).max(if library.current().is_some_and(|e| e.track.ground.land == Land::Salt) { 0.03 } else { 0.0 });
    let film = if settings.graphics().mirror == 1 { film } else { 0.0 };
    let has = *screen.get() != Screen::Garage && (film > 0.02 || sky.fog > 0.0 || sky.rain > 0.0 || *wet > 0.01);
    let all = Weathering::new(&air, &now, &heads, &floods, &seats, [0.0; 4]);
    let thick = match air.kind {
        Some(Weather::Fog) => 0.0150,
        _ => 0.0,
    } * sky.fog as f32
        + sky.rain as f32 * 0.0022
        + sky.snow as f32 * 0.0042
        + if air.kind.is_some() { sky.fog as f32 * 0.0035 } else { 0.0 };
    // From high above there is far more air in between.
    let thick = thick * if matches!(screen.get(), Screen::Menu | Screen::Lobby | Screen::Challenge) { 0.28 } else { 1.0 };
    let mist = Mist {
        road: Vec4::new(film, sky.rain as f32, sky.snow as f32, air.seconds % 3600.0),
        fog: Vec4::new(thick, 26.0, if air.kind == Some(Weather::Fog) { 1.0 } else { 0.0 }, sky.gloom as f32),
        sun: Vec4::new(now.sun.red, now.sun.green, now.sun.blue, air.shine()),
        sun_dir: now.sun_dir.extend(0.0),
        flash: air.flash,
        drops: Vec4::new(if sight.dry() { 0.0 } else { *wet }, *run % 4000.0, speed, 0.0),
        wind: air.wind().extend(0.0),
        beam: all.beam,
        cars: all.cars,
        lamps: all.lamps,
    };
    for (e, _) in &eyes {
        if has {
            commands.entity(e).insert(mist);
        } else {
            commands.entity(e).remove::<Mist>();
        }
    }
}

/// The sound comes after the light, as late as the bolt is far.
fn roar(air: Res<Air>, mut loud: MessageWriter<Loud>) {
    if let Some((far, pan)) = air.struck {
        loud.write(Loud(Strike { kind: Kind::Thunder(far), loud: 1.0 / (1.0 + far / 1300.0), wait: far / 340.0, pan }));
    }
}

/// How near the land comes to this edge of the road: 1 where it meets it, 0 beside a bridge.
fn verge(track: &Track, n: &Node, side: f64) -> f64 {
    let edge = n.at(side * n.half, 0.0);
    let out = edge + n.right() * side;
    let gap = edge.y - track.ground.high(out.x, out.z);
    if n.road && n.up.y > 0.85 { (1.0 - (gap - 0.9) / 1.2).clamp(0.0, 1.0) } else { 0.0 }
}

/// Where water stands on the road and where tyres run, a row for each metre. The wheels read the same numbers. Blue is the
/// dirt that the land leaves along the edges.
pub fn puddles(track: &Track) -> Image {
    let chart = Chart::new(track);
    // Wheels carry the dirt of a loose road onto the tar, further out of it than into it.
    let mut spilt = vec![0.0f64; track.nodes.len()];
    let loose = |n: &Node| matches!(n.skin, Surface::Dirt | Surface::Gravel | Surface::Ice);
    let mut lay = |order: &mut dyn Iterator<Item = usize>, reach: f64| {
        let mut last: Option<usize> = None;
        for i in order {
            last = if loose(&track.nodes[i]) { Some(i) } else { last };
            let far = last.map_or(reach, |l| track.nodes[l].pos.distance(track.nodes[i].pos));
            spilt[i] = spilt[i].max(1.0 - far / reach);
        }
    };
    lay(&mut (0..track.nodes.len()), 26.0);
    lay(&mut (0..track.nodes.len()).rev(), 7.0);
    let row = |i: usize| -> Vec<u8> {
        let n = &track.nodes[i];
        let dirt = [verge(track, n, -1.0), verge(track, n, 1.0)];
        let cells = chart.cells[i * Chart::WIDE..][..Chart::WIDE].iter().enumerate();
        cells
            .flat_map(|(c, cell)| {
                let x = (c as f64 + 0.5 - Chart::WIDE as f64 / 2.0) * Chart::CELL;
                let rim = (1.0 - (n.half - x.abs()) / 3.4).clamp(0.0, 1.0);
                [cell[0], cell[1], ((rim * dirt[(x > 0.0) as usize]).max(spilt[i]) * 255.0) as u8, 255]
            })
            .collect()
    };
    let (mut data, mut rows, mut far) = (row(0), 1, 0.0);
    for i in 1..track.nodes.len() {
        far += track.nodes[i].pos.distance(track.nodes[i - 1].pos);
        while (rows as f64) < far + 0.5 {
            data.extend(row(i));
            rows += 1;
        }
    }
    let mut image = picture((Chart::WIDE, rows), 1, TextureFormat::Rgba8Unorm, data, 1);
    // The land reads its soft patches with the same sampler.
    image.sampler = textures::soft();
    image
}

/// The pictures of a sky that can get grey, and how grey they are.
pub struct Skin {
    pub lid: Lid,
    pub images: [Handle<Image>; 3],
    pub at: f32,
}

/// Pictures that are on their way to the graphics card.
#[derive(Resource, Default)]
pub struct Brush(Mutex<Option<([AssetId<Image>; 3], [Vec<u8>; 3])>>);

impl Brush {
    pub fn paint(&mut self, skin: &mut Skin, gloom: f32) {
        if (skin.at - gloom).abs() > 0.02 {
            skin.at = gloom;
            *self.0.get_mut().unwrap() = Some((skin.images.each_ref().map(Handle::id), skin.lid.mixed(gloom)));
        }
    }
}

#[derive(Resource, Default)]
struct Wet(Option<([AssetId<Image>; 3], [Vec<u8>; 3])>);

fn carry(mut world: ResMut<MainWorld>, mut wet: ResMut<Wet>) {
    if let Some(new) = world.resource_mut::<Brush>().0.get_mut().unwrap().take() {
        wet.0 = Some(new);
    }
}

/// Writes over the pictures in place, so nothing that uses them has to be made anew.
fn paint(mut wet: ResMut<Wet>, images: Res<RenderAssets<GpuImage>>, queue: Res<RenderQueue>) {
    let Some((ids, bytes)) = &wet.0 else { return };
    let [Some(air), Some(dull), Some(shiny)] = ids.map(|id| images.get(id)) else { return };
    let write = |image: &GpuImage, level: u32, face: u32, (w, h): (usize, usize), data: &[u8]| {
        queue.write_texture(
            TexelCopyTextureInfo { texture: &image.texture, mip_level: level, origin: Origin3d { x: 0, y: 0, z: face }, aspect: TextureAspect::All },
            data,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w as u32 * 8), rows_per_image: Some(h as u32) },
            Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        );
    };
    write(air, 0, 0, SKY_SIZE, &bytes[0]);
    for (image, size, levels, data) in [(dull, 16, 1, &bytes[1]), (shiny, FACE, LEVELS, &bytes[2])] {
        let mut from = 0;
        for face in 0..6 {
            for level in 0..levels {
                let side = size >> level;
                let count = side * side * 8;
                write(image, level as u32, face, (side, side), &data[from..from + count]);
                from += count;
            }
        }
    }
    wet.0 = None;
}
