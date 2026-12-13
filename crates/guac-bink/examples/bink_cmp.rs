//! guac-bink's decode of Bink movies against a reference decoder's, a file at a
//! time (openspec AW.8), run by hand:
//!
//! ```text
//! cargo run -p guac-bink --all-features --profile disc --example bink_cmp -- \
//!     <video|audio> <file or folder> [options]
//! ```
//!
//! A folder means every Bink file under it, found by its first bytes. One line
//! a file (a track, for sound), then a total. Bink 2 `g` and `i` pictures are
//! decoded with the open reference's V14 and V18 faults reproduced
//! (`harness::compare_video_like_the_reference`), so equal bytes are asked;
//! `--shipping` compares the decoder as it ships, which the reference doesn't
//! measure there, and each such line points at the judge. The faults'
//! switches need `test-fixtures`, which the manifest's `required-features`
//! asks of this example; a build of the crate with `harness` alone has none.
//!
//! Exit status: 0 when something compared equal and nothing differed, failed
//! or was unsupported, 1 on any difference or error, 2 when nothing differed
//! or failed but something was unsupported (a decoder not written yet) or
//! nothing compared at all (every track skipped), 64 on bad arguments.
//! Nothing decoded is written anywhere.
//!
//! `bink_cmp judge <file> <first> <count>` (openspec AW.17) runs those frames
//! through RAD's converter and compares them with the reference's planes (or
//! ours, `--planes ours`) put through RAD's exact arithmetic: one line a
//! frame, then the run's. RAD's frames land under `GUAC_BINK_RAD_OUT` and are
//! removed once read. Exit status 0 when every frame equals RAD's, 2 when our
//! side refused the movie by name, 1 otherwise.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use guac_bink::compare::tolerance_ok;
use guac_bink::harness::{
    self, AudioOutcome, BinkFile, DEFAULT_HEAD_TOLERANCE, DEFAULT_STALL, DEFAULT_TOLERANCE,
    Options, Verdict, bink_files,
};

const USAGE: &str = "\
usage: bink_cmp <video|audio> <file or folder> [options]
       bink_cmp judge <file> <first> <count> [judge options]

  --jobs N          files compared at once (default 2)
  --frames N        stop each file after N frames
  --only TAGS       only these families or revisions, comma-separated:
                    BIK, KB2, BIKi, KB2f, KB2g, KB2i
  --track N         sound: only the track at position N (default every track)
  --tolerance F     sound: the largest difference still equal, in float units
                    (default 2e-5, audio.md's pass); whatever the tolerance,
                    every value must also be within 1 as 16-bit
  --head-tolerance F
                    sound: the same at a track's first 4 samples a channel
                    (default 1e-4, audio.md's pass there)
  --stall N         seconds the reference may write nothing before it is
                    stopped and called stalled (default 60)
  --reference-only  video: read the reference's frames without decoding ours
  --shipping        video: our decoder as it ships, without the reference's
                    V14 and V18 faults (Bink 2 g and i: RAD's to judge)

References: GUAC_FFMPEG (default /opt/homebrew/bin/ffmpeg) for Bink 1 pictures
and all sound, GUAC_BINK2_REF for Bink 2 pictures (no default), each from the
environment or the repo's .env.dev. Bink 2 g and i are decoded with the
reference's V14 and V18 faults on, equal bytes asked; a picture the reference
can't measure says why and names the judge.

judge: frames <first> to <first>+<count>-1 by RAD's converter (the program
GUAC_BINK_RAD_FRAMES names, writing under GUAC_BINK_RAD_OUT; no defaults)
against planes put through RAD's exact arithmetic, the player's conversion's
distance beside it.
  --planes P        reference (default) or ours
  --stall N         seconds the reference may write nothing (default 60)
  --timeout N       seconds RAD may take over the run (default 600)";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Video,
    Audio,
}

struct Args {
    mode: Mode,
    root: PathBuf,
    jobs: usize,
    only: Vec<String>,
    track: Option<usize>,
    /// Video: the decoder as it ships rather than like the reference.
    shipping: bool,
    opts: Options,
}

fn parse(mut raw: impl Iterator<Item = OsString>) -> Result<Args, String> {
    let mode = match raw.next().as_ref().and_then(|a| a.to_str()) {
        Some("video") => Mode::Video,
        Some("audio") => Mode::Audio,
        _ => return Err("the first argument is video or audio".into()),
    };
    let root = PathBuf::from(raw.next().ok_or("no file or folder given")?);
    let mut args = Args {
        mode,
        root,
        jobs: 2,
        only: Vec::new(),
        track: None,
        shipping: false,
        opts: Options {
            env: harness::dev_env,
            ..Options::default()
        },
    };
    while let Some(flag) = raw.next() {
        let flag = flag.to_string_lossy().into_owned();
        if flag == "--reference-only" || flag == "--shipping" {
            if mode != Mode::Video {
                return Err(format!("{flag} is for video"));
            }
            if flag == "--shipping" {
                args.shipping = true;
            } else {
                args.opts.reference_only = true;
            }
            continue;
        }
        let value = raw
            .next()
            .ok_or_else(|| format!("{flag} needs a value"))?
            .to_string_lossy()
            .into_owned();
        let number = |what: &str| -> Result<usize, String> {
            value
                .parse::<usize>()
                .map_err(|_| format!("{what} takes a whole number, not {value:?}"))
        };
        match flag.as_str() {
            "--jobs" => args.jobs = number("--jobs")?.max(1),
            "--frames" => {
                let n = number("--frames")?;
                if n == 0 {
                    return Err("--frames takes 1 or more".into());
                }
                args.opts.frames = Some(u32::try_from(n).unwrap_or(u32::MAX));
            }
            "--only" => {
                for tag in value.split(',').filter(|t| !t.is_empty()) {
                    let family = tag.get(..3);
                    if !matches!(family, Some("BIK" | "KB2")) || tag.len() > 4 {
                        return Err(format!(
                            "--only takes BIK, KB2 or one of them and a letter, not {tag:?}"
                        ));
                    }
                    args.only.push(tag.to_string());
                }
            }
            "--track" if mode == Mode::Audio => args.track = Some(number("--track")?),
            "--tolerance" | "--head-tolerance" if mode == Mode::Audio => {
                let t = value
                    .parse::<f64>()
                    .ok()
                    .filter(|t| tolerance_ok(*t))
                    .ok_or_else(|| {
                        format!("{flag} takes a finite number of 0 or more, not {value:?}")
                    })?;
                if flag == "--tolerance" {
                    args.opts.tolerance = t;
                } else {
                    args.opts.head_tolerance = t;
                }
            }
            "--stall" => {
                let n = number("--stall")?;
                if n == 0 {
                    return Err("--stall takes 1 or more".into());
                }
                args.opts.stall = Duration::from_secs(n as u64);
            }
            _ => {
                return Err(format!(
                    "{flag} isn't an option of {}",
                    match mode {
                        Mode::Video => "video",
                        Mode::Audio => "audio",
                    }
                ));
            }
        }
    }
    Ok(args)
}

/// Whether `tags` (empty: every file) take a file of this magic.
fn wanted(tags: &[String], f: &BinkFile) -> bool {
    tags.is_empty() || tags.iter().any(|t| f.tag().starts_with(t.as_str()))
}

#[derive(Default)]
struct Tally {
    units: u64,
    equal: u64,
    differs: u64,
    unsupported: u64,
    skipped: u64,
    errors: u64,
    frames: u64,
}

impl Tally {
    fn add(&mut self, v: Verdict, frames: u64) {
        self.units += 1;
        self.frames += frames;
        match v {
            Verdict::Equal => self.equal += 1,
            Verdict::Differs => self.differs += 1,
            Verdict::Unsupported => self.unsupported += 1,
            Verdict::Skipped => self.skipped += 1,
            Verdict::Error => self.errors += 1,
        }
    }
}

/// The lines for one file, and its verdicts with the frames each compared.
fn run(args: &Args, file: &BinkFile, name: &str) -> Vec<(String, Verdict, u64)> {
    match args.mode {
        Mode::Video => {
            // The line names RAD's judge itself wherever the reference
            // measured nothing.
            let r = if args.shipping {
                harness::compare_video(&file.path, &args.opts)
            } else {
                harness::compare_video_like_the_reference(&file.path, &args.opts)
            };
            vec![(r.line(name), r.verdict(), u64::from(r.compared))]
        }
        Mode::Audio => {
            let one = |track| {
                let r = harness::compare_audio(&file.path, track, &args.opts);
                let frames = match &r.outcome {
                    AudioOutcome::Equal { .. } | AudioOutcome::Differs { .. } => {
                        u64::from(r.frames_read)
                    }
                    _ => 0,
                };
                (r.line(name), r.verdict(), frames, r)
            };
            if let Some(t) = args.track {
                let (line, v, n, _) = one(t);
                return vec![(line, v, n)];
            }
            // Every track: the first report says how many there are.
            let (line, v, n, first) = one(0);
            let tracks = match first.outcome {
                AudioOutcome::NoTrack { tracks: 0 } => {
                    return vec![(format!("{name}  no audio tracks"), Verdict::Skipped, 0)];
                }
                _ => first.movie.map_or(1, |m| m.tracks),
            };
            let mut out = vec![(line, v, n)];
            for t in 1..tracks {
                let (line, v, n, _) = one(t);
                out.push((line, v, n));
            }
            out
        }
    }
}

fn display_name(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) if !rel.as_os_str().is_empty() => rel.display().to_string(),
        _ => path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        ),
    }
}

fn main() -> ExitCode {
    let mut raw = std::env::args_os().skip(1).peekable();
    if raw.next_if(|a| a == "judge").is_some() {
        return judge_cmd::main(raw);
    }
    let args = match parse(raw) {
        Ok(a) => a,
        Err(why) => {
            eprintln!("bink_cmp: {why}\n\n{USAGE}");
            return ExitCode::from(64);
        }
    };
    let files: Vec<BinkFile> = match bink_files(&args.root) {
        Ok(f) => f.into_iter().filter(|f| wanted(&args.only, f)).collect(),
        Err(e) => {
            eprintln!("bink_cmp: {}: {e}", args.root.display());
            return ExitCode::from(1);
        }
    };
    if files.is_empty() {
        eprintln!("bink_cmp: no Bink files under {}", args.root.display());
        return ExitCode::from(1);
    }
    let what = match args.mode {
        Mode::Video if args.opts.reference_only => "the reference's video",
        Mode::Video => "video",
        Mode::Audio => "sound",
    };
    println!(
        "{what} of {} Bink files under {}, {} at a time{}",
        files.len(),
        args.root.display(),
        args.jobs,
        args.opts
            .frames
            .map_or(String::new(), |n| format!(", up to {n} frames each"))
    );
    if args.mode == Mode::Audio
        && (args.opts.tolerance, args.opts.head_tolerance)
            != (DEFAULT_TOLERANCE, DEFAULT_HEAD_TOLERANCE)
    {
        println!(
            "tolerance {:e}, {:e} at a track's first 4 samples a channel",
            args.opts.tolerance, args.opts.head_tolerance
        );
    }
    if args.opts.stall != DEFAULT_STALL {
        println!("stall {} s", args.opts.stall.as_secs());
    }

    let start = Instant::now();
    let next = AtomicUsize::new(0);
    let tally = Mutex::new(Tally::default());
    std::thread::scope(|s| {
        for _ in 0..args.jobs.min(files.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(file) = files.get(i) else { break };
                    let name = display_name(&args.root, &file.path);
                    let lines = run(&args, file, &name);
                    let mut t = tally.lock().unwrap_or_else(|p| p.into_inner());
                    for (line, v, frames) in lines {
                        println!("{line}");
                        t.add(v, frames);
                    }
                }
            });
        }
    });
    let t = tally.into_inner().unwrap_or_else(|p| p.into_inner());
    println!(
        "{}; {:.1} s",
        total_line(&t, files.len(), args.mode, args.opts.reference_only),
        start.elapsed().as_secs_f64()
    );
    ExitCode::from(exit_code(&t))
}

/// The total, but its time.
fn total_line(t: &Tally, files: usize, mode: Mode, reference_only: bool) -> String {
    let units = match mode {
        Mode::Video => String::new(),
        Mode::Audio => format!(", {} tracks", t.units),
    };
    // Reference only compares nothing: its "equal" is a frame count that held,
    // and its frames were only read.
    let (equal, frames) = if reference_only {
        ("counted right", "frames read")
    } else {
        ("equal", "frames compared")
    };
    format!(
        "total: {files} files{units}: {} {equal}, {} differ, {} unsupported, {} skipped, {} \
         errors; {} {frames}",
        t.equal, t.differs, t.unsupported, t.skipped, t.errors, t.frames
    )
}

/// 1 on any difference or error; else 2 when something was unsupported or
/// nothing compared at all (every unit skipped, say a `--track` no file has);
/// else 0. A skipped track beside an equal one counts for nothing.
fn exit_code(t: &Tally) -> u8 {
    if t.differs + t.errors > 0 {
        1
    } else if t.unsupported > 0 || t.equal == 0 {
        2
    } else {
        0
    }
}

/// `bink_cmp judge`: one run of one file through the judge (openspec AW.17).
mod judge_cmd {
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::time::Duration;

    use guac_bink::harness::judge::{
        self, DEFAULT_RAD_TIMEOUT, JudgeOptions, OurPlanes, PlaneSource, ReferencePlanes,
    };
    use guac_bink::harness::{self, DEFAULT_STALL, Env, Verdict};

    use super::USAGE;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Planes {
        Reference,
        Ours,
    }

    #[derive(Debug)]
    pub struct Args {
        pub file: PathBuf,
        pub first: u32,
        pub count: u32,
        pub planes: Planes,
        pub stall: Duration,
        pub timeout: Duration,
    }

    pub fn parse(mut raw: impl Iterator<Item = OsString>) -> Result<Args, String> {
        let file = PathBuf::from(raw.next().ok_or("judge: no file given")?);
        let mut number = |what: &str| -> Result<u32, String> {
            let v = raw
                .next()
                .ok_or_else(|| format!("judge: no {what} given"))?;
            let v = v.to_string_lossy();
            v.parse::<u32>()
                .map_err(|_| format!("judge: {what} takes a whole number, not {v:?}"))
        };
        let first = number("first frame")?;
        let count = number("count")?;
        if count == 0 {
            return Err("judge: count takes 1 or more".into());
        }
        let mut args = Args {
            file,
            first,
            count,
            planes: Planes::Reference,
            stall: DEFAULT_STALL,
            timeout: DEFAULT_RAD_TIMEOUT,
        };
        while let Some(flag) = raw.next() {
            let flag = flag.to_string_lossy().into_owned();
            let value = raw
                .next()
                .ok_or_else(|| format!("{flag} needs a value"))?
                .to_string_lossy()
                .into_owned();
            let seconds = || -> Result<Duration, String> {
                match value.parse::<u64>() {
                    Ok(n) if n > 0 => Ok(Duration::from_secs(n)),
                    _ => Err(format!("{flag} takes a whole number of seconds, 1 or more")),
                }
            };
            match flag.as_str() {
                "--planes" => {
                    args.planes = match value.as_str() {
                        "reference" => Planes::Reference,
                        "ours" => Planes::Ours,
                        _ => {
                            return Err(format!("--planes takes reference or ours, not {value:?}"));
                        }
                    }
                }
                "--stall" => args.stall = seconds()?,
                "--timeout" => args.timeout = seconds()?,
                _ => return Err(format!("{flag} isn't an option of judge")),
            }
        }
        Ok(args)
    }

    /// 0 when every frame equals RAD's, 2 when our side refused the movie by
    /// name, else 1.
    pub fn exit_code(v: Verdict) -> u8 {
        match v {
            Verdict::Equal => 0,
            Verdict::Unsupported => 2,
            _ => 1,
        }
    }

    // `source`, `options` and `run` take the keys as `env` so a test can point
    // them at a fake reference and a folder of its own; `main` passes the
    // process's keys and `.env.dev`.
    pub fn source(a: &Args, env: Env) -> Box<dyn PlaneSource> {
        match a.planes {
            Planes::Reference => Box::new(ReferencePlanes::new(&a.file, env).stall(a.stall)),
            Planes::Ours => Box::new(OurPlanes::new(&a.file)),
        }
    }

    pub fn options(a: &Args, env: Env) -> JudgeOptions {
        JudgeOptions {
            env,
            timeout: a.timeout,
            ..JudgeOptions::default()
        }
    }

    pub fn run(a: &Args, env: Env) -> u8 {
        let mut source = source(a, env);
        let r = judge::judge(&a.file, a.first, a.count, source.as_mut(), &options(a, env));
        for j in &r.frames {
            println!("{j}");
        }
        let name = a.file.file_name().map_or_else(
            || a.file.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        println!("{}", r.line(&name));
        exit_code(r.verdict())
    }

    /// The one line no test runs: `ExitCode::from` of `run`'s status.
    pub fn main(raw: impl Iterator<Item = OsString>) -> ExitCode {
        match parse(raw) {
            Ok(a) => ExitCode::from(run(&a, harness::dev_env)),
            Err(why) => {
                eprintln!("bink_cmp: {why}\n\n{USAGE}");
                ExitCode::from(64)
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn args(list: &[&str]) -> Result<Args, String> {
            parse(list.iter().map(OsString::from))
        }

        #[test]
        fn judge_takes_a_file_a_first_frame_and_a_count() {
            let a = args(&["a movie.mov", "135", "40"]).unwrap();
            assert_eq!(a.file, PathBuf::from("a movie.mov"));
            assert_eq!((a.first, a.count, a.planes), (135, 40, Planes::Reference));
            assert_eq!((a.stall, a.timeout), (DEFAULT_STALL, DEFAULT_RAD_TIMEOUT));
            let a = args(&[
                "m",
                "0",
                "1",
                "--planes",
                "ours",
                "--stall",
                "5",
                "--timeout",
                "90",
            ])
            .unwrap();
            assert_eq!(a.planes, Planes::Ours);
            assert_eq!(a.stall, Duration::from_secs(5));
            assert_eq!(a.timeout, Duration::from_secs(90));
            assert_eq!(
                args(&["m", "0", "1", "--planes", "reference"])
                    .unwrap()
                    .planes,
                Planes::Reference
            );
            // The defaults the usage text names.
            let shown = format!("(default {})", DEFAULT_RAD_TIMEOUT.as_secs());
            assert!(USAGE.contains(&shown), "{shown}");
        }

        #[test]
        fn judge_refuses_bad_arguments() {
            for bad in [
                &[][..],
                &["m"],
                &["m", "0"],
                &["m", "x", "1"],
                &["m", "0", "-1"],
                &["m", "0", "0"],
                &["m", "0", "1", "--planes"],
                &["m", "0", "1", "--planes", "rad"],
                &["m", "0", "1", "--stall", "0"],
                &["m", "0", "1", "--timeout", "1.5"],
                &["m", "0", "1", "--frames", "3"],
            ] {
                assert!(args(bad).is_err(), "{bad:?} was taken");
            }
        }

        #[test]
        fn judge_exits_0_on_equal_and_2_on_unsupported() {
            assert_eq!(exit_code(Verdict::Equal), 0);
            assert_eq!(exit_code(Verdict::Unsupported), 2);
            for v in [Verdict::Differs, Verdict::Error, Verdict::Skipped] {
                assert_eq!(exit_code(v), 1, "{v:?}");
            }
        }

        /// `run` and the two it builds from, against a built movie and fake
        /// keys (unix: the fake reference is a shell script).
        #[cfg(unix)]
        mod wiring {
            use std::os::unix::fs::PermissionsExt;
            use std::path::Path;
            use std::sync::OnceLock;
            use std::time::Instant;

            use guac_bink::Family;
            use guac_bink::fixtures::{FrameSpec, Movie};
            use guac_bink::harness::judge::PlanesError;

            use super::super::*;
            use super::args;

            /// This test binary's own folder under the system's temp dir: an
            /// `Env` is a fn pointer, so the keys find it through a static.
            fn scratch() -> &'static Path {
                static DIR: OnceLock<PathBuf> = OnceLock::new();
                DIR.get_or_init(|| {
                    let d = std::env::temp_dir()
                        .join(format!("guac-bink-judge-cmd-{}", std::process::id()));
                    std::fs::create_dir_all(&d).unwrap();
                    d
                })
            }

            struct Cleanup;

            impl Drop for Cleanup {
                fn drop(&mut self) {
                    let _ = std::fs::remove_dir_all(scratch());
                }
            }

            fn no_env(_: &str) -> Option<OsString> {
                None
            }

            /// The Bink 2 reference writes nothing, RAD's program isn't there and
            /// RAD's folder is the scratch folder (outside any git tree).
            fn quiet_env(k: &str) -> Option<OsString> {
                match k {
                    harness::BINK2_KEY => Some(scratch().join("quiet.sh").into()),
                    judge::RAD_FRAMES_KEY => Some("/no/such/rad-frames.sh".into()),
                    judge::RAD_OUT_KEY => Some(scratch().into()),
                    _ => None,
                }
            }

            #[test]
            fn judge_hands_planes_stall_timeout_and_the_keys_to_the_run() {
                let _cleanup = Cleanup;
                let movie = scratch().join("m.bk2");
                let built = Movie::new(Family::Bink2, b'g', 16, 16)
                    .frame(FrameSpec::new(true, vec![], vec![0; 4]))
                    .build();
                std::fs::write(&movie, built).unwrap();
                let quiet = scratch().join("quiet.sh");
                std::fs::write(&quiet, "#!/bin/sh\nexec /bin/sleep 30\n").unwrap();
                std::fs::set_permissions(&quiet, std::fs::Permissions::from_mode(0o755)).unwrap();
                let m = movie.to_str().unwrap();
                let ours = args(&[m, "0", "1", "--planes", "ours"]).unwrap();
                let reference = args(&[m, "0", "1", "--stall", "1"]).unwrap();
                // --planes: ours never asks for the reference's key (today our
                // decoder refuses revision g by name; a decoder that lands answers
                // otherwise, still without the key), the reference does.
                let said = match source(&ours, no_env).frame(0) {
                    Ok(_) => "planes".to_string(),
                    Err(e) => e.to_string(),
                };
                assert!(!said.contains(harness::BINK2_KEY), "{said}");
                assert!(
                    matches!(source(&reference, no_env).frame(0), Err(PlanesError::Failed(w)) if w.starts_with("GUAC_BINK2_REF is unset")),
                );
                // --stall reaches the reference: a quiet one is stopped after 1 s,
                // not the default 60.
                let t = Instant::now();
                let said = source(&reference, quiet_env).frame(0).err();
                assert!(
                    matches!(&said, Some(PlanesError::Failed(w)) if w.contains("stalled")),
                    "{said:?}"
                );
                assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
                let o = options(&args(&[m, "0", "1", "--timeout", "90"]).unwrap(), quiet_env);
                assert_eq!(o.timeout, Duration::from_secs(90));
                assert_eq!(
                    (o.env)(judge::RAD_FRAMES_KEY),
                    Some(OsString::from("/no/such/rad-frames.sh"))
                );
                // The status is the run's: the quiet reference gives no planes, an
                // error, and RAD never starts. Ours is 2 while our decoder refuses
                // the movie by name, else 1 (its planes fail, or RAD's program
                // isn't there).
                assert_eq!(run(&reference, quiet_env), 1);
                let refused = matches!(
                    source(&ours, no_env).frame(0),
                    Err(PlanesError::Unsupported(_))
                );
                assert_eq!(run(&ours, quiet_env), if refused { 2 } else { 1 });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;

    use guac_bink::Family;
    use guac_bink::fixtures::{FrameSpec, Movie, TrackSpec};

    use super::*;

    fn args(list: &[&str]) -> Result<Args, String> {
        parse(list.iter().map(OsString::from))
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Scratch {
            static N: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "guac-bink-cmp-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_defaults() {
        let a = args(&["video", "some dir"]).unwrap();
        assert!(a.mode == Mode::Video);
        assert_eq!(a.root, PathBuf::from("some dir"));
        assert_eq!((a.jobs, a.track, a.opts.frames), (2, None, None));
        assert!(a.only.is_empty() && !a.opts.reference_only && a.opts.reference.is_none());
        assert!(!a.shipping);
        assert_eq!(a.opts.tolerance, DEFAULT_TOLERANCE);
        assert_eq!(a.opts.head_tolerance, DEFAULT_HEAD_TOLERANCE);
        assert_eq!(a.opts.stall, DEFAULT_STALL);
        // The usage text spells the defaults out, so it can't drift from them.
        // Each number is matched up to the comma or paren after it, so a
        // longer one can't pass; the stall shows twice (video and judge) and
        // both copies are counted.
        let shown = format!("(default {DEFAULT_TOLERANCE:e},");
        assert!(USAGE.contains(&shown), "{shown}");
        let shown = format!("(default {DEFAULT_HEAD_TOLERANCE:e},");
        assert!(USAGE.contains(&shown), "{shown}");
        let shown = format!("(default {})", DEFAULT_STALL.as_secs());
        assert_eq!(USAGE.matches(&shown).count(), 2, "{shown}");
    }

    #[test]
    fn every_option_is_read() {
        let a = args(&[
            "video",
            "x",
            "--jobs",
            "6",
            "--frames",
            "40",
            "--only",
            "KB2i,BIK",
            "--reference-only",
            "--stall",
            "5",
        ])
        .unwrap();
        assert_eq!((a.jobs, a.opts.frames), (6, Some(40)));
        assert_eq!(a.opts.stall, Duration::from_secs(5));
        assert_eq!(a.only, vec!["KB2i".to_string(), "BIK".to_string()]);
        assert!(a.opts.reference_only);
        let a = args(&[
            "audio",
            "x",
            "--track",
            "3",
            "--tolerance",
            "1e-6",
            "--head-tolerance",
            "3e-6",
            "--jobs",
            "0",
        ])
        .unwrap();
        assert!(a.mode == Mode::Audio);
        assert_eq!(
            (a.track, a.opts.tolerance, a.opts.head_tolerance, a.jobs),
            (Some(3), 1e-6, 3e-6, 1)
        );
    }

    /// Our decode of every frame of `movie`, as yuv420p, by a Bink 2 decoder
    /// with the open reference's two faults switched on by hand.
    fn decoded_with_the_faults(movie: &[u8]) -> Vec<u8> {
        use guac_bink::Header;
        use guac_bink::video2::{Decoder, LastEdge, PaddingQuadrant};
        let h = Header::read(movie, movie.len() as u64).unwrap();
        let mut d = Decoder::new(h.revision(), h.width(), h.height(), h.video_flags()).unwrap();
        d.set_last_edge(LastEdge::AlwaysFiltered);
        d.set_padding_quadrants(PaddingQuadrant::KeepHalfPel);
        let (mut all, mut one) = (Vec::new(), Vec::new());
        for i in 0..h.frame_count() {
            let r = h.frame_range(i).unwrap();
            let parts = h
                .split_frame(i, &movie[r.start as usize..r.end as usize])
                .unwrap();
            d.decode_packet(parts.video(), h.is_keyframe(i).unwrap())
                .unwrap()
                .write_i420(&mut one);
            all.extend_from_slice(&one);
        }
        all
    }

    /// AW.165: `video` compares Bink 2 like the reference, equal where the
    /// reference's planes carry its two faults; `--shipping` compares the
    /// decoder as it ships, and its line says the reference is no measure
    /// there and names the judge.
    #[test]
    fn video_compares_like_the_reference_unless_told_shipping() {
        let s = Scratch::new();
        for (n, movie) in guac_bink::video2::writer::fault_movies().iter().enumerate() {
            let path = s.0.join(format!("fault{n}.bk2"));
            std::fs::write(&path, movie).unwrap();
            let refs = s.0.join(format!("fault{n}.yuv"));
            std::fs::write(&refs, decoded_with_the_faults(movie)).unwrap();
            let file = BinkFile {
                path,
                magic: movie[..4].try_into().unwrap(),
            };
            let mut a = args(&["video", "x"]).unwrap();
            assert!(!a.shipping);
            a.opts.reference = Some(harness::RefCommand::new("/bin/cat", [&refs]));
            let lines = run(&a, &file, "m");
            assert_eq!(lines.len(), 1);
            assert_eq!(lines[0].1, Verdict::Equal, "{}", lines[0].0);
            assert!(!lines[0].0.contains("judge"), "{}", lines[0].0);
            let mut a = args(&["video", "x", "--shipping"]).unwrap();
            assert!(a.shipping);
            a.opts.reference = Some(harness::RefCommand::new("/bin/cat", [&refs]));
            let lines = run(&a, &file, "m");
            assert_eq!(lines[0].1, Verdict::Differs, "{}", lines[0].0);
            assert!(
                lines[0]
                    .0
                    .ends_with(&format!("({})", harness::NoMeasure::Shipping.note())),
                "{}",
                lines[0].0
            );
        }
    }

    #[test]
    fn bad_arguments_are_refused() {
        for bad in [
            &["film", "x"][..],
            &["audio", "x", "--shipping"],
            &["video"],
            &["video", "x", "--frames"],
            &["video", "x", "--frames", "0"],
            &["video", "x", "--frames", "ten"],
            &["video", "x", "--only", "MOV"],
            &["video", "x", "--only", "KB2ii"],
            &["video", "x", "--track", "1"],
            &["video", "x", "--tolerance", "1"],
            &["audio", "x", "--reference-only"],
            &["audio", "x", "--tolerance", "-1"],
            &["audio", "x", "--tolerance", "NaN"],
            &["audio", "x", "--tolerance", "inf"],
            // a plain decimal that parses to infinity
            &["audio", "x", "--tolerance", "1e309"],
            &["audio", "x", "--head-tolerance", "-1"],
            &["audio", "x", "--head-tolerance", "NaN"],
            &["audio", "x", "--head-tolerance", "inf"],
            &["audio", "x", "--head-tolerance", "1e309"],
            &["video", "x", "--head-tolerance", "1"],
            &["audio", "x", "--bogus", "1"],
            &["video", "x", "--stall", "0"],
            &["video", "x", "--stall", "1.5"],
        ] {
            assert!(args(bad).is_err(), "{bad:?} was taken");
        }
    }

    #[test]
    fn only_takes_a_family_or_a_family_and_revision() {
        let f = |m: &[u8; 4]| BinkFile {
            path: PathBuf::from("x"),
            magic: *m,
        };
        assert!(wanted(&[], &f(b"KB2g")));
        let tags = vec!["KB2i".to_string(), "BIK".to_string()];
        assert!(wanted(&tags, &f(b"KB2i")));
        assert!(wanted(&tags, &f(b"BIKi")));
        assert!(!wanted(&tags, &f(b"KB2g")));
        assert!(!wanted(&tags, &f(b"KB2f")));
    }

    #[test]
    fn names_are_relative_to_the_root_or_the_file_name() {
        let root = Path::new("/discs/a b");
        assert_eq!(
            display_name(root, Path::new("/discs/a b/m/x.mov")),
            "m/x.mov"
        );
        assert_eq!(
            display_name(Path::new("/d/x.mov"), Path::new("/d/x.mov")),
            "x.mov"
        );
    }

    #[test]
    fn the_exit_code_ranks_errors_then_unsupported() {
        let mut t = Tally::default();
        t.add(Verdict::Equal, 9);
        t.add(Verdict::Skipped, 0);
        assert_eq!(exit_code(&t), 0);
        t.add(Verdict::Unsupported, 0);
        assert_eq!(exit_code(&t), 2);
        let mut d = Tally::default();
        d.add(Verdict::Differs, 3);
        assert_eq!(exit_code(&d), 1);
        t.add(Verdict::Error, 0);
        assert_eq!(exit_code(&t), 1);
        assert_eq!(
            (
                t.units,
                t.equal,
                t.skipped,
                t.unsupported,
                t.errors,
                t.frames
            ),
            (4, 1, 1, 1, 1, 9)
        );
        assert_eq!((d.differs, d.frames), (1, 3));
        // Nothing compared, every unit skipped: no success.
        let mut k = Tally::default();
        k.add(Verdict::Skipped, 0);
        k.add(Verdict::Skipped, 0);
        assert_eq!(exit_code(&k), 2);
    }

    #[test]
    fn the_total_says_compared_or_read() {
        let mut t = Tally::default();
        t.add(Verdict::Equal, 9);
        t.add(Verdict::Unsupported, 0);
        assert_eq!(
            total_line(&t, 2, Mode::Video, false),
            "total: 2 files: 1 equal, 0 differ, 1 unsupported, 0 skipped, 0 errors; 9 frames \
             compared"
        );
        assert_eq!(
            total_line(&t, 2, Mode::Video, true),
            "total: 2 files: 1 counted right, 0 differ, 1 unsupported, 0 skipped, 0 errors; 9 \
             frames read"
        );
        assert_eq!(
            total_line(&t, 1, Mode::Audio, false),
            "total: 1 files, 2 tracks: 1 equal, 0 differ, 1 unsupported, 0 skipped, 0 errors; 9 \
             frames compared"
        );
    }

    #[test]
    fn sound_answers_once_a_track_and_once_for_a_file_without_any() {
        let s = Scratch::new();
        let two = s.0.join("two.bk2");
        // RDFT tracks, refused by name, so no reference runs.
        std::fs::write(
            &two,
            Movie::new(Family::Bink2, b'g', 16, 16)
                .track(TrackSpec::new(0x4000, 48_000, 7, 8))
                .track(TrackSpec::new(0x6000, 48_000, 3, 8))
                .frame(FrameSpec::new(true, vec![None, None], vec![0; 4]))
                .build(),
        )
        .unwrap();
        let none = s.0.join("none.bik");
        // An alpha plane, refused by name for good now that Bink 1 opens.
        std::fs::write(
            &none,
            Movie::new(Family::Bink1, b'i', 16, 16)
                .video_flags(1 << 20)
                .frame(FrameSpec::new(true, vec![], vec![0; 4]))
                .build(),
        )
        .unwrap();
        let files = bink_files(&s.0).unwrap();
        assert_eq!(files.len(), 2);
        let mut a = args(&["audio", "x"]).unwrap();
        // Sound and pictures from Homebrew's FFmpeg (or GUAC_FFMPEG), not the
        // repo's .env.dev: every answer here comes before a reference starts.
        a.opts.env = harness::process_env;
        let lines = run(&a, &files[1], "two.bk2");
        assert_eq!(lines.len(), 2);
        assert!(
            lines[0]
                .0
                .starts_with("two.bk2  KB2g  track 0 (id 7)  0/1 frames  unsupported"),
            "{}",
            lines[0].0
        );
        assert!(
            lines[1].0.starts_with("two.bk2  KB2g  track 1 (id 3)"),
            "{}",
            lines[1].0
        );
        assert!(
            lines
                .iter()
                .all(|l| l.1 == Verdict::Unsupported && l.2 == 0)
        );
        let lines = run(&a, &files[0], "none.bik");
        assert_eq!(
            lines,
            vec![("none.bik  no audio tracks".to_string(), Verdict::Skipped, 0)]
        );
        a.track = Some(1);
        let lines = run(&a, &files[1], "two.bk2");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].0.contains("track 1 (id 3)"), "{}", lines[0].0);
        let v = args(&["video", "x"]).unwrap();
        let lines = run(&v, &files[0], "none.bik");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].1, Verdict::Unsupported);
        assert!(
            lines[0]
                .0
                .starts_with("none.bik  BIKi 16x16  0/1 frames  unsupported"),
            "{}",
            lines[0].0
        );
    }
}
