//! The page after a run that shows where the time is: the gap and the speed along the road, and the parts that cost
//! most. Each of them is one key away from being practised.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use tenths_sim::track::Track;

use crate::game::{Drive, Screen, Seat};
use crate::ghosts::{lost_here, won_ink};
use crate::hud::{DIM, FASTER, Fonts, INK, SLOWER, night};
use crate::library::{Library, Trace, clock, delta};
use crate::parts::{Holds, button, foot};
use crate::practice::{begin, gate_ways, model, part_name, weak};
use crate::style::{self, TITLE};

pub struct DebriefPlugin;

impl Plugin for DebriefPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, show.run_if(in_state(Screen::Race))).add_systems(OnExit(Screen::Race), clear);
    }
}

/// The page is open.
#[derive(Resource, Default)]
pub struct Debrief(pub bool);

#[derive(Component)]
struct Leaf;

const WIDE: usize = 1240;
const GAP_HIGH: usize = 170;
const SPEED_HIGH: usize = 110;
/// How many parts are listed.
const ROWS: usize = 6;

fn clear(mut commands: Commands, mut page: ResMut<Debrief>, old: Query<Entity, With<Leaf>>) {
    page.0 = false;
    for e in &old {
        commands.entity(e).despawn();
    }
}

/// A picture that is painted column by column.
struct Paper {
    high: usize,
    dots: Vec<[f32; 4]>,
}

impl Paper {
    fn new(high: usize) -> Paper {
        Paper { high, dots: vec![[0.0; 4]; WIDE * high] }
    }

    /// Paints a column from one height to another, counted from the top.
    fn fill(&mut self, x: usize, a: f32, b: f32, ink: Color) {
        let (top, end) = (a.min(b).max(0.0), a.max(b).min(self.high as f32));
        let ink = ink.to_srgba();
        for y in top as usize..(end.ceil() as usize).min(self.high) {
            let cover = ((y as f32 + 1.0).min(end) - (y as f32).max(top)).clamp(0.0, 1.0) * ink.alpha;
            let dot = &mut self.dots[y * WIDE + x];
            let alpha = cover + dot[3] * (1.0 - cover);
            if alpha > 0.0 {
                for (old, new) in dot.iter_mut().zip([ink.red, ink.green, ink.blue]) {
                    *old = (new * cover + *old * (alpha - cover)) / alpha;
                }
                dot[3] = alpha;
            }
        }
    }

    fn image(self) -> Image {
        let pixels = self.dots.iter().flatten().map(|v| (v * 255.0) as u8).collect();
        Image::new(
            Extent3d { width: WIDE as u32, height: self.high as u32, depth_or_array_layers: 1 },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        )
    }
}

/// Draws a line through these heights. Where there is none it stops.
fn line(paper: &mut Paper, heights: &[Option<f32>], ink: impl Fn(usize) -> Color) {
    for x in 0..WIDE {
        let Some(y) = heights[x] else { continue };
        let before = x.checked_sub(1).and_then(|b| heights[b]).unwrap_or(y);
        paper.fill(x, y.min(before) - 1.3, y.max(before) + 1.3, ink(x));
    }
}

/// Metres for each second at this place of the road.
fn speed(trace: &Trace, way: f32) -> Option<f32> {
    let (a, b) = (trace.reached((way - 4.0).max(0.0))?, trace.reached(way + 4.0)?);
    Some(8.0 / (b - a).max(0.01))
}

/// The gap along the road, which climbs where time is lost, and the speed of both runs. Thin lines are checkpoints.
fn draw(mine: &Trace, other: &Trace, track: &Track) -> (Image, Image) {
    let ends = gate_ways(track);
    let (from, to) = (ends[0], ends[ends.len() - 1]);
    let way = |x: usize| from + (to - from) * x as f32 / (WIDE - 1) as f32;
    let gaps: Vec<Option<f32>> = (0..WIDE).map(|x| Some(mine.reached(way(x))? - other.reached(way(x))?)).collect();
    let most = gaps.iter().flatten().fold(0.05f32, |m, g| m.max(*g));
    let least = gaps.iter().flatten().fold(-0.02f32, |m, g| m.min(*g));
    let place = |gap: f32| GAP_HIGH as f32 * (0.06 + 0.88 * (most - gap) / (most - least));
    let tone = |x: usize| won_ink(lost_here(mine, other, way(x)));

    let mut top = Paper::new(GAP_HIGH);
    let mut foot = Paper::new(SPEED_HIGH);
    for end in &ends[1..ends.len() - 1] {
        let x = ((end - from) / (to - from) * (WIDE - 1) as f32) as usize;
        top.fill(x, 0.0, GAP_HIGH as f32, INK.with_alpha(0.25));
        foot.fill(x, 0.0, SPEED_HIGH as f32, INK.with_alpha(0.25));
    }
    let zero = place(0.0);
    for x in 0..WIDE {
        if let Some(gap) = gaps[x] {
            top.fill(x, zero, place(gap), tone(x).with_alpha(0.28));
        }
        top.fill(x, zero - 0.6, zero + 0.6, INK.with_alpha(0.45));
    }
    let heights: Vec<Option<f32>> = gaps.iter().map(|g| g.map(place)).collect();
    line(&mut top, &heights, tone);

    let speeds = [other, mine].map(|t| (0..WIDE).map(|x| speed(t, way(x))).collect::<Vec<_>>());
    let fastest = speeds.iter().flatten().flatten().fold(10.0f32, |m, v| m.max(*v));
    for (speeds, ink) in speeds.iter().zip([FASTER.with_alpha(0.75), INK]) {
        let heights: Vec<Option<f32>> = speeds.iter().map(|v| v.map(|v| SPEED_HIGH as f32 * (0.96 - 0.90 * v / fastest))).collect();
        line(&mut foot, &heights, |_| ink);
    }
    (top.image(), foot.image())
}

fn show(
    mut commands: Commands,
    fonts: Res<Fonts>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    pads: Query<&Gamepad>,
    mut page: ResMut<Debrief>,
    old: Query<Entity, With<Leaf>>,
    mut images: ResMut<Assets<Image>>,
) {
    let run = drive.filter(|d| d.outcome.is_some()).and_then(|d| library.entries[d.index].as_ref());
    let run = run.and_then(|e| Some((e, e.tries.front().filter(|t| t.run.time > 0)?)));
    if page.0 && run.is_none() {
        page.0 = false;
    }
    if page.0 != old.is_empty() {
        return;
    }
    let (true, Some((entry, mine))) = (page.0, run) else {
        for e in &old {
            commands.entity(e).despawn();
        }
        return;
    };
    let track = &entry.track;
    let (name, other) = model(entry, mine);
    let (gaps, speeds) = draw(mine, &other, track);
    let (gaps, speeds) = (images.add(gaps), images.add(speeds));
    let lost = mine.run.time as i64 - other.run.time as i64;
    let (words, ink) = if lost > 0 { (format!("{} to find against {name}", clock(lost as u32)), SLOWER) } else { (format!("{} ahead of {name}", clock(-lost as u32)), FASTER) };
    let rows = weak(entry);
    let most = rows.iter().map(|r| r.lost().abs()).max().unwrap_or(1).max(1) as f32;
    let ends = gate_ways(track);
    let whole = ends[ends.len() - 1] - ends[0];
    let holds = Holds::of(&pads);
    let cell = |wide: f32| Node { width: px(wide), ..default() };
    commands
        .spawn((
            Leaf,
            GlobalZIndex(10),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                padding: style::page(),
                ..default()
            },
            BackgroundColor(night(1.0)),
        ))
        .with_children(|p| {
            p.spawn(fonts.strong("Where the time is", TITLE, INK));
            p.spawn((Node { margin: UiRect::bottom(px(14)), ..default() }, fonts.strong(words, 28.0, ink)));

            p.spawn(fonts.label("The gap. It climbs where you lose time", 16.0, DIM));
            p.spawn((Node { width: px(WIDE as f32), height: px(GAP_HIGH as f32), margin: UiRect::vertical(px(6)), ..default() }, ImageNode::new(gaps)));
            p.spawn(fonts.label(format!("The speed. White is you, green is {name}"), 16.0, DIM));
            p.spawn((Node { width: px(WIDE as f32), height: px(SPEED_HIGH as f32), margin: UiRect::vertical(px(6)), ..default() }, ImageNode::new(speeds)));
            // The number of each part, under its stretch of the pictures.
            p.spawn(Node { width: px(WIDE as f32), height: px(24), margin: UiRect::bottom(px(20)), ..default() }).with_children(|p| {
                for (i, pair) in ends.windows(2).enumerate() {
                    let left = (pair[0] - ends[0]) / whole * WIDE as f32;
                    let wide = (pair[1] - pair[0]) / whole * WIDE as f32;
                    p.spawn(Node { position_type: PositionType::Absolute, left: px(left), width: px(wide), justify_content: JustifyContent::Center, ..default() })
                        .with_child(fonts.number((i % track.gates.len() + 1).to_string(), 15.0, DIM));
                }
            });

            for (i, row) in rows.into_iter().take(ROWS).enumerate() {
                let lost = row.lost();
                let ink = match lost { 0 => DIM, 1.. => SLOWER, _ => FASTER };
                let part = row.part;
                p.spawn(Node { width: px(WIDE as f32), height: px(38), align_items: AlignItems::Center, ..default() }).with_children(|p| {
                    p.spawn(cell(200.0)).with_child(fonts.strong(part_name(track, part), 21.0, INK));
                    p.spawn(cell(130.0)).with_child(fonts.number(clock(row.time), 20.0, INK));
                    p.spawn(cell(130.0)).with_child(fonts.number(delta(lost), 20.0, ink));
                    p.spawn(cell(560.0)).with_child((
                        Node { width: px((lost.abs() as f32 / most * 540.0).max(2.0)), height: px(8), ..default() },
                        BackgroundColor(ink),
                    ));
                    let key = if holds == Holds::Keys { ["1", "2", "3", "4", "5", "6"][i] } else if i == 0 { holds.name("", "RB") } else { "" };
                    button(p, &fonts, key, "Practise it", false).observe(
                        move |_: On<PointerPress>, mut drive: ResMut<Drive>, mut seat: Single<&mut Seat>, library: Res<Library>| {
                            if let Some(entry) = &library.entries[drive.index] {
                                begin(&mut drive, &mut seat, entry, part, true);
                            }
                        },
                    );
                });
            }
            p.spawn(Node { flex_grow: 1.0, ..default() });
            foot(
                p,
                |p| {
                    button(p, &fonts, holds.name("Esc", "B"), "Back", false).observe(|_: On<PointerPress>, mut page: ResMut<Debrief>| page.0 = false);
                },
                |p| {
                    button(p, &fonts, holds.name("Enter", "A"), "Again", true)
                        .observe(|_: On<PointerPress>, mut drive: ResMut<Drive>, mut seat: Single<&mut Seat>| drive.restart(&mut seat));
                },
            );
        });
}
