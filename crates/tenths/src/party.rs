//! Racing together on one screen. Every phone that joins gets a car and a view. All start at the same moment, drive
//! through each other, and the order at the finish gives points.

use bevy::prelude::*;
use tenths_sim::bot::{Bot, Style};
use tenths_sim::car::DT;
use tenths_sim::{Event, Input};

use crate::game::{Drive, Happened, Moved, Screen, Seat, Seen, player_input};
use crate::library::{Library, clock};
use crate::phones::{Call, Phones};
use crate::shot::Shot;
use crate::world::{Now, SEATS};

/// The colour of each player on the screen and on the phone.
pub const PLAYERS: [Color; SEATS] = [
    Color::srgb(0.91, 0.33, 0.25),
    Color::srgb(0.24, 0.55, 0.98),
    Color::srgb(0.98, 0.72, 0.16),
    Color::srgb(0.72, 0.42, 0.95),
];
const POINTS: [u32; SEATS] = [10, 6, 4, 2];
/// Seconds the others have left once the first one is through.
const LAST_CALL: f32 = 30.0;
/// Seconds a phone may be away before somebody else gets its place.
const AWAY: f32 = 10.0;

enum Hand {
    Phone { token: String, line: Option<u32> },
    /// The keys or a gamepad at this computer.
    Keys,
    /// Drives in pictures.
    Auto(Option<Box<Bot>>),
}

pub struct Player {
    pub name: String,
    hand: Hand,
    input: Input,
    pub points: u32,
    away: f32,
    /// What its phone shows.
    told: String,
}

impl Player {
    fn new(name: String, hand: Hand) -> Player {
        Player { name, hand, input: Input::default(), points: 0, away: 0.0, told: String::new() }
    }

    fn here(&self) -> bool {
        !matches!(self.hand, Hand::Phone { line: None, .. })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
    /// Seconds to the start.
    Countdown(f32),
    /// Seconds until it ends, once somebody is through.
    Racing(Option<f32>),
    Results,
}

/// One line of the results.
pub struct Row {
    pub player: usize,
    pub time: Option<u32>,
    pub points: u32,
}

#[derive(Resource)]
pub struct Party {
    phones: Option<Phones>,
    pub players: [Option<Player>; SEATS],
    /// Who sits in each view in this round.
    pub racers: Vec<usize>,
    pub round: u32,
    pub phase: Phase,
    /// The views in the order the cars are on the track.
    pub order: Vec<usize>,
    pub results: Vec<Row>,
}

impl Default for Party {
    fn default() -> Party {
        Party {
            phones: None,
            players: default(),
            racers: Vec::new(),
            round: 0,
            phase: Phase::Results,
            order: Vec::new(),
            results: Vec::new(),
        }
    }
}

impl Party {
    /// The number to call out before the start.
    pub fn counting(&self) -> Option<u32> {
        match self.phase {
            Phase::Countdown(left) if left <= 3.0 => Some(left.ceil() as u32),
            _ => None,
        }
    }

    /// What the phones open. Pictures show one that nobody has.
    pub fn address(&self) -> &str {
        self.phones.as_ref().map_or("http://192.168.1.50:2420", |p| &p.address)
    }

    pub fn has_keys(&self) -> bool {
        self.players.iter().flatten().any(|p| matches!(p.hand, Hand::Keys))
    }

    /// The first phone may start races, so nobody has to get up.
    fn captain(&self) -> Option<usize> {
        self.players
            .iter()
            .position(|p| p.as_ref().is_some_and(|p| matches!(p.hand, Hand::Phone { line: Some(_), .. })))
    }

    fn on_line(&mut self, line: u32) -> Option<(usize, &mut Player)> {
        self.players.iter_mut().enumerate().find_map(|(i, p)| {
            let p = p.as_mut()?;
            matches!(p.hand, Hand::Phone { line: Some(l), .. } if l == line).then_some((i, p))
        })
    }

    fn join(&mut self, line: u32, token: String, name: String) {
        let known = self
            .players
            .iter_mut()
            .flatten()
            .find(|p| matches!(&p.hand, Hand::Phone { token: t, .. } if *t == token));
        if let Some(player) = known {
            player.hand = Hand::Phone { token, line: Some(line) };
            player.name = name;
            player.away = 0.0;
            player.told.clear();
        } else if let Some(free) = self.players.iter_mut().find(|p| p.is_none()) {
            *free = Some(Player::new(name, Hand::Phone { token, line: Some(line) }));
        } else if let Some(phones) = &self.phones {
            phones.tell(line, show("wait", "#a9b8bf", "Full", "Four is the most on one screen. Load this page again when somebody leaves.", "", ""));
        }
    }

    fn start(&mut self) -> bool {
        self.racers = (0..SEATS)
            .filter(|&i| self.players[i].as_ref().is_some_and(Player::here))
            .collect();
        if self.racers.is_empty() {
            return false;
        }
        self.round += 1;
        self.order = (0..self.racers.len()).collect();
        self.phase = Phase::Countdown(3.6);
        for player in self.players.iter_mut().flatten() {
            player.input = Input::default();
            if let Hand::Auto(bot) = &mut player.hand {
                *bot = None;
            }
        }
        true
    }

    fn buzz(&self, player: usize, ms: u32) {
        if let (Some(phones), Some(Player { hand: Hand::Phone { line: Some(line), .. }, .. })) = (&self.phones, &self.players[player]) {
            phones.tell(*line, format!("buzz\t{ms}"));
        }
    }
}

pub struct PartyPlugin;

impl Plugin for PartyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Party>()
            .add_systems(OnEnter(Screen::Lobby), open)
            .add_systems(OnEnter(Screen::Menu), |mut party: ResMut<Party>| *party = Party::default())
            .add_systems(
                PreUpdate,
                (
                    listen.before(Moved).after(bevy::input::InputSystems).run_if(in_state(Screen::Lobby).or_else(in_state(Screen::Party))),
                    race.after(Moved).run_if(in_state(Screen::Party)),
                ),
            )
            .add_systems(Update, tell.run_if(in_state(Screen::Lobby).or_else(in_state(Screen::Party))));
    }
}

fn open(mut party: ResMut<Party>, shot: Option<Res<Shot>>) {
    if let Some(shot) = shot {
        for (i, name) in ["Mari", "Kaur", "Liis", "Oskar"].into_iter().enumerate().take(shot.party) {
            party.players[i] = Some(Player::new(name.into(), Hand::Auto(None)));
        }
    } else if party.phones.is_none() {
        match Phones::open() {
            Ok(phones) => party.phones = Some(phones),
            Err(e) => warn!("phones cannot join: {e}"),
        }
    }
}

/// Takes what the phones and the keys say.
fn listen(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
    mut library: ResMut<Library>,
    mut party: ResMut<Party>,
    shot: Option<Res<Shot>>,
) {
    let party = &mut *party;
    let captain = party.captain();
    let mut taps = [false; 2];
    for call in party.phones.as_mut().map_or(Vec::new(), Phones::calls) {
        match call {
            Call::Hello { line, token, name } => party.join(line, token, name),
            Call::Wheel(line, input) => {
                if let Some((_, player)) = party.on_line(line) {
                    player.input = input;
                }
            }
            Call::Tap(line, button) => {
                if party.on_line(line).map(|(i, _)| i) == captain && captain.is_some() {
                    taps[(button != 0) as usize] = true;
                }
            }
            Call::Gone(line) => {
                if let Some((_, player)) = party.on_line(line)
                    && let Hand::Phone { line, .. } = &mut player.hand
                {
                    *line = None;
                    player.input = Input::default();
                }
            }
        }
    }
    let between = *screen.get() == Screen::Lobby || party.phase == Phase::Results;
    for place in &mut party.players {
        let Some(player) = place else { continue };
        if !player.here() {
            player.away += time.delta_secs();
            if between && player.away > AWAY {
                *place = None;
                continue;
            }
        }
        if let Hand::Keys = player.hand {
            player.input = player_input(&keys, &pads);
        }
    }

    let pad = |button| pads.iter().any(|p| p.just_pressed(button));
    let count = library.entries.len();
    let enter = keys.just_pressed(KeyCode::Enter) || pad(GamepadButton::South);
    if *screen.get() == Screen::Lobby {
        let mut want = library.selected;
        if keys.just_pressed(KeyCode::ArrowDown) || pad(GamepadButton::DPadDown) || taps[1] {
            want = (want + 1) % count;
        }
        if keys.just_pressed(KeyCode::ArrowUp) || pad(GamepadButton::DPadUp) {
            want = (want + count - 1) % count;
        }
        if want != library.selected {
            library.selected = want;
        }
        if keys.just_pressed(KeyCode::KeyK) {
            if party.has_keys() {
                for place in &mut party.players {
                    place.take_if(|p| matches!(p.hand, Hand::Keys));
                }
            } else if let Some(free) = party.players.iter_mut().find(|p| p.is_none()) {
                *free = Some(Player::new("Keys".into(), Hand::Keys));
            }
        }
        if keys.just_pressed(KeyCode::Escape) {
            next.set(Screen::Menu);
        } else if (enter || taps[0] || shot.is_some_and(|s| !s.menu)) && library.current().is_some() && party.start() {
            next.set(Screen::Party);
        }
        return;
    }
    if party.phase == Phase::Results {
        let again = keys.just_pressed(KeyCode::KeyR) || taps[1];
        if (enter || taps[0] || again) && party.start() && !again {
            library.selected = (library.selected + 1) % count;
        }
    }
    let empty = party.racers.iter().all(|&r| party.players[r].as_ref().is_none_or(|p| p.away > AWAY));
    if keys.just_pressed(KeyCode::Escape) || empty {
        party.phase = Phase::Results;
        next.set(Screen::Lobby);
    }
}

fn race(
    time: Res<Time>,
    library: Res<Library>,
    now: Option<Res<Now>>,
    drive: Option<ResMut<Drive>>,
    mut party: ResMut<Party>,
    mut seats: Query<(&mut Seat, &mut Seen)>,
    mut happened: MessageWriter<Happened>,
) {
    let Some(mut drive) = drive else { return };
    let Some(entry) = library.current() else { return };
    // The next track may still be on its way.
    if drive.index != library.selected
        || seats.iter().len() != party.racers.len()
        || now.is_some_and(|n| n.track != entry.track.id)
    {
        return;
    }
    let party = &mut *party;
    let dt = time.delta_secs_f64().min(0.1);
    if let Phase::Countdown(left) = &mut party.phase {
        *left -= dt as f32;
        let go = *left <= 0.0;
        for (mut seat, mut seen) in &mut seats {
            let input = party.players[party.racers[seat.no]].as_ref().map_or(Input::default(), |p| p.input);
            seat.show(&mut seen, input, 0.0);
            if go {
                // The clock starts for all at once, not with the gas.
                seat.race.started = true;
                happened.write(Happened(seat.no, Event::Start));
                party.buzz(party.racers[seat.no], 80);
            }
        }
        if go {
            party.phase = Phase::Racing(None);
            drive.left_over = 0.0;
        }
        return;
    }

    drive.left_over += dt;
    let steps = (drive.left_over / DT) as usize;
    drive.left_over -= steps as f64 * DT;
    for (mut seat, mut seen) in &mut seats {
        seen.hit = 0.0;
        let who = party.racers[seat.no];
        let mut input = Input::default();
        for _ in 0..steps {
            if let Some(player) = &mut party.players[who] {
                if let Hand::Auto(bot) = &mut player.hand {
                    let style = Style { nerve: 37.0 - who as f64 * 2.5, cut: 0.6 - who as f64 * 0.15, slide: 1.3 };
                    player.input = bot.get_or_insert_with(|| Box::new(Bot::new(&entry.track, style))).drive(&seat.race);
                }
                input = player.input;
            }
            seat.step(&mut seen, input, &entry.track, &mut happened);
            if seat.race.events.iter().any(|e| matches!(e, Event::Finish(_))) {
                party.buzz(who, 250);
                if party.phase == Phase::Racing(None) {
                    party.phase = Phase::Racing(Some(LAST_CALL));
                }
            }
        }
        if seen.hit > 2.0 {
            party.buzz(who, 35);
        }
        seat.show(&mut seen, input, drive.left_over);
    }

    let Phase::Racing(left) = &mut party.phase else { return };
    let mut standing: Vec<_> = seats
        .iter()
        .map(|(seat, _)| {
            let at = seat.race.car.pos;
            let nodes = entry.track.nodes.iter().enumerate();
            let near = nodes.min_by(|a, b| a.1.pos.distance_squared(at).total_cmp(&b.1.pos.distance_squared(at)));
            let way = (seat.race.splits.len(), near.map_or(0, |n| n.0));
            (seat.race.finished.unwrap_or(u32::MAX), std::cmp::Reverse(way), seat.no)
        })
        .collect();
    standing.sort();
    party.order = standing.iter().map(|s| s.2).collect();
    let Some(left) = left else { return };
    if standing.iter().all(|s| s.0 < u32::MAX) {
        // Time to see the last one cross the line.
        *left = left.min(2.5);
    }
    *left -= dt as f32;
    if *left > 0.0 {
        return;
    }
    party.phase = Phase::Results;
    party.results.clear();
    for (place, (time, _, no)) in standing.into_iter().enumerate() {
        let player = party.racers[no];
        let time = (time < u32::MAX).then_some(time);
        let points = if time.is_some() { POINTS[place] } else { 0 };
        if let Some(p) = &mut party.players[player] {
            p.points += points;
        }
        party.results.push(Row { player, time, points });
    }
}

pub fn place(n: usize) -> &'static str {
    ["1st", "2nd", "3rd", "4th"][n]
}

/// Keeps every phone on the right page.
fn tell(screen: Res<State<Screen>>, library: Res<Library>, seats: Query<&Seat>, mut party: ResMut<Party>) {
    let party = &mut *party;
    let captain = party.captain();
    let track = library.current().map_or("", |e| &e.track.name);
    let leader = captain.and_then(|c| party.players[c].as_ref()).map_or(String::new(), |p| p.name.clone());
    for i in 0..SEATS {
        let Some(Player { name, hand: Hand::Phone { line: Some(line), .. }, told, points, .. }) = &party.players[i] else {
            continue;
        };
        let color = PLAYERS[i].to_srgba().to_hex();
        let first = captain == Some(i);
        let view = party.racers.iter().position(|&r| r == i);
        let words = if *screen.get() == Screen::Lobby {
            if first {
                show("wait", &color, &format!("Hi {name}"), &format!("Next up: {track}"), "Start the race", "Another track")
            } else {
                show("wait", &color, &format!("Hi {name}"), &format!("{leader} starts the race"), "", "")
            }
        } else if party.phase == Phase::Results {
            let row = party.results.iter().position(|r| r.player == i);
            let (big, small) = match row.map(|n| (n, party.results[n].time)) {
                Some((n, Some(time))) => (place(n), format!("{}, {points} points in all", clock(time))),
                Some((_, None)) => ("Not finished", format!("{points} points in all")),
                None => ("Ready", "You drive in the next race".into()),
            };
            let (main, other) = if first { ("Next track", "Same track again") } else { ("", "") };
            show("wait", &color, big, &small, main, other)
        } else if let Some(view) = view {
            let done = seats.iter().find(|s| s.no == view).and_then(|s| s.race.finished);
            let at = party.order.iter().position(|&n| n == view).unwrap_or(view);
            match (party.phase, done) {
                (Phase::Countdown(_), _) => show("drive", &color, "Get ready", "", "", ""),
                (_, Some(time)) => show("wait", &color, place(at), &clock(time), "", ""),
                _ => show("drive", &color, place(at), "", "", ""),
            }
        } else {
            show("wait", &color, "Ready", "You drive in the next race", "", "")
        };
        if *told != words {
            if let Some(phones) = &party.phones {
                phones.tell(*line, words.clone());
            }
            if let Some(player) = &mut party.players[i] {
                player.told = words;
            }
        }
    }
}

fn show(page: &str, color: &str, big: &str, small: &str, main: &str, other: &str) -> String {
    ["show", page, color, big, small, main, other].join("\t")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::game::GamePlugin;
    use crate::phones::tests::FakePhone;

    fn wait(app: &mut App, what: &str, done: impl Fn(&World) -> bool) {
        for _ in 0..3000 {
            app.update();
            if done(app.world()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("no {what}");
    }

    #[test]
    fn two_phones_join_and_race_to_the_finish() {
        let folder = std::env::temp_dir().join(format!("tenths-party-{}", std::process::id()));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, GamePlugin, PartyPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::garage::Garage>()
            .insert_resource(Library::in_folder(&folder, 1))
            .insert_state(Screen::Lobby);
        let players = |world: &World| world.resource::<Party>().players.iter().flatten().filter(|p| p.here()).count();
        wait(&mut app, "track", |w| w.contains_resource::<Drive>());
        let join = |app: &App, token: &str, name: &str| {
            let party = app.world().resource::<Party>();
            FakePhone::join(party.phones.as_ref().unwrap(), token, name)
        };
        let mut phones = vec![join(&app, "aaaaaaaaaaaaaaaaaaaaaaaa", "Mari")];
        wait(&mut app, "first phone", |w| players(w) == 1);
        phones.push(join(&app, "bbbbbbbbbbbbbbbbbbbbbbbb", "Kaur"));
        wait(&mut app, "second phone", |w| players(w) == 2);

        phones[0].say("tap\t0");
        wait(&mut app, "start", |w| w.resource::<Party>().phase == Phase::Racing(None));
        let track = app.world().resource::<Library>().current().unwrap().track.clone();
        let mut bots = [38.0, 26.0].map(|nerve| Bot::new(&track, Style { nerve, cut: 0.0, slide: 0.0 }));
        let mut dropped = false;
        for _ in 0..60 * 90 {
            let races: Vec<_> = {
                let world = app.world_mut();
                let mut seats: Vec<_> = world.query::<&Seat>().iter(world).map(|s| (s.no, s.race.clone())).collect();
                seats.sort_by_key(|s| s.0);
                seats.into_iter().map(|s| s.1).collect()
            };
            if app.world().resource::<Party>().phase == Phase::Results {
                break;
            }
            for (i, race) in races.iter().enumerate() {
                phones[i].wheel(bots[i].drive(race));
            }
            if !dropped && races[1].splits.len() == 1 {
                // The second phone loses the Wi-Fi in the middle and comes back to its own car.
                dropped = true;
                phones.pop();
                wait(&mut app, "lost phone", |w| players(w) == 1);
                phones.push(join(&app, "bbbbbbbbbbbbbbbbbbbbbbbb", "Kaur"));
                wait(&mut app, "phone back", |w| players(w) == 2);
            }
            std::thread::sleep(Duration::from_micros(300));
            app.update();
        }
        let party = app.world().resource::<Party>();
        let rows: Vec<_> = party.results.iter().map(|r| (r.player, r.points)).collect();
        assert_eq!(rows, [(0, 10), (1, 6)]);
        assert!(party.results[0].time.unwrap() < party.results[1].time.unwrap());
        assert!(!folder.exists(), "racing together leaves your best runs alone");
    }
}