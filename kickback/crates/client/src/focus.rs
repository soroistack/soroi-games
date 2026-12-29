//! One gold frame for the menu and the loadout. The mouse, the arrows and a gamepad all move the same frame, and a click,
//! Enter or A picks what is in it.

use bevy::{picking::hover::Hovered, prelude::*};

use crate::{pad::Nav, ui};

pub struct FocusPlugin;

impl Plugin for FocusPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Focus>().add_message::<Chosen>().add_systems(PreUpdate, walk.after(crate::pad::navigate)).add_systems(PostUpdate, mark).add_observer(on_click);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Menu,
    Loadout,
    /// The pages of the training.
    Page,
    Barracks,
}

/// A thing the frame can stop at. The number stays the same when the screen is built again.
#[derive(Component)]
#[require(Hovered, Outline = Outline::new(px(2), px(2), Color::NONE))]
pub struct Stop(pub Place, pub u32);

/// Left and right belong to this stop itself, like on a slider.
#[derive(Component)]
pub struct Sideways;

/// The number of the stop that has the frame.
#[derive(Resource, Default)]
pub struct Focus(pub Option<u32>);

/// A stop was clicked, or picked with Enter or A.
#[derive(Message)]
pub struct Chosen(pub Entity);

fn on_click(mut click: On<PointerClick>, stops: Query<(), With<Stop>>, mut chosen: MessageWriter<Chosen>) {
    if stops.contains(click.entity) {
        click.propagate(false);
        chosen.write(Chosen(click.entity));
    }
}

/// Moves the frame to the nearest stop in the pressed direction, or to the one under a mouse that moved onto it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn walk(
    nav: Res<Nav>,
    (sheet, menu, shop, farm, barracks): (Res<crate::pages::Page>, Res<crate::menu::MenuOpen>, Res<crate::shop_ui::ShopOpen>, Res<crate::horde::Screen>, Res<crate::barracks::Barracks>),
    stops: Query<(Entity, &Stop, &UiGlobalTransform, &ComputedNode, Has<Sideways>)>,
    under_mouse: Query<(&Stop, &Hovered)>,
    mut moves: MessageReader<CursorMoved>,
    mut focus: ResMut<Focus>,
    mut chosen: MessageWriter<Chosen>,
    mut was: Local<Option<Place>>,
    mut moving: Local<u8>,
) {
    let place = match () {
        _ if barracks.open => Some(Place::Barracks),
        _ if *farm != crate::horde::Screen::None => None,
        _ if *sheet != crate::pages::Page::None => Some(Place::Page),
        _ if menu.0 => Some(Place::Menu),
        _ if shop.0 => Some(Place::Loadout),
        _ => None,
    };
    if *was != place || sheet.is_changed() {
        *was = place;
        // The first button of a page is the one most people want.
        focus.0 = (place == Some(Place::Page)).then_some(0);
    }
    if place.is_none() {
        return;
    }
    // What is under the mouse is known a frame later. A mouse that lies still leaves the frame to the keys.
    *moving = if moves.read().last().is_some() { 3 } else { moving.saturating_sub(1) };
    if *moving > 0
        && let Some((stop, _)) = under_mouse.iter().find(|(s, h)| Some(s.0) == place && h.get())
        && focus.0 != Some(stop.1)
    {
        focus.0 = Some(stop.1);
    }
    let here: Vec<(Entity, u32, Vec2, bool)> = stops.iter().filter(|(_, s, _, node, _)| Some(s.0) == place && node.size().x > 0.0).map(|(e, s, at, _, own)| (e, s.1, at.translation, own)).collect();
    let now = here.iter().find(|s| Some(s.1) == focus.0);
    if nav.ok
        && let Some(s) = now
    {
        chosen.write(Chosen(s.0));
    }
    let step = if now.is_some_and(|s| s.3) { nav.step * IVec2::Y } else { nav.step };
    if step == IVec2::ZERO {
        return;
    }
    let next = match now {
        // The first step only shows where the frame is.
        None => here.iter().min_by_key(|s| s.1),
        Some(from) => {
            let dir = step.as_vec2().normalize();
            let cost = |to: Vec2| {
                let way = to - from.2;
                let ahead = way.dot(dir);
                (ahead > 4.0).then(|| ahead + 2.5 * way.perp_dot(dir).abs())
            };
            here.iter().filter_map(|s| cost(s.2).map(|c| (c, s))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, s)| s)
        }
    };
    if let Some(s) = next {
        focus.0 = Some(s.1);
    }
}

fn mark(focus: Res<Focus>, mut stops: Query<(&Stop, &mut Outline)>) {
    for (stop, mut outline) in &mut stops {
        let color = if focus.0 == Some(stop.1) { ui::GOLD } else { Color::NONE };
        if outline.color != color {
            outline.color = color;
        }
    }
}
