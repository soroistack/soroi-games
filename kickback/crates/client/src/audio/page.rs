//! Checks every sound, and writes them all to a folder with a list for the page that plays them. The folder is
//! `KICKBACK_SOUNDS`, or `kickback-sfx` in the temp folder.

use bevy::audio::Decodable;

use super::{studio::Made, *};

type Takes = HashMap<Sfx, Vec<Vec<f32>>>;

/// Where a sound is made: street, woods, room, and whether a wall is between.
#[derive(Clone, Copy, Default)]
struct Air {
    street: f32,
    woods: f32,
    room: f32,
    wall: bool,
}

const FIELD: Air = Air { street: 0.0, woods: 0.0, room: 0.0, wall: false };
const STREET: Air = Air { street: 0.7, ..FIELD };
const WOODS: Air = Air { woods: 0.7, ..FIELD };
const ROOM: Air = Air { room: 0.7, ..FIELD };
const BEHIND: Air = Air { wall: true, street: 0.35, ..FIELD };

struct Page {
    dir: std::path::PathBuf,
    list: Vec<String>,
}

impl Page {
    fn add(&mut self, group: &str, name: &str, samples: &[f32]) {
        let peak = samples.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.02 && samples.iter().all(|x| x.is_finite()), "{group} / {name}: peak {peak}");
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        assert!(mean.abs() < 0.02, "{group} / {name}: off its rest by {mean}");
        self.write(group, name, samples.len() as f32 / SR, wav(samples));
    }

    fn write(&mut self, group: &str, name: &str, seconds: f32, bytes: Vec<u8>) {
        let file = format!("{:03}.wav", self.list.len());
        std::fs::write(self.dir.join(&file), bytes).unwrap();
        self.list.push(format!("  {{ group: {group:?}, name: {name:?}, file: {file:?}, seconds: {seconds:.1} }}"));
    }
}

/// One sound into `out` at `t`, as an ear `far` away gets it. The same numbers as `play_sounds` and `place`.
fn put(out: &mut Vec<f32>, takes: &Takes, t: f32, key: Sfx, volume: f32, far: f32, air: Air) {
    for (key, share) in mix::layers(key, far) {
        let falloff = (1.0 - far / mix::reach(key)).max(0.0);
        let volume = volume * share * falloff * falloff;
        if volume < 0.005 {
            continue;
        }
        let list = takes.get(&key).unwrap_or_else(|| panic!("no take of {key:?}"));
        let samples = &list[fastrand::usize(..list.len())];
        let clear = 20000.0 * (-far / 950.0).exp() * if air.wall { 0.3 } else { 1.0 };
        let hills = if air.room > 0.0 { 0.0 } else { (0.4 + 0.4 * (far / 1200.0).min(1.0)) * (1.0 - 0.6 * air.street) };
        let space = Space { cutoff: clear.max(550.0), room: air.room, street: air.street, woods: air.woods, hills, inner: false, ..Space::CLEAR };
        let heard = Heard { source: AudioSource { bytes: wav(samples).into() }, space };
        let start = idx(t + ((far - 300.0) / 3400.0).max(0.0));
        for (j, x) in heard.decoder().enumerate() {
            if start + j >= out.len() {
                out.resize(start + j + 1, 0.0);
            }
            out[start + j] += x * volume;
        }
    }
}

fn alone(takes: &Takes, key: Sfx, far: f32, air: Air) -> Vec<f32> {
    let mut out = Vec::new();
    put(&mut out, takes, 0.02, key, 0.9, far, air);
    out
}

/// Bends the loudest peaks, as the page has no mix of its own.
fn soft(mut b: Vec<f32>) -> Vec<f32> {
    b.iter_mut().for_each(|x| *x = (*x * 1.1).tanh() * 0.95);
    b
}

fn looped(b: &[f32], seconds: f32, volume: f32) -> Vec<f32> {
    b.iter().cycle().take(idx(seconds)).map(|x| x * volume).collect()
}

/// Forty seconds of a fight: quiet, contact, a shell, and the end.
fn battle(takes: &Takes, beds: &[(land::Layer, Vec<f32>)], rain: bool, air: Air) -> Vec<f32> {
    const LONG: f32 = 40.0;
    let mut out = vec![0.0; idx(LONG)];
    for (layer, b) in beds {
        let loud = match layer {
            land::Layer::Wind => 0.2,
            land::Layer::Battle => 0.26,
            land::Layer::Rain if rain => 0.38,
            land::Layer::Roof if rain => 0.2,
            land::Layer::Night if !rain => 0.12,
            _ => continue,
        };
        out.iter_mut().zip(b.iter().cycle()).for_each(|(o, x)| *o += x * loud);
    }
    let rng = &mut Rng::with_seed(7);
    let guns = [WeaponKind::Ak, WeaponKind::Rifle, WeaponKind::Lmg, WeaponKind::Smg, WeaponKind::Dmr, WeaponKind::Pistol, WeaponKind::Shotgun, WeaponKind::Sniper];
    put(&mut out, takes, 3.4, Sfx::Shout(Say::Contact), 0.6, 160.0, air);
    let mut t = 4.0;
    while t < 33.0 {
        let (gun, far) = (guns[rng.usize(..guns.len())], 200.0 + 2300.0 * rng.f32().powf(0.8));
        let shots = if matches!(gun, WeaponKind::Sniper | WeaponKind::Shotgun | WeaponKind::Dmr) { 1 } else { 2 + rng.usize(..5) };
        for k in 0..shots {
            let at = t + k as f32 * 0.1;
            put(&mut out, takes, at, Sfx::Shot(gun), 0.7, far, air);
            if far < 1300.0 && rng.f32() < 0.4 {
                put(&mut out, takes, at, if rng.f32() < 0.4 { Sfx::Snap } else { Sfx::Flyby }, 0.8, 90.0, FIELD);
                let m = [Material::Earth, Material::Brick, Material::Wood, Material::Metal][rng.usize(..4)];
                put(&mut out, takes, at + 0.03, Sfx::Impact(m), 0.5, 200.0, air);
            }
        }
        t += 0.35 + 0.8 * rng.f32();
    }
    for start in [6.0, 9.5, 14.0, 18.5, 26.0, 30.0] {
        for k in 0..4 {
            put(&mut out, takes, start + k as f32 * 0.105, Sfx::Shot(WeaponKind::Rifle), 0.9, 40.0, air);
        }
    }
    for (at, key, volume, far) in [
        (10.5, Sfx::Shout(Say::Grenade), 0.6, 120.0),
        (11.6, Sfx::Blast, 1.3, 320.0),
        (16.0, Sfx::Shout(Say::TakingFire), 0.55, 260.0),
        (17.0, Sfx::Hurt, 0.4, 180.0),
        (22.5, Sfx::Blast, 1.6, 620.0),
        (25.2, Sfx::Shout(Say::ManDown), 0.6, 200.0),
        (28.0, Sfx::Blast, 1.3, 1500.0),
        (31.0, Sfx::LastCry, 0.5, 260.0),
        (34.5, Sfx::Cheer, 0.7, 300.0),
    ] {
        put(&mut out, takes, at, key, volume, far, air);
    }
    let fade = idx(1.5);
    out.truncate(idx(LONG));
    let n = out.len();
    out[n - fade..].iter_mut().enumerate().for_each(|(j, x)| *x *= 1.0 - j as f32 / fade as f32);
    soft(out)
}

#[test]
fn every_sound_is_clean_and_on_the_page() {
    let dir = std::env::var_os("KICKBACK_SOUNDS").map_or_else(|| std::env::temp_dir().join("kickback-sfx"), Into::into);
    std::fs::create_dir_all(&dir).unwrap();
    let mut page = Page { dir, list: Vec::new() };

    let mut rng = Rng::with_seed(41);
    let (mut takes, mut beds) = (Takes::new(), Vec::new());
    let mut slowest = std::time::Duration::ZERO;
    for (key, samples) in synth() {
        takes.entry(key).or_default().push(samples);
    }
    for recipe in studio::recipes() {
        let start = std::time::Instant::now();
        let made = recipe(&mut rng);
        slowest = slowest.max(start.elapsed());
        match made {
            Made::Sound(key, samples) => takes.entry(key).or_default().push(samples),
            Made::Bed(layer, samples) => beds.push((layer, samples)),
        }
    }
    println!("the slowest sound took {slowest:?}");

    page.add("A battle", "On a field at night", &battle(&takes, &beds, false, FIELD));
    page.add("A battle", "In a street in the rain", &battle(&takes, &beds, true, STREET));
    page.add("A battle", "In the woods", &battle(&takes, &beds, false, WOODS));
    for kind in WeaponKind::EVERY.into_iter().filter(|k| *k != WeaponKind::Tools) {
        for (where_, far) in [("near", 40.0), ("700 away", 700.0), ("1900 away", 1900.0)] {
            page.add("Guns, near and far", &format!("{kind:?}, {where_}"), &alone(&takes, Sfx::Shot(kind), far, FIELD));
        }
    }
    for (name, air) in [("field", FIELD), ("street", STREET), ("woods", WOODS), ("room", ROOM), ("behind a wall", BEHIND)] {
        for (what, key) in [("Rifle", Sfx::Shot(WeaponKind::Rifle)), ("Blast", Sfx::Blast)] {
            page.add("The same sound in five places", &format!("{what}, {name}"), &alone(&takes, key, 260.0, air));
        }
    }
    for (layer, b) in &beds {
        page.add("Land and weather", &format!("{layer:?}"), &looped(b, b.len() as f32 / SR * 1.5, 0.8));
    }
    let mut keys: Vec<Sfx> = takes.keys().copied().filter(|k| !matches!(k, Sfx::Shot(_) | Sfx::Far(_))).collect();
    keys.sort_by_key(|k| format!("{k:?}"));
    for key in keys {
        let group = match key {
            Sfx::Shout(_) | Sfx::Hurt | Sfx::LastCry | Sfx::Heave | Sfx::Breath | Sfx::Cheer | Sfx::Death => "Voices",
            Sfx::Impact(_) | Sfx::Bag | Sfx::Shower | Sfx::Snap | Sfx::Flyby | Sfx::Ricochet | Sfx::Splash | Sfx::Flesh | Sfx::Head => "Bullets that pass and hit",
            Sfx::Reload(..) | Sfx::Dress | Sfx::GearUp => "Hands and gear",
            Sfx::Step(_) | Sfx::Land(_) | Sfx::Wade | Sfx::Plunge => "Feet",
            Sfx::Blast | Sfx::FarBlast | Sfx::Daze | Sfx::Douse => "Blasts and shells",
            _ => "Everything else",
        };
        let name = format!("{key:?}");
        // All takes in a row, so the differences are heard.
        let mut row = Vec::new();
        for samples in &takes[&key] {
            row.extend_from_slice(samples);
            row.resize(row.len() + idx(0.25), 0.0);
        }
        page.add(group, &name, &row);
    }
    std::fs::write(page.dir.join("list.js"), format!("window.SOUNDS = [\n{}\n];\n", page.list.join(",\n"))).unwrap();
}
