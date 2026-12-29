use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;
use fastrand::f32 as rand;
use kickback_sim::{Cause, Event, HitZone, Look, Map, Part as Clothes, PlayerId, WeaponKind};

use crate::guns::GunArt;
use crate::moves::face::FaceArt;
use crate::moves::gear::{GearArt, Worn};
use crate::replay::Theater;
use crate::soldier_view::{HEAD_SCALE, SoldierArt, SoldierMaterial, SoldierPose, SoldierRig, gun_of, role};
use crate::wardrobe::{TeamArt, Wardrobe};
use crate::{Sim, SimEvent, camera::MainCamera, graphics::Graphics, z};

/// More than this lie nowhere at once. Long before that the oldest ones go, see `crowd`.
const MAX_RAGDOLLS: usize = 40;
/// Bodies that fall at the same time each get a depth of their own.
const SLOTS: u64 = 24;
const MAX_DRIPS: usize = 700;
const GRAVITY: f32 = 1300.0;
const STEP: f32 = 1.0 / 120.0;
const ITERATIONS: usize = 6;
const MAX_MOVE: f32 = 22.0;
/// A body slides on slopes steeper than this, slowly because of `DRAG`.
const TORSO_GRIP: f32 = 0.75;
/// Loose limbs slip, so they end up flat instead of standing propped on the ground.
const LIMB_GRIP: f32 = 0.35;
const DRAG: f32 = 0.035;
const BOUNCE: f32 = 0.03;
/// Seconds on the ground until the last breath is out.
const LAST_BREATH: f32 = 1.3;
/// How high over the ground a helper holds the shoulders of a man he drags.
pub const DRAG_HOLD: f32 = 12.0;
/// Seconds in which a body goes. Soft ground takes it in, on a hard floor it fades.
const GO: f32 = 5.0;
const FADE_LEVELS: usize = 16;
/// How deep the ground has it at the end.
const BURIED: f32 = 20.0;
/// So many lie side by side on this much ground. For one more the oldest goes.
const CROWD: usize = 3;
const CROWD_REACH: f32 = 75.0;
/// Seconds after which a body lies behind the edge of the ground, so that it can sink into it.
const LAID: f32 = 1.6;
/// How deep a body sinks into soft ground by itself, how much deeper for each later one on it, and the deepest.
const SINK: f32 = 3.0;
const SINK_UNDER: f32 = 4.0;
const SINK_MOST: f32 = 12.0;
/// How much flatter it gets at the deepest.
const FLATTEN: f32 = 0.3;
/// Bodies nearer than this lie on each other.
const HEAP: f32 = 46.0;
/// How far a fresh body rolls off another one or off a ridge, so that mates still find it.
const ROLL: f32 = 46.0;
const ROLL_SPEED: f32 = 52.0;
const STAIN_LIFE: f32 = 12.0;

const HEAD: usize = 0;
const NECK: usize = 1;
const HIPS: usize = 2;
const SHOULDERS: [usize; 2] = [3, 4];
const ELBOWS: [usize; 2] = [5, 6];
const HANDS: [usize; 2] = [7, 8];
const KNEES: [usize; 2] = [9, 10];
const FEET: [usize; 2] = [11, 12];
const BUTT: usize = 13;
const MUZZLE: usize = 14;
const BODY_POINTS: usize = 13;

pub struct RagdollPlugin;

impl Plugin for RagdollPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, make_art).add_systems(Update, (stage, spawn_ragdolls, step_ragdolls, update_drips).chain());
    }
}

/// A body of the live battle while a film runs. The film makes its own.
#[derive(Component)]
struct Kept;

/// A film shows only the bodies that lay there when it starts. After it, the live ones are back.
fn stage(
    mut commands: Commands,
    theater: Res<Theater>,
    mut bodies: Query<(Entity, &Ragdoll, &mut Visibility, Has<Kept>)>,
    mut was: Local<Option<u32>>,
) {
    let film = theater.now.as_ref();
    let take = film.map(|_| theater.take);
    if *was == take {
        return;
    }
    let first = was.is_none();
    *was = take;
    for (body, ragdoll, mut visible, kept) in &mut bodies {
        let mut entity = commands.entity(body);
        let Some(film) = film else {
            if kept {
                *visible = Visibility::Inherited;
                entity.remove::<Kept>();
            } else {
                entity.despawn();
            }
            continue;
        };
        if first {
            let up = film.tape[0].snap.soldiers.iter().any(|s| s.id == ragdoll.victim && s.alive);
            *visible = if up { Visibility::Hidden } else { Visibility::Inherited };
            entity.insert(Kept);
        } else if !kept {
            entity.despawn();
        }
    }
}

#[derive(Clone, Copy)]
struct Pt {
    p: Vec2,
    prev: Vec2,
    r: f32,
    /// Inverse mass.
    w: f32,
    grip: f32,
    bounce: f32,
    angle: f32,
    spin: f32,
}

impl Pt {
    fn new(p: Vec2, r: f32, w: f32) -> Pt {
        Pt { p, prev: p, r, w, grip: TORSO_GRIP, bounce: BOUNCE, angle: 0.0, spin: 0.0 }
    }
    fn vel(&self) -> Vec2 {
        (self.p - self.prev) / STEP
    }
    fn set_vel(&mut self, v: Vec2) {
        self.prev = self.p - v * STEP;
    }
    fn push(&mut self, dv: Vec2) {
        self.prev -= dv * STEP;
    }
}

struct Link {
    a: usize,
    b: usize,
    len: f32,
    min_only: bool,
}

/// A joint that bends one way only: `side` +1 for elbows, -1 for knees, in facing space.
struct Bend {
    a: usize,
    m: usize,
    c: usize,
    side: f32,
}

/// One drawn mesh, placed at point `at` and turned so its local vector `u` points from `a` to `b`.
/// With `a == b` it turns with the point's own spin.
struct Part {
    entity: Entity,
    mesh: Handle<Mesh>,
    at: usize,
    a: usize,
    b: usize,
    u: Vec2,
    /// Where it is tied to `at`, in its own space, and its turn there.
    off: Vec2,
    tilt: f32,
    scale: f32,
    shade: bool,
}

/// How a man goes down. The muscles act it out and let go, then the body is limp.
#[derive(Clone, Copy, PartialEq)]
enum Fall {
    /// Switched off at once.
    Drop,
    /// Hit in the legs: down on the knees, then over.
    Knees,
    /// Hit in the chest: a step with the shot, folded round the wound.
    Fold,
    /// Hit from behind: on the face, arms out.
    Face,
    /// Hit on the run: over his own feet.
    Stumble,
    /// Hit in front: the knees give, he sits down hard and goes over.
    Sit,
    /// A wall right behind him: down along it, and he stays there with his chin on the chest.
    Slump,
    /// Behind a parapet: folded over its edge.
    Drape,
    /// Bled out.
    Sink,
    /// Thrown by a blast.
    Flail,
}

#[derive(Clone, Copy)]
struct Act {
    fall: Fall,
    t: f32,
    lasts: f32,
    /// When the hand opens and the gun falls.
    lets_go: f32,
    /// The way of the shot, in facing space.
    way: f32,
    /// Speed at the start in facing space.
    speed: f32,
    /// Hip height at the start.
    stand: f32,
    /// The wound from the hips, x along the spine.
    wound: Vec2,
    /// How far the body has tipped at the end.
    tip: f32,
}

/// What the muscles want now, in facing space.
struct Goal {
    /// Hip height as a share of `Act::stand`.
    hold: f32,
    speed: f32,
    lean: f32,
    head: f32,
    /// From the shoulder. None: that hand goes to the wound.
    hands: [Option<Vec2>; 2],
    /// Knee and ankle: x from the hips, y from the floor. Then how hard the leg goes there.
    legs: [(Vec2, Vec2, f32); 2],
}

struct Bleeder {
    at: usize,
    /// Blood spurts along `from -> at`. None: it only drips.
    from: Option<usize>,
    left: f32,
    rate: f32,
    speed: f32,
    pulse: bool,
    carry: f32,
}

struct Pool {
    entity: Entity,
    age: f32,
    at: Vec2,
    normal: Vec2,
    /// Half its width at most.
    most: f32,
}

#[derive(Component)]
pub struct Ragdoll {
    serial: u64,
    pub victim: PlayerId,
    /// Where the simulation has the body. It only moves when a teammate drags it.
    body: Option<Vec2>,
    /// The man is up again somewhere else: nobody needs this body any more.
    left: bool,
    /// Seconds since then.
    stays: f32,
    /// Seconds since it began to go. 0 = it stays.
    going: f32,
    /// Where a helper holds the shoulders, and for how many seconds more.
    held: (Vec2, f32),
    act: Act,
    /// Seconds on the ground since the muscles let go.
    down: f32,
    /// A mate works on him, and the clock of the breaths this gives him.
    tended: bool,
    pulse: f32,
    /// His own clothes, how high mud and water reached while he stood, and the mud line as last drawn.
    paint: [Handle<SoldierMaterial>; 2],
    grime: Vec2,
    line: f32,
    facing: f32,
    pts: Vec<Pt>,
    links: Vec<Link>,
    bends: Vec<Bend>,
    parts: Vec<Part>,
    bleeders: Vec<Bleeder>,
    age: f32,
    still: f32,
    asleep: bool,
    pool_at: usize,
    pool_max: f32,
    pool: Option<Pool>,
    faded: usize,
    /// Which way it rolls off what it fell on, -1 to 1.
    roll: f32,
    /// How deep it has sunk into the ground.
    sunk: f32,
}

#[derive(Component)]
struct Drip {
    vel: Vec2,
    size: f32,
    stain: Option<f32>,
}

#[derive(Resource)]
struct GoreArt {
    stump: Handle<Mesh>,
    wound: Handle<Mesh>,
    chunks: [Handle<Mesh>; 4],
    helmets: [Handle<Mesh>; 2],
    /// A head with its helmet shot off.
    bare_head: Handle<Mesh>,
    pool: Handle<Mesh>,
    pool_material: Handle<ColorMaterial>,
    /// The pool on its way out.
    fade: Vec<Handle<ColorMaterial>>,
}

struct Hit {
    pos: Vec2,
    dir: Vec2,
    damage: f32,
}

#[allow(clippy::too_many_arguments)]
fn spawn_ragdolls(
    mut commands: Commands,
    mut events: MessageReader<SimEvent>,
    sim: Res<Sim>,
    art: Option<Res<SoldierArt>>,
    (mut wardrobe, mut guns, mut meshes, mut paints): (ResMut<Wardrobe>, ResMut<GunArt>, ResMut<Assets<Mesh>>, ResMut<Assets<SoldierMaterial>>),
    (gore, gear, faces): (Res<GoreArt>, Res<GearArt>, Res<FaceArt>),
    rigs: Query<(&SoldierRig, &SoldierPose)>,
    ragdolls: Query<(Entity, &Ragdoll)>,
    drips: Query<(), With<Drip>>,
    mut serial: Local<u64>,
) {
    let events: Vec<&Event> = events.read().map(|e| &e.0).collect();
    let Some(art) = art else { return };
    let mut live: Vec<(Entity, (bool, u64))> = ragdolls.iter().map(|(e, r)| (e, (!r.left, r.serial))).collect();
    let mut budget = MAX_DRIPS.saturating_sub(drips.iter().len());
    for event in &events {
        let Event::Killed { victim, killer, weapon, zone, cause, pos, vel } = **event else { continue };
        let Some((rig, pose)) = rigs.iter().find(|(r, _)| r.id == victim) else { continue };
        let Some(soldier) = sim.0.soldier(victim) else { continue };
        if pose.facing == 0.0 {
            continue;
        }
        let hits: Vec<Hit> = events
            .iter()
            .filter_map(|e| match **e {
                Event::Hit { victim: v, pos, dir, damage, .. } if v == victim => Some(Hit { pos, dir, damage }),
                _ => None,
            })
            .collect();
        let range = killer.and_then(|k| sim.0.soldier(k)).map_or(f32::MAX, |k| k.pos.distance(pos));
        if live.len() >= MAX_RAGDOLLS
            && let Some(i) = (0..live.len()).min_by_key(|&i| live[i].1)
        {
            commands.entity(live.swap_remove(i).0).despawn();
        }
        *serial += 1;
        let feet = pose.feet[0].y.min(pose.feet[1].y) - 1.5;
        let grime = paints.get(&rig.paint()[0]).map_or(Vec2::ZERO, |m| m.grime(feet));
        let paint = rig.paint().clone().map(|h| match paints.get(&h).map(SoldierMaterial::on_the_dead) {
            Some(m) => paints.add(m),
            None => h,
        });
        let role = role(&sim.0, soldier);
        let kill = Kill { victim, weapon, cause, zone, vel, range, hits, role, look: soldier.look, paint, grime, worn: gear.worn(role, victim), face: faces.asleep(role, &soldier.look), gun: soldier.weapon.kind, gun_mesh: guns.whole(&mut meshes, gun_of(soldier, &soldier.weapon)) };
        let clothes = wardrobe.outfit(&mut meshes, kill.role, &kill.look);
        let root = build(&mut commands, &art, &clothes, &gore, &sim.0.map, pose, &kill, *serial, &mut budget);
        live.push((root, (true, *serial)));
    }
}

struct Kill {
    victim: PlayerId,
    weapon: Option<WeaponKind>,
    cause: Option<Cause>,
    zone: Option<HitZone>,
    vel: Vec2,
    range: f32,
    hits: Vec<Hit>,
    /// 0 for the attackers, 1 for the defenders.
    role: usize,
    look: Look,
    gun: WeaponKind,
    gun_mesh: Handle<Mesh>,
    paint: [Handle<SoldierMaterial>; 2],
    grime: Vec2,
    /// The loose gear he had on, and his closed eyes.
    worn: Vec<Worn>,
    face: Option<Handle<Mesh>>,
}

#[allow(clippy::too_many_arguments)]
fn build(commands: &mut Commands, art: &SoldierArt, team: &TeamArt, gore: &GoreArt, map: &Map, pose: &SoldierPose, kill: &Kill, serial: u64, budget: &mut usize) -> Entity {
    let f = pose.facing;
    let gun_len = match kill.gun {
        WeaponKind::Rifle | WeaponKind::Lmg | WeaponKind::Dmr | WeaponKind::Ak | WeaponKind::Aug | WeaponKind::Minigun => 26.0,
        WeaponKind::Smg | WeaponKind::Pistol | WeaponKind::MachinePistol | WeaponKind::Revolver | WeaponKind::Vector => 18.0,
        WeaponKind::Shotgun | WeaponKind::SawnOff => 23.0,
        WeaponKind::Sniper | WeaponKind::GrenadeLauncher | WeaponKind::Rocket | WeaponKind::Tools => 32.0,
    };
    let mut pts = vec![
        Pt::new(pose.head, 6.0, 1.0),
        Pt::new(pose.neck, 4.5, 0.8),
        Pt::new(pose.hips, 5.5, 0.5),
        Pt::new(pose.shoulders[0], 5.0, 0.8),
        Pt::new(pose.shoulders[1], 5.0, 0.8),
        Pt::new(pose.elbows[0], 2.4, 1.4),
        Pt::new(pose.elbows[1], 2.4, 1.4),
        Pt::new(pose.hands[0], 2.0, 1.8),
        Pt::new(pose.hands[1], 2.0, 1.8),
        Pt::new(pose.knees[0], 3.0, 1.1),
        Pt::new(pose.knees[1], 3.0, 1.1),
        Pt::new(pose.feet[0], 2.6, 1.3),
        Pt::new(pose.feet[1], 2.6, 1.3),
        Pt::new(pose.gun, 2.0, 1.0),
        Pt::new(pose.gun + Vec2::from_angle(pose.gun_angle) * gun_len, 2.0, 1.0),
    ];
    for i in [ELBOWS, HANDS, KNEES, FEET].concat() {
        pts[i].grip = LIMB_GRIP;
    }
    // The two ends of the gun land one after the other and clatter.
    for i in [BUTT, MUZZLE] {
        (pts[i].grip, pts[i].bounce) = (0.5, 0.32);
    }
    let mut links = Vec::new();
    let mut link = |a: usize, b: usize, min: Option<f32>| {
        let len = pts[a].p.distance(pts[b].p);
        links.push(Link { a, b, len: min.map_or(len, |m| len * m), min_only: min.is_some() });
    };
    link(HEAD, NECK, None);
    link(HEAD, HIPS, Some(0.88));
    for a in [NECK, HIPS, SHOULDERS[0], SHOULDERS[1]] {
        for b in [NECK, HIPS, SHOULDERS[0], SHOULDERS[1]] {
            if a < b {
                link(a, b, None);
            }
        }
    }
    for i in 0..2 {
        link(SHOULDERS[i], ELBOWS[i], None);
        link(ELBOWS[i], HANDS[i], None);
        link(HIPS, KNEES[i], None);
        link(KNEES[i], FEET[i], None);
        link(SHOULDERS[i], HANDS[i], Some(0.35));
        link(HIPS, FEET[i], Some(0.5));
        link(NECK, KNEES[i], Some(0.6));
    }
    link(BUTT, MUZZLE, None);
    link(HANDS[0], BUTT, None);
    link(HANDS[0], MUZZLE, None);
    let bends = (0..2)
        .flat_map(|i| [Bend { a: HIPS, m: KNEES[i], c: FEET[i], side: -1.0 }, Bend { a: SHOULDERS[i], m: ELBOWS[i], c: HANDS[i], side: 1.0 }])
        .collect();

    let down = vec2(0.0, -1.0);
    let part = |mesh: &Handle<Mesh>, at: usize, a: usize, b: usize, u: Vec2, shade: bool| Part {
        entity: Entity::PLACEHOLDER,
        mesh: mesh.clone(),
        at,
        a,
        b,
        u,
        off: Vec2::ZERO,
        tilt: 0.0,
        scale: 1.0,
        shade,
    };
    let close = kill.range < 220.0 || kill.hits.len() >= 5;
    let head_gib = kill.zone == Some(HitZone::Head)
        && (kill.weapon == Some(WeaponKind::Sniper) || (kill.weapon == Some(WeaponKind::Shotgun) && close));
    let limbs = |i: usize, shade: bool| {
        [
            part(&team.thigh, HIPS, HIPS, KNEES[i], down, shade),
            part(&team.shin, KNEES[i], KNEES[i], FEET[i], down, shade),
            part(&art.boot, FEET[i], KNEES[i], FEET[i], down, shade),
        ]
    };
    let arm = |i: usize, shade: bool| {
        [
            part(&team.upper_arm, SHOULDERS[i], SHOULDERS[i], ELBOWS[i], down, shade),
            part(&team.forearm, ELBOWS[i], ELBOWS[i], HANDS[i], down, shade),
            part(&art.hand, HANDS[i], ELBOWS[i], HANDS[i], down, shade),
        ]
    };
    let mut parts: Vec<Part> = Vec::new();
    let spine_up = vec2(0.0, 10.5);
    // What hung on him while he lived stays on him.
    let (mut behind, mut over_chest, mut over_leg) = (Vec::new(), Vec::new(), Vec::new());
    for worn in &kill.worn {
        match worn {
            Worn::Chest(mesh, off, tilt) => {
                let list = if off.x < 0.0 { &mut behind } else { &mut over_chest };
                list.push(Part { off: *off, tilt: *tilt, ..part(mesh, HIPS, HIPS, NECK, spine_up, false) });
            }
            Worn::Thigh(mesh, leg, off) => {
                let list = if *leg == 1 { &mut behind } else { &mut over_leg };
                list.push(Part { off: *off, ..part(mesh, HIPS, HIPS, KNEES[*leg], down, false) });
            }
        }
    }
    over_chest.push(Part { off: vec2(-3.6, 1.6), ..part(&art.canteen, HIPS, HIPS, NECK, spine_up, false) });
    parts.extend(limbs(1, true));
    parts.extend(arm(1, true));
    parts.extend(behind);
    parts.push(part(&team.torso, HIPS, HIPS, NECK, spine_up, false));
    parts.extend(over_chest);
    parts.push(Part { scale: HEAD_SCALE, ..part(&team.head, NECK, NECK, HEAD, vec2(0.6, 6.0), false) });
    if let Some(face) = kill.face.as_ref().filter(|_| !head_gib) {
        parts.push(Part { scale: HEAD_SCALE, ..part(face, NECK, NECK, HEAD, vec2(0.6, 6.0), false) });
    }
    parts.extend(limbs(0, false));
    parts.extend(over_leg);
    parts.push(part(&kill.gun_mesh, BUTT, BUTT, MUZZLE, Vec2::X, false));
    parts.extend(arm(0, false));

    // Velocity: the soldier's own motion plus a push along the killing shot. A bullet does not throw a body:
    // it knocks the chest back, so the soldier topples the way the shot went while the knees give.
    let last = kill.hits.last();
    let base = kill.vel - last.map_or(Vec2::ZERO, |h| h.dir * (h.damage * 3.0).min(500.0));
    let dir = last.map_or(vec2(-f, 0.0), |h| h.dir);
    let pellets = kill.hits.len();
    let throw = match kill.weapon {
        Some(WeaponKind::Rocket | WeaponKind::GrenadeLauncher | WeaponKind::Tools) => 420.0,
        Some(WeaponKind::Sniper) => 120.0,
        Some(WeaponKind::Shotgun | WeaponKind::SawnOff) => 14.0 * pellets.min(8) as f32 * if close { 1.3 } else { 0.6 },
        Some(WeaponKind::Rifle | WeaponKind::Lmg | WeaponKind::Dmr | WeaponKind::Ak | WeaponKind::Aug | WeaponKind::Minigun) => 55.0,
        Some(WeaponKind::Smg | WeaponKind::Pistol | WeaponKind::MachinePistol | WeaponKind::Revolver | WeaponKind::Vector) => 40.0,
        None => match kill.cause {
            Some(Cause::Grenade) => 480.0,
            Some(Cause::Butt) => 190.0,
            Some(Cause::Knife) => 40.0,
            _ => 0.0,
        },
    };
    let blast = throw > 250.0;
    let lift = if blast { 260.0 } else { 0.0 };
    let legs = kill.zone == Some(HitZone::Legs);
    let floor = map.floor_ray(pose.hips, pose.hips - Vec2::Y * 34.0);
    let stand = floor.map_or(0.0, |h| pose.hips.y - h.point.y);
    let solid = |from: Vec2, reach: f32| map.raycast(from, from + Vec2::X * f * reach).is_some_and(|h| h.normal.y < 0.6);
    let wall = solid(pose.hips + Vec2::Y * 5.0, -24.0);
    let parapet = solid(pose.hips - Vec2::Y * 8.0, 24.0) && !solid(pose.hips + Vec2::Y * 13.0, 30.0);
    let (luck, from_behind) = (rand(), dir.x * f > 0.3);
    let fall = match kill.cause {
        _ if kill.zone == Some(HitZone::Head) => Fall::Drop,
        _ if blast => Fall::Flail,
        Some(Cause::Crushed) => Fall::Drop,
        _ if floor.is_none() => Fall::Flail,
        // Flat on the belly there is nothing left to fall.
        _ if stand < 9.0 => Fall::Drop,
        _ if base.x.abs() > 150.0 => Fall::Stumble,
        _ if legs => Fall::Knees,
        None | Some(Cause::Butt | Cause::Knife) if last.is_some() => match luck {
            l if parapet && l < 0.6 => Fall::Drape,
            l if from_behind && l < 0.75 => Fall::Face,
            _ if from_behind => Fall::Knees,
            _ if wall => Fall::Slump,
            l if l < 0.4 => Fall::Fold,
            l if l < 0.78 => Fall::Sit,
            _ => Fall::Knees,
        },
        _ => Fall::Sink,
    };
    let (lasts, lets_go) = match fall {
        Fall::Drop => (0.0, 0.1),
        Fall::Knees => (0.95, 0.5),
        Fall::Fold => (0.85, 0.32),
        Fall::Face => (0.62, 0.22),
        Fall::Stumble => (0.68, 0.26),
        Fall::Sit => (1.05, 0.42),
        Fall::Slump => (1.25, 0.6),
        Fall::Drape => (0.8, 0.45),
        Fall::Sink => (1.2, 0.7),
        Fall::Flail => (1.0, 0.05),
    };
    let spine = (pose.neck - pose.hips).normalize_or(Vec2::Y);
    let wound_at = last.map_or(vec2(5.0, 0.0), |h| {
        let v = h.pos - pose.hips;
        vec2(v.dot(spine).clamp(2.0, 9.0), v.dot(spine.perp()).clamp(-2.5, 2.5))
    });
    let act = Act {
        fall,
        t: 0.0,
        lasts: lasts * (0.9 + 0.2 * rand()),
        lets_go: lets_go * (0.7 + 0.6 * rand()),
        way: if dir.x * f < 0.0 { -1.0 } else { 1.0 },
        speed: base.x * f,
        stand: stand.min(24.0),
        wound: wound_at,
        tip: match fall {
            Fall::Sit if rand() < 0.7 => 1.4,
            Fall::Sit => -0.7,
            _ if rand() < 0.5 => -0.5,
            _ => -1.3,
        },
    };
    // A blast turns the body over while it flies.
    let tumble = if blast { dir.x.signum() * (2.5 + rand() * 4.0) } else { 0.0 };
    for pt in pts.iter_mut() {
        let h = ((pt.p.y - pose.hips.y) / 14.0).clamp(-1.0, 1.2);
        let k = match fall {
            Fall::Drop => 0.35,
            Fall::Flail => 0.8,
            _ if legs => 0.9 - 0.5 * h,
            _ => 0.6 + 0.5 * h,
        };
        pt.set_vel(base * 0.85 + dir * throw * k + Vec2::Y * lift + (pt.p - pose.hips).perp() * tumble);
    }
    for h in &kill.hits {
        let near = (0..BODY_POINTS).min_by(|&a, &b| pts[a].p.distance(h.pos).total_cmp(&pts[b].p.distance(h.pos))).unwrap_or(HIPS);
        pts[near].push(h.dir * if blast { (h.damage * 5.0).min(450.0) } else { (h.damage * 2.5).min(140.0) });
    }
    if fall == Fall::Drop {
        // The knees buckle, so he crumples where he stands instead of tipping like a plank.
        for i in 0..2 {
            pts[KNEES[i]].push(vec2(f * 75.0, 0.0));
        }
        pts[HIPS].push(vec2(-f * 20.0, -70.0));
    }

    let wound = last.map_or(HIPS, |h| (0..BODY_POINTS).min_by(|&a, &b| pts[a].p.distance(h.pos).total_cmp(&pts[b].p.distance(h.pos))).unwrap_or(HIPS));
    let mut rd = Ragdoll {
        serial,
        victim: kill.victim,
        body: None,
        left: false,
        stays: 0.0,
        going: 0.0,
        held: (Vec2::ZERO, 0.0),
        act,
        down: 0.0,
        tended: false,
        pulse: 0.0,
        paint: kill.paint.clone(),
        grime: kill.grime,
        line: f32::MAX,
        facing: f,
        pts,
        links,
        bends,
        parts,
        bleeders: Vec::new(),
        age: 0.0,
        still: 0.0,
        asleep: false,
        pool_at: wound,
        pool_max: 30.0 + rand() * 12.0,
        pool: None,
        faded: 0,
        roll: 0.0,
        sunk: 0.0,
    };
    let mut drips = Vec::new();
    if head_gib {
        gib_head(&mut rd, gore, kill.role, dir, base, &mut drips);
    } else if kill.zone == Some(HitZone::Head) {
        rd.pts[HEAD].push(dir * 150.0);
        rd.pts[NECK].push(dir * 40.0);
        // Only a hard hat flies off. In the standard gear blue wears one, while red's shemagh stays on.
        let helmet = match kill.look.style(Clothes::Head) {
            0 => kill.role == 1,
            style => matches!(style, 4 | 6 | 7),
        };
        if helmet {
            pop_helmet(&mut rd, gore, kill.role, dir, base, 0.6);
            if let Some(p) = rd.parts.iter_mut().find(|p| p.at == NECK && p.b == HEAD) {
                p.mesh = gore.bare_head.clone();
            }
        }
        rd.bleeders.push(Bleeder { at: HEAD, from: Some(NECK), left: 3.5, rate: 22.0, speed: 50.0, pulse: false, carry: 0.0 });
        rd.pool_at = HEAD;
        rd.pool_max = 40.0;
    } else {
        rd.bleeders.push(Bleeder { at: wound, from: None, left: 4.0, rate: 14.0, speed: 0.0, pulse: false, carry: 0.0 });
    }
    if kill.weapon == Some(WeaponKind::Shotgun) && close && !head_gib && rand() < 0.4 {
        let (joint, child, parent) = if legs { (KNEES[0], FEET[0], HIPS) } else { (ELBOWS[0], HANDS[0], SHOULDERS[0]) };
        sever(&mut rd, gore, joint, child, parent, dir);
    }
    // Right on top of a blast a leg goes.
    if blast && last.is_some_and(|h| h.damage > 90.0) && !head_gib && rand() < 0.6 {
        sever(&mut rd, gore, KNEES[0], FEET[0], HIPS, dir);
    }

    let root = commands.spawn((rd.place(map), Visibility::default())).id();
    for (i, p) in rd.parts.iter_mut().enumerate() {
        let material = &rd.paint[usize::from(p.shade)];
        p.entity = commands
            .spawn((
                Mesh2d(p.mesh.clone()),
                MeshMaterial2d(material.clone()),
                Transform::from_xyz(0.0, 0.0, i as f32 * 0.008),
                ChildOf(root),
            ))
            .id();
    }
    for (at, vel, size) in drips {
        spawn_drip(commands, budget, at, vel, size);
    }
    draw(&rd, &mut |e, tf| {
        commands.entity(e).insert(tf);
    });
    commands.entity(root).insert(rd);
    root
}

fn gib_head(rd: &mut Ragdoll, gore: &GoreArt, role: usize, dir: Vec2, base: Vec2, drips: &mut Vec<(Vec2, Vec2, f32)>) {
    let head = rd.pts[HEAD].p;
    rd.links.retain(|l| l.a != HEAD && l.b != HEAD);
    rd.pts[HEAD].r = 0.5;
    if let Some(p) = rd.parts.iter_mut().find(|p| p.at == NECK && p.b == HEAD) {
        p.mesh = gore.stump.clone();
        p.scale = 1.0;
        p.a = HIPS;
        p.b = NECK;
        p.u = vec2(0.0, 1.0);
    }
    rd.pts[NECK].push(dir * 220.0);
    pop_helmet(rd, gore, role, dir, base, 1.0);

    let angle = dir.to_angle();
    for i in 0..14 + fastrand::usize(0..6) {
        let mut pt = Pt::new(head + vec2(rand() - 0.5, rand() - 0.5) * 6.0, 1.4, 1.0);
        let v = Vec2::from_angle(angle + (rand() - 0.5) * 1.5) * (140.0 + rand() * 620.0) + Vec2::Y * (60.0 + rand() * 200.0);
        pt.set_vel(base * 0.4 + v);
        pt.angle = rand() * TAU;
        pt.spin = (rand() - 0.5) * 40.0;
        let at = rd.pts.len();
        rd.pts.push(pt);
        rd.parts.push(Part {
            entity: Entity::PLACEHOLDER,
            mesh: gore.chunks[i % 4].clone(),
            at,
            a: at,
            b: at,
            u: Vec2::Y,
            off: Vec2::ZERO,
            tilt: 0.0,
            scale: 1.3 + rand() * 1.6,
            shade: false,
        });
        if i % 2 == 0 {
            rd.bleeders.push(Bleeder { at, from: None, left: 0.7, rate: 16.0, speed: 0.0, pulse: false, carry: 0.0 });
        }
    }
    for _ in 0..90 {
        let size = 1.2 + 3.4 * rand() * rand();
        let v = Vec2::from_angle(angle + (rand() - 0.5) * 1.3) * (120.0 + 700.0 * rand().sqrt()) + Vec2::Y * 80.0;
        drips.push((head + vec2(rand() - 0.5, rand() - 0.5) * 8.0, base * 0.3 + v, size));
    }
    for _ in 0..25 {
        let v = Vec2::from_angle(rand() * TAU) * (40.0 + rand() * 220.0) + Vec2::Y * 120.0;
        drips.push((head, v, 1.2 + rand() * 2.0));
    }
    rd.bleeders.push(Bleeder { at: NECK, from: Some(HIPS), left: 3.0, rate: 70.0, speed: 230.0, pulse: true, carry: 0.0 });
    rd.pool_at = NECK;
    rd.pool_max = 58.0;
}

/// The helmet flies off: two points, so it tumbles and lands on its rim. `strength` scales the pop.
fn pop_helmet(rd: &mut Ragdoll, gore: &GoreArt, role: usize, dir: Vec2, base: Vec2, strength: f32) {
    let (head, neck) = (rd.pts[HEAD].p, rd.pts[NECK].p);
    let (a, b) = (rd.pts.len(), rd.pts.len() + 1);
    let spin = if rand() < 0.5 { -1.0 } else { 1.0 };
    let pop = base * 0.5 + (dir * (260.0 + rand() * 200.0) + Vec2::Y * (380.0 + rand() * 180.0)) * strength;
    let mut pa = Pt::new(neck, 3.0, 1.0);
    let mut pb = Pt::new(head, 4.5, 1.0);
    pa.set_vel(pop - dir.perp() * spin * 160.0);
    pb.set_vel(pop + dir.perp() * spin * 160.0);
    rd.pts.extend([pa, pb]);
    rd.links.push(Link { a, b, len: neck.distance(head), min_only: false });
    rd.parts.push(Part {
        entity: Entity::PLACEHOLDER,
        mesh: gore.helmets[role].clone(),
        at: a,
        a,
        b,
        u: vec2(0.6, 6.0),
        off: Vec2::ZERO,
        tilt: 0.0,
        scale: HEAD_SCALE,
        shade: false,
    });
}

/// Tears the limb off at `joint`: the piece from `joint` to `child` gets its own copy of the joint.
fn sever(rd: &mut Ragdoll, gore: &GoreArt, joint: usize, child: usize, parent: usize, dir: Vec2) {
    // The muscles would pull at the piece that is gone. The gun falls in the first step.
    (rd.act.lasts, rd.act.lets_go) = (0.0, STEP);
    let n = rd.pts.len();
    rd.pts.push(rd.pts[joint]);
    for l in &mut rd.links {
        if (l.a, l.b) == (joint, child) {
            l.a = n;
        } else if (l.a, l.b) == (child, joint) {
            l.b = n;
        }
    }
    rd.links.retain(|l| !(l.min_only && (l.a == child || l.b == child)));
    rd.bends.retain(|b| b.m != joint);
    for p in &mut rd.parts {
        if p.a == joint && p.b == child {
            p.a = n;
            if p.at == joint {
                p.at = n;
            }
        }
    }
    for i in [n, child] {
        rd.pts[i].push(dir * 320.0 + Vec2::Y * 180.0);
    }
    rd.pts[n].r = 2.6;
    for at in [joint, n] {
        rd.parts.push(Part { entity: Entity::PLACEHOLDER, mesh: gore.wound.clone(), at, a: at, b: at, u: Vec2::Y, off: Vec2::ZERO, tilt: 0.0, scale: 1.0, shade: false });
    }
    rd.bleeders.push(Bleeder { at: joint, from: Some(parent), left: 3.0, rate: 45.0, speed: 170.0, pulse: true, carry: 0.0 });
    rd.bleeders.push(Bleeder { at: n, from: Some(child), left: 1.6, rate: 25.0, speed: 60.0, pulse: false, carry: 0.0 });
    rd.pool_at = joint;
    rd.pool_max = 50.0;
}

/// Seconds a body lies there after its man is back, and how many of those lie on the whole map.
fn stays(graphics: Graphics) -> (f32, usize) {
    match graphics {
        Graphics::Low => (4.0, 6),
        Graphics::Medium => (12.0, 12),
        Graphics::High => (18.0, 18),
        Graphics::Ultra => (24.0, 24),
    }
}

/// The bodies that have to go now: too many on one spot or on the map, the oldest first.
fn crowd(bodies: &[(u64, Vec2, bool)], most: usize) -> Vec<u64> {
    let mut left: Vec<u64> = bodies.iter().filter(|b| b.2).map(|b| b.0).collect();
    left.sort_unstable();
    let over = left.len().saturating_sub(most);
    let mut go: Vec<u64> = left[..over].to_vec();
    for &(serial, at, _) in bodies.iter().filter(|b| b.2) {
        let later = bodies.iter().filter(|o| o.0 > serial && (o.1 - at).abs().cmplt(Vec2::splat(CROWD_REACH)).all()).count();
        if later >= CROWD {
            go.push(serial);
        }
    }
    go
}

#[allow(clippy::too_many_arguments)]
fn step_ragdolls(
    mut commands: Commands,
    time: Res<Time>,
    sim: Res<Sim>,
    (gore, graphics): (Res<GoreArt>, Res<Graphics>),
    camera: Single<(&Transform, &Projection), (With<MainCamera>, Without<Ragdoll>)>,
    mut ragdolls: Query<(Entity, &mut Ragdoll, &mut Transform)>,
    mut tfs: Query<&mut Transform, (Without<Ragdoll>, Without<MainCamera>)>,
    mut mats: Query<&mut MeshMaterial2d<ColorMaterial>>,
    mut paints: ResMut<Assets<SoldierMaterial>>,
    drips: Query<(), With<Drip>>,
    (mut acc, mut ground): (Local<f32>, Local<(u64, u32)>),
) {
    let dt = time.delta_secs().min(0.05);
    *acc += dt;
    let steps = (*acc / STEP) as usize;
    *acc -= steps as f32 * STEP;
    let map = &sim.0.map;
    let before = std::mem::replace(&mut *ground, (map.seed, map.revision));
    if before.0 != map.seed {
        // A new round has fresh ground.
        for (root, ..) in &ragdolls {
            commands.entity(root).despawn();
        }
        return;
    }
    let dug = before.1 != map.revision;
    let Projection::Orthographic(o) = camera.1 else { return };
    let half = o.area.size() * 0.5 + 60.0;
    let mut budget = MAX_DRIPS.saturating_sub(drips.iter().len());
    let lying: Vec<(u64, Vec2)> = ragdolls.iter().map(|(_, rd, _)| (rd.serial, rd.pts[HIPS].p)).collect();
    let (stay, most) = stays(*graphics);
    let bodies: Vec<(u64, Vec2, bool)> = ragdolls.iter().filter(|(_, rd, _)| rd.going == 0.0).map(|(_, rd, _)| (rd.serial, rd.pts[HIPS].p, rd.left)).collect();
    let too_many = crowd(&bodies, most);
    for (root, mut rd, mut place) in &mut ragdolls {
        let rd = &mut *rd;
        rd.age += dt;
        rd.settle(&lying, map, dt);
        // The body is the man's own while he is dead, so teammates can find it to revive him.
        // After that it lies there for a while and goes when nobody looks, or slowly.
        match sim.0.soldier(rd.victim).filter(|_| !rd.left) {
            Some(s) if !s.alive => {
                let moved = rd.body.map_or(0.0, |b| s.pos.x - b.x);
                rd.body = Some(s.pos);
                rd.held.1 = (rd.held.1 - dt).max(0.0);
                if moved.abs() > 0.05 && moved.abs() < 40.0 {
                    rd.asleep = false;
                    rd.still = 0.0;
                    rd.act.lasts = 0.0;
                    // Snapshots move the body in jumps, so the hold outlasts the gap between two of them.
                    rd.held.1 = 0.25;
                    if rand() < moved.abs() * 0.07 {
                        let at = rd.pts[HIPS].p;
                        spawn_drip(&mut commands, &mut budget, at, vec2((rand() - 0.5) * 20.0, -40.0), 1.6 + rand() * 1.6);
                    }
                }
                rd.held.0 = s.pos + Vec2::Y * DRAG_HOLD;
                rd.tended = s.revive > 0.0;
                rd.asleep &= !rd.tended;
            }
            // Helped up: the soldier himself gets up from here.
            Some(s) if rd.body.is_some_and(|b| b.distance(s.pos) < 30.0) => {
                commands.entity(root).despawn();
                continue;
            }
            _ => {
                (rd.left, rd.tended, rd.held.1) = (true, false, 0.0);
                let hips = rd.pts[HIPS].p;
                let seen = (hips - camera.0.translation.truncate()).abs().cmplt(half).all();
                rd.stays += dt;
                if rd.going > 0.0 || rd.stays > stay || too_many.contains(&rd.serial) {
                    rd.going += dt;
                    if !seen || rd.going > GO {
                        commands.entity(root).despawn();
                        continue;
                    }
                }
            }
        }
        // A shell took the ground from under it.
        if dug && rd.asleep {
            let hips = rd.pts[HIPS].p;
            if map.floor_ray(hips, hips - Vec2::Y * 16.0).is_none() {
                (rd.asleep, rd.still) = (false, 0.0);
            }
        }
        let awake = !rd.asleep;
        if awake {
            for _ in 0..steps.min(5) {
                rd.step(map);
            }
        }
        bleed(rd, dt, &mut commands, &mut budget);
        let now = rd.place(map);
        if now.translation.distance(place.translation) > 0.02 {
            *place = now;
        }
        update_pool(rd, dt, root, &place, map, &gore, &mut commands, &mut tfs);
        // The ground has most of it by then, so only the last of it fades.
        let fading = (rd.going / GO - 0.45) / 0.55;
        if fading > 0.0 {
            let level = ((fading * FADE_LEVELS as f32) as usize).min(FADE_LEVELS - 1);
            if rd.faded != level + 1 {
                rd.faded = level + 1;
                for paint in &rd.paint {
                    if let Some(mut m) = paints.get_mut(paint) {
                        m.fade((level + 1) as f32 / (FADE_LEVELS + 1) as f32);
                    }
                }
                if let Some(pool) = &rd.pool
                    && let Ok(mut m) = mats.get_mut(pool.entity)
                {
                    m.0 = gore.fade[level].clone();
                }
            }
        }
        if awake {
            rd.stain(&mut paints);
            draw(rd, &mut |e, new| {
                if let Ok(mut tf) = tfs.get_mut(e) {
                    tf.translation.x = new.translation.x;
                    tf.translation.y = new.translation.y;
                    tf.rotation = new.rotation;
                    tf.scale = new.scale;
                }
            });
        }
    }
}

fn draw(rd: &Ragdoll, set: &mut impl FnMut(Entity, Transform)) {
    let f = rd.facing;
    for (i, p) in rd.parts.iter().enumerate() {
        let at = rd.pts[p.at].p;
        let angle = if p.a == p.b {
            rd.pts[p.a].angle
        } else {
            (rd.pts[p.b].p - rd.pts[p.a].p).to_angle() - vec2(p.u.x * f, p.u.y).to_angle()
        };
        let at = at + Vec2::from_angle(angle).rotate(vec2(p.off.x * f, p.off.y));
        let tf = Transform {
            translation: at.extend(i as f32 * 0.008),
            rotation: Quat::from_rotation_z(angle + p.tilt * f),
            scale: vec3(f * p.scale, p.scale, 1.0),
        };
        set(p.entity, tf);
    }
}

impl Ragdoll {
    /// The body in which this man lies until he comes back.
    pub fn holds(&self, man: PlayerId) -> bool {
        self.victim == man && !self.left
    }

    /// The body as a pose, from which he can get up. None once he is up elsewhere.
    pub fn joints(&self) -> Option<SoldierPose> {
        let at = |i: usize| self.pts[i].p;
        (!self.left).then(|| SoldierPose {
            facing: self.facing,
            head: at(HEAD),
            neck: at(NECK),
            hips: at(HIPS),
            shoulders: SHOULDERS.map(at),
            elbows: ELBOWS.map(at),
            hands: HANDS.map(at),
            knees: KNEES.map(at),
            feet: FEET.map(at),
            gun: at(BUTT),
            gun_angle: (at(MUZZLE) - at(BUTT)).to_angle(),
        })
    }

    /// Off the bodies and the ridge it fell on, then down into the mud. Helpers pull it out again.
    fn settle(&mut self, lying: &[(u64, Vec2)], map: &Map, dt: f32) {
        let hips = self.pts[HIPS].p;
        let on = |p: Vec2| (p.x - hips.x).abs() < HEAP && (p.y - hips.y).abs() < HEAP;
        let handled = self.tended || self.held.1 > 0.0;
        self.roll = 0.0;
        if self.age > 0.35 && self.age < 3.5 && !handled && self.body.is_none_or(|b| (hips.x - b.x).abs() < ROLL) {
            let even = if self.serial % 2 == 0 { 1.0 } else { -1.0 };
            for &(_, p) in lying.iter().filter(|(serial, p)| *serial < self.serial && on(*p)) {
                let off = hips.x - p.x;
                self.roll += (1.0 - off.abs() / HEAP) * if off.abs() < 1.0 { even } else { off.signum() };
            }
            // On a ridge the lower side wins.
            let (here, left, right) = (map.ground_height(hips.x), map.ground_height(hips.x - 50.0), map.ground_height(hips.x + 50.0));
            if here - left > 8.0 && here - right > 8.0 {
                self.roll += if left < right { -1.0 } else { 1.0 };
            }
            self.roll = self.roll.clamp(-1.0, 1.0);
        }
        // A floor of boards or stone takes nobody in.
        let soft = hips.y - map.ground_height(hips.x) < 18.0;
        let above = lying.iter().filter(|(serial, p)| *serial > self.serial && on(*p)).count() as f32;
        let deep = if handled || !soft || self.age < LAID { 0.0 } else if self.going > 0.0 { BURIED } else { (SINK + SINK_UNDER * above).min(SINK_MOST) };
        let pace = if handled { 9.0 } else if self.going > 0.0 { BURIED / GO } else { 1.6 };
        self.sunk += (deep - self.sunk).clamp(-pace * dt, pace * dt);
    }

    /// Where the drawing of the body stands. The living are always in front of it. Once it lies, so is the edge of the ground.
    fn place(&self, map: &Map) -> Transform {
        let slot = (self.serial % SLOTS) as f32;
        if self.age < LAID && self.sunk == 0.0 {
            return Transform::from_xyz(0.0, 0.0, z::SPLATS + 2.0 + slot * 0.27);
        }
        let flat = 1.0 - FLATTEN * (self.sunk / SINK_MOST).min(1.0);
        let floor = map.ground_height(self.pts[HIPS].p.x);
        Transform::from_xyz(0.0, floor * (1.0 - flat) - self.sunk, z::BLOOD_BEHIND + 1.5 + slot * 0.1).with_scale(vec3(1.0, flat, 0.4))
    }

    /// Mud on the legs stays on the legs while he falls. On the ground he lies in it.
    fn stain(&mut self, paints: &mut Assets<SoldierMaterial>) {
        let low = self.pts[..BODY_POINTS].iter().map(|p| p.p.y - p.r).fold(f32::MAX, f32::min);
        let k = smooth(self.age / 1.1);
        let sinks = |high: f32, lies: f32| low + high + (high.min(lies) - high) * k;
        let mud = sinks(self.grime.x, 6.5).max(low + 1.6 * k);
        if (mud - self.line).abs() < 0.3 {
            return;
        }
        self.line = mud;
        let water = if self.grime.y > 0.0 { sinks(self.grime.y, 9.0) } else { f32::MIN };
        for paint in &self.paint {
            if let Some(mut m) = paints.get_mut(paint) {
                m.lies_in(mud, water);
            }
        }
    }

    /// The middle of the chest in the world, and the angle of the spine from the hips to the neck.
    pub fn chest(&self) -> (Vec2, f32) {
        let (hips, neck) = (self.pts[HIPS].p, self.pts[NECK].p);
        (hips.lerp(neck, 0.6), (neck - hips).to_angle())
    }

    /// Steers point `i` toward `to` on top of the speed `with`. It sets a speed and not a force, so nothing swings or shakes.
    fn drive(&mut self, i: usize, to: Vec2, with: Vec2, rate: f32, strength: f32) {
        let pt = &mut self.pts[i];
        let v = pt.p - pt.prev;
        let want = with + (to - pt.p).clamp_length_max(20.0) * rate * STEP;
        pt.prev = pt.p - v.lerp(want, strength);
    }

    /// The muscles of a man who goes down. They carry him less and less until he is limp.
    fn act(&mut self, map: &Map) {
        let before = self.act.t;
        self.act.t += STEP;
        let act = self.act;
        if before < act.lets_go && act.t >= act.lets_go {
            self.links.retain(|l| l.a != HANDS[0] || (l.b != BUTT && l.b != MUZZLE));
            self.pts[MUZZLE].push(vec2((rand() - 0.5) * 60.0, (rand() - 0.5) * 160.0));
        }
        if act.t >= act.lasts {
            return;
        }
        let u = act.t / act.lasts;
        let f = self.facing;
        let hips = self.pts[HIPS].p;
        let with = hips - self.pts[HIPS].prev;
        let spine = (self.pts[NECK].p - hips).normalize_or(Vec2::Y);
        let tone = 1.0 - smooth((u - 0.55) / 0.45);
        if act.fall == Fall::Flail {
            for i in 0..2 {
                let (a, b) = (act.t * 15.0 + i as f32 * 2.6, act.t * 11.0 + i as f32 * 3.4);
                let hand = self.pts[SHOULDERS[i]].p + spine.rotate(vec2(5.0 + 9.0 * a.sin(), 13.0 * a.cos()));
                let knee = hips + spine.rotate(vec2(-8.5, 6.0 * b.sin() - 3.0 * f));
                self.drive(HANDS[i], hand, with, 12.0, 0.1 * tone);
                self.drive(KNEES[i], knee, with, 10.0, 0.08 * tone);
            }
            return;
        }
        // Over an edge there is nothing to stand on.
        let Some(floor) = map.floor_ray(hips, hips - Vec2::Y * (act.stand + 12.0)).map(|h| h.point.y) else { return };
        let goal = act.goal(u);
        // Muscles that hold a part up also carry its weight.
        let carry = Vec2::Y * GRAVITY * STEP * STEP * tone;
        for pt in &mut self.pts[..HANDS[0]] {
            pt.prev -= carry;
        }
        let pt = &mut self.pts[HIPS];
        let v = pt.p - pt.prev;
        let want = vec2(goal.speed * f * STEP, ((floor + goal.hold * act.stand - pt.p.y) * 16.0 * STEP).clamp(-2.6, 1.2));
        pt.prev = pt.p - v.lerp(want, 0.3 * tone);

        let place = |v: Vec2, angle: f32| {
            let v = Vec2::from_angle(angle).rotate(v);
            vec2(v.x * f, v.y)
        };
        let neck = hips + place(vec2(0.0, 10.5), goal.lean);
        self.drive(NECK, neck, with, 13.0, 0.22 * tone);
        for i in SHOULDERS {
            self.drive(i, hips + place(vec2(0.0, 8.0), goal.lean), with, 13.0, 0.18 * tone);
        }
        self.drive(HEAD, neck + place(vec2(0.6, 6.0), goal.lean * 0.6 + goal.head), with, 11.0, 0.16 * tone);
        for (i, (knee, foot, w)) in goal.legs.into_iter().enumerate() {
            if w > 0.0 {
                self.drive(KNEES[i], vec2(hips.x + knee.x * f, floor + knee.y), with, 14.0, 0.25 * tone * w);
                self.drive(FEET[i], vec2(hips.x + foot.x * f, floor + foot.y), with, 14.0, 0.25 * tone * w);
            }
        }
        let wound = if act.fall == Fall::Knees { hips.lerp(self.pts[KNEES[0]].p, 0.55) } else { hips + spine.rotate(act.wound) };
        for (i, hand) in goal.hands.into_iter().enumerate() {
            // The hand on the wound stays there a little longer than the rest holds.
            let (to, w) = hand.map_or((wound, (tone * 1.6).min(1.0)), |h| (self.pts[SHOULDERS[i]].p + vec2(h.x * f, h.y), tone));
            self.drive(HANDS[i], to, with, 13.0, 0.22 * w * smooth(act.t / 0.12));
        }
    }

    /// The last breath and a twitch or two, then nothing.
    fn die(&mut self) {
        let before = self.down;
        self.down += STEP;
        if self.act.fall != Fall::Drop && self.down < LAST_BREATH {
            let breath = (self.down / LAST_BREATH * TAU).sin().max(0.0);
            for i in [NECK, SHOULDERS[0], SHOULDERS[1]] {
                self.pts[i].prev.y -= GRAVITY * STEP * STEP * breath * 1.15;
            }
        }
        let (hips, neck) = (self.pts[HIPS].p, self.pts[NECK].p);
        let spine = neck - hips;
        // On the back a hand comes to rest on the chest, or an arm falls back past the head.
        if self.down < 0.5 && self.act.fall != Fall::Slump && spine.x * self.facing < -5.0 {
            match self.serial % 3 {
                0 => self.drive(HANDS[1], hips + spine * 0.6 + Vec2::Y * 3.0, Vec2::ZERO, 6.0, 0.06),
                1 => self.drive(HANDS[1], neck + spine * 0.9, Vec2::ZERO, 6.0, 0.06),
                _ => {}
            }
        }
        let side = (self.serial % 2) as usize;
        for (at, i, kick) in [(0.22, FEET[side], 75.0), (0.38, FEET[side], 50.0), (0.7, HANDS[1 - side], 60.0)] {
            if before < at && self.down >= at {
                self.pts[i].push(vec2((rand() - 0.5) * kick, kick));
            }
        }
    }

    fn step(&mut self, map: &Map) {
        self.act(map);
        if self.tended && self.act.t >= self.act.lasts {
            self.pulse += STEP;
            let breath = (self.pulse * TAU * 0.6).sin().max(0.0);
            for i in [NECK, SHOULDERS[0], SHOULDERS[1]] {
                self.pts[i].prev.y -= GRAVITY * STEP * STEP * breath * 1.1;
            }
        }
        if self.held.1 > 0.0 {
            for (i, x) in SHOULDERS.into_iter().zip([-1.0, 2.5]) {
                self.drive(i, self.held.0 + vec2(x, 0.0), Vec2::ZERO, 22.0, 0.6);
                self.pts[i].prev.y -= GRAVITY * STEP * STEP;
            }
        }
        if self.act.t >= self.act.lasts && self.down < LAST_BREATH && (self.down > 0.0 || self.pts[HIPS].vel().length() < 25.0 && self.act.t > 0.4) {
            self.die();
        }
        if self.roll != 0.0 {
            for i in [HEAD, NECK, HIPS, SHOULDERS[0], SHOULDERS[1]] {
                let pt = &mut self.pts[i];
                let v = pt.p.x - pt.prev.x;
                pt.prev.x = pt.p.x - (v + (self.roll * ROLL_SPEED * STEP - v) * 0.3);
            }
        }
        let g = Vec2::new(0.0, -GRAVITY * STEP * STEP);
        for pt in &mut self.pts {
            let v = (pt.p - pt.prev).clamp_length_max(MAX_MOVE) * 0.999;
            pt.prev = pt.p;
            pt.p += v + g;
            pt.angle += pt.spin * STEP;
        }
        for _ in 0..ITERATIONS {
            for l in &self.links {
                let (pa, pb) = (self.pts[l.a], self.pts[l.b]);
                let d = pb.p - pa.p;
                let len = d.length();
                if len < 1e-4 || (l.min_only && len >= l.len) {
                    continue;
                }
                let corr = d * ((len - l.len) / (len * (pa.w + pb.w)));
                self.pts[l.a].p += corr * pa.w;
                self.pts[l.b].p -= corr * pb.w;
            }
            for b in &self.bends {
                let (a, m, c) = (self.pts[b.a].p, self.pts[b.m].p, self.pts[b.c].p);
                if (m - a).perp_dot(c - m) * self.facing * b.side >= 0.0 {
                    continue;
                }
                let line = (c - a).normalize_or_zero();
                let on_line = a + line * (m - a).dot(line);
                let fix = (on_line - m) * 1.2;
                // Moves the previous position too, so the fix adds no speed.
                self.pts[b.m].p += fix;
                self.pts[b.m].prev += fix;
            }
        }
        // A gun that lands on its butt would balance forever, so it tips over.
        let gun = self.pts[MUZZLE].p - self.pts[BUTT].p;
        if gun.y > 0.0 && gun.x.abs() < gun.y * 0.3 {
            self.pts[MUZZLE].p.x += if gun.x < 0.0 { -0.05 } else { 0.05 };
        }
        let mut moved = 0.0f32;
        for pt in &mut self.pts {
            collide(map, pt);
            moved = moved.max(pt.p.distance(pt.prev));
        }
        self.still = if moved < 0.05 { self.still + STEP } else { 0.0 };
        self.asleep = self.still > 0.4 && self.roll == 0.0 && self.down >= LAST_BREATH && self.held.1 <= 0.0 && !self.tended;
    }
}

impl Act {
    fn goal(&self, u: f32) -> Goal {
        let way = self.way;
        let kneel = |w: f32| [(vec2(5.0, 3.2), vec2(-6.0, 2.8), w), (vec2(2.0, 3.2), vec2(-9.0, 2.8), w)];
        // One foot goes out to catch the body, the other one stays where it stands.
        let catch = |x: f32, until: f32| {
            let q = (u / until).min(1.0);
            [(Vec2::ZERO, Vec2::ZERO, 0.0), (vec2(x * 0.5 + 3.0, 12.0), vec2(x, 2.6 + 4.0 * (q * PI).sin()), 1.0 - smooth((u - until) / 0.12))]
        };
        match self.fall {
            Fall::Knees => Goal {
                hold: track(u, &[(0.0, 1.0), (0.28, 0.52), (0.6, 0.5), (1.0, 0.25)]),
                speed: self.speed * (1.0 - 2.0 * u).max(0.0) + way * 45.0 * smooth((u - 0.5) / 0.3),
                lean: track(u, &[(0.0, 0.0), (0.28, -0.5), (0.52, -0.25), (1.0, -way * 1.35)]),
                head: track(u, &[(0.0, 0.0), (0.25, -0.35), (0.5, 0.3), (1.0, 0.0)]),
                hands: [None, Some(vec2(9.0, -16.0))],
                legs: kneel(smooth(u / 0.2)),
            },
            Fall::Fold => Goal {
                hold: track(u, &[(0.0, 1.0), (0.35, 0.92), (0.65, 0.55), (1.0, 0.25)]),
                speed: self.speed * (1.0 - u) + way * 80.0 * (1.0 - smooth(u / 0.6)),
                lean: track(u, &[(0.0, 0.0), (0.16, -way * 0.32), (0.55, -0.85), (1.0, self.tip)]),
                head: track(u, &[(0.0, 0.0), (0.14, -way * 0.3), (0.5, -0.45), (1.0, 0.0)]),
                hands: [None, if u < 0.4 { Some(vec2(11.0, -5.0)) } else { None }],
                legs: if u < 0.45 { catch(way * 9.0, 0.32) } else { kneel(smooth((u - 0.45) / 0.15)) },
            },
            Fall::Face => Goal {
                hold: track(u, &[(0.0, 1.0), (0.4, 0.86), (0.8, 0.45), (1.0, 0.25)]),
                speed: self.speed + way * 95.0 * (1.0 - 0.6 * u),
                lean: track(u, &[(0.0, 0.0), (0.18, 0.2), (0.8, -1.3), (1.0, -1.5)]),
                head: track(u, &[(0.0, 0.0), (0.18, 0.35), (0.8, 0.4), (1.0, 0.0)]),
                hands: [Some(vec2(14.0, -11.0)), Some(vec2(16.5, -8.0))],
                legs: catch(9.0, 0.4),
            },
            Fall::Stumble => {
                let way = if self.speed < 0.0 { -1.0 } else { 1.0 };
                // Two short steps that come too late under the body.
                let step = |o: f32| {
                    let q = u * 9.0 + o;
                    let x = way * (-7.0 + 9.0 * q.sin());
                    (vec2(x * 0.5 + 3.0, 10.0), vec2(x, 2.6 + 5.0 * q.cos().max(0.0)), 1.0 - smooth((u - 0.45) / 0.2))
                };
                Goal {
                    hold: track(u, &[(0.0, 1.0), (0.3, 0.84), (0.6, 0.6), (1.0, 0.2)]),
                    speed: self.speed * (1.0 - 0.35 * u),
                    lean: -way * track(u, &[(0.0, 0.2), (0.5, 0.85), (1.0, 1.5)]),
                    head: way * 0.35 * smooth(u / 0.4),
                    hands: [if u < 0.4 { None } else { Some(vec2(way * 13.0, -11.0)) }, Some(vec2(way * 16.0, -7.0))],
                    legs: [step(0.0), step(PI)],
                }
            }
            Fall::Sit => Goal {
                hold: track(u, &[(0.0, 1.0), (0.18, 0.92), (0.5, 0.24), (1.0, 0.2)]),
                speed: self.speed * (1.0 - 2.0 * u).max(0.0) + way * 62.0 * (1.0 - smooth(u / 0.55)),
                lean: track(u, &[(0.0, 0.0), (0.18, -way * 0.22), (0.5, -0.4), (0.7, -0.2), (1.0, self.tip)]),
                head: track(u, &[(0.0, 0.0), (0.16, -way * 0.25), (0.5, -0.5), (0.75, -0.2), (1.0, 0.0)]),
                hands: [None, Some(vec2(-7.0, -14.0))],
                legs: [(vec2(8.5, 8.0), vec2(14.0, 2.8), smooth((u - 0.15) / 0.25)), (vec2(6.5, 6.5), vec2(11.0, 2.8), smooth((u - 0.2) / 0.25))],
            },
            Fall::Slump => Goal {
                hold: track(u, &[(0.0, 1.0), (0.22, 0.94), (0.72, 0.27), (1.0, 0.24)]),
                speed: -70.0 * (1.0 - smooth(u / 0.35)),
                lean: track(u, &[(0.0, 0.0), (0.2, 0.2), (0.75, 0.1), (1.0, 0.18)]),
                head: track(u, &[(0.0, 0.0), (0.2, 0.3), (0.7, -0.35), (1.0, -0.6)]),
                hands: [None, Some(vec2(2.0, -17.0))],
                legs: [(vec2(9.0, 7.0 - 3.5 * u), vec2(16.0, 2.8), smooth((u - 0.2) / 0.3)), (vec2(7.0, 8.0 - 3.0 * u), vec2(12.0, 2.8), smooth((u - 0.2) / 0.3))],
            },
            Fall::Drape => Goal {
                hold: track(u, &[(0.0, 1.0), (0.4, 0.94), (1.0, 0.7)]),
                speed: 75.0 * (1.0 - 0.6 * u),
                lean: track(u, &[(0.0, 0.0), (0.18, 0.14), (0.7, -1.2), (1.0, -1.55)]),
                head: track(u, &[(0.0, 0.0), (0.18, 0.25), (0.7, -0.2), (1.0, -0.5)]),
                hands: [Some(vec2(9.0, -13.0)), Some(vec2(12.0, -10.0))],
                legs: [(Vec2::ZERO, Vec2::ZERO, 0.0); 2],
            },
            _ => Goal {
                hold: track(u, &[(0.0, 1.0), (0.45, 0.58), (0.72, 0.5), (1.0, 0.22)]),
                speed: self.speed * (1.0 - 2.0 * u).max(0.0),
                lean: track(u, &[(0.0, -0.1), (0.45, -0.5), (0.7, -0.45), (1.0, self.tip)]),
                head: track(u, &[(0.0, -0.2), (0.4, -0.5), (0.6, -0.2), (1.0, -0.4)]),
                hands: [None, Some(vec2(7.0, -18.0))],
                legs: kneel(smooth((u - 0.1) / 0.3)),
            },
        }
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The value at `u` on a line through `(time, value)` keys, eased in and out of each.
fn track(u: f32, keys: &[(f32, f32)]) -> f32 {
    let i = keys.iter().rposition(|k| k.0 <= u).unwrap_or(0).min(keys.len() - 2);
    let (a, b) = (keys[i], keys[i + 1]);
    a.1 + (b.1 - a.1) * smooth((u - a.0) / (b.0 - a.0))
}

fn collide(map: &Map, pt: &mut Pt) {
    let mv = pt.p - pt.prev;
    if mv.length_squared() > pt.r * pt.r * 0.5
        && let Some(hit) = map.raycast(pt.prev, pt.p)
    {
        pt.p = hit.point + hit.normal * 0.5;
    }
    let ground = map.ground_height(pt.p.x);
    if pt.p.y < ground {
        pt.p.y = ground + 0.5;
    }
    let deck = map.deck_under(pt.p.x, pt.prev.y).filter(|y| pt.p.y < y + pt.r).map(|y| (Vec2::Y * (y + pt.r - pt.p.y), Vec2::Y));
    let Some((push, n)) = map.push_out_circle(pt.p, pt.r).or(deck) else { return };
    let v = pt.p - pt.prev;
    pt.p += push;
    let vn = v.dot(n);
    let vt = v - n * vn;
    // Friction by how hard the point is pressed on: a body at rest sticks, one at speed slides to a stop.
    let press = (-mv.dot(n)).max(0.0);
    let vt = vt * (1.0 - DRAG) - vt.clamp_length_max(press * pt.grip);
    // Resting weight is under 0.2 a step. It must not bounce.
    let v = vt + n * if vn < -0.2 { -vn * pt.bounce } else { vn.max(0.0) };
    pt.prev = pt.p - v;
    pt.spin *= 0.8;
}

fn bleed(rd: &mut Ragdoll, dt: f32, commands: &mut Commands, budget: &mut usize) {
    for b in &mut rd.bleeders {
        if b.left <= 0.0 {
            continue;
        }
        b.left -= dt;
        let pulse = if b.pulse { (rd.age * 10.0).sin().max(0.0).powi(2) * 2.2 } else { 1.0 };
        b.carry += b.rate * dt * pulse * (b.left / 1.2).min(1.0);
        let pt = rd.pts[b.at];
        let dir = b.from.map_or(Vec2::ZERO, |from| (pt.p - rd.pts[from].p).normalize_or_zero());
        while b.carry >= 1.0 {
            b.carry -= 1.0;
            let jitter = vec2(rand() - 0.5, rand() - 0.5);
            let vel = pt.vel() * 0.8 + dir.rotate(Vec2::from_angle((rand() - 0.5) * 0.5)) * b.speed * (0.5 + rand() * 0.7) * pulse.sqrt() + jitter * 40.0;
            spawn_drip(commands, budget, pt.p + jitter * 2.0, vel, 1.3 + rand() * 1.5);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_pool(
    rd: &mut Ragdoll,
    dt: f32,
    root: Entity,
    place: &Transform,
    map: &Map,
    gore: &GoreArt,
    commands: &mut Commands,
    tfs: &mut Query<&mut Transform, (Without<Ragdoll>, Without<MainCamera>)>,
) {
    if rd.pool.is_none() && rd.age > 0.5 {
        let pt = rd.pts[rd.pool_at];
        if pt.vel().length() < 40.0
            && let Some(hit) = map.floor_ray(pt.p + Vec2::Y * 2.0, pt.p - Vec2::Y * (pt.r + 14.0))
            && hit.normal.y > 0.5
        {
            let entity = commands
                .spawn((
                    Mesh2d(gore.pool.clone()),
                    MeshMaterial2d(gore.pool_material.clone()),
                    Transform::from_xyz(hit.point.x, hit.point.y, 0.0).with_scale(Vec3::ZERO),
                    ChildOf(root),
                ))
                .id();
            // It ends where the ground bends away from it.
            let along = -hit.normal.perp();
            let lies = |d: f32| {
                let p = hit.point + along * d;
                (map.ground_height(p.x) - p.y).abs() < 3.0 || map.floor_ray(p + Vec2::Y * 3.0, p - Vec2::Y * 3.0).is_some()
            };
            let most = (1..10).map(|k| k as f32 * 6.0).take_while(|&d| lies(d) && lies(-d)).last().unwrap_or(0.0);
            rd.pool = Some(Pool { entity, age: 0.0, at: hit.point, normal: hit.normal, most });
        }
    }
    let Some(pool) = &mut rd.pool else { return };
    pool.age += dt;
    let w = (rd.pool_max * 1.3).min(pool.most * 2.0) * (1.0 - (-pool.age / 2.8).exp());
    let h = 1.5 + w * 0.11;
    if let Ok(mut tf) = tfs.get_mut(pool.entity) {
        let at = pool.at - pool.normal * h * 0.15;
        // It stays on the ground when the body sinks.
        tf.translation = (at.extend(z::SPLATS + 0.5) - place.translation) / place.scale;
        tf.rotation = Quat::from_rotation_z(pool.normal.to_angle() - FRAC_PI_2);
        tf.scale = vec3(w * 0.5, h * 0.5 / place.scale.y, 1.0);
    }
}

fn spawn_drip(commands: &mut Commands, budget: &mut usize, pos: Vec2, vel: Vec2, size: f32) {
    if *budget == 0 {
        return;
    }
    *budget -= 1;
    let k = 0.8 + rand() * 0.3;
    commands.spawn((
        Drip { vel, size, stain: None },
        Sprite::from_color(Color::srgb(0.42 * k, 0.022 * k, 0.028 * k), Vec2::splat(size)),
        Transform::from_translation(pos.extend(z::PARTICLES + 0.2)),
    ));
}

fn update_drips(mut commands: Commands, time: Res<Time>, sim: Res<Sim>, mut drips: Query<(Entity, &mut Drip, &mut Transform, &mut Sprite)>) {
    let dt = time.delta_secs().min(0.05);
    let map = &sim.0.map;
    for (entity, mut d, mut tf, mut sprite) in &mut drips {
        if let Some(age) = d.stain.as_mut() {
            *age += dt;
            if *age > STAIN_LIFE {
                commands.entity(entity).despawn();
            } else if *age > STAIN_LIFE - 2.0 {
                sprite.color.set_alpha((STAIN_LIFE - *age) / 2.0 * 0.85);
            }
            continue;
        }
        d.vel.y -= GRAVITY * dt;
        let pos = tf.translation.truncate();
        let next = pos + d.vel * dt;
        let ground = map.ground_height(next.x);
        let hit = map
            .floor_ray(pos, next)
            .map(|h| (h.point, h.normal))
            .or_else(|| (next.y < ground).then(|| (vec2(next.x, ground), Vec2::Y)));
        let speed = d.vel.length();
        if let Some((point, normal)) = hit {
            d.stain = Some(0.0);
            tf.translation = (point - normal * d.size * 0.15).extend(z::SPLATS + 0.6);
            tf.rotation = Quat::from_rotation_z(normal.to_angle() - FRAC_PI_2);
            sprite.custom_size = Some(vec2(d.size * (1.6 + speed * 0.003), d.size * 0.55));
            sprite.color = Color::srgba(0.30, 0.012, 0.018, 0.85);
            continue;
        }
        tf.translation = next.extend(tf.translation.z);
        tf.rotation = Quat::from_rotation_z(d.vel.to_angle());
        sprite.custom_size = Some(vec2(d.size + speed * 0.012, d.size * 0.85));
    }
}

// ---- Gore meshes, vertex coloured like the soldier rig.

#[derive(Default)]
struct Shape {
    pos: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Shape {
    fn fill(&mut self, pts: &[Vec2], shade: impl Fn(Vec2) -> LinearRgba) {
        let c = pts.iter().copied().sum::<Vec2>() / pts.len() as f32;
        let base = self.pos.len() as u32;
        for p in std::iter::once(c).chain(pts.iter().copied()) {
            self.pos.push([p.x, p.y, 0.0]);
            self.col.push(shade(p).to_f32_array());
        }
        let n = pts.len() as u32;
        for i in 0..n {
            self.idx.extend([base, base + 1 + i, base + 1 + (i + 1) % n]);
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

fn rgb(r: f32, g: f32, b: f32) -> LinearRgba {
    Color::srgb(r, g, b).into()
}

fn arc(c: Vec2, r: f32, a0: f32, a1: f32, n: usize) -> Vec<Vec2> {
    (0..=n).map(|i| c + Vec2::from_angle(a0 + (a1 - a0) * i as f32 / n as f32) * r).collect()
}

fn ragged(rng: &mut fastrand::Rng, c: Vec2, r: f32, n: usize, rough: f32) -> Vec<Vec2> {
    (0..n).map(|i| c + Vec2::from_angle(i as f32 / n as f32 * TAU) * r * (1.0 - rough * rng.f32())).collect()
}

/// Dark rim, lighter wet middle.
fn wet(inner: LinearRgba, outer: LinearRgba, c: Vec2, r: f32) -> impl Fn(Vec2) -> LinearRgba {
    move |p| inner.mix(&outer, ((p - c).length() / r).min(1.0))
}

fn make_art(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<ColorMaterial>>) {
    let mut rng = fastrand::Rng::with_seed(0x60e);
    let ink = rgb(0.08, 0.07, 0.06);
    let flesh = rgb(0.56, 0.1, 0.09);
    let blood = rgb(0.24, 0.01, 0.015);
    let bone = rgb(0.84, 0.79, 0.68);
    let skin = rgb(0.64, 0.47, 0.37);
    let mut add = |s: Shape| meshes.add(s.mesh());

    let mut stump = Shape::default();
    stump.fill(&[vec2(-2.3, -1.8), vec2(2.5, -1.8), vec2(2.5, 2.4), vec2(-2.3, 2.4)], |_| ink);
    stump.fill(&[vec2(-1.8, -1.5), vec2(2.0, -1.5), vec2(2.0, 2.4), vec2(-1.8, 2.4)], |p| skin.mix(&rgb(0.4, 0.28, 0.22), (-p.y / 2.0).clamp(0.0, 1.0)));
    let top = vec2(0.1, 2.8);
    stump.fill(&ragged(&mut rng, top, 3.0, 11, 0.45), wet(flesh, blood, top, 3.0));
    stump.fill(&arc(vec2(-0.3, 3.2), 0.8, 0.0, TAU, 8), |_| bone);
    stump.fill(&[vec2(1.0, 4.0), vec2(1.8, 4.2), vec2(1.6, 6.4), vec2(1.1, 6.6)], |_| blood);

    let mut wound = Shape::default();
    wound.fill(&ragged(&mut rng, Vec2::ZERO, 3.0, 10, 0.4), wet(flesh, blood, Vec2::ZERO, 3.0));
    wound.fill(&arc(Vec2::ZERO, 0.9, 0.0, TAU, 8), |_| bone);

    let chunks = std::array::from_fn(|i| {
        let mut s = Shape::default();
        match i {
            0 => s.fill(&ragged(&mut rng, Vec2::ZERO, 1.0, 7, 0.45), wet(flesh, blood, Vec2::ZERO, 1.0)),
            1 => {
                s.fill(&ragged(&mut rng, Vec2::ZERO, 1.1, 8, 0.4), wet(flesh, blood, Vec2::ZERO, 1.1));
                s.fill(&ragged(&mut rng, vec2(0.3, 0.2), 0.45, 5, 0.3), |_| bone);
            }
            2 => {
                s.fill(&ragged(&mut rng, Vec2::ZERO, 1.0, 8, 0.35), wet(flesh, blood, Vec2::ZERO, 1.0));
                s.fill(&arc(vec2(0.0, 0.1), 0.95, 0.2, PI - 0.2, 6), |_| skin);
            }
            _ => s.fill(&ragged(&mut rng, Vec2::ZERO, 1.0, 6, 0.5), |_| blood),
        }
        add(s)
    });

    let helmet_colors = [(rgb(0.34, 0.26, 0.18), Some(rgb(0.42, 0.08, 0.07))), (rgb(0.26, 0.30, 0.34), None)];
    let helmets = helmet_colors.map(|(color, band)| {
        let lit = move |p: Vec2| {
            let k = 0.72 + 0.45 * (p.y / 14.0).clamp(0.0, 1.0);
            LinearRgba::new(color.red * k, color.green * k, color.blue * k, 1.0)
        };
        let (c, r) = (vec2(0.3, 7.9), 6.0);
        let mut s = Shape::default();
        s.fill(&arc(c, r + 0.5, -0.2, PI + 0.2, 16), |_| ink);
        s.fill(&arc(c, r, -0.17, PI + 0.17, 16), lit);
        s.fill(&[vec2(4.9, 7.0), vec2(7.4, 6.6), vec2(7.3, 6.0), vec2(4.7, 6.3)], lit);
        s.fill(&[vec2(-5.4, 6.9), vec2(6.0, 6.9), vec2(5.6, 7.7), vec2(-5.0, 7.7)], |_| rgb(0.1, 0.09, 0.08));
        if let Some(band) = band {
            let x = |y: f32| (r * r - (y - c.y) * (y - c.y)).sqrt() - 0.1;
            let (y0, y1) = (9.0, 10.4);
            s.fill(&[vec2(c.x - x(y0), y0), vec2(c.x + x(y0), y0), vec2(c.x + x(y1), y1), vec2(c.x - x(y1), y1)], |_| band);
        }
        add(s)
    });

    let mut bare_head = Shape::default();
    bare_head.fill(&[vec2(-2.3, -1.9), vec2(2.5, -1.9), vec2(2.5, 3.2), vec2(-2.3, 3.2)], |_| ink);
    bare_head.fill(&[vec2(-1.8, -1.5), vec2(2.0, -1.5), vec2(2.0, 3.2), vec2(-1.8, 3.2)], |_| rgb(0.45, 0.33, 0.26));
    let mut face = arc(vec2(0.6, 5.6), 5.3, -0.17, 4.0, 14);
    face.extend([vec2(1.6, 0.0), vec2(4.3, 0.4), vec2(6.1, 2.4)]);
    bare_head.fill(&face, |_| ink);
    let mut face = arc(vec2(0.6, 5.6), 4.8, -0.17, 4.0, 14);
    face.extend([vec2(1.6, 0.5), vec2(4.0, 0.9), vec2(5.6, 2.6)]);
    bare_head.fill(&face, move |p| skin.mix(&rgb(0.5, 0.36, 0.28), (1.0 - p.y / 9.0).clamp(0.0, 1.0)));
    // Short dark hair over the crown and the back of the head.
    bare_head.fill(&arc(vec2(0.2, 6.4), 5.0, 0.35, PI + 0.55, 14), |_| rgb(0.11, 0.08, 0.06));
    bare_head.fill(&arc(vec2(4.4, 5.6), 0.55, 0.0, TAU, 8), |_| ink);

    let mut pool = Shape::default();
    let edge = LinearRgba::new(0.16, 0.004, 0.008, 0.9);
    let middle = LinearRgba::new(0.3, 0.012, 0.02, 0.97);
    pool.fill(&arc(Vec2::ZERO, 1.0, 0.0, TAU, 28)[..28], wet(middle, edge, Vec2::ZERO, 1.0));

    let fade = (0..FADE_LEVELS)
        .map(|k| {
            let alpha = 1.0 - (k + 1) as f32 / (FADE_LEVELS + 1) as f32;
            materials.add(ColorMaterial { color: Color::WHITE.with_alpha(alpha), alpha_mode: AlphaMode2d::Blend, ..default() })
        })
        .collect();
    let gore = GoreArt {
        stump: add(stump),
        wound: add(wound),
        chunks,
        helmets,
        bare_head: add(bare_head),
        pool: add(pool),
        pool_material: materials.add(ColorMaterial { alpha_mode: AlphaMode2d::Blend, ..default() }),
        fade,
    };
    commands.insert_resource(gore);
}
