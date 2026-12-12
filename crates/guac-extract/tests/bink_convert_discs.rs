//! `guac-extract bink convert` on disc movies (openspec AW.16), judged by
//! stock FFmpeg run as a black box: its frame hashes of our Y4M against its own
//! decode of the movie, ffprobe reading the Y4M's rate and range back, and our
//! WAV's 16-bit values against its float decode put through audio.md section
//! 7's rule. Ignored: it reads the dumps under `GUAC_DUMP_DIRS` in place (a
//! folder of dumps, or dumps themselves), runs `GUAC_FFMPEG` and ffprobe
//! (`GUAC_FFPROBE`; unset, this binary's folder, PATH, Homebrew's folders,
//! then beside ffmpeg; set to no program, beside ffmpeg alone) and
//! writes its conversions under `GUAC_BINK_CONVERT_OUT` (required, no
//! default; refused where `bink convert` refuses an output: a git working
//! tree, a dump, the folder holding the movie's dump), in a folder of its
//! own that it removes after. The `KB2g` and `KB2i` tests also need
//! `GUAC_BINK2_REF`. `the_folder_of_dumps_is_the_dumps_dirs_folder`
//! only computes: it names no output and needs no other key. Release-built:
//!
//! `cargo test -p guac-extract --profile disc --test bink_convert_discs -- --ignored --nocapture --test-threads 1`

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use guac_bink::audio::sample_to_i16;
use guac_bink::harness::RefCommand;
use guac_extract::bink::{self, Plan, Request, Source, Want};
use guac_extract::census::find_ffprobe;

fn env_or_dotenv(key: &str) -> Option<String> {
    if let Ok(value) = std::env::var(key) {
        return Some(value);
    }
    let dotenv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.env.dev");
    let text = std::fs::read_to_string(dotenv).ok()?;
    text.lines().find_map(|line| {
        let (k, v) = line.trim().split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_owned())
    })
}

fn ffmpeg() -> PathBuf {
    env_or_dotenv("GUAC_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/opt/homebrew/bin/ffmpeg".into())
}

fn ffprobe() -> PathBuf {
    let beside = ffmpeg().with_file_name("ffprobe");
    find_ffprobe(env_or_dotenv("GUAC_FFPROBE").map(PathBuf::from))
        .or_else(|| beside.is_file().then_some(beside))
        .expect("ffprobe: set GUAC_FFPROBE")
}

fn is_dump(dir: &Path) -> bool {
    dir.join("PS3_GAME/PARAM.SFO").is_file()
}

/// The dumps at `dir` or up to `depth` folders under it, a dump's own
/// folders not entered: RPCS3's `game_discs/` holds most dumps a level down
/// and Spyro's Adventure's two (`<title>/BLUS30779-[...]`).
fn dumps_under(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if is_dump(dir) {
        out.push(dir.to_path_buf());
        return;
    }
    if depth == 0 {
        return;
    }
    let mut children: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    children.sort();
    for c in children {
        dumps_under(&c, depth - 1, out);
    }
}

/// Each `GUAC_DUMP_DIRS` folder with the dumps found at it or up to two
/// levels under it.
fn dumps_dirs() -> Vec<(PathBuf, Vec<PathBuf>)> {
    let dirs = env_or_dotenv("GUAC_DUMP_DIRS").expect("set GUAC_DUMP_DIRS");
    std::env::split_paths(&dirs)
        .map(|dir| {
            let mut found = Vec::new();
            dumps_under(&dir, 2, &mut found);
            (dir, found)
        })
        .collect()
}

/// The dump whose PARAM.SFO names `title`, among `GUAC_DUMP_DIRS`'s.
fn dump(title: &str) -> PathBuf {
    dumps_dirs()
        .into_iter()
        .flat_map(|(_, found)| found)
        .find(|d| guac_extract::dump::read_sfo(d).is_ok_and(|(t, _)| t == title))
        .unwrap_or_else(|| panic!("no {title} dump under GUAC_DUMP_DIRS"))
}

fn load() -> String {
    let out = Command::new("sysctl")
        .args(["-n", "vm.loadavg"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    out.split_whitespace().nth(1).unwrap_or("?").to_owned()
}

/// A folder of the test's own under the output root, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    /// For conversions of `movie`: refused where `bink convert` would refuse
    /// an output of it, by the same check, before the folder is made.
    fn new(name: &str, movie: &Path) -> Scratch {
        // No default: a decoded movie goes where the runner chose (fmv01's
        // Y4M is 10.6 GB), never into a temp folder nobody watches.
        let root = env_or_dotenv("GUAC_BINK_CONVERT_OUT")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                panic!(
                    "GUAC_BINK_CONVERT_OUT is unset (process env or .env.dev): a folder outside \
                     any git working tree for the decoded Y4M and WAV"
                )
            });
        let dir = root.join(format!("aw16-{}-{name}", std::process::id()));
        bink::refuse_output(movie, &dir).unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(program: &Path, args: &[&std::ffi::OsStr]) -> Vec<u8> {
    let out = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{}: {e}", program.display()));
    assert!(
        out.status.success(),
        "{} {args:?}: {}",
        program.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

/// Each frame's size and MD5 from FFmpeg's framemd5 muxer.
fn framemd5(program: &Path, input: &Path, map_video: bool) -> Vec<(String, String)> {
    let mut i = std::ffi::OsString::from("file:");
    i.push(input);
    let mut args: Vec<&std::ffi::OsStr> = ["-nostdin", "-v", "error", "-i"]
        .iter()
        .map(std::ffi::OsStr::new)
        .collect();
    args.push(&i);
    if map_video {
        args.extend(
            [
                "-map",
                "0:v:0",
                "-fps_mode",
                "passthrough",
                "-pix_fmt",
                "yuv420p",
            ]
            .iter()
            .map(std::ffi::OsStr::new),
        );
    }
    args.extend(["-f", "framemd5", "-"].iter().map(std::ffi::OsStr::new));
    String::from_utf8(run(program, &args))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let f: Vec<&str> = l.split(',').map(str::trim).collect();
            (f[4].to_owned(), f[5].to_owned())
        })
        .collect()
}

/// ffprobe's stream of a Y4M, which holds one.
fn probe(file: &Path) -> serde_json::Value {
    let out = run(
        &ffprobe(),
        &[
            "-v".as_ref(),
            "error".as_ref(),
            "-of".as_ref(),
            "json".as_ref(),
            "-show_streams".as_ref(),
            file.as_os_str(),
        ],
    );
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    v["streams"][0].clone()
}

/// A 16-bit WAV's channels, rate and samples, the sizes checked.
fn read_wav(path: &Path) -> (u16, u32, Vec<i16>) {
    let b = std::fs::read(path).unwrap();
    let u16_at = |at: usize| u16::from_le_bytes([b[at], b[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    assert_eq!(&b[0..4], b"RIFF");
    assert_eq!(u32_at(4) as usize, b.len() - 8);
    assert_eq!(&b[36..40], b"data");
    assert_eq!(u32_at(40) as usize, b.len() - 44);
    let samples = b[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&s| i16::from_le_bytes(s))
        .collect();
    (u16_at(22), u32_at(24), samples)
}

/// A disc movie and what its conversion must give: the frame count, ffprobe's
/// rate and range for the Y4M, and the track ids to write.
struct Case {
    title: &'static str,
    rel: &'static str,
    frames: usize,
    rate: &'static str,
    /// ffprobe's word for the range: `tv` limited, `pc` full.
    range: &'static str,
    /// Track ids to convert; the first with the video.
    ids: &'static [u32],
    /// `GUAC_BINK2_REF` decodes the pictures instead of stock FFmpeg.
    bink2: bool,
}

fn check(case: &Case) {
    let movie = dump(case.title).join(case.rel);
    let name = Path::new(case.rel).file_stem().unwrap().to_string_lossy();
    let scratch = Scratch::new(&name, &movie);
    let src = Source::open(&movie).unwrap();
    let header = src.header().clone();
    drop(src);
    println!(
        "{}: {} frames, {}x{}, {} tracks, load {}",
        case.rel,
        header.frame_count(),
        header.width(),
        header.height(),
        header.tracks().len(),
        load()
    );

    for (n, &id) in case.ids.iter().enumerate() {
        let y4m = scratch.0.join(format!("{name}.y4m"));
        let wav = scratch.0.join(format!("{name}-{id}.wav"));
        let started = Instant::now();
        let r = bink::convert(&Request {
            input: movie.clone(),
            video: (n == 0).then(|| y4m.clone()),
            audio: Some(wav.clone()),
            track: Some(id),
        })
        .unwrap_or_else(|e| panic!("{e}"));
        let took = started.elapsed().as_secs_f64();
        let t = r.converted.audio.clone().unwrap();
        println!(
            "  convert id {id}{}: {took:.2} s, load {}; Y4M {} bytes, WAV {} bytes",
            if n == 0 { " with the video" } else { "" },
            load(),
            r.video.as_ref().map_or(0, |v| v.1),
            r.audio.as_ref().unwrap().1
        );

        if n == 0 {
            assert_eq!(r.converted.frames as usize, case.frames);
            let theirs = if case.bink2 {
                let reference = env_or_dotenv("GUAC_BINK2_REF").expect("set GUAC_BINK2_REF");
                framemd5(Path::new(&reference), &movie, true)
            } else {
                framemd5(&ffmpeg(), &movie, true)
            };
            let ours = framemd5(&ffmpeg(), &y4m, false);
            assert_eq!(theirs.len(), case.frames, "the reference's frames");
            assert_eq!(
                ours.len(),
                case.frames,
                "stock FFmpeg read our Y4M's frames"
            );
            let first = ours.iter().zip(&theirs).position(|(a, b)| a != b);
            assert_eq!(first, None, "first frame whose hash differs");
            let p = probe(&y4m);
            println!(
                "  Y4M read back: {} frames equal by hash; {} {}x{}, rate {}, range {}, chroma {}",
                ours.len(),
                p["pix_fmt"],
                p["width"],
                p["height"],
                p["r_frame_rate"],
                p["color_range"],
                p["chroma_location"]
            );
            assert_eq!(p["r_frame_rate"], case.rate);
            assert_eq!(p["color_range"], case.range);
            assert_eq!(p["chroma_location"], "center");
            assert_eq!(p["width"], header.width());
            assert_eq!(p["height"], header.height());
            std::fs::remove_file(&y4m).unwrap();
        }

        // The reference's float decode of the same track, by its position.
        let cmd = RefCommand::audio(ffmpeg(), &movie, t.position);
        let args: Vec<&std::ffi::OsStr> = cmd.args.iter().map(|a| a.as_os_str()).collect();
        let floats: Vec<f32> = run(Path::new(&cmd.program), &args)
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| f32::from_le_bytes(b))
            .collect();
        let (c, rate, ours) = read_wav(&wav);
        assert_eq!((c, rate), (t.channels, t.rate));
        let c = usize::from(c);
        let theirs_per_channel = floats.len() / c;
        assert_eq!(ours.len() / c, t.written as usize);
        assert_eq!(
            t.written,
            header.track_length(&header.tracks()[t.position]) as u64
        );
        assert!(
            ours.len() <= floats.len(),
            "our WAV runs past FFmpeg's blocks"
        );
        let mut largest = 0;
        for (k, (&o, &f)) in ours.iter().zip(&floats).enumerate() {
            let d = (i32::from(o) - i32::from(sample_to_i16(f))).abs();
            assert!(
                d <= 1,
                "id {id}: sample {} channel {} is {d} apart",
                k / c,
                k % c
            );
            largest = largest.max(d);
        }
        let ones = ours
            .iter()
            .zip(&floats)
            .filter(|&(&o, &f)| o != sample_to_i16(f))
            .count();
        println!(
            "  WAV id {id} (position {}): {} samples a channel ours (the movie's length), {} \
             FFmpeg's whole blocks (ours decoded {}); largest 16-bit distance {largest}, {ones} \
             values 1 apart",
            t.position, t.written, theirs_per_channel, t.decoded
        );
        assert_eq!(t.decoded as usize, theirs_per_channel, "whole blocks");
        std::fs::remove_file(&wav).unwrap();
    }
    assert!(
        std::fs::read_dir(&scratch.0).unwrap().next().is_none(),
        "the conversions left files behind"
    );
}

#[test]
#[ignore = "reads Giants' eruptor.mov under GUAC_DUMP_DIRS, runs GUAC_FFMPEG"]
fn giants_eruptor_converts_to_stock_ffmpegs_frames_and_samples() {
    check(&Case {
        title: "BLUS30968",
        rel: "PS3_GAME/USRDIR/movies/eruptor.mov",
        frames: 363,
        rate: "1087911/33250",
        range: "tv",
        ids: &[0],
        bink2: false,
    });
}

/// Thirteen tracks: voices with ids 1 to 23 first, the stereo bed id 0 last.
#[test]
#[ignore = "reads Giants' fmv01.mov under GUAC_DUMP_DIRS, runs GUAC_FFMPEG"]
fn giants_fmv01_converts_two_tracks_by_id() {
    check(&Case {
        title: "BLUS30968",
        rel: "PS3_GAME/USRDIR/movies/fmv01.mov",
        frames: 7_643,
        rate: "30/1",
        range: "tv",
        ids: &[0, 1],
        bink2: false,
    });
}

/// 1040 by 620: no whole number of blocks either way, chroma 520 by 310.
#[test]
#[ignore = "reads Swap Force's gsbp_vvisions.bk2 under GUAC_DUMP_DIRS, runs GUAC_FFMPEG"]
fn swap_force_1040_by_620_bink_1_converts() {
    check(&Case {
        title: "BLUS31076",
        rel: "PS3_GAME/USRDIR/archives/gsbp_vvisions.bk2",
        frames: 270,
        rate: "30/1",
        range: "tv",
        ids: &[2, 1],
        bink2: false,
    });
}

/// Spyro's Adventure, whose dump sits a level under its title folder: 2997/100
/// is a rate the Giants movies don't have.
#[test]
#[ignore = "reads Spyro's Adventure's zook.bik under GUAC_DUMP_DIRS, runs GUAC_FFMPEG"]
fn spyros_adventure_zook_converts() {
    check(&Case {
        title: "BLUS30779",
        rel: "PS3_GAME/USRDIR/movies/zook.bik",
        frames: 466,
        rate: "2997/100",
        range: "tv",
        ids: &[0],
        bink2: false,
    });
}

/// The first Bink file under `dir` by name, folders walked in order, found
/// by its first three bytes (container.md: a name says nothing).
fn first_bink(dir: &Path) -> Option<PathBuf> {
    let mut entries: Vec<std::fs::DirEntry> = std::fs::read_dir(dir).ok()?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in &entries {
        let Ok(t) = e.file_type() else { continue };
        if t.is_file() {
            let mut magic = [0u8; 3];
            let read = std::fs::File::open(e.path())
                .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut magic));
            if read.is_ok() && (&magic == b"BIK" || &magic == b"KB2") {
                return Some(e.path());
            }
        }
    }
    entries
        .iter()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .find_map(|e| first_bink(&e.path()))
}

/// AW.155 on the real layout, computing only: for one Bink movie in every
/// dump under each `GUAC_DUMP_DIRS` folder, the folder `bink convert` would
/// refuse outputs under is that folder itself, Spyro's Adventure's dump (a
/// level under its title folder) included. Nothing is created and no output
/// path is named; it reads the dumps' folders and lists the folder above
/// each `GUAC_DUMP_DIRS` folder once a movie.
#[test]
#[ignore = "reads every dump under GUAC_DUMP_DIRS; writes nothing"]
fn the_folder_of_dumps_is_the_dumps_dirs_folder() {
    for (dir, dumps) in dumps_dirs() {
        let want = dir.canonicalize().unwrap();
        assert!(!dumps.is_empty(), "no dump under {}", dir.display());
        for d in &dumps {
            let movie = first_bink(&d.join("PS3_GAME/USRDIR"))
                .unwrap_or_else(|| panic!("no Bink file in {}", d.display()));
            let folder = bink::dumps_folder(&movie).unwrap_or_else(|e| panic!("{e}"));
            println!(
                "{}: {} -> {}",
                d.strip_prefix(&dir).unwrap_or(d).display(),
                movie.strip_prefix(d).unwrap_or(&movie).display(),
                folder
                    .as_deref()
                    .map_or("none".into(), |f| f.display().to_string())
            );
            assert_eq!(folder.as_ref(), Some(&want), "{}", movie.display());
        }
        println!(
            "{} dumps under {}, every folder that one",
            dumps.len(),
            want.display()
        );
    }
}

/// AW.16's `KB2i` half (AW.145): 1280 by 720, the one size where the open
/// Bink 2 reference equals RAD on every frame sampled (video2.md, V15).
#[test]
#[ignore = "needs GUAC_BINK2_REF; reads Trap Team's soulgem_475.mov"]
fn trap_team_kb2i_converts_to_the_bink2_references_frames() {
    check(&Case {
        title: "BLUS31442",
        rel: "PS3_GAME/USRDIR/movies/soulgem_475.mov",
        frames: 344,
        rate: "30000/1001",
        range: "pc",
        ids: &[0],
        bink2: true,
    });
}

/// A `KB2g` movie, Swap Force's `brn1_outro.bk2`: the one real `g` file the
/// open Bink 2 reference decodes as RAD does with no switch (video2.md's
/// verification record, V15), so its frames are a reference by themselves.
/// 1040 by 620 is no whole number of Bink 2 blocks either way, so the
/// ffprobe size check is the picture's own size, not the padded grid's.
/// Ids 0 (the stereo bed) and 1 (a mono voice) of its 15 tracks.
#[test]
#[ignore = "needs GUAC_BINK2_REF; reads Swap Force's brn1_outro.bk2"]
fn swap_force_kb2g_converts_to_the_bink2_references_frames() {
    check(&Case {
        title: "BLUS31076",
        rel: "PS3_GAME/USRDIR/archives/brn1_outro.bk2",
        frames: 213,
        rate: "30/1",
        range: "pc",
        ids: &[0, 1],
        bink2: true,
    });
}

/// Frames a second converting a Giants movie's pictures, best of `runs`: the
/// decode alone (into a sink that drops them), into /dev/null through a file,
/// and to a Y4M on the output root's disk through `bink convert`, whose size
/// is `bytes`.
fn speed(rel: &str, runs: usize, bytes: u64) {
    let movie = dump("BLUS30968").join(rel);
    let name = Path::new(rel).file_stem().unwrap().to_string_lossy();
    let scratch = Scratch::new(&format!("speed-{name}"), &movie);
    let video_only = Want {
        video: true,
        ..Want::default()
    };
    let best = |what: &str, f: &mut dyn FnMut() -> u32| {
        let mut times = Vec::new();
        for _ in 0..runs {
            let started = Instant::now();
            let frames = f();
            times.push((started.elapsed().as_secs_f64(), frames));
        }
        times.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (t, frames) = times[0];
        println!(
            "  {what}: {frames} frames in {t:.3} s, {:.0} frames a second ({:.3} ms a frame), \
             load {}",
            f64::from(frames) / t,
            t * 1000.0 / f64::from(frames),
            load()
        );
        t
    };
    let into = |out: &mut dyn Write| {
        let mut src = Source::open(&movie).unwrap();
        let plan = Plan::prepare(&movie, src.header(), video_only).unwrap();
        plan.run(&mut src, Some((out, Path::new("out"))), None)
            .unwrap()
            .frames
    };
    println!("{rel} to Y4M, best of {runs}, load {}", load());
    let decode = best(
        "decode alone (io::sink)",
        &mut || into(&mut std::io::sink()),
    );
    let null = best("to /dev/null", &mut || {
        let mut f = BufWriter::with_capacity(1 << 20, std::fs::File::create("/dev/null").unwrap());
        into(&mut f)
    });
    let y4m = scratch.0.join(format!("{name}.y4m"));
    let disk = best(&format!("to {}", y4m.display()), &mut || {
        let r = bink::convert(&Request {
            input: movie.clone(),
            video: Some(y4m.clone()),
            audio: None,
            track: None,
        })
        .unwrap();
        let written = r.video.unwrap().1;
        std::fs::remove_file(&y4m).unwrap();
        assert_eq!(written, bytes);
        r.converted.frames
    });
    println!(
        "  writing costs {:.0}% over the decode to /dev/null, {:.0}% to the disk ({:.0} MB/s)",
        100.0 * (null - decode) / decode,
        100.0 * (disk - decode) / decode,
        bytes as f64 / disk / 1e6
    );
}

#[test]
#[ignore = "reads Giants' eruptor.mov under GUAC_DUMP_DIRS"]
fn giants_eruptor_conversion_speed() {
    speed("PS3_GAME/USRDIR/movies/eruptor.mov", 3, 501_813_443);
}

/// A 10.6 GB Y4M, once, to see what a file past the page cache costs.
#[test]
#[ignore = "reads Giants' fmv01.mov under GUAC_DUMP_DIRS, writes 10.6 GB"]
fn giants_fmv01_conversion_speed() {
    speed("PS3_GAME/USRDIR/movies/fmv01.mov", 1, 10_565_729_114);
}
