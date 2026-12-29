//! Numbers that run up to their value and land with a sound, and marks that slide to their place. It is only something to
//! look at: a key starts the next race in the middle of it.

use bevy::prelude::*;

use crate::sound::Loud;
use crate::synth::{Kind, Strike};

pub struct CountPlugin;

impl Plugin for CountPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (roll, glide, chime));
    }
}

/// Quick at first and slow at the end.
fn ease(part: f32) -> f32 {
    1.0 - (1.0 - part.clamp(0.0, 1.0)).powi(3)
}

/// A number on its way to its value.
#[derive(Component)]
#[require(UiTransform)]
pub struct Roll {
    from: f32,
    to: f32,
    wait: f32,
    long: f32,
    /// How much bigger it is when it lands.
    weight: f32,
    tone: f32,
    words: Box<dyn Fn(u32) -> String + Send + Sync>,
    age: f32,
    landed: bool,
}

impl Roll {
    pub fn new(from: u32, to: u32, words: impl Fn(u32) -> String + Send + Sync + 'static) -> Roll {
        Roll { from: from as f32, to: to as f32, wait: 0.0, long: 0.55, weight: 0.14, tone: 110.0, words: Box::new(words), age: 0.0, landed: false }
    }

    /// Starts after this many seconds and lands with this tone.
    pub fn after(self, wait: f32, tone: f32) -> Roll {
        Roll { wait, tone, long: 0.35, weight: 0.10, ..self }
    }
}

fn roll(time: Res<Time>, mut numbers: Query<(&mut Roll, &mut Text, &mut UiTransform)>, mut loud: MessageWriter<Loud>) {
    for (mut roll, mut text, mut transform) in &mut numbers {
        if roll.landed && transform.scale == Vec2::ONE {
            continue;
        }
        roll.age += time.delta_secs();
        let on = roll.age - roll.wait;
        if on < 0.0 {
            transform.scale = Vec2::ZERO;
            continue;
        }
        if !roll.landed {
            let part = on / roll.long;
            let now = if part >= 1.0 { roll.to } else { roll.from + (roll.to - roll.from) * ease(part) };
            text.set_if_neq(Text((roll.words)(now.round() as u32)));
            if part >= 1.0 {
                roll.landed = true;
                loud.write(Loud(Strike { kind: Kind::Bell(roll.tone), loud: 0.34, wait: 0.0, pan: 0.0 }));
            }
        }
        // It comes down on its place and stays.
        let past = ((on - roll.long) / 0.22).clamp(0.0, 1.0);
        transform.scale = Vec2::splat(if roll.landed { 1.0 + roll.weight * (1.0 - past).powi(3) } else { 1.0 });
    }
}

/// Slides along a line, or fills it.
#[derive(Component)]
pub struct Glide {
    to: f32,
    wait: f32,
    fills: bool,
    age: f32,
}

/// Seconds of a slide.
const SLIDE: f32 = 0.75;

impl Glide {
    /// From the left end to this many pixels.
    pub fn to(to: f32, wait: f32) -> Glide {
        Glide { to, wait, fills: false, age: 0.0 }
    }

    /// The same for the line behind it.
    pub fn fill(to: f32, wait: f32) -> Glide {
        Glide { fills: true, ..Glide::to(to, wait) }
    }

    /// When a slide to `to` gets past this place.
    pub fn past(at: f32, to: f32, wait: f32) -> f32 {
        wait + SLIDE * (1.0 - (1.0 - (at / to.max(1.0)).clamp(0.0, 1.0)).cbrt())
    }
}

fn glide(time: Res<Time>, mut marks: Query<(&mut Glide, &mut Node)>) {
    for (mut glide, mut node) in &mut marks {
        if glide.age > glide.wait + SLIDE {
            continue;
        }
        glide.age += time.delta_secs();
        let at = px(glide.to * ease((glide.age - glide.wait) / SLIDE));
        if glide.fills {
            node.width = at;
        } else {
            node.left = at;
        }
    }
}

/// Rings once after some seconds: how many, and the tone.
#[derive(Component)]
pub struct Chime(pub f32, pub f32);

fn chime(time: Res<Time>, mut commands: Commands, mut chimes: Query<(Entity, &mut Chime)>, mut loud: MessageWriter<Loud>) {
    for (e, mut chime) in &mut chimes {
        chime.0 -= time.delta_secs();
        if chime.0 <= 0.0 {
            loud.write(Loud(Strike { kind: Kind::Bell(chime.1), loud: 0.36, wait: 0.0, pan: 0.0 }));
            commands.entity(e).remove::<Chime>();
        }
    }
}
