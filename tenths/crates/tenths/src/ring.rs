//! A ring that walks over everything you can click. Tab or the right stick calls it, then the arrows or the D-pad move it
//! and Enter or A presses. Until then the arrows do what the page says, so nobody meets it by accident.

use bevy::camera::NormalizedRenderTarget;
use bevy::input::InputSystems;
use bevy::input::gamepad::gamepad_event_processing_system;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::picking::backend::HitData;
use bevy::picking::events::Pointer;
use bevy::picking::pointer::{Location, PointerId};
use bevy::prelude::*;

use crate::controls::reading;
use crate::game::{Moved, Screen};
use crate::hud::INK;

pub struct RingPlugin;

impl Plugin for RingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Ring>()
            .add_systems(PreUpdate, walk.after(InputSystems).after(gamepad_event_processing_system).before(Moved).run_if(not(reading)))
            .add_systems(PostUpdate, draw);
    }
}

/// The ring can stand here.
#[derive(Component)]
#[require(Outline = Outline::new(px(3), px(3), Color::NONE))]
pub struct Stop;

/// The ring starts here.
#[derive(Component)]
pub struct Main;

#[derive(Resource, Default)]
pub struct Ring {
    /// Where it is, in pixels. A page is often written again, and then it stays at its place.
    at: Option<Vec2>,
    on: Option<Entity>,
    screen: Screen,
    /// The stick was pushed and has not come back yet.
    pushed: bool,
}

const WAYS: [([KeyCode; 2], GamepadButton, Vec2); 4] = [
    ([KeyCode::ArrowLeft, KeyCode::KeyA], GamepadButton::DPadLeft, Vec2::new(-1.0, 0.0)),
    ([KeyCode::ArrowRight, KeyCode::KeyD], GamepadButton::DPadRight, Vec2::new(1.0, 0.0)),
    ([KeyCode::ArrowUp, KeyCode::KeyW], GamepadButton::DPadUp, Vec2::new(0.0, -1.0)),
    ([KeyCode::ArrowDown, KeyCode::KeyS], GamepadButton::DPadDown, Vec2::new(0.0, 1.0)),
];

/// One place to stand: what it is, its middle and half its size.
#[derive(Clone, Copy)]
struct Spot {
    who: Entity,
    at: Vec2,
    half: Vec2,
    main: bool,
}

/// The next one in this direction. What lies straight ahead comes before what is only near.
fn ahead(spots: &[Spot], from: Spot, way: Vec2) -> Option<Spot> {
    let cost = |s: &Spot| {
        let to = s.at - from.at;
        let along = to.dot(way);
        let beside = ((to - way * along).abs() - (s.half + from.half)).max(Vec2::ZERO) * Vec2::new(way.y.abs(), way.x.abs());
        // A neighbour of another size is not above or below.
        (along > 6.0f32.max(0.5 * from.half.dot(way.abs()))).then(|| along + 4.0 * beside.element_sum())
    };
    spots.iter().filter(|s| s.who != from.who).filter_map(|s| Some((cost(s)?, *s))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1)
}

pub fn walk(
    mut commands: Commands,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut pads: Query<&mut Gamepad>,
    mouse: Res<AccumulatedMouseMotion>,
    screen: Res<State<Screen>>,
    places: Query<(Entity, &UiGlobalTransform, &ComputedNode, &InheritedVisibility, Has<Main>), With<Stop>>,
    mut ring: ResMut<Ring>,
) {
    let here = *screen.get();
    // A replay uses the same keys for something else.
    let used = here == Screen::Replay;
    if ring.screen != here || mouse.delta != Vec2::ZERO || used {
        *ring = Ring { screen: here, pushed: ring.pushed, ..default() };
    }
    if used {
        return;
    }
    let mut spots: Vec<Spot> = places
        .iter()
        .filter(|(_, _, node, seen, _)| seen.get() && node.size.min_element() > 0.0)
        .map(|(who, place, node, _, main)| Spot { who, at: place.translation, half: node.size / 2.0, main })
        .collect();
    // As you read: line by line.
    spots.sort_by_key(|s| ((s.at.y / 24.0) as i32, s.at.x as i32));
    let now = ring.at.and_then(|at| {
        let same = spots.iter().find(|s| Some(s.who) == ring.on);
        same.or_else(|| spots.iter().min_by(|a, b| a.at.distance_squared(at).total_cmp(&b.at.distance_squared(at)))).copied()
    });

    let mut way = None;
    let mut turn = 0;
    if keys.clear_just_pressed(KeyCode::Tab) {
        turn = if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) { -1 } else { 1 };
    }
    // In the garage the stick turns the car.
    let stick = pads.iter().map(|p| p.right_stick()).find(|s| s.length() > 0.4).filter(|_| here != Screen::Garage).unwrap_or_default();
    if stick.length() < 0.5 {
        ring.pushed = false;
    } else if stick.length() > 0.7 && !ring.pushed {
        ring.pushed = true;
        way = Some(if stick.x.abs() > stick.y.abs() { Vec2::new(stick.x.signum(), 0.0) } else { Vec2::new(0.0, -stick.y.signum()) });
    }
    let mut press = false;
    if now.is_some() {
        for (codes, button, to) in WAYS {
            let mut hit = codes.into_iter().fold(false, |hit, code| keys.clear_just_pressed(code) || hit);
            for mut pad in pads.iter_mut().filter(|p| p.just_pressed(button)) {
                hit |= pad.digital_mut().clear_just_pressed(button);
            }
            if hit {
                way = Some(to);
            }
        }
        press = [KeyCode::Enter, KeyCode::Space].into_iter().fold(false, |hit, code| keys.clear_just_pressed(code) || hit);
        for mut pad in pads.iter_mut().filter(|p| p.just_pressed(GamepadButton::South)) {
            press |= pad.digital_mut().clear_just_pressed(GamepadButton::South);
        }
    }

    let next = match now {
        // The first push only calls it.
        None if way.is_some() || turn != 0 => spots.iter().find(|s| s.main).or(spots.first()).copied(),
        None => None,
        Some(now) if turn != 0 => {
            let i = spots.iter().position(|s| s.who == now.who).unwrap_or(0) as i32;
            Some(spots[(i + turn).rem_euclid(spots.len() as i32) as usize])
        }
        Some(now) => way.and_then(|way| ahead(&spots, now, way)).or(Some(now)),
    };
    ring.at = next.map(|s| s.at);
    ring.on = next.map(|s| s.who);
    if let Some(spot) = next.filter(|_| press) {
        // The same as a press with the mouse.
        let place = Location { target: NormalizedRenderTarget::None { width: 1, height: 1 }, position: spot.at };
        commands.trigger(PointerPress {
            entity: spot.who,
            pointer: Pointer::new(PointerId::Mouse, place),
            button: PointerButton::Primary,
            hit: HitData::new(spot.who, 0.0, None, None),
            count: 1,
        });
    }
}

fn draw(ring: Res<Ring>, mut stops: Query<(Entity, &mut Outline), With<Stop>>) {
    for (e, mut outline) in &mut stops {
        let color = if ring.on == Some(e) { INK } else { Color::NONE };
        if outline.color != color {
            outline.color = color;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_where_the_arrow_points() {
        let spot = |i: u32, x: f32, y: f32| Spot { who: Entity::from_raw_u32(i).unwrap(), at: Vec2::new(x, y), half: Vec2::new(40.0, 15.0), main: false };
        let spots = [spot(1, 0.0, 0.0), spot(2, 200.0, 0.0), spot(3, 120.0, 90.0), spot(4, 0.0, 300.0)];
        let to = |from: usize, way: Vec2| ahead(&spots, spots[from], way).map(|s| s.who);
        assert_eq!(to(0, Vec2::X), Some(spots[1].who));
        assert_eq!(to(0, Vec2::Y), Some(spots[2].who));
        assert_eq!(to(3, Vec2::NEG_Y), Some(spots[0].who));
        assert_eq!(to(0, Vec2::NEG_X), None);
    }
}
