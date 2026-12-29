//! Pings and the chat wheel, and the signs that calls put over the battlefield. The rules are in `kickback_sim::calls`.

use std::collections::HashMap;

use bevy::{input::mouse::AccumulatedMouseMotion, prelude::*};
use kickback_sim::{
    PlayerId, World,
    calls::{self, Call, CallKind},
    drops,
    net::ClientMsg,
    rules,
};

use crate::{
    LocalPlayer, Noise, NoiseKind, PrevPositions, Sim,
    camera::CursorWorld,
    lerp_pos,
    net_client::{NetStatus, ToServer},
    pad::Sticks,
    sight::Seen,
    tacmap::MapOpen,
    ui::{self, Icon},
};

pub const UNITS_PER_METRE: f32 = kickback_sim::STAND_HEIGHT / 1.8;
/// The key held this long opens the wheel. A shorter tap is a ping.
const HOLD: f32 = 0.16;
const OPEN: f32 = 0.12;
const RADIUS: f32 = 150.0;
/// The mouse or stick must go this far from the middle to choose.
const CHOOSE: f32 = 26.0;
const WHEEL: [CallKind; 8] = [CallKind::Enemy, CallKind::Go, CallKind::Yes, CallKind::Thanks, CallKind::Nice, CallKind::No, CallKind::Help, CallKind::Hold];
const FARM_WHEEL: [CallKind; 8] = [CallKind::Crowd, CallKind::Yes, CallKind::No, CallKind::Help, CallKind::Medic, CallKind::Repair, CallKind::Fuel, CallKind::Ammo];

/// What can be said on the wheel here. The first word is on top, the rest go round clockwise.
fn words(world: &World) -> &'static [CallKind] {
    if world.horde.is_some() { &FARM_WHEEL } else { &WHEEL }
}

const PLATE: f32 = 38.0;
const STEM: f32 = 30.0;
/// Signs stay this far inside the edges of the window.
const EDGE: Vec2 = Vec2::new(70.0, 130.0);

pub struct CallsPlugin;

impl Plugin for CallsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WheelOpen>()
            .init_resource::<Wheel>()
            .add_message::<MakeCall>()
            .add_systems(Update, (wheel, draw_wheel, send).chain())
            .add_systems(Update, (radio, signs.after(crate::camera::follow)));
    }
}

/// While true the mouse and the stick choose a word: the aim stands still and the guns are quiet.
#[derive(Resource, Default)]
pub struct WheelOpen(pub bool);

/// Makes a call in the name of the player, offline or online.
#[derive(Message, Clone, Copy)]
pub struct MakeCall {
    pub kind: CallKind,
    pub at: Vec2,
}

pub fn icon_of(kind: CallKind) -> Icon {
    match kind {
        CallKind::Enemy => Icon::Enemy,
        CallKind::Go => Icon::Attack,
        CallKind::Hold => Icon::Shield,
        CallKind::Help => Icon::Help,
        CallKind::Thanks => Icon::Thanks,
        CallKind::Yes => Icon::Yes,
        CallKind::No => Icon::No,
        CallKind::Nice => Icon::Nice,
        CallKind::Gun => Icon::Rifle,
        CallKind::Down | CallKind::Medic => Icon::Medic,
        CallKind::Crowd => Icon::Danger,
        CallKind::Ammo => Icon::Bullet,
        CallKind::Fuel => Icon::Water,
        CallKind::Repair => Icon::Gear,
    }
}

pub fn color_of(kind: CallKind) -> Color {
    match kind {
        CallKind::Enemy | CallKind::Crowd => Color::srgb(0.72, 0.16, 0.12),
        CallKind::Help | CallKind::Down | CallKind::Medic | CallKind::Ammo | CallKind::Fuel | CallKind::Repair => Color::srgb(0.8, 0.42, 0.08),
        CallKind::Go | CallKind::Hold | CallKind::Gun => Color::srgb(0.62, 0.45, 0.13),
        _ => Color::srgb(0.16, 0.19, 0.24),
    }
}

fn word(kind: CallKind) -> &'static str {
    match kind {
        CallKind::Enemy => "ENEMY",
        CallKind::Go => "GO HERE",
        CallKind::Hold => "HOLD HERE",
        CallKind::Help => "HELP ME",
        CallKind::Thanks => "THANKS",
        CallKind::Yes => "YES",
        CallKind::No => "NO",
        CallKind::Nice => "NICE",
        CallKind::Gun => "GUN HERE",
        CallKind::Down => "MAN DOWN",
        CallKind::Crowd => "MANY OF THEM",
        CallKind::Ammo => "BRING BELTS",
        CallKind::Medic => "MEDIC",
        CallKind::Fuel => "FUEL FOR THE GENERATOR",
        CallKind::Repair => "REPAIR HERE",
    }
}

/// What a point on the battlefield means to the player: a seen enemy, a fallen mate, a gun, a flag or the ground.
/// An enemy in the dark counts as ground, so a ping gives nothing away.
pub(crate) fn meaning(world: &World, me: PlayerId, seen: &Seen, at: Vec2) -> (CallKind, Vec2) {
    let team = world.soldier(me).map(|s| s.team);
    // The dead see everything on screen, but must not tell.
    let awake = world.soldier(me).is_some_and(|s| s.alive);
    let chest = |p: Vec2| (p + Vec2::Y * 24.0).distance(at);
    let near = |list: &mut dyn Iterator<Item = Vec2>, reach: f32| list.filter(|&p| chest(p) < reach).min_by(|a, b| chest(*a).total_cmp(&chest(*b)));
    if let Some(h) = &world.horde
        && awake
        && let Some(p) = near(&mut h.dead.iter().map(|z| z.pos), 70.0)
    {
        return (CallKind::Crowd, p);
    }
    let mut foes = world.soldiers.iter().filter(|s| awake && s.alive && Some(s.team) != team && seen.shows(s.id)).map(|s| s.pos);
    if let Some(p) = near(&mut foes, 70.0) {
        return (CallKind::Enemy, p);
    }
    let mut fallen = world.soldiers.iter().filter(|s| !s.alive && !s.new_joiner && Some(s.team) == team && s.id != me).map(|s| s.pos);
    if let Some(p) = near(&mut fallen, 60.0) {
        return (CallKind::Down, p);
    }
    if let Some(p) = near(&mut world.drops.iter().map(|d| d.pos), drops::PICKUP_REACH + 14.0) {
        return (CallKind::Gun, p);
    }
    let ground = world.map.raycast(at + Vec2::Y * 8.0, at - Vec2::Y * 2500.0).map_or(at, |h| h.point);
    match rules::fob_at(&world.map, ground) {
        Some(k) if rules::owner(world, k) == team => (CallKind::Hold, ground),
        _ => (CallKind::Go, ground),
    }
}

#[derive(Resource, Default)]
struct Wheel {
    /// Seconds the key has been down. None while it is up.
    down: Option<f32>,
    /// Where the hand went since the wheel opened, in pixels from the middle.
    hand: Vec2,
    /// The point the wheel was opened on.
    at: Vec2,
}

impl Wheel {
    fn chosen(&self, words: &[CallKind]) -> Option<usize> {
        let n = words.len();
        let turn = self.hand.x.atan2(-self.hand.y) / std::f32::consts::TAU;
        (self.hand.length() > CHOOSE).then(|| (turn * n as f32).round().rem_euclid(n as f32) as usize % n)
    }
}

#[allow(clippy::too_many_arguments)]
fn wheel(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    sticks: Res<Sticks>,
    time: Res<Time<Real>>,
    cursor: Res<CursorWorld>,
    (sim, me, seen): (Res<Sim>, Res<LocalPlayer>, Res<Seen>),
    (menu, shop, page, map): (Res<crate::menu::MenuOpen>, Res<crate::shop_ui::ShopOpen>, Res<crate::horde::Screen>, Res<MapOpen>),
    mut open: ResMut<WheelOpen>,
    mut wheel: ResMut<Wheel>,
    mut out: MessageWriter<MakeCall>,
) {
    let blocked = menu.0 || shop.0 || map.0 || *page != crate::horde::Screen::None || rules::making(&sim.0, me.0) || sim.0.soldier(me.0).is_none();
    if blocked {
        *wheel = Wheel::default();
        open.0 = false;
        return;
    }
    let mut ping = keys.just_pressed(KeyCode::KeyH) || mouse.just_pressed(MouseButton::Middle);
    if keys.just_pressed(KeyCode::KeyY) {
        *wheel = Wheel { down: Some(0.0), hand: Vec2::ZERO, at: cursor.0 };
    }
    if let Some(t) = wheel.down {
        wheel.down = Some(t + time.delta_secs());
        if open.0 {
            wheel.hand = (wheel.hand + motion.delta).clamp_length_max(90.0);
            if sticks.right.length() > 0.5 {
                wheel.hand = Vec2::new(sticks.right.x, -sticks.right.y) * 80.0;
            }
        }
        // On a gamepad the d-pad gives an order while the button is held.
        let order = keys.any_just_pressed([KeyCode::KeyZ, KeyCode::KeyC, KeyCode::KeyG, KeyCode::KeyT]);
        if order || mouse.just_pressed(MouseButton::Right) {
            *wheel = Wheel::default();
            open.0 = false;
        } else if !keys.pressed(KeyCode::KeyY) {
            let words = words(&sim.0);
            if let Some(kind) = wheel.chosen(words).map(|i| words[i]).filter(|_| open.0) {
                out.write(MakeCall { kind, at: wheel.at });
            }
            ping |= !open.0;
            *wheel = Wheel::default();
            open.0 = false;
        } else if t >= HOLD {
            open.0 = true;
        }
    }
    if ping {
        let (kind, at) = meaning(&sim.0, me.0, &seen, cursor.0);
        out.write(MakeCall { kind, at });
    }
}

fn send(mut calls: MessageReader<MakeCall>, mut sim: ResMut<Sim>, me: Res<LocalPlayer>, online: Option<Res<NetStatus>>, mut out: MessageWriter<ToServer>) {
    for &MakeCall { kind, at } in calls.read() {
        if online.is_some() {
            out.write(ToServer(ClientMsg::Call { kind, at }));
        } else {
            calls::make(&mut sim.0, me.0, kind, at);
        }
    }
}

#[derive(Component)]
struct WheelRoot(f32);

#[derive(Component)]
struct Wedge(usize);

#[derive(Component)]
struct WheelWord;

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn draw_wheel(
    mut commands: Commands,
    open: Res<WheelOpen>,
    wheel: Res<Wheel>,
    sim: Res<Sim>,
    time: Res<Time<Real>>,
    mut root: Query<(Entity, &mut WheelRoot, &mut UiTransform), Without<Wedge>>,
    mut wedges: Query<(&Wedge, &mut ImageNode, &mut UiTransform), Without<WheelRoot>>,
    mut label: Query<&mut Text, With<WheelWord>>,
) {
    if !open.0 {
        for (e, ..) in &root {
            commands.entity(e).despawn();
        }
        return;
    }
    let words = words(&sim.0);
    let Ok((_, mut age, mut turn)) = root.single_mut() else {
        spawn_wheel(&mut commands, words);
        return;
    };
    age.0 += time.delta_secs();
    turn.scale = Vec2::splat(0.75 + 0.25 * ui::ease(age.0 / OPEN));
    let chosen = wheel.chosen(words);
    for (wedge, mut plate, mut transform) in &mut wedges {
        let on = chosen == Some(wedge.0);
        let color = color_of(words[wedge.0]);
        plate.color = if on { color } else { ui::PANEL };
        transform.scale = Vec2::splat(if on { 1.2 } else { 1.0 });
    }
    for mut text in &mut label {
        text.set_if_neq(Text::new(chosen.map_or("", |i| word(words[i]))));
    }
}

fn spawn_wheel(commands: &mut Commands, words: &[CallKind]) {
    let full = Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() };
    commands.spawn((WheelRoot(0.0), full, UiTransform::from_scale(Vec2::splat(0.75)), GlobalZIndex(85), Pickable::IGNORE)).with_children(|p| {
        p.spawn(Node { width: px(0), height: px(0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() }).with_children(|p| {
            for (i, &kind) in words.iter().enumerate() {
                let at = Vec2::from_angle(std::f32::consts::TAU * i as f32 / words.len() as f32 - std::f32::consts::FRAC_PI_2) * RADIUS;
                p.spawn((
                    Wedge(i),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(at.x - 36.0),
                        top: px(at.y - 36.0),
                        width: px(72),
                        height: px(72),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    ui::plate(ui::PANEL),
                    UiTransform::default(),
                    children![ui::icon(icon_of(kind), 42.0, ui::INK)],
                ));
            }
            p.spawn((WheelWord, ui::caps("", 24.0, ui::INK), TextLayout::no_wrap(), TextShadow { offset: Vec2::new(0.0, 1.5), color: Color::srgba(0.0, 0.0, 0.0, 0.8) }));
        });
    });
}

/// A soft click of the radio for each new call that the player hears.
fn radio(sim: Res<Sim>, me: Res<LocalPlayer>, mut known: Local<Vec<(PlayerId, CallKind)>>, mut out: MessageWriter<Noise>) {
    let now: Vec<(PlayerId, CallKind)> = calls::heard(&sim.0, me.0).map(|c| (c.from, c.kind)).collect();
    if now.iter().any(|c| !known.contains(c))
        && let Some(s) = sim.0.soldier(me.0)
    {
        out.write(Noise { kind: NoiseKind::Radio, pos: s.pos, volume: 0.35 });
    }
    *known = now;
}

/// A call over the battlefield: the plate with the icon, a stem down to its spot, and the name or the distance.
#[derive(Component)]
struct Sign {
    key: (PlayerId, CallKind),
    stem: Entity,
    arrow: Entity,
    label: Entity,
}

#[allow(clippy::too_many_arguments)]
fn signs(
    mut commands: Commands,
    (sim, me, prev, fixed): (Res<Sim>, Res<LocalPlayer>, Res<PrevPositions>, Res<Time<Fixed>>),
    (menu, shop, map, page): (Res<crate::menu::MenuOpen>, Res<crate::shop_ui::ShopOpen>, Res<MapOpen>, Res<crate::horde::Screen>),
    on_screen: ui::OnScreen,
    roots: Query<(Entity, &Sign)>,
    mut nodes: Query<(&mut Node, &mut UiTransform)>,
    mut labels: Query<&mut Text>,
    mut shown: Query<&mut Visibility>,
) {
    let w = &sim.0;
    let covered = menu.0 || shop.0 || map.0 || *page != crate::horde::Screen::None;
    let live: HashMap<(PlayerId, CallKind), Call> = if covered { HashMap::new() } else { calls::heard(w, me.0)
            // The sign of the front already marks the trenches.
            .filter(|c| c.kind.talk() || kickback_sim::rules::fob_at(&w.map, c.at).is_none())
            .map(|c| ((c.from, c.kind), *c)).collect() };
    let size = on_screen.size();
    let mut placed: Vec<Vec2> = Vec::new();
    for (entity, sign) in &roots {
        let Some(call) = live.get(&sign.key) else {
            commands.entity(entity).despawn();
            continue;
        };
        let speaker = w.soldier(call.from);
        let (at, lift) = match speaker.filter(|_| call.kind.talk()) {
            Some(s) => (lerp_pos(&prev, s.id, s.pos, fixed.overstep_fraction()) + Vec2::Y * (s.height() + 34.0), 0.0),
            None => (call.at, STEM),
        };
        let Some(screen) = on_screen.at(at) else { continue };
        let spot = screen - Vec2::Y * (lift + PLATE * 0.5);
        let mut inside = spot.clamp(EDGE, size - EDGE);
        while placed.iter().any(|p| (p.x - inside.x).abs() < PLATE && (p.y - inside.y).abs() < PLATE + 14.0) {
            inside.y -= PLATE + 16.0;
        }
        placed.push(inside);
        let off = spot - spot.clamp(EDGE, size - EDGE);
        if let Ok((mut node, mut ui)) = nodes.get_mut(entity) {
            (node.left, node.top) = (px(inside.x - PLATE * 0.5), px(inside.y - PLATE * 0.5));
            let leaving = ((call.kind.life() - call.age) / 0.2).clamp(0.0, 1.0);
            ui.scale = Vec2::splat(ui::ease(call.age / 0.14 + 0.2) * leaving);
        }
        let away = off.length() > 1.0;
        if let Ok(mut v) = shown.get_mut(sign.stem) {
            v.set_if_neq(if away || lift == 0.0 || inside.distance(spot) > 1.0 { Visibility::Hidden } else { Visibility::Inherited });
        }
        if let Ok(mut v) = shown.get_mut(sign.arrow) {
            v.set_if_neq(if away { Visibility::Inherited } else { Visibility::Hidden });
        }
        if away && let Ok((mut node, mut ui)) = nodes.get_mut(sign.arrow) {
            let dir = off.normalize();
            let at = Vec2::splat(PLATE * 0.5 - 8.0) + dir * (PLATE * 0.5 + 12.0);
            (node.left, node.top) = (px(at.x), px(at.y));
            ui.rotation = Rot2::radians(dir.to_angle());
        }
        if let Ok(mut text) = labels.get_mut(sign.label) {
            let name = speaker.filter(|s| s.id != me.0).map(|s| s.name.to_uppercase()).unwrap_or_default();
            let far = w.soldier(me.0).filter(|s| s.alive && !call.kind.talk()).map(|s| format!("{:.0} M", s.pos.distance(call.at) / UNITS_PER_METRE)).unwrap_or_default();
            text.set_if_neq(Text::new(format!("{name} {far}").trim()));
        }
    }
    for key in live.keys().filter(|k| !roots.iter().any(|(_, s)| s.key == **k)) {
        spawn_sign(&mut commands, *key);
    }
}

fn spawn_sign(commands: &mut Commands, key: (PlayerId, CallKind)) {
    let shadow = TextShadow { offset: Vec2::new(0.0, 1.5), color: Color::srgba(0.0, 0.0, 0.0, 0.8) };
    let stem = commands
        .spawn((
            Node { position_type: PositionType::Absolute, left: px(PLATE * 0.5 - 1.0), top: px(PLATE), width: px(2), height: px(STEM), ..default() },
            BackgroundColor(ui::INK.with_alpha(0.7)),
            Visibility::Hidden,
            children![(
                Node { position_type: PositionType::Absolute, left: px(-3), bottom: px(-4), width: px(8), height: px(8), border_radius: BorderRadius::MAX, ..default() },
                BackgroundColor(ui::INK),
            )],
        ))
        .id();
    let arrow = commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: px(16), height: px(16), ..default() },
            ImageNode { image: Icon::Arrow.image(), color: ui::INK, image_mode: NodeImageMode::Stretch, ..default() },
            UiTransform::default(),
            Visibility::Hidden,
        ))
        .id();
    let label = commands.spawn((ui::caps("", 11.0, ui::INK), TextLayout::no_wrap(), shadow)).id();
    let holder = commands
        .spawn(Node { position_type: PositionType::Absolute, top: px(-17), left: px(-80), width: px(PLATE + 160.0), justify_content: JustifyContent::Center, ..default() })
        .add_child(label)
        .id();
    commands
        .spawn((
            Sign { key, stem, arrow, label },
            Node { position_type: PositionType::Absolute, left: px(-200), width: px(PLATE), height: px(PLATE), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
            ui::plate(color_of(key.1)),
            UiTransform::default(),
            GlobalZIndex(20),
            Pickable::IGNORE,
        ))
        .with_child(ui::icon(icon_of(key.1), 26.0, ui::INK))
        .add_children(&[stem, arrow, holder]);
}
