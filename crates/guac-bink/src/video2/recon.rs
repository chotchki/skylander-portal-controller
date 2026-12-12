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

/// What DC prediction computes in: `i32` for `g` and `i`, `f32` for `f`,
/// whose page runs the same rules in float32 (video2f.md 5.4).
pub trait DcValue:
    Copy + PartialOrd + Add<Output = Self> + Sub<Output = Self> + std::fmt::Debug
{
}
impl DcValue for i32 {}
impl DcValue for f32 {}

#[inline]
fn lesser<T: DcValue>(a: T, b: T) -> T {
    if b < a { b } else { a }
}

#[inline]
fn greater<T: DcValue>(a: T, b: T) -> T {
    if b > a { b } else { a }
}

/// The gradient predictor clamped to its inputs' range (section 1, `grad`).
/// `(l + t) - tl`: `f` writes `(T + L) - TL`, each step rounded to float32
/// (video2f.md 5.4), and one float addition is the same either way round.
#[inline]
pub fn grad<T: DcValue>(l: T, t: T, tl: T) -> T {
    let v = (l + t) - tl;
    let (lo, hi) = (lesser(lesser(l, t), tl), greater(greater(l, t), tl));
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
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
pub fn predict_dc<T: DcValue>(l: Option<T>, t: Option<T>, tl: Option<T>, none: T) -> T {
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
/// overflow them (two passes grow a value at most 57.2 times, all-equal
/// inputs being the worst case); 64-bit past that, which only a hostile
/// stream reaches (the page's OPEN on 16-bit intermediates stays open: no
/// disc frame comes near).
pub fn idct(coef: &[i32; 64], out: &mut [i32; 64]) {
    // The block's smallest and largest coefficient in one pass with no early
    // exit, so the scan vectorises (AW.261); every coefficient is in range
    // exactly when both ends are, the same choice `all` made.
    let (lo, hi) = coef
        .iter()
        .fold((i32::MAX, i32::MIN), |(lo, hi), &c| (lo.min(c), hi.max(c)));
    if lo > -WIDE && hi < WIDE {
        transform(coef, out, |v| v);
    } else {
        transform(coef, out, i64::from);
    }
}

/// The bound under which [`idct`] keeps 32-bit lanes.
const WIDE: i32 = 1 << 24;

/// [`idct`] as it was before AW.261, its range test an `all` that stops at
/// the first wide coefficient: the oracle the fold is held to.
#[cfg(test)]
fn idct_all(coef: &[i32; 64], out: &mut [i32; 64]) {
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
    // The eight rows resliced once each (AW.261), so no read below can fail
    // its bounds check and the columns run side by side.
    let rows: [&[u8]; 8] = std::array::from_fn(|y| &px[y * stride..][..8]);
    let mut sum = 0;
    // `x` is the column across all eight rows, not an index into `rows`.
    #[allow(clippy::needless_range_loop)]
    for x in 0..8 {
        let p = |y: usize| i32::from(rows[y][x]);
        sum += avg(
            avg(avg(p(0), p(1)), avg(p(2), p(3))),
            avg(avg(p(4), p(5)), avg(p(6), p(7))),
        );
    }
    sum
}

/// [`offered_dc`] as it was before AW.261, a bounds check a pixel: the
/// oracle the resliced rows are held to.
#[cfg(test)]
fn offered_dc_by_index(px: &[u8], stride: usize) -> i32 {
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

    /// AW.261: the resliced rows give the offered DC the indexed reads gave,
    /// over 1,000,000 random blocks at random strides (8, the block's own
    /// width, and wider, as a padded plane's) and offsets, and on blocks of
    /// all 0, all 255, alternating rows and columns of 0 and 255, and every
    /// rounding pair at each place of the cascade.
    #[test]
    fn the_offered_dc_by_rows_equals_the_indexed_one() {
        let mut z = 0x0261_00dc_u64;
        let mut next = || {
            z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut v = z;
            v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            v ^ (v >> 31)
        };
        let mut buf = vec![0u8; 64 * 40];
        for i in 0..1_000_000u32 {
            let stride = [8usize, 16, 40, 64][i as usize % 4];
            let at = (next() % (stride as u64 - 7)) as usize + stride * (next() % 4) as usize;
            for v in buf.iter_mut() {
                *v = next() as u8;
            }
            let px = &buf[at..];
            assert_eq!(
                offered_dc(px, stride),
                offered_dc_by_index(px, stride),
                "{i}"
            );
        }
        let blocks: [Box<dyn Fn(usize, usize) -> u8>; 6] = [
            Box::new(|_, _| 0),
            Box::new(|_, _| 255),
            Box::new(|x, _| if x % 2 == 0 { 0 } else { 255 }),
            Box::new(|_, y| if y % 2 == 0 { 0 } else { 255 }),
            Box::new(|x, y| ((x + y) % 2) as u8),
            Box::new(|x, y| ((x * 3 + y * 5) % 3) as u8 + 253),
        ];
        for f in &blocks {
            let mut b = [0u8; 64];
            for y in 0..8 {
                for x in 0..8 {
                    b[y * 8 + x] = f(x, y);
                }
            }
            assert_eq!(offered_dc(&b, 8), offered_dc_by_index(&b, 8));
        }
    }

    /// AW.261: the min/max fold picks the same lanes as the `all` it
    /// replaced, so the outputs are equal: over 1,000,000 random blocks, a
    /// quarter each of small coefficients, coefficients up to the bound,
    /// blocks with one coefficient at an edge of it (±(2^24 - 1), ±2^24,
    /// ±(2^24 + 1), `i32::MIN`, `i32::MAX`) at a random place among values
    /// up to the bound, and coefficients anywhere in `i32`.
    #[test]
    fn the_folded_guard_equals_the_short_circuit() {
        let mut z = 0x0261_1dc7_u64;
        let mut next = || {
            z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut v = z;
            v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            v ^ (v >> 31)
        };
        let edges = [
            WIDE - 1,
            -(WIDE - 1),
            WIDE,
            -WIDE,
            WIDE + 1,
            -WIDE - 1,
            i32::MIN,
            i32::MAX,
        ];
        let (mut wide, mut narrow) = (0u32, 0u32);
        for i in 0..1_000_000u32 {
            let mut coef = [0i32; 64];
            for c in coef.iter_mut() {
                let r = next();
                *c = match i % 4 {
                    0 => (r % 8192) as i32 - 4096,
                    1 | 2 => (r % (2 * WIDE as u64 - 1)) as i32 - (WIDE - 1),
                    _ => r as i32,
                };
            }
            if i % 4 == 2 {
                let r = next();
                coef[(r % 64) as usize] = edges[(r >> 8) as usize % edges.len()];
            }
            let (mut got, mut want) = ([0i32; 64], [0i32; 64]);
            idct(&coef, &mut got);
            idct_all(&coef, &mut want);
            assert_eq!(got, want, "block {i}: {coef:?}");
            if coef.iter().all(|&c| c > -WIDE && c < WIDE) {
                narrow += 1;
            } else {
                wide += 1;
            }
        }
        // Both lanes taken, each many times.
        assert!(
            wide > 400_000 && narrow > 400_000,
            "{wide} wide, {narrow} narrow"
        );
    }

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
        // Section 12.1's two hostile products, both past 32 bits before the
        // >> 7: 2049 x 13768 << 9 (intra luma row 0 at q 36), and 2049 x
        // 23155 << 8 (row 3's largest entry, which q 35's shift of 8 meets).
        assert_eq!(
            ac_coef(2049, 13768, 36),
            ((((2049i64 * 13768) << 9) + 64) >> 7) as i32
        );
        assert_eq!(ac_coef(2049, 13768, 36), 112_842_528);
        assert_eq!(
            ac_coef(2049, 23155, 35),
            ((((2049i64 * 23155) << 8) + 64) >> 7) as i32
        );
        assert_eq!(ac_coef(2049, 23155, 35), 94_889_190);
    }

    /// The +64 at its tie: 1313 << 6 (q 24) and 64 * 1313 (q 0) are 656.5
    /// units of 128, which +64 floors to 657 and, signed, to -656.
    #[test]
    fn ac_dequantisation_rounds_a_half_up() {
        assert_eq!(ac_coef(1, 1313, 24), 657);
        assert_eq!(ac_coef(-1, 1313, 24), -656);
        assert_eq!(ac_coef(64, 1313, 0), 657);
        assert_eq!(ac_coef(-64, 1313, 0), -656);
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

    /// 12.3's 1-D pass on each input alone at 100, worked by hand: A(100) =
    /// 125, B = 50, C = 69, D = 119, E = 25, and on -100 C = -68, D = -118
    /// (the shifts floor). s3 alone: g = h = u = r = t = 100, w = -100, so o0
    /// = D(100) + E(100) = 144, o3 = 25 - 119 = -94, o1 = -100 + 69 = -31, o2 =
    /// C(-100) - 100 = -168. The last input has every term nonzero: E0..E3 =
    /// 95, 228, 12, 65 and o0..o3 = 21, -160, -66, 17.
    #[test]
    fn the_pass_on_inputs_worked_by_hand() {
        let want: [[i32; 8]; 8] = [
            [100, 100, 100, 100, 100, 100, 100, 100],
            [119, 100, 69, 25, -25, -69, -100, -119],
            [125, 50, -50, -125, -125, -50, 50, 125],
            [144, -31, -168, -94, 94, 168, 31, -144],
            [100, -100, -100, 100, 100, -100, -100, 100],
            [94, -168, 32, 143, -143, -32, 168, -94],
            [50, -125, 125, -50, -50, 125, -125, 50],
            [25, -68, 100, -119, 119, -100, 68, -25],
        ];
        for (k, w) in want.iter().enumerate() {
            let mut s = [0i32; 8];
            s[k] = 100;
            assert_eq!(pass(s), *w, "s{k} alone");
            assert_eq!(pass(s.map(i64::from)), w.map(i64::from), "s{k} in 64 bits");
        }
        let mixed = [100, -60, 40, 30, -20, 50, -70, 10];
        assert_eq!(pass(mixed), [116, 68, -54, 82, 48, 78, 388, 74]);
    }

    /// Rows first, then columns (12.3, measured; columns first fails): 32 in
    /// the DC slot and 37 at row 2, column 1. The row pass leaves 32 in row 0
    /// and s1's response D, 37, C, E = 44, 37, 26, 9 in row 2; the column pass
    /// then mixes rows 0 and 2. Columns first gives 0 where this gives 1 at
    /// (5, 3) and (5, 4).
    #[test]
    fn the_transform_runs_rows_then_columns_without_intermediate_rounding() {
        let mut coef = [0i32; 64];
        coef[0] = 32;
        coef[2 * 8 + 1] = 37;
        let mut out = [0; 64];
        idct(&coef, &mut out);
        let edge = [1, 1, 1, 0, 0, -1, -1, -1];
        let mid = [-1, -1, 0, 0, 0, 1, 1, 1];
        let want = [edge, [0; 8], [0; 8], mid, mid, [0; 8], [0; 8], edge];
        for (y, w) in want.iter().enumerate() {
            assert_eq!(&out[y * 8..y * 8 + 8], w, "row {y}");
        }
    }

    /// A block takes either lane by its inputs' size alone, so the 64-bit
    /// lanes must decode exactly what the 32-bit ones do wherever both hold.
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
    }

    /// 12.3 in 128 bits, written apart from `pass`: the 64 outputs before the
    /// final shift, and the largest magnitude any named intermediate reached.
    fn model(coef: &[i64; 64]) -> ([i128; 64], i128) {
        let mut peak = 0i128;
        let mut see = |v: i128| {
            peak = peak.max(v.abs());
            v
        };
        let mut one = |s: [i128; 8]| -> [i128; 8] {
            let a = |v: i128| v + (v >> 2);
            let b = |v: i128| v >> 1;
            let c = |v: i128| v - (v >> 2) - (v >> 4);
            let d = |v: i128| v + (v >> 2) - (v >> 4);
            let e = |v: i128| v >> 2;
            let (e0, e1) = (see(s[0] + s[4]), see(s[0] - s[4]));
            let (p, m) = (see(a(s[2]) + b(s[6])), see(b(s[2]) - a(s[6])));
            let ev = [see(e0 + p), see(e1 + m), see(e1 - m), see(e0 - p)];
            let (g, h) = (see(s[3] + s[5]), see(s[3] - s[5]));
            let (u, w) = (see(s[1] + g), see(s[1] - g));
            let (r, t) = (see(h + s[7]), see(h - s[7]));
            let o = [
                see(d(u) + e(r)),
                see(w + c(t)),
                see(c(w) - t),
                see(e(u) - d(r)),
            ];
            std::array::from_fn(|k| {
                if k < 4 {
                    see(ev[k] + o[k])
                } else {
                    see(ev[7 - k] - o[7 - k])
                }
            })
        };
        let mut rows = [[0i128; 8]; 8];
        for (y, row) in rows.iter_mut().enumerate() {
            *row = one(std::array::from_fn(|x| i128::from(coef[8 * y + x])));
        }
        let mut out = [0i128; 64];
        for x in 0..8 {
            let col = one(std::array::from_fn(|y| rows[y][x]));
            for y in 0..8 {
                out[8 * y + x] = col[y];
            }
        }
        (out, peak)
    }

    /// For each output, the signs that push it furthest: every coefficient
    /// takes the sign of that output's response to it alone.
    fn worst_signs() -> Vec<[bool; 64]> {
        let mut resp = vec![[0i128; 64]; 64];
        for (pos, r) in resp.iter_mut().enumerate() {
            let mut c = [0i64; 64];
            c[pos] = 1 << 20;
            *r = model(&c).0;
        }
        (0..64)
            .map(|t| std::array::from_fn(|pos| resp[pos][t] >= 0))
            .collect()
    }

    /// 12.1 and 17: the largest coefficients a stream can make, 2049 times
    /// each matrix entry at every q, signed to push one output furthest, with
    /// the DC slot at its end of 12.2's range. The transform must equal the
    /// 128-bit model at every output, and the model must pass 32 bits
    /// somewhere (2,975,707,267 at intra luma, q 36), so the 64-bit lanes are
    /// what this checks. A threshold raised to 2^26, the wide path dropped or
    /// its test inverted overflows here (a panic in a test build).
    #[test]
    fn idct_at_the_extremes_a_stream_reaches() {
        use super::super::tables::{AC_MULT_INTER, AC_MULT_INTRA_CHROMA, AC_MULT_INTRA_LUMA};
        let signs = worst_signs();
        let mut most = 0i128;
        for (m, intra) in [
            (&AC_MULT_INTRA_LUMA, true),
            (&AC_MULT_INTRA_CHROMA, true),
            (&AC_MULT_INTER, false),
        ] {
            for q in 0..=36 {
                for (t, sign) in signs.iter().enumerate() {
                    let mut coef = [0i32; 64];
                    for (pos, v) in coef.iter_mut().enumerate().skip(1) {
                        let c = ac_coef(2049, m[(q & 3) as usize][pos], q);
                        *v = if sign[pos] { c } else { -c };
                    }
                    coef[0] = match (intra, sign[0]) {
                        (true, true) => 8 * 2047 + 32,
                        (true, false) => 32,
                        (false, true) => 8 * 1023 + 32,
                        (false, false) => 8 * -1023 + 32,
                    };
                    let (want, peak) = model(&coef.map(i64::from));
                    most = most.max(peak);
                    let mut out = [0; 64];
                    idct(&coef, &mut out);
                    let want = want.map(|v| (v >> 6) as i32);
                    assert_eq!(out, want, "q {q}, output {t}");
                }
            }
        }
        assert!(most > i128::from(i32::MAX), "the case never left 32 bits");
    }

    /// The threshold from both sides. All-equal inputs are a pass's worst
    /// case (every weight of output 0 is positive: 7.5625 a pass, 57.2 over
    /// two): 2^24 - 1 with the worst signs stays under 2^31 (the 32-bit lanes
    /// hold it), and 40,000,000 (over 37,549,062, where 32 bits first
    /// overflow) does not, so it must take the 64-bit lanes.
    #[test]
    fn the_wide_threshold_sits_under_the_first_overflow() {
        for (t, sign) in worst_signs().iter().enumerate() {
            let coef: [i32; 64] = std::array::from_fn(|k| {
                if sign[k] {
                    (1 << 24) - 1
                } else {
                    -(1 << 24) + 1
                }
            });
            let (want, peak) = model(&coef.map(i64::from));
            assert!(peak < i128::from(i32::MAX), "output {t}: {peak}");
            let mut out = [0; 64];
            idct(&coef, &mut out);
            assert_eq!(out, want.map(|v| (v >> 6) as i32), "output {t}");
        }
        for m in [40_000_000, -40_000_000] {
            let mut coef = [m; 64];
            // A decoded block's DC slot, small beside the rest: the test
            // must ask about every input, not any.
            coef[0] = 8 * 2047 + 32;
            let (want, peak) = model(&coef.map(i64::from));
            assert!(peak > i128::from(i32::MAX), "the premise: {peak}");
            let mut out = [0; 64];
            idct(&coef, &mut out);
            assert_eq!(out, want.map(|v| (v >> 6) as i32), "{m}");
        }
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
        // 11.4's pairing order: columns 1,1,0,2,0,0,1,3 -> 1 and 1,0,2,0,3,3,3,3
        // -> 2 sum to 3; p0 with p2 gives 4, every other halving order not 3.
        let cols = [[1u8, 1, 0, 2, 0, 0, 1, 3], [1, 0, 2, 0, 3, 3, 3, 3]];
        let mut px = [0u8; 64];
        for (x, col) in cols.iter().enumerate() {
            for (y, &v) in col.iter().enumerate() {
                px[y * 8 + x] = v;
            }
        }
        assert_eq!(offered_dc(&px, 8), 3);
    }
}
