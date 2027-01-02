//! A finished run as text: the track, the time and every input. Driving the inputs again gives the same run, so
//! this is both the replay and the ghost.

use serde::{Deserialize, Serialize};
use std::fmt::Write;

use crate::track::Track;
use crate::{Input, RULES, Race};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub track: String,
    pub time: u32,
    pub inputs: Vec<Input>,
}

impl Run {
    pub fn to_text(&self) -> String {
        let mut out = format!("tenths {RULES}\n{}\n{}\n", self.track, self.time);
        for same in self.inputs.chunk_by(|a, b| a == b) {
            let i = same[0];
            let keys = i.gas as u8 | (i.brake as u8) << 1 | (i.respawn as u8) << 2;
            writeln!(out, "{} {} {}", same.len(), i.steer, keys).unwrap();
        }
        out
    }

    pub fn from_text(text: &str) -> Option<Run> {
        let mut lines = text.lines();
        if lines.next()? != format!("tenths {RULES}") {
            return None;
        }
        let track = lines.next()?.to_string();
        let time = lines.next()?.parse().ok()?;
        let mut inputs = Vec::new();
        for line in lines {
            let mut parts = line.split(' ');
            let count: usize = parts.next()?.parse().ok()?;
            let steer = parts.next()?.parse().ok()?;
            let keys: u8 = parts.next()?.parse().ok()?;
            let input = Input {
                steer,
                gas: keys & 1 != 0,
                brake: keys & 2 != 0,
                respawn: keys & 4 != 0,
            };
            // An hour of driving: more than that is a broken file.
            if inputs.len() + count > 3600 * crate::car::HZ as usize {
                return None;
            }
            inputs.extend(std::iter::repeat_n(input, count));
        }
        Some(Run {
            track,
            time,
            inputs,
        })
    }

    /// Drives the run again. None when it does not end at the time it claims.
    pub fn replay(&self, track: &Track) -> Option<Race> {
        let mut race = Race::new(track);
        for &input in &self.inputs {
            race.step(input, track);
        }
        (self.track == track.id && race.finished == Some(self.time)).then_some(race)
    }
}
