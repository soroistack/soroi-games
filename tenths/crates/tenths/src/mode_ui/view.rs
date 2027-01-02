//! What a player sees in the own view: the badge, the light at the edges and the dark when the car is out.

use super::*;

/// What matters now, under the name of the player.
#[derive(Component)]
pub(super) struct Badge {
    seat: usize,
    /// This one is it, has the bomb or is last, and for how long that did not change.
    hot: bool,
    since: f32,
    /// The points on the screen run after the real ones.
    points: f32,
}

#[derive(Component)]
pub(super) struct BadgeWords(usize);

#[derive(Component)]
pub(super) struct Fuse {
    seat: usize,
    full: f32,
}

#[derive(Component)]
pub(super) struct Glow {
    seat: usize,
    now: f32,
}

#[derive(Component)]
pub(super) struct Veil {
    seat: usize,
    age: f32,
}

#[derive(Component)]
pub(super) struct StillIn;

pub(super) fn spawn(commands: &mut Commands, to: UiTargetCamera, fonts: &Fonts, round: &Round, seat: usize) {
    let k = size_of(round.cars.len());
    let right = right_side(round.cars.len(), seat);
    let full = Node { height: percent(100), ..across(px(0)) };
    commands.spawn((Words, Glow { seat, now: 0.0 }, GlobalZIndex(-3), to.clone(), full.clone(), BackgroundGradient(Vec::new()), Visibility::Hidden));
    commands
        .spawn((
            Words,
            Veil { seat, age: 0.0 },
            GlobalZIndex(-2),
            to.clone(),
            Node { padding: UiRect::top(percent(9)), ..full },
            BackgroundColor(night(0.0)),
            Visibility::Hidden,
        ))
        .with_children(|p| {
            p.spawn(fonts.strong("Out", 104.0 * k, INK));
            p.spawn((StillIn, fonts.label("", 30.0 * k, INK)));
        });
    commands
        .spawn((
            Words,
            Badge { seat, hot: false, since: 9.0, points: 0.0 },
            Pop(-2.0),
            to.clone(),
            Node {
                position_type: PositionType::Absolute,
                left: if right { auto() } else { px(20.0 * k) },
                right: if right { px(20.0 * k) } else { auto() },
                top: px(84.0 * k),
                align_items: if right { AlignItems::End } else { AlignItems::Start },
                row_gap: px(6.0 * k),
                ..chip(16.0 * k, 8.0 * k)
            },
            BackgroundColor(night(0.62)),
            Visibility::Hidden,
        ))
        .with_children(|p| {
            p.spawn((BadgeWords(seat), fonts.strong("", 34.0 * k, INK)));
            let bar = Node { height: px(9.0 * k), border_radius: BorderRadius::MAX, display: Display::None, ..default() };
            p.spawn((Fuse { seat, full: 290.0 * k }, bar, BackgroundColor(INK)));
        });
}

/// What the badge says, and whether it is a warning.
fn state(round: &Round, badge: &Badge) -> (String, bool) {
    let seat = badge.seat;
    let mine = round.holder == Some(seat);
    match round.mode {
        Mode::Last if round.last() == Some(seat) => ("Last place".into(), true),
        Mode::Last => (round.order().iter().position(|&s| s == seat).map_or("", place).into(), false),
        Mode::Tag if mine => ("You are it".into(), true),
        Mode::Bomb if mine => ("You have the bomb".into(), true),
        Mode::Tag | Mode::Bomb if round.holder.is_none() => ("Get away".into(), false),
        Mode::Tag => (format!("Free {:.1}", round.cars[seat].score), false),
        Mode::Bomb => ("Safe".into(), false),
        _ => (format!("{:.0} points", badge.points), false),
    }
}

pub(super) fn badges(
    time: Res<Time>,
    party: Res<Party>,
    round: Res<Round>,
    beat: Res<Beat>,
    mut badges: Query<(&mut Badge, &mut Pop, &mut BackgroundColor, &mut Visibility)>,
    mut texts: Query<(&BadgeWords, &mut Text, &mut TextColor)>,
    mut fuses: Query<(&Fuse, &mut Node, &mut UiTransform)>,
) {
    let racing = matches!(party.phase, Phase::Racing(_));
    for (mut badge, mut pop, mut back, mut visible) in &mut badges {
        visible.set_if_neq(if racing && !round.is_out(badge.seat) { Visibility::Inherited } else { Visibility::Hidden });
        let score = round.cars[badge.seat].score;
        badge.points += (score - badge.points) * (time.delta_secs() * 9.0).min(1.0);
        if score - badge.points < 1.0 {
            badge.points = score;
        }
        badge.since += time.delta_secs();
        let (words, hot) = state(&round, &badge);
        if hot != badge.hot {
            // Two cars side by side would make it flicker.
            if badge.since < 0.4 {
                continue;
            }
            (badge.hot, badge.since, pop.0) = (hot, 0.0, 0.0);
        }
        back.0 = if hot { round.mode.color() } else { night(0.62) };
        for (_, mut text, mut color) in texts.iter_mut().filter(|t| t.0.0 == badge.seat) {
            text.set_if_neq(Text(words.clone()));
            color.0 = if hot { ink_on(round.mode.color()) } else { INK };
        }
    }
    for (fuse, mut node, mut transform) in &mut fuses {
        let lit = round.mode == Mode::Bomb && round.holder == Some(fuse.seat);
        let display = if lit { Display::Flex } else { Display::None };
        if !lit && node.display == display {
            continue;
        }
        node.display = display;
        node.width = px(fuse.full * (1.0 - urgency(&round)));
        transform.scale.y = 1.0 + 0.9 * beat.0;
    }
}

pub(super) fn glow(
    time: Res<Time>,
    round: Res<Round>,
    beat: Res<Beat>,
    badges: Query<&Badge>,
    mut glows: Query<(&mut Glow, &mut BackgroundGradient, &mut Visibility)>,
) {
    let near = urgency(&round);
    for (mut glow, mut back, mut visible) in &mut glows {
        let hot = badges.iter().any(|b| b.seat == glow.seat && b.hot) && !round.is_out(glow.seat);
        let want = if hot { 0.22 + 0.26 * near + 0.22 * near * beat.0 } else { 0.0 };
        glow.now += (want - glow.now) * (time.delta_secs() * 10.0).min(1.0);
        let shown = glow.now > 0.01;
        visible.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        if shown {
            let stop = |part: f32, at: i32| ColorStop::percent(round.mode.color().with_alpha(glow.now * part), at);
            let stops = vec![stop(0.0, 58), stop(0.22, 72), stop(1.0, 96)];
            *back = RadialGradient::new(UiPosition::CENTER, RadialGradientShape::FarthestCorner, stops).into();
        }
    }
}

/// Dark at first, then clear enough to watch the others.
pub(super) fn veils(
    time: Res<Time>,
    party: Res<Party>,
    round: Res<Round>,
    mut veils: Query<(&mut Veil, &mut BackgroundColor, &mut Visibility)>,
    mut still: Query<&mut Text, With<StillIn>>,
) {
    for (mut veil, mut back, mut visible) in &mut veils {
        let out = round.is_out(veil.seat);
        visible.set_if_neq(if out { Visibility::Inherited } else { Visibility::Hidden });
        if out {
            veil.age += time.delta_secs();
            back.0 = night((veil.age / 0.35).min(1.0) * (0.80 - 0.42 * (veil.age - 1.4).clamp(0.0, 1.0)));
        }
    }
    let names: Vec<&str> = (0..round.cars.len()).filter(|&s| !round.is_out(s)).map(|s| name(&party, party.racers[s])).collect();
    for mut text in &mut still {
        text.set_if_neq(Text(format!("Still in: {}", names.join(", "))));
    }
}
