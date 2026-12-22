//! The dev CLI on a synthetic dump, which no known table holds.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

mod common;
use common::make_dump;

/// The CLI run in `dir`, which holds the only `.env.dev` it can read.
fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_skylander-disc-reader"))
        .args(args)
        .current_dir(dir)
        .env_remove("DISC_CACHE_DIR")
        .output()
        .unwrap()
}

/// `identify` names the disc before it refuses it: that line is how a dump
/// that isn't in the table says which one it is.
#[test]
fn a_refused_dump_is_named_first() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let cache = tmp.path().join("out").join("cache");
    fs::write(
        tmp.path().join(".env.dev"),
        format!("OTHER=x\nDISC_CACHE_DIR={}\n", cache.display()),
    )
    .unwrap();
    for verb in ["identify", "roster"] {
        let out = run(tmp.path(), &[verb, dump.to_str().unwrap()]);
        let (stdout, stderr) = (
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        );
        assert_eq!(out.status.code(), Some(1), "{verb}: {stderr}");
        assert!(
            stdout.starts_with("identity    BLUS30968 01.00 "),
            "{verb}: {stdout}"
        );
        assert!(stderr.contains("DISC-E-UNKNOWN-DUMP"), "{verb}: {stderr}");
        assert!(!cache.exists(), "{verb}: nothing in the cache");
    }
    let reports = fs::read_dir(tmp.path().join("out")).unwrap().count();
    assert_eq!(reports, 2, "a report a run, beside the cache root");
}

#[test]
fn no_cache_folder_and_bad_arguments_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path(), "01.00");
    let out = run(tmp.path(), &["identify", dump.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("DISC-E-NO-CACHE-DIR"), "{stderr}");
    assert_eq!(run(tmp.path(), &["extract", "x"]).status.code(), Some(2));
}
