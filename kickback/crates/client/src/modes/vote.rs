//! The break after a round, one thing after the other: the result, then the vote alone, then the next battlefield.
//! The clock of the server sets the times. Any key skips the result for the one who pressed it. Client only.

use bevy::{asset::RenderAssetUsages, input::InputSystems, picking::hover::Hovered, prelude::*, text::LetterSpacing, window::{CursorOptions, PrimaryWindow}};
use kickback_sim::{
    World as SimWorld,
    modes::vote::{self, Ballot, CHOICES, Choice},
    net::ClientMsg,
    place::{self, Place},
    rules::{self, Break, NEXT_SECONDS, VOTE_SECONDS},
};

use crate::{
    LocalPlayer, Sim,
    net_client::{NetStatus, ToServer},
    pad::{Nav, PadInUse},
    replay::Theater,
    ui::{DIM, FAINT, GOLD, INK, Icon, SHADE, caps, ease, icon, keycap, plate, text},
};

const CARD: f32 = 400.0;
const PICTURE: f32 = 204.0;
const OPEN_SECONDS: f32 = 0.35;
/// The press that ended the round's last fight must not skip the result.
const SKIP_AFTER: f32 = 2.0;
/// The next battlefield comes out of the dark this fast.
const LIFT_SECONDS: f32 = 0.6;
/// Names on a card before the rest is a number.
const NAMES: usize = 4;

pub struct VotePlugin;

impl Plugin for VotePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Recess>()
            .add_systems(PostStartup, setup)
            .add_systems(PreUpdate, follow.after(InputSystems).after(crate::pad::navigate).before(crate::replay::keys))
            .add_systems(Update, (choose, show, next).chain());
    }
}

/// What this player sees of the break now, and the seconds until it changes for all.
#[derive(Resource, Default)]
pub struct Recess {
    pub now: Option<Break>,
    pub left: f32,
    age: f32,
    skipped: bool,
    /// The card that the arrows or the stick stand on.
    pick: Option<usize>,
}

/// One picture for each battlefield, as `place::ALL` has them.
#[derive(Resource)]
struct Pictures([Handle<Image>; place::ALL.len()]);

/// The page of the vote and how far it has come up, 0 to 1.
#[derive(Component)]
struct Booth(f32);
#[derive(Component)]
struct Card(usize);
#[derive(Component)]
struct TimeFill;
#[derive(Component)]
struct TimeText;
/// The dark before the next round.
#[derive(Component)]
struct Curtain(f32);

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>, camera: Single<Entity, With<IsDefaultUiCamera>>) {
    let files: [&[u8]; place::ALL.len()] = [
        include_bytes!("../../pictures/trenches.jpg"),
        include_bytes!("../../pictures/hill.jpg"),
        include_bytes!("../../pictures/village.jpg"),
        include_bytes!("../../pictures/old_town.jpg"),
        include_bytes!("../../pictures/high_rise.jpg"),
    ];
    commands.insert_resource(Pictures(files.map(|bytes| {
        let picture = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg).expect("a built-in picture");
        images.add(Image::from_dynamic(picture, true, RenderAssetUsages::RENDER_WORLD))
    })));
    let full = Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, justify_content: JustifyContent::Center, row_gap: px(26), display: Display::None, ..default() };
    commands.spawn((Booth(0.0), full.clone(), BackgroundColor(Color::NONE), GlobalZIndex(130), UiTargetCamera(*camera)));
    commands.spawn((Curtain(0.0), Node { row_gap: px(10), ..full }, BackgroundColor(Color::NONE), GlobalZIndex(160), UiTargetCamera(*camera), Pickable::IGNORE));
}

/// The number of the choice that `Pictures` shows.
fn picture_of(choice: &Choice) -> usize {
    place::ALL.iter().position(|p| *p == Place::of(choice.seed)).unwrap()
}

fn follow(
    sim: Res<Sim>,
    mut theater: ResMut<Theater>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    (menu, sheet): (Res<crate::menu::MenuOpen>, Res<crate::pages::Page>),
    time: Res<Time<Real>>,
    mut recess: ResMut<Recess>,
) {
    let live = theater.live(&sim.0);
    let Some((now, left)) = rules::break_now(live).filter(|_| !live.scripted() && *sheet == crate::pages::Page::None) else {
        *recess = Recess::default();
        return;
    };
    recess.age += time.delta_secs();
    if now == Break::Result && !recess.skipped && recess.age > SKIP_AFTER && !menu.0 {
        let busy = [KeyCode::Escape, KeyCode::Tab, KeyCode::KeyV, KeyCode::KeyA, KeyCode::KeyD, KeyCode::KeyS, KeyCode::KeyW, KeyCode::ShiftLeft, KeyCode::ControlLeft];
        let key = keys.get_just_pressed().any(|k| !busy.contains(k)) || mouse.get_just_pressed().next().is_some();
        if key || pads.iter().any(|p| p.just_pressed(GamepadButton::South)) {
            recess.skipped = true;
            theater.skip();
        }
    }
    let early = now == Break::Result && recess.skipped;
    (recess.now, recess.left) = if early { (Some(Break::Vote), left + VOTE_SECONDS) } else { (Some(now), left) };
}

/// The number keys, a click, or the arrows and Enter. A new vote replaces the old one.
fn choose(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    nav: Res<Nav>,
    me: Res<LocalPlayer>,
    mut recess: ResMut<Recess>,
    menu: Res<crate::menu::MenuOpen>,
    mut sim: ResMut<Sim>,
    booth: Single<&Booth>,
    cards: Query<(&Card, &Hovered)>,
    online: Option<Res<NetStatus>>,
    mut to_server: MessageWriter<ToServer>,
) {
    if menu.0 || recess.now != Some(Break::Vote) || booth.0 < 1.0 || sim.0.soldier(me.0).is_none() {
        return;
    }
    if nav.step.x != 0 {
        let last = CHOICES as i32 - 1;
        recess.pick = Some(recess.pick.map_or(if nav.step.x > 0 { 0 } else { last }, |k| (k as i32 + nav.step.x).clamp(0, last)) as usize);
    }
    let key = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3].iter().position(|&k| keys.just_pressed(k));
    let click = cards.iter().find(|c| mouse.just_pressed(MouseButton::Left) && c.1.get()).map(|c| c.0.0);
    let Some(k) = key.or(click).or(recess.pick.filter(|_| nav.ok)) else { return };
    if online.is_some() {
        to_server.write(ToServer(ClientMsg::Vote(k as u8)));
    } else {
        vote::cast(&mut sim.0, me.0, k as u8);
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    (sim, me, recess, pad): (Res<Sim>, Res<LocalPlayer>, Res<Recess>, Res<PadInUse>),
    (menu, board): (Res<crate::menu::MenuOpen>, Res<crate::scoreboard::ScoreboardOpen>),
    time: Res<Time<Real>>,
    pictures: Res<Pictures>,
    booth: Single<(Entity, &mut Booth, &mut Node, &mut BackgroundColor), Without<Card>>,
    mut cards: Query<(&Card, &Hovered, &mut Outline, &mut UiTransform), Without<Booth>>,
    clock: Option<Single<&mut Text, With<TimeText>>>,
    fill: Option<Single<&mut Node, (With<TimeFill>, Without<Booth>)>>,
    mut cursors: Query<&mut CursorOptions, With<PrimaryWindow>>,
    mut built: Local<Option<(Ballot, bool, bool)>>,
) {
    let w = &sim.0;
    let (entity, mut booth, mut node, mut back) = booth.into_inner();
    let voting = recess.now == Some(Break::Vote);
    let ballot = w.ballot.as_ref().filter(|_| (voting || recess.now == Some(Break::Picked)) && !menu.0 && !board.0);
    let Some(ballot) = ballot else {
        if node.display != Display::None {
            node.display = Display::None;
            booth.0 = 0.0;
        }
        return;
    };
    node.display = Display::Flex;
    booth.0 = (booth.0 + time.delta_secs() / OPEN_SECONDS).min(1.0);
    back.0 = SHADE.with_alpha(0.8 * ease(booth.0));
    for mut cursor in cursors.iter_mut().filter(|c| voting && !c.visible) {
        cursor.visible = true;
    }
    let now = (ballot.clone(), voting, pad.0);
    if built.as_ref() != Some(&now) {
        commands.entity(entity).despawn_children().with_children(|p| page(p, w, me.0, ballot, voting, pad.0, &pictures));
        *built = Some(now);
        return;
    }
    // Both are there from the frame after the page was built.
    if let (Some(mut clock), Some(mut fill)) = (clock, fill) {
        clock.set_if_neq(Text::new(format!("{:.0}", recess.left.ceil())));
        fill.width = percent((recess.left / VOTE_SECONDS).clamp(0.0, 1.0) * 100.0);
    }
    let mine = ballot.of(me.0).map(usize::from);
    let front = ballot.leader();
    for (card, hovered, mut outline, mut scale) in &mut cards {
        let k = card.0;
        let lit = if voting { mine == Some(k) } else { k == front };
        outline.color = if lit { GOLD } else if voting && (hovered.get() || recess.pick == Some(k)) { INK } else { Color::NONE };
        let size = if voting || k == front { 1.0 } else { 0.92 };
        let step = (time.delta_secs() * 8.0).min(1.0);
        scale.scale = scale.scale.lerp(Vec2::splat(size), step);
    }
}

fn page(p: &mut ChildSpawnerCommands, w: &SimWorld, me: u32, ballot: &Ballot, voting: bool, pad: bool, pictures: &Pictures) {
    p.spawn(Node { width: px(CARD * 3.0 + 48.0), align_items: AlignItems::Center, column_gap: px(22), ..default() }).with_children(|p| {
        let title = if voting { "WHERE DO WE FIGHT NEXT?" } else { "THE VOTE IS CLOSED" };
        p.spawn((caps(title, 40.0, INK), TextLayout::no_wrap()));
        p.spawn((Node { flex_grow: 1.0, height: px(4), ..default() }, BackgroundColor(FAINT)))
            .with_child((TimeFill, Node { width: percent(0), height: percent(100), ..default() }, BackgroundColor(if voting { INK } else { Color::NONE })));
        p.spawn((Node { width: px(58), justify_content: JustifyContent::FlexEnd, ..default() }, Visibility::Inherited)).with_child((TimeText, text("", 40.0, if voting { INK } else { Color::NONE }), TextLayout::no_wrap()));
    });
    p.spawn(Node { column_gap: px(24), align_items: AlignItems::Stretch, ..default() }).with_children(|p| {
        for (k, choice) in ballot.choices.iter().enumerate() {
            card(p, w, me, k, choice, ballot, voting, pictures);
        }
    });
    p.spawn(Node { width: px(CARD * 3.0 + 48.0), align_items: AlignItems::Center, column_gap: px(10), height: px(30), ..default() }).with_children(|p| {
        if !voting {
            return;
        }
        if w.soldier(me).is_some() {
            if pad {
                p.spawn(keycap("LEFT STICK", 14.0, INK));
                p.spawn(keycap("A", 14.0, INK));
                p.spawn((caps("PICK A BATTLEFIELD", 15.0, DIM), TextLayout::no_wrap()));
            } else {
                for n in ["1", "2", "3"] {
                    p.spawn(keycap(n, 14.0, INK));
                }
                p.spawn((caps("OR CLICK A PICTURE", 15.0, DIM), TextLayout::no_wrap()));
            }
        }
        p.spawn(Node { flex_grow: 1.0, ..default() });
        p.spawn(keycap(crate::pad::Act::Scores.label(pad), 14.0, INK));
        p.spawn((caps("SCORES AND XP", 15.0, DIM), TextLayout::no_wrap()));
    });
}

#[allow(clippy::too_many_arguments)]
fn card(p: &mut ChildSpawnerCommands, w: &SimWorld, me: u32, k: usize, choice: &Choice, ballot: &Ballot, voting: bool, pictures: &Pictures) {
    let faded = !voting && k != ballot.leader();
    let a = if faded { 0.35 } else { 1.0 };
    p.spawn((
        Card(k),
        Hovered::default(),
        Node { width: px(CARD), flex_direction: FlexDirection::Column, ..default() },
        Outline::new(px(3), px(3), Color::NONE),
        BackgroundColor(SHADE.with_alpha(0.9 * a)),
        UiTransform::default(),
    ))
    .with_children(|p| {
        p.spawn((
            Node { width: percent(100), height: px(PICTURE), ..default() },
            ImageNode { image: pictures.0[picture_of(choice)].clone(), color: Color::WHITE.with_alpha(a), image_mode: NodeImageMode::Stretch, ..default() },
            Pickable::IGNORE,
        ));
        p.spawn((Node { flex_direction: FlexDirection::Column, padding: UiRect::new(px(18), px(18), px(14), px(16)), row_gap: px(6), ..default() }, Pickable::IGNORE)).with_children(|p| {
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(12), ..default() }).with_children(|p| {
                p.spawn(keycap((k + 1).to_string(), 17.0, INK.with_alpha(a)));
                p.spawn((caps(Place::of(choice.seed).plan().name, 26.0, INK.with_alpha(a)), TextLayout::no_wrap()));
            });
            p.spawn((text(choice.mode.rule(), 17.0, INK.with_alpha(0.7 * a)), Node { min_height: px(44), ..default() }));
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(8), height: px(26), ..default() }).with_children(|p| {
                let voters: Vec<u32> = ballot.votes.iter().filter(|v| v.1 as usize == k).map(|v| v.0).collect();
                if voters.is_empty() {
                    return;
                }
                p.spawn(icon(Icon::Check, 20.0, GOLD.with_alpha(a)));
                for id in voters.iter().take(NAMES) {
                    let name = w.soldier(*id).map_or("", |s| s.name.as_str());
                    p.spawn((Node { padding: UiRect::axes(px(9), px(2)), ..default() }, plate(if *id == me { GOLD.with_alpha(0.3 * a) } else { FAINT.with_alpha(0.16 * a) }))).with_child((text(name, 15.0, INK.with_alpha(a)), TextLayout::no_wrap()));
                }
                if voters.len() > NAMES {
                    p.spawn(text(format!("+{}", voters.len() - NAMES), 15.0, INK.with_alpha(a)));
                }
            });
        });
    });
}

/// The name of the next battlefield on black, while everything goes to its place. It lifts when the round begins.
fn next(mut commands: Commands, sim: Res<Sim>, recess: Res<Recess>, menu: Res<crate::menu::MenuOpen>, time: Res<Time<Real>>, curtain: Single<(Entity, &mut Curtain, &mut Node, &mut BackgroundColor)>, mut words: Query<&mut TextColor, With<Next>>, mut built: Local<bool>) {
    let (entity, mut curtain, mut node, mut back) = curtain.into_inner();
    let on = recess.now == Some(Break::Next) && !menu.0;
    if on {
        curtain.0 = ((NEXT_SECONDS - recess.left) / 0.35).clamp(0.0, 1.0);
    } else {
        curtain.0 = if menu.0 { 0.0 } else { (curtain.0 - time.delta_secs() / LIFT_SECONDS).max(0.0) };
    }
    if curtain.0 <= 0.0 {
        if *built {
            *built = false;
            node.display = Display::None;
            commands.entity(entity).despawn_children();
        }
        return;
    }
    if on
        && !*built
        && let Some(choice) = sim.0.ballot.as_ref().map(|b| b.choices[b.leader()])
    {
        *built = true;
        node.display = Display::Flex;
        commands.entity(entity).with_children(|p| {
            p.spawn((Next, text("NEXT", 20.0, GOLD), LetterSpacing::Px(8.0), TextLayout::no_wrap()));
            p.spawn((Next, caps(Place::of(choice.seed).plan().name, 72.0, INK), TextLayout::no_wrap()));
            p.spawn((Next, text(choice.mode.rule(), 22.0, INK), TextLayout::no_wrap()));
        });
    }
    let a = ease(curtain.0);
    back.0 = Color::BLACK.with_alpha(a);
    for mut color in &mut words {
        color.0.set_alpha(a);
    }
}

#[derive(Component)]
struct Next;
