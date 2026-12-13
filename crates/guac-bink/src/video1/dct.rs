//! The coefficient coder, the residue coder, dequantisation and the integer
//! inverse DCT (video1.md, "The coefficient coder" to "The residue coder").

use crate::bits::BitReader;
use crate::error::Error;

use super::tables::COEF_SCAN;

// Work list entry kinds (video1.md, The coefficient coder). DEAD marks an
// entry removed from the list: walking past it is the same as the entries
// after it moving up one place.
const DEAD: u8 = 0;
const SPAN20: u8 = 1;
const SPAN16: u8 = 2;
const QUAD: u8 = 3;
const ONE: u8 = 4;

/// Slots in the work list's array. The live list starts at `lo` and ends at
/// `hi`; an insertion at the front takes `lo - 1`. Each scan position is
/// deferred as a ONE at most once (64 of them, the residue's quad at 0
/// included), so `lo` never goes below 0 from [`FRONT`]; at most three
/// SPAN16 splits append 9 entries after the 6 or 4 first ones.
const SLOTS: usize = 128;
const FRONT: usize = 64;

/// The work list of scan position sets, as one array with a moving front.
struct WorkList {
    kind: [u8; SLOTS],
    at: [u8; SLOTS],
    lo: usize,
    hi: usize,
}

impl WorkList {
    fn new(first: &[(u8, u8)]) -> Self {
        let mut w = WorkList {
            kind: [DEAD; SLOTS],
            at: [0; SLOTS],
            lo: FRONT,
            hi: FRONT,
        };
        for &(kind, k) in first {
            w.push_back(kind, k);
        }
        w
    }

    fn push_back(&mut self, kind: u8, k: u8) {
        self.kind[self.hi] = kind;
        self.at[self.hi] = k;
        self.hi += 1;
    }

    fn push_front(&mut self, kind: u8, k: u8) {
        self.lo -= 1;
        self.kind[self.lo] = kind;
        self.at[self.lo] = k;
    }
}

/// One block's AC coefficients (video1.md, The coefficient coder): fills
/// `c[1..64]` at natural positions; `c[0]` is the DC and stays as it is.
pub fn coefficients(r: &mut BitReader, c: &mut [i32; 64]) -> Result<(), Error> {
    let mut list = WorkList::new(&[
        (SPAN20, 4),
        (SPAN20, 24),
        (SPAN20, 44),
        (ONE, 1),
        (ONE, 2),
        (ONE, 3),
    ]);
    let levels = r.bits(4)?;
    for b in (0..levels).rev() {
        walk(&mut list, r, &mut |r: &mut BitReader, k: usize| {
            c[COEF_SCAN[k] as usize] = value(r, b)?;
            Ok(false)
        })?;
    }
    Ok(())
}

/// `value(b)`: a magnitude in `[2^b, 2^(b+1))` with its top bit implied,
/// then a sign bit, 1 negative.
#[inline]
fn value(r: &mut BitReader, b: u32) -> Result<i32, Error> {
    let m = if b == 0 {
        1
    } else {
        r.bits(b)? as i32 + (1 << b)
    };
    Ok(if r.bit()? { -m } else { m })
}

/// One level's walk of `list`, from the front as it stood when the level
/// began to the end, entries appended during the walk included; entries put
/// in front during it wait for the next level. `give(r, k)` gives scan
/// position `k` its value and answers whether the block ends there (the
/// residue's budget); the walk then stops reading at once.
fn walk(
    list: &mut WorkList,
    r: &mut BitReader,
    give: &mut dyn FnMut(&mut BitReader, usize) -> Result<bool, Error>,
) -> Result<bool, Error> {
    let mut i = list.lo;
    while i < list.hi {
        let kind = list.kind[i];
        if kind == DEAD || !r.bit()? {
            // not yet significant: left for a lower level
            i += 1;
            continue;
        }
        let k = list.at[i];
        match kind {
            SPAN20 => {
                // codes its first four at once, then is tested again at
                // once as a SPAN16 for the rest
                list.kind[i] = SPAN16;
                list.at[i] = k + 4;
                if quad(list, r, k, give)? {
                    return Ok(true);
                }
            }
            SPAN16 => {
                // four quads: the first in its place, tested again at once,
                // three at the end of the list
                list.kind[i] = QUAD;
                for d in [4, 8, 12] {
                    list.push_back(QUAD, k + d);
                }
            }
            QUAD => {
                list.kind[i] = DEAD;
                i += 1;
                if quad(list, r, k, give)? {
                    return Ok(true);
                }
            }
            _ => {
                list.kind[i] = DEAD;
                i += 1;
                if give(r, usize::from(k))? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

/// `quad(k)`: scan positions `k..k+3` in order; a 1 bit defers one as a ONE
/// at the front of the list, a 0 gives it its value now (the inverse of the
/// list's own test bit).
fn quad(
    list: &mut WorkList,
    r: &mut BitReader,
    k: u8,
    give: &mut dyn FnMut(&mut BitReader, usize) -> Result<bool, Error>,
) -> Result<bool, Error> {
    for j in 0..4 {
        if r.bit()? {
            list.push_front(ONE, k + j);
        } else if give(r, usize::from(k + j))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Type 4's correction, as [`residue`] reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Correction {
    /// The 64 values at natural positions, signed bytes.
    pub values: [i8; 64],
    /// Starts and refinements that left -128..=127 and wrapped: where FFmpeg's
    /// 16-bit values part from the page's (only after a start at mask 128).
    pub wraps: u32,
}

/// `v` reduced to a signed byte (video1.md, The residue coder: every start
/// and every refinement wraps), counting a value that had to wrap.
#[inline]
fn signed_byte(v: i32, wraps: &mut u32) -> i8 {
    let b = v as i8;
    *wraps += u32::from(i32::from(b) != v);
    b
}

/// Type 4's correction (video1.md, The residue coder): 64 values at natural
/// positions, coded as bit planes from a starting mask down to 1, refining
/// values already started, stopping after `budget + 1` updates. Values are
/// signed bytes, RAD's rule and the page's: a start of +128 reads as -128,
/// so its next refinement moves it down, where FFmpeg's 16-bit values keep
/// going up.
pub fn residue(r: &mut BitReader, budget: u32) -> Result<Correction, Error> {
    let mut res = Correction {
        values: [0; 64],
        wraps: 0,
    };
    let mut started = [0u8; 64];
    let mut n_started = 0;
    let mut budget = budget as i32;
    let mut list = WorkList::new(&[(SPAN20, 4), (SPAN20, 24), (SPAN20, 44), (QUAD, 0)]);
    let mut mask = 1i32 << r.bits(3)?;
    loop {
        // refinement first, of the positions started at a higher mask, away
        // from zero as the signed byte now reads
        for &p in &started[..n_started] {
            if r.bit()? {
                let v = i32::from(res.values[p as usize]);
                let next = if v < 0 { v - mask } else { v + mask };
                res.values[p as usize] = signed_byte(next, &mut res.wraps);
                budget -= 1;
                if budget < 0 {
                    return Ok(res);
                }
            }
        }
        let stop = walk(&mut list, r, &mut |r: &mut BitReader, k: usize| {
            let p = COEF_SCAN[k];
            started[n_started] = p;
            n_started += 1;
            let v = if r.bit()? { -mask } else { mask };
            res.values[p as usize] = signed_byte(v, &mut res.wraps);
            budget -= 1;
            Ok(budget < 0)
        })?;
        if stop || mask == 1 {
            return Ok(res);
        }
        mask >>= 1;
    }
}

/// Dequantisation (video1.md): every coefficient times its quantiser entry,
/// the table indexed by SCAN position, the product wrapped to 32 bits and
/// shifted right by 11. The decoder takes [`dequantise_by_position`] since
/// AW.262; this, the page's form, is its tests' oracle.
#[cfg(test)]
pub fn dequantise(c: &mut [i32; 64], q: &[u32; 64]) {
    for (k, &m) in q.iter().enumerate() {
        let p = COEF_SCAN[k] as usize;
        // Same low 32 bits as the page's unsigned multiply, read as signed.
        c[p] = c[p].wrapping_mul(m as i32) >> 11;
    }
}

/// A quantiser table of the page's (indexed by scan position) laid out by
/// natural position instead: entry `COEF_SCAN[k]` is the page's entry `k`.
/// Built at compile time from the checked tables, never typed (AW.262).
pub const fn by_position(q: &[[u32; 64]; 16]) -> [[u32; 64]; 16] {
    let mut out = [[0u32; 64]; 16];
    let mut t = 0;
    while t < 16 {
        let mut k = 0;
        while k < 64 {
            out[t][COEF_SCAN[k] as usize] = q[t][k];
            k += 1;
        }
        t += 1;
    }
    out
}

/// The intra and inter quantiser tables by natural position.
pub const INTRA_QUANT_BY_POSITION: [[u32; 64]; 16] = by_position(&super::tables::INTRA_QUANT);
pub const INTER_QUANT_BY_POSITION: [[u32; 64]; 16] = by_position(&super::tables::INTER_QUANT);

/// [`dequantise`] with a table laid out by natural position
/// ([`by_position`]): the same product at every coefficient, as one
/// straight pass the vectoriser takes (AW.262).
#[inline]
pub fn dequantise_by_position(c: &mut [i32; 64], q: &[u32; 64]) {
    for (v, &m) in c.iter_mut().zip(q) {
        *v = v.wrapping_mul(m as i32) >> 11;
    }
}

/// `M(a, v)`: a multiply by a constant in 2^11 fixed point, wrapping at 32
/// bits before the shift as the page's arithmetic does.
#[inline(always)]
fn mul(a: i32, v: i32) -> i32 {
    a.wrapping_mul(v) >> 11
}

/// The page's 1-D transform of `x0..x7`, all arithmetic wrapping at 32 bits.
#[inline(always)]
fn transform(x: [i32; 8]) -> [i32; 8] {
    let e0 = x[0].wrapping_add(x[4]);
    let e1 = x[0].wrapping_sub(x[4]);
    let e2 = x[2].wrapping_add(x[6]);
    let e3 = mul(2896, x[2].wrapping_sub(x[6]));
    let o0 = x[5].wrapping_add(x[3]);
    let o1 = x[5].wrapping_sub(x[3]);
    let o2 = x[1].wrapping_add(x[7]);
    let o3 = x[1].wrapping_sub(x[7]);
    let f0 = o0.wrapping_add(o2);
    let f1 = mul(3784, o1.wrapping_add(o3));
    let f2 = mul(-5352, o1).wrapping_sub(f0).wrapping_add(f1);
    let f3 = mul(2896, o2.wrapping_sub(o0)).wrapping_sub(f2);
    let f4 = mul(2217, o3).wrapping_add(f3).wrapping_sub(f1);
    let a = e0.wrapping_add(e2);
    let b = e1.wrapping_add(e3).wrapping_sub(e2);
    let c = e1.wrapping_sub(e3).wrapping_add(e2);
    let d = e0.wrapping_sub(e2);
    [
        a.wrapping_add(f0),
        b.wrapping_add(f2),
        c.wrapping_add(f3),
        d.wrapping_sub(f4),
        d.wrapping_add(f4),
        c.wrapping_sub(f3),
        b.wrapping_sub(f2),
        a.wrapping_sub(f0),
    ]
}

/// The inverse DCT (video1.md): each column through the 1-D transform,
/// unrounded, then each row, each output rounded as `(y + 127) >> 8`. The
/// answer is that rounded value at natural positions; the put and add rules
/// take it mod 256.
pub fn idct(c: &[i32; 64]) -> [i32; 64] {
    let mut t = [0i32; 64];
    for col in 0..8 {
        let x = std::array::from_fn(|r| c[8 * r + col]);
        // A column whose x1..x7 are zero gives x0 everywhere, the same as the
        // full transform (video1.md), so it is skipped as a shortcut.
        let y = if x[1..].iter().all(|&v| v == 0) {
            [x[0]; 8]
        } else {
            transform(x)
        };
        for r in 0..8 {
            t[8 * r + col] = y[r];
        }
    }
    let mut out = [0i32; 64];
    for row in 0..8 {
        let x: [i32; 8] = t[8 * row..8 * row + 8].try_into().expect("8");
        let y = transform(x);
        for col in 0..8 {
            out[8 * row + col] = y[col].wrapping_add(127) >> 8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bits::BitWriter;
    use crate::error::Layer;
    use crate::video1::tables::{INTER_QUANT, INTRA_QUANT};

    /// Bits from a list of 0s and 1s, first bit first.
    fn stream(bits: &[u8]) -> Vec<u8> {
        let mut w = BitWriter::new();
        for &b in bits {
            w.put_bit(b == 1);
        }
        w.finish()
    }

    fn reader(bytes: &[u8]) -> BitReader<'_> {
        BitReader::new(bytes, Layer::Video1)
    }

    /// AW.262: dequantising by natural position with the permuted tables
    /// gives what the page's scan-order form gives, for every quantiser of
    /// both tables on 62,500 random blocks each (1,000,000 in all), the
    /// coefficients anywhere in `i32` (so the 32-bit wrap is exercised) or
    /// small, and on blocks of `i32::MIN`, `i32::MAX`, -1 and 1.
    #[test]
    fn dequantising_by_position_equals_the_scan_order_form() {
        let mut z = 0x0262_de90_u64;
        let mut next = || {
            z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut v = z;
            v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            v ^ (v >> 31)
        };
        let tables = [
            (&INTRA_QUANT, &INTRA_QUANT_BY_POSITION),
            (&INTER_QUANT, &INTER_QUANT_BY_POSITION),
        ];
        let mut blocks = 0u32;
        for (scan, by_position) in tables {
            for q in 0..16 {
                let mut check = |c: [i32; 64]| {
                    let (mut got, mut want) = (c, c);
                    dequantise_by_position(&mut got, &by_position[q]);
                    dequantise(&mut want, &scan[q]);
                    assert_eq!(got, want, "quantiser {q}");
                    blocks += 1;
                };
                for i in 0..62_500u32 {
                    check(std::array::from_fn(|_| {
                        let r = next();
                        if i % 2 == 0 {
                            r as i32
                        } else {
                            (r % 4096) as i32 - 2048
                        }
                    }));
                }
                for v in [i32::MIN, i32::MAX, -1, 1] {
                    check([v; 64]);
                }
            }
        }
        assert_eq!(blocks, 2 * 16 * 62_504);
    }

    #[test]
    fn zero_levels_read_four_bits_and_leave_the_dc() {
        let b = stream(&[0, 0, 0, 0, 1, 1]);
        let mut r = reader(&b);
        let mut c = [0i32; 64];
        c[0] = 77;
        coefficients(&mut r, &mut c).unwrap();
        assert_eq!(r.position(), 4);
        let mut want = [0i32; 64];
        want[0] = 77;
        assert_eq!(c, want);
    }

    /// One level, ONE(1) significant with +1: the three SPAN20s test 0,
    /// ONE(1) tests 1 and reads its sign, ONE(2) and ONE(3) test 0.
    #[test]
    fn a_single_plus_one_at_scan_position_one() {
        let b = stream(&[
            1, 0, 0, 0, /* spans */ 0, 0, 0, /* ONE(1) */ 1, 0,
            /* ONE(2), ONE(3) */ 0, 0,
        ]);
        let mut r = reader(&b);
        let mut c = [0i32; 64];
        coefficients(&mut r, &mut c).unwrap();
        assert_eq!(r.position(), 11);
        let mut want = [0i32; 64];
        want[1] = 1;
        assert_eq!(c, want);
    }

    /// -13 at scan position 1: four levels (13 < 16). At b = 3 ONE(1) tests
    /// 1 and reads bits(3) = 13 - 8 = 5, then sign 1; every later test is 0.
    #[test]
    fn a_magnitude_has_its_top_bit_implied() {
        let mut list = vec![0, 0, 1, 0]; // levels = 4
        list.extend([0, 0, 0, 1, /* 5 */ 1, 0, 1, /* sign */ 1, 0, 0]);
        list.extend([0; 15]); // three levels of S20 S20 S20 ONE(2) ONE(3)
        let b = stream(&list);
        let mut r = reader(&b);
        let mut c = [0i32; 64];
        coefficients(&mut r, &mut c).unwrap();
        assert_eq!(r.position(), 29);
        let mut want = [0i32; 64];
        want[1] = -13;
        assert_eq!(c, want);
    }

    /// Worked by hand from the page's pseudocode, by scan position: 4 is 3,
    /// 9 is 2, 2 is -2, 7 is +1, 6 is -1; two levels.
    ///
    /// Level 1 (threshold 2): S20(4) 1; quad(4): 4 gives (0, bits(1) = 1,
    /// sign 0), 5, 6, 7 defer (1 1 1) to the front as ONE 7 6 5; still on
    /// the entry, now S16(8): 1, splitting into Q8 in place and Q12 Q16 Q20
    /// at the end; Q8: 1, removed; quad(8): 8 defers (1), 9 gives (0, 0,
    /// sign 0), 10 and 11 defer (1 1); S20(24) 0, S20(44) 0, ONE(1) 0,
    /// ONE(2) 1 (bits(1) = 0, sign 1), ONE(3) 0, Q12 Q16 Q20 0 0 0.
    ///
    /// Level 0 walks the front first, most recent first: ONE 11 10 8 0 0 0,
    /// ONE 7 1 (sign 0), ONE 6 1 (sign 1), ONE 5 0, then S20 S20 ONE(1)
    /// ONE(3) Q12 Q16 Q20, all 0.
    #[test]
    fn spans_split_quads_defer_and_the_front_is_walked_newest_first() {
        let mut list = vec![0, 1, 0, 0]; // levels = 2
        list.extend([1, 0, 1, 0, 1, 1, 1, 1, 1, 1, 0, 0, 0, 1, 1]);
        list.extend([0, 0, 0, 1, 0, 1, 0, 0, 0, 0]);
        list.extend([0, 0, 0, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
        let b = stream(&list);
        let mut r = reader(&b);
        let mut c = [0i32; 64];
        coefficients(&mut r, &mut c).unwrap();
        assert_eq!(r.position(), 44, "every bit and no more");
        // natural positions: coef_scan[4] = 2, [9] = 5, [2] = 8, [7] = 11,
        // [6] = 10
        let mut want = [0i32; 64];
        want[2] = 3;
        want[5] = 2;
        want[8] = -2;
        want[11] = 1;
        want[10] = -1;
        assert_eq!(c, want);
    }

    /// The encoder in the writer and the decoder agree on random blocks,
    /// every magnitude up to 15 levels, bit for bit.
    #[test]
    fn the_writers_encoder_round_trips_random_blocks() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for case in 0..2000 {
            let levels = (next() % 16) as u32;
            let density = next() % 64;
            let mut by_scan = [0i32; 64];
            for v in by_scan.iter_mut().skip(1) {
                if levels > 0 && next() % 64 < density {
                    let m = (next() % (1 << levels)) as i32;
                    *v = if next() % 2 == 0 { m } else { -m };
                }
            }
            let mut w = BitWriter::new();
            crate::video1::writer::coefficient_stream(&mut w, &by_scan);
            let len = w.len_bits();
            w.put(8, 0xa5);
            let b = w.finish();
            let mut r = reader(&b);
            let mut c = [0i32; 64];
            coefficients(&mut r, &mut c).unwrap();
            assert_eq!(r.position(), len, "case {case}");
            for k in 1..64 {
                assert_eq!(
                    c[COEF_SCAN[k] as usize], by_scan[k],
                    "case {case}, scan {k}"
                );
            }
        }
    }

    /// By scan position (and natural): 0 (0) is +3, 1 (1) is -3, 5 (3) is
    /// +1; start mask 2. Worked by hand:
    ///
    /// Mask 2, nothing to refine; S20(4) 0 (|1| < 2), S20(24) 0, S20(44) 0,
    /// Q(0) 1, removed; quad(0): 0 gives (0, sign 0) +2, 1 gives (0, sign 1)
    /// -2, 2 and 3 defer (1 1).
    ///
    /// Mask 1: refine 0 (3 & 1: 1, to 3) and 1 (1, to -3: away from zero);
    /// ONE 3 0, ONE 2 0; S20(4) 1, quad(4): 4 defers (1), 5 gives (0, sign
    /// 0) +1, 6 and 7 defer (1 1); S16(8) 0, S20(24) 0, S20(44) 0.
    const RESIDUE: [u8; 26] = [
        1, 0, 0, // start: mask 2
        0, 0, 0, 1, 0, 0, 0, 1, 1, 1, // mask 2
        1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 0, // mask 1
    ];

    #[test]
    fn the_residue_refines_then_walks_at_each_mask() {
        let b = stream(&RESIDUE);
        let mut r = reader(&b);
        let res = residue(&mut r, 127).unwrap();
        assert_eq!(r.position(), 26);
        let mut want = [0i8; 64];
        want[0] = 3;
        want[1] = -3;
        want[3] = 1;
        assert_eq!((res.values, res.wraps), (want, 0));
    }

    /// AW.58, video1.md (The residue coder): values are signed bytes, every
    /// start and every refinement wrapped. Worked by hand, start mask 128:
    ///
    /// Mask 128: S20(4) S20(24) S20(44) 0 0 0, Q(0) 1, removed; quad(0): 0
    /// gives (0, sign 0) +128, which wraps to -128; 1, 2 and 3 defer (1 1 1).
    ///
    /// Mask 64: refine 0 (1): -128 reads negative, so it moves down, to -192,
    /// which wraps to +64; then ONE 3, ONE 2, ONE 1 and the three S20s, all 0.
    ///
    /// Mask 32: refine 0 (1): +64 to +96, and a budget of 2 (three updates)
    /// ends it there. FFmpeg's 16-bit values go 128, 192, 224 (-32 as a byte).
    /// With a budget of 1 it is the page's `residue128` movie, ending at +64
    /// (a pixel of 100 becomes 164 where FFmpeg's 192 makes it 36).
    const RESIDUE_128: [u8; 20] = [
        1, 1, 1, // start: mask 128
        0, 0, 0, 1, 0, 0, 1, 1, 1, // mask 128
        1, 0, 0, 0, 0, 0, 0, // mask 64
        1, // mask 32
    ];

    #[test]
    fn a_residue_started_at_mask_128_wraps_as_a_signed_byte() {
        let b = stream(&RESIDUE_128);
        let mut want = [0i8; 64];
        for (budget, end, value, wraps) in [(2, 20, 96, 2), (1, 13, 64, 2), (0, 9, -128, 1)] {
            let mut r = reader(&b);
            let res = residue(&mut r, budget).unwrap();
            assert_eq!(r.position(), end, "budget {budget}");
            want[0] = value;
            assert_eq!((res.values, res.wraps), (want, wraps), "budget {budget}");
        }
    }

    /// A budget of n allows n + 1 updates, the last one applied, and then
    /// not another bit is read.
    #[test]
    fn the_residue_stops_after_its_budget_plus_one_updates() {
        let b = stream(&RESIDUE);
        // budget 2: +2, -2, then the refinement of position 0 (to 3) ends it
        let mut r = reader(&b);
        let res = residue(&mut r, 2).unwrap().values;
        assert_eq!(r.position(), 14);
        let mut want = [0i8; 64];
        want[0] = 3;
        want[1] = -2;
        assert_eq!(res, want);
        // budget 0: the first start ends it, after its sign bit
        let mut r = reader(&b);
        let res = residue(&mut r, 0).unwrap().values;
        assert_eq!(r.position(), 3 + 4 + 2);
        let mut want = [0i8; 64];
        want[0] = 2;
        assert_eq!(res, want);
        // budget 3: the refinement of 1 too, then stop before the walk
        let mut r = reader(&b);
        let res = residue(&mut r, 3).unwrap().values;
        assert_eq!(r.position(), 15);
        assert_eq!((res[0], res[1], res[3]), (3, -3, 0));
    }

    #[test]
    fn the_writers_residue_encoder_matches_the_hand_worked_stream() {
        let mut values = [0i16; 64];
        values[0] = 3;
        values[1] = -3;
        values[3] = 1;
        let mut w = BitWriter::new();
        let out = crate::video1::writer::residue_stream(
            &mut w,
            &crate::video1::writer::Residue {
                start: 1,
                budget: 127,
                values,
            },
        );
        assert_eq!(w.finish(), stream(&RESIDUE));
        assert_eq!(out.map(i16::from), values);
    }

    /// The writer's residue encoder and the decoder agree on random residues
    /// and budgets, the decoder ending where the encoder did; a start at mask
    /// 128 is one case in eight, so values wrap.
    #[test]
    fn the_writers_residue_encoder_round_trips() {
        let mut wraps = 0;
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for case in 0..2000 {
            let start = (next() % 8) as u8;
            let mut values = [0i16; 64];
            for v in &mut values {
                if next() % 4 == 0 {
                    let m = (next() % (2 << start)) as i16;
                    *v = if next() % 2 == 0 { m } else { -m };
                }
            }
            let budget = (next() % 128) as u8;
            let mut w = BitWriter::new();
            w.put(7, u32::from(budget));
            let want = crate::video1::writer::residue_stream(
                &mut w,
                &crate::video1::writer::Residue {
                    start,
                    budget,
                    values,
                },
            );
            let len = w.len_bits();
            w.put(8, 0x5a);
            let b = w.finish();
            let mut r = reader(&b);
            let n = r.bits(7).unwrap();
            let got = residue(&mut r, n).unwrap();
            assert_eq!(got.values, want, "case {case}");
            assert_eq!(r.position(), len, "case {case}");
            wraps += got.wraps;
        }
        assert!(
            wraps > 1_300,
            "{wraps} wraps over the cases (2,596 measured)"
        );
    }

    /// Indexed by SCAN position, the product wrapped to 32 bits, an
    /// arithmetic shift by 11.
    #[test]
    fn dequantisation_by_scan_position_with_the_wrap() {
        let mut c = [0i32; 64];
        c[0] = 5; // intra q0 [0] = 0x10000: 5 * 65536 >> 11 = 160
        c[2] = 10; // natural 2 is scan 4: 0x014E7B = 85627; 856270 >> 11 = 418
        c[1] = -7; // scan 1: 0x016315 = 90901; -636307 >> 11 = -311
        dequantise(&mut c, &INTRA_QUANT[0]);
        assert_eq!((c[0], c[2], c[1]), (160, 418, -311));
        assert!(c[3..].iter().all(|&v| v == 0), "the rest stay 0");
        // intra q15 [0] = 0x2C0000: 1000 times it is 2,883,584,000, which
        // wraps to -1,411,383,296; >> 11 is -689,152, not 1,408,000.
        let mut c = [0i32; 64];
        c[0] = 1000;
        dequantise(&mut c, &INTRA_QUANT[15]);
        assert_eq!(c[0], -689_152);
        // inter q7 [0] = 0x050000: -3 * 327680 >> 11 = -480
        let mut c = [0i32; 64];
        c[0] = -3;
        dequantise(&mut c, &INTER_QUANT[7]);
        assert_eq!(c[0], -480);
        // inter q0, natural 1 (scan 1): 0x017946 = 96582; 46 * it >> 11 = 2169
        let mut c = [0i32; 64];
        c[1] = 46;
        dequantise(&mut c, &INTER_QUANT[0]);
        assert_eq!(c[1], 2169);
    }

    /// A DC alone: every output `(x + 127) >> 8`.
    #[test]
    fn the_idct_of_a_dc_alone_rounds_with_127() {
        for (dc, want) in [
            (4096, 16),
            (128, 0),
            (129, 1),
            (-1, 0),
            (-200, -1),
            (32000, 125),
        ] {
            let mut c = [0i32; 64];
            c[0] = dc;
            assert_eq!(idct(&c), [want; 64], "dc {dc}");
        }
    }

    /// 2048 at natural 1 (row 0, column 1), worked by hand. Columns: column
    /// 1 is 2048 all the way down. Rows: o2 = o3 = 2048, f0 = 2048, f1 =
    /// M(3784, 2048) = 3784, f2 = -2048 + 3784 = 1736, f3 = 2896 - 1736 =
    /// 1160, f4 = 2217 + 1160 - 3784 = -407; y = 2048 1736 1160 407 -407
    /// -1160 -1736 -2048; rounded 8 7 5 2 -2 -5 -7 -8.
    #[test]
    fn the_idct_of_one_ac_coefficient_by_hand() {
        let row = [8, 7, 5, 2, -2, -5, -7, -8];
        let mut c = [0i32; 64];
        c[1] = 2048;
        let y = idct(&c);
        for r in 0..8 {
            assert_eq!(y[8 * r..8 * r + 8], row, "row {r}");
        }
        // the same down a column from natural 8 (row 1, column 0)
        let mut c = [0i32; 64];
        c[8] = 2048;
        let y = idct(&c);
        for r in 0..8 {
            assert_eq!(y[8 * r..8 * r + 8], [row[r]; 8], "row {r}");
        }
    }

    /// The DC 32000 and 2041 at natural 1: columns give 32000 in column 0
    /// and 2041 in column 1; each row has f1 = 3771, f0 = 2041, f2 = 1730,
    /// f3 = 2886 - 1730 = 1156, f4 = 2209 + 1156 - 3771 = -406, so y =
    /// 34041 33730 33156 32406 31594 30844 30270 29959, rounded 133 132 130
    /// 127 123 120 118 117.
    #[test]
    fn the_idct_of_a_dc_and_an_ac_by_hand() {
        let mut c = [0i32; 64];
        c[0] = 32000;
        c[1] = 2041;
        let y = idct(&c);
        for r in 0..8 {
            assert_eq!(
                y[8 * r..8 * r + 8],
                [133, 132, 130, 127, 123, 120, 118, 117]
            );
        }
    }

    /// 2048 at each position of row 0 in turn, worked by hand through the
    /// page's transform. Column `j` is then 2048 all the way down, so each
    /// row is the 1-D transform of 2048 at `x_j` alone:
    ///
    /// - x2: e2 2048, e3 M(2896, 2048) = 2896; y = 2048 848 -848 -2048 -2048
    ///   -848 848 2048.
    /// - x3: o0 2048, o1 -2048; f0 2048, f1 -3784, f2 5352 - 2048 - 3784 =
    ///   -480, f3 -2896 + 480 = -2416, f4 -2416 + 3784 = 1368.
    /// - x4: e0 2048, e1 -2048.
    /// - x5: o0 = o1 = 2048; f0 2048, f1 3784, f2 -5352 - 2048 + 3784 =
    ///   -3616, f3 -2896 + 3616 = 720, f4 720 - 3784 = -3064.
    /// - x6: e2 2048, e3 -2896; y1 -4944, y2 4944.
    /// - x7: o2 2048, o3 -2048; f0 2048, f1 -3784, f2 -5832, f3 2896 + 5832
    ///   = 8728, f4 -2217 + 8728 + 3784 = 10295.
    ///
    /// Then `(y + 127) >> 8`, rounding toward minus infinity.
    #[test]
    fn the_idct_of_each_row_position_by_hand() {
        let rows: [[i32; 8]; 8] = [
            [8, 8, 8, 8, 8, 8, 8, 8],
            [8, 7, 5, 2, -2, -5, -7, -8],
            [8, 3, -3, -8, -8, -3, 3, 8],
            [8, -2, -9, -5, 5, 9, 2, -8],
            [8, -8, -8, 8, 8, -8, -8, 8],
            [8, -14, 3, 12, -12, -3, 14, -8],
            [8, -19, 19, -8, -8, 19, -19, 8],
            [8, -23, 34, -40, 40, -34, 23, -8],
        ];
        for (j, want) in rows.iter().enumerate() {
            let mut c = [0i32; 64];
            c[j] = 2048;
            let y = idct(&c);
            for r in 0..8 {
                assert_eq!(&y[8 * r..8 * r + 8], want, "x{j}, row {r}");
            }
        }
    }

    /// The same inputs scaled by 256 (2048 · 256 = 524288): every `M(a, v)`
    /// is then `a · 256` exactly and `(256 y + 127) >> 8` is `y`, so the
    /// outputs are the unrounded `y` worked out above, and a constant off by
    /// one moves an output by one. x3 and x5 take 2048 · 128, since
    /// `5352 · 524288` would wrap: their `y` are even, so each output is
    /// `y / 2`.
    #[test]
    fn the_idct_constants_show_at_a_larger_scale() {
        let rows: [(usize, i32, [i32; 8]); 8] = [
            (0, 524_288, [2048; 8]),
            (
                1,
                524_288,
                [2048, 1736, 1160, 407, -407, -1160, -1736, -2048],
            ),
            (2, 524_288, [2048, 848, -848, -2048, -2048, -848, 848, 2048]),
            (3, 262_144, [1024, -240, -1208, -684, 684, 1208, 240, -1024]),
            (
                4,
                524_288,
                [2048, -2048, -2048, 2048, 2048, -2048, -2048, 2048],
            ),
            (
                5,
                262_144,
                [1024, -1808, 360, 1532, -1532, -360, 1808, -1024],
            ),
            (
                6,
                524_288,
                [2048, -4944, 4944, -2048, -2048, 4944, -4944, 2048],
            ),
            (
                7,
                524_288,
                [2048, -5832, 8728, -10295, 10295, -8728, 5832, -2048],
            ),
        ];
        for (j, v, want) in rows {
            let mut c = [0i32; 64];
            c[j] = v;
            let y = idct(&c);
            for r in 0..8 {
                assert_eq!(y[8 * r..8 * r + 8], want, "x{j}, row {r}");
            }
        }
    }

    /// `M(a, v)` floors: 3784 / 2048 is 1.85, so 1 and -2 (rounding would
    /// give 2, truncation -1).
    #[test]
    fn m_floors() {
        assert_eq!((mul(3784, 1), mul(3784, -1)), (1, -2));
        assert_eq!((mul(2896, 150), mul(2896, -150)), (212, -213));
    }

    /// 2048 at natural `8j` (column 0, row `j`): the column pass gives the
    /// unrounded 1-D transform of 2048 at `x_j`, and each row is then that
    /// value alone at `x0`, so output row `r` is `rows[j][r]` across, with
    /// `rows` from the_idct_of_each_row_position_by_hand. Pins the column
    /// shortcut to "x1..x7 all zero": a column with any of x2..x7 set takes
    /// the whole transform.
    #[test]
    fn the_idct_of_each_column_position_by_hand() {
        let rows: [[i32; 8]; 8] = [
            [8, 8, 8, 8, 8, 8, 8, 8],
            [8, 7, 5, 2, -2, -5, -7, -8],
            [8, 3, -3, -8, -8, -3, 3, 8],
            [8, -2, -9, -5, 5, 9, 2, -8],
            [8, -8, -8, 8, 8, -8, -8, 8],
            [8, -14, 3, 12, -12, -3, 14, -8],
            [8, -19, 19, -8, -8, 19, -19, 8],
            [8, -23, 34, -40, 40, -34, 23, -8],
        ];
        for (j, col) in rows.iter().enumerate() {
            let mut c = [0i32; 64];
            c[8 * j] = 2048;
            let y = idct(&c);
            for r in 0..8 {
                assert_eq!(y[8 * r..8 * r + 8], [col[r]; 8], "x{j}, row {r}");
            }
        }
    }

    /// Coefficients off row 0 and column 0, where the pass order and M's
    /// floor show (video1.md, The inverse DCT: columns unrounded, then rows).
    ///
    /// 150 at natural 9 (row 1, column 1). Column 1: f1 = M(3784, 150) =
    /// 277, f2 = -150 + 277 = 127, f3 = 212 - 127 = 85, f4 = 162 + 85 - 277
    /// = -30; y = 150 127 85 30 -30 -85 -127 -150. Row r is then y_r at x1
    /// alone. Row 0 rounds to 1 0 0 0 0 0 0 -1. Row 7 (-150): f1 = -278 (the
    /// floor of -277.1), f2 = 150 - 278 = -128, f3 = -213 + 128 = -85, f4 =
    /// -163 - 85 + 278 = 30; y = -150 -128 -85 -30 30 85 128 150, so -1 -1 0
    /// 0 0 0 0 1. Rows 1-6 stay inside -127..128 and round to 0.
    ///
    /// 46 at natural 31 (row 3, column 7). Column 7: o0 = 46, o1 = -46, f1 =
    /// -85, f2 = 120 - 46 - 85 = -11, f3 = -66 + 11 = -55, f4 = -55 + 85 =
    /// 30; y = 46 -11 -55 -30 30 55 11 -46. Row r is y_r = v at x7 alone:
    /// f1 = M(3784, -v), f2 = f1 - v, f3 = M(2896, v) - f2, f4 = M(2217,
    /// -v) + f3 - f1, outputs v f2 f3 -f4 f4 -f3 -f2 -v. Row 3 (v = -30) has
    /// y5 = 128 and row 4 (v = 30) y2 = 128, each one short of rounding to 1.
    ///
    /// -300 at natural 47 (row 5, column 7). Column 7: -300 528 -104 -451 451
    /// 104 -528 300. Row 3 (v = -451): f1 = 833, f2 = 1284, f3 = -638 - 1284
    /// = -1922, so -8 at column 2 and 8 at column 5; row 4 the reverse.
    #[test]
    fn the_idct_runs_columns_first_and_floors_m() {
        let mut c = [0i32; 64];
        c[9] = 150;
        let mut want = [0i32; 64];
        want[..8].copy_from_slice(&[1, 0, 0, 0, 0, 0, 0, -1]);
        want[56..].copy_from_slice(&[-1, -1, 0, 0, 0, 0, 0, 1]);
        assert_eq!(idct(&c), want, "150 at 9");

        let mut c = [0i32; 64];
        c[31] = 46;
        #[rustfmt::skip]
        let want = [
            0, -1, 1, -1, 1, -1, 1, 0,
            0, 0, 0, 0, 0, 0, 0, 0,
            0, 1, -1, 1, -1, 1, -1, 0,
            0, 0, -1, 1, -1, 0, 0, 0,
            0, 0, 0, -1, 1, -1, 0, 0,
            0, -1, 1, -1, 1, -1, 1, 0,
            0, 0, 0, 0, 0, 0, 0, 0,
            0, 1, -1, 1, -1, 1, -1, 0,
        ];
        assert_eq!(idct(&c), want, "46 at 31");

        let mut c = [0i32; 64];
        c[47] = -300;
        let y = idct(&c);
        assert_eq!((y[26], y[29], y[34], y[37]), (-8, 8, 8, -8), "-300 at 47");
    }

    /// Two coefficients in different rows and columns, neither a multiple of
    /// 2048, so every M floors and each 1-D sum has two live terms: 600 at
    /// natural 13 (row 1, column 5) and 1500 at natural 49 (row 6, column 1).
    ///
    /// Column 5 (x1 = 600): f0 = 600, f1 = M(3784, 600) = 1108, f2 = 508, f3
    /// = 848 - 508 = 340, f4 = 649 + 340 - 1108 = -119; y = 600 508 340 119
    /// -119 -340 -508 -600. Column 1 (x6 = 1500): e2 = 1500, e3 = M(2896,
    /// -1500) = -2122; y = 1500 -3622 3622 -1500 -1500 3622 -3622 1500.
    ///
    /// Row r then has a = column 1's y_r at x1 and b = column 5's at x5: f0
    /// = a + b, f1 = M(3784, a + b), f2 = M(-5352, b) - f0 + f1, f3 =
    /// M(2896, a - b) - f2, f4 = M(2217, a) + f3 - f1; outputs f0 f2 f3 -f4
    /// f4 -f3 -f2 -f0. Each row worked so, for instance row 1 (a = -3622, b =
    /// 508): f0 -3114, f1 -5754, f2 -1328 + 3114 - 5754 = -3968, f3 -5841 +
    /// 3968 = -1873, f4 -3921 - 1873 + 5754 = -40.
    #[test]
    fn the_idct_of_two_coefficients_by_hand() {
        let mut c = [0i32; 64];
        c[13] = 600;
        c[49] = 1500;
        #[rustfmt::skip]
        let want = [
            8, 1, 4, 5, -5, -4, -1, -8,
            -12, -16, -7, 0, 0, 7, 15, 12,
            15, 10, 8, 5, -5, -8, -10, -15,
            -5, -6, -3, 0, 0, 3, 6, 5,
            -6, -4, -3, -2, 2, 3, 4, 6,
            13, 14, 8, 1, -1, -8, -14, -13,
            -16, -8, -9, -6, 6, 9, 8, 16,
            4, 9, 2, -2, 2, -3, -9, -4,
        ];
        assert_eq!(idct(&c), want);
    }

    /// The page's wrap32 results, worked by hand: M's product, a sum and the
    /// final +127.
    ///
    /// x3 = 2^19 alone: o0 = 2^19, o1 = -2^19; f1 = M(3784, -2^19) = -968,704;
    /// -5352 · -2^19 = 2,805,989,376 wraps to -1,488,977,920, so M(-5352, o1)
    /// = -727,040 (1,370,112 unwrapped) and f2 = -727,040 - 524,288 - 968,704
    /// = -2,220,032; f3 = -741,376 + 2,220,032 = 1,478,656; f4 = 1,478,656 +
    /// 968,704 = 2,447,360. Each y is a multiple of 256, so the outputs are
    /// y / 256.
    #[test]
    fn the_idct_wraps_at_32_bits() {
        let row = [2048, -8672, 5776, -9560, 9560, -5776, 8672, -2048];
        // at natural 3 the wrap is in each row's pass
        let mut c = [0i32; 64];
        c[3] = 1 << 19;
        let y = idct(&c);
        for r in 0..8 {
            assert_eq!(y[8 * r..8 * r + 8], row, "natural 3, row {r}");
        }
        // at natural 24 it is in the column pass
        let mut c = [0i32; 64];
        c[24] = 1 << 19;
        let y = idct(&c);
        for r in 0..8 {
            assert_eq!(y[8 * r..8 * r + 8], [row[r]; 8], "natural 24, row {r}");
        }
        // A sum: MAX at x0 and 2^30 at x4 of each row make e0 = -2^30 - 1 and
        // e1 = 2^30 - 1, so every row is n p p n n p p n, rounded.
        let mut c = [0i32; 64];
        c[0] = i32::MAX;
        c[4] = 1 << 30;
        let (n, p) = (-4_194_304, 4_194_304);
        let y = idct(&c);
        for r in 0..8 {
            assert_eq!(y[8 * r..8 * r + 8], [n, p, p, n, n, p, p, n], "row {r}");
        }
        // All MAX: each column's sums wrap to -2, giving y = -8 6 -6 4 -4 2
        // -2 0 in every column; a row of a constant k gives at most |8k| =
        // 64, which rounds to 0. All MIN: every sum wraps to 0.
        assert_eq!(idct(&[i32::MAX; 64]), [0; 64]);
        assert_eq!(idct(&[i32::MIN; 64]), [0; 64]);
        // The DC alone: MAX + 127 wraps to -2^31 + 126, then >> 8.
        let mut c = [0i32; 64];
        c[0] = i32::MAX;
        assert_eq!(idct(&c), [-8_388_608; 64]);
    }

    /// The page's IDCT transcribed again, plainly: i64 arithmetic with
    /// wrap32 after every operation, no shortcut. Kept apart from `idct` so
    /// the comparison below pins every operation's wrap and order.
    fn page_idct(c: &[i32; 64]) -> [i32; 64] {
        let w = |x: i64| i64::from(x as i32);
        let m = |a: i64, v: i64| w(a * v) >> 11;
        let t = |x: [i64; 8]| -> [i64; 8] {
            let e0 = w(x[0] + x[4]);
            let e1 = w(x[0] - x[4]);
            let e2 = w(x[2] + x[6]);
            let e3 = m(2896, w(x[2] - x[6]));
            let o0 = w(x[5] + x[3]);
            let o1 = w(x[5] - x[3]);
            let o2 = w(x[1] + x[7]);
            let o3 = w(x[1] - x[7]);
            let f0 = w(o0 + o2);
            let f1 = m(3784, w(o1 + o3));
            let f2 = w(w(m(-5352, o1) - f0) + f1);
            let f3 = w(m(2896, w(o2 - o0)) - f2);
            let f4 = w(w(m(2217, o3) + f3) - f1);
            [
                w(w(e0 + e2) + f0),
                w(w(w(e1 + e3) - e2) + f2),
                w(w(w(e1 - e3) + e2) + f3),
                w(w(e0 - e2) - f4),
                w(w(e0 - e2) + f4),
                w(w(w(e1 - e3) + e2) - f3),
                w(w(w(e1 + e3) - e2) - f2),
                w(w(e0 + e2) - f0),
            ]
        };
        let mut mid = [0i64; 64];
        for col in 0..8 {
            let y = t(std::array::from_fn(|r| i64::from(c[8 * r + col])));
            for r in 0..8 {
                mid[8 * r + col] = y[r];
            }
        }
        let mut out = [0i32; 64];
        for row in 0..8 {
            let y = t(std::array::from_fn(|k| mid[8 * row + k]));
            for k in 0..8 {
                out[8 * row + k] = (w(y[k] + 127) >> 8) as i32;
            }
        }
        out
    }

    /// `idct` against the plain transcription on full-range blocks (every
    /// sum and product wraps) and on sparse blocks of disc-like size (every
    /// M floors, the column shortcut taken and not).
    #[test]
    fn the_idct_equals_the_pages_arithmetic_on_random_blocks() {
        let mut seed = 0x1d7c_70a5_3c49_e5b1u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for case in 0..4000 {
            let mut c = [0i32; 64];
            if case % 2 == 0 {
                c = std::array::from_fn(|_| next() as i32);
            } else {
                for _ in 0..1 + next() % 8 {
                    c[(next() % 64) as usize] = (next() % 8001) as i32 - 4000;
                }
            }
            assert_eq!(idct(&c), page_idct(&c), "case {case}: {c:?}");
        }
    }
}
