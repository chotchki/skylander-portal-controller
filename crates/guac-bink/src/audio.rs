//! The audio decoders' seam: one trait, [`open`] for a header's track and
//! [`to_i16`] for 16-bit output. No decoder exists yet: `open` refuses an RDFT
//! track by name (container.md: track flag `0x1000` clear means RDFT) and every
//! DCT track as not written yet, until AW.9 fills it in.

use crate::container::{AudioPacket, Header};
use crate::error::{Error, Kind, Layer};

/// A decoder carries its overlap from one packet to the next, so it takes a
/// track's packets in file order. A frame with no packet for the track is no
/// gap, and neither is a packet the decoder refused. Any other jump (a seek, a
/// loop back to frame 0): drop the decoder and [`open`] another, which is in
/// the state audio.md section 8 asks for after a jump (the first-block flag
/// set, the tails never read).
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

/// Appends `samples` to `out` as 16-bit by audio.md's rule (section 7, 16-bit
/// output): times 32,768, rounded to the nearest with ties to even, clamped to
/// -32,768..=32,767, on the crossfaded floats. NaN becomes 0, this crate's
/// choice (the page doesn't cover it).
///
/// No reference pins 16-bit output down (the same section), so the disc tests
/// compare the floats (within 2e-5, design decision 5) and only the unit test
/// below guards this.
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
