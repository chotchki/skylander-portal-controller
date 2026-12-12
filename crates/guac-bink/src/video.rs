//! The video decoders' seam: one trait, and [`open`] handing a header to the
//! decoder its family and revision need: Bink 1 `i` and Bink 2 `f`, `g` and
//! `i` open; every other pair is the container's refusal, which `opener`'s
//! last arm repeats. The match arms in `opener` are the list.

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

/// The decoder for this header's family and revision, or the decoder's own
/// refusal of the header by name ([`Kind::Unsupported`]: an alpha plane, a
/// revision `f` size that needs padding).
pub fn open(header: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
    opener(header.family(), header.revision())?(header)
}

/// What opens a decoder for a header.
type Opener = fn(&Header) -> Result<Box<dyn VideoDecoder>, Error>;

/// [`open`]'s choice by family and revision alone: the decoder's opener or
/// the refusal. Apart from `open` so a test reaches the last arm, which no
/// header reaches (the container refuses those revisions first).
fn opener(family: Family, revision: u8) -> Result<Opener, Error> {
    match (family, revision) {
        (Family::Bink1, b'i') => Ok(crate::video1::open),
        (Family::Bink2, b'f') => Ok(crate::video2::revf::open),
        (Family::Bink2, b'g' | b'i') => Ok(crate::video2::open),
        (family, revision) => {
            let layer = match family {
                Family::Bink1 => Layer::Video1,
                Family::Bink2 => Layer::Video2,
            };
            Err(Error::new(
                layer,
                "revision",
                Kind::UnsupportedRevision { family, revision },
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::is_supported;
    use crate::fixtures::{FrameSpec, Movie};
    use crate::video1::writer::{Block, Picture, PlaneSpec};
    use crate::video2::writer::{FrameSpec as Frame2, MbSpec};

    use crate::video2::revf::writer::{FrameSpec as FrameF, MbSpec as MbF, PlaneSpec as PlaneF};

    /// Every pair the container reads a header for (AW.86), each opening a
    /// decoder that decodes a keyframe built by its writer, with the luma
    /// sample at (0, 0) that keyframe gives. Every other pair is the last
    /// arm's: `UnsupportedRevision` in its family's layer.
    const TABLE: [(Family, u8, u8); 4] = [
        (Family::Bink1, b'i', 77),
        (Family::Bink2, b'f', 138),
        (Family::Bink2, b'g', 128),
        (Family::Bink2, b'i', 128),
    ];

    fn family_layer(family: Family) -> Layer {
        match family {
            Family::Bink1 => Layer::Video1,
            Family::Bink2 => Layer::Video2,
        }
    }

    /// A one-frame movie of the pair and its keyframe's video packet, built by
    /// the family's writer: Bink 1 a 16 by 16 picture filled with 77 in luma;
    /// Bink 2 one 32 by 32 macroblock, `g` and `i` flat at DC 1024 (128),
    /// `f` with luma levels 0 and a slice-start value of 8 (8 levels at q 8's
    /// DC scale of 10 on 1024: DC 1104, 138, video2f.md 5.4), so a `g` decoder refuses `f`'s packet (no flag 13)
    /// and `f`'s refuses theirs (flag 13 is no `f` flag).
    fn keyframe_movie(family: Family, rev: u8) -> Vec<u8> {
        let (w, h, flags, packet) = match family {
            Family::Bink1 => {
                let pic = Picture {
                    y: PlaneSpec::grid(2, 2, |_, _| Block::Fill(77)),
                    v: PlaneSpec::grid(1, 1, |_, _| Block::Fill(128)),
                    u: PlaneSpec::grid(1, 1, |_, _| Block::Fill(128)),
                };
                (16, 16, 0, crate::video1::writer::packet(16, 16, &pic))
            }
            Family::Bink2 if rev == b'f' => {
                let y = PlaneF {
                    start: 8,
                    ..PlaneF::dc(8, &[0; 16])
                };
                let mb = MbF::Intra([y, PlaneF::dc(8, &[0; 4]), PlaneF::dc(8, &[0; 4])]);
                let f = FrameF::new(0xc000, vec![mb]);
                (
                    32,
                    32,
                    0x10,
                    crate::video2::revf::writer::packet(32, 32, true, &f),
                )
            }
            Family::Bink2 => {
                let flags = 0x2000 | u32::from(rev == b'i') << 17;
                let f = Frame2::new(flags, vec![MbSpec::flat(0, 0, 0, 0)]);
                let p = crate::video2::writer::packet(rev, 32, 32, 0x10, true, &f);
                (32, 32, 0x10, p)
            }
        };
        Movie::new(family, rev, w, h)
            .video_flags(flags)
            .frame(FrameSpec::new(true, vec![], packet))
            .build()
    }

    #[test]
    fn every_family_and_revision_has_its_outcome() {
        for family in [Family::Bink1, Family::Bink2] {
            for rev in 0..=u8::MAX {
                let row = TABLE.iter().find(|r| (r.0, r.1) == (family, rev));
                // The table is the container's list, no more and no less.
                assert_eq!(
                    row.is_some(),
                    is_supported(family, rev),
                    "{family:?} {}",
                    rev as char
                );
                let got = opener(family, rev);
                let Some(&(_, _, luma)) = row else {
                    let Err(e) = got else {
                        panic!("{family:?} {} opened", rev as char)
                    };
                    assert_eq!(e.layer(), family_layer(family));
                    assert_eq!(e.field(), "revision");
                    assert_eq!(
                        e.kind(),
                        &Kind::UnsupportedRevision {
                            family,
                            revision: rev
                        }
                    );
                    continue;
                };
                assert!(got.is_ok(), "{family:?} {}", rev as char);
                // Through a header the container read, as a caller meets it.
                let bytes = keyframe_movie(family, rev);
                let header = Header::read(&bytes, bytes.len() as u64).unwrap();
                let r = header.frame_range(0).unwrap();
                let parts = header
                    .split_frame(0, &bytes[r.start as usize..r.end as usize])
                    .unwrap();
                let mut d =
                    open(&header).unwrap_or_else(|e| panic!("{family:?} {}: {e}", rev as char));
                let f = d
                    .decode(parts.video(), true)
                    .unwrap_or_else(|e| panic!("{family:?} {}: {e}", rev as char));
                assert_eq!(
                    (f.width(), f.height()),
                    (header.width() as usize, header.height() as usize)
                );
                assert_eq!(f.y().row(0)[0], luma, "{family:?} {}", rev as char);
            }
        }
    }

    /// video2.md section 3's refusals reach a caller through [`open`], from a
    /// header the container read (the spec's "refused by name" names the
    /// alpha plane): alpha in `g` and `i`, a bit `g` doesn't list, `g`'s
    /// doubled frame, bit 28 and bit 2 in `i`. And `i`'s slice-count bits
    /// reach the decoder: a keyframe written with eight header words (video
    /// flags 0x13, `slice_count[3]`, 6.1) decodes through `open`.
    #[test]
    fn bink2_video_flags_are_refused_through_open() {
        for (rev, flags, name) in [
            (b'g', 0x10 | 1 << 20, "alpha plane"),
            (b'i', 0x10 | 1 << 20, "alpha plane"),
            (b'g', 0x11, "does not list"),
            (b'g', 0x10 | 1 << 28, "doubled frame"),
            (b'i', 0x10 | 1 << 28, "does not list"),
            (b'i', 0x14, "does not list"),
        ] {
            let bytes = Movie::new(Family::Bink2, rev, 32, 32)
                .video_flags(flags)
                .frame(FrameSpec::new(true, vec![], vec![0; 4]))
                .build();
            let header = Header::read(&bytes, bytes.len() as u64).unwrap();
            let Err(e) = open(&header) else {
                panic!("{} {flags:#x} opened", rev as char)
            };
            assert_eq!((e.layer(), e.field()), (Layer::Video2, "video flags"));
            match e.kind() {
                Kind::Unsupported(what) => assert!(what.contains(name), "{what}"),
                k => panic!("{k:?}"),
            }
        }
        let f = Frame2::new(0x2000 | 1 << 17, vec![MbSpec::flat(0, 0, 0, 0)]);
        let p = crate::video2::writer::packet(b'i', 32, 32, 0x13, true, &f);
        let bytes = Movie::new(Family::Bink2, b'i', 32, 32)
            .video_flags(0x13)
            .frame(FrameSpec::new(true, vec![], p))
            .build();
        let header = Header::read(&bytes, bytes.len() as u64).unwrap();
        let r = header.frame_range(0).unwrap();
        let parts = header
            .split_frame(0, &bytes[r.start as usize..r.end as usize])
            .unwrap();
        open(&header).unwrap().decode(parts.video(), true).unwrap();
    }
}
