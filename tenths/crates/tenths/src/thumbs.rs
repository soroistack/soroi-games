//! Small pictures of whole tracks with the land they lie on, drawn on a thread without the graphics card.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, VertexAttributeValues};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use tenths_sim::ground::{Kind, Land};
use tenths_sim::track::Track;

use crate::field;
use crate::hud::{INK, night};
use crate::noise::{fbm2, rows, smoothstep};
use crate::parcel::Drawn;
use crate::parts::MARK;
use crate::shape::Shape;
use crate::shot::Shot;
use crate::sky::{LANTERN, MOODS, NIGHT};
use crate::{road, scenery, world};

/// Twice as fine as it is shown on a usual screen.
const SIZE: UVec2 = UVec2::new(464, 208);
/// So many points make one of the picture, each way.
const FINE: usize = 2;

#[derive(Resource)]
pub struct Thumbs {
    /// By the name of the track. None while it is on the way.
    all: HashMap<String, Option<Handle<Image>>>,
    queue: VecDeque<Arc<Track>>,
    busy: bool,
    send: Sender<(String, Drawn)>,
    incoming: Mutex<Receiver<(String, Drawn)>>,
}

impl Default for Thumbs {
    fn default() -> Thumbs {
        let (send, incoming) = channel();
        Thumbs { all: HashMap::new(), queue: VecDeque::new(), busy: false, send, incoming: Mutex::new(incoming) }
    }
}

impl Thumbs {
    pub fn get(&self, track: &Track) -> Option<Handle<Image>> {
        self.all.get(track.base()).cloned().flatten()
    }

    /// Draws the track once, when its turn comes.
    pub fn ask(&mut self, track: &Arc<Track>) {
        if !self.all.contains_key(track.base()) {
            self.all.insert(track.base().to_string(), None);
            self.queue.push_back(track.clone());
        }
    }
}

/// Takes what is ready and starts the next one. One at a time leaves the processor to the game.
fn arrive(mut thumbs: ResMut<Thumbs>, mut images: ResMut<Assets<Image>>, shot: Option<Res<Shot>>) {
    // Only what really changes may wake up those who look at the pictures.
    let quiet = thumbs.bypass_change_detection();
    let mut new = false;
    loop {
        if !quiet.busy && let Some(track) = quiet.queue.pop_front() {
            quiet.busy = true;
            let send = quiet.send.clone();
            crate::threads::errands(1, |track: Arc<Track>| (track.base().to_string(), Drawn(draw(&track))), vec![track], move |made| {
                // Nobody listens any more once the game closes.
                let _ = send.send(made);
            });
        }
        // Pictures for a film do not wait for the clock of the machine.
        let wait = quiet.busy && shot.as_ref().is_some_and(|s| s.waits());
        let incoming = quiet.incoming.get_mut().unwrap();
        let Some((name, image)) = (if wait { incoming.recv().ok() } else { incoming.try_recv().ok() }) else { break };
        quiet.busy = false;
        quiet.all.insert(name, Some(images.add(image.0)));
        new = true;
    }
    if new {
        thumbs.set_changed();
    }
}

pub struct ThumbsPlugin;

impl Plugin for ThumbsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Thumbs>().add_systems(PreUpdate, arrive);
    }
}

/// Looks down at an angle from far away: right, up, and how near.
struct View {
    turn: Vec2,
    tilt: Vec2,
    scale: f32,
    middle: Vec2,
    size: Vec2,
}

impl View {
    /// The side from which the road fills the picture best.
    fn of(road: &[Vec3], size: Vec2) -> View {
        let mut best: Option<View> = None;
        for i in 0..24 {
            let mut view = View { turn: Vec2::from_angle(i as f32 * std::f32::consts::TAU / 24.0), tilt: Vec2::from_angle(0.74), scale: 1.0, middle: Vec2::ZERO, size };
            let (lo, hi) = road.iter().map(|p| view.see(*p).truncate()).fold((Vec2::MAX, Vec2::MIN), |(a, b), p| (a.min(p), b.max(p)));
            view.scale = (size * Vec2::new(0.84, 0.76) / (hi - lo).max(Vec2::ONE)).min_element().min(1.3 * FINE as f32);
            view.middle = (lo + hi) / 2.0;
            if best.as_ref().is_none_or(|b| view.scale > b.scale) {
                best = Some(view);
            }
        }
        best.expect("there are sides")
    }

    fn see(&self, p: Vec3) -> Vec3 {
        let q = self.around(p);
        Vec3::new(q.x, q.y * self.tilt.x - q.z * self.tilt.y, q.y * self.tilt.y + q.z * self.tilt.x)
    }

    /// Turned around the upright only.
    fn around(&self, p: Vec3) -> Vec3 {
        Vec3::new(p.x * self.turn.x + p.z * self.turn.y, p.y, p.z * self.turn.x - p.x * self.turn.y)
    }

    fn back(&self, x: f32, z: f32) -> Vec2 {
        Vec2::new(x * self.turn.x - z * self.turn.y, x * self.turn.y + z * self.turn.x)
    }

    /// Places in the picture, from its top left corner.
    fn place(&self, p: Vec3) -> Vec3 {
        let q = self.see(p);
        Vec3::new((q.x - self.middle.x) * self.scale + self.size.x / 2.0, (self.middle.y - q.y) * self.scale + self.size.y / 2.0, q.z)
    }
}

struct Light {
    sun: Vec3,
    color: Vec3,
    sky: Vec3,
}

impl Light {
    fn of(mood: usize) -> Light {
        let sun = MOODS[mood].sun_dir();
        if mood == NIGHT || mood == LANTERN {
            return Light { sun, color: Vec3::new(0.16, 0.21, 0.32), sky: Vec3::new(0.10, 0.13, 0.21) };
        }
        let low = smoothstep(0.52, 0.06, sun.y);
        let grey = if MOODS[mood].name == "rain" { 0.55 } else { 1.0 };
        Light {
            // A low sun still shows the shape of the land.
            sun: sun.with_y(sun.y.max(0.20)).normalize(),
            color: Vec3::new(3.1, 2.85, 2.45).lerp(Vec3::new(3.7, 2.05, 1.05), low) * grey,
            sky: Vec3::new(0.62, 0.76, 0.95).lerp(Vec3::new(0.58, 0.50, 0.66), low),
        }
    }

    fn on(&self, color: Vec3, normal: Vec3, dark: f32) -> Vec3 {
        color * (self.color * normal.dot(self.sun).max(0.0) * (1.0 - dark) + self.sky * (0.72 + 0.28 * normal.y))
    }
}

/// From light to what a screen shows.
fn shown(light: Vec3) -> Vec3 {
    (Vec3::ONE - (-light * 1.25).exp()).max(Vec3::ZERO).powf(1.0 / 2.2)
}

/// The colour of the land at a place, like the shader of the game has it.
fn soil(land: Land, p: Vec2, high: f32, flat: f32, away: f32) -> Vec3 {
    let v = |r: f32, g: f32, b: f32| Vec3::new(r, g, b);
    let (wide, small) = (fbm2(p / 46.0, 3), fbm2(p / 9.0, 2));
    let mix = smoothstep(0.30, 0.70, wide * 0.7 + small * 0.3);
    let rough = smoothstep(0.10, 0.30, 1.0 - flat + (small - 0.5) * 0.12);
    let sand = |tone: Vec3, plants: Vec3, up: f32| tone.lerp(plants, smoothstep(up * 0.5, up, high + (small - 0.5) * 1.4));
    let tone = match land {
        Land::Coast => {
            let plants = v(0.055, 0.085, 0.022).lerp(v(0.13, 0.135, 0.045), mix);
            sand(v(0.42, 0.35, 0.25), plants, 2.6).lerp(v(0.29, 0.25, 0.20).lerp(v(0.47, 0.43, 0.36), small), rough)
        }
        Land::Timber | Land::Airfield => {
            let plants = v(0.040, 0.082, 0.020).lerp(v(0.105, 0.125, 0.038), mix);
            plants.lerp(v(0.17, 0.165, 0.15), rough)
        }
        Land::Alps => {
            let plants = v(0.040, 0.088, 0.018).lerp(v(0.105, 0.145, 0.034), mix);
            let stone = v(0.13, 0.13, 0.135).lerp(v(0.27, 0.265, 0.26), small);
            plants.lerp(stone, rough.max(smoothstep(70.0, 100.0, high))).lerp(v(0.78, 0.82, 0.88), smoothstep(105.0, 135.0, high + small * 24.0) * flat)
        }
        Land::Canyon | Land::Gorge => {
            let layers = (high * 0.42 + wide * 5.0).sin() * 0.5 + 0.5;
            let stone = v(0.34, 0.095, 0.040).lerp(v(0.62, 0.30, 0.155), layers);
            v(0.44, 0.215, 0.105).lerp(v(0.53, 0.30, 0.165), mix).lerp(stone, rough)
        }
        Land::Autumn => {
            let plants = v(0.150, 0.118, 0.030).lerp(v(0.24, 0.165, 0.050), mix);
            plants.lerp(v(0.16, 0.15, 0.14), rough * 0.8)
        }
        Land::Winter => v(0.70, 0.76, 0.84).lerp(v(0.80, 0.84, 0.89), mix).lerp(v(0.20, 0.21, 0.23), rough * 0.75),
        Land::Lagoon => {
            let plants = v(0.050, 0.120, 0.022).lerp(v(0.115, 0.170, 0.035), mix);
            sand(v(0.66, 0.58, 0.43), plants, 3.4).lerp(v(0.24, 0.22, 0.18), rough)
        }
        Land::City | Land::Metro => {
            let lawn = smoothstep(0.52, 0.58, wide);
            v(0.21, 0.205, 0.20).lerp(v(0.052, 0.082, 0.022), lawn)
        }
        Land::Port => Vec3::splat(0.115 + small * 0.03),
        Land::Volcano => Vec3::splat(0.03).lerp(v(0.066, 0.058, 0.054), mix),
        Land::Blossom => {
            let plants = v(0.060, 0.100, 0.028).lerp(v(0.130, 0.150, 0.050), mix);
            plants.lerp(v(0.55, 0.30, 0.36), smoothstep(0.60, 0.72, small) * 0.5).lerp(v(0.20, 0.19, 0.18), rough)
        }
        Land::Salt => v(0.72, 0.74, 0.76).lerp(v(0.82, 0.82, 0.82), mix).lerp(v(0.36, 0.27, 0.21), rough),
        Land::Summit => v(0.24, 0.23, 0.23).lerp(v(0.40, 0.39, 0.38), small).lerp(v(0.80, 0.84, 0.90), flat * smoothstep(0.35, 0.55, wide)),
    };
    // Trodden and mown beside the road.
    tone * (1.0 - 0.16 * (1.0 - smoothstep(0.5, 5.0, away)))
}

/// What lies on the picture: how near it is, and its colour.
struct Sheet {
    wide: usize,
    tall: usize,
    near: Vec<f32>,
    ink: Vec<Vec3>,
}

impl Sheet {
    fn face(&mut self, q: [Vec3; 3], color: Vec3) {
        let area = (q[1] - q[0]).truncate().perp_dot((q[2] - q[0]).truncate());
        if area.abs() < 1e-4 {
            return;
        }
        let whole = Vec2::new(self.wide as f32, self.tall as f32);
        let (a, b) = q.iter().fold((Vec2::MAX, Vec2::MIN), |(a, b), p| (a.min(p.truncate()), b.max(p.truncate())));
        if b.x < 0.0 || b.y < 0.0 || a.x >= whole.x || a.y >= whole.y {
            return;
        }
        let (a, b) = (a.floor().max(Vec2::ZERO), b.ceil().min(whole - 1.0));
        for y in a.y as usize..=b.y as usize {
            for x in a.x as usize..=b.x as usize {
                let at = Vec2::new(x as f32, y as f32) + 0.5;
                let share = |i: usize, j: usize| (q[j].truncate() - q[i].truncate()).perp_dot(at - q[i].truncate()) / area;
                let (u, v, w) = (share(1, 2), share(2, 0), share(0, 1));
                if u < -0.001 || v < -0.001 || w < -0.001 {
                    continue;
                }
                let z = q[0].z * u + q[1].z * v + q[2].z * w;
                let spot = y * self.wide + x;
                if z > self.near[spot] {
                    (self.near[spot], self.ink[spot]) = (z, color);
                }
            }
        }
    }

    /// Every face of a shape. `own` is the colour of light that shines by itself.
    fn shape(&mut self, shape: Shape, view: &View, light: &Light, own: Option<Vec3>) {
        let mesh = shape.mesh();
        let (Some(VertexAttributeValues::Float32x3(pos)), Some(VertexAttributeValues::Float32x3(normal)), Some(VertexAttributeValues::Float32x4(color)), Some(Indices::U32(index))) =
            (mesh.attribute(Mesh::ATTRIBUTE_POSITION), mesh.attribute(Mesh::ATTRIBUTE_NORMAL), mesh.attribute(Mesh::ATTRIBUTE_COLOR), mesh.indices())
        else {
            return;
        };
        for t in index.chunks_exact(3) {
            let q = [t[0], t[1], t[2]].map(|i| view.place(Vec3::from(pos[i as usize])));
            let ink = own.unwrap_or_else(|| shown(light.on(paint(color[t[0] as usize]), Vec3::from(normal[t[0] as usize]), 0.0)));
            self.face(q, ink);
        }
    }
}

/// Skins get their look from a shader in the game. Here each is one colour.
fn paint(color: [f32; 4]) -> Vec3 {
    match (color[3] * 10.0).round() as i32 {
        0 => Vec3::new(0.105, 0.110, 0.122),
        3 => Vec3::new(0.80, 0.84, 0.90),
        11 | 21 => Vec3::new(0.42, 0.66, 0.80),
        12 => Vec3::new(0.07, 0.09, 0.12),
        13 | 14 => Vec3::new(0.22, 0.24, 0.27),
        2 | 6 => Vec3::new(0.27, 0.28, 0.29),
        22 => Vec3::new(0.70, 0.45, 0.05),
        25 if color[0] > 1.5 => Vec3::new(0.10, 0.17, 0.05),
        25 if color[0] > 0.5 => Vec3::new(0.33, 0.29, 0.24),
        25 => Vec3::new(0.30, 0.20, 0.12) * (1.0 + color[1] * 0.5),
        _ => Vec3::new(color[0], color[1], color[2]),
    }
}

/// The way of the road as a light line with a dark edge, and a dot at the start, so the shape reads at a glance.
fn outline(sheet: &mut Sheet, track: &Track, view: &View) {
    const LINE: f32 = 2.2 * FINE as f32;
    const EDGE: f32 = 1.4 * FINE as f32;
    let ink = |c: Color| {
        let c = c.to_srgba();
        Vec3::new(c.red, c.green, c.blue)
    };
    let mut off = vec![f32::MAX; sheet.wide * sheet.tall];
    let spread = |a: Vec2, b: Vec2, reach: f32, off: &mut [f32]| {
        let (lo, hi) = ((a.min(b) - reach).max(Vec2::ZERO), a.max(b) + reach);
        for y in lo.y as usize..(hi.y as usize + 1).min(sheet.tall) {
            for x in lo.x as usize..(hi.x as usize + 1).min(sheet.wide) {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let t = ((p - a).dot(b - a) / a.distance_squared(b).max(0.01)).clamp(0.0, 1.0);
                let one = &mut off[y * sheet.wide + x];
                *one = one.min(p.distance(a.lerp(b, t)));
            }
        }
    };
    let at = |i: usize| view.place(track.nodes[i].way().as_vec3()).truncate();
    for i in (0..track.nodes.len() - 1).step_by(4) {
        let next = (i + 4).min(track.nodes.len() - 1);
        if track.nodes[i].road && track.nodes[next].road {
            spread(at(i), at(next), LINE + EDGE + 1.0, &mut off);
        }
    }
    let mut dot = vec![f32::MAX; off.len()];
    spread(at(0), at(0), 3.0 * LINE, &mut dot);
    let cover = |far: f32, edge: f32| (edge - far + 0.5).clamp(0.0, 1.0);
    for ((pixel, far), dot) in sheet.ink.iter_mut().zip(off).zip(dot) {
        *pixel = pixel.lerp(ink(night(1.0)), cover(far, LINE + EDGE) * 0.75).lerp(ink(INK), cover(far, LINE));
        *pixel = pixel.lerp(ink(night(1.0)), cover(dot, 2.6 * LINE)).lerp(ink(MARK), cover(dot, 1.9 * LINE));
    }
}

fn draw(track: &Track) -> Image {
    let (wide, tall) = (SIZE.x as usize * FINE, SIZE.y as usize * FINE);
    let mood = world::mood_of(track, None);
    let light = Light::of(mood);
    let (land, ground) = (track.ground.land, &track.ground);
    let road: Vec<Vec3> = track.nodes.iter().step_by(4).map(|n| n.pos.as_vec3()).collect();
    let view = View::of(&road, Vec2::new(wide as f32, tall as f32));
    let sun = view.around(light.sun);

    // A net over the land that lies along the picture: rows run from far to near.
    let columns = wide / 2;
    let step = 2.0 / view.scale;
    let deep = 1.5 / (view.scale * view.tilt.y);
    let left = view.middle.x - view.size.x / 2.0 / view.scale;
    let far = -(view.middle.y + view.size.y / 2.0 / view.scale) / view.tilt.y - deep;
    let close = (170.0 * view.tilt.x - view.middle.y + view.size.y / 2.0 / view.scale) / view.tilt.y;
    let count = ((close - far) / deep) as usize + 1;
    let at = |i: usize, j: usize| view.back(left + (i as f32 + 0.5) * step, far + j as f32 * deep);
    let mut raw = vec![0.0f32; columns * count];
    rows(&mut raw, columns, |j, row| {
        for (i, out) in row.iter_mut().enumerate() {
            let p = at(i, j);
            *out = ground.high(p.x as f64, p.y as f64) as f32;
        }
    });
    // Water is flat.
    let high = |i: usize, j: usize| raw[j * columns + i].max(0.0);
    let spot = |x: f32, z: f32| {
        let (i, j) = ((x - left) / step, (z - far) / deep);
        (i >= 0.0 && j >= 0.0 && i < columns as f32 && j < count as f32).then(|| (i as usize, j as usize))
    };

    // What stands on the land, and the shadows it throws.
    let mut shade = vec![0.0f32; columns * count];
    let mut dark = |p: Vec3, r: f32| {
        let p = view.around(p);
        let mut foot = Vec2::new(p.x, p.z);
        for _ in 0..3 {
            let below = spot(foot.x, foot.y).map_or(0.0, |(i, j)| high(i, j));
            foot = Vec2::new(p.x, p.z) - Vec2::new(sun.x, sun.z) * ((p.y - below).max(0.0) / sun.y);
        }
        let Some((i, j)) = spot(foot.x, foot.y) else { return };
        let (a, b) = ((r / step).ceil() as usize, (r / deep).ceil() as usize);
        for y in j.saturating_sub(b)..=(j + b).min(count - 1) {
            for x in i.saturating_sub(a)..=(i + a).min(columns - 1) {
                let off = Vec2::new((x as f32 - i as f32) * step, (y as f32 - j as f32) * deep).length();
                let one = &mut shade[y * columns + x];
                *one = one.max(1.0 - smoothstep(r * 0.7, r + step * 0.5, off));
            }
        }
    };
    let mut solid = Shape::default();
    let mut glow = Shape::default();
    for (count, t) in ground.things.iter().enumerate() {
        let (foot, tall) = (t.foot.as_vec3(), t.tall as f32);
        match t.kind {
            Kind::Tree => {
                scenery::far_tree(&mut solid, land, t, count);
                dark(foot + Vec3::Y * tall * 0.3, tall * 0.2);
                dark(foot + Vec3::Y * tall * 0.65, tall * 0.15);
            }
            Kind::Rock => scenery::rock(&mut solid, land, t),
            Kind::House => {
                scenery::house(&mut solid, land, t);
                dark(foot + Vec3::Y * tall * 0.4, t.radius as f32);
            }
            Kind::Lamp => scenery::lamp(&mut solid, &mut glow, t),
            Kind::Prop(what) => {
                field::prop(&mut solid, &mut glow, land, t, what);
                dark(foot + Vec3::Y * tall * 0.4, t.radius as f32);
            }
            Kind::Crowd | Kind::Sign => {}
        }
    }
    scenery::cover(&mut solid, &mut glow, track);
    for n in track.nodes.iter().filter(|n| n.road) {
        for k in -2..=2 {
            dark((n.pos + n.right() * n.half * k as f64 * 0.42).as_vec3(), n.half as f32 * 0.30);
        }
    }

    // The land in its light.
    let mut colors = vec![Vec3::ZERO; columns * count];
    let (flat_sun, up_sun) = (Vec2::new(sun.x, sun.z).length().max(0.01), sun.y);
    let (shallow, sea) = (MOODS[mood].shallow, MOODS[mood].deep);
    let of = |c: LinearRgba| Vec3::new(c.red, c.green, c.blue);
    let haze = shown(light.sky * 0.9 + light.color * 0.12);
    rows(&mut colors, columns, |j, row| {
        for (i, out) in row.iter_mut().enumerate() {
            let (here, p) = (raw[j * columns + i], at(i, j));
            let (a, b) = (high(i.saturating_sub(1), j), high((i + 1).min(columns - 1), j));
            let (c, d) = (high(i, j.saturating_sub(1)), high(i, (j + 1).min(count - 1)));
            let normal = Vec3::new((a - b) / (2.0 * step), 1.0, (c - d) / (2.0 * deep)).normalize();
            let mut shadow = shade[j * columns + i] * 0.85;
            let level = here.max(0.0);
            for k in 1..26 {
                let way = (k as f32).powf(1.45) * 2.6;
                let (x, y) = (i as f32 + sun.x / flat_sun * way / step, j as f32 + sun.z / flat_sun * way / deep);
                if x < 0.0 || y < 0.0 || x >= columns as f32 || y >= count as f32 {
                    break;
                }
                if high(x as usize, y as usize) > level + way * up_sun / flat_sun + 0.8 {
                    shadow = shadow.max(0.85);
                    break;
                }
            }
            // The normal in the turned net is as good as the real one, because the sun was turned too.
            let sunny = Light { sun, ..light };
            let lit = if here > 0.0 {
                let turned = soil(land, p, here, normal.y, ground.away(p.x as f64, p.y as f64) as f32);
                shown(sunny.on(turned, normal, shadow))
            } else if land == Land::Volcano {
                let crust = smoothstep(0.42, 0.62, fbm2(p / 13.0, 3));
                Vec3::new(1.0, 0.36, 0.06).lerp(Vec3::new(0.20, 0.05, 0.03), crust)
            } else if land == Land::Winter {
                shown(sunny.on(Vec3::new(0.42, 0.58, 0.70), Vec3::Y, shadow))
            } else {
                let foam = smoothstep(-0.9, -0.1, here) * smoothstep(0.35, 0.6, fbm2(p / 5.0, 2));
                let water = of(shallow).lerp(of(sea), smoothstep(-0.5, -6.0, here));
                let mirror = light.sky * 0.055;
                shown(sunny.on(water.lerp(Vec3::splat(0.75), foam * 0.8), Vec3::Y, shadow * 0.6) + mirror)
            };
            // Air lies over what is far away.
            *out = lit.lerp(haze, 0.26 * (1.0 - j as f32 / count as f32).powi(2));
        }
    });

    // Each column from near to far: what is behind only shows above what is in front of it.
    let mut sheet = Sheet { wide, tall, near: vec![f32::MIN; wide * tall], ink: vec![haze; wide * tall] };
    for i in 0..columns {
        let mut top = tall;
        for j in (0..count).rev() {
            let (h, z) = (high(i, j), far + j as f32 * deep);
            let up = h * view.tilt.x - z * view.tilt.y;
            let y = ((view.middle.y - up) * view.scale + view.size.y / 2.0).clamp(0.0, tall as f32) as usize;
            for y in y..top {
                for x in [i * 2, i * 2 + 1] {
                    sheet.near[y * wide + x] = h * view.tilt.y + z * view.tilt.x;
                    sheet.ink[y * wide + x] = colors[j * columns + i];
                }
            }
            top = top.min(y);
        }
    }

    let lamp = |r: f32, g: f32, b: f32| Some(Vec3::new(r, g, b));
    sheet.shape(solid, &view, &light, None);
    sheet.shape(glow, &view, &light, lamp(1.0, 0.92, 0.70));
    let road = road::build(track);
    sheet.shape(road.solid, &view, &light, None);
    sheet.shape(road.lamps, &view, &light, lamp(1.0, 1.0, 1.0));
    sheet.shape(road.arrows, &view, &light, lamp(1.0, 0.33, 0.20));
    sheet.shape(road.pads, &view, &light, lamp(0.25, 0.88, 1.0));
    sheet.shape(road.water, &view, &light, lamp(0.30, 0.62, 0.78));
    for gate in road.gates {
        sheet.shape(gate, &view, &light, lamp(0.45, 0.85, 1.0));
    }
    outline(&mut sheet, track, &view);

    let mut pixels = Vec::with_capacity((SIZE.x * SIZE.y * 4) as usize);
    for y in 0..SIZE.y as usize {
        for x in 0..SIZE.x as usize {
            let sum: Vec3 = (0..FINE * FINE).map(|i| sheet.ink[(y * FINE + i / FINE) * wide + x * FINE + i % FINE]).sum();
            let color = sum / (FINE * FINE) as f32;
            pixels.extend([color.x, color.y, color.z, 1.0].map(|v| (v * 255.0) as u8));
        }
    }
    Image::new(Extent3d { width: SIZE.x, height: SIZE.y, depth_or_array_layers: 1 }, TextureDimension::D2, pixels, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}