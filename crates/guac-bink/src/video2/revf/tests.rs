//! Element and whole-packet tests against values worked out by hand from
//! video2f.md. Packets come from the writer; each expectation is the page's
//! arithmetic done here (by hand in the comments, or written out again in this
//! file apart from the decoder's), never the decoder's own.

// The loops index the page's grids and tables by the page's own indices
// (grid column i, row j; quantiser q), in the page's order; `K` holds the
// page's decimals for k1 to k4, the first of which is near sqrt(2).
#![allow(clippy::needless_range_loop, clippy::approx_constant)]

use super::super::decode::Geometry;
use super::super::reader::Reader;
use super::super::recon::{grad, predict_dc};
use super::decode::{Decoder, slice_rows};
use super::recon::{
    self, Dequant, DequantOrder, Matrix, SMOOTH_R, Smoother, TransformOps, dc_only, kernel_weight,
};
use super::stats::Stats;
use super::syntax::{self, Codes, MbType, Start};
use super::tables::{
    F_AC_LEVEL_CODE0, F_AC_LEVEL_CODE1, F_AC_RUN_CODE0, F_AC_RUN_CODE1, F_AC_SCALE, F_DC_SCALE,
    F_DC_START_BASE, F_DQ_CODE, F_MAT_CHROMA, F_MAT_LUMA_INTER, F_MAT_LUMA_INTRA, F_SCAN_CHROMA,
    F_SCAN_LUMA, F_SMOOTH_BOX, F_SMOOTH_PAR,
};
use super::writer::{self, AcSpec, FrameSpec, MbSpec, PlaneSpec, VectorSpec};
use crate::bits::BitWriter;
use crate::error::Kind;
use crate::frame::Frame;

/// Bits 14 and 15 with the smoother off: no frame filter runs, so pixels
/// show the reconstruction alone (2.1's `0xc000`).
const PLAIN: u32 = 0xc000;
/// 2.1's `0x20`: the smoother at 32 levels, edge filtering both ways.
const SMOOTH: u32 = 0x20;

/// `luma_block_pos`, the geometry video2f.md 1 shares (video2.md 4).
const LUMA_POS: [usize; 16] = [0, 1, 4, 5, 2, 3, 6, 7, 8, 9, 12, 13, 10, 11, 14, 15];

fn decoder(w: u32, h: u32) -> Decoder {
    Decoder::new(w, h, 0x10).unwrap()
}

fn key(w: u32, h: u32, flags: u32, mbs: Vec<MbSpec>) -> Vec<u8> {
    writer::packet(w, h, true, &FrameSpec::new(flags, mbs))
}

fn inter(w: u32, h: u32, flags: u32, mbs: Vec<MbSpec>) -> Vec<u8> {
    writer::packet(w, h, false, &FrameSpec::new(flags, mbs))
}

/// Internal plane `p` (0 Y, 1 C1 = V, 2 C2 = U) at (x, y), padding included.
fn px(f: &Frame, p: usize, x: usize, y: usize) -> u8 {
    let plane = &f.planes()[[0, 2, 1][p]];
    plane.data()[y * plane.stride() + x]
}

/// Plane `p`'s 8 by 8 block at block column `bx`, row `by`, in raster order.
fn block_of(f: &Frame, p: usize, bx: usize, by: usize) -> [u8; 64] {
    std::array::from_fn(|i| px(f, p, 8 * bx + i % 8, 8 * by + i / 8))
}

fn intra(y: PlaneSpec, c1: PlaneSpec, c2: PlaneSpec) -> MbSpec {
    MbSpec::Intra([y, c1, c2])
}

/// Y levels at quantiser `q` with a slice-start value `start`, chroma zero at
/// quantiser 8.
fn y_start(q: i32, levels: &[i32], start: i32) -> MbSpec {
    intra(
        PlaneSpec {
            start,
            ..PlaneSpec::dc(q, levels)
        },
        PlaneSpec::dc(8, &[0; 4]),
        PlaneSpec::dc(8, &[0; 4]),
    )
}

/// RESIDUAL with no motion and Y levels at quantiser `q`, chroma zero.
fn residual_y(q: i32, levels: &[i32]) -> MbSpec {
    MbSpec::Residual(
        still(),
        [
            PlaneSpec::dc(q, levels),
            PlaneSpec::dc(8, &[0; 4]),
            PlaneSpec::dc(8, &[0; 4]),
        ],
    )
}

fn still() -> VectorSpec {
    VectorSpec::default()
}

fn med(a: i32, b: i32, c: i32) -> i32 {
    a.max(b).min(a.min(b).max(c))
}

// ---- The page's arithmetic, written out again -------------------------------

/// `k1` to `k4` as the page writes them (5.7); `tables_check` holds the
/// table's bit patterns to these decimals.
const K: [f32; 4] = [1.414_213_5, 1.847_759, 2.613_126, 1.082_392_2];

/// 5.7's pass from the page (`v` 0), and three plausible regroupings for the
/// tests to tell apart: `h*k3 + (z2 - s)` (1), `f*k4 - (z2 - o2)` (2) and
/// `x2*k1 - x6*k1 - a` (3). `v` 4 is the open reference's keyframe pass
/// (video2f.md 11 item 4, F13): `b`, `o1` and `o3` each with one
/// multiply-add in float64 rounded once to float32.
fn variant_pass(x: [f32; 8], v: usize) -> [f32; 8] {
    let [k1, k2, k3, k4] = K;
    let fma = |a: f32, b: f32, c: f32| (f64::from(a) * f64::from(b) + f64::from(c)) as f32;
    let a = x[2] + x[6];
    let b = if v == 3 {
        x[2] * k1 - x[6] * k1 - a
    } else if v == 4 {
        fma(x[2] - x[6], k1, -a)
    } else {
        (x[2] - x[6]) * k1 - a
    };
    let (c, d) = (x[0] + x[4], x[0] - x[4]);
    let (g, h) = (x[3] + x[5], x[3] - x[5]);
    let (e, f) = (x[1] + x[7], x[1] - x[7]);
    let (e0, e3, e1, e2) = (c + a, c - a, d + b, d - b);
    let s = e + g;
    let z1 = (e - g) * k1;
    let z2 = (f - h) * k2;
    let o1 = if v == 1 {
        h * k3 + (z2 - s)
    } else if v == 4 {
        fma(h, k3, z2) - s
    } else {
        (h * k3 + z2) - s
    };
    let o2 = z1 - o1;
    let o3 = if v == 2 {
        f * k4 - (z2 - o2)
    } else if v == 4 {
        fma(f, k4, -z2) + o2
    } else {
        ((f * k4) - z2) + o2
    };
    [
        e0 + s,
        e1 + o1,
        e2 + o2,
        e3 - o3,
        e3 + o3,
        e2 - o2,
        e1 - o1,
        e0 - s,
    ]
}

fn page_pass(x: [f32; 8]) -> [f32; 8] {
    variant_pass(x, 0)
}

/// Two passes of `pass`, columns first (the page) or rows first.
fn idct_with(coef: &[f32; 64], pass: impl Fn([f32; 8]) -> [f32; 8], cols_first: bool) -> [f32; 64] {
    let mut m = [0f32; 64];
    let mut out = [0f32; 64];
    if cols_first {
        for c in 0..8 {
            let o = pass(std::array::from_fn(|r| coef[8 * r + c]));
            for r in 0..8 {
                m[8 * r + c] = o[r];
            }
        }
        for r in 0..8 {
            out[8 * r..8 * r + 8].copy_from_slice(&pass(std::array::from_fn(|c| m[8 * r + c])));
        }
    } else {
        for r in 0..8 {
            m[8 * r..8 * r + 8].copy_from_slice(&pass(std::array::from_fn(|c| coef[8 * r + c])));
        }
        for c in 0..8 {
            let o = pass(std::array::from_fn(|r| m[8 * r + c]));
            for r in 0..8 {
                out[8 * r + c] = o[r];
            }
        }
    }
    out
}

/// 5.7: down each column, then along each row; (r, c) at `8r + c`.
fn page_idct(coef: &[f32; 64]) -> [f32; 64] {
    idct_with(coef, page_pass, true)
}

fn mat(m: usize) -> &'static [u32; 64] {
    [&F_MAT_LUMA_INTRA, &F_MAT_LUMA_INTER, &F_MAT_CHROMA][m]
}

/// 5.6: `float32(v) * float32(f_ac_scale[q] * M[pos])`.
fn page_coef(m: usize, q: usize, pos: usize, v: i32) -> f32 {
    v as f32 * (f32::from_bits(F_AC_SCALE[q]) * f32::from_bits(mat(m)[pos]))
}

/// The patch's order, `(v * f_ac_scale[q]) * M[pos]`.
fn patch_coef(m: usize, q: usize, pos: usize, v: i32) -> f32 {
    (v as f32 * f32::from_bits(F_AC_SCALE[q])) * f32::from_bits(mat(m)[pos])
}

/// An intra block's 64 samples from its DC and its levels (scan index,
/// level) by 5.6 (with `coef` the product), 5.7 and 5.8.
fn intra_block_with(
    dc: i32,
    scan: &[u8; 64],
    levels: &[(usize, i32)],
    coef_of: impl Fn(usize, i32) -> f32,
) -> [u8; 64] {
    let mut coef = [0f32; 64];
    coef[0] = dc as f32 * 0.125 + 512.5;
    for &(i, v) in levels {
        let pos = usize::from(scan[i]);
        coef[pos] = coef_of(pos, v);
    }
    page_idct(&coef).map(|o| ((o - 512.0) as i32).clamp(0, 255) as u8)
}

fn page_intra_block(dc: i32, m: usize, q: usize, scan: &[u8; 64], lv: &[(usize, i32)]) -> [u8; 64] {
    intra_block_with(dc, scan, lv, |pos, v| page_coef(m, q, pos, v))
}

/// A residual block on a flat prediction by 5.8's transform path.
fn page_add_block(
    pred: u8,
    dc: i32,
    m: usize,
    q: usize,
    scan: &[u8; 64],
    lv: &[(usize, i32)],
) -> [u8; 64] {
    let mut coef = [0f32; 64];
    coef[0] = dc as f32 * 0.125 + 512.5;
    for &(i, v) in lv {
        let pos = usize::from(scan[i]);
        coef[pos] = page_coef(m, q, pos, v);
    }
    page_idct(&coef).map(|o| ((f32::from(pred) + (o - 512.0)) as i32).clamp(0, 255) as u8)
}

/// The smallest DC width holding the levels (the writer's choice, 5.4).
fn width_of(levels: &[i32]) -> u32 {
    32 - levels
        .iter()
        .map(|v| v.unsigned_abs())
        .max()
        .unwrap_or(0)
        .leading_zeros()
}

// ---- 2. The packet and its slices -------------------------------------------

#[test]
fn slice_rows_follow_the_page_formula() {
    let rows = |h| slice_rows(&Geometry::new(32, h));
    // ((H/2 + 16) & ~31) / 32: 10 of 19, 10 of 20, 11 of 22, the one row.
    assert_eq!(rows(608), [0, 10, 19]);
    assert_eq!(rows(640), [0, 10, 20]);
    assert_eq!(rows(704), [0, 11, 22]);
    assert_eq!(rows(32), [0, 1, 1], "32 lines: slice 2 empty");
    // `g`'s floor of half would give 9 at 608 and 2 at 160.
    assert_eq!(rows(160), [0, 3, 5]);
    assert_eq!(rows(96), [0, 2, 3]);
}

/// Slice 2 starts on the next 32-bit boundary, where its offset word points,
/// with fresh state: its first macroblock reads a start value and predicts
/// nothing from the row above. Slice 1 runs at DC 1104 (138: a start value of
/// 8 at q 8, DC scale 10), slice 2 at 1024 (128).
#[test]
fn the_second_slice_starts_on_its_word_with_fresh_state() {
    for (h, split) in [(608u32, 10usize), (640, 10), (704, 11)] {
        let mbh = h as usize / 32;
        let mbs = (0..mbh)
            .map(|y| {
                if y == 0 {
                    y_start(8, &[0; 16], 8)
                } else {
                    MbSpec::flat(8, 0, 0, 0)
                }
            })
            .collect();
        let p = key(32, h, PLAIN, mbs);
        let mut d = decoder(32, h);
        let f = d.decode_packet(&p, true).unwrap().clone();
        let edge = 32 * split;
        assert_eq!(px(&f, 0, 5, edge - 1), 138, "h {h}: slice 1's last row");
        assert_eq!(px(&f, 0, 5, edge), 128, "h {h}: slice 2's first row");
        assert_eq!(px(&f, 0, 31, 32 * mbh - 1), 128, "h {h}: the last row");
        let bits = d.frame_bits();
        let word = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
        assert_eq!(bits.slice_starts, vec![64, 8 * u64::from(word)], "h {h}");
        assert_eq!(bits.slice_starts[1] % 32, 0);
        assert!(bits.slice_starts[1] - bits.slice_ends[0] < 32, "h {h}");
        assert!(bits.end <= 8 * p.len() as u64 && 8 * p.len() as u64 - bits.end < 32);
    }
    // 32 lines: one slice, the offset word 0 and read by nothing.
    let p = key(32, 32, PLAIN, vec![MbSpec::flat(8, 0, 0, 0)]);
    assert_eq!(&p[4..8], &[0; 4]);
    let mut d = decoder(32, 32);
    d.decode_packet(&p, true).unwrap();
    assert_eq!(d.frame_bits().slice_starts, vec![64]);
}

#[test]
fn frame_flag_bits_the_page_does_not_list_are_refused() {
    let mbs = || vec![MbSpec::flat(8, 0, 0, 0)];
    for bit in (8..=13).chain(16..=31) {
        let p = key(32, 32, 1 << bit, mbs());
        let e = decoder(32, 32).decode_packet(&p, true).unwrap_err();
        assert_eq!(e.field(), "frame flags", "bit {bit}");
        assert!(
            matches!(e.kind(), Kind::Unsupported(w) if w.contains("2.1")),
            "bit {bit}"
        );
    }
    for flags in [0, 0x20, 0xc000, 0xff, 0x4000, 0x8000, 0xc0ff] {
        let p = key(32, 32, flags, mbs());
        decoder(32, 32)
            .decode_packet(&p, true)
            .unwrap_or_else(|e| panic!("{flags:#x}: {e}"));
    }
}

#[test]
fn open_refuses_alpha_other_video_flags_and_padded_sizes_by_name() {
    let named = |r: Result<Decoder, crate::Error>, field: &str, words: &str| {
        let e = r.err().expect("refused");
        assert_eq!(e.field(), field);
        match e.kind() {
            Kind::Unsupported(w) => assert!(w.contains(words), "{w}"),
            k => panic!("{k:?}"),
        }
    };
    named(Decoder::new(32, 32, 0x10 | 1 << 20), "video flags", "alpha");
    for vf in [0x1, 0x2, 0x20, 0x8000_0010] {
        named(Decoder::new(32, 32, vf), "video flags", "does not list");
    }
    // A multiple of 16 that isn't of 32 needs padding too (video2.md 4's PH,
    // video2f.md 2), either way.
    named(Decoder::new(48, 32, 0x10), "picture size", "multiple of 32");
    named(Decoder::new(32, 48, 0x10), "picture size", "multiple of 32");
    named(Decoder::new(32, 40, 0x10), "picture size", "multiple of 32");
    for (w, h) in [(0, 32), (32, 0), (4128, 32)] {
        let e = Decoder::new(w, h, 0).err().expect("refused");
        assert!(
            matches!(e.kind(), Kind::OutOfRange { max: 4096, .. }),
            "{w}x{h}"
        );
    }
    assert!(Decoder::new(4096, 4096, 0).is_ok());
    assert!(
        Decoder::new(32, 32, 0).is_ok(),
        "video flags 0: limited range"
    );
}

/// AW.180 for `f` (AW.225): width and height are refused a side at a time,
/// each by its own field and value against container.md's 1 to 4,096, before
/// `f`'s own multiple-of-32 rule, which keeps its name.
#[test]
fn a_size_out_of_range_is_refused_naming_its_side() {
    for (w, h, field, value) in [
        (0, 96, "width", 0),
        (96, 0, "height", 0),
        (0, 0, "width", 0),
        (5000, 96, "width", 5000),
        (96, 5000, "height", 5000),
        (4097, 4096, "width", 4097),
        (4096, 4097, "height", 4097),
        (4128, 32, "width", 4128),
    ] {
        let Err(e) = Decoder::new(w, h, 0x10) else {
            panic!("{w} by {h} opened")
        };
        assert_eq!(e.field(), field, "{w} by {h}");
        assert_eq!(
            e.kind(),
            &Kind::OutOfRange {
                value,
                min: 1,
                max: 4096
            },
            "{w} by {h}"
        );
    }
    for (w, h) in [(32, 32), (4096, 4096), (32, 4096), (4096, 32)] {
        assert!(Decoder::new(w, h, 0x10).is_ok(), "{w} by {h}");
    }
    let e = Decoder::new(48, 4096, 0x10)
        .err()
        .expect("48 needs padding");
    assert_eq!(e.field(), "picture size");
    assert!(matches!(e.kind(), Kind::Unsupported(w) if w.contains("multiple of 32")));
}

/// AW.181 for `f` (AW.225): a refusal inside the slices leaves
/// [`Decoder::frame_bits`] as the last decoded frame's, never the refused
/// frame's partial starts and ends. A keyframe then an inter frame of 64 by
/// 96 (two slices), then each refusal after the keyframe: a cut in slice 1, a
/// cut in slice 2 and the last macroblock's quantiser past 15.
#[test]
fn a_refusal_in_the_slices_keeps_the_last_decoded_record() {
    let (w, h) = (64u32, 96u32);
    let k1 = key(
        w,
        h,
        PLAIN,
        (0..6).map(|i| MbSpec::flat(8, i - 2, 1, -1)).collect(),
    );
    let inter_mbs = |last: MbSpec| {
        let mut mbs: Vec<MbSpec> = (0..5).map(|i| residual_y(4 + i, &[i - 1; 16])).collect();
        mbs.push(last);
        inter(w, h, PLAIN, mbs)
    };
    let m1 = inter_mbs(residual_y(9, &[3; 16]));
    let mut d = decoder(w, h);
    d.decode_packet(&k1, true).unwrap();
    let k1_bits = d.frame_bits().clone();
    d.decode_packet(&m1, false).unwrap();
    let m1_bits = d.frame_bits().clone();
    assert_ne!(k1_bits, m1_bits);
    assert_eq!(m1_bits.slice_starts.len(), 2, "two slices");
    let mid = |k: usize| ((m1_bits.slice_starts[k] + m1_bits.slice_ends[k]) / 2 / 8) as usize;
    let quantiser = inter_mbs(intra(
        PlaneSpec::dc(8, &[0; 16]),
        PlaneSpec::dc(16, &[0; 4]),
        PlaneSpec::dc(8, &[0; 4]),
    ));
    for (bad, field) in [
        (&m1[..mid(0)], "macroblock"),
        (&m1[..mid(1)], "macroblock"),
        (&quantiser[..], "quantiser"),
    ] {
        let mut d = decoder(w, h);
        d.decode_packet(&k1, true).unwrap();
        let e = d.decode_packet(bad, false).unwrap_err();
        assert_eq!(e.field(), field);
        assert_eq!(d.frame_bits(), &k1_bits, "{field}");
    }
}

/// Video2.md 17's refusals: a packet under its two words, an inter frame with
/// nothing before it, a macroblock read past the packet, a slice starting
/// past it. Each keeps the reference: the SKIP frame after them shows the
/// last frame that decoded.
#[test]
fn short_packets_missing_references_and_overreads_are_refused() {
    let mut d = decoder(32, 640);
    let skip = inter(32, 640, PLAIN, vec![MbSpec::Skip; 20]);
    let e = d.decode_packet(&skip, false).unwrap_err();
    assert_eq!(e.field(), "reference");
    let e = d.decode_packet(&[0; 7], true).unwrap_err();
    assert_eq!((e.field(), e.kind()), ("packet header", &Kind::Truncated));
    let mbs = (0..20)
        .map(|y| y_start(8, &[0; 16], if y == 0 { 8 } else { 0 }))
        .collect();
    let good = key(32, 640, PLAIN, mbs);
    let first = d.decode_packet(&good, true).unwrap().clone();
    let bits = d.frame_bits().clone();
    // Cut inside slice 1's first macroblock: reads past the end.
    let e = d.decode_packet(&good[..12], true).unwrap_err();
    assert_eq!((e.field(), e.kind()), ("macroblock", &Kind::Truncated));
    // Cut just after slice 1's last bit, short of the boundary slice 2
    // starts on.
    let cut = bits.slice_ends[0].div_ceil(8) as usize;
    assert!(
        8 * (cut as u64) < bits.slice_starts[1],
        "the cut must fall short"
    );
    let e = d.decode_packet(&good[..cut], true).unwrap_err();
    assert_eq!((e.field(), e.kind()), ("slice start", &Kind::Truncated));
    let after = d.decode_packet(&skip, false).unwrap();
    assert_eq!(after, &first, "the refusals kept the reference");
}

/// A packet shorter than its two header words, refused once a frame has
/// decoded, keeps that frame as the reference (video2.md 17, which
/// video2f.md 9 keeps): after each length 0 to 7, as a keyframe and as an
/// inter frame, a SKIP frame shows the keyframe.
#[test]
fn a_refused_short_packet_keeps_the_reference() {
    let mut d = decoder(64, 64);
    let k = key(
        64,
        64,
        PLAIN,
        vec![
            MbSpec::flat(8, 3, 1, -1),
            MbSpec::flat(9, -2, 0, 0),
            MbSpec::flat(4, 1, 1, 1),
            MbSpec::flat(12, 0, 2, 0),
        ],
    );
    let first = d.decode_packet(&k, true).unwrap().clone();
    let skip = inter(64, 64, PLAIN, vec![MbSpec::Skip; 4]);
    for len in 0..8 {
        for keyframe in [true, false] {
            let e = d.decode_packet(&k[..len], keyframe).unwrap_err();
            assert_eq!(
                (e.field(), e.kind()),
                ("packet header", &Kind::Truncated),
                "{len} bytes"
            );
            let after = d.decode_packet(&skip, false).unwrap_or_else(|e| {
                panic!("{len} bytes, keyframe {keyframe}: the next frame refused: {e}")
            });
            assert_eq!(after, &first, "{len} bytes, keyframe {keyframe}");
        }
    }
}

/// A packet cut short is refused as a read past its end (video2.md 5 and 17,
/// which video2f.md 9 keeps), at the packet's last bit, whatever the field
/// the cut lands in. Reads past the end are zeros, and an all-zero
/// `f_dq_code` is +8: a quantiser read there is 16 when its pair's is 8 (every
/// row's start, section 3), so the quantiser check must not answer first.
/// Every cut of three packets: one macroblock (C1's quantiser read whole from
/// zeros at most cuts), four with quantisers 0 to 15 and AC, and an inter
/// frame of RESIDUAL macroblocks. A cut that keeps every bit the decode reads
/// decodes as the whole packet does.
#[test]
fn a_cut_packet_is_refused_as_truncated_at_its_end() {
    use crate::error::At;
    let ac = |block: usize| AcSpec {
        block,
        codebook: block % 2 == 1,
        levels: vec![(1, 7), (4, -3)],
    };
    let plane = |q: i32, n: usize| PlaneSpec {
        ac: vec![ac(n - 1)],
        ..PlaneSpec::dc(q, &vec![2; n])
    };
    let quads = |qs: [i32; 4]| {
        qs.map(|q| intra(plane(q, 16), plane(15 - q, 4), plane(q / 2, 4)))
            .to_vec()
    };
    let packets = [
        (32, 32, true, vec![MbSpec::flat(8, 3, 1, -2)]),
        (64, 64, true, quads([0, 7, 12, 15])),
        (
            64,
            64,
            false,
            (0..4)
                .map(|i| {
                    MbSpec::Residual(
                        VectorSpec::deltas([[i, -i]; 4]),
                        [plane(9 + i, 16), plane(8, 4), plane(4 * i, 4)],
                    )
                })
                .collect(),
        ),
    ];
    let mut refused = 0;
    for (w, h, keyframe, mbs) in packets {
        let p = writer::packet(w, h, keyframe, &FrameSpec::new(PLAIN, mbs));
        let start = || {
            let mut d = decoder(w, h);
            if !keyframe {
                d.decode_packet(&key(w, h, PLAIN, quads([8, 3, 5, 1])), true)
                    .unwrap();
            }
            d
        };
        let whole = start().decode_packet(&p, keyframe).unwrap().clone();
        for cut in 8..p.len() {
            match start().decode_packet(&p[..cut], keyframe) {
                Ok(f) => assert_eq!(f, &whole, "{w}x{h} cut at {cut}"),
                Err(e) => {
                    refused += 1;
                    let got = (e.field(), e.kind(), e.at());
                    if e.field() == "slice start" {
                        assert_eq!(got.1, &Kind::Truncated, "{w}x{h} cut at {cut}");
                    } else {
                        assert_eq!(
                            got,
                            (
                                "macroblock",
                                &Kind::Truncated,
                                Some(At::Bit(8 * cut as u64))
                            ),
                            "{w}x{h} cut at {cut}: {e}"
                        );
                    }
                }
            }
        }
    }
    assert!(refused > 40, "{refused} cuts refused");
}

// ---- 3. State ---------------------------------------------------------------

/// Six quantisers, 8 at every macroblock row. Rows 0 and 1 of one slice
/// (32 by 96): Y at q 12 in both, written as +4 from 8 each row, so a
/// decoder that carried 12 into row 1 reads 16 and refuses. Row 0's block 0
/// adds 1 level x 32 to 1024 (1056, 132); row 1's block 0 predicts from the
/// block above and adds 32 again (1088, 136). C1 at q 3 and C2 at q 15 (DC
/// scales 4 and 128): 1028 (128.5 + 0.5, 129) and 1152 (144); one quantiser
/// shared by the planes would read C1 at 7 and C2 at 14.
#[test]
fn quantisers_restart_every_row_and_are_kept_per_plane() {
    let mut y = [0; 16];
    y[0] = 1;
    let row0 = intra(
        PlaneSpec::dc(12, &y),
        PlaneSpec::dc(3, &[1, 0, 0, 0]),
        PlaneSpec::dc(15, &[1, 0, 0, 0]),
    );
    let row1 = intra(
        PlaneSpec::dc(12, &y),
        PlaneSpec::dc(8, &[0; 4]),
        PlaneSpec::dc(8, &[0; 4]),
    );
    let p = key(32, 96, PLAIN, vec![row0, row1, MbSpec::flat(8, 0, 0, 0)]);
    let f = decoder(32, 96).decode_packet(&p, true).unwrap().clone();
    assert_eq!(px(&f, 0, 3, 3), 132);
    assert_eq!(px(&f, 0, 3, 35), 136);
    assert_eq!(px(&f, 1, 3, 3), 129);
    assert_eq!(px(&f, 2, 3, 3), 144);
}

/// The kinds keep their own quantisers too: RESIDUAL Y at q 2, INTRA Y at q
/// 12, RESIDUAL Y at q 2 again (a delta of 0 from the residual pair's 2).
/// Level 3 at q 2 is a residual DC of 12 everywhere, which a DC-only
/// quadrant adds as 1 (129 on a flat 128); a decoder sharing the kinds would
/// read q 6 the third time (DC 21, adding 3). The INTRA blocks predict from
/// the offered DC on their left (8 x 129 = 1032, 129).
#[test]
fn intra_and_residual_quantisers_are_apart() {
    let mut d = decoder(96, 32);
    d.decode_packet(&key(96, 32, PLAIN, vec![MbSpec::flat(8, 0, 0, 0); 3]), true)
        .unwrap();
    let mut y = [0; 16];
    y[0] = 3;
    let mid = intra(
        PlaneSpec::dc(12, &[0; 16]),
        PlaneSpec::dc(8, &[0; 4]),
        PlaneSpec::dc(8, &[0; 4]),
    );
    let p = inter(
        96,
        32,
        PLAIN,
        vec![residual_y(2, &y), mid, residual_y(2, &y)],
    );
    let f = d.decode_packet(&p, false).unwrap();
    for x in [0, 31, 32, 63, 64, 95] {
        assert_eq!(px(f, 0, x, 17), 129, "x {x}");
    }
}

/// Section 3's six CBP histories through the decoder: each (plane, kind) pair
/// reads its CBP against its own last one in the row, from 0 at every row,
/// and the writer codes each CBP against the same state (`11`, `10`, nibbles
/// off the last's nibble 1, codebook bits kept: 5.1, 5.2). The cases:
/// - keyframe row 0: Y 0x0030_0031, `11`, 0x0001_0031 by `10`; C1
///   0x0005_0005, `11`, 0x0005_0007 keeping the last's codebook bits;
/// - row 1 opens flat (`11` against a fresh 0); slice 2's row codes Y
///   0x0010_0030, then 0x0011_0033 with nibbles and codebook bits off it;
/// - inter frame: RESIDUAL, INTRA of zero CBPs (`11` against its kind's 0),
///   the same RESIDUAL by `11`, and row 1 opening RESIDUAL `11` against 0.
///
/// 96 by 96 at q 8, DC levels 0: every DC 1024, a block without AC flat 128,
/// each residual AC block on a flat 128 (5.8's transform path).
#[test]
fn cbp_histories_carry_along_a_row_restart_every_row_and_keep_kinds_apart() {
    let (w, h) = (96u32, 96u32);
    let lv = vec![(1, 5), (3, -4), (9, 7)];
    let plane = |acs: &[(usize, bool)]| PlaneSpec {
        ac: acs
            .iter()
            .map(|&(block, codebook)| AcSpec {
                block,
                codebook,
                levels: lv.clone(),
            })
            .collect(),
        ..PlaneSpec::dc(8, &[])
    };
    type Acs = [&'static [(usize, bool)]; 3];
    let none: Acs = [&[], &[], &[]];
    let key_acs: [Acs; 9] = [
        [
            &[(0, false), (4, true), (5, true)],
            &[(0, true), (2, true)],
            &[],
        ],
        [
            &[(0, false), (4, true), (5, true)],
            &[(0, true), (2, true)],
            &[],
        ],
        [
            &[(0, true), (4, false), (5, false)],
            &[(0, true), (1, false), (2, true)],
            &[(3, true)],
        ],
        none,
        [&[(4, false)], &[], &[]],
        none,
        [&[(4, true), (5, false)], &[], &[]],
        [&[(0, true), (1, false), (4, true), (5, false)], &[], &[]],
        none,
    ];
    let cbp = |acs: &[(usize, bool)]| plane(acs).cbp();
    assert_eq!(
        [key_acs[0][0], key_acs[2][0], key_acs[6][0], key_acs[7][0]].map(cbp),
        [0x0030_0031, 0x0001_0031, 0x0010_0030, 0x0011_0033]
    );
    assert_eq!(
        [key_acs[0][1], key_acs[2][1], key_acs[2][2]].map(cbp),
        [0x0005_0005, 0x0005_0007, 0x0008_0008]
    );
    let mbs = key_acs
        .iter()
        .map(|a| intra(plane(a[0]), plane(a[1]), plane(a[2])))
        .collect();
    let mut d = decoder(w, h);
    let k = d
        .decode_packet(&key(w, h, PLAIN, mbs), true)
        .unwrap()
        .clone();
    // Block `b` of plane `p` in macroblock `mb`: its block column and row.
    let place = |mb: usize, p: usize, b: usize| {
        let (mx, my) = (mb % 3, mb / 3);
        if p == 0 {
            (4 * mx + LUMA_POS[b] % 4, 4 * my + LUMA_POS[b] / 4)
        } else {
            (2 * mx + b % 2, 2 * my + b / 2)
        }
    };
    let scan = |p: usize| if p == 0 { &F_SCAN_LUMA } else { &F_SCAN_CHROMA };
    let matrix = |p: usize, residual: bool| match (p, residual) {
        (0, false) => 0,
        (0, true) => 1,
        _ => 2,
    };
    for (mb, acs) in key_acs.iter().enumerate() {
        for p in 0..3 {
            for b in 0..if p == 0 { 16 } else { 4 } {
                let (bx, by) = place(mb, p, b);
                let want = if acs[p].iter().any(|a| a.0 == b) {
                    page_intra_block(1024, matrix(p, false), 8, scan(p), &lv)
                } else {
                    [128; 64]
                };
                assert_eq!(
                    block_of(&k, p, bx, by),
                    want,
                    "keyframe mb {mb} plane {p} block {b}"
                );
            }
        }
    }
    let res = |acs: Acs| MbSpec::Residual(still(), [plane(acs[0]), plane(acs[1]), plane(acs[2])]);
    let res_acs: Acs = [&[(8, true), (9, false)], &[(3, true)], &[]];
    assert_eq!(
        [res_acs[0], res_acs[1]].map(cbp),
        [0x0100_0300, 0x0008_0008]
    );
    let mut mbs = vec![MbSpec::Skip; 9];
    mbs[0] = res(res_acs);
    mbs[1] = MbSpec::flat(8, 0, 0, 0);
    mbs[2] = res(res_acs);
    mbs[3] = res(none);
    let f = d.decode_packet(&inter(w, h, PLAIN, mbs), false).unwrap();
    for mb in (0..9).filter(|&mb| mb != 1) {
        let acs = if mb == 0 || mb == 2 { res_acs } else { none };
        for p in 0..3 {
            for b in 0..if p == 0 { 16 } else { 4 } {
                let (bx, by) = place(mb, p, b);
                let want = if acs[p].iter().any(|a| a.0 == b) {
                    page_add_block(128, 0, matrix(p, true), 8, scan(p), &lv)
                } else {
                    block_of(&k, p, bx, by)
                };
                assert_eq!(
                    block_of(f, p, bx, by),
                    want,
                    "inter mb {mb} plane {p} block {b}"
                );
            }
        }
    }
}

// ---- 4. Macroblock types ----------------------------------------------------

/// A 64 by 32 keyframe: macroblock 0 at DC 1104 (138), macroblock 1 a level
/// of -4 at q 8 (-40) on its left neighbour's 1104, so 1064 (133) throughout
/// (each block's gradient keeps the column on its left at 1104 and the row
/// above at 1064). Then SKIP copies; MOTION moves by (-64, 0) half pels (the
/// deltas -64, 0, -64, 0 predict to -64 in all four quadrants: c1 = 0 +
/// med(0, -64, -64)), the left macroblock in whole pels; INTRA in an inter
/// frame reads a start value (+16 levels x 10: 1184, 148); RESIDUAL adds a
/// DC of 5 x 4 = 20 to every luma block (R = 3); and an INTRA block predicts
/// from the offered DC of the block on its left.
#[test]
fn each_macroblock_type() {
    let mut d = decoder(64, 32);
    let mut m1 = [0; 16];
    m1[0] = -4;
    let p = key(
        64,
        32,
        PLAIN,
        vec![y_start(8, &[0; 16], 8), y_start(8, &m1, 0)],
    );
    let k = d.decode_packet(&p, true).unwrap().clone();
    assert_eq!((px(&k, 0, 0, 0), px(&k, 0, 31, 31)), (138, 138));
    assert_eq!((px(&k, 0, 32, 0), px(&k, 0, 63, 31)), (133, 133));
    assert_eq!(px(&k, 1, 20, 3), 128);
    let motion = VectorSpec::deltas([[-64, 0], [0, 0], [-64, 0], [0, 0]]);
    let p = inter(64, 32, PLAIN, vec![MbSpec::Skip, MbSpec::Motion(motion)]);
    let a = d.decode_packet(&p, false).unwrap().clone();
    assert_eq!(block_of(&a, 0, 0, 0), block_of(&k, 0, 0, 0), "SKIP copies");
    assert_eq!(px(&a, 0, 40, 5), 138, "MOTION brought macroblock 0 across");
    assert_eq!(px(&a, 0, 63, 31), 138);
    assert_eq!(d.vector(3, 1), [-64, 0]);
    let mut r = [0; 16];
    r[0] = 5;
    let p = inter(
        64,
        32,
        PLAIN,
        vec![y_start(8, &[0; 16], 16), residual_y(0, &r)],
    );
    let b = d.decode_packet(&p, false).unwrap().clone();
    assert_eq!(px(&b, 0, 0, 0), 148, "INTRA with a start value");
    assert_eq!(px(&b, 0, 40, 5), 141, "RESIDUAL: 138 + 3");
    assert_eq!(px(&b, 1, 20, 3), 128);
    // RESIDUAL on the left adds 3 to B's 148 (151, offered 1208); the INTRA
    // macroblock beside it predicts every block from that: 151 throughout.
    let p = inter(
        64,
        32,
        PLAIN,
        vec![residual_y(0, &r), MbSpec::flat(8, 0, 0, 0)],
    );
    let c = d.decode_packet(&p, false).unwrap();
    assert_eq!(px(c, 0, 5, 5), 151);
    assert_eq!(px(c, 0, 40, 5), 151, "the offered DC, not 1024 or B's 1184");
}

#[test]
fn the_type_is_two_bits() {
    for (v, t) in [
        (0, MbType::Intra),
        (1, MbType::Skip),
        (2, MbType::Motion),
        (3, MbType::Residual),
    ] {
        let mut w = BitWriter::new();
        w.put(2, v);
        w.put(1, 1);
        let b = w.finish();
        let mut r = Reader::new(&b, 0);
        assert_eq!(syntax::mb_type(&mut r), t);
        assert_eq!(r.pos(), 2);
    }
}

// ---- 5.1, 5.2 CBPs ----------------------------------------------------------

/// What `f` reads from `bits` (each `(n, value)`), and the bits it took.
fn read_with<T>(bits: &[(u32, u32)], f: impl FnOnce(&mut Reader<'_>) -> T) -> (T, u64) {
    let mut w = BitWriter::new();
    for &(n, v) in bits {
        w.put(n, v);
    }
    w.put(32, 0);
    let b = w.finish();
    let mut r = Reader::new(&b, 0);
    let v = f(&mut r);
    (v, r.pos())
}

#[test]
fn luma_cbp_paths() {
    let luma = |prev: u32, bits: &[(u32, u32)]| read_with(bits, |r| syntax::luma_cbp(r, prev));
    // 11: all of prev, codebook bits included.
    assert_eq!(luma(0x1234_5678, &[(1, 1), (1, 1)]), (0x1234_5678, 2));
    // 10: prev's low half, then the codebook bits. prev 0x00a0_f213: nibbles
    // 3, 1, 2, f. Nibble 0 (two set): a 1 keeps h, which starts at nibble 1
    // of prev's upper half (0xa): 0xa & 3 = 2. Nibble 1 (one set): no prefix,
    // a bit for its set bit: 1. Nibble 2 (one set): 0. Nibble f: a 0, then
    // bits 1, 0, 1, 1: 0xd.
    let bits = [
        (1, 1),
        (1, 0),
        (1, 1),
        (1, 1),
        (1, 0),
        (1, 0),
        (1, 1),
        (1, 0),
        (1, 1),
        (1, 1),
    ];
    assert_eq!(luma(0x00a0_f213, &bits), (0xd012_f213, 10));
    // 0: nibbles from nibble 1 of prev (0xa, not 5): repeat, 3, repeat, 0;
    // then h from 0: nibble a (two set): a 0 and bits 1, 1: 0xa; nibbles 3
    // and 3: keep, so 0xa & 3 = 2 twice; nibble 0: 0.
    let bits = [
        (1, 0),
        (1, 1),
        (1, 0),
        (4, 3),
        (1, 1),
        (1, 0),
        (4, 0),
        (1, 0),
        (1, 1),
        (1, 1),
        (1, 1),
        (1, 1),
    ];
    assert_eq!(luma(0x0000_00a5, &bits), (0x022a_033a, 18));
}

#[test]
fn chroma_cbp_paths() {
    let chroma = |prev: u32, bits: &[(u32, u32)]| read_with(bits, |r| syntax::chroma_cbp(r, prev));
    assert_eq!(chroma(0x0009_000b, &[(1, 1), (1, 1)]), (0x0009_000b, 2));
    // 10 on prev 0x000d_0007: low 7 (three set), a 1 keeps prev's codebook
    // bits masked by it, 0xd & 7 = 5.
    assert_eq!(
        chroma(0x000d_0007, &[(1, 1), (1, 0), (1, 1)]),
        (0x0005_0007, 3)
    );
    // The same with a 0: a bit for each of 1, 2 and 4: 0, 1, 1.
    let bits = [(1, 1), (1, 0), (1, 0), (1, 0), (1, 1), (1, 1)];
    assert_eq!(chroma(0x000d_0007, &bits), (0x0006_0007, 6));
    // 0, low 6 (two set), a 0, then bits for 2 and 4: 1, 0.
    let bits = [(1, 0), (4, 6), (1, 0), (1, 1), (1, 0)];
    assert_eq!(chroma(0x000f_000f, &bits), (0x0002_0006, 8));
    // A low of 0 reads nothing more; one set bit reads no prefix.
    assert_eq!(chroma(0x000f_000f, &[(1, 0), (4, 0)]), (0, 5));
    assert_eq!(chroma(0, &[(1, 0), (4, 8), (1, 1)]), (0x0008_0008, 6));
}

/// The writer's CBPs read back as asked, from random histories: every
/// whole-packet test stands on the writer.
#[test]
fn the_writers_cbps_read_back() {
    let mut s = 0x1234_5678_9abc_def0u64;
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s as u32
    };
    for _ in 0..2000 {
        let (prev_lo, want_lo) = (next() & 0xffff, next() & 0xffff);
        let prev = prev_lo | (next() & prev_lo) << 16;
        let want = want_lo | (next() & want_lo) << 16;
        let reuse = want_lo | ((prev >> 16) & want_lo) << 16;
        for (p, wv) in [(prev, want), (prev, prev), (prev, reuse)] {
            let mut w = BitWriter::new();
            writer::put_luma_cbp(&mut w, p, wv);
            let b = w.finish_words();
            assert_eq!(
                syntax::luma_cbp(&mut Reader::new(&b, 0), p),
                wv,
                "{p:#x} {wv:#x}"
            );
        }
        let chroma = |v: u32| (v & 0xf) | (v >> 16 & v & 0xf) << 16;
        let (cp, cw) = (chroma(prev), chroma(want));
        let mut w = BitWriter::new();
        writer::put_chroma_cbp(&mut w, cp, cw);
        let b = w.finish_words();
        assert_eq!(
            syntax::chroma_cbp(&mut Reader::new(&b, 0), cp),
            cw,
            "{cp:#x} {cw:#x}"
        );
    }
}

// ---- 5.3 Quantiser ----------------------------------------------------------

#[test]
fn quantiser_deltas() {
    let codes = Codes::new();
    // Delta 0 is the one-bit code 1; -3 is code 3 (0001) and a sign of 1.
    assert_eq!(read_with(&[(1, 1)], |r| syntax::dq(r, &codes)), (0, 1));
    assert_eq!(
        read_with(&[(4, 8), (1, 1)], |r| syntax::dq(r, &codes)),
        (-3, 5)
    );
    for m in 0..16usize {
        for neg in [false, true] {
            let mut bits = vec![(u32::from(F_DQ_CODE[m][0]), u32::from(F_DQ_CODE[m][1]))];
            if m != 0 {
                bits.push((1, u32::from(neg)));
            }
            let want = if neg { -(m as i32) } else { m as i32 };
            let len: u32 = bits.iter().map(|b| b.0).sum();
            assert_eq!(
                read_with(&bits, |r| syntax::dq(r, &codes)),
                (want, u64::from(len))
            );
        }
    }
}

/// 5.3: a quantiser past 0..15 refuses the frame (video2f.md 9); 15 and 0
/// decode.
#[test]
fn quantisers_past_0_to_15_are_refused() {
    for q in [0, 15] {
        let p = key(32, 32, PLAIN, vec![MbSpec::flat(q, 0, 0, 0)]);
        decoder(32, 32).decode_packet(&p, true).unwrap();
    }
    for (q, value) in [(16, 16), (-1, -1)] {
        let mb = intra(
            PlaneSpec::dc(8, &[0; 16]),
            PlaneSpec::dc(q, &[0; 4]),
            PlaneSpec::dc(8, &[0; 4]),
        );
        let e = decoder(32, 32)
            .decode_packet(&key(32, 32, PLAIN, vec![mb]), true)
            .unwrap_err();
        assert_eq!(e.field(), "quantiser");
        assert_eq!(
            e.kind(),
            &Kind::OutOfRange {
                value,
                min: 0,
                max: 15
            }
        );
    }
}

// ---- 5.4 DC values ----------------------------------------------------------

#[test]
fn dc_levels_take_a_width_and_signs_a_group() {
    // w 3; magnitudes 5, 0, 7, 1 then signs 1, 0, 1 for the three non-zero
    // ones; three more groups of zeros.
    let mut bits = vec![
        (3, 3),
        (3, 5),
        (3, 0),
        (3, 7),
        (3, 1),
        (1, 1),
        (1, 0),
        (1, 1),
    ];
    bits.extend([(3, 0); 12]);
    let mut levels = [0i32; 16];
    let (w, n) = read_with(&bits, |r| syntax::dc_levels(r, &mut levels));
    assert_eq!((w, n), (3, 3 + 12 + 3 + 36));
    assert_eq!(&levels[..4], &[-5, 0, 7, -1]);
    assert!(levels[4..].iter().all(|&v| v == 0));
    // 7 takes two more bits: 7 + 3 = 10.
    let bits = [
        (3, 7),
        (2, 3),
        (10, 1023),
        (10, 0),
        (10, 512),
        (10, 1),
        (1, 0),
        (1, 1),
        (1, 0),
    ];
    let mut levels = [9i32; 4];
    let (w, n) = read_with(&bits, |r| syntax::dc_levels(r, &mut levels));
    assert_eq!((w, n), (10, 5 + 40 + 3));
    assert_eq!(levels, [1023, 0, -512, 1]);
    // Width 0: every level 0, nothing more read.
    let mut levels = [9i32; 4];
    assert_eq!(
        read_with(&[(3, 0)], |r| syntax::dc_levels(r, &mut levels)),
        (0, 3)
    );
    assert_eq!(levels, [0; 4]);
}

/// 5.4's start value: `b = (f_dc_start_base[q] - 1) + w`; under 10, `10 - b`
/// bits shifted by w with a sign; at 10 or more nothing (and block 0 then
/// predicts from 0).
#[test]
fn the_start_value_on_both_sides_of_b_10() {
    let start =
        |q: i32, w: u32, bits: &[(u32, u32)]| read_with(bits, |r| syntax::dc_start(r, q, w));
    // q 7 (base 3): w 7 is b 9, one bit (1) shifted by 7, signed: -128.
    assert_eq!(start(7, 7, &[(1, 1), (1, 1)]), (Start::Add(-128), 2));
    // w 8 is b 10: nothing read.
    assert_eq!(start(7, 8, &[(1, 1)]), (Start::FromZero, 0));
    // q 0 (base 2), w 0: b 1, nine bits; 0 reads no sign.
    assert_eq!(start(0, 0, &[(9, 300), (1, 0)]), (Start::Add(300), 10));
    assert_eq!(start(0, 0, &[(9, 0), (1, 1)]), (Start::Add(0), 9));
    // q 15 (base 7), w 3: b 9, one bit; q 15, w 4: b 10.
    assert_eq!(start(15, 3, &[(1, 1), (1, 0)]), (Start::Add(8), 2));
    assert_eq!(start(15, 4, &[]), (Start::FromZero, 0));
}

/// A slice's first macroblock with `b` of 9 and 10 in luma (q 7 with widths
/// 7 and 8) and in chroma (q 0, widths 8 and 9): block 0's level 5 at DC
/// scale 8 is 40 on 1024 (1064, 133) at b 9 and on 0 (40, 5) at b 10; C2 at
/// q 0 width 8 adds 3 x 4 = 12 to 1024 (1036: 129.5 + 0.5, 130), C1 at width
/// 9 to 0 (12: 1.5 + 0.5, 2).
#[test]
fn a_first_block_at_b_10_predicts_from_0() {
    let mut y = [0; 16];
    y[0] = 5;
    for (width, want) in [(7, 133), (8, 5)] {
        let mb = intra(
            PlaneSpec {
                dc_width: Some(width),
                ..PlaneSpec::dc(7, &y)
            },
            PlaneSpec {
                dc_width: Some(9),
                ..PlaneSpec::dc(0, &[3, 0, 0, 0])
            },
            PlaneSpec {
                dc_width: Some(8),
                ..PlaneSpec::dc(0, &[3, 0, 0, 0])
            },
        );
        let f = decoder(32, 32)
            .decode_packet(&key(32, 32, PLAIN, vec![mb]), true)
            .unwrap()
            .clone();
        assert_eq!(px(&f, 0, 0, 0), want, "width {width}");
        assert_eq!(
            px(&f, 0, 31, 31),
            want,
            "width {width}: the rest from block 0"
        );
        assert_eq!(px(&f, 1, 0, 0), 2, "C1 at b 10");
        assert_eq!(px(&f, 2, 0, 0), 130, "C2 at b 9");
    }
}

/// Video2.md 11.2's table in float32 (video2f.md 5.4): no neighbour, one,
/// both with the gradient clamped to its inputs' range, computed as `(T + L)
/// - TL` with each step rounded: at 2^24 + 1 the sum rounds to 2^24 (ties to
/// even), so the page's order gives 2^24 - 1 where `L + (T - TL)` gives 2^24.
#[test]
fn dc_prediction_in_float() {
    assert_eq!(predict_dc::<f32>(None, None, None, 1024.0), 1024.0);
    assert_eq!(predict_dc::<f32>(None, None, None, 0.0), 0.0);
    assert_eq!(predict_dc(Some(7.0f32), None, None, 1024.0), 7.0);
    assert_eq!(predict_dc(None, Some(9.0f32), None, 1024.0), 9.0);
    assert_eq!(
        predict_dc(Some(10.0f32), Some(20.0), Some(15.0), 1024.0),
        15.0
    );
    assert_eq!(
        predict_dc(Some(10.0f32), Some(20.0), Some(0.0), 1024.0),
        20.0,
        "the top end"
    );
    assert_eq!(
        predict_dc(Some(10.0f32), Some(20.0), Some(40.0), 1024.0),
        10.0,
        "the bottom end"
    );
    let big = 16_777_216.0f32;
    assert_eq!(grad(big, 1.0, 1.0), 16_777_215.0);
    assert_eq!(grad(1.0, big, 1.0), 16_777_215.0);
    assert_eq!(big + (1.0f32 - 1.0), big, "the other order gives 2^24");
}

/// 11.2 written out over a 64 by 96 keyframe (two slices: rows 0-1, row 2),
/// every block a level and every macroblock its own quantisers, some levels
/// reaching both ends of 0..2047 and slice 2's first macroblock at `b` 11 in
/// luma (q 15, width 5): the decoder's intra DCs equal it block for block in
/// all three planes.
#[test]
fn intra_dc_prediction_across_the_grid() {
    let (w, h) = (64u32, 96u32);
    let (mbw, mbh) = (2usize, 3usize);
    let rows = slice_rows(&Geometry::new(w as usize, h as usize));
    let level = |mb: usize, p: usize, k: usize| -> i32 {
        match (mb, p, k) {
            (3, 0, 2) => 16,
            (4, 0, 5) => -16,
            _ => ((mb * 31 + p * 17 + k * 7) % 13) as i32 - 6,
        }
    };
    let quant = |mb: usize, p: usize| [8, 3, 12, 15, 15, 9][mb] - p as i32;
    let levels = |mb: usize, p: usize| -> Vec<i32> {
        (0..if p == 0 { 16 } else { 4 })
            .map(|k| level(mb, p, k))
            .collect()
    };
    let mbs = (0..mbw * mbh)
        .map(|mb| {
            let plane = |p: usize| PlaneSpec::dc(quant(mb, p), &levels(mb, p));
            intra(plane(0), plane(1), plane(2))
        })
        .collect();
    let mut d = decoder(w, h);
    d.decode_packet(&key(w, h, PLAIN, mbs), true).unwrap();
    let mut from_zero = 0;
    for p in 0..3 {
        let size = if p == 0 { 4 } else { 2 };
        let (bw, bh) = (mbw * size, mbh * size);
        let mut dc = vec![0f32; bw * bh];
        for mby in 0..mbh {
            let top = if mby >= rows[1] { rows[1] } else { 0 };
            for mbx in 0..mbw {
                let mb = mby * mbw + mbx;
                let q = quant(mb, p);
                let scale = f32::from_bits(F_DC_SCALE[q as usize]);
                let mut none = 1024.0;
                if mby == top && mbx == 0 {
                    let b = u32::from(F_DC_START_BASE[q as usize]) - 1 + width_of(&levels(mb, p));
                    if b >= 10 {
                        none = 0.0;
                        from_zero += 1;
                    }
                }
                for b in 0..size * size {
                    let (lx, ly) = if p == 0 {
                        (LUMA_POS[b] & 3, LUMA_POS[b] >> 2)
                    } else {
                        (b & 1, b >> 1)
                    };
                    let (gx, gy) = (size * mbx + lx, size * mby + ly);
                    let i = gy * bw + gx;
                    let l = (gx > 0).then(|| dc[i - 1]);
                    let t = (gy > size * top).then(|| dc[i - bw]);
                    let pred = match (l, t) {
                        (None, None) => none,
                        (Some(l), None) => l,
                        (None, Some(t)) => t,
                        (Some(l), Some(t)) => {
                            let tl = dc[i - bw - 1];
                            ((t + l) - tl).clamp(l.min(t).min(tl), l.max(t).max(tl))
                        }
                    };
                    dc[i] = (pred + level(mb, p, b) as f32 * scale).clamp(0.0, 2047.0);
                }
            }
        }
        let mut ends = (false, false);
        for by in 0..bh {
            for bx in 0..bw {
                let (is_intra, _, got) = d.block(p, bx, by);
                let want = dc[by * bw + bx];
                assert!(is_intra);
                assert_eq!(got as f32, want, "plane {p} block ({bx}, {by})");
                ends.0 |= want == 0.0;
                ends.1 |= want == 2047.0;
            }
        }
        if p == 0 {
            assert!(ends.0 && ends.1, "luma reaches both clamps");
        }
    }
    assert!(from_zero >= 1, "a plane at b >= 10");
}

/// 5.4's residual DC in chroma, `float32(level) * f_dc_scale[q]` at the
/// plane's own quantiser, as in luma (a scale fixed at 4, `f_dc_scale[0]`,
/// parts from it above q 4 only: the f review's D42). Swept over q 0 to 15
/// with C1 at q and C2 at 15 - q, one RESIDUAL macroblock a q on a flat 128,
/// a level of 6 or -6 in block 0 and none in the others, so every block of
/// the plane takes `dc = level * scale` (11.3: blocks 1 and 2 predict from
/// block 0 alone, block 3 from three equal DCs). Both of 5.8's paths: with no
/// AC each block adds `R = trunc(dc/8 + 1/2)` (dc 4 and 12 aside, which no
/// level here reaches); with a level in block 0's AC the quadrant goes through
/// the transform, and blocks 1 to 3, flat at their DC term, give `trunc(128 +
/// ((dc * 0.125 + 512.5) - 512.0))` in float32.
#[test]
fn residual_chroma_dc_scales_by_its_own_quantiser() {
    let r_dc_only = |dc: i32| {
        assert!(dc != 4 && dc != 12);
        (f64::from(dc) / 8.0 + 0.5).trunc() as i32
    };
    let through = |dc: i32| {
        let out = dc as f32 * 0.125 + 512.5;
        (128.0f32 + (out - 512.0)).trunc() as i32
    };
    let key_frame = key(128, 128, PLAIN, vec![MbSpec::flat(8, 0, 0, 0); 16]);
    for level in [6, -6] {
        for with_ac in [false, true] {
            let chroma = |q: i32| PlaneSpec {
                ac: if with_ac {
                    vec![AcSpec {
                        block: 0,
                        codebook: false,
                        levels: vec![(1, 5)],
                    }]
                } else {
                    vec![]
                },
                ..PlaneSpec::dc(q, &[level, 0, 0, 0])
            };
            let mbs = (0..16)
                .map(|q| {
                    MbSpec::Residual(
                        still(),
                        [PlaneSpec::dc(8, &[0; 16]), chroma(q), chroma(15 - q)],
                    )
                })
                .collect();
            let mut d = decoder(128, 128);
            d.decode_packet(&key_frame, true).unwrap();
            let f = d
                .decode_packet(&inter(128, 128, PLAIN, mbs), false)
                .unwrap();
            for q in 0..16usize {
                let (mx, my) = (q % 4, q / 4);
                for (p, pq) in [(1, q), (2, 15 - q)] {
                    let scale = f32::from_bits(F_DC_SCALE[pq]);
                    let dc = (level as f32 * scale) as i32;
                    for b in usize::from(with_ac)..4 {
                        let (bx, by) = (2 * mx + b % 2, 2 * my + b / 2);
                        let want = if with_ac {
                            through(dc)
                        } else {
                            128 + r_dc_only(dc)
                        };
                        assert_eq!(
                            i32::from(px(f, p, 8 * bx + 3, 8 * by + 4)),
                            want,
                            "level {level}, AC {with_ac}: C{p} at q {pq}, block {b}"
                        );
                    }
                }
            }
        }
    }
}

/// 11.3 in float32: a RESIDUAL macroblock's DCs predict inside the
/// macroblock from 0 and clamp to -1023..1023, each DC-only quadrant adding
/// `dc_only(dc)` to a flat 128. At q 15 (DC scale 128) levels of hundreds
/// reach both clamps, where the pixel clips. At q 0 (DC scale 4) a clamped
/// DC predicts its right neighbour onto 5.8's rounding steps (-11 adds 0
/// where -12 adds -1, 19 adds 2 where 20 adds 3), which pins the bounds.
#[test]
fn residual_dc_prediction_inside_the_macroblock() {
    let small: [i32; 16] = [3, -2, 1, 0, 5, -7, 2, 2, -1, 0, 0, 4, 1, -3, 6, -6];
    let mut ends = [0; 16];
    ends[..6].copy_from_slice(&[-1023, 253, 0, 0, 1023, -251]);
    for (q, l) in [
        (5, small),
        (15, small.map(|v| (v * 300).clamp(-1023, 1023))),
        (0, ends),
    ] {
        let mut d = decoder(32, 32);
        d.decode_packet(&key(32, 32, PLAIN, vec![MbSpec::flat(8, 0, 0, 0)]), true)
            .unwrap();
        let f = d
            .decode_packet(&inter(32, 32, PLAIN, vec![residual_y(q, &l)]), false)
            .unwrap();
        let scale = f32::from_bits(F_DC_SCALE[q as usize]);
        let mut dc = [0f32; 16];
        for (b, &lv) in l.iter().enumerate() {
            let (lx, ly) = (LUMA_POS[b] & 3, LUMA_POS[b] >> 2);
            let i = ly * 4 + lx;
            let left = (lx > 0).then(|| dc[i - 1]);
            let top = (ly > 0).then(|| dc[i - 4]);
            let pred = match (left, top) {
                (None, None) => 0.0,
                (Some(l), None) => l,
                (None, Some(t)) => t,
                (Some(l), Some(t)) => {
                    let tl = dc[i - 5];
                    ((t + l) - tl).clamp(l.min(t).min(tl), l.max(t).max(tl))
                }
            };
            dc[i] = (pred + lv as f32 * scale).clamp(-1023.0, 1023.0);
        }
        for by in 0..4 {
            for bx in 0..4 {
                let r = dc_only(dc[by * 4 + bx] as i32);
                let want = (128 + r).clamp(0, 255) as u8;
                assert_eq!(
                    px(f, 0, 8 * bx + 3, 8 * by + 4),
                    want,
                    "q {q} block ({bx}, {by})"
                );
            }
        }
        if q == 15 {
            assert!(dc.contains(&1023.0) && dc.contains(&-1023.0), "{dc:?}");
        }
        if q == 0 {
            assert_eq!(dc[..4], [-1023.0, -11.0, 1023.0, 19.0]);
        }
    }
}

// ---- 5.5 AC -----------------------------------------------------------------

fn level_row(book: bool, s: usize) -> (u32, u32) {
    let t = if book {
        &F_AC_LEVEL_CODE1
    } else {
        &F_AC_LEVEL_CODE0
    };
    (u32::from(t[s][0]), u32::from(t[s][1]))
}

fn run_row(book: bool, s: usize) -> (u32, u32) {
    let t = if book {
        &F_AC_RUN_CODE1
    } else {
        &F_AC_RUN_CODE0
    };
    (u32::from(t[s][0]), u32::from(t[s][1]))
}

/// One block's AC read from `bits`: the levels put, the count answered and
/// the bits taken.
fn ac(book: bool, bits: &[(u32, u32)]) -> (Vec<(usize, i32)>, u32, u64) {
    let codes = Codes::new();
    let b = usize::from(book);
    let mut put = Vec::new();
    let ((), pos) = read_with(bits, |r| {
        let n = syntax::ac_block(r, &codes.level[b], &codes.run[b], |i, v| put.push((i, v)));
        put.push((99, n as i32));
    });
    let n = put.pop().unwrap().1 as u32;
    (put, n, pos)
}

/// 5.5: the level first; run symbols 0-10 advance by themselves, 11 by six
/// bits, 12 by 62 (the end), 13 by 0 with the next seven coefficients coded
/// without runs; zeros coded and not counted. 2 at 1; run 3 to 5; -7 (symbol
/// 5: 2 + 4 + extra 1) at 5; run 11 + 20 to 26; a coded 0; run 13; seven
/// levels at 27-33 (1, five zeros, 1); run 12.
#[test]
fn ac_runs_escapes_and_free_coefficients() {
    for book in [false, true] {
        let mut bits = vec![level_row(book, 2), (1, 0), run_row(book, 3)];
        bits.extend([
            level_row(book, 5),
            (2, 1),
            (1, 1),
            run_row(book, 11),
            (6, 20),
        ]);
        bits.extend([level_row(book, 0), run_row(book, 13)]);
        bits.extend([level_row(book, 1), (1, 0)]);
        bits.extend([level_row(book, 0); 5]);
        bits.extend([level_row(book, 1), (1, 0), run_row(book, 12)]);
        let len: u32 = bits.iter().map(|b| b.0).sum();
        let (put, n, pos) = ac(book, &bits);
        let mut want = vec![(1, 2), (5, -7), (26, 0), (27, 1)];
        want.extend((28..33).map(|i| (i, 0)));
        want.push((33, 1));
        assert_eq!(put, want, "codebook {book}");
        assert_eq!(n, 4, "zeros aren't counted");
        assert_eq!(pos, u64::from(len), "codebook {book}");
    }
}

/// A coefficient at 63 ends the block with no run read after it; a run that
/// reaches 64 ends it too.
#[test]
fn ac_ends_at_63_and_past_it() {
    let book = false;
    let bits = [
        level_row(book, 1),
        (1, 0),
        run_row(book, 11),
        (6, 61),
        level_row(book, 2),
        (1, 1),
    ];
    let len: u32 = bits.iter().map(|b| b.0).sum();
    let (put, n, pos) = ac(book, &bits);
    assert_eq!(put, vec![(1, 1), (63, -2)]);
    assert_eq!((n, pos), (2, u64::from(len)));
    let bits = [level_row(book, 1), (1, 0), run_row(book, 11), (6, 62)];
    let len: u32 = bits.iter().map(|b| b.0).sum();
    let (put, _, pos) = ac(book, &bits);
    assert_eq!(
        (put, pos),
        (vec![(1, 1)], u64::from(len)),
        "2 + 62 = 64 ends it"
    );
}

/// Every level symbol: 0 is a coded zero with no sign; 1-3 themselves; s of 4
/// and up `bits(s - 3) + 2^(s-3) + 2`, to 1025 at symbol 12.
#[test]
fn ac_levels_by_symbol() {
    for book in [false, true] {
        for (s, extra, neg, want) in [
            (0usize, None, false, 0),
            (1, None, true, -1),
            (2, None, false, 2),
            (3, None, true, -3),
            (4, Some(0), false, 4),
            (4, Some(1), true, -5),
            (5, Some(0), false, 6),
            (5, Some(3), false, 9),
            (6, Some(0), true, -10),
            (12, Some(0), false, 514),
            (12, Some(511), true, -1025),
        ] {
            let mut bits = vec![level_row(book, s)];
            if let Some(e) = extra {
                bits.push((s as u32 - 3, e));
            }
            if s != 0 {
                bits.push((1, u32::from(neg)));
            }
            bits.push(run_row(book, 12));
            let (put, n, _) = ac(book, &bits);
            assert_eq!(put, vec![(1, want)], "symbol {s} codebook {book}");
            assert_eq!(n, u32::from(want != 0));
        }
    }
}

/// The writer's AC reads back as asked, coded zeros and long runs included.
#[test]
fn the_writers_ac_reads_back() {
    for book in [false, true] {
        for levels in [
            vec![(1, 5)],
            vec![(3, -1), (4, 0), (40, 1025), (63, -2)],
            vec![(20, 9)],
            (1..64).map(|i| (i, (i as i32 % 7) - 3)).collect(),
        ] {
            let mut w = BitWriter::new();
            writer::put_ac_block(&mut w, book, &levels);
            w.put(32, 0);
            let b = w.finish();
            let codes = Codes::new();
            let k = usize::from(book);
            let mut got = std::collections::BTreeMap::new();
            syntax::ac_block(
                &mut Reader::new(&b, 0),
                &codes.level[k],
                &codes.run[k],
                |i, v| {
                    got.insert(i, v);
                },
            );
            for &(i, v) in &levels {
                assert_eq!(got.get(&i), Some(&v), "{levels:?}");
            }
            assert!(
                got.iter()
                    .all(|(i, v)| *v == 0 || levels.contains(&(*i, *v)))
            );
        }
    }
}

// ---- 5.6 to 5.8 -------------------------------------------------------------

/// 5.6's premultiplied scale against the two orders the page says leave RAD,
/// `(v * scale) * M` and `(v * M) * scale`: the first (matrix, quantiser,
/// position, level) where all three differ in the last bit, found by a walk
/// over the tables, is dequantised the page's way.
#[test]
fn the_dequantiser_premultiplies() {
    let deq = Dequant::new();
    let mut found = None;
    'walk: for m in 0..3 {
        for q in 0..16 {
            for pos in 1..64 {
                for v in 1..=1025 {
                    let s = f32::from_bits(F_AC_SCALE[q]);
                    let mm = f32::from_bits(mat(m)[pos]);
                    let page = v as f32 * (s * mm);
                    let other = (v as f32 * mm) * s;
                    if page != patch_coef(m, q, pos, v) && page != other {
                        found = Some((m, q, pos, v, page));
                        break 'walk;
                    }
                }
            }
        }
    }
    let (m, q, pos, v, page) = found.expect("a level where the orders differ");
    let matrix = [Matrix::LumaIntra, Matrix::LumaInter, Matrix::Chroma][m];
    assert_eq!(recon::ac_coef(v, deq.row(matrix, q as i32)[pos]), page);
    assert_eq!(
        deq.row(matrix, q as i32)[pos],
        f32::from_bits(F_AC_SCALE[q]) * f32::from_bits(mat(m)[pos])
    );
    assert_eq!(
        deq.level_first(matrix, q as i32, v, pos),
        patch_coef(m, q, pos, v)
    );
}

/// The decoder dequantises each plane with its matrix (5.6: intra luma,
/// residual luma, chroma of either kind) in the page's order, on a keyframe
/// and on a RESIDUAL macroblock, against the page's arithmetic written out
/// here.
#[test]
fn each_plane_dequantises_with_its_matrix() {
    // Y q 5 block 0: 3 at 1, -2 at 2; block 5 (codebook 1): 1 at 10. C1 q 9
    // block 2: -1 at 1. C2 q 15 block 3 (codebook 1): 2 at 4.
    let ac = |block: usize, codebook: bool, levels: Vec<(usize, i32)>| AcSpec {
        block,
        codebook,
        levels,
    };
    let y = PlaneSpec {
        ac: vec![
            ac(0, false, vec![(1, 3), (2, -2)]),
            ac(5, true, vec![(10, 1)]),
        ],
        ..PlaneSpec::dc(5, &[0; 16])
    };
    let c1 = PlaneSpec {
        ac: vec![ac(2, false, vec![(1, -1)])],
        ..PlaneSpec::dc(9, &[0; 4])
    };
    let c2 = PlaneSpec {
        ac: vec![ac(3, true, vec![(4, 2)])],
        ..PlaneSpec::dc(15, &[0; 4])
    };
    let k = decoder(32, 32)
        .decode_packet(&key(32, 32, PLAIN, vec![intra(y, c1, c2)]), true)
        .unwrap()
        .clone();
    let flat = [128u8; 64];
    let luma = |lv: &[(usize, i32)]| page_intra_block(1024, 0, 5, &F_SCAN_LUMA, lv);
    assert_eq!(block_of(&k, 0, 0, 0), luma(&[(1, 3), (2, -2)]));
    // Block 5 sits at luma_block_pos 3: column 3, row 0.
    assert_eq!(block_of(&k, 0, 3, 0), luma(&[(10, 1)]));
    assert_eq!(block_of(&k, 0, 1, 0), flat);
    assert_eq!(
        block_of(&k, 1, 0, 1),
        page_intra_block(1024, 2, 9, &F_SCAN_CHROMA, &[(1, -1)])
    );
    assert_eq!(
        block_of(&k, 2, 1, 1),
        page_intra_block(1024, 2, 15, &F_SCAN_CHROMA, &[(4, 2)])
    );
    assert_eq!(block_of(&k, 1, 0, 0), flat);
    // RESIDUAL on a flat 128: luma block 0 with AC takes its quadrant through
    // the transform at DC 0; C1 block 1 likewise with the chroma matrix.
    let mut d = decoder(32, 32);
    d.decode_packet(&key(32, 32, PLAIN, vec![MbSpec::flat(8, 0, 0, 0)]), true)
        .unwrap();
    let levels = [(1, 7), (3, -5), (9, 2)];
    let res = MbSpec::Residual(
        still(),
        [
            PlaneSpec {
                ac: vec![ac(0, false, levels.to_vec())],
                ..PlaneSpec::dc(6, &[0; 16])
            },
            // Scan index 3 is position 2, where the chroma matrix and the
            // residual luma one differ (index 2, position 8, they share).
            PlaneSpec {
                ac: vec![ac(1, false, vec![(2, 3), (3, 20)])],
                ..PlaneSpec::dc(4, &[0; 4])
            },
            PlaneSpec::dc(8, &[0; 4]),
        ],
    );
    let r = d
        .decode_packet(&inter(32, 32, PLAIN, vec![res]), false)
        .unwrap()
        .clone();
    assert_eq!(
        block_of(&r, 0, 0, 0),
        page_add_block(128, 0, 1, 6, &F_SCAN_LUMA, &levels),
        "the residual luma matrix"
    );
    assert_eq!(
        block_of(&r, 1, 1, 0),
        page_add_block(128, 0, 2, 4, &F_SCAN_CHROMA, &[(2, 3), (3, 20)]),
        "the chroma matrix"
    );
    assert_ne!(
        page_add_block(128, 0, 2, 4, &F_SCAN_CHROMA, &[(2, 3), (3, 20)]),
        page_add_block(128, 0, 1, 4, &F_SCAN_CHROMA, &[(2, 3), (3, 20)]),
        "the case parts the two matrices"
    );
    // Block 1 of the luma quadrant, DC 0, no AC: through the transform, 128
    // + (512.5 - 512) truncates to 128.
    assert_eq!(block_of(&r, 0, 1, 0), flat);
}

/// 5.7's pass on single inputs of 1, worked from the page.
///
/// x0 passes through; x4 is `c = 1, d = -1`; x2 is `a = 1, b = k1 - 1`; x6
/// is `a = 1, b = -k1 - 1`; x1 is `e = f = 1`, so `s = 1, z1 = k1, z2 = k2,
/// o1 = k2 - 1, o2 = k1 - o1, o3 = (k4 - k2) + o2`; x3 is `g = h = 1`, so
/// `z1 = -k1, z2 = -k2, o1 = (k3 - k2) - 1, o2 = -k1 - o1, o3 = k2 + o2`; x5
/// is `g = 1, h = -1`; x7 is `e = 1, f = -1`, so `z2 = -k2, o1 = -k2 - 1,
/// o3 = (k2 - k4) + o2`. Outputs 3 and 4 are `E3 - o3` and `E3 + o3`.
#[test]
fn the_pass_on_single_inputs() {
    let [k1, k2, k3, k4] = K;
    let unit = |k: usize| {
        let mut x = [0f32; 8];
        x[k] = 1.0;
        recon::pass::<recon::Separate>(x, k1, k2, k3, k4)
    };
    let even = |b: f32| [1.0, b, -b, -1.0, -1.0, -b, b, 1.0];
    let odd = |o1: f32, o2: f32, o3: f32| [1.0, o1, o2, -o3, o3, -o2, -o1, -1.0];
    assert_eq!(unit(0), [1.0; 8]);
    assert_eq!(unit(4), [1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0]);
    assert_eq!(unit(2), even(k1 - 1.0));
    assert_eq!(unit(6), even(-k1 - 1.0));
    let o1 = k2 - 1.0;
    let o2 = k1 - o1;
    assert_eq!(unit(1), odd(o1, o2, (k4 - k2) + o2));
    let o1 = (k3 - k2) - 1.0;
    let o2 = -k1 - o1;
    assert_eq!(unit(3), odd(o1, o2, k2 + o2));
    let o1 = (k2 - k3) - 1.0;
    let o2 = -k1 - o1;
    assert_eq!(unit(5), odd(o1, o2, -k2 + o2));
    let o1 = -k2 - 1.0;
    let o2 = k1 - o1;
    assert_eq!(unit(7), odd(o1, o2, (k2 - k4) + o2));
}

/// The whole transform equals the page's written out here bit for bit, and
/// across the random blocks below the page's order parts from plausible
/// others: rows before columns, `h*k3 + (z2 - s)`, `f*k4 - (z2 - o2)`,
/// `x2*k1 - x6*k1`, and the page's order in float64.
#[test]
fn the_transform_follows_the_pages_order() {
    let wide = |coef: &[f32; 64]| -> [f32; 64] {
        let p = |x: [f64; 8]| -> [f64; 8] {
            let [k1, k2, k3, k4] = K.map(f64::from);
            let a = x[2] + x[6];
            let b = (x[2] - x[6]) * k1 - a;
            let (c, d) = (x[0] + x[4], x[0] - x[4]);
            let (g, h) = (x[3] + x[5], x[3] - x[5]);
            let (e, f) = (x[1] + x[7], x[1] - x[7]);
            let s = e + g;
            let z1 = (e - g) * k1;
            let z2 = (f - h) * k2;
            let o1 = h * k3 + z2 - s;
            let o2 = z1 - o1;
            let o3 = f * k4 - z2 + o2;
            let (e0, e3, e1, e2) = (c + a, c - a, d + b, d - b);
            [
                e0 + s,
                e1 + o1,
                e2 + o2,
                e3 - o3,
                e3 + o3,
                e2 - o2,
                e1 - o1,
                e0 - s,
            ]
        };
        let mut m = [0f64; 64];
        for c in 0..8 {
            let o = p(std::array::from_fn(|r| f64::from(coef[8 * r + c])));
            for r in 0..8 {
                m[8 * r + c] = o[r];
            }
        }
        let mut out = [0f32; 64];
        for r in 0..8 {
            let o = p(std::array::from_fn(|c| m[8 * r + c]));
            for c in 0..8 {
                out[8 * r + c] = o[c] as f32;
            }
        }
        out
    };
    let mut s = 0x9e37_79b9_7f4a_7c15u64;
    let mut rnd = || {
        s = s
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((s >> 33) as i32 % 2001 - 1000) as f32 * 0.37
    };
    let mut parted = [false; 5];
    for _ in 0..400 {
        let coef: [f32; 64] = std::array::from_fn(|_| rnd());
        let mut out = [0f32; 64];
        recon::idct(&coef, &mut out);
        let page = page_idct(&coef);
        assert_eq!(out.map(f32::to_bits), page.map(f32::to_bits));
        parted[0] |= idct_with(&coef, page_pass, false) != page;
        for v in 1..4 {
            parted[v] |= idct_with(&coef, |x| variant_pass(x, v), true) != page;
        }
        parted[4] |= wide(&coef) != page;
    }
    assert_eq!(parted, [true; 5], "rows first, three groupings, float64");
}

/// Section 11 item 4's switch: the fused transform equals the pass with
/// the open reference's three multiply-adds written out here, bit for bit,
/// and each of the three parts from 5.7's separate rounding on some block.
#[test]
fn the_fused_transform_is_the_references() {
    let mut s = 0x5851_f42d_4c95_7f2du64;
    let mut rnd = || {
        s = s
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((s >> 33) as i32 % 2001 - 1000) as f32 * 0.37
    };
    let mut parted = [false; 2];
    for _ in 0..400 {
        let coef: [f32; 64] = std::array::from_fn(|_| rnd());
        let mut out = [0f32; 64];
        recon::idct_with::<recon::Fused>(&coef, &mut out);
        let fused = idct_with(&coef, |x| variant_pass(x, 4), true);
        assert_eq!(out.map(f32::to_bits), fused.map(f32::to_bits));
        let x: [f32; 8] = std::array::from_fn(|i| coef[i]);
        let ks = (K[0], K[1], K[2], K[3]);
        // One fusion at a time: `b` alone (x2 and x6 only), then `o1` and
        // `o3` (the odd inputs only, where `b` is 0 - 0 and exact).
        let even = [0.0, 0.0, x[2], 0.0, 0.0, 0.0, x[6], 0.0];
        let odd = [0.0, x[1], 0.0, x[3], 0.0, x[5], 0.0, x[7]];
        let ours = |y| recon::pass::<recon::Fused>(y, ks.0, ks.1, ks.2, ks.3);
        assert_eq!(ours(even), variant_pass(even, 4));
        assert_eq!(ours(odd), variant_pass(odd, 4));
        parted[0] |= variant_pass(even, 4) != page_pass(even);
        parted[1] |= variant_pass(odd, 4) != page_pass(odd);
    }
    assert_eq!(parted, [true; 2], "b, and o1 with o3");
}

/// The switch reaches the samples: a keyframe block where the two
/// transforms part after truncation decodes the page's way by default and
/// the open reference's with [`TransformOps::Fused`].
#[test]
fn the_transform_ops_reach_the_samples() {
    let mut s = 0x0f1e_2d3c_4b5a_6978u64;
    let mut rnd = |n: u64| {
        s = s
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (s >> 33) % n
    };
    let block = |dc: i32, q: usize, levels: &[(usize, i32)], v: usize| -> [u8; 64] {
        let mut coef = [0f32; 64];
        coef[0] = dc as f32 * 0.125 + 512.5;
        for &(i, l) in levels {
            let pos = usize::from(F_SCAN_LUMA[i]);
            coef[pos] = page_coef(0, q, pos, l);
        }
        idct_with(&coef, |x| variant_pass(x, v), true)
            .map(|o| ((o - 512.0) as i32).clamp(0, 255) as u8)
    };
    let mut found = None;
    for _ in 0..50_000 {
        let q = rnd(16) as usize;
        let bits = 11 - u32::from(F_DC_START_BASE[q]);
        let start = rnd(1 << bits) as i32 - (1 << (bits - 1));
        let dc = (1024 + start * f32::from_bits(F_DC_SCALE[q]) as i32).clamp(0, 2047);
        let levels: Vec<(usize, i32)> = (0..4)
            .map(|_| (1 + rnd(63) as usize, rnd(41) as i32 - 20))
            .collect::<std::collections::BTreeMap<_, _>>()
            .into_iter()
            .collect();
        let (page, fused) = (block(dc, q, &levels, 0), block(dc, q, &levels, 4));
        if page != fused {
            found = Some((q, start, levels, page, fused));
            break;
        }
    }
    let (q, start, levels, page, fused) = found.expect("a block the two transforms part");
    let mb = intra(
        PlaneSpec {
            start,
            ac: vec![AcSpec {
                block: 0,
                codebook: false,
                levels,
            }],
            ..PlaneSpec::dc(q as i32, &[0; 16])
        },
        PlaneSpec::dc(8, &[0; 4]),
        PlaneSpec::dc(8, &[0; 4]),
    );
    let p = key(32, 32, PLAIN, vec![mb]);
    let mut d = decoder(32, 32);
    assert_eq!(block_of(d.decode_packet(&p, true).unwrap(), 0, 0, 0), page);
    d.set_transform_ops(TransformOps::Fused);
    assert_eq!(block_of(d.decode_packet(&p, true).unwrap(), 0, 0, 0), fused);
}

/// Not transposed: a coefficient at row 0, column 1 varies along x and not
/// down y.
#[test]
fn the_transform_is_not_transposed() {
    let mut coef = [0f32; 64];
    coef[0] = 512.5;
    coef[1] = 40.0;
    let mut out = [0f32; 64];
    recon::idct(&coef, &mut out);
    for r in 0..8 {
        assert_eq!(&out[8 * r..8 * r + 8], &out[..8], "row {r}");
    }
    assert!(out[0] > out[7], "{out:?}");
}

#[test]
fn put_truncates_toward_zero_and_clips() {
    for (out, want) in [
        (515.5f32, 3u8),
        (515.99, 3),
        (511.5, 0),
        (500.0, 0),
        (767.9, 255),
        (800.0, 255),
        (640.5, 128),
        (f32::INFINITY, 255),
        (f32::NEG_INFINITY, 0),
    ] {
        assert_eq!(recon::put(out), want, "{out}");
    }
}

/// 5.8's add: `prediction + (out - 512.0)`. At prediction 1 and out = 512 -
/// 2^-15, the page's order gives 1 - 2^-15 (0 after truncation); the patch's
/// `(1 + out) - 512` rounds 513 - 2^-15 to 513 first and gives 1.
#[test]
fn add_takes_the_bias_off_first_and_clips() {
    let out = f32::from_bits(0x43ff_ffff);
    assert_eq!(out, 512.0 - 1.0 / 32768.0);
    assert_eq!(recon::add(1, out), 0);
    assert_eq!(((1.0 + out) - 512.0) as i32, 1, "the patch's order");
    assert_eq!(recon::add(250, 532.0), 255);
    assert_eq!(recon::add(5, 492.0), 0);
    assert_eq!(recon::add(100, 511.5), 99);
    assert_eq!(recon::add(100, 513.75), 101);
}

/// 5.8's DC-only rule: `trunc(dc/8 + 1/2)` toward zero, but 0 at dc 4 and 1
/// at dc 12, where the transform path's round-half-up gives 1 and 2.
#[test]
fn a_dc_only_block_adds_its_dc_rounded() {
    for (dc, want) in [
        (-1023, -127),
        (-24, -2),
        (-20, -2),
        (-13, -1),
        (-12, -1),
        (-11, 0),
        (-5, 0),
        (-4, 0),
        (0, 0),
        (3, 0),
        (4, 0),
        (5, 1),
        (11, 1),
        (12, 1),
        (13, 2),
        (19, 2),
        (20, 3),
        (28, 4),
        (1023, 128),
    ] {
        assert_eq!(dc_only(dc), want, "dc {dc}");
    }
    let transform = |dc: i32| (recon::dc_term(dc) - 512.0) as i32;
    assert_eq!((transform(4), transform(12)), (1, 2));
}

/// 5.8: the DC-only rule's two exceptions are 7.1's constant.
/// `trunc(dc * 0.125 + half)`, the sum rounded to float32 with `half` the
/// float32 0x3EFFFFFD, equals the rule at every `dc` in -1023..1023; with
/// 0.5 in its place dc 4 and 12 would give 1 and 2.
#[test]
fn the_dc_only_exceptions_are_the_smoothers_half() {
    let half = f32::from_bits(0x3eff_fffd);
    for dc in -1023..=1023 {
        assert_eq!(dc_only(dc), (dc as f32 * 0.125 + half) as i32, "dc {dc}");
    }
    assert_eq!(
        (
            (4.0f32 * 0.125 + 0.5) as i32,
            (12.0f32 * 0.125 + 0.5) as i32
        ),
        (1, 2)
    );
}

/// Residual quadrants in a frame (q 0, DC scale 4, on a flat 128).
///
/// Quadrant 0's levels 1, 1, 2, 1 make DCs 4, 8, 12 and 16 (block 3's
/// gradient `(8 + 12) - 4` clamps to 12): DC-only, they add 0, 1, 1, 2.
/// Quadrant 1's levels -3, -2, 4, -5 make DCs -4 (from 8 on the left), -12,
/// 20 (gradient `(-4 + 16) - 8` is 4) and -8 (gradient `(-12 + 20) + 4` is
/// 12): they add 0, -1, 3, 0. Quadrant 2 has AC in block 9, so all four take
/// the transform: block 8 (DC 12 less 8, 4) adds 1 where the DC-only rule
/// adds 0, block 10 (4 + 8, 12) adds 2 where it adds 1, block 11 (gradient
/// 16 clamped to 12) adds 2. C1's DC of 12 everywhere adds 1; C2's DC of 4
/// adds 0, its CBP bit set over a coded zero leaving it DC-only.
#[test]
fn dc_only_and_transform_quadrants_in_a_frame() {
    let mut d = decoder(32, 32);
    d.decode_packet(&key(32, 32, PLAIN, vec![MbSpec::flat(8, 0, 0, 0)]), true)
        .unwrap();
    let mut y = [0i32; 16];
    y[..12].copy_from_slice(&[1, 1, 2, 1, -3, -2, 4, -5, -2, 0, 2, 0]);
    let ac = |block: usize, levels: Vec<(usize, i32)>| AcSpec {
        block,
        codebook: false,
        levels,
    };
    let res = MbSpec::Residual(
        still(),
        [
            PlaneSpec {
                ac: vec![ac(9, vec![(1, 4)])],
                ..PlaneSpec::dc(0, &y)
            },
            PlaneSpec::dc(0, &[3, 0, 0, 0]),
            PlaneSpec {
                ac: vec![ac(0, vec![(1, 0)])],
                ..PlaneSpec::dc(0, &[1, 0, 0, 0])
            },
        ],
    );
    let f = d
        .decode_packet(&inter(32, 32, PLAIN, vec![res]), false)
        .unwrap()
        .clone();
    let at = |bx: usize, by: usize| px(&f, 0, 8 * bx + 2, 8 * by + 5);
    assert_eq!(
        [at(0, 0), at(1, 0), at(0, 1), at(1, 1)],
        [128, 129, 129, 130]
    );
    assert_eq!(
        [at(2, 0), at(3, 0), at(2, 1), at(3, 1)],
        [128, 127, 131, 128]
    );
    assert_eq!([at(0, 2), at(0, 3), at(1, 3)], [129, 130, 130]);
    assert_eq!(
        block_of(&f, 0, 1, 2),
        page_add_block(128, 8, 1, 0, &F_SCAN_LUMA, &[(1, 4)]),
        "block 9: DC 8 with its AC"
    );
    assert!(block_of(&f, 1, 0, 0).iter().all(|&v| v == 129));
    assert!(block_of(&f, 2, 1, 1).iter().all(|&v| v == 128));
}

/// The add clips both ways on either path: residual DCs of 1023 and -1023
/// (levels of 8 at q 15, DC scale 128, clamped) on keyframes of 201 (a start
/// value of 58 at q 8: DC 1604) and 53 (-60: DC 424). Quadrant 0 is DC-only
/// (201 + 128 and 53 - 127 clip); quadrant 1 has a level of 1 and goes
/// through the transform.
#[test]
fn the_residual_add_clips_both_ways() {
    for (sign, start, base, want) in [(1, 58, 201u8, 255u8), (-1, -60, 53, 0)] {
        let mut d = decoder(32, 32);
        let k = d
            .decode_packet(&key(32, 32, PLAIN, vec![y_start(8, &[0; 16], start)]), true)
            .unwrap();
        assert_eq!(px(k, 0, 9, 9), base);
        let mut y = [0; 16];
        y[0] = 8 * sign;
        y[4] = 8 * sign;
        let res = MbSpec::Residual(
            still(),
            [
                PlaneSpec {
                    ac: vec![AcSpec {
                        block: 4,
                        codebook: false,
                        levels: vec![(1, sign)],
                    }],
                    ..PlaneSpec::dc(15, &y)
                },
                PlaneSpec::dc(8, &[0; 4]),
                PlaneSpec::dc(8, &[0; 4]),
            ],
        );
        let f = d
            .decode_packet(&inter(32, 32, PLAIN, vec![res]), false)
            .unwrap();
        assert!(
            block_of(f, 0, 0, 0).iter().all(|&v| v == want),
            "DC-only, sign {sign}"
        );
        assert!(
            block_of(f, 0, 2, 0).iter().all(|&v| v == want),
            "transform, sign {sign}"
        );
    }
}

// ---- 6. Motion --------------------------------------------------------------

/// 6.1: a width, magnitudes and a sign a non-zero one, then in a slice's
/// first macroblock `bits(5) * 16` and its sign on all four; x before y.
#[test]
fn vector_components() {
    let bits = [
        (3, 2),
        (2, 3),
        (2, 0),
        (2, 1),
        (2, 2),
        (1, 1),
        (1, 0),
        (1, 1),
        (5, 3),
        (1, 1),
        (3, 0),
        (5, 0),
    ];
    let (v, pos) = read_with(&bits, |r| syntax::vectors(r, true));
    assert_eq!(v, [[-51, 0], [-48, 0], [-47, 0], [-50, 0]]);
    assert_eq!(pos, 28);
    // Not the first macroblock: no offset read. Width 7 + 2 = 9.
    let bits = [
        (3, 7),
        (2, 2),
        (9, 300),
        (9, 0),
        (9, 0),
        (9, 1),
        (1, 0),
        (1, 1),
        (3, 0),
    ];
    let (v, pos) = read_with(&bits, |r| syntax::vectors(r, false));
    assert_eq!(v, [[300, 0], [0, 0], [0, 0], [-1, 0]]);
    assert_eq!(pos, 5 + 36 + 2 + 3);
    // Width 1 (6.1's `w > 0`): one bit a magnitude, 1, 0, 1, 1, then a sign
    // for each of the three non-zero; y at width 0.
    let bits = [
        (3, 1),
        (1, 1),
        (1, 0),
        (1, 1),
        (1, 1),
        (1, 1),
        (1, 0),
        (1, 1),
        (3, 0),
    ];
    let (v, pos) = read_with(&bits, |r| syntax::vectors(r, false));
    assert_eq!(v, [[-1, 0], [0, 0], [1, 0], [-1, 0]]);
    assert_eq!(pos, 3 + 4 + 3 + 3);
}

/// 6.2 written out over a 96 by 96 inter frame (slices: rows 0-1, row 2):
/// MOTION macroblocks with an INTRA and a SKIP among them, start offsets in
/// both slices' first macroblocks. Every stored quadrant vector equals it.
/// At macroblock (1, 1) the page's `c2 = d2 + med(T2, c0, c1)` parts from
/// `g`'s `med(L1, L3, c0)`.
#[test]
fn vector_prediction_at_every_place() {
    let (w, h) = (96u32, 96u32);
    let mut d = decoder(w, h);
    d.decode_packet(&key(w, h, PLAIN, vec![MbSpec::flat(8, 0, 0, 0); 9]), true)
        .unwrap();
    // Macroblock 0's deltas put T0 strictly between T3 and T2, and T1 past
    // both, for macroblock (0, 1)'s column-0 c0 (x 42 < 47 < 52 < 57, y -6 <
    // -1 < 4 < 9 with the start offset): its median is T0 and only T0.
    let delta = |mb: usize, k: usize| -> [i32; 2] {
        if mb == 0 {
            return [[15, 15], [25, 25], [20, 20], [10, 10]][k];
        }
        let x = ((mb * 13 + k * 5) % 23) as i32 - 11;
        let y = ((mb * 7 + k * 2) % 19) as i32 - 9;
        [x, y]
    };
    // A frame of other vectors first, so the SKIP's stored zeros are what a
    // later macroblock reads rather than what was there.
    let prime = (0..9)
        .map(|mb| MbSpec::Motion(VectorSpec::deltas([[7 + mb, -5]; 4])))
        .collect();
    d.decode_packet(&inter(w, h, PLAIN, prime), false).unwrap();
    let start = |mb: usize| match mb {
        0 => [32, -16],
        6 => [-48, 64],
        _ => [0, 0],
    };
    let mbs: Vec<MbSpec> = (0..9)
        .map(|mb| match mb {
            5 => MbSpec::flat(8, 0, 0, 0),
            7 => MbSpec::Skip,
            _ => MbSpec::Motion(VectorSpec {
                deltas: std::array::from_fn(|k| delta(mb, k)),
                start: start(mb),
            }),
        })
        .collect();
    d.decode_packet(&inter(w, h, PLAIN, mbs), false).unwrap();
    let mut v = [[[0i32; 2]; 6]; 6];
    for (mby, top) in [(0usize, 0usize), (1, 0), (2, 2)] {
        for mbx in 0..3 {
            let mb = mby * 3 + mbx;
            let (qx, qy) = (2 * mbx, 2 * mby);
            if mb == 7 {
                continue;
            }
            let dd: [[i32; 2]; 4] = if mb == 5 {
                [[0, 0]; 4]
            } else {
                std::array::from_fn(|k| {
                    let (dl, s) = (delta(mb, k), start(mb));
                    [dl[0] + s[0], dl[1] + s[1]]
                })
            };
            for a in 0..2 {
                let g = |x: usize, y: usize| v[y][x][a];
                let dk = |k: usize| dd[k][a];
                let c = if mby == top && mbx == 0 {
                    [dk(0), dk(1), dk(2), dk(3)]
                } else if mby == top {
                    let (l0, l1, l3) = (g(qx - 2, qy), g(qx - 1, qy), g(qx - 1, qy + 1));
                    let c0 = dk(0) + med(l0, l1, l3);
                    let c2 = dk(2) + med(l1, l3, c0);
                    let c1 = dk(1) + med(l1, c0, c2);
                    [c0, c1, c2, dk(3) + med(c0, c1, c2)]
                } else {
                    let (t2, t3) = (g(qx, qy - 1), g(qx + 1, qy - 1));
                    let c0 = if mbx == 0 {
                        dk(0) + med(g(qx, qy - 2), t2, t3)
                    } else {
                        dk(0) + med(g(qx - 1, qy - 1), t2, g(qx - 1, qy))
                    };
                    let c1 = dk(1) + med(t2, t3, c0);
                    let c2 = dk(2) + med(t2, c0, c1);
                    [c0, c1, c2, dk(3) + med(c0, c1, c2)]
                };
                for k in 0..4 {
                    v[qy + k / 2][qx + k % 2][a] = c[k];
                }
            }
        }
    }
    for (qy, row) in v.iter().enumerate() {
        for (qx, want) in row.iter().enumerate() {
            assert_eq!(d.vector(qx, qy), *want, "quadrant ({qx}, {qy})");
        }
    }
    // Macroblock (1, 1): quadrants (2, 2) to (3, 3).
    let g = |x: usize, y: usize, a: usize| v[y][x][a];
    let parted = (0..2).any(|a| {
        let (c0, c1) = (g(2, 2, a), g(3, 2, a));
        med(g(2, 1, a), c0, c1) != med(g(1, 2, a), g(1, 3, a), c0)
    });
    assert!(parted, "the case must part the two formulas");
    // The elsewhere c0, `med(TL3, T2, L1)`, at macroblock (1, 1) or (2, 1)
    // parts from the same median with T3 in T2's place.
    let c0_parts = |qx: usize| {
        (0..2).any(|a| {
            let (tl3, l1) = (g(qx - 1, 1, a), g(qx - 1, 2, a));
            med(tl3, g(qx, 1, a), l1) != med(tl3, g(qx + 1, 1, a), l1)
        })
    };
    assert!(c0_parts(2) || c0_parts(4), "the case must part T2 from T3");
    // Macroblock (0, 1)'s column-0 c0, `med(T0, T2, T3)`, is T0 on both
    // axes, so reading T1, T2 or T3 in T0's place moves it.
    for a in 0..2 {
        let t = |k: usize| g(k & 1, k >> 1, a);
        let at = med(t(0), t(2), t(3));
        assert_eq!(at, t(0), "axis {a}: the median is T0");
        for k in 1..4 {
            assert_ne!(med(t(k), t(2), t(3)), at, "axis {a}: T{k} for T0");
        }
    }
    assert_eq!(
        (0..4).map(|k| g(k & 1, k >> 1, 0)).collect::<Vec<_>>(),
        [47, 57, 52, 42]
    );
}

/// MOTION through `g`'s interpolation (6.3): a half-pel horizontal vector
/// reads the six-tap filter of video2.md 13.5, and chroma the bilinear of
/// 13.6 at a quarter pel, from a keyframe whose blocks step in level. The
/// deltas -35, 0, -35, 0 predict to -35 in all four quadrants.
#[test]
fn motion_uses_the_shared_interpolation() {
    let (w, h) = (64u32, 32u32);
    let mut d = decoder(w, h);
    let mut y0 = [0; 16];
    y0[1] = 6;
    y0[4] = -9;
    let mb0 = intra(
        PlaneSpec::dc(8, &y0),
        PlaneSpec::dc(8, &[4, -4, 0, 2]),
        PlaneSpec::dc(8, &[0; 4]),
    );
    let k = d
        .decode_packet(&key(w, h, PLAIN, vec![mb0, MbSpec::flat(8, 0, 0, 0)]), true)
        .unwrap()
        .clone();
    let six = |a: i32, b: i32, c: i32, d: i32, e: i32, f: i32| {
        (a - 4 * b + 19 * c + 19 * d - 4 * e + f + 16 - ((c + d) & 1)) >> 5
    };
    // Quadrant 0 of macroblock 1 (x0 32) reads s = 32 + (-35 >> 1) = 14 with
    // the half pel, inside 2..44.
    let v = VectorSpec::deltas([[-35, 0], [0, 0], [-35, 0], [0, 0]]);
    let m = inter(w, h, PLAIN, vec![MbSpec::Skip, MbSpec::Motion(v)]);
    let f = d.decode_packet(&m, false).unwrap();
    let r = |x: i32, y: usize| i32::from(px(&k, 0, x.clamp(0, 63) as usize, y));
    for x in 0..16 {
        let sx = 14 + x as i32;
        let want = six(
            r(sx - 2, 3),
            r(sx - 1, 3),
            r(sx, 3),
            r(sx + 1, 3),
            r(sx + 2, 3),
            r(sx + 3, 3),
        )
        .clamp(0, 255);
        assert_eq!(i32::from(px(f, 0, 32 + x, 3)), want, "x {x}");
    }
    // Chroma: -35 half luma pels is -35 >> 2 = -9 whole and 1 quarter.
    let c = |x: usize, y: usize| i32::from(px(&k, 1, x, y));
    for x in 0..8 {
        let sx = 16 + x - 9;
        let want = (12 * c(sx, 2) + 4 * c(sx + 1, 2) + 8) >> 4;
        assert_eq!(i32::from(px(f, 1, 16 + x, 2)), want, "chroma x {x}");
    }
}

/// A vector leaving the picture takes video2.md 13.4's `g` rule (6.3): an
/// even component starting under 0 moves to N - 16, an odd one past N - 20
/// to N - 21 at whole pel. The first macroblock's vectors are its deltas.
#[test]
fn vectors_leaving_the_picture_take_the_g_rule() {
    let (w, h) = (64u32, 32u32);
    let mut d = decoder(w, h);
    d.count_into(true);
    let y: Vec<i32> = (0..16).map(|k| (k % 3) - 1).collect();
    let mb0 = intra(
        PlaneSpec::dc(8, &y),
        PlaneSpec::dc(8, &[0; 4]),
        PlaneSpec::dc(8, &[0; 4]),
    );
    let k = d
        .decode_packet(&key(w, h, PLAIN, vec![mb0, MbSpec::flat(8, 3, 0, 0)]), true)
        .unwrap()
        .clone();
    // Quadrant 0 (x0 0): -100 half pels is s = -50: moved to 64 - 16 = 48.
    // Quadrant 1 (x0 16): +101 is s = 66, odd and past 44: N - 21 = 43 at
    // whole pel. Quadrants 2 and 3 stay.
    let v = VectorSpec::deltas([[-100, 0], [101, 0], [0, 0], [0, 0]]);
    let p = inter(w, h, PLAIN, vec![MbSpec::Motion(v), MbSpec::Skip]);
    let f = d.decode_packet(&p, false).unwrap();
    for y in [0, 15] {
        for x in 0..16 {
            assert_eq!(
                px(f, 0, x, y),
                px(&k, 0, 48 + x, y),
                "quadrant 0 ({x}, {y})"
            );
            assert_eq!(
                px(f, 0, 16 + x, y),
                px(&k, 0, 43 + x, y),
                "quadrant 1 ({x}, {y})"
            );
        }
    }
    assert_eq!(d.stats().unwrap().vectors_moved, [2, 0]);
}

/// 13.4's `g` rule down (6.3: N = H16 = 64), each quadrant from its own y0.
/// 32 by 64 is two slices, so both macroblocks' vectors are their deltas.
/// Every move lands at whole pel, so a quadrant is the keyframe's rows from
/// the rule's start row:
/// - MB 0 k 0, y0 0: -100 even, s -50 under 0, so N - 16 = 48;
/// - MB 0 k 1, y0 0: 91 odd, s 45 = N - 19 past N - 20, so N - 21 = 43
///   (i's clamp would keep 45);
/// - MB 0 k 2, y0 16: -40 even, s -4, so 48; MB 0 k 3 and MB 1 k 0, 1 still;
/// - MB 1 k 2, y0 48: 33 odd, s 64, so 43; MB 1 k 3: -95 odd, s 0, so 2.
#[test]
fn vertical_vectors_leaving_the_picture_take_the_g_rule() {
    let (w, h) = (32u32, 64u32);
    let mut d = decoder(w, h);
    d.count_into(true);
    let mbs = vec![y_start(8, &[3; 16], -8), y_start(8, &[3; 16], 8)];
    let k = d
        .decode_packet(&key(w, h, PLAIN, mbs), true)
        .unwrap()
        .clone();
    let bands: std::collections::BTreeSet<u8> = (0..8).map(|b| px(&k, 0, 0, 8 * b)).collect();
    assert_eq!(bands.len(), 8, "every 8-row band of the keyframe differs");
    let mb0 = VectorSpec::deltas([[0, -100], [0, 91], [0, -40], [0, 0]]);
    let mb1 = VectorSpec::deltas([[0, 0], [0, 0], [0, 33], [0, -95]]);
    let p = inter(w, h, PLAIN, vec![MbSpec::Motion(mb0), MbSpec::Motion(mb1)]);
    let f = d.decode_packet(&p, false).unwrap();
    for (x0, y0, s) in [
        (0, 0, 48),
        (16, 0, 43),
        (0, 16, 48),
        (16, 16, 16),
        (0, 32, 32),
        (16, 32, 32),
        (0, 48, 43),
        (16, 48, 2),
    ] {
        for y in 0..16 {
            for x in 0..16 {
                assert_eq!(
                    px(f, 0, x0 + x, y0 + y),
                    px(&k, 0, x0 + x, s + y),
                    "quadrant ({x0}, {y0}) at ({x}, {y})"
                );
            }
        }
    }
    assert_eq!(d.stats().unwrap().vectors_moved, [0, 5]);
}

// ---- 7. Filters -------------------------------------------------------------

/// 7.1's weights: `W = box[x][i] * par[y][j] + par[x][i] * box[y][j]` is the
/// 11 by 11 kernel `50 - dx^2 - dy^2` summed over the taps landing in grid
/// cell (column i, row j), 3630 over the nine cells at every sample; `r` is
/// `float32(1 / 29032)`, the page's bit pattern.
#[test]
fn the_smoother_weights_are_the_kernel() {
    assert_eq!(f32::from_bits(SMOOTH_R), (1.0f64 / 29032.0) as f32);
    for y in 0..8i32 {
        for x in 0..8i32 {
            let mut sum = 0;
            for i in 0..3usize {
                for j in 0..3usize {
                    let mut want = 0;
                    for dx in -5..=5i32 {
                        for dy in -5..=5i32 {
                            let (cx, cy) = ((x + dx + 8) / 8, (y + dy + 8) / 8);
                            if (cx as usize, cy as usize) == (i, j) {
                                want += 50 - dx * dx - dy * dy;
                            }
                        }
                    }
                    let got = kernel_weight(x as usize, y as usize, i, j);
                    assert_eq!(got as i32, want, "({x}, {y}) cell ({i}, {j})");
                    let (xu, yu) = (x as usize, y as usize);
                    let from_tables = u32::from(F_SMOOTH_BOX[xu][i])
                        * u32::from(F_SMOOTH_PAR[yu][j])
                        + u32::from(F_SMOOTH_PAR[xu][i]) * u32::from(F_SMOOTH_BOX[yu][j]);
                    assert_eq!(got, from_tables);
                    sum += want;
                }
            }
            assert_eq!(sum, 3630, "({x}, {y})");
        }
    }
}

/// 7.1's sample in float32, written out here: grid columns outer, rows
/// inner, `acc + w * g` each rounded, then `floor(acc + half)` clipped,
/// `half` the float32 0x3EFFFFFD.
fn page_smooth(g: &[[i32; 3]; 3], x: usize, y: usize) -> u8 {
    ((page_sum(g, x, y) + f32::from_bits(0x3eff_fffd)).floor() as i32).clamp(0, 255) as u8
}

/// 7.1's float32 sum at sample (`x`, `y`), before the last step.
fn page_sum(g: &[[i32; 3]; 3], x: usize, y: usize) -> f32 {
    let r = f32::from_bits(SMOOTH_R);
    let mut acc = 0f32;
    for i in 0..3 {
        for j in 0..3 {
            let w = kernel_weight(x, y, i, j) as f32 * r;
            acc += w * g[j][i] as f32;
        }
    }
    acc
}

/// 7.1 on exact halves: grids where some sample's exact value `S / 29032`
/// is a whole number and a half. There the float32 order decides, and the
/// smoother must give the page's order, which a walk finds parting from rows
/// outer, from the weight as one division, and from rounding the exact half
/// up, each at least once.
#[test]
fn the_smoother_on_exact_halves() {
    let sm = Smoother::new();
    let r = f32::from_bits(SMOOTH_R);
    let mut s = 0x2545_f491_4f6c_dd1du64;
    let mut rnd = || {
        s ^= s >> 12;
        s ^= s << 25;
        s ^= s >> 27;
        (s.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40) as i32 % 2048
    };
    let round = |a: f32| ((a + f32::from_bits(0x3eff_fffd)).floor() as i32).clamp(0, 255) as u8;
    let mut parted = [0u32; 3];
    let mut halves = 0;
    // Until each alternative has parted from the page twice: the weight as
    // one division parts on about 2 % of the halves (video2f.md 7.1).
    for _ in 0..2_000_000 {
        if halves > 20 && parted.iter().all(|&n| n >= 2) {
            break;
        }
        let g: [[i32; 3]; 3] = std::array::from_fn(|_| std::array::from_fn(|_| rnd()));
        let mut block = [0u8; 64];
        sm.surface(&g, &mut block, 8);
        for y in 0..8 {
            for x in 0..8 {
                let page = page_smooth(&g, x, y);
                assert_eq!(block[8 * y + x], page, "({x}, {y}) of {g:?}");
                let exact: i64 = (0..9)
                    .map(|c| {
                        i64::from(kernel_weight(x, y, c / 3, c % 3)) * i64::from(g[c % 3][c / 3])
                    })
                    .sum();
                if exact % 29032 != 14516 {
                    continue;
                }
                halves += 1;
                let (mut rows, mut one_div) = (0f32, 0f32);
                for j in 0..3 {
                    for i in 0..3 {
                        rows += kernel_weight(x, y, i, j) as f32 * r * g[j][i] as f32;
                    }
                }
                for i in 0..3 {
                    for j in 0..3 {
                        one_div += (kernel_weight(x, y, i, j) as f32 / 29032.0) * g[j][i] as f32;
                    }
                }
                let up = ((exact + 14516) / 29032).clamp(0, 255) as u8;
                parted[0] += u32::from(round(rows) != page);
                parted[1] += u32::from(round(one_div) != page);
                parted[2] += u32::from(up != page);
            }
        }
    }
    assert!(halves > 20, "{halves} exact halves");
    assert!(parted.iter().all(|&n| n >= 2), "{parted:?} of {halves}");
}

/// 7.1's last step, `clip8(floor(acc + half))` with `half` the float32
/// 0x3EFFFFFD (0.5 less 3 x 2^-25) and the sum in float32, at F11's table
/// of sums. Worked by hand, `u` = 2^-25:
/// - 0.5 + half = 1 - 3u lies between 1 - 4u and 1 - 2u (the float32 step
///   under 1 is 2u); ties go to the even 1 - 4u, so 0. 0.49999997 (0.5 -
///   u) + half = 1 - 4u exactly, 0.
/// - 0.50000006 (0.5 + 2u) + half = 1 - u, a tie between 1 - 2u and 1: the
///   even 1, so 1.
/// - 1.5 + half = 2 - 3u; the step under 2 is 4u, and 2 - 4u is nearer: 1.
///   1.4999999 (1.5 - 4u) gives 2 - 7u, nearer 2 - 8u: 1. 1.5000001 (1.5 +
///   4u) gives 2 + u, rounded to 2: 2.
/// - 2.5 + half = 3 - 3u; the step under 3 is 8u, and 3 is nearer: 3, as
///   are 3.5 and 4.5. 2.4999998 (2.5 - 8u) gives 3 - 11u, nearer 3 - 8u: 2.
///
/// `floor(acc + 0.5)` gives 1, 1 and 2 at 0.49999997, 0.5 and 1.5, and each
/// neighbouring constant leaves one row: 0x3EFFFFFF gives 1 at 0.5,
/// 0x3EFFFFFE gives 2 at 1.5 (2 - 2u ties to the even 2), 0x3EFFFFFC gives
/// 0 at 0.50000006 (1 - 2u exactly).
#[test]
fn the_smoothers_last_step() {
    for (bits, want) in [
        (0x3eff_ffffu32, 0u8), // 0.49999997
        (0x3f00_0000, 0),      // 0.5
        (0x3f00_0001, 1),      // 0.50000006
        (0x3fbf_ffff, 1),      // 1.4999999
        (0x3fc0_0000, 1),      // 1.5
        (0x3fc0_0001, 2),      // 1.5000001
        (0x401f_ffff, 2),      // 2.4999998
        (0x4020_0000, 3),      // 2.5
        (0x4060_0000, 4),      // 3.5
        (0x4090_0000, 5),      // 4.5
    ] {
        let acc = f32::from_bits(bits);
        assert_eq!(recon::smooth_round(acc), want, "{acc} ({bits:#x})");
    }
    assert_eq!(recon::smooth_round(255.5), 255);
    assert_eq!(recon::smooth_round(-0.6), 0);
}

/// 7.1: against `floor(acc + 0.5)` the last step changes exactly three
/// float32 sums in 0..256, 0.49999997, 0.5 and 1.5, each one level down.
/// `half` and 0.5 differ by 3 x 2^-25, so the two floors can part only
/// where `acc + 0.5` is within a few float32 steps of a whole number, that
/// is near some k + 1/2: every float32 within 64 steps either side of each
/// k + 1/2 in 0..256 is tried.
#[test]
fn the_smoothers_last_step_moves_three_sums() {
    let mut moved = Vec::new();
    for k in 0..256u32 {
        let mid = (k as f32 + 0.5).to_bits();
        for b in mid - 64..=mid + 64 {
            let acc = f32::from_bits(b);
            let old = ((acc + 0.5).floor() as i32).clamp(0, 255) as u8;
            let new = recon::smooth_round(acc);
            if new != old {
                assert_eq!(new + 1, old, "{acc}");
                moved.push(b);
            }
        }
    }
    assert_eq!(moved, [0x3eff_ffff, 0x3f00_0000, 0x3fc0_0000]);
}

/// 7.1 through the smoother's surface, on grids whose float32 sum lands
/// on F11's sums. The first is `fmv11` frame 1601's (Y block (76, 54),
/// sample (3, 3)): `S` = 43,548 = 1.5 x 29,032, the sum exactly 1.5 in
/// float32, and RAD's sample 1 where `+ 0.5` gives 2 (video2f.md 7.1).
/// The others were found by a search over small grids (the lane's
/// `tools/lowsums.py`); each sample is what the table above gives.
#[test]
fn the_smoother_on_the_sums_where_half_decides() {
    let sm = Smoother::new();
    for (g, (x, y), sum, want) in [
        (
            [[12, 8, 8], [12, 12, 16], [12, 18, 18]],
            (3, 3),
            0x3fc0_0000u32,
            1u8,
        ),
        (
            [[21, 17, 13], [24, 10, 14], [18, 14, 11]],
            (4, 3),
            0x3fc0_0000,
            1,
        ),
        (
            [[2, 10, 20], [2, 13, 24], [9, 2, 16]],
            (5, 6),
            0x3fc0_0001,
            2,
        ),
        ([[2, 20, 22], [0, 1, 0], [4, 12, 3]], (4, 6), 0x3f00_0000, 0),
        (
            [[14, 24, 13], [2, 3, 16], [2, 5, 5]],
            (3, 7),
            0x3eff_ffff,
            0,
        ),
        ([[19, 7, 7], [3, 5, 17], [2, 3, 21]], (1, 5), 0x3f00_0001, 1),
        (
            [[4, 24, 13], [20, 18, 24], [24, 13, 24]],
            (7, 0),
            0x4020_0000,
            3,
        ),
    ] {
        assert_eq!(page_sum(&g, x, y).to_bits(), sum, "{g:?} ({x}, {y})");
        let mut block = [0u8; 64];
        sm.surface(&g, &mut block, 8);
        assert_eq!(block[8 * y + x], want, "{g:?} ({x}, {y})");
        // The counters' hand-off sees each sample's sum, in raster order.
        let mut seen = Vec::new();
        sm.surface_seen(&g, &mut block, 8, |acc| seen.push(acc.to_bits()));
        assert_eq!((seen.len(), seen[8 * y + x]), (64, sum));
    }
    let s: u32 = (0..9)
        .map(|c| {
            kernel_weight(3, 3, c / 3, c % 3)
                * [[12, 8, 8], [12, 12, 16], [12, 18, 18]][c % 3][c / 3]
        })
        .sum();
    assert_eq!(s, 43_548);
}

/// The decoder's low-sum counts reach the stats: a `0x20` keyframe whose flat
/// luma blocks hold three 3 x 3 grids of DCs, each landing one sample's 7.1
/// float32 sum on one of the three sums (0.49999997, 0.5, 1.5), with blocks
/// of 600 between them (more than 256 from every grid, so never usable).
/// The DCs are multiples of 4, q 0's DC scale (5.4), each level worked here
/// from 11.2's prediction in decode order; width 9 at q 0 is 5.4's `b` 10, so
/// the slice's first block predicts from 0. The counts must equal a walk of
/// every flat block of every plane by 15.3's grid with `page_sum`.
#[test]
fn the_counters_count_the_smoothers_low_sums() {
    let (w, h) = (96u32, 32u32);
    let grids = [
        [[28, 28, 4], [32, 0, 4], [20, 12, 0]],
        [[16, 4, 32], [12, 0, 4], [0, 24, 24]],
        [[0, 8, 12], [0, 16, 8], [4, 16, 0]],
    ];
    let mut want = [[600i32; 12]; 4];
    for (n, g) in grids.iter().enumerate() {
        for row in 0..3 {
            want[row][4 * n..4 * n + 3].copy_from_slice(&g[row]);
        }
    }
    let mut levels = [[0i32; 16]; 3];
    for (m, lm) in levels.iter_mut().enumerate() {
        for (b, level) in lm.iter_mut().enumerate() {
            let (gx, gy) = (4 * m + LUMA_POS[b] % 4, LUMA_POS[b] / 4);
            let pred = match (gx > 0, gy > 0) {
                (false, false) => 0,
                (true, false) => want[gy][gx - 1],
                (false, true) => want[gy - 1][gx],
                (true, true) => {
                    let (l, t, tl) = (want[gy][gx - 1], want[gy - 1][gx], want[gy - 1][gx - 1]);
                    ((t + l) - tl).clamp(l.min(t).min(tl), l.max(t).max(tl))
                }
            };
            assert_eq!((want[gy][gx] - pred) % 4, 0);
            *level = (want[gy][gx] - pred) / 4;
        }
    }
    let mbs: Vec<MbSpec> = levels
        .iter()
        .map(|l| {
            let y = PlaneSpec {
                dc_width: Some(9),
                ..PlaneSpec::dc(0, l)
            };
            intra(y, PlaneSpec::dc(8, &[0; 4]), PlaneSpec::dc(8, &[0; 4]))
        })
        .collect();
    let p = key(w, h, SMOOTH, mbs);
    let mut d = decoder(w, h);
    d.count_into(true);
    d.decode_packet(&p, true).unwrap();
    let mut walked = [0u64; 3];
    for pl in 0..3 {
        let (bw, bh) = if pl == 0 { (12i64, 4i64) } else { (6, 2) };
        let dc = |bx: i64, by: i64| -> Option<i32> {
            (bx >= 0 && by >= 0 && bx < bw && by < bh)
                .then(|| d.block(pl, bx as usize, by as usize).2)
        };
        for by in 0..bh {
            for bx in 0..bw {
                let c = dc(bx, by).unwrap();
                if pl == 0 {
                    assert_eq!(c, want[by as usize][bx as usize], "({bx}, {by})");
                }
                let usable = |x: i64, y: i64| dc(x, y).filter(|v| (v - c).abs() < 256);
                let mut g = [[c; 3]; 3];
                g[1][0] = usable(bx - 1, by).unwrap_or(c);
                g[1][2] = usable(bx + 1, by).unwrap_or(c);
                for col in 0..3 {
                    let x = bx + col as i64 - 1;
                    g[0][col] = usable(x, by - 1).unwrap_or(g[1][col]);
                    g[2][col] = usable(x, by + 1).unwrap_or(g[1][col]);
                }
                for y in 0..8 {
                    for x in 0..8 {
                        let bits = page_sum(&g, x, y).to_bits();
                        if let Some(k) = [0x3eff_ffff, 0x3f00_0000, 0x3fc0_0000]
                            .iter()
                            .position(|&s| s == bits)
                        {
                            walked[k] += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(walked, [1, 1, 1], "one sample on each sum");
    assert_eq!(d.stats().unwrap().smooth_low_sums, walked);
    d.decode_packet(&p, true).unwrap();
    assert_eq!(
        d.stats().unwrap().smooth_low_sums,
        [2, 2, 2],
        "summed frame by frame"
    );
    let mut sum = Stats::default();
    sum.add(d.stats().unwrap());
    sum.add(d.stats().unwrap());
    assert_eq!(sum.smooth_low_sums, [4, 4, 4], "summed decoder by decoder");
}

/// The smoother's counters (test builds) see the three sums by bit pattern
/// and nothing a step away.
#[test]
fn the_low_sum_counter() {
    use super::stats::low_sum;
    let at = |b: u32| low_sum(f32::from_bits(b));
    assert_eq!(
        [0x3eff_ffff, 0x3f00_0000, 0x3fc0_0000].map(at),
        [Some(0), Some(1), Some(2)]
    );
    assert_eq!(
        [0x3eff_fffe, 0x3f00_0001, 0x3fbf_ffff, 0x3fc0_0001].map(at),
        [None; 4]
    );
}

/// `floor(acc + 0.5)` and the clip: a flat grid of 1024 is 1024 x 3630 /
/// 29032 = 128.04, so 128; 2047 is 255.94 + 0.5, 256, clipped to 255; 0 is 0;
/// 8 is 1.0002 and 4 0.5001, both 1; 3 is 0.375, 0.
#[test]
fn the_smoother_rounds_and_clips() {
    let sm = Smoother::new();
    for (c, want) in [(1024, 128u8), (2047, 255), (0, 0), (8, 1), (4, 1), (3, 0)] {
        let mut block = [7u8; 64];
        sm.surface(&[[c; 3]; 3], &mut block, 8);
        assert!(block.iter().all(|&v| v == want), "{c}: {block:?}");
    }
}

/// A `0x20` keyframe smooths its flat blocks with 7.1's surface over
/// video2.md 15.3's grid (neighbours usable when inside, flat and under 256
/// DC units away, the rest substituted), and its edge filter leaves flat
/// intra blocks alone; a `0xc000` frame does neither.
#[test]
fn a_0x20_keyframe_smooths_its_flat_blocks() {
    let (w, h) = (64u32, 32u32);
    let mut y0 = [0; 16];
    y0[1] = 6;
    y0[4] = -9;
    y0[7] = 30;
    let mb0 = intra(
        PlaneSpec::dc(8, &y0),
        PlaneSpec::dc(8, &[4, -4, 0, 2]),
        PlaneSpec::dc(8, &[0; 4]),
    );
    let mbs = vec![mb0, MbSpec::flat(5, 2, -1, 1)];
    let plain = decoder(w, h)
        .decode_packet(&key(w, h, PLAIN, mbs.clone()), true)
        .unwrap()
        .clone();
    let mut d = decoder(w, h);
    let smooth = d
        .decode_packet(&key(w, h, SMOOTH, mbs), true)
        .unwrap()
        .clone();
    let mut changed = false;
    for p in 0..3 {
        let (bw, bh) = if p == 0 { (8i64, 4i64) } else { (4, 2) };
        let dc = |bx: i64, by: i64| -> Option<i32> {
            (bx >= 0 && by >= 0 && bx < bw && by < bh)
                .then(|| d.block(p, bx as usize, by as usize).2)
        };
        for by in 0..bh {
            for bx in 0..bw {
                let c = dc(bx, by).unwrap();
                let usable = |x: i64, y: i64| dc(x, y).filter(|v| (v - c).abs() < 256);
                let mut g = [[c; 3]; 3];
                g[1][0] = usable(bx - 1, by).unwrap_or(c);
                g[1][2] = usable(bx + 1, by).unwrap_or(c);
                for col in 0..3 {
                    let x = bx + col as i64 - 1;
                    g[0][col] = usable(x, by - 1).unwrap_or(g[1][col]);
                    g[2][col] = usable(x, by + 1).unwrap_or(g[1][col]);
                }
                let (bxu, byu) = (bx as usize, by as usize);
                for y in 0..8 {
                    for x in 0..8 {
                        let got = px(&smooth, p, 8 * bxu + x, 8 * byu + y);
                        assert_eq!(
                            got,
                            page_smooth(&g, x, y),
                            "plane {p} block ({bx}, {by}) ({x}, {y})"
                        );
                        changed |= got != px(&plain, p, 8 * bxu + x, 8 * byu + y);
                    }
                }
            }
        }
    }
    assert!(changed, "the smoother moved something");
}

/// The flags drive the filter passes (2.1, 7): a keyframe with an AC block
/// beside a flat one is edge filtered across their vertical edge under
/// `0x20` and `0x8020` but not under `0x4020` (its row then equals the
/// smoother alone, `0xc020`), and only the filtered picture crosses to the
/// next frame (a SKIP frame shows it).
#[test]
fn the_flags_drive_the_filters_and_the_reference_is_filtered() {
    let (w, h) = (32u32, 32u32);
    let mut levels = [0; 16];
    levels[1] = 6;
    levels[2] = -3;
    levels[3] = 2;
    let y = PlaneSpec {
        ac: vec![AcSpec {
            block: 1,
            codebook: false,
            levels: vec![(1, 12), (2, -9)],
        }],
        ..PlaneSpec::dc(8, &levels)
    };
    let mb = || {
        intra(
            y.clone(),
            PlaneSpec::dc(8, &[0; 4]),
            PlaneSpec::dc(8, &[0; 4]),
        )
    };
    let at = |flags: u32| {
        let mut d = decoder(w, h);
        let k = d
            .decode_packet(&key(w, h, flags, vec![mb()]), true)
            .unwrap()
            .clone();
        let s = d
            .decode_packet(&inter(w, h, PLAIN, vec![MbSpec::Skip]), false)
            .unwrap()
            .clone();
        assert_eq!(
            k, s,
            "{flags:#x}: the SKIP frame shows the filtered keyframe"
        );
        k
    };
    // The vertical edge at x = 8 between block 0 (flat) and block 1 (AC):
    // pixels 6..9 of row 3, which no horizontal edge reaches.
    let row = |f: &Frame| (6..10).map(|x| px(f, 0, x, 3)).collect::<Vec<_>>();
    let (none, both) = (at(0xc000), at(0x20));
    assert_ne!(row(&both), row(&none));
    assert_eq!(row(&at(0x8020)), row(&both), "0x8020 keeps vertical edges");
    assert_eq!(
        row(&at(0x4020)),
        row(&at(0xc020)),
        "0x4020 drops vertical edges"
    );
    assert_ne!(row(&at(0xc020)), row(&both));
}

/// Video2.md 15.4's arithmetic at one position (section 14's, every write
/// `clip8`-ed), written out again: p1 and p0 on A's side, q0 and q1 on B's.
fn page_edge(p1: i32, p0: i32, q0: i32, q1: i32, na: u32, nb: u32) -> [u8; 4] {
    let step = q0 - p0;
    let (d0, d1) = ((step + 2) >> 2, (step + 4) >> 3);
    [
        if na <= 3 { p1 + d1 } else { p1 },
        if na < 8 { p0 + d0 } else { p0 },
        if nb < 8 { q0 - d0 } else { q0 },
        if nb <= 3 { q1 - d1 } else { q1 },
    ]
    .map(|v| v.clamp(0, 255) as u8)
}

/// Section 7 on an inter frame (`0x20`): an INTRA macroblock of flat blocks
/// beside a SKIP. Each INTRA block is 7.1's surface over 15.3's grid, where
/// the SKIP's blocks are never usable (not intra, 15.3's last line), then the
/// edge between them takes 15.4's one-intra row: the intra side moves with
/// its n (0), the SKIP side not at all. The SKIP keeps the keyframe's pixels.
#[test]
fn an_inter_frames_flat_intra_blocks_are_smoothed_beside_a_skip() {
    let (w, h) = (64u32, 32u32);
    let mut d = decoder(w, h);
    let key_mbs = vec![MbSpec::flat(8, 0, 0, 0), MbSpec::flat(8, 8, 3, -2)];
    let k = d
        .decode_packet(&key(w, h, PLAIN, key_mbs), true)
        .unwrap()
        .clone();
    let mut y0 = [0; 16];
    y0[1] = 6;
    y0[4] = -9;
    y0[7] = 30;
    let mb0 = intra(
        PlaneSpec::dc(8, &y0),
        PlaneSpec::dc(8, &[4, -4, 0, 2]),
        PlaneSpec::dc(8, &[0; 4]),
    );
    let f = d
        .decode_packet(&inter(w, h, SMOOTH, vec![mb0, MbSpec::Skip]), false)
        .unwrap()
        .clone();
    let (mut smoothed, mut near_skip) = (false, false);
    for p in 0..3 {
        let (bw, bh) = if p == 0 { (8i64, 4i64) } else { (4, 2) };
        let half = bw / 2;
        let flat = |bx: i64, by: i64| -> Option<i32> {
            (bx >= 0 && by >= 0 && bx < bw && by < bh)
                .then(|| d.block(p, bx as usize, by as usize))
                .filter(|b| b.0 && b.1 == 0)
                .map(|b| b.2)
        };
        for by in 0..bh {
            for bx in 0..bw {
                let (bxu, byu) = (bx as usize, by as usize);
                if bx >= half {
                    assert!(!d.block(p, bxu, byu).0);
                    assert_eq!(
                        block_of(&f, p, bxu, byu),
                        block_of(&k, p, bxu, byu),
                        "plane {p} SKIP block ({bx}, {by})"
                    );
                    continue;
                }
                let c = flat(bx, by).expect("an INTRA block without AC");
                let usable = |x: i64, y: i64| flat(x, y).filter(|v| (v - c).abs() < 256);
                let mut g = [[c; 3]; 3];
                g[1][0] = usable(bx - 1, by).unwrap_or(c);
                g[1][2] = usable(bx + 1, by).unwrap_or(c);
                for col in 0..3 {
                    let x = bx + col as i64 - 1;
                    g[0][col] = usable(x, by - 1).unwrap_or(g[1][col]);
                    g[2][col] = usable(x, by + 1).unwrap_or(g[1][col]);
                }
                if bx == half - 1 {
                    // The SKIP's offered DC would be usable were it flat.
                    near_skip |= (d.block(p, bxu + 1, byu).2 - c).abs() < 256;
                }
                for y in 0..8 {
                    let mut row: [u8; 8] = std::array::from_fn(|x| page_smooth(&g, x, y));
                    smoothed |= row.iter().any(|&v| i32::from(v) != (c + 4) / 8);
                    if bx == half - 1 {
                        let (q, py) = (8 * half as usize, 8 * byu + y);
                        let kq = |x: usize| i32::from(px(&k, p, x, py));
                        let e = page_edge(
                            i32::from(row[6]),
                            i32::from(row[7]),
                            kq(q),
                            kq(q + 1),
                            0,
                            64,
                        );
                        (row[6], row[7]) = (e[0], e[1]);
                    }
                    let got: [u8; 8] = std::array::from_fn(|x| px(&f, p, 8 * bxu + x, 8 * byu + y));
                    assert_eq!(got, row, "plane {p} INTRA block ({bx}, {by}) row {y}");
                }
            }
        }
    }
    assert!(
        smoothed && near_skip,
        "the case must smooth and sit near the SKIP"
    );
}

/// 15.4's vector rule on an inter frame (`0x20`): MOTION macroblock 0 (the
/// slice's first, so its vectors are its deltas) moves quadrants 1 and 3 by
/// `dx` half pels, two SKIPs beside it. No block is intra, so the smoother
/// has nothing to do and the edge filter acts only where neighbouring
/// quadrants' vectors part by 2 or more: at full strength (0, 0) on the
/// vertical edges at luma x 16 and 32 and chroma x 8 and 16, worked here
/// from the `0xc000` decode. 1 half pel apart, nothing moves.
#[test]
fn an_inter_frames_edges_follow_the_quadrant_vectors() {
    let (w, h) = (96u32, 32u32);
    let k = key(
        w,
        h,
        PLAIN,
        vec![
            MbSpec::flat(8, 3, 2, -2),
            MbSpec::flat(8, -2, 1, 1),
            MbSpec::flat(8, 0, 0, 0),
        ],
    );
    let run = |flags: u32, dx: i32| {
        let mut d = decoder(w, h);
        d.decode_packet(&k, true).unwrap();
        let m = MbSpec::Motion(VectorSpec::deltas([[0, 0], [dx, 0], [0, 0], [dx, 0]]));
        let f = d
            .decode_packet(
                &inter(w, h, flags, vec![m, MbSpec::Skip, MbSpec::Skip]),
                false,
            )
            .unwrap()
            .clone();
        assert_eq!(
            (d.vector(0, 0), d.vector(1, 0), d.vector(1, 1)),
            ([0, 0], [dx, 0], [dx, 0])
        );
        f
    };
    assert_eq!(run(SMOOTH, 1), run(PLAIN, 1), "1 half pel apart");
    let (on, off) = (run(SMOOTH, 2), run(PLAIN, 2));
    let mut moved = false;
    for (p, edges, pw, ph) in [
        (0, [16, 32], 96, 32),
        (1, [8, 16], 48, 16),
        (2, [8, 16], 48, 16),
    ] {
        for y in 0..ph {
            for x in 0..pw {
                let v = |xx: usize| i32::from(px(&off, p, xx, y));
                let want = match edges.iter().find(|&&e| x + 2 >= e && x < e + 2) {
                    Some(&e) => page_edge(v(e - 2), v(e - 1), v(e), v(e + 1), 0, 0)[x + 2 - e],
                    None => px(&off, p, x, y),
                };
                moved |= want != px(&off, p, x, y);
                assert_eq!(px(&on, p, x, y), want, "plane {p} ({x}, {y})");
            }
        }
    }
    assert!(moved, "the edge filter moved something");
}

/// Section 7: no residual edge filter. A RESIDUAL macroblock at q 8 (DC
/// scale 10) with luma levels 5 and -5 in blocks 0 and 1: 11.3 makes the
/// left block column DC 50 (adding `trunc(50/8 + 1/2)` = 6) and the rest 0,
/// so the edge at x 8 parts DCs by 50 and pixels by 6. Video2.md 14 would
/// filter it (DCs more than 32 apart) to 133, 133, 129, 129; `f` leaves
/// 134, 134, 128, 128, and under `0x20` too (no intra block to smooth, one
/// vector everywhere, so no frame edge).
#[test]
fn a_residual_macroblock_has_no_edge_filter() {
    let mut y = [0; 16];
    y[0] = 5;
    y[1] = -5;
    for flags in [PLAIN, SMOOTH] {
        let mut d = decoder(32, 32);
        d.decode_packet(&key(32, 32, PLAIN, vec![MbSpec::flat(8, 0, 0, 0)]), true)
            .unwrap();
        let f = d
            .decode_packet(&inter(32, 32, flags, vec![residual_y(8, &y)]), false)
            .unwrap();
        for row in 0..32 {
            let got: [u8; 4] = std::array::from_fn(|i| px(f, 0, 6 + i, row));
            assert_eq!(got, [134, 134, 128, 128], "{flags:#x} row {row}");
        }
    }
    // Section 14 on the residuals 6 | 0 (DCs 50 apart, over its 32) would
    // move them to 5, 5, 1, 1.
    assert_eq!(page_edge(6, 6, 0, 0, 0, 0), [5, 5, 1, 1]);
}

/// 5.5's AC count `n` is the number of non-zero levels, and 15.4's strengths
/// read it: a keyframe whose luma row 0 holds blocks of n 0, 2, 5 and 9 (one
/// a band of 15.4: none, up to 3, 4 to 7, 8 and up) at distinct DCs, decoded
/// under `0x8000` (vertical edges alone, no smoother) and `0xc000`. The
/// three edges of row 0 are 15.4's arithmetic on the `0xc000` pixels with
/// those counts; nothing else moves.
#[test]
fn the_ac_count_sets_the_edge_strength() {
    let counts = [0u32, 2, 5, 9];
    let levels = |n: u32| -> Vec<(usize, i32)> {
        (1..=n as usize)
            .map(|i| {
                (
                    i,
                    if i % 2 == 0 {
                        -3 - i as i32
                    } else {
                        4 + i as i32
                    },
                )
            })
            .collect()
    };
    let mut dc = [0; 16];
    (dc[0], dc[1], dc[4], dc[5]) = (-6, 5, -4, 7);
    // Raster row 0 is blocks 0, 1, 4 and 5 in block order.
    let y = PlaneSpec {
        ac: [(1, 2), (4, 5), (5, 9)]
            .map(|(block, n)| AcSpec {
                block,
                codebook: false,
                levels: levels(n),
            })
            .to_vec(),
        ..PlaneSpec::dc(8, &dc)
    };
    let mb = || {
        vec![intra(
            y.clone(),
            PlaneSpec::dc(8, &[0; 4]),
            PlaneSpec::dc(8, &[0; 4]),
        )]
    };
    let mut d = decoder(32, 32);
    let plain = d
        .decode_packet(&key(32, 32, PLAIN, mb()), true)
        .unwrap()
        .clone();
    let filtered = d
        .decode_packet(&key(32, 32, 0x8000, mb()), true)
        .unwrap()
        .clone();
    assert_eq!(
        [0, 1, 2, 3].map(|bx| u32::from(d.block(0, bx, 0).1)),
        counts
    );
    let expect = |n: [u32; 4]| -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..8 {
            let mut row: Vec<u8> = (0..32).map(|x| px(&plain, 0, x, y)).collect();
            for e in 1..4 {
                let x = 8 * e;
                let v = |i: usize| i32::from(row[i]);
                let o = page_edge(v(x - 2), v(x - 1), v(x), v(x + 1), n[e - 1], n[e]);
                row[x - 2..x + 2].copy_from_slice(&o);
            }
            out.extend(row);
        }
        out
    };
    let got: Vec<u8> = (0..8)
        .flat_map(|y| (0..32).map(move |x| (x, y)))
        .map(|(x, y)| px(&filtered, 0, x, y))
        .collect();
    assert_eq!(got, expect(counts));
    for y in 8..32 {
        for x in 0..32 {
            assert_eq!(px(&filtered, 0, x, y), px(&plain, 0, x, y), "({x}, {y})");
        }
    }
    // The case parts every band: a count capped at 1, 3 or 7 would filter
    // some edge otherwise.
    for cap in [1, 3, 7] {
        assert_ne!(
            expect(counts.map(|n| n.min(cap))),
            expect(counts),
            "cap {cap}"
        );
    }
}

// ---- Counters, seam and state hooks -----------------------------------------

/// The counters behind the disc run's page facts count what they name. The
/// RESIDUAL macroblock's luma (q 0): quadrant 0 has DCs 4, 4, 12, 12 (block
/// 2's CBP bit set over a coded zero), quadrant 1 16 throughout, quadrant 2
/// 12 throughout, quadrant 3 16: all DC-only. C1's -12 everywhere is DC-only;
/// C2 has AC.
#[test]
fn the_counters_count_what_they_name() {
    let mut d = decoder(64, 32);
    d.count_into(true);
    let mut y = [0; 16];
    y[0] = 1;
    let p = key(
        64,
        32,
        SMOOTH,
        vec![y_start(7, &y, 0), MbSpec::flat(3, 0, 0, 0)],
    );
    d.decode_packet(&p, true).unwrap();
    let mut levels = [0; 16];
    levels[..5].copy_from_slice(&[1, 0, 2, 0, 3]);
    let res = MbSpec::Residual(
        still(),
        [
            PlaneSpec {
                ac: vec![AcSpec {
                    block: 2,
                    codebook: false,
                    levels: vec![(1, 0)],
                }],
                ..PlaneSpec::dc(0, &levels)
            },
            PlaneSpec::dc(0, &[-3, 0, 0, 0]),
            PlaneSpec {
                ac: vec![AcSpec {
                    block: 0,
                    codebook: true,
                    levels: vec![(1, 2)],
                }],
                ..PlaneSpec::dc(0, &[0; 4])
            },
        ],
    );
    let motion = MbSpec::Motion(VectorSpec::deltas([[0, 0]; 4]));
    d.decode_packet(&inter(64, 32, PLAIN, vec![res, motion]), false)
        .unwrap();
    let s = d.stats().unwrap();
    assert_eq!((s.frames, s.keyframes), (2, 1));
    assert_eq!(s.flag_words, vec![(SMOOTH, 1), (PLAIN, 1)]);
    assert_eq!(s.mb_types, [2, 0, 1, 1]);
    assert_eq!((s.quantisers[0][7], s.quantisers[0][3]), (1, 1));
    assert_eq!((s.quantisers[1][8], s.quantisers[2][3]), (1, 1));
    assert_eq!(
        (s.quantisers[3][0], s.quantisers[4][0], s.quantisers[5][0]),
        (1, 1, 1)
    );
    assert_eq!((s.slice_first_planes, s.slice_first_from_zero), (3, 0));
    assert_eq!((s.ac_quadrants, s.dc_only_quadrants), (1, 5));
    assert_eq!(s.zero_level_blocks, 1);
    assert_eq!((s.dc_only_4, s.dc_only_12, s.dc_only_minus_12), (2, 6, 4));
    assert_eq!(s.dc_only_20, 0);
    assert_eq!(s.vectors_moved, [0, 0]);
    assert_eq!((s.offset_word_mismatches, s.loose_ends), (0, 0));
    // Two slices: slice 2 on its offset word, then the same packet with its
    // offset word a word off, which the decode never reads but the counter
    // sees.
    let mut d2 = decoder(32, 96);
    d2.count_into(true);
    let mut p = key(32, 96, PLAIN, vec![MbSpec::flat(8, 0, 0, 0); 3]);
    d2.decode_packet(&p, true).unwrap();
    assert_eq!(d2.stats().unwrap().offset_word_mismatches, 0);
    p[4] = p[4].wrapping_add(4);
    d2.decode_packet(&p, true).unwrap();
    assert_eq!(d2.stats().unwrap().offset_word_mismatches, 1);
    // b >= 10 is counted.
    let mut d = decoder(32, 32);
    d.count_into(true);
    let mb = intra(
        PlaneSpec {
            dc_width: Some(8),
            ..PlaneSpec::dc(7, &[0; 16])
        },
        PlaneSpec::dc(8, &[0; 4]),
        PlaneSpec::dc(8, &[0; 4]),
    );
    d.decode_packet(&key(32, 32, PLAIN, vec![mb]), true)
        .unwrap();
    assert_eq!(d.stats().unwrap().slice_first_from_zero, 1);
    // A disc run sums one decoder's counts a file.
    let mut sum = Stats::default();
    sum.add(d.stats().unwrap());
    sum.add(d.stats().unwrap());
    assert_eq!(sum.slice_first_planes, 6);
    assert_eq!(sum.flag_words, vec![(PLAIN, 2)]);
    assert_eq!(sum.quantisers[0][7], 2);
}

/// The frame's end is the bit after its last macroblock (the last slice's
/// end), and a frame ending 32 or more bits before its packet's end is
/// counted as a loose end: the counter behind the disc walk's re-measure of
/// F1's "0 to 31 bits". A word of zeros after a writer packet moves neither
/// the end nor the frame and makes one loose end; the edge is 32 spare bits.
#[test]
fn the_frame_end_and_its_loose_ends() {
    use super::super::decode::FrameBits;
    for (w, h, n) in [(32u32, 32u32, 1usize), (32, 640, 20)] {
        let p = key(w, h, PLAIN, vec![MbSpec::flat(8, 1, 0, 0); n]);
        let mut d = decoder(w, h);
        d.count_into(true);
        let f = d.decode_packet(&p, true).unwrap().clone();
        let end = d.frame_bits().end;
        assert_eq!(Some(&end), d.frame_bits().slice_ends.last(), "{w}x{h}");
        assert!(8 * p.len() as u64 - end < 32, "{w}x{h}");
        assert_eq!(d.stats().unwrap().loose_ends, 0, "{w}x{h}");
        let mut longer = p.clone();
        longer.extend([0; 4]);
        assert_eq!(d.decode_packet(&longer, true).unwrap(), &f, "{w}x{h}");
        assert_eq!(d.frame_bits().end, end, "{w}x{h}");
        assert_eq!(d.stats().unwrap().loose_ends, 1, "{w}x{h}");
    }
    let at = |spare: u64| {
        let mut s = Stats::default();
        let bits = FrameBits {
            end: 8 * 64 - spare,
            ..FrameBits::default()
        };
        s.frame(PLAIN, true, 0, &bits, 64);
        s.loose_ends
    };
    assert_eq!([0, 31, 32, 33].map(at), [0, 0, 1, 1]);
}

/// Through the crate's trait (AW.54's contracts for `f`): a fresh decoder
/// refuses an inter frame (video2.md 16, which video2f.md 8 keeps), and a
/// packet refused mid-stream, early or part way through, leaves the
/// reference the last frame that decoded.
#[test]
fn the_seam_contracts_through_the_trait() {
    use crate::container::Header;
    use crate::fixtures::{FrameSpec as Container, Movie};
    use crate::video::VideoDecoder;
    let k = key(32, 32, PLAIN, vec![MbSpec::flat(8, 4, -2, 1)]);
    let k2 = key(32, 32, PLAIN, vec![MbSpec::flat(8, -6, 0, 0)]);
    let skip = inter(32, 32, PLAIN, vec![MbSpec::Skip]);
    let movie = Movie::new(crate::Family::Bink2, b'f', 32, 32)
        .video_flags(0x10)
        .frame(Container::new(true, vec![], k.clone()))
        .build();
    let header = Header::read(&movie, movie.len() as u64).unwrap();
    let mut d: Box<dyn VideoDecoder> = crate::video::open(&header).unwrap();
    assert_eq!(d.decode(&skip, false).unwrap_err().field(), "reference");
    let first = d.decode(&k, true).unwrap().clone();
    assert!(d.decode(&k2[..10], true).is_err());
    assert_eq!(d.decode(&skip, false).unwrap(), &first);
    // C1's quantiser past 15 after Y decoded into the frame being built.
    let bad = key(
        32,
        32,
        PLAIN,
        vec![intra(
            PlaneSpec::dc(8, &[9; 16]),
            PlaneSpec::dc(16, &[0; 4]),
            PlaneSpec::dc(8, &[0; 4]),
        )],
    );
    assert_eq!(d.decode(&bad, true).unwrap_err().field(), "quantiser");
    assert_eq!(d.decode(&skip, false).unwrap(), &first);
}

/// A decoder started at a keyframe decodes what one that saw the frames
/// before does from there on (video2.md 16: a keyframe needs no reference,
/// and everything else restarts per frame, slice or row).
#[test]
fn a_decode_from_a_keyframe_forgets_what_came_before() {
    let (w, h) = (64u32, 64u32);
    let k1 = key(
        w,
        h,
        SMOOTH,
        vec![
            MbSpec::flat(8, 3, 1, -1),
            MbSpec::flat(9, -2, 0, 0),
            MbSpec::flat(4, 1, 1, 1),
            MbSpec::flat(12, 0, 2, 0),
        ],
    );
    let m = inter(
        w,
        h,
        SMOOTH,
        vec![
            MbSpec::Motion(VectorSpec::deltas([[5, -3]; 4])),
            MbSpec::Skip,
            residual_y(3, &[2; 16]),
            MbSpec::flat(8, 1, 0, 0),
        ],
    );
    let k2 = key(
        w,
        h,
        SMOOTH,
        vec![
            MbSpec::flat(7, -3, 0, 2),
            MbSpec::flat(8, 0, 0, 0),
            MbSpec::flat(8, 0, 0, 0),
            MbSpec::flat(8, 5, 0, 0),
        ],
    );
    let mut full = decoder(w, h);
    full.decode_packet(&k1, true).unwrap();
    full.decode_packet(&m, false).unwrap();
    let a = full.decode_packet(&k2, true).unwrap().clone();
    let b = full.decode_packet(&m, false).unwrap().clone();
    let mut late = decoder(w, h);
    assert_eq!(late.decode_packet(&k2, true).unwrap(), &a);
    assert_eq!(late.decode_packet(&m, false).unwrap(), &b);
}

/// A keyframe sets every block's state (15.2) afresh: an inter frame's
/// INTRA macroblock reads AC in every block of every plane (a non-zero n),
/// and the next keyframe codes that macroblock flat (n 0), DCs stepping from
/// its neighbours', under `0x20`. A decode that kept the inter frame's n, or
/// its intra flags, would leave those blocks unsmoothed; a decoder started at
/// the keyframe must give the same frame.
#[test]
fn a_keyframe_forgets_the_last_frames_block_state() {
    let (w, h) = (64u32, 64u32);
    let with_ac = |n: usize| PlaneSpec {
        ac: (0..n)
            .map(|block| AcSpec {
                block,
                codebook: false,
                levels: vec![(1, 3)],
            })
            .collect(),
        ..PlaneSpec::dc(8, &[])
    };
    let k1 = key(w, h, SMOOTH, vec![MbSpec::flat(8, 0, 0, 0); 4]);
    let mut mbs = vec![MbSpec::Skip; 4];
    mbs[3] = intra(with_ac(16), with_ac(4), with_ac(4));
    let m = inter(w, h, SMOOTH, mbs);
    let mut mbs = vec![MbSpec::flat(8, 0, 0, 0); 4];
    mbs[3] = MbSpec::flat(8, 5, 3, -3);
    let k2 = key(w, h, SMOOTH, mbs);
    let mut full = decoder(w, h);
    full.decode_packet(&k1, true).unwrap();
    full.decode_packet(&m, false).unwrap();
    // Macroblock 3's first block in each plane holds a non-zero n.
    assert!((0..3).all(|p| {
        let at = if p == 0 { 4 } else { 2 };
        full.block(p, at, at).1 > 0
    }));
    let a = full.decode_packet(&k2, true).unwrap().clone();
    let mut late = decoder(w, h);
    assert_eq!(late.decode_packet(&k2, true).unwrap(), &a);
}

/// The dequantiser's order reaches the samples: a keyframe block found by a
/// walk, its DC set by the slice-start value (levels 0, width 0), where the
/// page's premultiplied product and the patch's `(v * scale) * M` give
/// different samples, decodes the page's way, and the test-only switch
/// (`set_dequant_order`) gives the patch's.
#[test]
fn the_dequantiser_order_reaches_the_samples() {
    let mut s = 0x0123_4567_89ab_cdefu64;
    let mut rnd = |n: u64| {
        s = s
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (s >> 33) % n
    };
    let mut found = None;
    for _ in 0..50_000 {
        let q = rnd(16) as usize;
        // b = f_dc_start_base[q] - 1 at width 0: 10 - b bits of start value.
        let bits = 11 - u32::from(F_DC_START_BASE[q]);
        let start = rnd(1 << bits) as i32 - (1 << (bits - 1));
        let dc = (1024 + start * f32::from_bits(F_DC_SCALE[q]) as i32).clamp(0, 2047);
        let levels: Vec<(usize, i32)> = (0..4)
            .map(|_| (1 + rnd(63) as usize, rnd(41) as i32 - 20))
            .collect::<std::collections::BTreeMap<_, _>>()
            .into_iter()
            .collect();
        let page = intra_block_with(dc, &F_SCAN_LUMA, &levels, |pos, v| page_coef(0, q, pos, v));
        let patch = intra_block_with(dc, &F_SCAN_LUMA, &levels, |pos, v| patch_coef(0, q, pos, v));
        if page != patch {
            found = Some((q, start, levels, page, patch));
            break;
        }
    }
    let (q, start, levels, page, patch) = found.expect("a block the two orders part");
    let mb = intra(
        PlaneSpec {
            start,
            ac: vec![AcSpec {
                block: 0,
                codebook: false,
                levels,
            }],
            ..PlaneSpec::dc(q as i32, &[0; 16])
        },
        PlaneSpec::dc(8, &[0; 4]),
        PlaneSpec::dc(8, &[0; 4]),
    );
    let p = key(32, 32, PLAIN, vec![mb]);
    let mut d = decoder(32, 32);
    assert_eq!(block_of(d.decode_packet(&p, true).unwrap(), 0, 0, 0), page);
    d.set_dequant_order(DequantOrder::LevelFirst);
    assert_eq!(block_of(d.decode_packet(&p, true).unwrap(), 0, 0, 0), patch);
}
