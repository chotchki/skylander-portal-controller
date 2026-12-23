//! The reader against a real Giants disc dump: identity, roster, portraits.
//! Ignored by default; the dump is only read. `DISC_GIANTS_DUMP` (the folder
//! holding `PS3_GAME`) and, for the portraits, `DISC_CACHE_DIR` come from the
//! environment, else the workspace's `.env.dev` (the README gives the command).
//!
//! Counts and properties only: no list of the disc's names, ids or hashes goes
//! in here, beyond one spot check and the known-dump table's own entry.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use skylander_disc_reader::driver::write_roster;
use skylander_disc_reader::dump::{self, HashCache};
use skylander_disc_reader::extract::dir_name;
use skylander_disc_reader::format::IrFormat;
use skylander_disc_reader::ir::identity::{DumpIdentity, Sha256};
use skylander_disc_reader::ir::roster::{
    Category, ENGLISH, Element, FigureKind, Roster, RosterFigure,
};
use skylander_disc_reader::known::{self, KNOWN_DUMPS};
use skylander_disc_reader::{CacheRoot, DirState, RootMode, open, roster};

const FIGURES: usize = 123;

/// A key from the environment, else from the workspace's `.env.dev`.
fn required(key: &str) -> String {
    let dotenv = || {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.env.dev");
        let text = fs::read_to_string(path).ok()?;
        text.lines().find_map(|line| {
            let (k, v) = line.trim().split_once('=')?;
            (k.trim() == key).then(|| v.trim().trim_matches('"').to_owned())
        })
    };
    std::env::var(key)
        .ok()
        .or_else(dotenv)
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| panic!("set {key} (in the environment or the workspace's .env.dev)"))
}

fn dump_dir() -> PathBuf {
    let dump = PathBuf::from(required("DISC_GIANTS_DUMP"));
    assert!(
        dump.join("PS3_GAME/USRDIR").is_dir(),
        "DISC_GIANTS_DUMP has no PS3_GAME/USRDIR: {}",
        dump.display()
    );
    dump
}

/// The identity the known-dump table says this dump has, without hashing it:
/// `the_dump_is_the_known_one` is what checks the hash.
fn expected_identity(dump: &Path) -> DumpIdentity {
    let (title_id, app_ver) = dump::read_sfo(dump).unwrap();
    DumpIdentity {
        title_id,
        app_ver,
        manifest_hash: Sha256::from_hex(KNOWN_DUMPS[0].manifest_hash).unwrap(),
    }
}

#[test]
#[ignore = "hashes the whole Giants dump at DISC_GIANTS_DUMP"]
fn the_dump_is_the_known_one() {
    let dump = dump_dir();
    let scan = dump::scan(&dump, &HashCache::default(), &|_| {}).unwrap();
    println!(
        "identity {} {}: {} files, {} bytes hashed",
        scan.identity.title_id,
        scan.identity.app_ver,
        scan.files.len(),
        scan.bytes_hashed
    );
    assert_eq!(scan.files_cached, 0);
    assert_eq!(scan.identity.title_id, "BLUS30968");
    assert_eq!(scan.identity.app_ver, "01.00");
    let known = known::lookup(KNOWN_DUMPS, &scan.identity)
        .expect("the known-dump table doesn't recognise this dump");
    assert_eq!(known.manifest_hash, scan.identity.manifest_hash.to_string());
}

/// Items and adventure-pack pieces may carry the disc's default, which reads
/// as no element; every other category has one.
fn has_element_by_rule(f: &RosterFigure) -> bool {
    matches!(
        f.category,
        Category::Figure | Category::Giant | Category::Sidekick
    )
}

#[test]
#[ignore = "reads the Giants dump at DISC_GIANTS_DUMP"]
fn the_roster_is_123_named_figures() {
    let dump = dump_dir();
    let r: Roster = roster::read(&dump, expected_identity(&dump)).unwrap();
    assert_eq!(r.figures.len(), FIGURES);
    let ids: BTreeSet<String> = r.figures.iter().map(RosterFigure::id).collect();
    assert_eq!(ids.len(), FIGURES, "two figures share an id");
    assert_eq!(r.languages.len(), 12);

    for f in &r.figures {
        let id = f.id();
        assert_eq!(f.name.texts.len(), r.languages.len(), "{id}");
        assert!(f.name.texts.iter().all(|t| !t.trim().is_empty()), "{id}");
        let shown = r.display_name(f, ENGLISH).expect("an English name");
        assert!(!shown.trim().is_empty(), "{id}");
        assert!(!f.load_file.is_empty(), "{id}");
        assert!(f.portrait.is_some(), "{id} has no portrait");
        if has_element_by_rule(f) {
            assert!(
                f.element.is_some(),
                "{id} ({:?}) has no element",
                f.category
            );
        }
    }

    let mut counts: BTreeMap<(FigureKind, Category), usize> = BTreeMap::new();
    let mut without_element: BTreeMap<Category, usize> = BTreeMap::new();
    for f in &r.figures {
        *counts.entry((f.kind, f.category)).or_default() += 1;
        if f.element.is_none() {
            *without_element.entry(f.category).or_default() += 1;
        }
    }
    println!("kind x category: {counts:?}");
    println!("no element: {without_element:?}");
    // No item has one, and all but one adventure-pack piece has none.
    assert_eq!(
        without_element,
        BTreeMap::from([(Category::Item, 11), (Category::AdventurePack, 4)])
    );
    let kind = |k| r.figures.iter().filter(|f| f.kind == k).count();
    let base = |c| counts.get(&(FigureKind::Base, c)).copied().unwrap_or(0);
    assert_eq!(
        [
            base(Category::Figure),
            base(Category::Giant),
            base(Category::Item),
            base(Category::AdventurePack),
            base(Category::Sidekick),
        ],
        [45, 8, 10, 5, 8]
    );
    assert_eq!(
        [
            kind(FigureKind::Alt),
            kind(FigureKind::Series2),
            kind(FigureKind::LightCore),
        ],
        [15, 24, 8]
    );
    // Two spot checks: the names, elements and ids line up, and an English
    // name is the English pack's (Eruptor is Eruptor in all twelve; no other
    // language calls the item what English does).
    let eruptor = r.figure("000009-0000").expect("toy 9's base figure");
    assert_eq!(r.display_name(eruptor, ENGLISH).as_deref(), Some("Eruptor"));
    assert_eq!(eruptor.element, Some(Element::Fire));
    let anvil = r.figure("0000c8-0000").expect("toy 200's base figure");
    assert_eq!(
        r.display_name(anvil, ENGLISH).as_deref(),
        Some("Anvil Rain")
    );
    let same = anvil.name.texts.iter().filter(|t| *t == "Anvil Rain");
    assert_eq!(same.count(), 1);
}

/// Width, height and the decoded RGBA8 pixels.
fn decode_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let file = std::io::BufReader::new(fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgba).unwrap();
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgba, png::BitDepth::Eight),
        "{}",
        path.display()
    );
    rgba.truncate(info.buffer_size());
    (info.width, info.height, rgba)
}

/// The portraits as they sit in the cache: 123 files of 256x256, no two with
/// the same pixels, one for each figure the written roster names, the right
/// way up.
fn check_portraits(dir: &Path, r: &Roster) {
    let on_disk: BTreeSet<String> = fs::read_dir(dir.join("portraits"))
        .unwrap()
        .map(|e| {
            let name = e.unwrap().file_name().into_string().unwrap();
            format!("portraits/{name}")
        })
        .collect();
    let named: BTreeSet<String> = r
        .figures
        .iter()
        .filter_map(|f| f.portrait.clone())
        .collect();
    assert_eq!(named.len(), FIGURES);
    assert_eq!(on_disk, named);
    let mut pixels = BTreeSet::new();
    let mut masks = BTreeSet::new();
    for rel in &named {
        let (w, h, rgba) = decode_png(&dir.join(rel));
        assert_eq!((w, h), (256, 256), "{rel}");
        let mask: Vec<u8> = rgba.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        assert!(mask.iter().any(|&a| a != 0), "{rel} is blank");
        masks.insert(mask);
        pixels.insert(rgba);
    }
    // Every portrait is cut by the same round mask, which sits a little high:
    // its top quarter covers more than its bottom one. Upside down it's the
    // other way about.
    assert_eq!(masks.len(), 1, "the portraits' masks differ");
    let mask = masks.first().unwrap();
    let covered = |rows: &[u8]| rows.iter().map(|&a| u64::from(a)).sum::<u64>();
    let quarter = mask.len() / 4;
    assert!(
        covered(&mask[..quarter]) > covered(&mask[3 * quarter..]),
        "the portraits are upside down"
    );
    assert_eq!(pixels.len(), FIGURES, "two portraits have the same pixels");
}

/// Each output's size and mtime.
fn stamps(dir: &Path, rels: &[String]) -> Vec<(u64, SystemTime)> {
    rels.iter()
        .map(|rel| {
            let meta = fs::metadata(dir.join(rel)).unwrap();
            (meta.len(), meta.modified().unwrap())
        })
        .collect()
}

#[test]
#[ignore = "reads the Giants dump at DISC_GIANTS_DUMP, writes its cache folder under DISC_CACHE_DIR"]
fn the_portraits_are_written_kept_and_rebuilt() {
    let dump = dump_dir();
    let root = CacheRoot::resolve(RootMode::Dev {
        cache_dir: Some(OsString::from(required("DISC_CACHE_DIR"))),
    })
    .unwrap();
    let run = || {
        let mut opened = open(&dump, &root, KNOWN_DUMPS, &|_| {}).unwrap();
        let written = write_roster(&mut opened.dir, IrFormat::Ron).unwrap();
        println!(
            "{:?}: {} files hashed, {} cached; {} written ({} bytes), {} kept",
            opened.state,
            opened.files_hashed,
            opened.files_cached,
            written.files.written,
            written.files.bytes,
            written.files.kept
        );
        (opened, written)
    };
    // The roster's file and every portrait.
    let outputs = FIGURES + 1;

    // Whatever an earlier run left, whole, partial or written by other code:
    // this one puts it right, so what it wrote says nothing.
    let (first, written) = run();
    assert_eq!(written.portraits, FIGURES);
    let dir = first.dir.path().to_path_buf();
    assert!(first.dir.manifest().complete);
    assert_eq!(first.dir.manifest().outputs.len(), outputs);
    check_portraits(&dir, &roster::load(&first.dir, IrFormat::Ron).unwrap());
    let rels: Vec<String> = first
        .dir
        .manifest()
        .outputs
        .iter()
        .map(|o| o.path.clone())
        .collect();
    let before = stamps(&dir, &rels);

    // A complete cache: found so, nothing read off the dump again for the
    // hash and no output written.
    let (second, written) = run();
    assert_eq!(second.state, DirState::Current);
    assert_eq!(second.files_hashed, 0);
    assert_eq!(
        (written.files.written, written.files.kept),
        (0, outputs),
        "a complete cache was rewritten"
    );
    assert_eq!(stamps(&dir, &rels), before);

    // Removed: built again. Only this dump's own folder, a child of the root.
    assert_eq!(dir.parent(), Some(root.path()));
    assert_eq!(
        dir.file_name().and_then(|n| n.to_str()),
        Some(dir_name(&expected_identity(&dump)).as_str())
    );
    println!("removing {}", dir.display());
    fs::remove_dir_all(&dir).unwrap();
    let (third, written) = run();
    assert_eq!(third.state, DirState::Fresh);
    assert_eq!(third.dir.path(), dir);
    assert_eq!((written.files.written, written.files.kept), (outputs, 0));
    let loaded = roster::load(&third.dir, IrFormat::Ron).unwrap();
    assert_eq!(loaded, written.roster);
    check_portraits(&dir, &loaded);
}
