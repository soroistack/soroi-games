//! Racing together on one screen. Every phone that joins gets a car and a view. All start at the same moment, and the
//! order at the end gives points. What counts in the quick games is in `modes`.

use std::time::Duration;

use bevy::platform::time::Instant;
use bevy::prelude::*;
use tenths_sim::bot::{Bot, Style};
use tenths_sim::car::DT;
use tenths_sim::make::Make;
use tenths_sim::track::Track;
use tenths_sim::{Event, Input};

use crate::controls::{Page, reading};
use crate::game::{Drive, Happened, Moved, Screen, Seat, Seen, lap_of, player_input};
use crate::garage::{CARS, Garage, USUAL};
use crate::library::{Library, clock, way_in};
use crate::livery::{Livery, NEW};
use crate::modes::{Mode, Moment, ROUNDS, Round};
use crate::phones::{CAN_JOIN, Call, Phones};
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
/// Seconds a phone may be away before somebody else can get its place.
const AWAY: f32 = 10.0;
/// A phone repeats itself 20 times a second while it drives. After this much silence the car rolls on without gas.
const SILENT: Duration = Duration::from_millis(500);

enum Hand {
    Phone { token: String, line: Option<u32> },
    Keys,
    /// A gamepad, and whether it is connected.
    Pad(Entity, bool),
    /// Drives in pictures.
    Auto(Option<Box<Bot>>),
}

pub struct Player {
    pub name: String,
    hand: Hand,
    input: Input,
    pub points: u32,
    away: f32,
    heard: Instant,
    /// The car a phone asked for. It gets it at the next start.
    asked: Option<(usize, Livery)>,
    look: Option<(usize, Livery)>,
    /// What its phone can choose from.
    shelf: String,
    /// What its phone shows: the page, the game and what the player is in it.
    told: String,
    told_game: String,
    told_role: String,
}

impl Player {
    fn new(name: String, hand: Hand) -> Player {
        Player { name, hand, input: Input::default(), points: 0, away: 0.0, heard: Instant::now(), asked: None, look: None, shelf: String::new(), told: String::new(), told_game: String::new(), told_role: String::new() }
    }

    pub fn here(&self) -> bool {
        !matches!(self.hand, Hand::Phone { line: None, .. } | Hand::Pad(_, false))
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
    /// What the quick games write in place of the time.
    pub note: String,
}

#[derive(Resource)]
pub struct Party {
    pub phones: Option<Phones>,
    pub players: [Option<Player>; SEATS],
    /// Phones without a place in the game: connection, token and name. Outside of the games all of them are here.
    pub waiting: Vec<(u32, String, String)>,
    /// Clicks on the page, in the order of the buttons on a phone: on, again, to the players, back.
    pub clicks: [bool; 4],
    /// The game, and whether every round draws another one.
    pub mode: Mode,
    pub mix: bool,
    /// Who is behind gets a push.
    pub close: bool,
    /// Rounds this evening, with the one whose results show.
    pub played: u32,
    /// These results are the last of the evening.
    pub finale: bool,
    /// Everybody in this round.
    pub crew: Vec<usize>,
    /// Who sits in each view in this round. One car for all has one view.
    pub racers: Vec<usize>,
    pub round: u32,
    pub phase: Phase,
    /// The views in the order the cars are on the track.
    pub order: Vec<usize>,
    /// How far along a circuit each view is, from lap to lap.
    ways: Vec<f32>,
    pub results: Vec<Row>,
}

impl Default for Party {
    fn default() -> Party {
        Party {
            phones: None,
            players: default(),
            waiting: Vec::new(),
            clicks: [false; 4],
            mode: Mode::Last,
            mix: false,
            close: true,
            played: 0,
            finale: false,
            crew: Vec::new(),
            racers: Vec::new(),
            round: 0,
            phase: Phase::Results,
            order: Vec::new(),
            ways: Vec::new(),
            results: Vec::new(),
        }
    }
}

impl Party {
    /// The car of a player and how it looks. The first one gets the car picked in the menu, the others the next ones.
    pub fn look(&self, player: usize, garage: &Garage) -> (usize, Livery) {
        // All drive the same as the first one, unless somebody picks another car.
        let car = if Make::of(garage.car) == Make::Usual { (garage.car + player) % USUAL } else { garage.car };
        let own = self.players[player].as_ref();
        if own.is_some_and(|p| matches!(p.hand, Hand::Keys)) {
            return (garage.car, garage.look(garage.car));
        }
        own.and_then(|p| p.look).unwrap_or((car, garage.look(car)))
    }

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

    pub fn has_pads(&self) -> bool {
        self.players.iter().flatten().any(|p| matches!(p.hand, Hand::Pad(..)))
    }

    pub fn with_pad(&self, pad: Entity) -> Option<usize> {
        self.players.iter().position(|p| matches!(p, Some(Player { hand: Hand::Pad(e, _), .. }) if *e == pad))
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
            .iter()
            .position(|p| matches!(p, Some(Player { hand: Hand::Phone { token: t, .. }, .. }) if *t == token));
        let Some(i) = known.or_else(|| self.free_place()) else {
            if let Some(phones) = &self.phones {
                let small = "Four is the most on one screen. You get the next free place.";
                phones.tell(line, show("wait", "#a9b8bf", "Full", small, "", ""));
            }
            self.waiting.push((line, token, name));
            return;
        };
        let name = self.own_name(name, i);
        let hand = Hand::Phone { token, line: Some(line) };
        if let Some(player) = self.players[i].as_mut().filter(|_| known.is_some()) {
            if let (Some(phones), Hand::Phone { line: Some(old), .. }) = (&self.phones, &player.hand) {
                phones.tell(*old, "moved".into());
            }
            player.hand = hand;
            player.name = name;
            player.away = 0.0;
            player.heard = Instant::now();
            player.told.clear();
            player.told_game.clear();
            player.told_role.clear();
            player.shelf.clear();
        } else {
            self.players[i] = Some(Player::new(name, hand));
            self.results.retain(|r| r.player != i);
        }
    }

    /// The games are over, but the phones stay connected and lead the menu.
    fn rest(&mut self) {
        let mut waiting = std::mem::take(&mut self.waiting);
        for player in self.players.iter_mut().filter_map(Option::take) {
            if let Hand::Phone { token, line: Some(line) } = player.hand {
                waiting.push((line, token, player.name));
            }
        }
        *self = Party { phones: self.phones.take(), waiting, ..default() };
    }

    /// Lets phones connect.
    pub fn open_line(&mut self) {
        if !CAN_JOIN {
            return;
        }
        match Phones::open() {
            Ok(phones) => self.phones = Some(phones),
            Err(e) => warn!("phones cannot join: {e}"),
        }
    }

    /// An empty place, or else the one of the phone that is away the longest. Nobody loses a car in the middle of a race.
    fn free_place(&self) -> Option<usize> {
        let away = |i: &usize| self.players[*i].as_ref().map_or(f32::MAX, |p| p.away);
        (0..SEATS)
            .filter(|i| away(i) > AWAY && (self.phase == Phase::Results || !self.crew.contains(i)))
            .max_by(|a, b| away(a).total_cmp(&away(b)).then(b.cmp(a)))
    }

    /// Two players with the same name could not tell their cars apart.
    fn own_name(&self, name: String, place: usize) -> String {
        let taken = |name: &str| {
            let others = self.players.iter().enumerate().filter(|(i, _)| *i != place);
            others.filter_map(|(_, p)| p.as_ref()).any(|p| p.name.to_lowercase() == name.to_lowercase())
        };
        if !taken(&name) {
            return name;
        }
        let short: String = name.chars().take(8).collect();
        (2..).map(|n| format!("{} {n}", short.trim_end())).find(|n| !taken(n)).unwrap()
    }

    /// The next game, or the next but one, in the row of tiles. The last tile is the mix.
    /// The keyboard joins or leaves.
    pub fn turn_keys(&mut self) {
        if self.has_keys() {
            for place in &mut self.players {
                place.take_if(|p| matches!(p.hand, Hand::Keys));
            }
        } else if let Some(free) = self.players.iter_mut().find(|p| p.is_none()) {
            *free = Some(Player::new("Keys".into(), Hand::Keys));
        }
    }

    fn turn_games(&mut self, by: isize) {
        let count = Mode::ALL.len() as isize + 1;
        let at = if self.mix { count - 1 } else { Mode::ALL.iter().position(|m| *m == self.mode).unwrap_or(0) as isize };
        let to = (at + by).rem_euclid(count);
        self.mix = to == count - 1;
        if !self.mix {
            self.mode = Mode::ALL[to as usize];
        }
    }

    /// Everybody whose phone or pad is there.
    pub fn there(&self) -> Vec<usize> {
        (0..SEATS).filter(|&i| self.players[i].as_ref().is_some_and(Player::here)).collect()
    }

    fn start(&mut self, round: &mut Round) -> bool {
        let there = self.there();
        let dice = fastrand::u32(..);
        if self.mix {
            let fit: Vec<Mode> = Mode::ALL.into_iter().filter(|m| *m != self.mode && *m != Mode::Race && m.needs() <= there.len()).collect();
            self.mode = fit.get(dice as usize / 1000 % fit.len().max(1)).copied().unwrap_or_default();
        }
        if there.len() < self.mode.needs() {
            return false;
        }
        if self.played == ROUNDS {
            self.played = 0;
            self.players.iter_mut().flatten().for_each(|p| p.points = 0);
        }
        self.finale = false;
        self.crew = there;
        // Another player begins every time.
        let first = self.round as usize % self.crew.len();
        if self.mode == Mode::Relay {
            self.crew.rotate_left(first);
        }
        let points = |i: &usize| self.players[*i].as_ref().map_or(0, |p| p.points);
        let least = self.crew.iter().map(points).min().unwrap_or(0);
        let burdens = self.crew.iter().map(|i| ((points(i) - least) as f32 * 0.012).min(0.3)).collect();
        *round = Round::new(self.mode, self.crew.clone(), burdens, dice);
        self.racers = self.crew[..round.cars.len()].to_vec();
        self.round += 1;
        self.order = (0..self.racers.len()).collect();
        // Time to read the rule.
        self.phase = Phase::Countdown(if self.mode == Mode::Race { 3.6 } else { 5.2 });
        for player in self.players.iter_mut().flatten() {
            player.input = Input::default();
            player.look = player.asked.or(player.look);
            if let Hand::Auto(bot) = &mut player.hand {
                *bot = None;
            }
        }
        true
    }

    fn finish(&mut self) {
        self.phase = Phase::Results;
        self.results.clear();
        self.played += 1;
        self.finale = self.played == ROUNDS;
    }

    /// The word for the phone of this player: what it is in the game right now.
    fn role(&self, player: usize, round: &Round) -> (&'static str, String) {
        let Phase::Racing(_) = self.phase else { return ("none", String::new()) };
        if round.over {
            return ("none", String::new());
        }
        if round.mode == Mode::Relay {
            let at = round.crew[round.driver];
            let name = self.players[at].as_ref().map_or("", |p| &p.name);
            return if at == player { ("turn", "Your turn".into()) } else { ("wait", format!("{name} drives")) };
        }
        let Some(seat) = self.racers.iter().position(|&r| r == player) else { return ("none", String::new()) };
        let holds = round.holder == Some(seat);
        match round.mode {
            _ if round.is_out(seat) => ("out", "You are out".into()),
            Mode::Tag if holds => ("it", "You are it".into()),
            Mode::Bomb if holds => ("bomb", "You have the bomb".into()),
            Mode::Tag | Mode::Bomb if round.holder.is_some() => ("safe", "Get away".into()),
            Mode::Last if round.last() == Some(seat) => ("danger", "Last place".into()),
            _ => ("none", String::new()),
        }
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
            .init_resource::<Round>()
            .add_message::<Moment>()
            .add_systems(OnEnter(Screen::Lobby), open)
            .add_systems(OnEnter(Screen::Menu), |mut party: ResMut<Party>| party.rest())
            .add_systems(
                PreUpdate,
                (
                    listen.before(Moved).after(bevy::input::InputSystems).run_if(in_state(Screen::Lobby).or_else(in_state(Screen::Party))),
                    race.after(Moved).run_if(in_state(Screen::Party)),
                ),
            )
            .add_systems(Update, (hide.run_if(in_state(Screen::Party)), feel.run_if(in_state(Screen::Party))))
            .add_systems(Update, tell.run_if(in_state(Screen::Lobby).or_else(in_state(Screen::Party))));
    }
}

fn open(mut party: ResMut<Party>, shot: Option<Res<Shot>>) {
    if let Some(shot) = shot.filter(|s| s.live.is_none()) {
        for (i, name) in ["Alex", "Sam", "Emma", "Jack"].into_iter().enumerate().take(shot.party) {
            party.players[i] = Some(Player::new(name.into(), Hand::Auto(None)));
            party.players[i].as_mut().unwrap().points = if shot.played > 0 { [22, 26, 12, 16][i] } else { 0 };
        }
        party.mode = shot.mode;
        party.mix = shot.mix;
        party.played = shot.played;
    } else if party.phones.is_none() {
        party.open_line();
    }
}

/// Takes what the phones and the keys say.
fn listen(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<(Entity, &Gamepad)>,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
    mut library: ResMut<Library>,
    mut party: ResMut<Party>,
    (garage, page): (Res<Garage>, Option<Res<Page>>),
    mut round: ResMut<Round>,
    shot: Option<Res<Shot>>,
) {
    let party = &mut *party;
    let captain = party.captain();
    let mut taps = std::mem::take(&mut party.clicks);
    let mut clocks = Vec::new();
    for call in party.phones.as_mut().map_or(Vec::new(), Phones::calls) {
        match call {
            Call::Hello { line, token, name } => party.join(line, token, name),
            Call::Wheel(line, input, clock) => {
                if let Some((_, player)) = party.on_line(line) {
                    player.input = input;
                    player.heard = Instant::now();
                }
                clocks.push((line, clock));
            }
            Call::Here(line, clock) => clocks.push((line, clock)),
            Call::Tap(line, button) => {
                if party.on_line(line).map(|(i, _)| i) == captain && captain.is_some() {
                    taps[(button as usize).min(3)] = true;
                }
            }
            // The arrows are only for the pages outside of the games.
            Call::Press(..) => {}
            Call::Look(line, car, words) => {
                if let Some((_, player)) = party.on_line(line).filter(|_| car < CARS) {
                    let look = NEW[car].read(&words);
                    player.asked = Some((car, if garage.open { look } else { look.earned(&garage.done, NEW[car]) }));
                }
            }
            Call::Gone(line) => {
                party.waiting.retain(|w| w.0 != line);
                if let Some((_, player)) = party.on_line(line)
                    && let Hand::Phone { line, .. } = &mut player.hand
                {
                    *line = None;
                    player.input = Input::default();
                }
            }
        }
    }
    if let Some(phones) = &mut party.phones {
        // The phone measures its delay with the answer and knows that it is still connected.
        for (line, clock) in clocks {
            phones.tell(line, format!("ok\t{clock}"));
        }
        if *screen.get() == Screen::Lobby && time.elapsed_secs().fract() < time.delta_secs() {
            phones.find_address();
        }
    }
    for player in party.players.iter_mut().flatten() {
        if let Hand::Pad(pad, on) = &mut player.hand {
            *on = pads.contains(*pad);
            if *on {
                player.away = 0.0;
            }
        }
        if !player.here() {
            player.away += time.delta_secs();
        }
        match player.hand {
            Hand::Keys => player.input = player_input(&keys, []),
            Hand::Pad(pad, _) => player.input = player_input(&ButtonInput::default(), pads.get(pad).map(|p| p.1)),
            Hand::Phone { .. } if player.heard.elapsed() > SILENT => player.input = Input::default(),
            _ => {}
        }
    }
    if !party.waiting.is_empty() && party.free_place().is_some() {
        let (line, token, name) = party.waiting.remove(0);
        party.join(line, token, name);
    }

    let pad = |button| pads.iter().any(|p| p.1.just_pressed(button));
    // A pad that is not in the game yet joins first.
    let enter = keys.just_pressed(KeyCode::Enter)
        || pads.iter().any(|(e, p)| p.just_pressed(GamepadButton::South) && party.with_pad(e).is_some());
    if *screen.get() == Screen::Lobby {
        if reading(page) {
            return;
        }
        if keys.just_pressed(KeyCode::ArrowDown) || pad(GamepadButton::DPadDown) || taps[1] {
            library.step(1);
        }
        if keys.just_pressed(KeyCode::ArrowUp) || pad(GamepadButton::DPadUp) {
            library.step(-1);
        }
        let side = |key, button| keys.just_pressed(key) || pad(button);
        let by = (side(KeyCode::ArrowRight, GamepadButton::DPadRight) || taps[2]) as isize - side(KeyCode::ArrowLeft, GamepadButton::DPadLeft) as isize;
        if by != 0 {
            party.turn_games(by);
        }
        if side(KeyCode::KeyH, GamepadButton::West) {
            party.close = !party.close;
        }
        if keys.just_pressed(KeyCode::KeyK) {
            party.turn_keys();
        }
        let mut back = keys.just_pressed(KeyCode::Escape) || taps[3];
        for (e, pad) in &pads {
            let place = party.with_pad(e);
            if pad.just_pressed(GamepadButton::East) {
                match place {
                    Some(i) => party.players[i] = None,
                    None => back = true,
                }
            } else if pad.just_pressed(GamepadButton::South)
                && place.is_none()
                && let Some(i) = party.free_place()
            {
                party.players[i] = Some(Player::new(party.own_name("Pad".into(), i), Hand::Pad(e, true)));
            }
        }
        if back {
            next.set(Screen::Menu);
        } else if (enter || taps[0] || shot.is_some_and(|s| !s.menu)) && library.current().is_some() && party.start(&mut round) {
            next.set(Screen::Party);
        }
        return;
    }
    if party.phase == Phase::Results {
        let again = keys.just_pressed(KeyCode::KeyR) || pad(GamepadButton::North) || taps[1];
        // The same game again, also in the middle of a mix.
        let mix = party.mix;
        party.mix &= !again;
        let on = enter || taps[0] || again;
        let went = on && party.start(&mut round);
        party.mix = mix;
        if went && !again {
            library.step(1);
        } else if on && !went || taps[2] {
            next.set(Screen::Lobby);
        }
    }
    let empty = party.crew.iter().all(|&r| party.players[r].as_ref().is_none_or(|p| p.away > AWAY));
    if keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::Start) || empty {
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
    mut round: ResMut<Round>,
    mut happened: MessageWriter<Happened>,
    mut moments: MessageWriter<Moment>,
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
        party.ways = vec![entry.track.start.node as f32; party.racers.len()];
        let go = *left <= 0.0;
        if go {
            round.go(&entry.track, entry.pilot.splits.iter().map(|&s| (s as f32 * 1.07) as u32).collect());
        }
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
    if round.mode != Mode::Race {
        play(party, &mut round, steps, drive.left_over, dt as f32, &entry.track, &mut seats, &mut happened, &mut moments);
        return;
    }
    for (mut seat, mut seen) in &mut seats {
        seen.hit = 0.0;
        seen.knocks.clear();
        seen.landed = 0.0;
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
            let gates = seat.race.splits.len();
            let node = if entry.track.laps > 0 {
                let way = &mut party.ways[seat.no];
                *way = way_in(&entry.track, at.as_vec3(), *way, gates / entry.track.gates.len());
                *way as usize
            } else {
                let nodes = entry.track.nodes.iter().enumerate();
                nodes.min_by(|a, b| a.1.pos.distance_squared(at).total_cmp(&b.1.pos.distance_squared(at))).map_or(0, |n| n.0)
            };
            let way = (gates, node);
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
    party.finish();
    for (place, (time, _, no)) in standing.into_iter().enumerate() {
        let player = party.racers[no];
        let time = (time < u32::MAX).then_some(time);
        let points = if time.is_some() { POINTS[place] } else { 0 };
        if let Some(p) = &mut party.players[player] {
            p.points += points;
        }
        party.results.push(Row { player, time, points, note: String::new() });
    }
}

/// The quick games: all cars take a step, then the game looks at them.
fn play(
    party: &mut Party,
    round: &mut Round,
    steps: usize,
    left_over: f64,
    dt: f32,
    track: &Track,
    seats: &mut Query<(&mut Seat, &mut Seen)>,
    happened: &mut MessageWriter<Happened>,
    moments: &mut MessageWriter<Moment>,
) {
    let mut all: Vec<_> = seats.iter_mut().collect();
    all.sort_by_key(|(seat, _)| seat.no);
    for (_, seen) in &mut all {
        seen.hit = 0.0;
        seen.landed = 0.0;
    }
    let mut inputs = vec![Input::default(); all.len()];
    let mut news = Vec::new();
    for _ in 0..steps {
        for (no, (seat, seen)) in all.iter_mut().enumerate().filter(|(no, _)| !round.is_out(*no)) {
            let who = if round.mode == Mode::Relay { round.crew[round.driver] } else { party.racers[no] };
            let Some(player) = &mut party.players[who] else { continue };
            if let Hand::Auto(bot) = &mut player.hand {
                let style = Style { nerve: 37.0 - who as f64 * 2.5, cut: 0.6 - who as f64 * 0.15, slide: 1.3 };
                player.input = bot.get_or_insert_with(|| Box::new(Bot::new(track, style))).drive(&seat.race);
            }
            let mut input = player.input;
            // A thumb needs a moment to find the gas.
            input.gas |= round.mode == Mode::Relay && round.held < 0.8 && !input.brake;
            if round.over {
                input = Input { brake: seat.race.car.vel.length() > 3.0, ..default() };
            }
            seat.step(seen, input, track, happened);
            inputs[no] = input;
        }
        if !round.over {
            let mut races: Vec<_> = all.iter_mut().map(|(seat, _)| &mut seat.race).collect();
            round.over = round.step(&mut races, track, party.close, &mut news);
        }
    }
    for (no, (seat, seen)) in all.iter_mut().enumerate() {
        if seen.hit > 2.0 && round.mode != Mode::Relay {
            party.buzz(party.racers[no], 35);
        }
        if !round.is_out(no) {
            seat.show(seen, inputs[no], left_over);
        }
    }
    moments.write_batch(news);
    party.order = round.order();
    if !round.over {
        return;
    }
    let Phase::Racing(left) = &mut party.phase else { return };
    // Time to see how it ended.
    let left = left.get_or_insert(2.0);
    *left -= dt;
    if *left > 0.0 {
        return;
    }
    party.finish();
    let rows = round.result(&party.racers);
    for (player, rank, note) in &rows {
        // Equals share the better place.
        let points = POINTS[rows.iter().filter(|r| r.1 < *rank).count()];
        if let Some(p) = &mut party.players[*player] {
            p.points += points;
        }
        party.results.push(Row { player: *player, time: None, points, note: note.clone() });
    }
}

/// A car that is out leaves the road.
fn hide(round: Res<Round>, mut seats: Query<(&Seat, &mut Visibility)>) {
    for (seat, mut visible) in &mut seats {
        visible.set_if_neq(if round.is_out(seat.no) { Visibility::Hidden } else { Visibility::Inherited });
    }
}

/// Phones shake when something happens to their player.
fn feel(party: Res<Party>, mut moments: MessageReader<Moment>) {
    for moment in moments.read() {
        match *moment {
            Moment::Passed(_, to) => party.buzz(party.racers[to], 260),
            Moment::Out(seat) | Moment::Bang(seat) => party.buzz(party.racers[seat], 450),
            Moment::Turn(player) => party.buzz(player, 260),
        }
    }
}

pub fn place(n: usize) -> &'static str {
    ["1st", "2nd", "3rd", "4th"][n]
}

/// Keeps every phone on the right page.
fn tell(screen: Res<State<Screen>>, library: Res<Library>, garage: Res<Garage>, seats: Query<&Seat>, round: Res<Round>, mut party: ResMut<Party>) {
    let party = &mut *party;
    for i in 0..SEATS {
        let game = if party.mix && *screen.get() == Screen::Lobby {
            "game\tmix\tMix\tA new game every round.".to_string()
        } else {
            format!("game\t{}\t{}\t{}", party.mode.tag(), party.mode.name(), party.mode.rule())
        };
        let (kind, words) = party.role(i, &round);
        let role = format!("role\t{kind}\t{words}");
        let Some(Player { hand: Hand::Phone { line: Some(line), .. }, told_game, told_role, .. }) = &mut party.players[i] else { continue };
        for (told, now) in [(told_game, game), (told_role, role)] {
            if *told != now {
                if let Some(phones) = &party.phones {
                    phones.tell(*line, now.clone());
                }
                *told = now;
            }
        }
    }
    for i in 0..SEATS {
        let (car, look) = party.look(i, &garage);
        let Some(Player { hand: Hand::Phone { line: Some(line), .. }, shelf, .. }) = &party.players[i] else { continue };
        if !shelf.is_empty() && !garage.is_changed() {
            continue;
        }
        let now = look.shelf(&garage.done);
        if *shelf != now {
            if let Some(phones) = &party.phones {
                let looks = std::array::from_fn::<_, CARS, _>(|c| if c == car { look } else { garage.look(c) }.write()).join("\t");
                phones.tell(*line, format!("shelf\t{car}\t{looks}\t{now}"));
            }
            if let Some(player) = &mut party.players[i] {
                player.shelf = now;
            }
        }
    }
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
                show("wait", &color, &format!("Hi {name}"), &format!("Next up: {track}"), "Start the game", "Another track") + "\tAnother game\tHome"
            } else {
                show("wait", &color, &format!("Hi {name}"), &format!("{leader} starts the race"), "", "")
            }
        } else if party.phase == Phase::Results {
            let row = party.results.iter().position(|r| r.player == i);
            let (big, small) = match row.map(|n| (n, party.results[n].time)) {
                Some((n, None)) if round.mode != Mode::Race => (place(n), format!("{}, {points} points in all", party.results[n].note)),
                Some((n, Some(time))) => (place(n), format!("{}, {points} points in all", clock(time))),
                Some((_, None)) => ("Not finished", format!("{points} points in all")),
                None => ("Ready", "You drive in the next race".into()),
            };
            let main = if party.finale { "Play again" } else { "Next round" };
            let (main, other, more) = if first { (main, "Same game again", "\tAnother game") } else { ("", "", "") };
            show("wait", &color, big, &small, main, other) + more
        } else if round.mode == Mode::Relay && party.crew.contains(&i) {
            show("drive", &color, party.mode.name(), "", "", "")
        } else if let Some(view) = view {
            let seat = seats.iter().find(|s| s.no == view);
            let done = seat.and_then(|s| s.race.finished);
            let lap = seat.zip(library.current()).and_then(|(s, e)| lap_of(&s.race, &e.track).map(|(lap, _)| format!(", lap {lap} of {}", e.track.laps)));
            let at = party.order.iter().position(|&n| n == view).unwrap_or(view);
            match (party.phase, done) {
                (Phase::Countdown(_), _) => show("drive", &color, "Get ready", "", "", ""),
                (_, Some(time)) => show("wait", &color, place(at), &clock(time), "", ""),
                _ => show("drive", &color, &(place(at).to_string() + &lap.unwrap_or_default()), "", "", ""),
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
        let since = Instant::now();
        while since.elapsed() < Duration::from_secs(60) {
            app.update();
            if done(app.world()) {
                return;
            }
            crate::threads::sleep(Duration::from_millis(1));
        }
        panic!("no {what}");
    }

    fn lobby(folder: &std::path::Path) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, GamePlugin, PartyPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::garage::Garage>()
            .insert_resource(Library::in_folder(folder, 1))
            .insert_state(Screen::Lobby);
        wait(&mut app, "track", |w| w.contains_resource::<Drive>());
        app.world_mut().resource_mut::<Party>().mode = Mode::Race;
        app
    }

    fn join(app: &App, token: &str, name: &str) -> FakePhone {
        FakePhone::join(app.world().resource::<Party>().phones.as_ref().unwrap(), token, name)
    }

    #[test]
    fn a_lost_phone_lets_go_and_keeps_its_place_until_somebody_needs_it() {
        let mut app = lobby(&std::env::temp_dir().join(format!("tenths-lost-{}", std::process::id())));
        let names = |w: &World| -> Vec<String> { w.resource::<Party>().players.iter().flatten().map(|p| p.name.clone()).collect() };
        let gas = |w: &World| w.resource::<Party>().players[0].as_ref().unwrap().input.gas;
        let tokens = ["a", "b", "c", "d", "e"].map(|t| t.repeat(24));
        let mut lost = join(&app, &tokens[0], "Alex");
        wait(&mut app, "first phone", |w| names(w).len() == 1);
        lost.wheel(Input { gas: true, ..default() });
        wait(&mut app, "gas", gas);
        wait(&mut app, "silent phone to let go", |w| !gas(w));
        drop(lost);

        let mut others = Vec::new();
        for (n, token) in tokens[1..4].iter().enumerate() {
            others.push(join(&app, token, "Alex"));
            wait(&mut app, "another phone", |w| names(w).len() == n + 2);
        }
        assert_eq!(names(app.world()), ["Alex", "Alex 2", "Alex 3", "Alex 4"]);
        others.push(join(&app, &tokens[4], "Sam"));
        wait(&mut app, "phone that waits", |w| !w.resource::<Party>().waiting.is_empty());
        assert_eq!(names(app.world())[0], "Alex");
        for i in 0..3000 {
            // Real phones never stop talking, and a silent one is dropped.
            if i % 60 == 0 {
                others.iter_mut().for_each(|phone| phone.wheel(Input::default()));
            }
            app.update();
            crate::threads::sleep(Duration::from_millis(1));
        }
        assert_eq!(names(app.world())[0], "Sam");
    }

    #[test]
    fn two_pads_have_a_car_each() {
        let mut app = lobby(&std::env::temp_dir().join(format!("tenths-pads-{}", std::process::id())));
        let pads = [(); 2].map(|_| app.world_mut().spawn(Gamepad::default()).id());
        let press = |app: &mut App, pad: Entity, button| {
            app.world_mut().get_mut::<Gamepad>(pad).unwrap().digital_mut().press(button);
            app.update();
            app.world_mut().get_mut::<Gamepad>(pad).unwrap().digital_mut().reset(button);
        };
        press(&mut app, pads[0], GamepadButton::South);
        press(&mut app, pads[1], GamepadButton::South);
        app.world_mut().get_mut::<Gamepad>(pads[1]).unwrap().digital_mut().press(GamepadButton::RightTrigger2);
        app.update();
        let seen: Vec<_> = app.world().resource::<Party>().players.iter().flatten().map(|p| (p.name.clone(), p.input.gas)).collect();
        assert_eq!(seen, [("Pad".to_string(), false), ("Pad 2".to_string(), true)]);

        press(&mut app, pads[0], GamepadButton::South);
        wait(&mut app, "start", |w| w.resource::<Party>().phase == Phase::Racing(None));
        assert_eq!(app.world().resource::<Party>().racers, [0, 1]);
        app.world_mut().entity_mut(pads[0]).remove::<Gamepad>();
        app.update();
        assert!(!app.world().resource::<Party>().players[0].as_ref().unwrap().here());
        app.world_mut().entity_mut(pads[0]).insert(Gamepad::default());
        app.update();
        assert!(app.world().resource::<Party>().players[0].as_ref().unwrap().here());
    }

    #[test]
    fn two_phones_join_and_race_to_the_finish() {
        let folder = std::env::temp_dir().join(format!("tenths-party-{}", std::process::id()));
        let mut app = lobby(&folder);
        let players = |world: &World| world.resource::<Party>().players.iter().flatten().filter(|p| p.here()).count();
        let mut phones = vec![join(&app, "aaaaaaaaaaaaaaaaaaaaaaaa", "Alex")];
        wait(&mut app, "first phone", |w| players(w) == 1);
        phones.push(join(&app, "bbbbbbbbbbbbbbbbbbbbbbbb", "Sam"));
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
                phones.push(join(&app, "bbbbbbbbbbbbbbbbbbbbbbbb", "Sam"));
                wait(&mut app, "phone back", |w| players(w) == 2);
            }
            crate::threads::sleep(Duration::from_micros(300));
            app.update();
        }
        let party = app.world().resource::<Party>();
        let rows: Vec<_> = party.results.iter().map(|r| (r.player, r.points)).collect();
        assert_eq!(rows, [(0, 10), (1, 6)]);
        assert!(party.results[0].time.unwrap() < party.results[1].time.unwrap());
        assert!(!folder.exists(), "racing together leaves your best runs alone");
    }
}