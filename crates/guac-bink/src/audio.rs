//! The audio decoders' seam: one trait, [`open`] for a header's track and
//! [`to_i16`] for 16-bit output. No decoder exists yet: `open` refuses an RDFT
//! track by name (container.md: track flag `0x1000` clear means RDFT) and every
//! DCT track as not written yet, until AW.9 fills it in.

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
    if !t.is_dct() {
        return Err(Error::new(
            Layer::Audio,
            "track flags",
            Kind::Unsupported("RDFT audio"),
        ));
    }
    Err(Error::new(
        Layer::Audio,
        "decoder",
        Kind::Unsupported("Bink Audio DCT, not written yet"),
    ))
}

/// Appends `samples` to `out` as 16-bit: times 32,768, rounded to the nearest
/// (ties to even), clamped to -32,768..=32,767. NaN becomes 0.
///
/// The scale and the rounding are this crate's assumption until the audio page
/// states the reference's (a question is open with its author); the disc tests
/// allow a difference of 1, which covers the rounding but not the scale.
pub fn to_i16(samples: &[f32], out: &mut Vec<i16>) {
    out.reserve(samples.len());
    // A float-to-int `as` saturates at the type's bounds and maps NaN to 0,
    // which is the clamp.
    out.extend(
        samples
            .iter()
            .map(|&s| (s * 32_768.0).round_ties_even() as i16),
    );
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
    fn a_dct_track_is_not_written_yet() {
        let Err(e) = open(&header(), 0) else {
            panic!("opened a decoder that doesn't exist")
        };
        assert!(matches!(e.kind(), Kind::Unsupported(w) if w.starts_with("Bink Audio DCT")));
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
