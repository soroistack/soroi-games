//! Races in other weather.

use tenths_sim::bot;
use tenths_sim::tracks;
use tenths_sim::weather::Weather;

#[test]
fn a_wet_race_is_slower_and_replays_the_same() {
    let dry = tracks::build(0);
    let usual = bot::best(&dry).expect("finishes");
    for weather in Weather::ALL {
        let track = dry.in_weather(weather);
        let run = bot::best(&track).unwrap_or_else(|| panic!("finishes in {weather:?}"));
        println!("{weather:?} {} against {}", run.time, usual.time);
        assert!(run.replay(&track).is_some());
        assert_eq!(run.replay(&dry).is_none(), weather.is_felt(), "a run belongs to its weather if the car feels it");
        match weather {
            Weather::Clear | Weather::Clouds | Weather::Fog => assert_eq!(run.time, usual.time),
            Weather::Rain | Weather::Storm | Weather::Snow => assert!(run.time > usual.time + 1000),
            _ => {}
        }
    }
}
