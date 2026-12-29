//! Sounds that no event of the sim asks for: bullets into water, bent bullets, wading, cries, effort and breath.

use kickback_sim::water::water_at;

use super::*;

/// A sound for `play_sounds` to play this tick: what, where, how loud.
#[derive(Message, Clone, Copy)]
pub(super) struct Cue(pub(super) Sfx, pub(super) Vec2, pub(super) f32);

/// Splashes in one tick. A minigun into a river would drown the rest.
const SPLASHES: usize = 3;

#[derive(Default)]
pub(super) struct Seen {
    /// Where each bullet over the water was.
    bullets: HashMap<u32, Vec2>,
    /// Who stands in water, and how far he waded since the last step.
    wading: HashMap<PlayerId, f32>,
    /// How out of breath the local player is, 0..1, and when he breathes next.
    tired: f32,
    next_breath: f32,
    /// Who is being patched up: his health or how far he is, and when the next sound of it comes.
    care: HashMap<PlayerId, (f32, f32)>,
}

pub(super) fn cues(sim: Res<Sim>, me: Res<LocalPlayer>, time: Res<Time>, mut events: MessageReader<SimEvent>, mut touches: MessageReader<Touch>, mut seen: Local<Seen>, mut out: MessageWriter<Cue>) {
    let (world, dt) = (&sim.0, time.delta_secs());
    let level = |x: f32| water_at(&world.map, &world.water, x);
    let seen = &mut *seen;

    let mut splashes = 0;
    let mut now = HashMap::new();
    for b in &world.bullets {
        let Some(top) = level(b.pos.x) else { continue };
        if b.pos.y > top {
            now.insert(b.id, b.pos);
        } else if seen.bullets.contains_key(&b.id) && splashes < SPLASHES {
            splashes += 1;
            out.write(Cue(Sfx::Splash, Vec2::new(b.pos.x, top), 0.6));
        }
    }
    seen.bullets = now;

    // The own bullet is at a man: one soft slap of cloth, near the ear like the hit that the server may confirm.
    if let Some(t) = touches.read().last() {
        let ear = world.soldier(me.0).map_or(t.pos, |s| s.head_center());
        out.write(Cue(Sfx::Bag, ear + (t.pos - ear).clamp_length_max(500.0), 0.3));
    }

    for SimEvent(event) in events.read() {
        match *event {
            Event::Impact { pos, normal, .. } => match level(pos.x) {
                Some(top) if pos.y <= top + 4.0 => {
                    if splashes < SPLASHES {
                        splashes += 1;
                        out.write(Cue(Sfx::Splash, Vec2::new(pos.x, top), 0.6));
                    }
                }
                _ => {
                    // Steel sends more of them on than stone. Earth, wood and sand keep them.
                    let glances = match struck(&world.map, pos, normal) {
                        Struck::Of(Material::Metal) => 0.4,
                        s if s.hard() => 0.15,
                        _ => 0.0,
                    };
                    if fastrand::f32() < glances {
                        out.write(Cue(Sfx::Ricochet, pos, 0.4));
                    }
                }
            },
            Event::Plate { pos, .. } if fastrand::f32() < 0.4 => {
                out.write(Cue(Sfx::Ricochet, pos, 0.5));
            }
            Event::Hit { victim, pos, .. } if fastrand::f32() < 0.55 => {
                out.write(Cue(Sfx::Hurt, pos, if victim == me.0 { 0.45 } else { 0.4 }));
            }
            // A man hit in the head makes no sound.
            Event::Killed { pos, zone, .. } if zone != Some(HitZone::Head) && fastrand::f32() < 0.7 => {
                out.write(Cue(Sfx::LastCry, pos, 0.5));
            }
            Event::Vaulted { hand, .. } => {
                out.write(Cue(Sfx::Heave, hand, 0.25));
            }
            Event::Swung { id } | Event::GrenadeThrown { id, .. } => {
                if let Some(s) = world.soldier(id) {
                    out.write(Cue(Sfx::Heave, s.head_center(), 0.32));
                }
            }
            Event::RoundOver { winner } => {
                // The nearest of the winners cheer, wherever the ear is.
                let ear = world.soldier(me.0).map_or(Vec2::ZERO, |s| s.pos);
                let men = world.soldiers.iter().filter(|s| s.alive && s.team == winner);
                if let Some(s) = men.min_by(|a, b| a.pos.distance(ear).total_cmp(&b.pos.distance(ear))) {
                    out.write(Cue(Sfx::Cheer, s.head_center(), 0.7));
                }
            }
            _ => {}
        }
    }

    let clock = time.elapsed_secs();
    for s in &world.soldiers {
        // A dead man counts from -1 up to 0 as he is brought back, so he only ever goes up while hands work on him.
        let state = if s.alive { s.health } else { s.revive - 1.0 };
        let (was, next) = seen.care.entry(s.id).or_insert((state, 0.0));
        let near = if s.id == me.0 { 1.0 } else { 0.7 };
        if s.alive && *was < 0.0 && *was > -0.3 {
            out.write(Cue(Sfx::Heave, s.head_center(), 0.35 * near));
            out.write(Cue(Sfx::GearUp, s.pos, 0.5 * near));
            *next = clock + 1.0;
        } else if state > *was && s.alive == (*was >= 0.0) && clock > *next {
            *next = clock + 0.75 + 0.5 * fastrand::f32();
            out.write(Cue(Sfx::Dress, s.pos + Vec2::Y * 20.0, 0.45 * near));
            // His breath calms down as it goes on.
            let left = if s.alive { 1.0 - s.health / kickback_sim::MAX_HEALTH } else { -s.revive + 1.0 };
            if fastrand::f32() < 0.7 {
                out.write(Cue(Sfx::Breath, s.head_center(), (0.06 + 0.22 * left) * near));
            }
        }
        *was = state;
        let top = level(s.pos.x).filter(|top| s.alive && s.pos.y < top - 3.0);
        let Some(top) = top else {
            seen.wading.remove(&s.id);
            continue;
        };
        let at = Vec2::new(s.pos.x, top);
        let Some(way) = seen.wading.get_mut(&s.id) else {
            seen.wading.insert(s.id, 0.0);
            if s.vel.y < -250.0 {
                out.write(Cue(Sfx::Plunge, at, (-s.vel.y / 700.0).clamp(0.4, 1.0)));
            }
            continue;
        };
        *way += s.vel.length() * dt;
        if *way > 40.0 {
            *way = 0.0;
            out.write(Cue(Sfx::Wade, at, if s.id == me.0 { 0.28 } else { 0.34 }));
        }
    }

    // After a long run, or badly hurt, you hear your own breath.
    let Some(s) = world.soldier(me.0).filter(|s| s.alive) else {
        seen.tired = 0.0;
        return;
    };
    let runs = s.grounded && s.input.sprint && s.vel.x.abs() > 150.0;
    seen.tired = (seen.tired + dt * if runs { 0.14 } else { -0.2 }).clamp(0.0, 1.0);
    let need = seen.tired.max(1.0 - s.health / LOW_HEALTH);
    if need > 0.45 && clock > seen.next_breath {
        seen.next_breath = clock + 1.75 - 0.5 * need;
        out.write(Cue(Sfx::Breath, s.head_center(), 0.08 + 0.16 * need));
    }
}
