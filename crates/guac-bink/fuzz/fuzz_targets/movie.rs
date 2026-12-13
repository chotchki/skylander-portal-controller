#![no_main]

//! (e) A whole movie through the path guac-extract's `bink convert` takes
//! (`Source::new` and `Plan::run` in its `src/bink.rs`): the header from the
//! prefixes the reader asks for, the picture's decoder when it opens and one
//! for every track that opens (convert opens the one it was asked for), then every
//! frame in order: its range, its split, the video packet decoded with the
//! header's keyframe bit and each opened track's packet decoded. The first
//! refusal ends the pass, as it ends a convert; the outputs are dropped. The
//! input is the file (`common/input.rs`).
//!
//! Asserted: at most two asks, each past the prefix and inside the file;
//! every range inside the file; a decoded frame has the header's size; a
//! decode appends whole sample frames; a refusal names its frame where the
//! caller adds it; and the pass holds no more heap than the picture's bound,
//! each opened track's state and boxed decoder, the largest packet output any
//! opened track allows, the split's one entry a track and a little slack.

use std::mem::size_of;

use guac_bink::audio_dct::{Decoder, TrackParams};
use guac_bink::{AudioDecoder, Family, Header, audio, video, video1, video2};
use libfuzzer_sys::fuzz_target;

#[path = "../common/heap.rs"]
mod heap;
#[path = "../common/input.rs"]
mod input;

use heap::Span;

/// A boxed audio decoder's own size, before its first packet (audio.rs opens
/// one in a box; its tests hold opening under 2 KiB).
const OPEN_TRACK: usize = 2048;

fuzz_target!(|data: &[u8]| {
    let len = data.len() as u64;
    let mut prefix: &[u8] = &[];
    let mut asks = 0;
    let h = loop {
        match Header::read(prefix, len) {
            Ok(h) => break h,
            Err(e) => {
                let Some(total) = e.needs_more() else { return };
                asks += 1;
                assert!(asks <= 2, "a third ask, for {total}");
                assert!(
                    total > prefix.len() as u64 && total <= len,
                    "asked {total} of {len}"
                );
                prefix = &data[..total as usize];
            }
        }
    };
    let (width, height) = (h.width() as usize, h.height() as usize);
    let mut budget = match (h.family(), h.revision()) {
        (Family::Bink1, _) => video1::heap_bound(&h),
        // Revision `f`'s own bound, as the video2 target holds it (AW.296).
        (Family::Bink2, b'f') => video2::revf::heap_bound(width, height),
        (Family::Bink2, _) => video2::heap_bound(width, height),
    };
    let entry = size_of::<(usize, Box<dyn AudioDecoder>)>()
        + size_of::<Option<guac_bink::AudioPacket<'_>>>();
    budget += entry * h.tracks().len() + 4096;
    let mut packet = 0;
    for t in h.tracks() {
        if let Ok(p) = TrackParams::new(
            h.family(),
            h.revision(),
            t.sample_rate(),
            t.flags(),
            t.largest_decoded_packet(),
        ) {
            budget += Decoder::state_bytes(&p) + OPEN_TRACK;
            packet =
                packet.max(2 * (t.largest_decoded_packet() as usize + p.block_bytes() as usize));
        }
    }
    budget += packet;

    let span = Span::start();
    let mut picture = video::open(&h).ok();
    let mut tracks: Vec<(usize, Box<dyn AudioDecoder>)> = Vec::with_capacity(h.tracks().len());
    for k in 0..h.tracks().len() {
        if let Ok(d) = audio::open(&h, k) {
            tracks.push((k, d));
        }
    }
    'frames: for i in 0..h.frame_count() {
        let range = match h.frame_range(i) {
            Ok(r) => r,
            Err(e) => {
                assert_eq!(e.frame(), Some(i), "{e}");
                break;
            }
        };
        assert!(range.end <= len, "frame {i}: {range:?} of {len}");
        let bytes = &data[range.start as usize..range.end as usize];
        let parts = match h.split_frame(i, bytes) {
            Ok(p) => p,
            Err(e) => {
                assert_eq!(e.frame(), Some(i), "{e}");
                break;
            }
        };
        if let Some(d) = picture.as_mut() {
            match d.decode(parts.video(), h.is_keyframe(i) == Some(true)) {
                Ok(f) => assert_eq!((f.width(), f.height()), (width, height), "frame {i}"),
                Err(e) => {
                    assert_eq!(e.frame(), None, "the caller adds the frame: {e}");
                    break;
                }
            }
        }
        for (k, d) in &mut tracks {
            let Some(p) = parts.audio(*k) else { continue };
            let mut out = Vec::new();
            match d.decode(&p, &mut out) {
                Ok(n) => assert!(
                    n == out.len() && n % usize::from(d.channels()) == 0,
                    "{n} samples"
                ),
                Err(_) => break 'frames,
            }
        }
    }
    let seen = span.end();
    assert!(
        seen.peak <= budget,
        "{} heap bytes past {budget}",
        seen.peak
    );
});
