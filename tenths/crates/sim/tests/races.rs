use tenths_sim::bot::{self, Bot, Style};
use tenths_sim::car::HZ;
use tenths_sim::daily::{self, Date};
use tenths_sim::ground::Land;
use tenths_sim::make::Make;
use tenths_sim::run::Run;
use tenths_sim::track::{Block, Plan, Track};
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
/// fall off or stand against a wall now and then and go back to the checkpoint three times, but has to make it on one
/// of a few tries.
#[test]
fn keys_are_enough_for_every_track() {
    for track in all() {
        let tries = [(28.0, 0.0), (28.0, 0.3), (35.0, 0.0), (35.0, 0.3)];
        let made: Vec<bool> = tries.into_iter().map(|(nerve, cut)| finishes_on_keys(&track, nerve, cut)).collect();
        println!("{}: {made:?}", track.name);
        assert!(made.contains(&true), "{}", track.name);
    }
}

fn finishes_on_keys(track: &Track, nerve: f64, cut: f64) -> bool {
    let mut bot = Bot::new(track, Style { nerve, cut, slide: 0.0 });
    let mut race = Race::new(track);
    let (mut steer, mut stands, mut back) = (0, 0, 0);
    while race.finished.is_none() && race.ticks < 90 * HZ * track.laps.max(1) as u32 && back < 4 {
        stands = if race.started && race.car.vel.length() < 4.0 { stands + 1 } else { 0 };
        back += race.events.contains(&Event::Respawn) as u32;
        let i = bot.drive(&race);
        if race.ticks % 20 == 0 {
            steer = (i.steer as i32 / 40).signum() as i8 * 127;
        }
        race.step(
            Input {
                steer,
                gas: i.gas || !race.started,
                respawn: stands > 2 * HZ,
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
        let run = bot::best(&track).expect("finishes");
        let race = run.replay(&track).expect("same time");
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
    // Every bit of every place counts: a last digit that rounds the other way can end in a wall seconds later.
    let mut path = 0u64;
    let times: Vec<u32> = all()
        .take(8)
        .map(|t| {
            let style = Style { nerve: 32.0, cut: 0.6, slide: 1.3 };
            let run = bot::attempt(&t, style).expect("finishes").0;
            let mut race = Race::new(&t);
            for input in &run.inputs {
                race.step(*input, &t);
                for v in race.car.pos.to_array() {
                    path = (path.rotate_left(5) ^ v.to_bits()).wrapping_mul(0x100_0000_01b3);
                }
            }
            run.time
        })
        .collect();
    let (_, today) = daily::build(Date {
        year: 2026,
        month: 12,
        day: 22,
    });
    assert_eq!(
        (times, today.time, path),
        (vec![49_689, 56_190, 52_505, 57_746, 54_988, 58_568, 62_133, 61_238], 45_904, 16937501189436431979)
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

    while race.slow_left() > 0 {
        race.step(Input::default(), &track);
    }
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
            // A fast fall into the clouds goes a little under them before the rescue.
            assert!(car.pos.y > -16.0, "sank on {}", track.name);
        }
        assert!(race.car.pos.distance(track.start.pos) < 5000.0);
    }
}

/// Slides through this many degrees, lets go of everything but the gas, and says how much further the car turned.
fn turned_after_letting_go(track: &Track, entry: f64, brake: f64, flick: f64) -> f64 {
    let mut car = Race::new(track).car;
    car.pos.z = -300.0;
    car.vel = car.fwd() * entry;
    let home = car.pos;
    let (mut turned, mut last, mut free) = (0.0, car.vel, None);
    for tick in 0..6 * HZ {
        let at = tick as f64 / HZ as f64;
        let steer = if free.is_some() { 0 } else if at < flick { -127 } else { 127 };
        car.step(Input { steer, gas: true, brake: (flick..flick + brake).contains(&at), respawn: false }, track);
        (car.pos.x, car.pos.z) = (home.x, home.z);
        turned += last.cross(car.vel).y.atan2(last.dot(car.vel)).to_degrees();
        last = car.vel;
        if free.is_none() && -turned > 75.0 {
            assert!(car.drift > 0.9, "it slides at {entry} m/s");
            free = Some((tick, -turned));
        }
        if let Some((from, was)) = free
            && tick > from + 2 * HZ
        {
            assert!(car.drift == 0.0 && car.vel.length() > entry * 0.9, "it grips and has kept its speed: {:.1} of {entry}", car.vel.length());
            return -turned - was;
        }
    }
    panic!("never got around");
}

#[test]
fn a_slide_ends_with_the_steering() {
    let track = Track::build(Plan { id: "plate", name: "Plate", seed: 0, land: Land::Coast, rails: false, high: 12.0, blocks: &[Block::Straight(1500.0)], laps: 0 });
    for (entry, brake, flick) in [(30.0, 0.2, 0.0), (45.0, 0.2, 0.0), (45.0, 0.6, 0.0), (60.0, 0.4, 0.0), (45.0, 0.3, 0.35)] {
        let more = turned_after_letting_go(&track, entry, brake, flick);
        assert!(more.abs() < 15.0, "{entry} m/s, brake {brake} s, flick {flick} s: {more:.1} degrees further");
    }
}

/// Letting go of a slide or steering against it ends it. It never swings over into one to the other side.
#[test]
fn a_slide_stays_on_its_side() {
    let track = Track::build(Plan { id: "plate", name: "Plate", seed: 0, land: Land::Coast, rails: false, high: 12.0, blocks: &[Block::Straight(1500.0)], laps: 0 });
    let start = Race::new(&track).car;
    for make in Make::ALL {
        for entry in [30.0, 45.0, 60.0] {
            for (after, long) in [(0, 1.2), (-127, 1.2), (0, 0.5), (-127, 0.5)] {
                let mut car = start.clone();
                car.make = make;
                car.pos.z = -300.0;
                car.vel = car.fwd() * entry;
                let home = car.pos;
                // A gripping car leans on its tyres a little in every corner.
                let mut grips = car.clone();
                for _ in 0..HZ {
                    grips.step(Input { steer: -127, gas: true, brake: false, respawn: false }, &track);
                    (grips.pos.x, grips.pos.z) = (home.x, home.z);
                }
                let usual = if after == 0 { 0.0 } else { -grips.slip().to_degrees() };
                let (mut past, mut deep, mut over) = (0.0f64, 0.0f64, None);
                for tick in 0..5 * HZ {
                    let at = tick as f64 / HZ as f64;
                    let free = at >= long;
                    car.step(Input { steer: if free { after } else { 127 }, gas: true, brake: at < 0.3, respawn: false }, &track);
                    (car.pos.x, car.pos.z) = (home.x, home.z);
                    let slip = car.slip().to_degrees();
                    deep = deep.max(slip);
                    if free && over.is_none() {
                        past = past.max(-slip);
                        if car.drift == 0.0 {
                            over = Some(at - long);
                        }
                    }
                    if let Some(o) = over {
                        if at - long < o + 0.4 { past = past.max(-slip); }
                        assert!(car.drift == 0.0, "{make:?} at {entry} m/s slides again after {after}");
                    }
                }
                assert!(deep > 15.0 && over.is_some() && past < usual + 2.0, "{make:?} at {entry} m/s: {past:.1} degrees to the other side");
            }
            // The other way needs the brake again.
            let mut car = start.clone();
            car.make = make;
            car.pos.z = -300.0;
            car.vel = car.fwd() * entry;
            let home = car.pos;
            for steer in [127, -127] {
                for tick in 0..HZ {
                    let brake = (tick as f64) < 0.3 * HZ as f64;
                    car.step(Input { steer, gas: true, brake, respawn: false }, &track);
                    (car.pos.x, car.pos.z) = (home.x, home.z);
                }
                assert!(car.drift > 0.9 && car.slip().to_degrees() * steer as f64 > 10.0 * 127.0, "{make:?} at {entry} m/s slides to both sides");
            }
        }
    }
}
