//! The crate's one error type: which layer refused, the field it was reading,
//! where (a frame, a byte or bit offset, a line) and what was wrong.

use std::fmt;

/// Which part of the format refused: the file's structure, or one of the codecs
/// inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layer {
    /// The file: header, track tables, frame index, a frame's packets.
    Container,
    /// Bink Audio's DCT variant (docs/native/bink/audio.md).
    Audio,
    /// Bink 1 video, revision `i` (docs/native/bink/video1.md).
    Video1,
    /// Bink 2 video, revisions `f`, `g` and `i`.
    Video2,
    /// A `.tables` file (the test-side table check).
    Tables,
}

impl Layer {
    fn possessive(self) -> &'static str {
        match self {
            Layer::Container => "the container's",
            Layer::Audio => "Bink Audio's",
            Layer::Video1 => "Bink 1 video's",
            Layer::Video2 => "Bink 2 video's",
            Layer::Tables => "the tables file's",
        }
    }
}

/// The family a file's first three bytes name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// `BIK`.
    Bink1,
    /// `KB2`.
    Bink2,
}

impl Family {
    /// The three bytes that open a file of this family.
    pub fn magic(self) -> [u8; 3] {
        match self {
            Family::Bink1 => *b"BIK",
            Family::Bink2 => *b"KB2",
        }
    }
}

impl fmt::Display for Family {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Family::Bink1 => "Bink 1",
            Family::Bink2 => "Bink 2",
        })
    }
}

/// Where in its input an error sits. A byte offset is from the start of the
/// file in the container layer and from the start of the packet in the codec
/// layers; a bit offset is from the start of the packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    Byte(u64),
    Bit(u64),
    Line(u32),
}

/// What was wrong. `NeedMore` and `NeedMoreOfFrame` aren't refusals: each asks
/// for a longer prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// The prefix given is too short: a caller reads this many bytes from the
    /// start of the file in all and asks again ([`Header::read`]).
    ///
    /// [`Header::read`]: crate::Header::read
    NeedMore { total: u64 },
    /// The prefix of a frame given is too short: a caller reads this many
    /// bytes from the start of the frame the error names, in all, and asks
    /// again ([`Header::split_audio`]).
    ///
    /// [`Header::split_audio`]: crate::Header::split_audio
    NeedMoreOfFrame { total: u64 },
    /// The first four bytes name no Bink family.
    BadMagic { found: [u8; 4] },
    /// Something this crate refuses by name ("alpha plane", "RDFT audio",
    /// "SMUS wrapper").
    Unsupported(&'static str),
    /// A revision letter of a family this crate has no page for.
    UnsupportedRevision { family: Family, revision: u8 },
    /// A value outside the closed range `min..=max`.
    OutOfRange { value: i64, min: i64, max: i64 },
    /// A read ran past the end of the bytes it was given.
    Truncated,
    /// Two things that have to agree don't: what, in words.
    Inconsistent(&'static str),
}

/// An error from any layer. `Display` reads as a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    layer: Layer,
    field: &'static str,
    frame: Option<u32>,
    at: Option<At>,
    kind: Kind,
}

impl Error {
    pub fn new(layer: Layer, field: &'static str, kind: Kind) -> Self {
        Error {
            layer,
            field,
            frame: None,
            at: None,
            kind,
        }
    }

    pub fn at_byte(mut self, offset: u64) -> Self {
        self.at = Some(At::Byte(offset));
        self
    }

    pub fn at_bit(mut self, offset: u64) -> Self {
        self.at = Some(At::Bit(offset));
        self
    }

    pub fn on_line(mut self, line: u32) -> Self {
        self.at = Some(At::Line(line));
        self
    }

    /// Names the frame; a decoder that isn't told its frame number leaves this
    /// to the caller.
    pub fn in_frame(mut self, frame: u32) -> Self {
        self.frame = Some(frame);
        self
    }

    /// Renames the field, for a caller that knows better than the reader it
    /// called (the bit reader only knows it was reading bits).
    pub fn for_field(mut self, field: &'static str) -> Self {
        self.field = field;
        self
    }

    pub fn layer(&self) -> Layer {
        self.layer
    }

    pub fn field(&self) -> &'static str {
        self.field
    }

    pub fn frame(&self) -> Option<u32> {
        self.frame
    }

    pub fn at(&self) -> Option<At> {
        self.at
    }

    pub fn kind(&self) -> &Kind {
        &self.kind
    }

    /// The file prefix's length to read and ask again with, when that's all
    /// this is ([`Kind::NeedMore`]).
    pub fn needs_more(&self) -> Option<u64> {
        match self.kind {
            Kind::NeedMore { total } => Some(total),
            _ => None,
        }
    }

    /// The prefix of the named frame to read and ask again with, when that's
    /// all this is ([`Kind::NeedMoreOfFrame`]).
    pub fn needs_more_of_frame(&self) -> Option<u64> {
        match self.kind {
            Kind::NeedMoreOfFrame { total } => Some(total),
            _ => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.layer.possessive(), self.field)?;
        if let Some(frame) = self.frame {
            write!(f, " in frame {frame}")?;
        }
        match self.at {
            Some(At::Byte(b)) => write!(f, " at byte {b}")?,
            Some(At::Bit(b)) => write!(f, " at bit {b}")?,
            Some(At::Line(l)) => write!(f, " on line {l}")?,
            None => {}
        }
        match &self.kind {
            Kind::NeedMore { total } => {
                write!(f, " needs the first {total} bytes of the file")
            }
            Kind::NeedMoreOfFrame { total } => {
                write!(f, " needs the first {total} bytes of the frame")
            }
            Kind::BadMagic { found } => {
                write!(f, " is ")?;
                for (i, b) in found.iter().enumerate() {
                    let sep = if i == 0 { "" } else { " " };
                    write!(f, "{sep}{b:02x}")?;
                }
                write!(f, " (\"")?;
                for &b in found {
                    let c = if b.is_ascii_graphic() { b as char } else { '.' };
                    write!(f, "{c}")?;
                }
                write!(f, "\"), not a Bink magic")
            }
            Kind::Unsupported(what) => write!(f, " is unsupported ({what})"),
            Kind::UnsupportedRevision { family, revision } => {
                if revision.is_ascii_graphic() {
                    let letter = *revision as char;
                    write!(f, " is unsupported ({family} revision {letter})")
                } else {
                    write!(
                        f,
                        " is unsupported ({family} revision byte {revision:#04x})"
                    )
                }
            }
            Kind::OutOfRange { value, min, max } => {
                write!(f, " is {value}, outside {min} to {max}")
            }
            Kind::Truncated => write!(f, " runs past the end of the data"),
            Kind::Inconsistent(what) => write!(f, " is inconsistent: {what}"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names_layer_field_frame_place_and_kind() {
        let e = Error::new(
            Layer::Container,
            "audio length",
            Kind::OutOfRange {
                value: 900,
                min: 0,
                max: 120,
            },
        )
        .in_frame(12)
        .at_byte(4_096);
        assert_eq!(
            e.to_string(),
            "the container's audio length in frame 12 at byte 4096 is 900, outside 0 to 120"
        );
    }

    #[test]
    fn display_of_each_kind() {
        let base = |kind| Error::new(Layer::Video2, "slice", kind);
        assert_eq!(
            base(Kind::NeedMore { total: 48 }).to_string(),
            "Bink 2 video's slice needs the first 48 bytes of the file"
        );
        assert_eq!(
            base(Kind::NeedMoreOfFrame { total: 48 })
                .in_frame(5)
                .to_string(),
            "Bink 2 video's slice in frame 5 needs the first 48 bytes of the frame"
        );
        assert_eq!(
            base(Kind::BadMagic { found: *b"RI\0F" }).to_string(),
            "Bink 2 video's slice is 52 49 00 46 (\"RI.F\"), not a Bink magic"
        );
        assert_eq!(
            base(Kind::Unsupported("alpha plane")).to_string(),
            "Bink 2 video's slice is unsupported (alpha plane)"
        );
        assert_eq!(
            base(Kind::UnsupportedRevision {
                family: Family::Bink1,
                revision: b'k'
            })
            .to_string(),
            "Bink 2 video's slice is unsupported (Bink 1 revision k)"
        );
        assert_eq!(
            base(Kind::UnsupportedRevision {
                family: Family::Bink2,
                revision: 0
            })
            .to_string(),
            "Bink 2 video's slice is unsupported (Bink 2 revision byte 0x00)"
        );
        assert_eq!(
            base(Kind::Truncated).at_bit(77).to_string(),
            "Bink 2 video's slice at bit 77 runs past the end of the data"
        );
        assert_eq!(
            Error::new(Layer::Tables, "value", Kind::Inconsistent("not a number"))
                .on_line(3)
                .to_string(),
            "the tables file's value on line 3 is inconsistent: not a number"
        );
        for (layer, word) in [
            (Layer::Audio, "Bink Audio's"),
            (Layer::Video1, "Bink 1 video's"),
            (Layer::Container, "the container's"),
        ] {
            let s = Error::new(layer, "x", Kind::Truncated).to_string();
            assert!(s.starts_with(word), "{s}");
        }
    }

    #[test]
    fn accessors_return_what_was_built() {
        let e = Error::new(Layer::Audio, "bits", Kind::Truncated)
            .at_bit(9)
            .in_frame(3)
            .for_field("band");
        assert_eq!(e.layer(), Layer::Audio);
        assert_eq!(e.field(), "band");
        assert_eq!(e.frame(), Some(3));
        assert_eq!(e.at(), Some(At::Bit(9)));
        assert_eq!(e.kind(), &Kind::Truncated);
        assert_eq!(e.needs_more(), None);
        assert_eq!(e.needs_more_of_frame(), None);
        let more = Error::new(Layer::Container, "header", Kind::NeedMore { total: 7 });
        assert_eq!(
            (more.needs_more(), more.needs_more_of_frame()),
            (Some(7), None)
        );
        let of_frame = Error::new(Layer::Container, "x", Kind::NeedMoreOfFrame { total: 9 });
        assert_eq!(
            (of_frame.needs_more(), of_frame.needs_more_of_frame()),
            (None, Some(9))
        );
    }
}
