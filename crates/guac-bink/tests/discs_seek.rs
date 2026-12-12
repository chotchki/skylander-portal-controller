//! Placing a track's sound after a seek, over every Bink file on the discs
//! (AW.183): at each keyframe, each track's start sample read from the
//! frames' audio parts alone (`Header::split_audio` on the prefixes it asks
//! for) equals the sum of `⌊decoded / (2·C)⌋` over `split_frame`'s packets
//! of the frames before it (audio.md sections 1 and 8), and no prefix runs
//! into a frame's video.
//!
//! `#[ignore]`d: it reads the dumps (`GUAC_DUMP_DIRS`, colon-separated, from
//! the process env or `.env.dev`), in place, one frame at a time. Run with
//! `--profile disc`. Nothing is written.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use guac_bink::Header;
use guac_bink::harness::{bink_files, dev_env};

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
