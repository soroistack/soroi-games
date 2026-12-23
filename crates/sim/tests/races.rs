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

/// Keys only steer fully or not at all, and nobody taps faster than about twelve times a second. A clumsy driver may
/// fall off now and then, but has to make it on one of a few tries.
#[test]
fn keys_are_enough_for_every_track() {
    for track in all() {
        let tries = [(28.0, 0.0), (28.0, 0.3), (35.0, 0.0), (35.0, 0.3)];
        assert!(
            tries
                .into_iter()
                .any(|(nerve, cut)| finishes_on_keys(&track, nerve, cut)),
            "{}",
            track.name
        );
    }
}

fn finishes_on_keys(track: &Track, nerve: f64, cut: f64) -> bool {
    let mut bot = Bot::new(track, Style { nerve, cut, slide: 0.0 });
    let mut race = Race::new(track);
    let mut steer = 0;
    while race.finished.is_none() && race.ticks < 90 * HZ && !race.events.contains(&Event::Respawn)
    {
        let i = bot.drive(&race);
        if race.ticks % 20 == 0 {
            steer = (i.steer as i32 / 40).signum() as i8 * 127;
        }
        race.step(
            Input {
                steer,
                gas: i.gas || !race.started,
                ..i
            },
            track,
        );
    }
    race.finished.is_some()
}

#[test]
fn a_run_replays_exactly_after_saving() {
    for track in all() {
        let (run, race) = bot::attempt(
            &track,
            Style {
                nerve: 40.0,
                cut: 0.6,
                slide: 1.3,
            },
        )
        .expect("finishes");
        let loaded = Run::from_text(&run.to_text()).expect("reads back");
        assert_eq!(loaded, run);
        let again = loaded.replay(&track).expect("same time");
        assert_eq!(again.car, race.car, "{}", track.name);
        assert_eq!(again.splits, race.splits);

        let mut cheat = run;
        cheat.time -= 1;
        assert!(
            cheat.replay(&track).is_none(),
            "a changed time must not count"
        );
    }
}

/// Fails when the driving or a track changes. Then raise RULES, so saved runs from before are dropped, and put the
/// new times here.
#[test]
fn the_rules_have_not_changed() {
    let times: Vec<u32> = all()
        .map(|t| {
            bot::attempt(
                &t,
                Style {
                    nerve: 40.0,
                    cut: 0.6,
                    slide: 1.3,
                },
            )
            .expect("finishes")
            .0
            .time
        })
        .collect();
    let (_, today) = daily::build(Date {
        year: 2026,
        month: 12,
        day: 22,
    });
    assert_eq!(
        (times, today.time),
        (vec![17_862, 27_249, 28_205, 26_967, 27_187, 32_894, 36_908, 31_098], 27_703)
    );
}

#[test]
fn a_day_has_one_track_and_every_day_another() {
    let mut names = Vec::new();
    for days in 20_809..20_819 {
        let date = Date::from_days(days);
        let (track, run) = daily::build(date);
        let (again, same) = daily::build(date);
        assert_eq!(run, same, "{}", track.id);
        assert!(
            track
                .nodes
                .iter()
                .zip(&again.nodes)
                .all(|(a, b)| a.pos == b.pos)
        );
        assert!(
            !names.contains(&run.time),
            "{} looks like another day",
            track.id
        );
        names.push(run.time);
    }
    assert_eq!(Date::from_days(20_809).id(), "daily-2026-12-22");
    assert_eq!(Date::from_days(19_782).id(), "daily-2024-02-29");
}

#[test]
fn off_the_road_the_car_drives_on_and_water_or_a_key_brings_it_back() {
    let track = tracks::build(4);
    let mut bot = Bot::new(
        &track,
        Style {
            nerve: 28.0,
            cut: 0.0,
            slide: 0.0,
        },
    );
    let mut race = Race::new(&track);
    while race.splits.is_empty() {
        let input = bot.drive(&race);
        race.step(
            Input {
                gas: input.gas || !race.started,
                ..input
            },
            &track,
        );
    }
    let gate = track.gates[0];
    let blind = Input {
        steer: 127,
        gas: true,
        ..Input::default()
    };
    while race.car.soft() < 1.0 {
        race.step(blind, &track);
        assert!(race.ticks < 60 * HZ);
    }
    race.step(Input { respawn: true, ..blind }, &track);
    assert!(race.car.pos.distance(gate.pos) < 1.0);

    // Out at sea.
    let (lo, size) = track.ground.area();
    let sea = (0..10_000).map(|i| (lo.x + size.x * (i % 100) as f64 / 100.0, lo.y + size.y * (i / 100) as f64 / 100.0));
    let (x, z) = sea.into_iter().find(|(x, z)| track.ground.high(*x, *z) < -4.0).expect("a sea");
    race.car.pos = glam::DVec3::new(x, 0.0, z);
    race.step(blind, &track);
    while !race.events.contains(&Event::Respawn) {
        race.step(blind, &track);
        assert!(race.ticks < 90 * HZ);
    }
    assert!(race.car.pos.distance(gate.pos) < 1.0);
    assert!(race.finished.is_none() && race.splits.len() == 1);
}

/// Hands of a small child on the keys: whatever happens, the car stays whole and can always go on.
#[test]
fn wild_driving_never_breaks_the_car() {
    for track in all() {
        let mut race = Race::new(&track);
        let mut dice = 0x9e37_79b9u32;
        let mut input = Input {
            gas: true,
            ..Input::default()
        };
        for tick in 0..240 * HZ {
            if tick % 40 == 0 {
                dice ^= dice << 13;
                dice ^= dice >> 17;
                dice ^= dice << 5;
                let steer = [-127, 0, 0, 127][(dice & 3) as usize];
                input = Input {
                    steer,
                    gas: dice & 0x1c != 0,
                    brake: dice & 0xe0 == 0,
                    respawn: dice & 0xff00 == 0,
                };
            }
            race.step(input, &track);
            let car = &race.car;
            assert!(
                car.pos.is_finite() && car.rot.is_finite(),
                "{} after {tick}",
                track.name
            );
            assert!(
                car.vel.length() < 140.0,
                "{} m/s on {}",
                car.vel.length(),
                track.name
            );
            assert!(
                car.spin.length() < 40.0,
                "spins at {} on {}",
                car.spin.length(),
                track.name
            );
            assert!(car.pos.y > -8.0, "sank on {}", track.name);
        }
        assert!(race.car.pos.distance(track.start.pos) < 5000.0);
    }
}
