//! The guns high up: at a window, on a roof, in the loft and on the tower. Each has a step for the gunner, and the gun itself
//! while nobody holds it. Battles have some too.

use bevy::{camera::visibility::NoFrustumCulling, prelude::*, sprite_render::AlphaMode2d};
use kickback_sim::{WeaponKind, horde::map::POSTS};

use crate::{
    Sim,
    camera::MainCamera,
    fx::{Batch, empty_mesh, sandbag, soft_dot, srgb, tone},
    lighting::{PropMaterial, WritesDepth},
    z,
};

pub struct PostsPlugin;

impl Plugin for PostsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, draw);
    }
}

#[derive(Component)]
struct Posts;

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut props: ResMut<Assets<PropMaterial>>, mut images: ResMut<Assets<Image>>) {
    let base = ColorMaterial { texture: Some(images.add(soft_dot())), alpha_mode: AlphaMode2d::Blend, ..default() };
    let prop = props.add(PropMaterial { base, extension: WritesDepth {} });
    commands.spawn((Posts, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(prop), Transform::from_xyz(0.0, 0.0, z::SOLDIERS - 0.6), NoFrustumCulling));
}

fn draw(sim: Res<Sim>, camera: Single<(&Transform, &Projection), With<MainCamera>>, mesh: Single<&Mesh2d, With<Posts>>, mut meshes: ResMut<Assets<Mesh>>) {
    let w = &sim.0;
    let Projection::Orthographic(o) = camera.1 else { return };
    let (center, half) = (camera.0.translation.x, o.area.width() * 0.5);
    let mut b = Batch::default();
    for (k, e) in w.emplacements.iter().enumerate() {
        let Some((foot, lift)) = e.spot.filter(|_| e.x >= 0.0 && (e.x - center).abs() < half + 80.0) else { continue };
        let side = if w.horde.is_some() { POSTS[k].side } else { (w.map.width * 0.5 - e.x).signum() };
        let manned = w.soldiers.iter().any(|s| s.alive && s.mount.as_ref().is_some_and(|m| m.at as usize == k));
        gun(&mut b, foot, lift, if side == 0.0 { 1.0 } else { side }, e.kind, manned);
    }
    b.write(&mut meshes.get_mut(&mesh.0).unwrap());
}

fn gun(b: &mut Batch, foot: Vec2, lift: f32, side: f32, kind: WeaponKind, manned: bool) {
    let (steel, dark, olive, wood) = (srgb(0.2, 0.205, 0.21), srgb(0.1, 0.1, 0.105), srgb(0.25, 0.27, 0.18), srgb(0.31, 0.23, 0.15));
    let at = |x: f32, y: f32| foot + Vec2::new(x * side, y);
    // The step of the gunner.
    b.prop(at(-6.0, lift * 0.5), Vec2::new(36.0, lift), 0.0, tone(wood, 0.8));
    b.rect(foot + Vec2::new(-6.0 * side - 19.0, lift - 2.0), foot + Vec2::new(-6.0 * side + 19.0, lift + 1.0), wood, tone(wood, 1.4));
    for x in [-1.0, 16.0] {
        sandbag(b, at(x + 14.0, lift + 4.5), Vec2::new(15.0, 9.0), 0.9, x > 0.0);
    }
    let head = at(17.0, lift + 27.0);
    for x in [6.0, 17.0, 28.0] {
        b.bar(at(x, lift), head, 2.0, steel);
    }
    b.prop(at(-26.0, 6.0), Vec2::new(17.0, 11.0), 0.0, olive);
    b.prop(at(-24.0, 16.5), Vec2::new(15.0, 9.0), 0.0, tone(olive, 1.2));
    if manned {
        return;
    }
    let dir = Vec2::new(side, -0.12).normalize();
    let angle = dir.to_angle();
    let heavy = kind == WeaponKind::Minigun;
    b.prop(head - dir * 6.0 + Vec2::Y * 3.0, Vec2::new(27.0, if heavy { 9.0 } else { 7.0 }), angle, steel);
    let barrels: &[f32] = if heavy { &[-1.8, 0.0, 1.8] } else { &[0.0] };
    for y in barrels {
        b.bar(head + dir * 6.0 + Vec2::Y * (3.0 + y), head + dir * 36.0 + Vec2::Y * (3.0 + y), if heavy { 1.2 } else { 2.0 }, dark);
    }
    b.bar(head - dir * 18.0 + Vec2::Y * 3.0, head - dir * 25.0, 4.0, dark);
    b.prop(head - Vec2::new(side * 2.0, 6.0), Vec2::new(10.0, 9.0), 0.0, olive);
}
