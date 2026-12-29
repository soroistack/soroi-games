//! What the players build at the `SITES`: chalk lines where nothing stands yet, then sandbags, wire, guns, mines, lamps and
//! boards in two levels, which wear down under the claws of the dead.

use bevy::{camera::visibility::NoFrustumCulling, prelude::*, sprite_render::AlphaMode2d};
use kickback_sim::{
    horde::{Build, BuildKind, Phase, SITES, Site, map as land},
    map::Map,
};

use super::scene::Farm;
use crate::{
    Noise, NoiseKind, Scatter, ScatterKind, Sim,
    camera::MainCamera,
    fixtures::fan,
    fx::{Additive, Batch, GlowMaterial, empty_mesh, sandbag, soft_dot, srgb, tone},
    lighting::{LightFlash, PropMaterial, WritesDepth},
    z,
};

const BACK: f32 = z::SOLDIERS - 5.8;
/// In front of every soldier, so the bags hide their legs.
const FRONT: f32 = z::SOLDIERS + 9.2;
const GLOW: f32 = z::SOLDIERS - 5.0;
const HAMMER_EVERY: f32 = 0.42;

pub struct BuildsPlugin;

impl Plugin for BuildsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, draw.run_if(super::playing));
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
    let glow = glows.add(GlowMaterial { base, extension: Additive { after: z::LIGHTS + 0.25 - GLOW } });
    commands.spawn((Layer::Glow, Farm, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(glow), Transform::from_xyz(0.0, 0.0, GLOW), NoFrustumCulling));
}

/// How one site looks now, a little behind what it is.
#[derive(Clone, Copy, Default)]
struct Shown {
    level: u8,
    /// Seconds since the level changed.
    age: f32,
    hammer: f32,
}

struct Draw<'a> {
    map: &'a Map,
    back: Batch,
    front: Batch,
    glow: Batch,
    t: f32,
}

impl Draw<'_> {
    fn ground(&self, x: f32) -> Vec2 {
        land::ground(self.map, x)
    }
}

#[allow(clippy::too_many_arguments)]
fn draw(
    sim: Res<Sim>,
    time: Res<Time>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    layers: Query<(&Layer, &Mesh2d)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut lights: MessageWriter<LightFlash>,
    mut scatter: MessageWriter<Scatter>,
    mut noises: MessageWriter<Noise>,
    mut shown: Local<(u64, Vec<Shown>)>,
) {
    let h = sim.0.horde.as_deref().unwrap();
    let map = &sim.0.map;
    if shown.0 != map.seed {
        *shown = (map.seed, h.builds.iter().map(|b| Shown { level: b.level, age: 9.0, hammer: 0.0 }).collect());
    }
    let Projection::Orthographic(o) = camera.1 else { return };
    let (center, half) = (camera.0.translation.x, o.area.width() * 0.5);
    let mut d = Draw { map, back: Batch::default(), front: Batch::default(), glow: Batch::default(), t: time.elapsed_secs() };
    for ((site, build), was) in SITES.iter().zip(&h.builds).zip(&mut shown.1) {
        let foot = d.ground(site.x);
        was.age += time.delta_secs();
        if build.level != was.level {
            let lost = build.level < was.level;
            *was = Shown { level: build.level, age: 0.0, hammer: 0.0 };
            let (min, max) = (foot - Vec2::new(site.width * 0.5, 0.0), foot + Vec2::new(site.width * 0.5, 36.0));
            if lost {
                scatter.write(Scatter { kind: ScatterKind::Shards(Vec3::new(0.2, 0.15, 0.08)), min, max, push: Vec2::new(-site.side * 60.0, 110.0) });
                scatter.write(Scatter { kind: ScatterKind::Splinters(Vec3::new(0.12, 0.08, 0.05)), min, max, push: Vec2::new(-site.side * 40.0, 120.0) });
                scatter.write(Scatter { kind: ScatterKind::Dust, min, max, push: Vec2::ZERO });
                noises.write(Noise { kind: NoiseKind::Crack, pos: foot, volume: 1.0 });
                noises.write(Noise { kind: NoiseKind::Thud, pos: foot, volume: 1.0 });
            } else {
                scatter.write(Scatter { kind: ScatterKind::Trickle, min, max, push: Vec2::ZERO });
                noises.write(Noise { kind: NoiseKind::Thud, pos: foot, volume: 0.5 });
            }
        }
        // The work falls back when nobody hammers, so only a rise is a blow.
        if build.work > 0.0 && sim.0.soldiers.iter().any(|s| s.alive && s.input.use_key && (s.pos.x - site.x).abs() < site.width * 0.5 + 24.0 && h.farmer(s.id).is_some()) {
            was.hammer -= time.delta_secs();
            if was.hammer <= 0.0 {
                was.hammer = HAMMER_EVERY;
                noises.write(Noise { kind: NoiseKind::Hammer, pos: foot, volume: 0.7 });
            }
        }
        if (site.x - center).abs() > half + if site.kind == BuildKind::Lamp { 1200.0 } else { 200.0 } {
            continue;
        }
        if site.kind == BuildKind::Radio {
            continue;
        }
        if build.level == 0 {
            if h.phase == Phase::Build || build.work > 0.0 {
                outline(&mut d, site, build.work);
            }
            if build.work == 0.0 {
                continue;
            }
        }
        // Fresh work bounces up out of the ground and settles.
        let up = if build.level == 0 { build.work * 0.8 } else { 1.0 - 0.2 * (-was.age * 7.0).exp() * (was.age * 22.0).cos() };
        let level = build.level.max(1);
        let hp = if build.level == 0 { 1.0 } else { build.hp };
        match site.kind {
            BuildKind::Bags => bags(&mut d, site, level, hp, up),
            BuildKind::Wire => wire(&mut d, site, level, hp, up),
            BuildKind::Gun => pit(&mut d, site, level, build),
            BuildKind::Mines => mines(&mut d, site, level, hp, up),
            BuildKind::Lamp => lamp(&mut d, &mut lights, site, level, hp, build.level > 0 && h.jobs.on, up),
            BuildKind::Boards => boards(&mut d, site, level, hp, up),
            BuildKind::Radio => {}
        }
    }
    let Draw { mut back, mut front, mut glow, .. } = d;
    for (layer, mesh) in &layers {
        let batch = match layer {
            Layer::Back => &mut back,
            Layer::Front => &mut front,
            Layer::Glow => &mut glow,
        };
        std::mem::take(batch).write(&mut meshes.get_mut(&mesh.0).unwrap());
    }
}

fn luck(k: i32) -> f32 {
    ((k as f32 * 12.9898).sin() * 43758.547).fract().abs()
}

/// How high the finished thing is, for its outline.
fn tall(kind: BuildKind) -> f32 {
    match kind {
        BuildKind::Bags => 30.0,
        BuildKind::Wire => 26.0,
        BuildKind::Gun => 34.0,
        BuildKind::Mines => 9.0,
        BuildKind::Lamp => 150.0,
        BuildKind::Boards => 58.0,
        BuildKind::Radio => 0.0,
    }
}

/// A chalk line on the ground, corner stakes with a rag, and dashes as high as the thing will be.
fn outline(d: &mut Draw, site: &Site, work: f32) {
    let half = site.width * 0.5;
    let high = tall(site.kind);
    let pulse = 0.5 + 0.18 * (d.t * 2.2).sin() + 0.3 * work;
    let chalk = Vec4::new(1.0, 0.9, 0.66, pulse);
    let (a, c) = (d.ground(site.x - half), d.ground(site.x + half));
    let dash = |glow: &mut Batch, from: Vec2, to: Vec2| {
        let n = (from.distance(to) / 11.0).max(1.0) as i32;
        for k in 0..n {
            let at = |k: f32| from.lerp(to, k / n as f32);
            glow.streak(at(k as f32 + 0.15), at(k as f32 + 0.7), 1.1, chalk, chalk);
        }
    };
    let (up_a, up_c) = (a + Vec2::Y * high, c + Vec2::Y * high);
    for (from, to) in [(a, up_a), (c, up_c), (up_a, up_c), (a + Vec2::Y, c + Vec2::Y)] {
        dash(&mut d.glow, from, to);
    }
    let wood = srgb(0.42, 0.33, 0.22);
    for (at, side) in [(a, -1.0f32), (c, 1.0)] {
        d.back.bar(at - Vec2::Y * 3.0, at + Vec2::new(side * 1.5, 17.0), 2.6, wood);
        let flutter = 2.0 * (d.t * 5.0 + at.x).sin();
        let rag = at + Vec2::new(side * 1.5, 16.0);
        d.back.quad([rag, rag + Vec2::new(9.0, flutter - 1.0), rag + Vec2::new(8.0, flutter - 6.0), rag - Vec2::Y * 6.0], [[0.5, 0.5]; 4], [srgb(0.75, 0.24, 0.15); 4]);
    }
}

/// A wall of sandbags. The second level is a row higher, with boards and a steel sheet in front.
fn bags(d: &mut Draw, site: &Site, level: u8, hp: f32, up: f32) {
    let rows = if level > 1 { 5 } else { 4 };
    let foot = d.ground(site.x);
    let wide = site.width + 8.0;
    if level > 1 {
        let wood = srgb(0.33, 0.25, 0.16);
        for x in [-0.42, 0.0, 0.42] {
            d.back.bar(foot + Vec2::new(x * wide, -4.0), foot + Vec2::new(x * wide, 50.0 * up), 5.0, wood);
        }
        d.back.bar(foot + Vec2::new(-0.48 * wide, 45.0 * up), foot + Vec2::new(0.48 * wide, 45.0 * up), 5.0, tone(wood, 1.15));
    }
    for row in 0..rows {
        let n = 5 - row / 2;
        for k in 0..n {
            // The top goes first.
            let holds = 0.16 * row as f32 + 0.22 * luck(row * 9 + k + site.x as i32);
            if hp < holds {
                continue;
            }
            let x = (k as f32 - (n - 1) as f32 * 0.5) * 15.6 + if row % 2 == 0 { 0.0 } else { 3.0 };
            let worn = (1.0 - hp) * 5.0 * (luck(row * 5 + k) - 0.5);
            let at = Vec2::new(foot.x + x + worn, d.map.ground_height(foot.x + x) + (4.0 + row as f32 * 7.7) * up + worn * 0.3);
            sandbag(&mut d.front, at, Vec2::new(17.0, 9.4 * up.max(0.3)), 0.8 + 0.28 * luck(row * 13 + k * 3), (row + k) % 2 == 0);
        }
    }
    if level > 1 && hp > 0.35 {
        let steel = srgb(0.3, 0.31, 0.32);
        let at = foot + Vec2::new(site.side * (wide * 0.5 - 4.0), 19.0 * up);
        d.front.prop(at, Vec2::new(5.0, 40.0 * up), -site.side * 0.12, steel);
        for k in 0..((1.0 - hp) * 12.0) as i32 {
            d.front.solid(at + Vec2::new(0.6, 30.0 * (luck(k + 3) - 0.5)), Vec2::new(2.4, 2.4), 0.4, tone(steel, 0.25));
        }
    }
}

/// Boards nailed over a door, criss-cross on the second level. The lowest go last.
fn boards(d: &mut Draw, site: &Site, level: u8, hp: f32, up: f32) {
    let foot = d.ground(site.x);
    let wood = srgb(0.42, 0.31, 0.19);
    for x in [-15.0, 15.0] {
        d.back.bar(foot + Vec2::new(x, -3.0), foot + Vec2::new(x, 60.0 * up), 5.0, tone(wood, 0.6));
    }
    for k in 0..6 + 3 * (level as i32 - 1) {
        if hp < 0.12 * (k % 6) as f32 + 0.2 * luck(k * 5 + site.x as i32) {
            continue;
        }
        let at = foot + Vec2::new(3.0 * (luck(k + 21) - 0.5), (6.0 + 9.6 * (k % 6) as f32) * up);
        let (tilt, long) = if k < 6 { (0.22 * (luck(k + 31) - 0.5), 38.0) } else { (0.75 - 1.5 * (k % 2) as f32, 46.0) };
        d.front.prop(at, Vec2::new(long, 7.6), tilt, tone(wood, 0.75 + 0.4 * luck(k + 11)));
        for side in [-14.0, 14.0] {
            d.front.solid(at + Vec2::from_angle(tilt) * side, Vec2::splat(1.8), tilt, srgb(0.12, 0.12, 0.12));
        }
    }
}

/// Coils between crossed stakes.
fn wire(d: &mut Draw, site: &Site, level: u8, hp: f32, up: f32) {
    let wood = srgb(0.32, 0.25, 0.17);
    let rust = srgb(0.42, 0.33, 0.27);
    let half = site.width * 0.5;
    for k in 0..5 {
        let g = d.ground(site.x - half + k as f32 * site.width / 4.0);
        let lean = if hp < luck(k + 50) * 0.7 { 13.0 } else { 0.0 };
        d.back.bar(g + Vec2::new(-9.0, -3.0), g + Vec2::new(8.0 + lean, (25.0 - lean) * up), 3.4, wood);
        d.back.bar(g + Vec2::new(9.0, -3.0), g + Vec2::new(-8.0 + lean, (25.0 - lean) * up), 3.4, tone(wood, 0.8));
    }
    let loops = 11;
    for row in 0..level as i32 {
        for k in 0..loops {
            if hp < luck(k + row * 17 + site.x as i32) * 0.85 {
                continue;
            }
            let x = site.x - half + 8.0 + (k as f32 + row as f32 * 0.5) * (site.width - 16.0) / loops as f32;
            let r = Vec2::new(11.0, 11.5 * up);
            let c = Vec2::new(x, d.map.ground_height(x) + r.y * 0.9 + row as f32 * 13.0 * up);
            let batch = if k % 2 == 0 { &mut d.front } else { &mut d.back };
            let point = |i: i32| c + Vec2::from_angle(i as f32 * std::f32::consts::TAU / 10.0) * r;
            for i in 0..10 {
                batch.streak(point(i), point(i + 1), 0.55, rust, tone(rust, 1.3));
                if i % 2 == 0 {
                    let out = (point(i) - c).normalize_or(Vec2::Y);
                    batch.streak(point(i) - out * 2.0, point(i) + out * 2.6, 0.45, rust, rust);
                }
            }
        }
    }
}

/// The gun itself is drawn with the other guns. Here is what stands around it.
fn pit(d: &mut Draw, site: &Site, level: u8, build: &Build) {
    let foot = d.ground(site.x);
    let wood = srgb(0.33, 0.25, 0.16);
    let olive = srgb(0.23, 0.26, 0.16);
    if build.level == 0 {
        // Boxes come first.
        d.back.prop(foot + Vec2::new(-8.0, 7.0), Vec2::new(26.0, 13.0), 0.0, olive);
        if build.work > 0.5 {
            d.back.prop(foot + Vec2::new(6.0, 19.0), Vec2::new(24.0, 11.0), 0.06, tone(olive, 1.2));
        }
        return;
    }
    let behind = -site.side * 30.0;
    d.back.prop(foot + Vec2::new(behind, 7.0), Vec2::new(24.0, 13.0), 0.0, olive);
    if level > 1 {
        // A roof of logs on posts keeps splinters off.
        for x in [-34.0, 34.0] {
            d.back.bar(foot + Vec2::new(x, -4.0), foot + Vec2::new(x, 66.0), 5.5, wood);
        }
        for k in 0..9 {
            let at = foot + Vec2::new(-40.0 + k as f32 * 10.0, 69.0);
            d.back.prop(at, Vec2::new(9.4, 9.0), 0.0, tone(wood, 0.8 + 0.35 * luck(k)));
        }
        for k in 0..5 {
            sandbag(&mut d.back, foot + Vec2::new(-32.0 + k as f32 * 16.0, 78.0), Vec2::new(17.0, 9.0), 0.85 + 0.2 * luck(k + 7), k % 2 == 0);
        }
    }
    if build.hp < 0.5 {
        for k in 0..5 {
            let up = (d.t * 0.4 + luck(k)).fract();
            d.back.sprite(foot + Vec2::new(26.0 * up, 24.0 + 60.0 * up), 10.0 + 28.0 * up, Vec4::new(0.05, 0.05, 0.055, 0.5 * (1.0 - up)));
        }
    }
}

/// Lids under a little earth, with small flags for our own feet.
fn mines(d: &mut Draw, site: &Site, level: u8, hp: f32, up: f32) {
    let left = (hp * 4.0).ceil() as i32;
    let half = site.width * 0.5;
    let (earth, iron) = (srgb(0.2, 0.15, 0.1), srgb(0.27, 0.28, 0.2));
    for k in 0..4 * level as i32 {
        if k / level as i32 >= left {
            continue;
        }
        let x = site.x - half + 14.0 + (k as f32 + 0.3 * luck(k + 5)) * (site.width - 28.0) / (4 * level as i32 - 1) as f32;
        let g = d.ground(x);
        d.back.quad([g + Vec2::new(-12.0, -2.0), g + Vec2::new(12.0, -2.0), g + Vec2::new(6.0, 4.0 * up), g + Vec2::new(-6.0, 4.0 * up)], [[0.5, 0.5]; 4], [tone(earth, 0.7), tone(earth, 0.7), earth, earth]);
        d.back.rect(g + Vec2::new(-6.0, 3.0 * up), g + Vec2::new(6.0, 5.6 * up), tone(iron, 0.7), tone(iron, 1.5));
        d.back.rect(g + Vec2::new(-1.6, 5.0 * up), g + Vec2::new(1.6, 7.4 * up), iron, tone(iron, 1.6));
    }
    for side in [-1.0, 1.0] {
        let g = d.ground(site.x + side * half);
        let top = g + Vec2::Y * 24.0 * up;
        d.back.bar(g - Vec2::Y * 3.0, top, 1.5, srgb(0.5, 0.5, 0.48));
        let wave = 1.6 * (d.t * 6.0 + side).sin();
        d.back.quad([top, top + Vec2::new(13.0, -3.0 + wave), top + Vec2::new(0.0, -9.0), top], [[0.5, 0.5]; 4], [srgb(0.8, 0.16, 0.1); 4]);
    }
}

/// A floodlight on a pole. It stutters when it is badly hurt.
fn lamp(d: &mut Draw, lights: &mut MessageWriter<LightFlash>, site: &Site, level: u8, hp: f32, on: bool, up: f32) {
    let foot = d.ground(site.x);
    let steel = srgb(0.23, 0.24, 0.24);
    let head = foot + Vec2::Y * 150.0 * up;
    d.back.bar(foot - Vec2::Y * 4.0, head, 4.4, srgb(0.3, 0.24, 0.17));
    for side in [-1.0, 1.0] {
        d.back.streak(foot + Vec2::Y * 100.0 * up, d.ground(site.x + side * 46.0), 0.6, steel, steel);
    }
    d.back.prop(foot + Vec2::new(-site.side * 17.0, 10.0), Vec2::new(26.0, 18.0), 0.0, srgb(0.36, 0.22, 0.1));
    let stutter = if hp < 0.4 && luck((d.t * 11.0) as i32) < 0.4 { 0.15 } else { 1.0 };
    for k in 0..level as i32 {
        let tilt = -0.13 - 0.12 * k as f32;
        let angle = if site.side > 0.0 { tilt } else { std::f32::consts::PI - tilt };
        let dir = Vec2::from_angle(angle);
        let at = head + Vec2::new(site.side * 9.0, -6.0 - 17.0 * k as f32);
        d.back.solid(at, Vec2::new(12.0, 15.0), angle, steel);
        d.back.solid(at + dir * 7.0, Vec2::new(3.0, 19.0), angle, tone(steel, 1.5));
        if !on {
            continue;
        }
        let lens = at + dir * 9.0;
        let tint = Vec3::new(1.0, 0.93, 0.76);
        let c = tint * 3.4 * stutter;
        lights.write(LightFlash { pos: lens, color: LinearRgba::rgb(c.x, c.y, c.z), radius: 1250.0, life: 0.0, cone: Vec2::new(angle, 0.17) });
        fan(&mut d.glow, d.map, lens, angle, 0.16, 1050.0, 8.0, 8, tint.extend(0.17 * stutter));
        d.glow.sprite(lens, 34.0, Vec4::new(4.6, 4.2, 3.3, 0.9 * stutter));
        d.glow.sprite(lens, 130.0, Vec4::new(0.8, 0.72, 0.55, 0.25 * stutter));
    }
}
