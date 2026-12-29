//! The best result of each station, one on each line, and whether the first battle was fought. A line that makes no sense
//! is skipped. It is written to a second file first, so a crash never leaves half a save.

use bevy::prelude::*;
use kickback_sim::drill::{COUNT, Kind, STATIONS};

#[derive(Resource, Clone, PartialEq, Debug, Default)]
pub struct Medals {
    pub best: [Option<f32>; COUNT],
    pub battle: bool,
    /// The last run beat the best one before it.
    pub record: bool,
}

const FILE: &str = "training";
/// The number of each station in the file. The two between came out of the game.
const NUMBERS: [usize; COUNT] = [0, 1, 2, 3, 4, 5, 8];
/// Ends every line. A line without it was cut short, and its number may be wrong.
const END: &str = "end";

impl Medals {
    pub fn load() -> Medals {
        Medals::parse(&crate::config_file(FILE).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default())
    }

    /// Medals that cannot be written are only gone after this game.
    pub fn save(&self) {
        let Some(file) = crate::config_file(FILE) else { return };
        let new = file.with_extension("new");
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&new, self.text()).and_then(|()| std::fs::rename(&new, &file));
    }

    pub fn won(&mut self, stage: usize, result: f32) {
        let old = self.best[stage];
        self.record = old.is_none_or(|o| if STATIONS[stage].kind == Kind::Range { result > o } else { result < o });
        if self.record {
            self.best[stage] = Some(result);
            self.save();
        }
    }

    /// The first station without a medal.
    pub fn next(&self) -> usize {
        self.best.iter().position(Option::is_none).unwrap_or(0)
    }

    fn text(&self) -> String {
        let rows = self.best.iter().enumerate().filter_map(|(k, b)| Some(format!("station {} {:.2} {END}\n", NUMBERS[k], (*b)?)));
        rows.chain(self.battle.then(|| format!("battle 1 1 {END}\n"))).collect()
    }

    fn parse(text: &str) -> Medals {
        let mut medals = Medals::default();
        for line in text.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[..] {
                ["station", k, result, END] => {
                    if let Ok(k) = k.parse::<usize>()
                        && let Some(k) = NUMBERS.iter().position(|&n| n == k)
                        && let Ok(result) = result.parse::<f32>()
                        && result.is_finite()
                    {
                        medals.best[k] = Some(result);
                    }
                }
                ["battle", _, _, END] => medals.battle = true,
                _ => {}
            }
        }
        medals
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_medals_come_back_and_a_cut_line_is_skipped() {
        let mut medals = Medals { battle: true, ..default() };
        (medals.best[0], medals.best[6]) = (Some(11.25), Some(14.0));
        assert_eq!(Medals::parse(&medals.text()), medals);
        assert_eq!(Medals::parse("station 0 11.25 end\nstation 8 1").best[6], None);
        assert_eq!(Medals::parse("station 6 20 end\nstation 7 30 end\nstation 8 14 end").best, [None, None, None, None, None, None, Some(14.0)]);
    }
}
