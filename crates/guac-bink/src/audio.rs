//! The audio decoders' seam: one trait, [`open`] for a header's track and
//! [`to_i16`] for 16-bit output. The one decoder is Bink Audio's DCT variant
//! ([`crate::audio_dct`], AW.9); `open` refuses what audio.md refuses, each by
//! name (RDFT, an unknown flag bit, a rate of 0, a revision without the page's
//! bitstream).

use crate::container::{AudioPacket, Header};
use crate::error::{Error, Kind, Layer};

/// A decoder carries its overlap from one packet to the next, so a track's
/// packets go in file order.
pub trait AudioDecoder: Send {
    /// Decodes one packet (what [`crate::container::FrameParts::audio`] gives)
    /// and appends its samples to `out`, channels interleaved, in the reference
    /// decoder's float scale. Answers how many it appended (all channels).
    fn decode(&mut self, packet: &AudioPacket<'_>, out: &mut Vec<f32>) -> Result<usize, Error>;

    fn channels(&self) -> u16;

    /// Hz.
    fn sample_rate(&self) -> u32;

    /// After a seek or any other jump in the packet sequence: the next packet
    /// starts afresh, with no overlap from the last one decoded.
    fn reset(&mut self);

    /// Samples a channel the packets decoded since open or the last reset
    /// state they hold. Output comes in whole blocks and can run past this at
    /// a track's end; a player that stops where the track says trims to it.
    fn stated_samples(&self) -> u64;
}

/// The decoder for track `track` (its position in [`Header::tracks`]; find one
/// by id with [`Header::track_by_id`]).
pub fn open(header: &Header, track: usize) -> Result<Box<dyn AudioDecoder>, Error> {
    let Some(t) = header.tracks().get(track) else {
        return Err(Error::new(
            Layer::Audio,
            "track",
            Kind::OutOfRange {
                value: track as i64,
                min: 0,
                max: header.tracks().len() as i64 - 1,
            },
        ));
    };
    let params = crate::audio_dct::TrackParams::new(
        header.family(),
        header.revision(),
        t.sample_rate(),
        t.flags(),
        t.largest_decoded_packet(),
    )?;
    Ok(Box::new(crate::audio_dct::Decoder::new(params)))
}

/// Appends `samples` to `out` as 16-bit by audio.md's rule (section 7, 16-bit
/// output): times 32,768, rounded to the nearest with ties to even, clamped to
/// -32,768..=32,767, after the crossfade. NaN, which the page shows can't
/// arise, becomes 0. Neither reference pins 16-bit down (FFmpeg's depends on
/// its resampler, RAD rounds before its crossfade), so the disc tests compare
/// floats.
pub fn to_i16(samples: &[f32], out: &mut Vec<i16>) {
    out.reserve(samples.len());
    out.extend(samples.iter().map(|&s| sample_to_i16(s)));
}

/// One sample by [`to_i16`]'s rule.
pub fn sample_to_i16(s: f32) -> i16 {
    // A float-to-int `as` saturates at the type's bounds and maps NaN to 0,
    // which is the clamp.
    (s * 32_768.0).round_ties_even() as i16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{FrameSpec, Movie, TrackSpec};

    fn header() -> Header {
        let bytes = Movie::new(crate::error::Family::Bink2, b'g', 16, 16)
            .track(TrackSpec::new(0x5000, 48_000, 3, 8))
            .track(TrackSpec::new(0x4000, 48_000, 4, 8))
            .frame(FrameSpec::new(true, vec![], vec![0; 4]))
            .build();
        Header::read(&bytes).unwrap()
    }

    #[test]
    fn an_rdft_track_is_refused_by_name() {
        let Err(e) = open(&header(), 1) else {
            panic!("opened an RDFT track")
        };
        assert_eq!(e.kind(), &Kind::Unsupported("RDFT audio"));
        assert_eq!(e.layer(), Layer::Audio);
    }

    #[test]
    fn a_dct_track_opens_with_its_rate_and_channels() {
        let d = open(&header(), 0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            (d.channels(), d.sample_rate(), d.stated_samples()),
            (1, 48_000, 0)
        );
        for (family, rev) in [
            (crate::error::Family::Bink1, b'i'),
            (crate::error::Family::Bink2, b'f'),
            (crate::error::Family::Bink2, b'i'),
        ] {
            let bytes = Movie::new(family, rev, 16, 16)
                .track(TrackSpec::new(0x7000, 32_000, 0, 8))
                .frame(FrameSpec::new(true, vec![], vec![0; 4]))
                .build();
            let d = open(&Header::read(&bytes).unwrap(), 0)
                .unwrap_or_else(|e| panic!("{family} {}: {e}", rev as char));
            assert_eq!((d.channels(), d.sample_rate()), (2, 32_000));
        }
    }

    #[test]
    fn an_unknown_flag_bit_and_a_zero_rate_are_refused_by_name_through_open() {
        let bytes = Movie::new(crate::error::Family::Bink2, b'g', 16, 16)
            .track(TrackSpec::new(0x5800, 48_000, 0, 8))
            .track(TrackSpec::new(0x5000, 0, 1, 8))
            .frame(FrameSpec::new(true, vec![], vec![0; 4]))
            .build();
        let h = Header::read(&bytes).unwrap();
        let Err(e) = open(&h, 0) else {
            panic!("opened a track with flag 0x0800")
        };
        assert_eq!(
            (e.field(), e.kind()),
            (
                "track flags",
                &Kind::Unsupported("a track flag bit outside 0x7000")
            )
        );
        let Err(e) = open(&h, 1) else {
            panic!("opened a track at 0 Hz")
        };
        assert_eq!(e.field(), "sample rate");
        assert!(matches!(e.kind(), Kind::OutOfRange { value: 0, .. }), "{e}");
    }

    #[test]
    fn open_bounds_a_packet_by_its_own_tracks_header_word() {
        use crate::audio_dct::{TrackParams, writer};
        // Two 48 kHz mono tracks: track 0's word allows one block (3,840
        // bytes of 16-bit PCM), track 1's four.
        let bytes = Movie::new(crate::error::Family::Bink2, b'g', 16, 16)
            .track(TrackSpec::new(0x5000, 48_000, 0, 3_840))
            .track(TrackSpec::new(0x5000, 48_000, 1, 4 * 3_840))
            .frame(FrameSpec::new(true, vec![], vec![0; 4]))
            .build();
        let h = Header::read(&bytes).unwrap();
        let p = TrackParams::new(crate::error::Family::Bink2, b'g', 48_000, 0x5000, 0).unwrap();
        // Two silent blocks stated as two: nothing but the header's word can
        // refuse it (audio.md section 9).
        let silent = [writer::silent_block(&p), writer::silent_block(&p)];
        let bytes = writer::packet(writer::decoded_for(&p, 2), &silent);
        let pkt = AudioPacket::new(&bytes).unwrap();
        let mut out = vec![0.5f32];
        let e = open(&h, 0)
            .unwrap()
            .decode(&pkt, &mut out)
            .expect_err("decoded past track 0's header word");
        assert_eq!(
            (e.field(), e.kind()),
            (
                "decoded size",
                &Kind::OutOfRange {
                    value: 7_680,
                    min: 1,
                    max: 3_840
                }
            )
        );
        assert_eq!(out, [0.5], "a refused packet appends nothing");
        let n = open(&h, 1)
            .unwrap()
            .decode(&pkt, &mut out)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((n, out.len()), (2 * 1_920, 1 + 2 * 1_920));
    }

    #[test]
    fn a_track_past_the_last_is_out_of_range() {
        let Err(e) = open(&header(), 2) else {
            panic!("opened track 2 of 2")
        };
        assert_eq!(
            e.kind(),
            &Kind::OutOfRange {
                value: 2,
                min: 0,
                max: 1
            }
        );
    }

    #[test]
    fn to_i16_scales_rounds_and_clamps() {
        let mut out = vec![5];
        to_i16(
            &[
                0.0,
                1.0,
                -1.0,
                0.5,
                -0.5,
                1.5 / 32_768.0,
                2.5 / 32_768.0,
                -1.5 / 32_768.0,
                0.4 / 32_768.0,
                2.0,
                -2.0,
                f32::NAN,
                32_767.0 / 32_768.0,
            ],
            &mut out,
        );
        assert_eq!(
            out,
            vec![
                5, 0, 32_767, -32_768, 16_384, -16_384, 2, 2, -2, 0, 32_767, -32_768, 0, 32_767
            ]
        );
    }
}
