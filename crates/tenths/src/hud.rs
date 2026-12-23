//! The clock, the splits, the speed and the result of a run.

use bevy::prelude::*;
use tenths_sim::Event;

use crate::car_view::ghost_run;
use crate::game::{Drive, Happened, Moved, Screen, Seat, TrackChanged};
use crate::library::{Entry, Library, Medal, clock, delta};
use crate::motor::{LIMIT, Motor};

pub const INK: Color = Color::srgb(0.98, 0.97, 0.94);
pub const DIM: Color = Color::srgba(0.98, 0.97, 0.94, 0.72);
pub const FASTER: Color = Color::srgb(0.45, 0.95, 0.80);
pub const SLOWER: Color = Color::srgb(1.0, 0.56, 0.44);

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
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        TextLayout::no_wrap(),
        TextShadow {
            offset: Vec2::new(0.0, 1.5),
            color: Color::srgba(0.0, 0.05, 0.1, 0.45),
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
            .add_systems(
                Update,
                (
                    scale,
                    (tick, revs, call_out, splits, ghost_line, result).run_if(in_state(Screen::Race)),
                ),
            )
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

/// Text keeps its share of the window on any screen.
fn scale(window: Option<Single<&Window>>, mut scale: ResMut<UiScale>) {
    if let Some(window) = window {
        let want = (window.height() / 900.0).clamp(0.6, 2.5);
        if (scale.0 - want).abs() > 0.001 {
            scale.0 = want;
        }
    }
}

#[derive(Component)]
struct Hud;

#[derive(Component)]
struct ClockText;

#[derive(Component)]
struct SpeedText;

#[derive(Component)]
struct GearText;

#[derive(Component)]
struct RevBar;

#[derive(Component)]
struct SplitText {
    left: f32,
}

#[derive(Component)]
struct GhostText;

#[derive(Component)]
struct StartHint;

#[derive(Component)]
struct CallOut;

#[derive(Component)]
struct ResultPanel;

fn despawn(mut commands: Commands, hud: Query<Entity, With<Hud>>) {
    for e in &hud {
        commands.entity(e).despawn();
    }
}

/// "Next track" keeps the screen but not the track name.
fn renew(
    mut changed: MessageReader<TrackChanged>,
    mut commands: Commands,
    hud: Query<Entity, With<Hud>>,
) {
    if changed.read().last().is_some() && !hud.is_empty() {
        for e in &hud {
            commands.entity(e).despawn();
        }
        commands.run_system_cached(spawn);
    }
}

fn spawn(mut commands: Commands, fonts: Res<Fonts>, library: Res<Library>) {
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
        row_gap: px(4),
        ..default()
    };
    commands
        .spawn((
            Hud,
            corner(px(32), auto(), px(26), auto(), AlignItems::Start),
        ))
        .with_children(|p| {
            p.spawn(fonts.strong(&entry.track.name, 26.0, INK));
            p.spawn((GhostText, fonts.label("", 17.0, DIM)));
        });
    commands
        .spawn((Hud, corner(auto(), px(36), auto(), px(28), AlignItems::End)))
        .with_children(|p| {
            p.spawn(Node {
                align_items: AlignItems::Baseline,
                column_gap: px(8),
                ..default()
            })
            .with_children(|p| {
                p.spawn((GearText, fonts.number("1", 26.0, DIM)));
                p.spawn(Node { width: px(10), ..default() });
                p.spawn((SpeedText, fonts.number("0", 52.0, INK)));
                p.spawn(fonts.label("km/h", 18.0, DIM));
            });
            p.spawn((
                Node { width: px(210), height: px(6), border_radius: BorderRadius::MAX, overflow: Overflow::clip(), ..default() },
                BackgroundColor(night(0.45)),
            ))
            .with_child((
                RevBar,
                Node { width: percent(0), height: percent(100), border_radius: BorderRadius::MAX, ..default() },
                BackgroundColor(INK),
            ));
        });
    commands
        .spawn((
            Hud,
            corner(px(0), px(0), auto(), px(26), AlignItems::Center),
        ))
        .with_children(|p| {
            p.spawn((ClockText, fonts.number("0.000", 58.0, INK)));
        });
    commands
        .spawn((
            Hud,
            corner(px(0), px(0), percent(17), auto(), AlignItems::Center),
        ))
        .with_children(|p| {
            p.spawn((SplitText { left: 0.0 }, fonts.number("", 34.0, INK)));
        });
    commands
        .spawn((
            Hud,
            StartHint,
            Visibility::Hidden,
            corner(px(0), px(0), auto(), px(130), AlignItems::Center),
        ))
        .with_children(|p| {
            p.spawn(keys(
                &fonts,
                &[
                    ("W", "gas"),
                    ("A D", "steer"),
                    ("S", "brake, tap it in a corner to slide"),
                ],
            ));
            p.spawn(keys(
                &fonts,
                &[
                    ("R", "restart"),
                    ("Enter", "last checkpoint"),
                    ("G", "ghost"),
                    ("M", "sound"),
                    ("Esc", "tracks"),
                ],
            ));
        });
    commands
        .spawn((
            Hud,
            corner(px(0), px(0), percent(16), auto(), AlignItems::Center),
        ))
        .with_child((CallOut, fonts.strong("", 170.0, INK)));
    commands.spawn((
        Hud,
        ResultPanel,
        Visibility::Hidden,
        Node {
            padding: UiRect::vertical(px(56)),
            ..corner(px(0), px(0), percent(6), auto(), AlignItems::Center)
        },
        BackgroundGradient::from(LinearGradient::to_bottom(vec![
            ColorStop::percent(night(0.0), 0),
            ColorStop::percent(night(0.62), 30),
            ColorStop::percent(night(0.62), 70),
            ColorStop::percent(night(0.0), 100),
        ])),
    ));
}

/// "R restart   Esc tracks"
pub fn keys(fonts: &Fonts, list: &'static [(&'static str, &'static str)]) -> impl Bundle + use<> {
    let fonts = fonts.clone();
    (
        Node {
            column_gap: px(22),
            ..default()
        },
        Children::spawn(SpawnWith(move |p: &mut ChildSpawner| {
            for (key, does) in list {
                p.spawn(Node {
                    column_gap: px(7),
                    align_items: AlignItems::Baseline,
                    ..default()
                })
                .with_children(|p| {
                    p.spawn(fonts.number(*key, 17.0, INK));
                    p.spawn(fonts.label(*does, 17.0, DIM));
                });
            }
        })),
    )
}

fn tick(
    seat: Single<(&Seat, &crate::game::Seen)>,
    mut texts: ParamSet<(
        Single<&mut Text, With<ClockText>>,
        Single<&mut Text, With<SpeedText>>,
    )>,
) {
    let (seat, seen) = *seat;
    let time = match seat.race.finished {
        // The result shows it big.
        Some(_) => String::new(),
        None => clock(seat.race.time()),
    };
    texts.p0().set_if_neq(Text(time));
    texts
        .p1()
        .set_if_neq(Text(format!("{:.0}", seen.speed * 3.6)));
}

/// Three, two, one, go. The first time on a track the keys are there to read.
fn call_out(
    drive: Option<Res<Drive>>,
    seat: Single<&Seat>,
    call: Single<(&mut Text, &mut TextColor), With<CallOut>>,
    mut hint: Single<&mut Visibility, With<StartHint>>,
) {
    let Some(drive) = drive else { return };
    let (mut text, mut color) = call.into_inner();
    let counting = drive.counting();
    let go = !drive.auto && counting.is_none() && seat.race.time() < 700;
    text.set_if_neq(Text(counting.map_or(if go { "Go".into() } else { String::new() }, |n| n.to_string())));
    color.set_if_neq(TextColor(if go { FASTER } else { INK }));
    hint.set_if_neq(if drive.arriving() > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
}

fn revs(motor: Single<&Motor>, mut gear: Single<&mut Text, With<GearText>>, bar: Single<(&mut Node, &mut BackgroundColor), With<RevBar>>) {
    gear.set_if_neq(Text(motor.gear.to_string()));
    let (mut node, mut color) = bar.into_inner();
    let share = (motor.rpm / LIMIT).min(1.0);
    node.width = percent(share * 100.0);
    color.set_if_neq(BackgroundColor(if share > 0.93 { SLOWER } else { INK }));
}

fn splits(
    time: Res<Time>,
    drive: Option<Res<Drive>>,
    seat: Single<&Seat>,
    library: Res<Library>,
    mut happened: MessageReader<Happened>,
    split: Single<(&mut SplitText, &mut Text, &mut TextColor)>,
    mut lost: Local<f32>,
) {
    let Some(drive) = drive else { return };
    let (mut split, mut text, mut color) = split.into_inner();
    let mut show = |words: String, ink: Color| {
        split.left = 2.2;
        text.0 = words;
        color.0 = ink;
    };
    for Happened(_, event) in happened.read() {
        match *event {
            Event::Checkpoint(i, at) => match ghost_run(&drive, &library) {
                Some((ghost, _)) => {
                    let gap = at as i64 - ghost.splits[i] as i64;
                    show(
                        format!("{}   {}", clock(at), delta(gap)),
                        if gap <= 0 { FASTER } else { SLOWER },
                    );
                }
                None => show(clock(at), INK),
            },
            Event::Missed => show("Missed a checkpoint, Enter takes you back".into(), SLOWER),
            _ => {}
        }
    }
    let car = &seat.race.car;
    *lost = if car.soft() > 0.0 || car.grounded() == 0 && *lost > 0.0 { *lost + time.delta_secs() } else { 0.0 };
    if *lost > 2.0 && split.left <= 0.0 {
        split.left = 0.1;
        text.set_if_neq(Text("Enter takes you back to the road".into()));
        color.set_if_neq(TextColor(INK));
    }
    split.left -= time.delta_secs();
    if (split.left < 0.0 || !seat.race.started || seat.race.finished.is_some())
        && !text.0.is_empty()
    {
        text.0.clear();
    }
}

fn ghost_line(
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    mut text: Single<&mut Text, With<GhostText>>,
) {
    let Some(drive) = drive else { return };
    let words = match ghost_run(&drive, &library) {
        Some((ghost, true)) => format!("Ghost: your best, {}", clock(ghost.run.time)),
        Some((ghost, false)) => format!("Ghost: auto driver, {}", clock(ghost.run.time)),
        None => "No ghost".into(),
    };
    text.set_if_neq(Text(words));
}

fn result(
    mut commands: Commands,
    fonts: Res<Fonts>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    panel: Single<(Entity, &mut Visibility), With<ResultPanel>>,
) {
    let Some(drive) = drive else { return };
    let (panel, mut visible) = panel.into_inner();
    let want = if drive.outcome.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if *visible == want {
        return;
    }
    *visible = want;
    commands.entity(panel).despawn_children();
    let (Some(outcome), Some(entry)) = (drive.outcome, library.entries[drive.index].as_ref())
    else {
        return;
    };
    commands.entity(panel).with_children(|p| {
        p.spawn(fonts.number(clock(outcome.time), 104.0, INK));
        let (words, ink) = match outcome.delta {
            None => ("Your first time here".to_string(), INK),
            Some(gap) if gap < 0 => (format!("{} New best!", delta(gap)), FASTER),
            Some(gap) => (format!("{} to your best", delta(gap)), SLOWER),
        };
        p.spawn(fonts.strong(words, 28.0, ink));
        p.spawn(Node {
            height: px(14),
            ..default()
        });
        p.spawn(medals(&fonts, entry, outcome.medal));
        p.spawn(Node {
            height: px(14),
            ..default()
        });
        p.spawn(keys(
            &fonts,
            &[("R", "again"), ("N", "next track"), ("Esc", "tracks")],
        ));
    });
}

/// The four medal times. Those you have are lit.
pub fn medals(fonts: &Fonts, entry: &Entry, have: Option<Medal>) -> impl Bundle + use<> {
    let fonts = fonts.clone();
    let times = Medal::ALL.map(|m| (m, entry.medal_time(m)));
    (
        Node {
            column_gap: px(26),
            ..default()
        },
        Children::spawn(SpawnWith(move |p: &mut ChildSpawner| {
            for (medal, time) in times {
                let lit = have.is_some_and(|h| h as u8 >= medal as u8);
                p.spawn(Node {
                    column_gap: px(8),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|p| {
                    p.spawn(dot(
                        if lit {
                            medal.color()
                        } else {
                            medal.color().with_alpha(0.22)
                        },
                        18.0,
                    ));
                    p.spawn(fonts.label(format!("{medal:?}"), 18.0, if lit { INK } else { DIM }));
                    p.spawn(fonts.number(clock(time), 18.0, if lit { INK } else { DIM }));
                });
            }
        })),
    )
}