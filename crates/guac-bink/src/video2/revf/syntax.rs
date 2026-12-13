//! Revision `f`'s syntax elements (video2f.md 5.1 to 5.5 and 6.1), each a
//! function of the reader and what it reads against. Nothing here makes a
//! pixel. The bit reader and `code(T)` are `g`'s (video2.md 5).

use super::super::reader::{Code, Reader};
use super::tables::{
    F_AC_LEVEL_CODE0, F_AC_LEVEL_CODE1, F_AC_RUN_CODE0, F_AC_RUN_CODE1, F_DC_START_BASE, F_DQ_CODE,
    F_RUN_ADVANCE,
};

/// The five prefix codes, built once a decoder from the page's tables.
#[derive(Debug, Clone)]
pub struct Codes {
    pub dq: Code,
    /// By the block's codebook bit (CBP bit 16 + k).
    pub level: [Code; 2],
    pub run: [Code; 2],
}

fn rows<T: Copy + Into<u32>>(t: &[[T; 2]]) -> Vec<(u32, u32)> {
    t.iter().map(|r| (r[0].into(), r[1].into())).collect()
}

impl Codes {
    pub fn new() -> Codes {
        Codes {
            dq: Code::new(&rows(&F_DQ_CODE)),
            level: [
                Code::new(&rows(&F_AC_LEVEL_CODE0)),
                Code::new(&rows(&F_AC_LEVEL_CODE1)),
            ],
            run: [
                Code::new(&rows(&F_AC_RUN_CODE0)),
                Code::new(&rows(&F_AC_RUN_CODE1)),
            ],
        }
    }
}

/// The macroblock types of an inter frame, by their `bits(2)` (section 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MbType {
    Intra = 0,
    Skip = 1,
    Motion = 2,
    Residual = 3,
}

pub fn mb_type(r: &mut Reader<'_>) -> MbType {
    match r.bits(2) {
        0 => MbType::Intra,
        1 => MbType::Skip,
        2 => MbType::Motion,
        _ => MbType::Residual,
    }
}

/// Section 5.1: a luma CBP against its history `prev`. Bit k: block k has
/// AC; bit 16 + k: block k reads the codebook-1 tables. In the codebook loop
/// `j` is a set bit's VALUE (1, 2, 4 or 8), as the patch's loop runs it
/// (video2f.md 5.1): `h |= j` sets that very bit and `h &= m` keeps it.
pub fn luma_cbp(r: &mut Reader<'_>, prev: u32) -> u32 {
    let lo = if r.bit() {
        if r.bit() {
            return prev;
        }
        prev & 0xffff
    } else {
        // From nibble 1 of prev, not nibble 0.
        let mut lo = 0;
        let mut nib = (prev >> 4) & 0xf;
        for g in 0..4 {
            if !r.bit() {
                nib = r.bits(4);
            }
            lo |= nib << (4 * g);
        }
        lo
    };
    let mut hi = 0;
    // Nibble 1 of prev's upper half.
    let mut h = (prev >> 20) & 0xf;
    for g in 0..4 {
        let m = (lo >> (4 * g)) & 0xf;
        if m == 0 {
            h = 0;
        } else if m.count_ones() == 1 || !r.bit() {
            h = 0;
            for j in [1, 2, 4, 8] {
                if m & j != 0 && r.bit() {
                    h |= j;
                }
            }
        }
        // Two or more set and the bit read was 1: h keeps its value.
        h &= m;
        hi |= h << (4 * g);
    }
    lo | (hi << 16)
}

/// Section 5.2: a chroma CBP against its history; `j` in the codebook loop
/// is a set bit's value, as in [`luma_cbp`] (5.1).
pub fn chroma_cbp(r: &mut Reader<'_>, prev: u32) -> u32 {
    let lo = if r.bit() {
        if r.bit() {
            return prev;
        }
        prev & 0xf
    } else {
        r.bits(4)
    };
    if lo == 0 {
        return lo;
    }
    if lo.count_ones() >= 2 {
        let h = (prev >> 16) & lo;
        if r.bit() {
            return lo | (h << 16);
        }
    }
    let mut h = 0;
    for j in [1, 2, 4, 8] {
        if lo & j != 0 && r.bit() {
            h |= j;
        }
    }
    lo | (h << 16)
}

/// Section 5.3: a quantiser delta, `code(f_dq_code)` then a sign when not 0
/// (1 = negative).
pub fn dq(r: &mut Reader<'_>, codes: &Codes) -> i32 {
    let m = codes.dq.read(r) as i32;
    if m != 0 && r.bit() { -m } else { m }
}

/// The 3-bit width with its 2-bit extension that DC levels and vector
/// components share (5.4, 6.1): 0 to 10.
fn width(r: &mut Reader<'_>) -> u32 {
    let w = r.bits(3);
    if w == 7 { w + r.bits(2) } else { w }
}

/// `n` magnitudes of `w` bits in groups of four, each group's signs after
/// its four magnitudes, one sign a non-zero value (5.4, 6.1).
fn signed_group(r: &mut Reader<'_>, w: u32, out: &mut [i32]) {
    for group in out.chunks_mut(4) {
        for v in group.iter_mut() {
            *v = r.bits(w) as i32;
        }
        for v in group.iter_mut() {
            if *v != 0 && r.bit() {
                *v = -*v;
            }
        }
    }
}

/// Section 5.4's levels: the width, then `levels.len()` (16 for Y, 4 for
/// chroma) values. Answers the width.
pub fn dc_levels(r: &mut Reader<'_>, levels: &mut [i32]) -> u32 {
    let w = width(r);
    levels.fill(0);
    if w > 0 {
        signed_group(r, w, levels);
    }
    w
}

/// What section 5.4 reads for an intra plane of a slice's first macroblock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Added to block 0's level (0 when the value read is 0).
    Add(i32),
    /// `b >= 10`: nothing read, and block 0 predicts from 0, not 1024. RAD's
    /// rule, in no source [probe:F9].
    FromZero,
}

/// The `b` of 5.4 for quantiser `q` (0..=15) and width `w`.
pub fn start_bits(q: i32, w: u32) -> u32 {
    (u32::from(F_DC_START_BASE[q as usize]) - 1) + w
}

/// Section 5.4's start value for quantiser `q` (0..=15) and width `w`.
pub fn dc_start(r: &mut Reader<'_>, q: i32, w: u32) -> Start {
    let b = start_bits(q, w);
    if b >= 10 {
        return Start::FromZero;
    }
    let mut v = r.bits(10 - b) as i32;
    if v != 0 {
        v <<= w;
        if r.bit() {
            v = -v;
        }
    }
    Start::Add(v)
}

/// Section 5.5, one block's AC: `put(scan index, level)` for every level
/// read, coded zeros included, in scan order. Answers the non-zero levels
/// read, the block's AC count `n` for the filters (counting coded zeros
/// moves `fmv12a` off RAD [probe:F3]).
#[inline]
pub fn ac_block(
    r: &mut Reader<'_>,
    levels: &Code,
    runs: &Code,
    mut put: impl FnMut(usize, i32),
) -> u32 {
    let mut i = 1usize;
    let mut free = 0i32;
    let mut n = 0;
    loop {
        // The level comes first; a level can be 0.
        let s = levels.read(r);
        let v = if s == 0 {
            0
        } else {
            let mut v = if s <= 3 {
                s as i32
            } else {
                (r.bits(s - 3) + (1 << (s - 3)) + 2) as i32
            };
            if r.bit() {
                v = -v;
            }
            n += 1;
            v
        };
        put(i, v);
        if i > 62 {
            break;
        }
        i += 1;
        free -= 1;
        if free < 1 {
            let run = runs.read(r) as usize;
            free = if run == 13 { 7 } else { 0 };
            i += if run == 11 {
                r.bits(6) as usize
            } else {
                usize::from(F_RUN_ADVANCE[run])
            };
        }
        if i >= 64 {
            break;
        }
    }
    n
}

/// Section 6.1 for one component: four deltas of a fixed width with their
/// signs, then in a slice's first macroblock the start offset `bits(5) * 16`
/// with its sign, added to all four.
pub fn vector_component(r: &mut Reader<'_>, first: bool) -> [i32; 4] {
    let mut d = [0i32; 4];
    let w = width(r);
    if w > 0 {
        signed_group(r, w, &mut d);
    }
    if first {
        let mut o = r.bits(5) as i32 * 16;
        if o != 0 && r.bit() {
            o = -o;
        }
        for v in &mut d {
            *v += o;
        }
    }
    d
}

/// Section 6.1: the x components of the four quadrants, then the y ones.
pub fn vectors(r: &mut Reader<'_>, first: bool) -> [[i32; 2]; 4] {
    let x = vector_component(r, first);
    let y = vector_component(r, first);
    std::array::from_fn(|k| [x[k], y[k]])
}
