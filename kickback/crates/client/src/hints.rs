//! Hints for new players in normal rounds. Each one comes at the moment it helps, stays for a few seconds, and never comes
//! back. What was shown is kept in a file by name.

use bevy::prelude::*;
use kickback_sim::{MAX_HEALTH, Soldier, World, weather};

use crate::{
    LocalPlayer, Sim,
    hud::{GOLD, HudRoot, INK, PANEL, text},
    menu::MenuOpen,
    modes::words,
    pad::Act,
    replay::Theater,
};

/// Its name in the file, its button, and what it says.
pub type Hint = (&'static str, Option<Act>, &'static str);

const LINE: Hint = ("line", Some(Act::Crouch), "Fire over the edge, then duck behind it.");
const GO: Hint = ("go", Some(Act::Move), "Your team attacks. Run with them from cover to cover.");
const DRY: Hint = ("dry", Some(Act::LastGun), "Out of ammo. Take the pistol, or fill up in your trench.");
const HURT: Hint = ("hurt", None, "You are badly hurt. Your trench patches you up.");
const MUD: Hint = ("mud", None, "The rain makes the ground soft. You run slower until it dries.");

/// A hint stays this long, counts as read after this long, and the next one waits at least this long.
const SHOWN: f32 = 7.5;
const READ: f32 = 3.0;
const GAP: f32 = 9.0;
/// The moment must last this long, so a hint never flashes past.
const HOLDS: f32 = 0.5;

pub struct HintsPlugin;

impl Plugin for HintsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Known::load()).init_resource::<Now>().add_systems(Update, (pick, show).chain());
    }
}

/// The names of the hints that were read.
#[derive(Resource)]
pub struct Known(Vec<String>);

const FILE: &str = "hints";

impl Known {
    fn load() -> Known {
        let text = crate::config_file(FILE).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        Known(text.lines().map(str::to_string).collect())
    }

    /// A hint that cannot be written down only comes again in the next game.
    pub fn learn(&mut self, name: &str) {
        self.0.push(name.to_string());
        let Some(file) = crate::config_file(FILE) else { return };
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, self.0.join("\n"));
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.iter().any(|n| n == name)
    }
}

/// The hint on the screen and its age.
#[derive(Resource, Default)]
pub struct Now(pub Option<(Hint, f32)>);

/// The hint that would help now, the most urgent first.
fn wanted(w: &World, s: &Soldier, known: &Known) -> Option<Hint> {
    let gun = s.held();
    let on_foot = s.mount.is_none();
    let ground = || weather::ground(&w.map, w.tick as f32 * kickback_sim::DT, s.pos.x);
    let moments: [(Hint, &dyn Fn() -> bool); 5] = [
        (HURT, &|| s.health < MAX_HEALTH * 0.35),
        (DRY, &|| on_foot && gun.ammo == 0 && gun.spare == 0),
        (GO, &|| on_foot && matches!(words::now(w, s.team), words::Now::Go(_))),
        (LINE, &|| on_foot),
        (MUD, &|| ground().wet > 0.7),
    ];
    moments.into_iter().find(|(hint, now)| !known.has(hint.0) && now()).map(|(hint, _)| hint)
}

#[allow(clippy::too_many_arguments)]
fn pick(
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    time: Res<Time>,
    (menu, theater, lessons): (Res<MenuOpen>, Res<Theater>, Res<crate::coach::Lessons>),
    mut known: ResMut<Known>,
    mut now: ResMut<Now>,
    mut wait: Local<f32>,
    mut held: Local<(&'static str, f32)>,
) {
    let (w, dt) = (&sim.0, time.delta_secs());
    let quiet = menu.0 || theater.now.is_some() || w.scripted() || w.freeze_left > 0.0 || w.round_over_in > 0.0;
    let Some(s) = w.soldier(me.0).filter(|s| s.alive && !quiet) else {
        if now.0.is_some() {
            now.0 = None;
        }
        return;
    };
    if let Some((hint, age)) = now.0 {
        let old = age + dt;
        if age < READ && old >= READ {
            known.learn(hint.0);
        }
        now.0 = (old < SHOWN).then_some((hint, old));
        *wait = GAP;
        return;
    }
    *wait -= dt;
    if *wait > 0.0 || lessons.busy() {
        return;
    }
    let Some(hint) = wanted(w, s, &known) else {
        *held = ("", 0.0);
        return;
    };
    *held = (hint.0, if held.0 == hint.0 { held.1 + dt } else { 0.0 });
    if held.1 > HOLDS {
        now.0 = Some((hint, 0.0));
    }
}

#[derive(Component)]
struct Card;

fn show(mut commands: Commands, now: Res<Now>, root: Single<Entity, With<HudRoot>>, cards: Query<Entity, With<Card>>, mut last: Local<Option<&'static str>>) {
    let name = now.0.map(|(hint, _)| hint.0);
    if *last == name {
        return;
    }
    *last = name;
    for e in &cards {
        commands.entity(e).despawn();
    }
    let Some(((_, act, line), _)) = now.0 else { return };
    commands
        .spawn((ChildOf(*root), Card, Node { position_type: PositionType::Absolute, bottom: px(232), width: percent(100), justify_content: JustifyContent::Center, ..default() }))
        .with_children(|p| {
            p.spawn((Node { max_width: px(820), align_items: AlignItems::Center, column_gap: px(8), padding: UiRect::axes(px(16), px(9)), border: UiRect::left(px(3)), ..default() }, BackgroundColor(PANEL), BorderColor::all(GOLD))).with_children(|p| {
                if let Some(act) = act {
                    p.spawn(crate::ui::key(act, 14.0, GOLD));
                }
                p.spawn(text(line, 17.0, INK));
            });
        });
}
