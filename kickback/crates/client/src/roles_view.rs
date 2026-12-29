//! The bots with a trade: the gear that gives each an outline of its own, the signs before they act, their sounds and
//! the calls of your team.

use std::collections::HashMap;

use bevy::{camera::visibility::NoFrustumCulling, prelude::*, sprite_render::AlphaMode2d};
use kickback_sim::{
    Event, PlayerId, World,
    roles::{Act, Role},
};

use crate::{
    LocalPlayer, Sim, SimEvent,
    callout::{Tone, Waiting},
    camera::MainCamera,
    cue::{Cue, CueKind},
    fx::{Additive, Batch, GlowMaterial, empty_mesh, soft_dot, srgb, tone},
    lighting::{LightFlash, PropMaterial, WritesDepth},
    replay::Fact,
    sight::Seen,
    soldier_view::{SoldierPose, SoldierRig},
    ui_font, z,
};

const BACK: f32 = z::SOLDIERS - 0.28;
const FRONT: f32 = z::SOLDIERS + 8.8;
const GLOW: f32 = z::SOLDIERS + 9.4;
const FLAT: [[f32; 2]; 4] = [[0.5, 0.5]; 4];
/// How long the mark stays over an enemy who was called out.
const MARK_SECONDS: f32 = 6.0;
const CALL_SECONDS: f32 = 2.4;

pub struct RolesViewPlugin;

impl Plugin for RolesViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Marked>().add_systems(Startup, setup).add_systems(Update, (listen, draw, float).chain());
    }
}

/// The enemies called out to your team, and the seconds left of each mark.
#[derive(Resource, Default)]
struct Marked(HashMap<PlayerId, f32>);

/// The words over a mate who calls.
#[derive(Component)]
struct Shout {
    by: PlayerId,
    left: f32,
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
        commands.spawn((layer, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(prop.clone()), Transform::from_xyz(0.0, 0.0, depth), NoFrustumCulling));
    }
    let glow = glows.add(GlowMaterial { base, extension: Additive { after: z::LIGHTS + 0.4 - GLOW } });
    commands.spawn((Layer::Glow, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(glow), Transform::from_xyz(0.0, 0.0, GLOW), NoFrustumCulling));
}

fn short(role: Role) -> &'static str {
    match role {
        Role::Rifleman => "ENEMY",
        Role::Officer => "OFFICER",
        Role::Gunner => "MACHINE GUN",
        Role::Sniper => "SNIPER",
        Role::Medic => "MEDIC",
        Role::Engineer => "ENGINEER",
    }
}

/// The calls of your team, and what each kind of enemy does with its sound.
#[allow(clippy::too_many_arguments)]
fn listen(
    mut commands: Commands,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    mut facts: MessageReader<Fact>,
    mut events: MessageReader<SimEvent>,
    mut cues: MessageWriter<Cue>,
    mut waiting: ResMut<Waiting>,
    mut marked: ResMut<Marked>,
    shouts: Query<(Entity, &Shout)>,
    mut known: ResMut<crate::hints::Known>,
) {
    let w = &sim.0;
    let mine = w.soldier(me.0).map(|s| s.team);
    for Fact(event) in facts.read() {
        match *event {
            Event::Spotted { by, foe } if mine.is_some() && w.soldier(by).map(|s| s.team) == mine => {
                let (Some(b), Some(f)) = (w.soldier(by), w.soldier(foe)) else { continue };
                marked.0.insert(foe, MARK_SECONDS);
                for (e, _) in shouts.iter().filter(|(_, s)| s.by == by) {
                    commands.entity(e).despawn();
                }
                let side = if f.pos.x < b.pos.x { "LEFT" } else { "RIGHT" };
                let far = if f.pos.distance(b.pos) > 750.0 { ", FAR" } else { "" };
                let at = (b.pos + Vec2::Y * 74.0).extend(z::FOREGROUND + 2.0);
                commands.spawn((Shout { by, left: CALL_SECONDS }, Text2d::new(format!(" {}, {side}{far} ", short(f.role))), ui_font(13.0), TextColor(Color::srgb(1.0, 0.92, 0.72)), bevy::text::TextBackgroundColor(Color::srgba(0.025, 0.03, 0.04, 0.72)), Transform::from_translation(at)));
                let lesson = format!("enemy {}", short(f.role).to_lowercase());
                // Said once in a life. After that the mark over his head is enough.
                if !w.scripted() && !known.has(&lesson) {
                    known.learn(&lesson);
                    waiting.tell(format!("ENEMY {}", short(f.role)), f.role.answer().into(), Tone::Alert, Color::srgb(0.98, 0.6, 0.18));
                }
            }
            Event::Cue { id, what: Act::Shaken } if mine.is_some() => {
                let Some(s) = w.soldier(id) else { continue };
                if Some(s.team) != mine && !w.scripted() {
                    waiting.tell("OFFICER DOWN".into(), "THE OTHERS LOSE THEIR NERVE: GO NOW".into(), Tone::Gain, Color::srgb(0.93, 0.74, 0.36));
                }
            }
            Event::Killed { victim, .. } => {
                marked.0.remove(&victim);
            }
            Event::RoundOver { .. } => marked.0.clear(),
            _ => {}
        }
    }
    for SimEvent(event) in events.read() {
        let Event::Cue { id, what } = *event else { continue };
        let owner = w.soldier(id).map(|s| s.pos + Vec2::Y * 40.0);
        let (kind, at, volume) = match what {
            Act::Whistle => (CueKind::Whistle, owner, 1.3),
            Act::Shaken => continue,
            Act::Glint => (CueKind::Glint, owner, 1.2),
            Act::Bandaged => (CueKind::Bandage, owner, 0.6),
        };
        if let Some(pos) = at {
            cues.write(Cue { kind, pos, volume });
        }
    }
}

/// The words ride along over the head of who called.
fn float(mut commands: Commands, sim: Res<Sim>, time: Res<Time>, mut shouts: Query<(Entity, &mut Shout, &mut Transform, &mut TextColor)>) {
    for (e, mut s, mut at, mut color) in &mut shouts {
        s.left -= time.delta_secs();
        let Some(b) = sim.0.soldier(s.by).filter(|b| b.alive && s.left > 0.0) else {
            commands.entity(e).despawn();
            continue;
        };
        at.translation.x = b.pos.x;
        at.translation.y = b.pos.y + 74.0 + 8.0 * (1.0 - s.left / CALL_SECONDS);
        color.0.set_alpha((s.left / 0.5).min(1.0));
    }
}

/// What the eye remembers of one of them.
#[derive(Default)]
struct Track {
    cue: f32,
    x: f32,
    clock: f32,
}

struct View<'a> {
    p: &'a SoldierPose,
    role: Role,
    id: PlayerId,
    foot: Vec2,
    cue: f32,
    t: f32,
    moving: bool,
    band: Vec4,
}

impl View<'_> {
    /// A point on the body: `x` forward from the spine, `up` from the hips to the neck.
    fn torso(&self, x: f32, up: f32) -> Vec2 {
        let spine = (self.p.neck - self.p.hips).normalize_or(Vec2::Y);
        self.p.hips.lerp(self.p.neck, up) - spine.perp() * x * self.p.facing
    }

    fn lean(&self) -> f32 {
        (self.p.neck - self.p.hips).to_angle() - std::f32::consts::FRAC_PI_2
    }

    fn head(&self, x: f32, y: f32) -> Vec2 {
        self.p.head + Vec2::from_angle(self.lean() * 0.5).rotate(Vec2::new(x * self.p.facing, y))
    }
}

#[allow(clippy::too_many_arguments)]
fn draw(
    sim: Res<Sim>,
    time: Res<Time>,
    seen: Res<Seen>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    rigs: Query<(&SoldierRig, &SoldierPose)>,
    layers: Query<(&Layer, &Mesh2d)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut lights: MessageWriter<LightFlash>,
    mut cues: MessageWriter<Cue>,
    mut marked: ResMut<Marked>,
    mut tracks: Local<HashMap<PlayerId, Track>>,
    mut empty: Local<bool>,
) {
    let w: &World = &sim.0;
    let (t, dt) = (time.elapsed_secs(), time.delta_secs());
    marked.0.retain(|_, left| {
        *left -= dt;
        *left > 0.0
    });
    let none = w.soldiers.iter().all(|s| s.role == Role::Rifleman);
    if none && std::mem::replace(&mut *empty, none) {
        return;
    }
    *empty = none;
    let Projection::Orthographic(o) = camera.1 else { return };
    let (center, half) = (camera.0.translation.truncate(), o.area.width() * 0.5);
    let near = |x: f32| (x - center.x).abs() < half + 220.0;
    let [mut back, mut front, mut glow] = std::array::from_fn(|_| Batch::default());
    tracks.retain(|id, _| w.soldier(*id).is_some_and(|s| s.alive));

    for (rig, p) in &rigs {
        let Some(s) = w.soldier(rig.id).filter(|s| s.alive && s.role != Role::Rifleman) else { continue };
        let track = tracks.entry(s.id).or_insert(Track { x: s.pos.x, ..default() });
        let was = std::mem::replace(&mut track.cue, s.cue);
        track.clock -= dt;
        let mut say = |kind: CueKind, volume: f32| {
            cues.write(Cue { kind, pos: s.pos + Vec2::Y * 24.0, volume });
        };
        match s.role {
            Role::Gunner if was < 0.35 && s.cue >= 0.35 => say(CueKind::Legs, 0.9),
            Role::Gunner if s.grounded && (s.pos.x - track.x).abs() > 62.0 => {
                track.x = s.pos.x;
                say(CueKind::Belt, 0.55);
            }
            Role::Medic if s.cue > 0.0 && was == 0.0 => say(CueKind::Bandage, 0.7),
            Role::Engineer if s.cue > 0.0 && track.clock <= 0.0 => {
                track.clock = 0.72;
                say(CueKind::Dig, 0.8);
            }
            _ => {}
        }
        if !near(s.pos.x) || !seen.shows(s.id) {
            continue;
        }
        let band = if s.team == w.attackers { srgb(0.72, 0.2, 0.12) } else { srgb(0.24, 0.46, 0.78) };
        let v = View { p, role: s.role, id: s.id, foot: s.pos, cue: s.cue, t, moving: s.vel.x.abs() > 30.0, band };
        match s.role {
            Role::Rifleman => {}
            Role::Officer => officer(&v, &mut back, &mut front, &mut glow),
            Role::Gunner => gunner(&v, &mut back, &mut front),
            Role::Sniper => sniper(&v, &mut back, &mut front, &mut glow, &mut lights),
            Role::Medic => medic(&v, &mut back, &mut front, &mut glow),
            Role::Engineer => engineer(&v, &mut back, &mut front),
        }
        if let Some(left) = marked.0.get(&s.id) {
            mark(&mut glow, &v, *left);
        }
    }
    for (layer, mesh) in &layers {
        let batch = match layer {
            Layer::Back => &mut back,
            Layer::Front => &mut front,
            Layer::Glow => &mut glow,
        };
        std::mem::take(batch).write(&mut meshes.get_mut(&mesh.0).unwrap());
    }
}

/// A peaked cap, the tails of a long coat, a map case, and an arm up with the whistle.
fn officer(v: &View, back: &mut Batch, front: &mut Batch, glow: &mut Batch) {
    let (coat, dark, brass) = (srgb(0.23, 0.22, 0.17), srgb(0.05, 0.05, 0.05), srgb(0.72, 0.55, 0.2));
    let blown = if v.moving { 9.0 + 2.0 * (v.t * 9.0).sin() } else { 2.0 };
    let (a, b) = (v.torso(-7.0, 0.12), v.torso(8.0, 0.12));
    back.quad([a - Vec2::new(v.p.facing * blown, 21.0), b - Vec2::new(v.p.facing * blown * 0.6, 20.0), b, a], FLAT, [tone(coat, 0.7), tone(coat, 0.7), tone(coat, 1.2), tone(coat, 1.2)]);
    front.solid(v.torso(1.0, 0.1), Vec2::new(17.0, 2.6), v.lean(), srgb(0.2, 0.12, 0.06));
    front.solid(v.torso(-7.0, -0.05), Vec2::new(8.0, 7.0), v.lean(), srgb(0.27, 0.17, 0.09));
    let turn = v.lean() * 0.5;
    let quad = |x0: f32, y0: f32, x1: f32, y1: f32| [v.head(x0, y0), v.head(x1, y0), v.head(x1, y1), v.head(x0, y1)];
    front.quad([v.head(-9.5, 5.0), v.head(8.5, 5.0), v.head(9.0, 9.0), v.head(-9.5, 9.0)], FLAT, [v.band, v.band, tone(v.band, 1.3), tone(v.band, 1.3)]);
    front.quad([v.head(-10.5, 9.0), v.head(9.0, 9.0), v.head(12.5, 16.0), v.head(-9.0, 13.5)], FLAT, [tone(coat, 0.8), tone(coat, 0.8), tone(coat, 1.7), tone(coat, 1.4)]);
    front.quad([v.head(6.0, 4.4), v.head(15.0, 2.0), v.head(15.0, 3.6), v.head(6.0, 6.6)], FLAT, [dark, dark, tone(dark, 5.0), tone(dark, 5.0)]);
    front.quad(quad(5.0, 8.0, 8.0, 11.0), FLAT, [brass; 4]);
    front.sprite(v.p.shoulders[0] + Vec2::Y * 2.0, 5.0, brass);
    if v.cue > 0.0 {
        let hand = v.p.neck + Vec2::new(v.p.facing * -3.0, 31.0 + 2.0 * (v.t * 16.0).sin());
        front.bar(v.p.shoulders[1], hand, 5.4, coat);
        front.solid(hand + Vec2::Y * 2.0, Vec2::new(5.0, 6.0), turn, srgb(0.5, 0.36, 0.26));
        front.solid(v.head(9.0, -3.0), Vec2::new(5.0, 3.0), turn, brass);
        for k in 0..3 {
            let r = 14.0 + 26.0 * (v.t * 2.0 + k as f32 / 3.0).fract();
            let fade = 1.0 - (r - 14.0) / 26.0;
            glow.ring(v.head(11.0, -3.0), r, 1.2, Vec4::new(2.4, 1.8, 0.7, 0.35 * fade * v.cue));
        }
    }
}

/// A box of rounds on the hip, belts across the chest, a pack with a spare barrel, and legs under the gun once it is set.
fn gunner(v: &View, back: &mut Batch, front: &mut Batch) {
    let (olive, brass, steel) = (srgb(0.22, 0.24, 0.15), srgb(0.62, 0.45, 0.16), srgb(0.13, 0.13, 0.14));
    back.prop(v.torso(-11.5, 0.55), Vec2::new(13.0, 25.0), v.lean(), olive);
    back.bar(v.torso(-15.0, 0.1), v.torso(-15.0, 1.7), 3.2, steel);
    for (x0, x1) in [(-7.0, 7.0), (7.0, -6.0)] {
        let (a, b) = (v.torso(x0, 0.95), v.torso(x1, 0.2));
        front.streak(a, b, 1.9, tone(brass, 0.35), tone(brass, 0.35));
        for k in 0..8 {
            front.solid(a.lerp(b, (k as f32 + 0.5) / 8.0), Vec2::new(1.5, 4.2), (b - a).to_angle(), tone(brass, 1.0 + 0.25 * (k % 2) as f32));
        }
    }
    front.solid(v.head(0.0, 5.5), Vec2::new(21.0, 2.4), v.lean() * 0.5, steel);
    let aim = Vec2::from_angle(v.p.gun_angle);
    let under = aim.perp() * if aim.x < 0.0 { 1.0 } else { -1.0 };
    front.prop(v.p.gun + aim * 17.0 + under * 8.0, Vec2::new(10.0, 9.0), v.p.gun_angle, olive);
    let hinge = v.p.gun + aim * 43.0 + under * 1.5;
    if v.cue > 0.35 {
        for spread in [-7.0, 6.0] {
            front.bar(hinge, Vec2::new(hinge.x + spread, v.foot.y + 1.0), 1.9, steel);
        }
    } else {
        front.bar(hinge, hinge - aim * 15.0 + under, 1.8, steel);
    }
}

/// Strips of cloth and grass from hood to back, and a star of light in the scope before the shot.
fn sniper(v: &View, back: &mut Batch, front: &mut Batch, glow: &mut Batch, lights: &mut MessageWriter<LightFlash>) {
    let straw = [srgb(0.33, 0.31, 0.16), srgb(0.2, 0.24, 0.11), srgb(0.4, 0.35, 0.2), srgb(0.15, 0.17, 0.09)];
    let wind = 1.5 * (v.t * 1.7 + v.id as f32).sin() - if v.moving { 6.0 * v.p.facing } else { 0.0 };
    for k in 0..13 {
        let u = k as f32 / 12.0;
        let root = v.torso(-6.0 - 2.0 * (u * 9.0).sin(), 1.1 - 1.1 * u);
        let tip = root + Vec2::new(-v.p.facing * (6.0 + 3.0 * (u * 17.0).sin()) + wind * u, -11.0 - 4.0 * (u * 23.0).cos());
        back.streak(tip, root, 1.9, straw[k % 4], tone(straw[k % 4], 1.4));
    }
    for k in 0..9 {
        let a = 0.25 + k as f32 * 0.31;
        let root = v.head(8.5 * a.cos(), 2.0 + 8.0 * a.sin());
        front.streak(root + Vec2::new((a.cos() * 5.0 - 2.0) * v.p.facing, 3.0 * a.sin() - 3.5), root, 2.3, straw[(k + 1) % 4], straw[(k + 2) % 4]);
    }
    front.sprite(v.head(-2.0, 6.0), 17.0, tone(straw[1], 0.8));
    if v.cue <= 0.0 {
        return;
    }
    let aim = Vec2::from_angle(v.p.gun_angle);
    let up = aim.perp() * aim.x.signum();
    let lens = v.p.gun + aim * 24.0 + up * 6.5;
    let k = v.cue * v.cue;
    let beat = 0.75 + 0.25 * (v.t * (9.0 + 22.0 * k)).sin();
    let size = (16.0 + 62.0 * k) * beat;
    let white = Vec4::new(4.6, 4.4, 3.6, 0.35 + 0.65 * k);
    for d in [Vec2::X, Vec2::Y] {
        for s in [-1.0, 1.0] {
            glow.streak(lens + d * s * size, lens, 1.0 + 1.4 * k, white.with_w(0.0), white);
        }
    }
    glow.sprite(lens, 14.0 + 26.0 * k, Vec4::new(3.0, 2.8, 2.2, 0.4 + 0.5 * k));
    lights.write(LightFlash { pos: lens, color: LinearRgba::rgb(1.0, 0.95, 0.8) * 2.2 * k, radius: 220.0, life: 0.0, cone: Vec2::ZERO });
}

fn cross(b: &mut Batch, at: Vec2, size: f32, angle: f32) {
    let red = srgb(0.8, 0.06, 0.05);
    b.solid(at, Vec2::new(size, size * 0.34), angle, red);
    b.solid(at, Vec2::new(size * 0.34, size), angle, red);
}

/// A white bag and a white band on the helmet, both with a red cross. That outline stays white in the dark.
fn medic(v: &View, back: &mut Batch, front: &mut Batch, glow: &mut Batch) {
    let white = srgb(0.86, 0.85, 0.8);
    back.prop(v.torso(-12.0, 0.5), Vec2::new(14.0, 20.0), v.lean(), srgb(0.55, 0.54, 0.5));
    let bag = v.torso(-13.0, 0.5);
    back.solid(bag, Vec2::new(12.0, 14.0), v.lean(), white);
    cross(back, bag, 9.0, v.lean());
    front.streak(v.torso(-7.0, 0.95), v.torso(7.0, 0.1), 1.3, tone(white, 0.7), tone(white, 0.7));
    let turn = v.lean() * 0.5;
    front.solid(v.head(0.0, 5.5), Vec2::new(19.0, 5.4), turn, white);
    cross(front, v.head(4.0, 5.5), 5.0, turn);
    let (e, h) = (v.p.elbows[0], v.p.shoulders[0]);
    front.bar(e.lerp(h, 0.35), e.lerp(h, 0.75), 6.4, white);
    if v.cue > 0.0 {
        let at = v.p.hands[0];
        front.solid(at, Vec2::new(8.0, 5.0), v.t * 5.0, white);
        for k in 0..4 {
            let a = (v.t * 0.7 + k as f32 / 4.0).fract();
            let p = at + Vec2::new(9.0 * (k as f32 * 2.4).sin(), 8.0 + 34.0 * a);
            let c = Vec4::new(0.7, 2.6, 1.1, 0.6 * v.cue * (1.0 - a));
            glow.solid(p, Vec2::new(5.0, 1.6), 0.0, c);
            glow.solid(p, Vec2::new(1.6, 5.0), 0.0, c);
        }
    }
}

/// A spade and a coil of wire on the back, a yellow tool box at the hip.
fn engineer(v: &View, back: &mut Batch, front: &mut Batch) {
    let (wood, steel, yellow) = (srgb(0.36, 0.24, 0.12), srgb(0.32, 0.33, 0.34), srgb(0.72, 0.5, 0.09));
    if v.cue == 0.0 {
        let (low, high) = (v.torso(-10.0, -0.4), v.torso(-7.0, 1.75));
        back.bar(low, high, 2.6, wood);
        let dir = (high - low).normalize_or(Vec2::Y);
        let side = dir.perp() * 6.0;
        back.quad([high - side, high + side, high + side * 0.8 + dir * 13.0, high - side * 0.8 + dir * 13.0], FLAT, [tone(steel, 0.8), tone(steel, 0.8), tone(steel, 1.6), tone(steel, 1.6)]);
    } else {
        // The spade goes in and out in front of his knees.
        let dip = (v.t * 8.7).sin();
        let tip = v.foot + Vec2::new(v.p.facing * 21.0, 3.0 + 4.0 * dip);
        let grip = tip + Vec2::new(-v.p.facing * 14.0, 30.0);
        front.bar(tip, grip, 2.4, wood);
        front.solid(tip, Vec2::new(8.0, 12.0), (grip - tip).to_angle() - std::f32::consts::FRAC_PI_2, steel);
        for k in 0..3 {
            let a = (v.t * 1.4 + k as f32 / 3.0).fract();
            front.solid(tip + Vec2::new(-v.p.facing * 18.0 * a, 22.0 * a * (1.0 - a) * 2.0), Vec2::splat(2.6), a * 4.0, srgb(0.2, 0.15, 0.1).with_w(1.0 - a));
        }
    }
    let coil = v.torso(-11.0, 0.45);
    for r in [6.6, 5.2, 3.8] {
        back.ring(coil, r, 0.9, steel);
    }
    front.prop(v.torso(-3.0, -0.12), Vec2::new(12.0, 8.0), v.lean(), yellow);
    front.solid(v.torso(-3.0, 0.02), Vec2::new(5.0, 1.6), v.lean(), tone(steel, 0.5));
    // Goggles over the brim.
    front.solid(v.head(4.0, 7.5), Vec2::new(11.0, 4.2), v.lean() * 0.5, tone(steel, 0.4));
    front.solid(v.head(6.0, 7.8), Vec2::new(4.4, 2.8), v.lean() * 0.5, tone(yellow, 1.5));
}

/// Three strokes over the head of an enemy who was called out.
fn mark(glow: &mut Batch, v: &View, left: f32) {
    let k = (left / 0.8).min(1.0);
    let at = v.p.head + Vec2::Y * (30.0 + 2.5 * (v.t * 5.0).sin());
    let c = Vec4::new(3.6, 1.5, 0.35, 0.85 * k);
    for (a, b) in [(Vec2::new(-8.0, 9.0), Vec2::ZERO), (Vec2::new(8.0, 9.0), Vec2::ZERO), (Vec2::new(-8.0, 9.0), Vec2::new(8.0, 9.0))] {
        glow.streak(at + a, at + b, 1.7, c, c);
    }
    let pips = v.role as usize;
    for i in 0..pips.min(5) {
        glow.sprite(at + Vec2::new((i as f32 - (pips as f32 - 1.0) * 0.5) * 5.0, 15.0), 4.0, c);
    }
}

