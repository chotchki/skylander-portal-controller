//! The hats' part on a synthetic dump (openspec AS.2103): two hat archives
//! built in code, one holding a script entry, one a script entry beside
//! placed models, the rest of the 96 named missing; a second run keeps it;
//! a file gone reads it again; a dump with none records no file; one that
//! won't unpack fails the part alone. The real dump's is `giants_hats`.

use std::fs;
use std::path::{Path, PathBuf};

use guac_extract::hats::{self, HatRecord, PART, RECORD, model_path};
use guac_extract::intros::IrFormat;
use guac_extract::known::KnownDump;
use guac_extract::stages::{ScriptStage, hat_part};
use guac_extract::{ExtractRoot, IdentityDir, open};
use guac_formats::iga::builder::IgaBuilder;
use guac_formats::sfo::builder::SfoBuilder;

fn dump_with(tmp: &Path, edit: impl FnOnce(&Path)) -> PathBuf {
    let dump = tmp.join("dump");
    let usr = dump.join("PS3_GAME/USRDIR");
    fs::create_dir_all(usr.join("outfit")).unwrap();
    fs::write(
        dump.join("PS3_GAME/PARAM.SFO"),
        SfoBuilder::disc_game("BLUS30968", "01.00", "01.00").build(),
    )
    .unwrap();
    edit(&usr);
    dump
}

fn opened(tmp: &Path, dump: &Path) -> IdentityDir {
    let scan = guac_extract::dump::scan(dump, &Default::default(), &|_| {}).unwrap();
    let known = vec![KnownDump {
        title_id: "BLUS30968",
        app_ver: "01.00",
        manifest_hash: Box::leak(scan.identity.manifest_hash.to_string().into_boxed_str()),
        source: "test",
    }];
    let root = ExtractRoot::checked(tmp.join("out/extract")).unwrap();
    open(dump, &root, &known, &|_| {}).unwrap().dir
}

fn one(level: &[u8]) -> Vec<u8> {
    IgaBuilder::new().lzma("level.bld", level).build()
}

/// openspec AS.2103: each hat's entry lands raw beside the scripts part's,
/// a hat's placed models (the levels' stage sample: two read, one refused
/// by name) at its own model path with their textures, the record naming
/// what landed and the 94 missing; a second run keeps it, writing nothing;
/// a file gone reads the part again; an older record's shape reads it again.
#[test]
fn the_hats_land_by_the_extracts_own_readers_and_a_second_run_keeps_it() {
    let tmp = tempfile::tempdir().unwrap();
    let script = guac_formats::script::builder::creature().0;
    let models =
        guac_formats::level::builder::stage_level(&guac_formats::level::builder::stage_sample());
    let dump = dump_with(tmp.path(), |usr| {
        fs::write(usr.join(hats::archive(0)), one(&script)).unwrap();
        fs::write(usr.join(hats::archive(7)), one(&models)).unwrap();
    });
    let usr = dump.join("PS3_GAME/USRDIR");
    let mut dir = opened(tmp.path(), &dump);
    let mut st = ScriptStage::default();
    hat_part(&mut dir, &usr, IrFormat::Ron, &mut st).unwrap();
    let h = st.hats.clone();
    assert!(st.failed.is_empty(), "{:?}", st.failed);
    assert!(h.read && !h.kept);
    assert_eq!(h.hats, 2);
    assert_eq!(h.missing.len(), hats::COUNT - 2);
    assert_eq!(h.models, 2, "the gourd and the chest");
    assert!(h.textures > 0);
    assert_eq!(h.refused.len(), 1, "{:?}", h.refused);
    assert!(h.refused[0].0.starts_with("outfit/hat_007.bld: model "));
    let files = dir.manifest().parts[PART].clone();
    for rel in [
        "scripts/hat_000.igz".to_owned(),
        "scripts/hat_007.igz".to_owned(),
        model_path(IrFormat::Ron, &hats::archive(7)),
        RECORD.to_owned(),
    ] {
        assert!(files.contains(&rel), "{rel} in {files:?}");
        assert!(dir.path().join(&rel).is_file(), "{rel}");
    }
    assert_eq!(
        fs::read(dir.path().join("scripts/hat_000.igz")).unwrap(),
        script
    );
    assert!(
        !files.contains(&model_path(IrFormat::Ron, &hats::archive(0))),
        "a hat placing no model writes none"
    );
    let record: HatRecord =
        serde_json::from_slice(&fs::read(dir.path().join(RECORD)).unwrap()).unwrap();
    assert_eq!(record.hats.len(), 2);
    assert_eq!(record.missing.len(), hats::COUNT - 2);
    assert!(!record.hats[0].scripts.is_empty());
    assert_eq!(record.hats[1].models.len(), 2);
    let read: guac_ir::spawn::SpawnModels = IrFormat::Ron
        .decode(&dir, &model_path(IrFormat::Ron, &hats::archive(7)))
        .unwrap();
    assert_eq!(read.props.len(), 2);

    let written = st.hats.files.written;
    let mut again = ScriptStage::default();
    hat_part(&mut dir, &usr, IrFormat::Ron, &mut again).unwrap();
    assert!(again.hats.kept && !again.hats.read);
    assert_eq!(
        (again.hats.files.written, again.hats.files.kept),
        (0, written)
    );

    fs::remove_file(dir.path().join("scripts/hat_007.igz")).unwrap();
    let mut gone = ScriptStage::default();
    hat_part(&mut dir, &usr, IrFormat::Ron, &mut gone).unwrap();
    assert!(gone.hats.read && !gone.hats.kept);
    assert!(dir.path().join("scripts/hat_007.igz").is_file());

    let mut older = dir.manifest().parts[PART].clone();
    let at = older.iter().position(|f| f == RECORD).unwrap();
    let bytes = fs::read(dir.path().join(RECORD)).unwrap();
    dir.write_output("hats/hats.json", &bytes).unwrap();
    older[at] = "hats/hats.json".to_owned();
    dir.record_part(PART, older).unwrap();
    let mut third = ScriptStage::default();
    hat_part(&mut dir, &usr, IrFormat::Ron, &mut third).unwrap();
    assert!(third.hats.read && !third.hats.kept);
    assert!(dir.manifest().parts[PART].contains(&RECORD.to_owned()));
}

/// A dump with no hat records the part with no file; one whose hat won't
/// unpack fails the part alone, by name, and records nothing.
#[test]
fn no_hats_record_nothing_and_a_broken_one_fails_the_part_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = dump_with(tmp.path(), |_| {});
    let mut dir = opened(tmp.path(), &dump);
    let mut st = ScriptStage::default();
    hat_part(
        &mut dir,
        &dump.join("PS3_GAME/USRDIR"),
        IrFormat::Ron,
        &mut st,
    )
    .unwrap();
    assert!(st.hats.read, "{:?}", st.failed);
    assert!(dir.manifest().parts[PART].is_empty());

    let tmp = tempfile::tempdir().unwrap();
    let dump = dump_with(tmp.path(), |usr| {
        fs::write(
            usr.join(hats::archive(0)),
            one(&guac_formats::script::builder::creature().0),
        )
        .unwrap();
        fs::write(usr.join(hats::archive(3)), b"not an archive").unwrap();
    });
    let mut dir = opened(tmp.path(), &dump);
    let mut st = ScriptStage::default();
    hat_part(
        &mut dir,
        &dump.join("PS3_GAME/USRDIR"),
        IrFormat::Ron,
        &mut st,
    )
    .unwrap();
    assert!(!st.hats.read);
    assert_eq!(st.failed.len(), 1);
    assert_eq!(st.failed[0].archive, hats::archive(3));
    assert!(!dir.manifest().parts.contains_key(PART));
    assert!(!dir.path().join("scripts/hat_000.igz").exists(), "half in");
}

/// openspec AS.2631: the part reports each hat as it reads it and as it
/// writes its files, from none to all of the dump's, so the TV's getting-ready line names it on a bar of
/// its own; a part kept reports nothing.
#[test]
fn the_hats_part_reports_each_hat_it_reads_and_nothing_kept() {
    use guac_extract::stages::{Event, hat_part_with};
    let tmp = tempfile::tempdir().unwrap();
    let script = guac_formats::script::builder::creature().0;
    let dump = dump_with(tmp.path(), |usr| {
        fs::write(usr.join(hats::archive(0)), one(&script)).unwrap();
        fs::write(usr.join(hats::archive(3)), one(&script)).unwrap();
    });
    let usr = dump.join("PS3_GAME/USRDIR");
    let mut dir = opened(tmp.path(), &dump);
    let seen = std::sync::Mutex::new(Vec::new());
    let send = |e: Event| {
        if let Event::Hats { done, total } = e {
            seen.lock().unwrap().push((done, total));
        }
    };
    let mut st = ScriptStage::default();
    hat_part_with(&mut dir, &usr, IrFormat::Ron, &mut st, &send).unwrap();
    assert!(st.hats.read);
    // Each hat as it's read, then as its files are written, then done.
    assert_eq!(
        *seen.lock().unwrap(),
        [(0, 4), (1, 4), (2, 4), (3, 4), (4, 4)]
    );
    seen.lock().unwrap().clear();
    let mut again = ScriptStage::default();
    hat_part_with(&mut dir, &usr, IrFormat::Ron, &mut again, &send).unwrap();
    assert!(again.hats.kept);
    assert!(seen.lock().unwrap().is_empty(), "a kept part reported");
}

/// openspec AS.2631: a dump with no hat reports no hat line.
#[test]
fn a_dump_without_hats_reports_no_hat_line() {
    use guac_extract::stages::{Event, hat_part_with};
    let tmp = tempfile::tempdir().unwrap();
    let dump = dump_with(tmp.path(), |_| {});
    let usr = dump.join("PS3_GAME/USRDIR");
    let mut dir = opened(tmp.path(), &dump);
    let seen = std::sync::Mutex::new(0);
    let send = |e: Event| {
        if matches!(e, Event::Hats { .. }) {
            *seen.lock().unwrap() += 1;
        }
    };
    let mut st = ScriptStage::default();
    hat_part_with(&mut dir, &usr, IrFormat::Ron, &mut st, &send).unwrap();
    assert_eq!(*seen.lock().unwrap(), 0);
}
