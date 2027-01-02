//! How much there is to draw. A level sets everything at once, and each part can be changed by itself. The first time the
//! game starts it measures this computer and picks a level.

use std::time::Duration;

use bevy::light::DirectionalLightShadowMap;
use bevy::platform::time::Instant;
use bevy::prelude::*;

use crate::game::{Screen, Seat};
use crate::home::at_home;
use crate::hud::{Fonts, INK, night};
use crate::settings::Settings;
use crate::shot::Shot;
use crate::world::Now;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Level {
    /// What the measure found.
    #[default]
    Auto,
    Low,
    Medium,
    High,
    Ultra,
    /// Some parts were changed by hand.
    Own,
}

impl Level {
    pub const ALL: [Level; 6] = [Level::Auto, Level::Low, Level::Medium, Level::High, Level::Ultra, Level::Own];

    pub fn name(self) -> &'static str {
        match self {
            Level::Auto => "Automatic",
            Level::Low => "Low",
            Level::Medium => "Medium",
            Level::High => "High",
            Level::Ultra => "Ultra",
            Level::Own => "Your own",
        }
    }

    /// The parts of a level. `Auto` and `Own` have none of their own.
    pub fn parts(self) -> Graphics {
        match self {
            Level::Low => Graphics { scale: 2, dynamic: 1, shadows: 0, far: 0, plants: 1, mirror: 0, smoke: 0, smooth: 1, glow: 0, blur: 0 },
            Level::Medium => Graphics { scale: 4, dynamic: 1, shadows: 1, far: 1, plants: 1, mirror: 1, smoke: 1, smooth: 1, glow: 1, blur: 0 },
            Level::Auto | Level::High | Level::Own => Graphics { scale: 5, dynamic: 1, shadows: 2, far: 2, plants: 2, mirror: 1, smoke: 2, smooth: 2, glow: 1, blur: 0 },
            Level::Ultra => Graphics { scale: 5, dynamic: 0, shadows: 3, far: 3, plants: 3, mirror: 1, smoke: 2, smooth: 2, glow: 1, blur: 1 },
        }
    }

    /// The best level for a computer that draws this many pictures a second with `High` and nothing that holds it back.
    fn of(rate: f32) -> Level {
        if cfg!(target_arch = "wasm32") {
            return if rate >= 45.0 { Level::Medium } else { Level::Low };
        }
        match rate {
            r if r >= 150.0 => Level::Ultra,
            r if r >= 80.0 => Level::High,
            // `Medium` takes half the time of `High`, so this is 60 with the dynamic resolution for the busy places.
            r if r >= 32.0 => Level::Medium,
            _ => Level::Low,
        }
    }
}

/// Every part is a step, and 0 is the least.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Graphics {
    /// How many of the pixels are drawn: one of the `SCALES`.
    pub scale: usize,
    /// Draws fewer pixels when a picture takes too long.
    pub dynamic: usize,
    pub shadows: usize,
    pub far: usize,
    pub plants: usize,
    pub mirror: usize,
    pub smoke: usize,
    /// 0 nothing, 1 a quick pass at the end, 2 four samples for each pixel.
    pub smooth: usize,
    pub glow: usize,
    pub blur: usize,
}

pub const SCALES: [f32; 6] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0];

impl Graphics {
    pub fn numbers(&self) -> [usize; 10] {
        [self.scale, self.dynamic, self.shadows, self.far, self.plants, self.mirror, self.smoke, self.smooth, self.glow, self.blur]
    }

    /// A number that is too large becomes the largest there is.
    pub fn of(numbers: [usize; 10]) -> Graphics {
        const MOST: [usize; 10] = [SCALES.len() - 1, 1, 3, 3, 3, 1, 2, 2, 1, 1];
        let [scale, dynamic, shadows, far, plants, mirror, smoke, smooth, glow, blur] = std::array::from_fn(|i| numbers[i].min(MOST[i]));
        Graphics { scale, dynamic, shadows, far, plants, mirror, smoke, smooth, glow, blur }
    }

    /// Metres that the shadows of the sun reach, and in how many steps.
    pub fn shadow(&self) -> Option<(f32, usize)> {
        if cfg!(target_arch = "wasm32") {
            return [None, Some((70.0, 1)), Some((110.0, 1)), Some((150.0, 1))][self.shadows];
        }
        [None, Some((70.0, 1)), Some((150.0, 2)), Some((240.0, 3))][self.shadows]
    }

    /// How much farther trees keep their leaves than with `High`.
    pub fn sight(&self) -> f32 {
        [0.45, 0.7, 1.0, 1.6][self.far]
    }

    /// The same for grass, flowers and people. 0 leaves them out.
    pub fn growth(&self) -> f32 {
        [0.0, 0.5, 1.0, 1.6][self.plants]
    }
}

/// Pictures per second at most. 0 is no limit.
pub const LIMITS: [u32; 7] = [0, 30, 60, 75, 120, 144, 240];

/// The first start: seconds since the world came into view, and the pictures since the measure began.
#[derive(Resource, Default)]
pub struct Measure {
    since: f32,
    count: u32,
    /// Seconds that the words stay after it.
    told: f32,
}

impl Measure {
    /// Nothing may hold the pictures back now.
    pub fn runs(&self) -> bool {
        self.count > 0
    }
}

/// Seconds for the world to settle, and seconds of the measure.
const SETTLE: f32 = 1.0;
const LONG: f32 = 1.4;

pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Measure>().add_systems(Update, shadow_map);
        if !app.world().contains_resource::<Shot>() {
            app.add_systems(Update, (measure, tell).chain()).add_systems(Last, hold);
        }
    }
}

/// Every view has shadow maps of its own, so with several each is small.
fn shadow_map(settings: Res<Settings>, seats: Query<&Seat>, mut map: ResMut<DirectionalLightShadowMap>) {
    let size = [1024, 2048, 2048, 4096][settings.graphics().shadows].min(if seats.iter().len() > 1 { 1024 } else { 4096 });
    if map.size != size {
        map.size = size;
    }
}

fn measure(
    time: Res<Time<Real>>,
    screen: Res<State<Screen>>,
    place: Res<crate::home::Place>,
    now: Res<Now>,
    mut settings: ResMut<Settings>,
    mut measure: ResMut<Measure>,
) {
    let wanted = settings.level == Level::Auto && settings.measured.is_none();
    // It starts again on the next visit when somebody was quicker.
    if !wanted || *screen.get() != Screen::Menu || !at_home(place) || now.track.is_empty() {
        if measure.since > 0.0 {
            *measure = Measure { told: measure.told, ..default() };
        }
        return;
    }
    // A frame that lays the track says nothing about this computer.
    let dt = time.delta_secs();
    measure.since += dt.min(0.1);
    if measure.since > SETTLE {
        measure.count += 1;
    }
    let long = measure.since - SETTLE;
    if long > LONG {
        settings.measured = Some(Level::of(measure.count as f32 / long));
        *measure = Measure { told: 4.0, ..default() };
    }
}

#[derive(Component)]
struct Told;

fn tell(
    mut commands: Commands,
    time: Res<Time<Real>>,
    settings: Res<Settings>,
    fonts: Res<Fonts>,
    mut measure: ResMut<Measure>,
    old: Query<(Entity, &Children), With<Told>>,
    mut texts: Query<&mut Text>,
) {
    if measure.told > 0.0 {
        measure.bypass_change_detection().told -= time.delta_secs();
    }
    let words = if measure.since > 0.0 {
        String::from("Finding the best graphics for this computer")
    } else if measure.told > 0.0 {
        settings.measured.map_or(String::new(), |level| format!("Graphics: {}. Change them in Settings", level.name()))
    } else {
        String::new()
    };
    if words.is_empty() {
        for (e, _) in &old {
            commands.entity(e).despawn();
        }
        return;
    }
    if let Ok((_, children)) = old.single() {
        for child in children.iter() {
            if let Ok(mut text) = texts.get_mut(child) {
                text.set_if_neq(Text(words.clone()));
            }
        }
        return;
    }
    commands
        .spawn((
            Told,
            GlobalZIndex(16),
            Pickable::IGNORE,
            Node { position_type: PositionType::Absolute, right: px(56), top: px(40), padding: UiRect::axes(px(16), px(8)), border_radius: BorderRadius::all(px(8)), ..default() },
            BackgroundColor(night(0.72)),
        ))
        .with_child((fonts.strong(words, 22.0, INK), Pickable::IGNORE));
}

/// Waits until the next picture is due.
fn hold(settings: Res<Settings>, measure: Res<Measure>, mut due: Local<Option<Instant>>) {
    let limit = LIMITS[settings.limit];
    if limit == 0 || measure.runs() {
        *due = None;
        return;
    }
    let long = Duration::from_secs(1) / limit;
    let now = Instant::now();
    let next = due.map_or(now, |d| d.max(now - long));
    if next > now {
        crate::threads::sleep(next - now);
    }
    *due = Some(next + long);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_survives_the_file() {
        for level in Level::ALL {
            assert_eq!(Graphics::of(level.parts().numbers()), level.parts());
        }
        assert_eq!(Graphics::of([99; 10]).scale, SCALES.len() - 1);
    }
}
