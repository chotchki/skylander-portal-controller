//! The video decoders' seam: one trait, and [`open`] handing a header to the
//! decoder its family and revision need. A revision whose decoder isn't
//! written yet is refused by name ([`Kind::Unsupported`]); the match arms in
//! `open` are the list.

use crate::container::Header;
use crate::error::{Error, Family, Kind, Layer};
use crate::frame::Frame;

/// A decoder holds its reference frame between packets, so packets go in file
/// order from a keyframe.
pub trait VideoDecoder: Send {
    /// Decodes one video packet (what [`crate::container::FrameParts::video`]
    /// gives) with its frame's keyframe bit. The answer borrows the decoder's
    /// frame until the next call. An error names no frame number: the caller
    /// knows it and adds it ([`Error::in_frame`]).
    fn decode(&mut self, packet: &[u8], keyframe: bool) -> Result<&Frame, Error>;
}

/// The decoder for this header's family and revision, or [`Kind::Unsupported`]
/// naming the one that isn't written yet.
pub fn open(header: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
    let (layer, what) = match (header.family(), header.revision()) {
        (Family::Bink1, b'i') => return crate::video1::open(header),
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
    fn bink_1_revision_i_opens_its_decoder() {
        let bytes = Movie::new(Family::Bink1, b'i', 16, 16)
            .frame(FrameSpec::new(true, vec![], vec![0; 4]))
            .build();
        assert!(open(&Header::read(&bytes).unwrap()).is_ok());
    }

    #[test]
    fn every_family_and_revision_is_refused_by_name_today() {
        for (family, rev, layer, name) in [
            (Family::Bink2, b'f', Layer::Video2, "Bink 2 revision f"),
            (Family::Bink2, b'g', Layer::Video2, "Bink 2 revision g"),
            (Family::Bink2, b'i', Layer::Video2, "Bink 2 revision i"),
        ] {
            let bytes = Movie::new(family, rev, 16, 16)
                .frame(FrameSpec::new(true, vec![], vec![0; 4]))
                .build();
            let h = Header::read(&bytes).unwrap();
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
