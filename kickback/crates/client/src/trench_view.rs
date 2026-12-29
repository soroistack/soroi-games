//! The trenches, ditches and dugouts that a map starts with, seen from inside: the far wall with its boards and roots,
//! duckboards, the firing step, sandbags on the far rim, lamps, and what men leave behind. Engineers' cuts are drawn by
//! `engineer_view`. One mesh for each trench, built again only when its own ground changes.

use bevy::{prelude::*, sprite_render::AlphaMode2d};
use kickback_sim::{
    Event,
    biome::{self, Biome},
    map::Map,
};

use crate::{
    Sim, SimEvent,
    camera::MainCamera,
    fx::{Additive, Batch, Bit, Fx, GlowMaterial, MAX_CHIPS, Puff, empty_mesh, push, rand, sandbag, soft_dot, soil, srgb, tone},
    lighting::{LightFlash, PropMaterial, WritesDepth},
    weather::Daylight,
    z,
};

/// Behind the ground, which cuts its edges, and just behind the cuts of the engineers.
const BACK: f32 = z::BACKDROPS + 2.3;
/// Behind the soldiers, but drawn after the light pass.
const GLOW: f32 = z::SOLDIERS - 5.3;
/// Widest dip in ground columns that still counts as a trench.
const WIDEST: usize = 26;
/// Lamps that light men and walls at once. The nearest ones win.
const LIT: usize = 3;
/// Under 180 a light throws no shadows, so it is cheap.
const LAMP_REACH: f32 = 170.0;
const PLAIN: [[f32; 2]; 4] = [[0.5, 0.5]; 4];

#[derive(Resource)]
struct Looks {
    prop: Handle<PropMaterial>,
    glow: Handle<GlowMaterial>,
}

#[derive(Component)]
struct LampGlow;

/// One dip in the first ground of the map, from rim to rim in ground columns.
struct Trench {
    from: usize,
    to: usize,
    bottom: f32,
    depth: f32,
    rims: [f32; 2],
    ground: Vec<f32>,
    lamp: Option<Vec2>,
    drawn: [Option<Entity>; 2],
}

#[derive(Resource, Default)]
struct Trenches {
    map: Option<(u64, usize)>,
    hits: usize,
    revision: u32,
    all: Vec<Trench>,
}

pub struct TrenchViewPlugin;

impl Plugin for TrenchViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Trenches>().add_systems(Startup, setup).add_systems(Update, (dress, shine, crumbs).chain());
    }
}

fn setup(mut commands: Commands, mut props: ResMut<Assets<PropMaterial>>, mut glows: ResMut<Assets<GlowMaterial>>, mut images: ResMut<Assets<Image>>) {
    let base = ColorMaterial { texture: Some(images.add(soft_dot())), alpha_mode: AlphaMode2d::Blend, ..default() };
    commands.insert_resource(Looks {
        prop: props.add(PropMaterial { base: ColorMaterial::default(), extension: WritesDepth {} }),
        glow: glows.add(GlowMaterial { base, extension: Additive { after: z::LIGHTS + 0.2 - GLOW } }),
    });
}

fn dress(mut commands: Commands, sim: Res<Sim>, looks: Res<Looks>, mut meshes: ResMut<Assets<Mesh>>, mut trenches: ResMut<Trenches>) {
    let map = &sim.0.map;
    let of = (map.seed, map.ground.len());
    if trenches.map == Some(of) && trenches.hits == map.hits.len() && trenches.revision == map.revision {
        return;
    }
    // Fewer hits than before: the round began again on the same map.
    if trenches.map != Some(of) || map.hits.len() < trenches.hits {
        for e in trenches.all.drain(..).flat_map(|t| t.drawn).flatten() {
            commands.entity(e).despawn();
        }
        trenches.all = find(map);
        trenches.map = Some(of);
    }
    (trenches.hits, trenches.revision) = (map.hits.len(), map.revision);
    for t in &mut trenches.all {
        let ground = &map.ground[t.from..=t.to];
        if t.ground == ground {
            continue;
        }
        t.ground = ground.to_vec();
        for e in t.drawn.iter_mut().filter_map(Option::take) {
            commands.entity(e).despawn();
        }
        let mut b = Batch::default();
        t.lamp = Cut::new(map, t).draw(&mut b);
        let mut mesh = empty_mesh();
        b.write(&mut mesh);
        t.drawn[0] = Some(commands.spawn((Mesh2d(meshes.add(mesh)), MeshMaterial2d(looks.prop.clone()), Transform::from_xyz(0.0, 0.0, BACK))).id());
        if let Some(lamp) = t.lamp {
            let mut b = Batch::default();
            b.sprite(lamp, 130.0, Vec4::new(0.5, 0.29, 0.11, 0.3));
            b.sprite(lamp, 24.0, Vec4::new(1.0, 0.7, 0.35, 0.6));
            let mut mesh = empty_mesh();
            b.write(&mut mesh);
            let look = (Mesh2d(meshes.add(mesh)), MeshMaterial2d(looks.glow.clone()), Transform::from_xyz(0.0, 0.0, GLOW));
            t.drawn[1] = Some(commands.spawn((LampGlow, look, Visibility::Hidden)).id());
        }
    }
}

/// Lamps burn from dusk to dawn.
fn shine(
    trenches: Res<Trenches>,
    daylight: Res<Daylight>,
    time: Res<Time>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    mut glows: Query<&mut Visibility, With<LampGlow>>,
    mut lights: MessageWriter<LightFlash>,
) {
    let dark = 1.0 - daylight.day;
    let wanted = if dark > 0.35 { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut glows {
        v.set_if_neq(wanted);
    }
    let Projection::Orthographic(lens) = camera.1 else { return };
    if dark <= 0.35 {
        return;
    }
    let (middle, half) = (camera.0.translation.x, lens.area.width() * 0.5 + LAMP_REACH);
    let mut lamps: Vec<Vec2> = trenches.all.iter().filter_map(|t| t.lamp).filter(|p| (p.x - middle).abs() < half).collect();
    lamps.sort_by(|a, b| (a.x - middle).abs().total_cmp(&(b.x - middle).abs()));
    for pos in lamps.into_iter().take(LIT) {
        let t = time.elapsed_secs() + pos.x;
        let flicker = 0.9 + 0.06 * (t * 9.0).sin() + 0.04 * (t * 23.0).sin();
        lights.write(LightFlash { pos, color: LinearRgba::rgb(1.0, 0.55, 0.22) * (1.5 * dark * flicker), radius: LAMP_REACH, life: 0.0, cone: Vec2::ZERO });
    }
}

/// Loose earth runs down steep ground after a blast near it, and under the boots of who runs there.
fn crumbs(sim: Res<Sim>, time: Res<Time>, mut events: MessageReader<SimEvent>, mut fx: ResMut<Fx>) {
    let map = &sim.0.map;
    let fx = &mut *fx;
    let fall = |x: f32| map.ground_height(x + 10.0) - map.ground_height(x - 10.0);
    let mut drop = |x: f32, speed: f32| {
        let slope = fall(x);
        let s = rand(1.4, 3.6);
        let bit = Bit {
            pos: Vec2::new(x, map.ground_height(x) + 3.0),
            vel: Vec2::new(-slope.signum() * rand(0.3, 1.0) * speed, rand(5.0, 40.0)),
            angle: rand(0.0, 6.0),
            spin: rand(-14.0, 14.0),
            size: Vec2::new(s, s * rand(0.6, 0.95)),
            color: tone(earth(map, x), rand(0.3, 0.75)),
            bounces: 2,
            resting: false,
            life: rand(1.4, 3.2),
            fade: 1.0,
        };
        push(&mut fx.chips, MAX_CHIPS, bit);
    };
    let mut dusty = Vec::new();
    for SimEvent(event) in events.read() {
        let Event::Explosion { pos, .. } = *event else { continue };
        for _ in 0..14 {
            let x = (pos.x + rand(-300.0, 300.0)).clamp(20.0, map.width - 20.0);
            if fall(x).abs() > 11.0 && (map.ground_height(x) - pos.y).abs() < 220.0 {
                drop(x, 70.0);
                if dusty.len() < 3 {
                    dusty.push(x);
                }
            }
        }
    }
    let chance = time.delta_secs() * 5.0;
    for s in sim.0.soldiers.iter().filter(|s| s.alive && s.grounded && s.vel.x.abs() > 130.0) {
        if fastrand::f32() < chance && fall(s.pos.x).abs() > 11.0 && (s.pos.y - map.ground_height(s.pos.x)).abs() < 8.0 {
            drop(s.pos.x + rand(-9.0, 9.0), 60.0);
        }
    }
    for x in dusty {
        let life = rand(0.8, 1.5);
        let color = (soil(map, x) * rand(0.6, 0.9)).with_w(0.16);
        let pos = Vec2::new(x, map.ground_height(x) + 3.0);
        push(&mut fx.puffs, fx.max_puffs, Puff { pos, vel: Vec2::new(-fall(x) * 1.4, 4.0), size: 9.0, grow: 20.0, color, life, max_life: life, low: true, ..default() });
    }
}

/// Finds each trench by its shape: a steep side down, a flat floor, a steep side up.
fn find(map: &Map) -> Vec<Trench> {
    let step = map.ground_step;
    let first: Vec<f32> = map.ground.iter().enumerate().map(|(k, y)| y + map.cut_depth(k as f32 * step)).collect();
    let mut all = Vec::new();
    let mut i = 1;
    while i + 2 < first.len() {
        if first[i] - first[i + 1] < 10.0 {
            i += 1;
            continue;
        }
        let mut from = i;
        while from > 0 && first[from - 1] > first[from] + 2.0 {
            from -= 1;
        }
        let mut k = i + 1;
        while k + 1 < first.len() && first[k] - first[k + 1] > 2.0 {
            k += 1;
        }
        let bottom = first[k];
        let mut to = k;
        while to + 1 < first.len() && to - from < WIDEST && first[to + 1] - first[to] < 10.0 && (first[to + 1] - bottom).abs() < 12.0 {
            to += 1;
        }
        while to + 1 < first.len() && first[to + 1] - first[to] > 2.0 {
            to += 1;
        }
        i = to.max(i + 1);
        let depth = first[from].min(first[to]) - bottom;
        let (x0, x1) = (from as f32 * step, to as f32 * step);
        let under = map.backdrops.iter().chain(&map.bases).any(|(lo, hi)| lo.x < x1 && hi.x > x0);
        if depth < 22.0 || to - from < 3 || to - from > WIDEST + 4 || under {
            continue;
        }
        all.push(Trench {
            from,
            to,
            bottom,
            depth,
            rims: [first[from], first[to]],
            ground: Vec::new(),
            lamp: None,
            drawn: [None; 2],
        });
    }
    all
}

/// What keeps the earth of the far wall back.
#[derive(Clone, Copy, PartialEq)]
enum Lining {
    Boards,
    Wattle,
    Iron,
}

/// One trench while it is drawn.
struct Cut<'a> {
    map: &'a Map,
    t: &'a Trench,
    x0: f32,
    x1: f32,
    winter: f32,
    earth: Vec4,
    turf: Vec4,
    rng: fastrand::Rng,
}

/// Bare earth at `x`. In winter it is dark under the snow.
pub(crate) fn earth(map: &Map, x: f32) -> Vec4 {
    let winter = biome::weights(map, x)[Biome::Winter as usize];
    soil(map, x).lerp(Vec4::new(0.16, 0.135, 0.115, 1.0), winter * 0.9).with_w(1.0)
}

fn wood() -> Vec4 {
    srgb(0.38, 0.29, 0.19)
}

impl<'a> Cut<'a> {
    fn new(map: &'a Map, t: &'a Trench) -> Cut<'a> {
        let (x0, x1) = (t.from as f32 * map.ground_step, t.to as f32 * map.ground_step);
        let middle = (x0 + x1) * 0.5;
        let share = biome::weights(map, middle);
        const TURF: [Vec4; 4] = [Vec4::new(0.07, 0.075, 0.03, 1.0), Vec4::new(0.36, 0.4, 0.47, 1.0), Vec4::new(0.19, 0.15, 0.07, 1.0), Vec4::new(0.045, 0.06, 0.03, 1.0)];
        Cut {
            map,
            t,
            x0,
            x1,
            winter: share[Biome::Winter as usize],
            earth: earth(map, middle),
            turf: share.into_iter().zip(TURF).map(|(w, c)| c * w).sum::<Vec4>().with_w(1.0),
            rng: fastrand::Rng::with_seed(map.seed ^ (t.from as u64).wrapping_mul(0x9E37_79B9)),
        }
    }

    fn roll(&mut self, lo: f32, hi: f32) -> f32 {
        lo + self.rng.f32() * (hi - lo)
    }

    fn floor(&self, x: f32) -> f32 {
        self.map.ground_height(x)
    }

    /// How much of the ground at `x` is gone.
    fn dent(&self, x: f32) -> f32 {
        self.map.cut_depth(x).max(0.0)
    }

    /// The top of the far wall. It sags where a blast took the ground in front of it away.
    fn rim(&self, x: f32) -> f32 {
        let k = (x - self.x0) / (self.x1 - self.x0);
        let line = self.t.rims[0] + (self.t.rims[1] - self.t.rims[0]) * k;
        line - 2.0 - 0.8 * self.dent(x) + 1.6 * (x * 0.083).sin() + 0.9 * (x * 0.31).sin()
    }

    /// Draws all of it and tells where its lamp hangs.
    fn draw(mut self, b: &mut Batch) -> Option<Vec2> {
        self.wall(b);
        let deep = self.t.depth > 42.0;
        // The flat part of the floor.
        let step = self.map.ground_step;
        let flat = |k: &usize| (self.map.ground[*k] + self.map.cut_depth(*k as f32 * step) - self.t.bottom).abs() < 4.0;
        let a = (self.t.from..=self.t.to).find(flat)? as f32 * step - 6.0;
        let z = (self.t.from..=self.t.to).rev().find(flat)? as f32 * step + 6.0;
        if !deep || z - a < 50.0 {
            self.rubble(b, a, z);
            return None;
        }
        let lining = match self.rng.u8(..5) {
            0 | 1 => Lining::Boards,
            2 | 3 => Lining::Wattle,
            _ => Lining::Iron,
        };
        self.line(b, a, z, lining);
        self.duckboards(b, a, z);
        self.steps(b);
        self.parapet(b);
        self.things(b, a, z)
    }

    /// Bare earth in three layers: wet at the foot, dry in the middle, dark soil with roots under the turf.
    fn wall(&mut self, b: &mut Batch) {
        const CELL: f32 = 10.0;
        let (wet, low, high, dark) = (tone(self.earth, 0.14), tone(self.earth, 0.27), tone(self.earth, 0.42), tone(self.earth, 0.22));
        for k in 0..((self.x1 - self.x0) / CELL) as i32 {
            let (x, next) = (self.x0 + k as f32 * CELL, self.x0 + (k + 1) as f32 * CELL);
            let mid = x + CELL * 0.5;
            let foot = [self.floor(x) - 3.0, self.floor(next) - 3.0];
            let head = [self.rim(x), self.rim(next)];
            let tall = head[0].min(head[1]) - foot[0].max(foot[1]);
            if tall < 4.0 {
                continue;
            }
            let base = self.t.bottom - 3.0;
            let seam = [x, next].map(|x| base + self.t.depth * 0.42 + 2.5 * (x * 0.11).sin());
            let turf = [x, next].map(|x| 7.0 + 2.0 * (x * 0.17).sin());
            let under = [head[0] - turf[0], head[1] - turf[1]];
            let mut strip = |y0: [f32; 2], y1: [f32; 2], c0: Vec4, c1: Vec4| {
                let (y0, y1) = ([y0[0].max(foot[0]), y0[1].max(foot[1])], [y1[0].max(foot[0]), y1[1].max(foot[1])]);
                b.quad([Vec2::new(x, y0[0]), Vec2::new(next, y0[1]), Vec2::new(next, y1[1]), Vec2::new(x, y1[0])], PLAIN, [c0, c0, c1, c1]);
            };
            strip(foot, seam, wet, low);
            strip(seam, under, tone(low, 1.12), high);
            strip(under, head, dark, tone(dark, 1.25));
            let lip = self.turf;
            strip([head[0] - 1.6, head[1] - 1.6], head, tone(lip, 0.7), tone(lip, 0.95));
            for _ in 0..2 {
                if self.rng.f32() < 0.55 {
                    let at = Vec2::new(self.roll(x, next), head[0].min(head[1]) - 1.0);
                    let tip = at + Vec2::new(self.roll(-3.0, 3.0), self.roll(3.0, 7.5));
                    let color = tone(lip, self.roll(0.55, 1.0));
                    b.quad([at - Vec2::X * 0.9, at + Vec2::X * 0.9, tip + Vec2::X * 0.2, tip - Vec2::X * 0.2], PLAIN, [color; 4]);
                }
            }
            if self.rng.f32() < 0.3 {
                self.root(b, Vec2::new(mid, head[0].min(head[1]) - 4.0), tall * 0.45);
            }
            if self.rng.f32() < 0.4 {
                let at = Vec2::new(self.roll(x, next), foot[0].max(foot[1]) + tall * self.roll(0.2, 0.8));
                let size = Vec2::new(self.roll(2.5, 6.0), self.roll(2.0, 3.6));
                let (angle, k) = (self.roll(-0.6, 0.6), self.roll(0.4, 0.62));
                b.solid(at - Vec2::Y * 0.8, size, angle, tone(self.earth, 0.12));
                b.solid(at, size, angle, tone(self.earth, k));
            }
            // Clods that came down lie at the foot.
            if self.rng.f32() < 0.5 {
                let at = self.roll(x, next);
                let s = self.roll(2.5, 5.5);
                let (angle, k) = (self.roll(-0.5, 0.5), self.roll(0.3, 0.5));
                b.solid(Vec2::new(at, self.floor(at) + s * 0.3), Vec2::new(s, s * 0.8), angle, tone(self.earth, k));
            }
        }
    }

    fn root(&mut self, b: &mut Batch, from: Vec2, length: f32) {
        let color = tone(srgb(0.33, 0.25, 0.17), self.roll(0.4, 0.75));
        let mut at = from;
        let mut width = self.roll(1.0, 2.0);
        for _ in 0..3 {
            let next = at + Vec2::new(self.roll(-4.0, 4.0), -length * self.roll(0.2, 0.36));
            let side = (next - at).perp().normalize_or(Vec2::X) * width * 0.5;
            width *= 0.6;
            let thin = side * 0.6;
            b.quad([at - side, at + side, next + thin, next - thin], PLAIN, [color; 4]);
            at = next;
        }
    }

    /// The bottom of a small ditch: stones, a branch, a lost board.
    fn rubble(&mut self, b: &mut Batch, a: f32, z: f32) {
        for _ in 0..3 {
            let x = self.roll(a, z.max(a + 1.0));
            let s = self.roll(3.0, 6.0);
            b.prop(Vec2::new(x, self.floor(x) + s * 0.3), Vec2::new(s * 1.3, s), 0.0, tone(srgb(0.36, 0.35, 0.33), 0.5));
        }
        let x = (a + z) * 0.5;
        let long = self.roll(22.0, 36.0);
        let lean = self.roll(-0.25, 0.25);
        let color = tone(wood(), self.roll(0.4, 0.6));
        b.solid(Vec2::new(x, self.floor(x) + 3.0), Vec2::new(long, 3.0), lean, color);
    }

    /// Boards, woven branches or old sheets of iron, held by posts. A blast takes them out.
    fn line(&mut self, b: &mut Batch, a: f32, z: f32, lining: Lining) {
        let foot = self.t.bottom - 3.0;
        let high = |cut: &Cut, x: f32| foot + (cut.t.depth * 0.74).min(cut.rim(x) - foot - 8.0);
        match lining {
            Lining::Boards => {
                let mut row = 0;
                loop {
                    let y = foot + row as f32 * 8.4;
                    let mut x = a - self.roll(0.0, 24.0);
                    let mut any = false;
                    while x < z {
                        let end = x + self.roll(34.0, 62.0);
                        let (from, to) = (x.max(a), end.min(z));
                        x = end;
                        let mid = (from + to) * 0.5;
                        if to - from < 4.0 || y + 8.0 > high(self, mid) {
                            continue;
                        }
                        any = true;
                        if self.dent(mid) > 5.0 {
                            // What is left of it sticks out of the earth.
                            let (long, lean) = (self.roll(8.0, 18.0), self.roll(-0.7, 0.7));
                            b.solid(Vec2::new(from + 6.0, y + 4.0), Vec2::new(long, 4.0), lean, tone(wood(), 0.36));
                            continue;
                        }
                        if self.rng.f32() < 0.05 {
                            continue;
                        }
                        let k = self.roll(0.34, 0.54);
                        let (size, at, lean) = (Vec2::new(to - from - 1.0, 7.4), Vec2::new(mid, y + 4.2), self.roll(-0.012, 0.012));
                        b.solid(at - Vec2::Y * 0.9, size + Vec2::splat(0.8), lean, tone(wood(), 0.1));
                        b.solid(at, size, lean, tone(wood(), k));
                        b.solid(at + Vec2::Y * 3.0, Vec2::new(size.x - 1.0, 0.8), lean, tone(wood(), k * 1.35));
                        b.solid(at - Vec2::Y * self.roll(0.4, 2.0), Vec2::new(size.x * self.roll(0.4, 0.8), 0.6), lean, tone(wood(), k * 0.62));
                    }
                    row += 1;
                    if !any || row > 14 {
                        break;
                    }
                }
            }
            Lining::Wattle => {
                let stakes = ((z - a) / 11.0) as i32;
                for k in 0..stakes {
                    let (x, next) = (a + k as f32 * 11.0, a + (k + 1) as f32 * 11.0);
                    let top = high(self, (x + next) * 0.5);
                    if self.dent(x) > 5.0 {
                        continue;
                    }
                    let rows = ((top - foot) / 3.7) as i32;
                    for r in 0..rows {
                        // Each branch goes in front of one stake and behind the next.
                        let front = (k + r) % 2 == 0;
                        let shade = if front { self.roll(0.4, 0.52) } else { self.roll(0.2, 0.28) };
                        let y = foot + r as f32 * 3.7 + self.roll(-0.3, 0.3);
                        let bow = if front { 0.7 } else { -0.7 };
                        let (dark, lit) = (tone(wood(), shade * 0.55), tone(wood(), shade));
                        b.quad([Vec2::new(x, y), Vec2::new(next, y + bow), Vec2::new(next, y + bow + 3.2), Vec2::new(x, y + 3.2)], PLAIN, [dark, dark, lit, lit]);
                    }
                    let tip = top + self.roll(1.0, 7.0);
                    b.bar(Vec2::new(x, foot), Vec2::new(x + self.roll(-0.8, 0.8), tip), 2.6, tone(wood(), 0.42));
                }
            }
            Lining::Iron => {
                let mut x = a;
                while x < z {
                    let end = (x + self.roll(38.0, 52.0)).min(z);
                    let mid = (x + end) * 0.5;
                    if self.dent(mid) < 5.0 {
                        let (top, tint) = (high(self, mid) + self.roll(-4.0, 3.0), self.roll(0.0, 1.0));
                        let sheet = srgb(0.3, 0.31, 0.31).lerp(srgb(0.34, 0.22, 0.15), 0.3 + 0.5 * tint);
                        let ribs = ((end - x) / 5.0).max(1.0) as i32;
                        let wide = (end - x) / ribs as f32;
                        for r in 0..ribs {
                            let left = x + r as f32 * wide;
                            let (dark, lit) = (tone(sheet, 0.22), tone(sheet, 0.5));
                            b.quad([Vec2::new(left, foot), Vec2::new(left + wide, foot), Vec2::new(left + wide, top), Vec2::new(left, top)], PLAIN, [dark, tone(lit, 0.75), lit, tone(dark, 1.3)]);
                        }
                        b.rect(Vec2::new(x, foot), Vec2::new(end, foot + 9.0), tone(srgb(0.2, 0.11, 0.06), 0.55), tone(srgb(0.24, 0.14, 0.08), 0.7).with_w(0.0));
                    }
                    x = end;
                }
            }
        }
        // Posts, and a rail that ties them.
        let gap = if lining == Lining::Wattle { 58.0 } else { 42.0 };
        let mut last: Option<Vec2> = None;
        let mut x = a + self.roll(4.0, 14.0);
        while x < z {
            if self.dent(x) > 5.0 {
                last = None;
                x += gap;
                continue;
            }
            let top = Vec2::new(x + self.roll(-1.5, 1.5), high(self, x) + self.roll(3.0, 8.0));
            b.bar(Vec2::new(x, foot), top, 5.0, tone(wood(), 0.56));
            if let Some(from) = last {
                b.bar(from - Vec2::Y * 7.0, top - Vec2::Y * 7.0, 3.0, tone(wood(), 0.46));
                // The wire of the field telephone hangs from post to post.
                if lining != Lining::Iron {
                    let (p, q) = (from - Vec2::Y * 2.0, top - Vec2::Y * 2.0);
                    let sag = p.lerp(q, 0.5) - Vec2::Y * 5.0;
                    for (p, q) in [(p, sag), (sag, q)] {
                        b.solid((p + q) * 0.5, Vec2::new(p.distance(q), 0.9), (q - p).to_angle(), srgb(0.045, 0.045, 0.045));
                    }
                }
            }
            last = Some(top);
            x += gap + self.roll(-5.0, 5.0);
        }
    }

    /// Slats on runners, along the flat floor. Some are gone.
    fn duckboards(&mut self, b: &mut Batch, a: f32, z: f32) {
        let mut x = a + self.roll(2.0, 12.0);
        while x < z - 16.0 {
            let end = (x + self.roll(44.0, 70.0)).min(z - 2.0);
            let sound = self.dent((x + end) * 0.5) < 3.0;
            if sound {
                let (p, q) = (Vec2::new(x, self.floor(x) + 1.0), Vec2::new(end, self.floor(end) + 1.0));
                b.solid((p + q) * 0.5, Vec2::new(end - x, 2.6), (q - p).to_angle(), tone(wood(), 0.3));
            }
            let mut slat = x + 3.0;
            while slat < end - 2.0 {
                let (missing, k) = (self.rng.f32() < if sound { 0.08 } else { 0.7 }, self.roll(0.62, 0.95));
                if !missing {
                    let lean = if sound { self.roll(-0.05, 0.05) } else { self.roll(-0.8, 0.8) };
                    let at = Vec2::new(slat, self.floor(slat) + 3.4);
                    b.solid(at, Vec2::new(5.6, 2.4), lean, tone(wood(), k * 0.55));
                    b.solid(at + Vec2::Y * 0.8, Vec2::new(5.2, 0.9), lean, tone(wood(), k));
                }
                slat += 7.4;
            }
            x = end + self.roll(3.0, 12.0);
        }
    }

    /// Logs laid in the two slopes, so men get out quickly.
    fn steps(&mut self, b: &mut Batch) {
        for (x, way) in [(self.x0, 1.0), (self.x1, -1.0)] {
            let mut at = x + way * 7.0;
            while (at - x).abs() < self.t.depth * 0.8 && self.floor(at) > self.t.bottom + 6.0 {
                if self.dent(at) < 4.0 {
                    let y = self.floor(at) + 0.8;
                    b.prop(Vec2::new(at, y), Vec2::new(9.0, 4.2), 0.0, tone(wood(), self.rng.f32() * 0.2 + 0.55));
                    b.bar(Vec2::new(at + way * 4.4, y - 7.0), Vec2::new(at + way * 4.4, y + 3.6), 2.4, tone(wood(), 0.5));
                }
                at += way * 11.0;
            }
        }
    }

    /// Sandbags along the far rim with wire behind them. They stay low and dark, so nobody takes them for cover.
    fn parapet(&mut self, b: &mut Batch) {
        if self.rng.f32() < 0.65 {
            let mut last: Option<Vec2> = None;
            let mut x = self.x0 + 8.0;
            while x < self.x1 - 4.0 {
                let foot = Vec2::new(x, self.rim(x));
                let top = foot + Vec2::new(self.roll(-3.0, 3.0), self.roll(17.0, 23.0));
                b.bar(foot - Vec2::Y * 3.0, top, 2.2, tone(srgb(0.2, 0.19, 0.18), 0.5));
                if let Some(from) = last {
                    for drop in [1.0, 9.0] {
                        let (p, q) = (from - Vec2::Y * drop, top - Vec2::Y * drop);
                        let sag = p.lerp(q, 0.5) - Vec2::Y * self.roll(1.5, 4.0);
                        for (p, q) in [(p, sag), (sag, q)] {
                            b.solid((p + q) * 0.5, Vec2::new(p.distance(q), 0.7), (q - p).to_angle(), srgb(0.09, 0.09, 0.09));
                            let barb = p.lerp(q, 0.5);
                            b.solid(barb, Vec2::new(3.4, 0.7), 0.9, srgb(0.1, 0.1, 0.1));
                        }
                    }
                }
                last = Some(top);
                x += self.roll(34.0, 46.0);
            }
        }
        for row in 0..2 {
            let mut x = self.x0 + 12.0 + row as f32 * 8.0;
            while x < self.x1 - 10.0 {
                let gone = self.dent(x) > 4.0 || self.rng.f32() < [0.06, 0.45][row];
                let (y, k) = (self.rim(x) + 3.2 + row as f32 * 7.2, self.roll(0.42, 0.56));
                let flip = self.rng.bool();
                if !gone {
                    sandbag(b, Vec2::new(x, y), Vec2::new(17.0, 8.2), k, flip);
                    if self.winter > 0.4 {
                        let snow = tone(self.turf, 1.05);
                        b.solid(Vec2::new(x, y + 4.4), Vec2::new(13.5, 2.0), 0.0, snow);
                    }
                }
                x += 15.6;
            }
        }
    }

    /// A ladder, the step to shoot from, and what men left at their places. Each thing gets its own stretch of the wall.
    fn things(&mut self, b: &mut Batch, a: f32, z: f32) -> Option<Vec2> {
        const PLACE: f32 = 31.0;
        let mut places: Vec<f32> = (0..((z - a) / PLACE) as i32).map(|k| a + (k as f32 + 0.5) * PLACE).filter(|&x| self.dent(x) < 4.0).collect();
        // The step takes one end of the trench.
        if places.len() > 3 {
            let left = self.rng.bool();
            let (from, to) = if left { (places[0], places[1]) } else { (places[places.len() - 2], places[places.len() - 1]) };
            let y = self.t.bottom + 12.0;
            b.rect(Vec2::new(from - 14.0, self.t.bottom - 3.0), Vec2::new(to + 14.0, y), tone(self.earth, 0.12), tone(self.earth, 0.2));
            for k in 0..3 {
                let x = from - 10.0 + (to - from + 20.0) * k as f32 / 2.0;
                b.bar(Vec2::new(x, self.t.bottom - 3.0), Vec2::new(x, y), 3.6, tone(wood(), 0.5));
            }
            b.prop(Vec2::new((from + to) * 0.5, y + 1.4), Vec2::new(to - from + 30.0, 3.8), 0.0, tone(wood(), 0.7));
            for x in [from, to] {
                if self.rng.bool() {
                    self.tins(b, Vec2::new(x, y + 3.2));
                }
            }
            let start = if left { 0 } else { places.len() - 2 };
            places.drain(start..start + 2);
        }
        self.rng.shuffle(&mut places);
        let mut places = places.into_iter();
        if self.rng.f32() < 0.8 {
            self.ladder(b, places.next()?);
        }
        let mut lamp = None;
        if self.rng.f32() < 0.7 {
            let x = places.next()?;
            lamp = Some(self.lamp(b, x));
        }
        let mut kinds = [0, 1, 2, 3, 4, 5, 6];
        self.rng.shuffle(&mut kinds);
        for (x, kind) in places.zip(kinds) {
            let y = self.floor(x) + 4.0;
            let hang = self.t.bottom + self.t.depth * 0.5;
            match kind {
                0 => self.boxes(b, Vec2::new(x, y)),
                1 => {
                    b.solid(Vec2::new(x, hang + 5.0), Vec2::new(2.0, 5.0), 0.4, tone(wood(), 0.75));
                    self.helmet(b, Vec2::new(x + 1.0, hang), 0.15);
                }
                2 => self.shelf(b, Vec2::new(x, hang - 2.0)),
                3 => self.blanket(b, Vec2::new(x, y)),
                4 => self.shovel(b, Vec2::new(x, y)),
                5 => {
                    self.helmet(b, Vec2::new(x - 6.0, y - 0.5), -0.1);
                    self.shells(b, x + 6.0);
                }
                _ => self.bucket(b, Vec2::new(x, y)),
            }
        }
        lamp
    }

    fn ladder(&mut self, b: &mut Batch, x: f32) {
        let (foot, lean) = (self.floor(x), self.roll(-4.0, 4.0));
        let top = self.rim(x) + 9.0;
        let at = |side: f32, y: f32| Vec2::new(x + side * 7.0 + lean * (y - foot) / (top - foot), y);
        for side in [-1.0, 1.0] {
            b.bar(at(side, foot), at(side, top), 3.0, tone(wood(), 0.78));
        }
        let mut y = foot + 8.0;
        while y < top - 4.0 {
            b.bar(at(-1.0, y) - Vec2::X, at(1.0, y) + Vec2::X, 2.6, tone(wood(), 0.9));
            y += 8.5;
        }
    }

    /// A storm lamp on a nail in a post. Returns where its flame is.
    fn lamp(&mut self, b: &mut Batch, x: f32) -> Vec2 {
        let top = self.t.bottom + (self.t.depth * 0.8).min(56.0);
        b.bar(Vec2::new(x, self.t.bottom - 3.0), Vec2::new(x, top + 3.0), 4.6, tone(wood(), 0.6));
        b.bar(Vec2::new(x, top), Vec2::new(x + 10.0, top + 1.0), 2.4, tone(wood(), 0.7));
        let at = Vec2::new(x + 9.0, top - 9.0);
        b.solid(at + Vec2::Y * 7.0, Vec2::new(1.0, 5.0), 0.0, srgb(0.08, 0.08, 0.08));
        b.prop(at, Vec2::new(6.0, 8.6), 0.0, srgb(0.17, 0.17, 0.16));
        b.solid(at, Vec2::new(3.6, 5.0), 0.0, srgb(0.95, 0.75, 0.42));
        b.solid(at + Vec2::Y * 4.8, Vec2::new(4.0, 1.4), 0.0, srgb(0.2, 0.2, 0.19));
        at
    }

    fn helmet(&mut self, b: &mut Batch, at: Vec2, lean: f32) {
        let steel = tone(srgb(0.27, 0.29, 0.22), self.rng.f32() * 0.2 + 0.6);
        let (x, y) = (Vec2::from_angle(lean), Vec2::from_angle(lean).perp());
        let point = |u: f32, v: f32| at + x * u + y * v;
        b.quad([point(-8.0, 0.0), point(8.0, 0.0), point(6.2, 4.6), point(-6.2, 4.6)], PLAIN, [tone(steel, 0.55), tone(steel, 0.55), steel, steel]);
        b.quad([point(-6.2, 4.6), point(6.2, 4.6), point(3.2, 7.8), point(-3.2, 7.8)], PLAIN, [steel, steel, tone(steel, 1.35), tone(steel, 1.35)]);
        b.solid(point(0.0, -0.4), Vec2::new(17.0, 1.6), lean, tone(steel, 0.35));
    }

    fn boxes(&mut self, b: &mut Batch, at: Vec2) {
        let seed = self.rng.u32(..);
        let mut quad = |p: [Vec2; 4], c: [Vec4; 4]| b.quad(p, PLAIN, c.map(|c| tone(c, 0.72)));
        crate::terrain::paint_crate(at - Vec2::new(14.0, 1.0), at + Vec2::new(12.0, 13.0), true, seed, &mut quad);
        if seed & 2 == 0 {
            crate::terrain::paint_crate(at + Vec2::new(-11.0, 13.0), at + Vec2::new(9.0, 24.0), seed & 1 == 0, seed ^ 7, &mut quad);
        }
    }

    fn tins(&mut self, b: &mut Batch, at: Vec2) {
        for k in 0..3 {
            let (tall, shade) = (self.roll(3.5, 6.0), self.roll(0.5, 0.8));
            let x = at.x + k as f32 * 5.0 - 5.0;
            b.rect(Vec2::new(x - 1.7, at.y), Vec2::new(x + 1.7, at.y + tall), tone(srgb(0.4, 0.4, 0.38), shade * 0.6), tone(srgb(0.45, 0.44, 0.4), shade));
            b.rect(Vec2::new(x - 1.7, at.y + 1.2), Vec2::new(x + 1.7, at.y + tall * 0.6), tone(srgb(0.45, 0.2, 0.13), shade * 0.7), tone(srgb(0.45, 0.2, 0.13), shade));
        }
    }

    /// A hole cut in the wall with a board in it, tins and a letter.
    fn shelf(&mut self, b: &mut Batch, at: Vec2) {
        b.rect(at + Vec2::new(-13.0, 0.0), at + Vec2::new(13.0, 16.0), tone(self.earth, 0.05), tone(self.earth, 0.09));
        b.bar(at + Vec2::new(-14.0, 16.5), at + Vec2::new(14.0, 16.5), 3.0, tone(wood(), 0.5));
        b.prop(at, Vec2::new(29.0, 3.0), 0.0, tone(wood(), 0.7));
        self.tins(b, at + Vec2::new(-3.0, 1.5));
        b.solid(at + Vec2::new(9.0, 5.0), Vec2::new(4.6, 6.4), 0.2, srgb(0.42, 0.39, 0.32));
    }

    fn blanket(&mut self, b: &mut Batch, at: Vec2) {
        let cloth = tone(srgb(0.33, 0.32, 0.27), self.rng.f32() * 0.25 + 0.5);
        b.prop(at + Vec2::Y * 4.0, Vec2::new(24.0, 8.0), 0.0, cloth);
        for x in [-6.0, 6.0] {
            b.solid(at + Vec2::new(x, 4.0), Vec2::new(1.6, 9.0), 0.0, srgb(0.13, 0.09, 0.06));
        }
    }

    fn shovel(&mut self, b: &mut Batch, at: Vec2) {
        let lean = self.roll(5.0, 9.0) * if self.rng.bool() { 1.0 } else { -1.0 };
        let top = at + Vec2::new(lean, 38.0);
        b.bar(at + Vec2::Y * 8.0, top, 2.2, tone(wood(), 0.95));
        b.bar(top - Vec2::X * 4.0, top + Vec2::X * 4.0, 2.4, tone(wood(), 0.8));
        let steel = srgb(0.25, 0.26, 0.26);
        b.quad([at + Vec2::new(-1.0, -1.0), at + Vec2::new(3.0, 0.0), at + Vec2::new(6.0, 9.0), at + Vec2::new(-3.6, 9.0)], PLAIN, [tone(steel, 0.5), tone(steel, 0.5), steel, steel]);
    }

    fn shells(&mut self, b: &mut Batch, x: f32) {
        for k in 0..5 {
            let at = x + k as f32 * 3.4 + self.roll(-1.0, 1.0);
            let (lean, shade) = (self.roll(-0.5, 0.5), self.roll(0.5, 0.9));
            b.solid(Vec2::new(at, self.floor(at) + 5.0), Vec2::new(4.4, 1.6), lean, tone(srgb(0.55, 0.42, 0.2), shade));
        }
    }

    fn bucket(&mut self, b: &mut Batch, at: Vec2) {
        let tin = tone(srgb(0.33, 0.34, 0.34), 0.6);
        b.quad([at + Vec2::new(-5.0, -1.0), at + Vec2::new(5.0, -1.0), at + Vec2::new(7.0, 11.0), at + Vec2::new(-7.0, 11.0)], PLAIN, [tone(tin, 0.5), tone(tin, 0.7), tone(tin, 1.2), tone(tin, 0.8)]);
        b.solid(at + Vec2::Y * 10.4, Vec2::new(14.0, 1.6), 0.0, tone(tin, 1.4));
        b.solid(at + Vec2::Y * 7.0, Vec2::new(12.6, 0.9), 0.0, tone(tin, 0.4));
    }
}
