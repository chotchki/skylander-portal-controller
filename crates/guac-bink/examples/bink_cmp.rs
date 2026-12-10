//! guac-bink's decode of Bink movies against a reference decoder's, a file at a
//! time (openspec AW.8), run by hand:
//!
//! ```text
//! cargo run -p guac-bink --all-features --profile disc --example bink_cmp -- \
//!     <video|audio> <file or folder> [options]
//! ```
//!
//! A folder means every Bink file under it, found by its first bytes. One line
//! a file (a track, for sound), then a total. Exit status: 0 when everything
//! compared equal, 1 on any difference or error, 2 when nothing differed or
//! failed but something was unsupported (a decoder not written yet), 64 on bad
//! arguments. Nothing decoded is written anywhere.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use guac_bink::harness::{
    self, AudioOutcome, BinkFile, DEFAULT_HEAD_TOLERANCE, DEFAULT_TOLERANCE, Options, Verdict,
    bink_files,
};

const USAGE: &str = "\
usage: bink_cmp <video|audio> <file or folder> [options]

  --jobs N          files compared at once (default 2)
  --frames N        stop each file after N frames
  --only TAGS       only these families or revisions, comma-separated:
                    BIK, KB2, BIKi, KB2f, KB2g, KB2i
  --track N         sound: only the track at position N (default every track)
  --tolerance F     sound: the largest difference still equal, in float units
                    (default 2e-5, audio.md's pass)
  --head-tolerance F
                    sound: the same at a track's first 4 samples a channel
                    (default 1e-4, audio.md's pass there)
  --reference-only  video: read the reference's frames without decoding ours

References: GUAC_FFMPEG (default /opt/homebrew/bin/ffmpeg) for Bink 1 pictures
and all sound, GUAC_BINK2_REF for Bink 2 pictures (no default).";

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
        opts: Options::default(),
    };
    while let Some(flag) = raw.next() {
        let flag = flag.to_string_lossy().into_owned();
        if flag == "--reference-only" {
            if mode != Mode::Video {
                return Err("--reference-only is for video".into());
            }
            args.opts.reference_only = true;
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
                    .filter(|t| t.is_finite() && *t >= 0.0)
                    .ok_or_else(|| format!("{flag} takes a number of 0 or more, not {value:?}"))?;
                if flag == "--tolerance" {
                    args.opts.tolerance = t;
                } else {
                    args.opts.head_tolerance = t;
                }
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
            let r = harness::compare_video(&file.path, &args.opts);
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
    let args = match parse(std::env::args_os().skip(1)) {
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
    let units = match args.mode {
        Mode::Video => String::new(),
        Mode::Audio => format!(", {} tracks", t.units),
    };
    // Reference only compares nothing: its "equal" is a frame count that held.
    let equal = if args.opts.reference_only {
        "counted right"
    } else {
        "equal"
    };
    println!(
        "total: {} files{units}: {} {equal}, {} differ, {} unsupported, {} skipped, {} errors; \
         {} frames compared; {:.1} s",
        files.len(),
        t.equal,
        t.differs,
        t.unsupported,
        t.skipped,
        t.errors,
        t.frames,
        start.elapsed().as_secs_f64()
    );
    ExitCode::from(exit_code(&t))
}

/// 1 on any difference or error, else 2 when something was unsupported, else
/// 0. Skipped tracks count for nothing.
fn exit_code(t: &Tally) -> u8 {
    if t.differs + t.errors > 0 {
        1
    } else if t.unsupported > 0 {
        2
    } else {
        0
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
        assert_eq!(a.opts.tolerance, DEFAULT_TOLERANCE);
        assert_eq!(a.opts.head_tolerance, DEFAULT_HEAD_TOLERANCE);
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
        ])
        .unwrap();
        assert_eq!((a.jobs, a.opts.frames), (6, Some(40)));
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

    #[test]
    fn bad_arguments_are_refused() {
        for bad in [
            &["film", "x"][..],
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
            &["audio", "x", "--head-tolerance", "-1"],
            &["video", "x", "--head-tolerance", "1"],
            &["audio", "x", "--bogus", "1"],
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
        std::fs::write(
            &none,
            Movie::new(Family::Bink1, b'i', 16, 16)
                .frame(FrameSpec::new(true, vec![], vec![0; 4]))
                .build(),
        )
        .unwrap();
        let files = bink_files(&s.0).unwrap();
        assert_eq!(files.len(), 2);
        let mut a = args(&["audio", "x"]).unwrap();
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
