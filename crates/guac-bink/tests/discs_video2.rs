//! Bink 2 `g` and `i` video over the discs (openspec AW.11, AW.12, AW.13,
//! AW.15, AW.20), every test `#[ignore]`d: they read the dumps in place
//! (`GUAC_DUMP_DIRS`, colon-separated) and run the open reference
//! (`GUAC_BINK2_REF`), each from the process env or `.env.dev`. Run with
//! `--profile disc`. `GUAC_BINK2_ONLY` keeps the files whose path holds that
//! text; `GUAC_BINK2_JOBS` sets how many files run at once (2 by default).
//!
//! The open reference has three known faults on `g` and `i` (video2.md
//! section 0): at 576 lines it filters the plane's last horizontal edge
//! whatever the edge map says (15.5, V14), in a `g` padding quadrant it keeps
//! the half pel of an odd vertical vector starting at N-19 (13.4, V18), and
//! it misreads a one-slice `g` picture (6.1, V8). The first two are
//! reproduced here by the decoder's test-only switches
//! (`harness::open_like_the_reference`, under `test-fixtures`, which this
//! test has through the crate's dev-dependency on itself), so every other
//! picture is compared byte for byte; the third is listed and left to RAD
//! (AW.13), by the page's condition and not by a file's name.
//!
//! Nothing decoded is written anywhere, except by
//! `write_frames_for_the_judge`, which refuses a path inside a git working
//! tree.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use guac_bink::harness::{
    self, BinkFile, Options, Ours, Verdict, VideoOutcome, bink_files, dev_env,
};
use guac_bink::video::{self, VideoDecoder};
use guac_bink::video2::{Decoder, Geometry};
use guac_bink::{Error, Header};

fn dump_dirs() -> Vec<PathBuf> {
    let dirs = dev_env("GUAC_DUMP_DIRS").expect(
        "GUAC_DUMP_DIRS is unset (process env or .env.dev): name the folder(s) holding the disc \
         dumps, colon-separated",
    );
    dirs.to_string_lossy()
        .split(':')
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Every `KB2g` and `KB2i` file, by its first bytes, filtered by
/// `GUAC_BINK2_ONLY`.
fn g_and_i_files() -> Vec<BinkFile> {
    let only = std::env::var("GUAC_BINK2_ONLY").unwrap_or_default();
    let mut files = Vec::new();
    for dir in dump_dirs() {
        for f in bink_files(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
            if matches!(f.tag().as_str(), "KB2g" | "KB2i")
                && f.path.to_string_lossy().contains(&only)
            {
                files.push(f);
            }
        }
    }
    assert!(
        !files.is_empty(),
        "no KB2g or KB2i file under GUAC_DUMP_DIRS"
    );
    files
}

fn jobs() -> usize {
    std::env::var("GUAC_BINK2_JOBS")
        .ok()
        .and_then(|j| j.parse().ok())
        .unwrap_or(2usize)
        .max(1)
}

fn name(p: &Path) -> String {
    let s = p.to_string_lossy();
    let game = s
        .split('/')
        .find(|c| c.starts_with("Skylanders "))
        .unwrap_or("")
        .trim_start_matches("Skylanders ");
    format!("{game}/{}", p.file_name().unwrap().to_string_lossy())
}

/// The crate's decoder with the open reference's two reproducible faults
/// ([`harness::open_like_the_reference`]): the last horizontal edge
/// (video2.md 15.5, V14), which acts only where the edge map's last line is
/// the plane's last horizontal edge (the 576-line `i` files), and `g`'s
/// padding quadrants (13.4, V18). `GUAC_BINK2_RULES=1` compares the decoder
/// as it ships instead, to see where each acts.
fn opener() -> (Open, Ours) {
    if std::env::var("GUAC_BINK2_RULES").as_deref() == Ok("1") {
        (video::open, Ours::Shipping)
    } else {
        (harness::open_like_the_reference, Ours::LikeTheReference)
    }
}

type Open = fn(&Header) -> Result<Box<dyn VideoDecoder>, Error>;

/// `f` over every file, `jobs()` at a time, in file order.
fn each_file<T: Send>(files: &[BinkFile], f: impl Fn(&BinkFile) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<(usize, T)>> = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs() {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(file) = files.get(i) else { break };
                    let r = f(file);
                    out.lock().unwrap().push((i, r));
                }
            });
        }
    });
    let mut out = out.into_inner().unwrap();
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

/// Runs the harness over every file and prints a line a file that isn't
/// equal, totals by tag and size, and the first differences as a table.
/// Answers the lines that are neither equal nor an expected fault.
fn compare_all(opts: &Options, what: &str) -> Vec<String> {
    let files = g_and_i_files();
    let start = Instant::now();
    let (open, ours) = opener();
    let reports = each_file(&files, |f| {
        harness::compare_video_as(&f.path, opts, &open, ours)
    });
    let mut bad = Vec::new();
    let mut table = Vec::new();
    let mut totals: std::collections::BTreeMap<String, (u32, u64, u32)> = Default::default();
    for (f, r) in files.iter().zip(&reports) {
        let m = r.movie.expect("every file's header reads");
        let key = format!("{} {}x{}", m.tag(), m.width, m.height);
        let t = totals.entry(key.clone()).or_default();
        t.0 += 1;
        t.1 += u64::from(r.compared);
        // A picture the reference misreads (6.1, V8), RAD's to judge.
        let expected = m.reference_misreads();
        if r.verdict() != Verdict::Equal {
            t.2 += 1;
            if let VideoOutcome::Differs { frame, diff } = &r.outcome {
                table.push(format!(
                    "| {} | {} | {frame} | {diff} |",
                    name(&f.path),
                    key
                ));
            }
            if !expected {
                bad.push(r.line(&name(&f.path)));
            }
        }
    }
    println!(
        "{what}: {} files in {:.1} s",
        files.len(),
        start.elapsed().as_secs_f64()
    );
    for (key, (n, frames, differ)) in &totals {
        println!("  {key}: {n} files, {frames} frames compared, {differ} not equal");
    }
    let frames: u64 = totals.values().map(|t| t.1).sum();
    println!("  in all: {frames} frames compared");
    if !table.is_empty() {
        println!("| file | tag and size | first frame | first difference |");
        println!("|---|---|---|---|");
        for row in &table {
            println!("{row}");
        }
    }
    bad
}

/// AW.12: every frame of every `g` and `i` file equals the open reference's
/// planes, with its two reproducible faults reproduced; only the file it
/// garbles may differ.
#[test]
#[ignore = "decodes every KB2g and KB2i file beside the open reference"]
fn every_g_and_i_frame_equals_the_open_reference() {
    let opts = Options {
        env: dev_env,
        ..Options::default()
    };
    let bad = compare_all(&opts, "every frame");
    assert!(bad.is_empty(), "{} files:\n{}", bad.len(), bad.join("\n"));
}

/// AW.11: every keyframe decoded from no reference equals the open
/// reference's frame there.
#[test]
#[ignore = "decodes every keyframe of every KB2g and KB2i file beside the open reference"]
fn every_g_and_i_keyframe_equals_the_open_reference() {
    let opts = Options {
        env: dev_env,
        keyframes_only: true,
        ..Options::default()
    };
    let bad = compare_all(&opts, "keyframes");
    assert!(bad.is_empty(), "{} files:\n{}", bad.len(), bad.join("\n"));
}

/// AW.11's "before the loop filter": frame 0 of every file decoded with the
/// frame filters off, against the open reference. Prints how far it sits
/// (samples differing, largest difference) by tag and size; the filtered
/// decode equals the reference, so what is left is what the filters change.
#[test]
#[ignore = "decodes frame 0 of every KB2g and KB2i file without the frame filters"]
fn first_keyframes_before_the_frame_filters() {
    let files = g_and_i_files();
    let opts = Options {
        env: dev_env,
        frames: Some(1),
        ..Options::default()
    };
    let unfiltered = |h: &Header| -> Result<Box<dyn VideoDecoder>, Error> {
        let mut d = Decoder::new(h.revision(), h.width(), h.height(), h.video_flags())?;
        d.set_frame_filters(false);
        Ok(Box::new(d))
    };
    let reports = each_file(&files, |f| {
        harness::compare_video_with(&f.path, &opts, &unfiltered)
    });
    let mut by: std::collections::BTreeMap<String, (u32, u32, [u64; 3], [u8; 3])> =
        Default::default();
    for r in &reports {
        let m = r.movie.unwrap();
        let t = by
            .entry(format!("{} {}x{}", m.tag(), m.width, m.height))
            .or_default();
        t.0 += 1;
        if let VideoOutcome::Differs { diff, .. } = &r.outcome {
            t.1 += 1;
            for p in 0..3 {
                t.2[p] += diff.planes[p].differing;
                t.3[p] = t.3[p].max(diff.planes[p].largest);
            }
        }
    }
    for (k, (n, differ, samples, largest)) in &by {
        println!(
            "{k}: {n} files, {differ} differ unfiltered; samples Y {} U {} V {}, largest Y {} U {} V {}",
            samples[0], samples[1], samples[2], largest[0], largest[1], largest[2]
        );
    }
}

/// A movie read a frame at a time.
struct Movie {
    file: File,
    header: Header,
    buf: Vec<u8>,
}

impl Movie {
    fn open(path: &Path) -> Movie {
        let mut file = File::open(path).unwrap();
        let len = file.metadata().unwrap().len();
        let mut prefix = Vec::new();
        let header = loop {
            match Header::read(&prefix, len) {
                Ok(h) => break h,
                Err(e) => {
                    // The reader never asks past the file or for what it holds.
                    let total = e.needs_more().unwrap_or_else(|| panic!("{e}"));
                    assert!(total > prefix.len() as u64 && total <= len, "{e}");
                    prefix.resize(total as usize, 0);
                    file.seek(SeekFrom::Start(0)).unwrap();
                    file.read_exact(&mut prefix).unwrap();
                }
            }
        };
        Movie {
            file,
            header,
            buf: Vec::new(),
        }
    }

    /// Frame `i`'s video packet (borrowed until the next read) and keyframe bit.
    fn video(&mut self, i: u32) -> (&[u8], bool) {
        let range = self.header.frame_range(i).unwrap();
        self.buf.resize((range.end - range.start) as usize, 0);
        self.file.seek(SeekFrom::Start(range.start)).unwrap();
        self.file.read_exact(&mut self.buf).unwrap();
        let key = self.header.is_keyframe(i).unwrap();
        let parts = self.header.split_frame(i, &self.buf).unwrap();
        (parts.video(), key)
    }

    fn decoder(&self) -> Decoder {
        let h = &self.header;
        Decoder::new(h.revision(), h.width(), h.height(), h.video_flags()).unwrap()
    }
}

/// AW.15: over the files with more than one keyframe, a decode begun at the
/// second keyframe equals the decode from frame 0 from there to the end,
/// padding included.
#[test]
#[ignore = "decodes every KB2g and KB2i file with more than one keyframe twice"]
fn a_decode_from_the_second_keyframe_equals_the_full_decode() {
    let files = g_and_i_files();
    let start = Instant::now();
    let results = each_file(&files, |f| {
        let mut full = Movie::open(&f.path);
        let n = full.header.frame_count();
        let second = (1..n).find(|&i| full.header.is_keyframe(i) == Some(true))?;
        let mut late = Movie::open(&f.path);
        let (mut a, mut b) = (full.decoder(), late.decoder());
        for i in 0..n {
            let (p, key) = full.video(i);
            let fa = a.decode_packet(p, key).unwrap().clone();
            if i >= second {
                let (p, key) = late.video(i);
                let fb = b.decode_packet(p, key).unwrap();
                if *fb != fa {
                    return Some(Err(format!(
                        "{}: frame {i} (second keyframe {second})",
                        name(&f.path)
                    )));
                }
            }
        }
        Some(Ok(u64::from(n - second)))
    });
    let mut files_checked = 0;
    let mut frames = 0;
    let mut bad = Vec::new();
    for r in results.into_iter().flatten() {
        files_checked += 1;
        match r {
            Ok(n) => frames += n,
            Err(e) => bad.push(e),
        }
    }
    println!(
        "{files_checked} files with a second keyframe, {frames} frames from it compared, {:.1} s",
        start.elapsed().as_secs_f64()
    );
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Decoded frames are game data: never inside a git working tree.
fn in_git_tree(p: &Path) -> bool {
    let p = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    p.ancestors().any(|a| a.join(".git").exists())
}

/// AW.13's input: our decode of frames `first` to `first + count - 1` as
/// visible `yuv420p`, from `GUAC_BINK2_DUMP` = `file|first|count|out.yuv`.
/// Decodes from frame 0. Game data: refuses an output inside a git tree.
#[test]
#[ignore = "writes decoded frames named by GUAC_BINK2_DUMP, outside any git tree"]
fn write_frames_for_the_judge() {
    let spec = std::env::var("GUAC_BINK2_DUMP").expect("GUAC_BINK2_DUMP=file|first|count|out");
    let parts: Vec<&str> = spec.split('|').collect();
    let [file, first, count, out] = parts[..] else {
        panic!("GUAC_BINK2_DUMP=file|first|count|out, not {spec}")
    };
    let (first, count): (u32, u32) = (first.parse().unwrap(), count.parse().unwrap());
    let out = PathBuf::from(out);
    let dir = out.parent().unwrap();
    assert!(dir.is_dir(), "{} is no folder", dir.display());
    assert!(
        !in_git_tree(dir),
        "{} is inside a git working tree",
        dir.display()
    );
    let mut m = Movie::open(Path::new(file));
    let mut d = m.decoder();
    let mut w = std::io::BufWriter::new(File::create(&out).unwrap());
    let mut bytes = Vec::new();
    for i in 0..first + count {
        let (p, key) = m.video(i);
        let f = d.decode_packet(p, key).unwrap();
        if i >= first {
            f.write_i420(&mut bytes);
            w.write_all(&bytes).unwrap();
        }
    }
    w.flush().unwrap();
    println!(
        "{count} frames from {first} of {file} into {}",
        out.display()
    );
}

/// AW.20's Bink 2 row: milliseconds a frame on one thread over a whole file
/// (`GUAC_BINK2_SPEED`, a path), every packet read before the clock starts.
#[test]
#[ignore = "times a whole-file decode named by GUAC_BINK2_SPEED"]
fn milliseconds_a_frame() {
    let path = std::env::var("GUAC_BINK2_SPEED").expect("GUAC_BINK2_SPEED=<file>");
    let mut m = Movie::open(Path::new(&path));
    let n = m.header.frame_count();
    let packets: Vec<(Vec<u8>, bool)> = (0..n)
        .map(|i| {
            let (p, k) = m.video(i);
            (p.to_vec(), k)
        })
        .collect();
    let mut d = m.decoder();
    let geo: Geometry = d.geometry();
    let mut ms = Vec::with_capacity(n as usize);
    for (p, k) in &packets {
        let t = Instant::now();
        std::hint::black_box(d.decode_packet(p, *k).unwrap());
        ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let mean = ms.iter().sum::<f64>() / ms.len() as f64;
    let mut sorted = ms.clone();
    sorted.sort_by(f64::total_cmp);
    let p95 = sorted[(sorted.len() * 95).div_ceil(100) - 1];
    println!(
        "{} ({}x{}, {n} frames): mean {mean:.2} ms, 95th percentile {p95:.2} ms, largest {:.2} ms",
        name(Path::new(&path)),
        geo.width,
        geo.height,
        sorted[sorted.len() - 1]
    );
}

/// A lane's probe: macroblock `GUAC_BINK2_WATCH` = `file|x|y|first|last`
/// described frame by frame.
#[test]
#[ignore = "describes one macroblock's decode, named by GUAC_BINK2_WATCH"]
fn watch_a_macroblock() {
    let spec = std::env::var("GUAC_BINK2_WATCH").expect("GUAC_BINK2_WATCH=file|x|y|first|last");
    let p: Vec<&str> = spec.split('|').collect();
    let [file, x, y, first, last] = p[..] else {
        panic!("{spec}")
    };
    let n = |s: &str| s.parse::<u32>().unwrap();
    let mut m = Movie::open(Path::new(file));
    let mut d = m.decoder();
    d.watch(Some((n(x) as usize, n(y) as usize)));
    for i in 0..=n(last) {
        let (pk, key) = m.video(i);
        d.decode_packet(pk, key).unwrap();
        if i >= n(first) {
            println!("frame {i}: {}", d.watched().last().unwrap());
        }
    }
}
