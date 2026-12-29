//! The look and the sounds of the dead. All of them go into one mesh, so a hundred cost little more than one. What falls stays
//! on the ground for a while, and what comes off flies.

use std::collections::HashMap;

use bevy::{camera::visibility::NoFrustumCulling, prelude::*, sprite_render::AlphaMode2d};
use kickback_sim::{
    Event,
    horde::dead::{ARM, ARMS, Act, HEAD, Kind, LEG, News, What, Zombie},
    map::Map,
};

use super::{
    figure::{self, Fall, Figure, Moves, Pose, colors, limb, luck, size, stride},
    scene::Farm,
};
use crate::{
    LocalPlayer, Noise, NoiseKind, Sim, SimEvent,
    camera::{MainCamera, Shake},
    fx::{Additive, Batch, GlowMaterial, empty_mesh, soft_dot, srgb},
    lighting::{LightFlash, PropMaterial, WritesDepth},
    z,
};

/// Behind our own people, so those are never lost in a crowd.
const BODIES: f32 = z::SOLDIERS - 0.4;
const GLOW: f32 = z::SOLDIERS + 9.5;
const CORPSE_SECONDS: f32 = 18.0;
const MOST_CORPSES: usize = 60;
const PIECE_SECONDS: f32 = 9.0;
const MOST_PIECES: usize = 90;
/// Each one looks for the player's eyes once in so many frames.
const LOOKS: u32 = 10;
/// Most burning ones that light the ground.
const TORCHES: usize = 6;

pub struct DeadPlugin;

impl Plugin for DeadPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, draw.run_if(super::playing));
    }
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Layer {
    Bodies,
    Glow,
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut props: ResMut<Assets<PropMaterial>>, mut glows: ResMut<Assets<GlowMaterial>>, mut images: ResMut<Assets<Image>>) {
    let base = ColorMaterial { texture: Some(images.add(soft_dot())), alpha_mode: AlphaMode2d::Blend, ..default() };
    let prop = props.add(PropMaterial { base: base.clone(), extension: WritesDepth {} });
    commands.spawn((Layer::Bodies, Farm, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(prop), Transform::from_xyz(0.0, 0.0, BODIES), NoFrustumCulling));
    let glow = glows.add(GlowMaterial { base, extension: Additive { after: z::LIGHTS + 0.4 - GLOW } });
    commands.spawn((Layer::Glow, Farm, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(glow), Transform::from_xyz(0.0, 0.0, GLOW), NoFrustumCulling));
}

/// One of the dead as it is on the screen, a little behind where it is.
struct Body {
    pos: Vec2,
    facing: f32,
    /// 0..1, how much of it the player sees.
    shown: f32,
    seen: bool,
    /// Strides so far.
    phase: f32,
    /// 0 when it stands, 1 when it walks.
    go: f32,
    act: Act,
    /// The pose it had when it began something else, and 0..1 how far it is out of it.
    from: Pose,
    mixed: f32,
    pose: Pose,
    /// The side the last hit throws it to, less and less.
    jolt: f32,
    burnt: f32,
    /// Where the last heavy step fell.
    step: f32,
    /// The last frame it was there.
    last: u32,
}

struct Corpse {
    figure: Figure,
    from: Pose,
    fall: Fall,
    age: f32,
    /// It came off a ladder or the backs of the others.
    drops: f32,
    slope: f32,
    burns: bool,
    seen: bool,
}

struct Piece {
    pos: Vec2,
    vel: Vec2,
    angle: f32,
    spin: f32,
    /// How long, and how thick.
    size: Vec2,
    color: Vec4,
    age: f32,
}

#[derive(Default)]
struct Kept {
    seed: u64,
    frame: u32,
    bodies: HashMap<u16, Body>,
    corpses: Vec<Corpse>,
    pieces: Vec<Piece>,
    /// Seconds until the next groan.
    quiet: f32,
}

fn rand(from: f32, to: f32) -> f32 {
    from + (to - from) * fastrand::f32()
}

#[allow(clippy::too_many_arguments)]
fn draw(
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    time: Res<Time>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    layers: Query<(&Layer, &Mesh2d)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut events: MessageReader<SimEvent>,
    mut lights: MessageWriter<LightFlash>,
    mut noises: MessageWriter<Noise>,
    mut shake: ResMut<Shake>,
    mut kept: Local<Kept>,
) {
    let h = sim.0.horde.as_deref().unwrap();
    let (map, t, dt) = (&sim.0.map, time.elapsed_secs(), time.delta_secs());
    if kept.seed != map.seed {
        *kept = Kept { seed: map.seed, ..default() };
    }
    let kept = &mut *kept;
    kept.frame = kept.frame.wrapping_add(1);
    let Projection::Orthographic(o) = camera.1 else { return };
    let (center, half) = (camera.0.translation.truncate(), o.area.width() * 0.5);
    let near = |x: f32, reach: f32| (x - center.x).abs() < half + reach;
    // The fallen see all of it.
    let eye = sim.0.soldier(me.0).filter(|s| s.alive).map(|s| s.head_center());
    let sees = |at: Vec2| eye.is_none_or(|e| e.distance(at) < 90.0 || map.line_of_sight(e, at));
    let (mut b, mut glow) = (Batch::default(), Batch::default());

    for SimEvent(event) in events.read() {
        if let Event::Farm(news) = event {
            happened(news, map, kept, near(news.pos.x, 300.0), center, &mut noises, &mut shake);
        }
    }

    for c in &mut kept.corpses {
        c.age += dt;
        if !near(c.figure.foot.x, 80.0) {
            continue;
        }
        if !c.seen && (kept.frame + c.figure.seed as u32).is_multiple_of(LOOKS) {
            c.seen = sees(c.figure.foot + Vec2::Y * 14.0);
        }
        if !c.seen {
            continue;
        }
        let (pose, down) = c.fall.pose(c.from, c.age);
        let ground = map.ground_height(c.figure.foot.x);
        if c.drops > 0.0 {
            c.drops += 900.0 * dt;
            c.figure.foot.y = (c.figure.foot.y - c.drops * dt).max(ground);
        }
        let left = CORPSE_SECONDS - c.age;
        let mut f = c.figure;
        f.alpha = (left / 1.2).clamp(0.0, 1.0);
        f.foot.y -= 7.0 * (1.0 - left / 4.0).clamp(0.0, 1.0);
        f.tilt = c.slope * down;
        let k = f.kind.size();
        let pool = ((c.age - 0.6) / 4.0).clamp(0.0, 1.0);
        if pool > 0.0 {
            figure::pool(&mut b, f.foot + Vec2::Y * 0.6, Vec2::new(22.0, 2.0) * k * pool.sqrt(), f.alpha);
        }
        f.draw(&pose, &mut b, &mut glow, t);
        if c.burns && c.age < 5.0 {
            flames(&mut glow, f.foot, k * (1.0 - 0.5 * down), f.seed, (5.0 - c.age).min(1.0), t);
        }
    }
    kept.corpses.retain(|c| c.age < CORPSE_SECONDS);

    for p in &mut kept.pieces {
        p.age += dt;
        if p.vel != Vec2::ZERO {
            p.vel.y -= 900.0 * dt;
            p.pos += p.vel * dt;
            p.angle += p.spin * dt;
            let ground = map.ground_height(p.pos.x) + 2.0;
            if p.pos.y < ground {
                p.pos.y = ground;
                p.vel = if p.vel.y < -120.0 { Vec2::new(p.vel.x * 0.4, -p.vel.y * 0.25) } else { Vec2::ZERO };
            }
        }
        if near(p.pos.x, 20.0) {
            let a = ((PIECE_SECONDS - p.age) / 1.5).clamp(0.0, 1.0);
            let half = Vec2::from_angle(p.angle) * p.size.x * 0.5;
            limb(&mut b, p.pos - half, p.pos + half, p.size.y * 0.5, p.color.with_w(a), srgb(0.36, 0.03, 0.02).with_w(a));
        }
    }
    kept.pieces.retain(|p| p.age < PIECE_SECONDS);

    // The back row first, then by number, so the crowd does not change its order when one falls.
    let mut dead: Vec<&Zombie> = h.dead.iter().collect();
    dead.sort_unstable_by_key(|z| (std::cmp::Reverse(z.row()), z.id));
    let frame = kept.frame;
    let mut torches = 0;
    for z in &dead {
        let mut moves = Moves { kind: z.kind, act: z.act, low: z.low(), phase: luck(z.id as i32) * 6.0, go: 1.0, seed: z.id as i32, t };
        let body = kept.bodies.entry(z.id).or_insert_with(|| {
            let pose = moves.pose();
            Body { pos: z.pos, facing: z.facing, shown: 0.0, seen: false, phase: moves.phase, go: 1.0, act: z.act, from: pose, mixed: 1.0, pose, jolt: 0.0, burnt: 0.0, step: z.pos.x, last: frame }
        });
        body.last = frame;
        let before = body.pos;
        body.pos = if body.pos.distance(z.pos) > 130.0 { z.pos } else { body.pos.lerp(z.pos, 1.0 - (-16.0 * dt).exp()) };
        body.facing += (z.facing - body.facing).clamp(-9.0 * dt, 9.0 * dt);
        let step = body.pos - before;
        let gone = step.length();
        // On stairs and over the bags it walks, on a ladder it uses its hands.
        if matches!(z.act, Act::Climb | Act::Pile) && step.x.abs() > step.y.abs() * 0.4 {
            moves.act = Act::Walk;
        }
        let forward = if matches!(moves.act, Act::Climb | Act::Pile) { gone + 6.0 * dt } else { step.x * z.facing };
        body.phase += forward / (stride(z.kind, z.low()) * size(z.kind, z.id as i32));
        body.go += ((gone / dt.max(0.001) / 8.0).min(1.0) - body.go) * (8.0 * dt).min(1.0);
        body.jolt *= (-8.0 * dt).exp();
        if z.burn > 0.0 {
            body.burnt = (body.burnt + 0.35 * dt).min(0.8);
        }
        if z.kind == Kind::Brute && (body.pos.x - body.step).abs() > 34.0 {
            body.step = body.pos.x;
            noises.write(Noise { kind: NoiseKind::Tread, pos: body.pos, volume: 0.8 });
            let close = 1.0 - (body.pos.distance(center) / 700.0).min(1.0);
            shake.trauma = shake.trauma.max(0.22 * close);
        }
        if !near(body.pos.x, 80.0) {
            continue;
        }
        if (frame + z.id as u32).is_multiple_of(LOOKS) || body.shown == 0.0 && frame.is_multiple_of(3) {
            let now = sees(z.chest());
            if now && !body.seen && z.kind == Kind::Runner && kept.quiet < 0.8 {
                kept.quiet = 0.9;
                noises.write(Noise { kind: NoiseKind::Snarl, pos: body.pos, volume: 0.8 });
            }
            body.seen = now;
        }
        body.shown = (body.shown + if body.seen { 6.0 } else { -4.0 } * dt).clamp(0.0, 1.0);
        if body.shown == 0.0 {
            continue;
        }
        (moves.phase, moves.go) = (body.phase, body.go);
        if body.act != moves.act {
            (body.act, body.from, body.mixed) = (moves.act, body.pose, 0.0);
        }
        body.mixed = (body.mixed + dt / if moves.act == Act::Reel { 0.09 } else { 0.22 }).min(1.0);
        let pose = moves.pose();
        body.pose = if body.mixed < 1.0 { body.from.mix(pose, body.mixed * (2.0 - body.mixed)) } else { pose };
        let mut thrown = body.pose;
        thrown.jolt(body.jolt * z.facing);
        let row = z.row();
        let figure = Figure {
            foot: body.pos + Vec2::Y * 2.2 * row as f32,
            facing: body.facing,
            kind: z.kind,
            lost: z.lost,
            seed: z.id as i32,
            row,
            alpha: body.shown,
            tilt: 0.0,
            hurt: 1.0 - z.hp,
            burnt: body.burnt,
            claws: z.act == Act::Claw,
            eyes: true,
        };
        figure.draw(&thrown, &mut b, &mut glow, t);
        if z.burn > 0.0 {
            flames(&mut glow, body.pos, z.kind.size() * if z.low() { 0.6 } else { 1.0 }, z.id as i32, body.shown, t);
            torches += 1;
            if torches <= TORCHES {
                lights.write(LightFlash { pos: body.pos + Vec2::Y * 26.0, color: LinearRgba::rgb(1.0, 0.45, 0.14) * 2.0 * body.shown, radius: 260.0, life: 0.0, cone: Vec2::ZERO });
            }
        }
    }

    kept.bodies.retain(|_, b| b.last == frame);

    kept.quiet -= dt;
    if kept.quiet <= 0.0 && !dead.is_empty() {
        // The more there are, the less it is quiet.
        kept.quiet = rand(0.5, 1.6) / (1.0 + dead.len() as f32 / 40.0);
        let z = dead[fastrand::usize(..dead.len())];
        let kind = if z.kind == Kind::Runner { NoiseKind::Snarl } else { NoiseKind::Groan };
        noises.write(Noise { kind, pos: z.pos + Vec2::Y * 30.0, volume: if z.kind == Kind::Brute { 1.0 } else { rand(0.35, 0.7) } });
    }

    for (layer, mesh) in &layers {
        let batch = match layer {
            Layer::Bodies => &mut b,
            Layer::Glow => &mut glow,
        };
        std::mem::take(batch).write(&mut meshes.get_mut(&mesh.0).unwrap());
    }
}

/// Sounds, falling bodies and flying pieces of one thing that happened to them.
#[allow(clippy::too_many_arguments)]
fn happened(n: &News, map: &Map, kept: &mut Kept, near: bool, center: Vec2, noises: &mut MessageWriter<Noise>, shake: &mut Shake) {
    let mut say = |kind: NoiseKind, volume: f32| {
        noises.write(Noise { kind, pos: n.pos, volume });
    };
    match n.what {
        What::Hit => say(NoiseKind::Splat, 0.45),
        What::Head => say(NoiseKind::Splat, 0.9),
        What::Limb => say(NoiseKind::Splat, 0.8),
        What::Torn => say(NoiseKind::Splat, 1.0),
        What::Claw => say(NoiseKind::Snarl, 0.55),
        What::Scratch => say(NoiseKind::Creak, 0.22),
        What::Smash => {
            say(NoiseKind::Crack, 0.9);
            say(NoiseKind::Thud, 1.0);
            shake.trauma = shake.trauma.max(0.4 * (1.0 - (n.pos.distance(center) / 900.0).min(1.0)));
        }
        What::Fall if n.kind == Kind::Brute => say(NoiseKind::Thud, 1.0),
        What::Fall => {
            say(NoiseKind::Thud, 0.3);
            if n.lost & HEAD == 0 && fastrand::f32() < 0.4 {
                say(NoiseKind::Groan, 0.55);
            }
        }
        _ => {}
    }
    if matches!(n.what, What::Hit | What::Head | What::Limb)
        && let Some(body) = kept.bodies.get_mut(&(n.id as u16))
    {
        body.jolt = n.dir * if n.kind == Kind::Brute { 0.35 } else { 1.0 };
    }
    if !near {
        return;
    }
    let (skin, cloth, trousers) = colors(n.kind, n.id as i32);
    let k = n.kind.size();
    let mut fly = |size: Vec2, color: Vec4, vel: Vec2| {
        if kept.pieces.len() >= MOST_PIECES {
            kept.pieces.remove(0);
        }
        kept.pieces.push(Piece { pos: n.pos + Vec2::Y * rand(0.0, 24.0), vel, angle: rand(0.0, 6.0), spin: rand(-14.0, 14.0), size: size * k, color, age: 0.0 });
    };
    match n.what {
        What::Limb => {
            let low = n.lost & LEG != 0 && n.lost & (ARM | ARMS) == 0;
            fly(Vec2::new(13.0, 4.4), if low { trousers } else { skin }, Vec2::new(n.dir * rand(60.0, 220.0), rand(120.0, 260.0)));
        }
        What::Torn => {
            for (size, color) in [(Vec2::new(14.0, 5.0), trousers), (Vec2::new(13.0, 5.0), trousers), (Vec2::new(12.0, 4.0), skin), (Vec2::new(12.0, 11.0), cloth), (Vec2::new(8.5, 9.0), skin)] {
                fly(size, color, Vec2::new(rand(-260.0, 260.0), rand(180.0, 520.0)));
            }
        }
        What::Fall => {
            if n.lost & HEAD != 0 {
                for _ in 0..3 {
                    fly(Vec2::new(4.5, 3.6), skin, Vec2::new(-n.dir * rand(-60.0, 160.0), rand(160.0, 340.0)));
                }
            }
            // The oldest one goes soon, but never at once.
            if let Some(c) = kept.corpses.iter_mut().filter(|c| c.age < CORPSE_SECONDS - 4.0).nth(MOST_CORPSES) {
                c.age = CORPSE_SECONDS - 4.0;
            }
            let Some(body) = kept.bodies.get(&(n.id as u16)) else { return };
            let low = n.kind == Kind::Crawler || n.lost & LEG != 0;
            let (facing, chance) = (if body.facing < 0.0 { -1.0 } else { 1.0 }, fastrand::f32());
            let from_front = n.dir * facing < 0.0;
            let fall = match n.kind {
                _ if low => Fall::Slump,
                Kind::Brute => Fall::Knees,
                Kind::Runner if chance < 0.75 => Fall::Tumble,
                _ if n.lost & HEAD != 0 && chance < 0.6 => Fall::Crumple,
                _ if from_front && chance < 0.5 => Fall::Back,
                _ if chance < 0.8 => Fall::Knees,
                _ => Fall::Crumple,
            };
            let row = n.id as u16 % 3;
            let figure = Figure {
                foot: body.pos + Vec2::Y * 2.2 * row as f32,
                facing,
                kind: n.kind,
                lost: n.lost,
                seed: n.id as i32,
                row,
                alpha: 1.0,
                tilt: 0.0,
                hurt: 1.0,
                burnt: body.burnt,
                claws: false,
                eyes: false,
            };
            let mut from = body.pose;
            from.jolt(n.dir * facing);
            let ground = |x: f32| map.ground_height(x);
            let slope = ((ground(n.pos.x + 20.0) - ground(n.pos.x - 20.0)) / 40.0).atan();
            let high = matches!(body.act, Act::Climb | Act::Pile);
            let on_ground = high || (n.pos.y - ground(n.pos.x)).abs() < 12.0;
            kept.corpses.push(Corpse { figure, from, fall, age: 0.0, drops: if high { 1.0 } else { 0.0 }, slope: if on_ground { slope } else { 0.0 }, burns: body.burnt > 0.0, seen: false });
        }
        _ => {}
    }
}

/// Tongues of fire over a body.
fn flames(glow: &mut Batch, foot: Vec2, k: f32, seed: i32, alpha: f32, t: f32) {
    for n in 0..6 {
        let a = (t * 1.9 + luck(seed + n * 3)).fract();
        let at = foot + Vec2::new((luck(seed + n) - 0.5) * 16.0, 8.0 + 26.0 * luck(seed + n * 5) + 26.0 * a) * k;
        let color = Vec4::new(3.8, 1.7, 0.4, 0.0).lerp(Vec4::new(1.4, 0.3, 0.06, 0.0), a);
        glow.streak(at + Vec2::Y * 13.0 * k, at - Vec2::Y * 9.0 * k, 5.0 * k * (1.0 - 0.6 * a), color.with_w(0.0), color.with_w(0.6 * (1.0 - a) * alpha));
        glow.sprite(at, 15.0 * k * (1.0 - 0.4 * a), color.with_w(0.4 * (1.0 - a) * alpha));
    }
}
