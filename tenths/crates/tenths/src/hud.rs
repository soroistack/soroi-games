//! What you need while you drive, and nothing else: the clock and the gap on the left, the speed on the right, and a word
//! in the middle at the moment it matters.

use bevy::prelude::*;
use tenths_sim::Event;
use tenths_sim::challenge::Twist;

use crate::controls::Page;
use crate::game::{Drive, GhostOf, Happened, Moved, Screen, Seat, Seen, TrackChanged, lap_of};
use crate::ghosts::{Ghost, Standing, gap_ink, gap_words, target};
use crate::library::{Library, clock};
use crate::parts::{Holds, cap, goal, wheel};
use crate::pause::{Pause, stopped};
use crate::style;

pub const INK: Color = Color::srgb(0.98, 0.97, 0.94);
pub const DIM: Color = Color::srgba(0.98, 0.97, 0.94, 0.72);
pub const FASTER: Color = Color::srgb(0.45, 0.95, 0.80);
pub const SLOWER: Color = Color::srgb(1.0, 0.56, 0.44);
/// Purple like in motor racing.
pub const BEST_LAP: Color = Color::srgb(0.82, 0.62, 1.0);

#[derive(Resource, Clone)]
pub struct Fonts {
    pub text: Handle<Font>,
    pub bold: Handle<Font>,
    pub mono: Handle<Font>,
}

impl Fonts {
    pub fn label(&self, text: impl Into<String>, size: f32, color: Color) -> Words {
        write(&self.text, text.into(), size, color)
    }

    pub fn strong(&self, text: impl Into<String>, size: f32, color: Color) -> Words {
        write(&self.bold, text.into(), size, color)
    }

    pub fn number(&self, text: impl Into<String>, size: f32, color: Color) -> Words {
        write(&self.mono, text.into(), size, color)
    }
}

type Words = (Text, TextFont, TextColor, TextLayout, TextShadow);

fn write(font: &Handle<Font>, text: String, size: f32, color: Color) -> Words {
    (
        Text(text),
        TextFont {
            font: font.clone().into(),
            font_size: FontSize::Px(style::size(size)),
            ..default()
        },
        TextColor(color),
        TextLayout::no_wrap(),
        TextShadow {
            offset: Vec2::new(0.0, 1.5),
            color: Color::srgba(0.0, 0.05, 0.1, 0.62),
        },
    )
}

/// The dark blue that sits behind text.
pub fn night(alpha: f32) -> Color {
    Color::srgba(0.03, 0.08, 0.12, alpha)
}

pub fn dot(color: Color, size: f32) -> impl Bundle {
    (
        Node {
            width: px(size),
            height: px(size),
            border: px(2).all(),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(color),
        BorderColor::all(Color::srgba(0.0, 0.05, 0.1, 0.35)),
    )
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Fonts>()
            .add_systems(OnEnter(Screen::Race), spawn)
            .add_systems(OnExit(Screen::Race), despawn)
            .add_systems(Update, (scale, pop, (tick, gaps, call_out, flash, laps, step_aside).run_if(in_state(Screen::Race))))
            .add_systems(PreUpdate, renew.after(Moved).run_if(in_state(Screen::Race)));
    }
}

impl FromWorld for Fonts {
    fn from_world(world: &mut World) -> Fonts {
        let mut fonts = world.resource_mut::<Assets<Font>>();
        let mut add = |bytes: &'static [u8]| fonts.add(Font::from_bytes(bytes.to_vec()));
        Fonts {
            text: add(include_bytes!("../assets/Geist-Medium.ttf")),
            bold: add(include_bytes!("../assets/Geist-SemiBold.ttf")),
            mono: add(include_bytes!("../assets/GeistMono-Medium.ttf")),
        }
    }
}

pub fn scale_of(size: Vec2) -> f32 {
    (size.y / 900.0).min(size.x / 1400.0).clamp(0.5, 2.5)
}

/// Text keeps its share of the window on any screen, also in a narrow one.
fn scale(window: Option<Single<&Window>>, mut scale: ResMut<UiScale>) {
    if let Some(window) = window {
        let want = scale_of(window.size());
        if (scale.0 - want).abs() > 0.001 {
            scale.0 = want;
        }
    }
}

#[derive(Component)]
struct Hud;

/// Only there until the race starts.
#[derive(Component)]
struct Before;

#[derive(Component)]
struct ClockText;

#[derive(Component)]
struct SpeedText;

/// How far you are ahead of the first ghost or behind it, and its name.
#[derive(Component)]
enum GapText {
    Gap,
    Name,
}

/// The words in the middle.
#[derive(Component)]
struct FlashText {
    left: f32,
}

/// Only there on a circuit.
#[derive(Component)]
enum LapText {
    Count,
    Call,
}

#[derive(Component)]
struct StartHint;

#[derive(Component)]
struct CallOut;

/// Jumps in after this many seconds, a bit too big at first.
#[derive(Component)]
#[require(UiTransform)]
pub struct Pop(pub f32);

fn pop(time: Res<Time>, mut pops: Query<(&mut Pop, &mut UiTransform)>) {
    for (mut pop, mut transform) in &mut pops {
        if pop.0 < -1.0 {
            continue;
        }
        pop.0 -= time.delta_secs();
        let t = (-pop.0 / 0.28).clamp(0.0, 1.0);
        transform.scale = Vec2::splat(if pop.0 > 0.0 { 0.0 } else { 1.0 + 0.45 * (1.0 - t).powi(3) });
    }
}

fn despawn(mut commands: Commands, hud: Query<Entity, With<Hud>>) {
    for e in &hud {
        commands.entity(e).despawn();
    }
}

/// "Next track" keeps the screen but not the track name.
fn renew(
    mut changed: MessageReader<TrackChanged>,
    mut commands: Commands,
    screen: Res<State<Screen>>,
    hud: Query<Entity, With<Hud>>,
) {
    if changed.read().last().is_some() && (!hud.is_empty() || *screen.get() == Screen::Race) {
        for e in &hud {
            commands.entity(e).despawn();
        }
        commands.run_system_cached(spawn);
    }
}

/// A soft shade that comes out of a corner, for words that stand there over snow, sand or bright clouds.
pub fn corner_shade(corner: UiPosition, dark: f32) -> BackgroundGradient {
    let stops = [(1.0, 0), (0.92, 55), (0.0, 100)].map(|(share, at)| ColorStop::percent(night(dark * share), at));
    BackgroundGradient::from(RadialGradient::new(corner, RadialGradientShape::Ellipse(percent(100), percent(100)), stops.into()))
}

/// A soft dark spot behind words in the middle, so they can be read against snow and sun.
fn spot(dark: f32) -> BackgroundGradient {
    let stops = [(dark, 0), (dark * 0.7, 45), (0.0, 100)].map(|(dark, at)| ColorStop::percent(night(dark), at));
    BackgroundGradient::from(RadialGradient::new(UiPosition::CENTER, RadialGradientShape::Ellipse(percent(50), percent(50)), stops.into()))
}

fn spawn(mut commands: Commands, fonts: Res<Fonts>, library: Res<Library>, pads: Query<&Gamepad>) {
    let Some(entry) = library.current() else {
        return;
    };
    let corner = |left: Val, right: Val, top: Val, bottom: Val, align: AlignItems| Node {
        position_type: PositionType::Absolute,
        left,
        right,
        top,
        bottom,
        flex_direction: FlexDirection::Column,
        align_items: align,
        ..default()
    };
    let row = |gap: i32| Node { align_items: AlignItems::Baseline, column_gap: px(gap), ..default() };
    // The numbers stand on a shade in each lower corner. The road between them stays as bright as it is.
    for (left, right, wide, at) in [(px(0), auto(), 640, UiPosition::BOTTOM_LEFT), (auto(), px(0), 560, UiPosition::BOTTOM_RIGHT)] {
        commands.spawn((Hud, GlobalZIndex(-3), Node { width: px(wide), height: px(330), ..corner(left, right, auto(), px(0), AlignItems::Start) }, corner_shade(at, 0.88)));
    }
    commands.spawn((Hud, Before, GlobalZIndex(-3), Node { width: px(760), height: px(260), ..corner(px(0), auto(), px(0), auto(), AlignItems::Start) }, corner_shade(UiPosition::TOP_LEFT, 0.80)));
    let best = entry.best.as_ref().map(|b| b.run.time);
    commands.spawn((Hud, Before, corner(px(56), auto(), px(36), auto(), AlignItems::Start))).with_children(|p| {
        p.spawn(fonts.strong(crate::weather::name(&entry.track), 48.0, INK));
        p.spawn(fonts.strong(goal(entry, best), 28.0, INK));
    });
    commands.spawn((Hud, corner(px(56), auto(), auto(), px(30), AlignItems::Start))).with_children(|p| {
        p.spawn(row(12)).with_children(|p| {
            p.spawn((GapText::Gap, fonts.number("", 48.0, INK)));
            p.spawn((GapText::Name, fonts.strong("", 22.0, INK)));
        });
        p.spawn(row(22)).with_children(|p| {
            p.spawn((ClockText, fonts.number("0.000", 64.0, INK)));
            if entry.track.laps > 0 {
                p.spawn((LapText::Count, fonts.strong("", 28.0, INK)));
            }
        });
    });
    commands.spawn((Hud, corner(auto(), px(56), auto(), px(18), AlignItems::End))).with_children(|p| {
        p.spawn(row(10)).with_children(|p| {
            p.spawn((SpeedText, fonts.number("0", 110.0, INK)));
            p.spawn(fonts.strong("km/h", 22.0, INK));
        });
    });
    commands.spawn((Hud, corner(px(0), px(0), percent(13), auto(), AlignItems::Center))).with_children(|p| {
        p.spawn((
            FlashText { left: 0.0 },
            Pop(0.0),
            Visibility::Hidden,
            Node { padding: UiRect::axes(px(120), px(28)), ..default() },
            spot(0.62),
            fonts.number("", SPLIT, INK),
        ));
        if entry.track.laps > 0 {
            p.spawn((LapText::Call, fonts.strong("", 48.0, INK)));
        }
    });
    let holds = Holds::of(&pads);
    commands
        .spawn((
            Hud,
            StartHint,
            Visibility::Hidden,
            corner(px(0), px(0), auto(), px(32), AlignItems::Center),
        ))
        .with_children(|p| wheel(p, &fonts, holds));
    commands
        .spawn((
            Hud,
            corner(px(0), px(0), percent(16), auto(), AlignItems::Center),
        ))
        .with_child((CallOut, Visibility::Hidden, Node { padding: UiRect::axes(px(150), px(20)), ..default() }, spot(0.62), fonts.strong("", 150.0, INK)));
}

/// Nothing lies over the show before the first start, over the pause or over the result.
fn step_aside(
    drive: Option<Res<Drive>>,
    seat: Single<&Seat>,
    (pause, page): (Option<Res<Pause>>, Option<Res<Page>>),
    mut hud: Query<(&mut Visibility, Has<Before>), (With<Hud>, Without<StartHint>)>,
) {
    let Some(drive) = drive else { return };
    let away = drive.show > 0.0 || drive.outcome.is_some() || stopped(pause, page);
    for (mut visible, before) in &mut hud {
        visible.set_if_neq(if away || before && seat.race.started { Visibility::Hidden } else { Visibility::Inherited });
    }
}

/// "R again   Esc all lessons"
pub fn keys(p: &mut ChildSpawnerCommands, fonts: &Fonts, list: &[(&str, &str)]) {
    p.spawn(Node { column_gap: px(24), ..default() }).with_children(|p| {
        for (key, does) in list {
            p.spawn(Node { column_gap: px(8), align_items: AlignItems::Center, ..default() }).with_children(|p| {
                cap(p, fonts, key);
                p.spawn(fonts.label(*does, 18.0, INK));
            });
        }
    });
}

fn tick(
    seat: Single<(&Seat, &Seen)>,
    drive: Option<Res<Drive>>,
    mut texts: ParamSet<(
        Single<&mut Text, With<ClockText>>,
        Single<&mut Text, With<SpeedText>>,
    )>,
) {
    let (seat, seen) = *seat;
    texts.p0().set_if_neq(Text(clock(seat.race.time().saturating_sub(drive.map_or(0, |d| d.drill.since())))));
    texts
        .p1()
        .set_if_neq(Text(format!("{:.0}", seen.speed * 3.6)));
}

/// The gap to the first ghost, ten times a second: numbers that change in every frame cannot be read.
fn gaps(time: Res<Time>, standing: Res<Standing>, seat: Single<&Seat>, mut texts: Query<(&GapText, &mut Text, &mut TextColor)>, mut due: Local<f32>) {
    *due -= time.delta_secs();
    let rival = standing.target.as_ref().filter(|_| seat.race.started && seat.race.finished.is_none());
    let gap = rival.map(|r| r.1);
    if *due > 0.0 && gap.is_some() {
        return;
    }
    *due = 0.1;
    for (what, mut text, mut color) in &mut texts {
        let (words, ink) = match (what, rival, gap) {
            (GapText::Gap, _, Some(gap)) => (gap_words(gap), gap_ink(gap)),
            (GapText::Name, Some(rival), Some(_)) => (rival.0.clone(), INK),
            _ => (String::new(), INK),
        };
        text.set_if_neq(Text(words));
        color.set_if_neq(TextColor(ink));
    }
}

/// Three, two, one, go. Until you have a time on this track, the keys are there to read.
fn call_out(
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    (pause, page): (Option<Res<Pause>>, Option<Res<Page>>),
    seat: Single<&Seat>,
    call: Single<(&mut Text, &mut TextColor, &mut Visibility), With<CallOut>>,
    mut hint: Single<&mut Visibility, (With<StartHint>, Without<CallOut>)>,
) {
    let Some(drive) = drive else { return };
    let (mut text, mut color, mut visible) = call.into_inner();
    let counting = drive.counting();
    let go = drive.go() && seat.race.time() < 700;
    text.set_if_neq(Text(counting.map_or(if go { "Go".into() } else { String::new() }, |n| n.to_string())));
    color.set_if_neq(TextColor(if go { FASTER } else { INK }));
    visible.set_if_neq(if text.0.is_empty() { Visibility::Hidden } else { Visibility::Inherited });
    let new = library.entries[drive.index].as_ref().is_some_and(|e| e.best.is_none());
    let read = new && drive.show == 0.0 && !drive.auto && !seat.race.started && !stopped(pause, page);
    hint.set_if_neq(if read { Visibility::Inherited } else { Visibility::Hidden });
}

/// Seconds that a lap time stays.
const LAP_SHOWN: f32 = 2.8;

fn laps(drive: Option<Res<Drive>>, library: Res<Library>, seat: Single<&Seat>, mut texts: Query<(&LapText, &mut Text)>) {
    let Some(entry) = drive.and_then(|d| library.entries[d.index].as_ref()) else { return };
    let now = lap_of(&seat.race, &entry.track).filter(|_| seat.race.finished.is_none());
    for (what, mut text) in &mut texts {
        let words = match (what, now) {
            (LapText::Count, Some((lap, _))) => format!("Lap {lap} of {}", entry.track.laps),
            (LapText::Call, Some((lap, time))) if lap > 1 && lap == entry.track.laps && (time as f32) < LAP_SHOWN * 1000.0 => "Last lap".into(),
            _ => String::new(),
        };
        text.set_if_neq(Text(words));
    }
}

/// Pixels of a split time. It has to be read in a blink.
const SPLIT: f32 = 84.0;
/// Pixels of a message.
const WORDS: f32 = 36.0;

/// "-0.5", and "-0.04" when it is that close.
fn short(gap: i64) -> String {
    if gap.abs() < 5 {
        return "0.00".into();
    }
    let digits = if gap.abs() < 95 { 2 } else { 1 };
    format!("{:+.digits$}", gap as f32 / 1000.0)
}

/// The gap at a checkpoint, a lap time, or what to do now.
fn flash(
    time: Res<Time>,
    drive: Option<Res<Drive>>,
    seat: Single<&Seat>,
    library: Res<Library>,
    pads: Query<&Gamepad>,
    mut happened: MessageReader<Happened>,
    flash: Single<(&mut FlashText, &mut Text, &mut TextFont, &mut TextColor, &mut Pop, &mut Visibility)>,
    (mut lost, mut ghosts): (Local<f32>, Local<Option<GhostOf>>),
) {
    let Some(drive) = drive else { return };
    let (mut flash, mut text, mut font, mut color, mut pop, mut visible) = flash.into_inner();
    let mut show = |words: String, size: f32, ink: Color, seconds: f32| {
        flash.left = seconds;
        pop.0 = 0.0;
        text.0 = words;
        font.font_size = FontSize::Px(size);
        color.0 = ink;
    };
    for Happened(_, event) in happened.read() {
        match *event {
            Event::Checkpoint(i, at) => match measure(&drive, &library).and_then(|g| Some((*g.trace.splits.get(i)?, drive.drill.late_at_gate(&g.trace.splits)))) {
                Some((split, late)) => {
                    let gap = at as i64 - split as i64 - late;
                    show(short(gap), SPLIT, if gap <= 0 { FASTER } else { SLOWER }, 2.0);
                }
                None => show(format!("{:.1}", at.saturating_sub(drive.drill.since()) as f32 / 1000.0), SPLIT, INK, 2.0),
            },
            // It takes the place of the split on the same line.
            Event::Lap(..) => {
                let Some(lap) = drive.laps.last() else { continue };
                let gap = lap.before.map_or(String::new(), |b| format!("  {}", short(lap.time as i64 - b as i64)));
                show(clock(lap.time) + &gap, SPLIT, if lap.is_best() { BEST_LAP } else { SLOWER }, LAP_SHOWN);
            }
            Event::Missed if !seat.race.out => show(format!("Missed a checkpoint, {} takes you back", Holds::of(&pads).name("Enter", "B")), WORDS, SLOWER, 2.4),
            _ => {}
        }
    }
    if ghosts.replace(drive.ghost).is_some_and(|was| was != drive.ghost) {
        show(format!("Ghosts: {}", drive.ghost.name()), WORDS, INK, 1.6);
    }
    let car = &seat.race.car;
    *lost = if car.soft() > 0.0 || car.grounded() == 0 && *lost > 0.0 { *lost + time.delta_secs() } else { 0.0 };
    // With one life there is no way back.
    let back_there = library.entries[drive.index].as_ref().is_some_and(|e| e.track.twist != Some(Twist::OneLife));
    if *lost > 2.0 && flash.left <= 0.0 && back_there && !seat.race.out {
        flash.left = 0.1;
        font.font_size = FontSize::Px(WORDS);
        text.set_if_neq(Text(format!("{} takes you back to the road", Holds::of(&pads).name("Enter", "B"))));
        color.set_if_neq(TextColor(INK));
    }
    flash.left -= time.delta_secs();
    if flash.left < 0.0 && !text.0.is_empty() {
        text.0.clear();
    }
    visible.set_if_neq(if text.0.is_empty() { Visibility::Hidden } else { Visibility::Inherited });
}

/// The ghost your splits are measured against.
pub fn measure(drive: &Drive, library: &Library) -> Option<Ghost> {
    let entry = library.entries[drive.index].as_ref()?;
    target(drive, entry)
}
