//! The gamepad. A button is turned into the key or mouse button of its action, so the rest of the game reads keys only.

use bevy::{
    input::{InputSystems, gamepad::GamepadButton as B, mouse::AccumulatedMouseMotion},
    prelude::*,
    window::PrimaryWindow,
};

use crate::{LocalPlayer, Sim, calls::WheelOpen, camera::MainCamera, sight::Seen, tacmap::MapOpen};

/// How far a stick must go before it counts.
const DEAD: f32 = 0.3;
/// Distance of the crosshair from the soldier with the right stick all the way out, as a share of the window height.
const REACH: f32 = 0.42;
/// An enemy in view this close to the line of the stick, in radians, pulls the aim onto it.
const PULL: f32 = 0.16;
const PULL_RANGE: f32 = 1300.0;

pub struct PadPlugin;

impl Plugin for PadPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PadInUse>()
            .init_resource::<Sticks>()
            .init_resource::<PadAim>()
            .init_resource::<Nav>()
            .add_systems(PreUpdate, (press, aim, navigate).chain().after(InputSystems).before(crate::menu::swallow_input));
    }
}

/// The last input came from a gamepad.
#[derive(Resource, Default, PartialEq)]
pub struct PadInUse(pub bool);

/// Zero without a gamepad.
#[derive(Resource, Default)]
pub struct Sticks {
    pub left: Vec2,
    pub right: Vec2,
}

/// Where the crosshair of the gamepad is in the window. None while the mouse aims.
#[derive(Resource, Default)]
pub struct PadAim(Option<Vec2>);

impl PadAim {
    /// The point that aims now, in window pixels from the top left.
    pub fn pointer(&self, window: &Window) -> Option<Vec2> {
        self.0.or(window.cursor_position())
    }
}

/// One step through a menu this frame, from the keyboard or the gamepad. It works also while the menu swallows all keys.
#[derive(Resource, Default)]
pub struct Nav {
    /// x to the right, y down.
    pub step: IVec2,
    pub ok: bool,
    pub back: bool,
    /// Q and E, or the shoulder buttons.
    pub tab: i32,
}

#[derive(Clone, Copy)]
enum Out {
    Key(KeyCode),
    Mouse(MouseButton),
}

use Out::{Key, Mouse};

const PLAY: [(B, Out); 14] = [
    (B::South, Key(KeyCode::KeyW)),
    (B::East, Key(KeyCode::KeyS)),
    (B::West, Key(KeyCode::KeyR)),
    (B::North, Key(KeyCode::KeyE)),
    (B::LeftTrigger, Key(KeyCode::KeyY)),
    (B::RightTrigger, Key(KeyCode::Space)),
    (B::LeftTrigger2, Mouse(MouseButton::Right)),
    (B::RightTrigger2, Mouse(MouseButton::Left)),
    (B::RightThumb, Key(KeyCode::KeyV)),
    (B::DPadUp, Key(KeyCode::KeyM)),
    (B::DPadDown, Key(KeyCode::KeyX)),
    (B::DPadLeft, Key(KeyCode::KeyB)),
    (B::DPadRight, Key(KeyCode::KeyQ)),
    (B::Select, Key(KeyCode::Tab)),
];
/// With the left shoulder button held: the squad and the guns behind the hill.
const HELD: [(B, Out); 4] = [(B::DPadUp, Key(KeyCode::KeyT)), (B::DPadLeft, Key(KeyCode::KeyZ)), (B::DPadDown, Key(KeyCode::KeyC)), (B::DPadRight, Key(KeyCode::KeyG))];
/// Over a screen.
const SCREEN: [(B, Out); 7] = [
    (B::South, Key(KeyCode::Enter)),
    (B::East, Key(KeyCode::Escape)),
    (B::DPadUp, Key(KeyCode::ArrowUp)),
    (B::DPadDown, Key(KeyCode::ArrowDown)),
    (B::DPadLeft, Key(KeyCode::ArrowLeft)),
    (B::DPadRight, Key(KeyCode::ArrowRight)),
    // A click beside the loadout spawns the player.
    (B::RightTrigger2, Mouse(MouseButton::Left)),
];

/// What a hint names. The label is the key, or the button on a gamepad.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Move,
    Jump,
    Crouch,
    Prone,
    Sprint,
    Fire,
    Aim,
    Reload,
    Grenade,
    LastGun,
    Use,
    Melee,
    Loadout,
    Scores,
    Map,
    Wheel,
    Ping,
    Follow,
    Hold,
    Attack,
}

impl Act {
    pub fn label(self, pad: bool) -> &'static str {
        let (key, button) = match self {
            Act::Move => ("A D", "LEFT STICK"),
            Act::Jump => ("W", "A"),
            Act::Crouch => ("S", "B"),
            Act::Prone => ("X", "DOWN"),
            Act::Sprint => ("SHIFT", "L3"),
            Act::Fire => ("CLICK", "RT"),
            Act::Aim => ("RIGHT CLICK", "LT"),
            Act::Reload => ("R", "X"),
            Act::Grenade => ("SPACE", "RB"),
            Act::LastGun => ("Q", "RIGHT"),
            Act::Use => ("E", "Y"),
            Act::Melee => ("V", "R3"),
            Act::Loadout => ("B", "LEFT"),
            Act::Scores => ("TAB", "SELECT"),
            Act::Map => ("M", "UP"),
            Act::Wheel => ("Y", "LB"),
            Act::Ping => ("H", "LB"),
            Act::Follow => ("Z", "LB LEFT"),
            Act::Hold => ("C", "LB DOWN"),
            Act::Attack => ("G", "LB RIGHT"),
        };
        if pad { button } else { key }
    }
}

#[derive(Default)]
struct Held {
    left: bool,
    right: bool,
    down: bool,
    sprint: bool,
}

#[allow(clippy::too_many_arguments)]
fn press(
    pads: Query<&Gamepad>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    menu: Res<crate::menu::MenuOpen>,
    shop: Res<crate::shop_ui::ShopOpen>,
    (page, sheet, recess): (Res<crate::horde::Screen>, Res<crate::pages::Page>, Res<crate::modes::vote::Recess>),
    mut in_use: ResMut<PadInUse>,
    mut sticks: ResMut<Sticks>,
    mut held: Local<Held>,
) {
    let stick = |v: Vec2| if v.length() < DEAD { Vec2::ZERO } else { v };
    (sticks.left, sticks.right) = pads.iter().fold((Vec2::ZERO, Vec2::ZERO), |(l, r), pad| (l + stick(pad.left_stick()), r + stick(pad.right_stick())));
    // Before the buttons below count as keys.
    if keys.get_just_pressed().next().is_some() || mouse.get_just_pressed().next().is_some() || motion.delta.length() > 3.0 {
        in_use.set_if_neq(PadInUse(false));
    }
    let any = pads.iter().any(|p| p.get_just_pressed().next().is_some());
    if any || sticks.left != Vec2::ZERO || sticks.right != Vec2::ZERO {
        in_use.set_if_neq(PadInUse(true));
    }

    let screen = menu.0 || shop.0 || *page != crate::horde::Screen::None || *sheet != crate::pages::Page::None || recess.now == Some(kickback_sim::rules::Break::Vote);
    for pad in &pads {
        for &(_, out) in PLAY.iter().chain(&HELD).chain(&SCREEN).filter(|(b, _)| pad.just_released(*b)) {
            match out {
                Key(k) => keys.release(k),
                Mouse(m) => mouse.release(m),
            }
        }
        let map: &[(B, Out)] = if screen { &SCREEN } else { &PLAY };
        for &(button, out) in map.iter().filter(|(b, _)| pad.just_pressed(*b)) {
            let out = if screen || !pad.pressed(B::LeftTrigger) { out } else { HELD.iter().find(|h| h.0 == button).map_or(out, |h| h.1) };
            match out {
                Key(k) => keys.press(k),
                Mouse(m) => mouse.press(m),
            }
        }
        if pad.just_pressed(B::Start) {
            keys.press(KeyCode::Escape);
        }
        if pad.just_released(B::Start) {
            keys.release(KeyCode::Escape);
        }
        held.sprint |= pad.just_pressed(B::LeftThumb);
    }

    let held = &mut *held;
    let l = if screen { Vec2::ZERO } else { sticks.left };
    held.sprint &= l.x != 0.0;
    let now = Held { left: l.x < -DEAD, right: l.x > DEAD, down: l.y < -0.8, sprint: held.sprint };
    for (on, was, key) in [
        (now.left, &mut held.left, KeyCode::KeyA),
        (now.right, &mut held.right, KeyCode::KeyD),
        (now.down, &mut held.down, KeyCode::KeyS),
    ] {
        if on && !*was {
            keys.press(key);
        } else if !on && *was {
            keys.release(key);
        }
        *was = on;
    }
    if held.sprint {
        keys.press(KeyCode::ShiftLeft);
    } else if in_use.0 && keys.pressed(KeyCode::ShiftLeft) {
        keys.release(KeyCode::ShiftLeft);
    }
}

/// The right stick points away from the soldier. Over the map it moves the pointer.
#[allow(clippy::too_many_arguments)]
fn aim(
    in_use: Res<PadInUse>,
    sticks: Res<Sticks>,
    time: Res<Time<Real>>,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    seen: Res<Seen>,
    (map, wheel): (Res<MapOpen>, Res<WheelOpen>),
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<MainCamera>>>,
    mut out: ResMut<PadAim>,
    mut last: Local<Vec2>,
) {
    let (Some(window), Some(camera)) = (window, camera) else { return };
    if !in_use.0 {
        out.0 = None;
        return;
    }
    if wheel.0 {
        return;
    }
    let size = window.size();
    if map.0 {
        let at = out.0.unwrap_or(size * 0.5) + Vec2::new(sticks.right.x, -sticks.right.y) * size.y * 0.8 * time.delta_secs();
        out.0 = Some(at.clamp(Vec2::ZERO, size));
        return;
    }
    let Some(s) = sim.0.soldier(me.0) else { return };
    if sticks.right != Vec2::ZERO {
        *last = sticks.right;
    } else if sticks.left.x.abs() > DEAD && (last.x * sticks.left.x <= 0.0 || *last == Vec2::ZERO) {
        *last = Vec2::new(sticks.left.x.signum() * 0.7, 0.05);
    } else if *last == Vec2::ZERO {
        *last = Vec2::new(s.facing * 0.7, 0.05);
    }
    let shoulder = s.shoulder();
    let mut dir = last.normalize();
    let off = |p: Vec2| dir.angle_to((p - shoulder).normalize_or_zero());
    let near = sim.0.soldiers.iter().filter(|e| e.alive && e.team != s.team && seen.shows(e.id) && e.pos.distance(s.pos) < PULL_RANGE);
    let target = near.map(|e| off(e.pos + Vec2::Y * (e.height() * 0.65))).filter(|a| a.abs() < PULL).min_by(|a, b| a.abs().total_cmp(&b.abs()));
    if let Some(angle) = target {
        // Full pull in the middle, none at the edge, so the aim never jumps.
        dir = Vec2::from_angle(angle * (1.0 - angle.abs() / PULL).sqrt()).rotate(dir);
    }
    let (camera, transform) = *camera;
    let Some(view) = camera.logical_viewport_size() else { return };
    let Ok(from) = camera.world_to_viewport(transform, shoulder.extend(0.0)) else { return };
    let at = from * size / view + Vec2::new(dir.x, -dir.y) * size.y * REACH * last.length().clamp(0.4, 1.0);
    out.0 = Some(at.clamp(Vec2::splat(4.0), size - 4.0));
}

pub(crate) fn navigate(keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, sticks: Res<Sticks>, mut nav: ResMut<Nav>, mut flicked: Local<bool>) {
    let hit = |k: KeyCode| keys.just_pressed(k);
    let axis = |plus: KeyCode, minus: KeyCode| hit(plus) as i32 - hit(minus) as i32;
    let mut step = IVec2::new(axis(KeyCode::ArrowRight, KeyCode::ArrowLeft), axis(KeyCode::ArrowDown, KeyCode::ArrowUp));
    // One flick of the left stick is one step.
    let far = sticks.left.length() > 0.7;
    if far && !*flicked {
        step += if sticks.left.x.abs() > sticks.left.y.abs() { IVec2::new(sticks.left.x.signum() as i32, 0) } else { IVec2::new(0, -sticks.left.y.signum() as i32) };
    }
    *flicked = far || (*flicked && sticks.left != Vec2::ZERO);
    let pad = |b: B| pads.iter().any(|p| p.just_pressed(b)) as i32;
    *nav = Nav {
        step,
        ok: hit(KeyCode::Enter) || hit(KeyCode::NumpadEnter),
        back: hit(KeyCode::Escape),
        tab: axis(KeyCode::KeyE, KeyCode::KeyQ) + pad(B::RightTrigger) - pad(B::LeftTrigger),
    };
}
