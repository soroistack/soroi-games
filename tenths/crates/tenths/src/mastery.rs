//! A track in its corners: a grade for each from your quickest drive through it, a map that fills up with them, and the
//! one corner to work on next.

use std::sync::Arc;

use bevy::prelude::*;
use tenths_sim::track::Track;

use crate::bends::{Bend, bends};
use crate::coach::why;
use crate::game::{Drive, Screen};
use crate::ghosts::gap_words;
use crate::hud::{DIM, FASTER, Fonts, INK, SLOWER, dot, night};
use crate::library::{Entry, Library, Medal, Trace, folder};
use crate::map::{draw, frame};
use crate::parts::{Holds, MARK, button};
use crate::shot::Shot;
use crate::weather::name;

pub struct MasteryPlugin;

impl Plugin for MasteryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Mastery>()
            .add_systems(Startup, |mut own: ResMut<Mastery>, shot: Option<Res<Shot>>| {
                if shot.is_none() {
                    own.load();
                }
            })
            .add_systems(Update, (learn, turn, show).chain().run_if(in_state(Screen::Menu).or_else(in_state(Screen::Race))))
            .add_systems(OnExit(Screen::Menu), close)
            .add_systems(OnExit(Screen::Race), close);
    }
}

/// More corners than this do not fit on the page, and shorter ones, in nodes, are too quick to judge.
const MOST: usize = 18;
const LEAST: usize = 28;
/// Tracks to remember. Every day brings a new one.
const TRACKS: usize = 150;

/// A corner with the road that belongs to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Corner {
    pub from: usize,
    pub to: usize,
    pub apex: usize,
    /// Degrees, right above 0.
    pub turn: f32,
    pub name: &'static str,
}

/// How a person calls it.
fn title(bend: &Bend) -> &'static str {
    let size = bend.turn.abs();
    let radius = (bend.to - bend.from) as f32 / size.to_radians().max(0.01);
    let [left, right] = if size >= 140.0 && radius < 34.0 {
        ["Hairpin left", "Hairpin right"]
    } else if size >= 110.0 {
        ["Long left", "Long right"]
    } else if size < 30.0 {
        ["Kink left", "Kink right"]
    } else if radius < 30.0 {
        ["Tight left", "Tight right"]
    } else {
        ["Left", "Right"]
    };
    if bend.turn > 0.0 { right } else { left }
}

/// The corners of a track, from the start to the finish without a gap. On a circuit they are those of one lap.
pub fn corners(track: &Track) -> Vec<Corner> {
    let start = track.start.node;
    let end = if track.laps > 0 { start + track.round() } else { track.gates.last().map_or(track.nodes.len() - 1, |g| g.node) };
    let bends: Vec<Bend> = bends(track).into_iter().filter(|b| b.apex < end).collect();
    let mut all: Vec<Corner> = Vec::new();
    let mut from = start;
    for (i, bend) in bends.iter().enumerate() {
        // The way out of a corner is longer than the way in.
        let to = bends.get(i + 1).map_or(end, |next| bend.to + next.from.saturating_sub(bend.to) * 2 / 5);
        all.push(Corner { from, to, apex: bend.apex, turn: bend.turn, name: title(bend) });
        from = to;
    }
    if all.is_empty() {
        return vec![Corner { from: start, to: end, apex: (start + end) / 2, turn: 0.0, name: "Straight" }];
    }
    while all.len() > 1 {
        let long = |c: &Corner| c.to - c.from;
        let Some(short) = (0..all.len()).min_by_key(|&i| long(&all[i])) else { break };
        if all.len() <= MOST && long(&all[short]) >= LEAST {
            break;
        }
        // The shortest one joins the shorter one next to it.
        let first = if short == 0 {
            0
        } else if short + 1 == all.len() || long(&all[short - 1]) < long(&all[short + 1]) {
            short - 1
        } else {
            short
        };
        let second = all.remove(first + 1);
        let one = &mut all[first];
        one.to = second.to;
        if second.turn.abs() > one.turn.abs() {
            (one.apex, one.turn, one.name) = (second.apex, second.turn, second.name);
        }
    }
    all
}

/// Seconds a run took for a corner in a lap, if it got to its end.
fn time_in(trace: &Trace, track: &Track, corner: &Corner, lap: usize) -> Option<f32> {
    let by = lap * track.round();
    let from = trace.when.get(corner.from + by)?;
    let to = match trace.when.get(corner.to + by) {
        Some(to) => *to,
        // The clock stops on the line, a little before the last node is reached.
        None if trace.run.time > 0 => trace.run.time as f32 / 1000.0,
        None => return None,
    };
    Some(to - from).filter(|t| *t > 0.0)
}

/// The same in thousandths, from the best of all laps.
fn quickest(trace: &Trace, track: &Track, corner: &Corner) -> Option<u32> {
    let laps = (0..track.laps.max(1)).filter_map(|lap| time_in(trace, track, corner, lap));
    laps.min_by(f32::total_cmp).map(|t| (t * 1000.0).round() as u32)
}

/// What a medal wants in a corner: the same share of the auto driver's time as over the whole track.
fn limit(entry: &Entry, corner: &Corner, medal: Medal) -> u32 {
    let pilot = quickest(&entry.pilot, &entry.track, corner).unwrap_or(0) as f64;
    (pilot * entry.medal_time(medal) as f64 / entry.pilot.run.time.max(1) as f64) as u32
}

fn grade(entry: &Entry, corner: &Corner, time: u32) -> Option<Medal> {
    Medal::ALL.into_iter().rev().find(|&m| time > 0 && time <= limit(entry, corner, m))
}

/// Which page is up: the track, its newest run and whether its medal ghosts are there.
type View = (String, usize, bool);

#[derive(Resource, Default)]
pub struct Mastery {
    pub open: bool,
    /// For each track the quickest drive through each of its corners, in thousandths. 0 is never.
    known: Vec<(String, Vec<u32>)>,
    /// The newest run that was looked at.
    seen: (String, usize),
    /// What the page shows now.
    shown: Option<View>,
}

impl Mastery {
    fn load(&mut self) {
        let Some(text) = folder().and_then(|f| crate::disk::read_to_string(f.join("corners")).ok()) else { return };
        self.known = text
            .lines()
            .filter_map(|line| {
                let mut words = line.split(' ');
                let id = words.next()?.to_string();
                Some((id, words.map(|w| w.parse().ok()).collect::<Option<Vec<u32>>>()?))
            })
            .collect();
    }

    fn save(&self) {
        let Some(folder) = folder() else { return };
        let mut text = String::new();
        for (id, times) in &self.known {
            text += id;
            for time in times {
                text += &format!(" {time}");
            }
            text += "\n";
        }
        if let Err(e) = crate::disk::create_dir_all(&folder).and_then(|_| crate::disk::write(folder.join("corners"), text)) {
            warn!("could not save the corners: {e}");
        }
    }

    /// Your quickest times in the corners of a track, 0 where there is none.
    fn times(&self, id: &str, count: usize) -> Vec<u32> {
        self.known.iter().find(|k| k.0 == id && k.1.len() == count).map_or(vec![0; count], |k| k.1.clone())
    }
}

/// The track with each corner in the colour of its grade.
fn picture(track: &Track, corners: &[Corner], grades: &[Option<Medal>], size: Vec2, half: f32) -> Image {
    let ink = |node: usize| {
        let node = if track.laps > 0 && node < track.start.node { node + track.round() } else { node };
        let at = corners.iter().position(|c| node < c.to).unwrap_or(corners.len() - 1);
        let c = grades[at].map_or(Color::srgb(0.42, 0.45, 0.48), Medal::color).to_srgba();
        [c.red, c.green, c.blue].map(|v| (v * 255.0) as u8)
    };
    draw(track, size, half, ink)
}

fn newest(entry: &Entry) -> usize {
    entry.tries.front().map_or(0, |t| Arc::as_ptr(t) as usize)
}

/// Looks at each new run, also one that ended early, and keeps the quickest drive through each corner.
fn learn(library: Res<Library>, shot: Option<Res<Shot>>, mut own: ResMut<Mastery>) {
    let Some(entry) = library.current().filter(|e| e.proven) else { return };
    let (track, run) = (&entry.track, newest(entry));
    if own.seen.0 == track.id && own.seen.1 == run {
        return;
    }
    own.seen = (track.id.clone(), run);
    let corners = corners(track);
    let before = own.times(&track.id, corners.len());
    let mut times = before.clone();
    for trace in entry.best.iter().chain(&entry.tries) {
        for (corner, best) in corners.iter().zip(&mut times) {
            if let Some(time) = quickest(trace, track, corner).filter(|t| *best == 0 || *t < *best) {
                *best = time;
            }
        }
    }
    if times == before {
        return;
    }
    own.known.retain(|k| k.0 != track.id);
    own.known.push((track.id.clone(), times));
    let old = own.known.len().saturating_sub(TRACKS);
    own.known.drain(..old);
    if shot.is_none() {
        own.save();
    }
}

fn turn(keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, mut library: ResMut<Library>, mut own: ResMut<Mastery>, mut was: Local<bool>) {
    if keys.just_pressed(KeyCode::KeyB) || pads.iter().any(|p| p.just_pressed(GamepadButton::RightThumb)) {
        own.open = !own.open;
    }
    if keys.any_just_pressed([KeyCode::Escape, KeyCode::Enter]) || pads.iter().any(|p| p.any_just_pressed([GamepadButton::East, GamepadButton::South, GamepadButton::Start])) {
        own.open = false;
    }
    if own.open && !*was {
        library.ask_medals(false);
    }
    *was = own.open;
}

fn close(mut commands: Commands, mut own: ResMut<Mastery>, old: Query<Entity, With<Sheet>>) {
    own.open = false;
    own.shown = None;
    for e in &old {
        commands.entity(e).despawn();
    }
}

/// The corner to work on.
struct Advice {
    corner: usize,
    cost: f32,
    words: String,
}

/// Where a run lost most, against your other runs. When they were no better anywhere, against the ghost of the next medal.
fn advice(entry: &Entry, corners: &[Corner], mine: &Trace) -> Option<Advice> {
    let track = &entry.track;
    let find = |others: &[(&Trace, &str)]| {
        let (corner, cost, other) = (0..track.laps.max(1))
            .flat_map(|lap| (0..corners.len()).map(move |k| (lap, k)))
            .filter_map(|(lap, k)| {
                let own = time_in(mine, track, &corners[k], lap)?;
                let quick = others.iter().filter_map(|o| Some((time_in(o.0, track, &corners[k], lap)?, o))).min_by(|a, b| a.0.total_cmp(&b.0))?;
                Some(((lap, k), own - quick.0, quick.1))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        if cost < 0.04 {
            return None;
        }
        let ((lap, k), by) = (corner, corner.0 * track.round());
        let (from, to) = (corners[k].from + by, (corners[k].to + by).max(corners[k].from + by + 60));
        let words = why(mine, other.0, from, to, other.1).map_or(String::new(), |w| w.1);
        let words = if track.laps > 0 && !words.is_empty() { format!("{words}, in lap {}", lap + 1) } else { words };
        Some(Advice { corner: k, cost, words })
    };
    let runs: Vec<(&Trace, &str)> =
        entry.best.iter().chain(&entry.tries).map(|t| (&**t, "on your best run")).filter(|t| !std::ptr::eq(t.0, mine)).collect();
    let best = entry.best.as_ref().map_or(u32::MAX, |b| b.run.time);
    let next = Medal::ALL.into_iter().position(|m| best > entry.medal_time(m));
    let ghost = entry.medals.as_ref().zip(next).map(|(m, i)| (&*m[i], ["the bronze ghost", "the silver ghost", "the gold ghost", "the apex ghost"][i]));
    find(&runs).or_else(|| find(&[ghost?])).or_else(|| find(&[(&*entry.pilot, "the auto driver")]))
}

#[derive(Component)]
struct Sheet;

fn show(
    mut commands: Commands,
    fonts: Res<Fonts>,
    (library, drive, screen): (Res<Library>, Option<Res<Drive>>, Res<State<Screen>>),
    pads: Query<&Gamepad>,
    mut own: ResMut<Mastery>,
    mut images: ResMut<Assets<Image>>,
    old: Query<Entity, With<Sheet>>,
) {
    // Not over a race that is still on.
    let may = *screen.get() == Screen::Menu || drive.is_some_and(|d| d.outcome.is_some());
    if !may && own.open {
        own.open = false;
    }
    let entry = library.current().filter(|e| own.open && e.proven);
    let want: Option<View> = entry.map(|e| (e.track.id.clone(), newest(e), e.medals.is_some()));
    if want == own.shown {
        return;
    }
    own.shown = want;
    for e in &old {
        commands.entity(e).despawn();
    }
    let Some(entry) = entry else { return };

    let track = &entry.track;
    let corners = corners(track);
    let times = own.times(&track.id, corners.len());
    let grades: Vec<Option<Medal>> = corners.iter().zip(&times).map(|(c, t)| grade(entry, c, *t)).collect();
    let mine = entry.tries.front().or(entry.best.as_ref());
    let advice = mine.and_then(|m| advice(entry, &corners, m));
    let weak = advice.as_ref().map(|a| a.corner);
    let gold = grades.iter().filter(|g| **g >= Some(Medal::Gold)).count();
    let holds = Holds::of(&pads);

    const WIDE: Vec2 = Vec2::new(770.0, 470.0);
    const FINE: f32 = 1.5;
    let map = images.add(picture(track, &corners, &grades, WIDE * FINE, 8.0));
    let place = frame(track, WIDE * FINE, 8.0);
    let at = |left: f32, top: f32| Node { position_type: PositionType::Absolute, left: px(left), top: px(top), ..default() };
    commands
        .spawn((
            Sheet,
            GlobalZIndex(10),
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
            BackgroundColor(night(1.0)),
        ))
        .with_children(|p| {
            p.spawn((at(56.0, 34.0), children![fonts.strong(format!("{}, corner by corner", name(track)), crate::style::TITLE, INK)]));
            p.spawn((at(56.0, 92.0), children![fonts.label(format!("{gold} of {} corners on gold or better", corners.len()), 22.0, DIM)]));

            p.spawn((Node { width: px(WIDE.x), height: px(WIDE.y), ..at(56.0, 142.0) }, ImageNode::new(map))).with_children(|p| {
                for (k, corner) in corners.iter().enumerate() {
                    // The number stands on the outside of the corner.
                    let n = &track.nodes[track.on_ring(corner.apex)];
                    let (here, out) = (n.pos.as_vec3().xz(), n.right().as_vec3().xz().normalize_or_zero() * -corner.turn.signum());
                    let spot = place(here) / FINE;
                    let away = (place(here + out) - place(here)).normalize_or(Vec2::Y);
                    let spot = (spot + away * 24.0 - 13.0).clamp(Vec2::ZERO, WIDE - 26.0);
                    badge(p, &fonts, k, grades[k], weak == Some(k), at(spot.x, spot.y));
                }
            });

            p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..at(56.0, 640.0) }).with_children(|p| match (&advice, mine) {
                (Some(a), _) => {
                    p.spawn(Node { align_items: AlignItems::Baseline, column_gap: px(16), ..default() }).with_children(|p| {
                        p.spawn(fonts.strong(format!("Work on corner {}, {}", a.corner + 1, corners[a.corner].name.to_lowercase()), 34.0, INK));
                        p.spawn(fonts.number(gap_words(a.cost), 30.0, SLOWER));
                    });
                    p.spawn(fonts.label(a.words.clone(), 22.0, INK));
                }
                (None, Some(_)) => {
                    p.spawn(fonts.strong("No weak corner in your last run", 34.0, INK));
                }
                (None, None) => {
                    p.spawn(fonts.strong("Drive here once, and every corner gets a grade", 34.0, INK));
                }
            });

            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(22), ..at(56.0, 748.0) }).with_children(|p| {
                for medal in Medal::ALL {
                    p.spawn(Node { align_items: AlignItems::Center, column_gap: px(8), ..default() }).with_children(|p| {
                        p.spawn(dot(medal.color(), 16.0));
                        p.spawn(fonts.label(format!("{medal:?}"), 18.0, DIM));
                    });
                }
            });
            p.spawn(at(44.0, 811.0)).with_children(|p| {
                button(p, &fonts, holds.name("Esc", "B"), "Back", false).observe(|_: On<PointerPress>, mut own: ResMut<Mastery>| own.open = false);
            });

            let list = Node { position_type: PositionType::Absolute, right: px(48), top: px(104), width: px(520), flex_direction: FlexDirection::Column, ..default() };
            p.spawn(list).with_children(|p| {
                row(p, false).with_children(|p| {
                    cell(p, 178.0, false, fonts.label("", 16.0, DIM));
                    cell(p, 80.0, true, fonts.label("This run", 16.0, DIM));
                    cell(p, 96.0, true, fonts.label("To best", 16.0, DIM));
                    cell(p, 114.0, true, fonts.label("Next grade", 16.0, DIM));
                });
                for (k, corner) in corners.iter().enumerate() {
                    let run = mine.and_then(|m| quickest(m, track, corner));
                    let (off, ink) = match run {
                        Some(run) if run <= times[k] => ("best".to_string(), FASTER),
                        Some(run) => {
                            let gap = (run - times[k]) as f32 / 1000.0;
                            (gap_words(gap), if gap > 0.1 { SLOWER } else { INK })
                        }
                        None => (String::new(), INK),
                    };
                    let next = Medal::ALL.into_iter().find(|&m| times[k] > limit(entry, corner, m)).filter(|_| times[k] > 0);
                    let next = next.map_or(String::new(), |m| format!("{:.2} {}", (times[k] - limit(entry, corner, m)) as f32 / 1000.0, format!("{m:?}").to_lowercase()));
                    row(p, weak == Some(k)).with_children(|p| {
                        badge(p, &fonts, k, grades[k], false, Node::default());
                        cell(p, 140.0, false, fonts.strong(corner.name, 18.0, INK));
                        cell(p, 80.0, true, fonts.number(run.map_or(String::new(), |t| format!("{:.2}", t as f32 / 1000.0)), 18.0, INK));
                        cell(p, 96.0, true, fonts.number(off, 18.0, ink));
                        cell(p, 114.0, true, fonts.number(next, 16.0, DIM));
                    });
                }
            });
        });
}

fn row<'a>(p: &'a mut ChildSpawnerCommands, marked: bool) -> EntityCommands<'a> {
    p.spawn((
        Node { height: px(37), align_items: AlignItems::Center, column_gap: px(12), padding: UiRect::horizontal(px(8)), ..default() },
        BackgroundColor(if marked { MARK.with_alpha(0.34) } else { Color::NONE }),
    ))
}

fn cell(p: &mut ChildSpawnerCommands, wide: f32, right: bool, words: impl Bundle) {
    let side = if right { JustifyContent::End } else { JustifyContent::Start };
    p.spawn(Node { width: px(wide), justify_content: side, ..default() }).with_child(words);
}

/// The number of a corner on the colour of its grade.
fn badge(p: &mut ChildSpawnerCommands, fonts: &Fonts, k: usize, grade: Option<Medal>, marked: bool, place: Node) {
    p.spawn((
        Node {
            width: px(26),
            height: px(26),
            flex_shrink: 0.0,
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::MAX,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..place
        },
        BackgroundColor(grade.map_or(Color::srgb(0.17, 0.22, 0.26), Medal::color)),
        BorderColor::all(if marked { MARK } else { Color::NONE }),
    ))
    .with_children(|p| {
        let mut words = fonts.number((k + 1).to_string(), 14.0, if grade.is_some() { night(1.0) } else { INK });
        words.4.color = Color::NONE;
        p.spawn(words);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_cover_the_whole_road() {
        for index in [0, 1, 12] {
            let track = tenths_sim::tracks::build(index);
            let all = corners(&track);
            assert!(all.len() > 3 && all.len() <= MOST, "{}: {}", track.name, all.len());
            assert_eq!(all[0].from, track.start.node);
            assert!(all.windows(2).all(|w| w[0].to == w[1].from && w[0].from < w[0].to), "{}", track.name);
            let end = if track.laps > 0 { track.start.node + track.round() } else { track.gates.last().unwrap().node };
            assert_eq!(all[all.len() - 1].to, end);
        }
    }
}
