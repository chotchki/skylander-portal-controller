//! `skylander-disc-reader`: the reader from a terminal, a dev tool. The cache
//! root is `DISC_CACHE_DIR` (the environment, else `.env.dev` in the current
//! folder), required, outside any git working tree.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use skylander_disc_reader::format::IrFormat;
use skylander_disc_reader::known::KNOWN_DUMPS;
use skylander_disc_reader::{CacheRoot, DirState, DiscError, Opened, RootMode, driver, open};

const USAGE: &str = "\
usage: skylander-disc-reader identify <dump-dir>
       skylander-disc-reader roster <dump-dir>
       skylander-disc-reader [--help | --version]

Reads your own Skylanders disc dump. The dump is never written.

  identify   hash the dump (the folder holding PS3_GAME), print which disc it
             is, check it against the known dumps and open its folder under
             DISC_CACHE_DIR; an unknown dump exits 1 and gets a report of
             names, sizes and hashes beside that folder
  roster     identify, then read the figures the disc defines into
             ir/roster.ron and each one's portrait into portraits/<id>.png in
             the dump's folder
";

/// The environment, else `.env.dev` in the current folder.
fn dev_var(key: &str) -> Option<OsString> {
    if let Some(v) = std::env::var_os(key) {
        return Some(v);
    }
    let text = std::fs::read_to_string(".env.dev").ok()?;
    text.lines().find_map(|line| {
        let (k, v) = line.trim().split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').into())
    })
}

/// Opens the dump's cache folder, printing which disc it is first, a refused
/// one included.
fn identified(dump: &Path) -> Result<Opened, DiscError> {
    let root = CacheRoot::resolve(RootMode::Dev {
        cache_dir: dev_var("DISC_CACHE_DIR"),
    })?;
    let opened = open(dump, &root, KNOWN_DUMPS, &|_| {});
    let identity = match &opened {
        Ok(o) => Some(&o.dir.manifest().identity),
        Err(DiscError::UnknownDump { identity, .. }) => Some(identity),
        Err(_) => None,
    };
    if let Some(id) = identity {
        println!(
            "identity    {} {} {}",
            id.title_id, id.app_ver, id.manifest_hash
        );
    }
    opened
}

fn identify(dump: &Path) -> Result<(), DiscError> {
    let started = Instant::now();
    let opened = identified(dump)?;
    println!("cache       {}", opened.dir.path().display());
    let state = match &opened.state {
        DirState::Fresh => "fresh".to_owned(),
        DirState::Current => "current".to_owned(),
        DirState::Resume => "resume".to_owned(),
        DirState::Rebuilt(why) => format!("rebuilt ({why:?})"),
    };
    println!("state       {state}");
    println!(
        "hashed      {} files, {} bytes; {} from the cache; {:.1} s",
        opened.files_hashed,
        opened.bytes_hashed,
        opened.files_cached,
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

fn roster(dump: &Path) -> Result<(), DiscError> {
    let mut opened = identified(dump)?;
    let done = driver::write_roster(&mut opened.dir, IrFormat::Ron)?;
    println!(
        "roster      {} figures, {} languages, {} portraits",
        done.roster.figures.len(),
        done.roster.languages.len(),
        done.portraits
    );
    println!(
        "files       {} written, {} already there, {} bytes",
        done.files.written, done.files.kept, done.files.bytes
    );
    println!("cache       {}", opened.dir.path().display());
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] | ["-h" | "--help"] => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        ["-V" | "--version"] => {
            println!(
                "skylander-disc-reader {} (layout v{}, IR v{})",
                env!("CARGO_PKG_VERSION"),
                skylander_disc_reader::LAYOUT_VERSION,
                skylander_disc_reader::IR_VERSION
            );
            return ExitCode::SUCCESS;
        }
        ["identify", dump] => identify(Path::new(dump)),
        ["roster", dump] => roster(Path::new(dump)),
        _ => {
            eprint!(
                "skylander-disc-reader: unknown arguments `{}`\n\n{USAGE}",
                args.join(" ")
            );
            return ExitCode::from(2);
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("skylander-disc-reader: {e}");
            ExitCode::FAILURE
        }
    }
}
