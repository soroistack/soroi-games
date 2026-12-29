//! How a car can look, and what you have to do for each look. Looks never change how a car drives.

use bevy::prelude::*;
use bevy::render::render_resource::ShaderType;

use crate::car_model::{form, open, wheel::WHEELS};
use crate::garage::CARS;
use crate::library::{Library, Medal, TRACKS};

/// Things to do once, on any track.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Feat {
    /// Fly for this long in one jump.
    Fly,
    /// Drive this fast.
    Fast,
    /// Finish without touching a wall.
    Clean,
    /// Hold one slide for this long.
    Slide,
    /// Finish the track of the day.
    Daily,
}

pub const FLY: f32 = 2.0;
pub const FAST: f32 = 300.0;
pub const SLIDE: f32 = 3.0;

impl Feat {
    pub fn bit(self) -> u32 {
        1 << self as u32
    }
}

/// What a look costs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Need {
    Free,
    /// A medal like this or better on so many tracks.
    Medals(Medal, usize),
    Feat(Feat),
    /// A medal in the challenge of so many days, and of so many days in a row.
    Days(usize),
    Streak(usize),
}
use Need::*;

/// What you have done so far.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Done {
    /// Tracks with bronze or better, silver or better, and so on.
    pub medals: [usize; 4],
    pub feats: u32,
    /// Challenges with a medal, and the most days in a row.
    pub days: usize,
    pub streak: usize,
}

impl Done {
    /// None while the tracks are still loading.
    pub fn count(library: &Library, days: Option<&crate::challenge::Days>, feats: u32) -> Option<Done> {
        let mut medals = [0; 4];
        for entry in &library.entries[1..TRACKS] {
            let entry = entry.as_ref()?;
            if let Some(medal) = entry.best.as_ref().and_then(|b| entry.medal(b.run.time)) {
                medals[..=medal as usize].iter_mut().for_each(|m| *m += 1);
            }
        }
        let (days, streak) = days.map_or((0, 0), |d| (d.book.won(), d.book.longest()));
        Some(Done { medals, feats, days, streak })
    }
}

impl Need {
    pub fn met(self, done: &Done) -> bool {
        match self {
            Free => true,
            Medals(medal, count) => done.medals[medal as usize] >= count,
            Feat(feat) => done.feats & feat.bit() != 0,
            Days(count) => done.days >= count,
            Streak(count) => done.streak >= count,
        }
    }

    pub fn words(self, done: &Done) -> String {
        match self {
            Free => String::new(),
            Medals(medal, count) => {
                let left = count - done.medals[medal as usize].min(count);
                let more = if left < count { " more" } else { "" };
                format!("{medal:?} on {left}{more} {}", if left == 1 { "track" } else { "tracks" })
            }
            Feat(Feat::Fly) => format!("Fly for {FLY} seconds"),
            Feat(Feat::Fast) => format!("Reach {FAST} km/h"),
            Feat(Feat::Clean) => "Finish without touching a wall".into(),
            Feat(Feat::Slide) => format!("Hold a slide for {SLIDE} seconds"),
            Feat(Feat::Daily) => "Finish the track of the day".into(),
            Days(1) => "Win a medal in a challenge of the day".into(),
            Days(count) => format!("Medals in {count} challenges, you have {}", done.days),
            Streak(count) => format!("Win the challenge {count} days in a row, your best is {}", done.streak),
        }
    }
}

const fn c(r: f32, g: f32, b: f32) -> LinearRgba {
    LinearRgba::rgb(r, g, b)
}

pub const COLORS: [(&str, LinearRgba, Need); 31] = [
    ("Lingonberry", c(0.52, 0.014, 0.012), Free),
    ("Chalk", c(0.80, 0.77, 0.70), Free),
    ("Ink", c(0.012, 0.013, 0.017), Free),
    ("Deep sea", c(0.010, 0.085, 0.42), Free),
    ("Amber", c(0.80, 0.33, 0.012), Free),
    ("Juniper", c(0.012, 0.115, 0.052), Free),
    ("Fog", c(0.30, 0.33, 0.36), Free),
    ("Rust", c(0.36, 0.080, 0.022), Free),
    ("Glacier", c(0.33, 0.68, 0.80), Medals(Medal::Bronze, 1)),
    ("Rapeseed", c(0.86, 0.62, 0.012), Medals(Medal::Bronze, 3)),
    ("Rowan", c(0.88, 0.130, 0.022), Medals(Medal::Bronze, 5)),
    ("Bog", c(0.075, 0.070, 0.022), Medals(Medal::Silver, 2)),
    ("Cornflower", c(0.060, 0.120, 0.78), Medals(Medal::Silver, 4)),
    ("Spruce tip", c(0.32, 0.60, 0.030), Medals(Medal::Silver, 6)),
    ("Plum", c(0.115, 0.008, 0.075), Medals(Medal::Gold, 1)),
    ("Sea glass", c(0.030, 0.40, 0.34), Medals(Medal::Gold, 3)),
    ("Willowherb", c(0.72, 0.050, 0.24), Medals(Medal::Gold, 5)),
    ("Sand", c(0.55, 0.40, 0.24), Feat(Feat::Slide)),
    ("Copper", c(0.60, 0.215, 0.090), Medals(Medal::Gold, 7)),
    ("Night", c(0.007, 0.012, 0.050), Medals(Medal::Apex, 1)),
    ("Thrift", c(0.52, 0.20, 0.56), Medals(Medal::Bronze, 8)),
    ("Storm", c(0.045, 0.085, 0.125), Medals(Medal::Silver, 8)),
    ("Moss", c(0.165, 0.215, 0.020), Medals(Medal::Gold, 9)),
    ("Lava", c(0.95, 0.085, 0.004), Medals(Medal::Apex, 4)),
    ("Raincoat", c(0.95, 0.52, 0.004), Medals(Medal::Silver, 10)),
    ("Bubble gum", c(0.92, 0.17, 0.36), Medals(Medal::Bronze, 10)),
    ("Frost", c(0.60, 0.74, 0.84), Days(1)),
    ("Candlelight", c(0.93, 0.44, 0.13), Days(5)),
    ("Blackcurrant", c(0.055, 0.006, 0.030), Days(15)),
    ("Northern lights", c(0.045, 0.84, 0.40), Streak(3)),
    ("Juniper berry", c(0.050, 0.070, 0.23), Streak(7)),
];

pub const FINISHES: [(&str, Need); 6] = [
    ("Gloss", Free),
    ("Metal", Free),
    ("Matte", Medals(Medal::Bronze, 2)),
    ("Pearl", Medals(Medal::Silver, 3)),
    ("Candy", Medals(Medal::Gold, 2)),
    ("Polished", Medals(Medal::Apex, 2)),
];

pub const PATTERNS: [(&str, Need); 15] = [
    ("Plain", Free),
    ("Stripes", Free),
    ("Waist", Free),
    ("Sash", Free),
    ("Arrows", Medals(Medal::Bronze, 4)),
    ("Dots", Medals(Medal::Silver, 1)),
    ("Broken ice", Feat(Feat::Fly)),
    ("Contours", Medals(Medal::Silver, 5)),
    ("Flag", Feat(Feat::Clean)),
    ("Mittens", Feat(Feat::Daily)),
    ("Bolt", Feat(Feat::Fast)),
    ("Jumper", Medals(Medal::Bronze, 12)),
    ("Skid marks", Medals(Medal::Silver, 9)),
    ("Waves", Medals(Medal::Gold, 8)),
    ("Embers", Medals(Medal::Apex, 3)),
];

pub const RIMS: [(&str, Need); WHEELS] = [
    ("Ten pairs", Free),
    ("Forks", Free),
    ("Gravel", Free),
    ("Wire", Free),
    ("Knives", Medals(Medal::Bronze, 6)),
    ("Turbine", Medals(Medal::Silver, 5)),
    ("Dish", Medals(Medal::Gold, 4)),
    ("Snowflake", Medals(Medal::Gold, 6)),
];

pub const METALS: [(&str, LinearRgba, Need); 9] = [
    ("Silver", c(0.62, 0.61, 0.59), Free),
    ("Black", c(0.030, 0.030, 0.033), Free),
    ("White", c(0.78, 0.77, 0.73), Free),
    ("Brass", c(0.56, 0.35, 0.10), Medals(Medal::Bronze, 3)),
    ("Red", c(0.55, 0.016, 0.012), Medals(Medal::Silver, 2)),
    ("Bronze", c(0.30, 0.150, 0.060), Medals(Medal::Silver, 4)),
    ("Blue", c(0.020, 0.13, 0.58), Medals(Medal::Gold, 2)),
    ("Rose", c(0.75, 0.34, 0.25), Medals(Medal::Apex, 3)),
    ("Gold", c(0.88, 0.50, 0.075), Medals(Medal::Gold, 11)),
];

pub const LAMPS: [(&str, LinearRgba, Need); 7] = [
    ("White", c(1.0, 0.95, 0.85), Free),
    ("Yellow", c(1.0, 0.62, 0.10), Free),
    ("Ice", c(0.42, 0.80, 1.0), Medals(Medal::Silver, 3)),
    ("Lagoon", c(0.10, 1.0, 0.62), Medals(Medal::Gold, 3)),
    ("Dusk", c(1.0, 0.30, 0.45), Medals(Medal::Apex, 1)),
    ("Violet", c(0.55, 0.30, 1.0), Medals(Medal::Silver, 11)),
    ("Fire", c(1.0, 0.20, 0.035), Medals(Medal::Apex, 5)),
];

pub const PLATES: [&str; 4] = ["No plate", "Round", "Slanted", "No number"];

/// The choices for one car.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Livery {
    pub main: u8,
    pub second: u8,
    pub finish: u8,
    pub pattern: u8,
    pub wheels: u8,
    pub rim: u8,
    pub lamps: u8,
    pub plate: u8,
    pub number: u8,
}

/// How the cars look when they are new.
pub const NEW: [Livery; CARS] = [
    Livery { main: 0, second: 1, finish: 1, pattern: 1, wheels: 0, rim: 1, lamps: 0, plate: 0, number: 24 },
    Livery { main: 3, second: 4, finish: 0, pattern: 3, wheels: 1, rim: 1, lamps: 0, plate: 0, number: 7 },
    Livery { main: 1, second: 0, finish: 0, pattern: 2, wheels: 2, rim: 2, lamps: 1, plate: 2, number: 61 },
    Livery { main: 5, second: 1, finish: 1, pattern: 0, wheels: 3, rim: 0, lamps: 0, plate: 1, number: 8 },
    Livery { main: 4, second: 2, finish: 0, pattern: 1, wheels: 0, rim: 1, lamps: 1, plate: 0, number: 9 },
    Livery { main: 2, second: 0, finish: 0, pattern: 1, wheels: 1, rim: 0, lamps: 0, plate: 1, number: 77 },
    Livery { main: 1, second: 3, finish: 0, pattern: 3, wheels: 2, rim: 2, lamps: 1, plate: 2, number: 14 },
    Livery { main: 6, second: 4, finish: 1, pattern: 2, wheels: 3, rim: 0, lamps: 0, plate: 0, number: 31 },
];

/// The rows of the garage.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Main,
    Finish,
    Pattern,
    Second,
    Wheels,
    Rim,
    Number,
    Plate,
    Lamps,
}

impl Row {
    pub const ALL: [(Row, &'static str); 9] = [
        (Row::Main, "Paint"),
        (Row::Finish, "Finish"),
        (Row::Pattern, "Pattern"),
        (Row::Second, "Second colour"),
        (Row::Wheels, "Wheels"),
        (Row::Rim, "Metal"),
        (Row::Number, "Number"),
        (Row::Plate, "Plate"),
        (Row::Lamps, "Lamps"),
    ];

    pub fn count(self) -> usize {
        match self {
            Row::Main | Row::Second => COLORS.len(),
            Row::Finish => FINISHES.len(),
            Row::Pattern => PATTERNS.len(),
            Row::Wheels => RIMS.len(),
            Row::Rim => METALS.len(),
            Row::Number => 100,
            Row::Plate => PLATES.len(),
            Row::Lamps => LAMPS.len(),
        }
    }

    /// The name of a choice, its colour if it is one, and what it needs.
    pub fn choice(self, i: usize) -> (String, Option<LinearRgba>, Need) {
        match self {
            Row::Main | Row::Second => (COLORS[i].0.into(), Some(COLORS[i].1), COLORS[i].2),
            Row::Finish => (FINISHES[i].0.into(), None, FINISHES[i].1),
            Row::Pattern => (PATTERNS[i].0.into(), None, PATTERNS[i].1),
            Row::Wheels => (RIMS[i].0.into(), None, RIMS[i].1),
            Row::Rim => (METALS[i].0.into(), Some(METALS[i].1), METALS[i].2),
            Row::Number => (i.to_string(), None, Free),
            Row::Plate => (PLATES[i].into(), None, Free),
            Row::Lamps => (LAMPS[i].0.into(), Some(LAMPS[i].1), LAMPS[i].2),
        }
    }
}

impl Livery {
    fn fields(&mut self) -> [(Row, &mut u8); 9] {
        [
            (Row::Main, &mut self.main), (Row::Second, &mut self.second), (Row::Finish, &mut self.finish), (Row::Pattern, &mut self.pattern),
            (Row::Wheels, &mut self.wheels), (Row::Rim, &mut self.rim), (Row::Lamps, &mut self.lamps), (Row::Plate, &mut self.plate),
            (Row::Number, &mut self.number),
        ]
    }

    pub fn get(mut self, row: Row) -> usize {
        self.fields().into_iter().find(|f| f.0 == row).map_or(0, |f| *f.1 as usize)
    }

    pub fn set(&mut self, row: Row, value: usize) {
        if let Some((_, field)) = self.fields().into_iter().find(|f| f.0 == row) {
            *field = value as u8;
        }
    }

    pub fn write(mut self) -> String {
        self.fields().map(|f| f.1.to_string()).join(" ")
    }

    /// Takes what it can read. The rest stays as it was.
    pub fn read(mut self, words: &str) -> Livery {
        for ((row, field), word) in self.fields().into_iter().zip(words.split_whitespace()) {
            if let Some(value) = word.parse::<u8>().ok().filter(|v| (*v as usize) < row.count()) {
                *field = value;
            }
        }
        self
    }

    /// Only what you have earned. Something from a file or a phone may ask for more.
    pub fn earned(mut self, done: &Done, plain: Livery) -> Livery {
        for (row, field) in self.fields() {
            if !row.choice(*field as usize).2.met(done) {
                *field = plain.get(row) as u8;
            }
        }
        self
    }

    /// The rows a phone shows, each with what is open: its name, then number, name and colour of each choice.
    /// They are in the order of `write`.
    pub fn shelf(mut self, done: &Done) -> String {
        let name = |row| Row::ALL.iter().find(|r| r.0 == row).map_or("", |r| r.1);
        let row = |row: Row| {
            let open = (0..row.count()).map(|i| (i, row.choice(i))).filter(|(_, c)| c.2.met(done));
            let choices = open.map(|(i, (name, color, _))| format!("|{i},{name},{}", color.map_or(String::new(), |c| Srgba::from(c).to_hex())));
            format!("{}{}", name(row), if row == Row::Number { String::new() } else { choices.collect() })
        };
        self.fields().map(|(r, _)| row(r)).join("\t")
    }

    /// For the shader. A player among others keeps the main colour that is on their phone.
    pub fn paint(self, design: usize, tint: Option<LinearRgba>, garage: bool) -> Paint {
        let v = |c: LinearRgba, w: f32| Vec4::new(c.red, c.green, c.blue, w);
        let form = form(design);
        let digits = match (self.plate, self.number) {
            (3, _) => Vec2::NEG_ONE,
            (_, n) if n < 10 => Vec2::new(-1.0, n as f32),
            (_, n) => Vec2::new((n / 10) as f32, (n % 10) as f32),
        };
        Paint {
            main: v(tint.unwrap_or(COLORS[self.main as usize].1), self.finish as f32),
            second: v(COLORS[self.second as usize].1, self.pattern as f32),
            rim: v(METALS[self.rim as usize].1, self.plate as f32),
            number: digits.extend(form.nose()).extend(1.0 / (form.tail() - form.nose())),
            door: form.door.extend(garage as i32 as f32),
            top: form.top.extend(if open(design) { -9.0 } else { form.over_z.0 }),
        }
    }
}

#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct Paint {
    main: Vec4,
    second: Vec4,
    rim: Vec4,
    number: Vec4,
    door: Vec4,
    top: Vec4,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A look is saved and read back, a broken line keeps what was there, and nobody drives what they did not earn.
    #[test]
    fn looks_are_kept_and_have_to_be_earned() {
        let look = Livery { main: 19, finish: 5, number: 99, ..NEW[0] };
        assert_eq!(NEW[2].read(&look.write()), look);
        assert_eq!(NEW[1].read("200 x"), NEW[1]);
        assert_eq!(look.earned(&Done::default(), NEW[0]), Livery { number: 99, ..NEW[0] });
        assert_eq!(look.earned(&Done { medals: [2; 4], ..default() }, NEW[0]), look);
        assert!(NEW.iter().all(|l| l.earned(&Done::default(), NEW[0]) == *l), "a new car needs nothing");
    }
}
