//! The clothes. Each look is sewn into meshes the first time somebody wears it.
//! Both teams wear the same styles, so the armband, the scarf, the pack flap and a band on the headgear always keep the team's
//! colour, and every cloth leans to the warm side for the red team and to the cool side for the blue one.

use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
    sync::Arc,
};

use bevy::prelude::*;
use kickback_sim::{Look, Part};

use crate::soldier_view::{FOREARM, SHIN, Shape, THIGH, UPPER_ARM, arc, capsule, flat, poly, rgb, rrect, side, tone, vgrad};

pub const SCARF_LENGTH: f32 = 7.5;
/// Where the scarf ties at the neck, in head space.
pub const SCARF_KNOT: Vec2 = vec2(-3.4, 1.4);
/// The hat's tip at rest, from its crown.
pub const HAT_REST: Vec2 = vec2(-6.6, -2.9);
const HAT_TIP_LENGTH: f32 = 7.2;
/// The Santa hat's crown per role, in head space.
const HAT_TOP: [f32; 2] = [11.6, 13.2];
const HAT_FUR: (f32, f32, f32) = (0.9, 0.9, 0.86);
/// Trying on clothes in the barracks would fill the memory. What is worn keeps its own handles.
const KEPT: usize = 96;

pub struct TeamArt {
    pub thigh: Handle<Mesh>,
    pub shin: Handle<Mesh>,
    pub upper_arm: Handle<Mesh>,
    pub forearm: Handle<Mesh>,
    pub torso: Handle<Mesh>,
    /// With the hat tip and the scarf at rest, for a ragdoll and for the barracks.
    pub head: Handle<Mesh>,
    pub bare_head: Handle<Mesh>,
    pub hat_tip: Handle<Mesh>,
    pub scarf: Handle<Mesh>,
}

#[derive(Resource, Default)]
pub struct Wardrobe {
    /// The farm runs. The Santa hats of the battles do not fit there.
    pub farm: bool,
    sets: HashMap<(usize, [u8; Part::ALL.len()], bool), Arc<TeamArt>>,
}

impl Wardrobe {
    /// `role` is 0 for the attackers (red team), 1 for the defenders (blue team).
    pub fn outfit(&mut self, meshes: &mut Assets<Mesh>, role: usize, look: &Look) -> Arc<TeamArt> {
        if self.sets.len() > KEPT {
            self.sets.clear();
        }
        let santa = !self.farm;
        self.sets.entry((role, look.parts, santa)).or_insert_with(|| Arc::new(sew(meshes, role, look, santa))).clone()
    }
}

pub fn hat_crown(role: usize) -> Vec2 {
    vec2(-2.4, HAT_TOP[role] + 4.2)
}

/// The colours of one soldier.
struct Kit {
    role: usize,
    camo: u8,
    fatigue: LinearRgba,
    trousers: LinearRgba,
    headgear: LinearRgba,
    armband: LinearRgba,
    vest: LinearRgba,
    skin: LinearRgba,
    hair: LinearRgba,
    /// What the camouflage prints on the fatigues.
    inks: [LinearRgba; 2],
}

/// Cloth, then the two inks printed on it.
const CAMO: [[(f32, f32, f32); 3]; 8] = [
    [(0.36, 0.40, 0.25), (0.13, 0.17, 0.11), (0.33, 0.21, 0.13)],
    [(0.60, 0.50, 0.35), (0.42, 0.29, 0.18), (0.74, 0.66, 0.51)],
    [(0.48, 0.49, 0.50), (0.19, 0.20, 0.22), (0.72, 0.73, 0.73)],
    [(0.70, 0.72, 0.73), (0.47, 0.52, 0.56), (0.27, 0.31, 0.35)],
    [(0.44, 0.43, 0.26), (0.09, 0.10, 0.08), (0.25, 0.29, 0.16)],
    [(0.52, 0.48, 0.35), (0.20, 0.27, 0.17), (0.36, 0.20, 0.12)],
    [(0.45, 0.47, 0.40), (0.20, 0.24, 0.20), (0.66, 0.67, 0.58)],
    [(0.39, 0.43, 0.26), (0.11, 0.14, 0.10), (0.42, 0.22, 0.13)],
];

pub(crate) const SKIN: [(f32, f32, f32); 6] = [(0.64, 0.47, 0.37), (0.74, 0.57, 0.47), (0.58, 0.45, 0.30), (0.53, 0.36, 0.24), (0.40, 0.26, 0.17), (0.28, 0.175, 0.12)];

const GEAR: (f32, f32, f32) = (0.21, 0.21, 0.17);
const STRAP: (f32, f32, f32) = (0.11, 0.11, 0.09);
const METAL: (f32, f32, f32) = (0.12, 0.12, 0.13);

fn of(c: (f32, f32, f32)) -> LinearRgba {
    rgb(c.0, c.1, c.2)
}

/// `c` with some of the hue of `to`, as bright as before.
fn lean(c: LinearRgba, to: LinearRgba, share: f32) -> LinearRgba {
    c.mix(&tone(to, c.luminance() / to.luminance()), share)
}

fn dyed(c: LinearRgba, dye: u8) -> LinearRgba {
    let grey = LinearRgba::WHITE * c.luminance();
    match dye {
        0 => c,
        1 => tone(c, 0.52),
        2 => tone(c.mix(&grey, 0.35), 1.45),
        3 => lean(c, rgb(0.27, 0.39, 0.17), 0.75),
        4 => tone(c.mix(&grey, 0.8), 1.1),
        5 => tone(lean(c, rgb(0.40, 0.25, 0.13), 0.8), 0.8),
        _ => tone(c.mix(&grey, 0.4), 0.26),
    }
    .with_alpha(1.0)
}

impl Kit {
    fn new(role: usize, look: &Look) -> Kit {
        // A sand shemagh reads as a head against the dark, where a black balaclava was a blob. The red team is warm from hat to
        // boots, where the blue team is cool, and light enough to stand out at night.
        let [fatigue, trousers, headgear, armband, vest] = [
            [rgb(0.46, 0.40, 0.27), rgb(0.24, 0.21, 0.17), rgb(0.42, 0.36, 0.26), rgb(0.78, 0.17, 0.08), rgb(0.29, 0.24, 0.16)],
            [rgb(0.27, 0.34, 0.45), rgb(0.17, 0.21, 0.29), rgb(0.21, 0.25, 0.31), rgb(0.2, 0.46, 0.9), rgb(0.14, 0.16, 0.20)],
        ][role];
        let (camo, dye) = (look.style(Part::Camo), look.style(Part::Dye));
        let cloth = |c: LinearRgba| {
            let c = dyed(c, dye);
            let c = if dye > 0 { lean(c, fatigue, 0.35) } else { c };
            // Black trousers on dark ground would leave a chest that flies.
            tone(c, (0.02 / c.luminance()).max(1.0))
        };
        let print = |c| lean(of(c), fatigue, 0.45);
        let (mut kit, mut inks) = ([fatigue, trousers, headgear], [LinearRgba::BLACK; 2]);
        if camo > 0 {
            let [base, a, b] = CAMO[usize::from(camo) - 1].map(print);
            (kit, inks) = ([base, tone(base, 0.5), tone(base, 0.85)], [a, b]);
        }
        let [fatigue, trousers, headgear] = kit.map(cloth);
        let hair = match look.style(Part::Face) {
            4 => rgb(0.50, 0.20, 0.07),
            5 => rgb(0.56, 0.56, 0.54),
            _ => rgb(0.17, 0.115, 0.075),
        };
        Kit { role, camo, fatigue, trousers, headgear, armband, vest, skin: of(SKIN[usize::from(look.style(Part::Skin))]), hair, inks: inks.map(|c| dyed(c, dye)) }
    }

    /// Prints the camouflage on cloth that fills this box. Whatever is drawn later lies over it.
    fn print(&self, cloth: &mut Shape, lo: (f32, f32), hi: (f32, f32), seed: u64) {
        if self.camo == 0 {
            return;
        }
        // The shading of the cloth shows through the print. Trousers are darker, and so is what is printed on them.
        cloth.print(&pattern(self.camo, lo.into(), hi.into(), seed), |ink, under| Some(tone(self.inks[ink], under.luminance() / self.fatigue.luminance())));
    }
}

fn oval(at: Vec2, size: Vec2, angle: f32) -> Vec<Vec2> {
    let turn = Vec2::from_angle(angle);
    (0..9).map(|i| at + turn.rotate(Vec2::from_angle(i as f32 / 9.0 * TAU) * size)).collect()
}

/// Convex shapes all over a box, each with the number of its ink. Big enough to read on a soldier 60 pixels high.
fn pattern(camo: u8, lo: Vec2, hi: Vec2, seed: u64) -> Vec<(usize, Vec<Vec2>)> {
    let mut rng = fastrand::Rng::with_seed(seed * 97 + u64::from(camo));
    let size = hi - lo;
    let area = size.x * size.y;
    let mut out = Vec::new();
    // One spot in each cell of a loose grid, so there are no bald patches and no clumps.
    let spots = |rng: &mut fastrand::Rng, each: f32| -> Vec<Vec2> {
        let n = (size / (area / (area / each).max(1.0)).sqrt()).ceil().max(Vec2::ONE);
        let cells = (0..n.y as usize).flat_map(|y| (0..n.x as usize).map(move |x| vec2(x as f32, y as f32)));
        cells.map(|c| lo + (c + vec2(rng.f32(), rng.f32())) / n * size).collect()
    };
    match camo {
        // Woodland: fat blobs of two ovals.
        1 => {
            for (ink, each) in [(1, 15.0), (0, 12.0)] {
                for at in spots(&mut rng, each) {
                    let angle = rng.f32() * 1.2 - 0.6;
                    out.push((ink, oval(at, vec2(1.9 + rng.f32(), 0.8 + 0.5 * rng.f32()), angle)));
                    out.push((ink, oval(at + vec2(rng.f32() * 2.0 - 1.0, 0.8), vec2(0.9, 1.0 + 0.6 * rng.f32()), angle)));
                }
            }
        }
        // Desert: long flat waves.
        2 => {
            for (ink, each, thick) in [(1, 13.0, 0.5), (0, 11.0, 0.62)] {
                for at in spots(&mut rng, each) {
                    out.push((ink, oval(at, vec2(2.6 + 1.6 * rng.f32(), thick + 0.25 * rng.f32()), 0.22 + 0.25 * rng.f32())));
                }
            }
        }
        // Urban: broken blocks.
        3 => {
            for (ink, each) in [(1, 14.0), (0, 11.0)] {
                for at in spots(&mut rng, each) {
                    let turn = Vec2::from_angle(rng.f32() * 0.7 - 0.35);
                    let (w, h) = (1.0 + 1.1 * rng.f32(), 0.7 + 0.8 * rng.f32());
                    out.push((ink, [vec2(-w, -h), vec2(w * 0.7, -h), vec2(w, h * 0.3), vec2(-w * 0.5, h)].map(|p| at + turn.rotate(p)).to_vec()));
                }
            }
        }
        // Arctic: thin grass and stones in the snow.
        4 => {
            for at in spots(&mut rng, 13.0) {
                out.push((0, oval(at, vec2(1.5 + rng.f32(), 0.6), rng.f32() * 0.8 - 0.4)));
            }
            for at in spots(&mut rng, 22.0) {
                out.push((1, vec![at, at + vec2(0.5, 0.0), at + vec2(0.9, 2.6 + rng.f32())]));
            }
        }
        // Tiger stripe: slashes that come in from both sides.
        5 => {
            let mut y = lo.y;
            let mut left = rng.bool();
            while y < hi.y + 1.0 {
                let (from, to) = if left { (lo.x - 0.5, hi.x - size.x * 0.22 * rng.f32()) } else { (hi.x + 0.5, lo.x + size.x * 0.22 * rng.f32()) };
                let mid = from + (to - from) * 0.45;
                let slope = 1.1 * (rng.f32() - 0.3);
                out.push((1, vec![vec2(from, y + 0.7), vec2(mid, y + 1.5 + slope), vec2(to, y + 0.9 + slope), vec2(mid, y + 0.6 + slope)]));
                out.push((0, vec![vec2(from, y - 0.6), vec2(mid, y - 0.5 + slope), vec2(to, y + slope), vec2(mid, y + 0.6 + slope), vec2(from, y + 0.5)]));
                y += 1.9 + 0.5 * rng.f32();
                left = !left;
            }
        }
        // Splinter: sharp shards.
        6 => {
            for (ink, each) in [(1, 13.0), (0, 13.0)] {
                for at in spots(&mut rng, each) {
                    let a = rng.f32() * TAU;
                    out.push((ink, [(0.0, 3.0), (2.3, 1.3), (3.7, 1.9)].map(|(turn, r)| at + Vec2::from_angle(a + turn) * r).to_vec()));
                }
            }
        }
        // Digital: squares in clusters.
        7 => {
            const CELL: f32 = 1.05;
            let phase = rng.f32() * TAU;
            let n = (size / CELL).ceil();
            for y in 0..n.y as usize {
                for x in 0..n.x as usize {
                    let p = lo + vec2(x as f32, y as f32) * CELL;
                    let v = (p.x * 0.95 + phase).sin() * (p.y * 0.8 + phase * 2.0).cos() + 0.7 * (rng.f32() - 0.5);
                    if v.abs() > 0.34 {
                        out.push((usize::from(v < 0.0), vec![p, p + vec2(CELL, 0.0), p + CELL, p + vec2(0.0, CELL)]));
                    }
                }
            }
        }
        // Flecktarn: dots on dots.
        _ => {
            for (ink, each) in [(1, 5.0), (0, 3.4)] {
                for at in spots(&mut rng, each) {
                    out.push((ink, oval(at, Vec2::splat(0.5 + 0.45 * rng.f32()), 0.0)));
                }
            }
        }
    }
    out
}

fn sew(meshes: &mut Assets<Mesh>, role: usize, look: &Look, santa: bool) -> TeamArt {
    let k = Kit::new(role, look);
    let mut add = |shape: Shape| meshes.add(shape.mesh());
    let gear = of(GEAR);

    let mut thigh = Shape::default();
    thigh.inked(&capsule(3.0, 2.5, THIGH), side(k.trousers, 3.0));
    thigh.fill(&rrect(-2.4, -7.8, 0.2, -4.0, 0.6), side(tone(k.trousers, 0.82), 3.0));
    k.print(&mut thigh, (-3.2, -14.0), (3.2, 3.2), 1);

    let mut shin = Shape::default();
    shin.inked(&capsule(2.5, 2.0, SHIN), side(k.trousers, 2.5));
    k.print(&mut shin, (-2.8, -13.0), (2.8, 2.8), 2);
    shin.inked(&rrect(0.3, -3.6, 3.0, 0.8, 1.0), side(gear, 3.0));

    let mut upper = Shape::default();
    upper.inked(&capsule(2.05, 1.75, UPPER_ARM), side(k.fatigue, 2.05));
    k.print(&mut upper, (-2.3, -12.0), (2.3, 2.3), 3);
    upper.fill(&poly(&[(-2.0, -3.0), (2.0, -3.0), (1.95, -5.0), (-1.95, -5.0)]), side(k.armband, 2.0));
    if look.style(Part::Patch) > 0 {
        upper = upper.join(&patch(look.style(Part::Patch)), vec2(0.0, -7.3), 0.0);
    }

    let mut fore = Shape::default();
    fore.inked(&capsule(1.75, 1.45, FOREARM), side(k.fatigue, 1.75));
    fore.fill(&rrect(-1.75, -2.4, 1.75, -0.8, 0.4), side(tone(k.fatigue, 0.82), 1.75));
    k.print(&mut fore, (-2.0, -12.0), (2.0, 2.0), 4);

    let mut whole_head = head(&k, look, false);
    let mut live_head = head(&k, look, true);
    // Out of sight inside the head.
    let mut tip = Shape::default();
    tip.fill(&arc(vec2(1.0, -9.0), 0.2, 0.0, TAU, 4), flat(of(STRAP)));
    let mut scarf = Shape::default();
    // One piece of the scarf that streams behind the neck.
    scarf.inked(&poly(&[(-1.2, 0.6), (1.2, 0.6), (1.5, -SCARF_LENGTH), (-1.5, -SCARF_LENGTH)]), side(tone(k.armband, 0.7), 1.6));
    let mut whole = Shape::default().join(&scarf, SCARF_KNOT, -0.35);
    if santa && look.style(Part::Head) == 0 {
        santa_hat(&mut whole_head, HAT_TOP[role], k.armband);
        santa_hat(&mut live_head, HAT_TOP[role], k.armband);
        tip = hat_tip(k.armband);
        whole = whole.join(&tip, hat_crown(role), HAT_REST.to_angle() + PI / 2.0);
    }

    TeamArt {
        thigh: add(thigh),
        shin: add(shin),
        upper_arm: add(upper),
        forearm: add(fore),
        torso: add(torso(&k, look.style(Part::Vest))),
        head: add(whole.join(&whole_head, Vec2::ZERO, 0.0)),
        bare_head: add(live_head),
        hat_tip: add(tip),
        scarf: add(scarf),
    }
}

fn torso(k: &Kit, style: u8) -> Shape {
    let (gear, strap, metal) = (of(GEAR), of(STRAP), of(METAL));
    let g = |c| vgrad(c, -3.0, 12.0);
    let mut torso = Shape::default();
    if style == 4 {
        // The medic carries a big satchel on the hip, with a white cross.
        torso.inked(&rrect(-11.6, -4.6, -4.4, 2.4, 1.0), vgrad(rgb(0.30, 0.36, 0.22), -4.6, 2.4));
        torso.fill(&rrect(-11.4, 0.4, -4.6, 1.0, 0.1), flat(rgb(0.14, 0.17, 0.10)));
        torso.fill(&rrect(-9.0, -3.9, -7.6, 0.0, 0.1), flat(rgb(0.86, 0.86, 0.82)));
        torso.fill(&rrect(-10.2, -2.7, -6.4, -1.3, 0.1), flat(rgb(0.86, 0.86, 0.82)));
    }
    torso.inked(&rrect(-10.5, 0.5, -5.0, 11.0, 1.4), g(rgb(0.17, 0.17, 0.15)));
    torso.fill(&rrect(-9.8, 6.5, -5.6, 7.4, 0.3), flat(strap));
    // Team colour on the pack flap and a chest patch, so a soldier reads red or blue at a glance from behind or in front.
    torso.inked(&rrect(-10.8, 9.0, -4.8, 11.4, 1.0), g(k.armband));
    torso.fill(&rrect(-10.2, 3.0, -9.0, 6.0, 0.3), flat(tone(gear, 0.9)));
    torso.inked(&poly(&[(-9.6, 0.8), (-6.4, 0.8), (-6.9, -1.2), (-9.1, -1.2)]), g(metal));

    let mut waist = Shape::default();
    waist.inked(&rrect(-5.0, -3.0, 5.0, 3.5, 2.4), g(k.trousers));
    k.print(&mut waist, (-5.4, -3.4), (5.4, 3.8), 5);
    let shirt = poly(&[(-5.2, 1.0), (4.6, 1.0), (5.4, 6.0), (4.8, 10.5), (2.0, 11.8), (-3.0, 11.8), (-5.6, 9.0)]);
    let mut cloth = Shape::default();
    if style == 5 {
        // A long coat with a split skirt that flares over the hips.
        let skirt = [(-5.6, 3.0), (0.6, 3.0), (1.4, -9.0), (-3.6, -10.4), (-9.4, -9.6), (-7.2, -2.0)];
        cloth.inked(&poly(&[(0.0, 3.0), (5.2, 3.0), (7.4, -2.0), (8.8, -8.6), (3.8, -9.6), (0.2, -8.4)]), vgrad(tone(k.fatigue, 0.72), -12.0, 8.0));
        cloth.inked(&poly(&skirt), vgrad(tone(k.fatigue, 0.9), -12.0, 8.0));
    }
    cloth.inked(&shirt, g(k.fatigue));
    k.print(&mut cloth, if style == 5 { (-10.0, -10.8) } else { (-6.0, 0.6) }, if style == 5 { (9.2, 12.2) } else { (5.8, 12.2) }, 6);
    let mut torso = torso.join(&waist, Vec2::ZERO, 0.0).join(&cloth, Vec2::ZERO, 0.0);

    let vest = poly(&[(-5.9, 2.8), (5.3, 2.8), (6.2, 6.5), (5.6, 10.0), (1.5, 10.6), (-4.0, 10.6), (-6.3, 8.0)]);
    let tag = |t: &mut Shape, x: f32, y: f32| {
        t.fill(&rrect(x, y, x + 3.2, y + 2.0, 0.3), flat(k.armband));
        t.fill(&rrect(x + 0.4, y + 0.4, x + 2.8, y + 1.6, 0.2), flat(tone(k.armband, 1.3)));
    };
    let shoulder_strap = |t: &mut Shape| t.fill(&poly(&[(0.4, 10.3), (2.6, 10.3), (1.8, 12.4), (-0.4, 12.4)]), flat(strap));
    match style {
        // A chest rig: straps over the shirt and a row of fat magazine pouches in front.
        1 => {
            let canvas = tone(k.vest, 1.35);
            torso.inked(&poly(&[(-4.6, 11.6), (-2.6, 11.8), (3.4, 6.6), (1.4, 6.4)]), g(tone(canvas, 0.8)));
            torso.inked(&poly(&[(-5.8, 6.4), (5.2, 6.4), (5.4, 4.8), (-5.8, 4.8)]), g(tone(canvas, 0.8)));
            for (x, y) in [(-1.8, 2.9), (1.4, 2.8), (4.4, 2.9)] {
                torso.inked(&rrect(x, y, x + 3.8, y + 5.2, 0.7), g(canvas));
                torso.fill(&rrect(x + 0.1, y + 3.4, x + 3.7, y + 4.8, 0.4), flat(tone(canvas, 0.62)));
                torso.fill(&rrect(x + 1.5, y + 3.0, x + 2.3, y + 3.6, 0.1), flat(rgb(0.45, 0.42, 0.33)));
            }
            tag(&mut torso, -4.8, 8.2);
        }
        // A plate carrier: thick square plates, a shoulder pad and a radio with its aerial.
        2 => {
            torso.fill(&poly(&[(-6.0, 9.0), (-5.6, 9.0), (-7.4, 20.0), (-7.7, 20.0)]), flat(strap));
            torso.inked(&poly(&[(-7.2, 2.2), (6.4, 2.2), (7.8, 3.6), (7.8, 9.6), (6.2, 11.0), (-6.2, 11.0), (-7.6, 9.4)]), g(k.vest));
            torso.inked(&poly(&[(1.6, 3.4), (7.0, 3.4), (7.2, 9.6), (5.8, 10.4), (1.8, 10.4)]), g(tone(k.vest, 1.55)));
            for y in [4.6, 6.0, 7.4] {
                torso.fill(&rrect(-6.6, y, 1.0, y + 0.5, 0.1), flat(tone(k.vest, 0.55)));
                torso.fill(&rrect(2.2, y, 6.6, y + 0.45, 0.1), flat(tone(k.vest, 0.8)));
            }
            torso.inked(&rrect(-7.4, 6.6, -4.8, 10.8, 0.5), g(rgb(0.12, 0.13, 0.12)));
            torso.fill(&rrect(-6.8, 9.4, -5.8, 10.0, 0.1), flat(LinearRgba::rgb(0.2, 0.9, 0.3)));
            torso.inked(&poly(&[(-3.2, 10.0), (3.0, 10.0), (2.2, 13.0), (-2.2, 13.0)]), g(tone(k.vest, 1.2)));
            tag(&mut torso, -3.4, 8.2);
        }
        // Leather belts of cartridges over the bare shirt.
        3 => {
            let leather = rgb(0.30, 0.18, 0.10);
            for (from, to) in [(vec2(-4.8, 11.4), vec2(4.6, 2.4)), (vec2(4.0, 11.2), vec2(-5.2, 3.0))] {
                let along = (to - from).normalize();
                let across = along.perp() * 1.15;
                torso.inked(&[from + across, to + across, to - across, from - across], g(leather));
                let n = (from.distance(to) / 1.5) as usize;
                for i in 0..n {
                    let at = from + along * (1.0 + 1.5 * i as f32);
                    let (a, b) = (across * 1.35, along * 0.42);
                    torso.fill(&[at + a + b, at + a - b, at - a * 0.5 - b, at - a * 0.5 + b], |p| tone(rgb(0.80, 0.60, 0.25), 0.55 + 0.7 * ((p - at).dot(across) / 2.0 + 0.5).clamp(0.0, 1.0)).with_alpha(0.0));
                    torso.fill(&[at - a * 0.5 - b, at - a * 0.5 + b, at - a * 0.95], flat(rgb(0.42, 0.24, 0.13).with_alpha(0.0)));
                }
            }
            torso.inked(&rrect(2.8, 0.6, 7.0, 4.4, 0.7), g(tone(leather, 1.3)));
            tag(&mut torso, -5.0, 6.4);
        }
        4 => {
            torso.inked(&vest, g(rgb(0.30, 0.36, 0.22)));
            torso.fill(&poly(&[(-3.6, 11.0), (-2.0, 11.4), (-6.0, 2.2), (-7.2, 2.2)]), flat(rgb(0.16, 0.19, 0.11)));
            torso.inked(&rrect(0.2, 4.4, 5.4, 9.6, 0.5), flat(rgb(0.20, 0.25, 0.14)));
            torso.fill(&rrect(2.1, 5.0, 3.5, 9.0, 0.1), flat(rgb(0.86, 0.86, 0.82)));
            torso.fill(&rrect(0.8, 6.3, 4.8, 7.7, 0.1), flat(rgb(0.86, 0.86, 0.82)));
            torso.inked(&rrect(5.0, 3.0, 7.6, 5.6, 0.5), g(rgb(0.72, 0.70, 0.62)));
            tag(&mut torso, -4.4, 7.6);
            shoulder_strap(&mut torso);
        }
        5 => {
            // The collar stands up at the back, two rows of buttons, a belt across the chest.
            torso.inked(&poly(&[(-3.6, 11.0), (-1.4, 11.4), (-2.0, 14.6), (-4.4, 13.8)]), g(tone(k.fatigue, 0.8)));
            torso.inked(&poly(&[(1.0, 11.8), (4.8, 10.6), (5.6, 5.0), (3.6, 5.0)]), g(tone(k.fatigue, 1.25)));
            torso.fill(&poly(&[(-4.6, 11.2), (-3.2, 11.6), (4.4, 3.6), (3.0, 2.8)]), flat(rgb(0.26, 0.15, 0.08)));
            for y in [-3.6, 0.0, 5.0, 7.8] {
                for x in [1.6, 4.6] {
                    torso.fill(&arc(vec2(x + 0.02 * y, y), 0.5, 0.0, TAU, 7), flat(rgb(0.95, 0.76, 0.34).with_alpha(0.0)));
                }
            }
            torso.inked(&rrect(-5.4, 10.4, -0.4, 12.2, 0.5), g(k.armband));
            torso.fill(&rrect(-5.0, 11.0, -0.8, 11.4, 0.1), flat(rgb(0.95, 0.76, 0.34).with_alpha(0.0)));
            tag(&mut torso, -4.4, 6.2);
        }
        _ => {
            torso.inked(&vest, g(k.vest));
            tag(&mut torso, -3.8, 7.2);
            for y in [3.3, 5.7] {
                torso.inked(&rrect(5.0, y, 7.6, y + 2.1, 0.5), g(tone(k.vest, 1.12)));
                torso.fill(&rrect(5.2, y + 1.5, 7.4, y + 2.1, 0.2), flat(tone(k.vest, 0.7)));
            }
            shoulder_strap(&mut torso);
        }
    }
    torso.fill(&rrect(-5.4, 1.0, 5.3, 2.6, 0.3), g(strap));
    torso.fill(&rrect(3.4, 1.1, 4.6, 2.5, 0.2), flat(rgb(0.3, 0.28, 0.22)));
    if style != 5 {
        torso.fill(&poly(&[(-2.2, 11.2), (2.4, 11.2), (2.0, 12.6), (-1.8, 12.6)]), g(tone(k.fatigue, 0.85)));
    }
    torso
}

/// `live` leaves out the eye and the brow: `moves::face` draws ones that move.
fn head(k: &Kit, look: &Look, live: bool) -> Shape {
    let (hat, eyes, face) = (look.style(Part::Head), look.style(Part::Eyes), look.style(Part::Face));
    let (skin, strap) = (k.skin, of(STRAP));
    let hg = |c| vgrad(c, 0.0, 14.0);
    let (hood, helmet) = (hat == 0 && k.role == 0, hat == 0 && k.role == 1);
    // The red team's scarf. A beard or a mask hangs over it, the issue cloth tucks under it.
    let scarf = |head: &mut Shape| {
        if k.role == 0 {
            head.inked(&poly(&[(-2.6, 2.4), (3.6, 1.2), (5.2, -0.6), (-0.6, -1.4), (-4.8, 0.2)]), side(k.armband, 3.0));
        }
    };

    let mut head = Shape::default();
    head.inked(&rrect(-1.8, -1.5, 2.0, 3.2, 0.8), flat(tone(skin, 0.7)));
    if eyes != 0 {
        scarf(&mut head);
    }
    let mut skull = arc(vec2(0.6, 5.6), 4.8, -0.17, 4.0, 14);
    skull.extend(poly(&[(1.6, 0.5), (4.0, 0.9), (5.6, 2.6)]));
    head.inked(&skull, hg(skin));
    if k.role == 1 || eyes != 0 {
        head.fill(&poly(&[(5.3, 5.4), (6.6, 4.2), (5.5, 3.6)]), flat(tone(skin, 0.85)));
    }
    if hat != 0 {
        head.fill(&poly(&[(-4.9, 5.0), (-3.4, 2.4), (-1.6, 3.0), (-1.4, 6.0), (0.4, 7.6), (0.2, 9.6), (-4.4, 9.4)]), hg(k.hair));
    }
    if !hood {
        head.fill(&arc(vec2(-0.6, 5.0), 1.2, 0.0, TAU, 8), flat(tone(skin, 0.72)));
    }
    if !live {
        head.fill(&arc(vec2(4.4, 5.6), 0.55, 0.0, TAU, 8), flat(rgb(0.05, 0.04, 0.04)));
        head.fill(&poly(&[(2.6, 6.6), (5.6, 6.9), (5.5, 6.4), (2.8, 6.1)]), flat(if face == 0 { tone(skin, 0.6) } else { k.hair }));
    }

    let hair = |head: &mut Shape, pts: &[(f32, f32)]| head.inked(&poly(pts), vgrad(k.hair, -4.0, 4.5));
    let moustache = [(2.9, 3.6), (5.8, 3.9), (7.0, 2.4), (5.2, 2.7), (3.0, 2.2)];
    match face {
        1 => head.fill(&poly(&[(-1.2, 1.9), (1.6, 0.6), (4.0, 1.0), (5.5, 2.7), (5.2, 3.5), (2.2, 3.1), (-0.6, 4.4)]), flat(tone(skin, 0.58))),
        2 => hair(&mut head, &moustache),
        3 => {
            hair(&mut head, &[(-1.4, 5.0), (0.6, 3.7), (3.2, 3.3), (6.0, 3.6), (6.9, 1.8), (6.2, -0.8), (4.0, -1.7), (1.4, -0.6), (-0.8, 1.8)]);
            head.fill(&rrect(3.6, 1.9, 5.8, 2.4, 0.2), flat(tone(skin, 0.45)));
        }
        4 => {
            // Down to the chest, tied off in a braid.
            hair(&mut head, &[(-1.4, 5.0), (0.6, 3.7), (3.2, 3.3), (6.0, 3.6), (7.4, 1.4), (6.8, -2.0), (5.0, -4.2), (2.8, -3.2), (0.6, -0.6), (-0.8, 1.8)]);
            hair(&mut head, &[(3.6, -3.4), (6.0, -3.2), (5.6, -6.8), (4.4, -7.2)]);
            head.fill(&rrect(3.7, -4.7, 6.0, -3.9, 0.2), flat(rgb(0.93, 0.74, 0.36).with_alpha(0.0)));
            hair(&mut head, &moustache);
        }
        5 => {
            hair(&mut head, &[(-1.4, 5.0), (0.6, 3.7), (3.2, 3.3), (6.0, 3.6), (7.2, 1.6), (6.4, -1.8), (4.4, -3.0), (1.6, -1.4), (-0.8, 1.8)]);
            hair(&mut head, &moustache);
        }
        6 => {
            let mark = tone(skin, 1.7).mix(&rgb(0.8, 0.4, 0.36), 0.35);
            head.fill(&poly(&[(2.9, 8.6), (3.5, 8.6), (5.0, 2.8), (4.5, 2.5)]), flat(mark));
            for (x, y) in [(3.2, 7.6), (4.3, 4.2), (4.6, 3.3)] {
                head.fill(&poly(&[(x - 0.8, y - 0.1), (x + 0.8, y + 0.3), (x + 0.8, y - 0.1), (x - 0.8, y - 0.5)]), flat(mark));
            }
        }
        7 => {
            let (green, black) = (rgb(0.17, 0.24, 0.11), rgb(0.06, 0.065, 0.055));
            head.fill(&poly(&[(0.6, 9.4), (3.0, 9.6), (5.6, 7.4), (5.6, 6.4), (2.6, 7.2)]), flat(green));
            head.fill(&poly(&[(1.0, 5.4), (5.9, 4.8), (5.8, 3.7), (0.8, 4.0)]), flat(black));
            head.fill(&poly(&[(0.6, 2.9), (5.4, 2.6), (4.2, 1.1), (1.4, 0.8)]), flat(green));
        }
        _ => {}
    }

    let glass_strap = |head: &mut Shape, c| head.fill(&rrect(-4.4, 5.0, 4.0, 6.4, 0.3), flat(c));
    let over_mouth = poly(&[(6.9, 4.7), (6.8, 2.3), (4.8, -0.1), (-0.8, -0.8), (-3.8, 2.4), (-4.2, 4.6), (1.0, 4.9)]);
    match eyes {
        0 if k.role == 0 => head.inked(&poly(&[(6.2, 4.4), (6.0, 2.2), (4.2, 0.2), (-1.0, -0.4), (-3.2, 2.8), (0.0, 4.6)]), hg(tone(k.headgear, 0.92))),
        2 => {
            head.fill(&rrect(-0.6, 5.6, 4.0, 6.2, 0.1), flat(rgb(0.7, 0.55, 0.25).with_alpha(0.0)));
            head.inked(&poly(&[(2.8, 6.7), (6.7, 6.8), (6.5, 4.8), (5.2, 3.9), (3.3, 4.5)]), vgrad(rgb(0.05, 0.05, 0.06), 3.9, 6.8));
            head.fill(&poly(&[(3.7, 6.3), (4.6, 6.4), (3.9, 4.7), (3.5, 4.8)]), flat(LinearRgba::rgb(0.5, 0.55, 0.62)));
        }
        3 => {
            glass_strap(&mut head, k.armband);
            head.inked(&rrect(2.4, 3.8, 7.3, 7.4, 1.2), flat(rgb(0.13, 0.12, 0.10)));
            head.fill(&rrect(3.0, 4.4, 6.9, 6.8, 0.9), vgrad(rgb(0.93, 0.52, 0.12), 3.0, 6.0));
            head.fill(&poly(&[(3.7, 6.5), (4.9, 6.6), (4.0, 4.7), (3.4, 4.9)]), flat(LinearRgba::rgb(1.9, 1.5, 0.9)));
        }
        4 => {
            head.inked(&poly(&[(-3.6, 4.4), (-7.6, 3.6), (-8.6, 0.8), (-6.6, 1.2), (-3.4, 2.8)]), side(tone(k.armband, 0.5), 6.0));
            head.inked(&over_mouth, hg(tone(k.armband, 0.62)));
            for y in [1.0, 2.8] {
                head.fill(&poly(&[(-2.6, y + 1.2), (5.6, y), (5.4, y - 0.35), (-2.8, y + 0.7)]), flat(tone(k.armband, 0.3)));
            }
        }
        5 => {
            let rubber = rgb(0.17, 0.18, 0.155);
            glass_strap(&mut head, strap);
            head.fill(&poly(&[(-4.0, 3.2), (1.6, 2.2), (1.6, 1.4), (-3.6, 2.4)]), flat(strap));
            head.inked(&poly(&[(0.9, 8.4), (5.8, 8.2), (7.4, 5.4), (7.0, 2.2), (4.8, -0.4), (1.4, 0.2), (0.0, 3.8)]), vgrad(rubber, -2.0, 8.0));
            head.inked(&poly(&[(5.0, 2.8), (7.2, 4.0), (10.4, 0.6), (8.0, -1.4)]), side(rgb(0.36, 0.38, 0.27), 9.0));
            head.fill(&poly(&[(7.6, 2.5), (8.6, 3.0), (9.3, 2.0), (8.2, 1.4)]), flat(tone(k.armband, 0.9)));
            head.inked(&arc(vec2(4.4, 5.6), 1.9, 0.0, TAU, 14), flat(tone(rubber, 1.9)));
            head.fill(&arc(vec2(4.4, 5.6), 1.45, 0.0, TAU, 12), vgrad(rgb(0.35, 0.48, 0.44), 4.0, 6.6));
            head.fill(&poly(&[(3.7, 6.6), (4.6, 6.8), (3.8, 5.2), (3.4, 5.4)]), flat(LinearRgba::rgb(1.5, 1.6, 1.5)));
        }
        6 => {
            let (cloth, bone) = (rgb(0.07, 0.07, 0.075), rgb(0.88, 0.85, 0.76));
            head.inked(&over_mouth, hg(cloth));
            head.fill(&poly(&[(1.8, 5.2), (6.7, 4.9), (6.4, 3.7), (3.4, 3.3), (1.8, 4.0)]), flat(bone));
            head.fill(&poly(&[(5.6, 4.9), (6.8, 4.4), (5.7, 3.8)]), flat(cloth));
            head.fill(&poly(&[(1.4, 3.0), (6.3, 3.1), (5.6, 0.9), (4.2, 0.1), (2.0, 0.6)]), flat(bone));
            head.fill(&rrect(2.0, 1.75, 6.2, 2.15, 0.1), flat(cloth));
            for x in [2.6, 3.5, 4.4, 5.3] {
                head.fill(&rrect(x, 1.0, x + 0.28, 2.9, 0.1), flat(cloth));
            }
        }
        _ => {}
    }

    let mut cap = Shape::default();
    let print = |cap: &mut Shape| k.print(cap, (-10.0, 4.0), (10.6, 16.0), 7);
    let cloth = k.headgear;
    let chin = |head: &mut Shape| head.fill(&poly(&[(1.6, 6.6), (2.3, 6.6), (3.0, 1.0), (2.4, 0.9)]), flat(strap));
    // The band in the team's colour around whatever is on the head.
    let band = |cap: &mut Shape, x0: f32, x1: f32, y: f32| cap.fill(&poly(&[(x0, y), (x1, y + 0.5), (x1 - 0.1, y + 2.0), (x0 + 0.2, y + 1.6)]), |p| tone(k.armband, 0.8 + 0.4 * ((p.x - x0) / (x1 - x0))));
    match hat {
        0 if hood => {
            // A shemagh: a hood over the skull, the face open from the brows to the nose.
            cap.inked(&arc(vec2(0.0, 6.4), 5.6, 0.25, PI + 0.5, 16), hg(cloth));
            print(&mut cap);
            cap.fill(&poly(&[(-4.6, 9.0), (3.6, 10.6), (3.8, 10.0), (-4.4, 8.3)]), flat(tone(cloth, 0.75)));
        }
        0 => {
            chin(&mut cap);
            cap.inked(&poly(&[(4.9, 7.0), (7.4, 6.6), (7.3, 6.0), (4.7, 6.3)]), hg(cloth));
            cap.inked(&arc(vec2(0.3, 7.9), 6.0, -0.17, PI + 0.17, 16), hg(cloth));
            print(&mut cap);
            // A blue band around the helmet cover, and the mount for night vision on its front.
            cap.fill(&poly(&[(-5.5, 8.0), (6.0, 8.6), (5.9, 9.8), (-5.3, 9.3)]), flat(k.armband));
            cap.inked(&rrect(3.2, 11.0, 5.4, 12.6, 0.4), flat(rgb(0.08, 0.08, 0.09)));
        }
        // Field cap: a soft pot with a long peak.
        1 => {
            cap.inked(&poly(&[(-5.0, 7.2), (5.4, 7.7), (5.4, 11.4), (3.4, 12.8), (-2.6, 12.8), (-5.4, 11.2)]), hg(cloth));
            cap.inked(&poly(&[(4.2, 8.6), (7.6, 8.2), (10.2, 6.6), (9.8, 5.9), (4.2, 7.2)]), hg(tone(cloth, 0.85)));
            print(&mut cap);
            cap.fill(&poly(&[(-5.2, 11.0), (5.4, 11.4), (5.4, 10.9), (-5.2, 10.5)]), flat(tone(cloth, 0.6)));
            band(&mut cap, -5.1, 5.4, 7.3);
        }
        // Boonie: a wide floppy brim all round.
        2 => {
            cap.inked(&poly(&[(-5.0, 7.6), (5.4, 7.8), (4.9, 12.2), (3.0, 13.6), (-2.8, 13.6), (-4.8, 12.2)]), hg(cloth));
            print(&mut cap);
            band(&mut cap, -5.0, 5.4, 7.9);
            let mut brim = Shape::default();
            brim.inked(&poly(&[(-10.4, 5.6), (-9.6, 6.9), (-5.0, 8.6), (-4.4, 7.4)]), hg(tone(cloth, 0.8)));
            brim.inked(&poly(&[(11.0, 5.8), (10.2, 7.1), (5.4, 8.8), (4.8, 7.6)]), hg(cloth));
            brim.inked(&poly(&[(-5.2, 8.6), (5.6, 8.8), (5.2, 7.5), (-4.8, 7.3)]), hg(tone(cloth, 0.92)));
            print(&mut brim);
            cap = cap.join(&brim, Vec2::ZERO, 0.0);
        }
        // Beret: the team's own colour, pulled down over one ear, with a badge.
        3 => {
            cap.inked(&poly(&[(-5.0, 8.4), (5.4, 8.8), (6.2, 10.6), (3.4, 13.2), (-2.4, 13.4), (-8.0, 11.8), (-9.8, 8.6), (-8.4, 6.4), (-5.6, 6.8)]), hg(tone(k.armband, 0.62)));
            cap.fill(&poly(&[(-7.6, 11.0), (-2.0, 12.6), (3.4, 12.2), (-1.6, 11.4)]), flat(tone(k.armband, 0.95)));
            cap.inked(&poly(&[(-5.0, 7.0), (5.4, 7.7), (5.5, 9.2), (-5.1, 8.5)]), flat(rgb(0.10, 0.09, 0.08)));
            cap.inked(&arc(vec2(3.7, 10.4), 1.15, 0.0, TAU, 8), flat(rgb(0.95, 0.76, 0.34).with_alpha(0.0)));
            cap.fill(&arc(vec2(3.6, 10.6), 0.5, 0.0, TAU, 6), flat(rgb(1.0, 0.95, 0.75).with_alpha(0.0)));
        }
        // Tactical: a high cut helmet over a headset with its microphone.
        4 | 6 => {
            cap.inked(&arc(vec2(0.2, 8.0), 6.1, 0.0, PI, 16), hg(cloth));
            cap.inked(&poly(&[(-5.9, 8.4), (-1.8, 8.4), (-2.6, 5.4), (-5.4, 4.8)]), hg(cloth));
            cap.inked(&poly(&[(4.4, 8.6), (7.0, 8.2), (6.9, 7.5), (4.4, 7.6)]), hg(cloth));
            print(&mut cap);
            band(&mut cap, -5.8, 6.1, 8.0);
            cap.inked(&poly(&[(-3.6, 10.6), (2.4, 10.9), (2.4, 11.9), (-3.4, 11.6)]), flat(rgb(0.09, 0.09, 0.10)));
            cap.inked(&arc(vec2(-0.6, 5.2), 2.3, 0.0, TAU, 12), vgrad(rgb(0.20, 0.21, 0.19), 3.0, 7.0));
            cap.fill(&arc(vec2(-0.6, 5.2), 1.2, 0.0, TAU, 10), flat(rgb(0.08, 0.08, 0.08)));
            cap.fill(&poly(&[(0.4, 3.6), (1.0, 3.9), (5.6, 1.6), (5.4, 1.1)]), flat(rgb(0.07, 0.07, 0.07)));
            cap.inked(&arc(vec2(6.0, 1.5), 0.7, 0.0, TAU, 8), flat(rgb(0.10, 0.10, 0.10)));
            if hat == 6 {
                // Two tubes down in front of the eyes, with a green glow in the glass.
                let dark = rgb(0.13, 0.14, 0.13);
                cap.inked(&poly(&[(4.6, 12.4), (6.4, 11.4), (8.0, 8.0), (6.6, 7.6), (4.0, 10.8)]), flat(dark));
                cap.inked(&rrect(4.8, 6.0, 11.0, 8.2, 0.6), vgrad(dark, 5.4, 8.2));
                cap.inked(&rrect(5.0, 4.4, 11.4, 6.5, 0.6), vgrad(tone(dark, 1.5), 4.0, 6.5));
                cap.fill(&rrect(10.7, 4.7, 11.6, 6.2, 0.2), flat(LinearRgba::rgb(0.25, 2.4, 0.6)));
                cap.fill(&rrect(10.4, 6.4, 11.2, 7.8, 0.2), flat(LinearRgba::rgb(0.15, 1.4, 0.35)));
            }
        }
        // Bush hat: a pinched crown, the brim curled up in front, a feather in the band.
        5 => {
            cap.inked(&poly(&[(-5.0, 8.0), (5.2, 8.2), (4.6, 13.4), (2.6, 14.8), (0.4, 13.6), (-2.2, 14.8), (-4.8, 13.2)]), hg(cloth));
            print(&mut cap);
            band(&mut cap, -5.0, 5.2, 8.6);
            cap.inked(&poly(&[(-3.8, 9.2), (-2.8, 9.2), (-4.6, 16.4), (-6.4, 18.6), (-6.2, 15.4)]), side(rgb(0.86, 0.82, 0.70), 6.0));
            let mut brim = Shape::default();
            brim.inked(&poly(&[(-11.2, 7.0), (-10.4, 8.0), (0.0, 9.0), (0.0, 7.5)]), hg(tone(cloth, 0.84)));
            brim.inked(&poly(&[(0.0, 9.0), (7.4, 8.9), (11.0, 10.8), (11.6, 10.0), (8.4, 7.6), (0.0, 7.5)]), hg(cloth));
            print(&mut brim);
            cap = cap.join(&brim, Vec2::ZERO, 0.0);
            chin(&mut head);
        }
        // Steel helmet: a deep pot that flares over the neck, with a net and a playing card in the band.
        7 => {
            let steel = tone(cloth, 0.8);
            chin(&mut cap);
            cap.inked(&arc(vec2(0.2, 8.2), 6.7, -0.05, PI + 0.05, 16), hg(steel));
            cap.inked(&poly(&[(-6.4, 8.8), (6.8, 8.8), (9.2, 7.0), (8.8, 6.4), (4.4, 7.2), (-3.8, 6.9), (-7.4, 4.4), (-8.6, 5.0)]), hg(tone(steel, 0.9)));
            print(&mut cap);
            for i in 0..5 {
                let x = -4.6 + 2.3 * i as f32;
                cap.fill(&poly(&[(x, 9.8), (x + 0.3, 9.8), (x + 2.0, 14.0 - (x + 1.0).abs() * 0.35), (x + 1.7, 14.0 - (x + 1.0).abs() * 0.35)]), flat(tone(steel, 0.5)));
            }
            band(&mut cap, -6.4, 6.8, 8.4);
            cap.inked(&poly(&[(0.6, 8.8), (3.0, 9.0), (2.8, 12.0), (0.4, 11.8)]), flat(rgb(0.90, 0.88, 0.80)));
            cap.fill(&poly(&[(1.7, 11.2), (2.4, 10.4), (1.7, 9.6), (1.0, 10.4)]), flat(rgb(0.10, 0.10, 0.10)));
        }
        // Fur hat: a tall soft block with the flaps down over the ears.
        8 => {
            let fur = |s: &mut Shape, x0: f32, y0: f32, x1: f32, y1: f32, c: LinearRgba| {
                s.inked(&rrect(x0, y0, x1, y1, 1.4), vgrad(c, y0 - 2.0, y1 + 1.0));
                let mut x = x0 + 0.8;
                while x < x1 - 0.8 {
                    s.fill(&poly(&[(x, y1 - 0.3), (x + 1.0, y1 - 0.2), (x + 0.2, y0 + 0.9)]), flat(tone(c, 1.45)));
                    x += 1.3;
                }
            };
            let pelt = rgb(0.34, 0.27, 0.20);
            cap.inked(&poly(&[(-5.8, 9.4), (6.0, 9.6), (6.0, 14.2), (3.6, 15.2), (-3.4, 15.2), (-5.8, 14.0)]), hg(cloth));
            print(&mut cap);
            fur(&mut cap, -4.8, 1.2, 0.8, 9.0, tone(pelt, 0.9));
            fur(&mut cap, -6.6, 7.4, 7.0, 11.8, pelt);
            cap.fill(&poly(&[(-1.6, 1.6), (-1.0, 1.6), (0.6, -1.0), (0.0, -1.2)]), flat(strap));
            cap.fill(&poly(&[(-5.6, 12.4), (6.0, 12.6), (6.0, 13.8), (-5.6, 13.6)]), flat(k.armband));
            cap.inked(&arc(vec2(4.6, 10.0), 1.3, 0.0, TAU, 5), flat(rgb(0.95, 0.76, 0.34).with_alpha(0.0)));
        }
        // Winged helmet: polished steel, a brass rim and two great white wings.
        _ => {
            let (steel, brass) = (rgb(0.52, 0.55, 0.60).with_alpha(0.0), rgb(0.90, 0.66, 0.26).with_alpha(0.0));
            let mut wing = Shape::default();
            for (i, (tip, wide)) in [(vec2(-12.4, 13.2), 1.5), (vec2(-12.0, 16.6), 1.7), (vec2(-10.0, 19.6), 1.8), (vec2(-7.0, 21.4), 1.8)].into_iter().enumerate() {
                let root = vec2(-1.8 - 0.7 * (3 - i) as f32, 8.6 + 0.5 * i as f32);
                let across = (tip - root).normalize().perp() * wide;
                let mid = root.lerp(tip, 0.55);
                wing.inked(&[root - across * 0.7, mid - across, tip, mid + across, root + across * 0.7], vgrad(rgb(0.93, 0.92, 0.87), 4.0, 18.0));
                wing.fill(&[root, mid + across * 0.12, tip.lerp(mid, 0.2), mid - across * 0.12], flat(rgb(0.62, 0.62, 0.60)));
            }
            cap.inked(&arc(vec2(0.3, 8.0), 6.0, -0.05, PI + 0.05, 16), hg(steel));
            cap.fill(&poly(&[(-0.6, 13.8), (1.6, 13.8), (2.0, 8.6), (-0.2, 8.6)]), flat(tone(brass, 0.9)));
            cap.fill(&poly(&[(2.8, 12.4), (4.0, 11.6), (4.8, 9.4), (3.6, 9.6)]), flat(tone(steel, 2.0)));
            band(&mut cap, -5.8, 6.4, 7.4);
            cap.inked(&poly(&[(4.6, 8.4), (6.8, 8.4), (6.6, 4.4), (5.6, 4.2)]), flat(brass));
            cap = cap.join(&wing, Vec2::ZERO, 0.0);
            cap.inked(&arc(vec2(-2.4, 9.0), 1.7, 0.0, TAU, 12), flat(brass));
        }
    }
    if helmet && eyes == 5 {
        chin(&mut cap);
    }
    let mut head = head.join(&cap, Vec2::ZERO, 0.0);
    if eyes == 0 {
        scarf(&mut head);
    }
    head
}

/// The badge on the upper arm, around its own middle.
fn patch(style: u8) -> Shape {
    let (gold, bone, dark) = (rgb(0.95, 0.74, 0.32), rgb(0.88, 0.86, 0.78), rgb(0.06, 0.06, 0.07));
    let mut s = Shape::default();
    let ground = [rgb(0.14, 0.16, 0.20), rgb(0.13, 0.18, 0.24), dark, rgb(0.10, 0.17, 0.30), rgb(0.32, 0.08, 0.12), dark, rgb(0.13, 0.20, 0.12)][usize::from(style) - 1];
    s.fill(&arc(Vec2::ZERO, 2.0, 0.0, TAU, 14), flat(tone(gold, 0.7)));
    s.fill(&arc(Vec2::ZERO, 1.72, 0.0, TAU, 14), flat(ground));
    match style {
        1 => {
            let star: Vec<Vec2> = (0..10).map(|i| Vec2::from_angle(PI / 2.0 + i as f32 * PI / 5.0) * if i % 2 == 0 { 1.45 } else { 0.6 }).collect();
            s.fill(&star, flat(gold));
        }
        2 => {
            s.fill(&poly(&[(-1.2, 1.35), (-0.45, 0.6), (0.45, 0.6), (1.2, 1.35), (1.0, -0.2), (0.0, -1.4), (-1.0, -0.2)]), flat(rgb(0.62, 0.66, 0.70)));
            for x in [-0.45, 0.45] {
                s.fill(&arc(vec2(x, 0.15), 0.2, 0.0, TAU, 5), flat(gold));
            }
            s.fill(&poly(&[(-0.3, -0.8), (0.3, -0.8), (0.0, -1.3)]), flat(dark));
        }
        3 => {
            s.fill(&arc(vec2(0.0, 0.3), 1.05, 0.0, TAU, 10), flat(bone));
            s.fill(&rrect(-0.6, -1.25, 0.6, -0.4, 0.2), flat(bone));
            for x in [-0.42, 0.42] {
                s.fill(&arc(vec2(x, 0.25), 0.3, 0.0, TAU, 6), flat(dark));
            }
            s.fill(&rrect(-0.08, -1.2, 0.08, -0.6, 0.02), flat(dark));
        }
        4 => {
            s.fill(&rrect(-0.17, -1.2, 0.17, 1.0, 0.1), flat(bone));
            s.fill(&rrect(-0.7, 0.45, 0.7, 0.75, 0.1), flat(bone));
            s.fill(&arc(vec2(0.0, 1.15), 0.32, 0.0, TAU, 8), flat(bone));
            for x in [-1.0, 1.0] {
                s.fill(&poly(&[(0.0, -1.35), (0.0, -0.95), (x * 1.1, -0.05), (x * 1.3, -0.5)]), flat(bone));
            }
        }
        5 => {
            for (a, b) in [((-1.3, 0.9), (-0.2, -0.3)), ((0.0, 1.25), (0.0, -0.3)), ((1.3, 0.9), (0.2, -0.3))] {
                s.fill(&poly(&[a, (b.0 - 0.75, b.1), (b.0 + 0.75, b.1)]), flat(gold));
            }
            s.fill(&rrect(-1.1, -0.95, 1.1, -0.2, 0.1), flat(gold));
            s.fill(&arc(vec2(0.0, -0.55), 0.24, 0.0, TAU, 6), flat(rgb(0.8, 0.15, 0.12)));
        }
        6 => {
            s.fill(&poly(&[(0.55, 1.5), (-0.95, -0.15), (0.15, 0.1)]), flat(gold));
            s.fill(&poly(&[(-0.55, -1.5), (0.95, 0.15), (-0.15, -0.1)]), flat(gold));
        }
        _ => {
            s.fill(&poly(&[(-1.3, 0.9), (-0.4, 1.2), (0.5, 0.7), (1.5, -0.2), (1.4, -0.8), (0.2, -0.9), (-1.2, -0.7)]), flat(rgb(0.50, 0.33, 0.20)));
            s.fill(&poly(&[(0.6, -0.5), (1.0, -0.5), (1.15, 0.4)]), flat(bone));
            s.fill(&arc(vec2(0.1, 0.35), 0.17, 0.0, TAU, 5), flat(dark));
        }
    }
    s
}

/// A Santa hat in the colour of his side. Its loose top is a part of its own. `top` is the height of the crown.
fn santa_hat(head: &mut Shape, top: f32, cloth: LinearRgba) {
    head.inked(&poly(&[(-5.6, top - 0.6), (6.0, top), (3.4, top + 4.4), (-0.6, top + 6.2), (-3.6, top + 5.6), (-5.2, top + 3.0)]), vgrad(cloth, top - 1.0, top + 6.0));
    head.inked(&rrect(-6.4, top - 2.2, 6.8, top + 0.4, 1.2), vgrad(of(HAT_FUR), top - 2.2, top + 0.4));
}

/// The hat's top from the crown to the bobble, hanging along -Y.
fn hat_tip(cloth: LinearRgba) -> Shape {
    let mut tip = Shape::default();
    tip.inked(&capsule(2.1, 1.1, HAT_TIP_LENGTH - 1.0), side(cloth, 2.4));
    tip.inked(&arc(vec2(0.0, -HAT_TIP_LENGTH), 1.9, 0.0, TAU, 10), flat(of(HAT_FUR)));
    tip
}
