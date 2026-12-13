//! The audio decoders' seam: one trait, [`open`] for a header's track and
//! [`to_i16`] for 16-bit output. The one decoder is Bink Audio's DCT variant
//! ([`crate::audio_dct`], AW.9); `open` refuses what audio.md refuses, each by
//! name (RDFT, an unknown flag bit, a rate of 0, a revision without the page's
//! bitstream).

use crate::container::{AudioPacket, Header};
use crate::error::{Error, Kind, Layer};

/// A decoder carries its overlap from one packet to the next, so it takes a
/// track's packets in file order. A frame with no packet for the track is no
/// gap, and neither is a packet the decoder refused. Any other jump (a seek, a
/// loop back to frame 0): call [`AudioDecoder::reset`], or drop the decoder
/// and [`open`] another, which sets the first-block flag; then prime it as
/// audio.md section 8's After a seek says (see [`AudioDecoder::reset`]).
pub trait AudioDecoder: Send {
    /// Decodes one packet (what [`crate::container::FrameParts::audio`] gives)
    /// and appends its samples to `out`, channels interleaved, in the reference
    /// decoder's float scale. Answers how many it appended (all channels).
    ///
    /// On `Err`, `out` holds exactly what it held before the call and the
    /// tails and the first-block flag are as before the packet (audio.md
    /// section 8: a refused packet outputs nothing).
    fn decode(&mut self, packet: &AudioPacket<'_>, out: &mut Vec<f32>) -> Result<usize, Error>;

    fn channels(&self) -> u16;

    /// Hz.
    fn sample_rate(&self) -> u32;

    /// After a seek or any other jump in the packet sequence: sets the
    /// first-block flag, so the next block passes through unfaded, and
    /// restarts [`stated_samples`](Self::stated_samples) at 0. The priming is
    /// the caller's (audio.md section 8, After a seek): to play from sample
    /// `s`, find the packet `m` holding it (the last whose first sample on
    /// the clock is at most `s`), decode the packet before `m` and throw its
    /// samples away, which leaves the tails a continuous decode leaves, then
    /// decode from `m` on and drop what comes before `s`. Every sample from
    /// `s` on is then the continuous decode's, bit for bit (AW.174's tests).
    /// With `m` the track's first packet there is nothing to prime.
    fn reset(&mut self);

    /// Samples a channel the packets decoded since open or the last reset
    /// state they hold: the track's clock, where the next packet's first
    /// sample plays (audio.md section 1). Not where a player stops the track,
    /// which is [`Header::track_length`]: on the discs this is that length or
    /// 1 to 2 samples past it, and the whole-block output up to `L + 1` past
    /// it. Off the discs nothing ties the two, since a decoder never sees the
    /// frame count or the rate.
    fn stated_samples(&self) -> u64;
}

/// The decoder for track `track` (its position in [`Header::tracks`]; find one
/// by id with [`Header::track_by_id`]).
pub fn open(header: &Header, track: usize) -> Result<Box<dyn AudioDecoder>, Error> {
    let Some(t) = header.tracks().get(track) else {
        let kind = match header.tracks().len() {
            0 => Kind::Inconsistent("the movie has no audio tracks"),
            n => Kind::OutOfRange {
                value: i64::try_from(track).unwrap_or(i64::MAX),
                min: 0,
                max: n as i64 - 1,
            },
        };
        return Err(Error::new(Layer::Audio, "track", kind));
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
/// its resampler, RAD rounds before its crossfade), so the disc tests judge
/// FFmpeg's floats by audio.md's pass (design decision 5), whose third clause
/// is this rule's output within 1 of theirs put through it: the harness's
/// verdict (`compare::SoundDiff::is_equal`, so `tests/compare_discs.rs` and
/// `bink_cmp`) and `tests/discs_audio.rs` both ask it.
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
        Header::read(&bytes, bytes.len() as u64).unwrap()
    }

    #[test]
    fn a_movie_without_tracks_says_so() {
        let bytes = Movie::new(crate::error::Family::Bink2, b'g', 16, 16)
            .frame(FrameSpec::new(true, vec![], vec![0; 4]))
            .build();
        let silent = Header::read(&bytes, bytes.len() as u64).unwrap();
        let Err(e) = open(&silent, 0) else {
            panic!("opened a track of a silent movie")
        };
        assert_eq!(
            e.kind(),
            &Kind::Inconsistent("the movie has no audio tracks")
        );
        let Err(e) = open(&header(), usize::MAX) else {
            panic!("opened track usize::MAX")
        };
        assert!(
            matches!(
                e.kind(),
                Kind::OutOfRange {
                    value: i64::MAX,
                    max: 1,
                    ..
                }
            ),
            "{e}"
        );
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
            let d = open(&Header::read(&bytes, bytes.len() as u64).unwrap(), 0)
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
        let h = Header::read(&bytes, bytes.len() as u64).unwrap();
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
        let h = Header::read(&bytes, bytes.len() as u64).unwrap();
        let p = TrackParams::new(crate::error::Family::Bink2, b'g', 48_000, 0x5000, 3_840).unwrap();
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

    /// AW.70 and AW.134 (container.md, What a reader refuses): a track whose
    /// header word is 0 or past the 4 MiB cap is refused when it is opened,
    /// by that field; the file reads and its other tracks open, a word of 1
    /// and the cap itself among them.
    #[test]
    fn a_track_past_the_cap_or_at_0_alone_is_refused() {
        use crate::audio_dct::MAX_LARGEST_DECODED as CAP;
        let bytes = Movie::new(crate::error::Family::Bink2, b'i', 16, 16)
            .track(TrackSpec::new(0x7000, 48_000, 0, CAP))
            .track(TrackSpec::new(0x7000, 48_000, 1, CAP + 1))
            .track(TrackSpec::new(0x5000, 48_000, 2, u32::MAX))
            .track(TrackSpec::new(0x5000, 48_000, 3, 0))
            .track(TrackSpec::new(0x5000, 48_000, 4, 1))
            .frame(FrameSpec::new(true, vec![None; 5], vec![0; 4]))
            .build();
        let h = Header::read(&bytes, bytes.len() as u64).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(h.tracks().len(), 5);
        open(&h, 0).unwrap_or_else(|e| panic!("{e}"));
        open(&h, 4).unwrap_or_else(|e| panic!("{e}"));
        for (k, word) in [(1, CAP + 1), (2, u32::MAX), (3, 0)] {
            let Err(e) = open(&h, k) else {
                panic!("opened track {k}, word {word}")
            };
            assert_eq!(
                (e.field(), e.kind()),
                (
                    "largest decoded packet",
                    &Kind::OutOfRange {
                        value: i64::from(word),
                        min: 1,
                        max: i64::from(CAP)
                    }
                )
            );
        }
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
