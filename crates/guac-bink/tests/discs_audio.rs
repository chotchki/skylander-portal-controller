//! Bink Audio against stock FFmpeg over every audio track on the discs (AW.9),
//! and the decoder's speed on one long stereo 48,000 Hz track.
//!
//! `#[ignore]`d: they read the dumps (`GUAC_DUMP_DIRS`, colon-separated) and
//! run `GUAC_FFMPEG` (default `/opt/homebrew/bin/ffmpeg`), the sound reference
//! for both families. Run with `--profile disc`. `GUAC_BINK_JOBS` sets how many
//! files go at once (default 3); `GUAC_BINK_ONLY` keeps the files whose tag or
//! path contains it. Nothing decoded is written anywhere.
//!
//! The pass is audio.md's (What was checked): equal sample counts and every
//! interleaved float within 2e-5 of FFmpeg's, scaled by `max(1, peak)` for a
//! track louder than full scale. FFmpeg's 16-bit output is no reference (the
//! page says why), so floats are compared.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use guac_bink::harness::{self, AudioOutcome, AudioReport, BinkFile, Options, bink_files};
use guac_bink::{Header, audio};

/// audio.md's pass, in float units, before the peak scaling.
const PASS: f64 = 2.0e-5;

fn dump_dirs() -> Vec<PathBuf> {
    let dirs = std::env::var("GUAC_DUMP_DIRS").expect(
        "GUAC_DUMP_DIRS is unset: name the folder(s) holding the disc dumps, colon-separated",
    );
    dirs.split(':')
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
    /// Samples a channel, ours.
    samples: u64,
    values: u64,
    largest: f64,
    peak: f64,
    /// File, track, sample, channel, frame, ours, theirs.
    at: String,
}

fn judge(file: &BinkFile, r: &AudioReport) -> Track {
    let name = short(&file.path);
    let tag = file.tag();
    let line = r.line(&name);
    let (pass, diff) = match &r.outcome {
        AudioOutcome::Equal { diff, stopped } => (!stopped, Some(diff)),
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
            (
                counts && diff.largest <= PASS * diff.peak.max(1.0),
                Some(diff),
            )
        }
        _ => (false, None),
    };
    let Some(d) = diff else {
        return Track {
            tag,
            line,
            pass,
            samples: 0,
            values: 0,
            largest: f64::INFINITY,
            peak: 0.0,
            at: String::new(),
        };
    };
    let at = match d.largest_at {
        Some(m) => format!(
            "{name} track {} sample {} channel {} frame {} ours {:e} theirs {:e}",
            r.track,
            m.sample(),
            m.channel(),
            r.largest_in_frame.map_or("?".into(), |f| f.to_string()),
            m.ours,
            m.theirs
        ),
        None => format!("{name} track {}: none differ", r.track),
    };
    Track {
        tag,
        line,
        pass,
        samples: d.samples_per_channel().0,
        values: d.ours,
        largest: d.largest,
        peak: d.peak,
        at,
    }
}

#[derive(Default)]
struct Tally {
    files: u64,
    tracks: u64,
    failed: u64,
    samples: u64,
    values: u64,
    largest: f64,
    largest_at: String,
    over_1e5: u64,
    peak: f64,
}

impl Tally {
    fn add(&mut self, t: &Track) {
        self.tracks += 1;
        self.failed += u64::from(!t.pass);
        self.samples += t.samples;
        self.values += t.values;
        self.over_1e5 += u64::from(t.largest > 1e-5);
        self.peak = self.peak.max(t.peak);
        if t.largest > self.largest || self.largest_at.is_empty() {
            self.largest = t.largest;
            self.largest_at = t.at.clone();
        }
    }

    fn line(&self, what: &str) -> String {
        format!(
            "{what}: {} files, {} tracks, {} failed, {} samples a channel ({} values), \
             largest {:.3e} ({:.3} of a 16-bit step) at {}; {} tracks past 1e-5; peak {:.4}",
            self.files,
            self.tracks,
            self.failed,
            self.samples,
            self.values,
            self.largest,
            self.largest * 32_768.0,
            self.largest_at,
            self.over_1e5,
            self.peak
        )
    }
}

#[test]
#[ignore = "reads every Bink file under GUAC_DUMP_DIRS and runs stock FFmpeg on each audio track"]
fn every_audio_track_matches_stock_ffmpeg() {
    let start = Instant::now();
    let files = files();
    assert!(!files.is_empty(), "no Bink file under GUAC_DUMP_DIRS");
    let jobs = std::env::var("GUAC_BINK_JOBS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(3)
        .max(1);
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Vec<Track>)>> = Mutex::new(Vec::new());
    let opts = Options::default();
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

/// The header from a prefix, read longer as the reader asks; `None` when
/// the container refuses the file.
fn header(f: &mut File) -> Option<Header> {
    let mut head = Vec::new();
    let mut want = 64u64;
    loop {
        head.clear();
        f.seek(SeekFrom::Start(0)).unwrap();
        f.take(want).read_to_end(&mut head).unwrap();
        match Header::read(&head) {
            Ok(h) => return Some(h),
            Err(e) => want = e.needs_more()?,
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
