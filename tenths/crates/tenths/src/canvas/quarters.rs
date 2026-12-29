//! Each of several views gets a small picture of its own, laid over its part of the window. Before that every view smoothed
//! and toned the whole window once more, and none could draw fewer pixels when four of them are too much. The words of a
//! view stay in full size, because a camera of their own draws them on top.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ImageRenderTarget, RenderTarget, Viewport};
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::window::{PrimaryWindow, WindowRef};

use super::{Canvas, Sheet};
use crate::camera::{Eye, place};
use crate::game::Seat;
use crate::graphics::SCALES;
use crate::settings::Settings;
use crate::shot::Shot;

/// The coarsest that a small view gets, one of the `SCALES`.
const LEAST: usize = 1;

struct Part {
    eye: Entity,
    /// Draws the picture and the words.
    camera: Entity,
    node: Entity,
    picture: Handle<Image>,
    sheet: Handle<Sheet>,
    size: UVec2,
    scale: f32,
}

#[derive(Resource, Default)]
pub struct Quarters {
    parts: Vec<Part>,
    window: UVec2,
}

impl Quarters {
    pub fn on(&self) -> bool {
        !self.parts.is_empty()
    }
}

/// Draws after the view with this number and before the podium.
fn over(no: usize, port: Viewport) -> Camera {
    Camera { order: no as isize + 1, viewport: Some(port), ..default() }
}

pub(super) fn lay(
    mut commands: Commands,
    seats: Query<&Seat>,
    settings: Res<Settings>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    shot: Option<Res<Shot>>,
    canvas: Res<Canvas>,
    mut quarters: ResMut<Quarters>,
    (mut images, mut sheets): (ResMut<Assets<Image>>, ResMut<Assets<Sheet>>),
    mut eyes: Query<(Entity, &Eye, &mut Camera, &mut RenderTarget, &mut Projection)>,
    mut roots: Query<&mut UiTargetCamera>,
) {
    let count = seats.iter().len();
    let (full, wide) = match (window, shot) {
        (Some(window), _) => (window.physical_size(), window.width()),
        (_, Some(shot)) => (shot.size, shot.size.x as f32),
        _ => return,
    };
    if full.min_element() == 0 {
        return;
    }
    let known = count == quarters.parts.len() && quarters.parts.iter().all(|p| eyes.contains(p.eye));
    if quarters.on() && !known {
        for part in quarters.parts.drain(..) {
            if let Ok((eye, no, mut camera, mut target, mut projection)) = eyes.get_mut(part.eye) {
                camera.viewport = (count > 1 && no.0 < count).then(|| place(no.0, count, full));
                *target = RenderTarget::Window(WindowRef::Primary);
                projection.set_changed();
                if no.0 == 0 {
                    commands.entity(eye).insert(IsDefaultUiCamera);
                }
            }
            for mut root in &mut roots {
                if root.0 == part.camera {
                    root.0 = part.eye;
                }
            }
            commands.entity(part.node).despawn();
            commands.entity(part.camera).despawn();
        }
        return;
    }
    // The picture of a single view goes first, and every view needs its camera.
    if count < 2 || canvas.open.is_some() || eyes.iter().len() != count {
        return;
    }
    let most = settings.graphics().scale;
    let share = SCALES[most.saturating_sub(canvas.down).max(LEAST.min(most))];
    let fresh = !quarters.on();
    let moved = std::mem::replace(&mut quarters.window, full) != full;
    for (entity, eye, mut camera, mut target, mut projection) in &mut eyes {
        let port = place(eye.0, count, full);
        let size = (port.physical_size.as_vec2() * share).round().as_uvec2().max(UVec2::ONE);
        // Places in the view stay the same for the words that follow a car.
        let scale = size.x as f32 / (port.physical_size.x as f32 * wide / full.x as f32);
        let picture = if fresh {
            let mut picture = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
            // Only the graphics card writes it.
            picture.data = None;
            picture.sampler = ImageSampler::linear();
            let picture = images.add(picture);
            let sheet = sheets.add(Sheet { picture: picture.clone() });
            let words = commands.spawn((Camera2d, over(eye.0, port), Msaa::Off, RenderLayers::none())).id();
            let node = commands
                .spawn((
                    UiTargetCamera(words),
                    GlobalZIndex(-1000),
                    Pickable::IGNORE,
                    Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
                    MaterialNode(sheet.clone()),
                ))
                .id();
            if eye.0 == 0 {
                commands.entity(entity).remove::<IsDefaultUiCamera>();
                commands.entity(words).insert(IsDefaultUiCamera);
            }
            quarters.parts.push(Part { eye: entity, camera: words, node, picture: picture.clone(), sheet, size, scale });
            picture
        } else {
            let Some(part) = quarters.parts.iter_mut().find(|p| p.eye == entity) else { continue };
            if moved {
                commands.entity(part.camera).insert(over(eye.0, port));
            }
            if part.size == size && part.scale == scale {
                continue;
            }
            (part.size, part.scale) = (size, scale);
            if let Some(mut picture) = images.get_mut(&part.picture) {
                picture.resize(Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 });
            }
            // The sheet holds on to the old picture until it changes too.
            if let Some(mut sheet) = sheets.get_mut(&part.sheet) {
                sheet.picture = part.picture.clone();
            }
            part.picture.clone()
        };
        camera.viewport = None;
        *target = RenderTarget::Image(ImageRenderTarget { handle: picture, scale_factor: scale });
        projection.set_changed();
    }
}

/// Words that belong to a view go to the camera over its picture.
pub(super) fn words(quarters: Res<Quarters>, mut roots: Query<&mut UiTargetCamera>) {
    if !quarters.on() {
        return;
    }
    for mut root in &mut roots {
        if let Some(part) = quarters.parts.iter().find(|p| p.eye == root.0) {
            root.0 = part.camera;
        }
    }
}
