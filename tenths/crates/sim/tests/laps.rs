use tenths_sim::bot::{self, Verdict};
use tenths_sim::{Event, Input, Race, lap_times, tracks};

#[test]
fn a_circuit_goes_around_with_laps() {
    let track = tracks::build(tracks::CIRCUITS);
    let (first, last) = (track.nodes[0], *track.nodes.last().unwrap());
    assert_eq!((track.laps, first.pos, first.fwd, first.half), (3, last.pos, last.fwd, last.half));
    let Some(Verdict::Fine(run)) = bot::check(&track, || true) else { panic!("nobody gets around") };
    let mut race = Race::new(&track);
    let mut laps = Vec::new();
    for &input in &run.inputs {
        race.step(input, &track);
        laps.extend(race.events.iter().filter_map(|e| if let Event::Lap(n, time) = e { Some((*n, *time)) } else { None }));
    }
    let times = lap_times(&race.splits, track.gates.len());
    assert_eq!((times.len(), times.iter().sum::<u32>()), (3, run.time));
    assert_eq!(laps, vec![(0, times[0]), (1, times[1])]);
}

/// Going to and fro over the line is no lap.
#[test]
fn a_lap_needs_every_checkpoint() {
    let track = tracks::build(tracks::CIRCUITS);
    let mut race = Race::new(&track);
    for i in 0..4000 {
        let back = i / 400 % 2 == 1;
        race.step(Input { gas: !back, brake: back, ..Input::default() }, &track);
    }
    assert!(race.finished.is_none() && race.splits.is_empty());
}
