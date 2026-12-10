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

/// Type 4's correction (video1.md, The residue coder): 64 signed values at
/// natural positions, coded as bit planes from a starting mask down to 1,
/// refining values already started, stopping after `budget + 1` updates.
pub fn residue(r: &mut BitReader, budget: u32) -> Result<[i32; 64], Error> {
    let mut res = [0i32; 64];
    let mut started = [0u8; 64];
    let mut n_started = 0;
    let mut budget = budget as i32;
    let mut list = WorkList::new(&[(SPAN20, 4), (SPAN20, 24), (SPAN20, 44), (QUAD, 0)]);
    let mut mask = 1i32 << r.bits(3)?;
    loop {
        // refinement first, of the positions started at a higher mask
        for &p in &started[..n_started] {
            if r.bit()? {
                let v = &mut res[p as usize];
                *v = if *v < 0 { *v - mask } else { *v + mask };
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
            res[p as usize] = if r.bit()? { -mask } else { mask };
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
/// shifted right by 11.
#[inline]
pub fn dequantise(c: &mut [i32; 64], q: &[u32; 64]) {
    for (k, &m) in q.iter().enumerate() {
        let p = COEF_SCAN[k] as usize;
        // Same low 32 bits as the page's unsigned multiply, read as signed.
        c[p] = c[p].wrapping_mul(m as i32) >> 11;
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
        let mut want = [0i32; 64];
        want[0] = 3;
        want[1] = -3;
        want[3] = 1;
        assert_eq!(res, want);
    }

    /// A budget of n allows n + 1 updates, the last one applied, and then
    /// not another bit is read.
    #[test]
    fn the_residue_stops_after_its_budget_plus_one_updates() {
        let b = stream(&RESIDUE);
        // budget 2: +2, -2, then the refinement of position 0 (to 3) ends it
        let mut r = reader(&b);
        let res = residue(&mut r, 2).unwrap();
        assert_eq!(r.position(), 14);
        let mut want = [0i32; 64];
        want[0] = 3;
        want[1] = -2;
        assert_eq!(res, want);
        // budget 0: the first start ends it, after its sign bit
        let mut r = reader(&b);
        let res = residue(&mut r, 0).unwrap();
        assert_eq!(r.position(), 3 + 4 + 2);
        let mut want = [0i32; 64];
        want[0] = 2;
        assert_eq!(res, want);
        // budget 3: the refinement of 1 too, then stop before the walk
        let mut r = reader(&b);
        let res = residue(&mut r, 3).unwrap();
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
        assert_eq!(out.map(|v| v as i16), values);
    }

    /// The writer's residue encoder and the decoder agree on random residues
    /// and budgets, the decoder ending where the encoder did.
    #[test]
    fn the_writers_residue_encoder_round_trips() {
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
            assert_eq!(residue(&mut r, n).unwrap(), want, "case {case}");
            assert_eq!(r.position(), len, "case {case}");
        }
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

    /// Hostile coefficients wrap, never trap.
    #[test]
    fn the_idct_wraps_at_32_bits() {
        let c = [i32::MAX; 64];
        let _ = idct(&c);
        let c = [i32::MIN; 64];
        let _ = idct(&c);
        let mut c = [0i32; 64];
        c[0] = i32::MAX;
        // (MAX + 127) wraps negative, then >> 8
        assert_eq!(idct(&c)[0], i32::MAX.wrapping_add(127) >> 8);
    }
}
