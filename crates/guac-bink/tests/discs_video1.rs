//! Bink 1 video over the discs (AW.10): every `BIKi` file under
//! `GUAC_DUMP_DIRS` decoded beside stock FFmpeg through the harness, every
//! plane of every frame compared byte for byte, with the counts video1.md
//! leaves `OPEN:` gathered on the way; and the decoder's speed on one thread.
//!
//! `#[ignore]`d: they read the dumps and run the reference (`GUAC_FFMPEG`,
//! default `/opt/homebrew/bin/ffmpeg`), each from the process env or
//! `.env.dev`. Run with `--profile disc`. Nothing
//! decoded is written anywhere. `GUAC_BINK_JOBS` sets how many files are
//! compared at once (default 3).

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use guac_bink::harness::{self, BinkFile, Options, Verdict, bink_files, dev_env};
use guac_bink::video1::Decoder;
use guac_bink::video1::stats::Stats;
use guac_bink::{Error, Frame, Header, VideoDecoder};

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

fn bink1_files() -> Vec<BinkFile> {
    let mut all = Vec::new();
    for dir in dump_dirs() {
        let found = bink_files(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        all.extend(found.into_iter().filter(|f| f.tag() == "BIKi"));
    }
    all
}

/// The decoder with its counters on, adding them to `sink` when dropped (the
/// harness drops it at the file's end).
struct Counting {
    inner: Decoder,
    sink: Arc<Mutex<Stats>>,
}

impl VideoDecoder for Counting {
    fn decode(&mut self, packet: &[u8], _keyframe: bool) -> Result<&Frame, Error> {
        self.inner.decode_packet(packet)
    }
}

impl Drop for Counting {
    fn drop(&mut self) {
        if let Some(s) = self.inner.stats() {
            self.sink.lock().unwrap().add(s);
        }
    }
}

fn load() -> String {
    std::process::Command::new("sysctl")
        .args(["-n", "vm.loadavg"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

#[test]
#[ignore = "reads every BIKi file under GUAC_DUMP_DIRS and runs stock FFmpeg beside it"]
fn every_bink1_frame_equals_stock_ffmpeg() {
    let files = bink1_files();
    let jobs = std::env::var("GUAC_BINK_JOBS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(3)
        .max(1);
    println!("load at the start: {}", load());
    let started = Instant::now();
    let sink = Arc::new(Mutex::new(Stats::default()));
    let next = AtomicUsize::new(0);
    let lines = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs {
            // The harness takes a 'static opener, so each holds its own Arc.
            let sink = Arc::clone(&sink);
            s.spawn(|| {
                let open = move |h: &Header| -> Result<Box<dyn VideoDecoder>, Error> {
                    let mut inner = Decoder::for_header(h)?;
                    inner.count_into(true);
                    Ok(Box::new(Counting {
                        inner,
                        sink: Arc::clone(&sink),
                    }))
                };
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(f) = files.get(i) else { break };
                    let opts = Options {
                        env: dev_env,
                        ..Options::default()
                    };
                    let r = harness::compare_video_with(&f.path, &opts, &open);
                    let name = f.path.display().to_string();
                    let frames = r.movie.map_or(0, |m| m.frames);
                    lines.lock().unwrap().push((
                        name.clone(),
                        r.verdict(),
                        r.compared,
                        frames,
                        r.line(&name),
                    ));
                }
            });
        }
    });
    let wall = started.elapsed();
    let mut lines = lines.into_inner().unwrap();
    lines.sort();
    let equal = lines.iter().filter(|l| l.1 == Verdict::Equal).count();
    let compared: u64 = lines.iter().map(|l| u64::from(l.2)).sum();
    let declared: u64 = lines.iter().map(|l| u64::from(l.3)).sum();
    for l in lines.iter().filter(|l| l.1 != Verdict::Equal) {
        println!("{}", l.4);
    }
    println!(
        "{} BIKi files, {equal} equal; {compared} frames compared of {declared}; {:.1} s wall at {jobs} jobs; load at the end: {}",
        lines.len(),
        wall.as_secs_f64(),
        load()
    );
    println!("{}", sink.lock().unwrap());
    assert_eq!(lines.len(), 133, "BIKi files under GUAC_DUMP_DIRS");
    assert_eq!(declared, 138_936);
    assert_eq!(
        equal,
        lines.len(),
        "files whose every frame equals the reference"
    );
    assert_eq!(compared, declared);
    assert_eq!(sink.lock().unwrap().frames, declared);
}

/// Milliseconds a frame on this thread, our decoder alone (the packet
/// already in memory, nothing compared), over every frame of each file
/// named by `GUAC_BINK1_SPEED` (colon-separated paths), by default Giants'
/// `eruptor.mov`; the mean and the 95th percentile of three passes, the best
/// pass's numbers kept. Run it alone, by name: with `--ignored` and no name
/// it shares the Mac with the comparison above and its numbers mean less.
#[test]
#[ignore = "times the decoder over a Giants intro read in place"]
fn bink1_milliseconds_a_frame() {
    let paths: Vec<PathBuf> = match std::env::var("GUAC_BINK1_SPEED") {
        Ok(v) if !v.is_empty() => v.split(':').map(PathBuf::from).collect(),
        _ => vec![
            dump_dirs()
                .into_iter()
                .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
                .map(|e| e.path().join("PS3_GAME/USRDIR/movies/eruptor.mov"))
                .find(|p| p.is_file())
                .expect("no */PS3_GAME/USRDIR/movies/eruptor.mov under GUAC_DUMP_DIRS"),
        ],
    };
    for path in paths {
        let bytes = std::fs::read(&path).unwrap();
        let header = Header::read(&bytes, bytes.len() as u64).unwrap();
        let packets: Vec<&[u8]> = header
            .frames()
            .map(|f| {
                let f = f.unwrap();
                let frame = &bytes[f.range.start as usize..f.range.end as usize];
                header.split_frame(f.index, frame).unwrap().video()
            })
            .collect();
        let before = load();
        let mut best: Option<(f64, f64, f64)> = None;
        for _ in 0..3 {
            let mut d = Decoder::for_header(&header).unwrap();
            let mut ms = Vec::with_capacity(packets.len());
            for p in &packets {
                let t = Instant::now();
                std::hint::black_box(d.decode_packet(p).unwrap());
                ms.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            let mean = ms.iter().sum::<f64>() / ms.len() as f64;
            ms.sort_by(f64::total_cmp);
            let p95 = ms[(ms.len() * 95).div_ceil(100) - 1];
            let max = ms[ms.len() - 1];
            if best.is_none_or(|b| mean < b.0) {
                best = Some((mean, p95, max));
            }
        }
        let (mean, p95, max) = best.unwrap();
        println!(
            "{}: {}x{}, {} frames: mean {mean:.3} ms, 95th percentile {p95:.3} ms, largest {max:.3} ms a frame; load before {before}, after {}",
            path.display(),
            header.width(),
            header.height(),
            packets.len(),
            load()
        );
    }
}
