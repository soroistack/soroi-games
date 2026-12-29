//! The last seconds after a round. Both teams stand at the flag where it was won, the best three on steps in front of them.
//! It says who won and why, what these three did, and thanks the medic when they earned it.
//! The places come from kickback_sim::tally.

use bevy::{
    camera::visibility::NoFrustumCulling,
    prelude::*,
    sprite_render::AlphaMode2d,
    text::LetterSpacing,
    window::{CursorOptions, PrimaryWindow},
};
use kickback_sim::{
    PlayerId, Team, World as SimWorld,
    rules::{Break, PODIUM_FROM},
    tally::{self, Deeds, STEPS},
};

use crate::{
    LocalPlayer, Sim,
    camera::Stage,
    fx::{Additive, Batch, GlowMaterial, empty_mesh, soft_dot, srgb, tone},
    lighting::{LightFlash, PropMaterial, WritesDepth},
    menu::MenuOpen,
    modes::{vote::Recess, words},
    replay::Theater,
    z,
    ui::{DIM, INK, RUST, caps, keycap, text},
};
use crate::ui::{GOLD, PANEL};

const SLATE: Color = Color::srgb(0.4, 0.58, 0.74);
const SHADOW: TextShadow = TextShadow { offset: Vec2::new(0.0, 1.5), color: Color::srgba(0.0, 0.0, 0.0, 0.8) };
const CARD: f32 = 290.0;
/// Behind the soldiers.
const PROPS: f32 = z::SOLDIERS - 5.8;
const GLOW: f32 = z::SOLDIERS - 5.2;
/// Seconds the picture takes to go black, and to come back.
const FADE: f32 = 0.6;

pub struct PodiumPlugin;

impl Plugin for PodiumPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shows>()
            .add_systems(Startup, setup)
            .add_systems(PostStartup, setup_page)
            .add_systems(Update, (watch, fade, steps, page).chain());
    }
}

/// The gathering is on screen now: no film, no menu.
#[derive(Resource, Default, PartialEq)]
struct Shows(bool);

#[derive(Component)]
struct StepMesh;
#[derive(Component)]
struct GlowMesh;
#[derive(Component)]
struct Black;
#[derive(Component)]
struct Page;

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut props: ResMut<Assets<PropMaterial>>, mut glows: ResMut<Assets<GlowMaterial>>, mut images: ResMut<Assets<Image>>) {
    let base = ColorMaterial { texture: Some(images.add(soft_dot())), alpha_mode: AlphaMode2d::Blend, ..default() };
    let prop = props.add(PropMaterial { base: base.clone(), extension: WritesDepth {} });
    commands.spawn((StepMesh, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(prop), Transform::from_xyz(0.0, 0.0, PROPS), NoFrustumCulling, Visibility::Hidden));
    let glow = glows.add(GlowMaterial { base, extension: Additive { after: z::LIGHTS + 0.1 - GLOW } });
    commands.spawn((GlowMesh, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(glow), Transform::from_xyz(0.0, 0.0, GLOW), NoFrustumCulling, Visibility::Hidden));
}

fn setup_page(mut commands: Commands, camera: Single<Entity, With<IsDefaultUiCamera>>) {
    let full = Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() };
    commands.spawn((Black, full, BackgroundColor(Color::NONE), GlobalZIndex(150), UiTargetCamera(*camera), Pickable::IGNORE));
}

fn watch(
    sim: Res<Sim>,
    theater: Res<Theater>,
    menu: Res<MenuOpen>,
    mut shows: ResMut<Shows>,
    mut stage: ResMut<Stage>,
    mut cursors: Query<&mut CursorOptions, With<PrimaryWindow>>,
    mut meshes: Query<&mut Visibility, Or<(With<StepMesh>, With<GlowMesh>)>>,
) {
    let w = &sim.0;
    let on = w.staged() && theater.now.is_none() && !menu.0;
    if on {
        let flag = tally::place(w);
        let each = w.soldiers.iter().filter(|s| s.team == Team::Red).count().max(w.soldiers.iter().filter(|s| s.team == Team::Blue).count());
        // Slowly closer. The cards stand in the lower half, so the people stand a little over the middle.
        let near = 1.0 - 0.1 * (1.0 - w.round_over_in / PODIUM_FROM).clamp(0.0, 1.0);
        stage.0 = Some((flag + Vec2::Y * 10.0, (760.0 + 58.0 * each as f32).clamp(1150.0, 1750.0) * near, true));
    } else if shows.0 {
        stage.0 = None;
    }
    if shows.0 == on {
        return;
    }
    shows.0 = on;
    for mut shown in &mut meshes {
        *shown = if on { Visibility::Inherited } else { Visibility::Hidden };
    }
    for mut cursor in &mut cursors {
        cursor.visible = on || menu.0;
    }
}

/// Black for a moment, while everybody goes to his place.
fn fade(sim: Res<Sim>, recess: Res<Recess>, theater: Res<Theater>, menu: Res<MenuOpen>, mut black: Single<&mut BackgroundColor, With<Black>>) {
    let w = &sim.0;
    let dark = if recess.now != Some(Break::Result) || menu.0 || theater.now.is_some() {
        0.0
    } else {
        (1.0 - (w.round_over_in - PODIUM_FROM).abs() / FADE).clamp(0.0, 1.0)
    };
    black.set_if_neq(BackgroundColor(Color::BLACK.with_alpha(dark)));
}

fn side(w: &SimWorld, team: Team) -> Color {
    if team == w.attackers { RUST } else { SLATE }
}

/// The three steps, and the light on them.
fn steps(
    sim: Res<Sim>,
    shows: Res<Shows>,
    time: Res<Time>,
    (step_mesh, glow_mesh): (Single<&Mesh2d, With<StepMesh>>, Single<&Mesh2d, With<GlowMesh>>),
    mut meshes: ResMut<Assets<Mesh>>,
    mut lights: MessageWriter<LightFlash>,
) {
    if !shows.0 {
        return;
    }
    let w = &sim.0;
    let t = time.elapsed_secs();
    let (mut b, mut glow) = (Batch::default(), Batch::default());
    let wood = srgb(0.36, 0.27, 0.18);
    let flag = tally::place(w);
    // A step stands under each of the three, so it fits the ground they were given.
    let men: Vec<Vec2> = w.tally.best.iter().filter_map(|id| w.soldier(*id)).map(|s| s.pos).collect();
    for (k, (at, (_, high))) in men.iter().zip(STEPS).enumerate().rev() {
        let (lo, hi) = (Vec2::new(at.x - 31.0, at.y - high - 8.0), Vec2::new(at.x + 31.0, at.y - 1.0));
        b.rect(lo, hi, tone(wood, 0.45), tone(wood, 0.85));
        for y in 1..(high / 14.0) as i32 + 1 {
            let y = hi.y - 14.0 * y as f32;
            b.rect(Vec2::new(lo.x, y), Vec2::new(hi.x, y + 1.6), tone(wood, 0.3), tone(wood, 0.3));
        }
        b.rect(Vec2::new(lo.x - 3.0, hi.y - 5.0), Vec2::new(hi.x + 3.0, hi.y), tone(wood, 1.0), tone(wood, 1.7));
        // One, two or three notches instead of a number.
        let gold = srgb(0.85, 0.62, 0.22);
        for n in 0..=k {
            let x = at.x + 7.0 * (n as f32 - k as f32 * 0.5);
            b.rect(Vec2::new(x - 1.8, hi.y - 15.0), Vec2::new(x + 1.8, hi.y - 7.5), gold, gold);
        }
    }
    let warm = Vec3::new(1.0, 0.8, 0.52);
    for (x, lean) in [(-330.0, 0.5), (330.0, -0.5)] {
        let lamp = Vec2::new(flag.x + x, w.map.ground_height(flag.x + x).max(flag.y) + 330.0);
        let way = -std::f32::consts::FRAC_PI_2 + lean;
        lights.write(LightFlash { pos: lamp, color: LinearRgba::rgb(warm.x, warm.y, warm.z) * 2.2, radius: 760.0, life: 0.0, cone: Vec2::new(way, 0.5) });
    }
    lights.write(LightFlash { pos: flag + Vec2::Y * 120.0, color: LinearRgba::rgb(warm.x, warm.y, warm.z) * 1.6, radius: 420.0, life: 0.0, cone: Vec2::ZERO });
    // Sparks in the light over the three.
    for k in 0..26 {
        let luck = |n: f32| ((k as f32 * 12.9898 + n).sin() * 43758.547).fract().abs();
        let life = (t * (0.12 + 0.1 * luck(1.0)) + luck(2.0)).fract();
        let at = flag + Vec2::new((luck(3.0) - 0.5) * 420.0 + 18.0 * (t * 0.7 + luck(4.0) * 6.0).sin(), 230.0 * (1.0 - life));
        glow.sprite(at, 5.0 + 4.0 * luck(5.0), Vec4::new(2.6, 1.8, 0.8, 0.5 * (life * std::f32::consts::PI).sin()));
    }
    b.write(&mut meshes.get_mut(&step_mesh.0).unwrap());
    glow.write(&mut meshes.get_mut(&glow_mesh.0).unwrap());
}

fn plural(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The three things this one did best, the rarest first.
fn deeds(d: Deeds) -> String {
    let mut out = Vec::new();
    let mut add = |n: u32, one: &str, many: &str| {
        if n > 0 {
            out.push(plural(n, one, many));
        }
    };
    add(d.revives, "MATE HELPED UP", "MATES HELPED UP");
    add(d.captures, "TRENCH", "TRENCHES");
    add(d.kills, "KILL", "KILLS");
    add(d.heads, "HEAD SHOT", "HEAD SHOTS");
    out.truncate(3);
    out.join("   ")
}

/// Thanks to the medic, only for what they really did.
fn thanks(w: &SimWorld) -> Vec<(String, String)> {
    let best = |worth: fn(&Deeds) -> f32, least: f32| {
        let top = w.soldiers.iter().map(|s| (s, w.tally.get(s.id))).max_by(|a, b| worth(&a.1).total_cmp(&worth(&b.1)))?;
        (worth(&top.1) >= least).then(|| (top.0.name.to_uppercase(), top.1))
    };
    let mut out = Vec::new();
    if let Some((name, d)) = best(|d| d.revives as f32 * 100.0 + d.healed, 100.0) {
        let what = if d.revives > 0 { format!("got {} back on their feet", plural(d.revives, "mate", "mates")) } else { format!("gave mates {:.0} health back", d.healed) };
        out.push((format!("THANK YOU, {name}"), what));
    }
    out
}

fn page(mut commands: Commands, (sim, recess, pad): (Res<Sim>, Res<Recess>, Res<crate::pad::PadInUse>), me: Res<LocalPlayer>, shows: Res<Shows>, old: Query<Entity, With<Page>>, camera: Single<Entity, With<IsDefaultUiCamera>>, mut last: Local<Option<Vec<PlayerId>>>) {
    let w = &sim.0;
    let now = (shows.0 && recess.now == Some(Break::Result)).then(|| w.tally.best.clone());
    if *last == now {
        return;
    }
    *last = now;
    for e in &old {
        commands.entity(e).despawn();
    }
    if last.is_none() {
        return;
    }
    let won = tally::winner(w);
    commands
        .spawn((
            Page,
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, padding: UiRect::vertical(percent(3.2)), ..default() },
            GlobalZIndex(140),
            UiTargetCamera(*camera),
        ))
        .with_children(|p| {
            let fade = [(0.0, 0.0), (0.8, 30.0), (0.8, 70.0), (0.0, 100.0)].map(|(a, at)| ColorStop::percent(PANEL.with_alpha(a), at)).to_vec();
            p.spawn((Node { width: px(960), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, padding: UiRect::vertical(px(12)), ..default() }, BackgroundGradient::from(LinearGradient::to_right(fade)))).with_children(|p| {
                p.spawn((text(words::won(w, won), 50.0, side(w, won)), LetterSpacing::Px(4.0), SHADOW, TextLayout::no_wrap()));
                p.spawn((caps(words::reason(w, won), 16.0, INK), SHADOW, TextLayout::no_wrap()));
            });
            p.spawn(Node { flex_grow: 1.0, ..default() });
            p.spawn(Node { column_gap: px(14), align_items: AlignItems::FlexEnd, ..default() }).with_children(|p| {
                // As they stand on the steps: the second, the first, the third.
                for k in [1, 0, 2] {
                    let Some(s) = w.tally.best.get(k).and_then(|id| w.soldier(*id)) else { continue };
                    p.spawn((
                        Node { width: px(CARD), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(4), padding: UiRect::new(px(16), px(16), px(11), px(if k == 0 { 20 } else { 12 })), border: UiRect::top(px(3)), ..default() },
                        BackgroundColor(PANEL),
                        BorderColor::all(side(w, s.team)),
                    ))
                    .with_children(|p| {
                        p.spawn((text(s.name.to_uppercase(), if k == 0 { 30.0 } else { 23.0 }, if s.id == me.0 { GOLD } else { INK }), TextLayout::no_wrap()));
                        p.spawn((caps(deeds(w.tally.get(s.id)), 12.0, DIM), TextLayout::justify(Justify::Center)));
                    });
                }
            });
            p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(5), margin: UiRect::vertical(px(18)), ..default() }).with_children(|p| {
                for (name, did) in thanks(w) {
                    p.spawn(Node { align_items: AlignItems::Baseline, column_gap: px(12), ..default() }).with_children(|p| {
                        p.spawn((caps(name, 15.0, GOLD), SHADOW, TextLayout::no_wrap()));
                        p.spawn((text(did, 18.0, INK), SHADOW, TextLayout::no_wrap()));
                    });
                }
            });
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(10), ..default() }).with_children(|p| {
                p.spawn(keycap(if pad.0 { "A" } else { "ANY KEY" }, 13.0, INK));
                p.spawn((caps("GO TO THE VOTE", 14.0, INK), SHADOW, TextLayout::no_wrap()));
            });
        });
}
