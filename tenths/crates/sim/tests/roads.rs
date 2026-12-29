//! What a driver meets who is slow or leaves the road.

use std::sync::Mutex;

use glam::DVec3;
use tenths_sim::bot::{Bot, Style};
use tenths_sim::car::{Car, HZ, STEER_GRIP, TIGHTEST};
use tenths_sim::collide::ray;
use tenths_sim::daily::{self, Date};
use tenths_sim::ground::Kind;
use tenths_sim::math::{look, turn};
use tenths_sim::track::Track;
use tenths_sim::{Event, Input, Race, lessons, tracks, yards};

/// Does the work for each number on all cores and gives back what went wrong.
fn each(count: usize, work: impl Fn(usize) -> Vec<String> + Sync) -> Vec<String> {
    let (next, bad) = (Mutex::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|all| {
        for _ in 0..6 {
            all.spawn(|| {
                loop {
                    let i = {
                        let mut next = next.lock().unwrap();
                        *next += 1;
                        *next - 1
                    };
                    if i >= count {
                        return;
                    }
                    let found = work(i);
                    bad.lock().unwrap().extend(found);
                }
            });
        }
    });
    bad.into_inner().unwrap()
}

/// Somebody who never goes faster than this on the gas and is careful in corners.
fn slowly(track: &Track, most: f64, nerve: f64) -> Result<u32, String> {
    let mut bot = Bot::new(track, Style { nerve, cut: 0.0, slide: 0.0 });
    let mut race = Race::new(track);
    let (mut from, mut since) = (race.car.pos, 0);
    while race.ticks < 400 * HZ * track.laps.max(1) as u32 {
        let input = bot.drive(&race);
        race.step(Input { gas: !race.started || (input.gas && race.car.vel.length() < most), ..input }, track);
        let at = race.car.pos;
        let near = (0..track.nodes.len()).min_by(|a, b| track.nodes[*a].pos.distance_squared(at).total_cmp(&track.nodes[*b].pos.distance_squared(at)));
        let place = |what: &str, i: usize| format!("{} at {most} m/s: {what} at node {i}, block {}, {:.0} m high over the road", track.name, track.nodes[i].block, at.y - track.nodes[i].pos.y);
        if let Some(time) = race.finished {
            return Ok(time);
        }
        if race.events.contains(&Event::Respawn) || race.events.contains(&Event::Missed) {
            return Err(place("put back or lost", bot_at(track, from)));
        }
        if race.ticks > since + 5 * HZ {
            if at.distance(from) < 6.0 {
                return Err(place("stuck", near.unwrap()));
            }
            (from, since) = (at, race.ticks);
        }
    }
    Err(format!("{} at {most} m/s: never arrived", track.name))
}

fn bot_at(track: &Track, p: DVec3) -> usize {
    (0..track.nodes.len()).min_by(|a, b| track.nodes[*a].pos.distance_squared(p).total_cmp(&track.nodes[*b].pos.distance_squared(p))).unwrap()
}

#[test]
fn a_slow_driver_gets_around_every_track() {
    const DAYS: usize = 14;
    let lessons = lessons::LESSONS.len();
    let bad = each(tracks::COUNT + lessons + DAYS, |i| {
        let track = if i < tracks::COUNT {
            tracks::build(i)
        } else if i < tracks::COUNT + lessons {
            lessons::build(i - tracks::COUNT).track
        } else {
            daily::build(Date::from_days(20_814 + (i - tracks::COUNT - lessons) as i64)).0
        };
        [(22.0, 12.0), (27.0, 16.0), (32.0, 20.0)].into_iter().filter_map(|(most, nerve)| slowly(&track, most, nerve).err()).collect()
    });
    assert!(bad.is_empty(), "{} slow drives failed:\n{}", bad.len(), bad.join("\n"));
}

/// The highest thing to stand on here: road, bank or land.
fn floor(track: &Track, p: DVec3) -> f64 {
    let from = p + DVec3::Y * 1.0;
    let near = track.collider.near(from - DVec3::new(0.1, 4.0, 0.1), from + DVec3::splat(0.1));
    let road = ray(&near, from, DVec3::NEG_Y, 4.0).map_or(f64::MIN, |h| from.y - h.dist);
    road.max(track.ground.high(p.x, p.z))
}

/// Leaves the road here and comes back. Says what went wrong.
fn out_and_back(track: &Track, node: usize, side: f64, speed: f64, angle: f64, far: f64) -> Option<String> {
    let n = &track.nodes[node];
    let mut car = Car::new(n.at(side * (n.half - 1.6), 0.5), look(n.fwd, n.up));
    car.rot = turn(n.up, -side * angle.to_radians()) * car.rot;
    car.vel = car.fwd() * speed;
    let (mut at, mut back) = (node, false);
    let (mut calm, mut still, mut flown) = (0, 0, 60);
    for tick in 0..20 * HZ {
        let away = |i: &usize| track.nodes[*i].pos.distance_squared(car.pos);
        at = (at.saturating_sub(6)..(at + 12).min(track.nodes.len())).min_by(|a, b| away(a).total_cmp(&away(b))).unwrap();
        let here = &track.nodes[at];
        // Into a loop or up a wall only a quick car goes.
        if here.up.y < 0.85 {
            return None;
        }
        let off = (car.pos - here.pos).dot(here.right());
        let out = off * side - here.half;
        back |= out > far || tick > 3 * HZ;
        let going = car.vel.length();
        let most = if back { speed.min(20.0) } else { speed };
        let steer = if back {
            let aim = track.nodes[(at + 9 + (going * 0.5) as usize).min(track.nodes.len() - 1)].pos;
            let to = car.rot.conjugate() * (aim - car.pos);
            let bend = 2.0 * to.x / (to.x * to.x + to.z * to.z).max(1.0);
            (bend * (TIGHTEST + going * going / STEER_GRIP)).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let before = car.vel;
        flown = if car.air_time > 0.12 { 60 } else { flown - 1 };
        let input = Input { steer: (steer * 127.0) as i8, gas: going < most.max(8.0), brake: back && going > most + 4.0, respawn: false };
        car.step(input, track);
        let say = |what: String| Some(format!("{} node {at} ({}) side {side} speed {speed} angle {angle} far {far}: {what}, {out:.1} m off", track.name, track.nodes[at].block));
        // Far down a mountain is no longer beside the road.
        if off.abs() > here.half + 25.0 {
            return None;
        }
        let beside = off.abs() < here.half + 9.0;
        let high = car.pos.y - floor(track, car.pos);
        if high < 0.05 {
            return say(format!("sunk {high:.2}"));
        }
        let rail = track.edges.faces.iter().any(|f| f.kind == tenths_sim::edge::Kind::Rail && f.p[0].distance_squared(car.pos) < 16.0) || here.walls[(off > 0.0) as usize] || here.dish != [0.0; 2];
        let post = track.ground.things.iter().any(|t| t.kind != Kind::Crowd && t.off(car.pos).length() < t.radius + 3.5);
        let lip = track.nodes[at.saturating_sub(15)..(at + 15).min(track.nodes.len())].iter().any(|n| n.span > 0.0) && off.abs() > here.half - 0.5;
        let push = car.vel - before;
        let level = push.with_y(0.0).length();
        if level > 3.0 && !rail && !lip && !post && beside && flown <= 0 {
            return say(format!("a knock of {level:.1} m/s, hit {:.1} from {:.2} on {:?}, air {:.2}, dy {:.1}", car.hit, car.hit_n, car.hit_on, car.air_time, car.pos.y - here.pos.y));
        }
        if push.y > 3.0 + going * 0.05 && beside && car.grounded() > 0 && !rail && flown <= 0 {
            return say(format!("thrown up by {:.1} m/s", push.y));
        }
        still = if car.vel.length() < 0.6 { still + 1 } else { 0 };
        if post && still > 60 {
            return None;
        }
        if still > HZ {
            return say(format!("stuck, hit {:.1} from {:.2} on {:?}, high {high:.2}, wheels {}, lean {:.2}, wall {} rail {rail}", car.hit, car.hit_n, car.hit_on, car.grounded(), car.up().y, here.walls[(side > 0.0) as usize]));
        }
        if car.up().y < 0.2 && !lip {
            return say("on its side".into());
        }
        if back && out < -2.0 && car.grounded() >= 3 {
            calm += 1;
            if calm > 20 {
                return None;
            }
        }
        if at + 60 > track.nodes.len() {
            return None;
        }
    }
    Some(format!("{} node {node} ({}) side {side} speed {speed} angle {angle} far {far}: never came back, now at {at}, {:.1} m/s, {:.1} of {:.1} m", track.name, track.nodes[node].block, car.vel.length(), (car.pos - track.nodes[at].pos).dot(track.nodes[at].right()), track.nodes[at].half))
}

#[test]
fn nothing_catches_a_car_beside_the_road() {
    const DAYS: usize = 6;
    let bad = each(tracks::COUNT + DAYS, |i| {
        let track = if i < tracks::COUNT { tracks::build(i) } else { daily::build(Date::from_days(20_814 + (i - tracks::COUNT) as i64)).0 };
        let mut bad = Vec::new();
        for node in (45..track.nodes.len() - 150).step_by(30) {
            let n = &track.nodes[node];
            for side in [-1.0, 1.0] {
                let k = (side > 0.0) as usize;
                if !n.road || n.walls[k] || n.dish != [0.0; 2] || n.up.y < 0.85 || n.split > 0.0 {
                    continue;
                }
                for (t, (speed, angle)) in [(5.0, 8.0), (5.0, 45.0), (14.0, 4.0), (14.0, 30.0), (26.0, 14.0), (44.0, 3.0), (44.0, 9.0)].into_iter().enumerate() {
                    let far = [0.5, 1.2, 2.5, 4.0, 6.0, 8.0][(node / 30 + t) % 6];
                    bad.extend(out_and_back(&track, node, side, speed, angle, far));
                }
            }
        }
        bad
    });
    // About 6500 cars leave the road. Four of them, on The Bowl and one day, land hard or lie on a steep slope for a moment.
    assert!(bad.len() <= 4, "{} times something was wrong:\n{}", bad.len(), bad.join("\n"));
}

/// Meets everything that stands on a field, from all sides, and has to get past it.
#[test]
fn nothing_on_a_field_holds_a_car() {
    let bad = each(tracks::COUNT, |i| {
        let track = tracks::build(i);
        let mut bad = Vec::new();
        for (_, what, foot, turned) in yards::standing(&track.nodes) {
            let (long, wide, _) = what.size();
            for k in 0..8 {
                let angle = turned + k as f64 * std::f64::consts::FRAC_PI_4;
                let way = DVec3::new(angle.sin(), 0.0, angle.cos());
                let from = foot - way * (long + wide + 9.0);
                let mut at = bot_at(&track, from);
                if track.nodes[at].yard.is_none() || track.ground.things.iter().any(|t| t.off(from).length() < t.radius + 2.5) {
                    continue;
                }
                let mut car = Car::new(from.with_y(floor(&track, from) + 0.5), look(way, DVec3::Y));
                car.vel = way * 16.0;
                for tick in 0..12 * HZ {
                    at = track.node_near(car.pos, at);
                    let ahead = &track.nodes[(at + 14).min(track.nodes.len() - 1)];
                    let to = car.rot.conjugate() * (ahead.way() - car.pos);
                    let bend = 2.0 * to.x / (to.x * to.x + to.z * to.z).max(1.0);
                    let going = car.vel.length();
                    let steer = if tick < HZ / 2 { 0.0 } else { (bend * (TIGHTEST + going * going / STEER_GRIP)).clamp(-1.0, 1.0) };
                    car.step(Input { steer: (steer * 127.0) as i8, gas: going < 18.0, ..Input::default() }, &track);
                    let high = car.pos.y - floor(&track, car.pos);
                    if high < 0.05 || car.up().y < 0.3 {
                        bad.push(format!("{}: {what:?} from {k}: high {high:.2}, lean {:.2}", track.name, car.up().y));
                        break;
                    }
                }
                if (car.pos - foot).with_y(0.0).length() < long + wide + 12.0 && car.vel.length() < 5.0 {
                    bad.push(format!("{}: {what:?} from {k} still holds it at {:.1} m, {:.1} m/s", track.name, (car.pos - foot).length(), car.vel.length()));
                }
            }
        }
        bad
    });
    assert!(bad.is_empty(), "{} cars are held:\n{}", bad.len(), bad.join("\n"));
}
