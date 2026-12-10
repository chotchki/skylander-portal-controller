//! The video decoders' seam: one trait, and [`open`] picking the decoder a
//! header's family and revision need. No decoder exists yet, so `open` refuses
//! every one by name; the decoder lanes (AW.10 to AW.14) fill in their arm.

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
        (Family::Bink1, b'i') => (Layer::Video1, "Bink 1 revision i video, not written yet"),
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
    fn bink2_g_and_i_open_and_the_rest_are_refused_by_name() {
        for (family, rev, layer, name) in [
            (
                Family::Bink1,
                b'i',
                Layer::Video1,
                Some("Bink 1 revision i"),
            ),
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
            let h = Header::read(&bytes).unwrap();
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
