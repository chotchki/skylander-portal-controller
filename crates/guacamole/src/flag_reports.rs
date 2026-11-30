//! Earlier playtest reports, read (openspec AS.1310): the capture folders
//! already in the flag folder, what chotchki answered about each and what
//! the session says about each, read into one [`Index`]; which of them are
//! near a place, and how each one shows. No Bevy here: [`crate::flag_near`]
//! builds the index off the frame's thread and draws it.
//!
//! - A report is one capture folder ([`crate::flags`]' `capture`). This
//!   module only reads them: nothing in a capture folder is ever written,
//!   moved or deleted by it.
//! - Its place is its level and where the hero stood ([`Place`]). A capture
//!   taken with nobody on the portal has no hero: its place is guessed from
//!   the follow camera, [`FOLLOW_GUESS_M`] along its look (35 of his 48
//!   captures with a hero have the camera on him, 1.3-5.5 m off its line:
//!   3.9-29.4 m from it, 26 of them 16-24, median 18.2). Neither: the report belongs to its level as a
//!   whole, never near on its own and listed last beside near ones.
//! - The hub's stages are one ship: a report on one stage is near on all
//!   four ([`place_key`]).
//! - His answers are `reviews.jsonl` in the flag folder, one JSON object a
//!   line, appended to and never rewritten; the latest line for a report
//!   wins and a line that doesn't parse is counted and skipped.
//! - The session's word is the claims file beside the flag folder, which
//!   the game only reads; missing or malformed is no claims.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

/// A report is near within this much, flat, m: his reports on 205 sit 5-8 m
/// apart where he went back to a spot, so a reach that holds one holds the
/// others of the spot too and the card pages through them.
pub(crate) const REACH_FLAT_M: f32 = 8.0;

/// And within this much up or down, m: a house's room on 205 sits about
/// 320 m under the yard it opens off, the hub's lower deck 35 m under its
/// top; a jump is under 4.
pub(crate) const REACH_UP_M: f32 = 4.0;

/// A capture with no hero on the portal puts its place this far along the
/// follow camera's look, m (the median of his captures with the camera on
/// the hero: 18.2).
pub(crate) const FOLLOW_GUESS_M: f32 = 18.0;

/// His answers, in the flag folder.
pub(crate) const REVIEWS_FILE: &str = "reviews.jsonl";

/// The session's claims, beside the flag folder, when `GUAC_FLAG_CLAIMS`
/// doesn't name one.
pub(crate) const CLAIMS_FILE: &str = "playtest-claims.json";

/// A report's place: where the hero stood, a guess off the follow camera,
/// or none but its level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Place {
    /// Where the hero stood.
    Hero([f32; 3]),
    /// Guessed from the follow camera (no hero on the portal).
    Camera([f32; 3]),
    /// Neither: its level as a whole.
    Level,
}

impl Place {
    fn at(&self) -> Option<[f32; 3]> {
        match self {
            Self::Hero(p) | Self::Camera(p) => Some(*p),
            Self::Level => None,
        }
    }

    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Hero(_) => "hero",
            Self::Camera(_) => "camera",
            Self::Level => "level",
        }
    }
}

/// One earlier report, as its folder holds it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Report {
    /// The capture's folder, by name.
    pub folder: String,
    /// The level it was taken on (the run's, else the loaded one's).
    pub level: String,
    pub place: Place,
    /// The build that took it (`capture.json`'s `build`).
    pub build: Option<String>,
    /// When, RFC 3339 UTC.
    pub taken: Option<String>,
    /// What he wrote: `capture.json`'s `note`, else `note.txt`'s lines.
    pub note: Option<String>,
}

/// What `capture.json` holds that a report needs; everything else in it
/// (the actors, the frame logs) is skipped unread.
#[derive(Deserialize)]
struct Head {
    taken: Option<String>,
    build: Option<String>,
    note: Option<String>,
    summary: Option<SummaryHead>,
    camera: Option<CameraHead>,
    tv: Option<TvHead>,
}

#[derive(Deserialize)]
struct SummaryHead {
    level: Option<String>,
    run_level: Option<String>,
    hero: Option<HeroHead>,
}

#[derive(Deserialize)]
struct HeroHead {
    position: Option<[f32; 3]>,
}

#[derive(Deserialize)]
struct CameraHead {
    which: Option<String>,
    eye: Option<[f32; 3]>,
    forward: Option<[f32; 3]>,
}

#[derive(Deserialize)]
struct TvHead {
    hero: Option<HeroHead>,
    run: Option<RunHead>,
    level: Option<LevelHead>,
}

#[derive(Deserialize)]
struct RunHead {
    level: Option<String>,
}

#[derive(Deserialize)]
struct LevelHead {
    level: Option<String>,
}

/// A capture folder's report, from its `capture.json` and its `note.txt`
/// if any; why not, when it can't be one (no JSON, no level).
pub(crate) fn read_report(
    folder: &str,
    json: &[u8],
    note_txt: Option<&str>,
) -> Result<Report, String> {
    let head: Head =
        serde_json::from_slice(json).map_err(|e| format!("capture.json doesn't parse: {e}"))?;
    let summary = head.summary.as_ref();
    let tv = head.tv.as_ref();
    let level = summary
        .and_then(|s| s.run_level.clone().or_else(|| s.level.clone()))
        .or_else(|| {
            tv.and_then(|t| t.run.as_ref())
                .and_then(|r| r.level.clone())
        })
        .or_else(|| {
            tv.and_then(|t| t.level.as_ref())
                .and_then(|l| l.level.clone())
        })
        .filter(|l| !l.is_empty())
        .ok_or("no level: taken off a level")?;
    let hero = summary
        .and_then(|s| s.hero.as_ref())
        .and_then(|h| h.position)
        .or_else(|| tv.and_then(|t| t.hero.as_ref()).and_then(|h| h.position))
        .filter(|p| p.iter().all(|v| v.is_finite()));
    let place = match hero {
        Some(p) => Place::Hero(p),
        None => match &head.camera {
            Some(CameraHead {
                which: Some(which),
                eye: Some(eye),
                forward: Some(f),
            }) if which == "follow" && eye.iter().chain(f).all(|v| v.is_finite()) => {
                Place::Camera(std::array::from_fn(|i| eye[i] + f[i] * FOLLOW_GUESS_M))
            }
            _ => Place::Level,
        },
    };
    let note = head
        .note
        .filter(|n| !n.trim().is_empty())
        .or_else(|| note_txt.and_then(notes_of));
    Ok(Report {
        folder: folder.to_owned(),
        level,
        place,
        build: head.build,
        taken: head.taken,
        note,
    })
}

/// `note.txt`'s notes without their `[time] ` stamps, one after another.
fn notes_of(text: &str) -> Option<String> {
    let notes: Vec<&str> = text
        .lines()
        .map(
            |l| match l.strip_prefix('[').and_then(|r| r.split_once("] ")) {
                Some((_, rest)) => rest,
                None => l,
            },
        )
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    (!notes.is_empty()).then(|| notes.join(" / "))
}

/// The level a place is kept under: the hub's stages are one ship
/// (`level_hub_2_stage_3` is `level_hub_2`), any other level its own.
pub(crate) fn place_key(level: &str) -> &str {
    if level.starts_with("level_hub")
        && let Some(i) = level.rfind("_stage_")
        && level[i + 7..].bytes().all(|b| b.is_ascii_digit())
        && level.len() > i + 7
    {
        return &level[..i];
    }
    level
}

/// His answer on an earlier report: fixed for good, or still wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Verdict {
    Cleared,
    Still,
}

impl Verdict {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Cleared => "cleared",
            Self::Still => "still",
        }
    }
}

/// One line of `reviews.jsonl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Review {
    /// The report's folder, by name.
    pub report: String,
    pub answer: Verdict,
    /// When, RFC 3339 UTC.
    pub at: String,
    /// The build answering (`guac_server::http::BUILD_TOKEN`).
    pub build: String,
    /// What answered: `pad`, `key` or `click`.
    pub source: String,
    /// The fresh capture this answer was given from, once it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture: Option<String>,
}

/// The latest answer for each report, and how many lines didn't parse.
pub(crate) fn read_reviews(text: &str) -> (HashMap<String, Review>, usize) {
    let mut latest = HashMap::new();
    let mut bad = 0;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match serde_json::from_str::<Review>(line) {
            Ok(r) => {
                latest.insert(r.report.clone(), r);
            }
            Err(_) => bad += 1,
        }
    }
    (latest, bad)
}

/// One review as its line (no line break).
pub(crate) fn review_line(review: &Review) -> String {
    serde_json::to_string(review).expect("a review serialises")
}

/// Appends `review` to `reviews.jsonl` in `flag_dir`, made if missing. A
/// last line left without its line break (a crash mid-write) gets one
/// first, so the new line never joins the broken one and is lost with it.
pub(crate) fn append_review(flag_dir: &Path, review: &Review) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(flag_dir.join(REVIEWS_FILE))?;
    let mut line = review_line(review);
    line.push('\n');
    if f.seek(SeekFrom::End(0))? > 0 {
        let mut last = [0u8];
        f.seek(SeekFrom::End(-1))?;
        f.read_exact(&mut last)?;
        if last[0] != b'\n' {
            line.insert(0, '\n');
        }
    }
    f.write_all(line.as_bytes())
}

/// What the session says a report has come to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ClaimState {
    /// A fix landed for it.
    Fixed,
    /// Something it names changed, short of a fix.
    Changed,
    /// Read as the original game's own behaviour.
    Original,
    /// Still open.
    Open,
}

/// The session's word on one report, by its folder: what it came to, from
/// which build, in a sentence, under which box.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct Claim {
    pub state: ClaimState,
    /// The first build that carries it; none for every build.
    #[serde(default)]
    pub build: Option<String>,
    /// One sentence, for the card.
    #[serde(default)]
    pub says: Option<String>,
    /// The openspec box.
    #[serde(default, rename = "box")]
    pub box_id: Option<String>,
}

/// The claims file: the builds handed over, oldest first, and the claims by
/// report folder.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub(crate) struct Claims {
    #[serde(default)]
    pub builds: Vec<String>,
    #[serde(default)]
    pub claims: HashMap<String, Claim>,
}

/// The claims file's text as claims; why not, when it doesn't parse.
pub(crate) fn read_claims(text: &str) -> Result<Claims, String> {
    if text.trim().is_empty() {
        return Ok(Claims::default());
    }
    serde_json::from_str(text).map_err(|e| e.to_string())
}

impl Claims {
    /// Whether `this` build carries what the claim's build does: the claim
    /// names no build, or `this` is that build or later in [`Self::builds`].
    /// A build the list doesn't hold (a lane's, a dev build) is taken as
    /// carrying it, so a claim is shown rather than lost.
    pub(crate) fn carried(&self, claim: &Claim, this: &str) -> bool {
        let Some(build) = claim.build.as_deref() else {
            return true;
        };
        let at = |b: &str| self.builds.iter().position(|x| x == b);
        match (at(build), at(this)) {
            (Some(claim), Some(this)) => claim <= this,
            _ => true,
        }
    }
}

/// How an earlier report shows near where it was taken, weakest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Look {
    /// Made on this build: shown so it isn't made twice, asking nothing.
    ReportedAlready,
    /// No claim, or a claim of open, or a fix this build doesn't carry.
    Open,
    /// The session says it's fixed, changed or the game's own, on a build
    /// this one carries.
    CheckThis,
}

impl Look {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::CheckThis => "check_this",
            Self::Open => "open",
            Self::ReportedAlready => "reported_already",
        }
    }

    /// The report asks him for an answer.
    pub(crate) fn asks(self) -> bool {
        self != Self::ReportedAlready
    }
}

/// Whether a report is hidden, kept quiet or shown on this build, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    /// Answered cleared, on any build: gone.
    Cleared,
    /// Answered still on this build: kept quiet for its runs.
    Quiet,
    Shows(Look),
}

impl Standing {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Cleared => "cleared",
            Self::Quiet => "quiet",
            Self::Shows(l) => l.name(),
        }
    }
}

/// The rules, in order: a cleared answer hides it; a still answer given on
/// this build quiets it; one made on this build shows as reported already;
/// a claim this build carries of fixed, changed or original asks him to
/// check it; anything else is open.
pub(crate) fn standing(
    report: &Report,
    review: Option<&Review>,
    claims: &Claims,
    this: &str,
) -> Standing {
    match review {
        Some(r) if r.answer == Verdict::Cleared => return Standing::Cleared,
        Some(r) if r.answer == Verdict::Still && r.build == this => return Standing::Quiet,
        _ => {}
    }
    if report.build.as_deref() == Some(this) {
        return Standing::Shows(Look::ReportedAlready);
    }
    match claims.claims.get(&report.folder) {
        Some(c) if c.state != ClaimState::Open && claims.carried(c, this) => {
            Standing::Shows(Look::CheckThis)
        }
        _ => Standing::Shows(Look::Open),
    }
}

/// A folder that isn't a report, and why.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Skipped {
    pub folder: String,
    pub why: String,
}

/// Every report in a flag folder with his answers and the session's
/// claims.
#[derive(Debug, Clone, Default)]
pub(crate) struct Index {
    pub reports: Vec<Report>,
    pub skipped: Vec<Skipped>,
    pub reviews: HashMap<String, Review>,
    /// `reviews.jsonl`'s lines that didn't parse.
    pub bad_reviews: usize,
    pub claims: Claims,
    /// Why there are no claims, when the file is missing or malformed.
    pub claims_note: Option<String>,
}

/// One report near a place, for the badge and the card.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Near {
    /// Into [`Index::reports`].
    pub at: usize,
    pub standing: Standing,
    /// From the place, flat, m; none for a report of the level as a whole.
    pub distance: Option<f32>,
}

impl Index {
    /// The reports near `at` on `level`, but `except` (the capture just
    /// taken) and cleared ones: those asking an answer first, then this
    /// build's own, then those quiet, each nearest first; a report of the
    /// level as a whole after them, and only when one is near by place.
    pub(crate) fn near(
        &self,
        level: &str,
        at: Option<[f32; 3]>,
        this: &str,
        except: Option<&str>,
    ) -> Vec<Near> {
        let key = place_key(level);
        let mut placed = Vec::new();
        let mut whole = Vec::new();
        for (i, r) in self.reports.iter().enumerate() {
            if place_key(&r.level) != key || Some(r.folder.as_str()) == except {
                continue;
            }
            let standing = standing(r, self.reviews.get(&r.folder), &self.claims, this);
            if standing == Standing::Cleared {
                continue;
            }
            match (r.place.at(), at) {
                (Some(p), Some(q)) => {
                    let flat = ((p[0] - q[0]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
                    if flat <= REACH_FLAT_M && (p[1] - q[1]).abs() <= REACH_UP_M {
                        placed.push(Near {
                            at: i,
                            standing,
                            distance: Some(flat),
                        });
                    }
                }
                (None, _) => whole.push(Near {
                    at: i,
                    standing,
                    distance: None,
                }),
                (Some(_), None) => {}
            }
        }
        if placed.is_empty() {
            return placed;
        }
        let rank = |s: Standing| match s {
            Standing::Shows(l) if l.asks() => 0,
            Standing::Shows(_) => 1,
            _ => 2,
        };
        let by = |a: &Near, b: &Near| {
            rank(a.standing)
                .cmp(&rank(b.standing))
                .then(
                    a.distance
                        .unwrap_or(f32::INFINITY)
                        .total_cmp(&b.distance.unwrap_or(f32::INFINITY)),
                )
                .then(a.at.cmp(&b.at))
        };
        placed.sort_by(by);
        whole.sort_by(by);
        placed.extend(whole);
        placed
    }
}

/// The badge over a list of near reports: how many show and the strongest
/// look among them; none when none shows (quiet ones light nothing).
pub(crate) fn badge(near: &[Near]) -> Option<(usize, Look)> {
    let looks: Vec<Look> = near
        .iter()
        .filter_map(|n| match n.standing {
            Standing::Shows(l) => Some(l),
            _ => None,
        })
        .collect();
    looks.iter().max().map(|l| (looks.len(), *l))
}

/// What the reader keeps between builds of the index: each folder's report
/// by its files' times and sizes, so a rebuild after a capture reads the one
/// new folder and not every `capture.json` again.
#[derive(Debug, Default)]
pub(crate) struct Cache {
    folders: HashMap<String, (Stamp, Result<Report, String>)>,
}

/// A folder's `capture.json` and `note.txt`, by modified time and length.
type Stamp = [Option<(SystemTime, u64)>; 2];

fn stamp_of(path: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// The claims file: `GUAC_FLAG_CLAIMS` when set, else [`CLAIMS_FILE`]
/// beside the flag folder.
pub(crate) fn claims_path(asked: Option<&str>, flag_dir: &Path) -> PathBuf {
    match asked.filter(|a| !a.is_empty()) {
        Some(a) => PathBuf::from(a),
        None => flag_dir.parent().unwrap_or(flag_dir).join(CLAIMS_FILE),
    }
}

/// Reads the flag folder whole: every folder in it a report or skipped
/// with its reason (a file beside them, `reviews.jsonl` among them, is no
/// report and isn't listed), the reviews and the claims. Reads only.
pub(crate) fn build_index(flag_dir: &Path, claims: &Path, cache: &mut Cache) -> Index {
    let mut index = Index::default();
    let mut names: Vec<String> = match std::fs::read_dir(flag_dir) {
        Ok(d) => d
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| e.file_name().into_string().ok())
            .collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    let mut kept = HashMap::new();
    for name in names {
        let folder = flag_dir.join(&name);
        let (json, note) = (folder.join("capture.json"), folder.join("note.txt"));
        let stamp = [stamp_of(&json), stamp_of(&note)];
        let read = match cache.folders.remove(&name) {
            Some((s, read)) if s == stamp => read,
            _ if stamp[0].is_none() => Err("no capture.json".to_owned()),
            _ => match std::fs::read(&json) {
                Ok(bytes) => {
                    let note = std::fs::read_to_string(&note).ok();
                    read_report(&name, &bytes, note.as_deref())
                }
                Err(e) => Err(format!("capture.json unread: {e}")),
            },
        };
        match &read {
            Ok(r) => index.reports.push(r.clone()),
            Err(why) => index.skipped.push(Skipped {
                folder: name.clone(),
                why: why.clone(),
            }),
        }
        kept.insert(name, (stamp, read));
    }
    cache.folders = kept;
    // Bytes, not text: a stray byte that isn't UTF-8 spoils its own line
    // (counted as one that doesn't parse), never every answer in the file.
    let reviews = std::fs::read(flag_dir.join(REVIEWS_FILE)).unwrap_or_default();
    (index.reviews, index.bad_reviews) = read_reviews(&String::from_utf8_lossy(&reviews));
    match std::fs::read_to_string(claims) {
        Ok(text) => match read_claims(&text) {
            Ok(c) => index.claims = c,
            Err(e) => index.claims_note = Some(format!("{} doesn't parse: {e}", claims.display())),
        },
        Err(e) => index.claims_note = Some(format!("{}: {e}", claims.display())),
    }
    index
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A `capture.json` as today's capture writes it, with only what the
    /// reader looks at filled and a filler for the rest.
    pub(crate) fn capture_json(
        level: Option<&str>,
        hero: Option<[f32; 3]>,
        build: &str,
        note: Option<&str>,
    ) -> String {
        serde_json::json!({
            "taken": "2026-11-29T20:00:00.000Z",
            "taken_unix_ms": 1u64,
            "source": "pad",
            "build": build,
            "note": note,
            "summary": {
                "screen": "Portal",
                "level": level,
                "run_level": level,
                "hero": hero.map(|p| serde_json::json!({"position": p, "slot": 0})),
            },
            "camera": {"which": "follow", "eye": [0.0, 10.0, 0.0], "forward": [0.0, 0.0, -1.0], "up": [0.0, 1.0, 0.0]},
            "actors": [{"name": "x", "at": [1.0, 2.0, 3.0]}],
            "tv": {"screen": "Portal", "hero": hero.map(|p| serde_json::json!({"position": p}))},
        })
        .to_string()
    }

    fn report(folder: &str, level: &str, p: [f32; 3], build: &str) -> Report {
        Report {
            folder: folder.into(),
            level: level.into(),
            place: Place::Hero(p),
            build: Some(build.into()),
            taken: None,
            note: None,
        }
    }

    fn review(report: &str, answer: Verdict, build: &str) -> Review {
        Review {
            report: report.into(),
            answer,
            at: "2026-11-29T21:00:00.000Z".into(),
            build: build.into(),
            source: "pad".into(),
            capture: None,
        }
    }

    /// A key from the environment, else from the repo's `.env.dev`.
    fn env_or_dotenv(key: &str) -> Option<String> {
        if let Ok(v) = std::env::var(key) {
            return Some(v);
        }
        let dotenv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.env.dev");
        let text = std::fs::read_to_string(dotenv).ok()?;
        text.lines().find_map(|line| {
            let (k, v) = line.trim().split_once('=')?;
            (k.trim() == key).then(|| v.trim().trim_matches('"').to_owned())
        })
    }

    /// His real flag folder (`GUAC_FLAG_DIR`, else `playtest-flags` beside
    /// `GUAC_EXTRACT_DIR`, as the TV finds it), read only: every folder in
    /// it placed or skipped with a reason, none lost, and the read timed.
    /// `GUAC_FLAG_TABLE` names a file for the table (folder, level, place,
    /// build, has-note). With neither key it says so and passes.
    #[test]
    #[ignore = "reads the playtest flag folder outside the tree"]
    fn his_reports_each_read_placed_or_skipped() {
        let dir = match env_or_dotenv("GUAC_FLAG_DIR").filter(|d| !d.is_empty()) {
            Some(d) => PathBuf::from(d),
            None => match env_or_dotenv("GUAC_EXTRACT_DIR") {
                Some(x) => Path::new(&x).parent().unwrap().join("playtest-flags"),
                None => {
                    eprintln!("no GUAC_FLAG_DIR or GUAC_EXTRACT_DIR: nothing to read");
                    return;
                }
            },
        };
        if !dir.is_dir() {
            eprintln!("{} isn't a folder: nothing to read", dir.display());
            return;
        }
        let folders = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .count();
        let t = std::time::Instant::now();
        let index = build_index(
            &dir,
            &dir.join("no-claims-here.json"),
            &mut Cache::default(),
        );
        let ms = t.elapsed().as_secs_f64() * 1e3;
        assert_eq!(
            index.reports.len() + index.skipped.len(),
            folders,
            "every folder accounted for"
        );
        let mut table = String::from("folder\tlevel\tplace\tx\ty\tz\tbuild\thas_note\n");
        for r in &index.reports {
            let at = match r.place {
                Place::Hero(p) | Place::Camera(p) => {
                    format!("{:.2}\t{:.2}\t{:.2}", p[0], p[1], p[2])
                }
                Place::Level => "\t\t".into(),
            };
            table += &format!(
                "{}\t{}\t{}\t{at}\t{}\t{}\n",
                r.folder,
                r.level,
                r.place.name(),
                r.build.as_deref().unwrap_or("-"),
                r.note.is_some()
            );
        }
        for s in &index.skipped {
            table += &format!("{}\tskipped: {}\n", s.folder, s.why);
        }
        if let Some(out) = std::env::var_os("GUAC_FLAG_TABLE") {
            std::fs::write(out, &table).unwrap();
        }
        eprintln!(
            "{folders} folders: {} reports, {} skipped, read in {ms:.1} ms\n{table}",
            index.reports.len(),
            index.skipped.len()
        );
    }

    /// The read timed over `GUAC_FLAG_SYNTH` synthetic reports (500 by
    /// default), each `capture.json` padded with actors to about 600 KB as
    /// his are, cold and then again with nothing changed.
    #[test]
    #[ignore = "writes about 300 MB of synthetic captures to the temp dir"]
    fn the_read_over_five_hundred_synthetic_reports() {
        let n: usize = std::env::var("GUAC_FLAG_SYNTH")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(500);
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("flags");
        let actors: Vec<serde_json::Value> = (0..2600)
            .map(|i| serde_json::json!({"handle": i, "name": format!("actor_{i}"), "at": [1.5, 2.5, 3.5], "clips": [{"slot": 1, "time": 0.25}], "state": "awake"}))
            .collect();
        for i in 0..n {
            let mut j: serde_json::Value = serde_json::from_str(&capture_json(
                Some("level_205"),
                Some([i as f32, 0.0, 0.0]),
                "build-old",
                Some("a note"),
            ))
            .unwrap();
            j["actors"] = serde_json::json!(actors);
            let f = dir.join(format!("2026-11-29T00-00-{i:05}Z-pad"));
            std::fs::create_dir_all(&f).unwrap();
            std::fs::write(
                f.join("capture.json"),
                serde_json::to_vec_pretty(&j).unwrap(),
            )
            .unwrap();
        }
        let bytes = std::fs::metadata(dir.join("2026-11-29T00-00-00000Z-pad/capture.json"))
            .unwrap()
            .len();
        let mut cache = Cache::default();
        let t = std::time::Instant::now();
        let index = build_index(&dir, &tmp.path().join("c.json"), &mut cache);
        let cold = t.elapsed().as_secs_f64() * 1e3;
        assert_eq!(index.reports.len(), n);
        let t = std::time::Instant::now();
        build_index(&dir, &tmp.path().join("c.json"), &mut cache);
        let warm = t.elapsed().as_secs_f64() * 1e3;
        let t = std::time::Instant::now();
        let near = index.near("level_205", Some([250.0, 0.0, 0.0]), "b", None);
        let pick = t.elapsed().as_secs_f64() * 1e6;
        eprintln!(
            "{n} reports of {bytes} bytes: read cold {cold:.0} ms, again {warm:.1} ms; near {} in {pick:.0} us",
            near.len()
        );
    }

    /// A capture's level and hero, today's fields and the oldest's (no
    /// `run_level`, the hero only in `tv`); a note from `capture.json`
    /// first, else `note.txt` without its stamps.
    #[test]
    fn a_capture_reads_as_its_level_place_and_note() {
        let r = read_report(
            "f",
            capture_json(
                Some("level_205"),
                Some([1.0, 2.0, 3.0]),
                "build-a",
                Some("a gate"),
            )
            .as_bytes(),
            Some("[2026-11-29T20:00:01.000Z] other"),
        )
        .unwrap();
        assert_eq!(r.level, "level_205");
        assert_eq!(r.place, Place::Hero([1.0, 2.0, 3.0]));
        assert_eq!(r.build.as_deref(), Some("build-a"));
        assert_eq!(r.note.as_deref(), Some("a gate"));
        let old = serde_json::json!({
            "build": "build-o",
            "summary": {"level": "level_201", "hero": null},
            "tv": {"hero": {"position": [4.0, 5.0, 6.0]}},
        })
        .to_string();
        let r = read_report(
            "o",
            old.as_bytes(),
            Some("[2026-11-20T00:00:00.000Z] one\n[2026-11-20T00:00:09.000Z] two\n"),
        )
        .unwrap();
        assert_eq!(
            (r.level.as_str(), r.place),
            ("level_201", Place::Hero([4.0, 5.0, 6.0]))
        );
        assert_eq!(r.note.as_deref(), Some("one / two"));
        let only_tv = serde_json::json!({"tv": {"run": {"level": "level_208"}}}).to_string();
        assert_eq!(
            read_report("t", only_tv.as_bytes(), None).unwrap().level,
            "level_208"
        );
    }

    /// No hero: the follow camera's look, [`FOLLOW_GUESS_M`] on; a camera
    /// that isn't the follow one, or none, leaves the level as a whole. No
    /// level, or JSON that doesn't parse, is no report, with its reason.
    #[test]
    fn a_capture_with_no_hero_is_placed_by_the_camera_or_its_level() {
        let r = read_report(
            "n",
            capture_json(Some("level_205"), None, "b", None).as_bytes(),
            None,
        )
        .unwrap();
        assert_eq!(r.place, Place::Camera([0.0, 10.0, -FOLLOW_GUESS_M]));
        let level_cam = serde_json::json!({
            "summary": {"run_level": "level_205"},
            "camera": {"which": "level", "eye": [0.0, 0.0, 0.0], "forward": [1.0, 0.0, 0.0]},
        })
        .to_string();
        assert_eq!(
            read_report("l", level_cam.as_bytes(), None).unwrap().place,
            Place::Level
        );
        let none = serde_json::json!({"summary": {"run_level": "level_205"}}).to_string();
        assert_eq!(
            read_report("l", none.as_bytes(), None).unwrap().place,
            Place::Level
        );
        let off = capture_json(None, Some([0.0; 3]), "b", None);
        assert!(
            read_report("x", off.as_bytes(), None)
                .unwrap_err()
                .contains("no level")
        );
        assert!(
            read_report("x", b"{\"summary\":", None)
                .unwrap_err()
                .contains("parse")
        );
        assert!(read_report("x", b"[]", None).is_err());
    }

    #[test]
    fn the_hubs_stages_are_one_place() {
        assert_eq!(place_key("level_hub_2_stage_1"), "level_hub_2");
        assert_eq!(place_key("level_hub_2_stage_4"), "level_hub_2");
        assert_eq!(place_key("level_205_piratecards"), "level_205_piratecards");
        assert_eq!(place_key("level_hub_2_stage_"), "level_hub_2_stage_");
        assert_eq!(place_key("level_201_stage_1"), "level_201_stage_1");
    }

    /// The near rule: the same level (a hub stage any stage), within 8 m
    /// flat and 4 m up or down; a room under the yard isn't; cleared ones
    /// and the capture just taken never; the ones asking first, then this
    /// build's own, then quiet ones, each nearest first; a report of the
    /// level as a whole last, and only beside one near by place.
    #[test]
    fn near_is_the_same_level_within_reach() {
        let this = "build-now";
        let mut index = Index {
            reports: vec![
                report("a", "level_205", [0.0, 0.0, 7.9], "build-old"),
                report("b", "level_205", [3.0, 3.9, 0.0], "build-old"),
                report("c", "level_205", [8.1, 0.0, 0.0], "build-old"),
                report("d", "level_205", [0.0, -4.1, 0.0], "build-old"),
                report("e", "level_205", [1.0, 0.0, 0.0], this),
                report("f", "level_201", [0.0, 0.0, 0.0], "build-old"),
                report("g", "level_205", [0.5, 0.0, 0.0], "build-old"),
                report("h", "level_205", [2.0, 0.0, 0.0], "build-old"),
                Report {
                    place: Place::Level,
                    ..report("w", "level_205", [0.0; 3], "build-old")
                },
            ],
            ..Default::default()
        };
        index
            .reviews
            .insert("g".into(), review("g", Verdict::Cleared, "build-x"));
        index
            .reviews
            .insert("h".into(), review("h", Verdict::Still, this));
        fn names_in(index: &Index, n: &[Near]) -> Vec<String> {
            n.iter()
                .map(|n| index.reports[n.at].folder.clone())
                .collect()
        }
        let names = |n: &[Near]| names_in(&index, n);
        let near = index.near("level_205", Some([0.0, 0.0, 0.0]), this, None);
        assert_eq!(names(&near), ["b", "a", "e", "h", "w"]);
        assert_eq!(near[0].distance, Some(3.0));
        assert_eq!(near[2].standing, Standing::Shows(Look::ReportedAlready));
        assert_eq!(near[3].standing, Standing::Quiet);
        assert_eq!(near[4].distance, None);
        assert_eq!(
            names(&index.near("level_205", Some([0.0; 3]), this, Some("b"))),
            ["a", "e", "h", "w"]
        );
        assert!(
            index
                .near("level_205", Some([100.0, 0.0, 0.0]), this, None)
                .is_empty()
        );
        assert!(
            index.near("level_205", None, this, None).is_empty(),
            "nowhere"
        );
        assert_eq!(
            names(&index.near("level_201", Some([0.0; 3]), this, None)),
            ["f"]
        );
        index
            .reports
            .push(report("s1", "level_hub_2_stage_1", [0.0; 3], "build-old"));
        assert_eq!(
            names_in(
                &index,
                &index.near("level_hub_2_stage_3", Some([1.0, 0.0, 1.0]), this, None)
            ),
            ["s1"]
        );
    }

    /// The looks, each way: no claim open; fixed, changed and original on a
    /// build this one carries ask him to check; on a later build, open; a
    /// claim of open is open; this build's own is reported already, claim or
    /// not; cleared on any build hides it; still on this build quiets it and
    /// on another lights it again.
    #[test]
    fn each_report_stands_by_its_answer_its_build_and_its_claim() {
        let r = report("r", "level_205", [0.0; 3], "build-1");
        let mut claims = Claims {
            builds: vec!["build-1".into(), "build-2".into(), "build-3".into()],
            ..Default::default()
        };
        let s = |claims: &Claims, review: Option<&Review>, this: &str| {
            standing(&r, review, claims, this)
        };
        assert_eq!(s(&claims, None, "build-2"), Standing::Shows(Look::Open));
        for state in [ClaimState::Fixed, ClaimState::Changed, ClaimState::Original] {
            claims.claims.insert(
                "r".into(),
                Claim {
                    state,
                    build: Some("build-2".into()),
                    says: None,
                    box_id: None,
                },
            );
            assert_eq!(
                s(&claims, None, "build-2"),
                Standing::Shows(Look::CheckThis),
                "{state:?}"
            );
            assert_eq!(
                s(&claims, None, "build-3"),
                Standing::Shows(Look::CheckThis)
            );
            assert_eq!(
                s(&claims, None, "e2e-test"),
                Standing::Shows(Look::CheckThis),
                "a lane's build"
            );
            assert_eq!(
                s(&claims, None, "build-1"),
                Standing::Shows(Look::ReportedAlready)
            );
        }
        let early = Claims {
            builds: vec!["build-0".into(), "build-2".into(), "build-3".into()],
            ..claims.clone()
        };
        assert_eq!(
            standing(
                &report("r", "l", [0.0; 3], "build-x"),
                None,
                &early,
                "build-0"
            ),
            Standing::Shows(Look::Open),
            "a fix this build doesn't carry"
        );
        // A claim naming a build the list doesn't hold (the session forgot
        // to add it) is carried by every build, as a build the list doesn't
        // hold carries every claim.
        let missing = Claims {
            builds: vec!["build-1".into(), "build-2".into()],
            ..claims.clone()
        };
        assert_eq!(
            s(&missing, None, "build-2"),
            Standing::Shows(Look::CheckThis),
            "the claim's build missing from the list"
        );
        assert_eq!(
            s(&missing, None, "build-3"),
            Standing::Shows(Look::CheckThis),
            "this build missing from the list"
        );
        claims.claims.get_mut("r").unwrap().state = ClaimState::Open;
        assert_eq!(s(&claims, None, "build-3"), Standing::Shows(Look::Open));
        claims.claims.get_mut("r").unwrap().state = ClaimState::Fixed;
        claims.claims.get_mut("r").unwrap().build = None;
        assert_eq!(
            s(&claims, None, "build-3"),
            Standing::Shows(Look::CheckThis),
            "no build: every one"
        );
        let cleared = review("r", Verdict::Cleared, "build-2");
        assert_eq!(s(&claims, Some(&cleared), "build-3"), Standing::Cleared);
        assert_eq!(s(&claims, Some(&cleared), "build-1"), Standing::Cleared);
        let still = review("r", Verdict::Still, "build-3");
        assert_eq!(s(&claims, Some(&still), "build-3"), Standing::Quiet);
        assert_eq!(
            s(&claims, Some(&still), "build-4"),
            Standing::Shows(Look::CheckThis)
        );
    }

    /// The badge: the count of those showing and the strongest look; quiet
    /// ones count for nothing.
    #[test]
    fn the_badge_is_the_strongest_look_and_the_count() {
        let n = |standing| Near {
            at: 0,
            standing,
            distance: Some(1.0),
        };
        assert_eq!(badge(&[]), None);
        assert_eq!(badge(&[n(Standing::Quiet)]), None);
        assert_eq!(
            badge(&[
                n(Standing::Shows(Look::ReportedAlready)),
                n(Standing::Quiet)
            ]),
            Some((1, Look::ReportedAlready))
        );
        assert_eq!(
            badge(&[
                n(Standing::Shows(Look::ReportedAlready)),
                n(Standing::Shows(Look::CheckThis)),
                n(Standing::Shows(Look::Open)),
            ]),
            Some((3, Look::CheckThis))
        );
        assert_eq!(
            badge(&[
                n(Standing::Shows(Look::Open)),
                n(Standing::Shows(Look::ReportedAlready))
            ]),
            Some((2, Look::Open))
        );
    }

    /// The latest line for a report wins; a line that doesn't parse is
    /// counted and skipped; a written line reads back.
    #[test]
    fn the_latest_review_wins_and_a_bad_line_is_counted() {
        let a = review("r", Verdict::Still, "b1");
        let b = Review {
            capture: Some("fresh".into()),
            ..review("r", Verdict::Cleared, "b2")
        };
        let text = format!(
            "{}\nnot json\n{{\"report\":\"r\"}}\n\n{}\n{}\n",
            review_line(&a),
            review_line(&b),
            review_line(&review("q", Verdict::Still, "b1"))
        );
        let (latest, bad) = read_reviews(&text);
        assert_eq!(bad, 2);
        assert_eq!(latest.len(), 2);
        assert_eq!(latest["r"], b);
        assert!(!review_line(&a).contains("capture"), "no capture, no key");
        let tmp = tempfile::tempdir().unwrap();
        append_review(tmp.path(), &a).unwrap();
        append_review(tmp.path(), &b).unwrap();
        let (latest, bad) =
            read_reviews(&std::fs::read_to_string(tmp.path().join(REVIEWS_FILE)).unwrap());
        assert_eq!((latest["r"].answer, bad), (Verdict::Cleared, 0));
    }

    /// The claims file as the dev-env doc gives it; empty is none; anything
    /// else that doesn't parse says why. `GUAC_FLAG_CLAIMS` wins, else beside
    /// the flag folder.
    #[test]
    fn the_claims_file_reads_as_documented() {
        let text = r#"{
          "builds": ["build-1f6a0d3", "build-abc1234"],
          "claims": {
            "2026-11-29T20-26-40.587Z-pad": {
              "state": "fixed", "build": "build-abc1234",
              "says": "The gate's edge drawn whole.", "box": "AS.1312"
            },
            "x": {"state": "open"}
          }
        }"#;
        let c = read_claims(text).unwrap();
        assert_eq!(c.builds.len(), 2);
        let claim = &c.claims["2026-11-29T20-26-40.587Z-pad"];
        assert_eq!(claim.state, ClaimState::Fixed);
        assert_eq!(claim.box_id.as_deref(), Some("AS.1312"));
        assert_eq!(c.claims["x"].build, None);
        assert_eq!(read_claims("  \n").unwrap(), Claims::default());
        assert!(read_claims("{\"claims\": {\"x\": {\"state\": \"done\"}}}").is_err());
        assert!(read_claims("[").is_err());
        let dir = Path::new("/r/playtest-flags");
        assert_eq!(claims_path(None, dir), Path::new("/r/playtest-claims.json"));
        assert_eq!(
            claims_path(Some(""), dir),
            Path::new("/r/playtest-claims.json")
        );
        assert_eq!(claims_path(Some("/c.json"), dir), Path::new("/c.json"));
    }

    /// The folder read whole: each capture folder a report, one with no
    /// JSON or a bad one skipped with its reason, a file beside them no
    /// report; reviews and claims read, a missing claims file a note; a
    /// rebuild reads a folder again only when its files changed, and reads
    /// no folder that's gone.
    #[test]
    fn the_folder_reads_whole_and_a_rebuild_reads_only_what_changed() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("flags");
        let put = |name: &str, json: &str| {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join("capture.json"), json).unwrap();
        };
        put(
            "a",
            &capture_json(Some("level_205"), Some([0.0; 3]), "b1", Some("one")),
        );
        put("bad", "{");
        std::fs::create_dir_all(dir.join("empty")).unwrap();
        std::fs::write(dir.join(REVIEWS_FILE), "nope\n").unwrap();
        let claims = tmp.path().join(CLAIMS_FILE);
        let mut cache = Cache::default();
        let index = build_index(&dir, &claims, &mut cache);
        assert_eq!(index.reports.len(), 1);
        assert_eq!(
            index
                .skipped
                .iter()
                .map(|s| s.folder.as_str())
                .collect::<Vec<_>>(),
            ["bad", "empty"]
        );
        assert!(index.skipped[1].why.contains("no capture.json"));
        assert_eq!(index.bad_reviews, 1);
        assert!(index.claims_note.is_some(), "no claims file");
        std::fs::write(&claims, "{oops").unwrap();
        let index = build_index(&dir, &claims, &mut cache);
        assert!(
            index
                .claims_note
                .as_deref()
                .unwrap()
                .contains("doesn't parse")
        );
        // The cache answers for an unchanged folder: its file swapped for
        // one of the same size and time reads as before.
        let path = dir.join("a").join("capture.json");
        let (time, _) = stamp_of(&path).unwrap();
        let same = capture_json(Some("level_208"), Some([0.0; 3]), "b1", Some("one"));
        assert_eq!(same.len(), std::fs::metadata(&path).unwrap().len() as usize);
        std::fs::write(&path, &same).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert_eq!(
            build_index(&dir, &claims, &mut cache).reports[0].level,
            "level_205"
        );
        std::fs::write(dir.join("a").join("note.txt"), "[t] two\n").unwrap();
        assert_eq!(
            build_index(&dir, &claims, &mut cache).reports[0].level,
            "level_208",
            "its note changed: read again"
        );
        std::fs::remove_dir_all(dir.join("a")).unwrap();
        assert!(build_index(&dir, &claims, &mut cache).reports.is_empty());
        assert!(
            build_index(&tmp.path().join("none"), &claims, &mut cache)
                .reports
                .is_empty()
        );
    }

    /// A hostile or broken `reviews.jsonl` and claims file (a report named
    /// `../` or by an absolute path, a 10 MB line, bytes that aren't UTF-8,
    /// a last line cut off as by a crash): each bad line counted and
    /// skipped, the good ones still read, a path-like name only ever a key
    /// that matches no report, nothing written by the read; and an answer
    /// appended after the cut line is a line of its own that reads.
    #[test]
    fn a_hostile_reviews_file_spoils_only_its_own_lines() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("flags");
        for name in ["a", "b"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(
                dir.join(name).join("capture.json"),
                capture_json(Some("level_205"), Some([0.0; 3]), "b1", None),
            )
            .unwrap();
        }
        let line = |report: &str| review_line(&review(report, Verdict::Cleared, "b2"));
        let mut text = Vec::new();
        for l in [line("a"), line("../victim"), line("/abs/victim")] {
            text.extend_from_slice(l.as_bytes());
            text.push(b'\n');
        }
        text.extend_from_slice(b"{\"report\": \"");
        text.extend(std::iter::repeat_n(b'x', 10 << 20));
        text.extend_from_slice(b"\n\xff\xfe{\"report\": \"b\"}\n");
        text.extend_from_slice(&line("b").as_bytes()[..20]);
        std::fs::write(dir.join(REVIEWS_FILE), &text).unwrap();
        let claims = tmp.path().join(CLAIMS_FILE);
        std::fs::write(
            &claims,
            b"{\"claims\": {\"../a\": {\"state\": \"fixed\"}}}\xff",
        )
        .unwrap();
        let listing = |d: &Path| {
            let mut v: Vec<_> = walk(d);
            v.sort();
            v
        };
        let before = listing(tmp.path());
        let index = build_index(&dir, &claims, &mut Cache::default());
        assert_eq!(listing(tmp.path()), before, "the read writes nothing");
        assert_eq!(index.bad_reviews, 3, "the 10 MB, the bytes, the cut line");
        assert_eq!(index.reviews.len(), 3);
        assert_eq!(
            index.reviews["a"].answer,
            Verdict::Cleared,
            "a good line read"
        );
        assert!(!index.reviews.contains_key("b"));
        assert!(index.claims_note.is_some(), "claims not UTF-8: none");
        let names: Vec<_> = index.reports.iter().map(|r| r.folder.as_str()).collect();
        assert_eq!(names, ["a", "b"], "reports come from the folder alone");
        let near = index.near("level_205", Some([0.0; 3]), "b2", None);
        assert_eq!(near.len(), 1, "a cleared, b open");
        assert_eq!(index.reports[near[0].at].folder, "b");
        append_review(&dir, &review("b", Verdict::Still, "b2")).unwrap();
        let index = build_index(&dir, &claims, &mut Cache::default());
        assert_eq!(index.bad_reviews, 3, "the cut line stays its own");
        assert_eq!(
            index.reviews["b"].answer,
            Verdict::Still,
            "the answer after it reads"
        );
    }

    /// Every file under `d`, by path, with its length.
    fn walk(d: &Path) -> Vec<(PathBuf, u64)> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                out.push((p.clone(), 0));
                out.extend(walk(&p));
            } else {
                out.push((p.clone(), e.metadata().unwrap().len()));
            }
        }
        out
    }
}
