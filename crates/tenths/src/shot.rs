//! Pictures and films of the game without a window and without sound.
//!
//! `--shot out.png`: the auto driver drives and frame after frame is drawn offscreen at a fixed 60 per second.
//! - `--track 0..5`: 0 is the track of the day
//! - `--at 3.5`: seconds since the start; several, as in `--at 3.5,8`, write out-1.png, out-2.png
//! - `--car 0..3`: which car
//! - `--count`: with the countdown before the start
//! - `--menu`: the menu instead of a race
//! - `--party 3`: that many auto drivers race together, or wait in the lobby with `--menu`
//! - `--orbit turn,height,distance`: look at the car from the side
//! - `--size 1920x1080`
//! - `--film dir`: every other frame up to the last `--at` as a numbered picture
//! - `--sound out.wav`: what you would hear up to the last `--at`
//! - `--bench`: no pictures, prints how long the frames took

use std::time::{Duration, Instant};

use bevy::app::ScheduleRunnerPlugin;
use bevy::audio::AudioPlugin;
use bevy::camera::RenderTarget;
use bevy::diagnostic::DiagnosticsStore;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::render::settings::{RenderCreation, WgpuFeatures, WgpuSettings};
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::time::TimeUpdateStrategy;
use bevy::window::{ExitCondition, PresentMode};
use bevy::winit::WinitPlugin;

#[derive(Resource, Clone)]
pub struct Shot {
    path: String,
    at: Vec<f32>,
    size: UVec2,
    film: Option<String>,
    pub sound: Option<String>,
    bench: bool,
    pub menu: bool,
    pub car: usize,
    pub count: bool,
    pub track: usize,
    pub party: usize,
    pub orbit: Option<Vec3>,
}

#[derive(Resource)]
struct Target(Handle<Image>);

impl Shot {
    pub fn from_args() -> Option<Shot> {
        let args: Vec<String> = std::env::args().collect();
        let has = |flag: &str| args.iter().any(|a| a == flag);
        let value = |flag: &str| {
            args.iter()
                .position(|a| a == flag)
                .and_then(|i| args.get(i + 1))
                .cloned()
        };
        let numbers = |s: String, by: char| -> Vec<f32> {
            s.split(by).map(|n| n.parse().expect("a number")).collect()
        };
        if !["--shot", "--film", "--sound", "--bench"].into_iter().any(has) {
            return None;
        }
        let size = value("--size").map_or(vec![1600.0, 900.0], |s| numbers(s, 'x'));
        Some(Shot {
            path: value("--shot").unwrap_or_default(),
            at: value("--at").map_or(vec![3.0], |s| numbers(s, ',')),
            size: UVec2::new(size[0] as u32, size[1] as u32),
            film: value("--film"),
            sound: value("--sound"),
            bench: has("--bench"),
            menu: has("--menu"),
            car: value("--car").map_or(0, |s| s.parse().expect("a car number")),
            count: has("--count"),
            track: value("--track").map_or(1, |s| s.parse().expect("a track number")),
            party: value("--party").map_or(0, |s| s.parse().expect("a number of players")),
            orbit: value("--orbit").map(|s| Vec3::from_slice(&numbers(s, ','))),
        })
    }
}

impl Shot {
    /// The last frame.
    pub fn end(&self) -> u32 {
        (self.at.iter().fold(0.0f32, |a, b| a.max(*b)) * 60.0) as u32 + 2
    }
}

pub fn add_default_plugins(app: &mut App, shot: Option<&Shot>) {
    // With shared material tables, Intel chips now and then paint a few pixels in the colour of another material.
    let render = RenderPlugin {
        render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
            disabled_features: Some(WgpuFeatures::TEXTURE_BINDING_ARRAY),
            ..default()
        })),
        synchronous_pipeline_compilation: shot.is_some(),
        ..default()
    };
    let Some(shot) = shot else {
        app.add_plugins(DefaultPlugins.set(render).set(WindowPlugin {
            primary_window: Some(Window {
                title: "Tenths".into(),
                name: Some("tenths".into()),
                present_mode: PresentMode::AutoVsync,
                ..default()
            }),
            ..default()
        }));
        return;
    };
    app.add_plugins((
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(render)
            .disable::<WinitPlugin>()
            .disable::<AudioPlugin>(),
        ScheduleRunnerPlugin::run_loop(Duration::ZERO),
    ))
    .add_plugins(RenderDiagnosticsPlugin)
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 60.0,
    )))
    .insert_resource(shot.clone())
    .insert_resource(UiScale(shot.size.y as f32 / 900.0))
    .add_systems(PreStartup, make_target)
    .add_systems(PostUpdate, (redirect, take));
}

fn make_target(mut commands: Commands, shot: Res<Shot>, mut images: ResMut<Assets<Image>>) {
    let image = Image::new_target_texture(
        shot.size.x,
        shot.size.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    );
    commands.insert_resource(Target(images.add(image)));
}

fn redirect(target: Res<Target>, mut cameras: Query<&mut RenderTarget, With<Camera>>) {
    for mut camera in &mut cameras {
        if camera.as_image() != Some(&target.0) {
            *camera = RenderTarget::Image(target.0.clone().into());
        }
    }
}

fn take(
    mut commands: Commands,
    shot: Res<Shot>,
    target: Res<Target>,
    mut frame: Local<u32>,
    mut times: Local<Vec<Instant>>,
    mut exit: MessageWriter<AppExit>,
    diagnostics: Res<DiagnosticsStore>,
) {
    *frame += 1;
    let end = shot.end();
    if shot.bench {
        times.push(Instant::now());
        if *frame == end.max(120) {
            // The first frames set everything up. Other programs slow some frames down, so the quick tenth says most.
            let mut ms: Vec<f64> = times[60..]
                .windows(2)
                .map(|t| (t[1] - t[0]).as_secs_f64() * 1000.0)
                .collect();
            ms.sort_by(f64::total_cmp);
            let at = |share: f64| ms[(ms.len() as f64 * share) as usize];
            println!(
                "{} frames at {}x{}: quick tenth {:.1} ms, middle {:.1} ms, slow tenth {:.1} ms",
                ms.len(),
                shot.size.x,
                shot.size.y,
                at(0.1),
                at(0.5),
                at(0.9)
            );
            for d in diagnostics.iter() {
                if let Some(v) = d.smoothed()
                    && d.path().as_str().ends_with("elapsed_gpu")
                    && v > 0.05
                {
                    println!("{:6.2} ms  {}", v, d.path());
                }
            }
            exit.write(AppExit::Success);
        }
        return;
    }
    let mut save = |path: String| {
        commands
            .spawn(Screenshot::image(target.0.clone()))
            .observe(save_to_disk(path));
    };
    if let Some(folder) = &shot.film {
        if *frame % 2 == 0 && *frame <= end {
            save(format!("{folder}/{:05}.png", *frame / 2));
        }
    } else if !shot.path.is_empty() {
        for (i, at) in shot.at.iter().enumerate() {
            if *frame == (at * 60.0) as u32 + 2 {
                save(if shot.at.len() == 1 {
                    shot.path.clone()
                } else {
                    shot.path.replace(".png", &format!("-{}.png", i + 1))
                });
            }
        }
    }
    // A few frames more, until the last picture has come back from the graphics card.
    if *frame == end + 20 {
        commands.spawn(Screenshot::image(target.0.clone())).observe(
            |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                exit.write(AppExit::Success);
            },
        );
    }
}
