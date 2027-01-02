//! The co-driver: calls the next corner, jump and surface early enough, with a clear sign and a short sound. How hard a
//! corner is and when it is called follows from the car and its speed, because the auto driver has shown for each car
//! how fast it can go there.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use tenths_sim::Event;
use tenths_sim::track::{Surface, Track};

use crate::bends::bends;
use crate::coach::speed;
use crate::controls::reading;
use crate::game::{Drive, Happened, Screen, Seat, Seen};
use crate::hud::{DIM, FASTER, Fonts, INK, SLOWER, night};
use crate::road::NARROW;
use crate::library::{Entry, Library, Trace, folder, way_in};
use crate::shot::Shot;
use crate::sound::Loud;
use crate::synth::{Kind, Strike};

/// As long as nobody asks for more, it only talks in the first tries on a track.
const TRIES: u32 = 3;
/// Seconds between a call and the moment you have to do something.
const LEAD: f32 = 1.5;
/// How many signs stand side by side.
const SIGNS: usize = 3;

pub struct CoDriverPlugin;

impl Plugin for CoDriverPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Signs>()
            .init_resource::<CoDriver>()
            .add_systems(Startup, |mut own: ResMut<CoDriver>, shot: Option<Res<Shot>>| match shot {
                Some(shot) => own.mode = if shot.notes { Mode::On } else { Mode::Off },
                None => own.load(),
            })
            .add_systems(OnEnter(Screen::Race), hang)
            .add_systems(OnExit(Screen::Race), take_down)
            .add_systems(Update, (choose.run_if(not(reading)), call, show).chain().after(crate::camera::Followed).run_if(in_state(Screen::Race)));
    }
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
enum Mode {
    /// Only in the first tries on a track.
    #[default]
    First,
    On,
    Off,
}

impl Mode {
    const ALL: [(Mode, &'static str, &'static str); 3] =
        [(Mode::First, "first", "Co-driver in your first tries on a track"), (Mode::On, "on", "Co-driver on"), (Mode::Off, "off", "Co-driver off")];

    fn row(self) -> usize {
        Mode::ALL.iter().position(|m| m.0 == self).unwrap_or(0)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    /// To the right, and how hard it bites, from 0 for flat out to 4.
    Bend(bool, usize),
    Jump,
    Loop,
    Ice,
    Water,
    Magnet,
    Narrow,
}

impl What {
    /// Its picture in `Signs`.
    fn picture(self) -> usize {
        match self {
            What::Bend(_, bite) => bite,
            What::Jump => 5,
            What::Loop => 6,
            What::Ice => 7,
            What::Water => 8,
            What::Magnet => 9,
            What::Narrow => 10,
        }
    }

    fn ink(self) -> Color {
        match self {
            What::Bend(_, 0) => FASTER,
            What::Bend(_, 1) => Color::srgb(0.72, 0.92, 0.45),
            What::Bend(_, 2) => Color::srgb(1.0, 0.84, 0.35),
            What::Bend(_, 3) => Color::srgb(1.0, 0.64, 0.28),
            What::Bend(..) => SLOWER,
            What::Ice | What::Water => Color::srgb(0.55, 0.84, 1.0),
            _ => INK,
        }
    }
}

/// Something the co-driver has to say.
#[derive(Clone, Debug)]
struct Call {
    /// Where it begins and where its sign goes away, in nodes from the first one over all laps.
    at: usize,
    gone: usize,
    what: What,
    /// How fast the car can be there, in metres per second.
    slow: f32,
    words: String,
}

/// How often you have started on a track, and what is being called right now.
#[derive(Resource, Default)]
struct CoDriver {
    mode: Mode,
    tries: Vec<(String, u32)>,
    /// The track the calls are for.
    track: String,
    calls: Vec<Call>,
    /// The first one that was not called yet, and those whose signs stand.
    next: usize,
    signs: Vec<usize>,
    way: f32,
    starts: u32,
    /// Seconds that the words about the co-driver itself stay.
    told: f32,
}

impl CoDriver {
    fn load(&mut self) {
        let Some(text) = folder().and_then(|f| crate::disk::read_to_string(f.join("notes")).ok()) else { return };
        let mut lines = text.lines();
        let word = lines.next().unwrap_or_default();
        self.mode = Mode::ALL.iter().find(|m| m.1 == word).map_or(Mode::First, |m| m.0);
        self.tries = lines.filter_map(|l| l.rsplit_once(' ')).filter_map(|(id, n)| Some((id.to_string(), n.parse().ok()?))).collect();
    }

    fn save(&self) {
        let Some(folder) = folder() else { return };
        let mut text = format!("{}\n", Mode::ALL[self.mode.row()].1);
        for (id, count) in &self.tries {
            text += &format!("{id} {count}\n");
        }
        if let Err(e) = crate::disk::create_dir_all(&folder).and_then(|_| crate::disk::write(folder.join("notes"), text)) {
            warn!("could not save the co-driver: {e}");
        }
    }

    fn tries(&self, track: &str) -> u32 {
        self.tries.iter().find(|t| t.0 == track).map_or(0, |t| t.1)
    }

    /// One more start on a track. Gives whether there is something new to keep.
    fn count(&mut self, track: &str) -> bool {
        match self.tries.iter_mut().find(|t| t.0 == track) {
            Some(known) if known.1 > TRIES => return false,
            Some(known) => known.1 += 1,
            None => self.tries.push((track.to_string(), 1)),
        }
        true
    }
}

/// K or the D-pad down: first tries, on, off.
fn choose(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    shot: Option<Res<Shot>>,
    drive: Option<Res<Drive>>,
    mut happened: MessageReader<Happened>,
    mut own: ResMut<CoDriver>,
) {
    own.told -= time.delta_secs();
    let mut changed = false;
    let free = drive.as_ref().is_some_and(|d| !d.drill.on() && d.outcome.is_none());
    if keys.just_pressed(KeyCode::KeyK) || free && pads.iter().any(|p| p.just_pressed(GamepadButton::DPadDown)) {
        own.mode = Mode::ALL[(own.mode.row() + 1) % Mode::ALL.len()].0;
        own.told = 2.2;
        changed = true;
    }
    let started = happened.read().any(|h| h.1 == Event::Start);
    if started && drive.is_some_and(|d| !d.auto) {
        let track = own.track.clone();
        changed |= own.count(&track);
    }
    if changed && shot.is_none() {
        own.save();
    }
}

/// How hard a corner bites: the speed the car can keep there, against the fastest it can go.
fn bite(slow: f32, top: f32) -> usize {
    [0.90, 0.74, 0.55, 0.36].iter().take_while(|share| slow < top * **share).count()
}

/// The places where a stretch of nodes begins that all have something, and where it ends.
fn stretches(track: &Track, has: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let mut all: Vec<(usize, usize)> = Vec::new();
    for i in (track.start.node..track.nodes.len()).filter(|&i| has(i)) {
        match all.last_mut() {
            Some(last) if last.1 + 1 == i => last.1 = i,
            _ => all.push((i, i)),
        }
    }
    all
}

/// Everything there is to say about one lap.
fn lap(track: &Track, pilot: &Trace) -> Vec<Call> {
    let top = track.make.nature().top as f32;
    let nodes = &track.nodes;
    // The auto driver has been everywhere, or the car is thought to go at a middle speed.
    let fast = |i: usize| {
        let i = if track.laps > 0 && i < track.start.node { i + track.round() } else { i };
        Some(speed(pilot, i)).filter(|v| *v > 3.0).unwrap_or(top * 0.6)
    };
    let mut calls: Vec<Call> = Vec::new();
    for bend in bends(track) {
        let slow = (bend.from..=bend.to).step_by(2).map(fast).fold(f32::MAX, f32::min);
        let hard = bite(slow, top);
        // Nobody has to know about a bend that needs no hand on the brake and hardly one on the wheel.
        if hard == 0 && bend.turn.abs() < 40.0 {
            continue;
        }
        let mut words = ["Flat out", "Easy", "Medium", "Tight", "Very tight"][hard].to_string();
        if bend.closes && hard > 0 {
            words += ", closes";
        } else if bend.turn.abs() > 130.0 && hard < 4 {
            words += ", long";
        }
        calls.push(Call { at: bend.from, gone: bend.apex, what: What::Bend(bend.turn > 0.0, hard), slow, words });
    }
    let mut say = |at: usize, what: What, slow: f32, words: String| calls.push(Call { at, gone: at + 6, what, slow, words });
    for (from, _) in stretches(track, |i| !nodes[i].road) {
        let want = fast(from.saturating_sub(2));
        say(from, What::Jump, want, format!("Jump, {:.0} km/h", (want * 3.6 / 5.0).round() * 5.0));
    }
    for (from, to) in stretches(track, |i| nodes[i].up.y < 0.1) {
        let climbs = (from..=to).any(|i| nodes[i].fwd.y.abs() > 0.7);
        let at = from.saturating_sub(14).max(track.start.node);
        say(at, What::Loop, top, if climbs { "Loop, stay on the gas" } else { "The road rolls over" }.into());
    }
    for (skin, what, words) in [
        (Surface::Ice, What::Ice, "Ice"),
        (Surface::Wet, What::Water, "Water on the road"),
        (Surface::Water, What::Water, "Ford"),
        (Surface::Deck, What::Magnet, "Magnet road"),
    ] {
        let mut end = 0;
        for (from, to) in stretches(track, |i| nodes[i].skin == skin && nodes[i].road) {
            // A short piece of another kind in between is no news.
            if to - from >= 6 && (end == 0 || from > end + 40) {
                say(from, what, fast(from), words.into());
            }
            end = to;
        }
    }
    for (from, to) in stretches(track, |i| nodes[i].road && nodes[i].half < NARROW) {
        if to - from >= 6 {
            say(from, What::Narrow, fast(from), "Narrow".into());
        }
    }
    calls.sort_by_key(|c| c.at);
    // Of two things at the same place the first one is enough, but never at the price of a corner.
    calls.dedup_by(|b, a| b.at.abs_diff(a.at) < 12 && !matches!(b.what, What::Bend(..)) && !matches!(a.what, What::Bend(..)));
    calls
}

/// The calls of all laps.
fn write_notes(entry: &Entry) -> Vec<Call> {
    let track = &entry.track;
    let one = lap(track, &entry.pilot);
    let later = |call: &Call, by: usize| Call { at: call.at + by, gone: call.gone + by, ..call.clone() };
    (0..track.laps.max(1)).flat_map(|l| one.iter().map(move |c| (c, l)).map(|(c, l)| later(c, l * track.round())).collect::<Vec<_>>()).collect()
}

/// Metres before its place that something has to be called: time to hear it, and the way the brakes need.
fn early(call: &Call, speed: f32, brake: f32) -> f32 {
    let stop = (speed * speed - call.slow * call.slow).max(0.0) / (2.0 * brake * 0.75);
    (speed * LEAD + stop).clamp(24.0, 320.0)
}

/// Follows the car along the road and calls what comes next.
fn call(
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    seat: Single<(&Seat, &Seen)>,
    shot: Option<Res<Shot>>,
    mut own: ResMut<CoDriver>,
    mut loud: MessageWriter<Loud>,
) {
    let own = &mut *own;
    let Some(drive) = drive else { return };
    let Some(entry) = library.entries[drive.index].as_ref() else { return };
    let (seat, seen) = *seat;
    let (race, track) = (&seat.race, &entry.track);
    if own.track != track.id {
        own.track = track.id.clone();
        own.calls = write_notes(entry);
        own.starts = u32::MAX;
    }
    let before = own.way;
    if own.starts != seat.starts {
        own.starts = seat.starts;
        own.way = track.start.node as f32;
        own.next = 0;
        own.signs.clear();
    }
    let talks = match own.mode {
        Mode::On => true,
        Mode::Off => false,
        Mode::First => own.tries(&track.id) <= TRIES,
    };
    if !talks || race.finished.is_some() || drive.auto && shot.is_none() || drive.show > 0.0 {
        own.signs.clear();
        return;
    }
    own.way = way_in(track, seen.pos, own.way, race.splits.len() / track.gates.len());
    let way = own.way;
    if way + 8.0 < before {
        // Back at a checkpoint: what lies ahead is called again.
        own.signs.clear();
        own.next = own.calls.partition_point(|c| (c.at as f32) < way);
    }
    let brake = race.car.make.nature().brake as f32;
    let mut wait = 0.0;
    while let Some(call) = own.calls.get(own.next) {
        let far = call.at as f32 - way;
        if far > early(call, seen.speed.max(16.0), brake) {
            break;
        }
        if far > 0.0 {
            own.signs.push(own.next);
            for (i, (kind, pan)) in tune(call.what).into_iter().enumerate() {
                loud.write(Loud(Strike { kind, loud: 0.50, wait: wait + i as f32 * 0.085, pan }));
            }
            wait += 0.36;
        }
        own.next += 1;
    }
    let calls = &own.calls;
    own.signs.retain(|&i| calls[i].gone as f32 > way);
}

/// The sound of a call. Right goes up and left goes down, each on its own side, and the harder the corner the lower.
fn tune(what: What) -> Vec<(Kind, f32)> {
    match what {
        What::Bend(right, bite) => {
            let low = [880.0f32, 784.0, 659.3, 523.3, 392.0][bite];
            let mut notes = vec![low, low * 1.5];
            if !right {
                notes.reverse();
            }
            if bite >= 3 {
                notes.push(notes[1]);
            }
            let pan = if right { 0.75 } else { -0.75 };
            notes.into_iter().map(|n| (Kind::Pluck(n), pan)).collect()
        }
        What::Jump => [523.3, 659.3, 784.0, 1046.5].map(|n| (Kind::Pluck(n), 0.0)).to_vec(),
        What::Loop => [523.3, 784.0, 1046.5, 784.0, 523.3].map(|n| (Kind::Pluck(n), 0.0)).to_vec(),
        What::Ice | What::Water => [1568.0, 1318.5].map(|n| (Kind::Bell(n), 0.0)).to_vec(),
        _ => [587.3, 587.3].map(|n| (Kind::Warn(n), 0.0)).to_vec(),
    }
}

#[derive(Component)]
struct Dash;

/// One of the signs, the nearest first.
#[derive(Component)]
struct Sign(usize);

#[derive(Component)]
struct SignPicture(usize);

#[derive(Component, PartialEq)]
enum SignText {
    Name(usize),
    Far(usize),
    /// About the co-driver itself.
    Own,
}

fn hang(mut commands: Commands, fonts: Res<Fonts>, signs: Res<Signs>) {
    commands
        .spawn((
            Dash,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(18),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(6),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn((Pickable::IGNORE, Node { column_gap: px(8), align_items: AlignItems::Start, ..default() })).with_children(|p| {
                for i in 0..SIGNS {
                    // The next one is the one to read.
                    let (size, letters) = if i == 0 { (74.0, 22.0) } else { (44.0, 16.0) };
                    p.spawn((
                        Sign(i),
                        Pickable::IGNORE,
                        Visibility::Hidden,
                        Node { display: Display::None, align_items: AlignItems::Center, column_gap: px(12), padding: UiRect::axes(px(14), px(8)), ..default() },
                        BackgroundColor(night(if i == 0 { 0.78 } else { 0.50 })),
                    ))
                    .with_children(|p| {
                        p.spawn((SignPicture(i), Node { width: px(size), height: px(size), ..default() }, ImageNode::new(signs.0[0].clone())));
                        p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                            p.spawn((SignText::Name(i), fonts.strong("", letters, INK)));
                            p.spawn((SignText::Far(i), fonts.number("", letters, DIM)));
                        });
                    });
                }
            });
            p.spawn((SignText::Own, fonts.strong("", 22.0, INK)));
        });
}

fn take_down(mut commands: Commands, old: Query<Entity, With<Dash>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
}

fn show(
    own: Res<CoDriver>,
    signs: Res<Signs>,
    mut boards: Query<(&Sign, &mut Node, &mut Visibility)>,
    mut pictures: Query<(&SignPicture, &mut ImageNode)>,
    mut texts: Query<(&SignText, &mut Text)>,
) {
    let of = |i: usize| own.signs.get(i).map(|&k| &own.calls[k]);
    for (sign, mut node, mut visible) in &mut boards {
        let there = of(sign.0).is_some();
        let display = if there { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        visible.set_if_neq(if there { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (picture, mut image) in &mut pictures {
        let Some(call) = of(picture.0) else { continue };
        let (handle, ink) = (&signs.0[call.what.picture()], call.what.ink());
        // They are drawn for the right side.
        let flip = matches!(call.what, What::Bend(false, _));
        if image.image != *handle || image.color != ink || image.flip_x != flip {
            image.image = handle.clone();
            image.color = ink;
            image.flip_x = flip;
        }
    }
    for (what, mut text) in &mut texts {
        let words = match what {
            SignText::Name(i) => of(*i).map_or(String::new(), |c| c.words.clone()),
            SignText::Far(i) => of(*i).map_or(String::new(), |c| {
                let far = c.at as f32 - own.way;
                if far < 5.0 { "now".into() } else { format!("{:.0} m", (far / 10.0).ceil() * 10.0) }
            }),
            SignText::Own if own.told > 0.0 => Mode::ALL[own.mode.row()].2.into(),
            SignText::Own => String::new(),
        };
        text.set_if_neq(Text(words));
    }
}

/// The pictures on the signs, white on nothing.
#[derive(Resource)]
struct Signs(Vec<Handle<Image>>);

impl FromWorld for Signs {
    fn from_world(world: &mut World) -> Signs {
        let mut images = world.resource_mut::<Assets<Image>>();
        let bends = [(22.0, 1.3), (42.0, 0.9), (78.0, 0.52), (118.0, 0.38), (168.0, 0.27)].map(|(turn, radius)| corner(turn, radius));
        let v = Vec2::new;
        let round = |middle: Vec2, r: f32, from: f32, to: f32| -> Vec<Vec2> {
            (0..=20).map(|i| (from + (to - from) * i as f32 / 20.0).to_radians()).map(|a| middle + r * Vec2::new(a.cos(), a.sin())).collect()
        };
        let wave = |y: f32| -> Vec<Vec2> { (0..=24).map(|i| i as f32 / 24.0 * 1.6 - 0.8).map(|x| Vec2::new(x, y + 0.10 * (x * 9.0).sin())).collect() };
        let others = [
            // A ramp, the way through the air and the road behind it.
            vec![vec![v(-0.85, -0.55), v(-0.25, -0.25)], vec![v(0.45, -0.60), v(0.85, -0.60)], round(v(0.14, -0.30), 0.42, 160.0, 20.0), vec![v(0.38, -0.02), v(0.54, -0.20), v(0.66, 0.02)]],
            vec![round(v(0.0, 0.12), 0.52, -90.0, 270.0), vec![v(-0.85, -0.44), v(0.85, -0.44)]],
            (0..3)
                .flat_map(|i| {
                    let to = Vec2::from_angle((i as f32 * 60.0 + 30.0).to_radians());
                    let twig = |s: f32| vec![to * s * 0.50 + to.perp() * 0.20, to * s * 0.34, to * s * 0.50 - to.perp() * 0.20];
                    [vec![to * -0.78, to * 0.78], twig(1.0), twig(-1.0)]
                })
                .collect(),
            vec![wave(0.42), wave(0.0), wave(-0.42)],
            vec![[vec![v(-0.48, 0.70)], round(v(0.0, -0.05), 0.48, 180.0, 360.0), vec![v(0.48, 0.70)]].concat(), vec![v(-0.62, 0.42), v(-0.34, 0.42)], vec![v(0.34, 0.42), v(0.62, 0.42)]],
            vec![vec![v(-0.75, -0.8), v(-0.22, 0.0), v(-0.22, 0.8)], vec![v(0.75, -0.8), v(0.22, 0.0), v(0.22, 0.8)]],
        ];
        Signs(bends.into_iter().chain(others).map(|lines| images.add(draw(&lines))).collect())
    }
}

/// An arrow that turns right by so many degrees, as large as it can be.
fn corner(turn: f32, radius: f32) -> Vec<Vec<Vec2>> {
    let mut way = vec![Vec2::ZERO, Vec2::new(0.0, 0.55)];
    let steps = 18;
    let part = turn.to_radians() / steps as f32;
    let mut ahead = Vec2::Y;
    for _ in 0..steps {
        ahead = Vec2::from_angle(-part).rotate(ahead);
        way.push(way[way.len() - 1] + ahead * radius * part);
    }
    way.push(way[way.len() - 1] + ahead * 0.34);
    let tip = way[way.len() - 1];
    let barb = |side: f32| tip - Vec2::from_angle(side * 0.72).rotate(ahead) * 0.34;
    let mut lines = vec![way, vec![barb(1.0), tip, barb(-1.0)]];
    let whole = lines.iter().flatten().fold(Rect::EMPTY, |r, p| r.union_point(*p));
    let scale = 1.6 / whole.size().max_element();
    for p in lines.iter_mut().flatten() {
        *p = (*p - whole.center()) * scale;
    }
    lines
}

/// Thick lines in a square from -1 to 1.
fn draw(lines: &[Vec<Vec2>]) -> Image {
    const SIZE: usize = 128;
    let mut pixels = Vec::with_capacity(SIZE * SIZE * 4);
    for i in 0..SIZE * SIZE {
        let p = (Vec2::new((i % SIZE) as f32, (i / SIZE) as f32) + 0.5) / SIZE as f32 * 2.0 - 1.0;
        let p = Vec2::new(p.x, -p.y);
        let near = lines.iter().flat_map(|l| l.windows(2)).map(|w| {
            let along = w[1] - w[0];
            p.distance(w[0] + along * ((p - w[0]).dot(along) / along.length_squared().max(1e-6)).clamp(0.0, 1.0))
        });
        let far = near.fold(f32::MAX, f32::min);
        let alpha = ((0.105 - far) * SIZE as f32 / 2.0 + 0.5).clamp(0.0, 1.0);
        pixels.extend([255, 255, 255, (alpha * 255.0) as u8]);
    }
    Image::new(
        Extent3d { width: SIZE as u32, height: SIZE as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}
