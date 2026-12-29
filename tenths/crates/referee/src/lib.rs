//! Drives runs again on the web server, so a time on the leaderboards is a time that somebody drove.
//! Built with `cargo build --release --target wasm32-unknown-unknown -p tenths-referee`.

use std::cell::RefCell;

use tenths_sim::car::HZ;
use tenths_sim::daily::{self, Date};
use tenths_sim::run::Run;
use tenths_sim::track::Track;
use tenths_sim::{RULES, tracks};

const BROKEN: i32 = -1;
const NO_TRACK: i32 = -2;
const NOT_DRIVEN: i32 = -3;
const LONGEST: usize = 600 * HZ as usize;

thread_local! {
    static TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static LAST: RefCell<Option<Track>> = const { RefCell::new(None) };
}

#[unsafe(no_mangle)]
pub extern "C" fn rules() -> u32 {
    RULES
}

/// Makes room for a text and says where to write it.
#[unsafe(no_mangle)]
pub extern "C" fn room(len: usize) -> *mut u8 {
    TEXT.with_borrow_mut(|t| {
        *t = vec![0; len];
        t.as_mut_ptr()
    })
}

/// The time of the run in the text in milliseconds, or a number below 0. `today` counts days since 1970: tracks of the
/// day after it do not count.
#[unsafe(no_mangle)]
pub extern "C" fn judge(today: i32) -> i32 {
    TEXT.with_borrow(|text| check(std::str::from_utf8(text).unwrap_or(""), today as i64))
}

pub fn check(text: &str, today: i64) -> i32 {
    let Some(run) = Run::from_text(text).filter(|r| r.inputs.len() <= LONGEST) else { return BROKEN };
    LAST.with_borrow_mut(|last| {
        if last.as_ref().is_none_or(|t| t.id != run.track) {
            *last = find(&run.track, today);
        }
        let Some(track) = last else { return NO_TRACK };
        run.replay(track).map_or(NOT_DRIVEN, |_| run.time as i32)
    })
}

fn find(id: &str, today: i64) -> Option<Track> {
    if let Some(i) = (0..tracks::COUNT).find(|i| tracks::id(*i) == id) {
        return Some(tracks::build(i));
    }
    // Yesterday's race may still be on its way, and tomorrow has begun in the east.
    let day = (today - 2..=today + 1).map(Date::from_days).find(|d| d.id() == id)?;
    Some(daily::build(day).0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tenths_sim::bot;

    #[test]
    fn only_driven_times_count() {
        let mut run = bot::best(&tracks::build(0)).unwrap();
        assert_eq!(check(&run.to_text(), 20_812), run.time as i32);
        run.time -= 1;
        assert_eq!(check(&run.to_text(), 20_812), NOT_DRIVEN);
        run.track = "daily-2027-05-01".into();
        assert_eq!(check(&run.to_text(), 20_812), NO_TRACK);
        assert_eq!(check("tenths 1", 20_812), BROKEN);
    }
}
