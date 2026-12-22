//! Prints how the car behaves: acceleration, corners by technique, and what the auto driver does on every track.

use tenths_sim::car::{DT, HZ};
use tenths_sim::track::{Block, Plan, Track};
use tenths_sim::{Input, Race, bot, daily, tracks};

fn flat(blocks: &[Block]) -> Track {
    Track::build(Plan { id: "lab", name: "Lab", seed: 0, rails: false, blocks })
}

/// The track from above as target/maps/<id>.svg, with block numbers.
fn write_map(track: &Track) {
    let mut out = String::new();
    let (mut lo, mut hi) = (glam::DVec3::MAX, glam::DVec3::MIN);
    for n in &track.nodes {
        lo = lo.min(n.pos);
        hi = hi.max(n.pos);
    }
    for pair in track.nodes.windows(2).filter(|p| p[1].road) {
        let ([a, b], shade) = ([pair[0].pos, pair[1].pos], 200.0 - (pair[1].pos.y - 6.0) * 5.0);
        out += &format!(
            "<line x1='{:.0}' y1='{:.0}' x2='{:.1}' y2='{:.1}' stroke='rgb({shade:.0},{shade:.0},255)' stroke-width='16'/>",
            a.x, a.z, b.x, b.z
        );
        if pair[0].block != pair[1].block {
            out += &format!("<text x='{:.0}' y='{:.0}' font-size='14'>{}</text>", b.x + 9.0, b.z, pair[1].block);
        }
    }
    for g in &track.gates {
        out += &format!("<circle cx='{:.0}' cy='{:.0}' r='5' fill='red'/>", g.pos.x, g.pos.z);
    }
    let (lo, size) = (lo - 20.0, hi - lo + 40.0);
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='{:.0} {:.0} {:.0} {:.0}' width='800'><rect x='-9999' y='-9999' width='99999' height='99999' fill='white'/>{out}</svg>",
        lo.x, lo.z, size.x, size.z
    );
    std::fs::create_dir_all("target/maps").unwrap();
    std::fs::write(format!("target/maps/{}.svg", track.id), svg).unwrap();
}

fn main() {
    if let Some(days) = std::env::args().nth(1) {
        let clock = std::time::Instant::now();
        for day in 0..days.parse().expect("number of days") {
            let date = daily::Date::from_days(20_809 + day);
            let (track, run) = daily::build(date);
            let mut kinds: Vec<_> = track.nodes.iter().map(|n| n.block).collect();
            kinds.dedup();
            println!("{} {} m, {} blocks, {} ms, {:?}", date.id(), track.nodes.len(), kinds.len(), run.time, clock.elapsed());
        }
        return;
    }
    let track = flat(&[Block::Straight(1500.0)]);
    let mut race = Race::new(&track);
    println!("rest {:.3} squeeze {:.3}", race.car.pos.y - 12.0, race.car.wheels[0].squeeze);
    let gas = Input { gas: true, ..Input::default() };
    for i in 1..=10 * HZ {
        race.step(gas, &track);
        if i % HZ == 0 {
            println!("{}s {:.1} m/s ({:.0} km/h)", i / HZ, race.car.vel.length(), race.car.vel.length() * 3.6);
        }
    }

    println!("full lock circles on a wide plate: entry speed, way through 90 degrees, time, exit speed, radius");
    for entry in [25.0, 35.0, 45.0, 60.0] {
        for (name, brake_ticks, gas) in [("grip", 0, true), ("lift", 0, false), ("tap slide", 24, true), ("long slide", 80, true)] {
            let mut car = Race::new(&track).car;
            car.pos.z = -300.0;
            car.vel = car.fwd() * entry;
            let start = car.pos;
            let mut ticks = 0;
            let mut worst: f64 = 0.0;
            // The plate is 16 m wide, so the lab lets the car drive on its own ground: it is moved back every step.
            let mut path = glam::DVec3::ZERO;
            while ticks < 5 * HZ {
                let input = Input { steer: 127, gas, brake: (24..24 + brake_ticks).contains(&ticks), respawn: false };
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
                "{entry:>4} {name:<10} {:.2} s, exit {:.1}, {:.0} m across, slip {:.0} deg, sliding {}",
                ticks as f64 * DT,
                car.vel.length(),
                path.x.max(-path.z),
                worst.to_degrees(),
                car.sliding
            );
        }
    }

    for i in 0..tracks::COUNT {
        let clock = std::time::Instant::now();
        let track = tracks::build(i);
        let built = clock.elapsed();
        println!("{}: {} m, clash {:?}", track.name, track.nodes.len(), track.clash().map(|(a, b)| (a, track.nodes[a].block, b, track.nodes[b].block)));
        write_map(&track);
        for n in track.nodes.iter().filter(|n| n.fly.is_some()) {
            println!("  jump in block {} wants {:.0} m/s", n.block, n.fly.unwrap());
        }
        for nerve in [44.0, 40.0, 35.0, 28.0] {
            for cut in [0.9, 0.0] {
                let style = bot::Style { nerve, cut };
                match bot::attempt(&track, style) {
                    Some((run, race)) => println!("  {style:?}: {} splits {:?}", run.time, race.splits),
                    None => {
                        // Where did it go wrong?
                        let mut driver = bot::Bot::new(&track, style);
                        let mut race = Race::new(&track);
                        let mut trace = Vec::new();
                        while race.ticks < 180 * HZ && !race.events.contains(&tenths_sim::Event::Respawn) {
                            let input = driver.drive(&race);
                            race.step(Input { gas: input.gas || !race.started, ..input }, &track);
                            if race.ticks % 60 == 0 {
                                let near = (0..track.nodes.len())
                                    .min_by(|&a, &b| {
                                        let d = |i: usize| track.nodes[i].pos.distance(race.car.pos);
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
                                    race.car.sliding,
                                    race.car.hit,
                                ));
                            }
                        }
                        println!("  {style:?}: FAILED");
                        for line in trace.iter().rev().take(9).rev() {
                            println!("      {line}");
                        }
                    }
                }
            }
        }
        println!("  built in {built:?}, all in {:?}", clock.elapsed());
    }
}
