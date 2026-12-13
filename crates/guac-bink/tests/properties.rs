//! Hostile input into the container reader (design decision 4): random movies
//! built field by field, every truncation of a valid movie, mutated valid
//! movies and every value of every audio length word of the seeds' frames.
//! Each asserts no panic, a peak heap within the input's length plus what the
//! header may declare, and nothing allocated before a refusal (container.md,
//! What a reader refuses), and holds `split_audio` at every prefix of each
//! frame to the frame's split (AW.296). AW.18 adds the codec layers here as
//! they land.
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
use guac_bink::{Family, Header, Kind, audio, video, video1};

/// Bink Audio's packets (AW.9), in a folder cargo doesn't take as a test.
#[path = "properties/audio_packets.rs"]
mod audio_packets;

struct Tracking;

thread_local! {
    static LIVE: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
    /// Allocation calls (alloc, alloc_zeroed, realloc), not bytes: a refill
    /// that allocated and freed would show here and not in the peak.
    static CALLS: Cell<u64> = const { Cell::new(0) };
}

fn called() {
    let _ = CALLS.try_with(|c| c.set(c.get() + 1));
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
        called();
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            note(layout.size() as isize);
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        called();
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
        called();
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
    static PREFIX_OK: Cell<u64> = const { Cell::new(0) };
    static PREFIX_ASKS: Cell<u64> = const { Cell::new(0) };
    static PREFIX_REFUSED: Cell<u64> = const { Cell::new(0) };
}

fn bump(counter: &'static LocalKey<Cell<u64>>) {
    counter.with(|c| c.set(c.get() + 1));
}

/// Headers read, frames split and frames refused, and `split_audio`'s
/// prefixes answered, asking for more and refused, since the last [`reach`].
#[derive(Debug, Clone, Copy)]
struct Reach {
    reads: u64,
    splits_ok: u64,
    splits_refused: u64,
    prefix_ok: u64,
    prefix_asks: u64,
    prefix_refused: u64,
}

fn reach() -> Reach {
    let take = |c: &'static LocalKey<Cell<u64>>| c.with(|c| c.replace(0));
    Reach {
        reads: take(&READS),
        splits_ok: take(&SPLITS_OK),
        splits_refused: take(&SPLITS_REFUSED),
        prefix_ok: take(&PREFIX_OK),
        prefix_asks: take(&PREFIX_ASKS),
        prefix_refused: take(&PREFIX_REFUSED),
    }
}

/// What `f` answers and how many allocation calls this thread made while it
/// ran.
fn calls_of<R>(f: impl FnOnce() -> R) -> (R, u64) {
    let start = CALLS.with(Cell::get);
    let out = f();
    (out, CALLS.with(Cell::get) - start)
}

/// The most a pass may hold over `file`: the track list and the index lie
/// inside the prefix, so together they are under the file's length (12 bytes
/// a track on disk and in memory, 4 a frame); a split holds one
/// 24-byte entry a declared track, at most 256 of them. A video decoder the
/// header opens adds its own bound, sized by the declared picture alone.
fn budget(file: &[u8]) -> usize {
    let video = match Header::read(file, file.len() as u64) {
        Ok(h) if h.family() == Family::Bink1 => video1::heap_bound(&h),
        _ => 0,
    };
    file.len() + 24 * MAX_TRACKS as usize + 1024 + video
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
        split_audio_agrees(&header, f.index, &file[start..end])?;
        if end < file.len() && header.split_frame(f.index, &file[start..=end]).is_ok() {
            return Err(format!("split frame {} from a slice a byte long", f.index));
        }
        if end < file.len() && header.split_audio(f.index, &file[start..=end]).is_ok() {
            return Err(format!(
                "frame {}'s audio from a slice a byte long",
                f.index
            ));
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

/// `Header::split_audio` against the whole frame's split (AW.296), as the
/// fuzz package's container target asks it: at every prefix length, then on
/// a caller's pull walk from each length. An ask names the frame and lies
/// past the prefix, inside the frame and, when the frame splits, inside its
/// audio part; a refusal allocates nothing and equals `split_frame`'s; an
/// answer equals `split_frame`'s audio packets and where its video starts.
/// From any prefix a walk asks once a track and once more at most.
fn split_audio_agrees(h: &Header, i: u32, frame: &[u8]) -> Result<(), String> {
    let whole = h.split_frame(i, frame);
    let audio = whole.as_ref().ok().map(|p| frame.len() - p.video().len());
    let at = |n: usize| -> Result<Option<usize>, String> {
        let mut got = None;
        let peak = peak_heap_of(|| got = Some(h.split_audio(i, &frame[..n])));
        match (got.expect("the split ran"), &whole) {
            (Ok(a), Ok(parts)) => {
                if a.audio_packets() != parts.audio_packets() || Some(a.video_at()) != audio {
                    return Err(format!(
                        "frame {i}: {n} bytes answered other than the frame's"
                    ));
                }
                bump(&PREFIX_OK);
                Ok(None)
            }
            (Ok(_), Err(e)) => Err(format!("frame {i}: {n} bytes answered, the frame: {e}")),
            (Err(e), _) if peak != 0 => Err(format!("allocated {peak}, then answered {e}")),
            (Err(e), whole) => match e.needs_more_of_frame() {
                Some(total) => {
                    let total = total as usize;
                    let inside = total <= audio.unwrap_or(frame.len());
                    if e.frame() != Some(i) || e.needs_more().is_some() || total <= n || !inside {
                        return Err(format!(
                            "frame {i}: asked {total} holding {n} of {} (audio part {audio:?}): {e}",
                            frame.len()
                        ));
                    }
                    bump(&PREFIX_ASKS);
                    Ok(Some(total))
                }
                None if whole.as_ref().err() == Some(&e) => {
                    bump(&PREFIX_REFUSED);
                    Ok(None)
                }
                None => Err(format!(
                    "frame {i}: {n} bytes refused unlike the frame: {e}"
                )),
            },
        }
    };
    for n in 0..=frame.len() {
        at(n)?;
    }
    // The walk holds nothing between asks: the pass's heap budget counts it.
    for start in [0, frame.len() / 2] {
        let (mut n, mut asks) = (start, 0);
        while let Some(total) = at(n)? {
            asks += 1;
            if asks > h.tracks().len() + 1 {
                return Err(format!("frame {i}: {asks} asks from {start} bytes"));
            }
            n = total;
        }
    }
    Ok(())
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
    let limit = budget(file);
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
/// is checked twice, from an empty prefix and whole), and as many of
/// `split_audio`'s prefixes each answered, asked for more and were refused.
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
    assert!(
        r.prefix_ok >= splits && r.prefix_asks >= splits && r.prefix_refused >= splits,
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
    // Measured 2026-12-10: 2,022 reads, 7,244 splits and 38,496 refusals;
    // 2026-12-12: prefixes 869,390 answered, 835,682 asking and 4,393,220
    // refused.
    assert_reach("random movies", r, n, 15, 3_000);
}

#[test]
fn mutated_movies() {
    let n = cases(16_384);
    let r = run_mutated(exercise, 0x5eed_0002, n).unwrap_or_else(|e| panic!("{e}"));
    // Measured 2026-12-10: 5,294 reads, 8,266 splits and 2,020 refusals;
    // 2026-12-12: prefixes 136,196 answered, 177,638 asking and 57,014
    // refused.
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

// ---- Bink 1 video packets (AW.10) -------------------------------------------
//
// Hostile packets inside a valid container: the writer's movies, their
// packets truncated, mutated and replaced by random bytes, each movie rebuilt
// with the container writer so every case reaches the video decoder. The
// budget adds the decoder's own bound for the declared picture
// (`video1::heap_bound`), which a decoder that grew its buffers to a packet's
// counts could still fit under; so every decode call must also make no
// allocation call at all (design decision 4: never sized by a count read
// from a packet).

use guac_bink::video1::writer::{
    self as v1, Block, Coding, Dct, Picture, PlaneSpec, Refill, Residue, Run, RunBlock, Tile,
};

// How far the Bink 1 cases got: frames the decoder took, the inter frames
// among them, and frames it refused. A pass that stopped reaching the decoder
// (an early return in `decode_movie`) would otherwise pass every test above.
thread_local! {
    static DECODES_OK: Cell<u64> = const { Cell::new(0) };
    static DECODES_OK_INTER: Cell<u64> = const { Cell::new(0) };
    static DECODES_REFUSED: Cell<u64> = const { Cell::new(0) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Decodes {
    ok: u64,
    inter: u64,
    refused: u64,
}

/// The Bink 1 decode counts since the last call, zeroed.
fn decodes() -> Decodes {
    let take = |c: &'static LocalKey<Cell<u64>>| c.with(|c| c.replace(0));
    Decodes {
        ok: take(&DECODES_OK),
        inter: take(&DECODES_OK_INTER),
        refused: take(&DECODES_REFUSED),
    }
}

/// A Bink 1 pass reached the decoder: at least `ok` frames decoded, `inter`
/// of them past frame 0, and `refused` refused.
fn assert_decodes(what: &str, d: Decodes, ok: u64, inter: u64, refused: u64) {
    println!("{what}: {d:?}");
    assert!(
        d.ok >= ok && d.inter >= inter && d.refused >= refused,
        "{what}: {d:?}, floors ok {ok}, inter {inter}, refused {refused}"
    );
}

/// One pass over a whole Bink 1 movie, as [`check`] calls a [`Pass`]: holding
/// a prefix, answer the reader's ask (or that it reads); holding the whole
/// file, open its decoder and decode every frame in order, errors and all.
fn decode_movie(file: &[u8], have: usize) -> Result<Option<u64>, String> {
    let len = file.len() as u64;
    let header = match Header::read(&file[..have], len) {
        Ok(_) if have < file.len() => return Ok(None),
        Ok(h) => h,
        Err(e) => match e.needs_more() {
            Some(total) if total > have as u64 && total <= len => return Ok(Some(total)),
            _ => return Err(format!("the container writer's movie didn't read: {e}")),
        },
    };
    let Ok(mut dec) = video::open(&header) else {
        return Ok(None);
    };
    for f in header.frames() {
        let f = f.map_err(|e| e.to_string())?;
        let bytes = &file[f.range.start as usize..f.range.end as usize];
        let parts = header
            .split_frame(f.index, bytes)
            .map_err(|e| e.to_string())?;
        let (decoded, calls) = calls_of(|| {
            dec.decode(parts.video(), f.keyframe)
                .map(|frame| black_box(frame.y().row(0)[0]))
        });
        if calls != 0 {
            return Err(format!("frame {} made {calls} allocation calls", f.index));
        }
        match decoded {
            Ok(_) if f.index > 0 => {
                bump(&DECODES_OK);
                bump(&DECODES_OK_INTER);
            }
            Ok(_) => bump(&DECODES_OK),
            Err(_) => bump(&DECODES_REFUSED),
        }
        black_box(decoded.ok());
    }
    Ok(None)
}

/// A movie of these packets for a `w` by `h` picture. The index keeps the
/// keyframe bit in bit 0 of each offset and refuses an empty frame, so each
/// packet is zero-padded to a whole number of 32-bit words, at least one, as
/// every packet on the discs is: a cut packet still ends early, in zeros.
fn bink1_movie(w: u32, h: u32, packets: &[Vec<u8>]) -> Vec<u8> {
    let mut m = Movie::new(Family::Bink1, b'i', w, h);
    for (i, p) in packets.iter().enumerate() {
        let mut p = p.clone();
        p.resize(p.len().max(1).next_multiple_of(4), 0);
        m = m.frame(FrameSpec::new(i == 0, vec![], p));
    }
    m.build()
}

/// Writer-built pictures that between them use every block code, every
/// scaled sub-type, odd grids and the other codings: (width, height, the
/// packets in order).
fn bink1_seeds() -> Vec<(u32, u32, Vec<Vec<u8>>)> {
    let ramp: [u8; 64] = std::array::from_fn(|i| (i * 3) as u8);
    let mut ac = Dct::dc(700, 3);
    ac.coefficients[1] = -9;
    ac.coefficients[20] = 40;
    let run = RunBlock {
        scan: 11,
        runs: vec![
            Run::Same { len: 16, colour: 1 },
            Run::Each((0..16).collect()),
            Run::Same { len: 16, colour: 2 },
            Run::Same { len: 15, colour: 3 },
        ],
        last: Some(9),
    };
    // Short runs, so a mutated run length can carry a block past 64.
    let short = |len| Run::Same { len, colour: len };
    let short_runs = RunBlock {
        scan: 3,
        runs: vec![
            short(3),
            Run::Each(vec![1, 2, 3, 4, 5]),
            short(2),
            short(4),
            Run::Each(vec![6, 7, 8]),
            short(6),
            short(5),
            Run::Each(vec![9, 10, 11, 12]),
            short(7),
            short(8),
            short(16),
        ],
        last: Some(1),
    };
    let pattern = Block::Pattern {
        colours: [4, 250],
        rows: [1, 2, 4, 8, 16, 32, 64, 128],
    };
    let residue = Residue {
        start: 3,
        budget: 40,
        values: std::array::from_fn(|i| (i as i16 % 13) - 6),
    };
    // 40 by 40: luma 5 by 5, chroma 3 by 3 (odd both ways)
    let key = Picture {
        y: PlaneSpec::new(vec![
            vec![
                Block::Scaled(Tile::Raw(ramp)),
                Block::Run(run.clone()),
                Block::Intra(ac.clone()),
                pattern.clone(),
            ],
            vec![
                Block::ScaledLower,
                Block::Raw(ramp),
                Block::Fill(7),
                Block::Run(short_runs),
            ],
            vec![
                Block::Scaled(Tile::Run(run.clone())),
                Block::Scaled(Tile::Intra(ac.clone())),
                Block::Scaled(Tile::Pattern {
                    colours: [1, 2],
                    rows: [0xf0; 8],
                }),
            ],
            vec![Block::ScaledLower, Block::ScaledLower, Block::ScaledLower],
            vec![
                Block::Fill(1),
                Block::Fill(2),
                Block::Scaled(Tile::Fill(3)),
                Block::Fill(4),
            ],
        ]),
        v: PlaneSpec::new(vec![
            vec![
                Block::Scaled(Tile::Fill(90)),
                Block::Scaled(Tile::Raw(ramp)),
            ],
            vec![Block::ScaledLower, Block::ScaledLower],
            vec![Block::Fill(5), Block::Raw(ramp), Block::Intra(ac.clone())],
        ]),
        u: PlaneSpec::grid(3, 3, |bx, by| Block::Fill((bx * 3 + by) as u8)),
    };
    let inter = Picture {
        y: PlaneSpec::grid(5, 5, |bx, by| match (bx + 2 * by) % 5 {
            0 => Block::Skip,
            1 => Block::Motion {
                mx: if bx > 0 { -3 } else { 2 },
                my: if by > 0 { -1 } else { 4 },
            },
            2 => Block::Residue {
                mx: 0,
                my: 0,
                residue: residue.clone(),
            },
            3 => Block::Inter {
                mx: 0,
                my: 0,
                dct: ac.clone(),
            },
            _ => Block::Fill(200),
        })
        .coded(Coding::Repeats)
        .refill(Refill::Ahead),
        v: PlaneSpec::grid(3, 3, |_, _| Block::Skip),
        u: PlaneSpec::grid(3, 3, |bx, _| {
            if bx == 2 {
                Block::Motion { mx: -8, my: 0 }
            } else {
                Block::Skip
            }
        }),
    };
    let small = |c: u8| Picture {
        y: PlaneSpec::grid(2, 2, |_, _| Block::Fill(c)).coded(Coding::OneForAll),
        v: PlaneSpec::grid(1, 1, |_, _| Block::Fill(c)),
        u: PlaneSpec::grid(1, 1, |_, _| Block::Fill(c + 1)),
    };
    let mut small_inter = small(0);
    small_inter.v = PlaneSpec::grid(1, 1, |_, _| Block::Skip);
    small_inter.u = PlaneSpec::grid(1, 1, |_, _| Block::Motion { mx: 0, my: 0 });
    vec![
        (
            40,
            40,
            vec![v1::packet(40, 40, &key), v1::packet(40, 40, &inter)],
        ),
        (
            16,
            16,
            vec![
                v1::packet(16, 16, &small(9)),
                v1::packet(16, 16, &small_inter),
            ],
        ),
    ]
}

/// Every seed decodes whole, so the hostile cases start from packets the
/// decoder takes.
#[test]
fn bink1_seed_movies_decode() {
    decodes();
    for (w, h, packets) in bink1_seeds() {
        let movie = bink1_movie(w, h, &packets);
        let header = Header::read(&movie, movie.len() as u64).unwrap();
        let mut dec = video::open(&header).unwrap();
        for f in header.frames() {
            let f = f.unwrap();
            let bytes = &movie[f.range.start as usize..f.range.end as usize];
            let parts = header.split_frame(f.index, bytes).unwrap();
            dec.decode(parts.video(), f.keyframe)
                .unwrap_or_else(|e| panic!("{w}x{h} frame {}: {e}", f.index));
        }
        check(decode_movie, &movie).unwrap_or_else(|e| panic!("{w}x{h}: {e}"));
    }
    // Two seeds of two frames, each decoded whole once by `check`: the
    // pass's own control.
    assert_eq!(
        decodes(),
        Decodes {
            ok: 4,
            inter: 2,
            refused: 0
        }
    );
}

#[test]
fn bink1_every_truncation_of_every_packet() {
    decodes();
    let mut cuts = 0;
    for (w, h, packets) in bink1_seeds() {
        for k in 0..packets.len() {
            for cut in 0..packets[k].len() {
                cuts += 1;
                let mut p = packets.clone();
                p[k].truncate(cut);
                check(decode_movie, &bink1_movie(w, h, &p))
                    .unwrap_or_else(|e| panic!("{w}x{h} packet {k} cut at {cut}: {e}"));
            }
        }
    }
    println!("{cuts} truncated packets");
    // Measured 2026-12-11: 409 decoded (11 inter frames) and 1,647 refused;
    // a refused keyframe leaves no reference, so few inter frames decode.
    assert_decodes("truncations", decodes(), 200, 5, 800);
}

#[test]
fn bink1_mutated_packets() {
    let seeds = bink1_seeds();
    let mut rng = Rng(0x5eed_0b1c);
    decodes();
    let n = cases(4_096);
    for case in 0..n {
        let which = rng.below(seeds.len());
        let (w, h, mut packets) = seeds[which].clone();
        for _ in 0..1 + rng.below(8) {
            let k = rng.below(packets.len());
            mutate(&mut rng, &mut packets[k]);
        }
        check(decode_movie, &bink1_movie(w, h, &packets))
            .unwrap_or_else(|e| panic!("mutated case {case} of seed {which}: {e}"));
    }
    // Measured 2026-12-11: 1,082 decoded (150 inter frames) and 7,110
    // refused over 4,096 cases.
    let n = n as u64 / 4_096;
    assert_decodes("mutated packets", decodes(), 500 * n, 75 * n, 3_500 * n);
}

/// Random bytes as a whole packet, and a valid packet's tail replaced by
/// random bytes from a random point (which reaches deeper into the plane).
#[test]
fn bink1_random_packets() {
    let seeds = bink1_seeds();
    let mut rng = Rng(0x5eed_0b1d);
    decodes();
    let n = cases(4_096);
    for case in 0..n {
        let which = rng.below(seeds.len());
        let (w, h, mut packets) = seeds[which].clone();
        let k = rng.below(packets.len());
        if rng.below(2) == 0 {
            let len = rng.below(1024);
            packets[k] = rng.bytes(len);
        } else {
            let at = rng.below(packets[k].len() + 1);
            let len = rng.below(256);
            packets[k].truncate(at);
            packets[k].extend(rng.bytes(len));
        }
        check(decode_movie, &bink1_movie(w, h, &packets))
            .unwrap_or_else(|e| panic!("random case {case} of seed {which}: {e}"));
    }
    // Measured 2026-12-11: 2,113 decoded (57 inter frames) and 6,079 refused
    // over 4,096 cases.
    let n = n as u64 / 4_096;
    assert_decodes("random packets", decodes(), 1_000 * n, 25 * n, 3_000 * n);
}

/// What a decode answered, as it can be compared: the visible planes, each
/// row cut to the picture's width, or the refusal's text.
fn visible(r: Result<&guac_bink::Frame, guac_bink::Error>) -> Result<Vec<Vec<u8>>, String> {
    match r {
        Ok(f) => Ok(f
            .planes()
            .iter()
            .flat_map(|p| (0..p.height()).map(move |y| p.row(y).to_vec()))
            .collect()),
        Err(e) => Err(e.to_string()),
    }
}

/// AW.54, the trait's contract mid-stream (video.rs; video1.md, The
/// reference frame): a seed's keyframe, then one mutated copy of either of
/// its packets that the decoder refuses, then the seed's own inter frame,
/// which must come out as on a decoder that never saw the refusal. The seeds'
/// inter pictures write every visible pixel, so only the reference can make
/// the two differ.
#[test]
fn bink1_a_refused_frame_mid_stream_leaves_the_next_as_if_it_never_came() {
    let seeds = bink1_seeds();
    let mut rng = Rng(0x5eed_0b1e);
    let n = cases(2_048);
    let mut refused = 0;
    for case in 0..n {
        let which = rng.below(seeds.len());
        let (w, h, packets) = &seeds[which];
        let mut bad = packets[rng.below(packets.len())].clone();
        for _ in 0..1 + rng.below(8) {
            mutate(&mut rng, &mut bad);
        }
        let movie = bink1_movie(*w, *h, &packets[..1]);
        let header = Header::read(&movie, movie.len() as u64).unwrap();
        let mut saw = video::open(&header).unwrap();
        let mut never = video::open(&header).unwrap();
        saw.decode(&packets[0], true).unwrap();
        never.decode(&packets[0], true).unwrap();
        if saw.decode(&bad, false).is_ok() {
            continue;
        }
        refused += 1;
        let after = visible(saw.decode(&packets[1], false));
        let without = visible(never.decode(&packets[1], false));
        assert!(
            after == without,
            "case {case} of seed {which}: the frame after a refusal differs ({} against {})",
            after
                .as_ref()
                .map_or_else(|e| e.clone(), |_| "planes".into()),
            without
                .as_ref()
                .map_or_else(|e| e.clone(), |_| "planes".into()),
        );
        assert!(without.is_ok(), "case {case}: the seed's inter frame");
    }
    // Measured 2026-12-11: 1,988 of 2,048 refused.
    println!("mid-stream refusals: {refused} of {n}");
    assert!(refused * 2 >= n, "{refused} of {n} cases refused");
}

/// The bound measured where it is largest: at the 4096 cap, and at 4088 and
/// 4072, odd luma grids (511, 509) and odd chroma grids (255). A fill
/// keyframe and a skip and fill inter frame, built outside the measurement,
/// decoded inside it from `Decoder::new` on: the peak stays within
/// `heap_bound` and the decode calls make no allocation call.
#[test]
fn bink1_the_bound_holds_at_the_largest_pictures() {
    for (w, h) in [(4096u32, 4096u32), (4088, 4088), (4072, 4072), (4080, 4072)] {
        let (bw, bh) = (w.div_ceil(8) as usize, h.div_ceil(8) as usize);
        let (cw, ch) = (w.div_ceil(16) as usize, h.div_ceil(16) as usize);
        let key = Picture {
            y: PlaneSpec::grid(bw, bh, |bx, by| Block::Fill((bx + by) as u8)),
            v: PlaneSpec::grid(cw, ch, |_, _| Block::Fill(1)),
            u: PlaneSpec::grid(cw, ch, |_, _| Block::Fill(2)),
        };
        let inter = Picture {
            y: PlaneSpec::grid(bw, bh, |bx, _| {
                if bx % 3 == 0 {
                    Block::Fill(9)
                } else {
                    Block::Skip
                }
            }),
            v: PlaneSpec::grid(cw, ch, |_, _| Block::Skip),
            u: PlaneSpec::grid(cw, ch, |_, _| Block::Skip),
        };
        let packets = [
            v1::packet(w as usize, h as usize, &key),
            v1::packet(w as usize, h as usize, &inter),
        ];
        let movie = bink1_movie(w, h, &packets[..1]);
        let header = Header::read(&movie, movie.len() as u64).unwrap();
        let mut calls = 0;
        let peak = peak_heap_of(|| {
            let mut dec = video1::Decoder::new(b'i', w, h, 0).unwrap();
            for p in &packets {
                let (r, n) = calls_of(|| dec.decode_packet(p).map(|_| ()));
                r.unwrap_or_else(|e| panic!("{w}x{h}: {e}"));
                calls += n;
            }
        });
        assert_eq!(calls, 0, "{w}x{h}");
        assert!(
            peak <= video1::heap_bound(&header),
            "{w}x{h}: {peak} of {}",
            video1::heap_bound(&header)
        );
    }
}

// ---- Bink 2 video, revisions g and i (AW.11, AW.12; AW.18's registration) ----

mod video2 {
    use super::*;
    use guac_bink::bits::BitWriter;
    use guac_bink::container::MAX_DIMENSION;
    use guac_bink::video2::writer::{self, FrameSpec as Frame2, MbSpec, PlaneSpec, Vectors};
    use guac_bink::video2::{Decoder, Geometry, heap_bound};
    use guac_bink::{Error, Frame, Layer, VideoDecoder};

    /// A seed movie's parts: its header's revision, size and video flags,
    /// and each frame's video packet with its keyframe bit.
    struct Seed {
        rev: u8,
        w: u32,
        h: u32,
        vf: u32,
        packets: Vec<(Vec<u8>, bool)>,
    }

    impl Seed {
        /// The movie, with frame `f`'s packet replaced when asked; the index
        /// is rebuilt, so the frames after it still line up. A replacement of
        /// odd length gains a zero byte: a frame's length is even in a
        /// container (container.md, Frame index), and the fixture refuses an
        /// odd one.
        fn movie(&self, replace: Option<(usize, &[u8])>) -> Vec<u8> {
            let mut m = Movie::new(Family::Bink2, self.rev, self.w, self.h).video_flags(self.vf);
            for (i, (p, key)) in self.packets.iter().enumerate() {
                let p = match replace {
                    Some((f, q)) if f == i => {
                        let mut q = q.to_vec();
                        if !q.len().is_multiple_of(2) {
                            q.push(0);
                        }
                        q
                    }
                    _ => p.clone(),
                };
                m = m.frame(FrameSpec::new(*key, vec![], p));
            }
            m.build()
        }

        fn decoder(&self) -> Decoder {
            Decoder::new(self.rev, self.w, self.h, self.vf).unwrap()
        }

        /// A decoder through the player's path: the container's header, then
        /// [`video::open`].
        fn open(&self) -> Box<dyn VideoDecoder> {
            let movie = self.movie(None);
            video::open(&Header::read(&movie, movie.len() as u64).unwrap()).unwrap()
        }

        fn name(&self) -> String {
            format!(
                "{} {}x{} vf {:#x}",
                self.rev as char, self.w, self.h, self.vf
            )
        }
    }

    fn seeds() -> Vec<Vec<u8>> {
        seed_parts().iter().map(|s| s.movie(None)).collect()
    }

    /// Streams of six packets, K1 M1 M2 K2 M3 M4 ([`writer::seed_stream`]),
    /// in the shapes the contract tests need: `g` of two slices, of one (32
    /// by 32) and padded both ways, `i` with two, three and eight slices
    /// (video flags 0x10, 0x11, 0x13), every `i` frame with both edge maps.
    fn stream_seeds() -> Vec<Seed> {
        [
            (b'g', 64, 128, 0x10),
            (b'g', 32, 32, 0x10),
            (b'g', 72, 150, 0x10),
            (b'i', 80, 72, 0x10),
            (b'i', 64, 128, 0x11),
            (b'i', 96, 160, 0x13),
        ]
        .into_iter()
        .map(|(rev, w, h, vf)| Seed {
            rev,
            w,
            h,
            vf,
            packets: writer::seed_stream(rev, w, h, vf),
        })
        .collect()
    }

    /// A `g` and an `i` keyframe of eight macroblocks at quantiser 32 (MB 0
    /// adds 16 to section 10's 16, the rest predict 32 and code 0), their DC
    /// levels moving each one's length so that some end on a byte, then an
    /// inter frame of SKIPs. A cut on such an end reads the next delta past
    /// the packet, where zeros give +5 and so 37 (9.1, openspec AW.204).
    fn high_quantiser_seeds() -> Vec<Seed> {
        b"gi"
            .iter()
            .copied()
            .map(|rev| {
                let (w, h, vf) = (256u32, 32u32, 0x10u32);
                let key: Vec<MbSpec> = (0..8)
                    .map(|i: i32| {
                        // MB 0's levels end it at bit 112 (the unit test
                        // `a_cut_where_a_macroblock_ends_...` finds the pair).
                        let mut y = [0; 16];
                        (y[0], y[1]) = if i == 0 { (1, 2) } else { (i / 2, i % 4) };
                        MbSpec::Intra {
                            dq: if i == 0 { 16 } else { 0 },
                            planes: [
                                PlaneSpec::dc(&y),
                                PlaneSpec::default(),
                                PlaneSpec::default(),
                            ],
                        }
                    })
                    .collect();
                let p = |key: bool, f: &Frame2| writer::packet(rev, w, h, vf, key, f);
                Seed {
                    rev,
                    w,
                    h,
                    vf,
                    packets: vec![
                        (p(true, &Frame2::new(0xe000, key)), true),
                        (p(false, &Frame2::new(0xe000, vec![MbSpec::Skip; 8])), false),
                    ],
                }
            })
            .collect()
    }

    /// Seed movies from the writer: `g` and `i`, keyframes with DC and AC,
    /// inter frames of every macroblock type, `i` frames with edge maps, two
    /// slices, a padded size.
    fn seed_parts() -> Vec<Seed> {
        let mut out = Vec::new();
        for (rev, w, h, vf) in [
            (b'g', 64, 96, 0x10),
            (b'i', 80, 72, 0x10),
            (b'g', 32, 128, 0),
        ] {
            let mbs = ((w as usize).div_ceil(32)) * ((h as usize).div_ceil(32));
            let key: Vec<MbSpec> = (0..mbs)
                .map(|i| MbSpec::Intra {
                    dq: if i == 0 { 4 } else { 0 },
                    planes: [
                        PlaneSpec {
                            dc: Some((0..16).map(|k: i32| (k % 5) - 2).collect()),
                            ac: vec![(i % 16, vec![(1, 3), (20, -40)])],
                            codebook: i % 2 == 0,
                            reuse: false,
                        },
                        PlaneSpec::dc(&[1, -1, 2, 0]),
                        PlaneSpec::default(),
                    ],
                })
                .collect();
            let inter: Vec<MbSpec> = (0..mbs)
                .map(|i| match i % 4 {
                    0 => MbSpec::Skip,
                    1 => MbSpec::Motion(Vectors::Four([[3, -1], [40, 2], [-9, 0], [1, 77]])),
                    2 => MbSpec::Residual {
                        vectors: Vectors::One([-5, 6]),
                        dq: 1,
                        luma: PlaneSpec {
                            dc: Some(vec![2; 16]),
                            ac: vec![(3, vec![(5, 7)])],
                            codebook: false,
                            reuse: false,
                        },
                        chroma: Some([PlaneSpec::dc(&[1, 1, 1, 1]), PlaneSpec::default()]),
                    },
                    _ => MbSpec::flat(0, 1, 0, -1),
                })
                .collect();
            let mut k = Frame2::new(0x2018, key);
            let mut m = Frame2::new(0x2018, inter);
            if rev == b'i' {
                k.flags |= 1 << 16 | 1 << 17;
                k.h_map = vec![false, true, false, true, true];
                k.v_map = vec![false, false, true];
                m.flags = 0x2e000 | 1 << 16;
            }
            let p = |key: bool, f: &Frame2| writer::packet(rev, w, h, vf, key, f);
            out.push(Seed {
                rev,
                w,
                h,
                vf,
                packets: vec![
                    (p(true, &k), true),
                    (p(false, &m), false),
                    (p(false, &m), false),
                ],
            });
        }
        out
    }

    /// What one pass decoded: inter frames handed to the decoder, and how
    /// many of them it decoded.
    #[derive(Debug, Default, Clone, Copy)]
    struct Tally {
        inter: usize,
        inter_ok: usize,
    }

    impl std::ops::AddAssign for Tally {
        fn add_assign(&mut self, t: Tally) {
            self.inter += t.inter;
            self.inter_ok += t.inter_ok;
        }
    }

    /// A pass reached the decoder: at least `inter` inter frames handed
    /// over and `inter_ok` of them decoded (AW.131's floors, for Bink 2).
    fn assert_reached(what: &str, t: Tally, inter: usize, inter_ok: usize) {
        println!("{what}: {t:?}");
        assert!(
            t.inter >= inter && t.inter_ok >= inter_ok,
            "{what}: {t:?}, floors inter {inter}, decoded {inter_ok}"
        );
    }

    /// One caller's pass: the header, the decoder, every frame the input
    /// holds whole, decoded in order. Refusals are fine; a panic or a heap
    /// past the input plus the declared picture's bound is not.
    fn decode_all(input: &[u8]) -> Result<Tally, String> {
        let mut t = Tally::default();
        let Ok(header) = Header::read(input, input.len() as u64) else {
            return Ok(t);
        };
        let Ok(mut d) = video::open(&header) else {
            return Ok(t);
        };
        // A range is never past the file; a frame the file is cut inside is
        // refused, and so is every frame after it.
        for f in header.frames() {
            let Ok(f) = f else { break };
            let (start, end) = (f.range.start as usize, f.range.end as usize);
            if let Ok(parts) = header.split_frame(f.index, &input[start..end]) {
                let ok = black_box(d.decode(parts.video(), f.keyframe)).is_ok();
                if !f.keyframe {
                    t.inter += 1;
                    t.inter_ok += usize::from(ok);
                }
            }
        }
        Ok(t)
    }

    fn check(input: &[u8]) -> Result<Tally, String> {
        let bound = match Header::read(input, input.len() as u64) {
            Ok(h) => heap_bound(h.width() as usize, h.height() as usize),
            Err(_) => 0,
        };
        let limit = budget(input) + bound;
        let mut outcome = None;
        let peak = peak_heap_of(|| {
            outcome = Some(panic::catch_unwind(AssertUnwindSafe(|| {
                decode_all(black_box(input))
            })));
        });
        let tally = match outcome {
            Some(Ok(r)) => r?,
            _ => return Err(format!("panicked on a {}-byte input", input.len())),
        };
        if peak > limit {
            return Err(format!("peaked at {peak} heap bytes (limit {limit})"));
        }
        Ok(tally)
    }

    #[test]
    fn the_seed_movies_decode_whole() {
        for (i, movie) in seeds().iter().enumerate() {
            let h = Header::read(movie, movie.len() as u64).unwrap();
            let mut d = video::open(&h).unwrap();
            for f in h.frames() {
                let f = f.unwrap();
                let bytes = &movie[f.range.start as usize..f.range.end as usize];
                let parts = h.split_frame(f.index, bytes).unwrap();
                d.decode(parts.video(), f.keyframe)
                    .unwrap_or_else(|e| panic!("seed {i} frame {}: {e}", f.index));
            }
            check(movie).unwrap_or_else(|e| panic!("seed {i}: {e}"));
        }
    }

    /// Every frame's tail zeroed from every byte, the frame keeping its
    /// length (so later frames line up and the packet reads zeros past the
    /// cut, which mostly decode without a refusal).
    #[test]
    fn every_zeroed_tail_of_every_packet() {
        let mut total = Tally::default();
        for (i, movie) in seeds().iter().enumerate() {
            let h = Header::read(movie, movie.len() as u64).unwrap();
            for f in h.frames() {
                let f = f.unwrap();
                let (s, e) = (f.range.start as usize, f.range.end as usize);
                for cut in s..e {
                    let mut short = movie[..cut].to_vec();
                    short.extend(std::iter::repeat_n(0, e - cut));
                    short.extend_from_slice(&movie[e..]);
                    total += check(&short).unwrap_or_else(|e| panic!("seed {i} cut at {cut}: {e}"));
                }
            }
        }
        // Measured 2026-12-11: 1,384 inter frames handed over, 1,024 decoded
        // (deterministic); a pass that stops before the frames, or zeroing
        // that starts at the header, falls under half.
        assert_reached("zeroed tails", total, 692, 512);
    }

    /// Each frame's planes, or the field its refusal names.
    type Decoded = Result<Vec<Vec<u8>>, &'static str>;

    fn planes(r: Result<&guac_bink::Frame, guac_bink::Error>) -> Decoded {
        r.map(|f| f.planes().iter().map(|p| p.data().to_vec()).collect())
            .map_err(|e| e.field())
    }

    /// A fresh decoder's decode of the seed's frames `order`, the last answer.
    fn decode_in_order(s: &Seed, order: impl Iterator<Item = usize>) -> Decoded {
        let mut d = s.decoder();
        let mut last = Err("none");
        for k in order {
            last = planes(d.decode_packet(&s.packets[k].0, s.packets[k].1));
        }
        last
    }

    /// Every frame cut short at every byte (a true truncation, packet[..cut],
    /// sections 5 and 17): through the container with the heap bound (an odd
    /// cut padded to even, [`Seed::movie`]), and directly. The cut frame is
    /// refused or decodes to the whole packet's frame; the frame after it
    /// then decodes as if the cut frame had never come (refused) or had come
    /// whole (decoded), since a refused frame keeps the reference. Over the
    /// seed movies and the six-packet streams, each of the four refusals a
    /// short packet can meet (its header words, a macroblock, a slice start,
    /// an edge map) happens at least once on a frame after the first, where
    /// a reference exists for a refusal to keep or lose. No cut, of any
    /// frame, is refused at a quantiser: a cut keeps whole bits, so a delta
    /// read inside it is the coded one, and one read past it is a truncation
    /// (AW.204; the high-quantiser seeds put cuts where that read gives 37).
    #[test]
    fn every_truncation_of_every_packet() {
        let mut seen = std::collections::BTreeMap::<&str, usize>::new();
        let mut at_quantiser = Vec::new();
        let mut total = Tally::default();
        let seeds = seed_parts()
            .into_iter()
            .chain(stream_seeds())
            .chain(high_quantiser_seeds())
            .collect::<Vec<_>>();
        for (i, s) in seeds.iter().enumerate() {
            let n = s.packets.len();
            for f in 0..n {
                let (whole, key) = (&s.packets[f].0, s.packets[f].1);
                let full = decode_in_order(s, 0..=f);
                let next = |skip: bool| {
                    let last = (f + 1).min(n - 1);
                    decode_in_order(s, (0..=last).filter(move |&k| !(skip && k == f)))
                };
                let (next_skipped, next_whole) = (next(true), next(false));
                for cut in 0..whole.len() {
                    let short = &whole[..cut];
                    total += check(&s.movie(Some((f, short))))
                        .unwrap_or_else(|e| panic!("seed {i} frame {f} cut at {cut}: {e}"));
                    let mut d = s.decoder();
                    for k in 0..f {
                        let _ = d.decode_packet(&s.packets[k].0, s.packets[k].1);
                    }
                    let got = planes(d.decode_packet(short, key));
                    match &got {
                        Ok(_) => assert_eq!(got, full, "seed {i} frame {f} cut at {cut}"),
                        Err(field) => {
                            if *field == "quantiser" {
                                at_quantiser.push(format!("{} frame {f} cut at {cut}", s.name()));
                            }
                            if f > 0 {
                                *seen.entry(field).or_default() += 1;
                            }
                        }
                    }
                    if f + 1 < n {
                        let after =
                            planes(d.decode_packet(&s.packets[f + 1].0, s.packets[f + 1].1));
                        let want = if got.is_ok() {
                            &next_whole
                        } else {
                            &next_skipped
                        };
                        assert_eq!(&after, want, "seed {i}: the frame after {f} cut at {cut}");
                    }
                }
            }
        }
        println!("refused after the first frame: {seen:?}");
        assert!(
            at_quantiser.is_empty(),
            "cuts refused at a quantiser: {at_quantiser:?}"
        );
        for field in ["packet header", "macroblock", "slice start", "edge map"] {
            assert!(
                seen.contains_key(field),
                "no cut after the first frame refused at the {field}: {seen:?}"
            );
        }
        // Measured 2026-12-11 through the container: 18,566 inter frames
        // handed over, 13,404 decoded (deterministic).
        assert_reached("truncations through the container", total, 9_000, 6_500);
    }

    #[test]
    fn mutated_movies() {
        let seeds = seeds();
        let mut rng = Rng(0x5eed_0b02);
        let mut total = Tally::default();
        for case in 0..cases(4_096) {
            let which = rng.below(seeds.len());
            let mut input = seeds[which].clone();
            // Past the header and index, so most mutations reach the packets.
            for _ in 0..1 + rng.below(6) {
                let len = input.len();
                let at = 100 + rng.below(len.saturating_sub(100).max(1));
                if at < len {
                    input[at] ^= 1 << rng.below(8);
                }
            }
            if rng.below(8) == 0 {
                mutate(&mut rng, &mut input);
            }
            total += check(&input).unwrap_or_else(|e| panic!("case {case} of seed {which}: {e}"));
        }
        // Measured 2026-12-11: 7,890 inter frames handed over and 3,727
        // decoded over 4,096 cases; flips that miss the packets (landing on
        // the header) fall far under.
        assert_reached("mutated movies", total, cases(4_096), cases(4_096) / 2);
    }

    /// Random packets behind a real header, shaped so most reach the
    /// macroblocks. Frame 0 is a valid keyframe from the writer three cases
    /// in four, so the random inter frames after it have a reference; seven
    /// flags words in eight get bit 13 set and the bit their revision refuses
    /// cleared (16 in `g`, 18 in `i`), the rest stay raw for the refusals;
    /// one picture in 32 takes sides up to the container's cap, where a
    /// frame outweighs the heap bound's fixed slack (heap_bound's `3 *
    /// pixels` cut to `2 *` fails only on those). At least one inter frame in
    /// eight handed over must decode, so the arm can't slide back to stopping
    /// at the first checks.
    #[test]
    fn random_packets_behind_a_real_header() {
        let mut rng = Rng(0x5eed_0b03);
        let mut total = Tally::default();
        for case in 0..cases(1_024) {
            let rev = if rng.below(2) == 0 { b'g' } else { b'i' };
            let cap = if rng.below(32) == 0 {
                MAX_DIMENSION as usize
            } else {
                200
            };
            let (w, h) = (1 + rng.below(cap) as u32, 1 + rng.below(cap) as u32);
            let vf = 0x10 | (rng.below(4) as u32 * u32::from(rev == b'i'));
            let mut m = Movie::new(Family::Bink2, rev, w, h).video_flags(vf);
            for k in 0..3 {
                let p = if k == 0 && rng.below(4) != 0 {
                    let n = (w as usize).div_ceil(32) * (h as usize).div_ceil(32);
                    let mut level = || rng.below(64) as i32 - 32;
                    let mbs = (0..n)
                        .map(|_| MbSpec::flat(0, level(), level(), level()))
                        .collect();
                    let flags = 0x2000 | rng.below(256) as u32 | u32::from(rev == b'i') << 17;
                    writer::packet(rev, w, h, vf, true, &Frame2::new(flags, mbs))
                } else {
                    let words = 1 + rng.below(64);
                    let mut p = rng.bytes(4 * words);
                    if rng.below(8) != 0 {
                        p[1] |= 0x20;
                        p[2] &= if rev == b'g' { !0x01 } else { !0x04 };
                    }
                    p
                };
                m = m.frame(FrameSpec::new(k == 0, vec![], p));
            }
            let t = check(&m.build()).unwrap_or_else(|e| panic!("case {case}: {e}"));
            total.inter += t.inter;
            total.inter_ok += t.inter_ok;
        }
        assert!(
            total.inter_ok * 8 >= total.inter,
            "{} of {} inter frames decoded",
            total.inter_ok,
            total.inter
        );
        // Every case's header reads and its decoder opens, so each hands over
        // two inter frames; the floor is half that, so a pass that stops
        // before the frames fails here.
        assert!(
            total.inter >= cases(1_024),
            "{} inter frames handed over in {} cases",
            total.inter,
            cases(1_024)
        );
    }

    /// The syntax's extremes the arm below was asked for, so it can't drift
    /// away from them unnoticed.
    #[derive(Default, Debug)]
    struct Extremes {
        q_0: bool,
        q_36: bool,
        dc_513: bool,
        ac_2049: bool,
        vector_65535: bool,
        edge_maps: bool,
        clamp: bool,
        no_chroma: bool,
    }

    /// A random coded plane of `n` blocks: DC levels up to 513 either way (or
    /// no DC flag one plane in four), AC in about a third of the blocks at
    /// levels up to 2049 (a block now and then coded with none), either
    /// codebook.
    fn loud_plane(rng: &mut Rng, n: usize, x: &mut Extremes) -> PlaneSpec {
        let mag = [0i32, 1, 3, 15, 255, 513][rng.below(6)];
        let dc = (rng.below(4) != 0).then(|| {
            (0..n)
                .map(|_| match rng.below(8) {
                    0 => mag,
                    1 => -mag,
                    _ => rng.below(2 * mag as usize + 1) as i32 - mag,
                })
                .collect::<Vec<_>>()
        });
        x.dc_513 |= dc.iter().flatten().any(|v| v.abs() == 513);
        let mut ac = Vec::new();
        for block in 0..n {
            if rng.below(3) != 0 {
                continue;
            }
            let amp = [1i32, 3, 4, 40, 2049][rng.below(5)];
            let mut levels = Vec::new();
            for i in 1..64 {
                if rng.below(4) != 0 {
                    continue;
                }
                let v = match rng.below(8) {
                    0 => amp,
                    1 => -amp,
                    _ => rng.below(2 * amp as usize + 1) as i32 - amp,
                };
                levels.push((i, if v == 0 { amp } else { v }));
            }
            x.ac_2049 |= levels.iter().any(|l| l.1.abs() == 2049);
            ac.push((block, levels));
        }
        PlaneSpec {
            dc,
            ac,
            codebook: rng.below(2) == 0,
            reuse: false,
        }
    }

    /// One or four random deltas, components up to the escape's 65,535.
    fn loud_vectors(rng: &mut Rng, x: &mut Extremes) -> Vectors {
        let mag = [0i32, 1, 7, 64, 1023, 65_535][rng.below(6)];
        let one = rng.below(2) == 0;
        let mut c = || match rng.below(8) {
            0 => mag,
            1 => -mag,
            _ => rng.below(2 * mag as usize + 1) as i32 - mag,
        };
        let v = if one {
            Vectors::One([c(), c()])
        } else {
            Vectors::Four([[c(), c()], [c(), c()], [c(), c()], [c(), c()]])
        };
        let all = match v {
            Vectors::One(d) => vec![d],
            Vectors::Four(d) => d.to_vec(),
        };
        x.vector_65535 |= all.as_flattened().iter().any(|v| v.abs() == 65_535);
        v
    }

    /// Section 10's prediction for macroblock (`x`, `y`) of a quantiser map,
    /// its slice's first row `top`.
    fn predict_q(map: &[i32], mbw: usize, x: usize, y: usize, top: usize) -> i32 {
        let i = y * mbw + x;
        let med = |a: i32, b: i32, c: i32| a.max(b).min(a.min(b).max(c));
        match (x > 0, y > top) {
            (false, false) => 16,
            (true, false) => map[i - 1],
            (false, true) => map[i - mbw],
            (true, true) => med(map[i - 1], map[i - mbw], map[i - mbw - 1]),
        }
    }

    /// AW.205: writer-built `g` and `i` movies on pictures of any size, past
    /// the seeds' (every other arm here decodes no inter frame on a picture
    /// over 224 by 224; `random_packets_behind_a_real_header` hands 48 there
    /// and decodes none): five cases in eight have both sides over 224 (up to
    /// 1024), one in eight a side of 4096, the rest up to 224, sides of any
    /// value (padding included). A random keyframe, then two inter frames of
    /// every macroblock type, each with its own flags word (any smoother
    /// threshold and edge bits; in `i` edge maps and flag 17 one frame in
    /// two), every coded quantiser anywhere in 0..36 by section 10's
    /// prediction and 8.3's held values, and the syntax's extremes (DC levels
    /// of 513, AC levels of 2049, vector components of 65,535, RESIDUAL
    /// without chroma). Every writer frame decodes, under the heap bound and
    /// without a panic. Then frame 1 is damaged as `mutate` does: refused, the
    /// frame after it decodes as on a decoder that never saw it (AW.54).
    #[test]
    fn random_writer_frames_on_any_size() {
        let mut rng = Rng(0x5eed_0b31);
        let mut x = Extremes::default();
        let (mut inter, mut large, mut at_cap, mut refused) = (0usize, 0usize, 0usize, 0usize);
        let n_cases = cases(128);
        for case in 0..n_cases {
            let rev = if case % 2 == 0 { b'g' } else { b'i' };
            let side = |rng: &mut Rng, lo: usize, hi: usize| (lo + rng.below(hi - lo + 1)) as u32;
            let (w, h) = match case % 8 {
                0 if case % 16 == 0 => (4096, side(&mut rng, 1, 128)),
                0 => (side(&mut rng, 1, 128), 4096),
                1 | 2 => (side(&mut rng, 1, 224), side(&mut rng, 1, 224)),
                _ => (side(&mut rng, 225, 1024), side(&mut rng, 225, 1024)),
            };
            let vf = if rev == b'g' {
                0x10 * rng.below(2) as u32
            } else {
                0x10 | rng.below(4) as u32
            };
            let geo = Geometry::new(w as usize, h as usize);
            let rows = Decoder::new(rev, w, h, vf).unwrap().slice_rows().to_vec();
            let top = |y: usize| {
                rows[..rows.len() - 1]
                    .iter()
                    .rev()
                    .find(|&&r| r <= y)
                    .copied()
            };
            let frame = |rng: &mut Rng, key: bool, x: &mut Extremes| {
                let mut flags = 0x2000 | rng.below(256) as u32 | (rng.below(4) as u32) << 14;
                if rev == b'i' {
                    flags |= (rng.below(2) as u32) << 16 | (rng.below(2) as u32) << 17;
                    x.clamp |= flags & 1 << 17 != 0;
                }
                let (mut qi, mut qr) =
                    (vec![0i32; geo.mbw * geo.mbh], vec![0i32; geo.mbw * geo.mbh]);
                let target = |rng: &mut Rng, x: &mut Extremes| {
                    let q = match rng.below(8) {
                        0 => 0,
                        1 => 36,
                        _ => rng.below(37) as i32,
                    };
                    x.q_0 |= q == 0;
                    x.q_36 |= q == 36;
                    q
                };
                let mut mbs = Vec::with_capacity(geo.mbw * geo.mbh);
                for my in 0..geo.mbh {
                    let t = top(my).unwrap();
                    for mx in 0..geo.mbw {
                        let i = my * geo.mbw + mx;
                        let (pi, pr) = (
                            predict_q(&qi, geo.mbw, mx, my, t),
                            predict_q(&qr, geo.mbw, mx, my, t),
                        );
                        let kind = if key { 0 } else { rng.below(4) };
                        let mb = match kind {
                            0 => {
                                let q = target(rng, x);
                                (qi[i], qr[i]) = (q, pr);
                                MbSpec::Intra {
                                    dq: q - pi,
                                    planes: [
                                        loud_plane(rng, 16, x),
                                        loud_plane(rng, 4, x),
                                        loud_plane(rng, 4, x),
                                    ],
                                }
                            }
                            1 => {
                                (qi[i], qr[i]) = (pi, pr);
                                MbSpec::Skip
                            }
                            2 => {
                                (qi[i], qr[i]) = (pi, pr);
                                MbSpec::Motion(loud_vectors(rng, x))
                            }
                            _ => {
                                let q = target(rng, x);
                                (qi[i], qr[i]) = (pi, q);
                                let chroma = (rng.below(4) != 0)
                                    .then(|| [loud_plane(rng, 4, x), loud_plane(rng, 4, x)]);
                                x.no_chroma |= chroma.is_none();
                                MbSpec::Residual {
                                    vectors: loud_vectors(rng, x),
                                    dq: q - pr,
                                    luma: loud_plane(rng, 16, x),
                                    chroma,
                                }
                            }
                        };
                        mbs.push(mb);
                    }
                }
                let mut f = Frame2::new(flags, mbs);
                if flags & 1 << 16 != 0 {
                    f.h_map = (0..geo.h16 / 8).map(|_| rng.below(3) == 0).collect();
                    f.v_map = (0..geo.pw / 8).map(|_| rng.below(3) == 0).collect();
                    x.edge_maps |= f.h_map.iter().chain(&f.v_map).skip(1).any(|&b| b);
                }
                writer::packet(rev, w, h, vf, key, &f)
            };
            let mut packets = vec![frame(&mut rng, true, &mut x)];
            for _ in 0..2 {
                packets.push(frame(&mut rng, false, &mut x));
            }
            let movie = |frames: &[Vec<u8>]| {
                let mut m = Movie::new(Family::Bink2, rev, w, h).video_flags(vf);
                for (k, p) in frames.iter().enumerate() {
                    let mut p = p.clone();
                    if !p.len().is_multiple_of(2) {
                        p.push(0);
                    }
                    m = m.frame(FrameSpec::new(k == 0, vec![], p));
                }
                m.build()
            };
            let what = format!("case {case} ({} {w}x{h} vf {vf:#x})", rev as char);
            let t = check(&movie(&packets)).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_eq!(
                (t.inter, t.inter_ok),
                (2, 2),
                "{what}: a writer frame refused"
            );
            inter += t.inter;
            if w > 224 && h > 224 {
                large += t.inter_ok;
            }
            if w == 4096 || h == 4096 {
                at_cap += t.inter_ok;
            }
            let mut bad = packets[1].clone();
            mutate(&mut rng, &mut bad);
            let mut damaged = packets.clone();
            damaged[1] = bad.clone();
            check(&movie(&damaged)).unwrap_or_else(|e| panic!("{what} damaged: {e}"));
            let fresh = || Decoder::new(rev, w, h, vf).unwrap();
            let (mut a, mut b) = (fresh(), fresh());
            a.decode_packet(&packets[0], true).unwrap();
            b.decode_packet(&packets[0], true).unwrap();
            if a.decode_packet(&bad, false).is_ok() {
                continue;
            }
            refused += 1;
            assert_eq!(
                planes(a.decode_packet(&packets[2], false)),
                planes(b.decode_packet(&packets[2], false)),
                "{what}: the frame after a refused one"
            );
        }
        println!(
            "revision g and i writer frames on any size: {n_cases} cases, {inter} inter frames \
             decoded, {large} on pictures over 224 by 224, {at_cap} with a side of 4096; {refused} \
             damaged frames refused; {x:?}"
        );
        assert!(large * 3 >= inter, "{large} of {inter} over 224 by 224");
        assert!(at_cap >= 1, "no inter frame decoded with a side of 4096");
        // Measured 2026-12-11: 69 of 128 refused.
        assert!(
            refused * 4 >= n_cases,
            "{refused} of {n_cases} damaged frames refused"
        );
        let all = [
            x.q_0,
            x.q_36,
            x.dc_513,
            x.ac_2049,
            x.vector_65535,
            x.edge_maps,
            x.clamp,
            x.no_chroma,
        ];
        assert!(all.iter().all(|&v| v), "an extreme never written: {x:?}");
    }

    /// heap_bound from both sides on a disc-sized picture (1280 by 720 `i`, a
    /// flat keyframe and an all-SKIP inter frame), where the two frames
    /// outweigh the bound's fixed slack: the peak stays under the bound and
    /// over nine tenths of it, so neither an understated frame term nor a
    /// padded one passes.
    #[test]
    fn a_disc_sized_picture_holds_near_heap_bound() {
        let (w, h) = (1280u32, 720u32);
        let n = 40 * 23;
        let flags = 0x2000 | 1 << 17;
        let key = Frame2::new(flags, vec![MbSpec::flat(0, 0, 0, 0); n]);
        let skip = Frame2::new(flags, vec![MbSpec::Skip; n]);
        let movie = Movie::new(Family::Bink2, b'i', w, h)
            .video_flags(0x10)
            .frame(FrameSpec::new(
                true,
                vec![],
                writer::packet(b'i', w, h, 0x10, true, &key),
            ))
            .frame(FrameSpec::new(
                false,
                vec![],
                writer::packet(b'i', w, h, 0x10, false, &skip),
            ))
            .build();
        let bound = heap_bound(w as usize, h as usize);
        let peak = peak_heap_of(|| {
            let header = Header::read(&movie, movie.len() as u64).unwrap();
            let mut d = video::open(&header).unwrap();
            for f in header.frames() {
                let f = f.unwrap();
                let bytes = &movie[f.range.start as usize..f.range.end as usize];
                let parts = header.split_frame(f.index, bytes).unwrap();
                black_box(d.decode(parts.video(), f.keyframe).unwrap());
            }
        });
        assert!(peak <= bound, "peaked at {peak}, over the bound {bound}");
        assert!(
            peak * 10 >= bound * 9,
            "peaked at {peak}, under 90 % of {bound}"
        );
    }

    // ---- The seam's contracts through the trait (AW.130, AW.54) ----

    /// A decode's answer as it can be compared: the frame, padding included
    /// (the padding is reference too), or the refusal's layer, field and
    /// text.
    type Out = Result<Frame, (Layer, &'static str, String)>;

    fn out(r: Result<&Frame, Error>) -> Out {
        r.cloned()
            .map_err(|e| (e.layer(), e.field(), e.to_string()))
    }

    /// The packets each refusal site of sections 6, 10, 15.5 and 17 turns
    /// away, built from a stream's own packets, with the field each refusal
    /// names: a packet shorter than its header words (inter and key), flag
    /// 13 clear, the flag its revision refuses (16 in `g`, 18 in `i`), the
    /// last macroblock's quantiser past 36 (inter and key), cuts inside slice
    /// 1 and inside the last slice, slice 1 whole and slice 2's boundary past
    /// the end, and in `i` an edge-map run past the lines left in either map
    /// and maps cut at the header words.
    fn bad_packets(s: &Seed) -> Vec<(Vec<u8>, bool, &'static str)> {
        let geo = Geometry::new(s.w as usize, s.h as usize);
        let n = geo.mbw * geo.mbh;
        let words = s.decoder().packet_words();
        let head = 4 * words;
        let (m1, k2) = (&s.packets[1].0, &s.packets[3].0);
        let mut out = vec![
            (m1[..head - 1].to_vec(), false, "packet header"),
            (k2[..3].to_vec(), true, "packet header"),
        ];
        let with_flags = |p: &[u8], f: u32| {
            let mut p = p.to_vec();
            p[..4].copy_from_slice(&f.to_le_bytes());
            p
        };
        let f1 = u32::from_le_bytes(m1[..4].try_into().unwrap());
        out.push((with_flags(m1, f1 & !(1 << 13)), false, "frame flags"));
        let refused = if s.rev == b'g' { 1 << 16 } else { 1 << 18 };
        out.push((with_flags(m1, f1 | refused), false, "frame flags"));
        let frame = |key: bool, mbs, salt| {
            writer::packet(
                s.rev,
                s.w,
                s.h,
                s.vf,
                key,
                &writer::seed_frame(s.rev, s.w, s.h, mbs, salt),
            )
        };
        // The last macroblock adds 21 to a predicted quantiser of 16 (or of
        // the keyframe's 23): past 36 after every other macroblock decoded.
        let mut q = writer::seed_inter(n, 1);
        q[n - 1] = MbSpec::flat(21, 0, 0, 0);
        out.push((frame(false, q, 1), false, "quantiser"));
        let mut q = writer::seed_key(n, 3);
        q[n - 1] = MbSpec::flat(21, 0, 0, 0);
        out.push((frame(true, q, 3), true, "quantiser"));
        let mut d = s.decoder();
        d.decode_packet(&s.packets[0].0, true).unwrap();
        d.decode_packet(m1, false).unwrap();
        let bits = d.frame_bits().clone();
        let mid = |a: u64, b: u64| ((a + b) / 2 / 8) as usize;
        out.push((
            m1[..mid(bits.slice_starts[0], bits.slice_ends[0])].to_vec(),
            false,
            "macroblock",
        ));
        let last = bits.slice_starts.len() - 1;
        if last > 0 {
            out.push((
                m1[..mid(bits.slice_starts[last], bits.slice_ends[last])].to_vec(),
                false,
                "macroblock",
            ));
            // A cut short of slice 2's boundary: one ending on it would start
            // slice 2 at the packet's end, not past it.
            let end1 = bits.slice_ends[0];
            if end1.div_ceil(8) * 8 < end1.div_ceil(32) * 32 {
                out.push((
                    m1[..end1.div_ceil(8) as usize].to_vec(),
                    false,
                    "slice start",
                ));
            }
        }
        let mut d = s.decoder();
        d.decode_packet(k2, true).unwrap();
        let kb = d.frame_bits().clone();
        out.push((
            k2[..mid(kb.slice_starts[0], kb.slice_ends[0])].to_vec(),
            true,
            "macroblock",
        ));
        if s.rev == b'i' {
            // 15.5's coded form: a run of 0s whose 4-bit length 15 asks for
            // 6 + 15 lines where fewer are left, in the horizontal map, then
            // with the horizontal direction off in the vertical one.
            for (flags, field, lines) in [
                (0x3_2000, "horizontal edge map", geo.h16 / 8),
                (0x3_2000 | 1 << 15, "vertical edge map", geo.pw / 8),
            ] {
                let mut w = BitWriter::new();
                w.put(32, flags);
                for _ in 1..words {
                    w.put(32, 0);
                }
                for b in [1, 1, 0, 1, 1, 1, 1] {
                    w.put_bit(b == 1);
                }
                if lines < 21 {
                    out.push((w.finish_words(), false, field));
                }
            }
            out.push((with_flags(&m1[..head], f1 | 1 << 16), false, "edge map"));
        }
        out
    }

    /// AW.130 at each refusal site, for `g` and `i`, through the trait
    /// (video2.md sections 16 and 17): a keyframe (and an inter frame), the
    /// refused packet, then the stream's next packets, each equal to a
    /// decoder's that never saw the refused one. Every site is met on both
    /// revisions, the edge maps' on `i`.
    #[test]
    fn a_refused_packet_at_each_site_leaves_the_next_as_if_it_never_came() {
        let mut seen = std::collections::BTreeMap::<(u8, &str), usize>::new();
        for s in stream_seeds() {
            let p = &s.packets;
            for (bad, bad_key, field) in bad_packets(&s) {
                for before in [1usize, 2] {
                    let mut saw = s.open();
                    let mut never = s.open();
                    for (pk, k) in &p[..before] {
                        out(saw.decode(pk, *k)).unwrap();
                        out(never.decode(pk, *k)).unwrap();
                    }
                    let Err(e) = out(saw.decode(&bad, bad_key)) else {
                        panic!("{}: the {field} packet decoded", s.name())
                    };
                    assert_eq!((e.0, e.1), (Layer::Video2, field), "{}: {}", s.name(), e.2);
                    *seen.entry((s.rev, field)).or_default() += 1;
                    for (i, (pk, k)) in p.iter().enumerate().skip(before) {
                        let (a, b) = (out(saw.decode(pk, *k)), out(never.decode(pk, *k)));
                        assert!(
                            b.is_ok() && a == b,
                            "{}: frame {i} after a refused {field} packet (after {before}): {:?}",
                            s.name(),
                            a.err().or(b.err())
                        );
                    }
                }
            }
        }
        println!("{seen:?}");
        for rev in *b"gi" {
            for field in [
                "packet header",
                "frame flags",
                "quantiser",
                "macroblock",
                "slice start",
            ] {
                assert!(seen.contains_key(&(rev, field)), "{} {field}", rev as char);
            }
        }
        for field in ["horizontal edge map", "vertical edge map", "edge map"] {
            assert!(seen.contains_key(&(b'i', field)), "i {field}");
        }
    }

    /// AW.130's property: random bit flips (and a cut one case in four) of
    /// any packet after the first, through the trait. Each refused one is
    /// followed by the stream's later packets, every one equal to a decoder's
    /// that never saw the refused packet. At least one case in four is
    /// refused, and the frames compared after a refusal reach a floor, so the
    /// property can't pass with nothing refused or nothing after it.
    #[test]
    fn a_mutated_packet_refused_mid_stream_leaves_the_rest_as_if_it_never_came() {
        let mut rng = Rng(0x5eed_0b30);
        let (mut cases_run, mut refused, mut compared) = (0, 0, 0);
        for s in stream_seeds() {
            let p = &s.packets;
            for _ in 0..cases(400) {
                let at = 1 + rng.below(p.len() - 1);
                let mut bad = p[at].0.clone();
                for _ in 0..1 + rng.below(6) {
                    let byte = rng.below(bad.len());
                    bad[byte] ^= 1 << rng.below(8);
                }
                if rng.below(4) == 0 {
                    let cut = rng.below(bad.len());
                    bad.truncate(cut);
                }
                cases_run += 1;
                let mut saw = s.open();
                let mut never = s.open();
                for (pk, k) in &p[..at] {
                    out(saw.decode(pk, *k)).unwrap();
                    out(never.decode(pk, *k)).unwrap();
                }
                if saw.decode(&bad, p[at].1).is_ok() {
                    continue;
                }
                refused += 1;
                for (i, (pk, k)) in p.iter().enumerate().skip(at + 1) {
                    let (a, b) = (out(saw.decode(pk, *k)), out(never.decode(pk, *k)));
                    assert!(
                        b.is_ok() && a == b,
                        "{}: frame {i} after a refused mutation of packet {at}",
                        s.name()
                    );
                    compared += 1;
                }
            }
        }
        println!("refused {refused} of {cases_run}, {compared} frames compared after them");
        // Measured 2026-12-11: 1,540 of 2,400 refused, 3,105 frames compared
        // after them.
        assert!(refused * 4 >= cases_run, "{refused} of {cases_run} refused");
        assert!(
            compared * 8 >= cases_run * 5,
            "{compared} frames compared after a refusal in {cases_run} cases"
        );
    }

    /// Sections 16 and 17 through the trait: a fresh decoder refuses an inter
    /// frame by name, and after that refusal (and after a refused first
    /// keyframe) a keyframe decodes and the stream goes on as a fresh
    /// decoder's that saw neither.
    #[test]
    fn a_fresh_decoder_refuses_an_inter_frame_by_name_and_goes_on_after_a_keyframe() {
        for s in stream_seeds() {
            let p = &s.packets;
            let mut d = s.open();
            let e = d.decode(&p[1].0, false).unwrap_err();
            assert_eq!((e.layer(), e.field()), (Layer::Video2, "reference"), "{e}");
            assert!(matches!(e.kind(), Kind::Inconsistent(_)), "{e}");
            let mut clean = s.open();
            for (i, (pk, k)) in p.iter().enumerate() {
                let (a, b) = (out(d.decode(pk, *k)), out(clean.decode(pk, *k)));
                assert!(b.is_ok() && a == b, "{}: frame {i}", s.name());
            }
            let mut d = s.open();
            assert!(d.decode(&p[0].0[..p[0].0.len() / 2], true).is_err());
            let e = d.decode(&p[1].0, false).unwrap_err();
            assert_eq!(e.field(), "reference", "{e}");
            let mut clean = s.open();
            for (i, (pk, k)) in p.iter().enumerate().skip(3) {
                let (a, b) = (out(d.decode(pk, *k)), out(clean.decode(pk, *k)));
                assert!(
                    b.is_ok() && a == b,
                    "{}: frame {i} after a refused first keyframe",
                    s.name()
                );
            }
        }
    }

    /// Seeking through the trait (video.rs: a Bink 2 decoder carries on after
    /// a seek to a keyframe, video2.md sections 7 and 16). One decoder from
    /// [`video::open`], told the keyframe bit, gives the frames of the decode
    /// from the start: playing on into K2, starting at K2, going back to K1
    /// from the end, then K2 again, and seeking to K2 after a refused frame.
    #[test]
    fn a_reused_decoder_seeking_to_a_keyframe_gives_the_decode_from_the_start() {
        for s in stream_seeds() {
            let p = &s.packets;
            let mut a = s.open();
            let full: Vec<Frame> = p
                .iter()
                .map(|(pk, k)| a.decode(pk, *k).unwrap().clone())
                .collect();
            let check = |d: &mut Box<dyn VideoDecoder>, frames: std::ops::Range<usize>, what| {
                for i in frames {
                    let f = d.decode(&p[i].0, p[i].1).unwrap();
                    assert!(*f == full[i], "{}: {what}, frame {i}", s.name());
                }
            };
            let mut d = s.open();
            check(&mut d, 0..2, "start");
            check(&mut d, 3..6, "forward seek to K2");
            let mut d = s.open();
            check(&mut d, 3..6, "start at K2");
            check(&mut d, 0..6, "back to K1");
            check(&mut d, 3..6, "back to K2 at the end");
            let mut d = s.open();
            check(&mut d, 0..2, "start");
            assert!(d.decode(&p[2].0[..p[2].0.len() / 2], false).is_err());
            check(&mut d, 3..6, "a seek after a refusal");
        }
    }

    /// AW.241: a decoder's heap is allocated on its first decoded frame
    /// (video2's module doc), the frame record's pair included, so no
    /// decode after it makes an allocation call: over every stream seed,
    /// through [`video::open`], on [`bink2_allocating_decodes`]'s walk.
    #[test]
    fn no_decode_after_the_first_decoded_frame_allocates() {
        for s in stream_seeds() {
            let mut d = s.open();
            let (bad, seen) = bink2_allocating_decodes(d.as_mut(), &s.packets, &s.name());
            assert_eq!(seen, 15, "{}", s.name());
            assert!(bad.is_empty(), "{}: {bad:?}", s.name());
        }
    }
}

/// AW.241's walk over a Bink 2 stream seed (K1 M1 M2 K2 M3 M4): the six
/// frames, M1 cut in half and refused, the six again from K1 (a seek back),
/// then K2 to the end. Answers each decode after the first decoded frame
/// that made an allocation call, and how many decodes came after it.
fn bink2_allocating_decodes(
    d: &mut dyn guac_bink::VideoDecoder,
    p: &[(Vec<u8>, bool)],
    name: &str,
) -> (Vec<String>, usize) {
    let mut steps: Vec<(usize, bool)> = (0..6).map(|i| (i, false)).collect();
    steps.push((1, true));
    steps.extend((0..6).map(|i| (i, false)));
    steps.extend((3..6).map(|i| (i, false)));
    let (mut decoded, mut seen, mut bad) = (false, 0, Vec::new());
    for (n, &(i, cut)) in steps.iter().enumerate() {
        let whole = &p[i].0;
        let bytes = if cut {
            &whole[..whole.len() / 2]
        } else {
            &whole[..]
        };
        let (ok, calls) = calls_of(|| d.decode(bytes, p[i].1).is_ok());
        assert_eq!(ok, !cut, "{name}: step {n}, frame {i}");
        if decoded {
            seen += 1;
            if calls != 0 {
                bad.push(format!("step {n}, frame {i}: {calls} allocation calls"));
            }
        }
        decoded |= ok;
    }
    (bad, seen)
}

// ---- Bink 2 video, revision f (AW.14; AW.18's arms, AW.54's contract) -------

mod video2f {
    use super::*;
    use guac_bink::container::MAX_DIMENSION;
    use guac_bink::video2::revf::writer::{
        self, AcSpec, FrameSpec as FrameF, MbSpec, PlaneSpec, VectorSpec,
    };
    use guac_bink::video2::revf::{Decoder, heap_bound};
    use guac_bink::{Error, Frame, Layer, VideoDecoder};

    /// A seed movie's size, video flags and each frame's video packet with
    /// its keyframe bit.
    struct Seed {
        w: u32,
        h: u32,
        vf: u32,
        packets: Vec<(Vec<u8>, bool)>,
    }

    impl Seed {
        /// The movie, with frame `f`'s packet replaced when asked (an odd
        /// length padded to even, as `video2`'s seeds do).
        fn movie(&self, replace: Option<(usize, &[u8])>) -> Vec<u8> {
            let mut m = Movie::new(Family::Bink2, b'f', self.w, self.h).video_flags(self.vf);
            for (i, (p, key)) in self.packets.iter().enumerate() {
                let mut p = match replace {
                    Some((f, q)) if f == i => q.to_vec(),
                    _ => p.clone(),
                };
                if !p.len().is_multiple_of(2) {
                    p.push(0);
                }
                m = m.frame(FrameSpec::new(*key, vec![], p));
            }
            m.build()
        }

        fn decoder(&self) -> Decoder {
            Decoder::new(self.w, self.h, self.vf).unwrap()
        }

        /// A decoder through the player's path: the container's header, then
        /// [`video::open`].
        fn open(&self) -> Box<dyn VideoDecoder> {
            let movie = self.movie(None);
            video::open(&Header::read(&movie, movie.len() as u64).unwrap()).unwrap()
        }

        fn name(&self) -> String {
            format!("f {}x{} vf {:#x}", self.w, self.h, self.vf)
        }
    }

    fn plane(q: i32, n: usize, seed: usize) -> PlaneSpec {
        PlaneSpec {
            ac: vec![AcSpec {
                block: seed % n,
                codebook: seed.is_multiple_of(2),
                levels: vec![(1, 3), (2, 0), (20, -40)],
            }],
            ..PlaneSpec::dc(q, &(0..n).map(|k| (k as i32 % 5) - 2).collect::<Vec<_>>())
        }
    }

    /// Seed movies from the writer: two slices (64 by 96) and one (32 by 32,
    /// limited range), keyframes with DC, AC and coded zeros under `0x20` and
    /// `0xc000`, inter frames of every macroblock type with start offsets.
    fn seed_parts() -> Vec<Seed> {
        let mut out = Vec::new();
        for (w, h, vf) in [(64u32, 96u32, 0x10u32), (32, 32, 0)] {
            let n = (w as usize / 32) * (h as usize / 32);
            let key: Vec<MbSpec> = (0..n)
                .map(|i| {
                    MbSpec::Intra([
                        plane(5 + i as i32 % 4, 16, i),
                        plane(8, 4, i + 1),
                        plane(3, 4, i),
                    ])
                })
                .collect();
            let inter: Vec<MbSpec> = (0..n)
                .map(|i| match i % 4 {
                    0 => MbSpec::Motion(VectorSpec {
                        deltas: [[3, -1], [40, 2], [-9, 0], [1, 77]],
                        start: [16 * (i as i32 % 3), -32],
                    }),
                    1 => MbSpec::Skip,
                    2 => MbSpec::Residual(
                        VectorSpec {
                            deltas: [[-5, 6]; 4],
                            start: [0, 0],
                        },
                        [
                            plane(2, 16, i),
                            plane(4, 4, i),
                            PlaneSpec::dc(9, &[1, 1, 1, 1]),
                        ],
                    ),
                    _ => MbSpec::flat(7, 1, 0, -1),
                })
                .collect();
            let key_flags = if vf == 0 { 0xc000 } else { 0x20 };
            let k = writer::packet(w, h, true, &FrameF::new(key_flags, key));
            let m1 = writer::packet(w, h, false, &FrameF::new(0x20, inter.clone()));
            let m2 = writer::packet(w, h, false, &FrameF::new(0xc000, inter));
            out.push(Seed {
                w,
                h,
                vf,
                packets: vec![(k, true), (m1, false), (m2, false)],
            });
        }
        out
    }

    #[derive(Default)]
    struct Tally {
        inter: usize,
        inter_ok: usize,
    }

    /// One caller's pass over `input`: the header, `video::open`, every frame
    /// the input holds whole, in order. Refusals are fine; a panic or a heap
    /// past the input plus the declared picture's bound is not.
    fn decode_all(input: &[u8]) -> Result<Tally, String> {
        let mut t = Tally::default();
        let Ok(header) = Header::read(input, input.len() as u64) else {
            return Ok(t);
        };
        let Ok(mut d) = video::open(&header) else {
            return Ok(t);
        };
        for f in header.frames() {
            let Ok(f) = f else { break };
            let (start, end) = (f.range.start as usize, f.range.end as usize);
            if let Ok(parts) = header.split_frame(f.index, &input[start..end]) {
                let ok = black_box(d.decode(parts.video(), f.keyframe)).is_ok();
                if !f.keyframe {
                    t.inter += 1;
                    t.inter_ok += usize::from(ok);
                }
            }
        }
        Ok(t)
    }

    fn check(input: &[u8]) -> Result<Tally, String> {
        let bound = match Header::read(input, input.len() as u64) {
            Ok(h) => heap_bound(h.width() as usize, h.height() as usize),
            Err(_) => 0,
        };
        let limit = budget(input) + bound;
        let mut outcome = None;
        let peak = peak_heap_of(|| {
            outcome = Some(panic::catch_unwind(AssertUnwindSafe(|| {
                decode_all(black_box(input))
            })));
        });
        let tally = match outcome {
            Some(Ok(r)) => r?,
            _ => return Err(format!("panicked on a {}-byte input", input.len())),
        };
        if peak > limit {
            return Err(format!("peaked at {peak} heap bytes (limit {limit})"));
        }
        Ok(tally)
    }

    type Decoded = Result<Vec<Vec<u8>>, &'static str>;

    fn planes(r: Result<&guac_bink::Frame, guac_bink::Error>) -> Decoded {
        r.map(|f| f.planes().iter().map(|p| p.data().to_vec()).collect())
            .map_err(|e| e.field())
    }

    fn decode_in_order(s: &Seed, order: impl Iterator<Item = usize>) -> Decoded {
        let mut d = s.decoder();
        let mut last = Err("none");
        for k in order {
            last = planes(d.decode_packet(&s.packets[k].0, s.packets[k].1));
        }
        last
    }

    #[test]
    fn the_seed_movies_decode_whole() {
        for (i, s) in seed_parts().iter().enumerate() {
            let movie = s.movie(None);
            let h = Header::read(&movie, movie.len() as u64).unwrap();
            let mut d = video::open(&h).unwrap();
            for f in h.frames() {
                let f = f.unwrap();
                let bytes = &movie[f.range.start as usize..f.range.end as usize];
                let parts = h.split_frame(f.index, bytes).unwrap();
                d.decode(parts.video(), f.keyframe)
                    .unwrap_or_else(|e| panic!("seed {i} frame {}: {e}", f.index));
            }
            let t = check(&movie).unwrap_or_else(|e| panic!("seed {i}: {e}"));
            assert_eq!((t.inter, t.inter_ok), (2, 2));
        }
    }

    /// Every frame cut short at every byte (video2.md 5 and 17, which
    /// video2f.md 9 keeps): through the container under the heap bound, and
    /// directly, where the cut frame is refused or decodes to the whole
    /// packet's frame and the frame after it decodes as if the cut one never
    /// came (refused) or came whole. Cuts are refused at the packet's header,
    /// in a macroblock and at slice 2's start, each at least once, and never
    /// at a quantiser: a cut keeps whole bits, so every quantiser read inside
    /// it is in range, and one read past it is a truncation (the all-zero
    /// `f_dq_code` is +8).
    #[test]
    fn every_truncation_of_every_packet() {
        let mut seen = std::collections::BTreeMap::<&str, usize>::new();
        for (i, s) in seed_parts().iter().enumerate() {
            let n = s.packets.len();
            for f in 0..n {
                let (whole, key) = (&s.packets[f].0, s.packets[f].1);
                let full = decode_in_order(s, 0..=f);
                let next = |skip: bool| {
                    let last = (f + 1).min(n - 1);
                    decode_in_order(s, (0..=last).filter(move |&k| !(skip && k == f)))
                };
                let (next_skipped, next_whole) = (next(true), next(false));
                for cut in 0..whole.len() {
                    let short = &whole[..cut];
                    check(&s.movie(Some((f, short))))
                        .unwrap_or_else(|e| panic!("seed {i} frame {f} cut at {cut}: {e}"));
                    let mut d = s.decoder();
                    for k in 0..f {
                        let _ = d.decode_packet(&s.packets[k].0, s.packets[k].1);
                    }
                    let got = planes(d.decode_packet(short, key));
                    match &got {
                        Ok(_) => assert_eq!(got, full, "seed {i} frame {f} cut at {cut}"),
                        Err(field) => *seen.entry(field).or_default() += 1,
                    }
                    if f + 1 < n {
                        let after =
                            planes(d.decode_packet(&s.packets[f + 1].0, s.packets[f + 1].1));
                        let want = if got.is_ok() {
                            &next_whole
                        } else {
                            &next_skipped
                        };
                        assert_eq!(&after, want, "seed {i}: the frame after {f} cut at {cut}");
                    }
                }
            }
        }
        for field in ["packet header", "macroblock", "slice start"] {
            assert!(
                seen.contains_key(field),
                "no cut refused at the {field}: {seen:?}"
            );
        }
        println!("revision f cuts refused, by field: {seen:?}");
        assert!(!seen.contains_key("quantiser"), "{seen:?}");
    }

    /// Bit flips past the header and index (and one whole-word edge value in
    /// eight): no panic, the heap within its bound.
    #[test]
    fn mutated_movies() {
        let seeds: Vec<Vec<u8>> = seed_parts().iter().map(|s| s.movie(None)).collect();
        let mut rng = Rng(0x5eed_0b0f);
        let mut total = Tally::default();
        for case in 0..cases(4_096) {
            let which = rng.below(seeds.len());
            let mut input = seeds[which].clone();
            for _ in 0..1 + rng.below(6) {
                let len = input.len();
                let at = 100 + rng.below(len.saturating_sub(100).max(1));
                if at < len {
                    input[at] ^= 1 << rng.below(8);
                }
            }
            if rng.below(8) == 0 {
                mutate(&mut rng, &mut input);
            }
            let t = check(&input).unwrap_or_else(|e| panic!("case {case} of seed {which}: {e}"));
            total.inter += t.inter;
            total.inter_ok += t.inter_ok;
        }
        assert!(
            total.inter_ok * 4 >= total.inter,
            "{} of {} inter frames decoded",
            total.inter_ok,
            total.inter
        );
    }

    /// Random packets behind a real `KB2f` header, shaped to reach the
    /// macroblocks: frame 0 a writer keyframe three cases in four, so random
    /// inter frames after it have a reference; seven flags words in eight
    /// cleared of the bits 2.1 refuses; sides multiples of 32 (others are
    /// refused at open) up to 224, one picture in 32 up to the container's
    /// cap. At least one inter frame in eight handed over decodes.
    #[test]
    fn random_packets_behind_a_real_header() {
        let mut rng = Rng(0x5eed_0b0e);
        let mut total = Tally::default();
        for case in 0..cases(1_024) {
            let cap = if rng.below(32) == 0 {
                MAX_DIMENSION as usize / 32
            } else {
                7
            };
            let (w, h) = (
                32 * (1 + rng.below(cap)) as u32,
                32 * (1 + rng.below(cap)) as u32,
            );
            let vf = if rng.below(4) == 0 { 0 } else { 0x10 };
            let mut m = Movie::new(Family::Bink2, b'f', w, h).video_flags(vf);
            for k in 0..3 {
                let p = if k == 0 && rng.below(4) != 0 {
                    let n = (w as usize / 32) * (h as usize / 32);
                    let mut level = || rng.below(64) as i32 - 32;
                    let mbs = (0..n)
                        .map(|_| MbSpec::flat(8, level(), level(), level()))
                        .collect();
                    let flags = rng.below(256) as u32 | (rng.below(4) as u32) << 14;
                    writer::packet(w, h, true, &FrameF::new(flags, mbs))
                } else {
                    let words = 2 + rng.below(64);
                    let mut p = rng.bytes(4 * words);
                    if rng.below(8) != 0 {
                        p[1] &= 0xc0;
                        p[2] = 0;
                        p[3] = 0;
                    }
                    p
                };
                m = m.frame(FrameSpec::new(k == 0, vec![], p));
            }
            let t = check(&m.build()).unwrap_or_else(|e| panic!("case {case}: {e}"));
            total.inter += t.inter;
            total.inter_ok += t.inter_ok;
        }
        assert!(
            total.inter_ok * 8 >= total.inter,
            "{} of {} inter frames decoded",
            total.inter_ok,
            total.inter
        );
        assert!(
            total.inter >= cases(1_024),
            "{} inter frames handed over in {} cases",
            total.inter,
            cases(1_024)
        );
    }

    /// AW.54 for revision f, through the trait (two decoders from
    /// [`video::open`]): a seed's keyframe on both, a mutated copy of a seed
    /// packet on one (only a refused one counts), then the seed's inter frame
    /// on both: equal planes or the same refusal. A floor on the refusals so
    /// the arm can't drift to mutating nothing.
    #[test]
    fn a_refused_frame_mid_stream_leaves_the_next_as_if_it_never_came() {
        let seeds = seed_parts();
        let mut rng = Rng(0x5eed_0b10);
        let mut refused = 0;
        let n = cases(2_048);
        for case in 0..n {
            let s = &seeds[rng.below(seeds.len())];
            let (mut a, mut b) = (s.open(), s.open());
            a.decode(&s.packets[0].0, true).unwrap();
            b.decode(&s.packets[0].0, true).unwrap();
            let which = rng.below(s.packets.len());
            let mut bad = s.packets[which].0.clone();
            for _ in 0..1 + rng.below(4) {
                let at = rng.below(bad.len());
                bad[at] ^= 1 << rng.below(8);
            }
            if rng.below(4) == 0 {
                bad.truncate(rng.below(bad.len()));
            }
            if b.decode(&bad, s.packets[which].1).is_ok() {
                continue;
            }
            refused += 1;
            let (p, key) = (&s.packets[1].0, s.packets[1].1);
            assert_eq!(
                planes(a.decode(p, key)),
                planes(b.decode(p, key)),
                "case {case}"
            );
        }
        assert!(refused * 4 >= n, "{refused} of {n} mutated packets refused");
    }

    // ---- The seam's contracts through the trait (AW.176, AW.235) ----

    /// A seed plane of `n` blocks at quantiser `q`, `seed` moving its levels.
    fn salted(q: i32, n: usize, seed: usize) -> PlaneSpec {
        PlaneSpec {
            ac: vec![AcSpec {
                block: seed % n,
                codebook: seed.is_multiple_of(2),
                levels: vec![(1, 3 + (seed % 7) as i32), (2, 0), (20, -40)],
            }],
            ..PlaneSpec::dc(
                q,
                &(0..n)
                    .map(|k| ((k + seed) as i32 % 5) - 2)
                    .collect::<Vec<_>>(),
            )
        }
    }

    fn stream_key(n: usize, salt: usize) -> Vec<MbSpec> {
        (0..n)
            .map(|i| {
                MbSpec::Intra([
                    salted(5 + ((i + salt) as i32 % 4), 16, i + salt),
                    salted(8, 4, i + 1 + salt),
                    salted(3 + salt as i32 % 3, 4, i + salt),
                ])
            })
            .collect()
    }

    /// An inter frame of every macroblock type, `salt` moving the turn, the
    /// vectors and the levels; start offsets only where a slice starts.
    fn stream_inter(w: u32, h: u32, salt: usize) -> Vec<MbSpec> {
        let geo = guac_bink::video2::Geometry::new(w as usize, h as usize);
        let rows = guac_bink::video2::revf::slice_rows(&geo);
        let start = |i: usize, v: [i32; 2]| {
            if i.is_multiple_of(geo.mbw) && rows[..2].contains(&(i / geo.mbw)) {
                v
            } else {
                [0, 0]
            }
        };
        (0..geo.mbw * geo.mbh)
            .map(|i| match (i + salt) % 4 {
                0 => MbSpec::Motion(VectorSpec {
                    deltas: [
                        [3 + salt as i32, -1],
                        [40, 2 - salt as i32],
                        [-9, 0],
                        [1, 77],
                    ],
                    start: start(i, [16 * ((i + salt) as i32 % 3), -32]),
                }),
                1 => MbSpec::Skip,
                2 => MbSpec::Residual(
                    VectorSpec {
                        deltas: [[-5, 6 + salt as i32]; 4],
                        start: start(i, [0, 16]),
                    },
                    [
                        salted(2, 16, i + salt),
                        salted(4, 4, i + salt),
                        PlaneSpec::dc(9, &[1, 1, -1, 1]),
                    ],
                ),
                _ => MbSpec::flat(7, 1 + salt as i32, 0, -1),
            })
            .collect()
    }

    /// Streams of six packets, K1 M1 M2 K2 M3 M4, as `video2`'s
    /// `writer::seed_stream`: one slice (32 by 32, limited range) and two
    /// (64 by 96, 96 by 160), flags words with the smoother on, with both
    /// edge filters off and with each alone.
    fn stream_seeds() -> Vec<Seed> {
        [(64u32, 96u32, 0x10u32), (32, 32, 0), (96, 160, 0x10)]
            .into_iter()
            .map(|(w, h, vf)| {
                let n = (w as usize / 32) * (h as usize / 32);
                let pk = |key: bool, flags: u32, mbs: Vec<MbSpec>| {
                    (writer::packet(w, h, key, &FrameF::new(flags, mbs)), key)
                };
                Seed {
                    w,
                    h,
                    vf,
                    packets: vec![
                        pk(true, 0x20, stream_key(n, 0)),
                        pk(false, 0x20, stream_inter(w, h, 2)),
                        pk(false, 0xc000, stream_inter(w, h, 4)),
                        pk(true, 0xc010, stream_key(n, 3)),
                        pk(false, 0x18, stream_inter(w, h, 6)),
                        pk(false, 0x4020, stream_inter(w, h, 8)),
                    ],
                }
            })
            .collect()
    }

    /// A decode's answer as it can be compared: the frame, padding included,
    /// or the refusal's layer, field and text.
    type Out = Result<Frame, (Layer, &'static str, String)>;

    fn out(r: Result<&Frame, Error>) -> Out {
        r.cloned()
            .map_err(|e| (e.layer(), e.field(), e.to_string()))
    }

    /// Every stream's six pictures differ from one another, so a decoder
    /// that kept the wrong reference, or read a keyframe as an inter frame,
    /// can show in the tests below.
    #[test]
    fn the_stream_seeds_decode_to_six_distinct_pictures() {
        for s in stream_seeds() {
            let mut d = s.open();
            let frames: Vec<Frame> = s
                .packets
                .iter()
                .enumerate()
                .map(|(i, (p, k))| {
                    d.decode(p, *k)
                        .unwrap_or_else(|e| panic!("{}: frame {i}: {e}", s.name()))
                        .clone()
                })
                .collect();
            for a in 0..6 {
                for b in a + 1..6 {
                    assert!(frames[a] != frames[b], "{}: {a} and {b} equal", s.name());
                }
            }
        }
    }

    /// AW.130's property for `f`, through the trait: random bit flips (and a
    /// cut one case in four) of any packet after the first. Each refused one
    /// is followed by the stream's later packets, every one equal to a
    /// decoder's that never saw it. At least one case in four is refused, and
    /// the frames compared after a refusal reach a floor.
    #[test]
    fn a_mutated_packet_refused_mid_stream_leaves_the_rest_as_if_it_never_came() {
        let mut rng = Rng(0x5eed_0f30);
        let (mut cases_run, mut refused, mut compared) = (0, 0, 0);
        for s in stream_seeds() {
            let p = &s.packets;
            for _ in 0..cases(400) {
                let at = 1 + rng.below(p.len() - 1);
                let mut bad = p[at].0.clone();
                for _ in 0..1 + rng.below(6) {
                    let byte = rng.below(bad.len());
                    bad[byte] ^= 1 << rng.below(8);
                }
                if rng.below(4) == 0 {
                    let cut = rng.below(bad.len());
                    bad.truncate(cut);
                }
                cases_run += 1;
                let mut saw = s.open();
                let mut never = s.open();
                for (pk, k) in &p[..at] {
                    out(saw.decode(pk, *k)).unwrap();
                    out(never.decode(pk, *k)).unwrap();
                }
                if saw.decode(&bad, p[at].1).is_ok() {
                    continue;
                }
                refused += 1;
                for (i, (pk, k)) in p.iter().enumerate().skip(at + 1) {
                    let (a, b) = (out(saw.decode(pk, *k)), out(never.decode(pk, *k)));
                    assert!(
                        b.is_ok() && a == b,
                        "{}: frame {i} after a refused mutation of packet {at}",
                        s.name()
                    );
                    compared += 1;
                }
            }
        }
        println!(
            "revision f: refused {refused} of {cases_run}, {compared} frames compared after them"
        );
        assert!(refused * 4 >= cases_run, "{refused} of {cases_run} refused");
        assert!(
            compared * 8 >= cases_run * 5,
            "{compared} frames compared after a refusal in {cases_run} cases"
        );
    }

    /// Sections 16 and 17 for `f` through the trait (video2f.md 8 and 9 keep
    /// them): a fresh decoder refuses an inter frame by name, and after that
    /// refusal (and after a refused first keyframe) a keyframe decodes and
    /// the stream goes on as a fresh decoder's that saw neither.
    #[test]
    fn a_fresh_decoder_refuses_an_inter_frame_by_name_and_goes_on_after_a_keyframe() {
        for s in stream_seeds() {
            let p = &s.packets;
            let mut d = s.open();
            let e = d.decode(&p[1].0, false).unwrap_err();
            assert_eq!((e.layer(), e.field()), (Layer::Video2, "reference"), "{e}");
            assert!(matches!(e.kind(), Kind::Inconsistent(_)), "{e}");
            let mut clean = s.open();
            for (i, (pk, k)) in p.iter().enumerate() {
                let (a, b) = (out(d.decode(pk, *k)), out(clean.decode(pk, *k)));
                assert!(b.is_ok() && a == b, "{}: frame {i}", s.name());
            }
            let mut d = s.open();
            assert!(d.decode(&p[0].0[..p[0].0.len() / 2], true).is_err());
            let e = d.decode(&p[1].0, false).unwrap_err();
            assert_eq!(e.field(), "reference", "{e}");
            let mut clean = s.open();
            for (i, (pk, k)) in p.iter().enumerate().skip(3) {
                let (a, b) = (out(d.decode(pk, *k)), out(clean.decode(pk, *k)));
                assert!(
                    b.is_ok() && a == b,
                    "{}: frame {i} after a refused first keyframe",
                    s.name()
                );
            }
        }
    }

    /// AW.177 for `f` (video.rs: a Bink 2 decoder carries on after a seek to a
    /// keyframe; video2.md 16, which video2f.md 8 keeps). One decoder from
    /// [`video::open`], told the keyframe bit, gives the frames of the decode
    /// from the start: playing on into K2, starting at K2, going back to K1
    /// from the end, then K2 again, and seeking to K2 after a refused frame.
    #[test]
    fn a_reused_decoder_seeking_to_a_keyframe_gives_the_decode_from_the_start() {
        for s in stream_seeds() {
            let p = &s.packets;
            let mut a = s.open();
            let full: Vec<Frame> = p
                .iter()
                .map(|(pk, k)| a.decode(pk, *k).unwrap().clone())
                .collect();
            let check = |d: &mut Box<dyn VideoDecoder>, frames: std::ops::Range<usize>, what| {
                for i in frames {
                    let f = d.decode(&p[i].0, p[i].1).unwrap();
                    assert!(*f == full[i], "{}: {what}, frame {i}", s.name());
                }
            };
            let mut d = s.open();
            check(&mut d, 0..2, "start");
            check(&mut d, 3..6, "forward seek to K2");
            let mut d = s.open();
            check(&mut d, 3..6, "start at K2");
            check(&mut d, 0..6, "back to K1");
            check(&mut d, 3..6, "back to K2 at the end");
            let mut d = s.open();
            check(&mut d, 0..2, "start");
            assert!(d.decode(&p[2].0[..p[2].0.len() / 2], false).is_err());
            check(&mut d, 3..6, "a seek after a refusal");
        }
    }

    /// AW.241 for `f`: its decoder allocates everything on its first decoded
    /// frame too, the record's pair of AW.225 included, so no decode after it
    /// makes an allocation call (`video2`'s arm, on these stream seeds).
    #[test]
    fn no_decode_after_the_first_decoded_frame_allocates() {
        for s in stream_seeds() {
            let mut d = s.open();
            let (bad, seen) = super::bink2_allocating_decodes(d.as_mut(), &s.packets, &s.name());
            assert_eq!(seen, 15, "{}", s.name());
            assert!(bad.is_empty(), "{}: {bad:?}", s.name());
        }
    }

    /// The syntax's extremes the writer was asked for, so the arm below can't
    /// drift away from them unnoticed.
    #[derive(Default, Debug)]
    struct Extremes {
        dc_width_10: bool,
        ac_1025: bool,
        vector_1023: bool,
        start_496: bool,
        /// Slice-first intra planes with a start value written (5.4's `b` under
        /// 10) and with none (`b` 10 or more).
        start_under_b10: bool,
        start_from_zero: bool,
    }

    /// A random coded plane of `n` blocks at quantiser `q`: DC levels up to
    /// 1023 (width 10), AC in about a third of the blocks at levels up to 1025
    /// in either codebook, and for an intra plane of a slice's first macroblock
    /// (`first`) a start value when 5.4's `b` leaves room for one.
    fn loud_plane(rng: &mut Rng, n: usize, q: i32, first: bool, x: &mut Extremes) -> PlaneSpec {
        let mag = [0i32, 1, 3, 15, 255, 1023][rng.below(6)];
        let dc: Vec<i32> = (0..n)
            .map(|_| match rng.below(8) {
                0 => mag,
                1 => -mag,
                _ => rng.below(2 * mag as usize + 1) as i32 - mag,
            })
            .collect();
        let most = dc.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
        let width = 32 - most.leading_zeros();
        x.dc_width_10 |= width == 10;
        let mut start = 0;
        if first {
            let b = writer::start_bits(q, width);
            if b < 10 {
                let room = (1i32 << (10 - b)) - 1;
                start = rng.below(2 * room as usize + 1) as i32 - room;
                x.start_under_b10 |= start != 0;
            } else {
                x.start_from_zero = true;
            }
        }
        let mut ac = Vec::new();
        for block in 0..n {
            if rng.below(3) != 0 {
                continue;
            }
            let amp = [1i32, 3, 4, 40, 1025][rng.below(5)];
            let mut levels: Vec<(usize, i32)> = Vec::new();
            for i in 1..64 {
                if rng.below(4) != 0 {
                    continue;
                }
                let v = match rng.below(8) {
                    0 => amp,
                    1 => -amp,
                    _ => rng.below(2 * amp as usize + 1) as i32 - amp,
                };
                levels.push((i, v));
            }
            x.ac_1025 |= levels.iter().any(|l| l.1.abs() == 1025);
            ac.push(AcSpec {
                block,
                codebook: rng.below(2) == 0,
                levels,
            });
        }
        PlaneSpec {
            q,
            dc,
            dc_width: None,
            start,
            ac,
        }
    }

    /// Random deltas up to 6.1's 10-bit width (1023) and, in a slice's first
    /// macroblock, a start offset up to 496 either way.
    fn loud_vectors(rng: &mut Rng, first: bool, x: &mut Extremes) -> VectorSpec {
        let mag = [0i32, 1, 7, 64, 1023][rng.below(5)];
        let mut c = || match rng.below(8) {
            0 => mag,
            1 => -mag,
            _ => rng.below(2 * mag as usize + 1) as i32 - mag,
        };
        let deltas = [[c(), c()], [c(), c()], [c(), c()], [c(), c()]];
        x.vector_1023 |= deltas.as_flattened().iter().any(|v| v.abs() == 1023);
        let mut start = [0, 0];
        if first {
            for s in &mut start {
                *s = match rng.below(4) {
                    0 => 496,
                    1 => -496,
                    _ => 16 * (rng.below(63) as i32 - 31),
                };
                x.start_496 |= s.abs() == 496;
            }
        }
        VectorSpec { deltas, start }
    }

    /// Writer-built movies on pictures of any size the decoder opens, past
    /// the seeds' two (AW.18's arm on large pictures): five cases in eight
    /// have both sides over 224 (up to 1024), one in eight a side of 4096,
    /// the rest up to 224. A random keyframe, then two inter frames of every
    /// macroblock type, each with its own flags word (`0xc000`, or any
    /// smoother threshold and edge bits), quantisers anywhere in 0..15 and
    /// the syntax's extremes (DC width 10, AC levels of 1025, vector deltas
    /// of 1023, start offsets of 496, start values on both sides of 5.4's
    /// `b` 10). Every writer frame decodes, under the heap bound and without
    /// a panic. Then frame 1 is damaged as `mutate` does: refused, the frame
    /// after it decodes as on a decoder that never saw it (AW.54, AW.188).
    #[test]
    fn random_writer_frames_on_any_size() {
        let mut rng = Rng(0x5eed_0b11);
        let mut x = Extremes::default();
        let (mut inter, mut large, mut at_cap, mut refused) = (0usize, 0usize, 0usize, 0usize);
        let n_cases = cases(128);
        for case in 0..n_cases {
            let side =
                |rng: &mut Rng, lo: usize, hi: usize| 32 * (lo + rng.below(hi - lo + 1)) as u32;
            let (w, h) = match case % 8 {
                0 if case % 16 == 0 => (4096, side(&mut rng, 1, 4)),
                0 => (side(&mut rng, 1, 4), 4096),
                1 | 2 => (side(&mut rng, 1, 7), side(&mut rng, 1, 7)),
                _ => (side(&mut rng, 8, 32), side(&mut rng, 8, 32)),
            };
            let vf = if rng.below(4) == 0 { 0 } else { 0x10 };
            let geo = guac_bink::video2::Geometry::new(w as usize, h as usize);
            let rows = guac_bink::video2::revf::slice_rows(&geo);
            let first = |i: usize| i.is_multiple_of(geo.mbw) && rows[..2].contains(&(i / geo.mbw));
            let n = geo.mbw * geo.mbh;
            let flags = |rng: &mut Rng| {
                if rng.below(2) == 0 {
                    0xc000
                } else {
                    rng.below(256) as u32 | (rng.below(4) as u32) << 14
                }
            };
            let q = |rng: &mut Rng| rng.below(16) as i32;
            let intra = |rng: &mut Rng, i: usize, x: &mut Extremes| {
                let (a, b, c) = (q(rng), q(rng), q(rng));
                MbSpec::Intra([
                    loud_plane(rng, 16, a, first(i), x),
                    loud_plane(rng, 4, b, first(i), x),
                    loud_plane(rng, 4, c, first(i), x),
                ])
            };
            let key_mbs: Vec<MbSpec> = (0..n).map(|i| intra(&mut rng, i, &mut x)).collect();
            let mut packets = vec![writer::packet(
                w,
                h,
                true,
                &FrameF::new(flags(&mut rng), key_mbs),
            )];
            for _ in 0..2 {
                let mbs: Vec<MbSpec> = (0..n)
                    .map(|i| match rng.below(4) {
                        0 => intra(&mut rng, i, &mut x),
                        1 => MbSpec::Skip,
                        2 => MbSpec::Motion(loud_vectors(&mut rng, first(i), &mut x)),
                        _ => {
                            let v = loud_vectors(&mut rng, first(i), &mut x);
                            let (a, b, c) = (q(&mut rng), q(&mut rng), q(&mut rng));
                            MbSpec::Residual(
                                v,
                                [
                                    loud_plane(&mut rng, 16, a, false, &mut x),
                                    loud_plane(&mut rng, 4, b, false, &mut x),
                                    loud_plane(&mut rng, 4, c, false, &mut x),
                                ],
                            )
                        }
                    })
                    .collect();
                packets.push(writer::packet(
                    w,
                    h,
                    false,
                    &FrameF::new(flags(&mut rng), mbs),
                ));
            }
            let movie = |frames: &[Vec<u8>]| {
                let mut m = Movie::new(Family::Bink2, b'f', w, h).video_flags(vf);
                for (k, p) in frames.iter().enumerate() {
                    let mut p = p.clone();
                    if !p.len().is_multiple_of(2) {
                        p.push(0);
                    }
                    m = m.frame(FrameSpec::new(k == 0, vec![], p));
                }
                m.build()
            };
            let t =
                check(&movie(&packets)).unwrap_or_else(|e| panic!("case {case} ({w}x{h}): {e}"));
            assert_eq!(
                (t.inter, t.inter_ok),
                (2, 2),
                "case {case} ({w}x{h}): a writer frame refused"
            );
            inter += t.inter;
            if w > 224 && h > 224 {
                large += t.inter_ok;
            }
            if w == 4096 || h == 4096 {
                at_cap += t.inter_ok;
            }
            let mut bad = packets[1].clone();
            mutate(&mut rng, &mut bad);
            let mut damaged = packets.clone();
            damaged[1] = bad.clone();
            check(&movie(&damaged))
                .unwrap_or_else(|e| panic!("case {case} ({w}x{h}) damaged: {e}"));
            let fresh = || Decoder::new(w, h, vf).unwrap();
            let (mut a, mut b) = (fresh(), fresh());
            a.decode_packet(&packets[0], true).unwrap();
            b.decode_packet(&packets[0], true).unwrap();
            if a.decode_packet(&bad, false).is_ok() {
                continue;
            }
            refused += 1;
            assert_eq!(
                planes(a.decode_packet(&packets[2], false)),
                planes(b.decode_packet(&packets[2], false)),
                "case {case} ({w}x{h}): the frame after a refused one"
            );
        }
        println!(
            "revision f writer frames on any size: {n_cases} cases, {inter} inter frames decoded, \
             {large} on pictures over 224 by 224, {at_cap} with a side of 4096; {refused} damaged \
             frames refused; {x:?}"
        );
        assert!(large * 3 >= inter, "{large} of {inter} over 224 by 224");
        assert!(at_cap >= 1, "no inter frame decoded with a side of 4096");
        assert!(
            refused * 4 >= n_cases,
            "{refused} of {n_cases} damaged frames refused"
        );
        let all = [
            x.dc_width_10,
            x.ac_1025,
            x.vector_1023,
            x.start_496,
            x.start_under_b10,
            x.start_from_zero,
        ];
        assert!(all.iter().all(|&v| v), "an extreme never written: {x:?}");
    }

    /// heap_bound from both sides on a disc-sized picture (1280 by 704, a
    /// flat keyframe and an all-SKIP inter frame): the peak stays under the
    /// bound and over nine tenths of it.
    #[test]
    fn a_disc_sized_picture_holds_near_heap_bound() {
        let (w, h) = (1280u32, 704u32);
        let n = 40 * 22;
        let key = FrameF::new(0x20, vec![MbSpec::flat(8, 0, 0, 0); n]);
        let skip = FrameF::new(0x20, vec![MbSpec::Skip; n]);
        let movie = Movie::new(Family::Bink2, b'f', w, h)
            .video_flags(0x10)
            .frame(FrameSpec::new(
                true,
                vec![],
                writer::packet(w, h, true, &key),
            ))
            .frame(FrameSpec::new(
                false,
                vec![],
                writer::packet(w, h, false, &skip),
            ))
            .build();
        let bound = heap_bound(w as usize, h as usize);
        let peak = peak_heap_of(|| {
            let header = Header::read(&movie, movie.len() as u64).unwrap();
            let mut d = video::open(&header).unwrap();
            for f in header.frames() {
                let f = f.unwrap();
                let bytes = &movie[f.range.start as usize..f.range.end as usize];
                let parts = header.split_frame(f.index, bytes).unwrap();
                black_box(d.decode(parts.video(), f.keyframe).unwrap());
            }
        });
        assert!(peak <= bound, "peaked at {peak}, over the bound {bound}");
        assert!(
            peak * 10 >= bound * 9,
            "peaked at {peak}, under 90 % of {bound}"
        );
    }
}
