//! Bink 2 revision `f` video packets built in code from video2f.md's syntax
//! (design decision 8), for the unit tests here and the property test: a
//! keyframe of chosen DC and AC levels a plane, the slice-start values, an
//! inter frame of SKIP, MOTION, RESIDUAL and INTRA macroblocks. No attempt
//! at compression: each element takes a simple code that reads back to the
//! value asked for.
//!
//! The writer keeps the decoder's row state (six quantisers from 8, six CBP
//! histories from 0, section 3), so quantisers are asked for as values and
//! written as deltas, and each CBP is written against what the decoder will
//! read it against.

use super::super::decode::Geometry;
use super::decode::slice_rows;
/// 5.4's `b` for a quantiser and a DC width, so a caller can ask for a start
/// value the plane has room for (none at `b >= 10`).
pub use super::syntax::start_bits;
use super::tables::{
    F_AC_LEVEL_CODE0, F_AC_LEVEL_CODE1, F_AC_RUN_CODE0, F_AC_RUN_CODE1, F_DQ_CODE,
};
use crate::bits::BitWriter;

/// One coded block's AC (5.5).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AcSpec {
    /// The block, in block order (0-15 Y, 0-3 chroma).
    pub block: usize,
    /// The codebook bit: the block reads the `1` level and run tables.
    pub codebook: bool,
    /// (scan index 1 to 63, level -1025 to 1025), a level of 0 being a coded
    /// zero. Scan index 1 is always coded (as 0 when not listed).
    pub levels: Vec<(usize, i32)>,
}

/// One coded plane (section 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaneSpec {
    /// The plane's quantiser, written as a delta from the row's (8 at a row's
    /// start, then the last coded for this plane and kind). Values past
    /// 0..=15 are written for the refusal tests.
    pub q: i32,
    /// DC levels in block order (16 Y, 4 chroma); empty is all 0.
    pub dc: Vec<i32>,
    /// A DC width wider than the levels need (5.4: 0 to 10).
    pub dc_width: Option<u32>,
    /// An intra plane of a slice's first macroblock: the start value `v` of
    /// 5.4 before its shift by the width, written when `b < 10`.
    pub start: i32,
    pub ac: Vec<AcSpec>,
}

impl Default for PlaneSpec {
    fn default() -> PlaneSpec {
        PlaneSpec {
            q: 8,
            dc: Vec::new(),
            dc_width: None,
            start: 0,
            ac: Vec::new(),
        }
    }
}

impl PlaneSpec {
    /// DC levels at quantiser `q`, no AC.
    pub fn dc(q: i32, levels: &[i32]) -> PlaneSpec {
        PlaneSpec {
            q,
            dc: levels.to_vec(),
            ..PlaneSpec::default()
        }
    }

    /// The CBP the blocks ask for: bit k with AC, bit 16 + k its codebook.
    pub fn cbp(&self) -> u32 {
        self.ac.iter().fold(0, |p, a| {
            p | 1 << a.block | u32::from(a.codebook) << (16 + a.block)
        })
    }
}

/// A MOTION or RESIDUAL macroblock's vectors (6.1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VectorSpec {
    /// Quadrants 0-3, (x, y) in half luma pels.
    pub deltas: [[i32; 2]; 4],
    /// The slice's first macroblock only: the start offset of each component
    /// (a multiple of 16 up to 496 either way).
    pub start: [i32; 2],
}

impl VectorSpec {
    pub fn deltas(deltas: [[i32; 2]; 4]) -> VectorSpec {
        VectorSpec {
            deltas,
            start: [0, 0],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MbSpec {
    /// Y, C1, C2.
    Intra([PlaneSpec; 3]),
    Skip,
    Motion(VectorSpec),
    Residual(VectorSpec, [PlaneSpec; 3]),
}

impl MbSpec {
    /// An INTRA macroblock of DC levels alone, the same in every block of a
    /// plane, at quantiser `q` in every plane.
    pub fn flat(q: i32, y: i32, c1: i32, c2: i32) -> MbSpec {
        MbSpec::Intra([
            PlaneSpec::dc(q, &[y; 16]),
            PlaneSpec::dc(q, &[c1; 4]),
            PlaneSpec::dc(q, &[c2; 4]),
        ])
    }

    fn type_bits(&self) -> u32 {
        match self {
            MbSpec::Intra(_) => 0,
            MbSpec::Skip => 1,
            MbSpec::Motion(_) => 2,
            MbSpec::Residual(..) => 3,
        }
    }
}

/// What a packet carries: the frame flags word (2.1) and every
/// macroblock's spec; the slices and the offset word follow from the size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameSpec {
    pub flags: u32,
    /// Every macroblock in raster order.
    pub mbs: Vec<MbSpec>,
}

impl FrameSpec {
    pub fn new(flags: u32, mbs: Vec<MbSpec>) -> FrameSpec {
        FrameSpec { flags, mbs }
    }
}

/// The table for a codebook bit.
fn book<T>(codebook: bool, zero: T, one: T) -> T {
    if codebook { one } else { zero }
}

/// One code from a `(length, value)` row, the first bit read in bit 0.
fn put_code(w: &mut BitWriter, row: [u16; 2]) {
    w.put(u32::from(row[0]), u32::from(row[1]));
}

/// Section 5.3 backwards: `|delta|` from `f_dq_code`, then its sign.
pub fn put_dq(w: &mut BitWriter, delta: i32) {
    let m = delta.unsigned_abs() as usize;
    assert!(m <= 15, "a quantiser delta of {delta}");
    w.put(u32::from(F_DQ_CODE[m][0]), u32::from(F_DQ_CODE[m][1]));
    if m != 0 {
        w.put_bit(delta < 0);
    }
}

/// 5.1's or 5.2's per-bit codebook bits: one a set bit of `m`, lowest first.
fn put_hi_bits(w: &mut BitWriter, m: u32, h: u32) {
    for j in [1, 2, 4, 8] {
        if m & j != 0 {
            w.put_bit(h & j != 0);
        }
    }
}

/// Section 5.1 backwards: `want` against the history `prev`, reusing what can
/// be reused. Answers `want`.
pub fn put_luma_cbp(w: &mut BitWriter, prev: u32, want: u32) -> u32 {
    let lo = want & 0xffff;
    assert_eq!((want >> 16) & !lo, 0, "codebook bits off the mask");
    if want == prev {
        w.put(2, 0b11);
        return want;
    }
    if lo == prev & 0xffff {
        w.put(2, 0b01);
    } else {
        w.put_bit(false);
        let mut nib = (prev >> 4) & 0xf;
        for g in 0..4 {
            let v = (lo >> (4 * g)) & 0xf;
            if v == nib {
                w.put_bit(true);
            } else {
                w.put_bit(false);
                w.put(4, v);
                nib = v;
            }
        }
    }
    let mut h = (prev >> 20) & 0xf;
    for g in 0..4 {
        let m = (lo >> (4 * g)) & 0xf;
        let want_h = (want >> (16 + 4 * g)) & 0xf;
        match m.count_ones() {
            0 => {}
            1 => put_hi_bits(w, m, want_h),
            _ if h & m == want_h => w.put_bit(true),
            _ => {
                w.put_bit(false);
                put_hi_bits(w, m, want_h);
            }
        }
        h = want_h;
    }
    want
}

/// Section 5.2 backwards. Answers `want`.
pub fn put_chroma_cbp(w: &mut BitWriter, prev: u32, want: u32) -> u32 {
    let lo = want & 0xf;
    let want_h = (want >> 16) & 0xf;
    assert_eq!(want & !0xf_000f, 0, "a chroma CBP of {want:#x}");
    assert_eq!(want_h & !lo, 0, "codebook bits off the mask");
    if want == prev {
        w.put(2, 0b11);
        return want;
    }
    if lo == prev & 0xf {
        w.put(2, 0b01);
    } else {
        w.put_bit(false);
        w.put(4, lo);
    }
    if lo == 0 {
        return want;
    }
    if lo.count_ones() >= 2 {
        if (prev >> 16) & lo == want_h {
            w.put_bit(true);
            return want;
        }
        w.put_bit(false);
    }
    put_hi_bits(w, lo, want_h);
    want
}

/// The width of 5.4 and 6.1: 3 bits, 7 extended by 2.
fn put_width(w: &mut BitWriter, width: u32) {
    assert!(width <= 10, "a width of {width}");
    w.put(3, width.min(7));
    if width >= 7 {
        w.put(2, width - 7);
    }
}

/// The smallest width holding every magnitude.
fn width_of(values: &[i32]) -> u32 {
    let most = values.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
    32 - most.leading_zeros()
}

/// Magnitudes of `width` bits in groups of four, each group's signs after.
fn put_signed_groups(w: &mut BitWriter, width: u32, values: &[i32]) {
    for group in values.chunks(4) {
        for v in group {
            assert!(v.unsigned_abs() < 1 << width, "{v} in {width} bits");
            w.put(width, v.unsigned_abs());
        }
        for v in group {
            if *v != 0 {
                w.put_bit(*v < 0);
            }
        }
    }
}

/// Section 5.4 backwards: the width (the levels' own, or `forced`) and the
/// levels. Answers the width.
pub fn put_dc_levels(w: &mut BitWriter, levels: &[i32], forced: Option<u32>) -> u32 {
    let width = forced.unwrap_or_else(|| width_of(levels));
    assert!(
        width >= width_of(levels),
        "levels {levels:?} in {width} bits"
    );
    put_width(w, width);
    if width > 0 {
        put_signed_groups(w, width, levels);
    }
    width
}

/// 5.4's start value `v` (before the shift) at quantiser `q` and width
/// `width`: `10 - b` bits and a sign, or nothing when `b >= 10`.
pub fn put_dc_start(w: &mut BitWriter, q: i32, width: u32, v: i32) {
    let b = start_bits(q, width);
    if b >= 10 {
        assert_eq!(v, 0, "no start value at b {b}");
        return;
    }
    assert!(
        v.unsigned_abs() < 1 << (10 - b),
        "a start value of {v} in {} bits",
        10 - b
    );
    w.put(10 - b, v.unsigned_abs());
    if v != 0 {
        w.put_bit(v < 0);
    }
}

/// One level of 5.5 backwards: symbol 0 for a coded zero, `|v|` up to 3,
/// else the symbol whose extra bits reach it; then the sign.
pub fn put_ac_level(w: &mut BitWriter, codebook: bool, v: i32) {
    let t = book(codebook, &F_AC_LEVEL_CODE0, &F_AC_LEVEL_CODE1);
    let a = v.unsigned_abs();
    assert!(a <= 1025, "an AC level of {v}");
    if a == 0 {
        put_code(w, t[0]);
        return;
    }
    if a <= 3 {
        put_code(w, t[a as usize]);
    } else {
        let k = 31 - (a - 2).leading_zeros();
        put_code(w, t[k as usize + 3]);
        w.put(k, a - 2 - (1 << k));
    }
    w.put_bit(v < 0);
}

/// One run symbol of 5.5 (0 to 13), with symbol 11's six bits.
pub fn put_run(w: &mut BitWriter, codebook: bool, symbol: usize, extra: u32) {
    let t = book(codebook, &F_AC_RUN_CODE0, &F_AC_RUN_CODE1);
    put_code(w, t[symbol]);
    if symbol == 11 {
        w.put(6, extra);
    }
}

/// One block's AC (5.5 backwards): the level at each scan index from 1 up
/// to the last listed, each followed by the run to the next listed one
/// (symbols 0-10 or 11 with six bits), and symbol 12 after the last unless
/// it sits at 63.
pub fn put_ac_block(w: &mut BitWriter, codebook: bool, levels: &[(usize, i32)]) {
    let mut sorted = levels.to_vec();
    sorted.sort_by_key(|l| l.0);
    let mut i = 1;
    let mut next = sorted.iter().peekable();
    loop {
        let v = match next.peek() {
            Some(&&(p, v)) if p == i => {
                next.next();
                v
            }
            _ => 0,
        };
        put_ac_level(w, codebook, v);
        if i > 62 {
            return;
        }
        i += 1;
        match next.peek() {
            None => {
                put_run(w, codebook, 12, 0);
                return;
            }
            Some(&&(p, _)) => {
                assert!(p >= i && p < 64, "scan index {p} after {i}");
                let adv = p - i;
                if adv <= 10 {
                    put_run(w, codebook, adv, 0);
                } else {
                    put_run(w, codebook, 11, adv as u32);
                }
                i = p;
            }
        }
    }
}

/// Section 6.1 backwards for one component of the four deltas, with the
/// start offset in a slice's first macroblock.
pub fn put_vector_component(w: &mut BitWriter, d: [i32; 4], first: bool, start: i32) {
    let width = width_of(&d);
    put_width(w, width);
    if width > 0 {
        put_signed_groups(w, width, &d);
    }
    if first {
        assert!(
            start % 16 == 0 && start.unsigned_abs() <= 496,
            "a start offset of {start}"
        );
        w.put(5, start.unsigned_abs() / 16);
        if start != 0 {
            w.put_bit(start < 0);
        }
    } else {
        assert_eq!(
            start, 0,
            "a start offset outside the slice's first macroblock"
        );
    }
}

pub fn put_vectors(w: &mut BitWriter, v: &VectorSpec, first: bool) {
    for axis in 0..2 {
        put_vector_component(w, v.deltas.map(|d| d[axis]), first, v.start[axis]);
    }
}

/// A row's state as the decoder keeps it (section 3).
struct Row {
    q: [i32; 6],
    hist: [u32; 6],
}

/// One coded plane: CBP, quantiser delta, DC levels (and the start value),
/// AC blocks in block order.
fn put_plane(
    w: &mut BitWriter,
    row: &mut Row,
    p: usize,
    residual: bool,
    first: bool,
    s: &PlaneSpec,
) {
    let k = p + 3 * usize::from(residual);
    let n = if p == 0 { 16 } else { 4 };
    let cbp = s.cbp();
    row.hist[k] = if p == 0 {
        put_luma_cbp(w, row.hist[k], cbp)
    } else {
        put_chroma_cbp(w, row.hist[k], cbp)
    };
    put_dq(w, s.q - row.q[k]);
    row.q[k] = s.q;
    let mut levels = vec![0; n];
    for (l, &v) in levels.iter_mut().zip(&s.dc) {
        *l = v;
    }
    assert!(s.dc.len() <= n, "{} DC levels for {n} blocks", s.dc.len());
    let width = put_dc_levels(w, &levels, s.dc_width);
    if first && !residual && (0..=15).contains(&s.q) {
        put_dc_start(w, s.q, width, s.start);
    }
    let mut ac = s.ac.clone();
    ac.sort_by_key(|a| a.block);
    for a in &ac {
        assert!(a.block < n, "block {} of {n}", a.block);
        put_ac_block(w, a.codebook, &a.levels);
    }
}

fn put_mb(w: &mut BitWriter, row: &mut Row, key: bool, first: bool, mb: &MbSpec) {
    if key {
        assert!(matches!(mb, MbSpec::Intra(_)), "a keyframe is all INTRA");
    } else {
        w.put(2, mb.type_bits());
    }
    match mb {
        MbSpec::Intra(planes) => {
            for (p, s) in planes.iter().enumerate() {
                put_plane(w, row, p, false, first, s);
            }
        }
        MbSpec::Skip => {}
        MbSpec::Motion(v) => put_vectors(w, v, first),
        MbSpec::Residual(v, planes) => {
            put_vectors(w, v, first);
            for (p, s) in planes.iter().enumerate() {
                put_plane(w, row, p, true, first, s);
            }
        }
    }
}

/// A whole `KB2f` video packet for a picture of this size: the flags word,
/// slice 2's byte offset (0 when slice 2 is empty, as on the discs' 32 by 32
/// files), then both slices, the second from the next 32-bit boundary,
/// padded to whole words.
///
/// # Panics
/// On a macroblock count other than the picture's, or a value no code can
/// carry.
pub fn packet(width: u32, height: u32, keyframe: bool, frame: &FrameSpec) -> Vec<u8> {
    let geo = Geometry::new(width as usize, height as usize);
    assert_eq!(frame.mbs.len(), geo.mbw * geo.mbh, "one spec a macroblock");
    let rows = slice_rows(&geo);
    let mut w = BitWriter::new();
    w.put(32, frame.flags);
    w.put(32, 0);
    let mut offset = 0u32;
    for k in 0..2 {
        let (first, end) = (rows[k], rows[k + 1]);
        if first >= end {
            continue;
        }
        if k > 0 {
            w.align_to(32);
            offset = (w.len_bits() / 8) as u32;
        }
        for y in first..end {
            let mut row = Row {
                q: [8; 6],
                hist: [0; 6],
            };
            for x in 0..geo.mbw {
                let first_mb = y == first && x == 0;
                put_mb(
                    &mut w,
                    &mut row,
                    keyframe,
                    first_mb,
                    &frame.mbs[y * geo.mbw + x],
                );
            }
        }
    }
    let mut bytes = w.finish_words();
    bytes[4..8].copy_from_slice(&offset.to_le_bytes());
    bytes
}
