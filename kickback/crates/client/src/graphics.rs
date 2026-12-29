use bevy::{prelude::*, render::renderer::RenderAdapterInfo, window::PrimaryWindow};

/// The graphics setting. Each level only changes how much the GPU draws, never what the game shows.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Graphics {
    Low,
    Medium,
    High,
    Ultra,
}

impl Graphics {
    const ALL: [Graphics; 4] = [Graphics::Low, Graphics::Medium, Graphics::High, Graphics::Ultra];

    pub fn label(self) -> &'static str {
        match self {
            Graphics::Low => "LOW",
            Graphics::Medium => "MEDIUM",
            Graphics::High => "HIGH",
            Graphics::Ultra => "ULTRA",
        }
    }

    pub fn next(self) -> Graphics {
        Graphics::ALL[(self as usize + 1) % Graphics::ALL.len()]
    }

    /// The world renders at most this wide and is scaled up to the window. Most of the GPU time goes to
    /// full-screen passes, so this is the biggest saving.
    pub fn render_width(self) -> f32 {
        match self {
            Graphics::Low => 960.0,
            Graphics::Medium => 1366.0,
            Graphics::High => 1920.0,
            Graphics::Ultra => 3840.0,
        }
    }

    /// More samples a pixel cost a third of the frame on a laptop GPU. The screen pass smooths the edges on every
    /// level, so only Ultra has them.
    pub fn msaa(self) -> Msaa {
        match self {
            Graphics::Low | Graphics::Medium | Graphics::High => Msaa::Off,
            Graphics::Ultra => Msaa::Sample2,
        }
    }

    pub fn bloom(self) -> bool {
        self != Graphics::Low
    }

    /// Drifting ash and paper scraps in the air.
    pub fn ash(self) -> bool {
        self != Graphics::Low
    }

    /// Lights that trace shadows through the solid map.
    pub fn shadow_lights(self) -> usize {
        match self {
            Graphics::Low => 2,
            Graphics::Medium => 6,
            Graphics::High => 12,
            Graphics::Ultra => 20,
        }
    }

    pub fn max_lights(self) -> usize {
        match self {
            Graphics::Low => 12,
            Graphics::Medium => 32,
            Graphics::High | Graphics::Ultra => 64,
        }
    }

    /// Scales the smoke, dust and spark limits.
    pub fn particles(self) -> f32 {
        match self {
            Graphics::Low => 0.35,
            Graphics::Medium => 0.65,
            Graphics::High => 1.0,
            Graphics::Ultra => 1.6,
        }
    }

    fn saved() -> Option<Graphics> {
        let saved = crate::config_file("graphics").and_then(|f| std::fs::read_to_string(f).ok())?;
        Graphics::ALL.into_iter().find(|g| g.label().eq_ignore_ascii_case(saved.trim()))
    }

    pub fn save(self) {
        let Some(file) = crate::config_file("graphics") else { return };
        // A setting that cannot be saved only resets next time.
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, self.label());
    }
}

pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        let level = Graphics::saved().unwrap_or(if cfg!(target_arch = "wasm32") { Graphics::Low } else { Graphics::Medium });
        app.insert_resource(level).insert_resource(Sharpness(1.0)).add_systems(Startup, choose).add_systems(Update, hold_the_pace);
    }
}

/// The first start picks the level from the kind of graphics chip.
fn choose(chip: Option<Res<RenderAdapterInfo>>, mut graphics: ResMut<Graphics>) {
    if cfg!(target_arch = "wasm32") || Graphics::saved().is_some() {
        return;
    }
    let Some(chip) = chip else { return };
    *graphics = match format!("{:?}", chip.device_type).as_str() {
        "DiscreteGpu" => Graphics::High,
        "Cpu" => Graphics::Low,
        _ => Graphics::Medium,
    };
}

/// The share of the picture width of the level that is rendered now. It drops while the frames come too slowly.
#[derive(Resource)]
pub struct Sharpness(pub f32);

const LEAST: f32 = 0.6;
const STEP: f32 = 0.1;
/// Slower than this is under 54 frames a second, quicker than that holds 60.
const SLOW: f32 = 1.0 / 54.0;
const QUICK: f32 = 1.0 / 57.0;

struct Pace {
    time: f32,
    frames: f32,
    /// Seconds it has held the pace, and how many it needs before it tries a sharper picture again.
    calm: f32,
    patience: f32,
    /// Seconds too slow at the least sharp picture.
    late: f32,
}

impl Default for Pace {
    fn default() -> Pace {
        Pace { time: 0.0, frames: 0.0, calm: 0.0, patience: 8.0, late: 0.0 }
    }
}

fn hold_the_pace(time: Res<Time<Real>>, window: Option<Single<&Window, With<PrimaryWindow>>>, mut sharp: ResMut<Sharpness>, mut graphics: ResMut<Graphics>, mut pace: Local<Pace>) {
    if graphics.is_changed() {
        (sharp.0, *pace) = (1.0, Pace::default());
        return;
    }
    let dt = time.delta_secs();
    // A window behind others gets fewer frames, and one long frame is a map that loads.
    if window.is_none_or(|w| !w.focused) || dt > 0.25 {
        (pace.time, pace.frames) = (0.0, 0.0);
        return;
    }
    pace.time += dt;
    pace.frames += 1.0;
    if pace.time < 1.0 {
        return;
    }
    let frame = pace.time / pace.frames;
    (pace.time, pace.frames) = (0.0, 0.0);
    if frame > SLOW {
        if sharp.0 > LEAST + 0.01 {
            sharp.0 -= STEP;
            // It was sharper for a moment and did not hold it: wait longer the next time.
            pace.patience = if pace.calm < 4.0 { (pace.patience * 1.5).min(120.0) } else { pace.patience };
        } else {
            pace.late += 1.0;
            if pace.late > 8.0 && *graphics != Graphics::Low && Graphics::saved().is_none() {
                *graphics = if *graphics == Graphics::High { Graphics::Medium } else { Graphics::Low };
                graphics.save();
                (sharp.0, *pace) = (1.0, Pace::default());
                return;
            }
        }
        pace.calm = 0.0;
    } else if frame < QUICK {
        (pace.calm, pace.late) = (pace.calm + 1.0, 0.0);
        if pace.calm >= pace.patience && sharp.0 < 0.99 {
            sharp.0 = (sharp.0 + STEP).min(1.0);
            pace.calm = 0.0;
        }
    }
}
