#![no_main]

//! (b) Bink Audio: a header built from the input's track fields (any of the
//! four headers the container reads), its track through `audio::open`, then
//! the input cut into packets by their own lengths and decoded to the end,
//! a packet's `ctl` bit 0 resetting the decoder first, as a seek does
//! (`common/input.rs` has the layout).
//!
//! Asserted, from audio.rs's and audio_dct's docs and audio.md sections 1, 8
//! and 9: `open` refuses exactly what the track's parameters refuse, and a
//! track past the last; a decode appends whole blocks and moves the track's
//! clock by `decoded / (2·C)`, rounded down; a refused packet leaves `out`
//! and the clock as they were, and leaves the decoder so a second one that
//! never saw it decodes every later packet to the same bits; a decode holds
//! at most the decoder's state and twice the track's largest packet plus a
//! block.

use guac_bink::audio_dct::{Decoder, TrackParams};
use guac_bink::{AudioPacket, Header, audio};
use libfuzzer_sys::fuzz_target;

#[path = "../common/heap.rs"]
mod heap;
#[path = "../common/input.rs"]
mod input;

use heap::Span;

fuzz_target!(|data: &[u8]| {
    let input = input::Audio::read(data);
    let track = input::TrackEntry {
        flags: input.flags,
        rate: input.rate,
        id: 0,
        largest: input.largest,
    };
    let file = input::header(input.magic, 16, 16, 0, &[track]);
    let h = Header::read(&file, file.len() as u64).expect("the built header reads");
    assert!(audio::open(&h, 1).is_err(), "opened a track past the last");

    let params = TrackParams::new(
        h.family(),
        h.revision(),
        u32::from(input.rate),
        input.flags,
        input.largest,
    );
    let (p, mut a) = match (params, audio::open(&h, 0)) {
        (Ok(p), Ok(a)) => (p, a),
        (Err(want), Err(got)) => return assert_eq!(got, want),
        (Ok(_), Err(e)) => panic!("open refused what the track's parameters take: {e}"),
        (Err(e), Ok(_)) => panic!("open took what the track's parameters refuse: {e}"),
    };
    let mut b = audio::open(&h, 0).expect("a second open of the same track");
    let channels = usize::from(a.channels());
    assert_eq!(channels, p.channels());
    let block = p.block_len() * channels;
    let bound = Decoder::state_bytes(&p) + 2 * (input.largest as usize + p.block_bytes() as usize);

    for (ctl, bytes) in input.packets {
        if ctl & 1 == 1 {
            a.reset();
            b.reset();
            assert_eq!(a.stated_samples(), 0);
        }
        let Some(packet) = AudioPacket::new(bytes) else {
            continue;
        };
        let before = a.stated_samples();
        let mut out = vec![0.25f32];
        let span = Span::start();
        let got = a.decode(&packet, &mut out);
        let seen = span.end();
        assert!(seen.peak <= bound, "{} heap bytes past {bound}", seen.peak);
        match got {
            Ok(n) => {
                assert_eq!(out.len(), 1 + n);
                assert_eq!(n % block, 0, "{n} samples, blocks of {block}");
                let step = u64::from(packet.samples_per_channel(a.channels()));
                assert_eq!(a.stated_samples(), before + step);
                let mut again = Vec::new();
                b.decode(&packet, &mut again)
                    .expect("refused by a decoder that never saw the refusals");
                assert!(
                    again
                        .iter()
                        .map(|s| s.to_bits())
                        .eq(out[1..].iter().map(|s| s.to_bits())),
                    "a refused packet changed what came after it"
                );
                let mut pcm = Vec::new();
                audio::to_i16(&out[1..], &mut pcm);
            }
            Err(_) => {
                assert_eq!(out, [0.25], "a refused packet appended samples");
                assert_eq!(a.stated_samples(), before);
            }
        }
    }
});
