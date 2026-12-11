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
use guac_bink::{Header, audio, video};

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

/// Peak heap this thread held above where it started, while `f` ran.
fn peak_heap_of(f: impl FnOnce()) -> usize {
    let start = LIVE.with(Cell::get);
    PEAK.with(|peak| peak.set(start));
    f();
    (PEAK.with(Cell::get) - start).max(0) as usize
}

/// The most the reader may hold for an input of `len` bytes: the track list
/// and the index lie inside the prefix, so together they are under `len`
/// (12 bytes a track on disk and in memory, 4 a frame); a split holds one
/// 24-byte entry a declared track, at most 256 of them.
fn budget(len: usize) -> usize {
    len + 24 * MAX_TRACKS as usize + 1024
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
    let limit = budget(input.len());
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
    use guac_bink::Family;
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

// ---- Bink 2 video, revisions g and i (AW.11, AW.12; AW.18's registration) ----

mod video2 {
    use super::*;
    use guac_bink::Family;
    use guac_bink::container::MAX_DIMENSION;
    use guac_bink::fixtures::{FrameSpec, Movie};
    use guac_bink::video2::writer::{self, FrameSpec as Frame2, MbSpec, PlaneSpec, Vectors};
    use guac_bink::video2::{Decoder, heap_bound};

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
        /// is rebuilt, so the frames after it still line up.
        fn movie(&self, replace: Option<(usize, &[u8])>) -> Vec<u8> {
            let mut m = Movie::new(Family::Bink2, self.rev, self.w, self.h).video_flags(self.vf);
            for (i, (p, key)) in self.packets.iter().enumerate() {
                let p = match replace {
                    Some((f, q)) if f == i => q.to_vec(),
                    _ => p.clone(),
                };
                m = m.frame(FrameSpec::new(*key, vec![], p));
            }
            m.build()
        }

        fn decoder(&self) -> Decoder {
            Decoder::new(self.rev, self.w, self.h, self.vf).unwrap()
        }
    }

    fn seeds() -> Vec<Vec<u8>> {
        seed_parts().iter().map(|s| s.movie(None)).collect()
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
    #[derive(Default)]
    struct Tally {
        inter: usize,
        inter_ok: usize,
    }

    /// One caller's pass: the header, the decoder, every frame the input
    /// holds whole, decoded in order. Refusals are fine; a panic or a heap
    /// past the input plus the declared picture's bound is not.
    fn decode_all(input: &[u8]) -> Result<Tally, String> {
        let mut t = Tally::default();
        let Ok(header) = Header::read(input) else {
            return Ok(t);
        };
        let Ok(mut d) = video::open(&header) else {
            return Ok(t);
        };
        for f in header.frames() {
            let (start, end) = (f.range.start as usize, f.range.end as usize);
            if end > input.len() {
                break;
            }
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
        let bound = match Header::read(input) {
            Ok(h) => heap_bound(h.width() as usize, h.height() as usize),
            Err(_) => 0,
        };
        let limit = budget(input.len()) + bound;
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
            let h = Header::read(movie).unwrap();
            let mut d = video::open(&h).unwrap();
            for f in h.frames() {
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
        for (i, movie) in seeds().iter().enumerate() {
            let h = Header::read(movie).unwrap();
            for f in h.frames() {
                let (s, e) = (f.range.start as usize, f.range.end as usize);
                for cut in s..e {
                    let mut short = movie[..cut].to_vec();
                    short.extend(std::iter::repeat_n(0, e - cut));
                    short.extend_from_slice(&movie[e..]);
                    check(&short).unwrap_or_else(|e| panic!("seed {i} cut at {cut}: {e}"));
                }
            }
        }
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
    /// sections 5 and 17): through the container with the heap bound, and
    /// directly. The cut frame is refused or decodes to the whole packet's
    /// frame; the frame after it then decodes as if the cut frame had never
    /// come (refused) or had come whole (decoded), since a refused frame
    /// keeps the reference. Across the cuts each of the four refusals a
    /// short packet can meet (its header words, a macroblock, a slice start,
    /// an edge map) happens at least once.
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
        for field in ["packet header", "macroblock", "slice start", "edge map"] {
            assert!(
                seen.contains_key(field),
                "no cut refused at the {field}: {seen:?}"
            );
        }
    }

    #[test]
    fn mutated_movies() {
        let seeds = seeds();
        let mut rng = Rng(0x5eed_0b02);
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
            check(&input).unwrap_or_else(|e| panic!("case {case} of seed {which}: {e}"));
        }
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
            let header = Header::read(&movie).unwrap();
            let mut d = video::open(&header).unwrap();
            for f in header.frames() {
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
