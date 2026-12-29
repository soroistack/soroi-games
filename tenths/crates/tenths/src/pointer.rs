//! The mouse pointer. It is only there while somebody uses the mouse on a page with something to click.

use bevy::input::InputSystems;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::picking::PickingSystems;
use bevy::picking::pointer::PointerLocation;
use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};

use crate::controls::Page;
use crate::game::Screen;
use crate::pause::Pause;
use crate::ring::Stop;

/// Seconds without a move until it goes away.
const REST: f32 = 2.0;

pub struct PointerPlugin;

impl Plugin for PointerPlugin {
    fn build(&self, app: &mut App) {
        // Without a window, as in pictures, nobody has a mouse.
        app.insert_resource(Rests(REST))
            .add_systems(First, forget.in_set(PickingSystems::PostInput))
            .add_systems(PreUpdate, watch.after(InputSystems));
    }
}

/// Seconds since the mouse was used.
#[derive(Resource)]
struct Rests(f32);

fn watch(
    time: Res<Time<Real>>,
    motion: Res<AccumulatedMouseMotion>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    screen: Res<State<Screen>>,
    (pause, page): (Res<Pause>, Res<Page>),
    stops: Query<&InheritedVisibility, With<Stop>>,
    mut rests: ResMut<Rests>,
    window: Option<Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>>,
) {
    let Some((window, mut cursor)) = window.map(Single::into_inner) else { return };
    let pad = pads.iter().any(|p| p.get_just_pressed().next().is_some() || p.left_stick().length().max(p.right_stick().length()) > 0.4);
    if motion.delta != Vec2::ZERO || buttons.get_pressed().next().is_some() {
        rests.0 = 0.0;
    } else if pad || keys.get_just_pressed().next().is_some() {
        rests.0 = REST;
    } else {
        rests.0 += time.delta_secs();
    }
    // On the road there is nothing to click, unless a page lies over it.
    let road = matches!(screen.get(), Screen::Race | Screen::Party | Screen::Lesson);
    let useful = !road || pause.on || page.open || stops.iter().any(|seen| seen.get());
    let shown = !window.focused || useful && rests.0 < REST;
    if cursor.visible != shown {
        cursor.visible = shown;
    }
}

/// A mouse that nobody sees lies far outside, so no button lights up under it. The next move brings its place back.
fn forget(window: Option<Single<&CursorOptions, With<PrimaryWindow>>>, mut pointers: Query<&mut PointerLocation>) {
    if window.is_some_and(|cursor| !cursor.visible) {
        for location in pointers.iter_mut().filter_map(|p| p.into_inner().location.as_mut()) {
            location.position = Vec2::splat(-9999.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    #[test]
    fn it_hides_while_nobody_uses_it() {
        let mut world = World::new();
        world.insert_resource(Rests(REST));
        world.insert_resource(Time::<Real>::default());
        world.init_resource::<AccumulatedMouseMotion>();
        world.init_resource::<ButtonInput<MouseButton>>();
        world.init_resource::<ButtonInput<KeyCode>>();
        world.init_resource::<Pause>();
        world.init_resource::<Page>();
        world.insert_resource(State::new(Screen::Menu));
        let window = world.spawn((Window { focused: true, ..default() }, PrimaryWindow)).id();
        let after = |world: &mut World, seconds: f32, moved: f32| {
            world.resource_mut::<Time<Real>>().advance_by(Duration::from_secs_f32(seconds));
            world.resource_mut::<AccumulatedMouseMotion>().delta.x = moved;
            world.run_system_once(watch).unwrap();
            world.get::<CursorOptions>(window).unwrap().visible
        };
        assert!(!after(&mut world, 0.1, 0.0), "nobody has moved it yet");
        assert!(after(&mut world, 0.1, 3.0) && after(&mut world, 1.5, 0.0));
        assert!(!after(&mut world, 1.0, 0.0), "it rests");
        assert!(after(&mut world, 0.1, 3.0));
        world.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ArrowDown);
        assert!(!after(&mut world, 0.1, 0.0), "somebody took the keys");
        world.insert_resource(State::new(Screen::Race));
        assert!(!after(&mut world, 0.1, 3.0), "on the road there is nothing to click");
        world.resource_mut::<Pause>().on = true;
        assert!(after(&mut world, 0.1, 3.0));
        world.resource_mut::<Pause>().on = false;
        world.get_mut::<Window>(window).unwrap().focused = false;
        assert!(after(&mut world, 9.0, 0.0), "another window has the keys now");
    }
}
