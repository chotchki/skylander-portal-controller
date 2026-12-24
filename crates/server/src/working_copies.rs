//! Per-profile working copies of `.sky` figure files (PLAN 3.11).
//!
//! The game writes XP, gold and the rest back into the file it is given, so
//! each profile+figure has its own
//! `<runtime_root>/working/<profile_id>/<figure_id>.sky`, shared across games
//! (level up Spyro in SSA and Giants shows it). The emulator is only ever
//! handed one of these.
//!
//! Where a figure's first file comes from, in order: the pack's, when a
//! configured pack holds the figure; else a new, never-played one, for a kind
//! a game is known to take ([`blank_kinds`]); else there is none and the phone
//! is told why.
//!
//! The mock driver makes every kind, so what IT makes is kept in
//! `working/_demo/<profile_id>/`: a real emulator never sees those files, and
//! they never stand in front of a pack's.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use skylander_core::{Category, Figure};
use skylander_sky_parser::{BlankSerial, blank_figure};
use tracing::{debug, info};

use crate::config::DriverKind;
use crate::holder::Holder;
use crate::library::Library;
use crate::paths;

/// The folder demo mode's made files are in, a folder a holder.
const DEMO: &str = "_demo";

/// The kinds a game has been seen to take a made figure of. OpenSpec BA.4 and
/// BA.12 add one in the commit that measured it; none has been yet.
const MEASURED_KINDS: &[Category] = &[];

const EVERY_KIND: &[Category] = &[
    Category::Figure,
    Category::Sidekick,
    Category::Giant,
    Category::Item,
    Category::Trap,
    Category::AdventurePack,
    Category::CreationCrystal,
    Category::Vehicle,
    Category::Kaos,
    Category::Other,
];

/// The kinds this run makes new files for. Under the mock driver every kind:
/// there is no game to refuse one, and demo mode has no other figures.
pub fn blank_kinds(driver: DriverKind) -> &'static [Category] {
    match driver {
        DriverKind::Mock => EVERY_KIND,
        DriverKind::Ipc | DriverKind::Uia => MEASURED_KINDS,
    }
}

/// Where a figure's file came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstCopy {
    /// The holder already had one, left as it was.
    Kept,
    FromPack,
    Made,
}

/// Why there is no file.
#[derive(Debug)]
pub enum NoCopy {
    /// Nothing to start one from. The sentence is for the phone: no path and
    /// no file name in it.
    Unavailable(String),
    /// The pack or the disk let us down. For the log, never the phone.
    Failed(anyhow::Error),
}

impl From<anyhow::Error> for NoCopy {
    fn from(e: anyhow::Error) -> Self {
        NoCopy::Failed(e)
    }
}

/// What a new file for `figure` would be made from, without writing one.
pub fn fresh_source(library: &Library, figure: &Figure) -> Result<FirstCopy, NoCopy> {
    if library.pack.file(&figure.id).is_some() {
        Ok(FirstCopy::FromPack)
    } else if library.blanks.contains(&figure.category) {
        Ok(FirstCopy::Made)
    } else {
        Err(NoCopy::Unavailable(unavailable(figure)))
    }
}

/// The sentence a figure with nothing to start from is refused with.
pub fn unavailable(figure: &Figure) -> String {
    let kind = match figure.category {
        Category::Figure => "characters",
        Category::Sidekick => "sidekicks",
        Category::Giant => "giants",
        Category::Item => "items",
        Category::Trap => "traps",
        Category::AdventurePack => "adventure packs",
        Category::CreationCrystal => "creation crystals",
        Category::Vehicle => "vehicles",
        Category::Kaos => "Kaos figures",
        Category::Other => "figures of this sort",
    };
    format!(
        "{} can't be placed yet: new {kind} haven't been tested in a game, and you \
         have no saved copy of this one.",
        figure.canonical_name
    )
}

/// The sentence RESET is refused with: the figure has a file, and nothing to
/// start it over from.
fn cannot_start_over(figure: &Figure) -> String {
    format!(
        "{} can't be started over: this computer has no new copy of it. Nothing was changed.",
        figure.canonical_name
    )
}

/// `holder`'s file for the figure, whether or not it is there yet. A demo's
/// made file is its own; a file from before, or the pack's, is the profile's.
pub fn copy_path(library: &Library, holder: &Holder, figure: &Figure) -> Result<PathBuf> {
    let working = paths::working_root()?;
    let name = format!("{}.sky", figure.id.0);
    let holder = holder.dir_name();
    let own = working.join(holder).join(&name);
    if library.demo && library.pack.file(&figure.id).is_none() && !is_there(&own)? {
        return Ok(working.join(DEMO).join(holder).join(name));
    }
    Ok(own)
}

/// An error here isn't a missing file, and must not be written over.
fn is_there(path: &Path) -> Result<bool> {
    path.try_exists().context("look for the working copy")
}

/// The ids `holder` already has a file for.
pub fn held_ids(holder: &Holder) -> Result<HashSet<String>> {
    let dir = paths::working_root()?.join(holder.dir_name());
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HashSet::new()),
        Err(e) => return Err(e).context("read the working copies"),
    };
    Ok(entries
        .filter_map(|e| {
            let name = e.ok()?.file_name().into_string().ok()?;
            Some(name.strip_suffix(".sky")?.to_string())
        })
        .collect())
}

/// The path the driver should load from: `holder`'s own file for the figure,
/// made on first use. A file that exists is returned as it is (save progress
/// is preserved).
pub fn resolve_load_path(
    library: &Library,
    holder: &Holder,
    figure: &Figure,
) -> Result<(PathBuf, FirstCopy), NoCopy> {
    let working = copy_path(library, holder, figure)?;
    if is_there(&working)? {
        debug!(
            profile = %holder,
            figure = %figure.id.0,
            "reusing existing working copy",
        );
        return Ok((working, FirstCopy::Kept));
    }
    let from = start_copy(library, holder, figure, &working)?;
    Ok((working, from))
}

/// Where RESET would start the figure's file over from, or the refusal. A demo
/// doesn't replace a profile's own file with one it made.
pub fn reset_source(
    library: &Library,
    holder: &Holder,
    figure: &Figure,
) -> Result<(PathBuf, FirstCopy), NoCopy> {
    let working = copy_path(library, holder, figure)?;
    let held = is_there(&working)?;
    let demos = paths::working_root()?.join(DEMO);
    match fresh_source(library, figure) {
        Ok(FirstCopy::Made) if held && library.demo && !working.starts_with(demos) => {
            Err(NoCopy::Unavailable(cannot_start_over(figure)))
        }
        Err(NoCopy::Unavailable(_)) if held => Err(NoCopy::Unavailable(cannot_start_over(figure))),
        from => Ok((working, from?)),
    }
}

/// Start the working copy over, destroying its progress: from the pack while
/// it holds the figure, else a new one. Used by the reset-to-fresh flow
/// (PLAN 3.11.3); the caller confirms with the user. A figure with nothing to
/// start from keeps its file.
pub fn reset_to_fresh(
    library: &Library,
    holder: &Holder,
    figure: &Figure,
) -> Result<(PathBuf, FirstCopy), NoCopy> {
    let (working, _) = reset_source(library, holder, figure)?;
    let from = start_copy(library, holder, figure, &working)?;
    Ok((working, from))
}

fn start_copy(
    library: &Library,
    holder: &Holder,
    figure: &Figure,
    working: &Path,
) -> Result<FirstCopy, NoCopy> {
    let from = fresh_source(library, figure)?;
    match library.pack.file(&figure.id) {
        Some(pack) => fork_from_pack(pack, working)?,
        None => write_blank(figure, working)?,
    }
    info!(
        profile = %holder,
        figure = %figure.id.0,
        ?from,
        "started a working copy",
    );
    Ok(from)
}

fn parent_of(working_path: &Path) -> Result<()> {
    if let Some(parent) = working_path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("mkdir {}", parent.display()))?;
    }
    Ok(())
}

fn fork_from_pack(pack_path: &Path, working_path: &Path) -> Result<()> {
    parent_of(working_path)?;
    std::fs::copy(pack_path, working_path)
        .with_context(|| format!("copy {} → {}", pack_path.display(), working_path.display()))?;
    Ok(())
}

/// A new toy's file, as the emulator's own figure creator writes it, put in
/// place whole.
fn write_blank(figure: &Figure, working_path: &Path) -> Result<()> {
    parent_of(working_path)?;
    let serial = BlankSerial::emulator_creator(figure.toy_id, figure.variant);
    let file = blank_figure(figure.toy_id, figure.variant, serial);
    let tmp = working_path.with_extension("sky.tmp");
    std::fs::write(&tmp, file).with_context(|| format!("write {}", tmp.display()))?;
    std::fs::rename(&tmp, working_path)
        .with_context(|| format!("rename to {}", working_path.display()))?;
    Ok(())
}

/// Every file a test's holder has, a demo's too.
#[cfg(test)]
pub(crate) fn remove_all_of(holder: &Holder) {
    let working = paths::working_root().unwrap();
    let _ = std::fs::remove_dir_all(working.join(holder.dir_name()));
    let _ = std::fs::remove_dir_all(working.join(DEMO).join(holder.dir_name()));
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use skylander_core::{Element, FigureId, GameOfOrigin, TagVariant};
    use tempfile::TempDir;

    /// A raw variant with bits outside the identity mask.
    const RAW_VARIANT: u16 = 0x2805;

    fn figure(id: &str) -> Figure {
        Figure {
            id: FigureId::new(id),
            canonical_name: "Gill Grunt".into(),
            variant_tag: "base".into(),
            variant_group: "Gill Grunt".into(),
            game: GameOfOrigin::SpyrosAdventure,
            element: Some(Element::Water),
            category: Category::Figure,
            vehicle_terrain: None,
            toy_id: 14,
            variant: TagVariant::new(RAW_VARIANT),
            in_pack: false,
        }
    }

    /// A real emulator's library of one figure, its pack file holding `body` when there is one.
    fn library(
        tmp: &TempDir,
        id: &str,
        body: Option<&[u8]>,
        blanks: &'static [Category],
    ) -> (Library, Figure) {
        let file = body.map(|body| {
            let path = tmp.path().join(format!("{id}.sky"));
            std::fs::write(&path, body).unwrap();
            path
        });
        let mut library = Library::of(vec![(figure(id), file)]);
        library.blanks = blanks;
        let figure = library.figures[0].clone();
        (library, figure)
    }

    fn new_blank() -> [u8; skylander_sky_parser::SKY_FILE_LEN] {
        let variant = TagVariant::new(RAW_VARIANT);
        blank_figure(14, variant, BlankSerial::emulator_creator(14, variant))
    }

    // These tests write under `./dev-data/working/...` (dev mode). Each uses a
    // holder of its own, gone when the test ends.

    /// A test's own holder, gone when the test ends.
    struct Scratch(Holder);

    impl Scratch {
        fn new(name: &str) -> Self {
            let holder = Holder::of(Some(&crate::holder::test_id(name))).unwrap();
            remove_all_of(&holder);
            Scratch(holder)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            remove_all_of(&self.0);
        }
    }

    #[test]
    fn an_existing_copy_is_left_as_it_is() {
        let tmp = TempDir::new().unwrap();
        let (lib, fig) = library(&tmp, "kept", Some(b"pack"), EVERY_KIND);
        let holder = Scratch::new("test_first_kept");
        let path = paths::working_copy_path(&holder.0, "kept").unwrap();
        std::fs::write(&path, b"what the game wrote").unwrap();
        let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(then)
            .unwrap();

        let (got, from) = resolve_load_path(&lib, &holder.0, &fig).unwrap();
        assert_eq!((got, from), (path.clone(), FirstCopy::Kept));
        assert_eq!(std::fs::read(&path).unwrap(), b"what the game wrote");
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), then);
    }

    #[test]
    fn the_packs_file_comes_before_a_new_one() {
        let tmp = TempDir::new().unwrap();
        let (lib, fig) = library(&tmp, "packed", Some(b"the pack's bytes"), EVERY_KIND);
        let holder = Scratch::new("test_first_pack");
        let (path, from) = resolve_load_path(&lib, &holder.0, &fig).unwrap();
        assert_eq!(from, FirstCopy::FromPack);
        assert!(!path.starts_with(tmp.path()), "handed out the pack's file");
        assert_eq!(std::fs::read(&path).unwrap(), b"the pack's bytes");
    }

    #[test]
    fn with_no_pack_file_a_new_one_is_made() {
        let tmp = TempDir::new().unwrap();
        let (lib, fig) = library(&tmp, "made", None, &[Category::Figure]);
        let holder = Scratch::new("test_first_made");
        let (path, from) = resolve_load_path(&lib, &holder.0, &fig).unwrap();
        assert_eq!(from, FirstCopy::Made);
        assert_eq!(std::fs::read(&path).unwrap(), new_blank());
        assert!(!path.with_extension("sky.tmp").exists());
    }

    #[test]
    fn a_kind_no_game_has_taken_is_refused_with_a_reason() {
        let tmp = TempDir::new().unwrap();
        // Another kind being on says nothing about this one.
        let (lib, fig) = library(&tmp, "refused", None, &[Category::Trap]);
        let holder = Scratch::new("test_first_refused");
        let Err(NoCopy::Unavailable(why)) = resolve_load_path(&lib, &holder.0, &fig) else {
            panic!("not refused");
        };
        assert!(why.starts_with("Gill Grunt can't be placed yet"), "{why}");
        assert!(why.contains("characters"), "{why}");
        for part in ["/", "\\", ".sky", "refused", "dev-data"] {
            assert!(!why.contains(part), "{part:?} in {why}");
        }
        assert!(
            !paths::working_copy_path(&holder.0, "refused")
                .unwrap()
                .exists()
        );
    }

    /// The phone cuts a refusal at 200 characters (`REASON_MAX_CHARS` in
    /// `phone/src/api.rs`), and a refusal names no path or file.
    #[test]
    fn every_refusal_fits_the_phones_toast() {
        let library = crate::library::load(Path::new(""), DriverKind::Ipc).unwrap();
        assert!(library.figures.len() > 400, "{}", library.figures.len());
        for figure in &library.figures {
            for said in [unavailable(figure), cannot_start_over(figure)] {
                assert!(said.chars().count() <= 200, "{said}");
                for named in ["/", "\\", ".sky"] {
                    assert!(!said.contains(named), "{said}");
                }
            }
        }
    }

    #[test]
    fn only_the_mock_driver_makes_unmeasured_kinds() {
        let mock = blank_kinds(DriverKind::Mock);
        for kind in EVERY_KIND {
            assert!(mock.contains(kind), "{kind:?}");
        }
    }

    #[test]
    fn a_real_emulator_is_given_only_measured_kinds() {
        // BA.4 and BA.12 change this with the kind they measure.
        assert!(blank_kinds(DriverKind::Ipc).is_empty());
        assert!(blank_kinds(DriverKind::Uia).is_empty());
    }

    #[test]
    fn a_holder_with_no_copies_holds_nothing() {
        let holder = Scratch::new("test_first_held");
        assert!(
            held_ids(&Scratch::new("test_first_never_made").0)
                .unwrap()
                .is_empty()
        );
        std::fs::write(
            paths::working_copy_path(&holder.0, "abc").unwrap(),
            b"progress",
        )
        .unwrap();
        assert_eq!(
            held_ids(&holder.0).unwrap(),
            HashSet::from(["abc".to_string()])
        );
    }

    #[test]
    fn reset_takes_the_packs_file_again() {
        let tmp = TempDir::new().unwrap();
        let (lib, fig) = library(&tmp, "reset_pack", Some(b"pack-contents"), EVERY_KIND);
        let holder = Scratch::new("test_first_reset_pack");
        let (wc, _) = resolve_load_path(&lib, &holder.0, &fig).unwrap();
        std::fs::write(&wc, b"progress-to-be-destroyed").unwrap();
        let (after, from) = reset_to_fresh(&lib, &holder.0, &fig).unwrap();
        assert_eq!((after, from), (wc.clone(), FirstCopy::FromPack));
        assert_eq!(std::fs::read(&wc).unwrap(), b"pack-contents");
    }

    #[test]
    fn reset_makes_a_new_one_with_no_pack() {
        let tmp = TempDir::new().unwrap();
        let (lib, fig) = library(&tmp, "reset_made", None, EVERY_KIND);
        let holder = Scratch::new("test_first_reset_made");
        let wc = paths::working_copy_path(&holder.0, "reset_made").unwrap();
        std::fs::write(&wc, b"progress-to-be-destroyed").unwrap();
        let (_, from) = reset_to_fresh(&lib, &holder.0, &fig).unwrap();
        assert_eq!(from, FirstCopy::Made);
        assert_eq!(std::fs::read(&wc).unwrap(), new_blank());
    }

    #[test]
    fn reset_with_nothing_to_start_from_keeps_the_progress() {
        let tmp = TempDir::new().unwrap();
        let (lib, fig) = library(&tmp, "reset_kept", None, &[]);
        let holder = Scratch::new("test_first_reset_kept");
        let wc = paths::working_copy_path(&holder.0, "reset_kept").unwrap();
        std::fs::write(&wc, b"progress").unwrap();
        let Err(NoCopy::Unavailable(why)) = reset_to_fresh(&lib, &holder.0, &fig) else {
            panic!("not refused");
        };
        // It has a saved copy and can be placed: the other sentence is wrong.
        assert!(why.starts_with("Gill Grunt can't be started over"), "{why}");
        assert_eq!(std::fs::read(&wc).unwrap(), b"progress");
    }

    /// Demo mode shares the runtime folder with the real emulator: a file it
    /// made of an unmeasured kind must not turn up on a game's portal later,
    /// nor stand in front of the pack's file.
    #[test]
    fn what_the_mock_made_never_reaches_a_real_emulator() {
        let holder = Scratch::new("test_first_demo");
        let no_pack = Path::new("");
        let demo = crate::library::load(no_pack, DriverKind::Mock).unwrap();
        let fig = demo.figures[0].clone();
        let (made, from) = resolve_load_path(&demo, &holder.0, &fig).unwrap();
        assert_eq!(from, FirstCopy::Made);
        // Demo mode finds it again.
        assert_eq!(
            resolve_load_path(&demo, &holder.0, &fig).unwrap(),
            (made, FirstCopy::Kept)
        );

        let real = crate::library::load(no_pack, DriverKind::Ipc).unwrap();
        assert!(matches!(
            resolve_load_path(&real, &holder.0, &fig),
            Err(NoCopy::Unavailable(_))
        ));
        assert!(held_ids(&holder.0).unwrap().is_empty());

        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("pack.sky");
        std::fs::write(&file, b"pack").unwrap();
        let packed = Library::of(vec![(fig.clone(), Some(file))]);
        let (path, from) = resolve_load_path(&packed, &holder.0, &fig).unwrap();
        assert_eq!(from, FirstCopy::FromPack);
        assert_eq!(std::fs::read(path).unwrap(), b"pack");
    }

    /// Demo mode on an install that has been played: the profile's file is the
    /// one used, and RESET doesn't put a made one in its place.
    #[test]
    fn a_demo_leaves_a_played_file_to_the_game() {
        let tmp = TempDir::new().unwrap();
        let holder = Scratch::new("test_first_demo_played");
        let (mut demo, fig) = library(&tmp, "played", None, EVERY_KIND);
        demo.demo = true;
        let own = paths::working_copy_path(&holder.0, "played").unwrap();
        std::fs::write(&own, b"progress").unwrap();
        assert_eq!(
            resolve_load_path(&demo, &holder.0, &fig).unwrap(),
            (own.clone(), FirstCopy::Kept)
        );
        assert!(matches!(
            reset_to_fresh(&demo, &holder.0, &fig),
            Err(NoCopy::Unavailable(_))
        ));
        assert_eq!(std::fs::read(&own).unwrap(), b"progress");
    }

    #[test]
    fn a_demo_starts_its_own_file_over() {
        let tmp = TempDir::new().unwrap();
        let holder = Scratch::new("test_first_demo_reset");
        let (mut demo, fig) = library(&tmp, "demo_reset", None, EVERY_KIND);
        demo.demo = true;
        let (path, _) = resolve_load_path(&demo, &holder.0, &fig).unwrap();
        std::fs::write(&path, b"edited").unwrap();
        let again = reset_to_fresh(&demo, &holder.0, &fig).unwrap();
        assert_eq!(again, (path.clone(), FirstCopy::Made));
        assert_eq!(std::fs::read(&path).unwrap(), new_blank());
    }

    #[test]
    fn isolates_profiles() {
        let tmp = TempDir::new().unwrap();
        let (lib, fig) = library(&tmp, "isolate", Some(b"shared-pack"), &[]);
        let alice = Scratch::new("test_first_iso_alice");
        let bob = Scratch::new("test_first_iso_bob");
        let (a, _) = resolve_load_path(&lib, &alice.0, &fig).unwrap();
        let (b, _) = resolve_load_path(&lib, &bob.0, &fig).unwrap();
        assert_ne!(a, b, "each profile gets its own working path");
        std::fs::write(&a, b"alice-only").unwrap();
        assert_eq!(std::fs::read(&b).unwrap(), b"shared-pack");
    }
}
