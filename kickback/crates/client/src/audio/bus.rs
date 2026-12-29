//! All sounds end in the same two speakers. Each one says here how loud it is now, and all of them give way together when
//! the sum gets too big: ten rifles at once stay ten cracks, and none of them tears the speaker.

use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

/// How loud everything together may get. What is left is for wind, rain and music.
const TOP: f32 = 0.62;
/// Steps of `POWER` for a sound of loudness 1. Whole numbers, so what is added is taken away to the last bit.
const UNIT: f32 = 10_000.0;
/// Samples between two looks at the others.
const BLOCK: usize = 32;
/// What is left of a loud moment one block later: down to a third in 45 ms.
const FALL: f32 = 0.984;

static POWER: AtomicI32 = AtomicI32::new(0);

/// The part of one sound in the whole.
pub(crate) struct Share {
    level: f32,
    sent: i32,
    gain: f32,
    goal: f32,
    at: usize,
}

impl Share {
    pub(crate) fn new() -> Share {
        Share { level: 0.0, sent: 0, gain: 1.0, goal: 1.0, at: 0 }
    }

    /// The first word of a sound, before its first sample: the others make room before it hits.
    pub(crate) fn announce(&mut self, loud: f32) {
        self.level = loud;
        self.tell();
        self.gain = self.goal;
    }

    fn tell(&mut self) {
        let power = (self.level * self.level * UNIT) as i32;
        POWER.fetch_add(power - self.sent, Relaxed);
        self.sent = power;
        let all = POWER.load(Relaxed) as f32 / UNIT;
        self.goal = (TOP / all.max(1e-6).sqrt()).min(1.0);
    }

    /// The next sample. `loud` is what the sink makes of it later. 0 keeps a sound out of the count, but it still gives way.
    pub(crate) fn pass(&mut self, x: f32, loud: f32) -> f32 {
        self.level = self.level.max(x.abs() * loud);
        if self.at % BLOCK == 0 {
            self.tell();
            self.level *= FALL;
        }
        self.at += 1;
        // Gives way within a millisecond, comes back in a tenth of a second.
        self.gain += (self.goal - self.gain) * if self.goal < self.gain { 0.05 } else { 0.0003 };
        x * self.gain
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        POWER.fetch_sub(self.sent, Relaxed);
    }
}
