//! The kinds of rounds on screen: goals, the vote and the places that count. Rules: `kickback_sim::modes`.

#[cfg(feature = "hud")]
pub(crate) mod hud;
pub mod vote;
pub mod words;

use bevy::prelude::*;
use kickback_sim::{
    Event, World,
    modes::{self, Mode, News},
};

use crate::{Noise, NoiseKind, Sim, SimEvent};

pub struct ModesPlugin;

impl Plugin for ModesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(vote::VotePlugin).add_systems(Update, sounds);
        #[cfg(feature = "hud")]
        app.add_plugins(hud::ModesHudPlugin);
    }
}

/// `KICKBACK_MODE=stages` starts the offline game with that kind of round, for tests.
pub fn start_from_env(world: &mut World) {
    if std::env::var("KICKBACK_MODE").as_deref() == Ok("stages") {
        let seed = world.map.seed & !modes::SECOND_LEG;
        modes::start(world, Mode::Stages, seed);
    }
}

/// The far siren when the time is up.
fn sounds(mut events: MessageReader<SimEvent>, sim: Res<Sim>, mut noise: MessageWriter<Noise>) {
    for SimEvent(event) in events.read() {
        if let Event::Mode(News::Overtime) = event {
            noise.write(Noise { kind: NoiseKind::Siren, pos: sim.0.map.fobs[sim.0.play.active as usize] + Vec2::Y * 700.0, volume: 0.35 });
        }
    }
}
