//! Short words for what just happened.

use super::*;

/// A word that jumps in, rises and fades. Counts its seconds.
#[derive(Component)]
pub(super) struct Rise(f32);

/// Short words for everything that happens.
pub(super) fn moments(
    mut commands: Commands,
    fonts: Res<Fonts>,
    party: Res<Party>,
    round: Res<Round>,
    eyes: Query<(Entity, &Eye)>,
    mut moments: MessageReader<Moment>,
) {
    let k = size_of(round.cars.len());
    let mut say = |seat: usize, words: String, size: f32, color: Color, y: f32| {
        let Some((camera, _)) = eyes.iter().find(|(_, e)| e.0 == seat) else { return };
        let node = across(percent(y));
        commands.spawn((Words, UiTargetCamera(camera), node)).with_child((
            Rise(0.0),
            fonts.strong(words, size * k, color),
            Node { padding: UiRect::axes(px(20.0 * k), px(4.0 * k)), ..default() },
            BackgroundColor(night(0.55)),
        ));
    };
    for moment in moments.read() {
        match *moment {
            Moment::Out(seat) | Moment::Bang(seat) => {
                for other in (0..round.cars.len()).filter(|&s| s != seat && !round.is_out(s)) {
                    say(other, format!("{} is out", name(&party, party.racers[seat])), 48.0, INK, 26.0);
                }
            }
            Moment::Passed(from, to) => {
                let (got, free) = if round.mode == Mode::Bomb { ("You have the bomb", "Safe") } else { ("You are it", "Free") };
                say(to, got.into(), 70.0, INK, 30.0);
                if from != to {
                    say(from, free.into(), 70.0, FASTER, 30.0);
                }
            }
            Moment::Turn(_) => {}
        }
    }
}

pub(super) fn rise(
    time: Res<Time>,
    mut commands: Commands,
    mut words: Query<(&mut Rise, &ChildOf, &mut UiTransform, &mut TextColor, &mut BackgroundColor)>,
) {
    for (mut rise, root, mut transform, mut color, mut back) in &mut words {
        rise.0 += time.delta_secs();
        let age = rise.0;
        if age > 1.3 {
            commands.entity(root.parent()).despawn();
            continue;
        }
        let fade = ((1.3 - age) / 0.4).min(1.0);
        transform.scale = Vec2::splat(1.0 + 0.5 * (1.0 - age / 0.22).max(0.0).powi(3));
        transform.translation.y = px(-34.0 * age);
        color.0.set_alpha(fade);
        back.0 = night(0.55 * fade);
    }
}
