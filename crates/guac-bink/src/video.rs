//! The video decoders' seam: one trait, and [`open`] picking the decoder a
//! header's family and revision need. No decoder exists yet, so `open` refuses
//! every one by name; the decoder lanes (AW.10 to AW.14) fill in their arm.

use crate::container::Header;
use crate::error::{Error, Family, Kind, Layer};
use crate::frame::Frame;

/// A decoder holds its reference frame between packets, so packets go in file
/// order from a keyframe. After a seek to a keyframe
/// ([`Header::is_keyframe`]) the same decoder carries on: a keyframe needs no
/// reference and resets nothing else (video2.md sections 7 and 16; Bink 1's
/// decoder never sees the bit, video1.md, The reference frame). To start
/// anywhere else, drop the decoder and [`open`] another: a fresh one has no
/// reference, and the video pages say what it does with a frame that reads one,
/// where a reused decoder would read the wrong picture.
pub trait VideoDecoder: Send {
    /// Decodes one video packet (what [`crate::container::FrameParts::video`]
    /// gives) with its frame's keyframe bit. The answer borrows the decoder's
    /// frame until the next call. An error names no frame number: the caller
    /// knows it and adds it ([`Error::in_frame`]).
    ///
    /// On `Err`, the reference stays the last frame that decoded, so the next
    /// packet decodes as if the refused one never came (video1.md, The
    /// reference frame; video2.md sections 16 and 17).
    fn decode(&mut self, packet: &[u8], keyframe: bool) -> Result<&Frame, Error>;
}

/// The decoder for this header's family and revision, or [`Kind::Unsupported`]
/// naming the one that isn't written yet.
pub fn open(header: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
    let (layer, what) = match (header.family(), header.revision()) {
        (Family::Bink1, b'i') => (Layer::Video1, "Bink 1 revision i video, not written yet"),
        (Family::Bink2, b'f') => (Layer::Video2, "Bink 2 revision f video, not written yet"),
        (Family::Bink2, b'g') => (Layer::Video2, "Bink 2 revision g video, not written yet"),
        (Family::Bink2, b'i') => (Layer::Video2, "Bink 2 revision i video, not written yet"),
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
    fn every_family_and_revision_is_refused_by_name_today() {
        for (family, rev, layer, name) in [
            (Family::Bink1, b'i', Layer::Video1, "Bink 1 revision i"),
            (Family::Bink2, b'f', Layer::Video2, "Bink 2 revision f"),
            (Family::Bink2, b'g', Layer::Video2, "Bink 2 revision g"),
            (Family::Bink2, b'i', Layer::Video2, "Bink 2 revision i"),
        ] {
            let bytes = Movie::new(family, rev, 16, 16)
                .frame(FrameSpec::new(true, vec![], vec![0; 4]))
                .build();
            let h = Header::read(&bytes, bytes.len() as u64).unwrap();
            let Err(e) = open(&h) else {
                panic!("a decoder opened for {name}")
            };
            assert_eq!(e.layer(), layer);
            match e.kind() {
                Kind::Unsupported(what) => assert!(what.starts_with(name), "{what}"),
                k => panic!("{k:?}"),
            }
        }
    }
}
