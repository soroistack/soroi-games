//! The line that says what the player can do here, as a plate: the button, a picture and short words. A thing that takes
//! time fills the plate.

use bevy::prelude::*;
use kickback_sim::{Cause, GrenadeKind, WeaponKind};

use crate::{
    pad::{Act, PadInUse},
    ui::{self, Icon},
};

/// The words as the HUD writes them, like "E  TAKE M4" or "HOLD E TO REVIVE TOM". `dress` turns them into the plate.
#[derive(Component)]
pub struct Words;

#[derive(Component)]
pub struct Row;

#[derive(Component)]
pub struct PromptPlate;

pub fn gun_icon(kind: WeaponKind) -> Icon {
    match kind {
        WeaponKind::Pistol | WeaponKind::Revolver | WeaponKind::MachinePistol | WeaponKind::SawnOff => Icon::Pistol,
        WeaponKind::GrenadeLauncher => Icon::Frag,
        WeaponKind::Rocket => Icon::Law,
        WeaponKind::Tools => Icon::Spade,
        _ => Icon::Rifle,
    }
}

pub fn grenade_icon(kind: GrenadeKind) -> Icon {
    match kind {
        GrenadeKind::Frag => Icon::Frag,
        GrenadeKind::Flash => Icon::Flash,
        GrenadeKind::Smoke => Icon::Smoke,
    }
}

pub fn cause_icon(weapon: Option<WeaponKind>, cause: Option<Cause>) -> Icon {
    match (weapon, cause) {
        (Some(gun), _) => gun_icon(gun),
        (_, Some(Cause::Grenade)) => Icon::Frag,
        (_, Some(Cause::Butt)) => Icon::Rifle,
        (_, Some(Cause::Knife)) => Icon::Knife,
        _ => Icon::Skull,
    }
}

fn icon_for(words: &str) -> Icon {
    let has = |w: &str| words.contains(w);
    match () {
        _ if has("REVIV") => Icon::Medic,
        _ if has("LOSING") => Icon::Danger,
        _ if has("CONTESTED") => Icon::Sword,
        _ if has("HEALS") => Icon::Shield,
        _ if has("TRENCH") => Icon::Flag,
        _ if has("MAN ") => Icon::Aim,
        _ if has("LEAVE") => Icon::Exit,
        _ => Icon::Rifle,
    }
}

pub fn dress(
    mut commands: Commands,
    pad: Res<PadInUse>,
    words: Single<Ref<Text>, With<Words>>,
    row: Single<Entity, With<Row>>,
    mut plate: Single<&mut Visibility, With<PromptPlate>>,
) {
    if !words.is_changed() && !pad.is_changed() {
        return;
    }
    plate.set_if_neq(if words.0.is_empty() { Visibility::Hidden } else { Visibility::Inherited });
    let button = Act::Use.label(pad.0);
    let (key, rest) = if let Some(rest) = words.0.strip_prefix("HOLD E TO ") {
        (Some(format!("HOLD {button}")), rest)
    } else if let Some(rest) = words.0.strip_prefix("E  ") {
        (Some(button.to_string()), rest)
    } else {
        (None, words.0.as_str())
    };
    commands.entity(*row).despawn_children().with_children(|p| {
        p.spawn(ui::icon(icon_for(&words.0), 24.0, ui::INK));
        if let Some(key) = key {
            p.spawn(ui::keycap(key, 14.0, ui::GOLD));
        }
        p.spawn((ui::caps(rest, 15.0, ui::INK), TextLayout::no_wrap()));
    });
}
