//! Placing a track's sound after a seek, over every Bink file on the discs
//! (AW.183): at each keyframe, each track's start sample read from the
//! frames' audio parts alone (`Header::split_audio` on the prefixes it asks
//! for) equals the sum of `⌊decoded / (2·C)⌋` over `split_frame`'s packets
//! of the frames before it (audio.md sections 1 and 8), and no prefix runs
//! into a frame's video. And the sound itself after a seek (AW.174): primed
//! by audio.md section 8's After a seek, every sample from the packet
//! holding the keyframe's sample on equals the continuous decode's.
//!
//! `#[ignore]`d: they read the dumps (`GUAC_DUMP_DIRS`, colon-separated, from
//! the process env or `.env.dev`), in place, the first one frame at a time.
//! Run with `--profile disc`. The second takes `GUAC_BINK_JOBS` (files at
//! once, default 3) and `GUAC_BINK_ONLY` (the files whose path holds it).
//! Nothing is written.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use guac_bink::harness::{BinkFile, bink_files, dev_env};
use guac_bink::{AudioPacket, Header, audio};

/// Reads exactly `n` bytes of `f` from `at` into `buf`; a short read fails
/// the test, since the index put every frame inside the file.
fn read_at(f: &mut File, at: u64, n: usize, buf: &mut Vec<u8>) {
    buf.clear();
    f.seek(SeekFrom::Start(at)).unwrap();
    f.take(n as u64).read_to_end(buf).unwrap();
    assert_eq!(buf.len(), n, "a short read at {at}");
}

#[derive(Debug, Default)]
struct Tally {
    files: u64,
    tracks: u64,
    frames: u64,
    seeks: u64,
    asks: u64,
    audio_bytes: u64,
    frame_bytes: u64,
    /// How far a track's start after a seek past frame 0 runs ahead of the
    /// frame's own time, in ms, least and most (audio.md section 1: the sound
    /// is stored ahead of the picture).
    lead_ms: Option<(i128, i128)>,
}

#[test]
#[ignore = "reads every Bink file under GUAC_DUMP_DIRS"]
fn every_seek_on_the_discs_places_sound_from_audio_parts_alone() {
    let dirs = dev_env("GUAC_DUMP_DIRS").expect(
        "GUAC_DUMP_DIRS is unset (process env or .env.dev): name the folder(s) holding the disc \
         dumps, colon-separated",
    );
    let mut files = Vec::new();
    for dir in dirs.to_string_lossy().split(':').filter(|d| !d.is_empty()) {
        let dir = PathBuf::from(dir);
        files.extend(bink_files(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())));
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));

    let mut t = Tally::default();
    let (mut whole, mut prefix) = (Vec::new(), Vec::new());
    for file in &files {
        let name = file.path.display().to_string();
        let mut f = File::open(&file.path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let len = f.metadata().unwrap().len();
        let mut head = Vec::new();
        let h = loop {
            match Header::read(&head, len) {
                Ok(h) => break h,
                Err(e) => {
                    let total = e.needs_more().unwrap_or_else(|| panic!("{name}: {e}"));
                    read_at(&mut f, 0, total as usize, &mut head);
                }
            }
        };
        t.files += 1;
        t.tracks += h.tracks().len() as u64;
        let channels: Vec<u16> = h.tracks().iter().map(|t| t.channels()).collect();
        let (mut by_prefix, mut by_split) =
            (vec![0u64; channels.len()], vec![0u64; channels.len()]);
        for i in 0..h.frame_count() {
            if h.is_keyframe(i) == Some(true) {
                assert_eq!(by_prefix, by_split, "{name}: the seek to frame {i}");
                t.seeks += 1;
                let (num, den) = h.rate();
                for (k, tr) in h.tracks().iter().enumerate().filter(|_| i > 0) {
                    let rate = i128::from(tr.sample_rate());
                    let at = i128::from(i) * i128::from(den) * rate / i128::from(num);
                    let ms = (i128::from(by_prefix[k]) - at) * 1000 / rate;
                    let (lo, hi) = t.lead_ms.unwrap_or((ms, ms));
                    t.lead_ms = Some((lo.min(ms), hi.max(ms)));
                }
            }
            let r = h.frame_range(i).unwrap_or_else(|e| panic!("{name}: {e}"));
            let frame_len = (r.end - r.start) as usize;

            // The caller placing sound: the length words to start, then
            // each prefix asked for.
            let mut have = (4 * channels.len()).min(frame_len);
            let audio = loop {
                read_at(&mut f, r.start, have, &mut prefix);
                match h.split_audio(i, &prefix) {
                    Ok(a) => break a,
                    Err(e) => {
                        let total = e
                            .needs_more_of_frame()
                            .unwrap_or_else(|| panic!("{name}: {e}"));
                        assert!(
                            total as usize > have && total as usize <= frame_len,
                            "{name}: {e}"
                        );
                        have = total as usize;
                        t.asks += 1;
                    }
                }
            };
            for (k, &c) in channels.iter().enumerate() {
                by_prefix[k] += audio
                    .audio(k)
                    .map_or(0, |p| u64::from(p.samples_per_channel(c)));
            }
            let video_at = audio.video_at();

            // The whole frame, as a decode reads it.
            read_at(&mut f, r.start, frame_len, &mut whole);
            let parts = h
                .split_frame(i, &whole)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(
                have,
                frame_len - parts.video().len(),
                "{name} frame {i}: read past its audio"
            );
            assert_eq!(video_at, have, "{name} frame {i}");
            for (k, &c) in channels.iter().enumerate() {
                by_split[k] += parts
                    .audio(k)
                    .map_or(0, |p| u64::from(p.samples_per_channel(c)));
            }
            t.frames += 1;
            t.audio_bytes += have as u64;
            t.frame_bytes += frame_len as u64;
        }
        assert_eq!(by_prefix, by_split, "{name}: the end");
    }
    println!("{t:?}");
    assert_eq!(
        (t.files, t.frames),
        (495, 569_841),
        "the discs AW.7 counted"
    );
}

/// What [`every_seek_plays_the_continuous_decode_from_the_primed_packet`]
/// compared, summed over the files.
#[derive(Debug, Default)]
struct Primed {
    files: u64,
    files_with_sound: u64,
    tracks: u64,
    /// Keyframes past frame 0 in files with sound.
    keyframes: u64,
    /// (track, keyframe) seeks primed and compared.
    seeks: u64,
    /// Of those, the ones whose packet `m` is the track's first: nothing to
    /// prime, the reset's flag alone.
    unprimed: u64,
    /// Seeks at or past the track's end: nothing plays (audio.md, After a
    /// seek).
    past_end: u64,
    /// Samples a channel compared from packet `m`'s first on, and from the
    /// keyframe's own sample `s_f` on.
    from_m: u64,
    from_sf: u64,
    /// Values (every channel) whose bits differ, and the largest difference.
    unequal: u64,
    largest: f64,
    /// The first differing value: file, track, keyframe, sample, ours,
    /// continuous.
    first: Option<String>,
}

impl Primed {
    fn add(&mut self, t: Primed) {
        for (a, b) in [
            (&mut self.files, t.files),
            (&mut self.files_with_sound, t.files_with_sound),
            (&mut self.tracks, t.tracks),
            (&mut self.keyframes, t.keyframes),
            (&mut self.seeks, t.seeks),
            (&mut self.unprimed, t.unprimed),
            (&mut self.past_end, t.past_end),
            (&mut self.from_m, t.from_m),
            (&mut self.from_sf, t.from_sf),
            (&mut self.unequal, t.unequal),
        ] {
            *a += b;
        }
        self.largest = self.largest.max(t.largest);
        if self.first.is_none() {
            self.first = t.first;
        }
    }
}

/// One file: each track decoded continuously, then for every keyframe past
/// frame 0 the same decoder reset and primed by audio.md section 8's rule
/// (the packet `m` holding `s_f = ⌊f · rate · den / num⌋` is the last whose
/// first sample on the clock is at most `s_f`; the packet before it decoded
/// and thrown away), then decoded from `m` to the track's end, every value
/// compared with the continuous decode's.
fn primed_file(file: &BinkFile, t: &mut Primed) {
    let name = file.path.display().to_string();
    let bytes = std::fs::read(&file.path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let h = Header::read(&bytes, bytes.len() as u64).unwrap_or_else(|e| panic!("{name}: {e}"));
    t.files += 1;
    if h.tracks().is_empty() {
        return;
    }
    t.files_with_sound += 1;
    let keys: Vec<u32> = (1..h.frame_count())
        .filter(|&i| h.is_keyframe(i) == Some(true))
        .collect();
    t.keyframes += keys.len() as u64;
    let frames: Vec<_> = (0..h.frame_count())
        .map(|i| {
            let r = h.frame_range(i).unwrap_or_else(|e| panic!("{name}: {e}"));
            h.split_frame(i, &bytes[r.start as usize..r.end as usize])
                .unwrap_or_else(|e| panic!("{name}: {e}"))
        })
        .collect();
    let (num, den) = h.rate();
    for (k, tr) in h.tracks().iter().enumerate() {
        t.tracks += 1;
        let c = usize::from(tr.channels());
        let packets: Vec<AudioPacket<'_>> = frames.iter().filter_map(|p| p.audio(k)).collect();
        let mut d = audio::open(&h, k).unwrap_or_else(|e| panic!("{name} track {k}: {e}"));
        let (mut whole, mut clock, mut at) = (Vec::new(), Vec::new(), Vec::new());
        let mut stated = 0u64;
        for p in &packets {
            clock.push(stated);
            at.push(whole.len() / c);
            stated += u64::from(p.samples_per_channel(tr.channels()));
            d.decode(p, &mut whole)
                .unwrap_or_else(|e| panic!("{name} track {k}: {e}"));
        }
        let end = h.track_length(tr).min(u128::from(stated));
        let mut out = Vec::new();
        for &f in &keys {
            let sf =
                u128::from(f) * u128::from(den) * u128::from(tr.sample_rate()) / u128::from(num);
            if sf >= end {
                t.past_end += 1;
                continue;
            }
            let sf = sf as u64;
            let m = clock
                .iter()
                .rposition(|&s| s <= sf)
                .expect("packet 0 starts at 0");
            // Whole blocks put each packet on the clock: every packet on the
            // discs but a track's last states its blocks (audio.md section 1).
            assert_eq!(at[m] as u64, clock[m], "{name} track {k} packet {m}");
            t.seeks += 1;
            d.reset();
            if m == 0 {
                t.unprimed += 1;
            } else {
                out.clear();
                d.decode(&packets[m - 1], &mut out)
                    .unwrap_or_else(|e| panic!("{name} track {k}: {e}"));
            }
            let mut pos = at[m] * c;
            for p in &packets[m..] {
                out.clear();
                d.decode(p, &mut out)
                    .unwrap_or_else(|e| panic!("{name} track {k}: {e}"));
                for (n, (a, b)) in out.iter().zip(&whole[pos..]).enumerate() {
                    if a.to_bits() != b.to_bits() {
                        t.unequal += 1;
                        t.largest = t.largest.max(f64::from((a - b).abs()));
                        t.first.get_or_insert_with(|| {
                            format!(
                                "{name} track {k} keyframe {f}: sample {} channel {}, {a} against {b}",
                                (pos + n) / c,
                                (pos + n) % c
                            )
                        });
                    }
                }
                pos += out.len();
            }
            assert_eq!(pos, whole.len(), "{name} track {k} keyframe {f}");
            t.from_m += (whole.len() / c - at[m]) as u64;
            t.from_sf += (whole.len() / c) as u64 - sf;
        }
    }
}

/// AW.174, audio.md section 8's After a seek on the discs: at every keyframe
/// past frame 0 of every file with sound, each track primed by the page's
/// rule gives, from the packet holding the keyframe's sample on, the
/// continuous decode's values bit for bit, so every sample from `s_f` on
/// is one too.
#[test]
#[ignore = "decodes every audio track under GUAC_DUMP_DIRS from each keyframe"]
fn every_seek_plays_the_continuous_decode_from_the_primed_packet() {
    let dirs = dev_env("GUAC_DUMP_DIRS").expect(
        "GUAC_DUMP_DIRS is unset (process env or .env.dev): name the folder(s) holding the disc \
         dumps, colon-separated",
    );
    let only = std::env::var("GUAC_BINK_ONLY").unwrap_or_default();
    let mut files = Vec::new();
    for dir in dirs.to_string_lossy().split(':').filter(|d| !d.is_empty()) {
        let dir = PathBuf::from(dir);
        files.extend(bink_files(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())));
    }
    files.retain(|f| f.path.to_string_lossy().contains(&only));
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let jobs = std::env::var("GUAC_BINK_JOBS")
        .ok()
        .and_then(|j| j.parse().ok())
        .unwrap_or(3usize)
        .max(1);
    let start = Instant::now();
    let next = AtomicUsize::new(0);
    let total = Mutex::new(Primed::default());
    std::thread::scope(|s| {
        for _ in 0..jobs {
            s.spawn(|| {
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut t = Primed::default();
                    primed_file(file, &mut t);
                    total.lock().unwrap().add(t);
                }
            });
        }
    });
    let t = total.into_inner().unwrap();
    println!(
        "{t:?}, {jobs} files at a time, {:.1} s wall",
        start.elapsed().as_secs_f64()
    );
    assert_eq!(t.unequal, 0, "first: {:?}", t.first);
    if only.is_empty() {
        assert_eq!(t.files, 495, "the discs AW.7 counted");
    }
}
