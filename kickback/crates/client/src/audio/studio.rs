//! Every sound is made ready when the game starts, from recordings or in code, one after the other beside the game. The web build has no threads,
//! there each one takes its share of a frame. Until a sound is made it is silent.

use bevy::audio::{Decodable, Source};
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};

use super::*;

pub(super) enum Made {
    Sound(Sfx, Vec<f32>),
    Bed(land::Layer, Vec<f32>),
}

pub(super) type Recipe = Box<dyn FnOnce(&mut Rng) -> Made + Send + Sync>;

/// What is left to make. The next one is last.
#[derive(Resource)]
pub(super) struct Studio {
    left: Vec<Recipe>,
    making: Option<Task<(Take, Rng)>>,
    rng: Rng,
}

/// A sound as the bytes of its file.
enum Take {
    Sound(Sfx, Vec<u8>),
    Bed(land::Layer, Vec<u8>),
}

impl Default for Studio {
    fn default() -> Studio {
        Studio { left: recipes().into_iter().rev().collect(), making: None, rng: Rng::with_seed(41) }
    }
}

/// All of them, the ones that are heard first in front.
pub(super) fn recipes() -> Vec<Recipe> {
    let mut list = Vec::new();
    strike::recipes(&mut list);
    firearm::recipes(&mut list);
    men::recipes(&mut list);
    land::recipes(&mut list);
    list
}

/// Adds `count` takes of one sound. No two are alike.
pub(super) fn takes(list: &mut Vec<Recipe>, key: Sfx, count: usize, make: impl Fn(&mut Rng) -> Vec<f32> + Copy + Send + Sync + 'static) {
    for _ in 0..count {
        list.push(Box::new(move |rng: &mut Rng| Made::Sound(key, make(rng))));
    }
}

/// A recorded file as samples. `rate` above 1 plays it faster and higher.
pub(super) fn recording(file: &'static [u8], rate: f32) -> Vec<f32> {
    let sound = AudioSource { bytes: file.into() }.decoder();
    let step = rate * sound.sample_rate().get() as f32 / SR;
    let samples: Vec<f32> = sound.collect();
    (0..(samples.len().saturating_sub(1) as f32 / step) as usize)
        .map(|j| {
            let at = j as f32 * step;
            let i = at as usize;
            samples[i] + (samples[i + 1] - samples[i]) * at.fract()
        })
        .collect()
}

pub(super) fn record(mut commands: Commands, mut studio: ResMut<Studio>, mut bank: ResMut<Bank>, mut heard: ResMut<Assets<Heard>>) {
    let studio = &mut *studio;
    if let Some(making) = &mut studio.making {
        let Some((take, rng)) = check_ready(making) else { return };
        (studio.making, studio.rng) = (None, rng);
        match take {
            Take::Sound(key, bytes) => bank.0.entry(key).or_default().push(AudioSource { bytes: bytes.into() }),
            Take::Bed(layer, bytes) => land::lay(&mut commands, &mut heard, layer, bytes),
        }
    }
    let Some(recipe) = studio.left.pop() else {
        commands.remove_resource::<Studio>();
        return;
    };
    let mut rng = studio.rng.clone();
    studio.making = Some(AsyncComputeTaskPool::get().spawn(async move {
        let take = match recipe(&mut rng) {
            Made::Sound(key, samples) => Take::Sound(key, wav(&samples)),
            Made::Bed(layer, samples) => Take::Bed(layer, wav(&samples)),
        };
        (take, rng)
    }));
}
