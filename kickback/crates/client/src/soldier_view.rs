use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path};
use bevy::camera::visibility::RenderLayers;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};
use kickback_sim::climb::{Climb, ClimbKind};
use kickback_sim::engineer::{STROKE, Work};
use kickback_sim::melee;
use kickback_sim::movement::{ROLL_SECONDS, SETTLE_SECONDS, SLIDE_SECONDS};
use kickback_sim::rules::REVIVE_REACH;
use kickback_sim::squads::Signal;
use kickback_sim::{Cause, DT, Event, Look, PlayerId, Soldier, WeaponKind, WeaponState};

use crate::anim::Pose;
use crate::camera::{CursorWorld, MainCamera};
use crate::clips;
use crate::dig;
use crate::guns::{self, Eject, Fallen, Gun, GunArt, Load, Moment};
use crate::moves::{self, care, feet, flow, gesture, ground, react, toll};
use crate::ragdoll::{DRAG_HOLD, Ragdoll};
use crate::wardrobe::{HAT_REST, SCARF_KNOT, SCARF_LENGTH, Wardrobe, hat_crown};
use crate::{LocalPlayer, PrevPositions, Sim, SimEvent, lerp_pos, lighting::SceneLights, sight::Seen, z};

/// How long the throw takes from the drawn-back hand to the hand back on the gun.
const THROW_SECONDS: f32 = 0.5;
/// The arrow over a mate, above his hat and above the layer that darkens the night.
const TAG_HEIGHT: f32 = 57.0;
const TAG_Z: f32 = z::LIGHTS - z::SOLDIERS + 1.0;
const LAND_SECONDS: f32 = 0.45;
/// Seconds a whole turn takes when a cut-short roll finishes on its own.
const SPIN_FINISH: f32 = 0.22;

pub struct SoldierViewPlugin;

impl Plugin for SoldierViewPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "soldier.wesl");
        app.add_plugins(Material2dPlugin::<SoldierMaterial>::default())
            .init_resource::<GunArt>()
            .init_resource::<Wardrobe>()
            .add_message::<Eject>()
            .add_systems(Startup, make_art)
            .add_systems(Update, (pose_figures.after(soak), names))
            .add_systems(Update, ((sync_rigs, animate.in_set(moves::Dressed), dirty.in_set(moves::Dressed)).chain(), draw_drops, soak, thrown, guns::fall));
    }
}

/// Vertex colours with a rim of sun and sky light on the edges that face them.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct SoldierMaterial {
    /// rgb multiplies the colours, alpha scales the rim.
    #[uniform(0)]
    tint: LinearRgba,
    /// x: how wet the soldiers are, from the rain. y: world height of the mud on the uniform, z: of the wet cloth,
    /// w: how wet that cloth still is.
    #[uniform(0)]
    wet: Vec4,
    /// The colour of the sun or moon with how dark the night is, of the sky, then two per nearest light: (x, y, radius, 0)
    /// and its colour.
    #[uniform(0)]
    lights: [Vec4; 6],
    /// The snow on him, 0..1, how much of him is gone, and where his feet are, so that mud stays put on moving cloth.
    /// Then the colour of his side along his outline, with its strength.
    #[uniform(0)]
    more: [Vec4; 2],
}

/// The outline of the attackers and of the defenders, close to their kit and to their colours on the map.
const SIDES: [Vec4; 2] = [Vec4::new(1.0, 0.3, 0.1, 0.55), Vec4::new(0.2, 0.52, 1.0, 0.62)];
/// Mud and wet cloth of a clean and dry man end down here.
const NONE: f32 = -1e6;

/// How strong the rim is in the studio. Only studio materials have this alpha.
const STUDIO_RIM: f32 = 1.3;

impl SoldierMaterial {
    /// A warm lamp from the front and a cool wall behind, whatever the time of day outside.
    pub fn studio() -> SoldierMaterial {
        let mut lights = [Vec4::ZERO; 6];
        (lights[0], lights[1]) = (Vec4::new(2.0, 1.85, 1.6, 0.0), Vec4::new(0.55, 0.65, 0.85, 0.0));
        SoldierMaterial { tint: LinearRgba::new(1.5, 1.5, 1.5, STUDIO_RIM), wet: Vec4::new(0.0, NONE, NONE, 0.0), lights, more: [Vec4::ZERO; 2] }
    }

    /// How high mud and water reach over `feet` on a man who stands there.
    pub fn grime(&self, feet: f32) -> Vec2 {
        vec2(self.wet.y - feet, self.wet.z - feet).max(Vec2::ZERO)
    }

    /// The same clothes on a man who fell: no gun flash on them and no hot barrel.
    pub fn on_the_dead(&self) -> SoldierMaterial {
        let mut m = self.clone();
        m.lights[2..].fill(Vec4::ZERO);
        m.lights[1].w = 0.0;
        m
    }

    /// Mud and water up to these heights of the world.
    pub fn lies_in(&mut self, mud: f32, water: f32) {
        (self.wet.y, self.wet.z) = (mud, water);
    }

    /// 0 all there, 1 gone.
    pub fn fade(&mut self, gone: f32) {
        self.more[0].y = gone;
    }
}

impl Material2d for SoldierMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(AssetPath::from_path_buf(embedded_path!("soldier.wesl")).with_source("embedded"))
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Opaque
    }
}

/// Root entity of one drawn soldier. It also carries `SoldierPose`.
#[derive(Component)]
pub struct SoldierRig {
    pub id: PlayerId,
    role: usize,
    look: Look,
    /// Dressed for the farm.
    farm: bool,
    tagged: bool,
    weapon: Gun,
    parts: [Entity; PARTS],
    tag: Option<Entity>,
    last_pos: Option<Vec2>,
    phase: f32,
    run: f32,
    crouch: f32,
    prone: f32,
    air: f32,
    reload: f32,
    /// Where the hands were last in a reload, and the last step that dropped or drew something.
    loading: Option<Moment>,
    /// The gun is drawn broken open.
    open: bool,
    /// The pump or the bolt has not yet thrown out the last case.
    fired: bool,
    /// How far shots have pushed the gun back and thrown its muzzle up, each with its speed.
    push: Vec2,
    rise: Vec2,
    /// How far the gun trails behind the aim, with its speed.
    drag: Vec2,
    /// The aim as last drawn, from the soldier's front.
    old_aim: f32,
    /// 1 with the muzzle let down while nothing happens.
    low: f32,
    /// 0 a cold barrel, 1 a red one.
    heat: f32,
    /// 0..1, aiming down the sights: the gun up at the cheek, the head down on the stock.
    ads: f32,
    squash: f32,
    /// What the squash springs toward: set by a jump or a landing, then it fades.
    squash_goal: f32,
    tuck: f32,
    /// Shown progress of a roll, 0..1. It finishes the turn when the sim cuts a spin short.
    spin: f32,
    /// Turn direction and drawn facing, fixed when a spin starts, so steering in the air cannot reverse it.
    spin_dir: f32,
    spin_face: f32,
    /// Seconds left of the sim's spin last frame. More than before means a new spin.
    spin_left: f32,
    /// Ground slope under the feet, eased so takeoff and landing on a hill do not snap the feet.
    slope: f32,
    windup: f32,
    throw: f32,
    /// 0..1 through the landing clip, 1 when done.
    land: f32,
    /// How hard the last landing was, 0..1.
    land_hard: f32,
    last_aim: f32,
    /// Which mesh the off hand shows: a grenade kind, or 3 + a reload item.
    in_hand: usize,
    /// 1 while kneeling to revive a teammate, eased.
    kneel: f32,
    /// 1 while pulling a fallen teammate along, eased, and where the body is from the feet.
    haul: f32,
    haul_at: Vec2,
    /// How far the revive is, 0..1, and where the patient lies from the feet.
    tended: (f32, Vec2),
    /// The hand signal that shows, its age and how far the arm is in it.
    signal: Signal,
    signal_age: f32,
    signal_w: f32,
    /// 1 while the head is turned to the player who leads the squad, eased.
    heed: f32,
    /// 1 right after a weapon change, down to 0.
    switch: f32,
    /// Seconds standing still.
    still: f32,
    /// Seconds since the last hit.
    hit_age: f32,
    /// Eased speed. How far the real speed is ahead of it pushes the body into starts and stops.
    slow_vx: f32,
    /// Where that push has swung the body, 1 forward to -1 back, on a spring.
    sway: f32,
    sway_speed: f32,
    /// Lean, head, hips and both feet as last drawn, and the same mirrored at the last turn, with seconds since.
    stance: [f32; 5],
    turned_from: [f32; 5],
    turn_age: f32,
    face: f32,
    /// The climb shown and how far through it. It stays here while the body blends out of it.
    climbing: Option<Climb>,
    climb_p: f32,
    /// How much of the body each move has, 0..1, eased.
    climb: f32,
    ladder: f32,
    slide: f32,
    swing: f32,
    dig: f32,
    reel: f32,
    settle: f32,
    carry: f32,
    /// How far through the clip of the slide, the swing and the knock off balance.
    slide_p: f32,
    swing_p: f32,
    reel_p: f32,
    /// Length of the knock off balance shown now, and 1 when it pushes backward, -1 when it comes from behind.
    reel_time: f32,
    reel_way: f32,
    knife: bool,
    /// Seconds since the last stroke with the tools, and whether it was one of the spade.
    stroke_age: f32,
    spade: bool,
    /// Lying down rather than getting up, for the clip of the change.
    going_down: bool,
    /// Seconds the swing still sticks in what it hit, and how far that put the shown swing behind.
    jolt: f32,
    lag: f32,
    /// The gun to draw once the shown one is put away.
    next: Gun,
    /// How far the drawn body is under the feet after a step up, down to 0.
    step: f32,
    was_grounded: bool,
    /// Seconds since the last shot, for the bolt and the pump.
    shot_age: f32,
    /// The loose ends of the scarf's two pieces and of the hat.
    cloth: [Swing; 3],
    canteen: Swing,
    /// The low end of the gun on the back.
    sling: Swing,
    /// How far that has swung it, as drawn last.
    sling_angle: f32,
    /// Feet on their spots, 0..1 how much they rule the legs, and what else makes the body alive.
    feet: feet::Feet,
    on_feet: f32,
    /// What the ground around and the weather do to the pose, and what keeps it from jumping.
    ground: ground::Ground,
    toll: toll::Toll,
    flow: flow::Flow,
    glide: flow::Glide,
    /// He was helped up from lying on his face.
    from_belly: bool,
    react: react::React,
    gestures: gesture::Gestures,
    /// Seconds since the team took a base and since the last kill, and how long the fight has been over.
    won_age: f32,
    kill_age: f32,
    quiet: f32,
    /// Seconds since a mate brought this soldier back.
    risen: f32,
    paint: [Handle<SoldierMaterial>; 2],
}

impl SoldierRig {
    /// Its own lit and shaded materials.
    pub fn paint(&self) -> &[Handle<SoldierMaterial>; 2] {
        &self.paint
    }
}

/// Seconds a revived soldier takes to get up, for show. The sim lets it move at once.
const RISE_SECONDS: f32 = 1.5;

/// A point on a short cord, dragged by the air and pulled down, in world space.
#[derive(Clone, Copy, Default)]
struct Swing {
    at: Vec2,
    vel: Vec2,
}

impl Swing {
    /// `rest` is where a stiff cord wants its end, from the anchor. `stiff` is how hard it pulls there.
    fn step(&mut self, anchor: Vec2, rest: Vec2, stiff: f32, wind: Vec2, dt: f32) {
        const DRAG: f32 = 6.0;
        const FALL: Vec2 = vec2(0.0, -620.0);
        let before = self.at;
        self.vel += (FALL + (anchor + rest - self.at) * stiff + (wind - self.vel) * DRAG) * dt;
        self.at += self.vel * dt;
        self.at = anchor + (self.at - anchor).normalize_or(rest.normalize_or(Vec2::NEG_Y)) * rest.length();
        if dt > 0.0 {
            self.vel = (self.at - before) / dt;
        }
    }
}

/// World-space joints of a soldier, updated every frame while alive and frozen at the last
/// alive frame after death, so a ragdoll can start from the exact pose.
/// Index 0 is the near limb (drawn in front), 1 the far one.
#[derive(Component, Clone, Copy, Default, Debug)]
pub struct SoldierPose {
    /// +1 faces right, -1 left.
    pub facing: f32,
    pub head: Vec2,
    pub neck: Vec2,
    pub hips: Vec2,
    pub shoulders: [Vec2; 2],
    pub elbows: [Vec2; 2],
    pub hands: [Vec2; 2],
    pub knees: [Vec2; 2],
    /// Ankles.
    pub feet: [Vec2; 2],
    /// Gun origin (butt at the shoulder) and its world angle.
    pub gun: Vec2,
    pub gun_angle: f32,
}

/// Shared meshes and materials of the rig. Limb meshes hang along -Y from their upper joint,
/// the torso stands on its hip point, the head on its neck point, boots on the ankle,
/// guns point along +X from the shoulder. All face +X.
#[derive(Resource)]
pub struct SoldierArt {
    pub boot: Handle<Mesh>,
    pub hand: Handle<Mesh>,
    pub shadow: Handle<Mesh>,
    /// Grenades by `GrenadeKind as usize`, then `SHELL_ITEM`, `ROUND_ITEM` and `KNIFE_ITEM`.
    pub in_hand: [Handle<Mesh>; 6],
    pub canteen: Handle<Mesh>,
    pub lit: Handle<SoldierMaterial>,
    /// Darker tint for the far limbs.
    pub shade: Handle<SoldierMaterial>,
    pub shadow_material: Handle<ColorMaterial>,
    /// The small arrow over a mate, in the colour of his side.
    mark: Handle<Mesh>,
    mark_colors: [Handle<ColorMaterial>; 2],
}

const SHELL_ITEM: usize = 3;
const ROUND_ITEM: usize = 4;
const KNIFE_ITEM: usize = 5;

// Draw order, back to front.
const BACK_THIGH: usize = 0;
const BACK_SHIN: usize = 1;
const BACK_BOOT: usize = 2;
const BACK_UPPER: usize = 3;
const BACK_FORE: usize = 4;
const TORSO: usize = 5;
const SCARF_END: usize = 6;
const SCARF: usize = 7;
const HAT_TIP: usize = 8;
const HEAD: usize = 9;
const FRONT_THIGH: usize = 10;
const FRONT_SHIN: usize = 11;
const FRONT_BOOT: usize = 12;
const MAG: usize = 13;
const GUN: usize = 14;
const BOLT: usize = 15;
const BACK_HAND: usize = 16;
/// The grenade in the throwing hand.
const NADE: usize = 17;
const FRONT_UPPER: usize = 18;
const FRONT_FORE: usize = 19;
const FRONT_HAND: usize = 20;
const SHADOW: usize = 21;
/// The primary on the back while the sidearm is out, behind the torso.
const SLING: usize = 22;
/// The canteen on the belt, over the torso.
const CANTEEN: usize = 23;
const PARTS: usize = 24;
/// How much smaller than its hitbox the head is drawn: adult proportions instead of a doll.
pub(crate) const HEAD_SCALE: f32 = 0.84;
/// The share of a weapon change that puts the old gun away.
const PUT_AWAY: f32 = 0.36;
/// Where a long gun hangs on the back and a sidearm sits in the holster, from the shoulder: place and angle.
const SLUNG: (Vec2, f32) = (vec2(-6.5, -13.0), 1.72);
const HOLSTER: (Vec2, f32) = (vec2(-3.5, -9.0), -1.75);
const CANTEEN_LENGTH: f32 = 5.0;
/// A run faster than this is a sprint.
const SPRINT_FROM: f32 = 262.0;
/// A turn on the feet takes this long: the body swings over from its old lean and stance.
const TURN_SECONDS: f32 = 0.18;
/// Standing still this long starts the idle moves.
const IDLE_AFTER: f32 = 2.5;

/// Motion capture strides are human; game soldiers move about twice as fast, so steps get longer.
const STRIDE_SCALE: f32 = 1.5;
pub(crate) const THIGH: f32 = 11.2;
pub(crate) const SHIN: f32 = 11.2;
pub(crate) const UPPER_ARM: f32 = 10.5;
pub(crate) const FOREARM: f32 = 10.5;

fn sync_rigs(
    mut commands: Commands,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    art: Res<SoldierArt>,
    (mut wardrobe, mut guns): (ResMut<Wardrobe>, ResMut<GunArt>),
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SoldierMaterial>>,
    rigs: Query<(Entity, &SoldierRig)>,
) {
    let farm = sim.0.scripted();
    if wardrobe.farm != farm {
        wardrobe.farm = farm;
    }
    let soldiers = &sim.0.soldiers;
    let my_team = soldiers.iter().find(|s| s.id == me.0).map(|s| s.team);
    let wants_tag = |s: &Soldier| Some(s.team) == my_team && s.id != me.0;
    let mut have = Vec::new();
    for (entity, rig) in &rigs {
        match soldiers.iter().find(|s| s.id == rig.id) {
            Some(s) if role(&sim.0, s) == rig.role && wants_tag(s) == rig.tagged && s.look == rig.look && farm == rig.farm => have.push(rig.id),
            _ => commands.entity(entity).despawn(),
        }
    }
    for s in soldiers.iter().filter(|s| !have.contains(&s.id)) {
        spawn_rig(&mut commands, &art, (&mut wardrobe, &mut guns, &mut meshes), &mut materials, s, role(&sim.0, s), wants_tag(s));
    }
}

/// The name over this mate.
#[derive(Component)]
struct NameOf(PlayerId);

/// The name of a person always shows, the name of a bot only at the crosshair. All at once they lie over each other.
/// Those of people who stand together go up in steps.
fn names(sim: Res<Sim>, cursor: Res<CursorWorld>, time: Res<Time>, mut tags: Query<(&NameOf, &mut Visibility, &mut Transform)>) {
    let from_cursor = |id| sim.0.soldier(id).map_or(f32::MAX, |s| s.head_center().distance(cursor.0));
    let aimed = tags.iter().map(|t| t.0.0).min_by(|a, b| from_cursor(*a).total_cmp(&from_cursor(*b))).filter(|id| from_cursor(*id) < 70.0);
    let mut all: Vec<_> = tags.iter_mut().collect();
    all.sort_by_key(|t| t.0.0);
    let mut taken: Vec<Rect> = Vec::new();
    for (tag, mut shown, mut at) in all {
        let seen = sim.0.soldier(tag.0).filter(|s| s.alive && (!s.is_bot || aimed == Some(tag.0)));
        shown.set_if_neq(if seen.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        let Some(s) = seen else { continue };
        let half = vec2(3.1 * s.name.chars().count() as f32 + 3.0, 5.5);
        let low = s.pos.y + TAG_HEIGHT + 9.0;
        let mut spot = Rect::from_center_half_size(vec2(s.pos.x, low), half);
        while let Some(o) = taken.iter().find(|o| !o.intersect(spot).is_empty()) {
            spot = Rect::from_center_half_size(vec2(s.pos.x, o.max.y + half.y + 0.5), half);
        }
        taken.push(spot);
        let up = 9.0 + spot.center().y - low;
        at.translation.y += (up - at.translation.y) * (12.0 * time.delta_secs()).min(1.0);
    }
}

/// Mud and water a soldier has been in, as heights up the body from the feet. They stay on the uniform after.
#[derive(Component)]
struct Dirt {
    mud: f32,
    soak: f32,
    /// 1 fresh out of the water, 0 dry.
    wet: f32,
    /// This soldier's own copies of the lit and shaded materials.
    paint: [Handle<SoldierMaterial>; 2],
}

/// Seconds wet cloth takes to dry, and how fast caked mud flakes off, in px per second.
const DRY_SECONDS: f32 = 40.0;
const FLAKE: f32 = 0.15;

/// Marks what a soldier wades through on the uniform: mud up to where it reached, dark wet cloth up to the water line.
/// Lying down in either covers the whole body. Water slowly washes the mud off. A new life starts clean.
#[allow(clippy::too_many_arguments)]
fn dirty(
    time: Res<Time>,
    sim: Res<Sim>,
    biomes: Res<crate::weather::Biomes>,
    mut events: MessageReader<SimEvent>,
    scene: Res<SceneLights>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    mut rigs: Query<(&SoldierRig, &mut Dirt, &mut moves::Frame)>,
    mut materials: ResMut<Assets<SoldierMaterial>>,
) {
    let dt = time.delta_secs();
    let Projection::Orthographic(view) = camera.1 else { return };
    let (middle, reach) = (camera.0.translation.truncate(), view.area.half_size() + 80.0);
    let world = &sim.0;
    // A blast in water comes down on everyone near it.
    let burst: Vec<Vec2> = events
        .read()
        .filter_map(|SimEvent(e)| match *e {
            Event::Explosion { pos, .. } => Some(pos),
            _ => None,
        })
        .collect();
    let fell: Vec<Vec2> = burst
        .iter()
        .copied()
        .filter(|p| kickback_sim::water::water_at(&world.map, &world.water, p.x).is_some_and(|l| p.y < l + 12.0 && l - world.map.ground_height(p.x) > 14.0))
        .collect();
    for (rig, mut dirt, mut frame) in &mut rigs {
        let Some(s) = world.soldier(rig.id) else { continue };
        if !s.alive {
            (dirt.mud, dirt.soak, dirt.wet) = (0.0, 0.0, 0.0);
            continue;
        }
        let whole = kickback_sim::STAND_HEIGHT + 12.0;
        let sink = kickback_sim::movement::in_mud(&world.map, s) * kickback_sim::map::MUD_DEPTH;
        if sink > 0.5 {
            dirt.mud = dirt.mud.max(if s.prone { whole } else { sink * 1.5 });
        }
        // Rain turns the open ground into mud: boots and shins on the run, the whole front on the belly.
        let slop = if s.grounded && !world.map.indoors(s.pos.x) { smooth((biomes.ground(s.pos.x).wet - 0.25) / 0.5) } else { 0.0 };
        let pace = (s.vel.x.abs() / 120.0).min(1.0) * dt * slop;
        let (to, takes) = if s.prone || s.slide_left > 0.0 { (whole * 0.8, 0.5) } else { (11.0, 0.35) };
        if dirt.mud < to {
            dirt.mud += (to - dirt.mud) * takes * pace;
        }
        // A shell throws the earth over everyone near it.
        for near in burst.iter().map(|p| 1.0 - p.distance(s.pos) / 130.0).filter(|k| *k > 0.0) {
            dirt.mud = (dirt.mud + 20.0 * near).min(whole);
        }
        let depth = kickback_sim::water::water_at(&world.map, &world.water, s.pos.x).map_or(0.0, |level| level - s.pos.y);
        if fell.iter().any(|p| p.distance(s.pos) < 230.0) {
            (dirt.soak, dirt.wet) = (whole, 1.0);
        }
        if depth > 1.0 {
            dirt.soak = dirt.soak.max(if s.prone { whole } else { depth });
            dirt.wet = 1.0;
            if depth > dirt.mud {
                dirt.mud = (dirt.mud - dt * 6.0).max(0.0);
            }
        }
        dirt.wet = (dirt.wet - dt / DRY_SECONDS).max(0.0);
        if dirt.wet == 0.0 {
            dirt.soak = 0.0;
        }
        dirt.mud = (dirt.mud - dt * FLAKE).max(0.0);
        frame.wet = dirt.wet * (dirt.soak / whole).min(1.0);
        let frost = (rig.toll.frost() * 24.0).floor() / 24.0;
        // In steps, so a slowly cooling barrel does not send the material again on every frame.
        let glow = (rig.heat * 24.0).floor() / 24.0;
        if (s.head_center() - middle).abs().cmpgt(reach).any() {
            continue;
        }
        let near = scene.brightest::<2>(s.head_center());
        for handle in &dirt.paint {
            let Some(now) = materials.get(handle) else { continue };
            let (mut wet, mut lights, mut more) = (now.wet, now.lights, now.more);
            wet.y = if dirt.mud > 0.0 { s.pos.y + dirt.mud } else { NONE };
            wet.z = if dirt.soak > 0.0 { s.pos.y + dirt.soak } else { NONE };
            more[0].x = frost;
            if frame.shown && (dirt.mud > 0.5 || dirt.soak > 0.5 || frost > 0.0) {
                (more[0].z, more[0].w) = (frame.origin.x, frame.origin.y);
            }
            wet.w = dirt.wet;
            lights[1].w = glow;
            for (slot, light) in lights[2..].chunks_mut(2).zip(near) {
                let (pos, radius, color) = light.unwrap_or_default();
                slot[0] = pos.extend(radius).extend(0.0);
                slot[1] = color.extend(0.0);
            }
            // A written material goes to the GPU again, so skip the ones that look the same.
            let same = |a: Vec4, b: Vec4, by: f32| (a - b).abs().max_element() <= by;
            let lamps_same = (2..6).all(|k| same(now.lights[k], lights[k], if k % 2 == 0 { 3.0 } else { 0.06 }));
            let changed = !lamps_same || (now.wet, now.lights[1].w, now.more) != (wet, glow, more);
            if changed
                && let Some(mut m) = materials.get_mut(handle)
            {
                (m.wet, m.lights, m.more) = (wet, lights, more);
            }
        }
    }
}

/// 0 for the attackers (red team), 1 for the defenders (blue team). The teams swap sides at half time.
/// Rain darkens the cloth and leaves a cool sheen on the edges.
fn soak(wet: Res<crate::terrain::Wet>, daylight: Res<crate::weather::Daylight>, mut materials: ResMut<Assets<SoldierMaterial>>) {
    let w = wet.0;
    if !wet.is_changed() && !daylight.is_changed() {
        return;
    }
    // The studio keeps its own light.
    for (_, m) in materials.iter_mut().filter(|m| m.1.tint.alpha != STUDIO_RIM) {
        m.wet.x = w;
        // Dusk gives him back what the shade of the low sun takes, as the night does.
        m.lights[0] = daylight.sun().extend(daylight.night.max(0.2 * daylight.dusk()));
        m.lights[1] = daylight.sky().extend(m.lights[1].w);
    }
}

pub fn role(world: &kickback_sim::World, s: &Soldier) -> usize {
    (s.team != world.attackers) as usize
}

/// A hand grenade in flight, drawn with the same art as the one in the hand.
#[derive(Component)]
struct Thrown(u32);

/// Shows each thrown grenade where the sim has it, tumbling end over end as it flies. Heavy, so it turns slowly.
fn thrown(
    mut commands: Commands,
    sim: Res<Sim>,
    art: Res<SoldierArt>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    mut shown: Query<(Entity, &Thrown, &mut Transform)>,
) {
    let alpha = fixed.overstep_fraction();
    let dt = time.delta_secs();
    let mut have = Vec::new();
    for (e, t, mut tf) in &mut shown {
        let Some(g) = sim.0.grenades.iter().find(|g| g.id == t.0) else {
            commands.entity(e).despawn();
            continue;
        };
        let pos = g.pos - g.vel * kickback_sim::DT * (1.0 - alpha);
        tf.translation = pos.extend(z::SOLDIERS + 2.0);
        tf.rotate_z(-g.vel.x * 0.014 * dt);
        have.push(t.0);
    }
    for g in sim.0.grenades.iter().filter(|g| g.weapon.is_none() && !have.contains(&g.id)) {
        commands.spawn((
            Thrown(g.id),
            Mesh2d(art.in_hand[g.kind as usize].clone()),
            MeshMaterial2d(art.lit.clone()),
            Transform::from_translation(g.pos.extend(z::SOLDIERS + 2.0)).with_scale(Vec3::splat(1.15)),
        ));
    }
}

fn spawn_rig(commands: &mut Commands, art: &SoldierArt, (wardrobe, guns, meshes): (&mut Wardrobe, &mut GunArt, &mut Assets<Mesh>), materials: &mut Assets<SoldierMaterial>, s: &Soldier, role: usize, tagged: bool) {
    let team = &wardrobe.outfit(meshes, role, &s.look);
    let mut own = |h: &Handle<SoldierMaterial>| {
        let mut m = materials.get(h).expect("made at startup").clone();
        m.more[1] = SIDES[role.min(1)];
        materials.add(m)
    };
    let paint = [own(&art.lit), own(&art.shade)];
    let gun = gun_of(s, s.held());
    let drawn = [guns.mag(meshes, gun.0, gun.2), guns.body(meshes, gun, false), guns.bolt(meshes, gun.0, gun.2), guns.whole(meshes, gun_of(s, &s.weapon))];
    let root = commands.spawn((Transform::default(), Visibility::Hidden, SoldierPose::default(), moves::Frame::default())).id();
    let parts = std::array::from_fn(|i| {
        let mesh = match i {
            BACK_THIGH | FRONT_THIGH => &team.thigh,
            BACK_SHIN | FRONT_SHIN => &team.shin,
            BACK_BOOT | FRONT_BOOT => &art.boot,
            BACK_UPPER | FRONT_UPPER => &team.upper_arm,
            BACK_FORE | FRONT_FORE => &team.forearm,
            BACK_HAND | FRONT_HAND => &art.hand,
            SHADOW => &art.shadow,
            SLING => &drawn[3],
            CANTEEN => &art.canteen,
            NADE => &art.in_hand[0],
            TORSO => &team.torso,
            SCARF | SCARF_END => &team.scarf,
            HAT_TIP => &team.hat_tip,
            MAG => &drawn[0],
            GUN => &drawn[1],
            BOLT => &drawn[2],
            _ => &team.bare_head,
        };
        let mut part = commands.spawn((
            Mesh2d(mesh.clone()),
            Transform::from_xyz(0.0, 0.0, depth(i)),
            ChildOf(root),
        ));
        match i {
            BACK_THIGH | BACK_SHIN | BACK_BOOT | BACK_UPPER | BACK_FORE | BACK_HAND => part.insert(MeshMaterial2d(paint[1].clone())),
            SHADOW => part.insert(MeshMaterial2d(art.shadow_material.clone())),
            _ => part.insert(MeshMaterial2d(paint[0].clone())),
        };
        part.id()
    });
    let tag = tagged.then(|| {
        commands
            .spawn((
                Mesh2d(art.mark.clone()),
                MeshMaterial2d(art.mark_colors[role.min(1)].clone()),
                Transform::from_xyz(0.0, TAG_HEIGHT, TAG_Z),
                ChildOf(root),
            ))
            .with_child((
                NameOf(s.id),
                Text2d::new(s.name.clone()),
                TextFont::from_font_size(10.0),
                TextColor(Color::srgb(0.96, 0.94, 0.88)),
                bevy::sprite::Text2dShadow { offset: Vec2::new(0.0, -1.0), color: Color::BLACK.with_alpha(0.75) },
                Transform::from_xyz(0.0, 9.0, 0.0),
                Visibility::Hidden,
            ))
            .id()
    });
    commands.entity(root).insert(Dirt { mud: 0.0, soak: 0.0, wet: 0.0, paint: paint.clone() });
    commands.entity(root).insert(SoldierRig {
        id: s.id,
        role,
        look: s.look,
        farm: wardrobe.farm,
        tagged,
        weapon: gun,
        parts,
        tag,
        last_pos: None,
        phase: 0.0,
        run: 0.0,
        crouch: 0.0,
        prone: 0.0,
        air: 0.0,
        reload: 0.0,
        loading: None,
        open: false,
        fired: false,
        push: Vec2::ZERO,
        rise: Vec2::ZERO,
        drag: Vec2::ZERO,
        old_aim: 0.0,
        low: 0.0,
        heat: 0.0,
        ads: 0.0,
        squash: 0.0,
        squash_goal: 0.0,
        tuck: 0.0,
        spin: 0.0,
        spin_dir: 1.0,
        spin_face: s.facing.signum(),
        spin_left: 0.0,
        slope: 0.0,
        windup: 0.0,
        throw: 0.0,
        land: 1.0,
        land_hard: 0.0,
        last_aim: 0.0,
        in_hand: 0,
        kneel: 0.0,
        haul: 0.0,
        haul_at: Vec2::ZERO,
        tended: (0.0, Vec2::ZERO),
        signal: Signal::None,
        signal_age: 0.0,
        signal_w: 0.0,
        heed: 0.0,
        switch: 0.0,
        still: 0.0,
        hit_age: 10.0,
        slow_vx: 0.0,
        sway: 0.0,
        sway_speed: 0.0,
        stance: [0.0; 5],
        turned_from: [0.0; 5],
        turn_age: 10.0,
        face: s.facing.signum(),
        climbing: None,
        climb_p: 0.0,
        climb: 0.0,
        ladder: 0.0,
        slide: 0.0,
        swing: 0.0,
        dig: 0.0,
        reel: 0.0,
        settle: 0.0,
        carry: 0.0,
        slide_p: 0.0,
        swing_p: 0.0,
        reel_p: 0.0,
        reel_time: 1.0,
        reel_way: 1.0,
        knife: false,
        stroke_age: 10.0,
        spade: false,
        going_down: false,
        jolt: 0.0,
        lag: 0.0,
        next: gun,
        step: 0.0,
        was_grounded: false,
        shot_age: 10.0,
        cloth: default(),
        canteen: default(),
        sling: default(),
        sling_angle: 0.0,
        feet: default(),
        on_feet: 0.0,
        ground: default(),
        toll: default(),
        flow: default(),
        glide: default(),
        from_belly: false,
        react: default(),
        gestures: default(),
        won_age: 10.0,
        kill_age: 10.0,
        quiet: 0.0,
        risen: RISE_SECONDS,
        paint,
    });
}

/// A gun as this soldier carries it, with the finish they picked for it.
pub fn gun_of(s: &Soldier, weapon: &WeaponState) -> Gun {
    (weapon.kind, weapon.mods, s.look.finish[weapon.kind as usize])
}

fn depth(part: usize) -> f32 {
    match part {
        SHADOW => -0.02,
        SLING => TORSO as f32 * 0.01 - 0.005,
        CANTEEN => TORSO as f32 * 0.01 + 0.005,
        _ => part as f32 * 0.01,
    }
}

/// A clip laid over the pose so far, with how much of the legs, of the hips, chest and head, of the gun and of each hand it takes.
struct Over {
    pose: Pose,
    legs: f32,
    body: f32,
    gun: f32,
    hands: [f32; 2],
}

/// A pose made on flat ground, laid along a slope.
fn on_slope(p: Pose, slope: f32) -> Pose {
    let angle = slope.atan();
    let turn = Vec2::from_angle(angle);
    let up = |v: Vec2| v + vec2(0.0, v.x * slope);
    Pose {
        hip: up(p.hip),
        lean: p.lean + angle,
        head: p.head + 0.6 * angle,
        ankles: p.ankles.map(up),
        boots: p.boots.map(|b| b + angle),
        hands: p.hands.map(|v| turn.rotate(v)),
        gun: turn.rotate(p.gun),
        gun_angle: p.gun_angle + angle,
        ..p
    }
}

/// One drawn gun lying on the ground, by index in `World::drops`.
#[derive(Component)]
struct DropView(usize);

fn draw_drops(mut commands: Commands, sim: Res<Sim>, art: Res<SoldierArt>, mut guns: ResMut<GunArt>, mut meshes: ResMut<Assets<Mesh>>, mut views: Query<(Entity, &DropView, &mut Mesh2d, &mut Transform)>) {
    let drops = &sim.0.drops;
    let mut shown = 0;
    for (entity, view, mut mesh, mut transform) in &mut views {
        let Some(d) = drops.get(view.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        shown = shown.max(view.0 + 1);
        let gun = guns.whole(&mut meshes, (d.weapon.kind, d.weapon.mods, 0));
        if mesh.0 != gun {
            mesh.0 = gun;
        }
        // Lying on its side, butt at the left, a little off level.
        *transform = Transform::from_xyz(d.pos.x - 12.0, d.pos.y + 3.0, z::SOLDIERS - 1.0).with_rotation(Quat::from_rotation_z(0.06));
    }
    for i in shown..drops.len() {
        let gun = guns.whole(&mut meshes, (drops[i].weapon.kind, drops[i].weapon.mods, 0));
        commands.spawn((DropView(i), Mesh2d(gun), MeshMaterial2d(art.lit.clone()), Transform::default()));
    }
}

#[allow(clippy::too_many_arguments)]
fn animate(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    sim: Res<Sim>,
    prev: Res<PrevPositions>,
    me: Res<LocalPlayer>,
    seen: Res<Seen>,
    art: Res<SoldierArt>,
    (mut commands, mut gun_art, mut made, mut cases): (Commands, ResMut<GunArt>, ResMut<Assets<Mesh>>, MessageWriter<Eject>),
    (weather, biomes, online): (Res<crate::weather::Weather>, Res<crate::weather::Biomes>, Option<Res<crate::net_client::NetStatus>>),
    mut events: MessageReader<SimEvent>,
    mut rigs: Query<(&mut SoldierRig, &mut SoldierPose, &mut moves::Frame, &mut Transform, &mut Visibility)>,
    mut parts: Query<&mut Transform, Without<SoldierRig>>,
    mut meshes: Query<&mut Mesh2d>,
    (mut bodies, mut lain, mut whizz, fallen): (Local<HashMap<PlayerId, (Vec2, f32)>>, Local<HashMap<PlayerId, SoldierPose>>, Local<react::Whizz>, Query<&Ragdoll>),
) {
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    let alpha = fixed.overstep_fraction();
    let mut shots = Vec::new();
    let mut landings = Vec::new();
    let mut jumps = Vec::new();
    let mut throws = Vec::new();
    let mut hits: HashMap<PlayerId, Vec<react::Blow>> = HashMap::new();
    let mut struck = Vec::new();
    let mut strokes = Vec::new();
    let mut killers = Vec::new();
    let mut raised = Vec::new();
    let mut won = None;
    let mut bangs = Vec::new();
    whizz.gather(&sim.0);
    let news: Vec<&Event> = events.read().map(|e| &e.0).collect();
    for event in &news {
        match event {
            Event::Killed { killer: Some(by), .. } => killers.push(*by),
            Event::Explosion { pos, .. } => bangs.push(react::Bang { at: *pos, force: 1.0 }),
            Event::Captured { team, .. } => won = Some(*team),
            Event::RoundOver { winner } => won = Some(*winner),
            Event::Spawned { id, pos } if bodies.get(id).is_some_and(|b| b.0.distance(*pos) < 60.0) => raised.push(*id),
            Event::Shot { shooter, .. } => shots.push(*shooter),
            Event::Landed { id, speed } => landings.push((*id, *speed)),
            Event::Jumped { id } => jumps.push(*id),
            Event::Struck { by, .. } => struck.push(*by),
            Event::Stroke { id, work, .. } => strokes.push((*id, matches!(work, Work::Trench | Work::Bags))),
            Event::GrenadeThrown { id, .. } => throws.push(*id),
            Event::Hit { victim, pos, dir, zone, damage, .. } => hits.entry(*victim).or_default().push(react::Blow { at: *pos, dir: *dir, zone: *zone, damage: *damage }),
            _ => {}
        }
    }
    // At the flag after the round the winners cheer again and again.
    if sim.0.staged() && sim.0.round_over_in % 2.6 < dt {
        won = Some(kickback_sim::tally::winner(&sim.0));
    }
    let ease = |v: &mut f32, target: f32, rate: f32| *v += (target - *v) * (1.0 - (-rate * dt).exp());
    let soldiers = &sim.0.soldiers;
    let revivals = kickback_sim::rules::revivals(&sim.0);
    // The fallen teammate a kneeling soldier revives.
    let work_at = |id| revivals.iter().find(|r| r.0 == id).and_then(|r| sim.0.soldier(r.1)).map(|p| (fallen.iter().find(|b| b.holds(p.id)).map_or(p.pos + Vec2::Y * 4.5, |b| b.chest().0), p.revive));
    // Snapshots do not say who pulls a body, but it only moves sideways when someone does.
    for d in soldiers.iter().filter(|d| !d.alive) {
        let last = bodies.entry(d.id).or_insert((d.pos, -1.0));
        *last = (d.pos, if (d.pos.x - last.0.x).abs() > 0.05 && d.pos.distance(last.0) < 30.0 { t } else { last.1 });
    }
    bodies.retain(|id, _| soldiers.iter().any(|d| d.id == *id && !d.alive));
    // How everyone lies, kept for the frame in which he is helped up. By then the body may be gone.
    lain.extend(fallen.iter().filter_map(|b| Some((b.victim, b.joints()?))));
    lain.retain(|id, _| raised.contains(id) || bodies.contains_key(id));
    let bands = kickback_sim::biome::bands(&sim.0.map);
    let haul_at = |s: &Soldier| {
        let pulled = soldiers.iter().filter(|d| d.team == s.team && d.pos.distance(s.pos) < REVIVE_REACH && bodies.get(&d.id).is_some_and(|b| t - b.1 < 0.15));
        pulled.map(|d| d.pos).next().filter(|_| s.grounded && s.vel.x.abs() > 5.0)
    };
    let squad = kickback_sim::squads::squad_of(&sim.0, me.0);
    let boss = sim.0.soldier(me.0).filter(|b| b.alive);

    for (mut rig, mut pose, mut frame, mut root, mut vis) in &mut rigs {
        let Some((slot, s)) = soldiers.iter().enumerate().find(|(_, s)| s.id == rig.id) else { continue };
        if !s.alive || !seen.shows(s.id) {
            vis.set_if_neq(Visibility::Hidden);
            frame.shown = false;
            rig.last_pos = None;
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);
        let ids = rig.parts;
        let gun = gun_of(s, s.held());
        if rig.next != gun {
            rig.next = gun;
            // Swapping back before the old gun is away draws it again at once.
            rig.switch = if rig.next == rig.weapon { 1.0 - PUT_AWAY } else { 1.0 };
        }
        rig.switch = (rig.switch - dt / rig.next.0.draw_seconds()).max(0.0);
        if rig.weapon != rig.next && rig.switch <= 1.0 - PUT_AWAY {
            rig.weapon = rig.next;
            (rig.open, rig.loading, rig.heat, rig.push, rig.rise) = (false, None, 0.0, Vec2::ZERO, Vec2::ZERO);
            let drawn = [
                (MAG, gun_art.mag(&mut made, gun.0, gun.2)),
                (GUN, gun_art.body(&mut made, gun, false)),
                (BOLT, gun_art.bolt(&mut made, gun.0, gun.2)),
                (SLING, gun_art.whole(&mut made, gun_of(s, &s.weapon))),
            ];
            for (part, new) in drawn {
                if let Ok(mut mesh) = meshes.get_mut(ids[part]) {
                    mesh.0 = new;
                }
            }
        }

        let pos = lerp_pos(&prev, s.id, s.pos, alpha);
        let pos = if online.is_some() && s.id != me.0 {
            let off = rig.glide.step(pos, s.vel, dt);
            let n = s.ground_normal;
            pos + vec2(off, if s.grounded { -off * n.x / n.y.max(0.3) } else { 0.0 })
        } else {
            rig.glide.forget();
            pos
        };
        let moved = rig.last_pos.map_or(Vec2::ZERO, |p| pos - p);
        // A big jump is a respawn or teleport, not walking.
        let moved = if moved.length() > 40.0 { Vec2::ZERO } else { moved };
        let fresh = rig.last_pos.is_none_or(|p| pos.distance(p) > 40.0);
        rig.last_pos = Some(pos);

        // A reviving soldier turns to the patient, whichever way the mouse points.
        let work = work_at(s.id);
        let haul = haul_at(s);
        // A climber faces the wall.
        let ladder = s.on_ladder.then(|| sim.0.map.ladders.iter().min_by(|a, b| (a.foot.x - s.pos.x).abs().total_cmp(&(b.foot.x - s.pos.x).abs()))).flatten();
        let facing = work.map(|w| w.0).or(haul).map_or(s.facing, |at| at.x - s.pos.x + s.facing * 0.1);
        let facing = s.climb.map(|c| c.dir()).or(ladder.map(|l| l.wall)).unwrap_or(facing);
        let f = if facing < 0.0 { -1.0 } else { 1.0 };
        let aim_dir = Vec2::from_angle(s.aim_angle);
        let aim = vec2(aim_dir.x * f, aim_dir.y).to_angle().clamp(-1.5, 1.5);
        let speed = (s.vel.x.abs() / 260.0).min(1.0);
        let spec = guns::spec(rig.weapon.0, rig.weapon.1);

        // Moving the aim counts as busy, so a soldier watching a corner keeps the gun on it.
        let aimed = (s.aim_angle - rig.last_aim).abs() > 0.02;
        rig.last_aim = s.aim_angle;
        let resting = s.grounded && s.vel.x.abs() < 10.0 && !s.input.fire && s.held().reload_left <= 0.0 && !aimed && s.holding.is_none();
        rig.still = if resting { rig.still + dt } else { 0.0 };
        ease(&mut rig.run, smooth(s.vel.x.abs() / 50.0), 10.0);
        ease(&mut rig.crouch, s.crouching as u8 as f32, 14.0);
        // A dive throws the body flat before it lands.
        ease(&mut rig.prone, s.prone as u8 as f32, if s.prone && !s.grounded { 20.0 } else { 9.0 });
        ease(&mut rig.air, !s.grounded as u8 as f32, if s.grounded { 20.0 } else { 7.0 });
        ease(&mut rig.reload, (s.held().reload_left > 0.0) as u8 as f32, 12.0);
        ease(&mut rig.ads, (s.aiming && s.held().reload_left <= 0.0) as u8 as f32, 12.0);
        ease(&mut rig.kneel, work.is_some() as u8 as f32, 8.0);
        ease(&mut rig.haul, haul.is_some() as u8 as f32, 9.0);
        if let Some((at, done)) = work {
            rig.tended = (done, vec2((at.x - pos.x) * f, at.y - pos.y));
        }
        if let Some(at) = haul {
            rig.haul_at = vec2((at.x - pos.x) * f, at.y - pos.y);
        }
        if s.signal != rig.signal && s.signal != Signal::None {
            rig.signal_age = 0.0;
        }
        if s.signal != Signal::None {
            rig.signal = s.signal;
        }
        rig.signal_age += dt;
        let signals = s.signal != Signal::None && s.held().reload_left <= 0.0 && !s.input.fire && s.holding.is_none() && s.climb.is_none() && !s.on_ladder && haul.is_none();
        ease(&mut rig.signal_w, signals as u8 as f32, 13.0);
        // Men of the player's squad look over at them now and then, and whenever a signal passes between them.
        let heeds = boss.filter(|b| {
            let mine = s.id != me.0 && squad.is_some_and(|q| q.members.contains(&s.id));
            let free = !s.aiming && !s.prone && work.is_none() && haul.is_none() && rig.shot_age > 3.0;
            mine && free && b.pos.distance(s.pos) < 520.0 && (matches!(s.signal, Signal::Yes | Signal::Come) || b.signal != Signal::None || (t + s.id as f32 * 2.7) % 9.0 < 1.6)
        });
        ease(&mut rig.heed, heeds.is_some() as u8 as f32, 11.0);
        // Grenade: fire held with a grenade out draws the hand back, letting go throws.
        ease(&mut rig.windup, (s.input.throw && s.holding.is_some() && !throws.contains(&s.id)) as u8 as f32, 10.0);
        rig.throw = if throws.contains(&s.id) { 1.0 } else { (rig.throw - dt / THROW_SECONDS).max(0.0) };
        rig.shot_age = if shots.contains(&s.id) { 0.0 } else { rig.shot_age + dt };
        if shots.contains(&s.id) {
            // Sized so that the first swing of each spring reaches `push` and `rise`.
            rig.push.y += spec.push * spec.settle * 4.1;
            rig.rise.y += spec.rise * spec.settle * 1.85;
            rig.heat = (rig.heat + warms(rig.weapon.0)).min(1.2);
            rig.fired = true;
        }
        rig.heat = (rig.heat - dt * 0.11).max(0.0);
        // A heavy gun trails behind the aim and swings past it.
        let turned = if fresh || rig.face != f { 0.0 } else { (aim - rig.old_aim).clamp(-0.6, 0.6) };
        rig.old_aim = aim;
        rig.drag.x = (rig.drag.x - turned * 0.9 * spec.weight).clamp(-0.4, 0.4);
        let steps = (dt / 0.004).ceil().max(1.0);
        let catches_up = lerp(38.0, 13.0, spec.weight) * lerp(1.0, 1.5, rig.ads);
        for _ in 0..steps as usize {
            let h = dt / steps;
            spring(&mut rig.push, spec.settle * 1.5, 2.0, h);
            spring(&mut rig.rise, spec.settle, 0.95, h);
            spring(&mut rig.drag, catches_up, 1.1, h);
        }
        // Squash on landing, stretch (below 0) on takeoff.
        let landed = landings.iter().find(|l| l.0 == s.id).map(|l| l.1);
        if let Some(v) = landed {
            rig.land = 0.0;
            rig.land_hard = (v / 620.0).clamp(0.35, 1.0);
        }
        rig.land = (rig.land + dt / LAND_SECONDS).min(1.0);
        rig.squash_goal = match landed {
            Some(v) => (v / 1300.0).clamp(0.12, 0.6),
            None if jumps.contains(&s.id) => -0.7,
            None => rig.squash_goal * (-9.0 * dt).exp(),
        };
        let goal = rig.squash_goal;
        ease(&mut rig.squash, goal, 45.0);
        // Roll: the body turns once around its middle with the legs tucked.
        let spin_time = (s.roll_left > 0.0).then_some((s.roll_left, ROLL_SECONDS));
        let left_now = spin_time.map_or(0.0, |(left, _)| left);
        if left_now > rig.spin_left {
            rig.spin_dir = if s.vel.x.abs() > 1.0 { s.vel.x.signum() } else { f };
            rig.spin_face = f;
            rig.spin = 0.0;
        }
        rig.spin_left = left_now;
        // Near-constant turn speed reads as momentum; a full ease in and out looked robotic.
        rig.spin = match spin_time {
            Some((left, total)) => {
                let p = (1.0 - (left - alpha * DT).max(0.0) / total).clamp(0.0, 1.0);
                lerp(p, smooth(p), 0.3).max(rig.spin)
            }
            // Cut short by a landing or a new move: finish the turn fast instead of snapping upright.
            None if rig.spin > 0.0 => {
                let p = rig.spin + dt / SPIN_FINISH;
                if p >= 1.0 { 0.0 } else { p }
            }
            None => 0.0,
        };
        let spin = rig.spin;
        let spinning = spin > 0.0;
        let turn_angle = -rig.spin_dir * TAU * spin;
        ease(&mut rig.tuck, spinning as u8 as f32, 22.0);
        // Climbs, ladders, slides, blows and the way down to the belly and back up each play their clip over the rest.
        let left = |left: f32| (left - alpha * DT).max(0.0);
        if let Some(c) = s.climb {
            rig.climbing = Some(c);
            rig.climb_p = 1.0 - left(c.left) / c.kind.seconds();
        }
        ease(&mut rig.climb, s.climb.is_some() as u8 as f32, if s.climb.is_some() { 26.0 } else { 13.0 });
        ease(&mut rig.ladder, s.on_ladder as u8 as f32, 13.0);
        if s.slide_left > 0.0 {
            rig.slide_p = 1.0 - left(s.slide_left) / SLIDE_SECONDS;
        }
        ease(&mut rig.slide, (s.slide_left > 0.0) as u8 as f32, if s.slide_left > 0.0 { 22.0 } else { 9.0 });
        if struck.contains(&s.id) {
            rig.jolt = 0.075;
        }
        rig.lag = if rig.jolt > 0.0 { rig.lag + dt } else { rig.lag * (-9.0 * dt).exp() };
        rig.jolt -= dt;
        if melee::swung_for(s).is_some() {
            let blow = melee::blow(s);
            let t = (blow.seconds - left(s.swing_left) - rig.lag).max(0.0);
            rig.knife = blow.cause == Cause::Knife;
            let lands = if rig.knife { 0.38 } else { 0.42 };
            rig.swing_p = if t < blow.lands { t / blow.lands * lands } else { lerp(lands, 1.0, (t - blow.lands) / (blow.seconds - blow.lands)) };
        }
        ease(&mut rig.swing, (s.swing_left > 0.0) as u8 as f32, if s.swing_left > 0.0 { 30.0 } else { 12.0 });
        if s.stagger > 0.0 {
            let p = 1.0 - s.stagger / rig.reel_time;
            if rig.reel < 0.05 || p < rig.reel_p - 0.1 {
                rig.reel_time = s.stagger;
                rig.reel_way = if s.vel.x * f > 20.0 { -1.0 } else { 1.0 };
            }
            rig.reel_p = 1.0 - left(s.stagger) / rig.reel_time;
        }
        rig.stroke_age += dt;
        if let Some(&(_, spade)) = strokes.iter().find(|k| k.0 == s.id) {
            (rig.stroke_age, rig.spade) = (0.0, spade);
        }
        let digs = rig.stroke_age < STROKE * 1.3 && s.held().kind == WeaponKind::Tools && s.grounded;
        ease(&mut rig.dig, digs as u8 as f32, if digs { 26.0 } else { 9.0 });
        ease(&mut rig.reel, (s.stagger > 0.0) as u8 as f32, if s.stagger > 0.0 { 40.0 } else { 9.0 });
        if s.settle > 0.0 {
            rig.going_down = s.prone;
        }
        let settle_p = 1.0 - left(s.settle) / SETTLE_SECONDS;
        ease(&mut rig.settle, (s.settle > 0.0 && s.grounded) as u8 as f32, if s.settle > 0.0 { 24.0 } else { 14.0 });
        // A run with the gun across the body: always with a heavy one, at a sprint with any.
        let heavy = ((1.0 - s.held().stats().carry) * 6.0).clamp(0.0, 1.0);
        let sprint = smooth((s.vel.x * f - SPRINT_FROM) / 25.0);
        let ready = s.aiming || s.input.fire || rig.shot_age < 0.7 || s.holding.is_some() || !s.grounded;
        let across = if ready { 0.0 } else { rig.run * sprint.max(0.85 * heavy) };
        ease(&mut rig.carry, across, if ready { 20.0 } else { lerp(9.0, 5.0, heavy) });
        // Up a small edge the body follows the feet, it does not jump there.
        let n = s.ground_normal;
        let rise = moved.y + moved.x * n.x / n.y.max(0.3);
        if s.grounded && rig.was_grounded && !s.on_stairs && !s.on_ladder && s.climb.is_none() && (1.5..24.0).contains(&rise.abs()) {
            rig.step = (rig.step - rise).clamp(-20.0, 20.0);
        }
        rig.was_grounded = s.grounded;
        rig.step *= (-13.0 * dt).exp();
        let c = rig.crouch;
        let p = rig.prone;
        // Idle: weight shifts, then now and then a look over the gun and a glance up.
        let idle_time = (rig.still - IDLE_AFTER).max(0.0);
        let idle_on = (idle_time / 0.6).min(1.0) * (1.0 - p);
        let kick = (rig.push.x / spec.push.max(0.1)).clamp(-0.3, 1.3);
        // Nothing to shoot at: the muzzle sinks. The player's own gun follows the mouse until it lies still.
        let calm = !ready && rig.shot_age > 3.0 && s.held().reload_left <= 0.0 && if s.id == me.0 { rig.still > 1.6 } else { !aimed };
        ease(&mut rig.low, calm as u8 as f32, if calm { 2.5 } else { 13.0 });
        let blows = hits.get(&s.id).map_or(&[][..], |b| b);
        rig.hit_age = if blows.is_empty() { rig.hit_age + dt } else { 0.0 };
        let feel = react::Feel { f, pos, vel: s.vel, grounded: s.grounded, crouch: c, prone: p, run: rig.run, ads: rig.ads, aim, health: s.health, bleed: s.bleed, pinned: s.pinned, seed: s.id, misses: whizz.misses(s.id), blows, bangs: &bangs };
        let twist = rig.react.step(&feel, dt);
        rig.won_age = if won == Some(s.team) { 0.0 } else { rig.won_age + dt };
        rig.kill_age = if killers.contains(&s.id) { 0.0 } else { rig.kill_age + dt };
        rig.quiet = if rig.shot_age < 0.5 || rig.hit_age < 0.5 || rig.react.fear() > 0.1 { 0.0 } else { rig.quiet + dt };
        rig.flow.begin(fresh, dt);
        if raised.contains(&s.id) {
            rig.risen = 0.0;
            if let Some(b) = lain.get(&s.id) {
                let at = |v: Vec2| vec2((v.x - pos.x) * f, v.y - pos.y);
                // How far a direction is turned from straight up.
                let tip = |v: Vec2| vec2(v.y, -v.x).to_angle();
                let from = flow::Lying { hip: at(b.hips), lean: tip(at(b.neck) - at(b.hips)), head: tip(at(b.head) - at(b.neck)) + 0.1, ankles: b.feet.map(at), hand: at(b.hands[1]) - at(b.shoulders[1]) };
                rig.from_belly = from.lean < 0.0;
                rig.flow.rise(&from);
            } else {
                rig.from_belly = false;
            }
        }
        // He gets up faster when he has to run or shoot.
        rig.risen += dt * (1.0 + 3.0 * rig.run + if s.input.fire { 4.0 } else { 0.0 }) / RISE_SECONDS;
        let busy = !s.grounded || p > 0.3 || s.input.fire || s.aiming || s.held().reload_left > 0.0 || s.holding.is_some() || s.climb.is_some() || s.on_ladder || s.mount.is_some() || work.is_some() || haul.is_some() || rig.switch > 0.0 || rig.swing > 0.05 || rig.reel > 0.05 || rig.risen < 1.0 || signals || rig.run > 0.3;
        let mate = soldiers.iter().filter(|m| m.id != s.id && m.alive && m.team == s.team && (m.pos.x - pos.x).abs() < 30.0 && (m.pos.y - pos.y).abs() < 12.0).map(|m| vec2((m.pos.x - pos.x) * f, m.pos.y - pos.y)).find(|m| m.x > 6.0);
        let mood = gesture::Mood { calm: rig.still > IDLE_AFTER && rig.quiet > 4.0, still: rig.still, seed: s.id, won: rig.won_age < 1.0, killed: rig.kill_age < 1.0, dry: s.input.fire && s.held().ammo == 0, after_fight: (3.0..9.0).contains(&rig.quiet), tired: rig.toll.tired() > 0.4, cold: rig.toll.cold() > 0.4, mate, busy };
        let act = rig.gestures.step(&mood, dt);
        // Whatever holds the whole body leaves no room for more.
        let held_down = if rig.risen < 1.0 { 1.0 } else { p.max(rig.tuck).max(rig.slide).max(rig.kneel).max(rig.haul).max(rig.dig) };
        let around = ground::Around {
            map: &sim.0.map,
            pos,
            f,
            seed: s.id,
            run: rig.run,
            crouch: c,
            prone: held_down,
            grounded: s.grounded,
            slope: rig.slope,
            ahead: s.vel.x * f,
            phase: rig.phase,
            ready,
            calm,
            climb: s.climb.map(|c| c.kind),
            fear: rig.react.fear(),
        };
        let bends = rig.ground.step(&around, fresh, dt);
        let winter: f32 = bands.into_iter().zip(kickback_sim::biome::band_weights(&sim.0.map, pos.x)).filter(|b| b.0 == kickback_sim::biome::Biome::Winter).map(|b| b.1).sum();
        let lies = biomes.ground(pos.x);
        let strain = toll::Strain {
            speed: s.vel.x.abs(),
            toils: s.climb.is_some() || s.on_ladder || haul.is_some() || (s.prone && rig.run > 0.5),
            run: rig.run,
            prone: held_down,
            ready,
            fear: rig.react.fear(),
            cold: (0.7 * winter + 0.3 * lies.snow + 0.15 * lies.wet).min(1.0),
            snow: weather.snow,
            open: rig.ground.open(),
            seed: s.id,
        };
        let extra = bends + rig.toll.step(&strain, fresh, dt);
        // The body has weight: it swings into a start, digs in against a stop, then settles.
        ease(&mut rig.slow_vx, s.vel.x, 12.0);
        let push = ((s.vel.x - rig.slow_vx) * f / 110.0).clamp(-1.0, 1.0) * s.grounded as u8 as f32;
        rig.sway_speed += ((push - rig.sway) * 180.0 - rig.sway_speed * 15.0) * dt;
        rig.sway += rig.sway_speed * dt;
        // The mirror of a turn is instant, but the weight is not: the body starts from its old pose in the world.
        if fresh {
            rig.face = f;
            rig.react = default();
        }
        rig.turn_age += dt;
        if rig.face != f {
            rig.face = f;
            rig.flow.turn();
            rig.turned_from = rig.stance.map(|v| -v);
            rig.turn_age = 0.0;
            (rig.sway, rig.sway_speed) = (-rig.sway, -rig.sway_speed);
        }
        let turn_w = (1.0 - smooth(rig.turn_age / TURN_SECONDS)) * (1.0 - p) * (1.0 - rig.tuck);
        let turn_mid = 4.0 * turn_w * (1.0 - turn_w);
        let sway = rig.sway * (1.0 - p) * (1.0 - rig.tuck);
        let brake = (-sway).max(0.0);

        // Legs. The phase follows distance walked, so planted feet do not slide.
        let reach = lerp(4.5, 10.0, speed) * lerp(1.0, 0.7, c);
        let stance = lerp(0.62, 0.38, speed);
        let lift = lerp(2.5, 10.0, speed) * lerp(1.0, 0.6, c);
        // Walk and run come from motion capture, sped up to game pace by a longer stride.
        let run_w = smooth((speed - 0.35) / 0.45);
        let stride = lerp(lerp(clips::WALK.stride, clips::RUN.stride, run_w) * STRIDE_SCALE, 2.0 * reach / stance, c);
        let stride = lerp(stride, clips::CRAWL.stride, p);
        if s.grounded {
            rig.phase = (rig.phase + moved.x * f / stride).rem_euclid(1.0);
        }
        let walk = clips::WALK.sample(rig.phase);
        let run = clips::RUN.sample(rig.phase);
        let gait = [0.0, 0.5].map(|o| gait((rig.phase + o).fract(), reach, stance, lift));
        // Full-body clips: the crawl while prone and moving, the kneel to revive.
        let crawl = on_slope(clips::CRAWL.sample(rig.phase), rig.slope);
        let crawl_w = p * rig.run;
        let work = care::tend(rig.tended.0, t, rig.tended.1);
        let kneel_w = rig.kneel;
        let body = |v: Vec2, get: fn(&Pose) -> Vec2| v.lerp(get(&crawl), crawl_w).lerp(get(&work), kneel_w);
        let body_f = |v: f32, get: fn(&Pose) -> f32| lerp(lerp(v, get(&crawl), crawl_w), get(&work), kneel_w);
        // Landing and the legs of a throw blend over whatever the feet were doing.
        let rise = smooth((s.vel.y + 150.0) / 300.0);
        let in_air = clips::AIR.sample(1.0 - rise);
        let land = clips::LAND.sample(rig.land);
        let land_w = rig.land_hard * (1.0 - smooth(rig.land)) * (1.0 - 0.6 * rig.run) * (1.0 - rig.air) * (1.0 - p) * (1.0 - kneel_w);
        let throw = clips::THROW.sample(if rig.throw > 0.0 { 0.3 + 0.7 * (1.0 - rig.throw) } else { 0.3 * rig.windup });
        let arm_w = rig.windup.max(smooth((rig.throw * 4.0).min(1.0)));
        let throw_w = arm_w * (1.0 - p);
        // Behind cover he throws out of the crouch and does not stand up for it.
        let throw_legs = throw_w * (1.0 - rig.run) * (1.0 - rig.air) * (1.0 - 0.85 * c);
        let load = gait[0].2.max(gait[1].2);
        let idle = [
            (vec2(3.5, 1.5).lerp(vec2(7.5, 1.5), c), 0.0),
            (vec2(-3.0, 1.5).lerp(vec2(-13.0, 4.5), c), -0.75 * c),
        ];
        let breath = (t * 1.9 + s.id as f32).sin() * (1.0 - rig.run);
        let clip_hip = lerp(walk.hip.y, run.hip.y, run_w);
        let ground_hip = lerp(lerp(23.0, clip_hip, rig.run), lerp(12.5, 15.0 - load, rig.run), c);
        let hip = vec2(-c + 0.8 * (t * 0.9).sin() * idle_on, lerp(ground_hip, 23.0, rig.air) - 6.5 * rig.squash).lerp(vec2(0.0, 15.0), rig.tuck).lerp(vec2(-3.0, 6.0), p);
        let mut hip = body(hip.lerp(land.hip, land_w).lerp(throw.hip, throw_legs), |p| p.hip);
        hip += vec2(2.5 * sway, -2.5 * brake - 1.5 * turn_mid);
        hip.x = lerp(hip.x, rig.turned_from[2], turn_w);
        // A limp: the body drops on every step of the hurt leg.
        if s.limp > 0.0 {
            hip.y -= 4.5 * (rig.phase * TAU).sin().max(0.0) * rig.run * (1.0 - p);
        }
        let n = s.ground_normal;
        ease(&mut rig.slope, if s.grounded { -n.x / n.y.max(0.3) * f } else { 0.0 }, 12.0);
        let slope = rig.slope;
        let mut ankles = [Vec2::ZERO; 2];
        let mut boot_angles = [0.0; 2];
        for i in 0..2 {
            let clip_ankle = walk.ankles[i].lerp(run.ankles[i], run_w);
            let clip_boot = lerp(walk.boots[i], run.boots[i], run_w);
            let braced = idle[i].0 * vec2(1.0 + 0.8 * brake, 1.0);
            let mut ground = braced.lerp(clip_ankle.lerp(gait[i].0, c), rig.run);
            ground.y += ground.x * slope;
            let ground = ground.lerp(land.ankles[i], land_w).lerp(throw.ankles[i], throw_legs);
            let ground_angle = lerp(idle[i].1, lerp(clip_boot, gait[i].1, c), rig.run) + slope.atan();
            let ground_angle = lerp(lerp(ground_angle, land.boots[i], land_w), throw.boots[i], throw_legs);
            let air_at = in_air.ankles[i] - in_air.hip;
            let air_angle = in_air.boots[i];
            let tucked = hip + [vec2(5.0, -7.0), vec2(1.0, -8.5)][i];
            let lying = vec2(-25.0, [2.5, 4.0][i] + slope * -25.0);
            ankles[i] = ground.lerp(hip + air_at, rig.air).lerp(tucked, rig.tuck).lerp(lying, p);
            ankles[i] = ankles[i].lerp(crawl.ankles[i], crawl_w).lerp(work.ankles[i], kneel_w);
            boot_angles[i] = lerp(lerp(lerp(ground_angle, air_angle, rig.air), -0.4, rig.tuck), -1.3, p);
            boot_angles[i] = lerp(lerp(boot_angles[i], crawl.boots[i], crawl_w), work.boots[i], kneel_w);
            // Feet on the ground stay where they are in a turn and step round by themselves.
            ankles[i].x = lerp(ankles[i].x, rig.turned_from[3 + i], turn_w * (1.0 - rig.on_feet));
            ankles[i].y += [2.5, 1.0][i] * turn_mid * (1.0 - rig.on_feet);
        }
        // What lies over the plain walk, aim and reload, in this order.
        let standing = (1.0 - rig.run) * (1.0 - rig.air);
        let mut overs = Vec::new();
        if rig.dig > 0.01 {
            let clip = if rig.spade { &dig::DIG } else { &dig::KNOCK };
            let mut pose = clip.sample(rig.stroke_age / STROKE);
            if !rig.spade {
                let tilt = Vec2::from_angle(aim * 0.5);
                (pose.gun, pose.gun_angle) = (tilt.rotate(pose.gun), pose.gun_angle + aim * 0.5);
            }
            overs.push(Over { pose, legs: rig.dig * standing, body: rig.dig, gun: rig.dig, hands: [0.0; 2] });
        }
        if rig.reel > 0.01 {
            let mut pose = clips::STAGGER.sample(rig.reel_p);
            pose.lean *= rig.reel_way;
            pose.head *= rig.reel_way;
            overs.push(Over { pose, legs: rig.reel * (1.0 - rig.air), body: rig.reel, gun: rig.reel, hands: [0.0, rig.reel * bump(rig.reel_p, 0.0, 0.9)] });
        }
        if rig.swing > 0.01 {
            let mut pose = if rig.knife { clips::KNIFE.sample(rig.swing_p) } else { clips::BUTT.sample(rig.swing_p) };
            // The blow goes where the soldier looks.
            let tilt = Vec2::from_angle(aim * 0.5);
            (pose.gun, pose.gun_angle, pose.hands[1]) = (tilt.rotate(pose.gun), pose.gun_angle + aim * 0.5, tilt.rotate(pose.hands[1]));
            let w = rig.swing;
            let off = if rig.knife { smooth(rig.swing_p / 0.1) * (1.0 - smooth((rig.swing_p - 0.8) / 0.2)) } else { 0.0 };
            overs.push(Over { pose, legs: w * lerp(0.25, 1.0, standing), body: w, gun: w, hands: [0.0, w * off] });
        }
        if rig.slide > 0.01 {
            overs.push(Over { pose: clips::SLIDE.sample(rig.slide_p), legs: rig.slide, body: rig.slide, gun: 0.0, hands: [0.0; 2] });
        }
        if rig.settle > 0.01 {
            let pose = if rig.going_down { clips::PRONE_DOWN.sample(settle_p) } else { clips::PRONE_UP.sample(settle_p) };
            let w = rig.settle * (1.0 - rig.climb.max(rig.ladder));
            overs.push(Over { pose, legs: w, body: w, gun: w * 0.85, hands: [0.0, w * (bump(settle_p, 0.0, 0.85) * 1.6).min(1.0)] });
        }
        if rig.risen < 1.0 {
            let w = 1.0 - smooth((rig.risen - 0.85) / 0.15);
            let pose = if rig.from_belly { clips::PRONE_UP.sample(rig.risen) } else { care::rise(rig.risen) };
            overs.push(Over { pose, legs: w, body: w, gun: w, hands: [0.0, w] });
        }
        if rig.haul > 0.01 {
            overs.push(Over { pose: care::pull(rig.phase, rig.haul_at + vec2(0.0, DRAG_HOLD - 4.0), t), legs: rig.haul, body: rig.haul, gun: 0.0, hands: [0.0; 2] });
        }
        for over in &mut overs {
            // Who lies, lies along the ground.
            over.pose.lean += rig.slope.atan() * smooth((over.pose.lean.abs() - 0.7) / 0.6);
            for i in 0..2 {
                over.pose.ankles[i].y += over.pose.ankles[i].x * rig.slope;
                over.pose.boots[i] += rig.slope.atan();
            }
        }
        if rig.ladder > 0.01 {
            // The clip and the rungs both start at the foot, so the hands always close on a rung.
            let from = ladder.map_or(0.0, |l| l.foot.y);
            // Down the rails with the boots clamped on.
            let slides = s.vel.y < -200.0;
            let pose = clips::LADDER.sample(if slides { 0.25 } else { (pos.y - from) / clips::LADDER.stride });
            let w = if ladder.is_some() { rig.ladder } else { 0.0 };
            overs.push(Over { pose, legs: w, body: w, gun: 0.0, hands: [w; 2] });
        }
        let climbing = rig.climbing.filter(|_| rig.climb > 0.01);
        let q = rig.climb_p;
        let mut pins = [(Vec2::ZERO, 0.0); 2];
        let mut foothold = (Vec2::ZERO, 0.0);
        // The gun goes on the back while both hands climb.
        let mut stowed = if ladder.is_some() { rig.ladder } else { 0.0 };
        // Both hands on the webbing of the fallen man, bent low, a step back at a time.
        if rig.haul > 0.01 {
            pins = [vec2(-1.0, 9.0), vec2(2.5, 7.0)].map(|grip| (rig.haul_at + grip, rig.haul));
            stowed = stowed.max(rig.haul);
        }
        if let Some(c) = climbing {
            let w = rig.climb;
            let edge = vec2((c.edge.x - pos.x) * f, c.edge.y - pos.y);
            let over = |from: f32, to: f32, ramp: f32| w * smooth((q - from) / ramp + 1.0) * (1.0 - smooth((q - to) / ramp));
            let one_handed = |pose, hand: f32| Over { pose, legs: w, body: w, gun: w, hands: [0.0, w * hand] };
            let two_handed = |pose| Over { pose, legs: w, body: w, gun: 0.0, hands: [w; 2] };
            match c.kind {
                ClimbKind::Vault => {
                    pins[1] = (edge + vec2(2.5, 1.2), over(0.12, 0.56, 0.12));
                    overs.push(one_handed(clips::VAULT.sample(q), 1.0 - smooth((q - 0.8) / 0.15)));
                }
                ClimbKind::Mount => {
                    pins[1] = (edge + vec2(3.0, 1.2), over(0.12, 0.6, 0.12));
                    foothold = (edge + vec2(7.0, 1.5), over(0.42, 1.0, 0.16));
                    overs.push(one_handed(clips::MOUNT.sample(q), 1.0 - smooth((q - 0.75) / 0.2)));
                }
                ClimbKind::PullUp => {
                    pins = [(edge + vec2(1.5, 0.8), over(0.13, 0.86, 0.08)), (edge + vec2(4.0, 0.8), over(0.11, 0.8, 0.08))];
                    foothold = (edge + vec2(8.0, 1.5), over(0.88, 1.0, 0.1));
                    stowed = stowed.max(w * smooth(q / 0.14) * (1.0 - smooth((q - 0.86) / 0.14)));
                    overs.push(two_handed(clips::PULL_UP.sample(q)));
                }
                ClimbKind::LadderTop | ClimbKind::LadderDown => {
                    let up = c.kind == ClimbKind::LadderTop;
                    let u = if up { q } else { 1.0 - q };
                    let hold = w * (1.0 - smooth((u - 0.62) / 0.14));
                    pins = [(edge + vec2(1.0, 0.8), hold), (edge + vec2(3.0, 0.8), hold)];
                    foothold = (edge + vec2(4.0, 1.5), w * smooth((u - 0.38) / 0.14) * (1.0 - smooth((u - 0.68) / 0.12)));
                    stowed = stowed.max(w * (1.0 - smooth((u - 0.82) / 0.18)));
                    overs.push(two_handed(clips::LADDER_TOP.sample(u)));
                }
            }
        }
        for over in &overs {
            hip = hip.lerp(over.pose.hip, over.body);
            for i in 0..2 {
                ankles[i] = ankles[i].lerp(over.pose.ankles[i], over.legs);
                boot_angles[i] = lerp(boot_angles[i], over.pose.boots[i], over.legs);
            }
        }
        // The feet keep their spots in the world and stand on the real ground.
        let stands = s.grounded && !s.prone && !spinning && s.slide_left <= 0.0 && s.climb.is_none() && !s.on_ladder;
        let unplanted = fresh || rig.on_feet < 0.05;
        ease(&mut rig.on_feet, stands as u8 as f32, if stands { 16.0 } else { 24.0 });
        let drift = moved.x - s.vel.x * dt;
        let on_ground = feet::Walk {
            face: f,
            at: pos + vec2(0.0, rig.step),
            carried: if drift.abs() > 1.2 { drift } else { 0.0 },
            ankles: ankles.map(|a| a - vec2(0.0, a.x * slope)),
            boots: boot_angles.map(|b| b - slope.atan()),
            run: rig.run,
            slope: slope * f,
            fresh: unplanted,
        };
        let floor = |x: f32| {
            let hit = if s.on_stairs { None } else { sim.0.map.floor_ray(vec2(x, pos.y + 14.0), vec2(x, pos.y - 16.0)) };
            hit.map(|h| (h.point.y, -h.normal.x / h.normal.y.max(0.3)))
        };
        let stand = rig.feet.step(&on_ground, floor, dt);
        for i in 0..2 {
            ankles[i].y -= rig.step * smooth(ankles[i].x / 5.0) * (1.0 - rig.air);
            ankles[i] = ankles[i].lerp(stand.ankles[i], rig.on_feet) + twist.ankles[i];
            boot_angles[i] = lerp(boot_angles[i], stand.boots[i], rig.on_feet);
        }
        hip += vec2(0.0, stand.hip * rig.on_feet) + twist.hip + act.hip + extra.hip;

        // Aiming down the sights: the chest leans in, the gun comes up to the cheek and the head drops onto the stock.
        let ads = rig.ads * (1.0 - p) * (1.0 - rig.tuck);
        // Upper body leans with the aim, the run and the crouch.
        // Running, it leans the way the feet go, so a soldier who backs off leans back.
        let travel = (s.vel.x * f / 260.0).clamp(-1.0, 1.2);
        let lean = -ads * 0.12 + aim * 0.22 - rig.run * (0.08 + 0.22 * travel) * (1.0 - rig.air) - c * 0.5 + c * aim * 0.15
            + kick * 0.06
            - sway * 0.24
            + breath * 0.01;
        // Curled up in a roll: chest over the knees, chin down, gun pulled in along the back.
        let lean = lerp(lerp(lean, -1.0, rig.tuck), -FRAC_PI_2 + 0.12 + aim.clamp(-0.4, 0.6) * 0.15 + slope.atan(), p);
        let lean = lean + in_air.lean * rig.air;
        let lean = lerp(lerp(lean, land.lean + aim * 0.1, land_w), throw.lean + aim * 0.1 - 0.36 * c, throw_w);
        // On the belly the chest comes up for the throw.
        let lean = lean + 0.3 * arm_w * p;
        let lean = body_f(lean, |p| p.lean) - (0.07 * heavy + 0.05) * rig.carry - 0.1 * rig.reload * rig.run;
        let lean = overs.iter().fold(lean, |lean, over| lerp(lean, over.pose.lean + aim * 0.08, over.body));
        let lean = lerp(lean, rig.turned_from[0], turn_w);
        let (draw_q, drawing) = if rig.switch > 1.0 - PUT_AWAY { ((rig.switch - 1.0 + PUT_AWAY) / PUT_AWAY, true) } else { (1.0 - rig.switch / (1.0 - PUT_AWAY), rig.switch > 0.0) };
        let long = !rig.weapon.0.is_secondary() || matches!(rig.weapon.0, WeaponKind::Rocket | WeaponKind::Tools);
        let draw = if long { clips::DRAW_LONG.sample(draw_q) } else { clips::DRAW_SIDE.sample(draw_q) };
        let draw_w = if drawing { (1.0 - smooth((draw_q - 0.6) / 0.4)) * (1.0 - stowed) } else { 0.0 };
        let straight = lean;
        let lean = lean + draw.lean * draw_w * (1.0 - p) + twist.lean + act.lean + extra.lean;
        let (at, lean) = rig.flow.body(hip, lean);
        hip = at;
        (ankles, boot_angles) = rig.flow.legs(ankles, boot_angles);
        let rot = Vec2::from_angle(lean);
        // The body hangs from hands that hold on to something out of reach.
        for (pin, w) in pins {
            let to = pin - (hip + rot.rotate(vec2(-0.5, 8.0)));
            let hang = to.normalize_or_zero() * (to.length() - UPPER_ARM - FOREARM + 0.8).clamp(0.0, 14.0) * w;
            hip += hang;
            ankles = ankles.map(|a| a + hang);
        }
        ankles[0] = ankles[0].lerp(foothold.0, foothold.1);
        let hips = [hip + vec2(0.6, 0.0), hip + vec2(-0.6, 0.3)];
        let ankles = [0, 1].map(|i| reach_to(hips[i], ankles[i], THIGH + SHIN));
        let knees = [0, 1].map(|i| ik(hips[i], ankles[i], THIGH, SHIN, 1.0));
        // Recoil pushes the shoulder back, not just the gun.
        let shoulder = hip + rot.rotate(vec2(-0.5 - 1.2 * kick, 8.0)) + vec2(0.0, 0.25 * breath) + twist.shoulder + extra.shoulder;
        let neck = hip + rot.rotate(vec2(0.0, 10.5)) + vec2(0.0, 0.25 * breath) + vec2(1.2, -1.0) * ads + (twist.shoulder + extra.shoulder) * 0.4;
        let head_angle = lerp(lerp(lean * 0.4 + aim.clamp(-0.8, 0.8) * 0.5, -0.9, rig.tuck), -1.1 + aim.clamp(-0.4, 0.8) * 0.4, p);
        let head_angle = lerp(lerp(head_angle, land.head + aim * 0.3, land_w), throw.head + aim * 0.3, throw_w);
        let head_angle = body_f(head_angle, |p| p.head) + kick * 0.05 - ads * 0.3 + 0.25 * arm_w * p;
        let head_angle = head_angle - 0.28 * rig.reload * lerp(0.6, 1.0, rig.run) * (1.0 - p);
        let head_angle = overs.iter().fold(head_angle, |head, over| lerp(head, over.pose.head + aim * 0.15, over.body));
        // The head turns over the shoulder when the player is behind.
        let (behind_back, over_to) = boss.map_or((false, 0.0), |b| {
            let to = b.head_center() - (pos + vec2(neck.x * f, neck.y + 5.0));
            (to.x * f < 0.0, vec2(to.x.abs() + 20.0, to.y).to_angle().clamp(-0.5, 0.6))
        });
        let head_back = behind_back && rig.heed > 0.5;
        let head_angle = lerp(head_angle, if head_back { -over_to } else { over_to }, rig.heed);
        let head_angle = lerp(head_angle, rig.turned_from[1], turn_w);
        rig.stance = [straight, head_angle, hip.x - twist.hip.x - act.hip.x - extra.hip.x, ankles[0].x, ankles[1].x];
        let head_angle = head_angle + if head_back { -1.0 } else { 1.0 } * (twist.head + act.head + extra.head);
        let head_angle = rig.flow.head(head_angle, aim);

        let was = rig.loading.as_ref().map_or(Load::In, |m| m.load);
        if s.held().reload_left > 0.0 {
            rig.loading = Some(guns::moment(s.held(), &spec, left(s.held().reload_left)));
        } else if rig.reload < 0.02 {
            rig.loading = None;
        }
        let idle_hands = Moment { hand: spec.fore, at_pouch: 0.0, load: Load::In, tilt: 0.0, open: false, pull: 0.0, on_knob: 0.0 };
        let loading = if s.held().reload_left > 0.0 || rig.reload > 0.02 { rig.loading.as_ref().unwrap_or(&idle_hands) } else { &idle_hands };
        let (at_hand, at_pouch, load, tilt, open, pull, on_knob) = (loading.hand, loading.at_pouch, loading.load, loading.tilt, loading.open, loading.pull, loading.on_knob);
        let load = if s.held().reload_left > 0.0 { load } else { Load::In };
        // The magazine sticks before it lets go, and a slap sends the new one home. The whole gun shows it.
        if s.held().reload_left > 0.0 {
            rig.rise.y += match (was, load) {
                (Load::In, Load::Old) => -1.6,
                (Load::New, Load::In) => 2.6,
                (Load::Round, Load::In) => 1.5,
                _ => 0.0,
            };
        }
        let open = open && s.held().reload_left > 0.0;
        let broke = open && !rig.open;
        if open != rig.open {
            rig.open = open;
            if let Ok(mut mesh) = meshes.get_mut(ids[GUN]) {
                mesh.0 = gun_art.body(&mut made, rig.weapon, open);
            }
        }
        let by_hand = rig.weapon.0 == WeaponKind::Sniper;
        let action = bolt(s.held(), rig.shot_age).max(pull * rig.reload);
        let bolt_back = vec2(-spec.travel * action, 0.0);
        // The hand that works the bolt.
        let working = if by_hand { action.max(on_knob * rig.reload) } else { 0.0 };
        let trot = rig.run * (1.0 - rig.air) * (1.0 - ads);
        let gun_angle = aim * lerp(1.0, 0.45, rig.reload)
            + tilt * rig.reload
            + rig.rise.x
            + rig.drag.x * (1.0 - rig.reload)
            + 0.1 * working * (1.0 - rig.reload)
            - rig.low * (0.3 + 0.3 * spec.weight)
            + (rig.phase * TAU * 2.0).sin() * (0.025 + 0.045 * spec.weight) * trot
            + (t * 1.3 + s.id as f32).sin() * 0.012 * spec.weight * (1.0 - rig.run);
        let gun_angle = lerp(gun_angle, -2.4, rig.tuck) + twist.gun_angle + act.gun_angle + extra.gun_angle;
        // The gun swings up last, unless it is firing.
        let gun_angle = gun_angle - 0.45 * turn_w * smooth(rig.shot_age / 0.25);
        let gun_angle = body_f(lerp(gun_angle, throw.gun_angle, throw_w), |p| p.gun_angle);
        // Across the body on the run, and tucked in while a hand works on the gun on the move.
        let carry = clips::CARRY.sample(rig.phase);
        let carry_w = rig.carry * (1.0 - rig.reload) * (1.0 - p) * (1.0 - kneel_w) * (1.0 - draw_w);
        let gun_angle = overs.iter().fold(lerp(gun_angle, carry.gun_angle, carry_w), |angle, over| lerp(angle, over.pose.gun_angle, over.gun));
        let gun_angle = lerp(gun_angle, draw.gun_angle + lean * (1.0 - draw_q), draw_w);
        // One hand holds the gun low while the other one signals.
        let gun_angle = lerp(gun_angle, -0.65, rig.signal_w);
        let (rest_at, rest_angle) = if long { SLUNG } else { HOLSTER };
        let gun_angle = lerp(gun_angle, rest_angle + lean + rig.sling_angle, stowed);
        let gun_angle = rig.flow.gun_turn(gun_angle, aim);
        let gun_dir = Vec2::from_angle(gun_angle);
        let gun = vec2(-3.0, -1.0) * rig.reload * rig.run * (1.0 - p) + vec2(-3.0, 2.0) * rig.tuck + vec2(-1.0, 2.4) * ads + shoulder + vec2(2.0, -1.0) + vec2(-1.6, -1.6) * rig.reload
            - vec2(0.4, 2.2) * rig.low
            + vec2(0.0, (rig.phase * TAU * 2.0).cos() * (0.25 + 0.9 * spec.weight) * trot)
            - gun_dir * rig.push.x
            + twist.gun
            + act.gun
            + extra.gun;
        let gun = body((gun - shoulder).lerp(throw.gun, throw_w).lerp(carry.gun, carry_w), |p| p.gun);
        let gun = overs.iter().fold(gun, |gun, over| gun.lerp(over.pose.gun, over.gun));
        let gun = shoulder + gun.lerp(Vec2::from_angle(lean * (1.0 - draw_q)).rotate(draw.gun), draw_w).lerp(rot.rotate(rest_at), stowed);
        let gun = shoulder + rig.flow.gun(gun - shoulder);
        let on_gun = |v: Vec2| gun + gun_dir.rotate(v);
        let pump = if rig.weapon.0 == WeaponKind::Shotgun { bolt_back } else { Vec2::ZERO };
        let pouch = hip + rot.rotate(vec2(6.4, 3.6));
        // The sniper's off hand holds the rifle while the other one works the bolt.
        let at_hand = if by_hand { at_hand.lerp(spec.fore, on_knob) } else { at_hand };
        let loads = on_gun(at_hand).lerp(pouch, at_pouch);
        let off_hand = on_gun(spec.fore + pump).lerp(loads, rig.reload);
        let off_hand = shoulder + body(off_hand - shoulder, |p| p.hands[1]);
        // Grenade: the free hand draws back behind the head while fire is held with a grenade out, then whips forward over the shoulder.
        let off_hand = shoulder + (off_hand - shoulder).lerp(throw.hands[1], arm_w);
        let off_hand = off_hand.lerp(shoulder + draw.hands[1], draw_w * (1.0 - smooth((draw_q - 0.5) / 0.25)));
        // Hands on the clip's marks, then on the edge itself.
        let held = |hand: Vec2, i: usize| {
            let hand = shoulder + overs.iter().fold(hand - shoulder, |hand, over| hand.lerp(over.pose.hands[i], over.hands[i]));
            let hand = hand.lerp(pins[i].0, pins[i].1);
            let (at, w) = if i == 0 { (act.near, act.near_w) } else { (act.hand, act.hand_w) };
            let hand = hand.lerp(shoulder + at, w);
            if i == 0 {
                return hand.lerp(shoulder + vec2(3.0, -16.0), twist.arm_off);
            }
            let hand = extra.hand.map_or(hand, |(at, w)| hand.lerp(at, w * (1.0 - rig.reload)));
            let hand = twist.hold.map_or(hand, |(at, w)| hand.lerp(hip + at, w * smooth(rig.shot_age / 0.4)));
            hand.lerp(shoulder + signal_hand(rig.signal, rig.signal_age, aim), rig.signal_w)
        };
        let shoulders = [shoulder + vec2(0.4, 0.0), shoulder + vec2(-0.4, 0.4)];
        // The grip hand stays on the gun, except in a crawl or a kneel, where the clip moves it.
        let grip = spec.grip.lerp(spec.knob + bolt_back, (working * 3.0).min(1.0));
        let targets = [held(shoulder + body(on_gun(grip) - shoulder, |p| p.hands[0]), 0), held(off_hand, 1)];
        let targets = [targets[0], shoulder + rig.flow.hand(targets[1] - shoulder, gun_dir)];
        let hands = [0, 1].map(|i| reach_to(shoulders[i], targets[i], UPPER_ARM + FOREARM));
        let elbows = [0, 1].map(|i| ik(shoulders[i], hands[i], UPPER_ARM, FOREARM, -1.0));

        let place = |parts: &mut Query<&mut Transform, Without<SoldierRig>>, i: usize, at: Vec2, angle: f32, scale: Vec2| {
            if let Ok(mut tf) = parts.get_mut(ids[i]) {
                tf.translation.x = at.x;
                tf.translation.y = at.y;
                tf.rotation = Quat::from_rotation_z(angle);
                tf.scale = scale.extend(1.0);
            }
        };
        let bone = |a: Vec2, b: Vec2| (b - a).to_angle() + FRAC_PI_2;
        for (i, (thigh, shin, boot)) in [(FRONT_THIGH, FRONT_SHIN, FRONT_BOOT), (BACK_THIGH, BACK_SHIN, BACK_BOOT)].into_iter().enumerate() {
            place(&mut parts, thigh, hips[i], bone(hips[i], knees[i]), Vec2::ONE);
            place(&mut parts, shin, knees[i], bone(knees[i], ankles[i]), Vec2::ONE);
            place(&mut parts, boot, ankles[i], boot_angles[i], Vec2::ONE);
        }
        for (i, (upper, fore, hand)) in [(FRONT_UPPER, FRONT_FORE, FRONT_HAND), (BACK_UPPER, BACK_FORE, BACK_HAND)].into_iter().enumerate() {
            place(&mut parts, upper, shoulders[i], bone(shoulders[i], elbows[i]), Vec2::ONE);
            place(&mut parts, fore, elbows[i], bone(elbows[i], hands[i]), Vec2::ONE);
            place(&mut parts, hand, hands[i], bone(elbows[i], hands[i]), Vec2::ONE);
        }
        place(&mut parts, TORSO, hip, lean, Vec2::ONE);
        let knife = rig.swing > 0.3 && rig.knife && clips::KNIFE.sample(rig.swing_p).item > 0;
        let round = if matches!(rig.weapon.0, WeaponKind::GrenadeLauncher | WeaponKind::Rocket) { ROUND_ITEM } else { SHELL_ITEM };
        let item = if knife { Some(KNIFE_ITEM) } else { (load == Load::Round).then_some(round) };
        let in_hand = s.holding.map(|kind| kind as usize).or(item);
        if let Some(key) = in_hand
            && key != rig.in_hand
        {
            rig.in_hand = key;
            if let Ok(mut mesh) = meshes.get_mut(ids[NADE]) {
                mesh.0 = art.in_hand[key].clone();
            }
        }
        place(&mut parts, NADE, hands[1] + vec2(0.0, 1.5), if knife { (hands[1] - elbows[1]).to_angle() } else if item.is_some() { gun_angle + FRAC_PI_2 } else { 0.3 }, Vec2::splat(in_hand.is_some() as u8 as f32));
        let mirror = vec2(if head_back { -1.0 } else { 1.0 }, 1.0);
        place(&mut parts, HEAD, neck, head_angle, HEAD_SCALE * mirror);
        let gun_scale = vec2(lerp(1.0, 0.6, rig.tuck), 1.0);
        let mag_at = if matches!(load, Load::Old | Load::New) { hands[1] - gun_dir.rotate(spec.well) } else { gun };
        place(&mut parts, MAG, mag_at, gun_angle, gun_scale * !matches!(load, Load::Gone | Load::Round) as u8 as f32);
        let dropped = load == Load::Gone && was != Load::Gone;
        let let_go = if was == Load::Old { hands[1] } else { on_gun(spec.well) };
        place(&mut parts, GUN, gun, gun_angle, gun_scale);
        place(&mut parts, BOLT, on_gun(bolt_back * gun_scale), gun_angle, gun_scale);
        // On the back the gun is behind the body.
        let behind = stowed > 0.5 || (draw_w > 0.0 && long && draw_q < 0.4);
        for part in [MAG, GUN, BOLT] {
            if let Ok(mut tf) = parts.get_mut(ids[part]) {
                tf.translation.z = depth(part) - if behind { depth(MAG) - depth(BACK_THIGH) + 0.03 } else { 0.0 };
            }
        }
        // The signalling arm passes in front of the chest and the face.
        for part in [BACK_UPPER, BACK_FORE, BACK_HAND] {
            if let Ok(mut tf) = parts.get_mut(ids[part]) {
                tf.translation.z = if rig.signal_w > 0.2 { depth(FRONT_HAND) + 0.004 } else { depth(part) };
            }
        }
        let spare = s.has_primary() && rig.weapon.0 != s.weapon.kind;
        place(&mut parts, SLING, shoulder + rot.rotate(SLUNG.0), SLUNG.1 + lean + rig.sling_angle, Vec2::splat(spare as u8 as f32));
        place(&mut parts, SHADOW, vec2(hip.x, 0.0), slope.atan(), vec2(1.0 - 0.5 * c + 1.4 * p, 1.0) * (1.0 - rig.air));

        let slot = if s.id == me.0 { 32 } else { slot % 32 };
        // A turn is an instant mirror. Easing the width through zero showed the soldier as a flat cutout.
        let face = if spinning { rig.spin_face } else { f };
        let scale = vec2(face * (1.0 + 0.05 * rig.squash), 1.0 - 0.06 * rig.squash);
        let turn = Vec2::from_angle(turn_angle);
        let pivot = vec2(0.0, 15.0);
        let origin = pos + pivot - turn.rotate(pivot) + vec2(0.0, 3.0 * (spin * PI).sin() + rig.step);
        root.translation = origin.extend(z::SOLDIERS + slot as f32 * 0.24);
        root.rotation = Quat::from_rotation_z(turn_angle);
        root.scale = scale.extend(1.0);
        if let Some(tag) = rig.tag {
            if let Ok(mut tf) = parts.get_mut(tag) {
                // The name stays upright over the head while the body turns.
                let at = (vec2(0.0, TAG_HEIGHT) - pivot).rotate(vec2(turn.x, -turn.y)) + pivot;
                tf.translation = (at / scale).extend(TAG_Z);
                tf.rotation = Quat::from_rotation_z(-turn_angle * f);
                tf.scale = (1.0 / scale).extend(1.0);
            }
        }

        let w = |v: Vec2| origin + turn.rotate(v * scale);
        let local = |v: Vec2| vec2(turn.x, -turn.y).rotate(v - origin) / scale;
        // Most guns throw the case out at once, a pump or a bolt when it is drawn, and the ones that break open keep them.
        let count = match rig.weapon.0 {
            WeaponKind::Shotgun | WeaponKind::Sniper => (rig.fired && action > 0.85) as u8,
            WeaponKind::SawnOff => 2 * broke as u8,
            WeaponKind::Revolver | WeaponKind::GrenadeLauncher => 6 * broke as u8,
            WeaponKind::Rocket => 0,
            _ => rig.fired as u8,
        };
        if count > 0 {
            rig.fired = false;
            let throw = if broke { vec2(-0.6, 0.35) } else { vec2(-0.42, 1.0) };
            cases.write(Eject { at: w(on_gun(spec.port)), vel: s.vel * 0.6 + (gun_dir.rotate(throw) * vec2(f, 1.0)) * if broke { 60.0 } else { 210.0 }, kind: rig.weapon.0, count });
        }
        if dropped && let Some(mesh) = gun_art.loose_mag(&mut made, rig.weapon.0, rig.weapon.2) {
            commands.spawn((
                Fallen { vel: s.vel * 0.6 + vec2(f * 26.0, -30.0), spin: -f * 4.0, age: 0.0 },
                Mesh2d(mesh),
                MeshMaterial2d(art.lit.clone()),
                Transform::from_translation(w(let_go).extend(z::SOLDIERS - 1.2)).with_rotation(Quat::from_rotation_z(gun_angle * f)).with_scale(vec3(f, 1.0, 1.0)),
            ));
        }
        let head_dir = Vec2::from_angle(head_angle) * HEAD_SCALE;
        let on_head = |v: Vec2| neck + head_dir.rotate(v * mirror);
        let wind = vec2(weather.wind * 55.0 + 26.0 * (t * 2.3 + pos.x * 0.01).sin(), 40.0 * (t * 5.1 + s.id as f32).sin());
        let knot = w(on_head(SCARF_KNOT));
        let crown = w(on_head(hat_crown(rig.role)));
        let droop = w(on_head(hat_crown(rig.role) + HAT_REST)) - crown;
        let hang = vec2(-0.35 * f, -1.0).normalize() * SCARF_LENGTH;
        let belt = w(hip + rot.rotate(vec2(-3.6, 1.6)));
        let strap = w(shoulder);
        let sling_rest = w(shoulder + rot.rotate(vec2(-3.0, -16.0))) - strap;
        if fresh {
            rig.cloth = [knot + hang, knot + hang * 2.0, crown + droop].map(|at| Swing { at, vel: Vec2::ZERO });
            rig.canteen = Swing { at: belt - Vec2::Y * CANTEEN_LENGTH, vel: Vec2::ZERO };
            rig.sling = Swing { at: strap + sling_rest, vel: Vec2::ZERO };
        }
        rig.cloth[0].step(knot, hang, 0.0, wind, dt);
        let middle = rig.cloth[0].at;
        rig.cloth[1].step(middle, hang, 0.0, wind * 1.3, dt);
        rig.cloth[2].step(crown, droop, 260.0, wind, dt);
        // Heavy things swing slower than cloth and care little about the wind.
        rig.canteen.step(belt, Vec2::NEG_Y * CANTEEN_LENGTH, 0.0, s.vel * 0.7, dt);
        rig.sling.step(strap, sling_rest, 150.0, s.vel * 0.85, dt);
        rig.sling_angle = (sling_rest.angle_to(rig.sling.at - strap) * f).clamp(-0.4, 0.4);
        let (hook, low) = (local(belt), local(rig.canteen.at));
        place(&mut parts, CANTEEN, hook, bone(hook, low), Vec2::ONE);
        for (part, from, to) in [(SCARF, knot, middle), (SCARF_END, middle, rig.cloth[1].at), (HAT_TIP, crown, rig.cloth[2].at)] {
            let (from, to) = (local(from), local(to));
            place(&mut parts, part, from, bone(from, to), Vec2::splat(if part == HAT_TIP { HEAD_SCALE } else { 1.0 }));
        }
        *frame = moves::Frame {
            shown: true,
            fresh,
            face,
            origin,
            turn: turn_angle,
            scale,
            vel: s.vel,
            grounded: s.grounded,
            prone: p,
            neck,
            head_angle,
            head_back,
            hip,
            lean,
            shoulders,
            elbows,
            hands,
            hips,
            knees,
            ankles,
            gun,
            gun_angle,
            aim: s.aim_angle,
            shot_age: rig.shot_age,
            fear: rig.react.fear(),
            breath: rig.toll.breath(),
            cold: rig.toll.cold(),
            wet: frame.wet,
            role: rig.role,
            paint: rig.paint.clone(),
        };
        *pose = SoldierPose {
            facing: f,
            head: w(neck + Vec2::from_angle(head_angle).rotate(vec2(0.6, 6.0))),
            neck: w(neck),
            hips: w(hip),
            shoulders: shoulders.map(w),
            elbows: elbows.map(w),
            hands: hands.map(w),
            knees: knees.map(w),
            feet: ankles.map(w),
            gun: w(gun),
            gun_angle: vec2(gun_dir.x * f, gun_dir.y).to_angle() + turn_angle,
        };
    }
}

/// A soldier who stands at ease for a picture, with the gun held low across the body.
#[derive(Component)]
pub struct Figure {
    parts: [Entity; PARTS],
    gun: Gun,
}

/// Spawns a `Figure` at the origin: feet at 0, about 50 units high, looking to the right. `pose_figures` moves its parts, and the
/// caller owns the root's transform. `role` is 0 for the red team and 1 for the blue one.
#[allow(clippy::too_many_arguments)]
pub fn figure(
    commands: &mut Commands,
    layer: RenderLayers,
    wardrobe: &mut Wardrobe,
    guns: &mut GunArt,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<SoldierMaterial>,
    art: &SoldierArt,
    look: &Look,
    role: usize,
    gun: Gun,
) -> Entity {
    let team = wardrobe.outfit(meshes, role, look);
    let shaded = SoldierMaterial { tint: LinearRgba::new(0.85, 0.85, 0.95, STUDIO_RIM), ..SoldierMaterial::studio() };
    let paint = [materials.add(SoldierMaterial::studio()), materials.add(shaded)];
    let drawn = [guns.mag(meshes, gun.0, gun.2), guns.body(meshes, gun, false), guns.bolt(meshes, gun.0, gun.2)];
    let root = commands.spawn((Transform::default(), Visibility::default(), layer.clone())).id();
    let parts = std::array::from_fn(|i| {
        let mesh = match i {
            BACK_THIGH | FRONT_THIGH => &team.thigh,
            BACK_SHIN | FRONT_SHIN => &team.shin,
            BACK_BOOT | FRONT_BOOT => &art.boot,
            BACK_UPPER | FRONT_UPPER => &team.upper_arm,
            BACK_FORE | FRONT_FORE => &team.forearm,
            BACK_HAND | FRONT_HAND => &art.hand,
            TORSO => &team.torso,
            HEAD => &team.head,
            CANTEEN => &art.canteen,
            MAG => &drawn[0],
            GUN => &drawn[1],
            BOLT => &drawn[2],
            // The room has its own shadows, and nothing hangs loose indoors.
            _ => return Entity::PLACEHOLDER,
        };
        let far = matches!(i, BACK_THIGH | BACK_SHIN | BACK_BOOT | BACK_UPPER | BACK_FORE | BACK_HAND);
        commands.spawn((Mesh2d(mesh.clone()), MeshMaterial2d(paint[usize::from(far)].clone()), Transform::from_xyz(0.0, 0.0, depth(i)), layer.clone(), ChildOf(root))).id()
    });
    commands.entity(root).insert(Figure { parts, gun });
    root
}

/// Breath, weight that goes from one leg to the other, a look around now and then.
pub fn pose_figures(time: Res<Time>, figures: Query<&Figure>, mut parts: Query<&mut Transform>) {
    let t = time.elapsed_secs();
    for figure in &figures {
        let breath = (t * 1.7).sin();
        let shift = (t * 0.42).sin() + 0.35 * (t * 0.97).sin();
        // A slow look up the road, a glance down at the gun, then back.
        let cycle = t % 11.0;
        let look = 0.24 * bump(cycle, 1.0, 4.4) - 0.34 * bump(cycle, 6.0, 8.8);
        let hip = vec2(0.5 * shift, 22.6 + 0.12 * breath - 0.25 * shift.abs());
        let ankles = [vec2(5.2, 1.5), vec2(-4.6, 1.5)];
        let hips = [hip + vec2(0.6, 0.0), hip + vec2(-0.6, 0.3)];
        let lean = 0.02 + 0.012 * breath - 0.02 * shift;
        let rot = Vec2::from_angle(lean);
        let shoulder = hip + rot.rotate(vec2(-0.5, 8.0 + 0.2 * breath));
        let neck = hip + rot.rotate(vec2(0.0, 10.5 + 0.2 * breath));
        let spec = guns::spec(figure.gun.0, figure.gun.1);
        let long = !figure.gun.0.is_secondary() || figure.gun.0 == WeaponKind::Rocket;
        let (at, angle) = if long { (vec2(-1.2, -5.0), -0.5) } else { (vec2(5.0, -8.6), -0.72) };
        let angle = angle + 0.014 * breath + 0.05 * bump(cycle, 6.0, 8.8);
        let (gun, dir) = (shoulder + at, Vec2::from_angle(angle));
        let shoulders = [shoulder + vec2(0.4, 0.0), shoulder + vec2(-0.4, 0.4)];
        let hands = [spec.grip, spec.fore].map(|p| gun + dir.rotate(p));
        let hands = [0, 1].map(|i| reach_to(shoulders[i], hands[i], UPPER_ARM + FOREARM));
        let mut place = |i: usize, at: Vec2, angle: f32, scale: f32| {
            if let Ok(mut tf) = parts.get_mut(figure.parts[i]) {
                (tf.translation.x, tf.translation.y) = (at.x, at.y);
                tf.rotation = Quat::from_rotation_z(angle);
                tf.scale = Vec3::new(scale, scale, 1.0);
            }
        };
        let bone = |a: Vec2, b: Vec2| (b - a).to_angle() + FRAC_PI_2;
        for (i, [thigh, shin, boot, upper, fore, hand]) in [[FRONT_THIGH, FRONT_SHIN, FRONT_BOOT, FRONT_UPPER, FRONT_FORE, FRONT_HAND], [BACK_THIGH, BACK_SHIN, BACK_BOOT, BACK_UPPER, BACK_FORE, BACK_HAND]].into_iter().enumerate() {
            let ankle = reach_to(hips[i], ankles[i], THIGH + SHIN);
            let knee = ik(hips[i], ankle, THIGH, SHIN, 1.0);
            let elbow = ik(shoulders[i], hands[i], UPPER_ARM, FOREARM, -1.0);
            place(thigh, hips[i], bone(hips[i], knee), 1.0);
            place(shin, knee, bone(knee, ankle), 1.0);
            place(boot, ankle, 0.0, 1.0);
            place(upper, shoulders[i], bone(shoulders[i], elbow), 1.0);
            place(fore, elbow, bone(elbow, hands[i]), 1.0);
            place(hand, hands[i], bone(elbow, hands[i]), 1.0);
        }
        place(TORSO, hip, lean, 1.0);
        place(HEAD, neck, lean * 0.5 + look, HEAD_SCALE);
        place(CANTEEN, hip + rot.rotate(vec2(-3.6, 1.6)), 0.03 * (t * 1.1).sin(), 1.0);
        for part in [MAG, GUN, BOLT] {
            place(part, gun, angle, 1.0);
        }
    }
}

/// Where the free hand is in a hand signal, from the shoulder.
fn signal_hand(signal: Signal, age: f32, aim: f32) -> Vec2 {
    match signal {
        Signal::None => vec2(10.0, -4.0),
        // A big wave over the head, from behind to in front.
        Signal::Come => {
            let swing = 0.5 - 0.5 * (age * 9.0).cos();
            Vec2::from_angle(lerp(1.5, 0.3, swing)) * 21.0
        }
        Signal::Halt => vec2(10.0, 17.5 + 2.0 * (-age * 8.0).exp()),
        // Out straight, with a second jab.
        Signal::Point => Vec2::from_angle(aim * 0.7 + 0.28) * (21.0 - 5.0 * bump(age, 0.55, 0.95)),
        Signal::Down => vec2(17.0, 5.0 + 6.0 * (age * 8.0).cos()),
        Signal::Yes => vec2(13.5, 13.0 + 2.0 * bump(age, 0.2, 0.6)),
    }
}

/// Barrel heat of one shot.
fn warms(kind: WeaponKind) -> f32 {
    match kind {
        WeaponKind::Rifle | WeaponKind::Aug => 0.022,
        WeaponKind::Ak => 0.028,
        WeaponKind::Lmg => 0.021,
        WeaponKind::Smg | WeaponKind::Vector | WeaponKind::MachinePistol | WeaponKind::Minigun => 0.013,
        WeaponKind::Shotgun | WeaponKind::SawnOff | WeaponKind::Dmr => 0.06,
        _ => 0.0,
    }
}

/// One step of a damped spring that pulls `v.x` to 0. `v.y` is its speed.
fn spring(v: &mut Vec2, rate: f32, damping: f32, dt: f32) {
    v.y -= (v.x * rate * rate + v.y * rate * damping) * dt;
    v.x += v.y * dt;
}

/// How far through its stroke the bolt, slide or pump is, 0 closed to 1 fully back.
/// The shotgun's pump and the sniper's bolt wait for the hand. The others cycle at once, and most stay back on an empty magazine.
fn bolt(gun: &kickback_sim::WeaponState, shot_age: f32) -> f32 {
    let stroke = |start: f32, back: f32, hold: f32, close: f32| {
        let t = shot_age - start;
        smooth(t / back) * (1.0 - smooth((t - back - hold) / close))
    };
    match gun.kind {
        WeaponKind::Shotgun => stroke(0.2, 0.13, 0.03, 0.16),
        WeaponKind::Sniper => stroke(0.32, 0.2, 0.08, 0.24),
        WeaponKind::Revolver => 1.0 - smooth(shot_age / 0.25),
        WeaponKind::Ak | WeaponKind::Lmg => stroke(0.0, 0.015, 0.0, 0.055),
        _ => {
            let locked = gun.ammo == 0 && (gun.reload_left <= 0.0 || gun.reload_left > gun.reload_seconds() * 0.1);
            if locked { 1.0 } else { stroke(0.0, 0.015, 0.0, 0.055) }
        }
    }
}

/// Ankle offset, boot angle and load (0..1) of one leg at gait phase `t`.
/// In stance the foot slides back exactly as far as the body moves.
fn gait(t: f32, reach: f32, stance: f32, lift: f32) -> (Vec2, f32, f32) {
    if t < stance {
        let u = t / stance;
        let angle = 0.25 * (1.0 - u).powi(3) - 0.45 * u.powi(3);
        (vec2(reach - 2.0 * reach * u, 1.5), angle, (u * PI).sin())
    } else {
        let u = (t - stance) / (1.0 - stance);
        // The heel kicks up behind first, then the knee drives the foot forward.
        let x = -reach + 2.0 * reach * smooth(u).powf(1.6);
        (vec2(x, 1.5 + lift * (u.powf(0.6) * PI).sin()), lerp(-0.9, 0.2, u), 0.0)
    }
}

/// Two-bone IK: the middle joint for a chain from `a` to `b`. `bend` picks the side.
/// 0 outside `a..b`, rising to 1 in the middle and back.
fn bump(t: f32, a: f32, b: f32) -> f32 {
    let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
    (u * PI).sin().powi(2)
}

pub(crate) fn ik(a: Vec2, b: Vec2, l1: f32, l2: f32, bend: f32) -> Vec2 {
    let d = b - a;
    let len = d.length().clamp(0.01, l1 + l2 - 0.01);
    let dir = d.normalize_or(Vec2::NEG_Y);
    let x = (l1 * l1 - l2 * l2 + len * len) / (2.0 * len);
    let h = (l1 * l1 - x * x).max(0.0).sqrt();
    a + dir * x + dir.perp() * h * bend
}

fn reach_to(a: Vec2, b: Vec2, max: f32) -> Vec2 {
    a + (b - a).clamp_length_max(max - 0.02)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

// ---- Art: every part is a vertex-coloured mesh built here.

#[derive(Default, Clone)]
pub(crate) struct Shape {
    pos: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    /// Outward on the outline, toward the camera inside, for the rim light.
    nrm: Vec<[f32; 3]>,
    idx: Vec<u32>,
}

impl Shape {
    /// A convex (or star-shaped) polygon, fanned from its centre.
    pub(crate) fn fill(&mut self, pts: &[Vec2], shade: impl Fn(Vec2) -> LinearRgba) {
        let c = pts.iter().copied().sum::<Vec2>() / pts.len() as f32;
        let base = self.pos.len() as u32;
        self.pos.push([c.x, c.y, 0.0]);
        self.col.push(shade(c).to_f32_array());
        self.nrm.push([0.0, 0.0, 1.0]);
        let outward = grow(pts, 1.0);
        for (p, o) in pts.iter().zip(&outward) {
            self.pos.push([p.x, p.y, 0.0]);
            self.col.push(shade(*p).to_f32_array());
            let d = (*o - *p).normalize_or(Vec2::Y);
            self.nrm.push([d.x, d.y, 0.0]);
        }
        let n = pts.len() as u32;
        for i in 0..n {
            self.idx.extend([base, base + 1 + i, base + 1 + (i + 1) % n]);
        }
    }

    /// The polygon over a thin outline in its own darkest shade, not black, which looked like a cartoon.
    pub(crate) fn inked(&mut self, pts: &[Vec2], shade: impl Fn(Vec2) -> LinearRgba) {
        self.fill(&grow(pts, 0.4), |p| tone(shade(p), 0.28));
        self.fill(pts, shade);
    }

    /// `other` on top of this shape, turned by `angle` and moved to `at`.
    pub(crate) fn join(mut self, other: &Shape, at: Vec2, angle: f32) -> Shape {
        let turn = Vec2::from_angle(angle);
        let base = self.pos.len() as u32;
        self.pos.extend(other.pos.iter().map(|p| {
            let p = at + turn.rotate(vec2(p[0], p[1]));
            [p.x, p.y, 0.0]
        }));
        self.nrm.extend(other.nrm.iter().map(|n| {
            let d = turn.rotate(vec2(n[0], n[1]));
            [d.x, d.y, n[2]]
        }));
        self.col.extend(&other.col);
        self.idx.extend(other.idx.iter().map(|i| base + i));
        self
    }

    /// Prints convex `motifs` on what is drawn so far. Each is cut to the triangles under it, so it ends where they end and keeps
    /// the order they are drawn in. `ink` gets the key of the motif and the colour under it, and gives the new one or none.
    pub(crate) fn print(&mut self, motifs: &[(usize, Vec<Vec2>)], ink: impl Fn(usize, LinearRgba) -> Option<LinearRgba>) {
        let bounds = |pts: &[Vec2]| pts.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let boxes: Vec<(Vec2, Vec2)> = motifs.iter().map(|m| bounds(&m.1)).collect();
        for tri in std::mem::take(&mut self.idx).chunks_exact(3) {
            self.idx.extend(tri);
            let ids = [0, 1, 2].map(|i| tri[i] as usize);
            let at = ids.map(|i| vec2(self.pos[i][0], self.pos[i][1]));
            let area = (at[1] - at[0]).perp_dot(at[2] - at[0]);
            if area.abs() < 1e-3 {
                continue;
            }
            let (lo, hi) = bounds(&at);
            for ((key, motif), (from, to)) in motifs.iter().zip(&boxes) {
                if from.x >= hi.x || from.y >= hi.y || to.x <= lo.x || to.y <= lo.y {
                    continue;
                }
                let cut = clip(motif, &at, area.signum());
                if cut.len() < 3 {
                    continue;
                }
                let shares = |p: Vec2| {
                    let (b, c) = ((p - at[0]).perp_dot(at[2] - at[0]) / area, (at[1] - at[0]).perp_dot(p - at[0]) / area);
                    [1.0 - b - c, b, c]
                };
                let blend = |p: Vec2, of: &dyn Fn(usize) -> Vec4| shares(p).into_iter().zip(ids).map(|(share, i)| of(i) * share).sum::<Vec4>();
                let Some(colours) = cut.iter().map(|&p| ink(*key, LinearRgba::from_vec4(blend(p, &|i| Vec4::from_array(self.col[i]))))).collect::<Option<Vec<_>>>() else { continue };
                let normals: Vec<Vec3> = cut.iter().map(|&p| blend(p, &|i| Vec3::from_array(self.nrm[i]).extend(0.0)).truncate()).collect();
                let base = self.pos.len() as u32;
                for ((p, c), n) in cut.iter().zip(colours).zip(normals) {
                    self.pos.push([p.x, p.y, 0.0]);
                    self.col.push(c.to_f32_array());
                    self.nrm.push(n.to_array());
                }
                self.idx.extend((1..cut.len() as u32 - 1).flat_map(|i| [base, base + i, base + i + 1]));
            }
        }
    }

    /// Gives each point a new colour from its place, its old colour and whether it lies on the outline of its piece.
    pub(crate) fn recolour(&mut self, paint: impl Fn(Vec2, LinearRgba, bool) -> LinearRgba) {
        for ((p, c), n) in self.pos.iter().zip(&mut self.col).zip(&self.nrm) {
            *c = paint(vec2(p[0], p[1]), LinearRgba::from_f32_array(*c), n[2] == 0.0).to_f32_array();
        }
    }

    pub(crate) fn bounds(&self) -> (Vec2, Vec2) {
        self.pos.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| (lo.min(vec2(p[0], p[1])), hi.max(vec2(p[0], p[1]))))
    }

    pub(crate) fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

pub(crate) fn grow(pts: &[Vec2], w: f32) -> Vec<Vec2> {
    let n = pts.len();
    let area: f32 = (0..n).map(|i| pts[i].perp_dot(pts[(i + 1) % n])).sum();
    let out = |d: Vec2| (vec2(d.y, -d.x) * area.signum()).normalize_or_zero();
    (0..n)
        .map(|i| {
            let n1 = out(pts[i] - pts[(i + n - 1) % n]);
            let n2 = out(pts[(i + 1) % n] - pts[i]);
            let m = (n1 + n2).normalize_or(n2);
            pts[i] + m * w / m.dot(if n1 == Vec2::ZERO { n2 } else { n1 }).max(0.5)
        })
        .collect()
}

/// The part of `pts` inside a triangle, whose corners turn the way `turn` says.
fn clip(pts: &[Vec2], tri: &[Vec2; 3], turn: f32) -> Vec<Vec2> {
    let mut out = pts.to_vec();
    for i in 0..3 {
        let (a, edge) = (tri[i], tri[(i + 1) % 3] - tri[i]);
        let inside = |p: Vec2| edge.perp_dot(p - a) * turn;
        let from = std::mem::take(&mut out);
        for (j, &p) in from.iter().enumerate() {
            let q = from[(j + 1) % from.len()];
            let (dp, dq) = (inside(p), inside(q));
            if dp >= 0.0 {
                out.push(p);
            }
            if (dp > 0.0 && dq < 0.0) || (dp < 0.0 && dq > 0.0) {
                out.push(p.lerp(q, dp / (dp - dq)));
            }
        }
    }
    out
}

pub(crate) fn arc(c: Vec2, r: f32, a0: f32, a1: f32, n: usize) -> Vec<Vec2> {
    (0..=n).map(|i| c + Vec2::from_angle(lerp(a0, a1, i as f32 / n as f32)) * r).collect()
}

/// Rounded limb hanging from (0, 0) down to (0, -len).
pub(crate) fn capsule(r0: f32, r1: f32, len: f32) -> Vec<Vec2> {
    let mut p = arc(Vec2::ZERO, r0, 0.0, PI, 8);
    p.extend(arc(vec2(0.0, -len), r1, PI, TAU, 8));
    p
}

pub(crate) fn rrect(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Vec<Vec2> {
    [(x1 - r, y1 - r, 0.0), (x0 + r, y1 - r, FRAC_PI_2), (x0 + r, y0 + r, PI), (x1 - r, y0 + r, PI + FRAC_PI_2)]
        .into_iter()
        .flat_map(|(x, y, a)| arc(vec2(x, y), r, a, a + FRAC_PI_2, 3))
        .collect()
}

pub(crate) fn poly(p: &[(f32, f32)]) -> Vec<Vec2> {
    p.iter().map(|&(x, y)| vec2(x, y)).collect()
}

pub(crate) fn rgb(r: f32, g: f32, b: f32) -> LinearRgba {
    Color::srgb(r, g, b).into()
}

pub(crate) fn tone(c: LinearRgba, f: f32) -> LinearRgba {
    LinearRgba::new(c.red * f, c.green * f, c.blue * f, c.alpha)
}

pub(crate) fn flat(c: LinearRgba) -> impl Fn(Vec2) -> LinearRgba {
    move |_| c
}

/// Lit from above: dark at `y0`, light at `y1`.
pub(crate) fn vgrad(c: LinearRgba, y0: f32, y1: f32) -> impl Fn(Vec2) -> LinearRgba {
    move |p| tone(c, 0.72 + 0.45 * ((p.y - y0) / (y1 - y0)).clamp(0.0, 1.0))
}

/// Round limb: dark back edge, light front edge (front turns to top when the limb points forward).
pub(crate) fn side(c: LinearRgba, r: f32) -> impl Fn(Vec2) -> LinearRgba {
    move |p| tone(c, 0.7 + 0.5 * (p.x / r * 0.5 + 0.5).clamp(0.0, 1.0))
}

fn make_art(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut soldier_materials: ResMut<Assets<SoldierMaterial>>,
) {
    let metal = rgb(0.12, 0.12, 0.13);
    let mut add = |shape: Shape| meshes.add(shape.mesh());

    let mut boot = Shape::default();
    let boot_color = rgb(0.10, 0.09, 0.08);
    boot.inked(&rrect(-2.2, -0.5, 2.0, 3.4, 0.5), vgrad(boot_color, -1.5, 3.6));
    let foot = [(-2.4, -1.5), (5.6, -1.5), (6.0, -0.4), (5.5, 0.5), (4.0, 1.0), (2.0, 1.5), (-2.3, 1.4)];
    boot.inked(&poly(&foot), vgrad(boot_color, -1.5, 3.6));
    boot.fill(&rrect(-2.5, -1.6, 5.9, -0.8, 0.3), flat(rgb(0.05, 0.045, 0.04)));
    boot.fill(&rrect(-2.0, 2.5, 1.8, 3.2, 0.2), flat(rgb(0.16, 0.15, 0.12)));

    let mut hand = Shape::default();
    let glove = rgb(0.15, 0.13, 0.11);
    hand.inked(&arc(Vec2::ZERO, 1.7, 0.0, TAU, 10), side(glove, 1.7));
    hand.fill(&rrect(0.2, -1.2, 1.7, 0.7, 0.5), flat(tone(glove, 1.25)));

    let mut shadow = Shape::default();
    let ellipse: Vec<Vec2> = arc(Vec2::ZERO, 1.0, 0.0, TAU, 16).iter().map(|p| *p * vec2(11.0, 2.2)).collect();
    shadow.fill(&ellipse, |p| LinearRgba::new(0.0, 0.0, 0.0, if p == Vec2::ZERO { 0.5 } else { 0.0 }));

    let nade = |body: LinearRgba, band: LinearRgba, round: bool| {
        let mut n = Shape::default();
        if round {
            // A cast iron egg cut into a grid of squares, with a glint up top.
            let egg: Vec<Vec2> = arc(Vec2::ZERO, 1.0, 0.0, TAU, 18).iter().map(|p| *p * vec2(2.4, 2.9)).collect();
            n.inked(&egg, side(body, 2.4));
            for y in [-1.5, 0.0, 1.5] {
                let half = 2.4 * (1.0 - (y / 2.9f32).powi(2)).sqrt() - 0.25;
                n.fill(&rrect(-half, y - 0.14, half, y + 0.14, 0.05), flat(tone(body, 0.55)));
            }
            for x in [-1.1, 1.1] {
                let half = 2.9 * (1.0 - (x / 2.4f32).powi(2)).sqrt() - 0.3;
                n.fill(&rrect(x - 0.13, -half, x + 0.13, half, 0.05), flat(tone(body, 0.6)));
            }
            n.fill(&arc(vec2(-0.9, 1.3), 0.55, 0.0, TAU, 8), flat(tone(body, 1.9)));
        } else {
            // A sheet steel can: a lit side, the colour band, and vent holes in the lid.
            n.inked(&rrect(-1.9, -2.8, 1.9, 2.6, 0.6), side(body, 1.9));
            n.fill(&rrect(-1.5, -2.4, -0.9, 2.2, 0.3), flat(tone(body, 1.35)));
            n.fill(&rrect(-1.9, 0.2, 1.9, 1.2, 0.1), flat(band));
            for x in [-0.9, 0.0, 0.9] {
                n.fill(&arc(vec2(x, -2.1), 0.28, 0.0, TAU, 6), flat(tone(body, 0.4)));
            }
        }
        n.inked(&rrect(-1.0, 2.4, 1.0, 3.8, 0.3), flat(metal));
        n.fill(&poly(&[(0.8, 3.6), (1.8, 3.4), (2.6, -1.4), (2.0, -1.6)]), flat(tone(metal, 1.8)));
        n.fill(&arc(vec2(-1.6, 3.9), 0.9, 0.0, TAU, 8), flat(tone(metal, 2.4)));
        n
    };

    let mut knife = Shape::default();
    knife.inked(&poly(&[(-1.0, -0.8), (3.0, -0.8), (3.0, 0.9), (-1.0, 0.9)]), side(rgb(0.1, 0.1, 0.09), 1.0));
    knife.inked(&rrect(2.8, -1.3, 3.5, 1.4, 0.2), flat(metal));
    knife.inked(&poly(&[(3.5, -0.8), (9.5, -0.7), (11.2, 0.7), (3.5, 0.8)]), side(tone(metal, 6.0), 1.0));
    let mut canteen = Shape::default();
    canteen.fill(&rrect(-0.35, -2.4, 0.35, 0.4, 0.1), flat(rgb(0.12, 0.1, 0.07)));
    canteen.inked(&rrect(-1.9, -7.4, 1.9, -2.4, 1.3), side(rgb(0.27, 0.28, 0.19), 1.9));
    canteen.inked(&rrect(-0.7, -2.6, 0.7, -1.5, 0.2), flat(tone(metal, 1.4)));
    canteen.fill(&rrect(-1.9, -5.3, 1.9, -4.6, 0.1), flat(rgb(0.16, 0.14, 0.09)));

    let art = SoldierArt {
        in_hand: [
            add(nade(rgb(0.2, 0.23, 0.15), metal, true)),
            add(nade(rgb(0.5, 0.52, 0.53), rgb(0.85, 0.75, 0.2), false)),
            add(nade(rgb(0.27, 0.3, 0.27), rgb(0.75, 0.75, 0.72), false)),
            add(guns::shell()),
            add(guns::round()),
            add(knife),
        ],
        canteen: add(canteen),
        boot: add(boot),
        hand: add(hand),
        shadow: add(shadow),
        lit: soldier_materials.add(SoldierMaterial { tint: LinearRgba::WHITE, wet: Vec4::new(0.0, NONE, NONE, 0.0), lights: [Vec4::ZERO; 6], more: [Vec4::ZERO; 2] }),
        shade: soldier_materials.add(SoldierMaterial { tint: Color::srgba(0.6, 0.6, 0.65, 0.5).into(), wet: Vec4::new(0.0, NONE, NONE, 0.0), lights: [Vec4::ZERO; 6], more: [Vec4::ZERO; 2] }),
        shadow_material: materials.add(ColorMaterial::default()),
        mark: meshes.add(Triangle2d::new(vec2(-3.6, 2.4), vec2(0.0, -2.4), vec2(3.6, 2.4))),
        mark_colors: [Color::srgb(1.0, 0.42, 0.26), Color::srgb(0.42, 0.68, 1.0)].map(|c| materials.add(c)),
    };
    commands.insert_resource(art);
}
