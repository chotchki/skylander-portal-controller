//! Bink 2 video, the integer bitstream of revisions `g` and `i`, written from
//! docs/native/bink/video2.md and its tables alone (openspec AW.11, AW.12),
//! and the float bitstream of revision `f` in [`revf`] (AW.14), which calls
//! what its page shares with `g` and `i` from here.
//!
//! The core ([`Decoder`]) knows nothing of the crate's decoder trait; [`open`]
//! wraps it for [`crate::video::open`]. Revisions `h` and `j`, alpha planes
//! and video flags outside section 3's rule are refused by name. Frame flags
//! follow 6.2: 13 clear, 16 in `g` and 18 in `i` are refused; bits 8-12 and
//! 19-31 are ignored, as are 17 and 18 in `g`.
//! Every limit of the page's section 17 is enforced; the heap a decoder
//! holds is bounded by its declared picture ([`heap_bound`]) and allocated on
//! its first frame, never by a count read from a packet.

mod decode;
mod filter;
mod motion;
mod reader;
mod recon;
pub mod revf;
mod syntax;
// DC_ROOT is checked against the page, not read: DC_MULT is built from it.
#[allow(dead_code)]
mod tables;
#[cfg(test)]
mod tests;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod writer;

pub use decode::{
    Decoder, FrameBits, Geometry, Revision, flags, heap_bound, packet_words, slice_rows,
};
/// The test-only switches' modes: the shipping build can't name them.
#[cfg(any(test, feature = "test-fixtures"))]
pub use decode::{LastEdge, PaddingQuadrant};

use crate::container::Header;
use crate::error::Error;
use crate::frame::Frame;
use crate::video::VideoDecoder;

impl VideoDecoder for Decoder {
    fn decode(&mut self, packet: &[u8], keyframe: bool) -> Result<&Frame, Error> {
        self.decode_packet(packet, keyframe)
    }
}

/// The decoder for a `KB2g` or `KB2i` header, or its refusal by name.
pub fn open(header: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
    let d = Decoder::new(
        header.revision(),
        header.width(),
        header.height(),
        header.video_flags(),
    )?;
    Ok(Box::new(d))
}

/// [`open`] with the open reference's two reproducible faults on (the last
/// edge line, video2.md 15.5 and V14; the padding quadrant's half pel, 13.4
/// and V18), for a byte-for-byte comparison with it. Never a picture to show:
/// RAD follows the page's rules on both.
#[cfg(any(test, feature = "test-fixtures"))]
pub fn open_like_the_reference(header: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
    let mut d = Decoder::new(
        header.revision(),
        header.width(),
        header.height(),
        header.video_flags(),
    )?;
    d.set_last_edge(LastEdge::AlwaysFiltered);
    d.set_padding_quadrants(PaddingQuadrant::KeepHalfPel);
    Ok(Box::new(d))
}

#[cfg(test)]
mod tables_check {
    use super::tables::*;
    use crate::tables::assert_table;

    const TEXT: &str = include_str!("../../../../docs/native/bink/tables/video2.tables");

    /// Design decision 7: every array the decoder reads equals the page's
    /// table, so a digit retyped or a table regenerated wrong fails here.
    #[test]
    fn every_table_equals_the_page() {
        assert_table(TEXT, "luma_block_pos", &LUMA_BLOCK_POS);
        assert_table(TEXT, "scan", &SCAN);
        assert_table(
            TEXT,
            "ac_mult_intra_luma",
            AC_MULT_INTRA_LUMA.as_flattened(),
        );
        assert_table(
            TEXT,
            "ac_mult_intra_chroma",
            AC_MULT_INTRA_CHROMA.as_flattened(),
        );
        assert_table(TEXT, "ac_mult_inter", AC_MULT_INTER.as_flattened());
        assert_table(TEXT, "dc_root", &DC_ROOT);
        assert_table(TEXT, "dc_mult", &DC_MULT);
        assert_table(TEXT, "ac_run_code0", AC_RUN_CODE0.as_flattened());
        assert_table(TEXT, "ac_run_code1", AC_RUN_CODE1.as_flattened());
        assert_table(TEXT, "mv_code", MV_CODE.as_flattened());
        assert_table(TEXT, "chroma_cbp_reuse", &CHROMA_CBP_REUSE);
        assert_table(TEXT, "filter_b_weight", &FILTER_B_WEIGHT);
        assert_table(TEXT, "slice_count", &SLICE_COUNT);
    }

    /// The DC multiplier is the page's formula over its roots (11.1).
    #[test]
    fn dc_mult_follows_from_dc_root() {
        for (q, &m) in DC_MULT.iter().enumerate() {
            let want = ((DC_ROOT[q & 3] << (q >> 2)) + 256) >> 9;
            assert_eq!(m, want, "q {q}");
        }
    }
}
