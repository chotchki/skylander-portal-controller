//! Revision `f`'s float32 arithmetic: the premultiplied dequantiser (5.6),
//! the transform (5.7), making samples (5.8) and the smoother's surface
//! (7.1). Every operation is a single-precision one in the page's order;
//! Rust neither fuses a multiply and an add nor reassociates, so each `*`,
//! `+` and `-` here rounds to float32 on its own.

use super::super::recon::clip8;
use super::tables::{
    F_AC_SCALE, F_MAT_CHROMA, F_MAT_LUMA_INTER, F_MAT_LUMA_INTRA, F_SMOOTH_BOX, F_SMOOTH_PAR,
    F_TRANSFORM_CONST,
};

/// The float tables hold float32 bit patterns (video2f.tables).
fn f(bits: u32) -> f32 {
    f32::from_bits(bits)
}

/// The matrix a plane's AC uses (5.6): intra luma, residual luma, or chroma
/// of either kind (the luma residual matrix on residual chroma leaves RAD at
/// once [probe:F3]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matrix {
    LumaIntra = 0,
    LumaInter = 1,
    Chroma = 2,
}

/// 5.6's premultiplied table: `float32(f_ac_scale[q] * M[pos])` by matrix,
/// quantiser 0..=15 and raster position. A level is then `float32(v) *` its
/// entry; the patch's `(v * scale) * M` and `(v * M) * scale` both leave RAD
/// [probe:F7].
#[derive(Debug, Clone)]
pub struct Dequant {
    table: Box<[[[f32; 64]; 16]; 3]>,
    /// `f_ac_scale` and the three matrices, for [`DequantOrder::LevelFirst`].
    #[cfg(any(test, feature = "test-fixtures"))]
    scale: [f32; 16],
    #[cfg(any(test, feature = "test-fixtures"))]
    mats: Box<[[f32; 64]; 3]>,
}

/// Which product order 5.6's dequantiser takes: RAD's premultiplied one (the
/// page's rule), or the patch's left-to-right `(v * f_ac_scale[q]) * M`,
/// which the page says leaves RAD and which only a comparison with the open
/// reference wants (video2f.md 5.6 and 11). Test builds only: the shipping
/// decoder holds the page's order alone.
#[cfg(any(test, feature = "test-fixtures"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DequantOrder {
    #[default]
    Premultiplied,
    LevelFirst,
}

impl Dequant {
    pub fn new() -> Dequant {
        let mut table = Box::new([[[0f32; 64]; 16]; 3]);
        for (m, mat) in [&F_MAT_LUMA_INTRA, &F_MAT_LUMA_INTER, &F_MAT_CHROMA]
            .iter()
            .enumerate()
        {
            for q in 0..16 {
                for pos in 0..64 {
                    table[m][q][pos] = f(F_AC_SCALE[q]) * f(mat[pos]);
                }
            }
        }
        Dequant {
            table,
            #[cfg(any(test, feature = "test-fixtures"))]
            scale: F_AC_SCALE.map(f),
            #[cfg(any(test, feature = "test-fixtures"))]
            mats: Box::new([&F_MAT_LUMA_INTRA, &F_MAT_LUMA_INTER, &F_MAT_CHROMA].map(|m| m.map(f))),
        }
    }

    /// The patch's order, `(v * scale) * M[pos]`, for [`DequantOrder::LevelFirst`].
    #[cfg(any(test, feature = "test-fixtures"))]
    #[inline]
    pub fn level_first(&self, m: Matrix, q: i32, v: i32, pos: usize) -> f32 {
        (v as f32 * self.scale[q as usize]) * self.mats[m as usize][pos]
    }

    #[inline]
    pub fn row(&self, m: Matrix, q: i32) -> &[f32; 64] {
        &self.table[m as usize][q as usize]
    }
}

/// 5.6: the level is converted to float32 first and multiplied once, so
/// the only rounding past the table's is this product's.
#[inline]
pub fn ac_coef(v: i32, scale: f32) -> f32 {
    v as f32 * scale
}

/// `k1` to `k4`, the bias added to coefficient 0, the bias taken off the
/// output and the DC term's scale (`f_transform_const`, in that order).
pub fn k(i: usize) -> f32 {
    f(F_TRANSFORM_CONST[i])
}

/// 5.6's coefficient 0: `dc * 0.125 + 512.5`, the DC term with the output
/// bias. `dc` is a whole number, so the product is exact.
#[inline]
pub fn dc_term(dc: i32) -> f32 {
    dc as f32 * k(6) + k(4)
}

/// How 5.7's passes round: each operation on its own (the page's rule), or
/// with three multiply-adds fused as the open reference does on keyframes
/// (video2f.md 11 item 4), which only a comparison with it wants. Test
/// builds only: the shipping decoder rounds as the page does.
#[cfg(any(test, feature = "test-fixtures"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransformOps {
    #[default]
    Separate,
    Fused,
}

/// The three multiply-adds of 5.7's pass, `a * b + c` and `a * b - c`: how
/// they round is all that tells the page's pass from the open reference's.
pub trait MulAdd {
    fn mul_add(a: f32, b: f32, c: f32) -> f32;
    fn mul_sub(a: f32, b: f32, c: f32) -> f32;
}

/// The page's: the product and the sum each rounded to float32.
pub struct Separate;

impl MulAdd for Separate {
    #[inline(always)]
    fn mul_add(a: f32, b: f32, c: f32) -> f32 {
        a * b + c
    }
    #[inline(always)]
    fn mul_sub(a: f32, b: f32, c: f32) -> f32 {
        a * b - c
    }
}

/// Section 11 item 4's `fma(a, b, c)`, as F13 computed it: in float64, then
/// rounded once to float32. For [`TransformOps::Fused`] alone, test builds
/// only.
#[cfg(any(test, feature = "test-fixtures"))]
pub struct Fused;

#[cfg(any(test, feature = "test-fixtures"))]
impl MulAdd for Fused {
    #[inline(always)]
    fn mul_add(a: f32, b: f32, c: f32) -> f32 {
        (f64::from(a) * f64::from(b) + f64::from(c)) as f32
    }
    #[inline(always)]
    fn mul_sub(a: f32, b: f32, c: f32) -> f32 {
        Fused::mul_add(a, b, -c)
    }
}

/// Section 5.7's 1-D pass, every operation rounded to float32 in the page's
/// order with [`Separate`]; output 3 subtracts `o3`, output 4 adds it.
/// [`Fused`] (a test's switch) takes the open reference's three multiply-adds
/// instead (video2f.md 11 item 4): `b = fma(x2 - x6, k1, -a)`, `o1 = fma(h,
/// k3, z2) - s`, `o3 = fma(f, k4, -z2) + o2`.
#[inline(always)]
pub fn pass<M: MulAdd>(x: [f32; 8], k1: f32, k2: f32, k3: f32, k4: f32) -> [f32; 8] {
    let a = x[2] + x[6];
    let b = M::mul_sub(x[2] - x[6], k1, a);
    let c = x[0] + x[4];
    let d = x[0] - x[4];
    let g = x[3] + x[5];
    let h = x[3] - x[5];
    let e = x[1] + x[7];
    let f = x[1] - x[7];
    let e0 = c + a;
    let e3 = c - a;
    let e1 = d + b;
    let e2 = d - b;
    let s = e + g;
    let z1 = (e - g) * k1;
    let z2 = (f - h) * k2;
    // Left to right, as the page groups them: `(h*k3 + z2) - s` and
    // `((f*k4) - z2) + o2`.
    let o1 = M::mul_add(h, k3, z2) - s;
    let o2 = z1 - o1;
    let o3 = M::mul_sub(f, k4, z2) + o2;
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

/// Section 5.7: the pass down each column of `coef` (row = vertical
/// frequency, `coef[0]` already the DC term), then along each row of the
/// result. The sample at (row r, column c) is `out[8r + c]`, not transposed.
pub fn idct(coef: &[f32; 64], out: &mut [f32; 64]) {
    idct_with::<Separate>(coef, out);
}

/// [`idct`] with [`pass`]'s rounding `M`.
pub fn idct_with<M: MulAdd>(coef: &[f32; 64], out: &mut [f32; 64]) {
    let (k1, k2, k3, k4) = (k(0), k(1), k(2), k(3));
    let mut m = [0f32; 64];
    for col in 0..8 {
        let x = std::array::from_fn(|r| coef[8 * r + col]);
        for (r, v) in pass::<M>(x, k1, k2, k3, k4).into_iter().enumerate() {
            m[8 * r + col] = v;
        }
    }
    for row in 0..8 {
        let x = std::array::from_fn(|c| m[8 * row + c]);
        out[8 * row..8 * row + 8].copy_from_slice(&pass::<M>(x, k1, k2, k3, k4));
    }
}

/// `clip8(trunc(v))`, `trunc` toward zero. Rust's `as` truncates and
/// saturates, so a hostile value past `i32` clips like any other. Truncation
/// and flooring part only below 0, where both clip to 0, so either reading of
/// 5.8 gives these samples.
#[inline]
fn clip_trunc(v: f32) -> u8 {
    clip8(v as i32)
}

/// 5.8, INTRA: `clip8(trunc(out - 512.0))`, the subtraction in float32.
#[inline]
pub fn put(out: f32) -> u8 {
    clip_trunc(out - k(5))
}

/// 5.8, a residual quadrant with AC: `clip8(trunc(prediction + (out -
/// 512.0)))`, the subtraction first [probe:F7]; the patch's `(prediction +
/// out) - 512.0` is off RAD in a few samples a frame.
#[inline]
pub fn add(prediction: u8, out: f32) -> u8 {
    clip_trunc(f32::from(prediction) + (out - k(5)))
}

/// [`put`] over an 8 by 8 block: `out` in raster order into the block at
/// `dst[0]` with `stride`. Each row of `out` is read into a value before any
/// of its samples is stored (AW.264): a store into the plane then can't
/// reach a later read of `out`, so LLVM needs no overlap check to take the
/// row's samples at once.
#[inline]
pub fn put_block(dst: &mut [u8], stride: usize, out: &[f32; 64]) {
    for (y, &from) in out.as_chunks::<8>().0.iter().enumerate() {
        let line = dst[y * stride..]
            .first_chunk_mut::<8>()
            .expect("a whole block");
        for (px, v) in line.iter_mut().zip(from) {
            *px = put(v);
        }
    }
}

/// [`add`] over an 8 by 8 block, its prediction the block at `dst[0]` with
/// `stride`, each row of `out` read into a value first as [`put_block`]
/// does.
#[inline]
pub fn add_block(dst: &mut [u8], stride: usize, out: &[f32; 64]) {
    for (y, &from) in out.as_chunks::<8>().0.iter().enumerate() {
        let line = dst[y * stride..]
            .first_chunk_mut::<8>()
            .expect("a whole block");
        for (px, v) in line.iter_mut().zip(from) {
            *px = add(*px, v);
        }
    }
}

/// The intra and residual stores a sample at a time through the plane, as
/// the loops ran before AW.264, with 5.8's arithmetic written out again from
/// the page rather than called through [`put`] and [`add`] (AW.295): the
/// oracle [`put_block`] and [`add_block`] are held to (`with_add` picks the
/// residual one), so a change to their arithmetic fails it as a change to
/// their rows does.
#[cfg(test)]
pub fn block_by_sample(dst: &mut [u8], stride: usize, out: &[f32; 64], with_add: bool) {
    for y in 0..8 {
        let line = &mut dst[y * stride..][..8];
        for (x, px) in line.iter_mut().enumerate() {
            // 5.8: `out - 512.0` in float32 first, the prediction added for
            // RESIDUAL, `trunc` toward zero, then `clip8`.
            let v = out[8 * y + x] - 512.0f32;
            let v = if with_add { f32::from(*px) + v } else { v };
            *px = (v as i32).clamp(0, 255) as u8;
        }
    }
}

/// 5.8, a residual quadrant with no non-zero AC level: what each block adds
/// to its prediction, `trunc(dc/8 + 1/2)` toward zero but for dc 4 (0) and
/// dc 12 (1), the only DCs where `dc/8 + 1/2` is exactly 1 or 2
/// [probe:F6]. `(dc + 4) / 8` is that truncation in integers. The two
/// exceptions are 7.1's constant: `trunc(dc * 0.125 + half)` in float32
/// gives the same at every dc in -1023..1023 (video2f.md 5.8).
#[inline]
pub fn dc_only(dc: i32) -> i32 {
    match dc {
        4 => 0,
        12 => 1,
        _ => (dc + 4) / 8,
    }
}

/// 7.1's `half`: the float32 three steps under 1/2, 0.49999991. RAD's
/// constant, in no source [probe:F11].
pub const SMOOTH_HALF: u32 = 0x3eff_fffd;

/// 7.1's last step, `clip8(floor(acc + half))`, the sum rounded to float32.
/// Against `+ 0.5` it moves three float32 sums in 0..256 one level down:
/// 0.49999997 and 0.5 give 0, 1.5 gives 1; one step above (0.50000006,
/// 1.5000001) and every half from 2.5 up still round up.
#[inline]
pub fn smooth_round(acc: f32) -> u8 {
    clip8((acc + f32::from_bits(SMOOTH_HALF)).floor() as i32)
}

/// `r` of 7.1: `float32(1 / 29032)`, bit pattern 0x381078C5 on the page.
pub const SMOOTH_R: u32 = 0x3810_78c5;

/// Section 7.1's surface: the weights `w = float32(W) * r` built once by
/// sample and grid cell, `W = box[x][i] * par[y][j] + par[x][i] * box[y][j]`.
#[derive(Debug, Clone)]
pub struct Smoother {
    /// `w[8y + x][3i + j]`, `i` the grid column and `j` the grid row: the
    /// layout [`Smoother::surface_by_sample`], the tests' oracle, reads.
    #[cfg(test)]
    w: Box<[[f32; 9]; 64]>,
    /// The same weights by grid cell first, `wt[3i + j][8y + x]`, so a row's
    /// eight samples take one cell's weights side by side (AW.262).
    wt: Box<[[f32; 64]; 9]>,
}

/// 7.1's whole-number weight of grid cell (column `i`, row `j`) at sample
/// (`x`, `y`).
pub fn kernel_weight(x: usize, y: usize, i: usize, j: usize) -> u32 {
    let (bx, px) = (u32::from(F_SMOOTH_BOX[x][i]), u32::from(F_SMOOTH_PAR[x][i]));
    let (by, py) = (u32::from(F_SMOOTH_BOX[y][j]), u32::from(F_SMOOTH_PAR[y][j]));
    bx * py + px * by
}

impl Smoother {
    pub fn new() -> Smoother {
        let r = f32::from_bits(SMOOTH_R);
        // Each weight made once, by grid cell first (AW.262).
        let mut wt = Box::new([[0f32; 64]; 9]);
        for y in 0..8 {
            for x in 0..8 {
                for i in 0..3 {
                    for j in 0..3 {
                        wt[3 * i + j][8 * y + x] = kernel_weight(x, y, i, j) as f32 * r;
                    }
                }
            }
        }
        Smoother {
            #[cfg(test)]
            w: Box::new(std::array::from_fn(|p| std::array::from_fn(|k| wt[k][p]))),
            wt,
        }
    }

    /// The 8 by 8 block at `block[0]` with `stride` from the grid
    /// `g[row][col]` of DCs: grid columns outer, rows inner, the product and
    /// the sum each rounded to float32 [probe:F10], then [`smooth_round`].
    #[inline]
    pub fn surface(&self, g: &[[i32; 3]; 3], block: &mut [u8], stride: usize) {
        self.surface_seen(g, block, stride, |_| {});
    }

    /// [`Smoother::surface`] as it was before AW.262, one sample's nine
    /// products at a time: the oracle the side-by-side rows are held to.
    #[cfg(test)]
    pub fn surface_by_sample(&self, g: &[[i32; 3]; 3], block: &mut [u8], stride: usize) {
        let gf: [[f32; 3]; 3] = g.map(|row| row.map(|v| v as f32));
        for y in 0..8 {
            let line = &mut block[y * stride..][..8];
            for (x, px) in line.iter_mut().enumerate() {
                let w = &self.w[8 * y + x];
                let mut acc = 0f32;
                for i in 0..3 {
                    for j in 0..3 {
                        acc += w[3 * i + j] * gf[j][i];
                    }
                }
                *px = smooth_round(acc);
            }
        }
    }

    /// [`Smoother::surface`], handing each sample's float32 sum to `seen`
    /// before its last step (the page-fact counters; a no-op closure
    /// otherwise).
    #[inline]
    pub fn surface_seen(
        &self,
        g: &[[i32; 3]; 3],
        block: &mut [u8],
        stride: usize,
        mut seen: impl FnMut(f32),
    ) {
        let gf: [[f32; 3]; 3] = g.map(|row| row.map(|v| v as f32));
        for y in 0..8 {
            // A row's eight sums side by side (AW.262): each lane adds the
            // same products in the same order (grid columns outer, rows
            // inner) as one sample's loop did.
            let mut acc = [0f32; 8];
            // `i` and `j` pick the weights' cell (3i + j) and the grid's
            // transposed place (j, i) at once: the page's order, kept.
            #[allow(clippy::needless_range_loop)]
            for i in 0..3 {
                for j in 0..3 {
                    let w = self.wt[3 * i + j][8 * y..]
                        .first_chunk::<8>()
                        .expect("a row of weights");
                    let gv = gf[j][i];
                    for (a, &wv) in acc.iter_mut().zip(w) {
                        *a += wv * gv;
                    }
                }
            }
            let line = &mut block[y * stride..][..8];
            for (px, &a) in line.iter_mut().zip(&acc) {
                seen(a);
                *px = smooth_round(a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AW.264: the block stores by rows give the plane the per-sample loops
    /// gave, with 5.8's arithmetic of their own (AW.295), over 1,000,000
    /// random blocks for each of PUT and ADD: outputs
    /// of any bit pattern (NaN and the infinities among them), whole
    /// numbers, samples a quarter step either side of every half from -1024
    /// to 1536 and a fixed list of edges, onto random predictions or all 0
    /// or all 255, at the block's own stride and inside a wider plane whose
    /// other bytes must not move.
    #[test]
    fn the_block_stores_by_rows_equal_the_stores_by_sample() {
        let mut z = 0x0264_b10c_u64;
        let mut next = || {
            z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut v = z;
            v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            v ^ (v >> 31)
        };
        let edges = [
            0.0,
            -0.0,
            511.5,
            512.0,
            512.5,
            767.0,
            767.5,
            768.0,
            256.0,
            255.999_97,
            -1.0,
            f32::MAX,
            f32::MIN,
            f32::MIN_POSITIVE,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
            2_147_483_520.0,
            -2_147_483_648.0,
        ];
        for n in 0..2_000_000u32 {
            let with_add = n % 2 == 1;
            let stride = if n % 4 < 2 { 8 } else { 24 };
            let mut out = [0f32; 64];
            for v in out.iter_mut() {
                let r = next();
                *v = match r % 4 {
                    0 => f32::from_bits((r >> 32) as u32),
                    1 => ((r >> 32) % 4096) as f32 - 2048.0,
                    2 => {
                        let half = ((r >> 32) % 2560) as f32 - 1024.0 + 0.5;
                        half + [-0.25, 0.0, 0.25][((r >> 16) % 3) as usize]
                    }
                    _ => edges[((r >> 32) % edges.len() as u64) as usize],
                };
            }
            let plane: Vec<u8> = match n % 7 {
                0 => vec![0; 8 * stride],
                1 => vec![255; 8 * stride],
                _ => (0..8 * stride).map(|_| next() as u8).collect(),
            };
            let (mut got, mut want) = (plane.clone(), plane);
            if with_add {
                add_block(&mut got, stride, &out);
            } else {
                put_block(&mut got, stride, &out);
            }
            block_by_sample(&mut want, stride, &out, with_add);
            assert_eq!(
                got, want,
                "block {n}, add {with_add}, stride {stride}: {out:?}"
            );
        }
    }

    /// AW.271: the block stores against the per-sample loops on EVERY
    /// float32 bit pattern, 64 consecutive patterns a block (2^26 blocks,
    /// each through PUT and ADD), predictions ascending or random, at the
    /// block's stride and inside a wider plane. Ignored for its 2^33 stores;
    /// the lane runs it under `--profile disc`, the vector code's profile,
    /// on aarch64 and under Rosetta 2 at the Windows features and
    /// `x86-64-v3` whenever a store changes.
    #[test]
    #[ignore = "every float32 twice: run under --profile disc"]
    fn the_block_stores_equal_the_stores_by_sample_on_every_f32() {
        let mut z = 0x0271_f32a_u64;
        let mut plane = [0u8; 8 * 20];
        for block in 0..1u64 << 26 {
            let out: [f32; 64] =
                std::array::from_fn(|i| f32::from_bits(((block << 6) + i as u64) as u32));
            let stride = if block % 3 == 0 { 8 } else { 20 };
            for (i, p) in plane.iter_mut().enumerate() {
                z = z
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                *p = if block % 2 == 0 {
                    (i as u64 + block) as u8
                } else {
                    (z >> 56) as u8
                };
            }
            for with_add in [false, true] {
                let (mut got, mut want) = (plane, plane);
                if with_add {
                    add_block(&mut got, stride, &out);
                } else {
                    put_block(&mut got, stride, &out);
                }
                block_by_sample(&mut want, stride, &out, with_add);
                assert_eq!(got, want, "block {block}, add {with_add}, stride {stride}");
            }
        }
    }

    /// AW.262: the smoother's rows side by side give the samples the
    /// per-sample loop gave, bit for bit after the rounding, over 1,000,000
    /// random grids of intra DCs (0 to 2047) plus grids at 0, at 2047, of
    /// alternating extremes and with one cell apart, into blocks at the
    /// block's own stride and a wider one; and each sample's float sum, as
    /// `surface_seen` hands it on, equals the oracle's in its bits. The
    /// shipping instance (`surface`, whose closure does nothing, compiled
    /// apart from the counting one) is held to the oracle on the same grids
    /// (AW.271).
    #[test]
    fn the_smoother_by_rows_equals_the_smoother_by_sample() {
        let sm = Smoother::new();
        let mut z = 0x0262_5300_u64;
        let mut next = || {
            z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut v = z;
            v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            v ^ (v >> 31)
        };
        let mut grids: Vec<[[i32; 3]; 3]> = vec![
            [[0; 3]; 3],
            [[2047; 3]; 3],
            [[0, 2047, 0], [2047, 0, 2047], [0, 2047, 0]],
            [[2047, 0, 2047], [0, 2047, 0], [2047, 0, 2047]],
            [[1024, 1024, 1024], [1024, 1025, 1024], [1024, 1024, 1024]],
        ];
        for _ in 0..1_000_000 {
            grids.push(std::array::from_fn(|_| {
                std::array::from_fn(|_| (next() % 2048) as i32)
            }));
        }
        for (n, g) in grids.iter().enumerate() {
            let stride = if n % 2 == 0 { 8 } else { 24 };
            let (mut got, mut want) = (vec![7u8; 8 * stride], vec![7u8; 8 * stride]);
            let mut sums = Vec::with_capacity(64);
            sm.surface_seen(g, &mut got, stride, |acc| sums.push(acc.to_bits()));
            sm.surface_by_sample(g, &mut want, stride);
            assert_eq!(got, want, "grid {n}: {g:?}");
            let mut shipped = vec![7u8; 8 * stride];
            sm.surface(g, &mut shipped, stride);
            assert_eq!(shipped, want, "grid {n}, the shipping instance: {g:?}");
            let gf: [[f32; 3]; 3] = g.map(|row| row.map(|v| v as f32));
            for (k, &bits) in sums.iter().enumerate() {
                let w = &sm.w[k];
                let mut acc = 0f32;
                for i in 0..3 {
                    for j in 0..3 {
                        acc += w[3 * i + j] * gf[j][i];
                    }
                }
                assert_eq!(bits, acc.to_bits(), "grid {n} sample {k}");
            }
        }
    }
}
