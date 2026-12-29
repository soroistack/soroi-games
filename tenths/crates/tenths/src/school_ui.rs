//! What the driving school shows: the page with the lessons, the help while you drive, and the page of the coach.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use tenths_sim::lessons::{LESSONS, Mark, Need, Skill};

use crate::game::{Drive, Screen, Seat, Seen};
use crate::hud::{DIM, FASTER, Fonts, INK, Pop, SLOWER, keys, night};
use crate::library::clock;
use crate::parts::{Holds, MARK, button, foot, light_up, wheel};
use crate::school::{Ask, School, Stage};
use crate::style::{self, Comes};

const GOLD: Color = Color::srgb(1.0, 0.80, 0.30);
const ROAD: Color = Color::srgba(0.98, 0.97, 0.94, 0.24);
const WATER: Color = Color::srgb(0.42, 0.74, 0.96);

pub struct SchoolUiPlugin;

impl Plugin for SchoolUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Art>()
            .add_systems(OnExit(Screen::School), clear)
            .add_systems(OnExit(Screen::Lesson), clear)
            .add_systems(Update, (choose, page).chain().run_if(in_state(Screen::School)))
            .add_systems(Update, (press, lesson, (steps, live, marks, help, fly, burst, fall)).chain().run_if(in_state(Screen::Lesson)));
    }
}

#[derive(Component)]
struct Root;

fn clear(mut commands: Commands, old: Query<Entity, With<Root>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
}

// Pictures

#[derive(Resource)]
struct Art {
    skills: [Handle<Image>; 6],
    /// White, so each place gives them their own colour.
    star: Handle<Image>,
    open_star: Handle<Image>,
    ring: Handle<Image>,
    cross: Handle<Image>,
}

impl FromWorld for Art {
    fn from_world(world: &mut World) -> Art {
        let mut images = world.resource_mut::<Assets<Image>>();
        let mut small = |far: fn(Vec2) -> f32| {
            let mut canvas = Canvas::new(UVec2::splat(144), 144.0 / 100.0);
            canvas.fill(Color::WHITE, |p| far(p - 50.0));
            images.add(canvas.image())
        };
        let star_image = small(|p| star(p, 40.0) - 5.0);
        let open_star = small(|p| (star(p, 40.0) - 2.0).abs() - 2.6);
        let ring = small(|p| (p.length() - 27.0).abs() - 4.0);
        let cross = small(|p| {
            let (a, b) = (Vec2::splat(20.0), Vec2::new(20.0, -20.0));
            to_piece(p, -a, a).min(to_piece(p, -b, b)) - 5.0
        });
        let skills = LESSONS.map(|l| images.add(picture(l.skill)));
        Art { skills, star: star_image, open_star, ring, cross }
    }
}

/// A picture with its own units, painted layer on layer with soft edges.
struct Canvas {
    size: UVec2,
    scale: f32,
    ink: Vec<Vec4>,
}

impl Canvas {
    fn new(size: UVec2, scale: f32) -> Canvas {
        Canvas { size, scale, ink: vec![Vec4::ZERO; (size.x * size.y) as usize] }
    }

    /// Paints where the distance is below 0.
    fn fill(&mut self, color: Color, far: impl Fn(Vec2) -> f32) {
        let color = color.to_srgba();
        let wide = self.size.x as usize;
        for (i, ink) in self.ink.iter_mut().enumerate() {
            let p = (Vec2::new((i % wide) as f32, (i / wide) as f32) + 0.5) / self.scale;
            let over = (0.5 - far(p) * self.scale).clamp(0.0, 1.0) * color.alpha;
            if over > 0.0 {
                let alpha = over + ink.w * (1.0 - over);
                let mixed = (Vec3::new(color.red, color.green, color.blue) * over + ink.truncate() * ink.w * (1.0 - over)) / alpha;
                *ink = mixed.extend(alpha);
            }
        }
    }

    fn line(&mut self, color: Color, half: f32, points: &[Vec2]) {
        self.fill(color, |p| points.windows(2).map(|w| to_piece(p, w[0], w[1])).fold(f32::MAX, f32::min) - half);
    }

    fn dashes(&mut self, color: Color, half: f32, points: &[Vec2]) {
        self.fill(color, |p| points.chunks_exact(2).map(|w| to_piece(p, w[0], w[1])).fold(f32::MAX, f32::min) - half);
    }

    /// A line that ends in an arrow.
    fn arrow(&mut self, color: Color, half: f32, points: &[Vec2]) {
        self.line(color, half, points);
        if let [.., a, b] = points {
            let way = (*b - *a).normalize_or_zero() * 9.0;
            let side = way.perp() * 0.8;
            self.line(color, half, &[*b - way + side, *b, *b - way - side]);
        }
    }

    /// The car from above, its nose this way.
    fn car(&mut self, at: Vec2, angle: f32) {
        self.fill(MARK, |p| block(p, at, angle, Vec2::new(14.0, 7.5), 3.5));
        self.fill(night(0.8), |p| block(p, at - Vec2::from_angle(angle) * 1.5, angle, Vec2::new(5.0, 5.0), 2.0));
    }

    fn image(self) -> Image {
        let pixels = self.ink.into_iter().flat_map(|c| c.to_array().map(|v| (v * 255.0).round() as u8)).collect();
        Image::new(
            Extent3d { width: self.size.x, height: self.size.y, depth_or_array_layers: 1 },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        )
    }
}

fn to_piece(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let way = b - a;
    let t = ((p - a).dot(way) / way.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + way * t)
}

/// Distance to a box with round corners.
fn block(p: Vec2, at: Vec2, angle: f32, half: Vec2, round: f32) -> f32 {
    let q = Vec2::from_angle(-angle).rotate(p - at).abs() - half + round;
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - round
}

/// Distance to a star with five points, one of them up.
fn star(p: Vec2, r: f32) -> f32 {
    let a = Vec2::new(0.809_017, -0.587_785);
    let b = Vec2::new(-a.x, a.y);
    let mut p = Vec2::new(p.x.abs(), -p.y);
    p -= 2.0 * a.dot(p).max(0.0) * a;
    p -= 2.0 * b.dot(p).max(0.0) * b;
    p = Vec2::new(p.x.abs(), p.y - r);
    let side = 0.5 * Vec2::new(-a.y, a.x) - Vec2::Y;
    let h = (p.dot(side) / side.length_squared()).clamp(0.0, r);
    (p - side * h).length() * (p.y * side.x - p.x * side.y).signum()
}

fn curve(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> Vec<Vec2> {
    let [a, b, c] = [a, b, c].map(Vec2::from);
    (0..=23).map(|i| i as f32 / 23.0).map(|t| a.lerp(b, t).lerp(b.lerp(c, t), t)).collect()
}

/// What a lesson is about, 200 by 110.
fn picture(skill: Skill) -> Image {
    let mut c = Canvas::new(UVec2::new(400, 220), 2.0);
    let v = Vec2::new;
    match skill {
        Skill::Line => {
            c.line(ROAD, 20.0, &curve((40.0, 135.0), (40.0, 32.0), (215.0, 32.0)));
            c.arrow(GOLD, 2.4, &curve((27.0, 108.0), (60.0, 44.0), (186.0, 19.0)));
        }
        Skill::Brake => {
            let mut road = vec![v(-20.0, 80.0), v(95.0, 80.0)];
            road.extend(curve((95.0, 80.0), (164.0, 80.0), (164.0, -20.0)));
            c.line(ROAD, 20.0, &road);
            for x in [76.0, 90.0, 104.0] {
                c.line(MARK, 3.0, &[v(x, 66.0), v(x, 94.0)]);
            }
            c.car(v(34.0, 80.0), 0.0);
        }
        Skill::Slide => {
            c.line(ROAD, 22.0, &curve((-20.0, 96.0), (110.0, 108.0), (212.0, 4.0)));
            c.line(INK, 1.8, &curve((-6.0, 91.0), (60.0, 98.0), (103.0, 83.0)));
            c.line(INK, 1.8, &curve((-6.0, 103.0), (62.0, 110.0), (112.0, 91.0)));
            c.car(v(115.0, 77.0), -0.98);
        }
        Skill::Jump => {
            c.line(ROAD, 5.0, &[v(-10.0, 94.0), v(36.0, 92.0), v(70.0, 74.0)]);
            c.line(ROAD, 5.0, &[v(134.0, 82.0), v(164.0, 95.0), v(210.0, 97.0)]);
            c.dashes(GOLD, 2.2, &curve((72.0, 62.0), (106.0, 2.0), (140.0, 72.0)));
            c.fill(MARK, |p| block(p, v(106.0, 26.0), 0.0, v(17.0, 5.0), 3.0));
            c.fill(MARK, |p| block(p, v(103.0, 20.0), 0.0, v(8.0, 5.0), 3.0));
            for x in [95.0, 117.0] {
                c.fill(INK, |p| p.distance(v(x, 31.0)) - 4.2);
            }
        }
        Skill::Wall => {
            let mut road = vec![v(14.0, 95.0), v(96.0, 95.0)];
            road.extend(curve((96.0, 95.0), (178.0, 95.0), (180.0, 10.0)));
            c.line(ROAD, 5.0, &road);
            c.arrow(GOLD, 2.4, &curve((38.0, 80.0), (118.0, 82.0), (142.0, 34.0)));
            c.fill(MARK, |p| block(p, v(161.0, 47.0), -1.32, v(12.0, 5.5), 3.0));
            c.fill(MARK, |p| block(p, v(154.0, 45.0), -1.32, v(7.0, 4.5), 3.0));
        }
        Skill::Wet => {
            c.line(ROAD, 23.0, &curve((-20.0, 84.0), (90.0, 92.0), (220.0, 58.0)));
            for (at, half) in [(v(62.0, 93.0), v(23.0, 7.5)), (v(134.0, 68.0), v(25.0, 7.5))] {
                c.fill(WATER, |p| (((p - at) / half).length() - 1.0) * half.y);
            }
            let mut way = curve((4.0, 86.0), (52.0, 66.0), (98.0, 81.0));
            way.extend(curve((98.0, 81.0), (140.0, 95.0), (190.0, 66.0)));
            c.arrow(GOLD, 2.2, &way);
            for (x, y) in [(28.0, 18.0), (62.0, 34.0), (94.0, 12.0), (126.0, 30.0), (160.0, 14.0)] {
                c.line(WATER, 2.0, &[v(x, y), v(x - 5.0, y + 14.0)]);
            }
        }
    }
    c.image()
}

// The page with the lessons

fn ask(p: &mut ChildSpawnerCommands, fonts: &Fonts, key: &str, does: &str, main: bool, ask: Ask) {
    button(p, fonts, key, does, main).observe(move |_: On<PointerPress>, mut asks: MessageWriter<Ask>| {
        asks.write(ask.clone());
    });
}

fn choose(keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, school: Res<School>, mut asks: MessageWriter<Ask>) {
    let pressed = |codes: [KeyCode; 2], button| keys.any_just_pressed(codes) || pads.iter().any(|p| p.just_pressed(button));
    let count = LESSONS.len();
    if pressed([KeyCode::ArrowRight, KeyCode::KeyD], GamepadButton::DPadRight) {
        asks.write(Ask::Pick((school.at + 1) % count));
    } else if pressed([KeyCode::ArrowLeft, KeyCode::KeyA], GamepadButton::DPadLeft) {
        asks.write(Ask::Pick((school.at + count - 1) % count));
    } else if pressed([KeyCode::Enter, KeyCode::Space], GamepadButton::South) {
        asks.write(Ask::Start(school.at));
    } else if pressed([KeyCode::Escape; 2], GamepadButton::East) {
        asks.write(Ask::Leave);
    }
}

fn stars(p: &mut ChildSpawnerCommands, art: &Art, kept: u8, size: f32) {
    p.spawn((Node { column_gap: px(size * 0.12), ..default() }, Pickable::IGNORE)).with_children(|p| {
        for i in 0..3 {
            let have = kept >> i & 1 == 1;
            let (image, ink) = if have { (&art.star, GOLD) } else { (&art.open_star, INK.with_alpha(0.55)) };
            p.spawn((Node { width: px(size), height: px(size), ..default() }, ImageNode::new(image.clone()).with_color(ink), Pickable::IGNORE));
        }
    });
}

type Shown = (usize, [u8; 6], [Option<u32>; 6], bool, Holds);

fn page(
    mut commands: Commands,
    fonts: Res<Fonts>,
    art: Res<Art>,
    school: Res<School>,
    pads: Query<&Gamepad>,
    old: Query<Entity, With<Root>>,
    mut was: Local<Option<Shown>>,
) {
    let holds = Holds::of(&pads);
    let now = Some((school.at, school.kept, school.best, school.waiting(), holds));
    if *was == now && !old.is_empty() {
        return;
    }
    *was = now;
    for e in &old {
        commands.entity(e).despawn();
    }
    let at = school.at;
    let lesson = &LESSONS[at];
    commands
        .spawn((
            Root,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: style::page(),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_bottom(vec![
                ColorStop::percent(night(0.86), 0),
                ColorStop::percent(night(0.50), 20),
                ColorStop::percent(night(0.30), 32),
                ColorStop::percent(night(0.82), 50),
                ColorStop::percent(night(0.94), 100),
            ])),
        ))
        .with_children(|p| {
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Start, ..default() }).with_children(|p| {
                p.spawn(fonts.strong("Driving school", style::TITLE, INK));
                p.spawn(Node { align_items: AlignItems::Center, column_gap: px(10), ..default() }).with_children(|p| {
                    p.spawn((Node { width: px(34), height: px(34), ..default() }, ImageNode::new(art.star.clone()).with_color(GOLD)));
                    p.spawn(fonts.strong(format!("{} of {} stars", school.total(), LESSONS.len() * 3), 26.0, INK));
                });
            });
            p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(28), ..default() }).with_children(|p| {
                p.spawn((Comes::with_page(-70.0, 0.0), Node { flex_direction: FlexDirection::Column, row_gap: px(4), ..default() })).with_children(|p| {
                    p.spawn(fonts.strong(lesson.name, style::NAME, INK));
                    p.spawn(fonts.strong(lesson.goal, 28.0, INK));
                    p.spawn(Node { align_items: AlignItems::Center, column_gap: px(18), margin: UiRect::top(px(12)), ..default() }).with_children(|p| {
                        stars(p, &art, school.kept[at], 44.0);
                        if let Some(time) = school.best[at] {
                            p.spawn(fonts.number(clock(time), 28.0, INK));
                            p.spawn(fonts.label("Your best", 22.0, DIM));
                        }
                    });
                });
                p.spawn((Comes::with_page(0.0, 70.0), Node { column_gap: px(16), ..default() })).with_children(|p| {
                    for i in 0..LESSONS.len() {
                        choice(p, &fonts, &art, &school, i);
                    }
                });
                foot(
                    p,
                    |p| ask(p, &fonts, holds.name("Esc", "B"), "Home", false, Ask::Leave),
                    |p| ask(p, &fonts, holds.name("Enter", "A"), if school.waiting() { "Getting ready" } else { "Start" }, true, Ask::Start(at)),
                );
            });
        });
}

/// One lesson in the row. A click picks it, a second one starts it.
fn choice(p: &mut ChildSpawnerCommands, fonts: &Fonts, art: &Art, school: &School, i: usize) {
    let on = school.at == i;
    let ink = if on { INK } else { DIM };
    let rest = night(if on { 0.95 } else { 0.62 });
    let mut item = p.spawn((
        Node {
            flex_grow: 1.0,
            flex_basis: px(0),
            // The picture may not make the card wider than its share.
            min_width: px(0),
            flex_direction: FlexDirection::Column,
            row_gap: px(6),
            padding: px(12).all(),
            border: px(3).all(),
            border_radius: BorderRadius::all(px(style::ROUND)),
            ..default()
        },
        BorderColor::all(if on { MARK } else { Color::NONE }),
        BackgroundColor(rest),
    ));
    item.observe(move |_: On<PointerPress>, mut asks: MessageWriter<Ask>| {
        asks.write(if on { Ask::Start(i) } else { Ask::Pick(i) });
    })
    .with_children(|p| {
        p.spawn((
            Node { width: percent(100), aspect_ratio: Some(200.0 / 110.0), ..default() },
            ImageNode::new(art.skills[i].clone()).with_color(Color::WHITE.with_alpha(if on { 1.0 } else { 0.62 })),
            Pickable::IGNORE,
        ));
        p.spawn((fonts.strong(LESSONS[i].name, 20.0, ink), Pickable::IGNORE));
        stars(p, art, school.kept[i], 24.0);
    });
    light_up(&mut item, rest, night(0.95));
}

// In a lesson

/// What the big button after a run does: again until all stars are there, then on.
fn onward(school: &School) -> Ask {
    if school.stars(school.at) < 3 {
        Ask::Again
    } else if school.at + 1 < LESSONS.len() {
        Ask::Next
    } else {
        Ask::Leave
    }
}

fn press(keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, school: Res<School>, mut asks: MessageWriter<Ask>) {
    let pad = |button| pads.iter().any(|p| p.just_pressed(button));
    let yes = keys.any_just_pressed([KeyCode::Enter, KeyCode::Space]) || pad(GamepadButton::South);
    let done = school.stage == Stage::Done;
    if keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::Start) {
        asks.write(Ask::Leave);
    } else if keys.just_pressed(KeyCode::KeyR) || pad(GamepadButton::North) || school.stage == Stage::Watch && yes {
        asks.write(Ask::Again);
    // A thumb that is still on the gas does not close the page.
    } else if done && yes && school.since > 0.7 {
        asks.write(onward(&school));
    } else if done && school.at + 1 < LESSONS.len() && (keys.just_pressed(KeyCode::KeyN) || pad(GamepadButton::West)) {
        asks.write(Ask::Next);
    } else if done && (keys.just_pressed(KeyCode::KeyV) || pad(GamepadButton::DPadUp)) {
        asks.write(Ask::Watch);
    }
}

type Scene = (usize, Stage, bool, u32, Holds);

fn lesson(
    mut commands: Commands,
    fonts: Res<Fonts>,
    art: Res<Art>,
    school: Res<School>,
    pads: Query<&Gamepad>,
    old: Query<Entity, With<Root>>,
    mut was: Local<Option<Scene>>,
) {
    let holds = Holds::of(&pads);
    let now = Some((school.at, school.stage, school.class.is_some(), school.runs, holds));
    if *was == now && !old.is_empty() {
        return;
    }
    *was = now;
    for e in &old {
        commands.entity(e).despawn();
    }
    match school.stage {
        Stage::Watch => watch(&mut commands, &fonts, &school, holds),
        Stage::Drive => driving(&mut commands, &fonts, &art, &school, holds),
        Stage::Done => coach(&mut commands, &fonts, &art, &school, holds),
    }
}

/// A step the teacher says, once this share of the drive is over.
#[derive(Component)]
struct Step(f32);

fn watch(commands: &mut Commands, fonts: &Fonts, school: &School, holds: Holds) {
    let lesson = &LESSONS[school.at];
    commands
        .spawn((
            Root,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::End,
                padding: style::page(),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_bottom(vec![
                ColorStop::percent(night(0.0), 52),
                ColorStop::percent(night(0.62), 74),
                ColorStop::percent(night(0.92), 100),
            ])),
        ))
        .with_children(|p| {
            p.spawn(fonts.strong("Watch the teacher", style::TITLE, INK));
            p.spawn(fonts.label(lesson.goal, 22.0, INK));
            p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), margin: UiRect::vertical(px(16)), ..default() }).with_children(|p| {
                for (i, words) in lesson.how.into_iter().enumerate() {
                    p.spawn((Step([0.0, 0.3, 0.6][i]), Pop(-2.0), Visibility::Hidden, Node { align_items: AlignItems::Baseline, column_gap: px(16), ..default() })).with_children(|p| {
                        p.spawn(fonts.number((i + 1).to_string(), 28.0, GOLD));
                        p.spawn(fonts.strong(words, 28.0, INK));
                    });
                }
            });
            foot(
                p,
                |p| ask(p, fonts, holds.name("Esc", "Start"), "All lessons", false, Ask::Leave),
                |p| ask(p, fonts, holds.name("Enter", "A"), "I am ready", true, Ask::Again),
            );
        });
}

fn steps(school: Res<School>, seat: Single<&Seat>, mut steps: Query<(&Step, &mut Visibility, &mut Pop)>) {
    let Some(class) = &school.class else { return };
    let share = seat.race.time() as f32 / class.teacher.time.max(1) as f32;
    for (step, mut seen, mut pop) in &mut steps {
        let on = share >= step.0;
        if on && *seen == Visibility::Hidden {
            pop.0 = 0.0;
        }
        seen.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// A text that follows the drive.
#[derive(Component)]
enum Live {
    Clock,
    Speed,
    Count,
    /// What to do right now.
    Prompt,
}

/// The light of one mark.
#[derive(Component)]
struct Lamp(usize);

/// A short word about the last mark, for this many seconds.
#[derive(Component)]
struct Word(f32);

/// The big keys before the first try.
#[derive(Component)]
struct Help;

fn driving(commands: &mut Commands, fonts: &Fonts, art: &Art, school: &School, holds: Holds) {
    let lesson = &LESSONS[school.at];
    let place = |top: Val, bottom: Val| Node {
        position_type: PositionType::Absolute,
        left: px(0),
        right: px(0),
        top,
        bottom,
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        ..default()
    };
    commands
        .spawn((Root, Node { align_items: AlignItems::Start, left: px(32), right: auto(), row_gap: px(4), ..place(px(26), auto()) }))
        .with_children(|p| {
            p.spawn(fonts.strong(lesson.name, 30.0, INK));
            // The coach's word from the last try is worth more than the goal.
            let words = school.advice.as_ref().map_or(lesson.goal, |a| a.words.as_str());
            p.spawn((fonts.label(words, 19.0, DIM), Node { max_width: px(400), ..default() })).insert(TextLayout::default());
        });
    let count = school.judge.as_ref().map_or(0, |j| j.marks.len());
    commands
        .spawn((Root, Node { flex_direction: FlexDirection::Row, justify_content: JustifyContent::Center, column_gap: px(8), ..place(px(26), auto()) }))
        .with_children(|p| {
            for i in 0..count {
                p.spawn((Lamp(i), Pop(-2.0), Node { width: px(34), height: px(34), ..default() }, ImageNode::new(art.ring.clone()).with_color(INK.with_alpha(0.7))));
            }
        });
    commands.spawn((Root, place(percent(11), auto()))).with_child((Word(0.0), Pop(-2.0), fonts.strong("", 46.0, GOLD)));
    commands.spawn((Root, place(percent(16), auto()))).with_child((Live::Count, fonts.strong("", 170.0, INK)));
    commands.spawn((Root, place(percent(22), auto()))).with_child((Live::Prompt, fonts.strong("", 76.0, INK)));
    commands.spawn((Root, place(auto(), px(24)))).with_children(|p| {
        p.spawn((Live::Clock, fonts.number("0.000", 58.0, INK)));
        if let Some(class) = &school.class {
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(8), ..default() }).with_children(|p| {
                p.spawn((Node { width: px(22), height: px(22), ..default() }, ImageNode::new(art.star.clone()).with_color(GOLD)));
                p.spawn(fonts.number(format!("under {}", seconds(class.star_time)), 19.0, INK));
            });
        }
    });
    commands
        .spawn((Root, Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Baseline, left: auto(), right: px(36), column_gap: px(8), ..place(auto(), px(28)) }))
        .with_children(|p| {
            p.spawn((Live::Speed, fonts.number("0", 52.0, INK)));
            p.spawn(fonts.label("km/h", 18.0, DIM));
        });
    commands
        .spawn((Root, Node { align_items: AlignItems::Start, left: px(32), right: auto(), ..place(auto(), px(30)) }))
        .with_children(|p| keys(p, fonts, &[(holds.name("R", "Y"), "again"), (holds.name("Esc", "Start"), "all lessons")]));
    if school.runs == 0 {
        commands
            .spawn((Root, Help, place(auto(), px(150))))
            .with_children(|p| wheel(p, fonts, holds));
    }
}

fn help(seat: Single<&Seat>, mut help: Single<&mut Visibility, With<Help>>) {
    help.set_if_neq(if seat.race.started { Visibility::Hidden } else { Visibility::Inherited });
}

fn seconds(ms: u32) -> String {
    format!("{:.1} s", ms as f32 / 1000.0)
}

/// What the next mark asks for, just before the car is there.
fn prompt(school: &School, seat: &Seat) -> &'static str {
    let (Some(class), Some(judge)) = (&school.class, &school.judge) else { return "" };
    let car = &seat.race.car;
    let near = |mark: &Mark| {
        // Who brakes at the word has to be in the light by then, and not before it.
        let early = if mark.need == Need::Brake { 0.25 } else { 0.8 };
        class.track.nodes[mark.node].at(mark.side, 0.0).distance(car.pos) < mark.long + car.vel.length() * early
    };
    let next = judge.marks.iter().zip(&judge.hits).find(|(_, hit)| hit.is_none()).map(|(mark, _)| mark);
    match next.filter(|m| near(m)).map(|m| m.need) {
        Some(Need::Brake) => "Brake now",
        Some(Need::Slide) => "Steer and tap brake",
        _ => "",
    }
}

fn live(school: Res<School>, drive: Option<Res<Drive>>, seat: Single<(&Seat, &Seen)>, mut texts: Query<(&Live, &mut Text, &mut TextColor)>) {
    let Some(drive) = drive else { return };
    let (seat, seen) = *seat;
    let go = drive.go() && seat.race.time() < 700;
    for (live, mut text, mut color) in &mut texts {
        let words = match live {
            Live::Clock => clock(seat.race.finished.unwrap_or(seat.race.time())),
            Live::Speed => format!("{:.0}", seen.speed * 3.6),
            Live::Count => {
                color.set_if_neq(TextColor(if go { FASTER } else { INK }));
                drive.counting().map_or(if go { "Go".into() } else { String::new() }, |n| n.to_string())
            }
            Live::Prompt if go || drive.counting().is_some() || seat.race.finished.is_some() => String::new(),
            Live::Prompt => prompt(&school, seat).into(),
        };
        text.set_if_neq(Text(words));
    }
}

/// Lights the marks up, and says a word about each.
fn marks(
    time: Res<Time>,
    school: Res<School>,
    art: Res<Art>,
    mut lamps: Query<(&Lamp, &mut ImageNode, &mut Pop), Without<Word>>,
    word: Single<(&mut Word, &mut Text, &mut TextColor, &mut Pop), Without<Lamp>>,
    mut was: Local<Vec<Option<bool>>>,
) {
    let Some(judge) = &school.judge else { return };
    let (mut word, mut text, mut color, mut jump) = word.into_inner();
    word.0 -= time.delta_secs();
    for (lamp, mut image, mut pop) in &mut lamps {
        let hit = judge.hits.get(lamp.0).copied().flatten();
        let (want, ink) = match hit {
            None => (&art.ring, INK.with_alpha(0.7)),
            Some(true) => (&art.star, GOLD),
            Some(false) => (&art.cross, SLOWER),
        };
        if image.image != *want {
            image.image = want.clone();
            image.color = ink;
        }
        if let Some(got) = hit
            && was.get(lamp.0).copied().flatten().is_none()
        {
            pop.0 = 0.0;
            jump.0 = 0.0;
            word.0 = 1.1;
            color.0 = if got { GOLD } else { SLOWER };
            text.0 = match (got, judge.marks[lamp.0].need) {
                (false, _) => "Missed one",
                (_, Need::Brake) => "Late enough",
                (_, Need::Slide) => "Nice slide",
                (_, Need::Land) => "Clean landing",
                (_, Need::Pass) if LESSONS[school.at].skill == Skill::Wall => "High enough",
                (_, Need::Pass) => "Got it",
            }
            .into();
        }
    }
    if *was != judge.hits {
        was.clone_from(&judge.hits);
    }
    if word.0 <= 0.0 && !text.0.is_empty() {
        text.0.clear();
    }
}

// The page of the coach

/// A star that lands after this many seconds, and then has this colour.
#[derive(Component)]
struct Fly(f32, Color);

/// The flash when it lands.
#[derive(Component)]
struct Burst(f32);

/// A piece of confetti: its speed and its age.
#[derive(Component)]
struct Bit(Vec2, f32);

fn coach(commands: &mut Commands, fonts: &Fonts, art: &Art, school: &School, holds: Holds) {
    let star_time = school.class.as_ref().map_or(0, |c| c.star_time);
    let conditions = ["Reach the finish with half the marks".into(), "Miss at most one mark".into(), format!("Under {}", seconds(star_time))];
    commands
        .spawn((
            Root,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: style::page(),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_right(vec![
                ColorStop::percent(night(0.95), 0),
                ColorStop::percent(night(0.88), 26),
                ColorStop::percent(night(0.55), 40),
                ColorStop::percent(night(0.0), 54),
            ])),
        ))
        .with_children(|p| {
            let last = school.at + 1 == LESSONS.len();
            let (again, next) = ((holds.name("R", "Y"), "Try again", Ask::Again), (holds.name("N", "X"), "Next lesson", Ask::Next));
            let leave = (holds.name("Esc", "Start"), "All lessons", Ask::Leave);
            let watch = (holds.name("V", "Up"), "Watch the teacher", Ask::Watch);
            let (first, others) = match onward(school) {
                Ask::Next => (next, vec![leave, again, watch]),
                Ask::Leave => (leave, vec![again, watch]),
                _ if last => (again, vec![leave, watch]),
                _ => (again, vec![leave, next, watch]),
            };
            p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Start, ..default() }).with_children(|p| {
                p.spawn((fonts.strong(LESSONS[school.at].name, style::TITLE, INK), Node { margin: UiRect::bottom(px(16)), ..default() }));
                for (i, words) in conditions.into_iter().enumerate() {
                    let (got, wait) = (school.got[i], 0.25 + i as f32 * 0.32);
                    p.spawn(Node { align_items: AlignItems::Center, column_gap: px(18), height: px(74), ..default() }).with_children(|p| {
                        let whole = Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() };
                        p.spawn(Node { width: px(72), height: px(72), ..default() }).with_children(|p| {
                            // An outline in gold is a star from an earlier run.
                            let ink = if school.kept[school.at] >> i & 1 == 1 { GOLD } else { INK.with_alpha(0.5) };
                            p.spawn((whole.clone(), ImageNode::new(art.open_star.clone()).with_color(ink)));
                            if got {
                                p.spawn((whole.clone(), Burst(wait + 0.22), UiTransform::from_scale(Vec2::ZERO), ImageNode::new(art.star.clone())));
                                p.spawn((whole, Fly(wait, GOLD), UiTransform::from_scale(Vec2::ZERO), ImageNode::new(art.star.clone()).with_color(GOLD)));
                            }
                        });
                        p.spawn(fonts.strong(words, 22.0, if got { INK } else { DIM }));
                        if school.new[i] {
                            p.spawn((Pop(wait + 0.3), fonts.strong("New", 20.0, GOLD)));
                        }
                    });
                }
                p.spawn(Node { align_items: AlignItems::Baseline, column_gap: px(16), margin: UiRect::top(px(10)), ..default() }).with_children(|p| match school.time {
                    Some(time) => {
                        p.spawn(fonts.number(clock(time), 58.0, INK));
                        let (words, ink) = if time <= star_time {
                            (format!("{} under the star time", clock(star_time - time)), FASTER)
                        } else {
                            (format!("{} over the star time", clock(time - star_time)), SLOWER)
                        };
                        p.spawn(fonts.strong(words, 21.0, ink));
                    }
                    None => {
                        p.spawn(fonts.strong("No time this run", 36.0, INK));
                    }
                });
                if let Some(advice) = &school.advice {
                    p.spawn((fonts.strong(advice.words.as_str(), 34.0, INK), Node { max_width: px(520), margin: UiRect::vertical(px(14)), ..default() })).insert(TextLayout::default());
                }
                p.spawn(Node { align_items: AlignItems::Center, column_gap: px(22), ..default() }).with_children(|p| {
                    for (color, parts, words) in [(FASTER, 1, "Gas"), (MARK, 1, "Brake"), (INK, 3, "Your line")] {
                        p.spawn(Node { align_items: AlignItems::Center, column_gap: px(8), ..default() }).with_children(|p| {
                            p.spawn(Node { width: px(34), column_gap: px(5), ..default() }).with_children(|p| {
                                for _ in 0..parts {
                                    p.spawn((Node { flex_grow: 1.0, height: px(5), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(color)));
                                }
                            });
                            p.spawn(fonts.label(words, 17.0, DIM));
                        });
                    }
                });
            });
            foot(
                p,
                |p| {
                    for (key, words, what) in others {
                        ask(p, fonts, key, words, false, what);
                    }
                },
                |p| ask(p, fonts, holds.name("Enter", "A"), first.1, true, first.2),
            );
        });
    if let Some(first) = school.new.iter().position(|new| *new) {
        confetti(commands, first);
    }
}

fn confetti(commands: &mut Commands, star: usize) {
    commands
        .spawn((Root, Pickable::IGNORE, Node { position_type: PositionType::Absolute, left: px(92), top: percent(16.0 + 8.2 * star as f32), ..default() }))
        .with_children(|p| {
            for i in 0..44 {
                let chance = |n: f32| ((i as f32 * 12.9898 + n * 78.233).sin() * 43_758.547).rem_euclid(1.0);
                let speed = Vec2::from_angle(-2.7 + 2.5 * chance(1.0)) * (260.0 + 520.0 * chance(2.0));
                let ink = if i % 4 == 0 { INK } else { GOLD.mix(&MARK, 0.3 * chance(3.0)) };
                p.spawn((
                    // They start as the first star lands.
                    Bit(speed, -0.47 - 0.32 * star as f32),
                    Pickable::IGNORE,
                    UiTransform::from_scale(Vec2::ZERO),
                    Node { position_type: PositionType::Absolute, width: px(6.0 + 6.0 * chance(4.0)), height: px(5.0 + 4.0 * chance(5.0)), ..default() },
                    BackgroundColor(ink),
                ));
            }
        });
}

fn fly(time: Res<Time>, mut stars: Query<(&mut Fly, &mut UiTransform, &mut ImageNode)>) {
    for (mut star, mut place, mut image) in &mut stars {
        if star.0 < -1.0 {
            continue;
        }
        star.0 -= time.delta_secs();
        let t = -star.0;
        let near = (t / 0.22).clamp(0.0, 1.0);
        let far = (1.0 - near).powi(2);
        // It lands a bit too hard and springs back.
        let spring = 0.35 * (-7.0 * (t - 0.22).max(0.0)).exp() * (22.0 * (t - 0.22).max(0.0)).sin();
        place.scale = Vec2::splat(if t <= 0.0 { 0.0 } else { 1.0 + 2.4 * far + spring });
        place.translation = Val2::px(420.0 * far, -160.0 * far);
        place.rotation = Rot2::radians(-2.2 * far);
        image.color = Color::WHITE.mix(&star.1, ((t - 0.22) / 0.35).clamp(0.0, 1.0));
    }
}

fn burst(time: Res<Time>, mut bursts: Query<(&mut Burst, &mut UiTransform, &mut ImageNode)>) {
    for (mut burst, mut place, mut image) in &mut bursts {
        if burst.0 < -1.0 {
            continue;
        }
        burst.0 -= time.delta_secs();
        let t = (-burst.0 / 0.45).clamp(0.0, 1.0);
        place.scale = Vec2::splat(if burst.0 > 0.0 { 0.0 } else { 1.0 + 1.5 * (1.0 - (1.0 - t).powi(3)) });
        image.color = Color::WHITE.with_alpha(0.8 * (1.0 - t));
    }
}

fn fall(time: Res<Time>, mut commands: Commands, mut bits: Query<(Entity, &mut Bit, &mut UiTransform, &mut BackgroundColor)>) {
    for (e, mut bit, mut place, mut color) in &mut bits {
        bit.1 += time.delta_secs();
        let t = bit.1;
        if t > 1.5 {
            commands.entity(e).despawn();
        } else if t > 0.0 {
            // The air slows them down, then they sink.
            let gone = bit.0 * (1.0 - (-2.2 * t).exp()) / 2.2;
            place.translation = Val2::px(gone.x, gone.y + 150.0 * t * t);
            place.rotation = Rot2::radians(bit.0.x * 0.02 * t);
            place.scale = Vec2::new(1.0, (bit.0.y * 0.03 * t).cos());
            color.0.set_alpha(((1.5 - t) / 0.4).min(1.0));
        }
    }
}
