//! Big callouts across the screen when the fight turns: trenches taken, lost or under attack, a new round,
//! the lead changing hands, the clock running out, a team wiped out and bad weather coming in.

use std::collections::VecDeque;

use bevy::{
    prelude::*,
    text::LetterSpacing,
    ui::{BackgroundGradient, ColorStop, Gradient, RadialGradient, RadialGradientShape, UiPosition},
};
use kickback_sim::{
    DT, Event, Team, World,
    modes::Mode,
    rules::{self, FOBS, ROUNDS_TO_WIN},
    weather,
};

use crate::{
    LocalPlayer, Sim,
    camera::{FreeLook, Shake},
    replay::Fact,
    ui::{self, Icon},
};
use crate::ui::{AMBER, GOLD, INK, PANEL, RUST};


// The HUD's colours.
const SLATE: Color = Color::srgb(0.5, 0.62, 0.84);

/// Seconds a callout stays when nothing waits behind it, and when another one waits.
const SHOW: f32 = 2.8;
const SHOW_BUSY: f32 = 1.6;
const OUT: f32 = 0.35;
const MAX_WAITING: usize = 3;
/// The same kind of callout is not repeated sooner than this.
const ATTACK_QUIET: f32 = 20.0;
const WIPE_QUIET: f32 = 10.0;

/// What the sound and the screen glow say: good for the player, bad, or a warning.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tone {
    Gain,
    Loss,
    Alert,
}

/// A callout as it goes up on screen. Written once, when it starts to show.
#[derive(Message, Clone)]
pub struct Callout {
    pub title: String,
    pub sub: String,
    pub tone: Tone,
    pub color: Color,
}

#[derive(Resource, Default)]
pub struct Waiting(VecDeque<Callout>);

impl Waiting {
    /// News from another part of the game. Dropped when enough waits already.
    pub fn tell(&mut self, title: String, sub: String, tone: Tone, color: Color) {
        if self.0.len() < MAX_WAITING {
            self.0.push_back(Callout { title, sub, tone, color });
        }
    }
}

/// Clear of the front strip at the top.
const UNDER_STRIP: f32 = 128.0;

#[derive(Component)]
pub(crate) struct Stage;

#[derive(Component)]
struct EdgeGlow;

pub struct CalloutPlugin;

impl Plugin for CalloutPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Callout>().init_resource::<Waiting>().add_systems(Startup, setup).add_systems(Update, (watch, show).chain());
    }
}

fn setup(mut commands: Commands) {
    let full = Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() };
    commands.spawn((EdgeGlow, full, BackgroundGradient::default(), GlobalZIndex(119), Pickable::IGNORE));
    commands.spawn((
        Stage,
        Node {
            position_type: PositionType::Absolute,
            top: px(UNDER_STRIP),
            width: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            display: Display::None,
            ..default()
        },
        // Over the loadout screen, so a player who is shopping still sees the news.
        GlobalZIndex(120),
    ));
}

/// The name of a front and what it does to the fight.
fn coming(to: &weather::Weather) -> (&'static str, &'static str) {
    let most = to.rain.max(to.snow).max(to.dust).max(to.fog);
    if to.storm > 0.5 && to.rain == most {
        ("STORM COMING", "MUD SLOWS THE RUN AND THUNDER HIDES STEPS")
    } else if to.rain == most {
        ("RAIN COMING", "MUD SLOWS THE RUN AND STEPS ARE HARD TO HEAR")
    } else if to.snow == most {
        ("SNOW COMING", "IT HIDES YOU, AND YOUR FEET LEAVE TRACKS")
    } else if to.dust == most {
        ("DUST COMING", "NOBODY SEES FAR IN IT")
    } else {
        ("FOG COMING", "NOBODY SEES FAR IN IT. GET CLOSE")
    }
}

pub(crate) fn team_color(world: &World, team: Team) -> Color {
    if team == world.attackers { RUST } else { SLATE }
}

fn held(world: &World, team: Team) -> usize {
    (0..FOBS).filter(|&k| rules::owner(world, k) == Some(team)).count()
}

/// Game state from the last frame, to see what changed.
#[derive(Default)]
struct Watch {
    /// Who held each trench last frame, and who held it last at all this round.
    owner: [Option<Team>; FOBS],
    last_owner: [Option<Team>; FOBS],
    frozen: bool,
    round_left: f32,
    alive: [usize; 2],
    /// When each kind was called out last.
    attack_at: [f32; FOBS],
    wipe_at: f32,
    /// A front was on its way.
    front: bool,
}

#[allow(clippy::too_many_arguments)]
fn watch(
    mut events: MessageReader<Fact>,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    free: Res<FreeLook>,
    time: Res<Time>,
    theater: Res<crate::replay::Theater>,
    mut waiting: ResMut<Waiting>,
    mut was: Local<Watch>,
) {
    let w = &sim.0;
    // A film shows the past: nothing in it is news.
    if theater.now.is_some() {
        return;
    }
    if w.scripted() {
        events.clear();
        *was = Watch::default();
        return;
    }
    let now = time.elapsed_secs();
    let mine = w.soldier(me.0).map(|s| s.team);
    let live = w.round_over_in <= 0.0 && w.freeze_left <= 0.0 && w.play.switch_in <= 0.0;
    // The other kinds of rounds say what counts in them: `modes::words`.
    let front_line = w.play.mode == Mode::Fobs;
    let mut say = |title: String, sub: String, tone: Tone, color: Color| {
        if waiting.0.len() >= MAX_WAITING {
            waiting.0.pop_front();
        }
        waiting.0.push_back(Callout { title, sub, tone, color });
    };

    if w.round_over_in > 0.0 {
        *was = Watch { attack_at: was.attack_at, ..default() };
    }
    if w.freeze_left > 0.0 {
        was.frozen = true;
    } else if was.frozen && w.round_over_in <= 0.0 {
        was.frozen = false;
        let round = w.score[0] + w.score[1] + 1;
        let point = |t: Team| w.score[t.index()] + 1 == ROUNDS_TO_WIN;
        let (title, sub, color) = match mine {
            _ if point(Team::Red) && point(Team::Blue) => ("FINAL ROUND".to_string(), "WINNER TAKES THE MATCH", GOLD),
            Some(t) if point(t) => ("MATCH POINT".to_string(), "WIN THIS ROUND TO WIN THE MATCH", GOLD),
            Some(t) if point(t.other()) => (format!("ROUND {round}"), "LOSE THIS ROUND AND THE MATCH IS OVER", INK),
            _ => (format!("ROUND {round}"), crate::modes::words::aim(w, mine), INK),
        };
        say(title, sub.into(), Tone::Gain, color);
    }

    let ear = w.soldier(me.0).filter(|s| s.alive).map(|s| s.pos).or(free.0);
    for Fact(event) in events.read() {
        match *event {
            Event::Mode(news) => {
                if let Some(c) = crate::modes::words::call(w, mine, news) {
                    say(c.title, c.sub, c.tone, c.color);
                }
            }
            Event::Captured { fob, team } if front_line => {
                let k = fob as usize;
                let before = was.last_owner[k];
                (was.owner[k], was.last_owner[k]) = (Some(team), Some(team));
                let count = held(w, team);
                let last = count == FOBS - 1;
                match mine {
                    Some(t) if t == team => {
                        let title = if before == Some(team) { "TRENCH HELD" } else if count <= FOBS / 2 { "TRENCH WON BACK" } else { "TRENCH TAKEN" };
                        let sub = if last { "ONE MORE TRENCH WINS THE ROUND" } else { "HOLD IT, THEN GO FOR THE NEXT ONE" };
                        say(title.into(), sub.into(), Tone::Gain, team_color(w, team));
                    }
                    Some(_) => {
                        let sub = if last { "HOLD THE LAST TRENCH, THEN TAKE IT BACK" } else { "FALL BACK, THEN TAKE IT BACK" };
                        say("TRENCH LOST".into(), sub.into(), Tone::Loss, team_color(w, team));
                    }
                    None => say(format!("{} TOOK A TRENCH", rules::team_name(w, team)), format!("{count} OF {FOBS} HELD"), Tone::Gain, team_color(w, team)),
                }
            }
            _ => {}
        }
    }

    // An enemy who gets the better of us in our trench makes it neutral at once: it is under attack.
    for k in 0..FOBS {
        let owner = rules::owner(w, k);
        if live && front_line && mine.is_some() && was.owner[k] == mine && owner.is_none() && now - was.attack_at[k] > ATTACK_QUIET {
            was.attack_at[k] = now;
            say("ENEMY IN OUR TRENCH".into(), "GET BACK AND THROW THEM OUT".into(), Tone::Alert, AMBER);
        }
        was.owner[k] = owner;
        if owner.is_some() {
            was.last_owner[k] = owner;
        }
    }

    let front = weather::front(&w.map, w.tick as f32 * DT, ear.map_or(w.map.width * 0.5, |e| e.x)).filter(|f| f.left > 0.0 && f.to.harsh() > 0.25);
    if live && !was.front
        && let Some(f) = front
    {
        let (title, sub) = coming(&f.to);
        say(title.into(), format!("FROM THE LEFT IN {:.0} SECONDS. {sub}", f.left), Tone::Alert, AMBER);
    }
    was.front = front.is_some();

    if live && front_line && was.round_left > 60.0 && w.round_left <= 60.0 {
        let sub = match mine {
            Some(t) => {
                let (a, b) = (held(w, t), held(w, t.other()));
                if a > b { format!("WE HOLD {a} TRENCHES, THEY HOLD {b}") } else if a < b { format!("THEY HOLD {b} TRENCHES, WE HOLD {a}") } else { "NOBODY IS AHEAD. TAKE ONE MORE TRENCH".into() }
            }
            None => format!("TRENCHES {} : {}", held(w, w.attackers), held(w, w.attackers.other())),
        };
        say("ONE MINUTE LEFT".into(), sub, Tone::Alert, AMBER);
    }
    if live && front_line && was.round_left > 0.0 && w.round_left <= 0.0 {
        say("OVERTIME".into(), "THE NEXT TRENCH WINS. AFTER 90 SECONDS MORE KILLS WIN".into(), Tone::Alert, AMBER);
    }
    if w.freeze_left <= 0.0 {
        was.round_left = w.round_left;
    }

    for team in [Team::Red, Team::Blue] {
        let side = w.soldiers.iter().filter(|s| s.team == team && !s.new_joiner);
        let (size, alive) = side.fold((0, 0), |(n, a), s| (n + 1, a + s.alive as usize));
        let i = team.index();
        if live && size >= 2 && was.alive[i] > 0 && alive == 0 && now - was.wipe_at > WIPE_QUIET {
            was.wipe_at = now;
            match mine {
                Some(t) if t == team => say("TEAM WIPED OUT".into(), "HOLD ON UNTIL THE RESPAWN".into(), Tone::Loss, team_color(w, team.other())),
                Some(_) => say("ENEMY TEAM WIPED".into(), "PUSH NOW BEFORE THEY RESPAWN".into(), Tone::Gain, team_color(w, team.other())),
                None => say(format!("{} WIPED OUT", rules::team_name(w, team)), String::new(), Tone::Gain, team_color(w, team.other())),
            }
        }
        was.alive[i] = alive;
    }
}

/// The callout on screen, how long it has shown and how long it stays.
struct Current {
    callout: Callout,
    age: f32,
    life: f32,
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Shows one callout at a time. A waiting one cuts the current one short. The plate is rebuilt every frame while it shows.
#[allow(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    time: Res<Time>,
    sim: Res<Sim>,
    (theater, map, board): (Res<crate::replay::Theater>, Res<crate::tacmap::MapOpen>, Res<crate::scoreboard::ScoreboardOpen>),
    mut waiting: ResMut<Waiting>,
    mut out: MessageWriter<Callout>,
    mut shake: ResMut<Shake>,
    #[cfg(feature = "shop_ui")] shop: Res<crate::shop_ui::ShopOpen>,
    stage: Single<(Entity, &mut Node), With<Stage>>,
    mut glow: Single<&mut BackgroundGradient, With<EdgeGlow>>,
    mut current: Local<Option<Current>>,
    mut calm: Local<f32>,
) {
    *calm = if sim.0.freeze_left > 0.0 { 0.0 } else { *calm + time.delta_secs() };
    // The round banner takes over at the round's end.
    if sim.0.round_over_in > 0.0 || sim.0.scripted() {
        waiting.0.clear();
        *current = None;
    }
    let filming = theater.now.is_some() || map.0;
    if filming {
        *current = None;
    }
    if let Some(c) = current.as_mut() {
        c.age += time.delta_secs();
        if !waiting.0.is_empty() {
            c.life = c.life.min(c.age.max(SHOW_BUSY - OUT) + OUT);
        }
        if c.age >= c.life {
            *current = None;
        }
    }
    if current.is_none()
        && !filming
        // The banner of the new round goes first.
        && *calm > 0.5
        && let Some(next) = waiting.0.pop_front()
    {
        shake.trauma += match next.tone {
            Tone::Gain => 0.1,
            Tone::Loss => 0.2,
            Tone::Alert => 0.0,
        };
        out.write(next.clone());
        *current = Some(Current { callout: next, age: 0.0, life: SHOW });
    }

    let (entity, mut node) = stage.into_inner();
    let Some(Current { callout: c, age: t, life }) = current.as_ref() else {
        node.display = Display::None;
        if !glow.0.is_empty() {
            glow.0.clear();
        }
        return;
    };
    let t = *t;
    node.display = if board.0 { Display::None } else { Display::Flex };
    #[cfg(feature = "shop_ui")]
    let shopping = shop.0;
    #[cfg(not(feature = "shop_ui"))]
    let shopping = false;
    node.top = if shopping { px(0) } else { px(UNDER_STRIP) };

    // A pulse from the screen edges in the callout's colour. Bad news throbs.
    let pulse = match c.tone {
        Tone::Gain => (-t * 3.0).exp(),
        Tone::Loss => (-t * 1.8).exp() * (0.55 + 0.45 * (t * 16.0).cos()),
        Tone::Alert => (-t * 2.0).exp() * 0.4 * (0.5 + 0.5 * (t * 12.0).cos()),
    };
    glow.0 = vec![Gradient::Radial(RadialGradient::new(
        UiPosition::CENTER,
        RadialGradientShape::FarthestCorner,
        vec![ColorStop::percent(c.color.with_alpha(0.0), 70.0), ColorStop::percent(c.color.with_alpha(0.05 * pulse), 100.0)],
    ))];

    let leave = ease((life - t) / OUT);
    let alpha = (t / 0.08).min(1.0) * leave;
    if shopping {
        // One thin line along the upper edge: the lists of guns and parts stay clear.
        commands.entity(entity).despawn_children().with_children(|p| {
            p.spawn((Node { height: px(26), column_gap: px(14), padding: UiRect::horizontal(px(18)), align_items: AlignItems::Center, ..default() }, BackgroundColor(PANEL.mix(&c.color, 0.28).with_alpha(0.92 * alpha)))).with_children(|p| {
                p.spawn((Text::new(c.title.clone()), crate::ui_font(16.0), TextColor(INK.with_alpha(alpha)), LetterSpacing::Px(2.0)));
                if !c.sub.is_empty() {
                    p.spawn((Text::new(c.sub.clone()), crate::ui_font(11.0), TextColor(INK.with_alpha(0.75 * alpha)), LetterSpacing::Px(1.5)));
                }
            });
        });
        return;
    }
    // The plate drops in from above and goes back up.
    let alpha = ease(t / 0.18) * leave;
    let drop = -26.0 * (1.0 - alpha);
    let line = 1.0 - (t / life).clamp(0.0, 1.0);

    commands.entity(entity).despawn_children().with_children(|p| {
        p.spawn((Node { align_items: AlignItems::Center, column_gap: px(18), padding: UiRect::new(px(10), px(34), px(10), px(10)), overflow: Overflow::clip(), ..default() }, ui::plate(PANEL.with_alpha(0.86 * alpha)), UiTransform::from_translation(Val2::px(0.0, drop)))).with_children(|p| {
            p.spawn((Node { position_type: PositionType::Absolute, left: px(0), bottom: px(0), width: percent(100.0 * line), height: px(2), ..default() }, BackgroundColor(c.color.with_alpha(0.9 * alpha))));
            // A plain callout has a light colour, which would hide its white picture.
            let paint = if c.color == INK { PANEL.mix(&INK, 0.25) } else { c.color };
            p.spawn((Node { width: px(58), height: px(58), flex_shrink: 0.0, align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() }, ui::plate(paint.with_alpha(alpha)))).with_child(ui::icon(icon_of(&c.title), 42.0, INK.with_alpha(alpha)));
            p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(1), ..default() }).with_children(|p| {
                p.spawn((ui::caps(c.title.clone(), 34.0, INK.with_alpha(alpha)), TextLayout::no_wrap()));
                if !c.sub.is_empty() {
                    p.spawn((ui::caps(c.sub.clone(), 13.0, INK.with_alpha(0.75 * alpha)), TextLayout::no_wrap()));
                }
            });
        });
    });
}

fn icon_of(title: &str) -> Icon {
    let has = |w: &str| title.contains(w);
    match () {
        _ if has("WIPED") => Icon::Skull,
        _ if has("ENEMY IN") => Icon::Danger,
        _ if has("TRENCH") => Icon::Flag,
        _ if has("VICTORY") || has("MATCH") || has("FINAL") => Icon::Trophy,
        _ if has("MINUTE") || has("OVERTIME") => Icon::Clock,
        _ => Icon::Attack,
    }
}
