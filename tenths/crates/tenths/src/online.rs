//! The leaderboards of games.soroi.dev. You sign in with your Soroi account in the browser, and from then on your best
//! runs go there by themselves. Without an answer from there the game looks as if there were no leaderboards.

#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use bevy::platform::time::Instant;
use bevy::prelude::*;

use crate::game::Screen;
use crate::hud::{DIM, Fonts, INK};
use crate::library::{Library, TRACKS, clock, folder};
use crate::parts::{Holds, button};

const SITE: &str = "https://games.soroi.dev";
/// How old the board in view may get.
const FRESH: Duration = Duration::from_secs(60);
/// How many of the best the menu shows.
const TOP: usize = 3;

pub struct OnlinePlugin;

impl Plugin for OnlinePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, keep_up);
    }
}

#[derive(Clone)]
struct Account {
    token: String,
    name: String,
}

/// The times of everybody on one track.
#[derive(Debug, PartialEq)]
pub struct Board {
    pub drivers: u32,
    /// Your place and time, or 0.
    pub place: u32,
    pub mine: u32,
    top: Vec<(u32, u32, String)>,
}

impl Board {
    fn read(text: &str) -> Option<Board> {
        let mut lines = text.lines();
        let mut you = lines.next()?.split('\t').map(|n| n.parse().ok());
        let mut number = || you.next().flatten();
        let (drivers, place, mine) = (number()?, number()?, number()?);
        let row = |line: &str| {
            let mut parts = line.splitn(3, '\t');
            Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.to_string()))
        };
        Some(Board { drivers, place, mine, top: lines.filter_map(row).collect() })
    }
}

struct Job {
    track: String,
    /// The run to send. Without one it only asks for the board.
    run: Option<String>,
    token: Option<String>,
}

enum News {
    Board(String, Board),
    /// Nobody answered.
    Silence(String),
    /// The site does not know the token any more.
    Stranger,
    Account(Account),
}

#[derive(Resource)]
pub struct Online {
    site: Option<String>,
    file: Option<PathBuf>,
    me: Option<Account>,
    boards: HashMap<String, Board>,
    asked: HashMap<String, Instant>,
    /// The time of the last run that went out for each track.
    sent: HashMap<String, u32>,
    jobs: Sender<Job>,
    send: Sender<News>,
    incoming: Mutex<Receiver<News>>,
}

impl Online {
    /// Pictures and checks stay away from the real site. TENTHS_SITE is another one.
    pub fn new(offline: bool) -> Online {
        let offline = offline || cfg!(target_arch = "wasm32");
        let site = std::env::var("TENTHS_SITE").ok().or((!offline).then(|| SITE.to_string()));
        let file = folder().filter(|_| site.is_some()).map(|f| f.join("account"));
        let me = file.as_ref().and_then(|f| crate::disk::read_to_string(f).ok()).and_then(|text| {
            let (token, name) = text.trim_end().split_once('\n')?;
            Some(Account { token: token.into(), name: name.into() })
        });
        let ((jobs, work), (send, incoming)) = (channel::<Job>(), channel());
        #[cfg(target_arch = "wasm32")]
        drop(work);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(site) = site.clone() {
            let send = send.clone();
            crate::threads::spawn(move || {
                let agent: ureq::Agent =
                    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).http_status_as_error(false).build().into();
                for job in work {
                    if send.send(ask(&agent, &site, job)).is_err() {
                        return;
                    }
                }
            });
        }
        Online { site, file, me, boards: HashMap::new(), asked: HashMap::new(), sent: HashMap::new(), jobs, send, incoming: Mutex::new(incoming) }
    }

    pub fn board(&self, track: &str) -> Option<&Board> {
        self.boards.get(track)
    }

    /// Everything is asked for again, now as somebody else.
    fn turn_into(&mut self, me: Option<Account>) {
        self.me = me;
        self.boards.clear();
        self.asked.clear();
        self.sent.clear();
        let Some(file) = &self.file else { return };
        let kept = match &self.me {
            Some(me) => keep(file, &format!("{}\n{}\n", me.token, me.name)),
            None => crate::disk::remove_file(file),
        };
        if let Err(e) = kept {
            warn!("could not keep the account in {}: {e}", file.display());
        }
    }

    pub fn sign_out(&mut self) {
        self.turn_into(None);
    }

    /// Opens the browser, and waits on a thread for it to come back with the account.
    pub fn sign_in(&self) {
        let Some(site) = self.site.clone() else { return };
        let send = self.send.clone();
        crate::threads::spawn(move || {
            let state = format!("{:016x}{:016x}", RandomState::new().hash_one(0), RandomState::new().hash_one(1));
            let come_back = || -> std::io::Result<Account> {
                let door = TcpListener::bind(("127.0.0.1", 0))?;
                open(&format!("{site}/desktop?port={}&state={state}", door.local_addr()?.port()))?;
                loop {
                    let (mut stream, _) = door.accept()?;
                    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                    let mut line = String::new();
                    if BufReader::new(&stream).read_line(&mut line).is_err() {
                        continue;
                    }
                    let account = returned(&line, &state);
                    let (status, words) = match account {
                        Some(_) => ("200 OK", "You are signed in. Go back to the game."),
                        None => ("404 Not Found", "Nothing here."),
                    };
                    let page = format!("<!doctype html><meta charset=utf-8><title>{words}</title><body style=\"background:#0b1720;color:#fbf7ee;font:600 28px system-ui;display:grid;place-items:center;height:90vh\">{words}");
                    write!(stream, "HTTP/1.1 {status}\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}", page.len())?;
                    if let Some(account) = account {
                        return Ok(account);
                    }
                }
            };
            match come_back() {
                Ok(account) => drop(send.send(News::Account(account))),
                Err(e) => warn!("could not sign in: {e}"),
            }
        });
    }
}

/// Only you can read the file, because the token in it is as good as your account's name on the boards.
fn keep(file: &std::path::Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        crate::disk::create_dir_all(folder)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(file)?.write_all(text.as_bytes())
}

fn open(address: &str) -> std::io::Result<()> {
    let (program, before): (&str, &[&str]) = if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    Command::new(program).args(before).arg(address).spawn().map(drop)
}

/// The account in the first line of what the browser asks for: GET /callback?state=..&token=..&name=.. HTTP/1.1
fn returned(line: &str, state: &str) -> Option<Account> {
    let query = line.strip_prefix("GET /callback?")?.split(' ').next()?;
    let value = |name: &str| query.split('&').find_map(|pair| pair.strip_prefix(name)?.strip_prefix('=')).map(plain);
    (value("state")? == state).then_some(())?;
    let token = value("token").filter(|t| t.starts_with("gm_") && t.chars().all(|c| c.is_ascii_graphic()))?;
    Some(Account { token, name: value("name").unwrap_or_default().replace(char::is_control, "") })
}

/// Undoes the escapes of an address.
fn plain(text: &str) -> String {
    let (mut out, mut rest) = (Vec::new(), text.as_bytes());
    while let [first, after @ ..] = rest {
        let code = after.get(..2).filter(|_| *first == b'%').and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(code.unwrap_or(if *first == b'+' { b' ' } else { *first }));
        rest = if code.is_some() { &after[2..] } else { after };
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(not(target_arch = "wasm32"))]
fn ask(agent: &ureq::Agent, site: &str, job: Job) -> News {
    let bearer = job.token.map(|t| format!("Bearer {t}")).unwrap_or_default();
    let answer = match &job.run {
        Some(run) => agent.post(format!("{site}/api/runs")).header("authorization", bearer).content_type("text/plain").send(run),
        None => agent.get(format!("{site}/api/board/{}", job.track)).header("authorization", bearer).call(),
    };
    let Ok(mut answer) = answer else { return News::Silence(job.track) };
    let text = answer.body_mut().read_to_string().unwrap_or_default();
    match answer.status().as_u16() {
        200 => Board::read(&text).map_or(News::Silence(job.track.clone()), |board| News::Board(job.track, board)),
        401 => News::Stranger,
        status => {
            info!("the leaderboard of {} says {status} {text}", job.track);
            News::Silence(job.track)
        }
    }
}

/// Asks for the boards, and sends every best run that is quicker than what the site knows.
fn keep_up(mut online: ResMut<Online>, library: Res<Library>, screen: Res<State<Screen>>) {
    if online.site.is_none() {
        return;
    }
    let news: Vec<News> = online.bypass_change_detection().incoming.get_mut().unwrap().try_iter().collect();
    for one in news {
        match one {
            News::Board(track, board) => drop(online.boards.insert(track, board)),
            News::Silence(track) => drop(online.boards.remove(&track)),
            News::Stranger => online.turn_into(None),
            News::Account(me) => online.turn_into(Some(me)),
        }
    }
    let online = online.bypass_change_detection();
    let token = online.me.as_ref().map(|me| me.token.clone());
    // Only times in the usual state of a track go to the world.
    for (i, entry) in (0..TRACKS).filter_map(|i| Some((i, library.in_usual_state(i)?))) {
        let track = &entry.track.id;
        let looks = i == library.selected && *screen.get() == Screen::Menu;
        if online.asked.get(track).is_none_or(|at| looks && at.elapsed() > FRESH) {
            online.asked.insert(track.clone(), Instant::now());
            let _ = online.jobs.send(Job { track: track.clone(), run: None, token: token.clone() });
        }
        let (Some(board), Some(best), Some(_)) = (online.boards.get(track), &entry.best, &token) else { continue };
        let time = best.run.time;
        if (board.mine == 0 || time < board.mine) && online.sent.get(track).is_none_or(|t| time < *t) {
            online.sent.insert(track.clone(), time);
            let _ = online.jobs.send(Job { track: track.clone(), run: Some(best.run.to_text()), token: token.clone() });
        }
    }
}

/// The best times on the track in view.
pub fn panel(p: &mut ChildSpawnerCommands, fonts: &Fonts, online: &Online, library: &Library, holds: Holds) {
    let Some(board) = library.current().and_then(|e| online.board(&e.track.id)) else { return };
    let row = |p: &mut ChildSpawnerCommands, place: u32, name: &str, time: u32| {
        let you = place == board.place && time == board.mine;
        let ink = if you { INK } else { DIM };
        p.spawn(Node { align_items: AlignItems::Baseline, ..default() }).with_children(|p| {
            p.spawn(Node { width: px(40), ..default() }).with_child(fonts.number(place.to_string(), 18.0, ink));
            p.spawn(Node { flex_grow: 1.0, ..default() }).with_child(fonts.label(name, 18.0, ink));
            p.spawn(fonts.number(clock(time), 18.0, ink));
        });
    };
    p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
        let drivers = match board.drivers {
            0 => "World, nobody yet".into(),
            1 => "World, 1 driver".into(),
            n => format!("World, {n} drivers"),
        };
        p.spawn(fonts.strong(drivers, 22.0, INK));
        for (place, time, name) in board.top.iter().take(TOP) {
            row(p, *place, name, *time);
        }
        if let Some(me) = online.me.as_ref().filter(|_| board.place > TOP as u32) {
            row(p, board.place, &me.name, board.mine);
        }
        p.spawn(Node { margin: UiRect::left(px(-12)), ..default() }).with_children(|p| {
            if online.me.is_some() {
                button(p, fonts, "", "Sign out", false).observe(|_: On<PointerPress>, mut online: ResMut<Online>| online.sign_out());
            } else {
                button(p, fonts, holds.name("O", ""), "Sign in with Soroi", false)
                    .observe(|_: On<PointerPress>, online: Res<Online>| online.sign_in());
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_browser_that_you_opened_brings_an_account() {
        let line = "GET /callback?state=abc&token=gm_12&name=Zo%C3%AB+Miller HTTP/1.1\r\n";
        let me = returned(line, "abc").unwrap();
        assert_eq!((me.token.as_str(), me.name.as_str()), ("gm_12", "Zoë Miller"));
        assert!(returned(line, "other").is_none());
        assert!(returned("GET /callback?state=abc&token=x HTTP/1.1", "abc").is_none());
        assert!(returned("GET /favicon.ico HTTP/1.1", "abc").is_none());
    }

    #[test]
    fn a_board_is_read() {
        let board = Board::read("12\t3\t29398\n1\t28100\tZoë Miller\n2\t29000\tJack").unwrap();
        assert_eq!((board.drivers, board.place, board.mine, board.top.len()), (12, 3, 29398, 2));
        assert_eq!(board.top[0], (1, 28100, "Zoë Miller".into()));
        assert_eq!(Board::read("<!doctype html>"), None);
    }
}
