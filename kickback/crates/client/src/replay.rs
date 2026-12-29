//! Records what the client sees each tick and plays it back through the same `Sim` that all views draw.
//! While a film runs, `Sim` holds the past and the live world waits in `Theater`. The live world is in `Sim` only while
//! the tick runs, so the network and the input never see the past.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use bevy::{prelude::*, time::TimeUpdateStrategy};
use kickback_sim::{DT, Event, PlayerId, WeaponKind, World as SimWorld, net::{self, Snapshot}, rules::PODIUM_FROM};

use crate::{
    LocalPlayer, PrevPositions, Sim, SimEvent, TickSet,
    clip::{ClipState, StartClip, StopClip},
    lighting::LightFlash,
    menu::MenuOpen,
    net_client::NetStatus,
    reel::{self, Moment, Scout},
    shop_ui::ShopOpen,
    sight::Seen,
};

/// Long enough for the best moment with its lead and the wait that ends it.
const TAPE_TICKS: usize = 16 * 60;
/// Ticks of the kill camera before and after the death.
const KILL_LEAD: usize = 150;
const KILL_TAIL: usize = 54;
/// Seconds after the end of a round until its best moment plays. The slow motion of the last point ends then.
const BEST_WAIT: f32 = 1.8;
/// Seconds of the break that stay free after that film.
const BREAK_REST: f32 = PODIUM_FROM + 0.6;
/// Enemy bullets farther than this from the fallen player are left out, or they would lead back to who fired them.
const BULLET_REACH: f32 = 320.0;
const CLIP_RATE: u32 = 30;

/// One recorded tick.
#[derive(Clone)]
pub struct Frame {
    pub snap: Snapshot,
    pub events: Vec<Event>,
}

/// Recorded ticks in order, 60 a second.
pub type Tape = Vec<Arc<Frame>>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// How the local player died.
    Kill { killer: PlayerId, weapon: Option<WeaponKind>, seen: bool },
    /// The best moment of the round. `star` is who did it.
    Best { star: PlayerId, kills: u32 },
}

impl Kind {
    /// Whom the film is about: who did it, or in a death who fell to an unseen enemy.
    fn star(self) -> Option<PlayerId> {
        match self {
            Kind::Kill { killer, seen, .. } => seen.then_some(killer),
            Kind::Best { star, .. } => Some(star),
        }
    }
}

/// Where a directed camera looks, how wide, and how fast time runs.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub at: Vec2,
    pub width: f32,
    pub speed: f32,
    /// 0..1, how strongly the picture is lit and graded like a film.
    pub drama: f32,
    /// Jump there instead of gliding.
    pub cut: bool,
}

pub struct Playing {
    pub kind: Kind,
    pub tape: Tape,
    /// The frame on screen now.
    pub at: usize,
    pub look: Look,
    /// Names by player, as they were when the tape was made.
    pub names: Vec<(PlayerId, String)>,
    looks: Vec<Look>,
    /// The past stands in `Sim` and the live world waits in `Theater`. Not yet so until the first tick after the start.
    staged: bool,
    /// Real seconds since it started.
    age: f32,
}

#[derive(Resource)]
pub struct Theater {
    pub now: Option<Playing>,
    tape: VecDeque<Arc<Frame>>,
    scout: Scout,
    best: Option<(Moment, Tape)>,
    /// Ticks since the death that waits for its kill camera.
    death: Option<(Kind, usize)>,
    /// Real seconds since the round ended, until its film starts.
    ended: Option<f32>,
    /// The world that is not in `Sim`: the live one during a film, else an empty stage.
    other: Box<SimWorld>,
    /// Live events that came in during a film. The score, the feed and the shop hear of them after it.
    missed: Vec<Event>,
    seed: u64,
    stop: bool,
    /// Goes up when a film starts from its first frame.
    pub take: u32,
}

impl Theater {
    /// The world as it is now, also while a film runs.
    pub fn live<'a>(&'a self, world: &'a SimWorld) -> &'a SimWorld {
        if self.now.as_ref().is_some_and(|f| f.staged) { &self.other } else { world }
    }

    /// Ends the film, or keeps the one of the round from starting.
    pub fn skip(&mut self) {
        (self.stop, self.ended) = (true, None);
    }
}

/// What the tick made. Only `show` reads it.
#[derive(Message, Clone, Debug)]
pub struct LiveEvent(pub Event);

/// Something that really happened, never a film. Points, the feed and the shop read this one, not `SimEvent`.
#[derive(Message, Clone, Debug)]
pub struct Fact(pub Event);

pub fn filming(theater: Res<Theater>) -> bool {
    theater.now.is_some()
}

pub struct ReplayPlugin;

impl Plugin for ReplayPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<LiveEvent>()
            .add_message::<Fact>()
            .insert_resource(Theater {
                now: None,
                tape: VecDeque::new(),
                scout: Scout::default(),
                best: None,
                death: None,
                ended: None,
                other: Box::new(SimWorld::new(0)),
                missed: Vec::new(),
                seed: 0,
                stop: false,
                take: 0,
            })
            .add_systems(FixedUpdate, (raise.before(TickSet::Input), show.after(TickSet::Step)))
            .add_systems(PreUpdate, keys.after(bevy::input::InputSystems).run_if(filming))
            .add_systems(Update, (cue, aim, light, pace).chain().before(crate::camera::follow));
    }
}

fn exchange(sim: &mut SimWorld, other: &mut SimWorld) {
    std::mem::swap(sim, other);
    // Both worlds stand on the same ground, or every view would build its meshes again.
    std::mem::swap(&mut sim.map, &mut other.map);
}

/// Brings the live world back for the tick.
fn raise(mut sim: ResMut<Sim>, mut theater: ResMut<Theater>) {
    let Some(film) = theater.now.as_ref().filter(|f| f.staged) else { return };
    if sim.0.tick == film.tape[film.at].snap.tick as u64 {
        exchange(&mut sim.0, &mut theater.other);
    } else {
        // A new game started during the film, so the world before it is gone.
        theater.now = None;
        theater.missed.clear();
    }
}

/// After the tick: records it, or puts the next frame of the film in its place.
pub fn show(
    mut sim: ResMut<Sim>,
    mut theater: ResMut<Theater>,
    mut prev: ResMut<PrevPositions>,
    me: Res<LocalPlayer>,
    seen: Res<Seen>,
    online: Option<Res<NetStatus>>,
    mut live: MessageReader<LiveEvent>,
    mut facts: MessageWriter<Fact>,
    mut shown: MessageWriter<SimEvent>,
) {
    let t = &mut *theater;
    let events: Vec<Event> = live.read().map(|e| e.0.clone()).collect();
    let world = &mut sim.0;
    if t.seed != world.map.seed {
        (t.seed, t.scout, t.best, t.death, t.ended) = (world.map.seed, Scout::default(), None, None, None);
        t.tape.clear();
        t.stop = true;
    }
    if let Some(film) = &mut t.now {
        // A film of a death ends as soon as there is something to play again.
        let back = matches!(film.kind, Kind::Kill { .. }) && (world.round_over_in > 0.0 || world.soldier(me.0).is_none_or(|s| s.alive));
        film.at += 1;
        if t.stop || back || film.at >= film.tape.len() {
            if online.is_none()
                && let Some(s) = world.soldier_mut(me.0)
            {
                // Offline the battle stands still during a film. The wait for the next life does not.
                s.respawn_in = (s.respawn_in - film.age).max(0.0);
                if world.round_over_in > PODIUM_FROM {
                    world.round_over_in = (world.round_over_in - film.age).max(PODIUM_FROM);
                }
            }
            t.now = None;
            facts.write_batch(t.missed.drain(..).map(Fact));
            prev.0.clear();
        } else {
            t.missed.extend(events);
            film.staged = true;
            exchange(world, &mut t.other);
            let frame = &film.tape[film.at];
            prev.0 = world.soldiers.iter().map(|s| (s.id, s.pos)).collect();
            net::apply_snapshot(world, &frame.snap);
            for s in &mut world.soldiers {
                if let Some((_, name)) = film.names.iter().find(|n| n.0 == s.id) {
                    s.name.clone_from(name);
                }
            }
            shown.write_batch(frame.events.iter().cloned().map(SimEvent));
            return;
        }
    }
    t.stop = false;
    facts.write_batch(events.iter().cloned().map(Fact));
    shown.write_batch(events.iter().cloned().map(SimEvent));
    if world.scripted() {
        return;
    }
    let mut snap = net::make_snapshot(world, me.0, 0, usize::MAX);
    snap.hits_from = u32::MAX;
    let ended = events.iter().any(|e| matches!(e, Event::RoundOver { .. }));
    for e in &events {
        if let Event::Killed { victim, killer: Some(killer), weapon, .. } = *e
            && victim == me.0
            && killer != victim
            && world.soldier(killer).is_some()
        {
            t.death = Some((Kind::Kill { killer, weapon, seen: seen.shows(killer) }, 0));
        }
    }
    if t.tape.len() == TAPE_TICKS {
        t.tape.pop_front();
    }
    let frame = Arc::new(Frame { snap, events });
    t.tape.push_back(frame.clone());
    if let Some((_, ticks)) = &mut t.death {
        *ticks += 1;
    }
    let found = t.scout.read(&frame).into_iter().chain(ended.then(|| t.scout.finish()).flatten());
    for m in found.collect::<Vec<_>>() {
        if t.best.as_ref().is_none_or(|(b, _)| m.score > b.score) {
            let tape = t.tape.iter().filter(|f| (m.from..=m.to).contains(&f.snap.tick)).cloned().collect();
            t.best = Some((m, tape));
        }
    }
    if ended {
        (t.ended, t.death) = (Some(0.0), None);
    }
}

/// What the player may see of the seconds before the death: the own team, the killer if he was in sight, and no other
/// enemy who still lives.
fn fair(frame: &Frame, me: PlayerId, killer: PlayerId, seen: bool) -> Arc<Frame> {
    let mut f = frame.clone();
    let Some(mine) = f.snap.soldiers.iter().find(|s| s.id == me).cloned() else { return Arc::new(f) };
    f.snap.soldiers.retain(|s| s.team == mine.team || !s.alive || seen && s.id == killer);
    let kept: Vec<PlayerId> = f.snap.soldiers.iter().map(|s| s.id).collect();
    f.snap.bullets.retain(|b| b.pos.distance(mine.pos) < BULLET_REACH);
    f.events.retain(|e| match e {
        Event::Shot { shooter: id, .. }
        | Event::Spawned { id, .. }
        | Event::ReloadStarted { id }
        | Event::Jumped { id }
        | Event::Landed { id, .. }
        | Event::Rolled { id }
        | Event::Vaulted { id, .. }
        | Event::Slid { id }
        | Event::Swung { id }
        | Event::WeaponSwitched { id, .. }
        | Event::GrenadeThrown { id, .. }
        | Event::GunPickedUp { id } => kept.contains(id),
        _ => true,
    });
    Arc::new(f)
}

/// Starts a film when its time has come.
fn cue(mut theater: ResMut<Theater>, sim: Res<Sim>, me: Res<LocalPlayer>, time: Res<Time<Real>>, menu: Res<MenuOpen>, shop: Res<ShopOpen>) {
    let t = &mut *theater;
    if let Some(film) = &mut t.now {
        film.age += time.delta_secs();
        t.stop |= menu.0;
        return;
    }
    if menu.0 {
        return;
    }
    if let Some((kind @ Kind::Kill { killer, seen, .. }, ticks)) = t.death
        && ticks >= KILL_TAIL
    {
        t.death = None;
        let from = t.tape.len().saturating_sub(KILL_LEAD + KILL_TAIL);
        // A killer who fell since has nothing left to hide.
        let seen = seen || sim.0.soldier(killer).is_none_or(|s| !s.alive);
        let Kind::Kill { killer, weapon, .. } = kind else { unreachable!() };
        let tape = t.tape.range(from..).map(|f| fair(f, me.0, killer, seen)).collect();
        if !shop.0 && sim.0.soldier(me.0).is_some_and(|s| !s.alive) {
            start(t, &sim.0, Kind::Kill { killer, weapon, seen }, tape);
        }
    } else if let Some(age) = &mut t.ended {
        *age += time.delta_secs();
        if *age >= BEST_WAIT {
            t.ended = None;
            if let Some((m, tape)) = t.best.take() {
                start(t, &sim.0, Kind::Best { star: m.star, kills: m.kills }, tape);
            }
        }
    }
}

fn start(t: &mut Theater, live: &SimWorld, kind: Kind, mut tape: Tape) {
    let mut looks = reel::direct(&tape, kind);
    if let Kind::Best { .. } = kind {
        // The film ends before the break does, so its last kill is never cut off. The start of a long run goes first.
        let mut left = live.round_over_in - BREAK_REST;
        let fits = looks.iter().rev().take_while(|l| {
            left -= DT / l.speed;
            left > 0.0
        });
        let over = looks.len() - fits.count();
        if over > 0 {
            tape.drain(..over);
            looks = reel::direct(&tape, kind);
        }
    }
    let Some(&look) = looks.first() else { return };
    let stage = &mut t.other;
    stage.emplacements.clone_from(&live.emplacements);
    stage.water.clone_from(&live.water);
    stage.soldiers.clear();
    let names = live.soldiers.iter().map(|s| (s.id, s.name.clone())).collect();
    t.stop = false;
    t.take += 1;
    t.now = Some(Playing { kind, tape, at: 0, look, names, looks, staged: false, age: 0.0 });
}

/// Glides between the looks of two ticks, so slow motion stays smooth.
fn aim(mut theater: ResMut<Theater>, fixed: Res<Time<Fixed>>) {
    let Some(film) = &mut theater.now else { return };
    let (a, b) = (film.looks[film.at.saturating_sub(1)], film.looks[film.at]);
    let k = if b.cut { 1.0 } else { fixed.overstep_fraction() };
    film.look = Look { at: a.at.lerp(b.at, k), width: a.width.lerp(b.width, k), ..b };
}

/// A warm key light in front of the scene and a cool one behind it, as strong as the drama.
fn light(theater: Res<Theater>, sim: Res<Sim>, mut lights: MessageWriter<LightFlash>) {
    let Some(film) = &theater.now else { return };
    let look = film.look;
    let Some(s) = film.kind.star().and_then(|id| sim.0.soldier(id)).filter(|s| s.alive) else { return };
    let mut send = |x: f32, y: f32, color: LinearRgba, radius: f32| {
        lights.write(LightFlash { pos: s.pos + Vec2::new(x * s.facing, y), color: color * look.drama, radius, life: 0.0, cone: Vec2::ZERO });
    };
    send(150.0, 190.0, LinearRgba::rgb(1.0, 0.76, 0.5) * 1.5, 560.0);
    send(-170.0, 150.0, LinearRgba::rgb(0.42, 0.62, 1.0) * 1.7, 420.0);
}

/// While a film is saved every picture is one step of it, however long the computer takes to draw it.
fn pace(theater: Res<Theater>, clip: Res<ClipState>, mut step: ResMut<TimeUpdateStrategy>, mut before: Local<Option<TimeUpdateStrategy>>, mut stop: MessageWriter<StopClip>) {
    if clip.recording && theater.now.is_some() {
        if before.is_none() {
            let even = TimeUpdateStrategy::ManualDuration(Duration::from_secs(1) / CLIP_RATE);
            *before = Some(std::mem::replace(&mut *step, even));
        }
    } else if let Some(before) = before.take() {
        *step = before;
        stop.write(StopClip);
    }
}

/// Space, Enter or a click skips the film. V plays it from the start and saves it as a video.
pub(crate) fn keys(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut theater: ResMut<Theater>,
    clip: Res<ClipState>,
    mut begin: MessageWriter<StartClip>,
) {
    let theater = &mut *theater;
    let film = theater.now.as_mut().unwrap();
    if keys.just_pressed(KeyCode::KeyV) && !clip.recording {
        film.at = 0;
        theater.take += 1;
        let name = match film.kind {
            Kind::Kill { .. } => "last-stand",
            Kind::Best { .. } => "best-moment",
        };
        begin.write(StartClip { name: name.into() });
    }
    // The press that killed the player's last shot must not skip the film at once.
    if film.age > 0.4 && (keys.any_just_pressed([KeyCode::Space, KeyCode::Enter]) || mouse.just_pressed(MouseButton::Left)) {
        theater.stop = true;
    }
    for key in [KeyCode::Space, KeyCode::Enter, KeyCode::KeyV, KeyCode::KeyB, KeyCode::KeyT, KeyCode::Tab] {
        keys.reset(key);
    }
    mouse.reset(MouseButton::Left);
}
