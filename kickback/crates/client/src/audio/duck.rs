//! A bullet that hits the parapet right in front of you throws earth over your helmet.

use super::*;

/// Closer than this a hit throws its earth on you.
const SHOWER: f32 = 150.0;
/// Seconds between two showers. A machine gun on your parapet is one long one.
const APART: f32 = 0.16;

pub(super) fn duck(sim: Res<Sim>, me: Res<LocalPlayer>, time: Res<Time>, mut next: Local<f32>, mut events: MessageReader<SimEvent>, mut out: MessageWriter<cues::Cue>) {
    let world = &sim.0;
    let Some(s) = world.soldier(me.0).filter(|s| s.alive) else {
        events.clear();
        return;
    };
    let (ear, now) = (s.head_center(), time.elapsed_secs());
    let mut hit: Option<(f32, Vec2)> = None;
    let mut mine = false;
    for SimEvent(event) in events.read() {
        match *event {
            Event::Shot { shooter, .. } => mine |= shooter == me.0,
            Event::Impact { pos, normal, .. } => {
                let far = pos.distance(ear);
                let soft = matches!(struck(&world.map, pos, normal), Struck::Bag | Struck::Of(Material::Earth));
                if far < SHOWER && soft && hit.is_none_or(|h| far < h.0) {
                    hit = Some((far, pos));
                }
            }
            _ => {}
        }
    }
    // Your own shot into the bank in front of you is no reason to duck.
    if let Some((far, pos)) = hit.filter(|_| !mine && now >= *next) {
        *next = now + APART;
        out.write(cues::Cue(Sfx::Shower, pos, 0.75 - 0.4 * far / SHOWER));
    }
}
