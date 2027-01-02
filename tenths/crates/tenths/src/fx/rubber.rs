//! The marks that tyres leave. They stay until the track changes, so after a few laps you see where everybody drives.

use super::*;

/// So many pieces are drawn again each time one is added. The ones before them lie in meshes that never change.
const FRESH: usize = 240;
/// How many of those meshes there can be. The oldest goes first.
const LAID: usize = 48;

/// How dark the darkest rubber is.
const DARK: f32 = 0.80;

#[derive(Clone, Copy)]
struct Print {
    left: Vec3,
    right: Vec3,
    dark: f32,
}

#[derive(Resource, Default)]
pub struct Marks {
    pieces: Vec<(Print, Print)>,
    /// The prints of the wheels where they last were, rear ones first, and of the body on a wall.
    last: [[Option<Print>; 5]; SEATS],
    laid: VecDeque<Entity>,
}

pub fn mark_road(
    mut commands: Commands,
    seats: Query<(&Seat, &Seen)>,
    mut marks: ResMut<Marks>,
    view: Single<(&Mesh3d, &MeshMaterial3d<StandardMaterial>, &mut Aabb), With<MarksView>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let mut changed = false;
    for (seat, seen) in &seats {
        changed |= mark_one(seat, seen, &mut marks);
    }
    if !changed {
        return;
    }
    let (mesh, material, mut place) = view.into_inner();
    // The marks at the car, so they are drawn before its shade and the smoke.
    if let Some((_, last)) = marks.pieces.last() {
        place.center = last.left.into();
    }
    if marks.pieces.len() >= FRESH {
        let done = std::mem::take(&mut marks.pieces);
        let laid = commands.spawn((Mesh3d(meshes.add(marks_mesh(&done))), MeshMaterial3d(material.0.clone()), NotShadowCaster)).id();
        marks.laid.push_back(laid);
        if marks.laid.len() > LAID
            && let Some(oldest) = marks.laid.pop_front()
        {
            commands.entity(oldest).despawn();
        }
    }
    if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
        *mesh = marks_mesh(&marks.pieces);
    }
}

fn mark_one(seat: &Seat, seen: &Seen, marks: &mut Marks) -> bool {
    let car = &seat.race.car;
    let brakes = if seen.brake { smoothstep(8.0, 25.0, seen.speed) } else { 0.0 };
    let slides = car.drift as f32 * smoothstep(4.0, 14.0, seen.speed);
    let rear = slides.max(brakes * 0.45).max(spinning(seat, seen) * 0.8);
    // The front tyres only leave something when the brakes hold them.
    let front = brakes * (0.30 + 0.25 * slides);
    let mut changed = false;
    for (slot, i, dark) in [(0, 2, rear), (1, 3, rear), (2, 0, front), (3, 1, front)] {
        let wheel = &car.wheels[i];
        // On the land every wheel leaves a rut.
        let dark = if wheel.soft { smoothstep(3.0, 12.0, seen.speed) * 0.40 } else { dark };
        let hard_ground = wheel.soft || matches!(wheel.skin, Surface::Road | Surface::Wet);
        if !wheel.touching || !hard_ground || dark < 0.04 {
            marks.last[seat.no][slot] = None;
            continue;
        }
        let up = seen.rot * Vec3::Y;
        let at = wheel_contact(seen, seat, i) + up * 0.018;
        // Sideways the tyre draws a wider line.
        let wide = 0.13 + (car.slip() as f32).abs().min(0.45) * car.drift as f32 * 0.32;
        let side = seen.vel.cross(up).normalize_or(seen.rot * Vec3::X) * wide;
        let print = Print { left: at - side, right: at + side, dark: dark * between(0.85, 1.0) };
        if let Some(last) = marks.last[seat.no][slot] {
            let moved = last.left.distance(print.left);
            if moved < 0.35 {
                continue;
            }
            // A longer step is a respawn, not a slide.
            if moved < 6.0 {
                marks.pieces.push((last, print));
                changed = true;
            }
        }
        marks.last[seat.no][slot] = Some(print);
    }
    // The body leaves a scrape on walls.
    let scrape = &mut marks.last[seat.no][4];
    let off = knocked_off(seen);
    if seen.hit < 0.25 || seen.speed < 5.0 || off.dot(seen.rot * Vec3::Y) > 0.7 {
        *scrape = None;
        return changed;
    }
    let at = seen.hit_at + off * 0.02;
    let side = seen.vel.cross(off).normalize_or(seen.rot * Vec3::Y) * between(0.05, 0.16);
    let print = Print { left: at - side, right: at + side, dark: (seen.hit * 0.25).clamp(0.35, 0.95) };
    if let Some(last) = scrape.replace(print)
        && last.left.distance(print.left) < 4.0
    {
        marks.pieces.push((last, print));
        changed = true;
    }
    changed
}

pub fn wipe_marks(
    mut commands: Commands,
    mut changed: MessageReader<TrackChanged>,
    mut cleared: MessageReader<Cleared>,
    mut marks: ResMut<Marks>,
    mut bits: ResMut<Bits>,
    view: Single<&Mesh3d, With<MarksView>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if changed.read().last().is_some() || cleared.read().last().is_some() {
        for laid in marks.laid.drain(..) {
            commands.entity(laid).despawn();
        }
        *marks = Marks::default();
        bits.0.clear();
        if let Some(mut mesh) = meshes.get_mut(&view.0) {
            *mesh = marks_mesh(&[]);
        }
    }
}

fn marks_mesh(pieces: &[(Print, Print)]) -> Mesh {
    let mut net = Net::default();
    let rubber = |a: f32| LinearRgba::new(0.012, 0.012, 0.013, a);
    for (a, b) in pieces {
        let normal = (a.right - a.left).cross(b.left - a.left).normalize_or(Vec3::Y);
        let row = |p: &Print| [(0.0, 0.0), (0.10, 1.0), (0.50, 0.72), (0.90, 1.0), (1.0, 0.0)].map(|(t, on)| (p.left.lerp(p.right, t), rubber(on * p.dark * DARK)));
        let (near, far) = (row(a), row(b));
        for k in 0..4 {
            net.quad(
                [near[k].0, near[k + 1].0, far[k + 1].0, far[k].0],
                normal,
                [near[k].1, near[k + 1].1, far[k + 1].1, far[k].1],
                [Vec2::ZERO; 4],
            );
        }
    }
    net.mesh()
}
