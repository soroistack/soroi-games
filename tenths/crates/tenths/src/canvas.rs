//! The render scale: the world is drawn into a smaller picture, and a second camera stretches it over the window and draws
//! the words on it in full size. With the dynamic resolution the picture shrinks only while the frame rate drops.

use bevy::asset::uuid_handle;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Extent3d, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::ui::UiSystems;
use bevy::window::{Monitor, PrimaryWindow, WindowRef};

use crate::camera::Eye;
use crate::game::{Moved, Screen, Seat};
use crate::graphics::{LIMITS, Measure, SCALES};
use crate::settings::Settings;
use crate::shot::Shot;
use crate::sky::add_shader;

mod quarters;

pub use quarters::Quarters;

const SHADER: Handle<Shader> = uuid_handle!("7d0b52f3-2c1e-4b8a-9e64-c5a1f3807b2d");

pub struct CanvasPlugin;

impl Plugin for CanvasPlugin {
    fn build(&self, app: &mut App) {
        // Pictures and films have a target of their own.
        if app.world().get_resource::<Shot>().is_some_and(|s| !s.canvas) {
            return;
        }
        add_shader(app, &SHADER, include_str!("canvas.wesl"), "tenths/canvas.wesl");
        app.add_plugins(UiMaterialPlugin::<Sheet>::default())
            .init_resource::<Canvas>()
            .init_resource::<Quarters>()
            .add_systems(PreUpdate, (adapt, quarters::lay, stretch).chain().after(Moved))
            .add_systems(PostUpdate, quarters::words.before(UiSystems::Prepare));
    }
}

/// The small picture over the whole window.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Sheet {
    #[texture(0)]
    #[sampler(1)]
    picture: Handle<Image>,
}

impl UiMaterial for Sheet {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

struct Open {
    picture: Handle<Image>,
    sheet: Handle<Sheet>,
    /// The camera and the node that show it.
    parts: [Entity; 2],
    size: UVec2,
    scale: f32,
}

#[derive(Resource, Default)]
struct Canvas {
    open: Option<Open>,
    /// Steps of the `SCALES` below what the settings say.
    down: usize,
    /// Seconds and pictures since the last look at the frame rate.
    sum: f32,
    count: u32,
    /// Seconds in which it was quick enough, since the last step up, and to wait before the next one.
    calm: f32,
    tried: f32,
    wait: f32,
}

/// Seconds between two looks, and the least to wait before a step up.
const LOOK: f32 = 0.5;
const WAIT: f32 = 4.0;

fn adapt(time: Res<Time<Real>>, settings: Res<Settings>, measure: Res<Measure>, monitors: Query<&Monitor>, mut canvas: ResMut<Canvas>) {
    let graphics = settings.graphics();
    if graphics.dynamic == 0 || measure.runs() {
        (canvas.down, canvas.sum, canvas.count) = (0, 0.0, 0);
        return;
    }
    let dt = time.delta_secs();
    // A frame that lays a track says nothing about the others.
    if dt > 0.2 {
        return;
    }
    canvas.sum += dt;
    canvas.count += 1;
    canvas.tried += dt;
    if canvas.sum < LOOK {
        return;
    }
    let mean = canvas.sum / canvas.count as f32;
    (canvas.sum, canvas.count) = (0.0, 0);
    // More than 60 is nice to have, but not worth a coarser picture.
    let screen = monitors.iter().filter_map(|m| m.refresh_rate_millihertz).max().map_or(60, |r| r / 1000);
    let rate = [60, LIMITS[settings.limit], screen].into_iter().filter(|r| *r > 0).min().unwrap_or(60);
    let goal = 1.0 / rate as f32;
    if mean > goal * 1.12 {
        // The last step up was one too many, so the next one comes later.
        canvas.wait = if canvas.tried < WAIT { (canvas.wait * 2.0).clamp(WAIT, 60.0) } else { WAIT };
        canvas.calm = 0.0;
        canvas.down = (canvas.down + 1).min(graphics.scale);
    } else if mean < goal * 1.05 && canvas.down > 0 {
        canvas.calm += LOOK;
        if canvas.calm >= canvas.wait {
            (canvas.calm, canvas.tried) = (0.0, 0.0);
            canvas.down -= 1;
        }
    }
}

fn stretch(
    mut commands: Commands,
    screen: Res<State<Screen>>,
    settings: Res<Settings>,
    seats: Query<&Seat>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    shot: Option<Res<Shot>>,
    mut canvas: ResMut<Canvas>,
    (mut images, mut sheets): (ResMut<Assets<Image>>, ResMut<Assets<Sheet>>),
    mut eyes: Query<(Entity, &Eye, &mut RenderTarget, &mut Projection)>,
) {
    let (full, wide) = match (window, shot) {
        (Some(window), _) => (window.physical_size(), window.width()),
        (_, Some(shot)) => (shot.size, shot.size.x as f32),
        _ => return,
    };
    // A window in the taskbar has no size.
    if full.min_element() == 0 {
        return;
    }
    let Some((eye, _, mut target, mut projection)) = eyes.iter_mut().find(|e| e.1.0 == 0) else { return };
    let graphics = settings.graphics();
    // Several views have pictures of their own, see `quarters`.
    let one = *screen.get() != Screen::Party && seats.iter().len() < 2;
    if !one || graphics.dynamic == 0 && SCALES[graphics.scale] == 1.0 {
        if let Some(open) = canvas.open.take() {
            *target = RenderTarget::Window(WindowRef::Primary);
            projection.set_changed();
            commands.entity(eye).insert(IsDefaultUiCamera);
            for part in open.parts {
                commands.entity(part).despawn();
            }
        }
        return;
    }
    let share = SCALES[graphics.scale.saturating_sub(canvas.down)];
    let size = (full.as_vec2() * share).round().as_uvec2().max(UVec2::ONE);
    // Places on the screen stay the same for the words that follow a car.
    let scale = size.x as f32 / wide;
    if canvas.open.as_ref().is_some_and(|o| o.size == size && o.scale == scale) {
        return;
    }
    let extent = Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 };
    if let Some(open) = &mut canvas.open {
        (open.size, open.scale) = (size, scale);
        if let Some(mut picture) = images.get_mut(&open.picture) {
            picture.resize(extent);
        }
        // The sheet holds on to the old picture until it changes too.
        if let Some(mut sheet) = sheets.get_mut(&open.sheet) {
            sheet.picture = open.picture.clone();
        }
    } else {
        let mut picture = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
        // Only the graphics card writes it.
        picture.data = None;
        // Every frame draws it anew. To copy the old one over on a new size is not allowed for it and ends the game.
        picture.copy_on_resize = false;
        picture.sampler = ImageSampler::linear();
        let picture = images.add(picture);
        let sheet = sheets.add(Sheet { picture: picture.clone() });
        let camera = commands.spawn((Camera2d, Camera { order: 5, ..default() }, Msaa::Off, RenderLayers::none(), IsDefaultUiCamera)).id();
        let node = commands
            .spawn((
                UiTargetCamera(camera),
                GlobalZIndex(-1000),
                Pickable::IGNORE,
                Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
                MaterialNode(sheet.clone()),
            ))
            .id();
        commands.entity(eye).remove::<IsDefaultUiCamera>();
        canvas.open = Some(Open { picture, sheet, parts: [camera, node], size, scale });
    }
    if let Some(open) = &canvas.open {
        *target = RenderTarget::Image(ImageRenderTarget { handle: open.picture.clone(), scale_factor: scale });
        projection.set_changed();
    }
}
