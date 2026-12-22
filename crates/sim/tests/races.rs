use tenths_sim::bot::{self, Bot, Style};
use tenths_sim::car::HZ;
use tenths_sim::daily::{self, Date};
use tenths_sim::run::Run;
use tenths_sim::track::Track;
use tenths_sim::{Event, Input, Race, tracks};

fn all() -> impl Iterator<Item = Track> {
    (0..tracks::COUNT).map(tracks::build)
}

#[test]
fn the_auto_driver_finishes_every_track() {
    for track in all() {
        assert_eq!(track.clash(), None, "{} runs into itself", track.name);
        let run = bot::best(&track).unwrap_or_else(|| panic!("nobody finished {}", track.name));
        println!("{}: {}", track.name, run.time);
    }
}

/// Keys only steer fully or not at all. A track that needs more than that is no fun on a keyboard.
#[test]
fn keys_are_enough_for_every_track() {
    for track in all() {
        let mut bot = Bot::new(&track, Style { nerve: 28.0, cut: 0.0 });
        let mut race = Race::new(&track);
        while race.finished.is_none() && race.ticks < 90 * HZ {
            let i = bot.drive(&race);
            // Nobody taps faster than about twelve times a second.
            let steer = if race.ticks % 20 == 0 { (i.steer as i32 / 40).signum() as i8 * 127 } else { last_steer(&race) };
            race.step(Input { steer, gas: i.gas || !race.started, ..i }, &track);
            assert!(!race.events.contains(&Event::Respawn), "fell off {} in block {}", track.name, block(&track, &race));
        }
        assert!(race.finished.is_some(), "did not finish {}", track.name);
    }
}

fn block(track: &Track, race: &Race) -> usize {
    let on = race.inputs.len();
    // Where the car was before it sank.
    let mut again = Race::new(track);
    for &input in &race.inputs[..on - HZ as usize * 2] {
        again.step(input, track);
    }
    track.nodes.iter().min_by(|a, b| a.pos.distance(again.car.pos).total_cmp(&b.pos.distance(again.car.pos))).unwrap().block
}

fn last_steer(race: &Race) -> i8 {
    race.inputs.last().map_or(0, |i| i.steer)
}

#[test]
fn a_run_replays_exactly_after_saving() {
    for track in all() {
        let (run, race) = bot::attempt(&track, Style { nerve: 35.0, cut: 0.6 }).expect("finishes");
        let loaded = Run::from_text(&run.to_text()).expect("reads back");
        assert_eq!(loaded, run);
        let again = loaded.replay(&track).expect("same time");
        assert_eq!(again.car, race.car, "{}", track.name);
        assert_eq!(again.splits, race.splits);

        let mut cheat = run;
        cheat.time -= 1;
        assert!(cheat.replay(&track).is_none(), "a changed time must not count");
    }
}

/// Fails when the driving or a track changes. Then raise RULES, so saved runs from before are dropped, and put the
/// new times here.
#[test]
fn the_rules_have_not_changed() {
    let times: Vec<u32> =
        all().map(|t| bot::attempt(&t, Style { nerve: 35.0, cut: 0.6 }).expect("finishes").0.time).collect();
    let (_, today) = daily::build(Date { year: 2026, month: 12, day: 22 });
    assert_eq!((times, today.time), (vec![0, 0, 0, 0, 0], 0));
}

#[test]
fn a_day_has_one_track_and_every_day_another() {
    let mut names = Vec::new();
    for days in 20_809..20_819 {
        let date = Date::from_days(days);
        let (track, run) = daily::build(date);
        let (again, same) = daily::build(date);
        assert_eq!(run, same, "{}", track.id);
        assert!(track.nodes.iter().zip(&again.nodes).all(|(a, b)| a.pos == b.pos));
        assert!(!names.contains(&run.time), "{} looks like another day", track.id);
        names.push(run.time);
    }
    assert_eq!(Date::from_days(20_809).id(), "daily-2026-12-22");
    assert_eq!(Date::from_days(19_782).id(), "daily-2024-02-29");
}

#[test]
fn falling_off_brings_the_car_back_to_the_last_checkpoint() {
    let track = tracks::build(1);
    let mut bot = Bot::new(&track, Style { nerve: 28.0, cut: 0.0 });
    let mut race = Race::new(&track);
    while race.splits.is_empty() {
        let input = bot.drive(&race);
        race.step(Input { gas: input.gas || !race.started, ..input }, &track);
    }
    let blind = Input { gas: true, ..Input::default() };
    while !race.events.contains(&Event::Respawn) {
        race.step(blind, &track);
        assert!(race.ticks < 60 * HZ);
    }
    let gate = track.gates[0];
    assert!(race.car.pos.distance(gate.pos) < 1.0);
    assert!(race.finished.is_none() && race.splits.len() == 1);
}
