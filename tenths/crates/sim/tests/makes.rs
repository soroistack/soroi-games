//! The four cars that drive in their own way.

use tenths_sim::make::Make;
use tenths_sim::{bot, tracks};

/// Every car gets to the end of every track, times differ, and a run counts only for the car that drove it.
#[test]
fn every_car_finishes_and_runs_belong_to_one_car() {
    std::thread::scope(|all| {
        for i in 0..tracks::COUNT {
            all.spawn(move || {
                let track = tracks::build(i);
                let usual = bot::best(&track).expect("finishes");
                let mut line = format!("{:<14} {}", track.name, usual.time);
                for make in &Make::ALL[1..] {
                    let own = track.for_make(*make);
                    let run = bot::best(&own).unwrap_or_else(|| panic!("{make:?} never finished {}", track.name));
                    assert!(run.replay(&own).is_some());
                    assert!(run.replay(&track).is_none() && usual.replay(&own).is_none(), "a run belongs to its car");
                    line += &format!("  {make:?} {} ({:+})", run.time, run.time as i64 - usual.time as i64);
                }
                println!("{line}");
            });
        }
    });
}
