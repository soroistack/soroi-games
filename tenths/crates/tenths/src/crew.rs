//! Who works at a race: the crew that leaves the car before the start, and marshals with flags on small decks along the
//! road.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::mesh::MeshTag;
use bevy::prelude::*;
use tenths_sim::Event;
use tenths_sim::track::{Node, Track};

use crate::folk::{Dress, Flag, Pose, tag, worker};
use crate::game::{Drive, Happened, Screen, Seat, Seen};
use crate::library::Library;
use crate::noise::smoothstep;
use crate::road::{coral, glyph};
use crate::shape::{Shape, Skin, on, rgb};
use crate::show::SHOW;
use crate::world::{Ground, Now, Soil, Stands};

pub struct CrewPlugin;

impl Plugin for CrewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Mood>().add_systems(Startup, dress).add_systems(Update, (muster, (work, signal, cheer)).chain());
    }
}

/// How the people around the track feel, eased, and the same a moment ago.
#[derive(Resource, Default)]
struct Mood {
    now: f32,
    before: f32,
    joy: f32,
}

#[derive(Resource)]
struct Wardrobe {
    crew: Vec<Handle<Mesh>>,
    /// Green, yellow and checkered.
    marshals: [Handle<Mesh>; 3],
    umbrella: Handle<Mesh>,
    gun: Handle<Mesh>,
    jack: Handle<Mesh>,
    board: Handle<Mesh>,
}

/// Somebody of the crew: where they work beside the car, when they go, and where they stand after that.
#[derive(Component, Clone, Copy)]
struct Hand {
    at: Vec2,
    /// Radians from the way the car looks, to the left.
    turn: f32,
    leaves: f32,
    to: Vec2,
    pose: Pose,
}

/// In the right hand. The first is true for what swings with it, and the other is its place while they work.
#[derive(Component)]
struct Prop(bool, Transform);

#[derive(Component)]
struct Marshal {
    pos: Vec3,
    finish: bool,
    /// Seconds the yellow flag stays out.
    yellow: f32,
}

/// Belongs to the race of this track.
#[derive(Component)]
struct Staff;

fn dress(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let steel = on(LinearRgba::rgb(0.40, 0.42, 0.44), Skin::Steel);
    let black = on(rgb(0.09, 0.10, 0.11), Skin::Painted);
    let red = on(coral(), Skin::Painted);
    let cream = on(rgb(0.93, 0.91, 0.86), Skin::Painted);

    let mut umbrella = Shape::default();
    umbrella.lathe(Vec3::ZERO, Vec3::Y * 1.25, &[(0.0, 0.014), (1.0, 0.012)], 6, |_| steel);
    let parts = 10;
    for i in 0..parts {
        let v = |i: usize, r: f32, y: f32| {
            let a = i as f32 / parts as f32 * PI * 2.0;
            Vec3::new(a.cos() * r, y, -a.sin() * r)
        };
        let color = if i % 2 == 0 { red } else { cream };
        for (a, b) in [((0.0, 1.27), (0.45, 1.19)), ((0.45, 1.19), (0.82, 0.98))] {
            let q = [v(i, b.0, b.1), v(i + 1, b.0, b.1), v(i + 1, a.0, a.1), v(i, a.0, a.1)];
            umbrella.quad(q, color);
            umbrella.quad([q[3], q[2], q[1], q[0]], color * 0.6);
        }
    }

    let mut gun = Shape::default();
    gun.lathe(Vec3::new(0.0, 0.0, 0.16), Vec3::new(0.0, 0.0, -0.22), &[(0.0, 0.05), (0.6, 0.055), (0.7, 0.03), (1.0, 0.028)], 9, |k| if k < 2 { red } else { steel });
    gun.cuboid(Transform::from_xyz(0.0, -0.09, 0.09), Vec3::new(0.045, 0.16, 0.06), black);

    // A trolley: two wheels, a long arm and a cross handle.
    let mut jack = Shape::default();
    jack.cuboid(Transform::from_xyz(0.0, 0.10, -0.75), Vec3::new(0.44, 0.07, 0.62), red);
    jack.cuboid(Transform::from_xyz(0.0, 0.17, -0.98), Vec3::new(0.30, 0.06, 0.12), black);
    for s in [-1.0f32, 1.0] {
        jack.lathe(Vec3::new(s * 0.24 - 0.03, 0.09, -0.52), Vec3::new(s * 0.24 + 0.03, 0.09, -0.52), &[(0.0, 0.0), (0.0, 0.09), (1.0, 0.09), (1.0, 0.0)], 12, |_| black);
        jack.tube(Vec3::new(s * 0.10, 0.12, -0.50), Vec3::new(s * 0.04, 0.98, 0.22), 0.02, steel);
    }
    jack.tube(Vec3::new(-0.24, 0.98, 0.22), Vec3::new(0.24, 0.98, 0.22), 0.022, black);

    let mut board = Shape::default();
    board.tube(Vec3::ZERO, Vec3::Y * 1.0, 0.016, steel);
    // Pole position. You are the only one, after all.
    board.cuboid(Transform::from_xyz(0.0, 1.24, 0.0), Vec3::new(0.66, 0.50, 0.03), black);
    board.cuboid(Transform::from_xyz(0.0, 0.985, 0.0), Vec3::new(0.66, 0.03, 0.04), red);
    for (i, letter) in "P1".chars().enumerate() {
        for (row, bits) in glyph(letter).into_iter().enumerate() {
            for col in (0..5).filter(|c| bits >> (4 - c) & 1 == 1) {
                let x = 0.255 - (i * 6 + col) as f32 * 0.050;
                for face in [1.0, -1.0] {
                    board.cuboid(Transform::from_xyz(x * face, 1.40 - row as f32 * 0.050, -0.012 * face), Vec3::new(0.050, 0.050, 0.012), cream);
                }
            }
        }
    }

    commands.insert_resource(Wardrobe {
        crew: (0..5).map(|i| meshes.add(worker(400 + i, Dress::Crew, None))).collect(),
        marshals: [Flag::Plain(rgb(0.10, 0.62, 0.30)), Flag::Plain(rgb(0.98, 0.80, 0.08)), Flag::Checkers].map(|f| meshes.add(worker(17, Dress::Marshal, Some(f)))),
        umbrella: meshes.add(umbrella.mesh()),
        gun: meshes.add(gun.mesh()),
        jack: meshes.add(jack.mesh()),
        board: meshes.add(board.mesh()),
    });
}

/// Where marshals stand: node, side, and whether it is the finish. They have a deck of their own, so it works over the
/// sea too.
fn places(track: &Track) -> Vec<(usize, f32, bool)> {
    let nodes = &track.nodes;
    let last = track.gates.len() - 1;
    let mut out: Vec<(usize, f32, bool)> = Vec::new();
    let mut wanted: Vec<(usize, bool)> = track.gates.iter().enumerate().map(|(i, g)| (if i == last { g.node + 3 } else { g.node.saturating_sub(7) }, i == last)).collect();
    wanted.extend((track.start.node + 70..nodes.len().saturating_sub(40)).step_by(110).map(|n| (n, false)));
    for (node, finish) in wanted {
        if out.len() > 13 {
            break;
        }
        let fits = |i: usize, side: f32| {
            let Some(n) = nodes.get(i) else { return false };
            let p = deck(n, side);
            let flat = n.road && n.up.y > 0.985 && n.dish == [0.0; 2] && n.water.is_none();
            // No other road above, below or beside it, and no hill in the way.
            let free = nodes.iter().enumerate().all(|(k, m)| k.abs_diff(i) < 26 || m.pos.as_vec3().xz().distance(p.xz()) > m.half as f32 + 3.0);
            let near = out.iter().all(|o| nodes[o.0].pos.distance(n.pos) > 38.0);
            flat && free && near && track.ground.high(p.x as f64, p.z as f64) < p.y as f64 + 0.05
        };
        let found = (0..12).flat_map(|k| [node + k, node.saturating_sub(k)]).find_map(|i| [1.0f32, -1.0].into_iter().find(|s| fits(i, *s)).map(|s| (i, s, finish)));
        out.extend(found);
    }
    out
}

fn deck(n: &Node, side: f32) -> Vec3 {
    n.at(side as f64 * (n.half + 1.75), 0.35).as_vec3()
}

/// The decks of the marshals, beside the wall.
pub fn posts(shape: &mut Shape, track: &Track) {
    let orange = on(rgb(0.95, 0.42, 0.08), Skin::Painted);
    let steel = on(LinearRgba::rgb(0.36, 0.38, 0.40), Skin::Steel);
    let cream = on(rgb(0.93, 0.91, 0.86), Skin::Painted);
    for (node, side, _) in places(track) {
        let n = &track.nodes[node];
        let p = deck(n, side);
        let turn = Transform::from_translation(p).looking_to(n.fwd.as_vec3().with_y(0.0), Vec3::Y);
        let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x * side, y, z);
        shape.cuboid(turn * Transform::from_xyz(0.0, -0.06, 0.0), Vec3::new(1.9, 0.10, 2.3), steel);
        for (x, z) in [(0.9, -1.1), (0.9, 1.1), (-0.85, -1.1), (-0.85, 1.1)] {
            shape.tube(v(x, 0.0, z), v(x, 1.08, z), 0.035, orange);
        }
        for y in [0.55, 1.08] {
            shape.tube(v(0.9, y, -1.1), v(0.9, y, 1.1), 0.032, orange);
            for z in [-1.1, 1.1] {
                shape.tube(v(0.9, y, z), v(-0.85, y, z), 0.032, orange);
            }
        }
        // A cloth on the outside and arms that carry the deck from the bridge.
        shape.cuboid(turn * Transform::from_xyz(side * 0.92, 0.56, 0.0), Vec3::new(0.03, 0.62, 2.1), cream);
        shape.cuboid(turn * Transform::from_xyz(side * 0.92, 0.56, 0.0), Vec3::new(0.04, 0.20, 2.1), orange);
        for z in [-0.8, 0.8] {
            shape.tube(v(0.75, -0.1, z), v(-1.2, -1.25, z), 0.06, steel);
        }
        let ground = track.ground.high(p.x as f64, p.z as f64) as f32;
        if p.y - ground < 5.0 {
            for z in [-1.0, 1.0] {
                let top = v(0.8, -0.1, z);
                shape.tube(top.with_y(ground - 0.5), top, 0.06, steel);
            }
        }
    }
}

fn muster(
    mut commands: Commands,
    now: Res<Now>,
    screen: Res<State<Screen>>,
    library: Res<Library>,
    soil: Option<Res<Soil>>,
    (kit, stands): (Res<Wardrobe>, Res<Stands>),
    staff: Query<Entity, With<Staff>>,
    mut was: Local<Option<(String, bool)>>,
) {
    let Some(soil) = soil else { return };
    let race = matches!(screen.get(), Screen::Race | Screen::Party | Screen::Replay | Screen::Menu | Screen::Challenge);
    let want = (now.track.clone(), race);
    let fresh = soil.is_added() || was.as_ref() != Some(&want);
    let Some(entry) = library.current().filter(|e| fresh && e.track.id == now.track) else { return };
    *was = Some(want);
    for e in &staff {
        commands.entity(e).despawn();
    }
    if !race {
        return;
    }
    let track = &entry.track;
    let cloth = soil.folk();
    for (node, side, finish) in places(track) {
        let n = &track.nodes[node];
        let pos = deck(n, side);
        // Half towards the cars that come.
        let to = (-n.fwd.as_vec3() - n.right().as_vec3() * side * 0.9).with_y(0.0).normalize_or(Vec3::Z);
        let turn = Quat::from_rotation_y(f32::atan2(-to.x, -to.z));
        commands.spawn((
            Staff,
            Marshal { pos, finish, yellow: 0.0 },
            Mesh3d(kit.marshals[if finish { 2 } else { 0 }].clone()),
            MeshMaterial3d(cloth.clone()),
            MeshTag::new(0),
            Transform::from_translation(pos).with_rotation(turn),
        ));
    }

    if !matches!(screen.get(), Screen::Race) {
        return;
    }
    let start = &track.start;
    let wall = start.half as f32 - 0.75;
    // Never further back than there is road.
    let room = (track.nodes[0].pos.distance(start.pos) as f32 - 1.0).clamp(2.0, 9.0);
    // The show films from the side across from the people, so who works there stays longest.
    let side = stands.close(start.pos.as_vec3()).map_or(1.0, |s| if (s - start.pos.as_vec3()).dot(start.right().as_vec3()) > 0.0 { 1.0 } else { -1.0 });
    let hands = [
        (Hand { at: Vec2::new(-1.45, -1.15), turn: -FRAC_PI_2, leaves: 5.45, to: Vec2::new(-wall, room), pose: Pose::Kneel }, Some(&kit.gun)),
        (Hand { at: Vec2::new(1.50, 1.45), turn: FRAC_PI_2, leaves: 5.05, to: Vec2::new(wall, room - 1.0), pose: Pose::Kneel }, Some(&kit.gun)),
        (Hand { at: Vec2::new(1.45, -0.05), turn: 0.35, leaves: 5.25, to: Vec2::new(wall, room - 2.2), pose: Pose::Hold }, Some(&kit.umbrella)),
        (Hand { at: Vec2::new(0.0, 3.05), turn: 0.0, leaves: 3.9, to: Vec2::new(-wall, room - 1.5), pose: Pose::Push }, Some(&kit.jack)),
        (Hand { at: Vec2::new(2.3, -4.0), turn: PI * 0.92, leaves: 5.75, to: Vec2::new(wall, room - 3.4), pose: Pose::Hold }, Some(&kit.board)),
    ];
    for (i, (mut hand, prop)) in hands.into_iter().enumerate() {
        hand.at.x *= side;
        hand.to.x *= side;
        hand.turn *= side;
        let mut who = commands.spawn((Staff, hand, Mesh3d(kit.crew[i].clone()), MeshMaterial3d(cloth.clone()), MeshTag::new(0), Transform::default()));
        if let Some(prop) = prop {
            let at = match i {
                0 | 1 => Transform::from_xyz(0.05, 0.62, -0.62),
                2 => Transform::from_xyz(0.20, 1.28, -0.51).with_rotation(Quat::from_rotation_z(0.06) * Quat::from_rotation_x(-0.10)),
                3 => Transform::from_xyz(0.0, 0.0, -0.62),
                _ => Transform::from_xyz(0.20, 1.40, -0.51),
            };
            who.with_child((Prop(i < 2, at), Mesh3d(prop.clone()), MeshMaterial3d(soil.painted()), at));
        }
    }
}

const JOG: f32 = 3.6;

fn work(
    time: Res<Time>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    mut clock: Local<(f32, String)>,
    mut hands: Query<(&Hand, &mut Transform, &mut MeshTag, &Children), Without<Prop>>,
    mut props: Query<(&Prop, &mut Transform)>,
) {
    let Some(drive) = drive else { return };
    let Some(track) = library.entries[drive.index].as_ref().map(|e| &e.track) else { return };
    // The clock of the show runs on behind it, until everybody stands at the wall.
    if drive.show > 0.0 {
        *clock = (SHOW - drive.show, track.id.clone());
    } else if clock.1 != track.id || drive.hurried() {
        *clock = (99.0, track.id.clone());
    } else {
        clock.0 += time.delta_secs();
    }
    let start = &track.start;
    let turn = Transform::from_translation(start.pos.as_vec3()).looking_to(start.fwd.as_vec3(), start.up.as_vec3());
    for (hand, mut place, mut what, children) in &mut hands {
        let run = (clock.0 - hand.leaves).max(0.0);
        let way = hand.to - hand.at;
        // First away from the car to the side, then back along the wall.
        let corner = Vec2::new(hand.to.x * 0.55, hand.at.y + (hand.to.y - hand.at.y) * 0.25);
        let (one, two) = (hand.at.distance(corner), corner.distance(hand.to));
        let gone = ((run - 0.35).max(0.0) * JOG).min(one + two);
        let there = gone >= one + two;
        let (spot, to) = if gone < one { (hand.at.lerp(corner, gone / one), corner - hand.at) } else { (corner.lerp(hand.to, (gone - one) / two.max(0.1)), way) };
        let moving = run > 0.0 && !there;
        let heading = f32::atan2(-to.x, -to.y);
        let face = if there {
            // Towards the road and the car.
            f32::atan2(spot.x, spot.y * 1.2)
        } else if moving {
            let k = smoothstep(0.0, 0.35, run);
            let d = (heading - hand.turn + PI).rem_euclid(2.0 * PI) - PI;
            hand.turn + d * k
        } else {
            hand.turn
        };
        *place = turn * Transform::from_xyz(spot.x, 0.0, spot.y).with_rotation(Quat::from_rotation_y(face));
        let stride = gone * 3.3;
        for child in children {
            if let Ok((Prop(true, at), mut prop)) = props.get_mut(*child) {
                // The same joints as in the shader.
                let much = if there { 0.0 } else { smoothstep(0.0, 0.4, run) };
                let (raise, elbow) = (stride.sin() * 0.8 * much, 0.22 + 0.68 * much);
                let reach = |a: f32, long: f32| Vec3::new(0.0, -a.cos(), -a.sin()) * long;
                let hand = Vec3::new(0.23, 1.38, 0.0) + reach(raise, 0.29) + reach(raise + elbow, 0.30);
                let held = Transform::from_translation(hand).with_rotation(Quat::from_rotation_x(raise + elbow - 0.9));
                *prop = if run > 0.0 { held } else { *at };
            }
        }
        let pose = if there {
            let best = drive.outcome.is_some_and(|o| o.delta.is_none_or(|d| d < 0));
            tag(if hand.pose == Pose::Hold { Pose::Hold } else if best { Pose::Cheer } else { Pose::Stand }, 0.0, 1.0)
        } else if moving {
            tag(match hand.pose { Pose::Push => Pose::Push, Pose::Hold => Pose::Carry, _ => Pose::Walk }, stride, smoothstep(0.0, 0.4, run))
        } else if hand.pose == Pose::Push {
            tag(Pose::Push, 0.0, 0.0)
        } else {
            tag(hand.pose, 0.0, if (clock.0 * 0.9).fract() < 0.7 { 1.0 } else { 0.0 })
        };
        what.set_if_neq(MeshTag::new(pose));
    }
}

/// Marshals show yellow where somebody crashed, green when a car comes, and the last one waves you over the line.
fn signal(time: Res<Time>, kit: Res<Wardrobe>, seats: Query<(&Seat, &Seen)>, mut happened: MessageReader<Happened>, mut marshals: Query<(&mut Marshal, &mut Mesh3d, &mut MeshTag)>) {
    let mut trouble: Vec<Vec3> = seats.iter().filter(|(_, seen)| seen.hit > 6.0).map(|(_, seen)| seen.pos).collect();
    for Happened(no, event) in happened.read() {
        if matches!(event, Event::Respawn | Event::Splash | Event::Missed) {
            trouble.extend(seats.iter().filter(|(s, _)| s.no == *no).map(|(_, seen)| seen.pos));
        }
    }
    for (mut marshal, mut mesh, mut what) in &mut marshals {
        marshal.yellow -= time.delta_secs();
        if trouble.iter().any(|p| p.distance(marshal.pos) < 90.0) {
            marshal.yellow = 3.5;
        }
        let near = seats.iter().map(|(_, seen)| seen.pos.distance(marshal.pos) - seen.speed * 0.9).fold(999.0, f32::min);
        let (flag, pose) = if marshal.finish {
            let done = seats.iter().any(|(s, _)| s.race.finished.is_some());
            (2, if near < 45.0 || done { Pose::Wave } else { Pose::Stand })
        } else if marshal.yellow > 0.0 {
            (1, Pose::Wave)
        } else {
            (0, if near < 40.0 { Pose::Show } else { Pose::Stand })
        };
        if mesh.0 != kit.marshals[flag] {
            mesh.0 = kit.marshals[flag].clone();
        }
        what.set_if_neq(MeshTag::new(tag(pose, 0.0, 1.0)));
    }
}

/// People stand up for a jump, at the start and at a finish, and go wild about a new best time.
fn cheer(time: Res<Time>, screen: Res<State<Screen>>, drive: Option<Res<Drive>>, seats: Query<(&Seat, &Seen)>, stands: Res<Stands>, soil: Option<Res<Soil>>, mut mood: ResMut<Mood>, mut grounds: ResMut<Assets<Ground>>) {
    let (Some(soil), Some(drive)) = (soil, drive) else { return };
    let Some((seat, seen)) = seats.iter().min_by(|(_, a), (_, b)| stands.near(b.pos).total_cmp(&stands.near(a.pos))) else { return };
    let race = matches!(screen.get(), Screen::Race | Screen::Party | Screen::Replay);
    let car = &seat.race.car;
    let best = drive.outcome.is_some_and(|o| o.delta.is_none_or(|d| d < 0));
    let want = if drive.show > 0.0 {
        0.5
    } else if drive.counting().is_some() {
        0.62
    } else if seat.race.finished.is_some() {
        if best { 1.2 } else { 0.75 }
    } else if race && (drive.go() || seat.race.time() < 2500 && seat.race.started) {
        1.05
    } else if car.air_time > 0.12 && seen.speed > 10.0 {
        1.1
    } else {
        0.0
    };
    let dt = time.delta_secs();
    let ease = |now: f32, want: f32, up: f32, down: f32| now + (want - now) * (1.0 - (-dt / if want > now { up } else { down }).exp());
    mood.now = ease(mood.now, want, 0.16, 1.6);
    mood.before = ease(mood.before, mood.now, 0.40, 0.9);
    let joy = if race && best && seat.race.finished.is_some() { smoothstep(14.0, 9.0, drive.done) } else { 0.0 };
    mood.joy = ease(mood.joy, joy, 0.25, 0.4);
    soil.stir(&mut grounds, [seen.pos.extend(if race || screen.get().flies() { seen.speed } else { 0.0 }), Vec4::new(mood.now, mood.before, mood.joy, 0.0)]);
}
