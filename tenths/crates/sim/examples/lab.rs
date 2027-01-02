//! Prints how the car behaves: acceleration, corners by technique, and what the auto driver does on every track.

use tenths_sim::car::{DT, HZ};
use tenths_sim::ground::Land;
use tenths_sim::track::{Block, Plan, Surface, Track};
use tenths_sim::{Input, Race, bot, daily, tracks};

fn flat(blocks: &[Block]) -> Track {
    Track::build(Plan {
        id: "lab",
        name: "Lab",
        seed: 0,
        land: Land::Coast,
        rails: false,
        high: 12.0,
        blocks,
        laps: 0,
    })
}

fn shade(skin: Surface) -> &'static str {
    match skin {
        Surface::Road | Surface::Kerb => "#3d4350",
        Surface::Dirt => "#a8713c",
        Surface::Gravel => "#a09a8c",
        Surface::Ice => "#8fd0ee",
        Surface::Wet | Surface::Water => "#2f7fc4",
        Surface::Deck => "#8a4fc0",
        Surface::Grass => "#6aa84f",
    }
}

/// The track from above as <folder>/<id>.svg, with its true edges and a width in metres every hundred.
fn write_map(track: &Track, folder: &str) {
    let mut out = String::new();
    let (mut lo, mut hi) = (glam::DVec3::MAX, glam::DVec3::MIN);
    for n in &track.nodes {
        lo = lo.min(n.pos - n.half);
        hi = hi.max(n.pos + n.half);
    }
    for (i, pair) in track.nodes.windows(2).enumerate().filter(|(_, p)| p[1].road) {
        let (a, b) = (&pair[0], &pair[1]);
        let shade = shade(b.skin);
        let corners = [a.at(-a.half, 0.0), a.at(a.half, 0.0), b.at(b.half, 0.0), b.at(-b.half, 0.0)].map(|p| format!("{:.1},{:.1}", p.x, p.z));
        out += &format!("<polygon points='{}' fill='{shade}' stroke='{shade}' stroke-width='.6'/>", corners.join(" "));
        if i % 100 == 50 && b.up.y > 0.8 {
            let p = b.at(b.half + 13.0, 0.0);
            out += &format!("<text x='{:.0}' y='{:.0}' font-size='15' font-family='sans-serif' text-anchor='middle' fill='#c02020'>{:.0}</text>", p.x, p.z + 5.0, b.half * 2.0);
        }
    }
    for (from, to) in tenths_sim::yards::runs(&track.nodes) {
        for i in from + 1..=to {
            for s in tenths_sim::yards::strips(&track.nodes[i - 1], &track.nodes[i], 200.0).iter().filter(|s| s.skin != track.nodes[i].skin) {
                let (a, b) = (&track.nodes[i - 1], &track.nodes[i]);
                let corners = [a.at(s.a.0, 0.0), a.at(s.a.1, 0.0), b.at(s.b.1, 0.0), b.at(s.b.0, 0.0)].map(|p| format!("{:.1},{:.1}", p.x, p.z));
                let shade = shade(s.skin);
                out += &format!("<polygon points='{}' fill='{shade}' stroke='{shade}' stroke-width='.6'/>", corners.join(" "));
            }
        }
        let way: Vec<String> = track.nodes[from..=to].iter().map(|n| format!("{:.1},{:.1}", n.way().x, n.way().z)).collect();
        out += &format!("<polyline points='{}' fill='none' stroke='white' stroke-width='1.5' stroke-dasharray='6 5'/>", way.join(" "));
    }
    for (_, what, foot, turn) in tenths_sim::yards::standing(&track.nodes) {
        let (long, wide, _) = what.size();
        let d = glam::DVec3::new(turn.sin(), 0.0, turn.cos()) * long.max(0.01);
        out += &format!("<line x1='{:.1}' y1='{:.1}' x2='{:.1}' y2='{:.1}' stroke='#e04fa0' stroke-width='{:.1}' stroke-linecap='round'/>", foot.x - d.x, foot.z - d.z, foot.x + d.x, foot.z + d.z, wide * 2.0);
    }
    for g in &track.gates {
        let (a, b) = (g.pos - g.right() * g.half, g.pos + g.right() * g.half);
        out += &format!("<line x1='{:.1}' y1='{:.1}' x2='{:.1}' y2='{:.1}' stroke='#ffb000' stroke-width='5'/>", a.x, a.z, b.x, b.z);
    }
    let s = track.start.pos;
    out += &format!("<circle cx='{:.0}' cy='{:.0}' r='8' fill='#10a050'/>", s.x, s.z);
    let (lo, size) = (lo - 30.0, hi - lo + 60.0);
    let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='{:.0} {:.0} {:.0} {:.0}'><rect x='-9999' y='-9999' width='99999' height='99999' fill='#eef0ea'/>{out}</svg>", lo.x, lo.z, size.x, size.z);
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(format!("{folder}/{}.svg", track.id), svg).unwrap();
}

/// How wide a track is along its way: metres of road by width, and how often the width changes.
fn widths(track: &Track) {
    let wide: Vec<f64> = track.nodes.iter().filter(|n| n.road && n.up.y > 0.8).map(|n| n.half * 2.0).collect();
    let share = |lo: f64, hi: f64| wide.iter().filter(|w| (lo..hi).contains(*w)).count() * 100 / wide.len();
    println!("{:<13} {:>5} m  up to 15: {:>2}%  15-21: {:>2}%  21-26: {:>2}%  26-45: {:>2}%  over: {:>2}%", track.id, track.nodes.len(), share(0.0, 15.0), share(15.0, 21.0), share(21.0, 26.0), share(26.0, 45.0), share(45.0, 999.0));
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("maps") {
        let folder = std::env::args().nth(2).expect("a folder");
        for track in (0..tracks::COUNT).map(tracks::build) {
            write_map(&track, &folder);
            widths(&track);
            if let Some((a, b)) = track.clash() {
                println!("    RUNS INTO ITSELF at nodes {a} and {b}, blocks {} and {}", track.nodes[a].block, track.nodes[b].block);
            }
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("times") {
        // How long it is, how long three drivers need, and when a fast one crosses the open places.
        for track in (0..tracks::COUNT).map(tracks::build) {
            let long: f64 = track.nodes.windows(2).map(|n| n[0].pos.distance(n[1].pos)).sum::<f64>() * track.laps.max(1) as f64;
            let time = |nerve: f64| bot::attempt(&track, bot::Style { nerve, cut: 0.4, slide: 0.0 }).map_or(0.0, |(run, _)| run.time as f64 / 1000.0);
            let mut race = Race::new(&track);
            let mut driver = bot::Bot::new(&track, bot::Style { nerve: 47.0, cut: 0.6, slide: 1.3 });
            let runs = tenths_sim::yards::runs(&track.nodes);
            let mut when = Vec::new();
            while race.finished.is_none() && race.ticks < 400 * HZ {
                race.step(driver.drive(&race), &track);
                if let Some((from, to)) = runs.get(when.len() / 2) {
                    let node = if when.len() % 2 == 0 { *from } else { *to };
                    if race.car.pos.distance(track.nodes[node].way()) < 9.0 {
                        when.push(race.ticks as f64 / HZ as f64);
                    }
                }
            }
            println!("{} {long:.0} m, slow {:.1} normal {:.1} fast {:.1}, field {when:.1?}", track.id, time(24.0), time(36.0), time(47.0));
        }
        return;
    }
    if let Some(id) = std::env::args().nth(1).filter(|a| a.parse::<i64>().is_err()) {
        for i in (0..tracks::COUNT).filter(|&i| tracks::build(i).id == id) {
            report(i);
        }
        return;
    }
    if let Some(days) = std::env::args().nth(1) {
        let clock = std::time::Instant::now();
        for day in 0..days.parse().expect("number of days") {
            let date = daily::Date::from_days(20_809 + day);
            let (track, run) = daily::build(date);
            let mut kinds: Vec<_> = track.nodes.iter().map(|n| n.block).collect();
            kinds.dedup();
            println!(
                "{} {} m, {} blocks, {} ms, {:?}",
                date.id(),
                track.nodes.len(),
                kinds.len(),
                run.time,
                clock.elapsed()
            );
        }
        return;
    }
    let track = flat(&[Block::Straight(1500.0)]);
    let mut race = Race::new(&track);
    println!(
        "rest {:.3} squeeze {:.3}",
        race.car.pos.y - 12.0,
        race.car.wheels[0].squeeze
    );
    let gas = Input {
        gas: true,
        ..Input::default()
    };
    for i in 1..=10 * HZ {
        race.step(gas, &track);
        if i % HZ == 0 {
            println!(
                "{}s {:.1} m/s ({:.0} km/h)",
                i / HZ,
                race.car.vel.length(),
                race.car.vel.length() * 3.6
            );
        }
    }

    println!(
        "full lock circles on a wide plate: entry speed, way through 90 degrees, time, exit speed, radius"
    );
    for entry in [25.0, 35.0, 45.0, 60.0] {
        for (name, brake_ticks, gas) in [
            ("grip", 0, true),
            ("lift", 0, false),
            ("tap slide", 24, true),
            ("long slide", 80, true),
        ] {
            let mut car = Race::new(&track).car;
            car.pos.z = -300.0;
            car.vel = car.fwd() * entry;
            let start = car.pos;
            let mut ticks = 0;
            let mut worst: f64 = 0.0;
            // The plate is 16 m wide, so the lab lets the car drive on its own ground: it is moved back every step.
            let mut path = glam::DVec3::ZERO;
            while ticks < 5 * HZ {
                let input = Input {
                    steer: 127,
                    gas,
                    brake: (24..24 + brake_ticks).contains(&ticks),
                    respawn: false,
                };
                car.step(input, &track);
                path += car.vel * DT;
                car.pos.x = start.x;
                car.pos.z = start.z;
                worst = worst.max(car.slip());
                ticks += 1;
                if car.vel.x > 0.0 && car.vel.z >= 0.0 {
                    break;
                }
            }
            println!(
                "{entry:>4} {name:<10} {:.2} s, exit {:.1}, {:.0} m across, slip {:.0} deg, drift {:.2}",
                ticks as f64 * DT,
                car.vel.length(),
                path.x.max(-path.z),
                worst.to_degrees(),
                car.drift
            );
        }
    }

    println!("a slide from 40 m/s, every tenth: angle in degrees / share of slide / speed / metres of radius");
    for (name, brake, steer, until) in [
        ("tap", 0.1, 127, 1.5),
        ("short", 0.3, 127, 1.5),
        ("long", 0.7, 127, 1.5),
        ("half stick", 0.3, 64, 1.5),
        ("flick back", 0.3, 127, 0.8),
        ("grip", 0.0, 127, 1.5),
    ] {
        let mut car = Race::new(&track).car;
        car.pos.z = -300.0;
        car.vel = car.fwd() * 40.0;
        let start = car.pos;
        let mut row = Vec::new();
        for tick in 0..HZ * 5 / 2 {
            let at = tick as f64 * DT;
            let steer = if at < until {
                steer
            } else if name == "flick back" && at < 1.8 {
                -steer
            } else {
                0
            };
            let before = car.vel;
            let input = Input { steer, gas: true, brake: (0.15..0.15 + brake).contains(&at), respawn: false };
            car.step(input, &track);
            car.pos.x = start.x;
            car.pos.z = start.z;
            if tick % (HZ / 10) == 0 {
                let bend = (car.vel - before).cross(car.vel).length() / car.vel.length() / DT;
                let radius = car.vel.length_squared() / bend.max(1.0);
                row.push(format!("{:.0}/{:.1}/{:.0}/{:.0}", car.slip().to_degrees(), car.drift, car.vel.length(), radius.min(999.0)));
            }
        }
        println!("{name:<11}{}", row.join(" "));
    }

    println!("into the wall: angle, speed before and one second later, turned by");
    let walled = Track::build(Plan {
        id: "lab",
        name: "Lab",
        seed: 0,
        land: Land::Coast,
        rails: true,
        high: 12.0,
        blocks: &[Block::Straight(1500.0)],
        laps: 0,
    });
    for angle in [5.0f64, 15.0, 30.0, 60.0, 90.0] {
        let mut car = Race::new(&walled).car;
        car.rot = tenths_sim::math::turn(glam::DVec3::Y, -angle.to_radians());
        car.vel = car.fwd() * 45.0;
        for _ in 0..HZ + HZ / 4 {
            car.step(gas, &walled);
        }
        let turned = car.fwd().angle_between(glam::DVec3::NEG_Z).to_degrees();
        println!(
            "{angle:>4} deg: {:.1} m/s, nose {turned:.0} deg off the road, x {:.1}, up {:.2}",
            car.vel.length(),
            car.pos.x,
            car.up().y
        );
    }

    println!("only full keys, 12 taps a second: best time and share of the auto driver's best");
    for i in 0..tracks::COUNT {
        let track = tracks::build(i);
        let pilot = bot::best(&track).unwrap().time;
        let mut best = u32::MAX;
        for nerve in [50.0, 44.0, 40.0, 35.0] {
            for (cut, slide) in [(0.9, 0.0), (0.6, 0.0), (0.3, 0.0), (0.6, 1.2), (0.3, 1.2)] {
                let mut bot = bot::Bot::new(&track, bot::Style { nerve, cut, slide });
                let mut race = Race::new(&track);
                let mut steer = 0;
                while race.finished.is_none()
                    && race.ticks < 90 * HZ * track.laps.max(1) as u32
                    && !race.events.contains(&tenths_sim::Event::Respawn)
                {
                    let i = bot.drive(&race);
                    if race.ticks % 20 == 0 {
                        steer = (i.steer as i32 / 40).signum() as i8 * 127;
                    }
                    race.step(
                        Input {
                            steer,
                            gas: i.gas || !race.started,
                            ..i
                        },
                        &track,
                    );
                }
                best = best.min(race.finished.unwrap_or(u32::MAX));
            }
        }
        println!(
            "  {}: {best} against {pilot}, {:.3}",
            track.name,
            best as f64 / pilot as f64
        );
    }

    for i in 0..tracks::COUNT {
        report(i);
    }
}

fn report(i: usize) {
    {
        let clock = std::time::Instant::now();
        let track = tracks::build(i);
        let built = clock.elapsed();
        println!(
            "{}: {} m, clash {:?}",
            track.name,
            track.nodes.len(),
            track
                .clash()
                .map(|(a, b)| (a, track.nodes[a].block, b, track.nodes[b].block))
        );
        write_map(&track, "target/maps");
        for n in track.nodes.iter().filter(|n| n.fly.is_some()) {
            println!(
                "  jump in block {} wants {:.0} m/s",
                n.block,
                n.fly.unwrap()
            );
        }
        let mut failed = false;
        for nerve in [50.0, 42.0, 32.0] {
            for (cut, slide) in [(0.6, 0.0), (0.0, 0.0), (0.6, 1.3)] {
                let style = bot::Style { nerve, cut, slide };
                match bot::attempt(&track, style) {
                    Some((run, race)) => {
                        println!("  {style:?}: {} splits {:?}", run.time, race.splits)
                    }
                    None => {
                        // Where did it go wrong?
                        let mut driver = bot::Bot::new(&track, style);
                        let mut race = Race::new(&track);
                        let mut trace = Vec::new();
                        while race.ticks < 180 * HZ * track.laps.max(1) as u32 && (race.ticks < 300 || race.car.vel.length() > 2.0)
                            && !race.events.contains(&tenths_sim::Event::Respawn)
                        {
                            let input = driver.drive(&race);
                            race.step(
                                Input {
                                    gas: input.gas || !race.started,
                                    ..input
                                },
                                &track,
                            );
                            if race.ticks % 60 == 0 {
                                let near = (0..track.nodes.len())
                                    .min_by(|&a, &b| {
                                        let d =
                                            |i: usize| track.nodes[i].pos.distance(race.car.pos);
                                        d(a).total_cmp(&d(b))
                                    })
                                    .unwrap();
                                let n = &track.nodes[near];
                                let off = race.car.pos - n.pos;
                                trace.push(format!(
                                    "block {} node {near} side {:.1} high {:.1} speed {:.0} wheels {} slide {} hit {:.1}",
                                    n.block,
                                    off.dot(n.right()),
                                    off.dot(n.up),
                                    race.car.vel.length(),
                                    race.car.grounded(),
                                    race.car.drift,
                                    race.car.hit,
                                ));
                            }
                        }
                        println!("  {style:?}: FAILED");
                        for line in trace.iter().rev().take(if failed { 0 } else { 14 }).rev() {
                            println!("      {line}");
                        }
                        failed = true;
                    }
                }
            }
        }
        println!("  built in {built:?}, all in {:?}", clock.elapsed());
        for (nerve, cut) in [(28.0, 0.0), (28.0, 0.3), (35.0, 0.0), (35.0, 0.3)] {
            let mut bot = bot::Bot::new(&track, bot::Style { nerve, cut, slide: 0.0 });
            let mut race = Race::new(&track);
            let mut steer = 0;
            let mut trace = Vec::new();
            while race.finished.is_none() && race.ticks < 90 * HZ * track.laps.max(1) as u32 && !race.events.contains(&tenths_sim::Event::Respawn) {
                let i = bot.drive(&race);
                if race.ticks % 20 == 0 {
                    steer = (i.steer as i32 / 40).signum() as i8 * 127;
                }
                race.step(Input { steer, gas: i.gas || !race.started, ..i }, &track);
                if race.ticks % 40 == 0 {
                    let near = track.nodes.iter().min_by(|a, b| a.pos.distance(race.car.pos).total_cmp(&b.pos.distance(race.car.pos))).unwrap();
                    let off = race.car.pos - near.pos;
                    trace.push(format!("{}:{:.0}/{:.0}@{:.0}", near.block, off.dot(near.right()), off.dot(near.up), race.car.vel.length()));
                }
            }
            println!("  keys {nerve} {cut}: {:?} {}", race.finished, if race.finished.is_none() { { let stop = trace.iter().position(|t| t.ends_with("@0") || t.ends_with("@1")).unwrap_or(trace.len()); trace[stop.saturating_sub(18)..stop].join(" ") } } else { String::new() });
        }
        let clock = std::time::Instant::now();
        println!("  best {:?} in {:?}", bot::best(&track).map(|r| r.time), clock.elapsed());
    }
}
