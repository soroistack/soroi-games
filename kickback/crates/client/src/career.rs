//! The player's career, kept on this device: XP and rank, medals, gun mastery, daily and weekly goals, and the soldier's look.
//! What it opens is only for show.

use std::collections::HashMap;

use bevy::prelude::*;
use kickback_sim::{Fits, Look, Mods, Part, WeaponKind, look::FINISHES};

/// Kills with one gun that reach the next mastery level. Each level opens one finish for that gun.
pub const MASTERY: [u32; FINISHES.len() - 1] = [10, 25, 50, 100, 250, 500];
pub const ROMAN: [&str; MASTERY.len()] = ["I", "II", "III", "IV", "V", "VI"];
pub const DAILY_XP: u32 = 750;
pub const WEEKLY_XP: u32 = 3000;

/// The first rank with each title.
const TITLES: [(u32, &str); 12] = [
    (1, "RECRUIT"),
    (3, "PRIVATE"),
    (5, "CORPORAL"),
    (8, "SERGEANT"),
    (11, "STAFF SERGEANT"),
    (14, "SERGEANT MAJOR"),
    (18, "LIEUTENANT"),
    (22, "CAPTAIN"),
    (27, "MAJOR"),
    (33, "COLONEL"),
    (40, "BRIGADIER"),
    (50, "GENERAL"),
];

/// How far up the titles this rank is, from 0.
pub fn grade(rank: u32) -> usize {
    TITLES.iter().rposition(|t| t.0 <= rank).unwrap_or(0)
}

pub fn title(rank: u32) -> &'static str {
    TITLES[grade(rank)].1
}

/// XP from one rank to the next. Each rank takes 250 more than the one before.
fn step(rank: u32) -> u64 {
    // The first ranks come fast, so a new player ranks up in the first match.
    (300 * rank as u64).min(1000 + 250 * (rank as u64 - 1))
}

/// The rank for this much XP, the XP into it, and the XP it takes.
pub fn rank(xp: u64) -> (u32, u64, u64) {
    let (mut r, mut left) = (1, xp);
    while left >= step(r) {
        left -= step(r);
        r += 1;
    }
    (r, left, step(r))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Medal {
    Lifesaver,
    GuardianAngel,
    FirstFlag,
    FlagBearer,
    HoldTheLine,
    Suppressor,
    SquadLeader,
    Victory,
    Marksman,
    Longshot,
    DoubleKill,
    TripleKill,
    Unstoppable,
    Avenger,
    Survivor,
}

/// Saves keep a place here for a medal that is no longer in the game.
const GONE: usize = Medal::Marksman as usize;

impl Medal {
    /// In enum order, so `medal as usize` indexes `Profile::medals`.
    pub const ALL: [Medal; 15] = [
        Medal::Lifesaver,
        Medal::GuardianAngel,
        Medal::FirstFlag,
        Medal::FlagBearer,
        Medal::HoldTheLine,
        Medal::Suppressor,
        Medal::SquadLeader,
        Medal::Victory,
        Medal::Marksman,
        Medal::Longshot,
        Medal::DoubleKill,
        Medal::TripleKill,
        Medal::Unstoppable,
        Medal::Avenger,
        Medal::Survivor,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Medal::Lifesaver => "LIFESAVER",
            Medal::GuardianAngel => "GUARDIAN ANGEL",
            Medal::FirstFlag => "FIRST TRENCH",
            Medal::FlagBearer => "TRENCH TAKER",
            Medal::HoldTheLine => "HOLD THE LINE",
            Medal::Suppressor => "SUPPRESSOR",
            Medal::SquadLeader => "SQUAD LEADER",
            Medal::Victory => "VICTORY",
            Medal::Marksman => "MARKSMAN",
            Medal::Longshot => "LONGSHOT",
            Medal::DoubleKill => "DOUBLE KILL",
            Medal::TripleKill => "TRIPLE KILL",
            Medal::Unstoppable => "UNSTOPPABLE",
            Medal::Avenger => "AVENGER",
            Medal::Survivor => "SURVIVOR",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Medal::Lifesaver => "Revive a fallen teammate.",
            Medal::GuardianAngel => "Revive three teammates in one round.",
            Medal::FirstFlag => "Take the first trench of a round.",
            Medal::FlagBearer => "Take three trenches in one round.",
            Medal::HoldTheLine => "Kill three enemies in your team's trenches in one round.",
            Medal::Suppressor => "Pin down eight enemies in one round.",
            Medal::SquadLeader => "Take a trench while your squad is on your order.",
            Medal::Victory => "Win a round.",
            Medal::Marksman => "Get three headshot kills in one round.",
            Medal::Longshot => "Kill an enemy from very far away.",
            Medal::DoubleKill => "Two kills within four seconds.",
            Medal::TripleKill => "Three kills, each within four seconds of the last.",
            Medal::Unstoppable => "Five kills in one life.",
            Medal::Avenger => "Kill the enemy who has just killed a teammate.",
            Medal::Survivor => "Fight through three minutes of a round without dying.",
        }
    }

    /// Earned for the team rather than for kills.
    pub fn team(self) -> bool {
        (self as usize) <= Medal::Victory as usize
    }

    pub fn xp(self) -> u32 {
        match self {
            Medal::Suppressor | Medal::DoubleKill | Medal::Longshot | Medal::Avenger => 100,
            Medal::Lifesaver => 150,
            Medal::FirstFlag | Medal::SquadLeader | Medal::TripleKill | Medal::Marksman | Medal::Survivor => 200,
            Medal::HoldTheLine | Medal::Unstoppable => 300,
            Medal::GuardianAngel | Medal::FlagBearer => 400,
            Medal::Victory => 500,
        }
    }
}

/// What a goal counts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Count {
    Kills,
    Headshots,
    Captures,
    Wins,
    Rounds,
    Doubles,
    MountedKills,
    SidearmKills,
    /// The best streak, not a sum.
    Streak,
    Longshots,
    Pinned,
    Revives,
    HoldKills,
    TeamMedals,
}

const DAILY: [(Count, u32, &str); 13] = [
    (Count::Kills, 12, "KILL 12 ENEMIES"),
    (Count::Headshots, 5, "GET 5 HEADSHOT KILLS"),
    (Count::Captures, 3, "TAKE 3 TRENCHES"),
    (Count::Wins, 2, "WIN 2 ROUNDS"),
    (Count::Doubles, 2, "GET 2 DOUBLE KILLS"),
    (Count::MountedKills, 4, "KILL 4 FROM A FIXED GUN"),
    (Count::SidearmKills, 5, "KILL 5 WITH A SIDEARM"),
    (Count::Streak, 5, "GET A 5 KILL STREAK"),
    (Count::Longshots, 3, "GET 3 LONGSHOTS"),
    (Count::Pinned, 8, "SUPPRESS 8 ENEMIES"),
    (Count::Revives, 2, "REVIVE 2 TEAMMATES"),
    (Count::HoldKills, 4, "KILL 4 IN YOUR TEAM'S TRENCHES"),
    (Count::Rounds, 3, "PLAY 3 ROUNDS"),
];

const WEEKLY: [(Count, u32, &str); 9] = [
    (Count::Kills, 80, "KILL 80 ENEMIES"),
    (Count::Captures, 20, "TAKE 20 TRENCHES"),
    (Count::Wins, 8, "WIN 8 ROUNDS"),
    (Count::Revives, 12, "REVIVE 12 TEAMMATES"),
    (Count::Rounds, 15, "PLAY 15 ROUNDS"),
    (Count::Headshots, 25, "GET 25 HEADSHOT KILLS"),
    (Count::HoldKills, 25, "KILL 25 IN YOUR TEAM'S TRENCHES"),
    (Count::TeamMedals, 15, "EARN 15 TEAM MEDALS"),
    (Count::Pinned, 50, "SUPPRESS 50 ENEMIES"),
];

/// Three different goals out of `many` for each day or week, the same for every player.
fn picks(date: u32, many: usize) -> [usize; 3] {
    let mut order: Vec<usize> = (0..many).collect();
    fastrand::Rng::with_seed(u64::from(date).wrapping_mul(0x9e37_79b9_7f4a_7c15)).shuffle(&mut order);
    [order[0], order[1], order[2]]
}

/// Three goals of one day or week.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Goals {
    /// The day since 1970, or the week.
    date: u32,
    have: [u32; 3],
}

impl Goals {
    fn count(&mut self, pool: &[(Count, u32, &str)], what: Count, value: u32) {
        for (have, pick) in self.have.iter_mut().zip(picks(self.date, pool.len())) {
            if pool[pick].0 == what {
                *have = if what == Count::Streak { (*have).max(value) } else { *have + value };
            }
        }
    }

    fn views(&self, pool: &[(Count, u32, &'static str)], xp: u32) -> [GoalView; 3] {
        let picks = picks(self.date, pool.len());
        std::array::from_fn(|i| {
            let (_, target, name) = pool[picks[i]];
            GoalView { name, have: self.have[i].min(target), target, xp }
        })
    }

    fn roll(&mut self, date: u32) {
        if self.date != date {
            *self = Goals { date, have: [0; 3] };
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GoalView {
    pub name: &'static str,
    pub have: u32,
    pub target: u32,
    pub xp: u32,
}

impl GoalView {
    pub fn done(&self) -> bool {
        self.have >= self.target
    }

    /// 0..1, how far it is.
    pub fn share(&self) -> f32 {
        self.have as f32 / self.target as f32
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Totals {
    pub rounds: u32,
    pub wins: u32,
    pub kills: u32,
    pub deaths: u32,
    pub headshots: u32,
    pub captures: u32,
    pub revives: u32,
    /// Seconds in rounds.
    pub seconds: u32,
}

/// What opens a style.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Need {
    Open,
    Rank(u32),
    /// This many of one medal.
    Medal(Medal, u32),
    /// This many weekly goals done, ever.
    Goals(u32),
}

/// What opens each style of a part after style 0, which everybody has.
fn needs(part: Part) -> &'static [Need] {
    use Need::{Goals, Medal as M, Open, Rank};
    match part {
        Part::Skin => &[Open; 5],
        Part::Face => &[Open, Open, Open, Open, Open, Rank(3), Rank(6)],
        Part::Head => &[
            Open,
            Rank(3),
            Rank(6),
            Rank(9),
            M(Medal::FirstFlag, 3),
            Rank(14),
            M(Medal::HoldTheLine, 5),
            Goals(3),
            M(Medal::Unstoppable, 10),
        ],
        Part::Eyes => &[Open, Rank(2), Rank(7), M(Medal::Lifesaver, 3), M(Medal::Survivor, 5), M(Medal::Marksman, 5)],
        Part::Camo => &[Rank(2), Rank(5), Rank(8), Rank(10), Rank(13), Rank(16), Rank(20), M(Medal::SquadLeader, 10)],
        Part::Dye => &[Open, Rank(4), Rank(7), Rank(11), M(Medal::FlagBearer, 5), Rank(18)],
        Part::Vest => &[Rank(4), Rank(9), Rank(12), M(Medal::Lifesaver, 15), Rank(22)],
        Part::Patch => &[Rank(3), M(Medal::Avenger, 5), M(Medal::TripleKill, 3), M(Medal::Victory, 5), Rank(25), M(Medal::Longshot, 10), Goals(6)],
    }
}

pub fn need_text(need: Need) -> String {
    match need {
        Need::Open => "OPEN".to_string(),
        Need::Rank(r) => format!("RANK {r}"),
        Need::Medal(m, 1) => format!("1 {} MEDAL", m.name()),
        Need::Medal(m, n) => format!("{n} {} MEDALS", m.name()),
        Need::Goals(n) => format!("{n} WEEKLY GOALS"),
    }
}

#[derive(Resource, Clone, Default, PartialEq, Debug)]
pub struct Profile {
    pub xp: u64,
    pub best_streak: u32,
    /// Most kills in one match.
    pub best_kills: u32,
    /// Longest kill in metres.
    pub longest: u32,
    pub look: Look,
    /// The parts picked for each gun.
    pub fits: Fits,
    pub medals: [u32; Medal::ALL.len()],
    pub totals: Totals,
    /// Kills per gun, by the gun's name.
    mastery: HashMap<String, u32>,
    day: Goals,
    week: Goals,
    /// Weekly goals ever done.
    weeklies: u32,
    /// The last day a round was won. The first win of a day pays extra.
    won_on: u32,
}

const DAY_SECONDS: u64 = 86_400;

/// Weeks begin on Monday. Day 0 was a Thursday.
fn week_of(day: u32) -> u32 {
    (day + 3) / 7
}

/// Hours until the daily goals change, and days until the weekly ones do.
pub fn days_left() -> (u32, u32) {
    let now = unix_seconds();
    let day = (now / DAY_SECONDS) as u32;
    (((DAY_SECONDS - now % DAY_SECONDS) / 3600) as u32 + 1, 7 - (day + 3) % 7)
}

impl Profile {
    pub fn load() -> Profile {
        let mut p = store::read().as_deref().map(Profile::parse).unwrap_or_default();
        p.roll();
        p
    }

    /// Progress that cannot be saved is only lost when the game closes.
    pub fn save(&self) {
        store::write(&self.text());
    }

    /// A line that makes no sense is skipped, so an old, a newer or a damaged file still gives what it can.
    fn parse(text: &str) -> Profile {
        let mut p = Profile::default();
        fn list<const N: usize>(value: &str) -> [u32; N] {
            let mut words = value.split(',');
            std::array::from_fn(|_| words.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0))
        }
        let pairs = |value: &str| -> Vec<(String, u32)> {
            value.split(',').filter_map(|g| g.split_once(':')).filter_map(|(gun, n)| Some((gun.trim().to_string(), n.trim().parse().ok()?))).collect()
        };
        let gun = |name: &str| WeaponKind::EVERY.into_iter().find(|k| k.stats().name == name);
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let n = value.trim().parse::<u64>().unwrap_or(0);
            let small = n.min(u64::from(u32::MAX)) as u32;
            match key.trim() {
                // More than anyone can earn is damage. It would also keep `rank` busy for long.
                "xp" => p.xp = if n < 1_000_000_000 { n } else { 0 },
                "best_streak" => p.best_streak = small,
                "best_kills" => p.best_kills = small,
                "longest" => p.longest = small,
                "mastery" => p.mastery = pairs(value).into_iter().collect(),
                "parts" => {
                    for (name, mods) in pairs(value) {
                        if let Some(k) = gun(&name) {
                            p.fits[k as usize] = Mods(mods as u8);
                        }
                    }
                }
                "look" => p.look.parts = list(value).map(|v| v as u8),
                "finish" => {
                    for (name, finish) in pairs(value) {
                        if let Some(k) = gun(&name) {
                            p.look.finish[k as usize] = finish as u8;
                        }
                    }
                }
                "medals" => {
                    let kept: [u32; Medal::ALL.len() + 1] = list(value);
                    p.medals = std::array::from_fn(|k| kept[k + usize::from(k >= GONE)]);
                }
                "totals" => {
                    let [rounds, wins, kills, deaths, headshots, captures, revives, seconds] = list(value);
                    p.totals = Totals { rounds, wins, kills, deaths, headshots, captures, revives, seconds };
                }
                "day" => p.day.date = small,
                "progress" => p.day.have = list(value),
                "week" => {
                    let [date, a, b, c, done] = list(value);
                    (p.week, p.weeklies) = (Goals { date, have: [a, b, c] }, done);
                }
                "won_on" => p.won_on = small,
                _ => {}
            }
        }
        p.look = p.look.known();
        p
    }

    fn text(&self) -> String {
        let join = |list: &[u32]| list.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        let named = |value: &dyn Fn(usize) -> u8| -> String {
            let some: Vec<String> = WeaponKind::EVERY.iter().filter(|&&k| value(k as usize) != 0).map(|&k| format!("{}:{}", k.stats().name, value(k as usize))).collect();
            some.join(",")
        };
        let mut mastery: Vec<String> = self.mastery.iter().map(|(gun, kills)| format!("{gun}:{kills}")).collect();
        mastery.sort();
        let t = &self.totals;
        let [a, b, c] = self.week.have;
        [
            format!("xp={}", self.xp),
            format!("best_streak={}", self.best_streak),
            format!("best_kills={}", self.best_kills),
            format!("longest={}", self.longest),
            format!("mastery={}", mastery.join(",")),
            format!("parts={}", named(&|k| self.fits[k].0)),
            format!("look={}", join(&self.look.parts.map(u32::from))),
            format!("finish={}", named(&|k| self.look.finish[k])),
            format!("medals={},0,{}", join(&self.medals[..GONE]), join(&self.medals[GONE..])),
            format!("totals={}", join(&[t.rounds, t.wins, t.kills, t.deaths, t.headshots, t.captures, t.revives, t.seconds])),
            format!("day={}", self.day.date),
            format!("progress={}", join(&self.day.have)),
            format!("week={}", join(&[self.week.date, a, b, c, self.weeklies])),
            format!("won_on={}", self.won_on),
            store::END.to_string(),
        ]
        .join("\n")
            + "\n"
    }

    /// New goals each day and each week.
    pub fn roll(&mut self) {
        let day = today();
        self.day.roll(day);
        self.week.roll(week_of(day));
    }

    pub fn daily(&self) -> [GoalView; 3] {
        self.day.views(&DAILY, DAILY_XP)
    }

    pub fn weekly(&self) -> [GoalView; 3] {
        self.week.views(&WEEKLY, WEEKLY_XP)
    }

    /// Adds to the goals that count this. A streak counts its best length.
    pub fn count(&mut self, what: Count, value: u32) {
        self.day.count(&DAILY, what, value);
        self.week.count(&WEEKLY, what, value);
    }

    /// The goals done now and not in `before`. A new day or week starts with none done.
    pub fn finished(&mut self, before: &Profile) -> Vec<GoalView> {
        let fresh = |now: [GoalView; 3], old: [GoalView; 3], same: bool| now.into_iter().zip(old).filter(move |(now, old)| now.done() && !(same && old.done())).map(|g| g.0);
        let mut done: Vec<GoalView> = fresh(self.daily(), before.daily(), self.day.date == before.day.date).collect();
        let weekly: Vec<GoalView> = fresh(self.weekly(), before.weekly(), self.week.date == before.week.date).collect();
        self.weeklies += weekly.len() as u32;
        done.extend(weekly);
        done
    }

    pub fn first_win_today(&mut self) -> bool {
        std::mem::replace(&mut self.won_on, self.day.date) != self.day.date
    }

    /// Kills with this gun, its mastery level, and the kills that reach the next one.
    pub fn mastery(&self, gun: WeaponKind) -> (u32, usize, Option<u32>) {
        let kills = self.mastery.get(gun.stats().name).copied().unwrap_or(0);
        let level = MASTERY.iter().filter(|&&m| m <= kills).count();
        (kills, level, MASTERY.get(level).copied())
    }

    /// One more kill with this gun. Returns the mastery level it just reached.
    pub fn gun_kill(&mut self, gun: WeaponKind) -> Option<usize> {
        let before = self.mastery(gun).1;
        *self.mastery.entry(gun.stats().name.to_string()).or_default() += 1;
        Some(self.mastery(gun).1).filter(|&now| now > before)
    }

    pub fn finish_open(&self, gun: WeaponKind, finish: u8) -> bool {
        usize::from(finish) <= self.mastery(gun).1
    }

    /// What still has to happen before this style can be worn.
    pub fn need(&self, part: Part, style: u8) -> Need {
        let need = if style == 0 { Need::Open } else { needs(part)[usize::from(style) - 1] };
        let met = match need {
            Need::Open => true,
            Need::Rank(r) => rank(self.xp).0 >= r,
            Need::Medal(m, n) => self.medals[m as usize] >= n,
            Need::Goals(n) => self.weeklies >= n,
        };
        if met { Need::Open } else { need }
    }

    /// The styles that are open now and were not in `before`.
    pub fn opened(&self, before: &Profile) -> Vec<String> {
        let all = Part::ALL.into_iter().flat_map(|part| (0..part.styles().len() as u8).map(move |style| (part, style)));
        all.filter(|&(part, style)| self.need(part, style) == Need::Open && before.need(part, style) != Need::Open)
            .map(|(part, style)| format!("{} {}", part.name(), part.styles()[usize::from(style)]).to_uppercase())
            .collect()
    }

    /// The next rank that opens something, and what.
    pub fn next_opening(&self) -> Option<(u32, String)> {
        let now = rank(self.xp).0;
        Part::ALL
            .into_iter()
            .flat_map(|part| needs(part).iter().zip(&part.styles()[1..]).filter_map(|(need, name)| if let Need::Rank(r) = need { Some((*r, name.to_uppercase())) } else { None }))
            .filter(|(r, _)| *r > now)
            .min_by_key(|(r, _)| *r)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn unix_seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(target_arch = "wasm32")]
fn unix_seconds() -> u64 {
    (js_sys::Date::now() / 1000.0) as u64
}

fn today() -> u32 {
    (unix_seconds() / DAY_SECONDS) as u32
}

/// The file is written beside the old one and then takes its place, and the one before stays as a spare. So a crash or a
/// full disk never costs more than the last fight.
#[cfg(not(target_arch = "wasm32"))]
mod store {
    use std::path::Path;

    /// The last line of a whole file.
    pub const END: &str = "end";
    const FILE: &str = "profile";

    pub fn read() -> Option<String> {
        read_from(&crate::config_file(FILE)?)
    }

    /// The newest file that is whole. Files from before this had no last line, so those count when nothing better is there.
    pub fn read_from(file: &Path) -> Option<String> {
        let texts: Vec<String> = [file.to_path_buf(), file.with_extension("old")].iter().filter_map(|f| std::fs::read(f).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).collect();
        let whole = |t: &&String| t.lines().last() == Some(END);
        let some = |t: &&String| t.lines().any(|l| l.strip_prefix("xp=").is_some_and(|v| v.trim().parse::<u64>().is_ok()));
        texts.iter().find(whole).or_else(|| texts.iter().find(some)).cloned()
    }

    pub fn write(text: &str) {
        if let Some(file) = crate::config_file(FILE) {
            let _ = write_to(&file, text);
        }
    }

    pub fn write_to(file: &Path, text: &str) -> std::io::Result<()> {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = file.with_extension("new");
        std::fs::write(&new, text)?;
        // A damaged file must not push out the good spare.
        if std::fs::read_to_string(file).is_ok_and(|t| t.lines().last() == Some(END)) {
            std::fs::rename(file, file.with_extension("old"))?;
        }
        std::fs::rename(new, file)
    }
}

#[cfg(target_arch = "wasm32")]
pub mod store {
    pub const END: &str = "end";
    const KEY: &str = "kickback-profile";

    pub fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn read() -> Option<String> {
        storage()?.get_item(KEY).ok()?
    }

    pub fn write(text: &str) {
        if let Some(s) = storage() {
            let _ = s.set_item(KEY, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_has_its_need_and_ranks_take_more_xp_each_time() {
        for part in Part::ALL {
            assert_eq!(needs(part).len() + 1, part.styles().len(), "{}", part.name());
        }
        assert_eq!((rank(0), rank(300), rank(899)), ((1, 0, 300), (2, 0, 600), (2, 599, 600)));
        for date in 0..50 {
            let [a, b, c] = picks(date, WEEKLY.len());
            assert!(a != b && b != c && a != c);
        }
    }

    #[test]
    fn a_career_survives_a_restart_a_broken_file_and_an_old_one() {
        let mut p = Profile { xp: 54_321, best_streak: 9, best_kills: 21, longest: 88, won_on: 20_000, weeklies: 4, ..Profile::default() };
        p.look.parts = [2, 3, 4, 1, 5, 6, 3, 2];
        p.look.finish[WeaponKind::Ak as usize] = 3;
        p.fits[WeaponKind::Rifle as usize] = Mods::SIGHT;
        p.medals[Medal::Avenger as usize] = 7;
        p.totals = Totals { rounds: 40, wins: 22, kills: 300, deaths: 200, headshots: 50, captures: 60, revives: 12, seconds: 9000 };
        p.mastery = HashMap::from([("AK".to_string(), 61)]);
        p.day = Goals { date: 20_001, have: [1, 2, 3] };
        p.week = Goals { date: 2857, have: [4, 5, 6] };
        let folder = std::env::temp_dir().join(format!("kickback-career-{}", std::process::id()));
        let file = folder.join("profile");
        store::write_to(&file, &p.text()).unwrap();
        assert_eq!(Profile::parse(&store::read_from(&file).unwrap()), p);

        let mut later = p.clone();
        later.xp += 100;
        store::write_to(&file, &later.text()).unwrap();
        assert_eq!(Profile::parse(&store::read_from(&file).unwrap()), later);
        for broken in ["", "xp=5", "\u{0}\u{0}\u{0}", &later.text()[..90]] {
            std::fs::write(&file, broken).unwrap();
            assert_eq!(Profile::parse(&store::read_from(&file).unwrap()), p, "the spare takes over");
        }
        store::write_to(&file, &later.text()).unwrap();
        assert_eq!(Profile::parse(&std::fs::read_to_string(file.with_extension("old")).unwrap()), p, "damage never becomes the spare");
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(store::read_from(&file).is_none(), "a new player");

        let old = Profile::parse("xp=900\nbest_streak=3\nmastery=AK:12\nparts=\nday=20000\nwon_on=19999\nprogress=1,0,2\n");
        assert_eq!((old.xp, old.mastery["AK"], old.day.have, old.look), (900, 12, [1, 0, 2], Look::default()));
        let odd = Profile::parse("xp=99999999999999999999\nlook=250,9,x\nmedals=\nfinish=AK:77,Nothing:3\nweek=1\n=\n");
        assert_eq!((odd.xp, odd.look), (0, Look::default()));
    }
}
