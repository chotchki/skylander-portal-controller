//! Hostile input into the container reader (design decision 4): random movies
//! built field by field, every truncation of a valid movie, mutated valid
//! movies and every value of every audio length word of the seeds' frames.
//! Each asserts no panic, a peak heap within the input's length plus what the
//! header may declare, and nothing allocated before a refusal (container.md,
//! What a reader refuses). AW.18 adds the codec layers here as they land.
//!
//! No dependency: the cases come from a SplitMix64 seeded per test, so a
//! failure names a case that reruns the same. The heap is measured by a
//! thread-local tracking allocator, which is why this is an integration test:
//! the library forbids `unsafe`. `GUAC_BINK_CASES` multiplies the case counts
//! for a longer local run.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;
use std::panic::{self, AssertUnwindSafe};
use std::thread::LocalKey;

use guac_bink::container::{MAX_FRAMES, MAX_TRACKS, has_extra_word};
use guac_bink::fixtures::{AudioSpec, FrameSpec, Movie, TrackSpec, seeds};
use guac_bink::{Family, Header, Kind, audio, video};

/// Bink Audio's packets (AW.9), in a folder cargo doesn't take as a test.
#[path = "properties/audio_packets.rs"]
mod audio_packets;

struct Tracking;

thread_local! {
    static LIVE: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

fn note(delta: isize) {
    // try_with: the allocator also runs during thread teardown, after the
    // thread-locals are gone.
    let _ = LIVE.try_with(|live| {
        let now = live.get() + delta;
        live.set(now);
        let _ = PEAK.try_with(|peak| peak.set(peak.get().max(now)));
    });
}

// SAFETY: every call forwards to `System` unchanged; the counters only observe.
unsafe impl GlobalAlloc for Tracking {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            note(layout.size() as isize);
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            note(layout.size() as isize);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        note(-(layout.size() as isize));
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            note(new_size as isize - layout.size() as isize);
        }
        new
    }
}

#[global_allocator]
static GLOBAL: Tracking = Tracking;

/// Peak heap this thread held above where it started, while `f` ran. Nests:
/// an outer measure still sees an inner one's peak.
fn peak_heap_of(f: impl FnOnce()) -> usize {
    let start = LIVE.with(Cell::get);
    let outer = PEAK.with(Cell::get);
    PEAK.with(|peak| peak.set(start));
    f();
    let peak = PEAK.with(Cell::get);
    PEAK.with(|p| p.set(outer.max(peak)));
    (peak - start).max(0) as usize
}

// How far the cases got, so a generator can't drift back to bouncing off the
// magic unnoticed.
thread_local! {
    static READS: Cell<u64> = const { Cell::new(0) };
    static SPLITS_OK: Cell<u64> = const { Cell::new(0) };
    static SPLITS_REFUSED: Cell<u64> = const { Cell::new(0) };
}

fn bump(counter: &'static LocalKey<Cell<u64>>) {
    counter.with(|c| c.set(c.get() + 1));
}

/// Headers read, frames split and frames refused, since the last [`reach`].
#[derive(Debug, Clone, Copy)]
struct Reach {
    reads: u64,
    splits_ok: u64,
    splits_refused: u64,
}

fn reach() -> Reach {
    let take = |c: &'static LocalKey<Cell<u64>>| c.with(|c| c.replace(0));
    Reach {
        reads: take(&READS),
        splits_ok: take(&SPLITS_OK),
        splits_refused: take(&SPLITS_REFUSED),
    }
}

/// The most the reader may hold for an input of `len` bytes: the track list
/// and the index lie inside the prefix, so together they are under `len`
/// (12 bytes a track on disk and in memory, 4 a frame); a split holds one
/// 24-byte entry a declared track, at most 256 of them.
fn budget(len: usize) -> usize {
    len + 24 * MAX_TRACKS as usize + 1024
}

/// One pass of what a caller does with `file` holding its first `have` bytes:
/// read the header; once it reads, split every frame the file holds, the
/// frame's own bytes and one more and one fewer, and open each decoder.
/// Answers the prefix length the reader asked for, if it did, after checking
/// the ask lies past what it held and inside the file. A refusal from the
/// reader or the split must come with nothing allocated.
fn exercise(file: &[u8], have: usize) -> Result<Option<u64>, String> {
    let len = file.len() as u64;
    let mut read = None;
    let peak = peak_heap_of(|| read = Some(Header::read(&file[..have], len)));
    let header = match read.expect("the read ran") {
        Ok(h) => h,
        Err(e) => {
            if peak != 0 {
                return Err(format!("allocated {peak} heap bytes, then refused: {e}"));
            }
            let Some(total) = e.needs_more() else {
                return Ok(None);
            };
            if total <= have as u64 || total > len {
                return Err(format!(
                    "asked for {total} bytes, holding {have} of {len}: {e}"
                ));
            }
            return Ok(Some(total));
        }
    };
    bump(&READS);
    for f in header.frames() {
        let f = match f {
            Ok(f) => f,
            // The file ends inside this frame; so does every one after it.
            Err(e) if e.kind() == &Kind::Truncated && e.frame().is_some() => break,
            Err(e) => return Err(format!("a frame's range refused: {e}")),
        };
        let (start, end) = (f.range.start as usize, f.range.end as usize);
        let mut split = None;
        let peak = peak_heap_of(|| {
            split = Some(
                header
                    .split_frame(f.index, &file[start..end])
                    .map(|p| p.audio_packets().len()),
            );
        });
        match split.expect("the split ran") {
            Ok(_) => bump(&SPLITS_OK),
            Err(e) if peak != 0 => {
                return Err(format!("allocated {peak} heap bytes, then refused: {e}"));
            }
            Err(_) => bump(&SPLITS_REFUSED),
        }
        if end < file.len() && header.split_frame(f.index, &file[start..=end]).is_ok() {
            return Err(format!("split frame {} from a slice a byte long", f.index));
        }
        if end > start && header.split_frame(f.index, &file[start..end - 1]).is_ok() {
            return Err(format!("split frame {} from a slice a byte short", f.index));
        }
    }
    black_box(header.duration().as_f64());
    black_box(header.keyframe_count());
    black_box(header.longest_frame());
    black_box(header.track_by_id(0));
    let _ = black_box(video::open(&header));
    for k in 0..header.tracks().len() {
        let _ = black_box(audio::open(&header, k));
    }
    Ok(None)
}

/// A caller's pass over a file of which it holds the first `have` bytes.
type Pass = fn(&[u8], usize) -> Result<Option<u64>, String>;

/// One pass of `f`, measured: a panic, a broken contract or a heap peak over
/// the budget is a failure; a refusal is not.
fn measure(f: Pass, file: &[u8], have: usize) -> Result<Option<u64>, String> {
    let mut outcome = None;
    let peak = peak_heap_of(|| {
        outcome = Some(panic::catch_unwind(AssertUnwindSafe(|| {
            f(black_box(file), have)
        })));
    });
    let needed = match outcome {
        Some(Ok(r)) => r?,
        _ => return Err(format!("panicked on a {}-byte input", file.len())),
    };
    let limit = budget(file.len());
    if peak > limit {
        return Err(format!(
            "peaked at {peak} heap bytes on a {}-byte input (budget {limit})",
            file.len()
        ));
    }
    Ok(needed)
}

/// One file as two callers treat it: one pulling from an empty prefix, reading
/// what the reader asks for (at most twice), and one holding the whole file,
/// which the reader must never ask for more.
fn check(f: Pass, file: &[u8]) -> Result<(), String> {
    let mut have = 0;
    for round in 0..3 {
        match measure(f, file, have)? {
            None => break,
            Some(_) if round == 2 => {
                return Err(format!(
                    "asked for more a third time, from a {}-byte input",
                    file.len()
                ));
            }
            Some(total) => have = total as usize,
        }
    }
    match measure(f, file, file.len())? {
        None => Ok(()),
        Some(total) => Err(format!(
            "asked for {total} bytes holding the whole {}-byte file",
            file.len()
        )),
    }
}

/// SplitMix64: small, fast and enough for picking cases.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }

    fn within(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next() % (u64::from(hi - lo) + 1)) as u32
    }
}

fn cases(base: usize) -> usize {
    let factor = std::env::var("GUAC_BINK_CASES")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(1)
        .max(1);
    base * factor
}

/// Length and offset fields are where readers go wrong, so whole words get
/// edge values.
const EDGES: [u32; 14] = [
    0,
    1,
    3,
    4,
    0x10,
    256,
    257,
    4096,
    4097,
    1_000_000,
    1_000_001,
    0x7fff_ffff,
    0x8000_0000,
    u32::MAX,
];

fn mutate(rng: &mut Rng, buf: &mut Vec<u8>) {
    let len = buf.len();
    match rng.below(8) {
        0 if len > 0 => {
            let at = rng.below(len);
            buf[at] ^= 1 << rng.below(8);
        }
        1 if len > 0 => {
            let at = rng.below(len);
            buf[at] = rng.next() as u8;
        }
        2 | 3 if len >= 4 => {
            // aligned half the time: every header and index field is
            let mut at = rng.below(len - 3);
            if rng.below(2) == 0 {
                at &= !3;
            }
            let v = if rng.below(4) == 0 {
                rng.next() as u32
            } else {
                EDGES[rng.below(EDGES.len())]
            };
            buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        4 if len >= 4 => {
            // a word near the input's own length, as an offset would be
            let at = rng.below(len - 3) & !3;
            let delta = rng.below(17) as i64 - 8;
            let v = (len as i64 + delta).clamp(0, u32::MAX as i64) as u32;
            buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        5 => buf.truncate(rng.below(len + 1)),
        6 => {
            let at = rng.below(len + 1);
            let n = 1 + rng.below(16);
            let ins = rng.bytes(n);
            buf.splice(at..at, ins);
        }
        7 if len > 0 => {
            let at = rng.below(len);
            let n = 1 + rng.below(16);
            buf.drain(at..(at + n).min(len));
        }
        _ => {}
    }
}

/// A word for a header field: mostly inside `lo..=hi`, else an edge value or
/// anything at all.
fn field(rng: &mut Rng, lo: u32, hi: u32) -> u32 {
    match rng.below(8) {
        0 => EDGES[rng.below(EDGES.len())],
        1 => rng.next() as u32,
        _ => rng.within(lo, hi),
    }
}

/// A frame of `len` random bytes, half the time with its tracks' length words
/// walked and written from a list of the values a reader goes wrong on: 0, 1
/// to 3, a length that fits, exactly what is left, one past it and anything.
fn random_frame(rng: &mut Rng, len: usize, tracks: usize) -> Vec<u8> {
    let mut b = rng.bytes(len);
    if rng.below(2) == 0 {
        let mut pos = 0;
        for _ in 0..tracks {
            if len - pos < 4 {
                break;
            }
            let left = (len - pos - 4) as u32;
            let v = match rng.below(6) {
                0 => 0,
                1 => rng.within(1, 3),
                2 if left >= 4 => rng.within(4, left),
                3 => left + 1,
                4 => left,
                _ => rng.next() as u32,
            };
            b[pos..pos + 4].copy_from_slice(&v.to_le_bytes());
            pos += 4;
            match usize::try_from(v) {
                Ok(v) if v <= len - pos => pos += v,
                _ => break,
            }
        }
    }
    b
}

/// A random movie built field by field (design decision 4's random streams),
/// so most cases get past the header to the index rules and the frames: a
/// real magic 7 times in 8, every count and size mostly in range, an index
/// that agrees with its frames unless one word is broken on purpose, frames of
/// random bytes and length words, and a cut a quarter of the time.
fn random_movie(rng: &mut Rng) -> Vec<u8> {
    let magic: [u8; 4] = match rng.below(16) {
        0 => *[b"BIKb", b"BIKk", b"KB2j", b"KB2h"][rng.below(4)],
        1 => rng.bytes(4).try_into().unwrap(),
        _ => *[b"BIKi", b"KB2f", b"KB2g", b"KB2i"][rng.below(4)],
    };
    let extra = match &magic[..3] {
        b"BIK" => has_extra_word(Family::Bink1, magic[3]),
        b"KB2" => has_extra_word(Family::Bink2, magic[3]),
        _ => rng.below(2) == 0,
    };
    let frames = field(rng, 1, 64);
    let tracks = field(rng, 0, 8);
    // What is laid out: the declared counts, at most 64 frames and 16 tracks,
    // so a huge count meets an index or a table the file can't hold.
    let (built_frames, built_tracks) = (frames.min(64) as usize, tracks.min(16) as usize);
    let fixed = if extra { 48 } else { 44 };
    let index_at = fixed + 12 * built_tracks;
    let index_end = index_at + 4 * (built_frames + 1);
    let bodies: Vec<Vec<u8>> = (0..built_frames)
        .map(|_| {
            // Even lengths mostly; an odd one moves every later offset's low
            // bit onto the keyframe bit.
            let len = 2 * rng.below(129) + usize::from(rng.below(16) == 0);
            random_frame(rng, len, built_tracks)
        })
        .collect();
    let total = index_end + bodies.iter().map(Vec::len).sum::<usize>();
    let largest = bodies.iter().map(Vec::len).max().unwrap_or(0) as u32;
    let or_any = |rng: &mut Rng, v: u32| {
        if rng.below(8) == 0 {
            rng.next() as u32
        } else {
            v
        }
    };

    let mut out = Vec::with_capacity(total);
    out.extend(magic);
    let size = or_any(rng, total as u32 - 8);
    let largest = or_any(rng, largest);
    let words = [
        size,
        frames,
        largest,
        frames,
        field(rng, 1, 4096),
        field(rng, 1, 4096),
        field(rng, 1, u32::MAX),
        field(rng, 1, u32::MAX),
        rng.next() as u32,
        tracks,
    ];
    for w in words {
        out.extend(w.to_le_bytes());
    }
    if extra {
        out.extend((rng.next() as u32).to_le_bytes());
    }
    out.extend(rng.bytes(12 * built_tracks));
    let mut at = index_end as u32;
    let mut index = Vec::with_capacity(built_frames + 1);
    for (i, b) in bodies.iter().enumerate() {
        let key = i == 0 || rng.below(4) == 0;
        index.push(at | u32::from(key));
        at += b.len() as u32;
    }
    index.push(at);
    if rng.below(8) == 0 {
        let k = rng.below(index.len());
        index[k] = rng.next() as u32;
    }
    for w in index {
        out.extend(w.to_le_bytes());
    }
    for b in bodies {
        out.extend(b);
    }
    if rng.below(4) == 0 {
        out.truncate(rng.below(out.len() + 1));
    }
    out
}

fn run_random(f: Pass, seed: u64, n: usize) -> Result<Reach, String> {
    reach();
    let mut rng = Rng(seed);
    for case in 0..n {
        let input = random_movie(&mut rng);
        check(f, &input).map_err(|e| format!("random case {case} (seed {seed}): {e}"))?;
    }
    Ok(reach())
}

fn run_mutated(f: Pass, seed: u64, n: usize) -> Result<Reach, String> {
    reach();
    let seeds = seeds();
    let mut rng = Rng(seed);
    for case in 0..n {
        let which = rng.below(seeds.len());
        let mut input = seeds[which].clone();
        for _ in 0..1 + rng.below(8) {
            mutate(&mut rng, &mut input);
        }
        check(f, &input)
            .map_err(|e| format!("mutated case {case} of seed movie {which} (seed {seed}): {e}"))?;
    }
    Ok(reach())
}

/// A generator's cases reached past the header to the frames: a share of
/// them read a header, and many frames split and many were refused (each case
/// is checked twice, from an empty prefix and whole).
fn assert_reach(what: &str, r: Reach, cases: usize, reads_per_100: u64, splits: u64) {
    println!("{what}: {cases} cases, {r:?}");
    assert!(
        r.reads * 100 >= reads_per_100 * cases as u64,
        "{what}: {} headers read in {cases} cases",
        r.reads
    );
    assert!(
        r.splits_ok >= splits && r.splits_refused >= splits,
        "{what}: {r:?}"
    );
}

#[test]
fn every_seed_movie_reads_and_splits_whole() {
    for (i, movie) in seeds().iter().enumerate() {
        let h = Header::read(movie, movie.len() as u64).unwrap_or_else(|e| panic!("seed {i}: {e}"));
        assert_eq!(h.file_size(), movie.len() as u64, "seed {i}");
        for f in h.frames() {
            let f = f.unwrap_or_else(|e| panic!("seed {i}: {e}"));
            let bytes = &movie[f.range.start as usize..f.range.end as usize];
            h.split_frame(f.index, bytes)
                .unwrap_or_else(|e| panic!("seed {i}: {e}"));
        }
        check(exercise, movie).unwrap_or_else(|e| panic!("seed {i}: {e}"));
    }
}

#[test]
fn every_truncation_of_every_seed() {
    for (i, movie) in seeds().iter().enumerate() {
        for cut in 0..movie.len() {
            check(exercise, &movie[..cut]).unwrap_or_else(|e| panic!("seed {i} cut at {cut}: {e}"));
        }
    }
}

#[test]
fn random_movies() {
    let n = cases(8_192);
    let r = run_random(exercise, 0x5eed_0001, n).unwrap_or_else(|e| panic!("{e}"));
    // Measured 2026-12-10: 2,022 reads, 7,244 splits and 38,496 refusals.
    assert_reach("random movies", r, n, 15, 3_000);
}

#[test]
fn mutated_movies() {
    let n = cases(16_384);
    let r = run_mutated(exercise, 0x5eed_0002, n).unwrap_or_else(|e| panic!("{e}"));
    // Measured 2026-12-10: 5,294 reads, 8,266 splits and 2,020 refusals.
    assert_reach("mutated movies", r, n, 20, 1_000);
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// Every value from 0 to the frame's length plus 4 in every audio length word
/// of every seed frame: the odd remainders random bytes rarely leave where a
/// length word should be. No panic, whatever the split answers.
#[test]
fn every_audio_length_in_every_seed_frame() {
    for (s, movie) in seeds().iter().enumerate() {
        let h = Header::read(movie, movie.len() as u64).unwrap();
        for f in h.frames() {
            let f = f.unwrap();
            let frame = &movie[f.range.start as usize..f.range.end as usize];
            let mut words = Vec::new();
            let mut pos = 0;
            for _ in h.tracks() {
                words.push(pos);
                pos += 4 + le32(frame, pos) as usize;
            }
            for &at in &words {
                let mut b = frame.to_vec();
                for v in 0..=frame.len() as u32 + 4 {
                    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
                    let r = panic::catch_unwind(AssertUnwindSafe(|| {
                        let _ = black_box(h.split_frame(f.index, &b));
                    }));
                    assert!(
                        r.is_ok(),
                        "seed {s} frame {} word at {at}: length {v} panicked",
                        f.index
                    );
                }
            }
        }
    }
}

/// The most a valid header can declare, read whole within the budget: a
/// million frames, and 256 tracks with a packet each in every frame. Random
/// and mutated bytes never build these.
#[test]
fn the_largest_declared_sizes_stay_within_budget() {
    let bytes = million_frames();
    let needed = Header::read(&bytes[..44], bytes.len() as u64)
        .unwrap_err()
        .needs_more();
    assert_eq!(needed, Some(44 + 4 * (u64::from(MAX_FRAMES) + 1)));
    check(exercise, &bytes).unwrap_or_else(|e| panic!("a million frames: {e}"));

    let bytes = wide(|| packets(8));
    let h = Header::read(&bytes, bytes.len() as u64).unwrap();
    assert_eq!(h.tracks().len(), 256);
    check(exercise, &bytes).unwrap_or_else(|e| panic!("256 tracks: {e}"));
}

/// A million 4-byte frames, no tracks: the index alone is 4 MB.
fn million_frames() -> Vec<u8> {
    let mut million = Movie::new(Family::Bink2, b'g', 16, 16);
    million.frames = (0..MAX_FRAMES)
        .map(|i| FrameSpec::new(i == 0, vec![], vec![0; 4]))
        .collect();
    million.build()
}

fn packets(decoded: u32) -> Vec<Option<AudioSpec>> {
    (0..MAX_TRACKS)
        .map(|_| Some(AudioSpec::new(decoded, vec![1; 4])))
        .collect()
}

/// The most tracks a header may declare, each with a packet in both frames:
/// the longest packet list a split builds.
fn wide(frame: impl Fn() -> Vec<Option<AudioSpec>>) -> Vec<u8> {
    let mut wide = Movie::new(Family::Bink2, b'i', 16, 16);
    for k in 0..MAX_TRACKS {
        wide = wide.track(TrackSpec::new(0x5000, 48_000, k, 8));
    }
    wide.frame(FrameSpec::new(true, frame(), vec![0; 4]))
        .frame(FrameSpec::new(false, frame(), vec![0; 4]))
        .build()
}

/// container.md, What a reader refuses: "before allocating anything sized by
/// the file". The index and the track list wait for every index rule, a
/// frame's packet list for every length word; each case would hold kilobytes
/// to megabytes if they didn't.
#[test]
fn a_refusal_allocates_nothing() {
    let bytes = million_frames();
    let index_at = 44;
    let index_end = index_at + 4 * (MAX_FRAMES as usize + 1);
    for (what, at) in [
        ("the first entry", index_at),
        ("the end entry", index_at + 4 * MAX_FRAMES as usize),
    ] {
        let mut b = bytes[..index_end].to_vec();
        let moved = le32(&b, at) + 4;
        b[at..at + 4].copy_from_slice(&moved.to_le_bytes());
        let mut read = None;
        let peak = peak_heap_of(|| read = Some(Header::read(&b, bytes.len() as u64)));
        let e = read.unwrap().expect_err(what);
        assert_eq!(peak, 0, "{what} moved: {e}");
    }

    // 256 tracks, the first length word 1 (under 4, not 0).
    let bytes = wide(|| packets(8));
    let h = Header::read(&bytes, bytes.len() as u64).unwrap();
    let r = h.frame_range(0).unwrap();
    let mut frame = bytes[r.start as usize..r.end as usize].to_vec();
    frame[..4].copy_from_slice(&1u32.to_le_bytes());
    let mut split = None;
    let peak = peak_heap_of(|| split = Some(h.split_frame(0, &frame).map(|_| ())));
    let e = split.take().unwrap().expect_err("a length of 1");
    assert_eq!(peak, 0, "{e}");
    // and the last track's word runs past the frame
    let mut frame = bytes[r.start as usize..r.end as usize].to_vec();
    let last = 255 * 12;
    frame[last..last + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    let peak = peak_heap_of(|| split = Some(h.split_frame(0, &frame).map(|_| ())));
    let e = split.unwrap().expect_err("a length past the frame");
    assert_eq!(peak, 0, "{e}");
}

// The harness checks itself against readers that misbehave on purpose, so a
// green run above means something.

fn panics(file: &[u8], _: usize) -> Result<Option<u64>, String> {
    let _ = black_box(&file[..file.len() + 1]);
    Ok(None)
}

fn greedy(file: &[u8], _: usize) -> Result<Option<u64>, String> {
    black_box(vec![0u8; file.len() * 2 + (1 << 16)]);
    Ok(None)
}

fn frugal(file: &[u8], have: usize) -> Result<Option<u64>, String> {
    black_box(file[..have].to_vec());
    Ok(None)
}

/// Asks for one more byte every time, as a reader that never settles would.
fn insatiable(_: &[u8], have: usize) -> Result<Option<u64>, String> {
    Ok(Some(have as u64 + 1))
}

#[test]
fn the_harness_reports_a_panic() {
    let e = run_random(panics, 1, 16).unwrap_err();
    assert!(e.contains("panicked"), "{e}");
}

#[test]
fn the_harness_reports_a_heap_peak_over_budget() {
    let e = run_mutated(greedy, 2, 16).unwrap_err();
    assert!(e.contains("peaked at"), "{e}");
}

#[test]
fn the_harness_reports_a_third_ask() {
    let e = check(insatiable, &[0; 8]).unwrap_err();
    assert!(e.contains("third time"), "{e}");
}

#[test]
fn the_harness_passes_a_reader_within_budget() {
    run_random(frugal, 3, 256).unwrap();
    run_mutated(frugal, 4, 256).unwrap();
}

#[test]
fn the_peak_measure_nests() {
    let mut inner = 0;
    let outer = peak_heap_of(|| {
        black_box(vec![0u8; 4096]);
        inner = peak_heap_of(|| {
            black_box(vec![0u8; 100]);
        });
    });
    assert!((100..4096).contains(&inner), "{inner}");
    assert!(outer >= 4096, "{outer}");
}
