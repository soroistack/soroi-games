//! Turns what the local player does in a match into awards: XP lines for the ticker, medals, goals, sounds and a short hitstop.

use std::collections::HashMap;

use bevy::{prelude::*, text::LetterSpacing};
use kickback_sim::{Cause, Event, HitZone, MAX_HEALTH, PlayerId, Team, WeaponKind, rules, squads};

use crate::{
    LocalPlayer, Sim,
    career::{Count, Medal, Profile, ROMAN, grade, rank, title},
    medal_art::MedalArt,
    replay::Fact,
    round::{Moment, Round},
};
use crate::ui::{DIM, GOLD, INK};

const TRACK: Color = Color::srgba(0.93, 0.92, 0.88, 0.16);
const SILVER: Color = Color::srgb(0.8, 0.84, 0.9);
const BRONZE: Color = Color::srgb(0.82, 0.53, 0.33);
const STEEL: Color = Color::srgb(0.55, 0.6, 0.66);

/// Kills closer together than this chain into a double kill, a triple kill and so on.
const CHAIN_SECONDS: f32 = 4.0;
const FIRST_WIN_XP: u32 = 1000;
/// A kill from farther than this is a longshot, from closer than POINT_BLANK a point-blank kill.
const LONGSHOT: f32 = 1000.0;
/// The XP the first mastery level of a gun pays. Each level pays this much more.
const MASTERY_XP: u32 = 250;
/// A soldier is about 1.8 m tall.
const UNITS_PER_METRE: f32 = kickback_sim::STAND_HEIGHT / 1.8;
const POINT_BLANK: f32 = 90.0;
const RANK_UP_SECONDS: f32 = 4.2;
/// The XP bar stays bright this long after XP comes in.
const BAR_GLOW: f32 = 2.5;
/// A killer is avenged when he falls this soon after the teammate he shot.
const AVENGE_SECONDS: f32 = 5.0;
/// Alive for this long in one round earns `Medal::Survivor`.
const SURVIVE_SECONDS: f32 = 180.0;
/// Who only stood in the menu for most of a round has not played it.
const PLAYED_SECONDS: f32 = 20.0;

/// Something the local player earned.
#[derive(Message, Clone)]
pub struct Award {
    pub xp: u32,
    pub label: String,
    pub kind: AwardKind,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AwardKind {
    /// Shown small in the ticker.
    Plain,
    /// A kill: chain 1 for the first, 2 for a double kill and so on.
    Kill { chain: u32 },
    /// Shown big and gold in the ticker.
    Feat,
    /// A medal for the career. `honours` shows it.
    Medal(Medal),
    Challenge,
    /// The label is the new rank's number.
    RankUp,
    /// The label is a look that can now be worn.
    Opened,
}

pub struct ProgressPlugin;

impl Plugin for ProgressPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Award>()
            .insert_resource(Profile::load())
            .init_resource::<Round>()
            .init_resource::<MedalArt>()
            .add_systems(Startup, setup)
            .add_systems(Update, (award.run_if(not(crate::replay::filming)), xp_bar, rank_up, share).chain());
    }
}

/// Kill and FOB state that has no sim field.
#[derive(Default)]
struct Track {
    me: PlayerId,
    chain_age: f32,
    chain: u32,
    /// Kills since the last death, per player.
    streaks: HashMap<PlayerId, u32>,
    /// Who killed the local player last.
    nemesis: Option<PlayerId>,
    /// Someone has killed this round.
    blood: bool,
    /// The best streak was beaten this life and called out.
    best_told: bool,
    /// The match's kill record was called out.
    kills_told: bool,
    /// Someone has taken a FOB this round.
    flagged: bool,
    /// The team that held each FOB last. An enemy who steps in makes it neutral, and is then shot on it.
    held: [Option<Team>; rules::FOBS],
    /// Enemies who shot a teammate lately: who, whom, and seconds since.
    wanted: Vec<(PlayerId, String, f32)>,
    /// The mate the local player kneels at, and how far the revive is.
    patient: Option<(PlayerId, f32)>,
    /// Seconds in this round, and in this life.
    played: f32,
    life: f32,
    survived: bool,
}

/// What this frame earns.
struct Ledger<'a> {
    new: Vec<Award>,
    profile: &'a mut Profile,
    round: &'a mut Round,
    /// Seconds into the round.
    at: f32,
}

impl Ledger<'_> {
    fn add(&mut self, xp: u32, label: &str, kind: AwardKind) {
        if xp > 0 {
            self.round.pay(label, xp);
        }
        self.new.push(Award { xp, label: label.to_string(), kind });
    }

    fn medal(&mut self, medal: Medal, detail: String) {
        self.profile.medals[medal as usize] += 1;
        if medal.team() {
            self.profile.count(Count::TeamMedals, 1);
        }
        self.round.medal(medal);
        self.tell(medal.name(), detail, medal.xp());
        self.add(medal.xp(), medal.name(), AwardKind::Medal(medal));
    }

    fn tell(&mut self, title: &str, detail: String, worth: u32) {
        self.round.moments.push(Moment { at: self.at, title: title.to_string(), detail, worth });
    }
}

#[allow(clippy::too_many_arguments)]
fn award(
    mut events: MessageReader<Fact>,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    time: Res<Time>,
    #[cfg(feature = "menu")] menu: Res<crate::menu::MenuOpen>,
    mut profile: ResMut<Profile>,
    mut round: ResMut<Round>,
    mut out: MessageWriter<Award>,
    mut track: Local<Track>,
) {
    // The farm pays no points.
    if sim.0.scripted() {
        events.clear();
        return;
    }
    let w = &sim.0;
    let track = &mut *track;
    if track.me != me.0 {
        *track = Track { me: me.0, ..default() };
        *round = Round::default();
    }
    let over = w.round_over_in > 0.0;
    if over {
        round.over = true;
        round.age += time.delta_secs();
    } else if round.over {
        *round = Round::default();
    }

    #[cfg(feature = "menu")]
    let playing = !menu.0;
    #[cfg(not(feature = "menu"))]
    let playing = true;
    let dt = time.delta_secs();
    let live = playing && !over && w.freeze_left <= 0.0;
    let mine = w.soldier(me.0);
    track.chain_age += dt;
    track.wanted.iter_mut().for_each(|k| k.2 += dt);
    track.wanted.retain(|k| k.2 < AVENGE_SECONDS);
    if live && mine.is_some() {
        track.played += dt;
    }
    track.life = if mine.is_some_and(|s| s.alive) { track.life + if live { dt } else { 0.0 } } else { 0.0 };

    let before = profile.clone();
    let mut now = before.clone();
    now.roll();
    let mut l = Ledger { new: Vec::new(), profile: &mut now, round: &mut round, at: track.played };

    if let Some((id, share)) = track.patient.take()
        && share > 0.6
        && let Some(mate) = w.soldier(id).filter(|d| d.alive)
    {
        l.profile.totals.revives += 1;
        l.profile.count(Count::Revives, 1);
        l.round.revives += 1;
        l.medal(Medal::Lifesaver, format!("{} IS BACK IN THE FIGHT", mate.name.to_uppercase()));
        if l.round.revives == 3 {
            l.medal(Medal::GuardianAngel, "THREE TEAMMATES BACK ON THEIR FEET".to_string());
        }
    }
    if mine.is_some_and(|s| s.alive) {
        let patient = rules::revivals(w).into_iter().find(|r| r.0 == me.0).map(|r| r.1);
        track.patient = patient.and_then(|p| w.soldier(p)).map(|d| (d.id, d.revive));
    }

    let mut kills_now = 0;
    for Fact(event) in events.read() {
        match *event {
            Event::Killed { victim, killer, weapon, zone, cause, pos, .. } => {
                let victim_streak = track.streaks.remove(&victim).unwrap_or(0);
                if victim == me.0 {
                    track.chain = 0;
                    track.best_told = false;
                    track.life = 0.0;
                    track.nemesis = killer.filter(|&k| k != victim);
                    if playing {
                        l.round.deaths += 1;
                        l.profile.totals.deaths += 1;
                    }
                }
                let Some(by) = killer.filter(|&k| k != victim) else { continue };
                let first = !track.blood;
                track.blood = true;
                let streak = {
                    let s = track.streaks.entry(by).or_insert(0);
                    *s += 1;
                    *s
                };
                if by != me.0 {
                    if let (Some(s), Some(mate)) = (mine, w.soldier(victim))
                        && victim != me.0
                        && mate.team == s.team
                        && w.soldier(by).is_some_and(|k| k.team != s.team)
                    {
                        track.wanted.push((by, mate.name.clone(), 0.0));
                    }
                    continue;
                }
                let Some(s) = mine else { continue };
                kills_now += 1;
                l.round.kills += 1;
                l.profile.totals.kills += 1;
                track.chain = if track.chain_age < CHAIN_SECONDS { track.chain + 1 } else { 1 };
                track.chain_age = 0.0;
                let head = zone == Some(HitZone::Head);
                let label = match (cause, head) {
                    (Some(Cause::Grenade), _) => "GRENADE KILL",
                    (Some(Cause::Butt), _) => "RIFLE BUTT KILL",
                    (Some(Cause::Knife), _) => "KNIFE KILL",
                    (Some(Cause::Crushed), _) => "BROUGHT THE HOUSE DOWN",
                    (_, true) => "HEADSHOT KILL",
                    _ => "ENEMY KILLED",
                };
                let with = weapon.map_or(label.to_string(), |k| format!("WITH THE {}", k.stats().name.to_uppercase()));
                l.add(if head { 150 } else { 100 }, label, AwardKind::Kill { chain: track.chain });
                match track.chain {
                    2 => l.medal(Medal::DoubleKill, with.clone()),
                    3 => l.medal(Medal::TripleKill, with.clone()),
                    n if n > 3 => {
                        l.add(300, "MULTI KILL", AwardKind::Feat);
                        l.tell("MULTI KILL", format!("{n} KILLS IN ONE GO"), 350);
                    }
                    _ => {}
                }
                match streak {
                    3 => l.add(150, "3 KILL STREAK", AwardKind::Feat),
                    5 => l.medal(Medal::Unstoppable, "FIVE KILLS IN ONE LIFE".to_string()),
                    10 => {
                        l.add(600, "10 KILL STREAK", AwardKind::Feat);
                        l.tell("10 KILL STREAK", "NOBODY COULD STOP YOU".to_string(), 600);
                    }
                    _ => {}
                }
                if first {
                    l.add(150, "FIRST BLOOD", AwardKind::Feat);
                }
                if track.nemesis == Some(victim) {
                    track.nemesis = None;
                    l.add(100, "REVENGE", AwardKind::Feat);
                }
                if let Some(i) = track.wanted.iter().position(|k| k.0 == victim) {
                    let (_, mate, _) = track.wanted.swap_remove(i);
                    l.medal(Medal::Avenger, format!("FOR {}", mate.to_uppercase()));
                }
                if victim_streak >= 3 {
                    l.add(100, "STREAK ENDED", AwardKind::Feat);
                }
                let far = s.pos.distance(pos);
                let metres = (far / UNITS_PER_METRE) as u32;
                if far > LONGSHOT {
                    l.medal(Medal::Longshot, format!("{metres} M {with}"));
                    l.profile.count(Count::Longshots, 1);
                } else if far < POINT_BLANK {
                    l.add(50, "POINT BLANK", AwardKind::Plain);
                }
                if !s.grounded && s.mount.is_none() {
                    l.add(75, "MID AIR KILL", AwardKind::Feat);
                }
                if s.health < MAX_HEALTH * 0.25 {
                    l.add(75, "CLOSE CALL", AwardKind::Feat);
                    l.tell("CLOSE CALL", format!("A KILL WITH {:.0} HEALTH LEFT", s.health.max(1.0)), 120);
                }
                let on_ours = |at: Vec2| rules::fob_at(&w.map, at).is_some_and(|k| track.held[k] == Some(s.team));
                if on_ours(pos) || on_ours(s.pos) {
                    l.round.holds += 1;
                    l.profile.count(Count::HoldKills, 1);
                    if l.round.holds == 3 {
                        l.medal(Medal::HoldTheLine, "THREE KILLS IN OUR TRENCHES".to_string());
                    }
                }
                if let Some(kind) = weapon
                    && let Some(level) = l.profile.gun_kill(kind)
                {
                    l.add(MASTERY_XP * level as u32, &format!("{} MASTERY {}", kind.stats().name.to_uppercase(), ROMAN[level - 1]), AwardKind::Feat);
                }
                // A record only counts once there is one to beat, so the first kills do not all call out.
                if s.kills <= 1 {
                    track.kills_told = false;
                }
                if s.kills > l.profile.best_kills {
                    if l.profile.best_kills >= 3 && !track.kills_told {
                        track.kills_told = true;
                        l.add(200, "NEW BEST: MOST KILLS IN A MATCH", AwardKind::Feat);
                    }
                    l.profile.best_kills = s.kills;
                }
                if weapon.is_some() && metres > l.profile.longest {
                    if l.profile.longest >= 20 {
                        l.add(150, &format!("NEW LONGEST KILL {metres} M"), AwardKind::Feat);
                    }
                    l.profile.longest = metres;
                }
                if streak > l.profile.best_streak && streak >= 3 && !track.best_told {
                    track.best_told = true;
                    l.add(0, "NEW BEST STREAK", AwardKind::Feat);
                }
                l.profile.best_streak = l.profile.best_streak.max(streak);
                l.profile.count(Count::Kills, 1);
                l.profile.count(Count::Streak, streak);
                if head {
                    l.round.headshots += 1;
                    l.profile.totals.headshots += 1;
                    l.profile.count(Count::Headshots, 1);
                    if l.round.headshots == 3 {
                        l.medal(Medal::Marksman, "THREE HEADSHOTS".to_string());
                    }
                }
                if track.chain == 2 {
                    l.profile.count(Count::Doubles, 1);
                }
                if matches!(weapon, Some(WeaponKind::Minigun)) {
                    l.profile.count(Count::MountedKills, 1);
                }
                if weapon.is_some_and(|k| WeaponKind::SECONDARIES.contains(&k)) {
                    l.profile.count(Count::SidearmKills, 1);
                }
            }
            Event::Suppressed { by, .. } if by == me.0 => {
                l.profile.count(Count::Pinned, 1);
                l.round.pinned += 1;
                if l.round.pinned == 8 {
                    l.medal(Medal::Suppressor, "EIGHT ENEMIES PINNED DOWN".to_string());
                }
            }
            Event::Captured { fob, team } => {
                let first = !std::mem::replace(&mut track.flagged, true);
                let there = mine.is_some_and(|s| s.alive && s.team == team && rules::fob_at(&w.map, s.pos) == Some(fob as usize));
                if !there {
                    continue;
                }
                l.add(150, "TRENCH TAKEN", AwardKind::Plain);
                l.tell("TRENCH TAKEN", "YOU WERE IN IT".to_string(), 90);
                l.round.captures += 1;
                l.profile.totals.captures += 1;
                l.profile.count(Count::Captures, 1);
                if first {
                    l.medal(Medal::FirstFlag, "BEFORE ANYONE ELSE".to_string());
                }
                if l.round.captures == 3 {
                    l.medal(Medal::FlagBearer, "THREE TRENCHES TAKEN".to_string());
                }
                if squads::squad_of(w, me.0).is_some_and(|q| q.leader == me.0 && q.order.is_some()) {
                    l.medal(Medal::SquadLeader, "YOUR SQUAD TOOK A TRENCH".to_string());
                }
            }
            Event::RoundOver { winner } => {
                let played = std::mem::take(&mut track.played);
                (track.blood, track.flagged, track.survived) = (false, false, false);
                (track.held, track.life) = ([None; rules::FOBS], 0.0);
                let Some(s) = mine.filter(|_| played > PLAYED_SECONDS) else { continue };
                l.profile.totals.rounds += 1;
                l.profile.totals.seconds += played as u32;
                l.profile.count(Count::Rounds, 1);
                if s.team == winner {
                    l.profile.totals.wins += 1;
                    l.profile.count(Count::Wins, 1);
                    l.medal(Medal::Victory, format!("{} HOLD THE FIELD", rules::team_name(w, winner)));
                    if l.profile.first_win_today() {
                        l.add(FIRST_WIN_XP, "FIRST WIN OF THE DAY", AwardKind::Feat);
                    }
                } else {
                    l.add(150, "ROUND PLAYED", AwardKind::Plain);
                }
            }
            _ => {}
        }
    }
    if kills_now >= 2 {
        l.add(150, "COLLATERAL", AwardKind::Feat);
        l.tell("COLLATERAL", format!("{kills_now} DOWN AT ONCE"), 320);
    }
    if track.life > SURVIVE_SECONDS && !track.survived && l.round.kills + l.round.captures + l.round.revives > 0 {
        track.survived = true;
        l.medal(Medal::Survivor, "THREE MINUTES UNDER FIRE".to_string());
    }
    for (k, held) in track.held.iter_mut().enumerate() {
        *held = if over { None } else { rules::owner(w, k).or(*held) };
    }

    for goal in l.profile.finished(&before) {
        l.add(goal.xp, goal.name, AwardKind::Challenge);
    }

    let mut new = l.new;
    now.xp += new.iter().map(|a| u64::from(a.xp)).sum::<u64>();
    if now == before {
        out.write_batch(new);
        return;
    }
    let new_rank = rank(now.xp).0;
    if new_rank > rank(before.xp).0 {
        new.push(Award { xp: 0, label: new_rank.to_string(), kind: AwardKind::RankUp });
    }
    let opened = now.opened(&before);
    round.opened.extend(opened.iter().cloned());
    new.extend(opened.into_iter().map(|label| Award { xp: 0, label, kind: AwardKind::Opened }));
    now.save();
    *profile = now;
    out.write_batch(new);
}

#[derive(Component)]
struct XpBar;
#[derive(Component)]
struct XpFill;
#[derive(Component)]
struct XpRank;
#[derive(Component)]
struct XpCount;
#[derive(Component)]
struct RankUpBanner {
    age: f32,
    rank: u32,
    opened: Vec<String>,
}

fn text(value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (Text::new(value), crate::ui_font(size), TextColor(color))
}

fn caps(value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (text(value, size, color), LetterSpacing::Px(1.8))
}

fn setup(mut commands: Commands) {
    commands
        .spawn((
            XpBar,
            Node {
                position_type: PositionType::Absolute,
                bottom: px(6),
                width: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: px(10),
                ..default()
            },
            // Over the loadout menu, where the player also reads the rank.
            GlobalZIndex(110),
            Visibility::Inherited,
        ))
        .with_children(|p| {
            p.spawn((XpRank, caps("", 10.0, DIM)));
            p.spawn((Node { width: px(300), height: px(3), ..default() }, BackgroundColor(TRACK))).with_child((
                XpFill,
                Node { width: percent(0), height: percent(100), ..default() },
                BackgroundColor(GOLD),
            ));
            p.spawn((XpCount, caps("", 10.0, DIM)));
        });
}

/// Rank and XP along the bottom edge, for a moment after new XP. In a fight the small lines beside it are enough. The fill counts up to the new XP and the bar lights up gold for a moment.
#[allow(clippy::type_complexity)]
fn xp_bar(
    #[cfg(feature = "menu")] menu: Res<crate::menu::MenuOpen>,
    (sim, me, theater): (Res<Sim>, Res<LocalPlayer>, Res<crate::replay::Theater>),
    mut bar: Single<&mut Visibility, With<XpBar>>,
    profile: Res<Profile>,
    time: Res<Time>,
    mut awards: MessageReader<Award>,
    mut fill: Single<(&mut Node, &mut BackgroundColor), With<XpFill>>,
    mut texts: Query<(&mut Text, &mut TextColor, Has<XpRank>), Or<(With<XpRank>, With<XpCount>)>>,
    mut shown: Local<Option<f64>>,
    mut glow: Local<f32>,
) {
    if awards.read().any(|a| a.xp > 0) {
        *glow = BAR_GLOW;
    }
    *glow = (*glow - time.delta_secs()).max(0.0);
    #[cfg(feature = "menu")]
    bar.set_if_neq(if *glow == 0.0 || sim.0.soldier(me.0).is_some_and(|s| s.alive) || menu.0 || sim.0.scripted() || sim.0.ballot.is_some() || theater.now.is_some() { Visibility::Hidden } else { Visibility::Inherited });
    let target = profile.xp as f64;
    let xp = shown.get_or_insert(target);
    // Counts up quickly when far behind, so a big award still lands within a second or so.
    *xp += (target - *xp) * (1.0 - (-6.0 * time.delta_secs_f64()).exp());
    if (target - *xp).abs() < 1.0 {
        *xp = target;
    }
    let (r, into, need) = rank(xp.round() as u64);
    let lit = (*glow / 0.6).min(1.0);
    fill.0.width = percent(100.0 * into as f32 / need as f32);
    fill.1.0 = GOLD.with_alpha(0.5 + 0.5 * lit);
    for (mut t, mut color, is_rank) in &mut texts {
        let value = if is_rank { format!("{} {r}", title(r)) } else { format!("{into} / {need} XP") };
        if t.0 != value {
            t.0 = value;
        }
        color.0 = if is_rank { GOLD.with_alpha(0.6 + 0.4 * lit) } else { INK.with_alpha(0.4 + 0.5 * lit) };
    }
}

/// A big "RANK UP" in the middle of the screen, with the new badge and what it opens. A death or the open loadout
/// holds it back until the player is in the fight again.
#[allow(clippy::too_many_arguments)]
fn rank_up(
    mut commands: Commands,
    time: Res<Time>,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    art: Res<MedalArt>,
    #[cfg(feature = "shop_ui")] shop: Res<crate::shop_ui::ShopOpen>,
    mut waiting: Local<Option<(u32, Vec<String>)>>,
    mut awards: MessageReader<Award>,
    mut banners: Query<(Entity, &mut RankUpBanner, &mut UiTransform)>,
) {
    let news: Vec<&Award> = awards.read().collect();
    if let Some(r) = news.iter().filter(|a| a.kind == AwardKind::RankUp).last().and_then(|a| a.label.parse().ok()) {
        *waiting = Some((r, news.iter().filter(|a| a.kind == AwardKind::Opened).map(|a| a.label.clone()).collect()));
    }
    let away = sim.0.soldier(me.0).is_some_and(|s| !s.alive);
    #[cfg(feature = "shop_ui")]
    let away = away || shop.0;
    if !away && let Some((r, opened)) = waiting.take() {
        for (e, ..) in &banners {
            commands.entity(e).despawn();
        }
        // A new title is a bigger step than a new number.
        let promoted = grade(r) > grade(r.saturating_sub(1));
        commands
            .spawn((
                RankUpBanner { age: 0.0, rank: r, opened: opened.clone() },
                Node { position_type: PositionType::Absolute, top: px(212), width: percent(100), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(2), ..default() },
                UiTransform::default(),
                GlobalZIndex(150),
            ))
            .with_children(|p| {
                p.spawn((ImageNode::new(art.grade(grade(r))), Node { width: px(60), height: px(60), margin: UiRect::bottom(px(3)), ..default() }));
                p.spawn((text(if promoted { "PROMOTED" } else { "RANK UP" }, 14.0, GOLD), LetterSpacing::Px(6.0)));
                p.spawn((text(title(r), 40.0, INK), LetterSpacing::Px(3.0)));
                p.spawn(caps(format!("RANK {r}"), 16.0, DIM));
                for name in opened {
                    p.spawn(caps(format!("NEW IN THE BARRACKS   {name}"), 13.0, GOLD));
                }
            });
    }
    for (e, mut banner, mut transform) in &mut banners {
        banner.age += time.delta_secs();
        if away {
            // Shown again after that, unless it was nearly over.
            if banner.age < 0.5 * RANK_UP_SECONDS {
                *waiting = Some((banner.rank, std::mem::take(&mut banner.opened)));
            }
            commands.entity(e).despawn();
            continue;
        }
        if banner.age > RANK_UP_SECONDS {
            commands.entity(e).despawn();
            continue;
        }
        // Pops in big, settles, then shrinks away at the end.
        let t = banner.age;
        let pop = 1.0 + 0.35 * (-t * 9.0).exp() * (t * 30.0).cos();
        let out = ((RANK_UP_SECONDS - t) / 0.3).clamp(0.0, 1.0);
        transform.scale = Vec2::splat(pop * (0.8 + 0.2 * out));
    }
}

/// The rank badge: the number on a plate whose colour climbs from steel to bronze, silver and gold.
pub fn rank_badge(rank: u16, size: f32) -> impl Bundle {
    let tier = match rank {
        0..5 => STEEL,
        5..10 => BRONZE,
        10..20 => SILVER,
        _ => GOLD,
    };
    (
        Node {
            min_width: px(size * 1.9),
            padding: UiRect::axes(px(size * 0.35), px(1)),
            border_radius: BorderRadius::all(px(3)),
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(tier.with_alpha(0.22)),
        children![text(rank.to_string(), size, tier)],
    )
}

/// Puts the local rank and look on the local soldier, for the scoreboard and the drawing. `net_client` sends them to the server.
fn share(profile: Res<Profile>, me: Res<LocalPlayer>, mut sim: ResMut<Sim>) {
    let r = rank(profile.xp).0 as u16;
    if sim.0.soldier(me.0).is_some_and(|s| s.rank != r || s.look != profile.look)
        && let Some(s) = sim.0.soldier_mut(me.0)
    {
        (s.rank, s.look) = (r, profile.look);
    }
}

/// What the player is close to, for the screen while dead: the next rank, the nearest daily goal,
/// and the next mastery level of the gun.
pub fn goals(profile: &Profile, gun: WeaponKind) -> String {
    let (r, into, need) = rank(profile.xp);
    let mut next = format!("{} XP TO RANK {}", need - into, r + 1);
    if let Some((_, name)) = profile.next_opening().filter(|n| n.0 == r + 1) {
        next += &format!("   OPENS {name}");
    }
    let mut lines = vec![next];
    let open = profile.daily().into_iter().filter(|g| !g.done());
    if let Some(g) = open.max_by(|a, b| a.share().total_cmp(&b.share())) {
        lines.push(format!("{}   {} / {}", g.name, g.have, g.target));
    }
    let (kills, level, target) = profile.mastery(gun);
    if let Some(target) = target {
        lines.push(format!("{}   {kills} / {target} KILLS TO MASTERY {}", gun.stats().name.to_uppercase(), ROMAN[level]));
    }
    lines.join("\n")
}
