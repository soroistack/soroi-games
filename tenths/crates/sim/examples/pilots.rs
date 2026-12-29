//! Drives every track with the auto driver and writes the best runs to one file, so the game has them at once. The same
//! in every weather that the car feels.
//! `cargo run --release --example pilots -- ../tenths/assets/pilots.runs`, after every change of the rules or a track.

use std::sync::Mutex;

use tenths_sim::weather::Weather;
use tenths_sim::{bot, tracks};

fn main() {
    let file = std::env::args().nth(1).expect("a file");
    let runs = Mutex::new(vec![String::new(); tracks::COUNT * 6]);
    let next = Mutex::new(0..tracks::COUNT);
    std::thread::scope(|all| {
        for _ in 0..6 {
            all.spawn(|| {
                while let Some(i) = { next.lock().unwrap().next() } {
                    let usual = tracks::build(i);
                    let others = Weather::ALL.into_iter().filter(|w| w.is_felt()).map(|w| usual.in_weather(w));
                    for (k, track) in std::iter::once(usual.clone()).chain(others).enumerate() {
                        match bot::best(&track) {
                            Some(run) => runs.lock().unwrap()[k * tracks::COUNT + i] = run.to_text(),
                            None => assert!(k > 0, "the auto driver finishes every track"),
                        }
                    }
                }
            });
        }
    });
    let runs = runs.into_inner().unwrap();
    std::fs::write(file, runs.into_iter().filter(|r| !r.is_empty()).collect::<Vec<_>>().join("#\n")).unwrap();
}
