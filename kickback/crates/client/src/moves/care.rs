//! Help for the wounded: the medic's kneel, the drag, getting up again, and the small things out of the first aid pouch.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use kickback_sim::PlayerId;

use super::{Frame, bump, lerp, smooth};
use crate::anim::{self, Clip, Pose};
use crate::ragdoll::Ragdoll;
use crate::soldier_view::{Shape, SoldierArt, SoldierRig, arc, poly, rgb, rrect, tone};
use crate::{Sim, z};

/// Parts of the revive, as shares of its progress.
const TEAR: f32 = 0.2;
const WIND: f32 = 0.3;
const TIE: f32 = 0.72;
const SLAP: f32 = 0.83;
const REACH: f32 = 0.91;
/// Seconds for one turn of the bandage.
const TURN: f32 = 0.62;
const ARM: f32 = 20.5;

pub struct CarePlugin;

impl Plugin for CarePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, make_art).add_systems(Update, first_aid.after(super::Dressed));
    }
}

fn shoulder(hip: Vec2, lean: f32) -> Vec2 {
    hip + Vec2::from_angle(lean).rotate(vec2(-0.5, 8.0))
}

/// A medic on one knee over the patient. `patient` is the wounded chest from the medic's feet.
pub fn tend(progress: f32, t: f32, patient: Vec2) -> Pose {
    let p = progress;
    let within = |from: f32, to: f32| smooth((p - from) / 0.03) * (1.0 - smooth((p - to) / 0.03));
    let press = 1.0 - smooth((p - TEAR) / 0.03);
    let tear = within(TEAR, WIND);
    let wind = within(WIND, TIE);
    let tie = within(TIE, SLAP);
    let slap = within(SLAP, REACH);
    let reach = smooth((p - REACH) / 0.05);

    // The weight of the chest goes down through the arms with every push.
    let push = (t * TAU * 0.9).sin() * press;
    let turn = Vec2::from_angle(-t * TAU / TURN);
    let tug = (t * TAU * 1.6).sin().max(0.0) * tie;
    // He bends further over a man who lies a bit away.
    let far = ((patient.x - 17.0) / 10.0).clamp(0.0, 1.0);
    let hip = vec2(-3.0 + 0.7 * push + 1.2 * reach + 4.0 * far, 12.0 - 0.5 * push + 0.4 * turn.y * wind + 1.5 * reach);
    let lean = -0.6 - 0.07 * push + 0.12 * tear + 0.05 * turn.x * wind + 0.12 * tug + 0.18 * slap + 0.22 * reach - 0.25 * far;
    let from = shoulder(hip, lean);

    let on_wound = [patient + vec2(-0.5, 2.6 - 0.8 * push), patient + vec2(1.8, 2.0 - 0.8 * push)];
    // The dressing is torn open in front of the chest.
    let rip = smooth((p - TEAR - 0.03) / 0.05);
    let packet = from + vec2(10.0, -7.0);
    let torn = [packet + vec2(-1.0 - 3.0 * rip, 1.0 * rip), packet + vec2(1.0 + 4.0 * rip, 1.5 * rip)];
    // One hand leads the roll over and under, the other one lifts the body and holds the end.
    let wound_on = [patient + vec2(0.0, 2.0) + turn * vec2(5.0, 5.5), patient + vec2(-3.0, 2.5 + 0.8 * turn.y)];
    let knot = [patient + vec2(-1.5 - 4.5 * tug, 3.0 + 2.5 * tug), patient + vec2(1.5 + 4.5 * tug, 3.0 + 2.5 * tug)];
    let pat = (t * TAU * 2.2).sin().max(0.0);
    let clap = [patient + vec2(-5.0, 3.0 + 6.0 * pat), patient + vec2(1.0, 2.5)];
    let give = [patient + vec2(-4.0, 9.0), patient + vec2(-1.0, 7.0)];

    let hands = [0, 1].map(|i| {
        let parts = [(on_wound[i], press), (torn[i], tear), (wound_on[i], wind), (knot[i], tie), (clap[i], slap), (give[i], reach)];
        let all = parts.iter().map(|p| p.1).sum::<f32>().max(0.01);
        let at = parts.iter().map(|&(at, w)| at * w).sum::<Vec2>() / all;
        (at - from).clamp_length_max(ARM)
    });
    // He looks at his hands, and into the face at the end.
    let head = -0.5 - 0.08 * push - 0.12 * tear + 0.06 * turn.y * wind + 0.2 * slap + 0.3 * reach;
    Pose { hip, lean, head, ankles: [vec2(7.0, 1.5), vec2(-14.0, 2.0)], boots: [0.0, -1.25], hands, gun: vec2(-6.0, -2.0), gun_angle: -2.1, item: 0 }
}

/// From the back over sitting and one knee to standing.
pub fn rise(p: f32) -> Pose {
    let n = (RISE.frames.len() - 1) as f32;
    let at = p.clamp(0.0, 1.0) * n;
    // Each push takes a moment to gather, so the way up is not one even glide.
    let q = at.floor() + lerp(at.fract(), smooth(at.fract()), 0.6);
    RISE.sample(q / n)
}

const RISE: Clip = Clip {
    looped: false,
    stride: 0.0,
    frames: &[
        anim::Frame { hip: [-2.0, 5.0], lean: 1.45, head: 1.2, ankles: [[19.5, 2.5], [19.0, 4.0]], boots: [1.1, 1.3], hands: [[8.0, 1.5], [11.0, -3.5]], gun: [1.0, 2.0], gun_angle: 0.05, item: 0 },
        anim::Frame { hip: [-2.0, 5.3], lean: 1.05, head: 0.35, ankles: [[17.0, 2.0], [19.0, 3.0]], boots: [0.6, 1.2], hands: [[9.0, -2.0], [-5.0, -7.5]], gun: [2.0, -1.0], gun_angle: 0.1, item: 0 },
        anim::Frame { hip: [-2.0, 6.0], lean: 0.35, head: -0.15, ankles: [[11.0, 1.5], [17.0, 2.5]], boots: [0.0, 0.6], hands: [[10.0, -6.0], [-6.5, -12.0]], gun: [3.0, -4.0], gun_angle: 0.3, item: 0 },
        anim::Frame { hip: [-1.5, 7.5], lean: -0.3, head: -0.35, ankles: [[8.0, 1.5], [5.0, 3.5]], boots: [0.0, -0.4], hands: [[11.0, -7.0], [2.0, -13.0]], gun: [4.0, -4.0], gun_angle: 0.35, item: 0 },
        anim::Frame { hip: [-2.0, 11.0], lean: -0.7, head: -0.1, ankles: [[7.0, 1.5], [-12.0, 2.5]], boots: [0.0, -1.2], hands: [[12.5, -5.0], [6.0, -14.5]], gun: [4.0, -3.0], gun_angle: 0.3, item: 0 },
        anim::Frame { hip: [-0.5, 15.0], lean: -0.7, head: 0.15, ankles: [[6.0, 1.5], [-12.0, 2.0]], boots: [0.0, -0.9], hands: [[10.6, -7.4], [6.5, -10.0]], gun: [2.0, -4.0], gun_angle: 0.1, item: 0 },
        anim::Frame { hip: [0.5, 20.0], lean: -0.32, head: 0.1, ankles: [[5.0, 1.5], [-5.0, 2.0]], boots: [0.0, -0.4], hands: [[10.6, -7.4], [20.0, -4.2]], gun: [2.0, -4.0], gun_angle: 0.1, item: 0 },
        anim::Frame { hip: [0.0, 23.0], lean: 0.0, head: 0.0, ankles: [[3.5, 1.5], [-3.0, 1.5]], boots: [0.0, 0.0], hands: [[10.2, -5.2], [20.5, -2.8]], gun: [2.0, -1.0], gun_angle: 0.0, item: 0 },
    ],
};

/// A helper who faces the fallen man and walks backward with him. `phase` is the one of the walk, so it runs down on the way back.
/// `hold` is the webbing in his hands, from his feet.
pub fn pull(phase: f32, hold: Vec2, t: f32) -> Pose {
    let phase = -phase;
    // One heave per step: the body drops back into it, then the arms give and the hips catch up.
    let u = (phase * 2.0).rem_euclid(1.0);
    let heave = smooth(u / 0.35) * (1.0 - smooth((u - 0.45) / 0.55));
    let mut hip = vec2(-4.0 - 3.5 * heave, 16.5 - 2.5 * heave + 0.25 * (t * 5.0).sin());
    let lean = -0.68 + 0.5 * heave;
    let grips = [hold + vec2(-1.0, 0.8), hold + vec2(2.0, -0.8)];
    // Short arms take the hips along instead of letting go of the webbing.
    let to = grips[0] - shoulder(hip, lean);
    hip += to.normalize_or_zero() * (to.length() - ARM + 1.5).clamp(0.0, 9.0);
    let from = shoulder(hip, lean);

    let mut ankles = [Vec2::ZERO; 2];
    let mut boots = [0.0; 2];
    for i in 0..2 {
        const STANCE: f32 = 0.55;
        let u = (phase + 0.5 * i as f32).rem_euclid(1.0);
        let (behind, front) = (-16.0, 10.0);
        (ankles[i], boots[i]) = if u < STANCE {
            let q = u / STANCE;
            // The heel digs in at the end of the push.
            (vec2(lerp(behind, front, q), 1.5), lerp(-0.35, 0.25, smooth(q)))
        } else {
            let q = (u - STANCE) / (1.0 - STANCE);
            (vec2(lerp(front, behind, smooth(q)), 1.5 + 3.5 * (q * PI).sin()), lerp(0.25, -0.35, q))
        };
    }
    Pose {
        hip,
        lean,
        head: -0.35 + 0.3 * heave,
        ankles,
        boots,
        hands: grips.map(|g| (g - from).clamp_length_max(ARM)),
        gun: Vec2::from_angle(lean).rotate(vec2(-6.5, -13.0)),
        gun_angle: 1.72 + lean,
        item: 0,
    }
}

// ---- The things out of the pouch.

const ROLL: usize = 0;
const STRIP: usize = 1;
const DRESSING: usize = 2;
const POUCH: usize = 3;

#[derive(Resource)]
struct AidArt([Handle<Mesh>; 4]);

/// The first aid things of one medic at work.
#[derive(Component)]
struct Aid {
    helper: PlayerId,
    patient: PlayerId,
    parts: [Entity; 4],
}

#[allow(clippy::too_many_arguments)]
fn first_aid(
    mut commands: Commands,
    sim: Res<Sim>,
    soldier_art: Res<SoldierArt>,
    art: Res<AidArt>,
    aids: Query<(Entity, &Aid)>,
    rigs: Query<(&SoldierRig, &Frame)>,
    bodies: Query<&Ragdoll>,
    mut tfs: Query<&mut Transform>,
) {
    let revivals = kickback_sim::rules::revivals(&sim.0);
    for (root, aid) in &aids {
        if !revivals.contains(&(aid.helper, aid.patient)) {
            commands.entity(root).despawn();
        }
    }
    for &(helper, patient) in &revivals {
        let Some((_, aid)) = aids.iter().find(|(_, a)| (a.helper, a.patient) == (helper, patient)) else {
            let root = commands.spawn((Transform::from_xyz(0.0, 0.0, z::SOLDIERS + 8.0), Visibility::default())).id();
            let parts = std::array::from_fn(|i| {
                let depth = [0.03, 0.02, 0.01, 0.0][i];
                commands
                    .spawn((
                        Mesh2d(art.0[i].clone()),
                        MeshMaterial2d(soldier_art.lit.clone()),
                        Transform::from_xyz(0.0, 0.0, depth).with_scale(Vec3::ZERO),
                        ChildOf(root),
                    ))
                    .id()
            });
            commands.entity(root).insert(Aid { helper, patient, parts });
            continue;
        };
        let Some(p) = sim.0.soldier(patient).map(|s| s.revive) else { continue };
        let frame = rigs.iter().find(|(r, _)| r.id == helper).map(|(_, f)| f).filter(|f| f.shown);
        let body = bodies.iter().find(|b| b.holds(patient));
        let mut put = |i: usize, at: Vec2, angle: f32, scale: Vec2| {
            if let Ok(mut tf) = tfs.get_mut(aid.parts[i]) {
                tf.translation.x = at.x;
                tf.translation.y = at.y;
                tf.rotation = Quat::from_rotation_z(angle);
                tf.scale = scale.extend(1.0);
            }
        };
        let (Some(frame), Some(body)) = (frame, body) else {
            for i in 0..4 {
                put(i, Vec2::ZERO, 0.0, Vec2::ZERO);
            }
            continue;
        };
        let (chest, spine) = body.chest();
        let hand = frame.world(frame.hands[0]);
        // The roll gets thinner while the bandage on the body gets thicker.
        let wound = ((p - WIND) / (TIE - WIND)).clamp(0.0, 1.0);
        let out = p > WIND && p < TIE;
        put(ROLL, hand, -wound * 40.0, Vec2::splat(if out { 1.0 - 0.45 * wound } else { 0.0 }));
        let strip = hand - chest;
        // While he ties it, the strip is a short end between the hands.
        let ends = frame.world(frame.hands[1]) - hand;
        match (out, p > TIE && p < SLAP) {
            (true, _) if strip.length() < 30.0 => put(STRIP, chest, strip.to_angle(), vec2(strip.length(), 1.0)),
            (_, true) => put(STRIP, hand, ends.to_angle(), vec2(ends.length(), 0.6 * bump(p, TIE, SLAP).sqrt())),
            _ => put(STRIP, chest, 0.0, Vec2::ZERO),
        }
        let pad = smooth((p - TEAR) / (WIND - TEAR));
        put(DRESSING, chest, spine, vec2(pad * lerp(0.55, 1.0, wound), pad));
        let at = frame.world(vec2(-20.5, 0.0));
        let ground = sim.0.map.floor_ray(at + Vec2::Y * 12.0, at - Vec2::Y * 14.0);
        let tilt = ground.as_ref().map_or(0.0, |h| -(h.normal.x / h.normal.y.max(0.3)).atan());
        put(POUCH, ground.map_or(at, |h| h.point), tilt, vec2(frame.face, 1.0) * smooth(p / 0.03));
    }
}

fn make_art(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let gauze = rgb(0.86, 0.84, 0.77);
    let blood = rgb(0.4, 0.03, 0.035);
    let canvas = rgb(0.33, 0.33, 0.23);
    let lit = |c: LinearRgba, y0: f32, y1: f32| move |p: Vec2| tone(c, 0.65 + 0.45 * ((p.y - y0) / (y1 - y0)).clamp(0.0, 1.0));

    let mut roll = Shape::default();
    roll.inked(&arc(Vec2::ZERO, 2.1, 0.0, TAU, 14)[..14], lit(gauze, -2.1, 2.1));
    roll.fill(&arc(Vec2::ZERO, 0.8, 0.0, TAU, 8)[..8], move |_| tone(gauze, 0.45));

    // One unit long: the scale makes the length.
    let mut strip = Shape::default();
    strip.fill(&poly(&[(0.0, -0.85), (1.0, -0.85), (1.0, 0.85), (0.0, 0.85)]), lit(gauze, -0.85, 0.85));

    // Lies across the chest, x along the spine. The turns of the bandage show as seams, the wound comes through.
    let mut dressing = Shape::default();
    dressing.inked(&rrect(-3.4, -4.9, 3.4, 4.9, 1.0), move |p| tone(gauze, 0.72 + 0.28 * (p.y / 4.9).abs()));
    for x in [-1.3, 1.1] {
        dressing.fill(&poly(&[(x - 0.5, -4.6), (x - 0.1, -4.6), (x + 0.5, 4.6), (x + 0.1, 4.6)]), move |_| tone(gauze, 0.55));
    }
    dressing.fill(&arc(vec2(0.2, 0.3), 1.5, 0.0, TAU, 10)[..10], move |_| blood);

    let mut pouch = Shape::default();
    // The lid lies open on the ground beside it, a packet looks out.
    pouch.inked(&poly(&[(-3.6, 0.4), (-8.2, 0.3), (-8.0, 1.3), (-3.6, 1.7)]), lit(tone(canvas, 0.8), 0.0, 1.8));
    pouch.inked(&rrect(-1.8, 2.6, 1.2, 6.4, 0.5), lit(gauze, 2.6, 6.4));
    pouch.inked(&rrect(-3.8, 0.3, 3.8, 5.0, 0.9), lit(canvas, 0.0, 5.0));
    pouch.fill(&rrect(-1.3, 1.6, 1.3, 4.2, 0.2), move |_| gauze);
    let red = rgb(0.6, 0.08, 0.07);
    pouch.fill(&rrect(-0.35, 1.9, 0.35, 3.9, 0.1), move |_| red);
    pouch.fill(&rrect(-1.0, 2.55, 1.0, 3.25, 0.1), move |_| red);

    commands.insert_resource(AidArt([roll, strip, dressing, pouch].map(|s| meshes.add(s.mesh()))));
}
