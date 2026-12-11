//! The video decoders' seam: one trait, and [`open`] handing a header to the
//! decoder its family and revision need. A revision whose decoder isn't
//! written yet is refused by name ([`Kind::Unsupported`]); the match arms in
//! `open` are the list.

use crate::container::Header;
use crate::error::{Error, Family, Kind, Layer};
use crate::frame::Frame;

/// A decoder holds its reference frame between packets, so packets go in file
/// order. Where a seek may land differs by family:
///
/// - Bink 2: after a seek to a keyframe ([`Header::is_keyframe`]) the same
///   decoder carries on, a keyframe needing no reference and resetting
///   nothing else (video2.md sections 7 and 16).
/// - Bink 1: the decoder never reads the keyframe bit, its reference is the
///   frame it decoded just before, and its page restarts a seek at frame 0
///   (video1.md, The reference frame). So a Bink 1 seek opens a fresh
///   decoder: a reused one would decode frame 0's skips against the frame
///   before the seek, where a fresh one refuses them.
///
/// To start anywhere else, drop the decoder and [`open`] another: a fresh one
/// has no reference, and the video pages say what it does with a frame that
/// reads one (Bink 1 refuses it), where a reused decoder would read the wrong
/// picture.
pub trait VideoDecoder: Send {
    /// Decodes one video packet (what [`crate::container::FrameParts::video`]
    /// gives) with its frame's keyframe bit, the answer borrowing the
    /// decoder's frame until the next call. An error names no frame number:
    /// the caller adds it ([`Error::in_frame`]).
    ///
    /// On `Err`, the reference stays the last frame that decoded, so the next
    /// packet decodes as if the refused one never came (video1.md, The
    /// reference frame; video2.md sections 16 and 17). Bink 1 meets it because
    /// a frame that decodes writes every pixel of its grid, a stray type-1
    /// entry being refused (video1.md, Blocks).
    fn decode(&mut self, packet: &[u8], keyframe: bool) -> Result<&Frame, Error>;
}

/// The decoder for this header's family and revision, or [`Kind::Unsupported`]
/// naming the one that isn't written yet.
pub fn open(header: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
    let (layer, what) = match (header.family(), header.revision()) {
        (Family::Bink1, b'i') => return crate::video1::open(header),
        (Family::Bink2, b'f') => (Layer::Video2, "Bink 2 revision f video, not written yet"),
        (Family::Bink2, b'g' | b'i') => return crate::video2::open(header),
        // The container refuses every other revision before a header exists.
        (family, revision) => {
            let layer = match family {
                Family::Bink1 => Layer::Video1,
                Family::Bink2 => Layer::Video2,
            };
            return Err(Error::new(
                layer,
                "revision",
                Kind::UnsupportedRevision { family, revision },
            ));
        }
    };
    Err(Error::new(layer, "decoder", Kind::Unsupported(what)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{FrameSpec, Movie};

    #[test]
    fn bink_1_revision_i_opens_its_decoder() {
        let bytes = Movie::new(Family::Bink1, b'i', 16, 16)
            .frame(FrameSpec::new(true, vec![], vec![0; 4]))
            .build();
        assert!(open(&Header::read(&bytes, bytes.len() as u64).unwrap()).is_ok());
    }

    #[test]
    fn bink2_g_and_i_open_and_the_rest_are_refused_by_name() {
        for (family, rev, layer, name) in [
            (Family::Bink1, b'i', Layer::Video1, None),
            (
                Family::Bink2,
                b'f',
                Layer::Video2,
                Some("Bink 2 revision f"),
            ),
            (Family::Bink2, b'g', Layer::Video2, None),
            (Family::Bink2, b'i', Layer::Video2, None),
        ] {
            let bytes = Movie::new(family, rev, 16, 16)
                .frame(FrameSpec::new(true, vec![], vec![0; 4]))
                .build();
            let h = Header::read(&bytes, bytes.len() as u64).unwrap();
            match (open(&h), name) {
                (Ok(_), None) => {}
                (Err(e), Some(name)) => {
                    assert_eq!(e.layer(), layer);
                    match e.kind() {
                        Kind::Unsupported(what) => assert!(what.starts_with(name), "{what}"),
                        k => panic!("{k:?}"),
                    }
                }
                (Ok(_), Some(name)) => panic!("a decoder opened for {name}"),
                (Err(e), None) => panic!("{e}"),
            }
        }
    }
}
