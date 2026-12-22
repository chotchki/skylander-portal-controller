//! Identity, the manifest, the cache root and the roster's driver on synthetic
//! dumps built in tempdirs ([`common::make_dump`]).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use skylander_disc_reader::driver::{Files, write_roster};
use skylander_disc_reader::dump::{self, HashCache};
use skylander_disc_reader::format::IrFormat;
use skylander_disc_reader::ir::identity::Sha256;
use skylander_disc_reader::known::KnownDump;
use skylander_disc_reader::{
    CacheRoot, DirState, DiscError, IR_VERSION, LAYOUT_VERSION, PARTS, RootMode, Stale, open,
    roster,
};

mod common;
use common::{MARKER, make_dump};

fn no_progress(_: dump::HashProgress) {}

/// The synthetic dump's files a second start needn't read: all seven on unix,
/// none elsewhere, where a file has no inode or ctime for the hash cache to
/// trust.
const CACHED: usize = if cfg!(unix) { 7 } else { 0 };

fn scan(dump: &Path) -> dump::DumpScan {
    dump::scan(dump, &HashCache::default(), &no_progress).unwrap()
}

/// A known table holding exactly this dump at `app_ver`.
fn table_for(dump: &Path, app_ver: &'static str) -> Vec<KnownDump> {
    let hash = scan(dump).identity.manifest_hash.to_string();
    vec![KnownDump {
        title_id: "BLUS30968",
        app_ver,
        manifest_hash: Box::leak(hash.into_boxed_str()),
        source: "test",
    }]
}

fn root_in(tmp: &Path) -> CacheRoot {
    CacheRoot::checked(tmp.join("out/cache")).unwrap()
}

fn reports(root: &CacheRoot) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root.report_dir()) else {
        return Vec::new();
    };
    entries
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("unknown-dump-")
        })
        .collect()
}

#[test]
fn identity_is_stable_and_changes_when_one_file_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let a = scan(&dump);
    let b = scan(&dump);
    assert_eq!(a.identity, b.identity);
    assert_eq!(a.identity.title_id, "BLUS30968");
    assert_eq!(a.identity.app_ver, "01.00");
    let paths: Vec<_> = a.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "character/init_setup.bld",
            "level/sub/EBOOT.BIN",
            "level/sub/note",
            "misc/ui_collection_champions.bld",
            "movies/x.mov",
            "permanent/bootstrap.bld",
            "permanent/global.bld"
        ]
    );

    // The top-level EBOOT is left out.
    let usr = dump.join("PS3_GAME/USRDIR");
    fs::write(usr.join("EBOOT.BIN"), b"a different executable").unwrap();
    assert_eq!(scan(&dump).identity, a.identity);

    // One byte, same size.
    let mut bytes = fs::read(usr.join("movies/x.mov")).unwrap();
    bytes[1500] ^= 1;
    fs::write(usr.join("movies/x.mov"), &bytes).unwrap();
    let c = scan(&dump);
    assert_eq!(c.identity.title_id, a.identity.title_id);
    assert_ne!(c.identity.manifest_hash, a.identity.manifest_hash);
}

#[test]
fn a_cached_start_reads_only_what_changed() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());
    let first = open(&dump, &root, &table, &no_progress).unwrap();
    assert_eq!((first.files_hashed, first.files_cached), (7, 0));
    assert_eq!(first.state, DirState::Fresh);
    let second = open(&dump, &root, &table, &no_progress).unwrap();
    assert_eq!(
        (second.files_hashed, second.files_cached),
        (7 - CACHED, CACHED)
    );
    assert_eq!(second.bytes_hashed == 0, cfg!(unix));
    assert_eq!(
        second.dir.manifest().identity,
        first.dir.manifest().identity
    );

    // A changed file with a new mtime is read again, and the dump is now unknown.
    let f = dump.join("PS3_GAME/USRDIR/level/sub/note");
    fs::write(&f, format!("{MARKER}, changed")).unwrap();
    let later = SystemTime::now() + Duration::from_secs(5);
    fs::File::options()
        .write(true)
        .open(&f)
        .unwrap()
        .set_modified(later)
        .unwrap();
    let err = open(&dump, &root, &table, &no_progress).unwrap_err();
    assert!(matches!(err, DiscError::UnknownDump { .. }), "{err}");
}

#[test]
fn an_unknown_dump_writes_a_report_and_extracts_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let root = root_in(tmp.path());
    let expected = scan(&dump);

    let err = open(&dump, &root, &[], &no_progress).unwrap_err();
    assert_eq!(err.code(), "DISC-E-UNKNOWN-DUMP");
    let DiscError::UnknownDump { identity, report } = err else {
        unreachable!()
    };
    assert_eq!(identity, expected.identity);
    assert_eq!(reports(&root), std::slice::from_ref(&report));
    assert_eq!(report.parent().unwrap(), root.report_dir());
    assert!(
        !root.path().exists(),
        "nothing extracted, not even the root"
    );

    let text = fs::read_to_string(&report).unwrap();
    assert!(!text.contains(MARKER), "a report holds no content");
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["code"], "DISC-E-UNKNOWN-DUMP");
    assert_eq!(json["title_id"], "BLUS30968");
    assert_eq!(json["app_ver"], "01.00");
    assert_eq!(
        json["manifest_hash"],
        expected.identity.manifest_hash.to_string()
    );
    let listed: Vec<(String, u64, String)> = json["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["path"].as_str().unwrap().into(),
                f["size"].as_u64().unwrap(),
                f["sha256"].as_str().unwrap().into(),
            )
        })
        .collect();
    let want: Vec<(String, u64, String)> = expected
        .files
        .iter()
        .map(|f| (f.path.clone(), f.size, f.sha256.to_string()))
        .collect();
    assert_eq!(listed, want);

    // A second refusal writes a second report rather than overwriting.
    open(&dump, &root, &[], &no_progress).unwrap_err();
    assert_eq!(reports(&root).len(), 2);
}

#[test]
fn an_update_merged_into_the_dump_is_unknown() {
    let tmp = tempfile::tempdir().unwrap();
    // Same USRDIR bytes, PARAM.SFO says 01.01.
    let dump = make_dump(tmp.path(), "01.01");
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());
    let err = open(&dump, &root, &table, &no_progress).unwrap_err();
    match err {
        DiscError::UnknownDump { identity, .. } => assert_eq!(identity.app_ver, "01.01"),
        other => panic!("{other}"),
    }

    // The control: the same tree at 01.00 is known.
    let tmp2 = tempfile::tempdir().unwrap();
    let dump2 = make_dump(tmp2.path(), "01.00");
    open(&dump2, &root_in(tmp2.path()), &table, &no_progress).unwrap();
}

fn rewrite_manifest(dir: &Path, edit: impl FnOnce(&mut serde_json::Value)) {
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    edit(&mut json);
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
}

#[test]
fn a_manifest_from_another_ir_version_or_layout_rebuilds_the_cache() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());

    let cases: [(&str, u32, Stale); 2] = [
        (
            "ir_version",
            IR_VERSION + 1,
            Stale::IrVersion {
                found: IR_VERSION + 1,
            },
        ),
        (
            "layout",
            LAYOUT_VERSION + 1,
            Stale::Layout {
                found: LAYOUT_VERSION + 1,
            },
        ),
    ];
    for (field, value, why) in cases {
        let mut opened = open(&dump, &root, &table, &no_progress).unwrap();
        write_roster(&mut opened.dir, IrFormat::Ron).unwrap();
        opened.dir.write_output("old/leftover", b"old").unwrap();
        let dir = opened.dir.path().to_path_buf();
        rewrite_manifest(&dir, |j| j[field] = value.into());

        let again = open(&dump, &root, &table, &no_progress).unwrap();
        assert_eq!(again.state, DirState::Rebuilt(why));
        assert!(!dir.join("old/leftover").exists(), "the old dir is gone");
        assert!(!dir.join("ir/roster.ron").exists(), "the old dir is gone");
        let m = again.dir.manifest();
        assert_eq!((m.ir_version, m.layout), (IR_VERSION, LAYOUT_VERSION));
        assert!(!m.complete && m.outputs.is_empty());
    }

    // A manifest that doesn't parse is rebuilt too.
    let opened = open(&dump, &root, &table, &no_progress).unwrap();
    fs::write(opened.dir.path().join("manifest.json"), "{").unwrap();
    let again = open(&dump, &root, &table, &no_progress).unwrap();
    assert_eq!(again.state, DirState::Rebuilt(Stale::Unusable));
}

/// The portraits off `dir`'s PNGs: each one's size and pixels.
fn read_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let bytes = fs::read(path).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes))
        .read_info()
        .unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgba).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    (info.width, info.height, rgba)
}

/// The sample disc's figures, each with a portrait.
const FIGURES: usize = 24;

#[test]
fn a_roster_and_its_portraits_are_written_and_read_back() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());

    for format in [IrFormat::Ron, IrFormat::Postcard] {
        let mut opened = open(&dump, &root, &table, &no_progress).unwrap();
        let done = write_roster(&mut opened.dir, format).unwrap();
        assert_eq!(
            (done.portraits, done.roster.figures.len()),
            (FIGURES, FIGURES)
        );
        let dir = opened.dir.path().to_path_buf();
        assert!(dir.join(format.roster_path()).is_file());

        let again = open(&dump, &root, &table, &no_progress).unwrap();
        assert_eq!(again.state, DirState::Current);
        let m = again.dir.manifest();
        assert!(m.complete);
        assert_eq!(m.parts.len(), PARTS.len());
        assert_eq!(m.parts[roster::PORTRAITS].len(), FIGURES);

        let read = roster::load(&again.dir, format).unwrap();
        assert_eq!(read, done.roster);
        let (_, portraits) = roster::read_with_portraits(&dump, m.identity.clone()).unwrap();
        for (figure, portrait) in read.figures.iter().zip(&portraits) {
            let rel = figure.portrait.as_deref().unwrap();
            assert_eq!(rel, format!("portraits/{}.png", figure.id()));
            assert_eq!(rel, portrait.path);
            let (w, h, rgba) = read_png(&dir.join(rel));
            assert_eq!((w, h), (4, 4), "{rel}");
            assert_eq!(rgba, portrait.texture.rgba8_top_down(0).unwrap(), "{rel}");
        }
    }
}

#[test]
fn a_second_run_rewrites_only_the_files_that_arent_as_recorded() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());
    let mut opened = open(&dump, &root, &table, &no_progress).unwrap();
    let first = write_roster(&mut opened.dir, IrFormat::Ron).unwrap();
    let n = FIGURES + 1;
    assert_eq!((first.files.written, first.files.kept), (n, 0));
    let dir = opened.dir.path().to_path_buf();

    // One portrait gone, one changed: two redone.
    let paths: Vec<String> = opened.dir.manifest().parts[roster::PORTRAITS].clone();
    fs::remove_file(dir.join(&paths[0])).unwrap();
    fs::write(dir.join(&paths[1]), b"not a png").unwrap();
    let mut again = open(&dump, &root, &table, &no_progress).unwrap();
    let second = write_roster(&mut again.dir, IrFormat::Ron).unwrap();
    assert_eq!((second.files.written, second.files.kept), (2, n - 2));
    assert!(second.files.bytes > 0 && second.files.bytes < first.files.bytes);
    read_png(&dir.join(&paths[0]));
    read_png(&dir.join(&paths[1]));

    // Nothing to redo.
    let third = write_roster(&mut again.dir, IrFormat::Ron).unwrap();
    assert_eq!(
        third.files,
        Files {
            written: 0,
            kept: n,
            bytes: 0
        }
    );
}

/// A complete cache being put right stops being complete until it is: a run
/// that dies partway through resumes, it doesn't read as current.
#[test]
fn a_complete_cache_whose_rewrite_fails_is_unfinished() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());
    let mut opened = open(&dump, &root, &table, &no_progress).unwrap();
    write_roster(&mut opened.dir, IrFormat::Ron).unwrap();
    // A folder with a file in it where a portrait goes: no rename replaces it.
    let blocked = opened
        .dir
        .path()
        .join(&opened.dir.manifest().parts[roster::PORTRAITS][1]);
    fs::remove_file(&blocked).unwrap();
    fs::create_dir(&blocked).unwrap();
    fs::write(blocked.join("x"), b"x").unwrap();

    let mut again = open(&dump, &root, &table, &no_progress).unwrap();
    assert_eq!(again.state, DirState::Current);
    let err = write_roster(&mut again.dir, IrFormat::Ron).unwrap_err();
    assert_eq!(err.code(), "DISC-E-CACHE-IO");
    let mut resumed = open(&dump, &root, &table, &no_progress).unwrap();
    assert_eq!(resumed.state, DirState::Resume);

    fs::remove_dir_all(&blocked).unwrap();
    write_roster(&mut resumed.dir, IrFormat::Ron).unwrap();
    read_png(&blocked);
    let done = open(&dump, &root, &table, &no_progress).unwrap();
    assert_eq!(done.state, DirState::Current);
}

/// The same dump in another folder keeps its cache, and the roster is read
/// from where the dump is now, with none of its files' hashes taken on trust.
#[test]
fn a_moved_dump_is_hashed_again_and_read_from_its_new_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());
    let first = open(&dump, &root, &table, &no_progress).unwrap();
    let moved = tmp.path().join("moved");
    fs::rename(&dump, &moved).unwrap();
    let mut again = open(&moved, &root, &table, &no_progress).unwrap();
    assert_eq!((again.files_hashed, again.files_cached), (7, 0));
    assert_eq!(again.dir.path(), first.dir.path());
    let done = write_roster(&mut again.dir, IrFormat::Ron).unwrap();
    assert_eq!(done.portraits, FIGURES);
}

/// The folder's name holds eight digits of the hash, so the manifest's whole
/// identity is what says the cache is this dump's; the roster file's too.
#[test]
fn a_cache_or_roster_naming_another_dump_is_not_used() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());
    let other = Sha256([0xab; 32]).to_string();
    let mut opened = open(&dump, &root, &table, &no_progress).unwrap();
    let id = opened.dir.manifest().identity.manifest_hash.to_string();
    write_roster(&mut opened.dir, IrFormat::Ron).unwrap();
    roster::load(&opened.dir, IrFormat::Ron).unwrap();

    let ron = opened.dir.path().join(IrFormat::Ron.roster_path());
    let text = fs::read_to_string(&ron).unwrap();
    assert!(text.contains(&id));
    fs::write(&ron, text.replace(&id, &other)).unwrap();
    let err = roster::load(&opened.dir, IrFormat::Ron).unwrap_err();
    assert!(err.to_string().contains("another dump"), "{err}");

    rewrite_manifest(opened.dir.path(), |j| {
        j["identity"]["manifest_hash"] = other.into();
    });
    let again = open(&dump, &root, &table, &no_progress).unwrap();
    assert_eq!(again.state, DirState::Rebuilt(Stale::Unusable));
}

#[test]
fn a_roster_that_wont_read_leaves_the_cache_unfinished() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    fs::write(
        dump.join("PS3_GAME/USRDIR/misc/ui_collection_champions.bld"),
        b"not an archive",
    )
    .unwrap();
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());
    let mut opened = open(&dump, &root, &table, &no_progress).unwrap();
    let err = write_roster(&mut opened.dir, IrFormat::Ron).unwrap_err();
    assert_eq!(err.code(), "DISC-E-ROSTER-UNREADABLE");
    assert!(err.to_string().contains("ui_collection_champions"), "{err}");
    let again = open(&dump, &root, &table, &no_progress).unwrap();
    assert_eq!(again.state, DirState::Resume);
    assert!(!again.dir.manifest().complete);
}

/// A manifest marked complete but short a part is not current.
#[test]
fn a_complete_cache_short_a_part_resumes() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());
    for part in PARTS {
        let mut opened = open(&dump, &root, &table, &no_progress).unwrap();
        write_roster(&mut opened.dir, IrFormat::Ron).unwrap();
        rewrite_manifest(opened.dir.path(), |j| {
            j["parts"].as_object_mut().unwrap().remove(part).unwrap();
        });
        let again = open(&dump, &root, &table, &no_progress).unwrap();
        assert_eq!(again.state, DirState::Resume, "{part}");
    }
}

#[test]
fn outputs_go_through_partial_and_an_interrupted_run_resumes() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());

    let mut opened = open(&dump, &root, &table, &no_progress).unwrap();
    let id = opened.dir.manifest().identity.clone();
    assert_eq!(
        opened.dir.path(),
        root.path().join(format!(
            "BLUS30968-01.00-{}",
            &id.manifest_hash.to_string()[..8]
        ))
    );
    let rec = opened.dir.write_output("x/a.bin", b"aaaa").unwrap();
    assert_eq!(rec.size, 4);
    assert!(opened.dir.output_done("x/a.bin").unwrap());
    // A writer died mid-file: the partial exists, nothing is recorded.
    let partial = opened.dir.path().join("x/b.bin.partial");
    fs::write(&partial, b"half").unwrap();
    assert!(!opened.dir.output_done("x/b.bin").unwrap());
    drop(opened);

    let mut resumed = open(&dump, &root, &table, &no_progress).unwrap();
    assert_eq!(resumed.state, DirState::Resume);
    assert!(!partial.exists(), "stray partials are swept");
    assert!(resumed.dir.output_done("x/a.bin").unwrap());
    assert!(!resumed.dir.output_done("x/b.bin").unwrap());
    resumed.dir.write_output("x/b.bin", b"bbbbbb").unwrap();

    // A tampered output no longer counts as done.
    fs::write(resumed.dir.path().join("x/a.bin"), b"AAAA").unwrap();
    assert!(!resumed.dir.output_done("x/a.bin").unwrap());

    let again = open(&dump, &root, &table, &no_progress).unwrap();
    let outputs: Vec<_> = again
        .dir
        .manifest()
        .outputs
        .iter()
        .map(|o| (o.path.as_str(), o.size))
        .collect();
    assert_eq!(outputs, [("x/a.bin", 4), ("x/b.bin", 6)]);

    for bad in [
        "",
        "/abs",
        "../x",
        "a/../b",
        "./a",
        "a\\b",
        "manifest.json",
        "x.partial",
    ] {
        let mut dir = open(&dump, &root, &table, &no_progress).unwrap().dir;
        let err = dir.write_output(bad, b"x").unwrap_err();
        assert_eq!(err.code(), "DISC-E-BAD-OUTPUT-PATH", "{bad}: {err}");
    }
}

/// `git init` in `dir`. A push from a linked worktree runs its hook, and so
/// these tests, with `GIT_DIR` naming the real repo: left in, this would init
/// that one instead and set `core.bare` in its config.
fn git_init(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    let ok = Command::new("git")
        .args(["init", "-q"])
        .env_remove("GIT_DIR")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_WORK_TREE")
        .current_dir(dir)
        .status()
        .unwrap()
        .success();
    assert!(ok);
}

#[test]
fn a_cache_root_inside_a_git_repo_is_refused_with_its_code() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    git_init(&repo);
    // Joined a folder at a time: the message shows the platform's separators.
    let inside = repo.join("dev-data").join("app").join("disc-cache");
    let err = CacheRoot::checked(&inside).unwrap_err();
    assert_eq!(err.code(), "DISC-E-CACHE-IN-CHECKOUT");
    let msg = err.to_string();
    assert!(msg.contains(&inside.display().to_string()), "{msg}");
    assert!(
        msg.contains("may not live inside a source checkout"),
        "{msg}"
    );
    assert!(!inside.exists(), "nothing created");
    match err {
        DiscError::InCheckout { repo: found, .. } => assert_eq!(found, repo),
        other => panic!("{other}"),
    }

    // The repo itself and the dev env route too. The release route looks no
    // higher than its data root (AB.18): `a_release_root_under_a_home_kept_in_git_extracts`.
    assert!(CacheRoot::checked(&repo).is_err());
    let dev = CacheRoot::resolve(RootMode::Dev {
        cache_dir: Some(inside.clone().into()),
    });
    assert!(matches!(dev, Err(DiscError::InCheckout { .. })));

    // A root checked before a repo appeared around it is refused at use.
    let later = tmp.path().join("later");
    let root = CacheRoot::checked(later.join("disc-cache")).unwrap();
    git_init(&later);
    let dump = make_dump(&tmp.path().join("d"), "01.00");
    let err = open(&dump, &root, &[], &no_progress).unwrap_err();
    assert_eq!(err.code(), "DISC-E-CACHE-IN-CHECKOUT");
}

/// openspec AB.18, option (a): a release root refuses only a `.git` at or
/// below app's data root, so a home folder kept under git (`git init ~`)
/// still extracts; the same folder as a dev root is refused, and a `.git` in
/// the data root or the extract folder is refused in release too, at resolve
/// and at use.
#[test]
fn a_release_root_under_a_home_kept_in_git_extracts() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    git_init(&home);
    let data_root = home.join("Library/Application Support/app");
    let release = || {
        CacheRoot::resolve(RootMode::Release {
            data_root: data_root.clone(),
        })
    };
    let dump = make_dump(&tmp.path().join("d"), "01.00");
    let table = table_for(&dump, "01.00");

    let root = release().unwrap();
    assert_eq!(root.path(), data_root.join("disc-cache"));
    let mut opened = open(&dump, &root, &table, &no_progress).unwrap();
    assert_eq!(opened.state, DirState::Fresh);
    write_roster(&mut opened.dir, IrFormat::Ron).unwrap();
    assert_eq!(
        open(&dump, &root, &table, &no_progress).unwrap().state,
        DirState::Current
    );

    let dev = CacheRoot::resolve(RootMode::Dev {
        cache_dir: Some(data_root.join("disc-cache").into()),
    });
    match dev {
        Err(DiscError::InCheckout { repo, .. }) => assert_eq!(repo, home),
        other => panic!("{other:?}"),
    }

    // A `.git` that appears in the data root after the resolve: refused at use.
    git_init(&data_root);
    let err = open(&dump, &root, &table, &no_progress).unwrap_err();
    assert_eq!(err.code(), "DISC-E-CACHE-IN-CHECKOUT");
    match release() {
        Err(DiscError::InCheckout { repo, .. }) => assert_eq!(repo, data_root),
        other => panic!("{other:?}"),
    }
    fs::remove_dir_all(data_root.join(".git")).unwrap();
    release().unwrap();
    // And one in the extract folder itself.
    git_init(&data_root.join("disc-cache"));
    match release() {
        Err(DiscError::InCheckout { repo, .. }) => assert_eq!(repo, data_root.join("disc-cache")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_cache_root_overlapping_the_dump_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let table = table_for(&dump, "01.00");
    for root in [
        dump.join("PS3_GAME/cache"),
        dump.clone(),
        tmp.path().to_path_buf(),
    ] {
        let root = CacheRoot::checked(&root).unwrap();
        let err = open(&dump, &root, &table, &no_progress).unwrap_err();
        assert_eq!(err.code(), "DISC-E-CACHE-OVERLAPS-DUMP", "{err}");
    }
}

/// macOS firmlinks: `/System/Volumes/Data/private/...` is `/private/...`, but
/// `realpath` doesn't fold it, so only an identity check sees the overlap.
#[cfg(target_os = "macos")]
#[test]
fn a_cache_root_spelled_through_a_firmlink_is_still_inside_the_dump() {
    let data = Path::new("/System/Volumes/Data");
    if !data.is_dir() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00").canonicalize().unwrap();
    let table = table_for(&dump, "01.00");
    let firm = data.join(dump.strip_prefix("/").unwrap());
    assert!(firm.is_dir(), "{}", firm.display());
    for root in [firm.join("disc-cache"), firm.clone()] {
        let root = CacheRoot::checked(&root).unwrap();
        for known in [&table[..], &[]] {
            let err = open(&dump, &root, known, &no_progress).unwrap_err();
            assert_eq!(err.code(), "DISC-E-CACHE-OVERLAPS-DUMP", "{err}");
        }
    }
    // And a dump spelled through the firmlink, inside a plainly spelled root.
    let err = open(
        &firm,
        &CacheRoot::checked(tmp.path()).unwrap(),
        &table,
        &no_progress,
    )
    .unwrap_err();
    assert_eq!(err.code(), "DISC-E-CACHE-OVERLAPS-DUMP", "{err}");
    let mut names: Vec<_> = fs::read_dir(&dump)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["PS3_GAME"]);
}

/// A re-dump or a `cp -p` of another dump keeps the disc's mtimes, so a
/// same-size change with its mtime put back must still be read.
#[test]
fn a_same_size_change_with_its_mtime_restored_is_read_again() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let f = dump.join("PS3_GAME/USRDIR/movies/x.mov");
    // A whole-second 2012 stamp, like every file on the Giants disc.
    let disc_time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_344_622_654);
    let stamp = |t| {
        fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(t)
            .unwrap()
    };
    stamp(disc_time);
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());
    let first = open(&dump, &root, &table, &no_progress).unwrap();
    assert_eq!(first.state, DirState::Fresh);
    assert_eq!(
        open(&dump, &root, &table, &no_progress)
            .unwrap()
            .files_cached,
        CACHED
    );

    fs::write(&f, vec![0u8; 3000]).unwrap();
    stamp(disc_time);
    assert_eq!(fs::metadata(&f).unwrap().modified().unwrap(), disc_time);
    let err = open(&dump, &root, &table, &no_progress).unwrap_err();
    assert_eq!(err.code(), "DISC-E-UNKNOWN-DUMP", "{err}");
}

#[test]
fn a_dump_missing_its_pieces_is_unreadable_and_named() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let root = root_in(tmp.path());
    fs::remove_dir_all(dump.join("PS3_GAME/USRDIR")).unwrap();
    let err = open(&dump, &root, &[], &no_progress).unwrap_err();
    assert_eq!(err.code(), "DISC-E-DUMP-UNREADABLE");
    assert!(err.to_string().contains("USRDIR"), "{err}");
    fs::remove_file(dump.join("PS3_GAME/PARAM.SFO")).unwrap();
    let err = open(&dump, &root, &[], &no_progress).unwrap_err();
    assert!(err.to_string().contains("PARAM.SFO"), "{err}");
    assert!(reports(&root).is_empty());
}

#[test]
fn an_oversized_param_sfo_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let sfo = dump.join("PS3_GAME/PARAM.SFO");
    let mut bytes = fs::read(&sfo).unwrap();
    bytes.resize(64 * 1024 + 1, 0);
    fs::write(&sfo, bytes).unwrap();
    let err = open(&dump, &root_in(tmp.path()), &[], &no_progress).unwrap_err();
    assert_eq!(err.code(), "DISC-E-DUMP-UNREADABLE");
    assert!(err.to_string().contains("larger than"), "{err}");
}

/// A link in the dump, to a file or a folder, is refused and never read.
#[cfg(unix)]
#[test]
fn a_link_in_the_dump_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("f"), b"not the dump's").unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let link = dump.join("PS3_GAME/USRDIR/movies/link");
    for to in [outside.join("f"), outside] {
        std::os::unix::fs::symlink(&to, &link).unwrap();
        let err = dump::scan(&dump, &HashCache::default(), &no_progress).unwrap_err();
        assert_eq!(err.code(), "DISC-E-DUMP-UNREADABLE");
        assert!(err.to_string().contains("not a regular file"), "{err}");
        fs::remove_file(&link).unwrap();
    }
}

type Snapshot = BTreeMap<PathBuf, Option<(u64, Sha256, SystemTime)>>;

fn snapshot(dir: &Path, out: &mut Snapshot) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let meta = fs::symlink_metadata(&p).unwrap();
        if meta.is_dir() {
            out.insert(p.clone(), None);
            snapshot(&p, out);
        } else {
            let bytes = fs::read(&p).unwrap();
            let sha = Sha256(<sha2::Sha256 as sha2::Digest>::digest(&bytes).into());
            out.insert(p, Some((meta.len(), sha, meta.modified().unwrap())));
        }
    }
}

#[cfg(unix)]
fn set_read_only(dir: &Path, read_only: bool) {
    use std::os::unix::fs::PermissionsExt;
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            set_read_only(&p, read_only);
        } else {
            let mode = if read_only { 0o444 } else { 0o644 };
            fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
        }
    }
    let mode = if read_only { 0o555 } else { 0o755 };
    fs::set_permissions(dir, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_run_leaves_the_dump_exactly_as_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let table = table_for(&dump, "01.00");
    let root = root_in(tmp.path());
    let mut before = Snapshot::new();
    snapshot(&dump, &mut before);

    // Read-only on disk, so any write into the dump would fail the run.
    #[cfg(unix)]
    set_read_only(&dump, true);
    let run = || -> skylander_disc_reader::Result<()> {
        let mut opened = open(&dump, &root, &table, &no_progress)?;
        write_roster(&mut opened.dir, IrFormat::Ron)?;
        open(&dump, &root, &table, &no_progress)?;
        open(&dump, &root, &[], &no_progress).unwrap_err();
        Ok(())
    };
    let result = run();
    #[cfg(unix)]
    set_read_only(&dump, false);
    result.unwrap();

    let mut after = Snapshot::new();
    snapshot(&dump, &mut after);
    assert_eq!(before, after);
}
