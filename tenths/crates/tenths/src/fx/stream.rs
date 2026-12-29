//! What a car stirs up because it is fast or works hard: air and dust that stream past, sparks when the floor touches the
//! road, dust off the kerbs, and smoke from hot tyres and brakes.

use tenths_sim::car::RIDE;

use super::*;
use crate::library::Library;
use crate::sprung::kerbs;

/// Metres a spring is pushed in when the floor of the car reaches the road. There the sim's springs meet their stops.
const FLOOR: f32 = 0.15;

pub fn flow(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    seats: Query<(&Seat, &Seen, &Stance)>,
    (now, air, library, settings): (Res<Now>, Res<Air>, Res<Library>, Res<Settings>),
    reel: Option<Res<Reel>>,
    mut bits: ResMut<Bits>,
    mut due: Local<f32>,
    (mut tyres, mut kept): (Local<[f32; SEATS]>, Local<u32>),
) {
    let racing = matches!(screen.get(), Screen::Race | Screen::Party | Screen::Lesson);
    if !racing && reel.is_none() {
        return;
    }
    let dt = time.delta_secs();
    *due += dt * 60.0;
    let rounds = *due as usize;
    *due -= rounds as f32;
    // Air only streams past a camera that moves with the car.
    let rides = reel.as_ref().is_none_or(|r| r.view(r.step()).rides);
    let wind = if air.kind.is_some() { air.wind() * 13.0 } else { Vec3::ZERO };
    let track = library.current().map(|e| &e.track);
    let bits = &mut bits.0;
    let first = bits.len();
    for (seat, seen, stance) in &seats {
        let car = &seat.race.car;
        let slip = (car.slip() as f32).abs();
        let rub = car.drift as f32 * smoothstep(8.0, 25.0, seen.speed) * (slip * 3.0).min(1.0);
        let hot = &mut tyres[seat.no];
        *hot = (*hot + (rub * 0.85 - 0.40 * *hot) * dt).clamp(0.0, 1.0);
        let kerb = track.map_or([false; 2], |t| kerbs(car, t));
        for _ in 0..rounds {
            if rides {
                rush(seat, seen, &now, wind, bits);
            }
            // In a replay the road has its own dust.
            if racing && now.wet < 0.4 && fastrand::f32() < 0.5 {
                road_dust(seat, seen, &now, bits);
            }
            floor(seat, seen, &now, bits);
            stripes(seat, seen, &now, kerb, bits);
            smoke(seat, seen, &now, *hot, stance.heat, bits);
        }
        // It comes down so hard that the floor hits the road.
        let deep = car.wheels.iter().map(|w| w.squeeze as f32).fold(0.0, f32::max);
        if seen.landed > 5.0 && deep > FLOOR * 0.8 && car.soft() == 0.0 {
            for z in [-1.5, 1.4] {
                let at = seen.pos + seen.rot * Vec3::new(between(-0.6, 0.6), -0.45, z);
                sparks((seen.landed * 1.4).min(22.0) as usize, at, seen.rot * Vec3::Y, seen, &now, bits);
            }
        }
    }
    thin(bits, first, &settings, &mut kept);
}

/// Streaks of air and specks of dust that hang in it. How many there are follows how fast the air goes by.
fn rush(seat: &Seat, seen: &Seen, now: &Now, wind: Vec3, bits: &mut Vec<Bit>) {
    let through = seen.vel - wind;
    let speed = through.length();
    let ahead = through.normalize_or(seen.rot * Vec3::NEG_Z);
    let near = |bits: &mut Vec<Bit>, look: Look, far: f32, side: f32, high: f32, wide: f32, color: LinearRgba, drag: f32| {
        let side = if fastrand::bool() { side } else { -side };
        let pos = seen.pos + ahead * far + seen.rot * Vec3::new(side, high, 0.0);
        // Until it is behind the camera.
        let life = ((far + 9.0) / speed.max(8.0)).min(2.2);
        bits.push(Bit { look, size: (wide, wide), drag, only: Some(seat.no), ..puff(pos, wind + scatter(0.8), (wide, wide), life, color) });
    };
    let light = 0.6 + now.lamps * 0.06;
    let much = if seat.race.car.boost > 0.0 { 1.0 } else { smoothstep(36.0, 80.0, speed) * 0.65 };
    if fastrand::f32() < much {
        let color = LinearRgba::new(light, light, light, 0.10 + 0.12 * much);
        near(bits, Look::Line(0.055), between(28.0, 38.0), between(3.2, 9.5), between(0.3, 6.0), 0.014, color, 0.0);
    }
    // Rain and snow washes the dust out, and brings specks of its own.
    if now.wet < 0.3 && fastrand::f32() < smoothstep(10.0, 55.0, speed) * 0.9 {
        let color = (cloud(now).mix(&now.sun, 0.35) * light).with_alpha(between(0.18, 0.42));
        near(bits, Look::Line(0.016), between(20.0, 44.0), between(2.6, 10.0), between(-0.2, 3.4), between(0.014, 0.030), color, 0.4);
    }
}

/// The springs are pushed in so far that the floor rubs on the road.
fn floor(seat: &Seat, seen: &Seen, now: &Now, bits: &mut Vec<Bit>) {
    let car = &seat.race.car;
    let fast = smoothstep(14.0, 45.0, seen.speed);
    // The magnets of a deck always pull the car down that far, and on ice there is nothing to strike a spark from.
    if fast <= 0.0 || car.soft() > 0.0 || car.on(Surface::Deck) + car.on(Surface::Ice) + car.on(Surface::Water) > 0.0 {
        return;
    }
    let dry = 1.0 - 0.7 * now.wet.min(1.0);
    for (pair, z) in [([0, 1], -1.55), ([2, 3], 1.5)] {
        let [left, right] = pair.map(|i: usize| car.wheels[i].squeeze as f32);
        let rubs = smoothstep(FLOOR, FLOOR + 0.08, left.max(right)) * fast * dry;
        if fastrand::f32() < rubs * 0.8 {
            // From the side that hangs lower.
            let x = if left > right { between(-0.75, 0.1) } else { between(-0.1, 0.75) };
            let high = left.max(right) - (RIDE + GRAVITY / (4.0 * 62.0)) as f32 + 0.03;
            sparks(1 + (rubs * 2.5) as usize, seen.pos + seen.rot * Vec3::new(x, high, z), seen.rot * Vec3::Y, seen, now, bits);
        }
    }
}

/// Dust that lies on the kerbs, where only the last wheel wipes it off.
fn stripes(seat: &Seat, seen: &Seen, now: &Now, kerb: [bool; 2], bits: &mut Vec<Bit>) {
    if now.wet > 0.3 || fastrand::f32() > smoothstep(12.0, 50.0, seen.speed) * 0.6 {
        return;
    }
    for i in (0..2).filter(|i| kerb[*i]) {
        let side = i as f32 * 2.0 - 1.0;
        let at = wheel_contact(seen, seat, i + 2) - seen.vel * fastrand::f32() / 60.0 + seen.rot * Vec3::X * side * 0.2;
        let vel = seen.vel * between(0.30, 0.60) + seen.rot * Vec3::new(side * between(0.5, 3.0), between(0.4, 2.0), 0.0) + scatter(1.2);
        bits.push(puff(at + seen.rot * Vec3::Y * 0.1, vel, (0.3, between(1.0, 2.2)), between(0.4, 0.9), cloud(now).with_alpha(between(0.10, 0.24))));
    }
}

/// Tyres that slid for long go on smoking, the rear ones smoke when the car leaves the line, and so do brakes that glow.
fn smoke(seat: &Seat, seen: &Seen, now: &Now, tyres: f32, brakes: f32, bits: &mut Vec<Bit>) {
    let car = &seat.race.car;
    if now.wet > 0.4 || car.on(Surface::Water) + car.on(Surface::Ice) > 0.0 {
        return;
    }
    let up = seen.rot * Vec3::Y;
    let white = |a: f32| LinearRgba::new(0.80, 0.80, 0.82, a);
    let spin = spinning(seat, seen);
    let after = smoothstep(0.25, 0.8, tyres) * smoothstep(5.0, 15.0, seen.speed) * 0.5;
    for i in [2, 3] {
        if car.wheels[i].touching && !car.wheels[i].soft && fastrand::f32() < spin.max(after) {
            let at = wheel_contact(seen, seat, i) - seen.vel * fastrand::f32() / 60.0 + up * 0.12 + scatter(0.2);
            let back = seen.rot * Vec3::Z * between(1.0, 5.0) * spin;
            let mut one = puff(at, seen.vel * between(0.45, 0.8) + back + up * between(0.3, 1.5) + scatter(1.8), (0.4, between(1.4, 2.8)), between(0.5, 1.3), white(0.12 + 0.24 * spin));
            one.fall = -0.5;
            bits.push(one);
        }
    }
    let glow = smoothstep(0.62, 0.95, brakes);
    for i in [0, 1] {
        if seen.speed > 2.0 && fastrand::f32() < glow * 0.35 {
            let at = wheel_contact(seen, seat, i) + up * 0.38;
            let mut one = puff(at, seen.vel * between(0.7, 0.92) + up * between(0.4, 1.2) + scatter(0.8), (0.16, between(0.6, 1.2)), between(0.3, 0.7), white(0.16 * glow));
            one.fall = -0.8;
            bits.push(one);
        }
    }
}
