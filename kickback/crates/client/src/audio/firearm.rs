//! Every gun, near and far. Near by it is a shot recorded on a range, with a low punch and a tail mixed under it, from The
//! Free Firearm Sound Library (CC0) on OpenGameArt. Far off only a dull pop of the same shot is left, and it rolls over the land.

use super::{studio::{Recipe, recording, takes}, *};

const RECORDED: [(WeaponKind, [&[u8]; 3]); 14] = [
    (WeaponKind::Rifle, [include_bytes!("../../sounds/rifle_0.ogg"), include_bytes!("../../sounds/rifle_1.ogg"), include_bytes!("../../sounds/rifle_2.ogg")]),
    (WeaponKind::Dmr, [include_bytes!("../../sounds/dmr_0.ogg"), include_bytes!("../../sounds/dmr_1.ogg"), include_bytes!("../../sounds/dmr_2.ogg")]),
    (WeaponKind::Smg, [include_bytes!("../../sounds/smg_0.ogg"), include_bytes!("../../sounds/smg_1.ogg"), include_bytes!("../../sounds/smg_2.ogg")]),
    (WeaponKind::MachinePistol, [include_bytes!("../../sounds/machine_pistol_0.ogg"), include_bytes!("../../sounds/machine_pistol_1.ogg"), include_bytes!("../../sounds/machine_pistol_2.ogg")]),
    (WeaponKind::Lmg, [include_bytes!("../../sounds/lmg_0.ogg"), include_bytes!("../../sounds/lmg_1.ogg"), include_bytes!("../../sounds/lmg_2.ogg")]),
    (WeaponKind::Sniper, [include_bytes!("../../sounds/sniper_0.ogg"), include_bytes!("../../sounds/sniper_1.ogg"), include_bytes!("../../sounds/sniper_2.ogg")]),
    (WeaponKind::Pistol, [include_bytes!("../../sounds/pistol_0.ogg"), include_bytes!("../../sounds/pistol_1.ogg"), include_bytes!("../../sounds/pistol_2.ogg")]),
    (WeaponKind::Revolver, [include_bytes!("../../sounds/revolver_0.ogg"), include_bytes!("../../sounds/revolver_1.ogg"), include_bytes!("../../sounds/revolver_2.ogg")]),
    (WeaponKind::Shotgun, [include_bytes!("../../sounds/shotgun_0.ogg"), include_bytes!("../../sounds/shotgun_1.ogg"), include_bytes!("../../sounds/shotgun_2.ogg")]),
    (WeaponKind::SawnOff, [include_bytes!("../../sounds/sawn_off_0.ogg"), include_bytes!("../../sounds/sawn_off_1.ogg"), include_bytes!("../../sounds/sawn_off_2.ogg")]),
    (WeaponKind::Ak, [include_bytes!("../../sounds/ak_0.ogg"), include_bytes!("../../sounds/ak_1.ogg"), include_bytes!("../../sounds/ak_2.ogg")]),
    (WeaponKind::Aug, [include_bytes!("../../sounds/aug_0.ogg"), include_bytes!("../../sounds/aug_1.ogg"), include_bytes!("../../sounds/aug_2.ogg")]),
    (WeaponKind::Vector, [include_bytes!("../../sounds/vector_0.ogg"), include_bytes!("../../sounds/vector_1.ogg"), include_bytes!("../../sounds/vector_2.ogg")]),
    (WeaponKind::Minigun, [include_bytes!("../../sounds/minigun_0.ogg"), include_bytes!("../../sounds/minigun_1.ogg"), include_bytes!("../../sounds/minigun_2.ogg")]),
];

/// Guns that fire in bursts get every shot a second time, a shade lower, so a burst never repeats itself.
fn bursts(kind: WeaponKind) -> bool {
    matches!(kind, WeaponKind::Rifle | WeaponKind::Ak | WeaponKind::Aug | WeaponKind::Lmg | WeaponKind::Smg | WeaponKind::Vector | WeaponKind::MachinePistol)
}

pub(super) fn recipes(list: &mut Vec<Recipe>) {
    for (kind, shots) in RECORDED {
        for shot in shots {
            takes(list, Sfx::Shot(kind), 1, move |_| recording(shot, 1.0));
        }
        for shot in shots.into_iter().filter(|_| bursts(kind)) {
            takes(list, Sfx::Shot(kind), 1, move |_| recording(shot, 0.965));
        }
        for shot in shots {
            takes(list, Sfx::Far(kind), 1, move |rng| far(rng, &recording(shot, 0.94), 2.3, 640.0));
        }
    }
    // The tubes have no recording of their own. From far away they are a slow shotgun.
    let (_, shots) = RECORDED.into_iter().find(|r| r.0 == WeaponKind::Shotgun).unwrap();
    for kind in [WeaponKind::GrenadeLauncher, WeaponKind::Rocket] {
        for shot in shots {
            takes(list, Sfx::Far(kind), 1, move |rng| far(rng, &recording(shot, 0.7), 2.3, 520.0));
        }
    }
}

/// What the air leaves of a sound over a long way: its low end, and the hills that give it back late and dark.
pub(super) fn far(rng: &mut Rng, near: &[f32], seconds: f32, clear: f32) -> Vec<f32> {
    let mut b = vec![0.0; idx(seconds)];
    let mut lay = |at: f32, cutoff: f32, gain: f32| {
        let (mut one, mut two) = (Biquad::new(Pass::Low, cutoff, 0.7), Biquad::new(Pass::Low, cutoff, 0.7));
        for (out, x) in b.iter_mut().skip(idx(at)).zip(near) {
            *out += gain * two.run(one.run(*x));
        }
    };
    lay(0.0, clear, 1.0);
    for _ in 0..9 {
        let late = rng.f32().powf(1.4);
        lay(0.1 + 0.55 * seconds * late, jitter(clear * (0.62 - 0.32 * late), 0.2), 0.42 * (1.0 - 0.85 * late));
    }
    let out = idx(0.5);
    let n = b.len();
    b[n - out..].iter_mut().enumerate().for_each(|(j, x)| *x *= 1.0 - j as f32 / out as f32);
    finish(b, 0.8)
}
