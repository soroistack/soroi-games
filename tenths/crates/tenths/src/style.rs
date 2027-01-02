//! What all pages share: one row of text sizes, one distance to the edges, one set of shades, and how things come in.
//!
//! Colours mean the same everywhere. `MARK` is where you are and what the main button does. `INK` is to read and `DIM`
//! stands beside it. `FASTER` and `SLOWER` are only for gaps, `BEST_LAP` only for laps, and the colours of medals and
//! flags only for medals and flags. Behind words there is a soft shade of `night` from the edge, not a box, so the car
//! and the road stay the picture.

use bevy::prelude::*;
use bevy::ui::UiSystems;

use crate::challenge::Days;
use crate::game::Screen;
use crate::garage::Garage;
use crate::hud::night;
use crate::library::Library;

/// Every text has one of these heights in pixels, each about a third more than the one before. Nothing is smaller, so
/// you can read it from the sofa.
const SIZES: [f32; 9] = [18.0, 22.0, 28.0, 36.0, 48.0, 64.0, 84.0, 110.0, 150.0];

/// The nearest of the sizes that does not need clearly more room.
pub fn size(wanted: f32) -> f32 {
    SIZES.into_iter().rev().find(|s| *s <= wanted * 1.072).unwrap_or(SIZES[0])
}

/// The name of a page, top left. What it is about, a track, a car or a lesson, is a step larger.
pub const TITLE: f32 = 48.0;
pub const NAME: f32 = 64.0;

/// Round corners of everything that can be pressed, and the light on the line that is chosen.
pub const ROUND: f32 = 8.0;
pub fn lit(share: f32) -> Color {
    Color::srgba(1.0, 1.0, 1.0, 0.16 * share)
}

/// The distance of a page to the edges of the picture.
pub fn page() -> UiRect {
    UiRect { left: px(56), right: px(56), top: px(32), bottom: px(32) }
}

fn across(stops: &[(f32, i32)]) -> BackgroundGradient {
    BackgroundGradient::from(LinearGradient::to_right(stops.iter().map(|(dark, at)| ColorStop::percent(night(*dark), *at)).collect::<Vec<_>>()))
}

/// A page that stands over the whole left side.
pub fn left() -> BackgroundGradient {
    across(&[(0.92, 0), (0.80, 28), (0.42, 46), (0.0, 66)])
}

/// Dark on both sides and open in the middle.
pub fn sides() -> BackgroundGradient {
    across(&[(0.95, 0), (0.84, 30), (0.36, 50), (0.88, 63), (0.965, 74), (0.97, 100)])
}

/// The car stands in the middle, in a hall that is dark already.
pub fn garage() -> BackgroundGradient {
    across(&[(0.94, 0), (0.80, 26), (0.0, 42), (0.0, 58), (0.62, 74), (0.80, 100)])
}

/// What you change shows at once on the right, so nothing lies over it there.
pub fn settings() -> BackgroundGradient {
    across(&[(0.94, 0), (0.88, 30), (0.70, 46), (0.0, 64)])
}

/// The page after a run: words from the left, the comparison on the right.
pub fn result() -> BackgroundGradient {
    across(&[(0.94, 0), (0.86, 24), (0.42, 40), (0.10, 50), (0.46, 60), (0.84, 70), (0.92, 100)])
}

/// Seconds that a part of a page needs to come in.
const IN: f32 = 0.38;

/// Comes in from this far away, in pixels.
#[derive(Component, Clone, Copy)]
#[require(UiTransform)]
pub struct Comes {
    from: Vec2,
    /// Each time another road, car or day is in view, not only with the page.
    each: bool,
    wait: f32,
}

impl Comes {
    /// With the page.
    pub fn with_page(x: f32, y: f32) -> Comes {
        Comes { from: Vec2::new(x, y), each: false, wait: 0.0 }
    }

    /// With every other road, car or day too.
    pub fn with_pick(x: f32, y: f32) -> Comes {
        Comes { from: Vec2::new(x, y), each: true, wait: 0.0 }
    }
}

/// Seconds since the page changed, and since something else was picked. A page is often written again, and what has come
/// in then stays where it is.
#[derive(Resource)]
struct Moves {
    page: f32,
    pick: f32,
    picked: (usize, usize, i64),
}

pub struct StylePlugin;

impl Plugin for StylePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Moves { page: 9.0, pick: 9.0, picked: (0, 0, 0) }).add_systems(PostUpdate, come.before(UiSystems::Prepare));
    }
}

fn come(
    // A page also comes in while the race stands still.
    time: Res<Time<Real>>,
    screen: Res<State<Screen>>,
    (library, garage, days): (Res<Library>, Res<Garage>, Res<Days>),
    mut moves: ResMut<Moves>,
    mut parts: Query<(&Comes, &mut UiTransform)>,
) {
    let dt = time.delta_secs().min(0.05);
    let picked = (library.selected, garage.car, days.day);
    moves.page = if screen.is_changed() { 0.0 } else { moves.page + dt };
    moves.pick = if screen.is_changed() || moves.picked != picked { 0.0 } else { moves.pick + dt };
    moves.picked = picked;
    for (part, mut transform) in &mut parts {
        let since = if part.each { moves.pick } else { moves.page };
        let left = (1.0 - (since - part.wait) / IN).clamp(0.0, 1.0).powi(3);
        let place = Val2::px(part.from.x * left, part.from.y * left);
        if transform.translation != place {
            transform.translation = place;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_never_needs_much_more_room() {
        assert_eq!([9.0, 19.0, 21.0, 30.0, 34.0, 60.0, 118.0].map(size), [18.0, 18.0, 22.0, 28.0, 36.0, 64.0, 110.0]);
    }
}
