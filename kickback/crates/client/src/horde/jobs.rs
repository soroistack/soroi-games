//! The places of work in the yard and what comes from them: loads and sentry guns. The piles are as
//! high as the stock.

use bevy::{camera::visibility::NoFrustumCulling, prelude::*, sprite_render::AlphaMode2d};
use kickback_sim::{
    Event,
    horde::{
        Horde, Phase,
        dead::{News, What},
        jobs::{Load, Sentry, Station},
        map as land,
    },
    map::Map,
};

use super::{marks, scene::Farm};
use crate::{
    LocalPlayer, Noise, NoiseKind, Sim, SimEvent,
    camera::MainCamera,
    fixtures::fan,
    fx::{Additive, Batch, GlowMaterial, empty_mesh, soft_dot, srgb, tone},
    lighting::{LightFlash, PropMaterial, WritesDepth},
    z,
};

const BACK: f32 = z::SOLDIERS - 5.6;
const FRONT: f32 = z::SOLDIERS + 9.0;
const GLOW: f32 = z::SOLDIERS + 9.6;
const FLAT: [[f32; 2]; 4] = [[0.5, 0.5]; 4];

pub struct JobsPlugin;

impl Plugin for JobsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, (sounds, marks::words, draw).run_if(super::playing));
    }
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Layer {
    Back,
    Front,
    Glow,
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut props: ResMut<Assets<PropMaterial>>, mut glows: ResMut<Assets<GlowMaterial>>, mut images: ResMut<Assets<Image>>) {
    let base = ColorMaterial { texture: Some(images.add(soft_dot())), alpha_mode: AlphaMode2d::Blend, ..default() };
    let prop = props.add(PropMaterial { base: base.clone(), extension: WritesDepth {} });
    for (layer, depth) in [(Layer::Back, BACK), (Layer::Front, FRONT)] {
        commands.spawn((layer, Farm, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(prop.clone()), Transform::from_xyz(0.0, 0.0, depth), NoFrustumCulling));
    }
    let glow = glows.add(GlowMaterial { base, extension: Additive { after: z::LIGHTS + 0.35 - GLOW } });
    commands.spawn((Layer::Glow, Farm, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(glow), Transform::from_xyz(0.0, 0.0, GLOW), NoFrustumCulling));
}

fn luck(k: i32) -> f32 {
    ((k as f32 * 12.9898).sin() * 43758.547).fract().abs()
}

/// What the work sounds like. A bad stroke sounds wrong, so nobody has to look at the panel for it.
#[allow(clippy::too_many_arguments)]
fn sounds(
    sim: Res<Sim>,
    time: Res<Time>,
    mut events: MessageReader<SimEvent>,
    mut noises: MessageWriter<Noise>,
    mut beat: Local<f32>,
) {
    let h = sim.0.horde.as_deref().unwrap();
    let mut say = |kind: NoiseKind, pos: Vec2, volume: f32| {
        noises.write(Noise { kind, pos, volume });
    };
    for SimEvent(event) in events.read() {
        let Event::Farm(News { what, pos, .. }) = *event else { continue };
        let at = |k: Station| (pos.x - k.x()).abs() < 20.0;
        match what {
            What::Good if at(Station::Bench) => say(NoiseKind::Hammer, pos, 0.9),
            What::Good if at(Station::Power) => say(NoiseKind::Hiss, pos, 0.5),
            What::Good => say(NoiseKind::Clack, pos, 0.6),
            What::Slip => say(NoiseKind::Clank, pos, 0.35),
            What::Done => say(NoiseKind::Thud, pos, 0.5),
            What::PowerOn => say(NoiseKind::Roar, pos, 0.6),
            What::PowerOff => {
                say(NoiseKind::Clank, pos, 1.0);
                say(NoiseKind::Creak, pos, 1.0);
            }
            What::Jam => say(NoiseKind::Clank, pos, 0.8),
            What::SentryLost => say(NoiseKind::Crack, pos, 1.0),
            What::Supplies => {
                say(NoiseKind::Thud, pos, 1.0);
                say(NoiseKind::Signal, pos, 0.8);
            }
            _ => {}
        }
    }
    *beat -= time.delta_secs();
    if *beat <= 0.0 && h.jobs.on {
        *beat = 0.34 - 0.12 * h.jobs.strain;
        say(NoiseKind::Tick, land::ground(&sim.0.map, Station::Power.x()), 0.3 + 0.4 * h.jobs.strain);
    }
}

struct Draw<'a> {
    h: &'a Horde,
    map: &'a Map,
    back: Batch,
    front: Batch,
    glow: Batch,
    t: f32,
}

fn draw(
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    time: Res<Time>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    layers: Query<(&Layer, &Mesh2d)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut lights: MessageWriter<LightFlash>,
    mut wheel: Local<f32>,
) {
    let h = sim.0.horde.as_deref().unwrap();
    let Projection::Orthographic(o) = camera.1 else { return };
    let (center, half) = (camera.0.translation.truncate(), o.area.width() * 0.5);
    let near = |x: f32, reach: f32| (x - center.x).abs() < half + reach;
    if h.jobs.on {
        *wheel += time.delta_secs() * (16.0 + 14.0 * h.jobs.strain);
    }
    let mut d = Draw { h, map: &sim.0.map, back: Batch::default(), front: Batch::default(), glow: Batch::default(), t: time.elapsed_secs() };
    for k in Station::ALL.into_iter().filter(|k| near(k.x(), 90.0)) {
        match k {
            Station::Medic => medic(&mut d, &mut lights),
            Station::Radio => radio(&mut d),
            Station::Power => engine(&mut d, &mut lights, *wheel),
            Station::Store => store(&mut d),
            Station::Bench => bench(&mut d, &mut lights),
        }
    }
    if near(land::FUEL, 60.0) {
        let g = land::ground(d.map, land::FUEL);
        for k in 0..h.jobs.stock[Load::Fuel as usize].min(6) as i32 {
            let at = g + Vec2::new(-24.0 + (k % 3) as f32 * 24.0, if k < 3 { 0.0 } else { 27.0 });
            drum(&mut d.back, at, 0.85 + 0.3 * luck(k + 60));
        }
    }
    if near((land::TOWER.0 + land::TOWER.1) * 0.5, 120.0) {
        tower(&mut d);
    }
    if near(land::BARN.0 + land::BARN.1 * 0.5, 400.0) {
        let y = land::ground(d.map, land::LOFT.0).y + land::LOFT.2;
        for x in [land::LOFT.0 + 6.0, land::LOFT.1 - 2.0] {
            d.back.bar(Vec2::new(x, y), Vec2::new(x, y + 26.0), 3.4, srgb(0.3, 0.22, 0.14));
        }
    }
    for p in h.jobs.piles.iter().filter(|p| near(p.at.x, 40.0)) {
        load(&mut d.back, p.at + Vec2::Y * 7.0, 1.0, p.load);
    }
    // In the arms of who carries it.
    for (f, l) in h.farmers.iter().filter_map(|f| Some((f, f.load?))) {
        if let Some(s) = sim.0.soldier(f.id).filter(|s| s.alive && near(s.pos.x, 40.0)) {
            let up = if h.jobs.of(f.id) == Some(Station::Power) { 26.0 } else { s.height() * 0.5 };
            load(&mut d.front, s.pos + Vec2::new(s.facing * 13.0, up), s.facing, l);
        }
    }
    for q in h.jobs.sentries.iter().filter(|q| near(q.at.x, 80.0)) {
        sentry(&mut d, &mut lights, q);
    }
    let Draw { mut back, mut front, mut glow, t, .. } = d;
    marks::ways(&mut back, &mut glow, &sim.0.map, sim.0.soldier(me.0).filter(|s| s.alive).map(|s| s.pos), &near, t);
    marks::targets(&mut glow, &sim.0, h, me.0, &near, t);
    for (layer, mesh) in &layers {
        let batch = match layer {
            Layer::Back => &mut back,
            Layer::Front => &mut front,
            Layer::Glow => &mut glow,
        };
        std::mem::take(batch).write(&mut meshes.get_mut(&mesh.0).unwrap());
    }
}

impl Draw<'_> {
    fn ground(&self, k: Station) -> Vec2 {
        land::ground(self.map, k.x())
    }

    /// A small lamp that hangs on a wire, so the place is found in the dark. It needs the generator.
    fn lamp(&mut self, lights: &mut MessageWriter<LightFlash>, at: Vec2, tint: Vec3) {
        self.back.solid(at + Vec2::Y * 3.0, Vec2::new(9.0, 3.0), 0.0, srgb(0.14, 0.14, 0.14));
        if self.h.jobs.on {
            self.glow.sprite(at, 9.0, (tint * 5.0).extend(0.9));
            self.glow.sprite(at - Vec2::Y * 14.0, 120.0, tint.extend(0.3));
            lights.write(LightFlash { pos: at, color: LinearRgba::rgb(tint.x, tint.y, tint.z) * 2.2, radius: 300.0, life: 0.0, cone: Vec2::ZERO });
        }
    }
}

/// An open tent with a red cross, and a stretcher.
fn medic(d: &mut Draw, lights: &mut MessageWriter<LightFlash>) {
    let g = d.ground(Station::Medic);
    let at = |x: f32, y: f32| g + Vec2::new(x, y);
    let (canvas, pole) = (srgb(0.5, 0.49, 0.42), srgb(0.28, 0.21, 0.14));
    d.back.quad([at(-46.0, 0.0), at(46.0, 0.0), at(38.0, 62.0), at(-38.0, 62.0)], FLAT, [tone(canvas, 0.16), tone(canvas, 0.16), tone(canvas, 0.34), tone(canvas, 0.34)]);
    d.back.quad([at(-54.0, 56.0), at(54.0, 56.0), at(8.0, 84.0), at(-8.0, 84.0)], FLAT, [tone(canvas, 0.7), tone(canvas, 0.7), tone(canvas, 1.2), tone(canvas, 1.2)]);
    for x in [-46.0, 46.0] {
        d.back.bar(at(x, -3.0), at(x * 0.86, 62.0), 3.4, pole);
    }
    let red = srgb(0.72, 0.09, 0.07);
    d.back.solid(at(0.0, 68.0), Vec2::new(15.0, 15.0), 0.0, srgb(0.78, 0.76, 0.7));
    d.back.solid(at(0.0, 68.0), Vec2::new(12.0, 4.0), 0.0, red);
    d.back.solid(at(0.0, 68.0), Vec2::new(4.0, 12.0), 0.0, red);
    d.back.prop(at(10.0, 15.0), Vec2::new(52.0, 4.0), 0.0, tone(canvas, 0.8));
    for x in [-12.0, 32.0] {
        d.back.bar(at(x - 4.0, 0.0), at(x + 4.0, 14.0), 2.0, pole);
        d.back.bar(at(x + 4.0, 0.0), at(x - 4.0, 14.0), 2.0, pole);
    }
    d.back.prop(at(-30.0, 9.0), Vec2::new(17.0, 14.0), 0.0, srgb(0.44, 0.43, 0.38));
    d.back.solid(at(-30.0, 9.0), Vec2::new(8.0, 2.6), 0.0, red);
    d.back.solid(at(-30.0, 9.0), Vec2::new(2.6, 8.0), 0.0, red);
    d.lamp(lights, at(-18.0, 52.0), Vec3::new(1.0, 0.86, 0.66));
}

/// A second set with a headphone and a big dial, beside the one that sends.
fn radio(d: &mut Draw) {
    let g = d.ground(Station::Radio);
    let at = |x: f32, y: f32| g + Vec2::new(x, y);
    let (wood, case) = (srgb(0.32, 0.24, 0.16), srgb(0.25, 0.28, 0.2));
    d.back.prop(at(0.0, 22.0), Vec2::new(48.0, 4.0), 0.0, wood);
    for x in [-20.0, 20.0] {
        d.back.bar(at(x, 0.0), at(x, 21.0), 3.4, tone(wood, 0.75));
    }
    d.back.prop(at(-3.0, 35.0), Vec2::new(34.0, 21.0), 0.0, case);
    let c = d.h.jobs.crew(Station::Radio);
    let glass = at(-3.0, 38.5);
    d.back.solid(glass, Vec2::new(26.0, 8.0), 0.0, srgb(0.08, 0.07, 0.03));
    if d.h.radio().level > 0 {
        d.glow.rect(glass - Vec2::new(12.0, 3.0), glass + Vec2::new(12.0, 3.0), Vec4::new(0.9, 0.6, 0.2, 0.5), Vec4::new(0.9, 0.6, 0.2, 0.5));
        d.glow.solid(glass + Vec2::X * (c.part - 0.5) * 22.0, Vec2::new(1.0, 7.0), 0.0, Vec4::new(3.6, 0.6, 0.3, 0.9));
    }
    d.back.bar(at(-14.0, 29.0), at(-9.0, 29.0), 4.4, tone(case, 0.45));
    d.back.bar(at(3.0, 29.0), at(8.0, 29.0), 4.4, tone(case, 0.45));
    d.back.bar(at(18.0, 24.0), at(18.0, 60.0), 1.0, srgb(0.2, 0.2, 0.2));
}

/// The generator. It shakes while it runs, and steams when it gets hot.
fn engine(d: &mut Draw, lights: &mut MessageWriter<LightFlash>, wheel: f32) {
    let (on, strain, fuel) = (d.h.jobs.on, d.h.jobs.strain, d.h.jobs.fuel);
    let shake = if on { Vec2::new((d.t * 71.0).sin(), (d.t * 83.0).sin()) * (0.35 + 0.8 * strain) } else { Vec2::ZERO };
    let g = d.ground(Station::Power) + shake;
    let at = |x: f32, y: f32| g + Vec2::new(x, y);
    let (green, iron, dark) = (srgb(0.2, 0.3, 0.2), srgb(0.2, 0.2, 0.21), srgb(0.07, 0.07, 0.075));
    for x in [-24.0, 24.0] {
        d.back.solid(at(x, 3.0), Vec2::new(12.0, 6.0), 0.0, dark);
    }
    d.back.prop(at(0.0, 10.0), Vec2::new(66.0, 7.0), 0.0, iron);
    d.back.prop(at(10.0, 28.0), Vec2::new(40.0, 28.0), 0.0, green);
    for k in 0..4 {
        d.back.solid(at(-1.0 + k as f32 * 7.0, 28.0), Vec2::new(3.0, 19.0), 0.0, tone(green, 0.4));
    }
    // The tank shows how full it is.
    d.back.prop(at(10.0, 49.0), Vec2::new(36.0, 12.0), 0.0, srgb(0.5, 0.18, 0.09));
    d.back.solid(at(10.0, 49.0), Vec2::new(28.0, 3.6), 0.0, dark);
    let low = if fuel < 0.2 { Vec4::new(4.0, 0.6, 0.2, 0.9) } else { Vec4::new(2.6, 1.9, 0.7, 0.8) };
    d.glow.rect(at(-4.0, 47.4), at(-4.0 + 28.0 * fuel, 50.6), low, low);
    let hub = at(-23.0, 27.0);
    for r in [15.0, 12.0] {
        for k in 0..12 {
            let p = |k: i32| hub + Vec2::from_angle(k as f32 * 0.5236) * r;
            d.back.bar(p(k), p(k + 1), 3.0, if r > 13.0 { iron } else { dark });
        }
    }
    for k in 0..3 {
        d.back.streak(hub + Vec2::from_angle(-wheel + k as f32 * 2.094) * 13.0, hub, 1.6, iron, tone(iron, 1.4));
    }
    let pipe = at(27.0, 66.0);
    d.back.bar(at(27.0, 42.0), pipe, 4.4, dark);
    if on {
        for k in 0..5 {
            let a = (d.t * 0.9 + k as f32 * 0.2).fract();
            d.back.sprite(pipe + Vec2::new(26.0 * a * a, 8.0 + 64.0 * a), 8.0 + 26.0 * a, Vec4::new(0.07, 0.07, 0.075, 0.5 * (1.0 - a)));
        }
    }
    if strain > 0.55 {
        for k in 0..6 {
            let a = (d.t * 1.7 + k as f32 * 0.17).fract();
            d.back.sprite(at(-4.0 + 5.0 * k as f32, 46.0 + 46.0 * a), 8.0 + 24.0 * a, Vec4::new(0.6, 0.6, 0.62, (strain - 0.4) * (1.0 - a)));
        }
    }
    // One light for the whole farm: green when it runs, red when it stands.
    let tint = if !on { Vec3::new(1.0, 0.12, 0.06) * if (d.t * 5.0).sin() > 0.0 { 1.0 } else { 0.2 } } else if strain > 0.7 { Vec3::new(1.0, 0.5, 0.1) } else { Vec3::new(0.2, 1.0, 0.35) };
    let bulb = at(-6.0, 45.0);
    d.glow.sprite(bulb, 7.0, (tint * 5.0).extend(0.9));
    d.glow.sprite(bulb, 60.0, tint.extend(0.35));
    lights.write(LightFlash { pos: bulb, color: LinearRgba::rgb(tint.x, tint.y, tint.z) * 1.6, radius: 200.0, life: 0.0, cone: Vec2::ZERO });
}

fn drum(b: &mut Batch, foot: Vec2, shade: f32) {
    let red = tone(srgb(0.46, 0.14, 0.08), shade);
    b.prop(foot + Vec2::Y * 13.0, Vec2::new(20.0, 26.0), 0.0, red);
    for y in [8.0, 18.0] {
        b.solid(foot + Vec2::Y * y, Vec2::new(21.0, 1.6), 0.0, tone(red, 1.5));
    }
}

/// Shelves with a pile for each kind of ammunition, as high as there is of it.
fn store(d: &mut Draw) {
    let g = d.ground(Station::Store);
    let wood = srgb(0.3, 0.23, 0.15);
    let at = |x: f32, y: f32| g + Vec2::new(x, y);
    d.back.rect(at(-48.0, 0.0), at(48.0, 60.0), tone(wood, 0.14), tone(wood, 0.24));
    for y in [2.0, 32.0, 61.0] {
        d.back.prop(at(0.0, y), Vec2::new(100.0, 4.0), 0.0, wood);
    }
    for x in [-49.0, 0.0, 49.0] {
        d.back.bar(at(x, 0.0), at(x, 63.0), 4.0, tone(wood, 0.85));
    }
    for (k, what) in [Load::Belts, Load::Fuel].into_iter().enumerate() {
        let foot = at(-37.0 + (k % 2) as f32 * 49.0, 4.0);
        for n in 0..d.h.jobs.stock[k].min(6) {
            let p = foot + Vec2::new((n % 3) as f32 * 13.0, 5.0 + (n / 3) as f32 * 11.0);
            load(&mut d.back, p, 0.75, what);
        }
    }
}

/// The bench with a vice and tools, and on it what is being made.
fn bench(d: &mut Draw, lights: &mut MessageWriter<LightFlash>) {
    let g = d.ground(Station::Bench);
    let at = |x: f32, y: f32| g + Vec2::new(x, y);
    let (wood, steel) = (srgb(0.36, 0.27, 0.17), srgb(0.24, 0.25, 0.26));
    d.back.rect(at(-40.0, 30.0), at(40.0, 72.0), tone(wood, 0.2), tone(wood, 0.35));
    // A saw, a hammer and two spanners on the wall.
    d.back.quad([at(-32.0, 60.0), at(-14.0, 57.0), at(-14.0, 62.0), at(-32.0, 65.0)], FLAT, [steel, steel, tone(steel, 1.7), tone(steel, 1.7)]);
    d.back.bar(at(-3.0, 48.0), at(-3.0, 64.0), 2.4, wood);
    d.back.solid(at(-3.0, 64.0), Vec2::new(11.0, 5.0), 0.0, steel);
    for x in [12.0, 20.0] {
        d.back.bar(at(x, 48.0), at(x, 63.0), 2.0, tone(steel, 1.3));
    }
    d.back.prop(at(0.0, 26.0), Vec2::new(88.0, 6.0), 0.0, wood);
    for x in [-36.0, 36.0] {
        d.back.bar(at(x, 0.0), at(x, 24.0), 5.0, tone(wood, 0.75));
    }
    d.back.prop(at(30.0, 34.0), Vec2::new(14.0, 9.0), 0.0, steel);
    let c = d.h.jobs.crew(Station::Bench);
    if c.part > 0.0 {
        let what = kickback_sim::horde::jobs::MAKES[c.pick as usize].0;
        load(&mut d.back, at(-6.0, 35.0), 0.6 + 0.1 * c.step as f32, what);
    }
    d.lamp(lights, at(0.0, 80.0), Vec3::new(1.0, 0.78, 0.45));
}

fn tower(d: &mut Draw) {
    let (a, b, high) = land::TOWER;
    let (left, right) = (land::ground(d.map, a), land::ground(d.map, b));
    let deck = left.y + high;
    let wood = srgb(0.3, 0.23, 0.15);
    let leg = |side: f32, k: f32| {
        let foot = if side < 0.0 { left - Vec2::X * 6.0 } else { right + Vec2::X * 6.0 };
        foot.lerp(Vec2::new(if side < 0.0 { a + 7.0 } else { b - 7.0 }, deck), k)
    };
    for k in 0..4 {
        let (low, up) = (k as f32 / 4.0, (k as f32 + 1.0) / 4.0);
        d.back.bar(leg(-1.0, low), leg(1.0, up), 3.0, tone(wood, 0.7));
        d.back.bar(leg(1.0, low), leg(-1.0, up), 3.0, tone(wood, 0.7));
        d.back.bar(leg(-1.0, up), leg(1.0, up), 3.4, tone(wood, 0.85));
    }
    for side in [-1.0, 1.0] {
        d.back.bar(leg(side, 0.0) - Vec2::Y * 5.0, leg(side, 1.0), 7.0, wood);
    }
    // Rail and roof.
    for x in [a + 14.0, b - 4.0] {
        d.back.bar(Vec2::new(x, deck), Vec2::new(x, deck + 92.0), 3.6, wood);
    }
    d.back.bar(Vec2::new(a + 30.0, deck + 24.0), Vec2::new(b, deck + 24.0), 3.0, tone(wood, 1.1));
    let tin = srgb(0.28, 0.29, 0.3);
    let (l, r) = (Vec2::new(a - 6.0, deck + 90.0), Vec2::new(b + 8.0, deck + 90.0));
    let top = Vec2::new((a + b) * 0.5, deck + 116.0);
    d.back.quad([l, r, top + Vec2::X * 6.0, top - Vec2::X * 6.0], FLAT, [tone(tin, 0.5), tone(tin, 0.5), tone(tin, 1.3), tone(tin, 1.3)]);
}

/// One load, about as big as a pair of arms can hold.
fn load(b: &mut Batch, at: Vec2, k: f32, what: Load) {
    let olive = srgb(0.25, 0.28, 0.17);
    let size = k.abs();
    let side = k.signum();
    match what {
        Load::Belts => {
            b.prop(at, Vec2::new(16.0, 11.0) * size, 0.0, olive);
            let brass = srgb(0.62, 0.47, 0.2);
            for n in 0..5 {
                b.solid(at + Vec2::new((n as f32 - 2.0) * 3.0, 6.6) * size, Vec2::new(1.8, 4.0) * size, 0.0, brass);
            }
        }
        Load::Fuel => {
            b.prop(at, Vec2::new(13.0, 16.0) * size, 0.0, srgb(0.5, 0.15, 0.08));
            b.bar(at + Vec2::new(-4.0, 10.0) * size, at + Vec2::new(4.0, 10.0) * size, 2.0 * size, srgb(0.2, 0.06, 0.04));
            b.bar(at + Vec2::new(side * 5.0, 7.0) * size, at + Vec2::new(side * 9.0, 12.0) * size, 2.6 * size, srgb(0.2, 0.2, 0.2));
        }
        Load::Medkit => {
            b.prop(at, Vec2::new(15.0, 11.0) * size, 0.0, srgb(0.55, 0.54, 0.48));
            b.solid(at, Vec2::new(8.0, 2.4) * size, 0.0, srgb(0.72, 0.09, 0.07));
            b.solid(at, Vec2::new(2.4, 8.0) * size, 0.0, srgb(0.72, 0.09, 0.07));
        }
        Load::Boards => {
            for n in 0..3 {
                b.prop(at + Vec2::new(0.0, (n as f32 - 1.0) * 4.4) * size, Vec2::new(34.0, 4.0) * size, 0.05 * side, tone(srgb(0.42, 0.31, 0.19), 0.8 + 0.2 * n as f32));
            }
        }
        Load::Gears => {
            let steel = srgb(0.36, 0.36, 0.36);
            for (x, y, r) in [(-4.0, 0.0, 6.0), (5.0, 3.0, 4.5)] {
                let c = at + Vec2::new(x, y) * size;
                for n in 0..8 {
                    let a = Vec2::from_angle(n as f32 * 0.785) * r * size;
                    b.solid(c + a, Vec2::splat(3.4) * size, a.to_angle(), steel);
                }
                b.solid(c, Vec2::splat(r * 1.4) * size, 0.4, tone(steel, 0.7));
            }
        }
        Load::Sentry => {
            let steel = srgb(0.22, 0.24, 0.22);
            b.prop(at, Vec2::new(18.0, 10.0) * size, 0.2 * side, steel);
            b.bar(at + Vec2::new(side * 8.0, 2.0) * size, at + Vec2::new(side * 22.0, 5.0) * size, 2.4 * size, srgb(0.09, 0.09, 0.09));
            b.bar(at + Vec2::new(-6.0, -5.0) * size, at + Vec2::new(-10.0, -11.0) * size, 2.0 * size, steel);
        }
    }
}

/// Three legs, a gun and a lamp: green when it works, dark without current, red when it is jammed.
fn sentry(d: &mut Draw, lights: &mut MessageWriter<LightFlash>, q: &Sentry) {
    let (steel, dark, olive) = (srgb(0.24, 0.26, 0.23), srgb(0.09, 0.09, 0.09), srgb(0.27, 0.29, 0.18));
    let pivot = q.at + Vec2::Y * 28.0;
    for x in [-14.0, 0.0, 14.0] {
        d.back.bar(q.at + Vec2::X * x, pivot, 2.6, steel);
    }
    d.back.prop(q.at + Vec2::new(-q.facing * 9.0, 9.0), Vec2::new(13.0, 11.0), 0.0, olive);
    let works = d.h.jobs.on && !q.jam && q.ammo > 0 && d.h.phase == Phase::Fight;
    let droop = if works { q.aim } else { Vec2::new(q.facing, -0.35).to_angle() };
    let dir = Vec2::from_angle(if q.aim == 0.0 && q.facing < 0.0 && works { std::f32::consts::PI } else { droop });
    let angle = dir.to_angle();
    d.front.prop(pivot + Vec2::Y * 3.0, Vec2::new(24.0, 10.0), angle, steel);
    for y in 0..q.level as i32 {
        let off = dir.perp() * (y as f32 - (q.level - 1) as f32 * 0.5) * 2.6;
        d.front.bar(pivot + Vec2::Y * 3.0 + dir * 10.0 + off, pivot + Vec2::Y * 3.0 + dir * 27.0 + off, 1.9, dark);
        d.front.solid(pivot + Vec2::Y * 3.0 - dir * (8.0 - 3.0 * y as f32), Vec2::new(1.6, 7.0), angle, srgb(0.75, 0.56, 0.16));
    }
    let bulb = pivot + Vec2::new(-q.facing * 5.0, 11.0);
    let tint = if q.jam {
        Vec3::new(1.0, 0.14, 0.06) * if q.lit() { 1.0 } else { 0.12 }
    } else if !d.h.jobs.on {
        return;
    } else if q.ammo == 0 {
        Vec3::new(1.0, 0.55, 0.1)
    } else {
        Vec3::new(0.2, 1.0, 0.35)
    };
    d.glow.sprite(bulb, 7.0, (tint * 5.0).extend(0.9));
    d.glow.sprite(bulb, if q.jam { 90.0 } else { 34.0 }, tint.extend(0.4));
    if q.jam {
        lights.write(LightFlash { pos: bulb, color: LinearRgba::rgb(tint.x, tint.y, tint.z) * 2.4, radius: 220.0, life: 0.0, cone: Vec2::ZERO });
    } else if works {
        fan(&mut d.glow, d.map, bulb, angle, 0.03, 420.0, 2.0, 2, Vec4::new(0.3, 1.0, 0.4, 0.1));
    }
}
