//! The pages of the farm: its own page over the main menu, the pause and the end of the night.

use bevy::{picking::hover::Hovered, prelude::*, text::LetterSpacing};
use kickback_sim::{
    PlayerId,
    horde::{Act, Farmer, Horde, PLAYERS, Phase, WAVES},
};

use super::{
    Screen, act, begin, clock, leave,
    save::{Best, Night},
    show,
};
use crate::{
    LocalPlayer, Sim,
    net_client::NetStatus,
    ui::{DIM, INK, RUST, caps, text},
};
use crate::ui::{FAINT, PANEL};

const NIGHT: Color = Color::srgb(0.018, 0.024, 0.032);
const COLUMN: f32 = 470.0;
/// Width of a number column in the table of the farmers.
const NUMBER: f32 = 76.0;

pub struct ScreensPlugin;

impl Plugin for ScreensPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Best::load())
            .init_resource::<Record>()
            .add_systems(Update, (watch, build.run_if(resource_changed::<Screen>.or_else(resource_changed::<Best>)), hover).chain())
            .add_observer(press);
    }
}

/// Whether the night that just ended is a new best, and the one it had to beat.
#[derive(Resource, Default)]
struct Record {
    new: bool,
    old: Option<Night>,
}

#[derive(Component)]
struct Page;

/// What a button does.
#[derive(Component, Clone, Copy)]
enum Press {
    Begin { online: bool },
    Resume,
    Again,
    Back,
}

#[derive(Component)]
struct Look {
    idle: Color,
    hot: Color,
}

fn press(click: On<PointerClick>, buttons: Query<&Press>, mut commands: Commands) {
    let Ok(&press) = buttons.get(click.entity) else { return };
    match press {
        Press::Begin { online } => commands.queue(move |ecs: &mut World| begin(ecs, online)),
        Press::Resume => commands.queue(|ecs: &mut World| show(ecs, Screen::None)),
        Press::Again => act(&mut commands, Act::Again),
        Press::Back => commands.queue(leave),
    }
}

fn hover(mut buttons: Query<(&Look, &Hovered, &mut BorderColor, &mut BackgroundColor), Changed<Hovered>>) {
    for (look, hovered, mut border, mut background) in &mut buttons {
        let on = hovered.get();
        border.left = if on { INK } else { Color::NONE };
        background.0 = if on { look.hot } else { look.idle };
    }
}

fn result(h: &Horde) -> Night {
    let won = h.phase == Phase::Won;
    Night { won, waves: if won { WAVES } else { h.wave - 1 }, score: h.score, seconds: h.seconds }
}

/// Keeps the best night, and takes the end page away once another night has begun.
fn watch(sim: Res<Sim>, screen: Res<Screen>, mut best: ResMut<Best>, mut record: ResMut<Record>, mut commands: Commands, mut humans: Local<usize>) {
    let Some(h) = sim.0.horde.as_deref() else {
        *humans = 0;
        return;
    };
    if matches!(h.phase, Phase::Build | Phase::Fight) {
        // The most there were, so nobody makes a night look braver by leaving before its end.
        *humans = (*humans).max(h.farmers.iter().filter(|f| sim.0.soldier(f.id).is_some_and(|s| !s.is_bot)).count());
        if *screen == Screen::End {
            commands.queue(|ecs: &mut World| show(ecs, Screen::None));
        }
        return;
    }
    let humans = std::mem::take(&mut *humans);
    if *screen == Screen::Lobby || humans == 0 {
        return;
    }
    let night = result(h);
    let old = best.0[humans.min(PLAYERS) - 1];
    let new = night.waves > 0 && old.is_none_or(|o| night.beats(&o));
    *record = Record { new, old };
    if new {
        best.0[humans.min(PLAYERS) - 1] = Some(night);
        best.save();
    }
}

fn button(p: &mut ChildSpawnerCommands, press: Press, label: &str, hint: &str, main: bool) {
    let (idle, hot) = if main { (RUST, RUST.lighter(0.06)) } else { (PANEL, INK.with_alpha(0.08)) };
    p.spawn((
        press,
        Look { idle, hot },
        Hovered::default(),
        Node { width: px(COLUMN), align_items: AlignItems::Center, column_gap: px(20), padding: UiRect::new(px(18), px(16), px(15), px(15)), border: UiRect::left(px(3)), ..default() },
        BorderColor::all(Color::NONE),
        BackgroundColor(idle),
    ))
    .with_children(|p| {
        p.spawn((Node { flex_grow: 1.0, ..default() }, text(label, 23.0, INK), LetterSpacing::Px(4.0)));
        p.spawn((caps(hint, 12.0, if main { INK } else { DIM }), TextLayout::no_wrap()));
    });
}

fn head(p: &mut ChildSpawnerCommands, title: &str, line: &str) {
    p.spawn((text(title, 72.0, INK), LetterSpacing::Px(3.0), TextLayout::no_wrap(), Node { margin: UiRect::left(px(-4)), ..default() }));
    p.spawn((text(line, 19.0, DIM), Node { margin: UiRect::bottom(px(26)), max_width: px(620), ..default() }));
}

fn section(p: &mut ChildSpawnerCommands, title: &str) {
    p.spawn((text(title, 17.0, INK), LetterSpacing::Px(2.0), Node { margin: UiRect::bottom(px(8)), ..default() }));
}

fn line() -> impl Bundle {
    (Node { width: px(COLUMN), padding: UiRect::axes(px(2), px(7)), border: UiRect::bottom(px(1)), align_items: AlignItems::Baseline, ..default() }, BorderColor::all(FAINT))
}

fn row(p: &mut ChildSpawnerCommands, name: &str, value: String, color: Color) {
    p.spawn(line()).with_children(|p| {
        p.spawn((Node { flex_grow: 1.0, ..default() }, caps(name, 13.0, DIM)));
        p.spawn((text(value, 19.0, color), TextLayout::no_wrap()));
    });
}

fn waves(night: &Night) -> String {
    if night.won { "UNTIL DAWN".into() } else { format!("{} OF {WAVES}", night.waves) }
}

/// The key of a control and what it does.
fn how(p: &mut ChildSpawnerCommands, key: &str, what: &str) {
    p.spawn(Node { width: px(COLUMN), align_items: AlignItems::Center, column_gap: px(14), padding: UiRect::vertical(px(4)), ..default() }).with_children(|p| {
        p.spawn((Node { width: px(76), justify_content: JustifyContent::Center, padding: UiRect::axes(px(7), px(3)), border: px(1.5).all(), flex_shrink: 0.0, ..default() }, BorderColor::all(DIM)))
            .with_child((text(key, 14.0, INK), TextLayout::no_wrap()));
        p.spawn(text(what, 17.0, INK));
    });
}

fn number(p: &mut ChildSpawnerCommands, value: String, size: f32, color: Color) {
    p.spawn(Node { width: px(NUMBER), justify_content: JustifyContent::FlexEnd, ..default() }).with_child((text(value, size, color), TextLayout::no_wrap()));
}

/// Name, kills and falls of each farmer, with the upgrades under the name.
fn table(p: &mut ChildSpawnerCommands, sim: &kickback_sim::World, farmers: &[Farmer], me: PlayerId) {
    p.spawn(line()).with_children(|p| {
        p.spawn((Node { flex_grow: 1.0, ..default() }, caps("FARMER", 12.0, DIM)));
        number(p, "KILLS".into(), 12.0, DIM);
        number(p, "DOWN".into(), 12.0, DIM);
    });
    let mut rows: Vec<_> = farmers.iter().filter_map(|f| Some((f, sim.soldier(f.id)?))).collect();
    rows.sort_by_key(|(_, s)| std::cmp::Reverse(s.kills));
    for (f, s) in rows {
        let color = if f.id == me { RUST } else { INK };
        p.spawn(line()).with_children(|p| {
            p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                p.spawn((text(s.name.to_uppercase(), 19.0, color), TextLayout::no_wrap()));
                if !f.perks.is_empty() {
                    let names: Vec<String> = super::hud::stacked(&f.perks).into_iter().map(|(name, n)| if n > 1 { format!("{name} x{n}") } else { name.into() }).collect();
                    p.spawn(text(names.join(", "), 12.0, DIM));
                }
            });
            number(p, s.kills.to_string(), 19.0, INK);
            number(p, s.deaths.to_string(), 19.0, if s.deaths == 0 { DIM } else { INK });
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn build(
    mut commands: Commands,
    screen: Res<Screen>,
    best: Res<Best>,
    record: Res<Record>,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    online: Option<Res<NetStatus>>,
    old: Query<Entity, With<Page>>,
    camera: Single<Entity, With<IsDefaultUiCamera>>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    if *screen == Screen::None {
        return;
    }
    // The page and the end keep the farm behind them in sight.
    let shade: [f32; 3] = if *screen == Screen::Pause { [0.82; 3] } else { [0.94, 0.8, 0.45] };
    let back = LinearGradient::to_right(shade.into_iter().zip([0, 58, 100]).map(|(a, at)| ColorStop::percent(NIGHT.with_alpha(a), at)).collect());
    let page = commands
        .spawn((
            Page,
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), padding: UiRect::horizontal(percent(7)), column_gap: percent(6), align_items: AlignItems::Center, ..default() },
            BackgroundGradient::from(back),
            GlobalZIndex(210),
            UiTargetCamera(*camera),
        ))
        .id();
    let column = |gap: f32| Node { flex_direction: FlexDirection::Column, row_gap: px(gap), ..default() };
    let horde = sim.0.horde.as_deref();
    commands.entity(page).with_children(|p| match *screen {
        Screen::None => {}
        Screen::Lobby => {
            p.spawn(column(6.0)).with_children(|p| {
                head(p, "HOLD THE FARM", "One radio, eight waves of the dead, and more to do than to shoot. Keep it on the air until the sun is up.");
                button(p, Press::Begin { online: false }, "PLAY WITH BOTS", "NO NETWORK NEEDED", true);
                button(p, Press::Begin { online: true }, "PLAY WITH OTHERS", "1 TO 8 PLAYERS", false);
                button(p, Press::Back, "BACK", "ESC", false);
            });
            p.spawn(column(0.0)).with_children(|p| {
                section(p, "HOW IT WORKS");
                how(p, "E", "Hold it to build, to repair or to help a mate up.");
                how(p, "E", "Press it to work at a place in the yard, or to take, bring and put down a load.");
                how(p, "Y", "Hold it to talk on the wheel: belts, fuel, a medic.");
                how(p, "1 2 3", "Pick an upgrade after each wave.");
                how(p, "ENTER", "Ready. The next wave comes at once.");
                p.spawn((text("Guns need belts, lamps and sentry guns need the generator, and the generator needs fuel. Hits in the body only slow the dead: take the head, the legs, or a bigger gun. Bots do what nobody else does. The farm is lost when the radio breaks or nobody is left standing.", 15.0, DIM), Node { max_width: px(COLUMN), margin: UiRect::new(px(0), px(0), px(10), px(24)), ..default() }));
                section(p, "BEST NIGHTS");
                if best.0.iter().all(Option::is_none) {
                    p.spawn(text("NOT PLAYED YET", 15.0, DIM));
                }
                for (k, n) in best.0.iter().enumerate().filter_map(|(k, n)| Some((k, n.as_ref()?))) {
                    let who = if k == 0 { "ALONE".to_string() } else { format!("{} PLAYERS", k + 1) };
                    p.spawn(line()).with_children(|p| {
                        p.spawn((Node { flex_grow: 1.0, ..default() }, caps(who, 13.0, DIM)));
                        p.spawn((text(waves(n), 17.0, if n.won { RUST } else { INK }), TextLayout::no_wrap()));
                        number(p, n.score.to_string(), 17.0, INK);
                        number(p, clock(n.seconds), 17.0, DIM);
                    });
                }
            });
        }
        Screen::Pause => {
            p.spawn(column(6.0)).with_children(|p| {
                let (title, line) = if online.is_some() { ("MENU", "The others play on while you are here.") } else { ("PAUSED", "The night waits for you.") };
                head(p, title, line);
                button(p, Press::Resume, "GO ON", "ESC", true);
                button(p, Press::Back, "LEAVE THE FARM", "THIS NIGHT IS LOST", false);
            });
        }
        Screen::End => {
            let Some(h) = horde else { return };
            let night = result(h);
            p.spawn(column(0.0)).with_children(|p| {
                if night.won {
                    head(p, "THE FARM STANDS", "The sun is up and the relief is on the road. The next night brings more of them.");
                } else if h.builds[0].level == 0 {
                    head(p, "THE RADIO IS DEAD", "Nobody hears the farm any more. Between two waves, repair the radio first.");
                } else {
                    head(p, "NOBODY IS LEFT", "Stay close together, so somebody can always help you up.");
                }
                if h.night > 1 {
                    row(p, "NIGHT", h.night.to_string(), INK);
                }
                row(p, "WAVES HELD", waves(&night), if night.won { RUST } else { INK });
                row(p, "THE DEAD STOPPED", h.kills.to_string(), INK);
                row(p, "SCORE", night.score.to_string(), INK);
                row(p, "TIME", clock(night.seconds), INK);
                if record.new {
                    row(p, "NEW BEST", record.old.map_or("THE FIRST ONE".into(), |o| format!("WAS {}  {}", waves(&o), o.score)), RUST);
                } else if let Some(o) = record.old {
                    row(p, "BEST", format!("{}  {}", waves(&o), o.score), DIM);
                }
                p.spawn(Node { height: px(22), ..default() });
                button(p, Press::Again, if night.won { "NEXT NIGHT" } else { "AGAIN" }, "ENTER", true);
                p.spawn(Node { height: px(6), ..default() });
                button(p, Press::Back, "BACK", "MAIN MENU", false);
            });
            p.spawn(column(0.0)).with_children(|p| table(p, &sim.0, &h.farmers, me.0));
        }
    });
}
