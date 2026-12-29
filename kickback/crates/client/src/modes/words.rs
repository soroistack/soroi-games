//! What the round kinds say: the goal of the player, the big callouts and how a round was decided.

use kickback_sim::{
    Team, World,
    calls::CallKind,
    modes::{self, Mark, Mode, News},
    rules::{self, FOBS},
};

use crate::callout::{Callout, Tone, team_color};
use crate::calls::UNITS_PER_METRE;
use crate::ui::AMBER;

/// What a player calls a trench. The names stay the same all round, whoever holds it.
pub fn trench(w: &World, team: Team, k: usize) -> &'static str {
    ["OUR REAR TRENCH", "OUR FRONT TRENCH", "THEIR FRONT TRENCH", "THEIR REAR TRENCH"][rules::line(w, team, k)]
}

/// The trench can be taken now.
pub fn counts(w: &World, k: usize) -> bool {
    match w.play.mode {
        Mode::Fobs => true,
        Mode::Stages => k == w.play.active as usize,
    }
}

pub fn clock(t: f32) -> String {
    let t = t.max(0.0).ceil() as u32;
    format!("{}:{:02}", t / 60, t % 60)
}

fn inside(w: &World, k: usize, team: Team) -> bool {
    w.soldiers.iter().any(|s| s.alive && s.team == team && rules::fob_at(&w.map, s.pos) == Some(k))
}

/// What a team has to do in this kind of round, in a few words.
pub fn aim(w: &World, team: Option<Team>) -> &'static str {
    let attacks = team.is_none_or(|t| modes::attacks(w, t));
    match w.play.mode {
        Mode::Fobs => "HOLD YOUR TRENCH, TAKE THE NEXT ONE",
        Mode::Stages if attacks => "TAKE THE TRENCHES ONE BY ONE",
        Mode::Stages => "HOLD EACH TRENCH AS LONG AS YOU CAN",
    }
}

/// What the team is at right now, and the trench it is about.
#[derive(Clone, Copy, PartialEq)]
pub enum Now {
    /// The enemy is in a trench of ours.
    Raid(usize),
    /// Our men are on the way to the next trench.
    Go(usize),
    Hold,
}

pub fn now(w: &World, team: Team) -> Now {
    if let Some(k) = (0..FOBS).find(|&k| w.taken[k] == Some(team) && inside(w, k, team.other())) {
        return Now::Raid(k);
    }
    let next = rules::next(w, team);
    let Some(front) = rules::front(w, team) else { return Now::Go(next) };
    let may = w.play.mode == Mode::Fobs || modes::attacks(w, team);
    let away = |k: usize, x: f32| (w.map.fobs[k].x - x).abs();
    let called = w.calls.live.iter().any(|c| c.kind == CallKind::Go && w.soldier(c.from).is_some_and(|s| s.team == team));
    let over = w.soldiers.iter().filter(|s| s.alive && s.team == team && away(next, s.pos.x) < away(front, s.pos.x)).count();
    if may && next != front && (called || over >= 2) { Now::Go(next) } else { Now::Hold }
}

/// The goal of a player of this team right now, and one line more about it.
pub fn goal(w: &World, team: Team) -> (String, String) {
    let beat = || w.play.mark.map(|m| to_win(w, &m));
    let (big, small) = match now(w, team) {
        Now::Raid(k) => (format!("HOLD {}", trench(w, team, k)), "THROW THEM OUT".to_string()),
        Now::Go(k) if inside(w, k, team) => (format!("TAKE {}", trench(w, team, k)), "CLEAR IT AND STAY IN IT".into()),
        Now::Go(k) => (format!("GO! TAKE {}", trench(w, team, k)), "RUN WITH THE OTHERS, FROM COVER TO COVER".into()),
        Now::Hold if w.play.mode == Mode::Fobs || modes::attacks(w, team) => ("HOLD THE LINE".into(), "FIRE FROM COVER. GO WHEN THE WHISTLE BLOWS".into()),
        Now::Hold => ("HOLD THE LINE".into(), "KEEP THEM OUT UNTIL THE CLOCK RUNS OUT".into()),
    };
    (big, beat().filter(|_| modes::attacks(w, team)).unwrap_or(small))
}

fn trenches(n: usize) -> String {
    format!("{n} TRENCH{}", if n == 1 { "" } else { "ES" })
}

/// How far an attack came. The trench it began in does not count.
pub fn far(m: &Mark) -> String {
    match m.count as usize {
        0 | 1 => format!("NO TRENCH, {:.0} M OUT", m.far / UNITS_PER_METRE),
        n => format!("{} IN {}", trenches(n - 1), clock(m.took)),
    }
}

/// What the second attack still has to do.
fn to_win(w: &World, first: &Mark) -> String {
    let n = first.count as usize;
    match first.took - w.play.spent {
        _ if n <= 1 => "TAKE ONE TRENCH TO WIN".into(),
        left if left > 0.0 => format!("TAKE {} IN {} TO WIN", trenches(n - 1), clock(left)),
        _ => format!("TAKE {} TO WIN", trenches(n)),
    }
}

fn held(w: &World, team: Team) -> usize {
    (0..FOBS).filter(|&k| rules::owner(w, k) == Some(team)).count()
}

pub fn won(w: &World, winner: Team) -> String {
    format!("{} WINS THE {}", rules::team_name(w, winner), if rules::match_decided(w) { "MATCH" } else { "ROUND" })
}

/// Why this team won the round.
pub fn reason(w: &World, winner: Team) -> String {
    match w.play.mark {
        Some(first) if w.play.mode.two_legs() => {
            let (first, second) = (far(&first), far(&modes::stages::mark(w)));
            if winner == w.attackers { format!("{second} BEATS {first}") } else { format!("{first} BEATS {second}") }
        }
        _ => match (held(w, winner), held(w, winner.other())) {
            (FOBS, _) => "EVERY TRENCH TAKEN".into(),
            (a, b) if a > b => format!("TIME RAN OUT. TRENCHES {a} : {b}"),
            _ if w.play.overtime => "NOBODY WAS AHEAD IN TRENCHES. MORE KILLS WIN".into(),
            _ => "TIME RAN OUT. THEY HELD MORE GROUND FOR LONGER".into(),
        },
    }
}

/// The banner of the break between the attacks and of the freeze: title, line below and the side it is about.
pub fn banner(w: &World, team: Team) -> Option<(String, String, Team)> {
    if w.play.mode == Mode::Fobs || w.round_over_in > 0.0 {
        return None;
    }
    if w.play.switch_in > 0.0 {
        // The teams change places at the end of the break.
        let next = if team == w.attackers { "NOW YOU DEFEND" } else { "NOW YOU ATTACK" };
        let result = w.play.mark.map_or(String::new(), |m| far(&m));
        let ask = if team == w.attackers { "YOUR ATTACK" } else { "YOU HAVE TO BEAT" };
        return Some((next.into(), format!("{ask}: {result}   IN {:.0}", w.play.switch_in.ceil()), team.other()));
    }
    if w.freeze_left <= 0.0 {
        return None;
    }
    let title = match (w.play.mode.two_legs(), modes::attacks(w, team)) {
        (false, _) => w.play.mode.name().to_string(),
        (true, true) => format!("{}: YOU ATTACK", w.play.mode.name()),
        (true, false) => format!("{}: YOU DEFEND", w.play.mode.name()),
    };
    Some((title, format!("{}   GO IN {:.0}", aim(w, Some(team)), w.freeze_left.ceil()), team))
}

/// The big callout for a piece of news. Good news for one team is bad for the other.
pub fn call(w: &World, mine: Option<Team>, news: News) -> Option<Callout> {
    let attackers = w.attackers;
    let say = |title: String, sub: &str, good_for: Team| {
        let tone = if mine.is_none_or(|t| t == good_for) { Tone::Gain } else { Tone::Loss };
        Some(Callout { title, sub: sub.into(), tone, color: team_color(w, good_for) })
    };
    let alert = |title: String, sub: &str| Some(Callout { title, sub: sub.into(), tone: Tone::Alert, color: AMBER });
    let attacks = mine.is_none_or(|t| t == attackers);
    match news {
        News::StageTaken(k) if k as usize + 1 < FOBS => {
            say("TRENCH TAKEN".into(), if attacks { "HOLD IT, THEN GO FOR THE NEXT ONE" } else { "FALL BACK TO THE NEXT TRENCH" }, attackers)
        }
        News::StageTaken(_) => say("BROKEN THROUGH".into(), "EVERY TRENCH TAKEN", attackers),
        News::Overtime => alert("OVERTIME".into(), if attacks { "DO NOT LEAVE THE TRENCH" } else { "THROW THEM OUT OF THE TRENCH" }),
        News::LegOver => None,
    }
}
