//! Living faces: eyes that look and blink, brows and a mouth that show what the soldier goes through.
//! The skin with the white of the eye rides on the head, the moving pieces hang on it and are only written when they move.

use std::f32::consts::TAU;

use bevy::prelude::*;
use kickback_sim::squads::Signal;
use kickback_sim::{Event, Look as Style, Part, Soldier};

use super::{Dressed, Frame, lerp, smooth};
use crate::soldier_view::{HEAD_SCALE, Shape, SoldierRig, arc, flat, poly, rgb, tone, vgrad};
use crate::wardrobe::SKIN as SKINS;
use crate::{Sim, SimEvent};

/// Eye, brow and mouth in head space for the red kit and the blue one.
const EYE: [Vec2; 2] = [vec2(4.2, 5.75), vec2(4.1, 5.2)];
const BROW: [Vec2; 2] = [vec2(4.3, 6.65), vec2(4.2, 6.15)];
const MOUTH: [Vec2; 2] = [vec2(3.4, 2.4), vec2(4.6, 2.35)];
/// The lid hangs from here over the eye and covers it at this scale.
const LID_TOP: f32 = 0.85;
const LID_LENGTH: f32 = 1.7;
/// How far the pupil gets from the middle of the eye.
const GAZE: Vec2 = vec2(0.5, 0.26);
/// A grenade this near draws the eyes.
const GRENADE_NEAR: f32 = 170.0;
const BLAST_NEAR: f32 = 480.0;

/// Brows for dark, red and grey hair, as in `wardrobe`.
const HAIR: [(f32, f32, f32); 3] = [(0.10, 0.07, 0.05), (0.40, 0.16, 0.06), (0.50, 0.50, 0.48)];

const SKIN: usize = 0;
const PUPIL: usize = 1;
const LID: usize = 2;
const BROWS: usize = 3;
const LIPS: usize = 4;

const SHUT: usize = 0;
const TEETH: usize = 1;
const SHOUT: usize = 2;
const PAIN: usize = 3;

pub struct FacePlugin;

impl Plugin for FacePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, make_faces).add_systems(Update, (grow, live).chain().after(Dressed));
    }
}

#[derive(Resource)]
pub struct FaceArt {
    /// The white of the eye per kit and skin, in head space.
    eyes: [[Handle<Mesh>; SKINS.len()]; 2],
    /// A shut eye for the dead, the same way.
    shut: [[Handle<Mesh>; SKINS.len()]; 2],
    /// For a face whose eyes are behind glass.
    blank: Handle<Mesh>,
    lids: [Handle<Mesh>; SKINS.len()],
    /// Per skin, by `SHUT` to `PAIN`.
    mouths: [[Handle<Mesh>; 4]; SKINS.len()],
    /// The shemagh over the mouth.
    cloth: Handle<Mesh>,
    brows: [Handle<Mesh>; 3],
    pupil: Handle<Mesh>,
}

#[derive(Clone, Copy, PartialEq)]
enum Mouth {
    Bare,
    /// Under the shemagh, which moves with the words.
    Cloth,
    /// Behind a mask.
    Hidden,
}

/// What glasses, masks and night vision leave to see: the eyes, and the mouth.
fn shows(role: usize, look: &Style) -> (bool, Mouth) {
    let worn = look.style(Part::Eyes);
    let mouth = match worn {
        0 if role == 0 => Mouth::Cloth,
        0..=3 => Mouth::Bare,
        _ => Mouth::Hidden,
    };
    (!matches!(worn, 2 | 3 | 5) && look.style(Part::Head) != 6, mouth)
}

impl FaceArt {
    /// The shut eye that lies over the head of a dead man, if it shows at all.
    pub fn asleep(&self, role: usize, look: &Style) -> Option<Handle<Mesh>> {
        shows(role, look).0.then(|| self.shut[role][usize::from(look.style(Part::Skin))].clone())
    }
}

#[derive(Component)]
struct FacePiece;

/// Sits on the rig's root.
#[derive(Component)]
struct Face {
    parts: [Entity; 5],
    skin: usize,
    cloth: bool,
    clock: f32,
    count: u32,
    blink_at: f32,
    glance: Vec2,
    glance_at: f32,
    /// Seconds left of each.
    shout: f32,
    pain: f32,
    startle: f32,
    /// A point in the world that draws the eyes, and the seconds left of it.
    danger: (Vec2, f32),
    signal: Signal,
    look: Look,
    drawn: Look,
    mouth: usize,
}

#[derive(Clone, Copy)]
struct Look {
    gaze: Vec2,
    /// 0 wide open, 1 shut.
    lid: f32,
    brow: f32,
    /// Over 0 raises the end at the nose: fear. Under 0 is anger.
    tilt: f32,
    /// How far a shout blows out the cloth over the mouth.
    puff: f32,
}

const CALM: Look = Look { gaze: Vec2::ZERO, lid: 0.2, brow: 0.0, tilt: 0.0, puff: 0.0 };

/// The same 0..1 for the same seed and number.
pub(super) fn noise(seed: u32, n: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9) ^ n.wrapping_mul(0x85EB_CA6B);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1 << 24) as f32
}

fn eye(shape: &mut Shape, at: Vec2, skin: LinearRgba) {
    let oval = |rx: f32, ry: f32| -> Vec<Vec2> { arc(Vec2::ZERO, 1.0, 0.0, TAU, 14).iter().map(|p| at + *p * vec2(rx, ry)).collect() };
    shape.fill(&oval(1.4, 1.02), flat(tone(skin, 0.42)));
    shape.fill(&oval(1.1, 0.74), flat(rgb(0.80, 0.78, 0.73)));
}

fn make_faces(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let mut add = |s: Shape| meshes.add(s.mesh());
    let skins = SKINS.map(|(r, g, b)| rgb(r, g, b));
    let dark = rgb(0.07, 0.025, 0.02);
    let ivory = rgb(0.74, 0.70, 0.60);

    let eyes = EYE.map(|at| {
        skins.map(|skin| {
            let mut s = Shape::default();
            eye(&mut s, at, skin);
            add(s)
        })
    });
    let shut = EYE.map(|at| {
        skins.map(|skin| {
            let mut s = Shape::default();
            let lid: Vec<Vec2> = arc(Vec2::ZERO, 1.0, 0.0, TAU, 14)[..14].iter().map(|p| at + *p * vec2(1.65, 1.2)).collect();
            s.fill(&lid, flat(tone(skin, 0.86)));
            s.fill(&poly(&[(at.x - 1.2, at.y - 0.1), (at.x, at.y - 0.55), (at.x + 1.2, at.y - 0.15), (at.x, at.y - 0.25)]), flat(tone(skin, 0.25)));
            add(s)
        })
    });
    let mut blank = Shape::default();
    blank.fill(&arc(vec2(0.0, 5.0), 0.05, 0.0, TAU, 4)[..4], flat(tone(skins[0], 0.7)));

    let lids = skins.map(|skin| {
        let mut s = Shape::default();
        s.fill(&poly(&[(-0.8, 0.12), (0.8, 0.12), (1.3, -0.4), (1.2, -1.0), (-1.2, -1.0), (-1.3, -0.4)]), flat(tone(skin, 0.86)));
        s.fill(&poly(&[(-1.25, -0.82), (1.25, -0.82), (1.2, -1.02), (-1.2, -1.02)]), flat(tone(skin, 0.2)));
        add(s)
    });

    let mouths = skins.map(|skin| {
        let lip = tone(skin, 0.62);
        let mut shut = Shape::default();
        shut.fill(&poly(&[(-0.9, -0.5), (0.7, -0.5), (0.8, 0.0), (-1.0, -0.05)]), flat(tone(skin, 0.84)));
        shut.fill(&poly(&[(-1.1, -0.18), (0.85, -0.02), (0.85, 0.28), (-1.1, 0.12)]), flat(tone(skin, 0.3)));

        let mut teeth = Shape::default();
        teeth.fill(&poly(&[(-1.4, -0.5), (0.85, -0.75), (0.95, 0.6), (-1.3, 0.45)]), flat(lip));
        teeth.fill(&poly(&[(-1.15, -0.32), (0.8, -0.5), (0.85, 0.4), (-1.05, 0.28)]), flat(ivory));
        teeth.fill(&poly(&[(-1.15, -0.1), (0.82, -0.14), (0.82, 0.06), (-1.15, 0.06)]), flat(dark));

        // The jaw drops under the chin of the head art, so a shout changes the outline of the face.
        let mut shout = Shape::default();
        shout.inked(&poly(&[(-1.7, -0.9), (0.9, -0.9), (0.75, -1.9), (-0.3, -2.3), (-1.5, -1.7)]), flat(tone(skin, 0.86)));
        shout.fill(&poly(&[(-1.2, 0.6), (0.95, 0.85), (1.0, -1.2), (0.2, -1.6), (-0.9, -1.2)]), flat(lip));
        shout.fill(&poly(&[(-0.95, 0.4), (0.9, 0.62), (0.85, -1.05), (0.15, -1.35), (-0.7, -1.0)]), flat(dark));
        shout.fill(&poly(&[(-0.85, 0.38), (0.88, 0.58), (0.86, 0.2), (-0.75, 0.05)]), flat(ivory));
        shout.fill(&poly(&[(-0.4, -0.75), (0.75, -0.7), (0.65, -1.05), (0.1, -1.25)]), flat(rgb(0.36, 0.13, 0.11)));

        let mut pain = Shape::default();
        pain.fill(&poly(&[(-1.6, -0.75), (-0.9, 0.5), (0.9, 0.7), (1.0, -0.45), (0.0, -0.4)]), flat(lip));
        pain.fill(&poly(&[(-1.2, -0.42), (-0.75, 0.28), (0.85, 0.46), (0.88, -0.2), (0.0, -0.16)]), flat(ivory));
        pain.fill(&poly(&[(-1.1, -0.12), (0.88, 0.06), (0.88, 0.22), (-1.0, 0.06)]), flat(dark));
        [shut, teeth, shout, pain].map(&mut add)
    });

    let shemagh = tone(rgb(0.42, 0.36, 0.26), 0.92);
    let mut cloth = Shape::default();
    cloth.fill(&poly(&[(2.8, 2.0), (2.6, -0.2), (1.7, -1.1), (-0.2, -0.9), (-0.6, 1.9)]), vgrad(shemagh, -2.4, 11.6));
    cloth.fill(&poly(&[(2.7, 0.75), (0.2, 0.1), (0.1, -0.12), (2.65, 0.4)]), flat(tone(shemagh, 0.5)));
    cloth.fill(&poly(&[(2.2, -0.5), (0.6, -0.65), (0.5, -0.85), (2.0, -0.8)]), flat(tone(shemagh, 0.55)));

    let brows = std::array::from_fn(|i| {
        let (h, (r, g, b)) = ([0.3, 0.42, 0.55][i], HAIR[i]);
        let mut s = Shape::default();
        s.fill(&poly(&[(-1.35, -0.25), (-0.7, h - 0.1), (0.9, h), (1.15, -0.2), (0.7, -0.22), (-0.6, -0.12)]), flat(rgb(r, g, b)));
        add(s)
    });
    let mut pupil = Shape::default();
    pupil.fill(&arc(Vec2::ZERO, 0.56, 0.0, TAU, 10), flat(rgb(0.13, 0.08, 0.05)));
    pupil.fill(&arc(vec2(0.18, 0.2), 0.15, 0.0, TAU, 6), flat(rgb(0.85, 0.85, 0.82)));

    let art = FaceArt { eyes, shut, blank: add(blank), lids, mouths, cloth: add(cloth), brows, pupil: add(pupil) };
    commands.insert_resource(art);
}

fn grow(mut commands: Commands, sim: Res<Sim>, art: Res<FaceArt>, rigs: Query<(Entity, &SoldierRig, &Frame), Without<Face>>) {
    for (root, rig, frame) in &rigs {
        if !frame.shown {
            continue;
        }
        let Some(look) = sim.0.soldier(rig.id).map(|s| s.look) else { continue };
        let (skin, role) = (usize::from(look.style(Part::Skin)), frame.role);
        let hair = match look.style(Part::Face) {
            4 => 1,
            5 => 2,
            _ => 0,
        };
        let (eyes, mouth) = shows(role, &look);
        let base = if eyes { &art.eyes[role][skin] } else { &art.blank };
        let lips = if mouth == Mouth::Cloth { &art.cloth } else { &art.mouths[skin][SHUT] };
        let mut piece = |mesh: &Handle<Mesh>, at: Vec3, parent: Entity, seen: bool| {
            commands.spawn((FacePiece, Mesh2d(mesh.clone()), MeshMaterial2d(frame.paint[0].clone()), Transform::from_translation(at), if seen { Visibility::Inherited } else { Visibility::Hidden }, ChildOf(parent))).id()
        };
        let head = piece(base, frame.neck.extend(0.091), root, true);
        let parts = [
            head,
            piece(&art.pupil, EYE[role].extend(0.0015), head, eyes),
            piece(&art.lids[skin], (EYE[role] + vec2(0.0, LID_TOP)).extend(0.003), head, eyes),
            piece(&art.brows[hair], BROW[role].extend(0.0045), head, eyes),
            piece(lips, MOUTH[role].extend(0.0015), head, mouth != Mouth::Hidden),
        ];
        commands.entity(root).insert(Face {
            parts,
            skin,
            cloth: mouth == Mouth::Cloth,
            clock: 0.0,
            count: 0,
            blink_at: 1.0 + 4.0 * noise(rig.id, 4),
            glance: Vec2::X,
            glance_at: 0.0,
            shout: 0.0,
            pain: 0.0,
            startle: 0.0,
            danger: (Vec2::ZERO, 0.0),
            signal: Signal::None,
            look: CALM,
            // Far from any real look, so the first frame writes all pieces.
            drawn: Look { gaze: Vec2::splat(9.0), lid: 9.0, brow: 9.0, tilt: 9.0, puff: 9.0 },
            mouth: SHUT,
        });
    }
}

fn live(
    time: Res<Time>,
    sim: Res<Sim>,
    art: Res<FaceArt>,
    mut events: MessageReader<SimEvent>,
    mut faces: Query<(&SoldierRig, &Frame, &mut Face)>,
    mut pieces: Query<(&mut Transform, &mut Mesh2d, &mut Visibility), With<FacePiece>>,
) {
    let world = &sim.0;
    for SimEvent(event) in events.read() {
        match *event {
            Event::Hit { victim, attacker, .. } => {
                if let Some((.., mut face)) = faces.iter_mut().find(|(rig, ..)| rig.id == victim) {
                    face.pain = 0.9;
                    if let Some(from) = world.soldier(attacker).filter(|a| a.id != victim) {
                        face.danger = (from.head_center(), 1.4);
                    }
                }
            }
            Event::Killed { killer: Some(killer), victim, .. } if killer != victim => shout(&mut faces, killer, 0.7),
            Event::GrenadeThrown { id, .. } => shout(&mut faces, id, 0.7),
            Event::ReloadStarted { id } => {
                if faces.iter().any(|(rig, frame, _)| rig.id == id && frame.fear > 0.25) {
                    shout(&mut faces, id, 0.8);
                }
            }
            Event::Explosion { pos, .. } => {
                for (_, frame, mut face) in &mut faces {
                    if frame.shown && frame.origin.distance_squared(pos) < BLAST_NEAR * BLAST_NEAR {
                        face.startle = 0.7;
                        face.danger = (pos, 0.9);
                    }
                }
            }
            _ => {}
        }
    }

    let dt = time.delta_secs();
    for (rig, frame, mut face) in &mut faces {
        let face = &mut *face;
        let head = face.parts[SKIN];
        let Ok((mut at, _, mut seen)) = pieces.get_mut(head) else { continue };
        seen.set_if_neq(if frame.shown { Visibility::Inherited } else { Visibility::Hidden });
        let Some(s) = world.soldier(rig.id).filter(|_| frame.shown) else { continue };
        let mirror = if frame.head_back { -1.0 } else { 1.0 };
        *at = Transform { translation: frame.neck.extend(0.091), rotation: Quat::from_rotation_z(frame.head_angle), scale: vec3(HEAD_SCALE * mirror, HEAD_SCALE, 1.0) };

        face.clock += dt;
        for left in [&mut face.shout, &mut face.pain, &mut face.startle, &mut face.danger.1] {
            *left = (*left - dt).max(0.0);
        }
        if s.signal != face.signal {
            face.signal = s.signal;
            if !matches!(s.signal, Signal::None | Signal::Yes) {
                face.shout = 0.8;
            }
        }
        if let Some(grenade) = world.grenades.iter().find(|g| g.owner != rig.id && g.pos.distance_squared(frame.origin) < GRENADE_NEAR * GRENADE_NEAR) {
            face.danger = (grenade.pos, 0.3);
            face.startle = face.startle.max(0.2);
        }

        let (mut goal, mouth) = mood(face, frame, s);
        let quiet = frame.shot_age > 4.0 && frame.fear < 0.1 && !s.aiming;
        if face.clock > face.glance_at {
            face.count += 1;
            let r = noise(rig.id, face.count + 100);
            // Mostly along the aim, now and then up, down or back.
            face.glance = if quiet && r > 0.45 { vec2(lerp(-1.0, 0.6, noise(rig.id, face.count + 400)), lerp(-0.7, 0.7, r)) } else { Vec2::ZERO };
            face.glance_at = face.clock + 0.7 + 2.4 * noise(rig.id, face.count + 200);
        }
        let to = if face.danger.1 > 0.0 { frame.local(face.danger.0) - frame.neck } else { Vec2::from_angle(frame.aim) * vec2(frame.face, 1.0) };
        let to = Vec2::from_angle(-frame.head_angle).rotate(to).normalize_or(Vec2::X) * vec2(mirror, 1.0);
        let to = if quiet && face.danger.1 == 0.0 && face.glance != Vec2::ZERO { face.glance } else { to };
        goal.gaze = to * GAZE;

        let ease = |rate: f32| 1.0 - (-rate * dt).exp();
        let (fast, slow) = (ease(26.0), ease(13.0));
        let look = &mut face.look;
        look.gaze = look.gaze.lerp(goal.gaze, fast);
        look.lid = lerp(look.lid, goal.lid, fast);
        look.brow = lerp(look.brow, goal.brow, slow);
        look.tilt = lerp(look.tilt, goal.tilt, slow);
        look.puff = lerp(look.puff, goal.puff, fast);

        let mut now = *look;
        let blink = face.clock - face.blink_at;
        if blink > 0.0 {
            now.lid = now.lid.max(smooth(blink / 0.05) * (1.0 - smooth((blink - 0.09) / 0.1)));
            if blink > 0.2 {
                face.blink_at = face.clock + 2.0 + 4.0 * noise(rig.id, face.count + 600);
            }
        }

        let role = frame.role;
        if now.gaze.distance_squared(face.drawn.gaze) > 0.0016 {
            face.drawn.gaze = now.gaze;
            if let Ok((mut t, ..)) = pieces.get_mut(face.parts[PUPIL]) {
                t.translation = (EYE[role] + now.gaze).extend(0.0015);
            }
        }
        if (now.lid - face.drawn.lid).abs() > 0.02 {
            face.drawn.lid = now.lid;
            if let Ok((mut t, ..)) = pieces.get_mut(face.parts[LID]) {
                t.scale.y = 0.08 + LID_LENGTH * now.lid;
            }
        }
        if (now.brow - face.drawn.brow).abs() > 0.02 || (now.tilt - face.drawn.tilt).abs() > 0.02 {
            (face.drawn.brow, face.drawn.tilt) = (now.brow, now.tilt);
            if let Ok((mut t, ..)) = pieces.get_mut(face.parts[BROWS]) {
                t.translation.y = BROW[role].y + now.brow;
                t.rotation = Quat::from_rotation_z(now.tilt);
            }
        }
        if face.cloth {
            if (now.puff - face.drawn.puff).abs() > 0.02 {
                face.drawn.puff = now.puff;
                if let Ok((mut t, ..)) = pieces.get_mut(face.parts[LIPS]) {
                    t.scale = vec3(1.0 + 0.2 * now.puff, 1.0 + 0.08 * now.puff, 1.0);
                }
            }
        } else if mouth != face.mouth {
            face.mouth = mouth;
            if let Ok((_, mut mesh, _)) = pieces.get_mut(face.parts[LIPS]) {
                mesh.0 = art.mouths[face.skin][mouth].clone();
            }
        }
    }
}

fn shout(faces: &mut Query<(&SoldierRig, &Frame, &mut Face)>, id: u32, seconds: f32) {
    if let Some((.., mut face)) = faces.iter_mut().find(|(rig, ..)| rig.id == id) {
        face.shout = seconds;
    }
}

/// The strongest thing on the soldier's mind, as a look and a mouth.
fn mood(face: &Face, frame: &Frame, s: &Soldier) -> (Look, usize) {
    let look = |brow: f32, tilt: f32, lid: f32| Look { brow, tilt, lid, ..CALM };
    if s.flashed > 0.3 {
        (look(-0.25, 0.2, 1.0), PAIN)
    } else if face.pain > 0.0 {
        (look(-0.1, 0.3, if face.pain > 0.5 { 0.85 } else { 0.5 }), PAIN)
    } else if face.shout > 0.0 {
        // The cloth moves with the words.
        (Look { puff: 0.65 + 0.35 * (face.clock * 17.0).sin(), ..look(-0.12, -0.26, 0.12) }, SHOUT)
    } else if frame.shot_age < 0.35 {
        (look(-0.22, -0.3, 0.42), TEETH)
    } else if face.startle > 0.0 || frame.fear > 0.35 {
        (look(0.32, 0.26, 0.0), if frame.fear > 0.7 { TEETH } else { SHUT })
    } else if s.aiming {
        (look(-0.18, -0.2, 0.42), SHUT)
    } else if s.health < 35.0 {
        (look(0.05, 0.26, 0.4), PAIN)
    } else {
        (CALM, SHUT)
    }
}
