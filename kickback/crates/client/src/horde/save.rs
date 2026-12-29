//! The best night for each number of players, one on each line. A line that makes no sense is skipped, so an old, a newer
//! or a damaged file still loads. It is written to a second file first, so a crash never leaves half a save.

use std::path::Path;

use bevy::prelude::*;
use kickback_sim::horde::{PLAYERS, WAVES};

/// How one night went.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Night {
    pub won: bool,
    /// Waves held.
    pub waves: u32,
    pub score: u32,
    pub seconds: f32,
}

impl Night {
    pub fn beats(&self, old: &Night) -> bool {
        (self.won, self.waves, self.score) > (old.won, old.waves, old.score)
    }
}

/// Indexed by the number of players, bots not counted, less one.
#[derive(Resource, Clone, PartialEq, Debug, Default)]
pub struct Best(pub [Option<Night>; PLAYERS]);

const FILE: &str = "farm";
/// Ends every line. A line without it was cut short, and its last number may be wrong.
const END: &str = "end";

impl Best {
    pub fn load() -> Best {
        Best::parse(&crate::config_file(FILE).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default())
    }

    /// A best night that cannot be written is only gone after this game.
    pub fn save(&self) {
        if let Some(file) = crate::config_file(FILE) {
            let _ = self.write(&file);
        }
    }

    fn write(&self, file: &Path) -> std::io::Result<()> {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = file.with_extension("new");
        std::fs::write(&new, self.text())?;
        std::fs::rename(new, file)
    }

    fn text(&self) -> String {
        let nights = self.0.iter().enumerate().filter_map(|(k, n)| Some((k + 1, (*n)?)));
        nights.map(|(humans, n)| format!("night {humans} {} {} {} {:.1} {END}\n", n.won as u8, n.waves, n.score, n.seconds)).collect()
    }

    fn parse(text: &str) -> Best {
        let mut best = Best::default();
        for (humans, night) in text.lines().filter_map(line) {
            best.0[humans - 1] = Some(night);
        }
        best
    }
}

fn line(line: &str) -> Option<(usize, Night)> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let ["night", humans, won, waves, score, seconds, END] = words[..] else { return None };
    let humans = humans.parse().ok().filter(|h: &usize| (1..=PLAYERS).contains(h))?;
    let night = Night {
        won: won == "1",
        waves: waves.parse().ok().filter(|w: &u32| *w <= WAVES)?,
        score: score.parse().ok()?,
        seconds: seconds.parse().ok().filter(|s: &f32| s.is_finite())?,
    };
    Some((humans, night))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_nights_come_back_whole_and_a_cut_file_keeps_the_rest() {
        let alone = Night { won: false, waves: 5, score: 1240, seconds: 512.5 };
        let three = Night { won: true, waves: WAVES, score: 8800, seconds: 903.0 };
        let best = Best([Some(alone), None, Some(three), None, None, None, None, None]);
        let folder = std::env::temp_dir().join(format!("kickback-farm-{}", std::process::id()));
        let file = folder.join(FILE);
        best.write(&file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_dir_all(folder).unwrap();
        assert_eq!(Best::parse(&text), best);

        assert_eq!(Best::parse(""), Best::default(), "a player from before the farm");
        let cut = &text[..text.len() - 7];
        assert_eq!(Best::parse(cut), Best([Some(alone), None, None, None, None, None, None, None]), "the last number is cut off");
        let odd = "night 0 1 8 1 1.0 end\nnight 9 1 8 1 1.0 end\nnight 2 1 99 1 1.0 end\nnight 2 1 8 1 nan end\n\u{0}\u{1}\nsomething new 5\n";
        assert_eq!(Best::parse(odd), Best::default());
    }
}
