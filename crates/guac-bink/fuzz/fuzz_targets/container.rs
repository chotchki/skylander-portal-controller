#![no_main]

//! (a) The container: `Header::read` driven as a caller holding a prefix of
//! the file drives it, then every frame's range and its split into one audio
//! packet a track and the video packet (`common/input.rs` has the layout).
//! The file is the bytes held, then `pad` bytes the target never holds,
//! which read as zeros when the reader asks for them and are never split.
//!
//! Asserted, from container.rs's docs and container.md: an ask lies past the
//! prefix held and inside the file, at most twice; a refusal allocates
//! nothing; the header read takes at most the prefix's length in heap and a
//! longer prefix reads the same; frame 0 is a keyframe; every range lies
//! inside the file and under `longest_frame`, and once one is cut off every
//! later one is; a split covers its frame exactly, refuses a byte more or
//! less naming the frame, and holds one entry a track.

use std::mem::size_of;

use guac_bink::{AudioPacket, FrameEntry, Header, Kind};
use libfuzzer_sys::fuzz_target;

#[path = "../common/heap.rs"]
mod heap;
#[path = "../common/input.rs"]
mod input;

use heap::Span;

fuzz_target!(|data: &[u8]| {
    let input = input::Container::read(data);
    let held = input.held;
    let len = held.len() as u64 + u64::from(input.pad);
    // The file's first `n` bytes (n <= len, and asks are under 4.2 MB).
    let prefix = |n: u64| {
        let mut p = held[..(n as usize).min(held.len())].to_vec();
        p.resize(n as usize, 0);
        p
    };

    let mut have = u64::from(input.first).min(len);
    let mut asks = 0;
    let read = loop {
        let bytes = prefix(have);
        let span = Span::start();
        let read = Header::read(&bytes, len);
        let seen = span.end();
        match read {
            Err(e) => {
                assert_eq!(seen.peak, 0, "allocated, then answered {e}");
                let Some(total) = e.needs_more() else {
                    break Err(e);
                };
                asks += 1;
                assert!(asks <= 2, "a third ask, for {total}");
                assert!(
                    total > have && total <= len,
                    "asked {total} holding {have} of {len}"
                );
                have = total;
            }
            Ok(h) => {
                assert!(
                    seen.peak as u64 <= have,
                    "{} heap bytes for a {have}-byte prefix",
                    seen.peak
                );
                break Ok(h);
            }
        }
    };
    // Bytes past what the reader needs are ignored.
    let longer = have.max(held.len() as u64).min(len);
    assert_eq!(
        Header::read(&prefix(longer), len),
        read,
        "with {longer} bytes, not {have}"
    );
    let Ok(h) = read else { return };

    assert_eq!(h.file_len(), len);
    assert_eq!(h.is_keyframe(0), Some(true));
    assert!(h.keyframe_count() >= 1);
    let count = h.frame_count();
    assert_eq!(h.is_keyframe(count), None);
    assert!(matches!(
        h.frame_range(count).unwrap_err().kind(),
        Kind::OutOfRange { .. }
    ));
    for (k, t) in h.tracks().iter().enumerate() {
        let (at, found) = h.track_by_id(t.id()).expect("a track found by its own id");
        assert!(at <= k && found.id() == t.id());
        assert!(matches!(t.channels(), 1 | 2));
        let _ = h.track_length(t);
    }
    let _ = (h.duration(), h.frame_seconds(count));

    let entry = size_of::<Option<AudioPacket<'_>>>();
    let mut cut = false;
    for i in 0..count {
        let range = match h.frame_range(i) {
            Ok(r) => r,
            Err(e) => {
                assert_eq!((e.kind(), e.frame()), (&Kind::Truncated, Some(i)), "{e}");
                cut = true;
                continue;
            }
        };
        assert!(!cut, "frame {i} whole after a cut-off frame");
        assert!(
            range.start < range.end && range.end <= len,
            "frame {i}: {range:?} of {len}"
        );
        assert!(
            range.end - range.start <= h.longest_frame(),
            "frame {i} past longest_frame"
        );
        let keyframe = h.is_keyframe(i) == Some(true);
        assert_eq!(
            h.frame(i),
            Ok(FrameEntry {
                index: i,
                range: range.clone(),
                keyframe
            })
        );
        if range.end > held.len() as u64 {
            continue;
        }
        let (start, end) = (range.start as usize, range.end as usize);
        let frame = &held[start..end];
        let span = Span::start();
        let split = h.split_frame(i, frame);
        let seen = span.end();
        match split {
            Ok(parts) => {
                assert!(
                    seen.peak <= entry * h.tracks().len(),
                    "{} heap bytes",
                    seen.peak
                );
                assert_eq!(parts.audio_packets().len(), h.tracks().len());
                let audio: usize = parts
                    .audio_packets()
                    .iter()
                    .map(|p| 4 + p.map_or(0, |p| p.bytes().len()))
                    .sum();
                assert!(
                    parts
                        .audio_packets()
                        .iter()
                        .flatten()
                        .all(|p| p.bytes().len() >= 4)
                );
                assert_eq!(audio + parts.video().len(), frame.len(), "frame {i}");
                assert_eq!(parts.video(), &frame[audio..]);
            }
            Err(e) => {
                assert_eq!(seen.peak, 0, "allocated, then refused frame {i}: {e}");
                assert_eq!(e.frame(), Some(i), "{e}");
            }
        }
        let short = h.split_frame(i, &frame[..frame.len() - 1]).unwrap_err();
        assert_eq!((short.kind(), short.frame()), (&Kind::Truncated, Some(i)));
        if end < held.len() {
            let long = h.split_frame(i, &held[start..end + 1]).unwrap_err();
            assert!(matches!(long.kind(), Kind::Inconsistent(_)) && long.frame() == Some(i));
        }
    }
});
