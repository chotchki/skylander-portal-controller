//! Earlier reports near the hero (openspec AS.1310): the flag folder's
//! reports read into [`crate::flag_reports::Index`] on a thread of their
//! own, the ones near where the hero stands, and a badge under the join
//! corner's QR while any shows. `test-hooks` builds only, as the capture is.
//!
//! - The index is read at start, after each capture and after each answer
//!   or prompt closing; the frame only swaps in the one read.
//! - Near is the mirror's own read of the hero and the run's level, so it's
//!   the place a capture would record; with nobody on the portal, the place
//!   he last stood on that level.
//! - The badge: a flag mark, the count and the strongest look of those
//!   showing ([`crate::flag_reports::badge`]), at the corner's right edge
//!   under its QR, where it stays when the corner isn't up. Hidden under the
//!   note prompt, an intro and the level end's movie; it takes no focus and
//!   no input.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bevy::prelude::*;
use serde::Serialize;
use tracing::{info, warn};

use crate::flag_reports::{Cache, Index, Look, Near, Place, Report, Standing, badge, build_index};
use crate::mirror::TvMirror;
use crate::theme::{Role, Step};
use crate::tv_state::{Pen, Redrawn, TvAssets};

/// Over an alert (940), with the corner join code (960), under an intro
/// (1,000) and the note prompt (1,100).
pub(crate) const BADGE_Z: i32 = 970;

/// The badge's top, design px: under the corner's plate (32 down, 12 of
/// padding, the caption, 8, the 176 QR, 12) with a gap.
const BADGE_TOP: f32 = 288.0;

/// The badge's right edge: the corner's.
const BADGE_RIGHT: f32 = 32.0;

/// The flag folder's reports, read off the frame's thread, and the asks to
/// read them again.
#[derive(Resource, Clone)]
pub(crate) struct Reports {
    dir: PathBuf,
    claims: PathBuf,
    index: Arc<Mutex<Option<Arc<Index>>>>,
    cache: Arc<Mutex<Cache>>,
    building: Arc<AtomicBool>,
    dirty: Arc<AtomicBool>,
    /// Reads finished, and the last one's time, ms.
    pub(crate) built: Arc<AtomicUsize>,
    last_ms: Arc<Mutex<Option<f64>>>,
}

impl Reports {
    pub(crate) fn new(dir: PathBuf, claims: PathBuf) -> Self {
        Self {
            dir,
            claims,
            index: Default::default(),
            cache: Default::default(),
            building: Default::default(),
            dirty: Arc::new(AtomicBool::new(true)),
            built: Default::default(),
            last_ms: Default::default(),
        }
    }

    /// Reads the folder again once the read under way (if any) is done.
    pub(crate) fn rebuild(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }

    pub(crate) fn index(&self) -> Option<Arc<Index>> {
        self.index.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// A read of the folder, here and now, as the thread makes it.
    fn read(&self) {
        let t = Instant::now();
        let index = {
            let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            build_index(&self.dir, &self.claims, &mut cache)
        };
        let ms = t.elapsed().as_secs_f64() * 1e3;
        for s in &index.skipped {
            info!(folder = %s.folder, why = %s.why, "an earlier report skipped");
        }
        if index.bad_reviews > 0 {
            warn!(
                lines = index.bad_reviews,
                "reviews.jsonl lines that don't parse, skipped"
            );
        }
        if let Some(note) = &index.claims_note {
            info!(%note, "no claims on the earlier reports");
        }
        info!(
            reports = index.reports.len(),
            skipped = index.skipped.len(),
            answered = index.reviews.len(),
            claims = index.claims.claims.len(),
            ms = format!("{ms:.1}"),
            "earlier reports read"
        );
        *self.index.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(index));
        *self.last_ms.lock().unwrap_or_else(|e| e.into_inner()) = Some(ms);
        self.built.fetch_add(1, Ordering::Relaxed);
    }
}

/// One read at a time: a read asked for while one runs waits for it, so
/// the reads never race over the cache and the newest always lands last.
fn start_reads(reports: Res<Reports>) {
    if reports.building.load(Ordering::Acquire) || !reports.dirty.swap(false, Ordering::AcqRel) {
        return;
    }
    reports.building.store(true, Ordering::Release);
    let r = reports.clone();
    let spawned = std::thread::Builder::new()
        .name("flag-reports".into())
        .spawn(move || {
            r.read();
            r.building.store(false, Ordering::Release);
        });
    if let Err(e) = spawned {
        warn!(%e, "the earlier reports' reader didn't start");
        reports.building.store(false, Ordering::Release);
    }
}

/// One near report as the badge and the card take it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NearItem {
    pub report: Report,
    pub standing: Standing,
    pub distance: Option<f32>,
    /// The session's sentence and box, when it claims something.
    pub says: Option<String>,
    pub box_id: Option<String>,
}

/// The reports near the hero, worked out again only when he moves, the
/// level changes or a new read of the index lands.
#[derive(Resource, Debug, Default)]
pub(crate) struct NearNow {
    /// The level and the place they're near.
    pub level: Option<String>,
    pub at: Option<[f32; 3]>,
    /// The place is where he last stood (nobody on the portal now).
    pub last_stood: bool,
    pub items: Vec<NearItem>,
    pub badge: Option<(usize, Look)>,
    /// The index these came from, to read again only when it changes.
    from: Option<Arc<Index>>,
}

impl NearNow {
    /// The near reports but `except`, for a card: what [`Index::near`]
    /// gives at this place.
    pub(crate) fn items_except(&self, except: &str) -> Vec<NearItem> {
        self.items
            .iter()
            .filter(|i| i.report.folder != except)
            .cloned()
            .collect()
    }
}

/// Items for `near` out of `index`, its claims beside each.
pub(crate) fn items(index: &Index, near: &[Near]) -> Vec<NearItem> {
    near.iter()
        .map(|n| {
            let report = index.reports[n.at].clone();
            let claim = index.claims.claims.get(&report.folder);
            NearItem {
                standing: n.standing,
                distance: n.distance,
                says: claim.and_then(|c| c.says.clone()),
                box_id: claim.and_then(|c| c.box_id.clone()),
                report,
            }
        })
        .collect()
}

/// The near reports, from the mirror's own read of the level and the hero.
fn find_near(reports: Res<Reports>, mirror: Option<Res<TvMirror>>, mut now: ResMut<NearNow>) {
    let (level, hero) = match mirror.as_deref() {
        Some(m) => {
            let snap = m.0.lock().unwrap_or_else(|e| e.into_inner());
            (
                snap.run
                    .as_ref()
                    .map(|r| r.level.clone())
                    .or_else(|| snap.level.as_ref().and_then(|l| l.level.clone())),
                snap.hero.as_ref().and_then(|h| h.position),
            )
        }
        None => (None, None),
    };
    let index = reports.index();
    let same_level = level.is_some() && level == now.level;
    let (at, last_stood) = match hero {
        Some(p) => (Some(p), false),
        None if same_level => (now.at, now.at.is_some()),
        None => (None, false),
    };
    let moved = match (at, now.at) {
        (Some(a), Some(b)) => a.iter().zip(b).any(|(x, y)| (x - y).abs() > 0.1),
        (a, b) => a.is_some() != b.is_some(),
    };
    let fresh = match (&index, &now.from) {
        (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
        (a, b) => a.is_some() != b.is_some(),
    };
    if same_level && !moved && !fresh && now.last_stood == last_stood {
        return;
    }
    let (items, badge_now) = match (&index, &level) {
        (Some(index), Some(level)) => {
            let near = index.near(level, at, guac_server::http::BUILD_TOKEN, None);
            (items(index, &near), badge(&near))
        }
        _ => (Vec::new(), None),
    };
    *now = NearNow {
        level,
        at,
        last_stood,
        items,
        badge: badge_now,
        from: index,
    };
}

/// The badge's root, while drawn.
#[derive(Component, Debug)]
pub(crate) struct NearBadge;

/// What hides the badge this frame: the note prompt, an intro playing or
/// the level end's movie.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Hides<'w> {
    note: Option<Res<'w, crate::capture_note::NoteOpen>>,
    intro: Option<Res<'w, crate::intro::IntroQueue>>,
    movies: Option<Res<'w, crate::movies::Movies>>,
}

impl Hides<'_> {
    fn any(&self) -> bool {
        self.note.as_deref().is_some_and(|n| n.is_open())
            || self.intro.as_deref().is_some_and(|q| q.playing().is_some())
            || self
                .movies
                .as_deref()
                .is_some_and(crate::movies::Movies::holds)
    }
}

/// The badge spawned, drawn again when its count or look changes, and gone
/// when nothing near shows or something hides it.
fn show_badge(
    mut commands: Commands,
    now: Res<NearNow>,
    hides: Hides,
    (assets, theme): (Option<Res<TvAssets>>, Option<Res<crate::theme::TvTheme>>),
    mut shown: Local<Option<(Entity, usize, Look)>>,
    mut redrawn: MessageWriter<Redrawn>,
) {
    let want = now.badge.filter(|_| !hides.any());
    if shown.map(|(_, n, l)| (n, l)) == want {
        return;
    }
    if let Some((e, ..)) = shown.take()
        && let Ok(mut badge) = commands.get_entity(e)
    {
        badge.despawn();
    }
    if let (Some((count, look)), Some(assets), Some(theme)) = (want, assets, theme) {
        let pen = Pen::new(&assets, &theme);
        *shown = Some((spawn_badge(&mut commands, &pen, count, look), count, look));
    }
    redrawn.write(Redrawn::Alert);
}

/// What each look says, its plate and its ink: gold for check this (the
/// session says something changed), the TV's blue in a gold edge for open,
/// a dim plate and muted ink for one made on this build.
pub(crate) fn look_words(look: Look) -> &'static str {
    match look {
        Look::CheckThis => "Check this",
        Look::Open => "Reported before",
        Look::ReportedAlready => "Reported already",
    }
}

fn look_colours(pen: &Pen, look: Look) -> (Color, Color, Color) {
    let t = &pen.theme;
    let ink = t.shadow;
    match look {
        Look::CheckThis => (t.gold_bright, t.gold_shadow, ink),
        Look::Open => (t.panel[1], t.gold, t.role(Role::Primary)),
        Look::ReportedAlready => (
            t.shadow.with_alpha(0.85),
            t.gold_shadow,
            t.role(Role::Muted),
        ),
    }
}

/// The flag mark: a pole and a pennant, in `ink`.
pub(crate) fn flag_mark(parent: &mut ChildSpawnerCommands, ink: Color, size: f32) {
    parent
        .spawn(Node {
            width: px(size * 0.8),
            height: px(size),
            ..default()
        })
        .with_children(|m| {
            m.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(0),
                    width: px(size * 0.12),
                    height: px(size),
                    ..default()
                },
                BackgroundColor(ink),
            ));
            m.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(size * 0.12),
                    top: px(0),
                    width: px(size * 0.66),
                    height: px(size * 0.5),
                    border_radius: BorderRadius::right(px(size * 0.12)),
                    ..default()
                },
                BackgroundColor(ink),
            ));
        });
}

fn spawn_badge(commands: &mut Commands, pen: &Pen, count: usize, look: Look) -> Entity {
    let (plate, edge, ink) = look_colours(pen, look);
    commands
        .spawn((
            NearBadge,
            Node {
                position_type: PositionType::Absolute,
                top: px(BADGE_TOP),
                right: px(BADGE_RIGHT),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(14),
                padding: UiRect::axes(px(18), px(10)),
                border: UiRect::all(px(3)),
                border_radius: BorderRadius::all(px(16)),
                ..default()
            },
            BackgroundColor(plate),
            BorderColor::all(edge),
            GlobalZIndex(BADGE_Z),
            Pickable::IGNORE,
            Name::new("earlier reports near"),
        ))
        .with_children(|b| {
            flag_mark(b, ink, 40.0);
            b.spawn(pen.inked(&count.to_string(), Step::Md, ink, Justify::Center));
            b.spawn(pen.inked(look_words(look), Step::Body, ink, Justify::Left));
        })
        .id()
}

/// The near reports and the badge as `/api/_test/tv`'s `flag_near` reads
/// them, with the note prompt's card ([`crate::capture_note`]).
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize)]
pub struct NearShot {
    pub level: Option<String>,
    pub at: Option<[f32; 3]>,
    pub last_stood: bool,
    /// Those showing, and the strongest look; zero and none with none.
    pub count: usize,
    pub look: Option<&'static str>,
    /// Spawned this frame: something near shows and nothing hides it.
    pub drawn: bool,
    /// Every near report, as the card would page them.
    pub reports: Vec<NearReportShot>,
    pub card: Option<CardShot>,
    /// The index: reports read, folders skipped, answers and claims held,
    /// review lines that didn't parse, the claims file's note, the reads
    /// made and the last one's time.
    pub index: Option<IndexShot>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NearReportShot {
    pub folder: String,
    pub standing: &'static str,
    pub place: &'static str,
    pub distance: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IndexShot {
    pub reports: usize,
    pub skipped: usize,
    pub answered: usize,
    pub claims: usize,
    pub bad_reviews: usize,
    pub claims_note: Option<String>,
    pub reads: usize,
    pub last_ms: Option<f64>,
}

/// The card on the note prompt: the report shown, its page and the
/// answers given in this prompt, `[folder, "cleared" | "still"]`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CardShot {
    pub report: String,
    pub standing: &'static str,
    /// 1-based, of `of`.
    pub page: usize,
    pub of: usize,
    pub answers: Vec<(String, &'static str)>,
    /// The report's frame is on the card.
    pub frame: bool,
}

fn publish(
    reports: Res<Reports>,
    now: Res<NearNow>,
    badges: Query<&NearBadge>,
    note: Option<Res<crate::capture_note::NoteOpen>>,
    mut shot: ResMut<NearShot>,
) {
    let index = now.from.as_deref().map(|i| IndexShot {
        reports: i.reports.len(),
        skipped: i.skipped.len(),
        answered: i.reviews.len(),
        claims: i.claims.claims.len(),
        bad_reviews: i.bad_reviews,
        claims_note: i.claims_note.clone(),
        reads: reports.built.load(Ordering::Relaxed),
        last_ms: *reports.last_ms.lock().unwrap_or_else(|e| e.into_inner()),
    });
    let next = NearShot {
        level: now.level.clone(),
        at: now.at,
        last_stood: now.last_stood,
        count: now.badge.map_or(0, |b| b.0),
        look: now.badge.map(|b| b.1.name()),
        drawn: !badges.is_empty(),
        reports: now
            .items
            .iter()
            .map(|i| NearReportShot {
                folder: i.report.folder.clone(),
                standing: i.standing.name(),
                place: i.report.place.name(),
                distance: i.distance,
            })
            .collect(),
        card: note
            .as_deref()
            .and_then(crate::capture_note::NoteOpen::card_shot),
        index,
    };
    if *shot != next {
        *shot = next;
    }
}

/// Watches for what asks the index read again: a capture taken (the last
/// one's name moved) and the prompt closing (a save rewrote a note, a
/// cancel took a folder away).
fn ask_reads(
    reports: Res<Reports>,
    state: Option<Res<crate::flags::FlagState>>,
    note: Option<Res<crate::capture_note::NoteOpen>>,
    mut seen: Local<(Option<String>, bool)>,
) {
    let last = state.and_then(|s| s.last.as_ref().map(|l| l.name.clone()));
    let open = note.is_some_and(|n| n.is_open());
    if last != seen.0 || (seen.1 && !open) {
        reports.rebuild();
    }
    *seen = (last, open);
}

/// The reports near the hero, the badge and its mirror; [`crate::flags`]
/// adds it beside the note prompt.
pub(crate) struct NearPlugin(pub(crate) Reports);

impl Plugin for NearPlugin {
    fn build(&self, app: &mut App) {
        info!(
            dir = %self.0.dir.display(),
            claims = %self.0.claims.display(),
            "earlier reports shown near where they were taken"
        );
        app.insert_resource(self.0.clone())
            .init_resource::<NearNow>()
            .init_resource::<NearShot>()
            .add_message::<Redrawn>()
            .add_systems(First, start_reads)
            .add_systems(Update, (find_near, show_badge).chain())
            .add_systems(
                Last,
                (ask_reads, publish)
                    .chain()
                    .after(crate::flags::TakeFlags)
                    .after(crate::capture_note::NoteAnswered),
            );
    }
}

/// The place a report's frame stands for, as words for the card: the
/// hero's, the camera's guess or the level's.
pub(crate) fn place_words(place: &Place) -> &'static str {
    match place {
        Place::Hero(_) => "",
        Place::Camera(_) => " (nobody on the portal: placed by the camera)",
        Place::Level => " (nobody on the portal: anywhere on the level)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flag_reports::tests::capture_json;

    fn put(dir: &Path, name: &str, level: &str, at: [f32; 3], build: &str) {
        std::fs::create_dir_all(dir.join(name)).unwrap();
        std::fs::write(
            dir.join(name).join("capture.json"),
            capture_json(Some(level), Some(at), build, Some("a note")),
        )
        .unwrap();
    }

    /// The TV's side, headless: the mirror's hero walked into a report's
    /// reach and out of it, the near list and the badge's count and look
    /// following him; with nobody on the portal the place he last stood
    /// holds; another level holds none. The read runs on its own thread.
    #[test]
    fn a_hero_walked_into_reach_and_out_lights_the_badge_and_puts_it_out() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("flags");
        put(&dir, "a", "level_205", [10.0, 0.0, 0.0], "build-old");
        put(
            &dir,
            "b",
            "level_205",
            [14.0, 0.0, 0.0],
            guac_server::http::BUILD_TOKEN,
        );
        let mirror = TvMirror::default();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(mirror.clone())
            .add_plugins(NearPlugin(Reports::new(
                dir.clone(),
                tmp.path().join("claims.json"),
            )));
        let walk = |app: &mut App, level: &str, at: Option<[f32; 3]>| {
            {
                let mut s = mirror.0.lock().unwrap();
                s.level = Some(crate::level::LevelReport {
                    level: Some(level.into()),
                    ..Default::default()
                });
                s.hero = at.map(|p| crate::play::HeroReport {
                    position: Some(p),
                    ..Default::default()
                });
            }
            app.update();
            app.world().resource::<NearShot>().clone()
        };
        let until = Instant::now() + std::time::Duration::from_secs(5);
        while app.world().resource::<Reports>().index().is_none() && Instant::now() < until {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let s = walk(&mut app, "level_205", Some([-20.0, 0.0, 0.0]));
        assert_eq!((s.count, s.look), (0, None), "{s:?}");
        let s = walk(&mut app, "level_205", Some([3.0, 0.0, 0.0]));
        assert_eq!((s.count, s.look), (1, Some("open")), "7 m from a");
        let s = walk(&mut app, "level_205", Some([12.0, 0.0, 0.0]));
        assert_eq!((s.count, s.look), (2, Some("open")));
        assert_eq!(
            s.reports
                .iter()
                .map(|r| r.folder.as_str())
                .collect::<Vec<_>>(),
            ["a", "b"],
            "the one asking first"
        );
        let s = walk(&mut app, "level_205", Some([21.0, 0.0, 0.0]));
        assert_eq!((s.count, s.look), (1, Some("reported_already")));
        let s = walk(&mut app, "level_205", None);
        assert!(
            s.last_stood && s.count == 1,
            "nobody on: where he stood {s:?}"
        );
        let s = walk(&mut app, "level_205", Some([40.0, 0.0, 0.0]));
        assert_eq!(s.count, 0, "out of reach");
        let s = walk(&mut app, "level_201", None);
        assert_eq!((s.count, s.at), (0, None), "another level");
        assert!(s.index.unwrap().reports == 2);
    }
}
