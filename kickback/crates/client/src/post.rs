use bevy::asset::embedded_asset;
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::core_pipeline::{Core2d, Core2dSystems};
use bevy::ecs::schedule::{ScheduleConfigs, ScheduleLabel};
use bevy::ecs::system::BoxedSystem;
use bevy::math::vec4;
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::RenderApp;
use bevy::render::render_resource::ShaderType;
use bevy::shader::ShaderRef;
use kickback_sim::Event;
use kickback_sim::place::Place;
use kickback_sim::grenades::{SMOKE_GROW_SECONDS, SMOKE_RADIUS, SMOKE_SECONDS};

use crate::{LocalPlayer, Sim, SimEvent, Suppression, camera::MainCamera, graphics::Graphics, lighting::Heat, replay::Theater, weather::Daylight};

const DAMAGE_DECAY: f32 = 2.2;
const DEATH_RATE: f32 = 6.0;
/// Seconds the picture takes to open from black after a spawn.
const ARRIVE_SECONDS: f32 = 0.55;
const SMOKE_RATE: f32 = 4.0;
// Must match the sun in background.wesl.
const CAM_REF_Y: f32 = 200.0;
const SKY_PARALLAX: f32 = 0.03;
const SUN_Y: f32 = 455.0;
const DAY_SUN_RISE: f32 = 260.0;
/// Seconds the air shimmers over a blast.
const HEAT_SECONDS: f32 = 3.0;
const HEAT_RADIUS: f32 = 190.0;
/// Fires and hot barrels on screen that shimmer. Must match post.wesl.
const HAZE: usize = 6;
/// Points of the water line across the screen. Must match post.wesl.
const LINE: usize = 64;

/// Gameplay inputs for the screen pass.
#[derive(Resource, Default)]
pub struct PostFx {
    /// 0..1, fades after each hit.
    pub damage: f32,
    pub dead: f32,
    /// Toward the last attacker, on screen with y up.
    pub hit_dir: Vec2,
    /// 0 at a third of full health or more, 1 near death.
    pub low_health: f32,
    /// 0 outside smoke, 1 deep inside a cloud.
    pub smoke: f32,
    /// 1 at a spawn, fading: the picture opens from black.
    pub arrive: f32,
    film: f32,
    /// Recent blasts: world position and age.
    heat: Vec<(Vec2, f32, f32)>,
}

#[derive(Component, ExtractComponent, ShaderType, Clone, Copy, Default)]
#[extract_app(RenderApp)]
struct PostSettings {
    time: f32,
    damage: f32,
    dead: f32,
    low_health: f32,
    hit_dir: Vec2,
    smoke: f32,
    /// 1 on Ultra: god rays, lens streaks, heat haze, lens dirt and sharpening.
    cinematic: f32,
    /// The sun on screen, uv with y down.
    sun: Vec2,
    /// x / y of the screen.
    aspect: f32,
    /// See `Suppression`.
    pinned: f32,
    snap: f32,
    /// See `Daylight`.
    day: f32,
    night: f32,
    dawn: f32,
    arrive: f32,
    /// How strongly a replay film is graded, see `Look::drama`.
    film: f32,
    /// The film stock of the battlefield: shadow tint and contrast, highlight tint and saturation. See `mood`.
    shadows: Vec4,
    highlights: Vec4,
    /// Up to four hot spots: uv, radius in uv height, strength.
    heat: [Vec4; 4],
    /// Fires and hot barrels: uv, radius in uv height, strength.
    haze: [Vec4; HAZE],
    /// Two points each of the water line and of its far shore across the screen: uv heights.
    line: [Vec4; LINE / 2],
}

impl FullscreenMaterial for PostSettings {
    fn fragment_shader() -> ShaderRef {
        "embedded://kickback/post.wesl".into()
    }

    fn schedule() -> impl ScheduleLabel + Clone {
        Core2d
    }

    // After tonemapping, so the grade works on display colours in 0..1.
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(Core2dSystems::PostProcess).after(tonemapping)
    }
}

pub struct PostPlugin;

impl Plugin for PostPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "post.wesl");
        app.add_plugins(FullscreenMaterialPlugin::<PostSettings>::default())
            .init_resource::<PostFx>()
            .add_systems(Update, (update_fx, attach).chain())
            .add_systems(PostUpdate, sync);
    }
}

fn update_fx(
    mut fx: ResMut<PostFx>,
    mut events: MessageReader<SimEvent>,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    time: Res<Time>,
    theater: Res<Theater>,
) {
    let dt = time.delta_secs();
    fx.film = theater.now.as_ref().map_or(0.0, |f| f.look.drama);
    fx.damage = (fx.damage - DAMAGE_DECAY * dt).max(0.0);
    fx.arrive = (fx.arrive - dt / ARRIVE_SECONDS).max(0.0);
    for h in &mut fx.heat {
        h.1 += dt;
    }
    fx.heat.retain(|h| h.1 < HEAT_SECONDS);
    for SimEvent(event) in events.read() {
        match event {
            Event::Spawned { id, .. } if *id == me.0 => (fx.arrive, fx.dead, fx.damage) = (1.0, 0.0, 0.0),
            Event::Explosion { pos, .. } => fx.heat.push((*pos, 0.0, HEAT_RADIUS)),
            _ => {}
        }
        if let Event::Hit { victim, damage, dir, .. } = event
            && *victim == me.0
        {
            fx.damage = (fx.damage + (damage / 40.0).clamp(0.4, 1.0)).min(1.0);
            fx.hit_dir = -dir.normalize_or_zero();
        }
    }
    let dead = sim.0.round_over_in <= 0.0 && sim.0.soldier(me.0).is_some_and(|s| !s.alive);
    fx.low_health = sim.0.soldier(me.0).filter(|s| s.alive).map_or(0.0, |s| (1.0 - s.health / (kickback_sim::MAX_HEALTH * 0.35)).clamp(0.0, 1.0));
    let inside = sim.0.soldier(me.0).filter(|s| s.alive).map_or(0.0, |s| {
        let eye = s.head_center();
        sim.0.smokes.iter().fold(0.0f32, |most, smoke| {
            let age = SMOKE_SECONDS - smoke.left;
            let grow = 1.0 - (1.0 - (age / SMOKE_GROW_SECONDS).min(1.0)).powi(3);
            let radius = SMOKE_RADIUS * 0.85 * grow * (smoke.left / 1.5).min(1.0);
            let d = eye.distance(smoke.pos + Vec2::Y * 30.0 * grow);
            most.max(1.0 - ((d - radius * 0.45) / (radius * 0.55)).clamp(0.0, 1.0))
        })
    });
    fx.smoke = fx.smoke.lerp(inside, (SMOKE_RATE * dt).min(1.0));
    if theater.now.is_some() {
        // A film shows everybody from outside.
        (fx.dead, fx.low_health, fx.damage, fx.smoke, fx.arrive) = (0.0, 0.0, 0.0, 0.0, 0.0);
        return;
    }
    fx.dead = fx.dead.lerp(if dead { 1.0 } else { 0.0 }, (DEATH_RATE * dt).min(1.0));
}

fn attach(mut commands: Commands, cameras: Query<Entity, (With<MainCamera>, Without<PostSettings>)>) {
    for camera in &cameras {
        commands.entity(camera).insert(PostSettings::default());
    }
}

/// Tints and contrast that give each battlefield its own light at any hour.
fn mood(place: Place) -> (Vec4, Vec4) {
    match place {
        // Dry gold grass and long warm light.
        Place::Hill => (vec4(0.012, 0.004, -0.012, 0.3), vec4(0.03, 0.016, -0.03, 1.16)),
        // Teal streets, amber windows.
        Place::OldTown => (vec4(-0.02, 0.008, 0.02, 0.34), vec4(0.034, 0.01, -0.03, 1.18)),
        // Blue concrete, sodium lamps.
        Place::HighRise => (vec4(-0.02, -0.002, 0.026, 0.36), vec4(0.0, 0.006, 0.012, 1.02)),
        // Cold, drained mud.
        Place::Trenches => (vec4(-0.002, 0.006, -0.002, 0.28), vec4(0.014, 0.012, -0.012, 1.04)),
        // Lavender shade, candle light.
        Place::Village => (vec4(0.004, -0.003, 0.014, 0.3), vec4(0.034, 0.014, -0.022, 1.12)),
        // Straw and rust under a blue night.
        Place::Farm => (vec4(-0.016, 0.0, 0.022, 0.32), vec4(0.036, 0.014, -0.03, 1.14)),
    }
}

fn sync(
    fx: Res<PostFx>,
    sim: Res<Sim>,
    hot: Res<Heat>,
    sup: Res<Suppression>,
    water: Res<crate::surface::WaterLine>,
    time: Res<Time>,
    graphics: Res<Graphics>,
    daylight: Res<Daylight>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    mut settings: Query<&mut PostSettings>,
) {
    let (tf, projection) = *camera;
    let Projection::Orthographic(o) = projection else { return };
    let size = o.area.size().max(Vec2::ONE);
    let cam = tf.translation.truncate();
    let to_uv = |p: Vec2| Vec2::new(0.5 + p.x / size.x, 0.5 - p.y / size.y);
    let sun = Vec2::new(0.3 * size.x * 0.5, SUN_Y + DAY_SUN_RISE * (daylight.day + 0.55 * daylight.night / 0.62) - CAM_REF_Y - SKY_PARALLAX * (cam.y - CAM_REF_Y));
    let mut heat = [Vec4::ZERO; 4];
    for (slot, (pos, age, radius)) in heat.iter_mut().zip(fx.heat.iter().rev()) {
        let uv = to_uv(*pos - cam);
        *slot = Vec4::new(uv.x, uv.y, radius / size.y, 1.0 - age / HEAT_SECONDS);
    }
    let mut haze = [Vec4::ZERO; HAZE];
    if *graphics != Graphics::Low {
        let near = hot.0.iter().filter(|(p, _, _)| ((*p - cam).abs() * 2.0).cmplt(size + 200.0).all());
        for (slot, &(pos, radius, power)) in haze.iter_mut().zip(near) {
            let uv = to_uv(pos - cam);
            *slot = Vec4::new(uv.x, uv.y, radius / size.y, power);
        }
    }
    let line = std::array::from_fn(|i| {
        let at = |k: usize| {
            let l = water.at(cam.x + size.x * (k as f32 / (LINE - 1) as f32 - 0.5));
            [l.x, l.y].map(|y| 0.5 - (y - cam.y) / size.y)
        };
        let ([a, b], [c, d]) = (at(i * 2), at(i * 2 + 1));
        Vec4::new(a, b, c, d)
    });
    let (shadows, highlights) = mood(Place::of(sim.0.map.seed));
    for mut s in &mut settings {
        (s.shadows, s.highlights, s.haze, s.line) = (shadows, highlights, haze, line);
        s.cinematic = (*graphics == Graphics::Ultra) as u8 as f32;
        s.sun = to_uv(sun);
        s.aspect = size.x / size.y;
        s.heat = heat;
        s.time = time.elapsed_secs_wrapped();
        s.damage = fx.damage;
        s.dead = fx.dead;
        s.low_health = fx.low_health;
        s.hit_dir = fx.hit_dir;
        s.smoke = fx.smoke;
        s.pinned = sup.level;
        s.snap = sup.snap;
        s.day = daylight.day;
        s.night = daylight.night;
        s.dawn = daylight.dawn;
        s.arrive = fx.arrive;
        s.film = fx.film;
    }
}