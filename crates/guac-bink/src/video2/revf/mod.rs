//! Bink 2 video revision `f`, the float bitstream of the 18 `KB2f` files,
//! written from docs/native/bink/video2f.md, the sections of video2.md it
//! names as shared and video2f.tables alone (openspec AW.14).
//!
//! `f`'s own rules (the packet's split, per-plane quantisers, its CBPs, DC
//! and AC coding, the float32 dequantiser and transform, the DC-only
//! residual path, its vectors and smoother) live here; the bit reader, the
//! geometry, DC prediction's neighbours, the offered DC, the edge rule for
//! vectors, interpolation and the frame filters' passes are `video2`'s, called
//! rather than copied (video2f.md 1). Alpha, sizes that need padding,
//! quantisers past 15 and frame flag bits 2.1 doesn't list are refused by
//! name; every limit of video2.md 17 and video2f.md 9 is enforced, and the
//! heap a decoder holds is bounded by its declared picture ([`heap_bound`]).

mod decode;
mod recon;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod stats;
mod syntax;
mod tables;
#[cfg(test)]
mod tests;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod writer;

pub use decode::{Decoder, VIDEO_FLAG_ALPHA, VIDEO_FLAG_RANGE, flags, heap_bound, slice_rows};
/// The test-only switches' modes: the shipping build can't name them, and
/// holds the page's arithmetic alone.
#[cfg(any(test, feature = "test-fixtures"))]
pub use recon::{DequantOrder, TransformOps};

use crate::container::Header;
use crate::error::Error;
use crate::frame::Frame;
use crate::video::VideoDecoder;

impl VideoDecoder for Decoder {
    fn decode(&mut self, packet: &[u8], keyframe: bool) -> Result<&Frame, Error> {
        self.decode_packet(packet, keyframe)
    }
}

/// `video::open`'s `KB2f` arm: the decoder, or its refusal by name.
pub fn open(header: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
    let d = Decoder::new(header.width(), header.height(), header.video_flags())?;
    Ok(Box::new(d))
}

#[cfg(test)]
mod tables_check {
    use super::tables::*;
    use crate::tables::assert_table;

    const TEXT: &str = include_str!("../../../../../docs/native/bink/tables/video2f.tables");

    /// Design decision 7: every array the decoder reads equals the page's
    /// table, so a digit retyped or a table regenerated wrong fails here.
    #[test]
    fn every_table_equals_the_page() {
        assert_table(TEXT, "f_dq_code", F_DQ_CODE.as_flattened());
        assert_table(TEXT, "f_ac_level_code0", F_AC_LEVEL_CODE0.as_flattened());
        assert_table(TEXT, "f_ac_level_code1", F_AC_LEVEL_CODE1.as_flattened());
        assert_table(TEXT, "f_ac_run_code0", F_AC_RUN_CODE0.as_flattened());
        assert_table(TEXT, "f_ac_run_code1", F_AC_RUN_CODE1.as_flattened());
        assert_table(TEXT, "f_run_advance", &F_RUN_ADVANCE);
        assert_table(TEXT, "f_scan_luma", &F_SCAN_LUMA);
        assert_table(TEXT, "f_scan_chroma", &F_SCAN_CHROMA);
        assert_table(TEXT, "f_dc_start_base", &F_DC_START_BASE);
        assert_table(TEXT, "f_dc_scale", &F_DC_SCALE);
        assert_table(TEXT, "f_ac_scale", &F_AC_SCALE);
        assert_table(TEXT, "f_mat_luma_intra", &F_MAT_LUMA_INTRA);
        assert_table(TEXT, "f_mat_luma_inter", &F_MAT_LUMA_INTER);
        assert_table(TEXT, "f_mat_chroma", &F_MAT_CHROMA);
        assert_table(TEXT, "f_transform_const", &F_TRANSFORM_CONST);
        assert_table(TEXT, "f_smooth_box", F_SMOOTH_BOX.as_flattened());
        assert_table(TEXT, "f_smooth_par", F_SMOOTH_PAR.as_flattened());
    }

    /// The float tables' decimals, as the file's comments give them: the
    /// bit patterns are those decimals rounded to float32 (k1's decimal is
    /// the page's, not `SQRT_2`).
    #[test]
    #[allow(clippy::approx_constant)]
    fn the_float_tables_hold_their_decimals() {
        let dc = [
            4., 4., 4., 4., 4., 6., 7., 8., 10., 12., 16., 24., 32., 48., 64., 128.,
        ];
        let ac = [
            1., 2., 2.5, 3., 3.5, 4., 6., 7., 8., 12., 16., 24., 32., 48., 64., 128.,
        ];
        for q in 0..16 {
            assert_eq!(f32::from_bits(F_DC_SCALE[q]), dc[q], "dc q {q}");
            assert_eq!(f32::from_bits(F_AC_SCALE[q]), ac[q], "ac q {q}");
        }
        let k: [f32; 7] = [
            1.4142135, 1.847759, 2.613126, 1.0823922, 512.5, 512.0, 0.125,
        ];
        for (i, &v) in k.iter().enumerate() {
            assert_eq!(f32::from_bits(F_TRANSFORM_CONST[i]), v, "constant {i}");
        }
    }

    /// 7.1's tables follow from the kernel `50 - dx^2 - dy^2` (`|dx|, |dy| <=
    /// 5`): for sample column x, the taps x-5 .. x+5 that land in the left,
    /// own and right block, counted (`box`) and summed as `25 - d^2`
    /// (`par`), each row summing to 11 and 165.
    #[test]
    fn the_smoother_tables_follow_from_the_kernel() {
        for x in 0..8i32 {
            let mut b = [0u8; 3];
            let mut p = [0u8; 3];
            for d in -5..=5i32 {
                let col = ((x + d + 8) / 8) as usize;
                b[col] += 1;
                p[col] += (25 - d * d) as u8;
            }
            assert_eq!(F_SMOOTH_BOX[x as usize], b, "box {x}");
            assert_eq!(F_SMOOTH_PAR[x as usize], p, "par {x}");
            assert_eq!(b.iter().map(|&v| u32::from(v)).sum::<u32>(), 11);
            assert_eq!(p.iter().map(|&v| u32::from(v)).sum::<u32>(), 165);
        }
    }
}
