//! Bink 1 video, revision `i` (openspec AW.10), written from
//! docs/native/bink/video1.md and its tables alone.
//!
//! [`Decoder`] is the codec's core: it takes video packets in file order and
//! answers each with the decoded [`Frame`], keeping the previous one as the
//! reference skip, motion, residue and inter blocks copy from (two buffers in
//! turn). It knows nothing of the crate's [`VideoDecoder`] trait beyond the
//! few lines at the bottom that implement it.
//!
//! What it refuses, by name (video1.md, Scope and Limits on hostile input):
//! every revision but `i`, every set video flag bit (alpha, grayscale and
//! scaling named as such), an odd width or height, and in a packet anything
//! the page calls corruption. A frame that fails leaves the reference as it
//! was, so the next packet decodes against the last good frame. The failed
//! frame's partial writes stay in the buffer that next packet decodes into,
//! and never show: a frame that decodes writes every pixel of its grid, since
//! the one entry that skips blocks, a type-1 entry with no scaled block above
//! it, is refused (video1.md, Blocks; plane.rs).

mod coder;
mod dct;
mod plane;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod stats;
mod tables;
#[cfg(test)]
mod tests;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod writer;

use crate::bits::BitReader;
use crate::container::{Header, MAX_DIMENSION};
use crate::error::{Error, Family, Kind, Layer};
use crate::frame::{Frame, Plane};
use crate::video::VideoDecoder;

use plane::{Geom, PlaneState};

/// Video flag bit 20: an alpha plane (video1.md, Scope).
pub const FLAG_ALPHA: u32 = 1 << 20;
/// Video flag bit 17: no chroma planes.
pub const FLAG_GRAYSCALE: u32 = 1 << 17;
/// Video flag bits 28 to 30: a display hint doubling or interlacing the
/// picture.
pub const FLAG_SCALING: u32 = 0x7000_0000;

/// The name a refusal gives each other flag bit.
const FLAG_BITS: [&str; 32] = [
    "video flag bit 0",
    "video flag bit 1",
    "video flag bit 2",
    "video flag bit 3",
    "video flag bit 4",
    "video flag bit 5",
    "video flag bit 6",
    "video flag bit 7",
    "video flag bit 8",
    "video flag bit 9",
    "video flag bit 10",
    "video flag bit 11",
    "video flag bit 12",
    "video flag bit 13",
    "video flag bit 14",
    "video flag bit 15",
    "video flag bit 16",
    "video flag bit 17",
    "video flag bit 18",
    "video flag bit 19",
    "video flag bit 20",
    "video flag bit 21",
    "video flag bit 22",
    "video flag bit 23",
    "video flag bit 24",
    "video flag bit 25",
    "video flag bit 26",
    "video flag bit 27",
    "video flag bit 28",
    "video flag bit 29",
    "video flag bit 30",
    "video flag bit 31",
];

/// Holds the picture's two grids, the two frame buffers taken in turn and
/// the plane state reused by every plane.
#[derive(Debug, Clone)]
pub struct Decoder {
    luma: Geom,
    chroma: Geom,
    /// The frame decoded into next and the reference, in turn.
    frames: [Frame; 2],
    /// Which of `frames` the next packet decodes into.
    next: usize,
    /// Whether the other one holds a decoded frame.
    have_reference: bool,
    state: PlaneState,
}

fn refuse(field: &'static str, what: &'static str) -> Error {
    Error::new(Layer::Video1, field, Kind::Unsupported(what))
}

/// A plane's buffer: whole blocks, rounded up to an even number each way so
/// a scaled block at the last column or row of an odd grid has room for the
/// 8 pixels it writes past the grid (video1.md, Edges).
fn buffer(width: usize, height: usize, bw: usize, bh: usize) -> Plane {
    Plane::padded(
        width,
        height,
        8 * bw.next_multiple_of(2),
        8 * bh.next_multiple_of(2),
    )
}

/// The luma and chroma grids of a `w` by `h` picture (video1.md, Planes and
/// the block grid): `ceil(W/8)` by `ceil(H/8)` blocks with count fields of
/// width `W`, and `ceil(W/16)` by `ceil(H/16)` with `W >> 1`.
fn grids(w: usize, h: usize) -> (Geom, Geom) {
    (
        Geom::new(w, w.div_ceil(8), h.div_ceil(8)),
        Geom::new(w >> 1, w.div_ceil(16), h.div_ceil(16)),
    )
}

/// The most heap a decoder for this header's picture holds (design decision
/// 4): two frames of whole blocks, each grid rounded up to an even count, and
/// the nine bundles at the luma plane's count-field widths, plus 4 KiB for the
/// decoder itself. Nothing a packet says changes it, and no decode allocates
/// (the property test holds the decoder to both). Sized by the declared
/// picture: a [`Header`] holds width and height to 1..=4096, which keeps it
/// far from overflow (50,561,006 bytes at 4096 by 4096).
pub fn heap_bound(header: &Header) -> usize {
    bound(header.width() as usize, header.height() as usize)
}

/// [`heap_bound`] for a size already held to 1..=[`MAX_DIMENSION`].
fn bound(width: usize, height: usize) -> usize {
    let (luma, chroma) = grids(width, height);
    let plane = |g: &Geom| 64 * g.bw.next_multiple_of(2) * g.bh.next_multiple_of(2);
    let frames = 2 * (plane(&luma) + 2 * plane(&chroma));
    let bundles: usize = luma.widths.iter().map(|&b| 2 * ((1usize << b) - 1)).sum();
    frames + bundles + 4096
}

impl Decoder {
    /// A decoder for a header's picture, refusing what video1.md's Scope
    /// refuses.
    pub fn new(revision: u8, width: u32, height: u32, video_flags: u32) -> Result<Decoder, Error> {
        if revision != b'i' {
            return Err(Error::new(
                Layer::Video1,
                "revision",
                Kind::UnsupportedRevision {
                    family: Family::Bink1,
                    revision,
                },
            ));
        }
        if video_flags & FLAG_ALPHA != 0 {
            return Err(refuse("video flags", "alpha plane"));
        }
        if video_flags & FLAG_GRAYSCALE != 0 {
            return Err(refuse("video flags", "grayscale"));
        }
        if video_flags & FLAG_SCALING != 0 {
            return Err(refuse("video flags", "scaling"));
        }
        if video_flags != 0 {
            let bit = video_flags.trailing_zeros() as usize;
            return Err(refuse("video flags", FLAG_BITS[bit]));
        }
        for (field, v) in [("width", width), ("height", height)] {
            if !(1..=MAX_DIMENSION).contains(&v) {
                return Err(Error::new(
                    Layer::Video1,
                    field,
                    Kind::OutOfRange {
                        value: i64::from(v),
                        min: 1,
                        max: i64::from(MAX_DIMENSION),
                    },
                ));
            }
        }
        // None on the discs, and the reference's chroma for them is a size
        // the page doesn't pin down.
        if width % 2 == 1 {
            return Err(refuse("width", "an odd width"));
        }
        if height % 2 == 1 {
            return Err(refuse("height", "an odd height"));
        }
        let (w, h) = (width as usize, height as usize);
        let (luma, chroma) = grids(w, h);
        // Two zeroed allocations rather than a clone, so the pages stay
        // untouched until a block writes them.
        let frame = || {
            Frame::new(
                buffer(w, h, luma.bw, luma.bh),
                buffer(w / 2, h / 2, chroma.bw, chroma.bh),
                buffer(w / 2, h / 2, chroma.bw, chroma.bh),
            )
        };
        Ok(Decoder {
            luma,
            chroma,
            frames: [frame(), frame()],
            next: 0,
            have_reference: false,
            // Every chroma count field is at most the luma's width.
            state: PlaneState::new(&luma.widths),
        })
    }

    /// [`new`](Self::new) for a container header, which must be Bink 1.
    pub fn for_header(header: &Header) -> Result<Decoder, Error> {
        if header.family() != Family::Bink1 {
            return Err(Error::new(
                Layer::Video1,
                "revision",
                Kind::UnsupportedRevision {
                    family: header.family(),
                    revision: header.revision(),
                },
            ));
        }
        Decoder::new(
            header.revision(),
            header.width(),
            header.height(),
            header.video_flags(),
        )
    }

    /// Decodes one video packet (video1.md, The video packet): the lead word,
    /// then luma, the first chroma plane (output as V) and the second (output
    /// as U), each ending on a 32-bit boundary.
    pub fn decode_packet(&mut self, packet: &[u8]) -> Result<&Frame, Error> {
        let mut r = BitReader::new(packet, Layer::Video1);
        // Skipped: the byte length of itself and the luma plane, a cross-check.
        let lead = r.bits(32).map_err(|e| e.for_field("lead word"))?;
        let [a, b] = &mut self.frames;
        let (dst, prev) = if self.next == 0 { (a, &*b) } else { (b, &*a) };
        let prev = self.have_reference.then_some(prev);
        // coded order -> the frame's planes (Y, U, V): luma, then V, then U
        for (coded, out) in [(0, 0), (1, 2), (2, 1)] {
            let g = if coded == 0 { &self.luma } else { &self.chroma };
            let plane = &mut dst.planes_mut()[out];
            let stride = plane.stride();
            let from = prev.map(|f| f.planes()[out].data());
            self.state
                .decode(&mut r, g, plane.data_mut(), from, stride)?;
            if coded == 0 {
                plane::count!(self.state, |s| s.lead_word_mismatches +=
                    u64::from(u64::from(lead) * 8 != r.position()));
            }
        }
        let _ = lead;
        plane::count!(self.state, |s| {
            s.frames += 1;
            s.packets_not_ending_at_the_third_plane += u64::from(r.bits_left() != 0);
        });
        let out = self.next;
        self.next ^= 1;
        self.have_reference = true;
        Ok(&self.frames[out])
    }

    /// Turns the decode's counters on (test builds only), from zero.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn count_into(&mut self, on: bool) {
        self.state.stats = on.then(Box::default);
    }

    /// What the decode has met since [`count_into`](Self::count_into).
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn stats(&self) -> Option<&stats::Stats> {
        self.state.stats.as_deref()
    }
}

/// The crate's seam: a thin adapter, so a change to the trait costs a few
/// lines here.
impl VideoDecoder for Decoder {
    fn decode(&mut self, packet: &[u8], _keyframe: bool) -> Result<&Frame, Error> {
        // The keyframe bit changes nothing in the decoder (video1.md, The
        // reference frame).
        self.decode_packet(packet)
    }
}

/// `video::open`'s Bink 1 arm.
pub fn open(header: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
    Ok(Box::new(Decoder::for_header(header)?))
}
