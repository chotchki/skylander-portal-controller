//! Turning levels into pixels: dequantisation (sections 11.1 and 12.1), the DC
//! predictors (11.2, 11.3), the inverse transform (12.2, 12.3) and the DC a
//! non-intra block offers (11.4).

use std::ops::{Add, Shr, Sub};

use super::tables::DC_MULT;

pub fn clip8(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// The middle of three (section 1, `med`).
#[inline]
pub fn med(a: i32, b: i32, c: i32) -> i32 {
    a.max(b).min(a.min(b).max(c))
}

/// The gradient predictor clamped to its inputs' range (section 1, `grad`).
#[inline]
pub fn grad(l: i32, t: i32, tl: i32) -> i32 {
    (l + t - tl).clamp(l.min(t).min(tl), l.max(t).max(tl))
}

/// Section 11.1: a DC level's delta in DC units, magnitude first, with the
/// DC quantiser's floor of 8. `q` is 0..=36.
pub fn dc_delta(level: i32, q: i32) -> i32 {
    let mult = i64::from(DC_MULT[q.max(8) as usize]);
    let mag = ((i64::from(level.unsigned_abs()) * mult + 512) >> 10) as i32;
    if level < 0 { -mag } else { mag }
}

/// Section 12.1: one AC level times its matrix entry, shifted by the
/// quantiser's octave, floored; in 64 bits since a hostile stream's product
/// passes 32 (the result fits 29).
#[inline]
pub fn ac_coef(level: i32, mult: u16, q: i32) -> i32 {
    ((((i64::from(level) * i64::from(mult)) << (q >> 2)) + 64) >> 7) as i32
}

/// Section 11.2's table, given which neighbours are available (`None` when
/// not), with `none` for the no-neighbour row: 1024 for intra, 0 for
/// residual (11.3).
#[inline]
pub fn predict_dc(l: Option<i32>, t: Option<i32>, tl: Option<i32>, none: i32) -> i32 {
    match (l, t) {
        (None, None) => none,
        (Some(l), None) => l,
        (None, Some(t)) => t,
        // "L and T (then TL is too)".
        (Some(l), Some(t)) => grad(l, t, tl.unwrap_or(t)),
    }
}

/// What the transform's arithmetic needs of an integer type.
pub trait Lane: Copy + Add<Output = Self> + Sub<Output = Self> + Shr<u32, Output = Self> {}
impl Lane for i32 {}
impl Lane for i64 {}

/// Section 12.3's 1-D pass.
#[inline(always)]
fn pass<T: Lane>(s: [T; 8]) -> [T; 8] {
    let a = |v: T| v + (v >> 2);
    let b = |v: T| v >> 1;
    let c = |v: T| v - (v >> 2) - (v >> 4);
    let d = |v: T| v + (v >> 2) - (v >> 4);
    let e = |v: T| v >> 2;
    let e0 = s[0] + s[4];
    let e1 = s[0] - s[4];
    let p = a(s[2]) + b(s[6]);
    let m = b(s[2]) - a(s[6]);
    let (ev0, ev3) = (e0 + p, e0 - p);
    let (ev1, ev2) = (e1 + m, e1 - m);
    let g = s[3] + s[5];
    let h = s[3] - s[5];
    let u = s[1] + g;
    let w = s[1] - g;
    let r = h + s[7];
    let t = h - s[7];
    let o0 = d(u) + e(r);
    let o3 = e(u) - d(r);
    let o1 = w + c(t);
    let o2 = c(w) - t;
    [
        ev0 + o0,
        ev1 + o1,
        ev2 + o2,
        ev3 + o3,
        ev3 - o3,
        ev2 - o2,
        ev1 - o1,
        ev0 - o0,
    ]
}

fn transform<T: Lane + Into<i64>>(coef: &[i32; 64], out: &mut [i32; 64], widen: impl Fn(i32) -> T) {
    let mut m = [widen(0); 64];
    // Rows first (along the horizontal frequencies), then columns: measured,
    // the other order fails [byroredux:P12].
    for row in 0..8 {
        let mut s = [widen(0); 8];
        for (k, v) in s.iter_mut().enumerate() {
            *v = widen(coef[row * 8 + k]);
        }
        let o = pass(s);
        m[row * 8..row * 8 + 8].copy_from_slice(&o);
    }
    for col in 0..8 {
        let mut s = [widen(0); 8];
        for (k, v) in s.iter_mut().enumerate() {
            *v = m[k * 8 + col];
        }
        let o = pass(s);
        for (k, v) in o.into_iter().enumerate() {
            out[k * 8 + col] = (v.into() >> 6) as i32;
        }
    }
}

/// Sections 12.2-12.3: the inverse transform of one block whose `coef[0]`
/// already holds `8*dc + 32`, into `out` (row y, column x at `8*y + x`).
/// 32-bit lanes while every input is under 2^24 in size, where a pass can't
/// overflow them (two passes grow a value at most 66 times); 64-bit past
/// that, which only a hostile stream reaches (the page's OPEN on 16-bit
/// intermediates stays open: no disc frame comes near).
pub fn idct(coef: &[i32; 64], out: &mut [i32; 64]) {
    const WIDE: i32 = 1 << 24;
    if coef.iter().all(|&c| c > -WIDE && c < WIDE) {
        transform(coef, out, |v| v);
    } else {
        transform(coef, out, i64::from);
    }
}

/// Section 11.4: 8 times a block's mean in DC units, by the halving cascade
/// down each column, from the 8 by 8 pixels at `px` with `stride`.
pub fn offered_dc(px: &[u8], stride: usize) -> i32 {
    let avg = |x: i32, y: i32| (x + y + 1) >> 1;
    let mut sum = 0;
    for x in 0..8 {
        let p = |y: usize| i32::from(px[y * stride + x]);
        sum += avg(
            avg(avg(p(0), p(1)), avg(p(2), p(3))),
            avg(avg(p(4), p(5)), avg(p(6), p(7))),
        );
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn med_and_grad() {
        for (a, b, c) in [(1, 2, 3), (3, 1, 2), (2, 3, 1), (5, 5, 1), (-4, 9, 0)] {
            let mut v = [a, b, c];
            v.sort();
            assert_eq!(med(a, b, c), v[1], "{a} {b} {c}");
        }
        // L + T - TL inside the range, and clamped at each end.
        assert_eq!(grad(10, 20, 15), 15);
        assert_eq!(grad(10, 20, 0), 20, "30 clamps to the largest");
        assert_eq!(grad(10, 20, 40), 10, "-10 clamps to the smallest");
        assert_eq!(grad(100, 50, 60), 90);
    }

    #[test]
    fn dc_dequantisation_has_a_floor_of_8() {
        // dc_mult[8] = 4096: level 3 -> (3 * 4096 + 512) >> 10 = 12.
        assert_eq!(dc_delta(3, 8), 12);
        assert_eq!(dc_delta(3, 0), 12, "q under 8 takes 8's multiplier");
        assert_eq!(dc_delta(-3, 5), -12);
        assert_eq!(dc_delta(1, 9), 5);
        assert_eq!(dc_delta(-3, 36), -1536);
        assert_eq!(dc_delta(0, 20), 0);
    }

    /// 512 * dc_mult[9] (4871) is an odd multiple of 512, where the two
    /// readings of 11.1 part: magnitude first gives -2436, the signed
    /// product's floor -2435.
    #[test]
    fn dc_rounding_takes_the_magnitude_first() {
        assert_eq!(dc_delta(512, 9), 2436);
        assert_eq!(dc_delta(-512, 9), -2436);
    }

    #[test]
    fn ac_dequantisation_floors_with_the_sign_inside() {
        // (level * M << (q >> 2)) + 64 >> 7.
        assert_eq!(ac_coef(1, 1313, 0), (1313 + 64) >> 7);
        assert_eq!(ac_coef(-1, 1313, 0), (-1313 + 64) >> 7);
        assert_eq!(ac_coef(-1, 1313, 0), -10, "floors toward minus infinity");
        assert_eq!(
            ac_coef(3, 1000, 9),
            ((3000 << 2) + 64) >> 7,
            "q 9 shifts by 2"
        );
        // The hostile corner of section 12.1: 2049 * 23155 << 9 passes 32 bits.
        assert_eq!(
            ac_coef(2049, 23155, 36),
            ((((2049i64 * 23155) << 9) + 64) >> 7) as i32
        );
    }

    #[test]
    fn dc_prediction_rows() {
        assert_eq!(predict_dc(None, None, None, 1024), 1024);
        assert_eq!(predict_dc(None, None, None, 0), 0);
        assert_eq!(predict_dc(Some(7), None, None, 1024), 7);
        assert_eq!(predict_dc(None, Some(9), None, 1024), 9);
        assert_eq!(predict_dc(Some(10), Some(20), Some(15), 1024), 15);
        assert_eq!(predict_dc(Some(10), Some(20), Some(0), 1024), 20);
    }

    /// A lone coefficient of 64 at row 0, column 1, with 32 in the DC slot:
    /// the row pass gives o0 = D(64) = 76, o1 = 64, o2 = C(64) = 44, o3 =
    /// E(64) = 16, so row 0 is 32 + [76, 64, 44, 16, -16, -44, -64, -76];
    /// the column pass copies it down; shifted by 6 that is [1, 1, 1, 0, 0,
    /// -1, -1, -1] on every row.
    #[test]
    fn the_transform_on_a_hand_worked_block() {
        let mut coef = [0i32; 64];
        coef[0] = 32;
        coef[1] = 64;
        let mut out = [0; 64];
        idct(&coef, &mut out);
        for y in 0..8 {
            assert_eq!(
                &out[y * 8..y * 8 + 8],
                &[1, 1, 1, 0, 0, -1, -1, -1],
                "row {y}"
            );
        }
        // The transposed input: a vertical frequency gives the same values
        // down each column.
        let mut coef = [0i32; 64];
        coef[0] = 32;
        coef[8] = 64;
        idct(&coef, &mut out);
        for y in 0..8 {
            let want = [1, 1, 1, 0, 0, -1, -1, -1][y];
            assert!(out[y * 8..y * 8 + 8].iter().all(|&v| v == want), "row {y}");
        }
    }

    /// Rows-first against columns-first differ: s2 = 64 (A, B weights) along
    /// the rows and s1 = 64 down the columns, worked through both orders
    /// differ in rounding. The test pins the order by a value the
    /// columns-first order would not give.
    #[test]
    fn the_transform_runs_rows_then_columns_without_intermediate_rounding() {
        let mut coef = [0i32; 64];
        coef[0] = 32;
        coef[1] = 7; // row 0, column 1
        coef[8] = 5; // row 1, column 0
        coef[9] = 3; // row 1, column 1
        let mut out = [0; 64];
        idct(&coef, &mut out);
        // Reference by the page's arithmetic, written out.
        let p = |s: [i64; 8]| pass(s);
        let mut m = [[0i64; 8]; 8];
        for r in 0..8 {
            let mut s = [0i64; 8];
            for k in 0..8 {
                s[k] = i64::from(coef[r * 8 + k]);
            }
            m[r] = p(s);
        }
        for c in 0..8 {
            let s: [i64; 8] = std::array::from_fn(|k| m[k][c]);
            let o = p(s);
            for k in 0..8 {
                assert_eq!(i64::from(out[k * 8 + c]), o[k] >> 6, "({c}, {k})");
            }
        }
        // And D(u) + E(r) on a known pair: s1 = 7, s3 = s5 = s7 = 0: o0 =
        // D(7) + 0 = 7 + 1 - 0 = 8.
        assert_eq!(pass([0i32, 7, 0, 0, 0, 0, 0, 0])[0], 8);
        // C(t) with t = -s7: s7 = 20: h = 0, r = 20, t = -20, w = 0;
        // o1 = 0 + C(-20) = -20 - (-5) - (-2) = -13.
        assert_eq!(pass([0i32, 0, 0, 0, 0, 0, 0, 20])[1], -13);
    }

    #[test]
    fn the_wide_path_agrees_with_the_narrow_one_where_both_fit() {
        let mut coef = [0i32; 64];
        for (k, c) in coef.iter_mut().enumerate() {
            *c = ((k as i32 * 7919) % 2001) - 1000;
        }
        let mut narrow = [0; 64];
        idct(&coef, &mut narrow);
        let mut wide = [0; 64];
        transform(&coef, &mut wide, i64::from);
        assert_eq!(narrow, wide);
        // Past 2^24 the 32-bit lanes would wrap: the wide path keeps the sum.
        let mut big = [0i32; 64];
        big[0] = 1 << 28;
        big[1] = 1 << 28;
        let mut out = [0; 64];
        idct(&big, &mut out);
        let row0 = (1i64 << 28) + ((1i64 << 28) + (1 << 26) - (1 << 24));
        assert_eq!(i64::from(out[0]), row0 >> 6);
    }

    #[test]
    fn offered_dc_is_the_halving_cascade() {
        // Column 0 holds 0..7: avg(0,1)=1, avg(2,3)=3, avg(4,5)=5, avg(6,7)=7;
        // avg(1,3)=2, avg(5,7)=6; avg(2,6)=4. A plain mean would be 3.5 -> 3
        // or 4; the columns 1..7 hold 255 (all 255) -> 7 * 255 + 4 = 1789.
        let mut px = [255u8; 8 * 9];
        for y in 0..8 {
            px[y * 9] = y as u8;
        }
        assert_eq!(offered_dc(&px, 9), 7 * 255 + 4);
        // Rounding up at every step: 0,1 alternating gives 1 per column.
        let mut alt = [0u8; 64];
        for y in 0..8 {
            for x in 0..8 {
                alt[y * 8 + x] = (y % 2) as u8;
            }
        }
        assert_eq!(offered_dc(&alt, 8), 8);
    }
}
