//! The pages that lie over the game in the training, and the parts they are made of.

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    text::LetterSpacing,
    window::{CursorOptions, PrimaryWindow},
};
use kickback_sim::{PlayerId, World as SimWorld};

use crate::{
    LocalPlayer, PrevPositions, Sim,
    focus::{Place, Stop},
    menu::{MenuOpen, PlayerName},
    net_client::NetStatus,
    ui::{DIM, INK, RUST, caps, plate, text},
};
pub use crate::ui::{FAINT, PANEL};

const NIGHT: Color = Color::srgb(0.018, 0.024, 0.032);
pub const COLUMN: f32 = 470.0;

pub struct PagesPlugin;

impl Plugin for PagesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Page>().add_systems(Update, hover);
    }
}

#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    None,
    /// The title page of the training, over the main menu.
    Training,
    TrainingPause,
    /// After the first battle of a new player.
    FirstBattle,
}

impl Page {
    fn title(self) -> bool {
        self == Page::Training
    }

    /// The game stands still under it, unless others play too.
    fn stops(self) -> bool {
        matches!(self, Page::TrainingPause | Page::FirstBattle)
    }
}

/// No tick runs under a title page.
pub fn runs(page: Res<Page>) -> bool {
    !page.title()
}

pub fn covered(page: Res<Page>) -> bool {
    *page != Page::None
}

pub fn name(ecs: &World) -> String {
    let name = ecs.resource::<PlayerName>().0.trim();
    if name.is_empty() { "You".into() } else { name.into() }
}

/// Back to the main menu and the battle behind it.
pub fn leave(ecs: &mut World) {
    let mut world = SimWorld::new(fastrand::u64(..));
    let me = world.add_player("You", false);
    put(ecs, (world, me), Page::None);
    ecs.resource_mut::<MenuOpen>().0 = true;
}

/// Starts a game that runs in this client.
pub fn put(ecs: &mut World, (world, me): (SimWorld, PlayerId), page: Page) {
    crate::net_client::leave(ecs);
    ecs.insert_resource(Sim(world));
    ecs.insert_resource(LocalPlayer(me));
    ecs.insert_resource(PrevPositions::default());
    ecs.resource_mut::<MenuOpen>().0 = page.title();
    show(ecs, page);
}

pub fn show(ecs: &mut World, page: Page) {
    *ecs.resource_mut::<Page>() = page;
    let stop = page.stops() && !ecs.contains_resource::<NetStatus>();
    let mut time = ecs.resource_mut::<Time<Virtual>>();
    if stop { time.pause() } else { time.unpause() }
    let menu = ecs.resource::<MenuOpen>().0;
    let mut cursors = ecs.query_filtered::<&mut CursorOptions, With<PrimaryWindow>>();
    for mut cursor in cursors.iter_mut(ecs) {
        cursor.visible = menu || page != Page::None;
    }
}

/// The dark sheet a page is written on. The pause is darker, all others keep the land behind them in sight.
pub fn sheet(camera: Entity, dark: bool) -> impl Bundle {
    let shade: [f32; 3] = if dark { [0.84; 3] } else { [0.94, 0.8, 0.45] };
    let back = LinearGradient::to_right(shade.into_iter().zip([0, 58, 100]).map(|(a, at)| ColorStop::percent(NIGHT.with_alpha(a), at)).collect());
    (
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), padding: UiRect::horizontal(percent(7)), column_gap: percent(6), align_items: AlignItems::Center, ..default() },
        BackgroundGradient::from(back),
        GlobalZIndex(210),
        UiTargetCamera(camera),
    )
}

pub fn column(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Column, row_gap: px(gap), ..default() }
}

/// Colours of a button at rest and under the mouse.
#[derive(Component)]
pub struct Look {
    pub idle: Color,
    pub hot: Color,
}

fn hover(mut buttons: Query<(&Look, &Hovered, &mut BorderColor, &mut BackgroundColor), Changed<Hovered>>) {
    for (look, hovered, mut border, mut background) in &mut buttons {
        let on = hovered.get();
        border.left = if on { INK } else { Color::NONE };
        background.0 = if on { look.hot } else { look.idle };
    }
}

/// The number is its place for the gold frame. The main one has 0.
pub fn button(p: &mut ChildSpawnerCommands, stop: u32, press: impl Bundle, label: &str, hint: &str, main: bool) {
    p.spawn((
        press,
        Stop(Place::Page, stop),
        Node { width: px(COLUMN), align_items: AlignItems::Center, column_gap: px(20), padding: UiRect::new(px(18), px(24), px(13), px(15)), ..default() },
        plate(if main { RUST } else { PANEL }),
    ))
    .with_children(|p| {
        p.spawn((Node { flex_grow: 1.0, ..default() }, caps(label, 22.0, INK), TextLayout::no_wrap()));
        p.spawn((caps(hint, 12.0, if main { INK } else { DIM }), TextLayout::no_wrap()));
    });
}

pub fn head(p: &mut ChildSpawnerCommands, title: &str, line: &str) {
    p.spawn((caps(title, 72.0, INK), TextLayout::no_wrap()));
    p.spawn((text(line, 19.0, DIM), Node { margin: UiRect::bottom(px(26)), max_width: px(620), ..default() }));
}

pub fn section(p: &mut ChildSpawnerCommands, title: &str) {
    p.spawn((text(title, 17.0, INK), LetterSpacing::Px(2.0), Node { margin: UiRect::bottom(px(8)), ..default() }));
}

pub fn row(p: &mut ChildSpawnerCommands, name: &str, value: String, color: Color) {
    p.spawn((Node { width: px(COLUMN), padding: UiRect::axes(px(2), px(7)), border: UiRect::bottom(px(1)), align_items: AlignItems::Baseline, ..default() }, BorderColor::all(FAINT))).with_children(|p| {
        p.spawn((Node { flex_grow: 1.0, ..default() }, caps(name, 13.0, DIM)));
        p.spawn((text(value, 19.0, color), TextLayout::no_wrap()));
    });
}
