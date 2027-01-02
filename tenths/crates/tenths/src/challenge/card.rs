//! The challenge of a day in a few words: what is different, and your row.

use tenths_sim::challenge::Challenge;

use super::Days;
use crate::garage::NAMES;
use crate::weather::{TIMES, title};

/// "Switchback, shower, dusk, with the Wasp"
pub fn about(challenge: &Challenge) -> String {
    let mut all = vec![challenge.name().to_string()];
    all.extend(challenge.weather.map(|w| title(w).to_lowercase()));
    all.extend(TIMES.iter().find(|t| t.0 == challenge.hour).map(|t| t.1.to_lowercase()));
    all.push(format!("with the {}", NAMES[challenge.car]));
    all.join(", ")
}

/// Everything about the row in a few words.
pub fn row_words(days: &Days) -> String {
    let own = days.book.mark(days.today).own;
    match (days.book.streak(days.today), own) {
        (0, _) => "A medal today starts a row".into(),
        (1, true) => "Won today. Come back tomorrow".into(),
        (long, true) => format!("Won {long} days in a row"),
        (1, false) => "Won yesterday. Keep it going".into(),
        (long, false) => format!("Won {long} days in a row. Keep it going"),
    }
}
