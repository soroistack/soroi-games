//! What stands on the training ground: signs, start lines, flags, the steel plates, the tables of the range, and the arrow
//! that shows where to go.

use bevy::{camera::visibility::NoFrustumCulling, prelude::*, sprite_render::AlphaMode2d};
use kickback_sim::{
    drill::{Drill, FLOOR, Kind, LINE, PLATE_RADIUS, POSTS, Phase, STATIONS, Target, stands},
    map::Map,
};

use super::playing;
use crate::{
    Sim,
    fx::{Additive, Batch, GlowMaterial, empty_mesh, soft_dot, srgb, tone},
    lighting::{PropMaterial, WritesDepth},
    ui_font,
    weather::gust,
    z,
};

const BACK: f32 = z::BACKDROPS + 3.6;
const GLOW: f32 = z::SOLDIERS + 9.5;
const FLAT: [[f32; 2]; 4] = [[0.5, 0.5]; 4];

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, (tidy, draw.run_if(playing)));
    }
}

/// A thing of the training ground. It is hidden on every other map.
#[derive(Component)]
struct Ground;

#[derive(Component, Clone, Copy, PartialEq)]
enum Layer {
    Back,
    Glow,
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut props: ResMut<Assets<PropMaterial>>, mut glows: ResMut<Assets<GlowMaterial>>, mut images: ResMut<Assets<Image>>) {
    let base = ColorMaterial { texture: Some(images.add(soft_dot())), alpha_mode: AlphaMode2d::Blend, ..default() };
    let prop = props.add(PropMaterial { base: base.clone(), extension: WritesDepth {} });
    commands.spawn((Layer::Back, Ground, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(prop), Transform::from_xyz(0.0, 0.0, BACK), NoFrustumCulling, Visibility::Hidden));
    let glow = glows.add(GlowMaterial { base, extension: Additive { after: z::LIGHTS + 0.4 - GLOW } });
    commands.spawn((Layer::Glow, Ground, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(glow), Transform::from_xyz(0.0, 0.0, GLOW), NoFrustumCulling, Visibility::Hidden));
    for (k, s) in STATIONS.iter().enumerate() {
        let at = Vec3::new(board(k), FLOOR + 88.0, BACK + 0.2);
        commands.spawn((Ground, Text2d::new(format!("{}  {}", k + 1, s.name)), ui_font(17.0), TextColor(Color::srgb(0.92, 0.9, 0.82)), Transform::from_translation(at), Visibility::Hidden));
    }
}

/// The middle of the sign of a station. It stands before the start flag, so that the flag never covers the words.
fn board(k: usize) -> f32 {
    STATIONS[k].start - 128.0
}

fn tidy(sim: Res<Sim>, mut things: Query<&mut Visibility, With<Ground>>) {
    let wanted = if sim.0.drill.is_some() { Visibility::Inherited } else { Visibility::Hidden };
    for mut shown in &mut things {
        shown.set_if_neq(wanted);
    }
}

fn draw(sim: Res<Sim>, time: Res<Time>, layers: Query<(&Layer, &Mesh2d)>, mut meshes: ResMut<Assets<Mesh>>) {
    let (d, map, t) = (sim.0.drill.as_ref().unwrap(), &sim.0.map, time.elapsed_secs());
    let mut back = Batch::default();
    let mut glow = Batch::default();
    let wood = srgb(0.34, 0.27, 0.18);
    for (k, s) in STATIONS.iter().enumerate() {
        let foot = at(map, board(k));
        for x in [-70.0, 70.0] {
            back.prop(foot + Vec2::new(x, 50.0), Vec2::new(7.0, 108.0), 0.0, tone(wood, 0.8));
        }
        back.prop(foot + Vec2::Y * 88.0, Vec2::new(210.0, 34.0), 0.0, wood);
        back.solid(foot + Vec2::Y * 88.0, Vec2::new(200.0, 25.0), 0.0, srgb(0.11, 0.13, 0.12));
        let live = k == d.stage;
        let green = if live && d.phase != Phase::Wait { srgb(0.3, 0.72, 0.36) } else { srgb(0.85, 0.83, 0.76) };
        if s.kind != Kind::Range {
            flag(&mut back, at(map, s.start), 84.0, green, t);
        }
        if matches!(s.kind, Kind::Move | Kind::Cover) {
            flag(&mut back, at(map, s.end), 112.0, srgb(0.9, 0.62, 0.2), t);
        }
    }
    for x in POSTS {
        flag(&mut back, at(map, x), 112.0, srgb(0.9, 0.62, 0.2), t);
    }
    tables(&mut back, map);
    back.solid(at(map, LINE) + Vec2::Y * 2.0, Vec2::new(12.0, 5.0), 0.0, srgb(0.95, 0.94, 0.88));
    flag(&mut back, at(map, LINE), 60.0, srgb(0.95, 0.94, 0.88), t);
    for target in &d.targets {
        plate(&mut back, target);
    }
    arrow(&mut glow, map, d, t);
    for (layer, mesh) in &layers {
        let batch = if *layer == Layer::Back { &mut back } else { &mut glow };
        std::mem::take(batch).write(&mut meshes.get_mut(&mesh.0).unwrap());
    }
}

fn at(map: &Map, x: f32) -> Vec2 {
    Vec2::new(x, map.ground_height(x))
}

/// A pole with a cloth that hangs in the wind.
fn flag(b: &mut Batch, foot: Vec2, high: f32, cloth: Vec4, t: f32) {
    b.prop(foot + Vec2::Y * high * 0.5, Vec2::new(4.0, high), 0.0, srgb(0.5, 0.5, 0.48));
    let wind = 0.35 + 0.3 * gust(0.22, foot.x, t);
    let top = |k: usize| {
        let u = k as f32 / 6.0;
        foot + Vec2::new(2.0 + 40.0 * u, high - 2.0 - 9.0 * u * (1.0 - wind) + 3.4 * u * (t * 5.0 - u * 5.0 + foot.x).sin())
    };
    for k in 0..6 {
        let light = 0.8 + 0.3 * (t * 5.0 - k as f32 * 0.9 + foot.x).cos();
        let drop = Vec2::Y * 24.0;
        b.quad([top(k) - drop, top(k + 1) - drop, top(k + 1), top(k)], FLAT, [tone(cloth, light * 0.8), tone(cloth, light * 0.8), tone(cloth, light), tone(cloth, light)]);
    }
}

/// A steel disc on a post. It lies back on its foot while it is down.
fn plate(b: &mut Batch, t: &Target) {
    let high = t.at.y - t.foot.y;
    let steel = srgb(0.34, 0.36, 0.38);
    b.prop(t.foot + Vec2::Y * high * 0.5, Vec2::new(4.5, high), 0.0, tone(steel, 0.7));
    b.solid(t.foot + Vec2::Y * 2.0, Vec2::new(26.0, 5.0), 0.0, tone(steel, 0.6));
    let up = 1.0 - (1.0 - t.up).powi(3);
    let middle = t.at - Vec2::Y * PLATE_RADIUS * (1.0 - up);
    let colors = [srgb(0.88, 0.86, 0.8), srgb(0.8, 0.22, 0.14), srgb(0.88, 0.86, 0.8)];
    for (radius, color) in [PLATE_RADIUS, PLATE_RADIUS * 0.68, PLATE_RADIUS * 0.34].into_iter().zip(colors) {
        disc(b, middle, Vec2::new(radius, radius * up.max(0.12)), if t.up > 0.5 { color } else { tone(color, 0.5) });
    }
}

fn disc(b: &mut Batch, at: Vec2, size: Vec2, color: Vec4) {
    let edge = |k: usize| at + Vec2::from_angle(k as f32 / 16.0 * std::f32::consts::TAU) * size;
    for k in (0..16).step_by(2) {
        b.quad([at, edge(k), edge(k + 1), edge(k + 2)], FLAT, [tone(color, 1.05), tone(color, 0.9), tone(color, 0.9), tone(color, 0.9)]);
    }
}

/// One long table under the guns of the range.
fn tables(b: &mut Batch, map: &Map) {
    let wood = srgb(0.36, 0.29, 0.2);
    for (_, x) in stands() {
        let foot = at(map, x);
        b.prop(foot + Vec2::Y * 1.0, Vec2::new(46.0, 5.0), 0.0, wood);
        b.solid(foot + Vec2::Y * 3.2, Vec2::new(44.0, 1.6), 0.0, tone(wood, 1.35));
    }
}

/// Bobs over the place to go to.
fn arrow(glow: &mut Batch, map: &Map, d: &Drill, t: f32) {
    let tip = at(map, d.goal()) + Vec2::Y * (150.0 + 7.0 * (t * 4.0).sin());
    let gold = Vec4::new(2.6, 1.8, 0.6, 0.85);
    for side in [-1.0, 1.0] {
        glow.bar(tip, tip + Vec2::new(side * 17.0, 17.0), 6.0, gold);
    }
    glow.streak(tip - Vec2::Y * 12.0, tip - Vec2::Y * 130.0, 2.0, gold.with_w(0.35), gold.with_w(0.0));
}
