//! Motion compensation: the edge rules for vectors leaving the picture
//! (section 13.4), luma's six-tap half-pel filter (13.5) and chroma's bilinear
//! quarter-pel one (13.6), reading the reference plane with every coordinate
//! clamped into it.

use super::recon::clip8;

/// The `g` rule of 13.4 on one axis: `p0` the quadrant's luma origin, `m` the
/// component in half pels, `n` the axis bound (PW across, H16 down). Answers
/// the adjusted component. A negative start fails the range test as an
/// unsigned compare would, so it lands at the far end.
pub fn adjust_g(p0: i64, m: i64, n: i64) -> i64 {
    let s = p0 + (m >> 1);
    if m & 1 == 0 {
        if (0..=n - 16).contains(&s) {
            m
        } else {
            2 * (n - 16 - p0)
        }
    } else if (2..=n - 20).contains(&s) {
        m
    } else if s == 0 || s == 1 {
        // whole pel at 2: the half-pel filter is dropped on this axis only
        2 * (2 - p0)
    } else {
        2 * (n - 21 - p0)
    }
}

/// The reference binary's padding-quadrant fault (13.4, V18), for comparing
/// with it only: the vertical axis of a `g` quadrant wholly below H16 keeps
/// an odd component whose start is exactly N-19, where the rule moves it to
/// N-21 at whole pel. Every other component takes the rule: the page saw no
/// odd padding start past N-19 or under 2, so it says nothing of those. Test
/// builds only, like the switch that reaches it.
#[cfg(any(test, feature = "test-fixtures"))]
pub fn adjust_g_padding_fault(p0: i64, m: i64, n: i64) -> i64 {
    if m & 1 == 1 && p0 + (m >> 1) == n - 19 {
        m
    } else {
        adjust_g(p0, m, n)
    }
}

/// The flag-17 clamp of 13.4 (revision `i`): the start clamped, the half pel
/// kept. `clamp` is section 1's, `min(max(v, lo), hi)`, so a bound under the
/// floor (an axis under 19 pixels) wins.
pub fn adjust_clamp(p0: i64, m: i64, n: i64) -> i64 {
    let s = p0 + (m >> 1);
    if m & 1 == 0 {
        2 * (s.max(0).min(n - 16) - p0)
    } else {
        2 * (s.max(2).min(n - 19) - p0) + 1
    }
}

/// The rows of a `W` by `H` rectangle of the reference plane at (`x0`,
/// `y0`): borrowed from the plane itself when the rectangle lies inside it,
/// otherwise from [`window`]'s clamped copy in `edge`, which the caller
/// declares and only this fills (AW.262: the common case copies nothing).
#[inline(always)]
fn rows_at<'a, const W: usize, const H: usize>(
    src: &'a [u8],
    stride: usize,
    rows: usize,
    x0: i64,
    y0: i64,
    edge: &'a mut Option<[[u8; W]; H]>,
) -> [&'a [u8; W]; H] {
    let (sw, sh) = (stride as i64, rows as i64);
    if x0 >= 0 && y0 >= 0 && x0 + W as i64 <= sw && y0 + H as i64 <= sh {
        let at = y0 as usize * stride + x0 as usize;
        std::array::from_fn(|j| {
            src[at + j * stride..]
                .first_chunk::<W>()
                .expect("a rectangle inside the plane")
        })
    } else {
        let win = edge.insert(window::<W, H>(src, stride, rows, x0, y0));
        let win: &'a [[u8; W]; H] = win;
        std::array::from_fn(|j| &win[j])
    }
}

/// A rectangle of the reference plane starting at (`x0`, `y0`), every read
/// outside the plane taking the nearest pixel (13.4's last paragraph).
fn window<const W: usize, const H: usize>(
    src: &[u8],
    stride: usize,
    rows: usize,
    x0: i64,
    y0: i64,
) -> [[u8; W]; H] {
    let mut out = [[0u8; W]; H];
    let (sw, sh) = (stride as i64, rows as i64);
    let inside = x0 >= 0 && y0 >= 0 && x0 + W as i64 <= sw && y0 + H as i64 <= sh;
    for (j, row) in out.iter_mut().enumerate() {
        let y = (y0 + j as i64).clamp(0, sh - 1) as usize;
        let line = &src[y * stride..y * stride + stride];
        if inside {
            row.copy_from_slice(&line[x0 as usize..x0 as usize + W]);
        } else {
            for (i, v) in row.iter_mut().enumerate() {
                *v = line[(x0 + i as i64).clamp(0, sw - 1) as usize];
            }
        }
    }
    out
}

/// 13.5's six-tap filter between `c` and `d`: a halfway sum rounds up when
/// c + d is even and down when it is odd. Unclamped.
#[inline(always)]
pub fn six_tap(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) -> i32 {
    (a - 4 * b + 19 * c + 19 * d - 4 * e + f + 16 - ((c + d) & 1)) >> 5
}

/// One quadrant's 16 by 16 luma prediction (13.5) into `dst` at its own
/// stride, from source start (`sx`, `sy`) with half-pel fractions `fx`, `fy`.
/// Each filtered arm reslices a destination row once (AW.261), so none of a
/// row's 16 pixels falls to a scalar epilogue for a bounds check.
#[allow(clippy::too_many_arguments)]
pub fn luma(
    dst: &mut [u8],
    dst_stride: usize,
    src: &[u8],
    stride: usize,
    rows: usize,
    sx: i64,
    sy: i64,
    fx: bool,
    fy: bool,
) {
    let mut edge = None;
    let win = rows_at::<21, 21>(src, stride, rows, sx - 2, sy - 2, &mut edge);
    let px = |x: usize, y: usize| i32::from(win[y][x]);
    match (fx, fy) {
        (false, false) => {
            for y in 0..16 {
                dst[y * dst_stride..y * dst_stride + 16].copy_from_slice(&win[y + 2][2..18]);
            }
        }
        (true, false) => {
            for y in 0..16 {
                let line = &mut dst[y * dst_stride..][..16];
                for (x, o) in line.iter_mut().enumerate() {
                    let r = y + 2;
                    let v = six_tap(
                        px(x, r),
                        px(x + 1, r),
                        px(x + 2, r),
                        px(x + 3, r),
                        px(x + 4, r),
                        px(x + 5, r),
                    );
                    *o = clip8(v);
                }
            }
        }
        (false, true) => {
            for y in 0..16 {
                let line = &mut dst[y * dst_stride..][..16];
                for (x, o) in line.iter_mut().enumerate() {
                    let c = x + 2;
                    let v = six_tap(
                        px(c, y),
                        px(c, y + 1),
                        px(c, y + 2),
                        px(c, y + 3),
                        px(c, y + 4),
                        px(c, y + 5),
                    );
                    *o = clip8(v);
                }
            }
        }
        (true, true) => {
            // Horizontal first over rows sy-2 .. sy+18, the intermediate NOT
            // clamped [byroredux:P20,P26].
            let mut h = [[0i32; 16]; 21];
            for (r, hr) in h.iter_mut().enumerate() {
                for (x, v) in hr.iter_mut().enumerate() {
                    *v = six_tap(
                        px(x, r),
                        px(x + 1, r),
                        px(x + 2, r),
                        px(x + 3, r),
                        px(x + 4, r),
                        px(x + 5, r),
                    );
                }
            }
            for y in 0..16 {
                let line = &mut dst[y * dst_stride..][..16];
                for (x, o) in line.iter_mut().enumerate() {
                    let v = six_tap(
                        h[y][x],
                        h[y + 1][x],
                        h[y + 2][x],
                        h[y + 3][x],
                        h[y + 4][x],
                        h[y + 5][x],
                    );
                    *o = clip8(v);
                }
            }
        }
    }
}

/// [`luma`] as it was before AW.261, a store indexed a pixel: the oracle the
/// resliced rows are held to.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn luma_by_index(
    dst: &mut [u8],
    dst_stride: usize,
    src: &[u8],
    stride: usize,
    rows: usize,
    sx: i64,
    sy: i64,
    fx: bool,
    fy: bool,
) {
    let win = window::<21, 21>(src, stride, rows, sx - 2, sy - 2);
    let px = |x: usize, y: usize| i32::from(win[y][x]);
    match (fx, fy) {
        (false, false) => {
            for y in 0..16 {
                dst[y * dst_stride..y * dst_stride + 16].copy_from_slice(&win[y + 2][2..18]);
            }
        }
        (true, false) => {
            for y in 0..16 {
                for x in 0..16 {
                    let r = y + 2;
                    let v = six_tap(
                        px(x, r),
                        px(x + 1, r),
                        px(x + 2, r),
                        px(x + 3, r),
                        px(x + 4, r),
                        px(x + 5, r),
                    );
                    dst[y * dst_stride + x] = clip8(v);
                }
            }
        }
        (false, true) => {
            for y in 0..16 {
                for x in 0..16 {
                    let c = x + 2;
                    let v = six_tap(
                        px(c, y),
                        px(c, y + 1),
                        px(c, y + 2),
                        px(c, y + 3),
                        px(c, y + 4),
                        px(c, y + 5),
                    );
                    dst[y * dst_stride + x] = clip8(v);
                }
            }
        }
        (true, true) => {
            // Horizontal first over rows sy-2 .. sy+18, the intermediate NOT
            // clamped [byroredux:P20,P26].
            let mut h = [[0i32; 16]; 21];
            for (r, hr) in h.iter_mut().enumerate() {
                for (x, v) in hr.iter_mut().enumerate() {
                    *v = six_tap(
                        px(x, r),
                        px(x + 1, r),
                        px(x + 2, r),
                        px(x + 3, r),
                        px(x + 4, r),
                        px(x + 5, r),
                    );
                }
            }
            for y in 0..16 {
                for x in 0..16 {
                    let v = six_tap(
                        h[y][x],
                        h[y + 1][x],
                        h[y + 2][x],
                        h[y + 3][x],
                        h[y + 4][x],
                        h[y + 5][x],
                    );
                    dst[y * dst_stride + x] = clip8(v);
                }
            }
        }
    }
}

/// One quadrant's 8 by 8 chroma prediction (13.6): one bilinear step in
/// quarter pels, no intermediate rounding. `fx` and `fy` are 0 to 3, which
/// [`compensate_quadrant`](super::decode::compensate_quadrant), the one
/// caller, makes sure of by masking (`& 3`).
#[allow(clippy::too_many_arguments)]
pub fn chroma(
    dst: &mut [u8],
    dst_stride: usize,
    src: &[u8],
    stride: usize,
    rows: usize,
    sx: i64,
    sy: i64,
    fx: i32,
    fy: i32,
) {
    debug_assert!(
        (0..4).contains(&fx) && (0..4).contains(&fy),
        "chroma fractions ({fx}, {fy}) outside 0 to 3"
    );
    let mut edge = None;
    let win = rows_at::<9, 9>(src, stride, rows, sx, sy, &mut edge);
    // In 16 bits (AW.261): with fractions 0 to 3 the weights are 0 to 16 and
    // sum to 16, so a sum is at most 16 * 255 + 8 = 4088 and nothing wraps;
    // the same values as 32 bits in twice the lanes, and x86-64's baseline
    // multiplies 16-bit lanes where it has no 32-bit lane multiply.
    let (fx, fy) = (fx as u16, fy as u16);
    let (wa, wb, wc, wd) = ((4 - fx) * (4 - fy), fx * (4 - fy), (4 - fx) * fy, fx * fy);
    for y in 0..8 {
        // One bounds check a row, so the row's eight stores vectorise.
        let line = &mut dst[y * dst_stride..][..8];
        let (top, bottom) = (win[y], win[y + 1]);
        for (x, px) in line.iter_mut().enumerate() {
            let a = u16::from(top[x]);
            let b = u16::from(top[x + 1]);
            let c = u16::from(bottom[x]);
            let d = u16::from(bottom[x + 1]);
            *px = ((wa * a + wb * b + wc * c + wd * d + 8) >> 4) as u8;
        }
    }
}

/// [`chroma`] as it was before AW.261, in 32 bits a pixel: the oracle the
/// 16-bit rows are held to.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn chroma_i32(
    dst: &mut [u8],
    dst_stride: usize,
    src: &[u8],
    stride: usize,
    rows: usize,
    sx: i64,
    sy: i64,
    fx: i32,
    fy: i32,
) {
    let win = window::<9, 9>(src, stride, rows, sx, sy);
    let (wa, wb, wc, wd) = ((4 - fx) * (4 - fy), fx * (4 - fy), (4 - fx) * fy, fx * fy);
    for y in 0..8 {
        for x in 0..8 {
            let a = i32::from(win[y][x]);
            let b = i32::from(win[y][x + 1]);
            let c = i32::from(win[y + 1][x]);
            let d = i32::from(win[y + 1][x + 1]);
            dst[y * dst_stride + x] = ((wa * a + wb * b + wc * c + wd * d + 8) >> 4) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 64 by 40 plane whose pixel is a function of its place, so a read from
    /// the wrong place shows.
    fn plane() -> (Vec<u8>, usize, usize) {
        let (w, h) = (64, 40);
        let mut p = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                p[y * w + x] = ((x * 7 + y * 13 + (x * y) % 11) % 256) as u8;
            }
        }
        (p, w, h)
    }

    fn at(p: &[u8], w: usize, h: usize, x: i64, y: i64) -> i32 {
        let x = x.clamp(0, w as i64 - 1) as usize;
        let y = y.clamp(0, h as i64 - 1) as usize;
        i32::from(p[y * w + x])
    }

    #[test]
    fn the_six_tap_rounds_halfway_by_the_middle_pair() {
        // a..f = 0, 0, 1, 1, 0, 0: 38 + 16 - 0 = 54 >> 5 = 1 (c + d even).
        assert_eq!(six_tap(0, 0, 1, 1, 0, 0), 1);
        // Exactly halfway: sum 16 before the bias. c + d = 1 + 0... pick
        // a = 16, the rest 0 except a pair summing even: c = d = 0 -> (16+16)
        // >> 5 = 1, rounds up.
        assert_eq!(six_tap(16, 0, 0, 0, 0, 0), 1);
        // c + d odd at a halfway sum: a = -3, c = 1: -3 + 19 = 16, +16 - 1 =
        // 31 >> 5 = 0, rounds down.
        assert_eq!(six_tap(-3, 0, 1, 0, 0, 0), 0);
        // The patch's form would differ when a + f is odd on a boundary; F
        // keeps negatives arithmetic: -40 >> 5 = -2.
        assert_eq!(six_tap(0, 10, 0, 0, 0, 0), (-40 + 16) >> 5);
    }

    #[test]
    fn each_luma_fraction_reads_its_taps() {
        let (p, w, h) = plane();
        for (fx, fy) in [(false, false), (true, false), (false, true), (true, true)] {
            for (sx, sy) in [(10i64, 8i64), (-5, -3), (55, 30)] {
                let mut dst = [0u8; 16 * 16];
                luma(&mut dst, 16, &p, w, h, sx, sy, fx, fy);
                for y in 0..16i64 {
                    for x in 0..16i64 {
                        let r = |dx: i64, dy: i64| at(&p, w, h, sx + x + dx, sy + y + dy);
                        let hz = |dy: i64| {
                            six_tap(r(-2, dy), r(-1, dy), r(0, dy), r(1, dy), r(2, dy), r(3, dy))
                        };
                        let want = match (fx, fy) {
                            (false, false) => r(0, 0),
                            (true, false) => hz(0).clamp(0, 255),
                            (false, true) => {
                                six_tap(r(0, -2), r(0, -1), r(0, 0), r(0, 1), r(0, 2), r(0, 3))
                                    .clamp(0, 255)
                            }
                            (true, true) => {
                                six_tap(hz(-2), hz(-1), hz(0), hz(1), hz(2), hz(3)).clamp(0, 255)
                            }
                        };
                        assert_eq!(
                            i32::from(dst[(y * 16 + x) as usize]),
                            want,
                            "({fx}, {fy}) at ({sx}, {sy}) + ({x}, {y})"
                        );
                    }
                }
            }
        }
    }

    /// The (1, 1) intermediate is not clamped: a row whose horizontal pass
    /// overshoots 255 must reach the vertical pass as is. A field of 255 with
    /// a dark pair at taps b and e makes the horizontal value 255 + 40*... :
    /// b = e = 0, the rest 255: (255 * 40 + 16 - 0) >> 5 = 319.
    #[test]
    fn the_diagonal_intermediate_keeps_values_past_255() {
        let (w, h) = (32usize, 32usize);
        let mut p = vec![255u8; w * h];
        // Columns 9 and 12 dark: for output x = 0 with sx = 10, taps run
        // 8..13, so b = 9 and e = 12.
        for y in 0..h {
            p[y * w + 9] = 0;
            p[y * w + 12] = 0;
        }
        let hv = six_tap(255, 0, 255, 255, 0, 255);
        assert_eq!(hv, 319);
        // Rows of 319 then rows of 0 below make the vertical pass sensitive:
        // set the rows from 13 on to 0 (sy = 10: taps 8..13 for y = 0).
        for y in 13..h {
            for x in 0..w {
                p[y * w + x] = 0;
            }
        }
        let mut dst = [0u8; 256];
        luma(&mut dst, 16, &p, w, h, 10, 10, true, true);
        let h0 = six_tap(0, 0, 0, 0, 0, 0);
        let unclamped = six_tap(hv, hv, hv, hv, hv, h0);
        let clamped = six_tap(255, 255, 255, 255, 255, h0);
        assert_ne!(unclamped.clamp(0, 255), clamped.clamp(0, 255));
        assert_eq!(i32::from(dst[0]), unclamped.clamp(0, 255));
    }

    #[test]
    fn chroma_is_one_bilinear_step_at_every_quarter() {
        let (p, w, h) = plane();
        for fx in 0..4 {
            for fy in 0..4 {
                for (sx, sy) in [(3i64, 4i64), (-2, 35), (60, -1)] {
                    let mut dst = [0u8; 64];
                    chroma(&mut dst, 8, &p, w, h, sx, sy, fx, fy);
                    for y in 0..8i64 {
                        for x in 0..8i64 {
                            let r = |dx: i64, dy: i64| at(&p, w, h, sx + x + dx, sy + y + dy);
                            let want = ((4 - fx) * (4 - fy) * r(0, 0)
                                + fx * (4 - fy) * r(1, 0)
                                + (4 - fx) * fy * r(0, 1)
                                + fx * fy * r(1, 1)
                                + 8)
                                >> 4;
                            assert_eq!(i32::from(dst[(y * 8 + x) as usize]), want);
                        }
                    }
                }
            }
        }
        // Rounding with no intermediate step: A = 0, B = 1, C = 1, D = 0 at
        // (2, 2): (4 + 4 + 8) >> 4 = 1; two rounded passes would give 1 then
        // (2 + 2 + ...) as well, so pin a value where they differ: A = 0,
        // B = 1, C = 0, D = 0 at (1, 2): 3*2*0 + 1*2*1 + 0 + 0 + 8 = 10 >> 4
        // = 0.
        let p = vec![0u8, 1, 0, 0];
        let mut dst = [0u8; 64];
        chroma(&mut dst, 8, &p, 2, 2, 0, 0, 1, 2);
        assert_eq!(dst[0], 0);
    }

    /// SplitMix64, for the oracle tests' inputs.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    /// Planes the oracle tests read: random, all 0, all 255, a checkerboard
    /// of 0 and 255, and 255 with one dark pixel in nine; `w` by `h`, so a
    /// size that isn't a whole number of blocks is among them.
    fn fills(rng: &mut Rng, w: usize, h: usize) -> Vec<Vec<u8>> {
        vec![
            (0..w * h).map(|_| rng.next() as u8).collect(),
            vec![0; w * h],
            vec![255; w * h],
            (0..w * h)
                .map(|i| {
                    if (i % w + i / w).is_multiple_of(2) {
                        0
                    } else {
                        255
                    }
                })
                .collect(),
            (0..w * h)
                .map(|i| if i % 9 == 4 { 0 } else { 255 })
                .collect(),
        ]
    }

    /// AW.261: chroma in 16-bit rows equals the 32-bit pixel loop it replaced
    /// on every fraction pair (all 16), over 1,000,000 random windows of
    /// random planes plus every fraction pair at 1,000 places on each
    /// extreme plane, the windows inside the plane and past each edge, into
    /// a destination of the block's width and of a wider stride.
    #[test]
    fn chroma_in_16_bits_equals_32_bits() {
        let mut rng = Rng(0x0261_c0de);
        let mut cases = 0u64;
        for (w, h) in [(37usize, 29usize), (64, 40), (9, 9)] {
            let planes = fills(&mut rng, w, h);
            for (i, p) in planes.iter().enumerate() {
                let n = if i == 0 { 333_334 } else { 1_000 };
                for _ in 0..n {
                    let sx = rng.below(w as u64 + 24) as i64 - 12;
                    let sy = rng.below(h as u64 + 24) as i64 - 12;
                    let ds = [8, 24][rng.below(2) as usize];
                    let pairs: Vec<(i32, i32)> = if i == 0 {
                        vec![(rng.below(4) as i32, rng.below(4) as i32)]
                    } else {
                        (0..16).map(|f| (f & 3, f >> 2)).collect()
                    };
                    for (fx, fy) in pairs {
                        let (mut got, mut want) = ([7u8; 8 * 24], [7u8; 8 * 24]);
                        chroma(&mut got, ds, p, w, h, sx, sy, fx, fy);
                        chroma_i32(&mut want, ds, p, w, h, sx, sy, fx, fy);
                        assert_eq!(got, want, "{w}x{h} fill {i} at ({sx}, {sy}) ({fx}, {fy})");
                        cases += 1;
                    }
                }
            }
        }
        assert!(cases >= 1_000_000, "{cases} cases");
    }

    /// AW.261: luma's resliced rows equal the indexed stores they replaced in
    /// all four arms, over 1,000,000 random windows of random planes, and in
    /// every arm at 1,000 places on each extreme plane (all 0, all 255, a
    /// checkerboard, columns and rows dark at the six-tap's negative taps,
    /// which drive the sum to both ends of its range); windows inside the
    /// plane and past each edge, into a destination of the block's width and
    /// of a wider stride.
    #[test]
    fn luma_by_rows_equals_luma_by_index() {
        let mut rng = Rng(0x0261_1a4a);
        let mut cases = 0u64;
        for (w, h) in [(45usize, 37usize), (64, 40), (21, 21)] {
            let mut planes = fills(&mut rng, w, h);
            // Dark at every third column or row, light between: a, c, d and f
            // light with b and e dark somewhere in every window, and the
            // reverse a column on.
            planes.push(
                (0..w * h)
                    .map(|i| if i % w % 3 == 1 { 0 } else { 255 })
                    .collect(),
            );
            planes.push(
                (0..w * h)
                    .map(|i| if i / w % 3 == 1 { 0 } else { 255 })
                    .collect(),
            );
            planes.push(
                (0..w * h)
                    .map(|i| if i % w % 3 == 1 { 255 } else { 0 })
                    .collect(),
            );
            for (i, p) in planes.iter().enumerate() {
                let n = if i == 0 { 333_334 } else { 1_000 };
                for _ in 0..n {
                    let sx = rng.below(w as u64 + 40) as i64 - 20;
                    let sy = rng.below(h as u64 + 40) as i64 - 20;
                    let ds = [16, 40][rng.below(2) as usize];
                    let arms: Vec<(bool, bool)> = if i == 0 {
                        vec![(rng.below(2) == 1, rng.below(2) == 1)]
                    } else {
                        vec![(false, false), (true, false), (false, true), (true, true)]
                    };
                    for (fx, fy) in arms {
                        let (mut got, mut want) = ([7u8; 16 * 40], [7u8; 16 * 40]);
                        luma(&mut got, ds, p, w, h, sx, sy, fx, fy);
                        luma_by_index(&mut want, ds, p, w, h, sx, sy, fx, fy);
                        assert_eq!(got, want, "{w}x{h} fill {i} at ({sx}, {sy}) ({fx}, {fy})");
                        cases += 1;
                    }
                }
            }
        }
        assert!(cases >= 1_000_000, "{cases} cases");
    }

    /// The 16-bit sums are exact only while the fractions are 0 to 3: a
    /// fourth would make a weight negative, which u16 wraps. Debug builds
    /// refuse one.
    #[test]
    #[should_panic(expected = "chroma fractions")]
    #[cfg(debug_assertions)]
    fn a_chroma_fraction_of_4_is_a_bug() {
        let p = [0u8; 81];
        chroma(&mut [0u8; 64], 8, &p, 9, 9, 0, 0, 4, 0);
    }

    /// Every chroma fraction the shared quadrant compensation hands on is 0 to
    /// 3, for vectors of either sign and parity in half luma pels, which is
    /// what revision `f`'s compensation passes it too (video2f.md 6.3): with
    /// the masking gone, [`chroma`]'s assertion fires here.
    #[test]
    #[cfg(debug_assertions)]
    fn the_quadrant_compensation_hands_chroma_fractions_0_to_3() {
        use crate::frame::{Frame, Plane};
        let plane = |w: usize, h: usize| {
            let mut p = Plane::new(w, h);
            for (i, v) in p.data_mut().iter_mut().enumerate() {
                *v = (i * 7 % 251) as u8;
            }
            p
        };
        let src = Frame::new(plane(64, 64), plane(32, 32), plane(32, 32));
        let mut dst = Frame::new(Plane::new(64, 64), Plane::new(32, 32), Plane::new(32, 32));
        for k in 0..4 {
            for mx in -67i64..=67 {
                for my in [
                    -67i64, -66, -65, -64, -3, -2, -1, 0, 1, 2, 3, 64, 65, 66, 67,
                ] {
                    super::super::decode::compensate_quadrant(&src, &mut dst, 1, 1, k, mx, my);
                    super::super::decode::compensate_quadrant(&src, &mut dst, 0, 0, k, my, mx);
                }
            }
        }
    }

    #[test]
    fn the_g_rule_on_each_branch() {
        let n = 96;
        // even, inside: kept, both ends included.
        assert_eq!(adjust_g(16, 2 * -16, n), -32);
        assert_eq!(adjust_g(16, 2 * 64, n), 128, "s = 80 = N-16 is kept");
        // even, past the end: s = N - 16.
        assert_eq!(adjust_g(16, 2 * 65, n), 2 * (80 - 16));
        // even, before the start: an unsigned compare sends it to N - 16 too.
        assert_eq!(adjust_g(16, 2 * -17, n), 2 * (80 - 16));
        // odd: kept for s in 2 ..= N - 20.
        assert_eq!(adjust_g(16, 2 * -14 + 1, n), -27, "s = 2 kept");
        assert_eq!(adjust_g(16, 2 * 60 + 1, n), 121, "s = 76 = N-20 kept");
        // odd at s 0 or 1: s = 2, whole pel.
        assert_eq!(adjust_g(16, 2 * -16 + 1, n), 2 * (2 - 16));
        assert_eq!(adjust_g(16, 2 * -15 + 1, n), 2 * (2 - 16));
        // odd past N - 20 or below 0: s = N - 21, whole pel.
        assert_eq!(adjust_g(16, 2 * 61 + 1, n), 2 * (75 - 16));
        assert_eq!(adjust_g(16, -2 * 17 - 1, n), 2 * (75 - 16), "s = -2");
        // m >> 1 floors: m = -1 at p0 = 2 is s = 1.
        assert_eq!(adjust_g(2, -1, n), 0);
    }

    #[test]
    fn the_flag_17_clamp_keeps_the_half_pel() {
        let n = 96;
        assert_eq!(adjust_clamp(16, -40, n), 2 * (0 - 16));
        assert_eq!(adjust_clamp(16, 2 * 70, n), 2 * (80 - 16));
        assert_eq!(adjust_clamp(16, 2 * 10, n), 20, "inside, kept");
        // odd: clamp to 2 ..= N - 19, plus the half pel.
        assert_eq!(adjust_clamp(16, -2 * 20 + 1, n), 2 * (2 - 16) + 1);
        assert_eq!(adjust_clamp(16, 2 * 70 + 1, n), 2 * (77 - 16) + 1);
        assert_eq!(adjust_clamp(16, 2 * 61 + 1, n), 123, "s = 77 kept");
        // The two rules part: odd at s = N - 19 (77): g drops to N - 21.
        assert_ne!(adjust_g(16, 2 * 61 + 1, n), adjust_clamp(16, 2 * 61 + 1, n));
        // A negative even start: g sends it to the far end, the clamp to 0.
        assert_ne!(adjust_g(0, -2, n), adjust_clamp(0, -2, n));
    }
}
