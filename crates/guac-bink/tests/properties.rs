//! Hostile input into the container reader (design decision 4): random bytes,
//! every truncation of a valid movie and mutated valid movies, asserting no
//! panic and a peak heap within the input's length plus what the header may
//! declare. AW.18 adds the codec layers here as they land.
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

use guac_bink::container::{MAX_FRAMES, MAX_TRACKS};
use guac_bink::fixtures::seeds;
use guac_bink::{Family, Header, audio, video, video1};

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

/// Peak heap this thread held above where it started, while `f` ran.
fn peak_heap_of(f: impl FnOnce()) -> usize {
    let start = LIVE.with(Cell::get);
    PEAK.with(|peak| peak.set(start));
    f();
    (PEAK.with(Cell::get) - start).max(0) as usize
}

/// What `f` answers and how many allocation calls this thread made while it
/// ran.
fn calls_of<R>(f: impl FnOnce() -> R) -> (R, u64) {
    let start = CALLS.with(Cell::get);
    let out = f();
    (out, CALLS.with(Cell::get) - start)
}

/// The most the reader may hold for an input of `len` bytes: the track list
/// and the index lie inside the prefix, so together they are under `len`
/// (12 bytes a track on disk and in memory, 4 a frame); a split holds one
/// 24-byte entry a declared track, at most 256 of them. A video decoder the
/// header opens adds its own bound, sized by the declared picture alone.
fn budget(input: &[u8]) -> usize {
    let video = match Header::read(input) {
        Ok(h) if h.family() == Family::Bink1 => video1::heap_bound(&h),
        _ => 0,
    };
    input.len() + 24 * MAX_TRACKS as usize + 1024 + video
}

/// The largest prefix a valid fixed part can ask for.
const MOST_NEEDED: u64 = 48 + 12 * MAX_TRACKS as u64 + 4 * (MAX_FRAMES as u64 + 1);

/// One pass of what a caller does with a file: read the header, split every
/// frame whose bytes the input holds (a short last one included) and open
/// each decoder. Answers the prefix length the reader asked for, if it did,
/// after checking the ask is past what it was given and within what a valid
/// fixed part can declare.
fn exercise(input: &[u8]) -> Result<Option<u64>, String> {
    let header = match Header::read(input) {
        Ok(h) => h,
        Err(e) => {
            let Some(total) = e.needs_more() else {
                return Ok(None);
            };
            if total <= input.len() as u64 || total > MOST_NEEDED {
                return Err(format!(
                    "asked for {total} bytes, holding {}: {e}",
                    input.len()
                ));
            }
            return Ok(Some(total));
        }
    };
    for f in header.frames() {
        let start = f.range.start as usize;
        let end = f.range.end as usize;
        if start >= input.len() {
            break;
        }
        let bytes = &input[start..end.min(input.len())];
        let split = header.split_frame(f.index, bytes);
        if end > input.len() && split.is_ok() {
            return Err(format!("split frame {} from a short slice", f.index));
        }
    }
    black_box(header.duration().as_f64());
    black_box(header.keyframe_count());
    black_box(header.track_by_id(0));
    let _ = black_box(video::open(&header));
    for k in 0..header.tracks().len() {
        let _ = black_box(audio::open(&header, k));
    }
    Ok(None)
}

type Pass = fn(&[u8]) -> Result<Option<u64>, String>;

/// One pass of `f` over `input`, measured: a panic, a broken contract or a
/// heap peak over the budget is a failure; a refusal is not.
fn measure(f: Pass, input: &[u8]) -> Result<Option<u64>, String> {
    let mut outcome = None;
    let peak = peak_heap_of(|| {
        outcome = Some(panic::catch_unwind(AssertUnwindSafe(|| {
            f(black_box(input))
        })));
    });
    let needed = match outcome {
        Some(Ok(r)) => r?,
        _ => return Err(format!("panicked on a {}-byte input", input.len())),
    };
    let limit = budget(input);
    if peak > limit {
        return Err(format!(
            "peaked at {peak} heap bytes on a {}-byte input (budget {limit})",
            input.len()
        ));
    }
    Ok(needed)
}

/// One input as a caller would treat it: when the reader asks for a longer
/// prefix, the input is zero-filled to that length (outside the measurement)
/// and read again. The reader may ask at most twice (the fixed part, then the
/// tables and the index).
fn check(f: Pass, input: &[u8]) -> Result<(), String> {
    let mut buf = input.to_vec();
    for round in 0..3 {
        match measure(f, &buf)? {
            None => return Ok(()),
            Some(_) if round == 2 => {
                return Err(format!(
                    "asked for more a third time, from a {}-byte input",
                    input.len()
                ));
            }
            Some(total) => buf.resize(total as usize, 0),
        }
    }
    Ok(())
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

fn run_random(f: Pass, seed: u64, n: usize) -> Result<(), String> {
    let mut rng = Rng(seed);
    for case in 0..n {
        let len = rng.below(2048);
        let mut input = rng.bytes(len);
        // Most random bytes fail at the magic, so half the cases wear a real
        // one and reach the fields behind it.
        if rng.below(2) == 0 && input.len() >= 4 {
            let magic: [&[u8; 4]; 4] = [b"BIKi", b"KB2f", b"KB2g", b"KB2i"];
            input[..4].copy_from_slice(magic[rng.below(4)]);
        }
        check(f, &input).map_err(|e| format!("random case {case} (seed {seed}): {e}"))?;
    }
    Ok(())
}

fn run_mutated(f: Pass, seed: u64, n: usize) -> Result<(), String> {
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
    Ok(())
}

#[test]
fn every_seed_movie_reads_and_splits_whole() {
    for (i, movie) in seeds().iter().enumerate() {
        let h = Header::read(movie).unwrap_or_else(|e| panic!("seed {i}: {e}"));
        assert_eq!(h.file_size(), movie.len() as u64, "seed {i}");
        for f in h.frames() {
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
fn random_bytes() {
    run_random(exercise, 0x5eed_0001, cases(8_192)).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn mutated_movies() {
    run_mutated(exercise, 0x5eed_0002, cases(16_384)).unwrap_or_else(|e| panic!("{e}"));
}

/// The most a valid header can declare, read whole within the budget: a
/// million frames, and 256 tracks with a packet each in every frame. Random
/// and mutated bytes never build these.
#[test]
fn the_largest_declared_sizes_stay_within_budget() {
    use guac_bink::fixtures::{AudioSpec, FrameSpec, Movie, TrackSpec};

    let mut million = Movie::new(Family::Bink2, b'g', 16, 16);
    million.frames = (0..MAX_FRAMES)
        .map(|i| FrameSpec::new(i == 0, vec![], vec![0; 4]))
        .collect();
    let bytes = million.build();
    let needed = Header::read(&bytes[..44]).unwrap_err().needs_more();
    assert_eq!(needed, Some(44 + 4 * (u64::from(MAX_FRAMES) + 1)));
    check(exercise, &bytes).unwrap_or_else(|e| panic!("a million frames: {e}"));

    let mut wide = Movie::new(Family::Bink2, b'i', 16, 16);
    for k in 0..MAX_TRACKS {
        wide = wide.track(TrackSpec::new(0x5000, 48_000, k, 8));
    }
    let packets = || {
        (0..MAX_TRACKS)
            .map(|_| Some(AudioSpec::new(8, vec![1; 4])))
            .collect()
    };
    let wide = wide
        .frame(FrameSpec::new(true, packets(), vec![0; 4]))
        .frame(FrameSpec::new(false, packets(), vec![0; 4]));
    let bytes = wide.build();
    let h = Header::read(&bytes).unwrap();
    assert_eq!(h.tracks().len(), 256);
    check(exercise, &bytes).unwrap_or_else(|e| panic!("256 tracks: {e}"));
}

// The harness checks itself against readers that misbehave on purpose, so a
// green run above means something.

fn panics(input: &[u8]) -> Result<Option<u64>, String> {
    let _ = black_box(&input[..input.len() + 1]);
    Ok(None)
}

fn greedy(input: &[u8]) -> Result<Option<u64>, String> {
    black_box(vec![0u8; input.len() * 2 + (1 << 16)]);
    Ok(None)
}

fn frugal(input: &[u8]) -> Result<Option<u64>, String> {
    black_box(input.to_vec());
    Ok(None)
}

/// Asks for one more byte every time, as a reader that never settles would.
fn insatiable(input: &[u8]) -> Result<Option<u64>, String> {
    Ok(Some(input.len() as u64 + 1))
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

use guac_bink::fixtures::{FrameSpec, Movie};
use guac_bink::video1::writer::{
    self as v1, Block, Coding, Dct, Picture, PlaneSpec, Refill, Residue, Run, RunBlock, Tile,
};

/// One pass over a whole Bink 1 movie: read it, open its decoder and decode
/// every frame in order, errors and all.
fn decode_movie(input: &[u8]) -> Result<Option<u64>, String> {
    let header = match Header::read(input) {
        Ok(h) => h,
        Err(e) => return Err(format!("the container writer's movie didn't read: {e}")),
    };
    let Ok(mut dec) = video::open(&header) else {
        return Ok(None);
    };
    for f in header.frames() {
        let bytes = &input[f.range.start as usize..f.range.end as usize];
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
    for (w, h, packets) in bink1_seeds() {
        let movie = bink1_movie(w, h, &packets);
        let header = Header::read(&movie).unwrap();
        let mut dec = video::open(&header).unwrap();
        for f in header.frames() {
            let bytes = &movie[f.range.start as usize..f.range.end as usize];
            let parts = header.split_frame(f.index, bytes).unwrap();
            dec.decode(parts.video(), f.keyframe)
                .unwrap_or_else(|e| panic!("{w}x{h} frame {}: {e}", f.index));
        }
        check(decode_movie, &movie).unwrap_or_else(|e| panic!("{w}x{h}: {e}"));
    }
}

#[test]
fn bink1_every_truncation_of_every_packet() {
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
}

#[test]
fn bink1_mutated_packets() {
    let seeds = bink1_seeds();
    let mut rng = Rng(0x5eed_0b1c);
    for case in 0..cases(4_096) {
        let which = rng.below(seeds.len());
        let (w, h, mut packets) = seeds[which].clone();
        for _ in 0..1 + rng.below(8) {
            let k = rng.below(packets.len());
            mutate(&mut rng, &mut packets[k]);
        }
        check(decode_movie, &bink1_movie(w, h, &packets))
            .unwrap_or_else(|e| panic!("mutated case {case} of seed {which}: {e}"));
    }
}

/// Random bytes as a whole packet, and a valid packet's tail replaced by
/// random bytes from a random point (which reaches deeper into the plane).
#[test]
fn bink1_random_packets() {
    let seeds = bink1_seeds();
    let mut rng = Rng(0x5eed_0b1d);
    for case in 0..cases(4_096) {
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
        let header = Header::read(&movie).unwrap();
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
