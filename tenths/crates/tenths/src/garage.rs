//! The car you picked. It is kept on disk next to your best runs.

use bevy::prelude::*;

use crate::library::folder;

pub const CARS: usize = 4;
pub const NAMES: [&str; CARS] = ["Swift", "Needle", "Badger", "Heron"];

#[derive(Resource, Default)]
pub struct Garage {
    pub car: usize,
}

impl Garage {
    pub fn load() -> Garage {
        let saved = folder().and_then(|f| std::fs::read_to_string(f.join("car")).ok());
        Garage { car: saved.and_then(|s| NAMES.iter().position(|n| *n == s.trim())).unwrap_or(0) }
    }

    pub fn pick(&mut self, car: usize) {
        self.car = car % CARS;
        let Some(folder) = folder() else { return };
        if let Err(e) = std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(folder.join("car"), NAMES[self.car])) {
            warn!("could not save the car: {e}");
        }
    }
}
