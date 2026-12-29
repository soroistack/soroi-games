//! The first minutes: a new player learns the game by doing it in a live match. One short plate at a time, when it makes
//! sense, and gone for good once the player has done the thing.

use bevy::prelude::*;
use kickback_sim::{Soldier, World, rules};

use crate::{
    LocalPlayer, Sim, Suppression,
    callout::Callout,
    calls::WheelOpen,
    pad::{Act, PadInUse},
    career::Profile,
    sight::Seen,
    tacmap::MapOpen,
    ui::{self, Icon},
};

/// Players with this much XP know the game already.
const KNOWS: u64 = 3000;
/// Quiet seconds between two lessons, and after a callout.
const PAUSE: f32 = 4.0;
/// A lesson that is not followed goes away after this long. The second time it does not come back.
const PATIENCE: f32 = 15.0;

pub struct CoachPlugin;

impl Plugin for CoachPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Lessons>().add_systems(Update, (teach, plate).chain());
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lesson {
    Sprint = 1,
    Climb,
    Shoot,
    Sights,
    Cover,
    Reload,
    Flag,
    Grenade,
    Revive,
}

impl Lesson {
    /// The first one that fits the moment is shown.
    const ALL: [Lesson; 9] =
        [Lesson::Cover, Lesson::Shoot, Lesson::Revive, Lesson::Reload, Lesson::Flag, Lesson::Climb, Lesson::Grenade, Lesson::Sights, Lesson::Sprint];

    fn bit(self) -> u32 {
        1 << self as u32
    }

    /// The button, the picture and at most four words.
    fn says(self) -> (Option<Act>, Icon, &'static str) {
        match self {
            Lesson::Sprint => (Some(Act::Sprint), Icon::Run, "HOLD TO RUN"),
            Lesson::Climb => (Some(Act::Jump), Icon::Jump, "JUMP OR CLIMB"),
            Lesson::Shoot => (Some(Act::Fire), Icon::Aim, "SHOOT THE ENEMY"),
            Lesson::Sights => (Some(Act::Aim), Icon::Eye, "HOLD TO AIM BETTER"),
            Lesson::Cover => (Some(Act::Crouch), Icon::Crouch, "GET DOWN"),
            Lesson::Reload => (Some(Act::Reload), Icon::Reload, "RELOAD"),
            Lesson::Flag => (None, Icon::Flag, "STAY UNTIL IT IS OURS"),
            Lesson::Grenade => (Some(Act::Grenade), Icon::Frag, "HOLD, AIM, LET GO"),
            Lesson::Revive => (Some(Act::Use), Icon::Medic, "HOLD NEXT TO HIM"),
        }
    }
}

struct Now {
    lesson: Lesson,
    age: f32,
    /// How much of it is done, 0..1.
    did: f32,
    /// Seconds since it was done or given up.
    leaving: Option<f32>,
}

/// What the player knows. Saved on the device.
#[derive(Resource)]
pub struct Lessons {
    learned: u32,
    /// Lessons that were shown once and not followed.
    missed: u32,
    /// The tips were asked for, so XP does not matter.
    kept: bool,
    demo: bool,
    now: Option<Now>,
    quiet: f32,
    grenades: u8,
}

impl Default for Lessons {
    fn default() -> Lessons {
        let demo = std::env::var("KICKBACK_COACH_DEMO").is_ok_and(|v| v == "1");
        let saved = if demo { None } else { read().and_then(|t| t.trim().parse().ok()) };
        Lessons { learned: saved.unwrap_or(0), missed: 0, kept: demo, demo, now: None, quiet: 2.0, grenades: 0 }
    }
}

impl Lessons {
    /// Shows all tips again.
    pub fn reset(&mut self) {
        (self.learned, self.missed, self.kept, self.now, self.quiet) = (0, 0, true, None, 2.0);
        self.save();
    }

    pub fn busy(&self) -> bool {
        self.now.is_some()
    }

    fn knows(&self, lesson: Lesson) -> bool {
        self.learned & lesson.bit() != 0
    }

    fn learn(&mut self, lesson: Lesson) {
        self.learned |= lesson.bit();
        self.save();
    }

    fn save(&self) {
        if !self.demo {
            write(&self.learned.to_string());
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read() -> Option<String> {
    std::fs::read_to_string(crate::config_file("lessons")?).ok()
}

#[cfg(not(target_arch = "wasm32"))]
fn write(text: &str) {
    let Some(file) = crate::config_file("lessons") else { return };
    // Tips that cannot be saved only come again next time.
    let _ = file.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(file, text);
}

#[cfg(target_arch = "wasm32")]
fn read() -> Option<String> {
    crate::career::store::storage()?.get_item("kickback-lessons").ok()?
}

#[cfg(target_arch = "wasm32")]
fn write(text: &str) {
    if let Some(storage) = crate::career::store::storage() {
        let _ = storage.set_item("kickback-lessons", text);
    }
}

/// What the lessons look at.
struct Moment<'a> {
    w: &'a World,
    me: &'a Soldier,
    /// Distance to the nearest enemy in view.
    foe: Option<f32>,
    under_fire: f32,
    threw: bool,
}

impl Moment<'_> {
    fn flag(&self) -> Option<usize> {
        rules::fob_at(&self.w.map, self.me.pos)
    }

    /// The lesson makes sense right now.
    fn fits(&self, lesson: Lesson, knows: impl Fn(Lesson) -> bool) -> bool {
        let (w, me) = (self.w, self.me);
        let calm = self.foe.is_none() && self.under_fire < 0.2;
        let on_foot = me.mount.is_none();
        match lesson {
            Lesson::Sprint => calm && on_foot && self.flag().is_none(),
            Lesson::Climb => on_foot && me.grounded && me.input.move_x != 0 && me.vel.x.abs() < 15.0,
            Lesson::Shoot => self.foe.is_some_and(|d| d < 1000.0),
            Lesson::Sights => knows(Lesson::Shoot) && self.foe.is_some_and(|d| d > 450.0),
            Lesson::Cover => on_foot && self.under_fire > 0.35,
            Lesson::Reload => {
                let gun = me.held();
                calm && gun.reload_left <= 0.0 && gun.spare > 0 && gun.ammo * 3 < gun.stats().mag
            }
            Lesson::Flag => calm && self.flag().is_some_and(|k| rules::owner(w, k) != Some(me.team)),
            Lesson::Grenade => knows(Lesson::Shoot) && on_foot && me.grenades.iter().any(|&n| n > 0) && self.foe.is_some_and(|d| (220.0..750.0).contains(&d)),
            Lesson::Revive => calm && rules::patient_of(w, me).is_some(),
        }
    }

    /// The player is doing it now, and for how many seconds it must go on.
    fn does(&self, lesson: Lesson) -> Option<f32> {
        let (w, me) = (self.w, self.me);
        let (on, seconds) = match lesson {
            Lesson::Sprint => (me.input.sprint && me.vel.x.abs() > 60.0, 1.5),
            Lesson::Climb => (me.climb.is_some() || me.on_ladder || !me.grounded, 0.1),
            Lesson::Shoot => (me.input.fire, 0.5),
            Lesson::Sights => (me.aiming, 1.0),
            Lesson::Cover => (me.crouching || me.prone, 0.7),
            Lesson::Reload => (me.held().reload_left > 0.0, 0.1),
            Lesson::Flag => (self.flag().is_some_and(|k| rules::owner(w, k) == Some(me.team)), 0.1),
            Lesson::Grenade => (self.threw, 0.0),
            Lesson::Revive => (me.input.use_key && rules::patient_of(w, me).is_some(), 1.5),
        };
        on.then_some(seconds)
    }
}

#[allow(clippy::too_many_arguments)]
fn teach(
    (sim, me, seen, profile): (Res<Sim>, Res<LocalPlayer>, Res<Seen>, Res<Profile>),
    (menu, shop, page, map, wheel): (Res<crate::menu::MenuOpen>, Res<crate::shop_ui::ShopOpen>, Res<crate::horde::Screen>, Res<MapOpen>, Res<WheelOpen>),
    (fire, hint): (Res<Suppression>, Res<crate::hints::Now>),
    time: Res<Time>,
    mut callouts: MessageReader<Callout>,
    mut lessons: ResMut<Lessons>,
) {
    let w = &sim.0;
    let l = &mut *lessons;
    if callouts.read().last().is_some() {
        l.quiet = l.quiet.max(PAUSE);
    }
    let me = w.soldier(me.0).filter(|s| s.alive);
    let off = menu.0 || shop.0 || *page != crate::horde::Screen::None || w.horde.is_some() || w.freeze_left > 0.0 || w.round_over_in > 0.0;
    let Some(me) = me.filter(|_| !off && (l.kept || profile.xp < KNOWS)) else {
        l.now = None;
        return;
    };
    let dt = time.delta_secs();
    let held = me.grenades.iter().sum::<u8>();
    let foes = w.soldiers.iter().filter(|e| e.alive && e.team != me.team && seen.shows(e.id));
    let moment = Moment {
        w,
        me,
        foe: foes.map(|e| e.pos.distance(me.pos)).filter(|&d| d < 1300.0).min_by(f32::total_cmp),
        under_fire: fire.level,
        threw: held < l.grenades,
    };
    l.grenades = held;

    // What the player does without being told is learned too.
    let shown = l.now.as_ref().map(|n| n.lesson);
    for lesson in [Lesson::Grenade, Lesson::Reload] {
        if !l.knows(lesson) && shown != Some(lesson) && moment.does(lesson).is_some() {
            l.learn(lesson);
        }
    }

    let Some(now) = l.now.as_mut() else {
        l.quiet -= dt;
        if l.quiet <= 0.0 && !map.0 && !wheel.0 && hint.0.is_none() {
            let next = Lesson::ALL.into_iter().find(|&x| !l.knows(x) && moment.fits(x, |k| l.knows(k)));
            l.now = next.map(|lesson| Now { lesson, age: 0.0, did: 0.0, leaving: None });
        }
        return;
    };
    now.age += dt;
    let lesson = now.lesson;
    if let Some(t) = &mut now.leaving {
        *t += dt;
        if *t > 0.55 {
            (l.now, l.quiet) = (None, PAUSE);
        }
        return;
    }
    if let Some(seconds) = moment.does(lesson) {
        now.did += dt / seconds.max(0.01);
    } else if lesson == Lesson::Flag {
        now.did = moment.flag().map_or(0.0, |k| {
            let ours = if me.team == kickback_sim::Team::Red { w.territory[k] } else { -w.territory[k] };
            ((ours + 1.0) * 0.5).clamp(0.0, 0.99)
        });
    }
    if now.did >= 1.0 {
        (now.did, now.leaving) = (1.0, Some(0.0));
        l.learn(lesson);
        return;
    }
    // Left the flag, or the moment is long gone.
    let gone = match lesson {
        Lesson::Flag => moment.flag().is_none(),
        Lesson::Revive => !moment.fits(lesson, |k| l.learned & k.bit() != 0) && now.age > 1.5,
        Lesson::Shoot | Lesson::Sights | Lesson::Grenade => moment.foe.is_none() && now.age > 3.0,
        _ => false,
    };
    if gone {
        (l.now, l.quiet) = (None, PAUSE);
    } else if now.age > PATIENCE && lesson != Lesson::Flag {
        now.leaving = Some(0.0);
        if l.missed & lesson.bit() != 0 {
            l.learn(lesson);
        }
        l.missed |= lesson.bit();
    }
}

#[derive(Component)]
struct Plate(Lesson, bool);

#[derive(Component)]
struct PlateFill;

/// Draws the lesson low in the middle. It rises in, fills with a gold line and drops away.
fn plate(
    mut commands: Commands,
    lessons: Res<Lessons>,
    pad: Res<PadInUse>,
    (map, wheel): (Res<MapOpen>, Res<WheelOpen>),
    mut plates: Query<(Entity, &Plate, &mut UiTransform, &mut Visibility)>,
    mut fill: Query<&mut Node, With<PlateFill>>,
) {
    let now = lessons.now.as_ref();
    let Ok((entity, shown, mut transform, mut visible)) = plates.single_mut() else {
        if let Some(now) = now {
            spawn_plate(&mut commands, now.lesson, pad.0);
        }
        return;
    };
    let Some(now) = now.filter(|n| shown.0 == n.lesson && shown.1 == pad.0) else {
        commands.entity(entity).despawn();
        return;
    };
    let rise = ui::ease(now.age / 0.18) * now.leaving.map_or(1.0, |t| 1.0 - ui::ease((t - 0.35) / 0.2));
    transform.translation = Val2::px(0.0, 60.0 * (1.0 - rise));
    visible.set_if_neq(if rise > 0.02 && !map.0 && !wheel.0 { Visibility::Inherited } else { Visibility::Hidden });
    for mut node in &mut fill {
        node.width = percent(now.did.min(1.0) * 100.0);
    }
}

fn spawn_plate(commands: &mut Commands, lesson: Lesson, pad: bool) {
    let (act, icon, words) = lesson.says();
    commands
        .spawn((
            Plate(lesson, pad),
            Node { position_type: PositionType::Absolute, bottom: px(226), width: percent(100), justify_content: JustifyContent::Center, ..default() },
            UiTransform::from_translation(Val2::px(0.0, 60.0)),
            Visibility::Hidden,
            GlobalZIndex(6),
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            p.spawn((Node { align_items: AlignItems::Center, column_gap: px(14), padding: UiRect::new(px(16), px(26), px(11), px(13)), overflow: Overflow::clip(), ..default() }, ui::plate(ui::PANEL))).with_children(|p| {
                p.spawn((PlateFill, Node { position_type: PositionType::Absolute, left: px(0), bottom: px(0), height: px(3), width: percent(0), ..default() }, BackgroundColor(ui::GOLD)));
                p.spawn(ui::icon(icon, 34.0, ui::GOLD));
                if let Some(act) = act {
                    p.spawn(ui::keycap(act.label(pad), 17.0, ui::INK));
                }
                p.spawn((ui::caps(words, 21.0, ui::INK), TextLayout::no_wrap()));
            });
        });
}
