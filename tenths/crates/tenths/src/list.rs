//! A list to choose from with the arrows, the D-pad or the mouse: the first page of the game and the pause have the same.

use bevy::prelude::*;

use crate::hud::{DIM, Fonts, INK};
use crate::parts::{Holds, MARK, cap};
use crate::style;
use crate::sound::Loud;
use crate::synth::{Kind, Strike};

pub struct ListPlugin;

impl Plugin for ListPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<List>().add_systems(PostUpdate, lean.before(bevy::ui::UiSystems::Prepare));
    }
}

/// Only one list is open at a time.
#[derive(Resource, Default)]
pub struct List {
    /// The line that is chosen.
    pub at: usize,
    /// The line that was clicked.
    pressed: Option<usize>,
}

impl List {
    /// Moves along the lines, and says which one was taken.
    pub fn walk(&mut self, count: usize, keys: &ButtonInput<KeyCode>, pads: &Query<&Gamepad>, loud: &mut MessageWriter<Loud>) -> Option<usize> {
        let pressed = |codes: [KeyCode; 2], button| keys.any_just_pressed(codes) || pads.iter().any(|p| p.just_pressed(button));
        let was = self.at;
        if pressed([KeyCode::ArrowDown, KeyCode::KeyS], GamepadButton::DPadDown) {
            self.at = (self.at + 1) % count;
        }
        if pressed([KeyCode::ArrowUp, KeyCode::KeyW], GamepadButton::DPadUp) {
            self.at = (self.at + count - 1) % count;
        }
        let mut tone = |pitch: f32, volume: f32| {
            loud.write(Loud(Strike { kind: Kind::Pluck(pitch), loud: volume, wait: 0.0, pan: 0.0 }));
        };
        if was != self.at {
            tone(392.0, 0.30);
        }
        let taken = self.pressed.take().or_else(|| pressed([KeyCode::Enter, KeyCode::Space], GamepadButton::South).then_some(self.at));
        if taken.is_some() {
            tone(587.3, 0.40);
        }
        taken
    }
}

/// How much a line is lit up, and how long it has been there.
#[derive(Component)]
#[require(UiTransform)]
struct Line {
    no: usize,
    main: bool,
    lit: f32,
    age: f32,
}

/// The key next to a line. Only the chosen one shows it.
#[derive(Component)]
struct Cap(usize);

/// One line. The main one is a block of colour and has a second row of words. `fresh` lets it slide in.
pub fn line(p: &mut ChildSpawnerCommands, fonts: &Fonts, holds: Holds, at: usize, no: usize, (name, more): (&str, &str), main: bool, fresh: bool) {
    let on = at == no;
    p.spawn((
        Line { no, main, lit: if on { 1.0 } else { 0.0 }, age: if fresh { 0.0 } else { 9.0 } },
        Node {
            width: px(if main { 560 } else { 460 }),
            margin: UiRect { left: px(-20), bottom: px(if main { 16 } else { 0 }), ..default() },
            padding: UiRect::axes(px(20), px(if main { 14 } else { 7 })),
            column_gap: px(16),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(px(style::ROUND)),
            ..default()
        },
        BackgroundColor(if main { MARK } else { Color::NONE }),
    ))
    .observe(move |_: On<PointerOver>, mut list: ResMut<List>| {
        if list.at != no {
            list.at = no;
        }
    })
    .observe(move |_: On<PointerPress>, mut list: ResMut<List>| list.pressed = Some(no))
    .with_children(|p| {
        let column = Node {
            flex_direction: if main { FlexDirection::Column } else { FlexDirection::Row },
            align_items: if main { AlignItems::Start } else { AlignItems::Baseline },
            column_gap: px(16),
            ..default()
        };
        p.spawn((column, Pickable::IGNORE)).with_children(|p| {
            p.spawn((fonts.strong(name, if main { 36.0 } else { 28.0 }, INK), Pickable::IGNORE));
            if !more.is_empty() {
                p.spawn((fonts.label(more, 22.0, if main { INK } else { DIM }), Pickable::IGNORE));
            }
        });
        let shown = if on { Visibility::Inherited } else { Visibility::Hidden };
        p.spawn((Cap(no), shown, Node::default(), Pickable::IGNORE)).with_children(|p| cap(p, fonts, holds.name("Enter", "A")));
    });
}

/// Moves the light from line to line, and lets the list slide in from the side.
fn lean(time: Res<Time<Real>>, list: Res<List>, mut lines: Query<(&mut Line, &mut UiTransform, &mut BackgroundColor)>, mut caps: Query<(&Cap, &mut Visibility)>) {
    let dt = time.delta_secs().min(0.05);
    for (mut line, mut transform, mut back) in &mut lines {
        let want = if line.no == list.at { 1.0 } else { 0.0 };
        line.lit += (want - line.lit) * (1.0 - (-20.0 * dt).exp());
        line.age += dt;
        let left = 1.0 - ((line.age - line.no as f32 * 0.03) / 0.3).clamp(0.0, 1.0);
        transform.set_if_neq(UiTransform::from_translation(Val2::px(10.0 * line.lit - 660.0 * left.powi(3), 0.0)));
        let color = if line.main { MARK.mix(&Color::srgb(1.0, 0.43, 0.32), line.lit) } else { style::lit(line.lit) };
        if back.0 != color {
            back.0 = color;
        }
    }
    for (cap, mut visible) in &mut caps {
        visible.set_if_neq(if cap.0 == list.at { Visibility::Inherited } else { Visibility::Hidden });
    }
}
