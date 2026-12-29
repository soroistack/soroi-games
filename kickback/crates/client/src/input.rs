use bevy::{
    prelude::*,
    window::{CursorOptions, PrimaryWindow},
};
use kickback_sim::{
    Input, WeaponKind,
    engineer::Work,
    net::ClientMsg,
    squads::{self, Order, OrderKind},
};

use crate::{
    LocalPlayer, Sim, TickSet,
    camera::CursorWorld,
    net_client::{NetStatus, ToServer},
};

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Toolbox>()
            .init_resource::<Taps>()
            .add_systems(Startup, hide_cursor)
            .add_systems(PreUpdate, catch_taps.after(bevy::input::InputSystems).after(crate::menu::swallow_input))
            .add_systems(FixedUpdate, send_input.in_set(TickSet::Input))
            .add_systems(Update, (give_order, pick_work));
    }
}

/// Keys and buttons that went down since the last tick. Without them a tap between two ticks would do nothing.
#[derive(Resource, Default)]
struct Taps {
    keys: Vec<KeyCode>,
    mouse: Vec<MouseButton>,
    /// Seconds a click still waits for a gun that is not ready yet.
    click: f32,
}

/// A click this long before the gun is ready again still fires it.
const EARLY_CLICK: f32 = 0.14;

fn catch_taps(keys: Res<ButtonInput<KeyCode>>, mouse: Res<ButtonInput<MouseButton>>, mut taps: ResMut<Taps>) {
    taps.keys.extend(keys.get_just_pressed());
    taps.mouse.extend(mouse.get_just_pressed());
}

/// What the tools in hand build.
#[derive(Resource, Default)]
pub struct Toolbox(pub Work);

/// The number keys pick the work while the tools are in hand. The press that took them out does not count.
fn pick_work(
    keys: Res<ButtonInput<KeyCode>>,
    me: Res<LocalPlayer>,
    sim: Res<Sim>,
    mut toolbox: ResMut<Toolbox>,
    mut had: Local<bool>,
    #[cfg(feature = "menu")] menu: Res<crate::menu::MenuOpen>,
    #[cfg(feature = "shop_ui")] shop: Res<crate::shop_ui::ShopOpen>,
) {
    const DIGITS: [KeyCode; Work::ALL.len()] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3];
    #[allow(unused_mut)]
    let mut has = sim.0.soldier(me.0).is_some_and(|s| s.alive && s.held().kind == WeaponKind::Tools);
    #[cfg(feature = "menu")]
    {
        has &= !menu.0;
    }
    #[cfg(feature = "shop_ui")]
    {
        has &= !shop.0;
    }
    if std::mem::replace(&mut *had, has)
        && has
        && let Some(n) = DIGITS.iter().position(|&k| keys.just_pressed(k))
    {
        toolbox.0 = Work::ALL[n];
    }
}

/// The HUD draws a crosshair instead.
fn hide_cursor(mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>) {
    cursor.visible = false;
}

fn send_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    cursor: Res<CursorWorld>,
    me: Res<LocalPlayer>,
    mut sim: ResMut<Sim>,
    toolbox: Res<Toolbox>,
    mut taps: ResMut<Taps>,
    #[cfg(feature = "menu")] menu: Res<crate::menu::MenuOpen>,
    #[cfg(feature = "shop_ui")] shop: Res<crate::shop_ui::ShopOpen>,
    #[cfg(feature = "shop_ui")] shop_buttons: Query<&bevy::picking::hover::Hovered, With<crate::shop_ui::ShopButton>>,
    #[cfg(feature = "scoreboard")] board: Res<crate::scoreboard::ScoreboardOpen>,
    (wheel, map): (Res<crate::calls::WheelOpen>, Res<crate::tacmap::MapOpen>),
) {
    let (tapped, clicked) = (std::mem::take(&mut taps.keys), std::mem::take(&mut taps.mouse));
    #[cfg(feature = "menu")]
    if menu.0 {
        sim.0.set_input(me.0, Input { aim: cursor.0, ..default() });
        return;
    }
    // The flag panel takes the keys while it is open.
    if kickback_sim::rules::making(&sim.0, me.0) {
        sim.0.set_input(me.0, Input { aim: cursor.0, ..default() });
        return;
    }
    // The mouse and the number keys pick support while the radio wheel is open.
    #[allow(unused_mut)]
    let mut overlay = wheel.0 || map.0;
    #[cfg(feature = "shop_ui")]
    {
        // The loadout opens on death. A click that misses its buttons still respawns.
        let dead = sim.0.soldier(me.0).is_some_and(|s| !s.alive);
        overlay |= shop.0 && !(dead && !shop_buttons.iter().any(|h| h.get()));
    }
    #[cfg(feature = "scoreboard")]
    {
        overlay |= board.0;
    }
    let on = |code: KeyCode| keys.pressed(code) || tapped.contains(&code);
    let button = |b: MouseButton| mouse.pressed(b) || clicked.contains(&b);
    let any = |codes: &[KeyCode]| codes.iter().any(|&k| on(k));
    let number = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5].iter().position(|&k| on(k)).map_or(0, |i| i as u8 + 1);
    let tools = sim.0.soldier(me.0).is_some_and(|s| s.held().kind == WeaponKind::Tools);
    // A gun that fires once per click takes an early click along until it is ready.
    let wait = sim.0.soldier(me.0).filter(|s| s.alive && !s.held().stats().automatic).map_or(0.0, |s| s.held().cooldown);
    taps.click = if clicked.contains(&MouseButton::Left) { EARLY_CLICK } else { (taps.click - kickback_sim::DT).max(0.0) };
    let early = taps.click > 0.0;
    let fire = if early && wait > kickback_sim::DT {
        false
    } else if early {
        taps.click = 0.0;
        true
    } else {
        button(MouseButton::Left)
    };
    let input = Input {
        move_x: keys.pressed(KeyCode::KeyD) as i8 - keys.pressed(KeyCode::KeyA) as i8,
        jump: on(KeyCode::KeyW),
        crouch: any(&[KeyCode::KeyS, KeyCode::ControlLeft, KeyCode::ControlRight]),
        fire: fire && !overlay,
        reload: on(KeyCode::KeyR),
        prone: on(KeyCode::KeyX),
        sprint: any(&[KeyCode::ShiftLeft, KeyCode::ShiftRight]),
        aim_down: button(MouseButton::Right) && !overlay,
        switch_weapon: on(KeyCode::KeyQ),
        // The buy menu, the tools and the vote use the number keys themselves.
        select: if overlay || tools || sim.0.ballot.is_some() { 0 } else { number },
        work: toolbox.0,
        use_key: on(KeyCode::KeyE),
        throw: on(KeyCode::Space) && !overlay,
        melee: on(KeyCode::KeyV) && !overlay,
        aim: cursor.0,
    };
    sim.0.set_input(me.0, input);
}

/// The keys of the squad orders.
pub const ORDER_KEYS: [(OrderKind, KeyCode, crate::pad::Act, &str); 3] =
    [(OrderKind::Follow, KeyCode::KeyZ, crate::pad::Act::Follow, "FOLLOW"), (OrderKind::Hold, KeyCode::KeyC, crate::pad::Act::Hold, "HOLD"), (OrderKind::Attack, KeyCode::KeyG, crate::pad::Act::Attack, "ATTACK")];
/// The same order this close to the last one takes it back.
const SAME_PLACE: f32 = 160.0;

/// Z calls the squad along, C holds the place the player stands on, G sends it to the cursor.
fn give_order(
    keys: Res<ButtonInput<KeyCode>>,
    cursor: Res<CursorWorld>,
    me: Res<LocalPlayer>,
    mut sim: ResMut<Sim>,
    online: Option<Res<NetStatus>>,
    mut out: MessageWriter<ToServer>,
) {
    let Some(kind) = ORDER_KEYS.iter().find(|k| keys.just_pressed(k.1)).map(|k| k.0) else { return };
    let Some(s) = sim.0.soldier(me.0).filter(|s| s.alive) else { return };
    let Some(squad) = squads::squad_of(&sim.0, me.0).filter(|q| q.leader == me.0 && q.members.len() > 1) else { return };
    let at = if kind == OrderKind::Attack { cursor.0 } else { s.pos };
    let again = squad.order.is_some_and(|o| o.kind == kind && (kind == OrderKind::Follow || (o.at.x - at.x).abs() < SAME_PLACE));
    let order = (!again).then_some(Order { kind, at });
    if online.is_some() {
        out.write(ToServer(ClientMsg::Order(order)));
    } else {
        squads::give_order(&mut sim.0, me.0, order);
    }
}
