//! The parts of a gun that hands move in a reload: latches, magazines, bolts, pumps and shells. Cut from CC0 recordings
//! on OpenGameArt: "Handgun Reload Sound Effect" (zer0_sol), "Gun reload sounds" (SpringySpringo), "Gun Reload Sound
//! Effects" (BMacZero), "Equipment clicks III" (lfa). Mono, 16 bit, 44.1 kHz.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Part {
    MagOut,
    MagIn,
    RifleMagIn,
    SlideBack,
    SlideForward,
    PumpBack,
    PumpForward,
    Slap,
    Seat,
    Shell,
    /// Three small latches, from light to heavy.
    Catch,
    Latch,
    Lock,
}

impl Part {
    /// The recording, and how long it runs before its hit.
    fn take(self) -> (&'static [u8], f32) {
        match self {
            Part::MagOut => (include_bytes!("../../sounds/reload_mag_out.pcm"), 0.0),
            Part::MagIn => (include_bytes!("../../sounds/reload_mag_in.pcm"), 0.2),
            Part::RifleMagIn => (include_bytes!("../../sounds/reload_rifle_mag_in.pcm"), 0.02),
            Part::SlideBack => (include_bytes!("../../sounds/reload_slide_back.pcm"), 0.08),
            Part::SlideForward => (include_bytes!("../../sounds/reload_slide_forward.pcm"), 0.05),
            Part::PumpBack => (include_bytes!("../../sounds/reload_pump_back.pcm"), 0.05),
            Part::PumpForward => (include_bytes!("../../sounds/reload_pump_forward.pcm"), 0.03),
            Part::Slap => (include_bytes!("../../sounds/reload_slap.pcm"), 0.035),
            Part::Seat => (include_bytes!("../../sounds/reload_seat.pcm"), 0.035),
            Part::Shell => (include_bytes!("../../sounds/reload_shell.pcm"), 0.035),
            Part::Catch => (include_bytes!("../../sounds/reload_click_a.pcm"), 0.01),
            Part::Latch => (include_bytes!("../../sounds/reload_click_b.pcm"), 0.01),
            Part::Lock => (include_bytes!("../../sounds/reload_click_c.pcm"), 0.01),
        }
    }
}

/// Mixes a part into `b` so its hit lands at `t`. `rate` above 1 plays it faster and higher.
pub(super) fn part(b: &mut [f32], t: f32, part: Part, gain: f32, rate: f32) {
    let (pcm, lead) = part.take();
    let samples: Vec<f32> = pcm.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
    let start = t - lead / rate;
    let skip = idx((-start).max(0.0)) as f32 * rate;
    for (j, out) in b.iter_mut().skip(idx(start.max(0.0))).enumerate() {
        let at = skip + j as f32 * rate;
        let i = at as usize;
        if i + 1 >= samples.len() {
            break;
        }
        *out += gain * (samples[i] + (samples[i + 1] - samples[i]) * at.fract());
    }
}
