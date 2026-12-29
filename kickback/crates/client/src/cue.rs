//! Short sounds that tell a player what somebody is about to do. Made in code by `audio::cues`.

use bevy::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CueKind {
    /// The pea whistle of an officer: one long blast, then a short one.
    Whistle,
    /// A rifle bolt goes home far off.
    Glint,
    /// Cloth is torn into a bandage.
    Bandage,
    /// A spade goes into the ground.
    Dig,
    /// The legs of a machine gun snap open and hit the ground.
    Legs,
    /// A belt of rounds rattles on the walk.
    Belt,
    /// A guard: "hm?"
    Huh,
    /// A guard shouts that he found somebody.
    Shout,
    /// A hand over a mouth, cloth, and a body that is laid down.
    Grab,
    /// Pliers through a wire.
    Snip,
    /// The current goes: a heavy switch, and the hum of the base dies.
    PowerOff,
    PowerOn,
    /// Pages of a book, shut and put away.
    Book,
}

impl CueKind {
    pub const ALL: [CueKind; 13] = [CueKind::Whistle, CueKind::Glint, CueKind::Bandage, CueKind::Dig, CueKind::Legs, CueKind::Belt, CueKind::Huh, CueKind::Shout, CueKind::Grab, CueKind::Snip, CueKind::PowerOff, CueKind::PowerOn, CueKind::Book];
}

#[derive(Message, Clone, Copy)]
pub struct Cue {
    pub kind: CueKind,
    pub pos: Vec2,
    pub volume: f32,
}
