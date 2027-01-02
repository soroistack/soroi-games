//! A phone that has joined leads the menus too, and drives alone. What it says becomes keys that go down for one frame,
//! so no page has to know about phones. While players race together, `party` listens to the phones instead.

use std::collections::HashMap;
use std::time::Duration;

use bevy::input::InputSystems;
use bevy::platform::time::Instant;
use bevy::prelude::*;
use tenths_sim::Input;

use crate::controls::Page;
use crate::game::{Drive, Moved, Screen, Seen};
use crate::home::Place;
use crate::library::Library;
use crate::party::Party;
use crate::pause::Pause;
use crate::phones::{Call, Phones};
use crate::settings::Settings;

/// What the buttons of the phone stand for, by the number that it says.
const KEYS: [KeyCode; 13] = [
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::Enter,
    KeyCode::Escape,
    KeyCode::KeyR,
    KeyCode::KeyV,
    KeyCode::KeyZ,
    KeyCode::KeyX,
    KeyCode::Tab,
    KeyCode::Space,
    KeyCode::KeyN,
];
const AGAIN: usize = 6;
const WATCH: usize = 7;
const WEATHER: usize = 8;
const SURPRISE: usize = 9;
const TAB: usize = 10;
const SPACE: usize = 11;
const NEXT: usize = 12;

/// A phone repeats itself 20 times a second while it drives. After this much silence the car rolls on without gas.
const SILENT: Duration = Duration::from_millis(500);

pub struct RemotePlugin;

impl Plugin for RemotePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Remote>()
            .add_systems(PreUpdate, take.after(InputSystems).before(Moved))
            .add_systems(Update, tell);
    }
}

#[derive(Resource, Default)]
pub struct Remote {
    wheel: Option<(Input, Instant)>,
    /// Keys that went down in this frame and come up in the next.
    down: Vec<KeyCode>,
    /// What each phone shows.
    told: HashMap<u32, String>,
}

impl Remote {
    /// What the hands hold, together with the phone.
    pub fn with(&self, input: Input) -> Input {
        let Some((held, _)) = self.wheel.as_ref().filter(|w| w.1.elapsed() < SILENT) else { return input };
        Input {
            steer: if held.steer == 0 { input.steer } else { held.steer },
            gas: input.gas || held.gas,
            brake: input.brake || held.brake,
            respawn: input.respawn || held.respawn,
        }
    }
}

fn together(screen: Screen) -> bool {
    matches!(screen, Screen::Lobby | Screen::Party)
}

fn take(
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut party: ResMut<Party>,
    mut remote: ResMut<Remote>,
) {
    let remote = &mut *remote;
    for key in remote.down.drain(..) {
        keys.release(key);
    }
    if together(*screen.get()) {
        remote.wheel = None;
        remote.told.clear();
        return;
    }
    if party.phones.is_none() {
        return;
    }
    let party = &mut *party;
    let calls = party.phones.as_mut().map_or(Vec::new(), Phones::calls);
    let mut press = |key: KeyCode| {
        keys.press(key);
        remote.down.push(key);
    };
    let mut clocks = Vec::new();
    for call in calls {
        match call {
            Call::Hello { line, token, name } => {
                party.waiting.retain(|w| w.1 != token);
                party.waiting.push((line, token, name));
            }
            Call::Wheel(line, input, clock) => {
                clocks.push((line, clock));
                // One wheel is enough: the first phone has it.
                if party.waiting.first().is_some_and(|w| w.0 == line) {
                    let gas = remote.wheel.as_ref().is_some_and(|w| w.0.gas);
                    // The gas also ends the show before the start.
                    if input.gas && !gas && drive.as_ref().is_some_and(|d| d.show > 0.0) {
                        press(KeyCode::Enter);
                    }
                    remote.wheel = Some((input, Instant::now()));
                }
            }
            Call::Here(line, clock) => clocks.push((line, clock)),
            Call::Press(no) => {
                if let Some(key) = KEYS.get(no as usize) {
                    press(*key);
                }
            }
            Call::Gone(line) => {
                party.waiting.retain(|w| w.0 != line);
                remote.told.remove(&line);
            }
            // The games ask for the car again.
            Call::Tap(..) | Call::Look(..) => {}
        }
    }
    if let Some(phones) = &party.phones {
        // The phone knows from the answer that it is still connected.
        for (line, clock) in clocks {
            phones.tell(line, format!("ok\t{clock}"));
        }
    }
}

/// The page with the arrows: its title, what the large button does, what the small one does, and what else there is.
type Pad = (&'static str, &'static str, &'static str, &'static [(&'static str, usize)]);

fn pad(screen: Screen, place: Place, page: &Page, waits: bool) -> Pad {
    match screen {
        _ if page.sky => ("Time and weather", "Done", "Done", &[("Surprise me", SURPRISE)]),
        _ if page.open => ("Settings", "Change", "Done", &[]),
        Screen::Menu if place == Place::Home => ("Tenths", "Go", "", &[("Drive again", AGAIN)]),
        Screen::Menu => ("Tracks", "Drive", "Home", &[("Time and weather", WEATHER), ("Watch", WATCH)]),
        Screen::Challenge => ("Challenge", "Drive", "Back", &[("Watch", WATCH)]),
        Screen::School => ("Driving school", "Drive", "Back", &[]),
        Screen::Garage => ("Garage", "Drive", "Back", &[("Surprise me", AGAIN)]),
        Screen::Replay => ("Replay", "", "Back", &[("Pause", SPACE), ("From the start", AGAIN), ("Another run", TAB)]),
        Screen::Race if waits => ("Paused", "Choose", "Go on", &[("Again", AGAIN)]),
        Screen::Race => ("Finished", "Again", "Leave", &[("Next track", NEXT), ("Time and weather", WEATHER), ("Watch", WATCH)]),
        _ => ("Tenths", "OK", "Back", &[]),
    }
}

/// Keeps every phone on the right page, and lets the one that drives feel the walls.
fn tell(
    screen: Res<State<Screen>>,
    place: Res<Place>,
    (pause, page): (Res<Pause>, Res<Page>),
    settings: Res<Settings>,
    library: Res<Library>,
    drive: Option<Res<Drive>>,
    seen: Query<&Seen>,
    party: Res<Party>,
    mut remote: ResMut<Remote>,
) {
    let Some(phones) = &party.phones else { return };
    if together(*screen.get()) || party.waiting.is_empty() {
        return;
    }
    let done = drive.as_ref().is_some_and(|d| d.outcome.is_some());
    let driving = *screen.get() == Screen::Race && !done && !pause.on && !page.open;
    let track = library.current().map_or("", |e| &e.track.name);
    for (i, (line, _, name)) in party.waiting.iter().enumerate() {
        let words = if driving && i == 0 {
            format!("alone\t{track}")
        } else if driving {
            format!("pad\t{} drives\t{name}\t\t", party.waiting[0].2)
        } else {
            let (title, go, back, more) = pad(*screen.get(), *place, &page, pause.on);
            let more: String = more.iter().map(|(words, no)| format!("\t{words}\t{no}")).collect();
            format!("pad\t{title}\t{name}\t{go}\t{back}{more}")
        };
        if remote.told.get(line) != Some(&words) {
            phones.tell(*line, words.clone());
            remote.told.insert(*line, words);
        }
        if driving && i == 0 && settings.shake && seen.iter().any(|s| s.hit > 2.0) {
            phones.tell(*line, "buzz\t35".into());
        }
    }
}
