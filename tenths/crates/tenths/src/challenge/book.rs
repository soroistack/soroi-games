//! Your medals in the challenges, one line for each day. It lies next to your best runs there.

use std::collections::BTreeMap;
use std::path::PathBuf;

use bevy::prelude::*;
use tenths_sim::challenge::FIRST;

const HEAD: &str = "tenths challenge 1";

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Mark {
    /// 0 is none, 1 bronze, 2 silver and 3 gold.
    pub medal: u8,
    pub best: Option<u32>,
    pub tries: u32,
    /// A medal was won on the day itself. Only that counts for the row.
    pub own: bool,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Book {
    pub days: BTreeMap<i64, Mark>,
    /// None keeps nothing, for pictures.
    folder: Option<PathBuf>,
}

impl Book {
    pub fn load(folder: Option<PathBuf>) -> Book {
        let read = |name: &str| crate::disk::read_to_string(folder.as_ref()?.join(name)).ok().and_then(|t| Book::read(&t));
        // The one before is there if the game was stopped while it wrote.
        let days = read("book").or_else(|| read("book.old")).unwrap_or_default();
        Book { days, folder }
    }

    fn read(text: &str) -> Option<BTreeMap<i64, Mark>> {
        let mut lines = text.lines();
        lines.next().filter(|l| *l == HEAD)?;
        lines
            .map(|line| {
                let words: Vec<&str> = line.split(' ').collect();
                let [day, medal, best, tries, own] = words[..] else { return None };
                let mark = Mark { medal: medal.parse::<u8>().ok()?.min(3), best: best.parse().ok(), tries: tries.parse().ok()?, own: own == "own" };
                Some((day.parse().ok()?, mark))
            })
            .collect()
    }

    fn write(&self) -> String {
        let line = |(day, m): (&i64, &Mark)| {
            format!("{day} {} {} {} {}\n", m.medal, m.best.map_or("-".into(), |b| b.to_string()), m.tries, if m.own { "own" } else { "later" })
        };
        format!("{HEAD}\n{}", self.days.iter().map(line).collect::<String>())
    }

    /// The old file is there until the new one is whole.
    pub fn save(&self) {
        let Some(folder) = &self.folder else { return };
        let (file, new, old) = (folder.join("book"), folder.join("book.new"), folder.join("book.old"));
        let saved = crate::disk::create_dir_all(folder).and_then(|_| crate::disk::write(&new, self.write())).and_then(|_| {
            if file.exists() {
                crate::disk::rename(&file, old)?;
            }
            crate::disk::rename(new, &file)
        });
        if let Err(e) = saved {
            warn!("could not save the challenges to {}: {e}", file.display());
        }
    }

    pub fn mark(&self, day: i64) -> Mark {
        self.days.get(&day).copied().unwrap_or_default()
    }

    /// Days with a medal, whenever it was won.
    pub fn won(&self) -> usize {
        self.days.values().filter(|m| m.medal > 0).count()
    }

    /// Days in a row up to now. Today does not break it while it is still open.
    pub fn streak(&self, today: i64) -> usize {
        let last = if self.mark(today).own { today } else { today - 1 };
        (FIRST..=last).rev().take_while(|d| self.mark(*d).own).count()
    }

    /// The most days in a row there ever were.
    pub fn longest(&self) -> usize {
        let (mut most, mut long, mut before) = (0, 0, i64::MIN);
        for (day, _) in self.days.iter().filter(|(_, m)| m.own) {
            long = if *day == before.saturating_add(1) { long + 1 } else { 1 };
            before = *day;
            most = most.max(long);
        }
        most
    }

    /// Fills the days before this one, for a picture.
    pub fn pretend(&mut self, today: i64) {
        for day in FIRST.max(today - 40)..today {
            let medal = [3, 2, 0, 1, 3, 2, 2, 3, 1, 3, 2][(day * 7).rem_euclid(11) as usize];
            let best = (medal > 0).then_some(31_000 + (day * 1_237).rem_euclid(9_000) as u32);
            self.days.insert(day, Mark { medal, best, tries: 1 + (day * 5).rem_euclid(17) as u32, own: medal > 0 && day % 9 != 0 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The medals and the row are there after a restart. A medal won later stays, but fills no hole in the row.
    #[test]
    fn the_row_is_kept() {
        let folder = std::env::temp_dir().join(format!("tenths-challenge-{}", std::process::id()));
        let _ = crate::disk::remove_dir_all(&folder);
        let mut book = Book::load(Some(folder.clone()));
        let won = |own| Mark { medal: 2, best: Some(31_234), tries: 4, own };
        for (day, own) in [(0, true), (1, true), (2, true), (3, false), (4, true), (5, true)] {
            book.days.insert(FIRST + day, won(own));
        }
        book.days.insert(FIRST + 6, Mark { tries: 2, ..default() });
        book.save();
        let book = Book::load(Some(folder.clone()));
        assert_eq!((book.won(), book.longest()), (6, 3));
        assert_eq!([5, 6, 7].map(|d| book.streak(FIRST + d)), [2, 2, 0]);
        assert_eq!(book.mark(FIRST + 6), Mark { tries: 2, ..default() });
        crate::disk::remove_dir_all(&folder).unwrap();
    }
}
