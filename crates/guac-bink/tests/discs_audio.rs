//! Bink Audio against stock FFmpeg over every audio track on the discs (AW.9),
//! where each track ends against its decoded words (AW.59), and the decoder's
//! speed on one long stereo 48,000 Hz track.
//!
//! `#[ignore]`d: they read the dumps (`GUAC_DUMP_DIRS`, colon-separated) and
//! run `GUAC_FFMPEG` (default `/opt/homebrew/bin/ffmpeg`), the sound reference
//! for both families, each from the process env or `.env.dev`. Run with `--profile disc`. `GUAC_BINK_JOBS` sets how many
//! files go at once (default 3); `GUAC_BINK_ONLY` keeps the files whose tag or
//! path contains it. Nothing decoded is written anywhere.
//!
//! The pass is audio.md's (What was checked): equal sample counts and every
//! interleaved float within 2e-5 of FFmpeg's, but within 1e-4 at a channel's
//! samples 0 to 3 of the track's first block, where FFmpeg's own rounding
//! peaks (section 6); both scaled by `max(1, peak)` for a track louder than
//! full scale. And the delta spec's and AW.9's: every value within 1 of
//! FFmpeg's as 16-bit, both sides rounded by audio.md's rule (section 7),
//! since 1e-4 alone lets a head value round 4 apart. FFmpeg's own 16-bit
//! output is no reference (the page says why), so its floats are compared.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use guac_bink::audio_dct::MAX_LARGEST_DECODED;
use guac_bink::compare::{SoundCompare, SoundDiff, SoundMismatch};
use guac_bink::harness::{self, AudioOutcome, AudioReport, BinkFile, Options, bink_files, dev_env};
use guac_bink::{Header, audio};

/// audio.md's pass, in float units, before the peak scaling: past a
/// channel's first [`HEAD`] samples of the track, and at them.
const PASS: f64 = 2.0e-5;
const PASS_HEAD: f64 = 1.0e-4;
const HEAD: u64 = 4;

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

fn files() -> Vec<BinkFile> {
    let only = std::env::var("GUAC_BINK_ONLY").unwrap_or_default();
    let mut all = Vec::new();
    for dir in dump_dirs() {
        all.extend(bink_files(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())));
    }
    all.retain(|f| {
        only.is_empty() || f.tag().contains(&only) || f.path.to_string_lossy().contains(&only)
    });
    all
}

fn short(path: &Path) -> String {
    let s = path.to_string_lossy();
    match s.find("game_discs/") {
        Some(i) => s[i + "game_discs/".len()..].to_string(),
        None => s.into_owned(),
    }
}

/// What a disc track's comparison with FFmpeg's floats says under the page's
/// pass, and the numbers the box's note wants.
struct Track {
    tag: String,
    line: String,
    pass: bool,
    /// The harness's own verdict, its tolerances unscaled by the peak: what
    /// `tests/compare_discs.rs` asks of every track.
    equal: bool,
    /// Samples a channel, ours.
    samples: u64,
    values: u64,
    largest: f64,
    /// Past a channel's first [`HEAD`] samples.
    past_head: f64,
    peak: f64,
    /// For the delta spec's "within 1" in 16-bit, measured rather than
    /// inferred from the float difference.
    largest_i16: u32,
    over_i16: u64,
    /// File, track, sample, channel, frame, ours, theirs.
    at: String,
    past_head_at: String,
    i16_at: String,
}

/// audio.md's pass on one comparison: 2e-5 past a channel's first [`HEAD`]
/// samples of the track, 1e-4 at them, both times `max(1, peak)`; and every
/// value within 1 as 16-bit (the delta spec), unscaled. Within 1 bounds a
/// float difference under 2 steps (6.1e-5), so 1e-4 binds only past full
/// scale, where both sides clamp.
fn within_pass(d: &SoundDiff) -> bool {
    assert_eq!(d.head, HEAD, "the harness's head is the page's");
    let scale = d.peak.max(1.0);
    d.largest_past_head <= PASS * scale && d.largest <= PASS_HEAD * scale && d.largest_i16 <= 1
}

/// The judge on built comparisons, so the pass the disc run applies is
/// checked without the discs.
#[test]
fn the_pass_is_the_pages() {
    // Mono: the reference's `theirs` at sample `at` and ours `off` from it,
    // its peak `peak` at sample 9 (where both sides agree).
    let diff = |at: usize, theirs_at: f32, off: f32, peak: f32| {
        let mut theirs = [0.0f32; 10];
        theirs[9] = peak;
        theirs[at] = theirs_at;
        let mut ours = theirs;
        ours[at] += off;
        let mut cmp = SoundCompare::new(1, PASS).with_head(HEAD, PASS_HEAD);
        cmp.feed(&ours, &theirs);
        cmp.finish(10, 10)
    };
    // The harness's defaults are the same page's pass, unscaled.
    assert_eq!(
        (PASS, PASS_HEAD, HEAD),
        (
            harness::DEFAULT_TOLERANCE,
            harness::DEFAULT_HEAD_TOLERANCE,
            harness::HEAD_SAMPLES
        )
    );
    // One 16-bit step, 3.05e-5.
    let step = 2f32.powi(-15);
    // A step from 0.49 of one rounds 0 against 1: inside 1e-4 at sample 3,
    // outside 2e-5 at sample 4.
    assert!(within_pass(&diff(3, 0.49 * step, step, 0.5)));
    assert!(!within_pass(&diff(4, 0.49 * step, step, 0.5)));
    // Inside 1e-4 at the head but 2 apart in 16-bit: 1.2 steps from 0.49
    // (0 against 2), and 2 steps from 0.
    assert!(!within_pass(&diff(0, 0.49 * step, 1.2 * step, 0.5)));
    assert!(!within_pass(&diff(0, 0.0, 2.0 * step, 0.5)));
    // Past the head: a step is past 2e-5, inside 2e-5 times a peak of 2; and
    // at that peak 1.3 steps from 0.49 is inside the float bound, 2 apart in
    // 16-bit.
    assert!(!within_pass(&diff(5, 0.0, step, 1.0)));
    assert!(within_pass(&diff(5, 0.0, step, 2.0)));
    assert!(!within_pass(&diff(5, 0.49 * step, 1.3 * step, 2.0)));
    // Up to a peak of 1 the scaling is 1, so the harness's own verdict
    // (`SoundDiff::is_equal`, unscaled, what `tests/compare_discs.rs` and
    // `bink_cmp` ask) is the same pass, its 16-bit clause included (AW.71).
    for (at, theirs_at, off, peak) in [
        (3, 0.49 * step, step, 0.5),
        (4, 0.49 * step, step, 0.5),
        (0, 0.49 * step, 1.2 * step, 0.5),
        (0, 0.0, 2.0 * step, 0.5),
        (5, 0.0, step, 1.0),
    ] {
        let d = diff(at, theirs_at, off, peak);
        assert_eq!(d.is_equal(), within_pass(&d), "{d}");
    }
    // Past full scale both sides clamp to 32,767 and the floats alone judge:
    // at a peak of 1.5, 1.4e-4 at the head is inside 1e-4 · 1.5 and 1.6e-4
    // isn't; 2.5e-5 past it is inside 2e-5 · 1.5.
    assert!(within_pass(&diff(0, 1.2, 1.4e-4, 1.5)));
    assert!(!within_pass(&diff(0, 1.2, 1.6e-4, 1.5)));
    assert!(within_pass(&diff(5, 1.2, 2.5e-5, 1.5)));
}

fn judge(file: &BinkFile, r: &AudioReport) -> Track {
    let name = short(&file.path);
    let tag = file.tag();
    let line = r.line(&name);
    let (pass, diff) = match &r.outcome {
        AudioOutcome::Equal { diff, stopped } => (!stopped && within_pass(diff), Some(diff)),
        AudioOutcome::Differs {
            diff,
            reference_ended_in,
            stray_bytes,
            at_least,
            ..
        } => {
            let counts = diff.ours == diff.theirs
                && reference_ended_in.is_none()
                && *stray_bytes == 0
                && !at_least;
            (counts && within_pass(diff), Some(diff))
        }
        _ => (false, None),
    };
    let equal = r.verdict() == harness::Verdict::Equal;
    let Some(d) = diff else {
        return Track {
            tag,
            line,
            pass,
            equal,
            samples: 0,
            values: 0,
            largest: f64::INFINITY,
            past_head: f64::INFINITY,
            peak: 0.0,
            largest_i16: u32::MAX,
            over_i16: 0,
            at: String::new(),
            past_head_at: String::new(),
            i16_at: String::new(),
        };
    };
    let place = |m: Option<SoundMismatch>, frame: Option<u32>| match m {
        Some(m) => format!(
            "{name} track {} sample {} channel {}{} ours {:e} theirs {:e}",
            r.track,
            m.sample(),
            m.channel(),
            frame.map_or(String::new(), |f| format!(" frame {f}")),
            m.ours,
            m.theirs
        ),
        None => format!("{name} track {}: none differ", r.track),
    };
    Track {
        tag,
        line,
        pass,
        equal,
        samples: d.samples_per_channel().0,
        values: d.ours,
        largest: d.largest,
        past_head: d.largest_past_head,
        peak: d.peak,
        largest_i16: d.largest_i16,
        over_i16: d.over_i16,
        at: place(d.largest_at, r.largest_in_frame),
        past_head_at: place(d.largest_past_head_at, None),
        i16_at: place(d.largest_i16_at, None),
    }
}

#[derive(Default)]
struct Tally {
    files: u64,
    tracks: u64,
    failed: u64,
    /// Tracks the harness's unscaled verdict calls anything but equal.
    unequal: u64,
    samples: u64,
    values: u64,
    largest: f64,
    largest_at: String,
    past_head: f64,
    past_head_at: String,
    over_1e5: u64,
    past_head_over_1e5: u64,
    peak: f64,
    largest_i16: u32,
    largest_i16_at: String,
    /// Values more than 1 apart in 16-bit, every track's summed.
    over_i16: u64,
    /// Tracks whose 16-bit output isn't FFmpeg's to the bit.
    tracks_off_by_1: u64,
}

impl Tally {
    fn add(&mut self, t: &Track) {
        self.over_i16 += t.over_i16;
        self.tracks_off_by_1 += u64::from(t.largest_i16 >= 1);
        if t.largest_i16 > self.largest_i16 || self.largest_i16_at.is_empty() {
            self.largest_i16 = t.largest_i16;
            self.largest_i16_at = t.i16_at.clone();
        }
        self.tracks += 1;
        self.failed += u64::from(!t.pass);
        self.unequal += u64::from(!t.equal);
        self.samples += t.samples;
        self.values += t.values;
        self.over_1e5 += u64::from(t.largest > 1e-5);
        self.past_head_over_1e5 += u64::from(t.past_head > 1e-5);
        self.peak = self.peak.max(t.peak);
        if t.largest > self.largest || self.largest_at.is_empty() {
            self.largest = t.largest;
            self.largest_at = t.at.clone();
        }
        if t.past_head > self.past_head || self.past_head_at.is_empty() {
            self.past_head = t.past_head;
            self.past_head_at = t.past_head_at.clone();
        }
    }

    fn line(&self, what: &str) -> String {
        format!(
            "{what}: {} files, {} tracks, {} failed, {} not equal to the harness, \
             {} samples a channel ({} values), \
             largest {:.3e} ({:.3} of a 16-bit step) at {}; {} tracks past 1e-5; \
             past the first {HEAD} samples largest {:.3e} at {}; {} tracks past 1e-5 there; \
             peak {:.4}; 16-bit: largest {} at {}, {} values more than 1 apart, \
             {} tracks not equal to the bit",
            self.files,
            self.tracks,
            self.failed,
            self.unequal,
            self.samples,
            self.values,
            self.largest,
            self.largest * 32_768.0,
            self.largest_at,
            self.over_1e5,
            self.past_head,
            self.past_head_at,
            self.past_head_over_1e5,
            self.peak,
            self.largest_i16,
            self.largest_i16_at,
            self.over_i16,
            self.tracks_off_by_1
        )
    }
}

#[test]
#[ignore = "reads every Bink file under GUAC_DUMP_DIRS and runs stock FFmpeg on each audio track"]
fn every_audio_track_matches_stock_ffmpeg() {
    let start = Instant::now();
    let files = files();
    assert!(!files.is_empty(), "no Bink file under GUAC_DUMP_DIRS");
    // AW.70 and AW.134: every track's header word from 1 to the decoder's
    // cap, so the open refuses no disc track (the discs run from 69,120 to
    // 145,920).
    let mut words = (0u32, String::new());
    let mut least = (u32::MAX, String::new());
    for file in &files {
        let h = header(&mut File::open(&file.path).unwrap()).expect("the header reads");
        for (k, t) in h.tracks().iter().enumerate() {
            let word = t.largest_decoded_packet();
            assert!(
                (1..=MAX_LARGEST_DECODED).contains(&word),
                "{} track {k}: largest decoded packet {word}, outside 1 to the cap",
                short(&file.path)
            );
            if word > words.0 {
                words = (word, format!("{} track {k}", short(&file.path)));
            }
            if word < least.0 {
                least = (word, format!("{} track {k}", short(&file.path)));
            }
        }
    }
    println!(
        "largest decoded packet words: at least {} ({}), at most {} ({}), cap \
         {MAX_LARGEST_DECODED}",
        least.0, least.1, words.0, words.1
    );
    let jobs = std::env::var("GUAC_BINK_JOBS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(3)
        .max(1);
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Vec<Track>)>> = Mutex::new(Vec::new());
    let opts = Options {
        env: dev_env,
        ..Options::default()
    };
    std::thread::scope(|s| {
        for _ in 0..jobs {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(file) = files.get(i) else { break };
                    let first = harness::compare_audio(&file.path, 0, &opts);
                    let tracks = first.movie.map_or(0, |m| m.tracks);
                    let mut out = Vec::new();
                    if tracks > 0 {
                        out.push(judge(file, &first));
                    }
                    for t in 1..tracks {
                        out.push(judge(file, &harness::compare_audio(&file.path, t, &opts)));
                    }
                    let bad = out.iter().filter(|t| !t.pass).count();
                    eprintln!(
                        "{}/{} {} {} tracks{}",
                        i + 1,
                        files.len(),
                        short(&file.path),
                        out.len(),
                        if bad > 0 {
                            format!(", {bad} FAILED")
                        } else {
                            String::new()
                        }
                    );
                    results.lock().unwrap().push((i, out));
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(i, _)| *i);
    let mut by_tag: std::collections::BTreeMap<String, Tally> = Default::default();
    let mut all = Tally::default();
    let mut bad = Vec::new();
    for (i, tracks) in &results {
        let tag = files[*i].tag();
        by_tag.entry(tag).or_default().files += 1;
        all.files += 1;
        for t in tracks {
            by_tag.get_mut(&t.tag).unwrap().add(t);
            all.add(t);
            if !t.pass {
                bad.push(t.line.clone());
            }
        }
    }
    for (tag, t) in &by_tag {
        println!("{}", t.line(tag));
    }
    println!("{}", all.line("all"));
    println!(
        "{jobs} files at a time, {:.1} s wall",
        start.elapsed().as_secs_f64()
    );
    assert!(
        bad.is_empty(),
        "{} tracks fail audio.md's pass:\n{}",
        bad.len(),
        bad.join("\n")
    );
    if std::env::var("GUAC_BINK_ONLY")
        .unwrap_or_default()
        .is_empty()
    {
        // AW.7's walk by content and AW.8's track count.
        assert_eq!((all.files, all.tracks), (495, 4_371));
    }
}

/// AW.59 (audio.md section 1, Where a track ends): over every disc track,
/// where the container ends it (`Header::track_length`, the movie's length
/// rounded down) against its packets' decoded words, summed packet by packet
/// as audio.md says. The rule's end is never past the words' sum, so a player
/// never stops past what the packets hold, and the sum is never more than the
/// page's 1.2 samples past the exact length; the count by how far the sum runs
/// past the end is what the box's note gives. No FFmpeg: the words and the
/// header alone, every frame read once.
#[test]
#[ignore = "reads every Bink file under GUAC_DUMP_DIRS"]
fn every_tracks_end_is_the_movies_length_inside_its_decoded_words() {
    let start = Instant::now();
    let files = files();
    assert!(!files.is_empty(), "no Bink file under GUAC_DUMP_DIRS");
    // Tracks by how far the words' sum runs past the rule's end: 0, 1, 2.
    let mut past = [0u64; 3];
    // The largest and smallest of (sum - exact length), in samples, and where.
    let mut over = (f64::NEG_INFINITY, String::new());
    let mut under = (f64::INFINITY, String::new());
    // How far whole blocks run past the rule's end, at most.
    let mut blocks_past = (0u128, String::new());
    let mut tracks = 0u64;
    let mut buf = Vec::new();
    for file in &files {
        let mut f = File::open(&file.path).unwrap();
        let Some(h) = header(&mut f) else {
            panic!("{}: the header doesn't read", short(&file.path))
        };
        let n = h.tracks().len();
        let mut stated = vec![0u64; n];
        let mut blocks = vec![0u64; n];
        let l: Vec<u64> = (0..n).map(|k| block_len(&h, k)).collect();
        for fr in h.frames() {
            let fr = fr.unwrap_or_else(|e| panic!("{}: {e}", file.path.display()));
            buf.clear();
            f.seek(SeekFrom::Start(fr.range.start)).unwrap();
            (&mut f)
                .take(fr.range.end - fr.range.start)
                .read_to_end(&mut buf)
                .unwrap();
            let parts = h.split_frame(fr.index, &buf).unwrap();
            for (k, t) in h.tracks().iter().enumerate() {
                if let Some(p) = parts.audio(k) {
                    let c = u64::from(t.channels());
                    let decoded = u64::from(p.decoded_bytes());
                    stated[k] += decoded / (2 * c);
                    // audio.md section 9, check 3: the blocks a packet holds.
                    blocks[k] += decoded.div_ceil(2 * c * l[k]);
                }
            }
        }
        let (num, den) = h.rate();
        for (k, t) in h.tracks().iter().enumerate() {
            tracks += 1;
            let at = format!("{} track {k}", short(&file.path));
            let end = h.track_length(t);
            let sum = u128::from(stated[k]);
            assert!(
                end <= sum,
                "{at}: ends at {end}, past its decoded words' {sum}"
            );
            let by = usize::try_from(sum - end).unwrap();
            assert!(by < past.len(), "{at}: the words run {by} past the end");
            past[by] += 1;
            // sum - frames · rate · den / num, as a fraction over num.
            let exact_x_num =
                u128::from(h.frame_count()) * u128::from(t.sample_rate()) * u128::from(den);
            let diff = (sum * u128::from(num)) as f64 - exact_x_num as f64;
            let diff = diff / f64::from(num);
            // 1.2 samples: 5 · (sum · num - exact · num) <= 6 · num.
            assert!(
                5 * (sum * u128::from(num)) <= 5 * exact_x_num + 6 * u128::from(num),
                "{at}: the words' sum is {diff} past the exact length"
            );
            if diff > over.0 {
                over = (diff, at.clone());
            }
            if diff < under.0 {
                under = (diff, at.clone());
            }
            let whole = u128::from(blocks[k]) * u128::from(l[k]);
            assert!(
                whole >= end,
                "{at}: whole blocks end at {whole}, before {end}"
            );
            if whole - end > blocks_past.0 {
                blocks_past = (whole - end, at);
            }
        }
    }
    println!(
        "{} files, {tracks} tracks: the decoded words' sum equals the movie-length end on {}, \
         1 past it on {}, 2 past on {}; sum less the exact length from {:.3} ({}) to {:.3} ({}); \
         whole blocks at most {} past the end ({}); {:.1} s",
        files.len(),
        past[0],
        past[1],
        past[2],
        under.0,
        under.1,
        over.0,
        over.1,
        blocks_past.0,
        blocks_past.1,
        start.elapsed().as_secs_f64()
    );
    if std::env::var("GUAC_BINK_ONLY")
        .unwrap_or_default()
        .is_empty()
    {
        assert_eq!(tracks, 4_371);
    }
}

/// `L`, samples a channel a block, for track `k` (audio.md section 2).
fn block_len(h: &Header, k: usize) -> u64 {
    let t = &h.tracks()[k];
    guac_bink::audio_dct::TrackParams::new(
        h.family(),
        h.revision(),
        t.sample_rate(),
        t.flags(),
        t.largest_decoded_packet(),
    )
    .unwrap_or_else(|e| panic!("track {k}: {e}"))
    .block_len() as u64
}

/// The header from a prefix, read longer as the reader asks; `None` when
/// the container refuses the file or asks for no more than it was given.
fn header(f: &mut File) -> Option<Header> {
    let len = f.metadata().unwrap().len();
    let mut head = Vec::new();
    let mut want = 64u64;
    loop {
        head.clear();
        f.seek(SeekFrom::Start(0)).unwrap();
        f.take(want).read_to_end(&mut head).unwrap();
        match Header::read(&head, len) {
            Ok(h) => return Some(h),
            Err(e) => match e.needs_more() {
                Some(total) if total > head.len() as u64 && total <= len => want = total,
                _ => return None,
            },
        }
    }
}

/// Every packet of one track, read from the file in frame order.
fn packets(path: &Path, track: usize) -> (Header, Vec<Vec<u8>>) {
    let mut f = File::open(path).unwrap();
    let h = header(&mut f).expect("the header reads");
    let mut out = Vec::new();
    let mut buf = Vec::new();
    for fr in h.frames() {
        let fr = fr.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        buf.clear();
        f.seek(SeekFrom::Start(fr.range.start)).unwrap();
        (&mut f)
            .take(fr.range.end - fr.range.start)
            .read_to_end(&mut buf)
            .unwrap();
        let parts = h.split_frame(fr.index, &buf).unwrap();
        if let Some(p) = parts.audio(track) {
            out.push(p.bytes().to_vec());
        }
    }
    (h, out)
}

#[test]
#[ignore = "reads the discs to find the longest stereo 48,000 Hz track and times its decode"]
fn a_stereo_48_khz_track_decodes_many_times_real_time_on_one_thread() {
    // The longest stereo 48,000 Hz track by frame count.
    let mut best: Option<(u32, PathBuf, usize)> = None;
    for file in files() {
        let Some(h) = header(&mut File::open(&file.path).unwrap()) else {
            continue;
        };
        for (k, t) in h.tracks().iter().enumerate() {
            if t.sample_rate() == 48_000
                && t.is_stereo()
                && best.as_ref().is_none_or(|b| h.frame_count() > b.0)
            {
                best = Some((h.frame_count(), file.path.clone(), k));
            }
        }
    }
    let (frames, path, track) = best.expect("no stereo 48,000 Hz track");
    let (h, pkts) = packets(&path, track);
    let mut times = Vec::new();
    let mut samples = 0usize;
    let mut out = Vec::with_capacity(1 << 20);
    for _ in 0..5 {
        let mut d = audio::open(&h, track).unwrap();
        samples = 0;
        let t0 = Instant::now();
        for p in &pkts {
            out.clear();
            samples += d
                .decode(&guac_bink::AudioPacket::new(p).unwrap(), &mut out)
                .unwrap();
            std::hint::black_box(&out);
        }
        times.push(t0.elapsed().as_secs_f64());
    }
    times.sort_by(f64::total_cmp);
    let seconds = (samples / 2) as f64 / 48_000.0;
    println!(
        "{} track {track}: {frames} frames, {} packets, {:.1} s of stereo sound; \
         decode {:.4} s best, {:.4} s median of 5: {:.0} times real time (best), {:.0} (median)",
        short(&path),
        pkts.len(),
        seconds,
        times[0],
        times[2],
        seconds / times[0],
        seconds / times[2]
    );
    assert!(seconds / times[2] > 1.0, "slower than real time");
}

/// Where one track's differences from FFmpeg sit inside their blocks: every
/// value past 5e-6, counted by its sample's place in the block (a block is
/// `L` samples a channel, and whole blocks run from the track's start), and
/// the ten largest. `GUAC_BINK_PROBE` names the file, `GUAC_BINK_TRACK` the
/// track's position (default 0). For a page question, not a pass.
#[test]
#[ignore = "runs stock FFmpeg over the one file GUAC_BINK_PROBE names"]
fn probe_where_a_tracks_differences_sit() {
    let Ok(path) = std::env::var("GUAC_BINK_PROBE") else {
        println!("GUAC_BINK_PROBE is unset: nothing to probe");
        return;
    };
    let path = PathBuf::from(path);
    let track: usize = std::env::var("GUAC_BINK_TRACK")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let (h, pkts) = packets(&path, track);
    let mut d = audio::open(&h, track).unwrap();
    let c = usize::from(d.channels());
    let l = guac_bink::audio_dct::TrackParams::new(
        h.family(),
        h.revision(),
        h.tracks()[track].sample_rate(),
        h.tracks()[track].flags(),
        h.tracks()[track].largest_decoded_packet(),
    )
    .unwrap()
    .block_len();
    let mut ours = Vec::new();
    for p in &pkts {
        d.decode(&guac_bink::AudioPacket::new(p).unwrap(), &mut ours)
            .unwrap();
    }
    let cmd = harness::RefCommand::audio(harness::audio_program(dev_env), &path, track);
    let out = std::process::Command::new(&cmd.program)
        .args(&cmd.args)
        .output()
        .unwrap();
    assert!(out.status.success());
    let theirs: Vec<f32> = out
        .stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    assert_eq!(ours.len(), theirs.len());
    let mut by_place = std::collections::BTreeMap::<usize, (u64, f64)>::new();
    let mut top: Vec<(f64, usize)> = Vec::new();
    let peak = theirs.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    for (i, (&a, &b)) in ours.iter().zip(&theirs).enumerate() {
        let diff = (f64::from(a) - f64::from(b)).abs();
        if diff > 5e-6 {
            let place = (i / c) % l;
            let e = by_place.entry(place).or_default();
            e.0 += 1;
            e.1 = e.1.max(diff);
        }
        top.push((diff, i));
        if top.len() > 64 {
            top.sort_by(|x, y| y.0.total_cmp(&x.0));
            top.truncate(10);
        }
    }
    top.sort_by(|x, y| y.0.total_cmp(&x.0));
    top.truncate(10);
    println!(
        "{} track {track}: {} channels, L {l}, {} values, peak {peak}",
        short(&path),
        c,
        ours.len()
    );
    println!("values past 5e-6 by place in the block (place: count, largest):");
    for (place, (n, m)) in &by_place {
        println!("  {place}: {n}, {m:.3e}");
    }
    println!("the ten largest:");
    for (diff, i) in top {
        let s = i / c;
        println!(
            "  {diff:.3e} at sample {s} channel {} (block {}, place {}): ours {:e}, theirs {:e}",
            i % c,
            s / l,
            s % l,
            ours[i],
            theirs[i]
        );
    }
}
