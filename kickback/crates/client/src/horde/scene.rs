//! The farm behind the soldiers: the light of the night, the barn with its loft, the wind pump, the radio and its mast, the
//! relief that comes with the sun.

use bevy::{camera::visibility::NoFrustumCulling, prelude::*, sprite_render::AlphaMode2d};
use kickback_sim::{
    horde::{Horde, Phase, WAVES, map as land},
    map::Map,
    weather::Weather,
};

use crate::{
    Noise, NoiseKind, Sim,
    camera::MainCamera,
    fixtures::SceneFires,
    fx::{Additive, Batch, GlowMaterial, empty_mesh, soft_dot, srgb, tone},
    lighting::{LightFlash, PropMaterial, WritesDepth},
    weather::{DARKEST, Daylight, gust},
    z,
};

const STATIC: f32 = z::BACKDROPS + 3.5;
const MOVING: f32 = z::BACKDROPS + 3.7;
const GLOW: f32 = z::BACKDROPS + 3.8;
const FLAT: [[f32; 2]; 4] = [[0.5, 0.5]; 4];

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, (tidy, stand.run_if(super::playing), live));
    }
}

/// A thing of the farm. It is gone when another map is played.
#[derive(Component, Default)]
#[require(Visibility)]
pub struct Farm;

/// Dusk, a clear night from the third wave on, and the sun when it is won.
pub fn light(h: &Horde) -> Daylight {
    let waves = h.wave as f32 - 1.0 + if h.phase == Phase::Fight { 0.5 } else { 0.0 };
    let night = DARKEST * (0.15 + waves / 2.5).min(1.0);
    match h.phase {
        Phase::Won => {
            let up = (h.since / 9.0).min(1.0);
            Daylight { day: 0.12 * up, night: night * (1.0 - up), dawn: 0.3 + 0.7 * up }
        }
        // The sky grows pale while the last wave comes.
        Phase::Fight if h.wave == WAVES => {
            let pale = (h.since / 150.0).min(1.0);
            Daylight { day: 0.0, night: night * (1.0 - 0.35 * pale), dawn: 0.3 * pale }
        }
        _ => Daylight { day: 0.0, night, dawn: 0.0 },
    }
}

pub fn sky(h: &Horde) -> Weather {
    Weather { wind: 0.2 + 0.05 * h.wave as f32, fog: 0.06 + 0.012 * h.wave as f32, gloom: 0.05, ..Weather::default() }
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Layer {
    Static,
    Moving,
    Glow,
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut props: ResMut<Assets<PropMaterial>>, mut glows: ResMut<Assets<GlowMaterial>>, mut images: ResMut<Assets<Image>>) {
    let base = ColorMaterial { texture: Some(images.add(soft_dot())), alpha_mode: AlphaMode2d::Blend, ..default() };
    let prop = props.add(PropMaterial { base: base.clone(), extension: WritesDepth {} });
    for (layer, depth) in [(Layer::Static, STATIC), (Layer::Moving, MOVING)] {
        commands.spawn((layer, Farm, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(prop.clone()), Transform::from_xyz(0.0, 0.0, depth), NoFrustumCulling));
    }
    let glow = glows.add(GlowMaterial { base, extension: Additive { after: z::LIGHTS + 0.1 - GLOW } });
    commands.spawn((Layer::Glow, Farm, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(glow), Transform::from_xyz(0.0, 0.0, GLOW), NoFrustumCulling));
}

fn tidy(sim: Res<Sim>, mut things: Query<&mut Visibility, With<Farm>>) {
    let wanted = if sim.0.horde.is_some() { Visibility::Inherited } else { Visibility::Hidden };
    for mut shown in &mut things {
        shown.set_if_neq(wanted);
    }
}

fn luck(k: i32) -> f32 {
    ((k as f32 * 12.9898).sin() * 43758.547).fract().abs()
}

/// What never moves, built once for each night.
fn stand(sim: Res<Sim>, layers: Query<(&Layer, &Mesh2d)>, mut meshes: ResMut<Assets<Mesh>>, mut built: Local<Option<u64>>) {
    let map = &sim.0.map;
    if built.replace(map.seed) == Some(map.seed) {
        return;
    }
    let Some((_, mesh)) = layers.iter().find(|l| *l.0 == Layer::Static) else { return };
    let mut b = Batch::default();
    let at = |x: f32| land::ground(map, x);
    fence(&mut b, map, 3180.0, 3800.0);
    fence(&mut b, map, 5600.0, 6060.0);
    for (x, rows) in [(3650.0, 1), (6010.0, 2)] {
        bales(&mut b, at(x), rows);
    }
    tractor(&mut b, at(3240.0));
    cart(&mut b, at(5840.0));
    pump_tower(&mut b, at(land::PUMP));
    hut(&mut b, at(land::RADIO));
    mast(&mut b, map);
    for x in [1650.0, 2350.0, 6700.0, 7420.0] {
        scarecrow(&mut b, at(x), luck(x as i32));
    }
    b.write(&mut meshes.get_mut(&mesh.0).unwrap());
}

fn fence(b: &mut Batch, map: &Map, from: f32, to: f32) {
    let wood = srgb(0.3, 0.24, 0.18);
    let posts = ((to - from) / 58.0) as i32;
    let top = |k: i32| {
        let x = from + k as f32 * 58.0;
        land::ground(map, x) + Vec2::new(4.0 * (luck(k + from as i32) - 0.5), 40.0)
    };
    for k in 0..posts {
        for (y, sag) in [(-9.0, 2.0), (-23.0, 5.0)] {
            // Here and there a rail has come down on one side.
            let down = if luck(k * 7 + from as i32 + y as i32) > 0.86 { Vec2::new(0.0, -14.0) } else { Vec2::ZERO };
            b.bar(top(k) + Vec2::Y * (y - sag * luck(k + 3)), top(k + 1) + Vec2::Y * y + down, 4.2, tone(wood, 0.75 + 0.4 * luck(k * 3 + 1)));
        }
    }
    for k in 0..=posts {
        let foot = land::ground(map, from + k as f32 * 58.0) - Vec2::Y * 4.0;
        b.bar(foot, top(k), 6.0, tone(wood, 0.8 + 0.35 * luck(k)));
    }
}

/// Round bales, seen from the end, with the straw wound in rings.
fn bales(b: &mut Batch, at: Vec2, rows: i32) {
    let straw = srgb(0.58, 0.46, 0.24);
    for row in 0..rows.min(2) {
        for k in 0..rows - row {
            let c = at + Vec2::new(k as f32 * 47.0 + row as f32 * 23.5, 21.0 + row as f32 * 40.0);
            let shade = 0.8 + 0.3 * luck(k + row * 5 + at.x as i32);
            for (r, dark) in [(24.0, 0.5), (22.5, 1.0), (16.5, 0.78), (14.5, 1.05), (8.5, 0.75), (6.5, 1.0)] {
                disc(b, c, r, tone(straw, dark * shade));
            }
            for s in 0..9 {
                let a = Vec2::from_angle(luck(s + k * 11) * 6.28);
                b.streak(c + a * 25.0, c + a * 17.0, 0.6, tone(straw, 1.2), tone(straw, 0.8));
            }
        }
    }
}

/// A disc lit from above.
fn disc(b: &mut Batch, c: Vec2, r: f32, color: Vec4) {
    const PARTS: usize = 20;
    for k in (0..PARTS).step_by(2) {
        let [p, q, s] = [k, k + 1, k + 2].map(|i| Vec2::from_angle(i as f32 / PARTS as f32 * std::f32::consts::TAU));
        let lit = |n: Vec2| tone(color, 0.8 + 0.35 * n.y);
        b.quad([c, c + p * r, c + q * r, c + s * r], FLAT, [color, lit(p), lit(q), lit(s)]);
    }
}

fn tractor(b: &mut Batch, g: Vec2) {
    let (red, iron, rubber) = (srgb(0.42, 0.13, 0.09), srgb(0.2, 0.2, 0.2), srgb(0.07, 0.07, 0.075));
    let at = |x: f32, y: f32| g + Vec2::new(x, y);
    b.rect(at(-52.0, -2.0), at(62.0, 3.0), Vec4::new(0.0, 0.0, 0.0, 0.5), Vec4::ZERO);
    b.bar(at(26.0, 44.0), at(26.0, 82.0), 3.6, iron);
    b.prop(at(28.0, 38.0), Vec2::new(54.0, 21.0), 0.0, red);
    b.prop(at(52.0, 36.0), Vec2::new(7.0, 24.0), 0.0, iron);
    for y in [30.0, 35.0, 40.0] {
        b.rect(at(12.0, y), at(40.0, y + 1.6), tone(red, 0.4), tone(red, 0.4));
    }
    b.prop(at(-14.0, 30.0), Vec2::new(40.0, 15.0), 0.0, iron);
    b.prop(at(-26.0, 47.0), Vec2::new(20.0, 5.0), 0.0, rubber);
    b.bar(at(-35.0, 47.0), at(-38.0, 64.0), 4.0, rubber);
    b.bar(at(-2.0, 40.0), at(-9.0, 60.0), 2.0, iron);
    b.bar(at(-16.0, 57.0), at(-3.0, 63.0), 2.6, rubber);
    // The guard over the big wheel.
    for k in 0..6 {
        let a = |k: i32| at(-26.0, 25.0) + Vec2::from_angle(0.5 + k as f32 * 0.38) * 31.0;
        b.bar(a(k), a(k + 1), 4.0, red);
    }
    for (x, r) in [(-26.0, 26.0), (46.0, 14.0)] {
        let c = at(x, r - 1.0);
        for k in 0..16 {
            let d = Vec2::from_angle(k as f32 * 0.3927 + 0.1);
            b.solid(c + d * r, Vec2::new(4.0, 5.0), d.to_angle(), rubber);
        }
        disc(b, c, r, tone(rubber, 1.3));
        disc(b, c, r * 0.62, tone(red, 0.8));
        disc(b, c, r * 0.2, iron);
        for k in 0..6 {
            b.streak(c + Vec2::from_angle(k as f32 * 1.047) * r * 0.55, c, 1.2, iron, iron);
        }
    }
}

fn cart(b: &mut Batch, g: Vec2) {
    let wood = srgb(0.34, 0.25, 0.16);
    let at = |x: f32, y: f32| g + Vec2::new(x, y);
    b.rect(at(-50.0, -2.0), at(52.0, 3.0), Vec4::new(0.0, 0.0, 0.0, 0.5), Vec4::ZERO);
    for k in 0..4 {
        b.prop(at(-2.0, 34.0 + k as f32 * 7.0), Vec2::new(86.0, 6.4), 0.03, tone(wood, 0.75 + 0.3 * luck(k + 40)));
    }
    b.bar(at(42.0, 34.0), at(92.0, 4.0), 4.0, wood);
    for x in [-44.0, 0.0, 40.0] {
        b.bar(at(x, 28.0), at(x, 64.0), 4.0, tone(wood, 0.7));
    }
    let c = at(-6.0, 21.0);
    for k in 0..14 {
        let a = |k: i32| c + Vec2::from_angle(k as f32 * 0.4488) * 20.0;
        b.bar(a(k), a(k + 1), 4.0, tone(wood, 0.8));
        if k % 2 == 0 {
            b.bar(c, a(k), 2.4, tone(wood, 1.1));
        }
    }
    disc(b, c, 5.0, srgb(0.15, 0.15, 0.15));
}

fn pump_tower(b: &mut Batch, g: Vec2) {
    let wood = srgb(0.27, 0.25, 0.23);
    let top = g + Vec2::Y * PUMP_HEIGHT;
    let leg = |side: f32, k: f32| (g + Vec2::X * side * 44.0).lerp(top + Vec2::X * side * 6.0, k);
    for k in 0..6 {
        let (a, c) = (k as f32 / 6.0, (k as f32 + 1.0) / 6.0);
        b.bar(leg(-1.0, a), leg(1.0, a), 2.6, tone(wood, 0.9));
        b.bar(leg(-1.0, a), leg(1.0, c), 1.8, tone(wood, 0.7));
        b.bar(leg(1.0, a), leg(-1.0, c), 1.8, tone(wood, 0.7));
    }
    for side in [-1.0, 1.0] {
        b.bar(leg(side, 0.0) - Vec2::Y * 4.0, leg(side, 1.0), 4.6, wood);
    }
    b.bar(g, top, 1.6, srgb(0.2, 0.2, 0.2));
    // The trough under it.
    b.prop(g + Vec2::new(70.0, 11.0), Vec2::new(64.0, 20.0), 0.0, srgb(0.24, 0.26, 0.27));
    b.rect(g + Vec2::new(41.0, 18.0), g + Vec2::new(99.0, 21.0), srgb(0.1, 0.15, 0.2), srgb(0.25, 0.34, 0.42));
}

const PUMP_HEIGHT: f32 = 250.0;

/// The lean-to over the radio.
fn hut(b: &mut Batch, g: Vec2) {
    let (wood, tin) = (srgb(0.33, 0.26, 0.18), srgb(0.3, 0.31, 0.32));
    let at = |x: f32, y: f32| g + Vec2::new(x, y);
    for k in 0..11 {
        let x = -66.0 + k as f32 * 12.2;
        b.rect(at(x, -3.0), at(x + 11.6, 74.0 + k as f32 * 0.9), tone(wood, 0.3), tone(wood, 0.55 + 0.15 * luck(k + 9)));
    }
    b.rect(at(-60.0, 0.0), at(62.0, 3.0), Vec4::new(0.0, 0.0, 0.0, 0.5), Vec4::ZERO);
    for x in [-66.0, 68.0] {
        b.bar(at(x, -4.0), at(x, 80.0), 6.0, wood);
    }
    let roof = [at(-84.0, 72.0), at(88.0, 88.0), at(88.0, 94.0), at(-84.0, 78.0)];
    b.quad(roof, FLAT, [tone(tin, 0.5), tone(tin, 0.5), tone(tin, 1.3), tone(tin, 1.3)]);
    for k in 0..14 {
        let x = -80.0 + k as f32 * 12.4;
        b.streak(at(x, 72.6 + (x + 84.0) * 0.093), at(x, 78.0 + (x + 84.0) * 0.093), 0.8, tone(tin, 0.5), tone(tin, 0.7));
    }
    // The table, the set, a second set and the box of batteries.
    b.prop(at(0.0, 24.0), Vec2::new(92.0, 4.4), 0.0, wood);
    for x in [-40.0, 40.0] {
        b.bar(at(x, 0.0), at(x, 24.0), 4.0, tone(wood, 0.8));
    }
    let (case, dark) = (srgb(0.24, 0.27, 0.19), srgb(0.05, 0.055, 0.05));
    b.prop(at(-8.0, 38.0), Vec2::new(44.0, 24.0), 0.0, case);
    b.rect(at(-26.0, 38.0), at(-4.0, 47.0), dark, dark);
    b.rect(at(-26.0, 29.0), at(-10.0, 35.0), dark, tone(dark, 2.0));
    for (x, y) in [(2.0, 43.0), (9.0, 43.0), (2.0, 34.0), (9.0, 34.0)] {
        disc(b, at(x, y), 2.6, tone(case, 0.5));
    }
    b.prop(at(30.0, 34.0), Vec2::new(20.0, 16.0), 0.0, tone(case, 0.8));
    b.prop(at(-32.0, 8.0), Vec2::new(26.0, 17.0), 0.0, srgb(0.16, 0.15, 0.13));
    b.prop(at(-62.0 + 14.0, 14.0), Vec2::new(4.0, 28.0), 0.0, tone(wood, 0.7));
}

fn mast_top(map: &Map) -> Vec2 {
    land::ground(map, land::RADIO + 40.0) + Vec2::Y * 452.0
}

fn mast(b: &mut Batch, map: &Map) {
    let foot = land::ground(map, land::RADIO + 40.0);
    let top = mast_top(map);
    let steel = srgb(0.24, 0.25, 0.26);
    let leg = |side: f32, k: f32| (foot + Vec2::X * side * 15.0).lerp(top + Vec2::X * side * 3.0, k);
    for (at, reach) in [(0.55, 250.0), (0.92, 390.0)] {
        for side in [-1.0f32, 1.0] {
            let x = land::RADIO + 40.0 + side * reach;
            b.streak(foot.lerp(top, at), land::ground(map, x), 0.7, tone(steel, 0.8), tone(steel, 0.6));
        }
    }
    for side in [-1.0, 1.0] {
        b.bar(leg(side, 0.0), leg(side, 1.0), 2.8, steel);
    }
    for k in 0..20 {
        let (a, c) = (k as f32 / 20.0, (k as f32 + 1.0) / 20.0);
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        b.streak(leg(side, a), leg(-side, c), 0.8, steel, steel);
        b.streak(leg(-1.0, c), leg(1.0, c), 0.7, steel, steel);
    }
    for (y, wide) in [(-26.0, 30.0), (-60.0, 42.0)] {
        b.bar(top + Vec2::new(-wide, y), top + Vec2::new(wide, y), 1.8, steel);
        for side in [-1.0, 1.0] {
            b.bar(top + Vec2::new(side * wide, y - 9.0), top + Vec2::new(side * wide, y + 9.0), 1.6, steel);
        }
    }
    b.bar(top, top + Vec2::Y * 30.0, 1.4, steel);
}

fn scarecrow(b: &mut Batch, g: Vec2, seed: f32) {
    let (wood, coat, straw) = (srgb(0.3, 0.22, 0.15), srgb(0.2, 0.17, 0.15), srgb(0.6, 0.48, 0.26));
    let tilt = Vec2::from_angle((seed - 0.5) * 0.3);
    let at = |x: f32, y: f32| g + tilt.rotate(Vec2::new(x, y));
    b.bar(at(0.0, -4.0), at(0.0, 78.0), 4.0, wood);
    b.bar(at(-32.0, 62.0), at(32.0, 66.0), 3.4, wood);
    let coat_shape = [at(-14.0, 30.0), at(15.0, 28.0), at(10.0, 68.0), at(-10.0, 68.0)];
    b.quad(coat_shape, FLAT, [tone(coat, 0.6), tone(coat, 0.6), coat, coat]);
    for side in [-1.0, 1.0] {
        b.quad([at(side * 6.0, 67.0), at(side * 27.0, 66.0), at(side * 25.0, 52.0), at(side * 8.0, 54.0)], FLAT, [coat, coat, tone(coat, 0.6), tone(coat, 0.6)]);
        for k in 0..4 {
            b.streak(at(side * 27.0, 64.0 - k as f32 * 3.0), at(side * 36.0, 61.0 - k as f32 * 4.0), 0.7, straw, straw);
        }
    }
    disc(b, at(0.0, 78.0), 8.0, tone(straw, 0.8));
    b.solid(at(0.0, 84.0), Vec2::new(28.0, 3.0), tilt.to_angle(), tone(coat, 0.7));
    b.solid(at(0.0, 89.0), Vec2::new(15.0, 10.0), tilt.to_angle(), tone(coat, 0.8));
}

#[derive(Default)]
struct Kept {
    seed: u64,
    wheel: f32,
    landed: bool,
}

#[allow(clippy::too_many_arguments)]
fn live(
    sim: Res<Sim>,
    time: Res<Time>,
    weather: Res<crate::weather::Weather>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    layers: Query<(&Layer, &Mesh2d)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut fires: ResMut<SceneFires>,
    mut lights: MessageWriter<LightFlash>,
    mut noises: MessageWriter<Noise>,
    mut kept: Local<Kept>,
) {
    let Some(h) = sim.0.horde.as_deref() else {
        if kept.seed != 0 {
            *kept = Kept::default();
            fires.0.clear();
        }
        return;
    };
    let (map, t, dt) = (&sim.0.map, time.elapsed_secs(), time.delta_secs());
    if kept.seed != map.seed {
        *kept = Kept { seed: map.seed, ..default() };
    }
    fires.0.clear();
    let Projection::Orthographic(o) = camera.1 else { return };
    let (center, half) = (camera.0.translation.truncate(), o.area.width() * 0.5);
    let near = |x: f32, reach: f32| (x - center.x).abs() < half + reach;
    let (mut b, mut glow) = (Batch::default(), Batch::default());

    let wind = gust(weather.wind, land::PUMP, t);
    kept.wheel -= wind * 3.4 * dt;
    if near(land::PUMP, 120.0) {
        wheel(&mut b, land::ground(map, land::PUMP) + Vec2::Y * (PUMP_HEIGHT + 4.0), kept.wheel, wind);
    }
    if near(land::BARN.0 + land::BARN.1 * 0.5, 700.0) {
        let foot = land::ground(map, land::BARN.0 + 10.0) - Vec2::Y * 3.0;
        barn(&mut b, &mut glow, &mut lights, foot, t);
    }
    if near(4000.0, 420.0) {
        washing(&mut b, map, weather.wind, t);
    }
    if near(land::RADIO, 420.0) {
        radio(&mut b, &mut glow, &mut lights, map, h, t);
    }
    mist(&mut glow, map, light(h).night, (center.x, half), weather.wind, t);
    if h.phase == Phase::Won {
        if !std::mem::replace(&mut kept.landed, true) {
            noises.write(Noise { kind: NoiseKind::Horn, pos: center + Vec2::new(900.0, 100.0), volume: 0.5 });
        }
    }
    for (layer, mesh) in &layers {
        let batch = match layer {
            Layer::Static => continue,
            Layer::Moving => &mut b,
            Layer::Glow => &mut glow,
        };
        std::mem::take(batch).write(&mut meshes.get_mut(&mesh.0).unwrap());
    }
}

/// Low mist that creeps over the fields in the moonlight. Between the house and the barn there is less of it.
fn mist(glow: &mut Batch, map: &Map, night: f32, (center, half): (f32, f32), wind: f32, t: f32) {
    const STEP: f32 = 130.0;
    let drift = t * (5.0 + 14.0 * wind);
    for k in ((center - half - drift) / STEP).floor() as i32 - 1..=((center + half - drift) / STEP).ceil() as i32 + 1 {
        for low in 0..2 {
            let x = k as f32 * STEP + drift * (1.0 - 0.25 * low as f32) + 90.0 * luck(k * 2 + low);
            let yard = ((x - land::HOUSE.0 + 200.0).max(0.0).min((land::BARN.0 + land::BARN.1 + 200.0 - x).max(0.0)) / 300.0).min(1.0);
            let breath = 0.75 + 0.25 * (t * 0.3 + k as f32 * 1.7).sin();
            let size = Vec2::new(230.0 + 130.0 * luck(k + 9), if low == 1 { 26.0 } else { 58.0 + 26.0 * luck(k + 5) });
            let at = land::ground(map, x) + Vec2::Y * size.y * 0.35;
            let color = Vec4::new(0.16, 0.2, 0.27, 0.3 * night * breath * (1.0 - 0.7 * yard));
            glow.quad([at - size, at + Vec2::new(size.x, -size.y), at + size, at + Vec2::new(-size.x, size.y)], [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]], [color; 4]);
        }
    }
}

/// The wheel of the wind pump, turned a little out of the picture, and its tail.
fn wheel(b: &mut Batch, c: Vec2, turn: f32, wind: f32) {
    let tin = srgb(0.42, 0.43, 0.43);
    let dark = tone(tin, 0.4);
    let tail = c - Vec2::new(66.0, 3.0 * wind);
    b.bar(c, tail, 3.0, dark);
    b.quad([tail + Vec2::new(-30.0, -20.0), tail + Vec2::new(6.0, -8.0), tail + Vec2::new(6.0, 8.0), tail + Vec2::new(-30.0, 20.0)], FLAT, [tone(tin, 0.5), tone(tin, 0.6), tin, tone(tin, 1.1)]);
    let flat = Vec2::new(0.8, 1.0);
    for k in 0..16 {
        let a = turn + k as f32 * std::f32::consts::TAU / 16.0;
        let (d, n) = (Vec2::from_angle(a) * flat, Vec2::from_angle(a + 0.24) * flat);
        let shade = 0.55 + 0.45 * (a * 1.0).sin().abs();
        b.quad([c + d * 17.0, c + d * 54.0, c + n * 54.0, c + (d + n) * 8.7], FLAT, [tone(tin, 0.5 * shade), tone(tin, shade), tone(tin, 1.15 * shade), tone(tin, 0.6 * shade)]);
        b.streak(c + d * 36.0, c + Vec2::from_angle(a + 0.3927) * flat * 36.0, 0.7, dark, dark);
        if k % 4 == 0 {
            b.streak(c, c + d * 54.0, 1.0, dark, dark);
        }
    }
    disc(b, c, 6.0, tone(tin, 0.7));
}

/// Sheets and shirts on a line between the house and the yard.
fn washing(b: &mut Batch, map: &Map, wind: f32, t: f32) {
    let (from, to) = (3690.0, 3850.0);
    let (a, c) = (land::ground(map, from) + Vec2::Y * 74.0, land::ground(map, to) + Vec2::Y * 74.0);
    b.bar(a - Vec2::Y * 76.0, a, 4.0, srgb(0.28, 0.22, 0.16));
    let line = |k: f32| a.lerp(c, k) - Vec2::Y * 11.0 * (4.0 * k * (1.0 - k));
    for k in 0..8 {
        b.streak(line(k as f32 / 8.0), line((k + 1) as f32 / 8.0), 0.6, srgb(0.5, 0.48, 0.42), srgb(0.5, 0.48, 0.42));
    }
    for (k, (at, wide, long, color)) in [(0.1, 0.26, 40.0, srgb(0.62, 0.61, 0.56)), (0.42, 0.13, 27.0, srgb(0.3, 0.36, 0.44)), (0.6, 0.12, 30.0, srgb(0.48, 0.3, 0.24)), (0.77, 0.18, 38.0, srgb(0.58, 0.57, 0.5))].into_iter().enumerate() {
        const STRIPS: i32 = 5;
        let hang = |i: i32| {
            let k = at + wide * i as f32 / STRIPS as f32;
            let push = gust(wind, from + i as f32 * 9.0 + k * 100.0, t);
            let top = line(k);
            (top, top + Vec2::new(long * 0.75 * push, -long * (1.0 - 0.3 * push * push)), push)
        };
        for i in 0..STRIPS {
            let ((p, q, u), (r, s, v)) = (hang(i), hang(i + 1));
            let lit = |u: f32, i: i32| tone(color, 0.6 + 0.35 * u + 0.18 * ((i + k as i32) % 2) as f32);
            b.quad([q, s, r, p], FLAT, [tone(lit(u, i), 0.8), tone(lit(v, i + 1), 0.8), lit(v, i + 1), lit(u, i)]);
        }
    }
}

/// The dial and the lamp on the mast tell how the radio is.
fn radio(b: &mut Batch, glow: &mut Batch, lights: &mut MessageWriter<LightFlash>, map: &Map, h: &Horde, t: f32) {
    let g = land::ground(map, land::RADIO);
    let at = |x: f32, y: f32| g + Vec2::new(x, y);
    let r = h.radio();
    let top = mast_top(map) + Vec2::Y * 30.0;
    if r.level == 0 {
        for k in 0..9 {
            let up = (t * 0.6 + luck(k)).fract();
            b.sprite(at(-8.0 + 20.0 * (luck(k + 4) - 0.5) + 24.0 * up, 40.0 + 90.0 * up), 16.0 + 40.0 * up, Vec4::new(0.03, 0.03, 0.035, 0.5 * (1.0 - up)));
        }
        return;
    }
    let bad = r.hp < 0.4;
    let beat = if bad { if luck((t * 9.0) as i32) > 0.45 { 1.0 } else { 0.12 } } else { 0.85 + 0.15 * (t * 5.0).sin() * (t * 1.7).sin() };
    glow.rect(at(-25.0, 39.0), at(-5.0, 46.0), Vec4::new(2.4, 1.4, 0.45, 0.9 * beat), Vec4::new(1.7, 1.0, 0.3, 0.9 * beat));
    let needle = at(-15.0, 39.0);
    glow.streak(needle + Vec2::from_angle(1.57 + 0.8 * (t * 1.9).sin() * (t * 0.7).cos()) * 6.5, needle, 0.6, Vec4::new(0.0, 0.0, 0.0, 1.0), Vec4::new(3.0, 0.4, 0.1, 1.0));
    glow.sprite(at(30.0, 39.0), 7.0, Vec4::new(0.5, 3.6, 0.9, beat));
    if r.level > 1 {
        glow.sprite(at(24.0, 39.0), 7.0, Vec4::new(0.5, 3.6, 0.9, beat));
    }
    // A lantern hangs from the roof.
    let lamp = at(48.0, 68.0) + Vec2::new(1.6 * (t * 1.3).sin(), 0.0);
    b.streak(lamp, at(48.0, 86.0), 0.6, srgb(0.1, 0.1, 0.1), srgb(0.1, 0.1, 0.1));
    b.prop(lamp, Vec2::new(8.0, 11.0), 0.0, srgb(0.2, 0.18, 0.14));
    glow.sprite(lamp, 13.0, Vec4::new(5.0, 3.0, 1.2, beat));
    glow.sprite(lamp, 150.0, Vec4::new(0.8, 0.45, 0.16, 0.3 * beat));
    lights.write(LightFlash { pos: lamp, color: LinearRgba::rgb(1.0, 0.62, 0.28) * 2.6 * beat, radius: 420.0, life: 0.0, cone: Vec2::ZERO });
    let blink = if bad { beat } else { ((t * 1.5).sin() * 0.5 + 0.5).powi(3) };
    glow.sprite(top, 12.0, Vec4::new(6.0, 0.5, 0.2, blink));
    glow.sprite(top, 130.0, Vec4::new(1.5, 0.16, 0.06, 0.32 * blink));
    lights.write(LightFlash { pos: top, color: LinearRgba::rgb(1.0, 0.16, 0.08) * 1.4 * blink, radius: 340.0, life: 0.0, cone: Vec2::ZERO });
    if bad {
        for k in 0..6 {
            let up = (t * 0.45 + luck(k)).fract();
            b.sprite(at(-8.0 + 30.0 * up, 50.0 + 80.0 * up), 10.0 + 36.0 * up, Vec4::new(0.05, 0.05, 0.055, 0.45 * (1.0 - up)));
        }
        let spark = (t * 1.7).fract();
        if spark < 0.25 {
            for k in 0..7 {
                let d = Vec2::from_angle(0.4 + 2.4 * luck(k + (t * 1.7) as i32 * 7)) * (30.0 + 60.0 * luck(k + 3)) * spark * 4.0;
                let p = at(-2.0, 46.0) + d - Vec2::Y * 220.0 * spark * spark;
                glow.streak(p, p - d * 0.14, 1.0, Vec4::new(5.0, 3.4, 1.6, 1.0 - spark * 4.0), Vec4::ZERO);
            }
        }
    }
}

/// The barn stands on `foot`, its left corner. The roof is open in front of the loft, so everybody up there is in sight.
fn barn(b: &mut Batch, glow: &mut Batch, lights: &mut MessageWriter<LightFlash>, foot: Vec2, t: f32) {
    const EAVE: f32 = 178.0;
    const KNEE: f32 = 268.0;
    const RIDGE: f32 = 318.0;
    let wide = land::BARN.1;
    let at = |x: f32, y: f32| foot + Vec2::new(x, y);
    let (board, beam, tin) = (srgb(0.4, 0.13, 0.09), srgb(0.22, 0.16, 0.11), srgb(0.24, 0.23, 0.22));
    let outline = |side: f32, k: usize| {
        let x = [-14.0, 62.0, 178.0][k];
        at(if side < 0.0 { x } else { wide - x }, [EAVE, KNEE, RIDGE][k])
    };

    // Board by board, with the doors in the middle.
    let door = (wide * 0.5 - 62.0, wide * 0.5 + 62.0);
    let planks = (wide / 13.0) as i32;
    for k in 0..planks {
        let x = k as f32 * 13.0;
        let low = if x + 13.0 > door.0 && x < door.1 { 124.0 } else { 0.0 };
        let shade = 0.72 + 0.36 * luck(k + 77);
        b.rect(at(x + 0.5, low), at(x + 12.5, EAVE), tone(board, 0.5 * shade), tone(board, shade));
    }

    // The loft: the dark back of the roof, rafters and hay.
    let back = tone(board, 0.2);
    b.quad([outline(-1.0, 0), outline(1.0, 0), outline(1.0, 1), outline(-1.0, 1)], FLAT, [tone(back, 1.3), tone(back, 1.3), back, back]);
    b.quad([outline(-1.0, 1), outline(1.0, 1), outline(1.0, 2), outline(-1.0, 2)], FLAT, [back, back, tone(back, 0.7), tone(back, 0.7)]);
    for k in 0..6 {
        let x = 26.0 + k as f32 * (wide - 52.0) / 5.0;
        let high = if (1..5).contains(&k) { RIDGE - 26.0 } else { KNEE - 32.0 };
        b.bar(at(x, EAVE), at(x, high), 5.0, tone(beam, 0.8));
    }
    b.bar(at(40.0, KNEE - 8.0), at(wide - 40.0, KNEE - 8.0), 5.0, tone(beam, 0.8));
    for (k, x) in [70.0, 100.0, 130.0, 300.0, 330.0].into_iter().enumerate() {
        bales_square(b, at(x, EAVE + 5.0), 1 + (k % 2) as i32);
    }
    for side in [-1.0, 1.0] {
        b.bar(outline(side, 0), outline(side, 1), 11.0, tin);
        b.bar(outline(side, 1), outline(side, 2), 11.0, tin);
    }
    b.bar(outline(-1.0, 2), outline(1.0, 2), 12.0, tin);
    b.bar(at(-8.0, EAVE), at(wide + 8.0, EAVE), 7.0, beam);

    // Warm light behind the open doors, where the drums of fuel stand.
    b.rect(at(door.0, 0.0), at(door.1, 124.0), srgb(0.34, 0.2, 0.09), srgb(0.09, 0.055, 0.03));
    for k in 0..3 {
        bales_square(b, at(door.0 + 24.0 + k as f32 * 30.0, 0.0), 1 + (k % 2));
    }
    for (x, y) in [(wide * 0.5 + 14.0, 92.0), (wide * 0.5 - 40.0, 262.0)] {
        let lamp = at(x, y);
        b.streak(lamp, lamp + Vec2::Y * 32.0, 0.6, srgb(0.05, 0.05, 0.05), srgb(0.05, 0.05, 0.05));
        let shiver = 0.92 + 0.08 * (t * 6.0 + x).sin();
        glow.sprite(lamp, 12.0, Vec4::new(6.0, 3.6, 1.4, shiver));
        glow.sprite(lamp - Vec2::Y * 20.0, 210.0, Vec4::new(1.0, 0.55, 0.2, 0.4 * shiver));
        lights.write(LightFlash { pos: lamp, color: LinearRgba::rgb(1.0, 0.6, 0.26) * 2.6 * shiver, radius: 460.0, life: 0.0, cone: Vec2::ZERO });
    }
    for side in [-1.0f32, 1.0] {
        let x = if side < 0.0 { door.0 } else { door.1 };
        let (inner, outer) = (at(x, 0.0), at(x + side * 58.0, -2.0));
        let wood = tone(board, 0.85);
        b.quad([inner, outer, outer + Vec2::Y * 120.0, inner + Vec2::Y * 124.0], FLAT, [tone(wood, 0.6), tone(wood, 0.7), wood, wood]);
        let chalk = srgb(0.55, 0.52, 0.45);
        for (p, q) in [(inner, outer + Vec2::Y * 120.0), (outer, inner + Vec2::Y * 124.0), (inner, inner + Vec2::Y * 124.0), (outer, outer + Vec2::Y * 120.0), (inner + Vec2::Y * 3.0, outer + Vec2::Y * 3.0), (inner + Vec2::Y * 122.0, outer + Vec2::Y * 118.0)] {
            b.bar(p, q, 4.4, chalk);
        }
    }
}

fn bales_square(b: &mut Batch, at: Vec2, high: i32) {
    let straw = srgb(0.55, 0.43, 0.22);
    for k in 0..high {
        b.prop(at + Vec2::new(0.0, 10.0 + k as f32 * 19.0), Vec2::new(29.0, 18.0), 0.0, tone(straw, 0.8 + 0.2 * k as f32));
    }
}
