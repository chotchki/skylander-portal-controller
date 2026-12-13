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

mod common;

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

    /// Every frame's video packet and keyframe bit, read whole.
    fn packets(&mut self) -> Vec<(Vec<u8>, bool)> {
        (0..self.header.frame_count())
            .map(|i| {
                let (p, k) = self.video(i);
                (p.to_vec(), k)
            })
            .collect()
    }
}

/// AW.15: over the files with more than one keyframe, a decode begun at the
/// second keyframe equals the decode from frame 0 from there to the end,
/// padding included. Beside it (AW.203), a fresh decoder at EVERY later
/// keyframe gives the full decode's frames up to the next keyframe: the
/// second keyframe sits 1 or 3 frames in on four files, too few for a leak of
/// the last frame's state to show there, and 208 of the 406 keyframes after
/// frame 0 are past the second. On the whole corpus the counts are asserted
/// (198 files, 406 later keyframes, 97,433 frames on each arm), so neither
/// arm can come up short and pass.
#[test]
#[ignore = "decodes every KB2g and KB2i file with more than one keyframe three times"]
fn a_decode_from_the_second_keyframe_equals_the_full_decode() {
    let files = g_and_i_files();
    let start = Instant::now();
    let results = each_file(&files, |f| {
        let mut full = Movie::open(&f.path);
        let n = full.header.frame_count();
        let second = (1..n).find(|&i| full.header.is_keyframe(i) == Some(true))?;
        let (mut late, mut each) = (Movie::open(&f.path), Movie::open(&f.path));
        let (mut a, mut b) = (full.decoder(), late.decoder());
        let mut fresh: Option<Decoder> = None;
        let (mut keys, mut each_frames) = (0u32, 0u64);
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
            if key && i > 0 {
                keys += 1;
                fresh = Some(each.decoder());
            }
            if let Some(d) = fresh.as_mut() {
                let (p, key) = each.video(i);
                if *d.decode_packet(p, key).unwrap() != fa {
                    return Some(Err(format!(
                        "{}: frame {i}, from the keyframe before it",
                        name(&f.path)
                    )));
                }
                each_frames += 1;
            }
        }
        Some(Ok((
            name(&f.path),
            second,
            u64::from(n - second),
            keys,
            each_frames,
        )))
    });
    let (mut files_checked, mut frames, mut keys, mut each_frames) = (0, 0, 0, 0);
    let mut bad = Vec::new();
    for r in results.into_iter().flatten() {
        files_checked += 1;
        match r {
            Ok((file, second, k, ks, e)) => {
                println!(
                    "{file}: from keyframe {second}, {k} frames equal; {ks} later keyframes, {e} frames \
                     from the keyframe before each equal"
                );
                frames += k;
                keys += ks;
                each_frames += e;
            }
            Err(e) => bad.push(e),
        }
    }
    println!(
        "{files_checked} files with a second keyframe, {frames} frames from it compared; {keys} later \
         keyframes, {each_frames} frames from the keyframe before each compared, {:.1} s",
        start.elapsed().as_secs_f64()
    );
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    if std::env::var("GUAC_BINK2_ONLY")
        .unwrap_or_default()
        .is_empty()
    {
        assert_eq!(
            (files_checked, keys, frames, each_frames),
            (198, 406, 97_433, 97_433),
            "AW.15's corpus, whole"
        );
    }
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

/// AW.20's Bink 2 `g` and `i` rows: milliseconds a frame on one thread over
/// a whole file (`GUAC_BINK2_SPEED`, a path) by AW.20's one method
/// (`common::milliseconds_a_frame`: every packet read before the clock, the
/// best of five passes by mean with its 95th percentile, the 1-minute load).
#[test]
#[ignore = "times a whole-file decode named by GUAC_BINK2_SPEED"]
fn milliseconds_a_frame() {
    let path = std::env::var("GUAC_BINK2_SPEED").expect("GUAC_BINK2_SPEED=<file>");
    let mut m = Movie::open(Path::new(&path));
    let packets = m.packets();
    let geo: Geometry = m.decoder().geometry();
    let speed = common::milliseconds_a_frame(
        &packets,
        || m.decoder(),
        |d, p, k| {
            std::hint::black_box(d.decode_packet(p, k).unwrap());
        },
    );
    println!(
        "{} ({}x{}), {speed}",
        name(Path::new(&path)),
        geo.width,
        geo.height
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

// ---- Revision f (openspec AW.14, AW.91's f half, AW.20's f row) -------------
//
// `GUAC_BINK2F_ONLY` keeps the `KB2f` files whose path holds that text. RAD is
// the measure for `f` (design decision 5), so the open reference is asked about
// keyframes alone: its residual faults (video2f.md 11 items 1 and 2) leave it
// equal to the page's decode on 1,240 of the 19,767 inter frames (1,195 in the
// six placeholders, 45 before a run's first difference: the bink README's
// count), and it equals 133 of the 149 keyframes, all 149 with two test
// switches (items 3 and 4, F13).

use guac_bink::harness::judge::{JudgeOptions, JudgeOutcome, OurPlanes, judge};
use guac_bink::video2::revf;

/// Every `KB2f` file, by its first bytes, filtered by `GUAC_BINK2F_ONLY`.
fn f_files() -> Vec<BinkFile> {
    let only = std::env::var("GUAC_BINK2F_ONLY").unwrap_or_default();
    let mut files = Vec::new();
    for dir in dump_dirs() {
        for f in bink_files(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
            if f.tag() == "KB2f" && f.path.to_string_lossy().contains(&only) {
                files.push(f);
            }
        }
    }
    assert!(!files.is_empty(), "no KB2f file under GUAC_DUMP_DIRS");
    files
}

impl Movie {
    fn decoder_f(&self) -> revf::Decoder {
        let h = &self.header;
        revf::Decoder::new(h.width(), h.height(), h.video_flags()).unwrap()
    }
}

/// One keyframe that isn't byte for byte the open reference's: its frame,
/// flags word, differing samples and largest difference a plane (Y, U, V),
/// and the first differing sample (plane, x, y, ours, theirs).
type KeyDiff = (u32, u32, [u64; 3], [u8; 3], (usize, usize, usize, u8, u8));

/// AW.14: every keyframe of every `KB2f` file, decoded from no reference,
/// against the open reference's planes, every keyframe compared rather than
/// stopping at a file's first difference. The page's rules leave it on 16 of
/// the 149 (video2f.md 11, F12), where RAD decides
/// (`rad_judges_every_f_frame`), so by default the test asserts only that
/// every keyframe decodes and was compared. Its two keyframe differences
/// are test switches: `GUAC_BINK2F_LEVELFIRST=1` dequantises in the patch's
/// order (5.6, 11 item 3) and `GUAC_BINK2F_FUSED=1` fuses the transform's
/// three multiply-adds (11 item 4); with both on, every keyframe must equal
/// it byte for byte (F13).
#[test]
#[ignore = "decodes every keyframe of every KB2f file beside the open reference"]
fn every_f_keyframe_beside_the_open_reference() {
    use guac_bink::harness::judge::{PlaneSource, ReferencePlanes};
    let files = f_files();
    let level_first = std::env::var("GUAC_BINK2F_LEVELFIRST").as_deref() == Ok("1");
    let fused = std::env::var("GUAC_BINK2F_FUSED").as_deref() == Ok("1");
    let start = Instant::now();
    let results = each_file(&files, |f| {
        let mut m = Movie::open(&f.path);
        let mut d = m.decoder_f();
        if level_first {
            d.set_dequant_order(revf::DequantOrder::LevelFirst);
        }
        if fused {
            d.set_transform_ops(revf::TransformOps::Fused);
        }
        let mut reference = ReferencePlanes::new(&f.path, dev_env);
        let mut diffs: Vec<KeyDiff> = Vec::new();
        let mut keys = 0u32;
        for i in 0..m.header.frame_count() {
            if m.header.is_keyframe(i) != Some(true) {
                continue;
            }
            let (p, _) = m.video(i);
            let flags = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
            let ours = d.decode_packet(p, true).unwrap().clone();
            let theirs = reference
                .frame(i)
                .unwrap_or_else(|e| panic!("{}: {e}", name(&f.path)));
            keys += 1;
            let (mut n, mut big, mut first) = ([0u64; 3], [0u8; 3], None);
            for (pl, (a, b)) in ours.planes().iter().zip(theirs.planes()).enumerate() {
                for y in 0..a.height() {
                    for (x, (&u, &v)) in a.row(y).iter().zip(b.row(y)).enumerate() {
                        if u != v {
                            n[pl] += 1;
                            big[pl] = big[pl].max(u.abs_diff(v));
                            first.get_or_insert((pl, x, y, u, v));
                        }
                    }
                }
            }
            if let Some(first) = first {
                diffs.push((i, flags, n, big, first));
            }
        }
        (keys, diffs)
    });
    let (mut keys, mut off) = (0u32, 0usize);
    for (f, (k, diffs)) in files.iter().zip(&results) {
        keys += k;
        off += diffs.len();
        println!("{}: {k} keyframes, {} differ", name(&f.path), diffs.len());
        for (i, flags, n, big, (pl, x, y, u, v)) in diffs {
            println!(
                "  keyframe {i} (flags {flags:#x}): samples Y {} U {} V {}, largest {} {} {};                  first {} ({x}, {y}) ours {u} theirs {v}",
                n[0],
                n[1],
                n[2],
                big[0],
                big[1],
                big[2],
                ["Y", "U", "V"][*pl]
            );
        }
    }
    println!(
        "{} KB2f files, {keys} keyframes compared, {} equal, {off} differ ({}), {:.1} s",
        files.len(),
        keys as usize - off,
        match (level_first, fused) {
            (false, false) => "the page's arithmetic",
            (true, false) => "level-first dequantiser",
            (false, true) => "fused transform",
            (true, true) => "level-first dequantiser and fused transform",
        },
        start.elapsed().as_secs_f64()
    );
    assert_eq!(keys, 149, "every KB2f keyframe on the discs");
    if level_first && fused {
        assert_eq!(off, 0, "the open reference's keyframe arithmetic (F13)");
    }
}

/// AW.14's walk and its page facts: every frame of every `KB2f` file through
/// the decoder with its counters on. Each frame must decode, start its second
/// slice on its offset word and end 0 to 31 bits before its packet's end, a
/// re-measure of F1, which the page's own parser found; and no smoothed
/// sample may land on 0.49999997 or 0.5, with 14 on 1.5 (F12, AW.185), the
/// discs' answer behind 7.1's last step. The counters' other sums print, the
/// page facts F12 lists.
#[test]
#[ignore = "decodes every frame of every KB2f file and counts what it meets"]
fn every_f_frame_decodes_with_its_page_facts() {
    let files = f_files();
    let start = Instant::now();
    let results = each_file(&files, |f| {
        let mut m = Movie::open(&f.path);
        let mut d = m.decoder_f();
        d.count_into(true);
        let n = m.header.frame_count();
        for i in 0..n {
            let (p, key) = m.video(i);
            if let Err(e) = d.decode_packet(p, key) {
                return (n, Err(format!("{}: frame {i}: {e}", name(&f.path))), None);
            }
        }
        let s = d.stats().unwrap().clone();
        (n, Ok(()), Some(s))
    });
    let mut total = revf::stats::Stats::default();
    let (mut frames, mut bad) = (0u64, Vec::new());
    for (f, (n, r, s)) in files.iter().zip(results) {
        frames += u64::from(n);
        match r {
            Ok(()) => {
                let s = s.unwrap();
                println!(
                    "{}: {n} frames, offset-word misses {}, loose ends {}",
                    name(&f.path),
                    s.offset_word_mismatches,
                    s.loose_ends
                );
                if s.offset_word_mismatches != 0 || s.loose_ends != 0 {
                    bad.push(format!("{}: slices off their words", name(&f.path)));
                }
                total.add(&s);
            }
            Err(e) => bad.push(e),
        }
    }
    println!(
        "{} files, {frames} frames, {:.1} s\n{total}",
        files.len(),
        start.elapsed().as_secs_f64()
    );
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    if std::env::var("GUAC_BINK2F_ONLY")
        .unwrap_or_default()
        .is_empty()
    {
        assert_eq!(total.smooth_low_sums, [0, 0, 14], "F12's low sums");
    }
}

/// The runs `rad_judges_every_f_frame` gives RAD's converter over a file of
/// `n` frames, `chunk` at a time: each run's first frame and length, and the
/// first frame it tallies. RAD's frame writer needs a run of at least 2
/// (video2f.md 12), so a last run of 1 takes the frame before it along,
/// judged twice and tallied once. No disc file meets that at the default 300
/// (no `KB2f` frame count is 1 past a multiple of 300), but a
/// `GUAC_BINK2F_CHUNK` can.
fn runs(n: u32, chunk: u32) -> Vec<(u32, u32, u32)> {
    let mut out = Vec::new();
    let mut first = 0;
    while first < n {
        let count = chunk.min(n - first);
        let (from, count) = if count == 1 && first > 0 {
            (first - 1, 2)
        } else {
            (first, count)
        };
        out.push((from, count, first));
        first = from + count;
    }
    out
}

/// [`runs`] on counts built for it: a last run of 1 becomes the two frames
/// ending the file, and over every count and chunk each frame is tallied
/// exactly once and every run is 2 frames or more (a 1-frame file aside).
#[test]
fn a_last_run_of_one_takes_the_frame_before_it() {
    assert_eq!(runs(30, 300), [(0, 30, 0)]);
    assert_eq!(runs(600, 300), [(0, 300, 0), (300, 300, 300)]);
    assert_eq!(
        runs(601, 300),
        [(0, 300, 0), (300, 300, 300), (599, 2, 600)]
    );
    assert_eq!(runs(5, 2), [(0, 2, 0), (2, 2, 2), (3, 2, 4)]);
    for n in 1..80 {
        for chunk in 2..12 {
            let mut tallied = vec![0u32; n as usize];
            for (from, count, first) in runs(n, chunk) {
                assert!(count >= 2 || n == 1, "{n} frames, runs of {chunk}");
                assert!(from <= first && first < from + count && from + count <= n);
                for f in first..from + count {
                    tallied[f as usize] += 1;
                }
            }
            assert!(
                tallied.iter().all(|&t| t == 1),
                "{n} frames, runs of {chunk}"
            );
        }
    }
}

/// AW.14's measure: RAD's frames against ours through colour.md's exact
/// arithmetic over the whole of every `KB2f` file, in runs of
/// `GUAC_BINK2F_CHUNK` frames (300 by default) for RAD's converter
/// ([`runs`]). The tally fails closed: a run that wasn't judged whole, or a
/// file whose judged frames don't add up to its frame count, is a failure,
/// never a pass. One decoder a file carries across its runs, so each frame
/// decodes once. Every judged frame prints a line (its differing pixels and
/// largest channel difference), so a log can be recounted frame by frame.
#[test]
#[ignore = "runs RAD's converter over every frame of every KB2f file"]
fn rad_judges_every_f_frame() {
    let files = f_files();
    let chunk: u32 = std::env::var("GUAC_BINK2F_CHUNK")
        .ok()
        .and_then(|c| c.parse().ok())
        .unwrap_or(300)
        .max(2);
    let opts = JudgeOptions {
        env: dev_env,
        ..JudgeOptions::default()
    };
    let start = Instant::now();
    let mut bad = Vec::new();
    let mut all = (0u64, 0u64, 0u64);
    for f in &files {
        let n = Movie::open(&f.path).header.frame_count();
        let mut planes = OurPlanes::new(&f.path);
        let (mut judged, mut equal, mut differing) = (0u64, 0u64, 0u64);
        // The largest channel difference over the file and the last frame
        // off RAD, which say whether an error grows along a run.
        let (mut largest, mut last_off) = (0u8, 0u32);
        let mut first_off: Option<String> = None;
        let mut failed: Option<String> = None;
        for (from, count, first) in runs(n, chunk) {
            let t = Instant::now();
            let r = if from < first {
                let mut fresh = OurPlanes::new(&f.path);
                judge(&f.path, from, count, &mut fresh, &opts)
            } else {
                judge(&f.path, from, count, &mut planes, &opts)
            };
            let took = t.elapsed().as_secs_f64();
            if r.outcome != JudgeOutcome::Judged || r.frames.len() as u32 != count {
                failed = Some(format!("frames {from}+{count}: {}", r.outcome));
                break;
            }
            for j in r.frames.iter().filter(|j| j.frame >= first) {
                println!(
                    "  {} frame {}: {} differing pixels, largest {}",
                    name(&f.path),
                    j.frame,
                    j.exact.differing,
                    j.exact.largest
                );
                judged += 1;
                if j.exact.is_equal() {
                    equal += 1;
                } else {
                    differing += j.exact.differing;
                    largest = largest.max(j.exact.largest);
                    last_off = j.frame;
                    first_off.get_or_insert_with(|| format!("frame {}: {}", j.frame, j.exact));
                }
            }
            println!(
                "  {} {from}+{count}: {} equal, {:.1} s, load {}",
                name(&f.path),
                r.frames.iter().filter(|j| j.exact.is_equal()).count(),
                took,
                common::load()
            );
        }
        let whole = failed.is_none() && judged == u64::from(n);
        println!(
            "{}: {judged}/{n} frames judged, {equal} equal, {differing} differing pixels{}{}",
            name(&f.path),
            first_off
                .as_ref()
                .map(|s| format!(", largest {largest}, last frame off {last_off}, first {s}"))
                .unwrap_or_default(),
            failed
                .as_ref()
                .map(|s| format!(", NOT JUDGED WHOLE: {s}"))
                .unwrap_or_default()
        );
        all.0 += judged;
        all.1 += equal;
        all.2 += differing;
        if !whole || differing != 0 {
            bad.push(name(&f.path));
        }
    }
    println!(
        "{} files, {} frames judged, {} equal, {} differing pixels, {:.1} s",
        files.len(),
        all.0,
        all.1,
        all.2,
        start.elapsed().as_secs_f64()
    );
    assert!(bad.is_empty(), "{} files: {}", bad.len(), bad.join(", "));
}

/// AW.91's revision f half: over the `KB2f` files with more than one
/// keyframe, a decoder started at the second keyframe gives the frames of
/// the decode from frame 0, padding included, from there to the end. Beside
/// it, a fresh decoder at EVERY later keyframe gives the full decode's frames
/// up to the next keyframe: the second keyframe sits 2 to 4 frames in on
/// five files, too few for a leak of the last frame's state to show there.
/// On the whole corpus the counts are asserted (9 files, 131 later keyframes,
/// 17,827 frames on each arm), so neither arm can come up short and pass.
#[test]
#[ignore = "decodes every KB2f file with more than one keyframe three times"]
fn a_decode_from_the_second_f_keyframe_equals_the_full_decode() {
    let files = f_files();
    let start = Instant::now();
    let results = each_file(&files, |f| {
        let mut full = Movie::open(&f.path);
        let n = full.header.frame_count();
        let second = (1..n).find(|&i| full.header.is_keyframe(i) == Some(true))?;
        let (mut late, mut each) = (Movie::open(&f.path), Movie::open(&f.path));
        let (mut a, mut b) = (full.decoder_f(), late.decoder_f());
        let mut fresh: Option<revf::Decoder> = None;
        let (mut keys, mut each_frames) = (0u32, 0u64);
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
            if key && i > 0 {
                keys += 1;
                fresh = Some(each.decoder_f());
            }
            if let Some(d) = fresh.as_mut() {
                let (p, key) = each.video(i);
                if *d.decode_packet(p, key).unwrap() != fa {
                    return Some(Err(format!(
                        "{}: frame {i}, from the keyframe before it",
                        name(&f.path)
                    )));
                }
                each_frames += 1;
            }
        }
        let tail = u64::from(n - second);
        Some(Ok((name(&f.path), second, tail, keys, each_frames)))
    });
    let (mut files_checked, mut frames, mut keys, mut each_frames) = (0, 0, 0, 0);
    let mut bad = Vec::new();
    for r in results.into_iter().flatten() {
        files_checked += 1;
        match r {
            Ok((file, second, k, ks, e)) => {
                println!(
                    "{file}: from keyframe {second}, {k} frames equal; {ks} later keyframes, {e} frames \
                     from the keyframe before each equal"
                );
                frames += k;
                keys += ks;
                each_frames += e;
            }
            Err(e) => bad.push(e),
        }
    }
    println!(
        "{files_checked} files with a second keyframe, {frames} frames from it compared; {keys} later \
         keyframes, {each_frames} frames from the keyframe before each compared, {:.1} s",
        start.elapsed().as_secs_f64()
    );
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    if std::env::var("GUAC_BINK2F_ONLY")
        .unwrap_or_default()
        .is_empty()
    {
        assert_eq!(
            (files_checked, keys, frames, each_frames),
            (9, 131, 17_827, 17_827),
            "AW.91's corpus, whole"
        );
    }
}

/// AW.20's revision `f` rows: milliseconds a frame on one thread over a whole
/// `KB2f` file (`GUAC_BINK2F_SPEED`, a path), by the same method as the `g`
/// and `i` rows and Bink 1's (`common::milliseconds_a_frame`).
#[test]
#[ignore = "times a whole-file KB2f decode named by GUAC_BINK2F_SPEED"]
fn f_milliseconds_a_frame() {
    let path = std::env::var("GUAC_BINK2F_SPEED").expect("GUAC_BINK2F_SPEED=<file>");
    let mut m = Movie::open(Path::new(&path));
    let packets = m.packets();
    let geo = m.decoder_f().geometry();
    let speed = common::milliseconds_a_frame(
        &packets,
        || m.decoder_f(),
        |d, p, k| {
            std::hint::black_box(d.decode_packet(p, k).unwrap());
        },
    );
    println!(
        "{} ({}x{}), {speed}",
        name(Path::new(&path)),
        geo.width,
        geo.height
    );
}
