//! The camera of everyone who only watches: spectators, and players who wait for their next life.

use bevy::{
    prelude::*,
    ui::{BackgroundGradient, ColorStop},
};
use kickback_sim::{Event, MAX_HEALTH, PlayerId, STAND_HEIGHT, Soldier, Team, World as SimWorld, collapse::Stage, rules};

use crate::{
    pad::Act,
    LocalPlayer, PrevPositions, Sim,
    camera::{self, FreeLook, MainCamera, ViewWidth},
    hud::{self, DIM, GOLD, INK, PANEL},
    lerp_pos,
    menu::MenuOpen,
    replay::{Fact, Theater},
};

/// The Director keeps a shot at least this long, and leaves it only for a fight this much hotter and this far off.
const SHOT_SECONDS: f32 = 3.5;
const HOTTER: f32 = 1.4;
const ELSEWHERE: f32 = 700.0;
/// Seconds in which a fight cools down to about a third.
const COOLING: f32 = 2.5;
/// The camera glides to anything closer than this and cuts to the rest.
const CUT: f32 = 1500.0;
/// Seconds the camera stays on the own body, and on a watched soldier who fell.
const DEATH_HOLD: f32 = 1.3;
const FALL_HOLD: f32 = 1.6;
/// How far the picture sits above what it shows, as a share of its width.
const FRAME_UP: f32 = 0.11;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// Finds the fights by itself.
    #[default]
    Director,
    /// Stays with one soldier.
    Follow,
    Free,
}

const MODES: [(Mode, KeyCode, &str, &str); 3] =
    [(Mode::Director, KeyCode::Digit1, "1", "DIRECTOR"), (Mode::Follow, KeyCode::Digit2, "2", "FOLLOW"), (Mode::Free, KeyCode::Digit3, "3", "FREE")];

#[derive(Resource, Default)]
pub struct Eye {
    /// What a spectator picked. A fallen player always follows a teammate.
    pub mode: Mode,
    /// Centre and view width, already smooth. `None` while the player has a life to look after.
    pub look: Option<(Vec2, f32)>,
    /// The soldier the camera follows now. For a fallen player only ever a teammate.
    pub watched: Option<PlayerId>,
}

pub struct SpectatePlugin;

impl Plugin for SpectatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Eye>().add_systems(PostStartup, spawn_panel).add_systems(Update, (spectate.before(camera::follow), panel).chain());
    }
}

/// Something worth a look, and how hot it still is.
struct Spark {
    at: Vec2,
    heat: f32,
}

struct Shot {
    at: Vec2,
    age: f32,
}

#[derive(Default)]
struct Rig {
    /// Centre and view width, and how fast they change.
    cam: Vec3,
    vel: Vec3,
    sparks: Vec<Spark>,
    shot: Option<Shot>,
    /// Look-ahead along the aim of the watched soldier.
    lead: Vec2,
    /// Seconds with this soldier, and seconds since he fell.
    steady: f32,
    lost: f32,
    dead_for: f32,
}

impl Rig {
    /// A critically damped spring: it starts and stops softly and never swings over.
    fn glide(&mut self, target: Vec3, rate: f32, dt: f32) {
        if self.cam.truncate().distance(target.truncate()) > CUT {
            (self.cam, self.vel) = (target, Vec3::ZERO);
            return;
        }
        let off = self.cam - target;
        let push = self.vel + off * rate;
        let fade = (-rate * dt).exp();
        self.cam = target + (off + push * dt) * fade;
        self.vel = (self.vel - push * rate * dt) * fade;
    }

    fn stir(&mut self, at: Vec2, heat: f32) {
        match self.sparks.iter_mut().find(|s| s.at.distance(at) < 250.0) {
            Some(s) => {
                s.heat += heat;
                s.at = s.at.lerp(at, heat / s.heat);
            }
            None => self.sparks.push(Spark { at, heat }),
        }
    }

    fn heat(&self, at: Vec2) -> f32 {
        self.sparks.iter().map(|s| s.heat * (1.0 - s.at.distance(at) / 900.0).max(0.0)).sum()
    }

    /// Where the battle is hottest, within `reach` of a place.
    fn hottest(&self, from: Vec2, reach: f32) -> Option<Vec2> {
        self.sparks.iter().map(|s| s.at).filter(|at| at.distance(from) < reach).max_by(|a, b| self.heat(*a).total_cmp(&self.heat(*b)))
    }

    fn feel(&mut self, w: &SimWorld, facts: &mut MessageReader<Fact>, dt: f32) {
        for s in &mut self.sparks {
            s.heat *= (-dt / COOLING).exp();
        }
        self.sparks.retain(|s| s.heat > 0.02);
        for Fact(event) in facts.read() {
            let found = match *event {
                Event::Shot { muzzle, .. } => Some((muzzle, 0.15)),
                Event::Hit { pos, .. } => Some((pos, 1.0)),
                Event::Struck { pos, .. } => Some((pos, 2.0)),
                Event::Killed { pos, .. } => Some((pos, 4.0)),
                Event::Explosion { pos, .. } => Some((pos, 2.5)),
                Event::Captured { fob, .. } => Some((w.map.fobs[fob as usize], 3.0)),
                _ => None,
            };
            if let Some((at, heat)) = found {
                self.stir(at, heat);
            }
        }
        let living = |team: Team| w.soldiers.iter().filter(move |s| s.alive && s.team == team);
        // The two enemies closest to each other: where the next fight starts, when all is quiet.
        let pair = living(Team::Red).flat_map(|a| living(Team::Blue).map(move |b| (a.pos, b.pos))).min_by(|a, b| a.0.distance(a.1).total_cmp(&b.0.distance(b.1)));
        if let Some((a, b)) = pair {
            self.stir(a.midpoint(b), 0.3 * dt);
        }
        for (k, &fob) in w.map.fobs.iter().enumerate() {
            let held = |team| living(team).any(|s| rules::fob_at(&w.map, s.pos) == Some(k));
            match (held(Team::Red), held(Team::Blue)) {
                (true, true) => self.stir(fob, 1.5 * dt),
                (false, false) => {}
                _ if w.territory[k].abs() < 1.0 => self.stir(fob, 0.8 * dt),
                _ => {}
            }
        }
        for r in w.map.structure.rooms.iter().filter(|r| matches!(r.stage, Stage::Sagging | Stage::Falling)) {
            self.stir(r.min.midpoint(r.max), 6.0 * dt);
        }
    }

    /// Picks the fight to show and frames it. `None` while there is nobody to show.
    fn direct(&mut self, w: &SimWorld, dt: f32) -> Option<Vec3> {
        let best = self.hottest(Vec2::ZERO, f32::MAX);
        let leave = |shot: &Shot, best: Vec2| shot.age > SHOT_SECONDS && best.distance(shot.at) > ELSEWHERE && self.heat(best) > self.heat(shot.at) * HOTTER;
        if let Some(best) = best
            && self.shot.as_ref().is_none_or(|s| leave(s, best))
        {
            self.shot = Some(Shot { at: best, age: 0.0 });
        }
        let near = self.shot.as_ref().and_then(|s| self.hottest(s.at, ELSEWHERE));
        let shot = self.shot.as_mut()?;
        shot.age += dt;
        if let Some(near) = near {
            shot.at.smooth_nudge(&near, 1.0, dt);
        }
        Some(frame(w, shot.at))
    }
}

/// The fight around `at`: its middle, a little ahead of where it moves, and wide enough for all in it.
/// Soldiers count less the farther off they are, so nobody makes the picture jump when he comes or goes.
fn frame(w: &SimWorld, at: Vec2) -> Vec3 {
    let group: Vec<(&Soldier, f32)> =
        w.soldiers.iter().filter(|s| s.alive).map(|s| (s, ((1000.0 - s.pos.distance(at)) / 500.0).clamp(0.0, 1.0))).filter(|g| g.1 > 0.0).collect();
    let total = 1.0 + group.iter().map(|g| g.1).sum::<f32>();
    let middle = (at + group.iter().map(|(s, k)| s.pos * *k).sum::<Vec2>()) / total;
    // Height fills the picture sooner than width.
    let spread = (group.iter().map(|(s, k)| ((s.pos - middle) * Vec2::new(1.0, 1.8)).length_squared() * k).sum::<f32>() / total).sqrt();
    let lead = group.iter().map(|(s, k)| s.vel.x * k).sum::<f32>() / total;
    let width = (1200.0 + spread * 2.2).min(2600.0);
    let x = (middle.x + (lead * 0.9).clamp(-250.0, 250.0)).clamp(width * 0.5, w.map.width - width * 0.5);
    Vec3::new(x, middle.y + STAND_HEIGHT * 0.5 + width * FRAME_UP * 0.7, width)
}

/// Moves the eye of a spectator, or of a player who waits for the next life.
#[allow(clippy::too_many_arguments)]
fn spectate(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Real>>,
    (prev, fixed): (Res<PrevPositions>, Res<Time<Fixed>>),
    (sim, me): (Res<Sim>, Res<LocalPlayer>),
    view: Res<ViewWidth>,
    (theater, menu): (Res<Theater>, Res<MenuOpen>),
    camera: Single<&Transform, With<MainCamera>>,
    mut facts: MessageReader<Fact>,
    mut eye: ResMut<Eye>,
    mut free: ResMut<FreeLook>,
    mut rig: Local<Rig>,
) {
    let dt = time.delta_secs().min(0.1);
    if theater.now.is_some() {
        rig.dead_for += dt;
        return;
    }
    let w = &sim.0;
    let spectator = w.spectator(me.0);
    let fallen = w.soldier(me.0).filter(|s| !s.alive);
    rig.dead_for = if fallen.is_some() { rig.dead_for + dt } else { 0.0 };
    if spectator.is_none() && rig.dead_for < DEATH_HOLD {
        (eye.look, eye.watched, free.0) = (None, None, None);
        *rig = Rig { dead_for: rig.dead_for, ..default() };
        facts.clear();
        return;
    }
    if eye.look.is_none() {
        rig.cam = camera.translation.truncate().extend(view.0);
    }

    let pressed = |k: KeyCode| !menu.0 && keys.just_pressed(k);
    let arrows = spectator.is_some() && eye.mode != Mode::Free;
    let right = pressed(KeyCode::KeyE) || arrows && pressed(KeyCode::ArrowRight);
    let left = pressed(KeyCode::KeyQ) || arrows && pressed(KeyCode::ArrowLeft);
    let step = right as isize - left as isize;
    if spectator.is_some() {
        if step != 0 {
            eye.mode = Mode::Follow;
        }
        if let Some(m) = MODES.iter().find(|m| pressed(m.1)) {
            eye.mode = m.0;
        }
        if !menu.0 && keys.any_pressed([KeyCode::KeyA, KeyCode::KeyD, KeyCode::KeyW, KeyCode::KeyS]) {
            eye.mode = Mode::Free;
        }
        rig.feel(w, &mut facts, dt);
    } else {
        facts.clear();
    }

    let mode = if spectator.is_some() { eye.mode } else { Mode::Follow };
    if mode != Mode::Director {
        rig.shot = None;
    }
    if mode != Mode::Follow {
        eye.watched = None;
    }
    match mode {
        Mode::Director => {
            if let Some(target) = rig.direct(w, dt) {
                rig.glide(target, 2.4, dt);
            }
        }
        Mode::Follow => {
            // The fallen see only what their own team sees.
            let ours = |s: &Soldier| fallen.is_none_or(|f| f.team == s.team);
            let now = eye.watched.and_then(|id| w.soldier(id)).filter(|s| ours(s));
            rig.lost = if now.is_some_and(|s| s.alive) { 0.0 } else { rig.lost + dt };
            let next = if step != 0 {
                let n = w.soldiers.len() as isize;
                let from = w.soldiers.iter().position(|s| now.is_some_and(|o| o.id == s.id)).unwrap_or(0) as isize;
                (1..=n).map(|k| &w.soldiers[(from + step * k).rem_euclid(n) as usize]).find(|s| s.alive && ours(s))
            } else if now.is_none() || rig.lost > FALL_HOLD {
                let from = now.map_or(rig.cam.truncate(), |s| s.pos);
                w.soldiers.iter().filter(|s| s.alive && ours(s)).min_by(|a, b| a.pos.distance(from).total_cmp(&b.pos.distance(from)))
            } else {
                now
            };
            let next = next.map(|s| s.id);
            if next != eye.watched {
                (rig.steady, rig.lost) = (0.0, 0.0);
                eye.watched = next;
            }
            // With no teammate left the own body stays in the picture.
            if let Some(s) = next.and_then(|id| w.soldier(id)).or(fallen) {
                let ahead = if s.alive { s.aim_dir() * Vec2::new(0.16, 0.1) * view.0 } else { Vec2::ZERO };
                rig.lead.smooth_nudge(&ahead, 3.0, dt);
                rig.steady += dt;
                let at = lerp_pos(&prev, s.id, s.pos, fixed.overstep_fraction()) + rig.lead + Vec2::Y * FRAME_UP * view.0;
                // Soft on the way to a new soldier, tight once there.
                let rate = 3.0 + 6.0 * (rig.steady / 1.5).min(1.0);
                rig.glide(at.extend(view.0), rate, dt);
            }
        }
        Mode::Free => {
            let axis = |plus: [KeyCode; 2], minus: [KeyCode; 2]| if menu.0 { 0.0 } else { keys.any_pressed(plus) as i8 as f32 - keys.any_pressed(minus) as i8 as f32 };
            let dir = Vec2::new(axis([KeyCode::KeyD, KeyCode::ArrowRight], [KeyCode::KeyA, KeyCode::ArrowLeft]), axis([KeyCode::KeyW, KeyCode::ArrowUp], [KeyCode::KeyS, KeyCode::ArrowDown]));
            let speed = view.0 * if keys.pressed(KeyCode::ShiftLeft) { 2.0 } else { 0.8 };
            rig.vel.smooth_nudge(&(dir * speed).extend(0.0), 5.0, dt);
            let at = (rig.cam + rig.vel * dt).truncate().clamp(Vec2::ZERO, Vec2::new(w.map.width, 4000.0));
            let mut width = rig.cam.z;
            width.smooth_nudge(&view.0, 6.0, dt);
            rig.cam = at.extend(width);
        }
    }
    eye.look = Some((rig.cam.truncate(), rig.cam.z));
    free.0 = spectator.map(|_| rig.cam.truncate());
}

#[derive(Component)]
struct Panel;
/// The health bar of the watched soldier.
#[derive(Component)]
struct Vital;

/// What the panel says. It is built again when this changes.
#[derive(PartialEq)]
struct Shown {
    /// `None` for a fallen player, who has no modes to pick from.
    mode: Option<Mode>,
    watched: Option<PlayerId>,
    name: String,
    gun: &'static str,
    color: Color,
}

fn spawn_panel(mut commands: Commands, root: Single<Entity, With<hud::HudRoot>>) {
    commands.spawn((
        ChildOf(*root),
        Panel,
        Node { position_type: PositionType::Absolute, width: percent(100), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..default() },
        Visibility::Hidden,
    ));
}

#[allow(clippy::type_complexity)]
fn panel(
    mut commands: Commands,
    (sim, me, eye, theater): (Res<Sim>, Res<LocalPlayer>, Res<Eye>, Res<Theater>),
    time: Res<Time<Real>>,
    panel: Single<(Entity, &mut Node, &mut Visibility), (With<Panel>, Without<Vital>)>,
    mut vital: Query<&mut Node, With<Vital>>,
    mut was: Local<Option<Shown>>,
    mut health: Local<f32>,
) {
    let w = &sim.0;
    let (entity, mut node, mut vis) = panel.into_inner();
    let mode = w.spectator(me.0).map(|_| eye.mode);
    let watched = eye.watched.and_then(|id| w.soldier(id));
    if theater.now.is_some() || eye.look.is_none() || mode.is_none() && watched.is_none() {
        vis.set_if_neq(Visibility::Hidden);
        return;
    }
    vis.set_if_neq(Visibility::Inherited);
    let share = watched.map_or(0.0, |s| (s.health / MAX_HEALTH).clamp(0.0, 1.0));
    let shown = Shown {
        mode,
        watched: watched.map(|s| s.id),
        name: watched.map_or(String::new(), |s| s.name.to_uppercase()),
        gun: watched.map_or("", |s| s.held().kind.stats().name),
        color: watched.map_or(INK, |s| hud::team_color(w, s.team)),
    };
    if was.as_ref().is_none_or(|o| o.watched != shown.watched) {
        *health = share;
    }
    health.smooth_nudge(&share, 10.0, time.delta_secs());
    if was.as_ref() == Some(&shown) {
        for mut bar in &mut vital {
            bar.width = percent(*health * 100.0);
        }
        return;
    }
    // A fallen player still has the own gun and health at the bottom.
    node.bottom = px(if mode.is_some() { 22 } else { 215 });
    let stops = vec![
        ColorStop::percent(PANEL.with_alpha(0.0), 0.0),
        ColorStop::percent(PANEL, 28.0),
        ColorStop::percent(PANEL, 72.0),
        ColorStop::percent(PANEL.with_alpha(0.0), 100.0),
    ];
    commands.entity(entity).despawn_children().with_children(|p| {
        p.spawn((
            Node {
                width: px(640),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(8),
                padding: UiRect::vertical(px(12)),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_right(stops)),
        ))
        .with_children(|p| {
            let row = || Node { align_items: AlignItems::Center, column_gap: px(8), ..default() };
            if shown.watched.is_some() {
                p.spawn(Node { column_gap: px(16), ..row() }).with_children(|p| {
                    p.spawn(crate::ui::key(Act::LastGun, 12.0, DIM));
                    p.spawn(hud::text(shown.name.clone(), 24.0, shown.color));
                    p.spawn(hud::caps(shown.gun.to_uppercase(), 12.0, DIM));
                    p.spawn(crate::ui::key(Act::Use, 12.0, DIM));
                });
                p.spawn(hud::bar(240.0, 4.0)).with_child((Vital, Node { width: percent(*health * 100.0), height: percent(100), ..default() }, BackgroundColor(shown.color)));
            } else if shown.mode == Some(Mode::Free) {
                p.spawn(row()).with_children(|p| {
                    for (key, what) in [("A D W S", "MOVE"), ("SHIFT", "FASTER"), ("WHEEL", "ZOOM")] {
                        p.spawn(hud::keycap(key, DIM));
                        p.spawn((hud::caps(what, 11.0, DIM), Node { margin: UiRect::right(px(10)), ..default() }));
                    }
                });
            } else if shown.mode == Some(Mode::Director) {
                p.spawn(hud::caps("THE CAMERA FINDS THE FIGHTS", 12.0, DIM));
            }
            if let Some(mode) = shown.mode {
                p.spawn(Node { margin: UiRect::top(px(4)), ..row() }).with_children(|p| {
                    for (m, _, key, name) in MODES {
                        let color = if m == mode { GOLD } else { DIM };
                        p.spawn(hud::keycap(key, color));
                        p.spawn((hud::caps(name, 13.0, color), Node { margin: UiRect::right(px(12)), ..default() }));
                    }
                });
            }
        });
    });
    *was = Some(shown);
}
