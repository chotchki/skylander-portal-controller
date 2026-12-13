//! The filters: the residual edge filter inside a RESIDUAL macroblock
//! (section 14) and the in-loop frame filters over a whole plane (15.3, 15.4).

use super::recon::clip8;
use super::tables::FILTER_B_WEIGHT;

/// Section 14's arithmetic on one position: p1, p0 on A's side (p0 next to
/// the edge), q0, q1 on B's, all read first. A side with n of 8 or more keeps
/// p0 or q0; past 3 it keeps p1 or q1.
#[inline(always)]
fn edge(p1: i32, p0: i32, q0: i32, q1: i32, na: u32, nb: u32) -> [i32; 4] {
    let step = q0 - p0;
    let d0 = (step + 2) >> 2;
    let d1 = (step + 4) >> 3;
    [
        if na <= 3 { p1 + d1 } else { p1 },
        if na < 8 { p0 + d0 } else { p0 },
        if nb < 8 { q0 - d0 } else { q0 },
        if nb <= 3 { q1 - d1 } else { q1 },
    ]
}

/// [`edge`] on four pixels, each result `clip8`-ed, in 16-bit lanes (AW.263):
/// the step is -255 to 255 and a moved value -64 to 319, so nothing wraps
/// and every result is `edge`'s. SSE2 has 16-bit max and min and a
/// saturating pack where it has no 32-bit ones, so a horizontal segment's
/// eight columns vectorise at the Windows baseline too. Horizontal segments
/// only: across a vertical edge's four taps `edge` then `clip8` measured
/// faster (AW.270).
#[inline(always)]
fn edge_px(p1: u8, p0: u8, q0: u8, q1: u8, na: u32, nb: u32) -> [u8; 4] {
    let (p1, p0, q0, q1) = (i16::from(p1), i16::from(p0), i16::from(q0), i16::from(q1));
    let step = q0 - p0;
    let d0 = (step + 2) >> 2;
    let d1 = (step + 4) >> 3;
    let px = |v: i16| v.clamp(0, 255) as u8;
    [
        px(if na <= 3 { p1 + d1 } else { p1 }),
        px(if na < 8 { p0 + d0 } else { p0 }),
        px(if nb < 8 { q0 - d0 } else { q0 }),
        px(if nb <= 3 { q1 - d1 } else { q1 }),
    ]
}

/// Section 14 on one plane of one RESIDUAL macroblock: `res` is the plane's
/// `size` by `size` residual (32 or 16), `n` and `dc` each block's AC count
/// and clamped residual DC in raster order of the macroblock's block grid.
/// Vertical edges unless `no_vert` (frame flag 14), then horizontal ones
/// unless `no_horz` (15); an edge is filtered when either side has AC or the
/// DCs differ by more than 32.
pub fn residual_edges(
    res: &mut [i32],
    size: usize,
    n: &[u32],
    dc: &[i32],
    no_vert: bool,
    no_horz: bool,
) {
    let nb = size / 8;
    let wants = |a: usize, b: usize| n[a] != 0 || n[b] != 0 || (dc[b] - dc[a]).abs() > 32;
    if !no_vert {
        for by in 0..nb {
            for bx in 1..nb {
                let (a, b) = (by * nb + bx - 1, by * nb + bx);
                if !wants(a, b) {
                    continue;
                }
                for y in 8 * by..8 * by + 8 {
                    let i = y * size + 8 * bx;
                    let o = edge(res[i - 2], res[i - 1], res[i], res[i + 1], n[a], n[b]);
                    res[i - 2..i + 2].copy_from_slice(&o);
                }
            }
        }
    }
    if !no_horz {
        for by in 1..nb {
            for bx in 0..nb {
                let (a, b) = ((by - 1) * nb + bx, by * nb + bx);
                if !wants(a, b) {
                    continue;
                }
                for x in 8 * bx..8 * bx + 8 {
                    let i = 8 * by * size + x;
                    let o = edge(
                        res[i - 2 * size],
                        res[i - size],
                        res[i],
                        res[i + size],
                        n[a],
                        n[b],
                    );
                    res[i - 2 * size] = o[0];
                    res[i - size] = o[1];
                    res[i] = o[2];
                    res[i + size] = o[3];
                }
            }
        }
    }
}

/// A plane's per-block state (section 15.2) as the frame filters read it.
pub struct BlockView<'a> {
    pub bw: usize,
    pub bh: usize,
    pub intra: &'a [bool],
    pub n: &'a [u8],
    pub dc: &'a [i32],
    /// Each block's quadrant vector, for blocks that aren't intra.
    pub vector: &'a dyn Fn(usize, usize) -> [i32; 2],
}

/// 15.3: every flat block (intra, no AC) of `plane` becomes a surface through
/// its 3 by 3 neighbourhood's DCs. `thr` is in DC units (8 times the frame
/// flags' low byte). New pixels come from DCs alone, so the order among
/// blocks doesn't matter.
pub fn smooth(plane: &mut [u8], stride: usize, b: &BlockView<'_>, thr: i32) {
    smooth_with(plane, stride, b, thr, blend_surface);
}

/// 15.3's `filter_b_weight` blend of a grid `g[row][col]` into the 8 by 8
/// block at `block[0]` with `stride`.
fn blend_surface(g: &[[i32; 3]; 3], block: &mut [u8], stride: usize) {
    let blend = |v: i32, lo: i32, hi: i32, k: usize| {
        v + ((i32::from(FILTER_B_WEIGHT[k]) * (lo - v)) >> 7)
            + ((i32::from(FILTER_B_WEIGHT[7 - k]) * (hi - v)) >> 7)
    };
    // Horizontal first; vertical first misses 4 % of pixels [byroredux:P24].
    let mut row = [[0i32; 8]; 3];
    for (r, rr) in row.iter_mut().enumerate() {
        for (k, v) in rr.iter_mut().enumerate() {
            *v = blend(g[r][1], g[r][0], g[r][2], k);
        }
    }
    for py in 0..8 {
        let line = &mut block[py * stride..][..8];
        for (k, px) in line.iter_mut().enumerate() {
            *px = clip8((blend(row[1][k], row[0][k], row[2][k], py) + 4) >> 3);
        }
    }
}

/// 15.3's choice of blocks and their grids, which revision `f` shares with
/// a surface of its own (video2f.md 7.1): for every flat block, `surface`
/// gets the 3 by 3 grid `g[row][col]` of DCs (rows above, own, below; columns
/// left, own, right) and writes the block, whose top-left pixel is the
/// slice's first byte, at `stride`.
pub fn smooth_with(
    plane: &mut [u8],
    stride: usize,
    b: &BlockView<'_>,
    thr: i32,
    mut surface: impl FnMut(&[[i32; 3]; 3], &mut [u8], usize),
) {
    let flat = |i: usize| b.intra[i] && b.n[i] == 0;
    for by in 0..b.bh {
        for bx in 0..b.bw {
            let me = by * b.bw + bx;
            if !flat(me) {
                continue;
            }
            let c = b.dc[me];
            let usable = |x: isize, y: isize| -> Option<i32> {
                if x < 0 || y < 0 || x as usize >= b.bw || y as usize >= b.bh {
                    return None;
                }
                let i = y as usize * b.bw + x as usize;
                (flat(i) && (b.dc[i] - c).abs() < thr).then_some(b.dc[i])
            };
            let (x, y) = (bx as isize, by as isize);
            let mut g = [[0i32; 3]; 3];
            g[1][1] = c;
            g[1][0] = usable(x - 1, y).unwrap_or(c);
            g[1][2] = usable(x + 1, y).unwrap_or(c);
            let own = g[1];
            for (col, &v) in own.iter().enumerate() {
                let dx = col as isize - 1;
                g[0][col] = usable(x + dx, y - 1).unwrap_or(v);
                g[2][col] = usable(x + dx, y + 1).unwrap_or(v);
            }
            surface(&g, &mut plane[8 * by * stride + 8 * bx..], stride);
        }
    }
}

/// 15.4's per-edge decision between blocks `a` and `b` (indices into the
/// block state, at grid places `pa` and `pb`): the (nA, nB) to filter with, a
/// side that must not move given 64, or `None` to leave the edge alone.
#[inline]
fn decide(
    v: &BlockView<'_>,
    a: usize,
    b: usize,
    pa: (usize, usize),
    pb: (usize, usize),
) -> Option<(u32, u32)> {
    match (v.intra[a], v.intra[b]) {
        (true, true) => {
            let (na, nb) = (u32::from(v.n[a]), u32::from(v.n[b]));
            (na != 0 || nb != 0).then_some((na, nb))
        }
        (true, false) => Some((u32::from(v.n[a]), 64)),
        (false, true) => Some((64, u32::from(v.n[b]))),
        (false, false) => {
            let (va, vb) = ((v.vector)(pa.0, pa.1), (v.vector)(pb.0, pb.1));
            ((va[0] - vb[0]).abs() >= 2 || (va[1] - vb[1]).abs() >= 2).then_some((0, 0))
        }
    }
}

/// Which edges of a plane the frame edge filter visits: `vert(bx)` for the
/// vertical edge at block column bx >= 1, `horz(by)` for the horizontal edge
/// at block row by >= 1 (the H16 limit and the edge maps already applied).
pub struct Edges<'a> {
    pub vert: Option<&'a dyn Fn(usize) -> bool>,
    pub horz: Option<&'a dyn Fn(usize) -> bool>,
}

/// 15.4 on one plane: vertical edges first over every block row, then
/// horizontal ones, section 14's arithmetic on pixels, every write `clip8`-ed.
pub fn frame_edges(plane: &mut [u8], stride: usize, b: &BlockView<'_>, edges: &Edges<'_>) {
    if let Some(on) = edges.vert {
        for bx in 1..b.bw {
            if !on(bx) {
                continue;
            }
            for by in 0..b.bh {
                let (a, bb) = (by * b.bw + bx - 1, by * b.bw + bx);
                let Some((na, nb)) = decide(b, a, bb, (bx - 1, by), (bx, by)) else {
                    continue;
                };
                for y in 8 * by..8 * by + 8 {
                    // The four pixels across the edge resliced once (AW.262),
                    // in 32-bit lanes: aarch64 and x86-64-v3 take the four
                    // taps at once that way, and `edge_px` measured slower
                    // here (AW.270).
                    let i = y * stride + 8 * bx;
                    let q = &mut plane[i - 2..i + 2];
                    let o = edge(
                        i32::from(q[0]),
                        i32::from(q[1]),
                        i32::from(q[2]),
                        i32::from(q[3]),
                        na,
                        nb,
                    );
                    for (d, v) in q.iter_mut().zip(o) {
                        *d = clip8(v);
                    }
                }
            }
        }
    }
    if let Some(on) = edges.horz {
        for by in 1..b.bh {
            if !on(by) {
                continue;
            }
            // The edge's four rows (p1, p0 above it, q0, q1 below) carved
            // apart once a block row (AW.262), so a segment's eight columns
            // read and write disjoint slices with no bounds check between.
            let (above, below) = plane.split_at_mut(8 * by * stride);
            let (above, p0_row) = above.split_at_mut((8 * by - 1) * stride);
            let p1_row = &mut above[(8 * by - 2) * stride..];
            let (q0_row, q1_row) = below.split_at_mut(stride);
            for bx in 0..b.bw {
                let (a, bb) = ((by - 1) * b.bw + bx, by * b.bw + bx);
                let Some((na, nb)) = decide(b, a, bb, (bx, by - 1), (bx, by)) else {
                    continue;
                };
                let x = 8 * bx;
                let [p1, p0, q0, q1] = [&mut *p1_row, &mut *p0_row, &mut *q0_row, &mut *q1_row]
                    .map(|row| row[x..].first_chunk_mut::<8>().expect("a whole block"));
                // Read into values, filtered there, written back whole
                // (AW.263): no store can reach a later read, so LLVM needs
                // no overlap check to take the eight columns at once.
                let (a, b, c, d) = (*p1, *p0, *q0, *q1);
                let mut out = [[0u8; 8]; 4];
                for k in 0..8 {
                    let o = edge_px(a[k], b[k], c[k], d[k], na, nb);
                    for (row, v) in out.iter_mut().zip(o) {
                        row[k] = v;
                    }
                }
                [*p1, *p0, *q0, *q1] = out;
            }
        }
    }
}

/// [`frame_edges`] as it was before AW.262, every tap indexed in the whole
/// plane: the oracle the resliced rows are held to.
#[cfg(test)]
pub fn frame_edges_by_index(plane: &mut [u8], stride: usize, b: &BlockView<'_>, edges: &Edges<'_>) {
    if let Some(on) = edges.vert {
        for bx in 1..b.bw {
            if !on(bx) {
                continue;
            }
            for by in 0..b.bh {
                let (a, bb) = (by * b.bw + bx - 1, by * b.bw + bx);
                let Some((na, nb)) = decide(b, a, bb, (bx - 1, by), (bx, by)) else {
                    continue;
                };
                for y in 8 * by..8 * by + 8 {
                    let i = y * stride + 8 * bx;
                    let px = |k: usize| i32::from(plane[k]);
                    let o = edge(px(i - 2), px(i - 1), px(i), px(i + 1), na, nb);
                    for (k, v) in o.into_iter().enumerate() {
                        plane[i - 2 + k] = clip8(v);
                    }
                }
            }
        }
    }
    if let Some(on) = edges.horz {
        for by in 1..b.bh {
            if !on(by) {
                continue;
            }
            for bx in 0..b.bw {
                let (a, bb) = ((by - 1) * b.bw + bx, by * b.bw + bx);
                let Some((na, nb)) = decide(b, a, bb, (bx, by - 1), (bx, by)) else {
                    continue;
                };
                for x in 8 * bx..8 * bx + 8 {
                    let i = 8 * by * stride + x;
                    let px = |k: usize| i32::from(plane[k]);
                    let o = edge(
                        px(i - 2 * stride),
                        px(i - stride),
                        px(i),
                        px(i + stride),
                        na,
                        nb,
                    );
                    plane[i - 2 * stride] = clip8(o[0]);
                    plane[i - stride] = clip8(o[1]);
                    plane[i] = clip8(o[2]);
                    plane[i + stride] = clip8(o[3]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SplitMix64, for the oracle tests.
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

    /// AW.262: the frame edge filter by resliced rows equals the indexed one
    /// it replaced, over 20,000 random planes (each a whole grid of 8 by 8
    /// blocks, 1 to 12 across and down, every edge-on pattern, intra and
    /// motion blocks mixed with AC counts on both sides of 3 and 8 and
    /// vectors near the decision's 2, pixels random or at both extremes),
    /// so well over a million edge segments.
    #[test]
    fn the_frame_edges_by_rows_equal_the_indexed_ones() {
        let mut rng = Rng(0x0262_ed9e);
        let mut segments = 0u64;
        for case in 0..20_000u32 {
            let (bw, bh) = (1 + rng.below(12) as usize, 1 + rng.below(12) as usize);
            let stride = 8 * bw + 8 * rng.below(2) as usize;
            let rows = 8 * bh;
            let plane: Vec<u8> = match case % 4 {
                0 => vec![if case % 8 == 0 { 0 } else { 255 }; stride * rows],
                1 => (0..stride * rows)
                    .map(|i| {
                        if (i / 8 + i / stride).is_multiple_of(2) {
                            0
                        } else {
                            255
                        }
                    })
                    .collect(),
                _ => (0..stride * rows).map(|_| rng.next() as u8).collect(),
            };
            let n_blocks = bw * bh;
            let intra: Vec<bool> = (0..n_blocks).map(|_| rng.below(2) == 0).collect();
            let n: Vec<u8> = (0..n_blocks)
                .map(|_| [0, 0, 1, 3, 4, 7, 8, 64][rng.below(8) as usize])
                .collect();
            let dc: Vec<i32> = (0..n_blocks).map(|_| rng.below(2048) as i32).collect();
            let qvec: Vec<[i32; 2]> = (0..n_blocks)
                .map(|_| [rng.below(5) as i32 - 2, rng.below(5) as i32 - 2])
                .collect();
            let vector = |x: usize, y: usize| qvec[y * bw + x];
            let view = BlockView {
                bw,
                bh,
                intra: &intra,
                n: &n,
                dc: &dc,
                vector: &vector,
            };
            let (v_on, h_on) = (rng.next(), rng.next());
            let vert = |bx: usize| v_on >> (bx % 64) & 1 == 1 || case % 3 == 0;
            let horz = |by: usize| h_on >> (by % 64) & 1 == 1 || case % 3 == 0;
            let edges = Edges {
                vert: (case % 5 != 1).then_some(&vert as &dyn Fn(usize) -> bool),
                horz: (case % 5 != 2).then_some(&horz as &dyn Fn(usize) -> bool),
            };
            let (mut got, mut want) = (plane.clone(), plane);
            frame_edges(&mut got, stride, &view, &edges);
            frame_edges_by_index(&mut want, stride, &view, &edges);
            assert_eq!(got, want, "case {case}: {bw}x{bh} blocks, stride {stride}");
            segments += (2 * n_blocks) as u64;
        }
        assert!(segments > 1_000_000, "{segments}");
    }

    /// AW.263, widened at AW.270: the 16-bit pixel form equals `edge` then
    /// `clip8` on every input. An output should read three pixels and one
    /// side's count (p1, p0, q0 and nA; q1, p0, q0 and nB), so p1 = x and q1
    /// = 255 - x over every (p0, q0, x), with nA and nB each over counts on
    /// both sides of both thresholds (3 and 8) and the 64 a side that must
    /// not move gets, every pair of them, hands each output every input it
    /// reads; and since the two sides' pixels and counts differ, an output
    /// that reads the other side's shows too.
    #[test]
    fn the_pixel_edge_equals_the_edge_then_clip8_everywhere() {
        let counts = [0u32, 1, 3, 4, 7, 8, 9, 64];
        for na in counts {
            for nb in counts {
                for p0 in 0..=255u8 {
                    for q0 in 0..=255u8 {
                        for x in 0..=255u8 {
                            let q1 = 255 - x;
                            let want = edge(
                                i32::from(x),
                                i32::from(p0),
                                i32::from(q0),
                                i32::from(q1),
                                na,
                                nb,
                            )
                            .map(clip8);
                            assert_eq!(
                                edge_px(x, p0, q0, q1, na, nb),
                                want,
                                "{x} {p0} {q0} {q1} n {na} {nb}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_edge_arithmetic_and_its_strength_thresholds() {
        // step = 40: d0 = 42 >> 2 = 10, d1 = 44 >> 3 = 5.
        assert_eq!(edge(0, 0, 40, 40, 0, 0), [5, 10, 30, 35]);
        assert_eq!(
            edge(0, 0, 40, 40, 3, 3),
            [5, 10, 30, 35],
            "3 still moves p1"
        );
        assert_eq!(
            edge(0, 0, 40, 40, 4, 4),
            [0, 10, 30, 40],
            "4 keeps p1 and q1"
        );
        assert_eq!(edge(0, 0, 40, 40, 7, 8), [0, 10, 40, 40], "8 keeps q0");
        assert_eq!(edge(0, 0, 40, 40, 64, 0), [0, 0, 30, 35]);
        // Negative steps round toward minus infinity: step -5: d0 = -3 >> 2 =
        // -1, d1 = -1 >> 3 = -1.
        assert_eq!(edge(9, 9, 4, 4, 0, 0), [8, 8, 5, 5]);
        // d0's + 2 shows only at steps 2 and 1 mod 4: 42 gives d0 = 44 >> 2 =
        // 11 (+ 1 would give 10), 41 gives 43 >> 2 = 10 (+ 3, 11); d1 = 5.
        assert_eq!(edge(0, 0, 42, 42, 0, 0), [5, 11, 31, 37]);
        assert_eq!(edge(0, 0, 41, 41, 0, 0), [5, 10, 31, 36]);
    }

    /// Two blocks side by side in a 16 by 16 residual (2 by 2 blocks).
    fn grid(left: i32, right: i32) -> Vec<i32> {
        let mut r = vec![0; 256];
        for y in 0..16 {
            for x in 0..16 {
                r[y * 16 + x] = if x < 8 { left } else { right };
            }
        }
        r
    }

    #[test]
    fn the_residual_filter_runs_on_ac_or_a_dc_step_over_32() {
        // DCs differ by 33 with no AC: filtered. Values are residuals, so a
        // step of 64 moves p0 by (64+2)>>2 = 16.
        let mut r = grid(0, 64);
        residual_edges(&mut r, 16, &[0, 0, 0, 0], &[0, 33, 0, 33], false, true);
        assert_eq!(&r[4..12], &[0, 0, 8, 16, 48, 56, 64, 64]);
        // By exactly 32: left alone.
        let mut r = grid(0, 64);
        residual_edges(&mut r, 16, &[0, 0, 0, 0], &[0, 32, 0, 32], false, true);
        assert_eq!(r, grid(0, 64));
        // AC on one side only: filtered, with that side's strength.
        let mut r = grid(0, 64);
        residual_edges(&mut r, 16, &[0, 5, 0, 0], &[0, 0, 0, 0], false, true);
        assert_eq!(&r[4..12], &[0, 0, 8, 16, 48, 64, 64, 64]);
        // Flag 14 turns the vertical edges off.
        let mut r = grid(0, 64);
        residual_edges(&mut r, 16, &[0, 5, 0, 0], &[0, 0, 0, 0], true, true);
        assert_eq!(r, grid(0, 64));
        // No clamping: residuals pass 255 and below 0.
        let mut r = grid(-300, 300);
        residual_edges(&mut r, 16, &[0, 0, 0, 0], &[0, 99, 0, 99], false, true);
        assert_eq!(&r[4..12], &[-300, -300, -225, -150, 150, 225, 300, 300]);
    }

    #[test]
    fn the_residual_filter_runs_vertical_edges_then_horizontal_ones() {
        // A 2 by 2 grid with only the bottom-right block raised: the
        // horizontal pass reads what the vertical pass wrote.
        let mut r = vec![0; 256];
        for y in 8..16 {
            for x in 8..16 {
                r[y * 16 + x] = 80;
            }
        }
        let n = [0, 0, 0, 0];
        let dc = [0, 0, 0, 99];
        residual_edges(&mut r, 16, &n, &dc, false, false);
        // Vertical edge in the bottom row moved columns 6..9 of rows 8..15.
        // Then the horizontal edge between blocks 1 and 3 (columns 8..15)
        // sees column 8 at 60 below and 0 above: step 60, d0 15, d1 8.
        assert_eq!(r[6 * 16 + 8], 8, "p1 above the edge, column 8");
        assert_eq!(r[7 * 16 + 8], 15);
        assert_eq!(r[8 * 16 + 8], 60 - 15);
        assert_eq!(r[9 * 16 + 8], 60 - 8, "q1 below the edge, column 8");
        // Columns 0..7 of the bottom-left block: their horizontal edge (blocks
        // 0 and 2, DCs 0 and 0, no AC) is not filtered, so column 7 keeps the
        // vertical pass's 20.
        assert_eq!(r[8 * 16 + 7], 20);
        assert_eq!(r[7 * 16 + 7], 0);
    }

    fn view<'a>(
        bw: usize,
        bh: usize,
        intra: &'a [bool],
        n: &'a [u8],
        dc: &'a [i32],
        vector: &'a dyn Fn(usize, usize) -> [i32; 2],
    ) -> BlockView<'a> {
        BlockView {
            bw,
            bh,
            intra,
            n,
            dc,
            vector,
        }
    }

    fn flat_plane(bw: usize, bh: usize, dcs: &[i32]) -> Vec<u8> {
        let mut p = vec![0u8; bw * 8 * bh * 8];
        for by in 0..bh {
            for bx in 0..bw {
                let v = clip8((8 * dcs[by * bw + bx] + 32) >> 6);
                for y in 0..8 {
                    for x in 0..8 {
                        p[(8 * by + y) * bw * 8 + 8 * bx + x] = v;
                    }
                }
            }
        }
        p
    }

    #[test]
    fn the_smoother_blends_usable_neighbours_and_skips_others() {
        // 3 by 3 flat blocks; the centre at 1024 (128), its right at 1024 + 64
        // (136): usable under thr 192 (24 levels), not under thr 64.
        let dc = [1024, 1024, 1024, 1024, 1024, 1088, 1024, 1024, 1024];
        let intra = [true; 9];
        let n = [0u8; 9];
        let vz = |_: usize, _: usize| [0, 0];
        let v = view(3, 3, &intra, &n, &dc, &vz);
        let mut p = flat_plane(3, 3, &dc);
        smooth(&mut p, 24, &v, 192);
        // Centre block, row 4: the right neighbour pulls the right half up.
        let row: Vec<u8> = p[(8 + 4) * 24 + 8..(8 + 4) * 24 + 16].to_vec();
        // By hand: g[1] = (1024, 1024, 1088); blend(1024, 1024, 1088, x) =
        // 1024 + (W[7-x] * 64 >> 7): x = 0..7 -> W[7..0] = 0,1,4,8,14,24,36,52
        // -> 1024, 1024, 1026, 1028, 1031, 1036, 1042, 1050. Rows above and
        // below take the centre row's values (their own DCs are 1024 with
        // right 1024 at column 2: usable, so they blend to 1024... the corner
        // (2, 0) is 1024 and usable). Vertical at y = 4 with W[4] = 8, W[3] =
        // 14 on rows 1024: v + (8 * (1024 - v) >> 7) + (14 * (1024 - v) >> 7).
        let h = [1024, 1024, 1026, 1028, 1031, 1036, 1042, 1050];
        let want: Vec<u8> = h
            .iter()
            .map(|&v: &i32| {
                let blended = v + ((8 * (1024 - v)) >> 7) + ((14 * (1024 - v)) >> 7);
                clip8((blended + 4) >> 3)
            })
            .collect();
        assert_eq!(row, want);
        // Row 7 takes W[0] = 52 of the row below: its DCs (1024) pull the
        // last row down, so a smoother that ignored the row below shows here.
        let last: Vec<u8> = p[(8 + 7) * 24 + 8..(8 + 7) * 24 + 16].to_vec();
        let want: Vec<u8> = h
            .iter()
            .map(|&v: &i32| clip8((v + ((52 * (1024 - v)) >> 7) + 4) >> 3))
            .collect();
        assert_eq!(last, want);
        assert_eq!(last[7], 130);
        // Under thr 64 the right neighbour (64 apart) isn't usable: flat.
        let mut p = flat_plane(3, 3, &dc);
        smooth(&mut p, 24, &v, 64);
        assert!(
            p[(8 + 4) * 24 + 8..(8 + 4) * 24 + 16]
                .iter()
                .all(|&x| x == 128)
        );
    }

    #[test]
    fn the_smoother_leaves_blocks_with_ac_and_non_intra_neighbours_alone() {
        // Block 3, not intra, at a DC under the threshold from block 2's and
        // its pixels at 200, where no flat surface through these DCs lands:
        // smoothed, or used as block 2's neighbour, it would show.
        let dc = [1024, 2047, 1024, 1088];
        let intra = [true, true, true, false];
        let n = [0u8, 3, 0, 0];
        let vz = |_: usize, _: usize| [0, 0];
        let v = view(2, 2, &intra, &n, &dc, &vz);
        let mut p = flat_plane(2, 2, &dc);
        for y in 8..16 {
            p[y * 16 + 8..y * 16 + 16].fill(200);
        }
        let before = p.clone();
        smooth(&mut p, 16, &v, 8 * 255);
        // Block 1 has AC: not flat, untouched; its DC 2047 isn't usable by
        // block 0. Block 3 isn't intra: untouched and not usable. Blocks 0 and
        // 2 are flat at the same DC: smoothing them changes nothing.
        assert_eq!(p, before);
    }

    #[test]
    fn frame_edges_decide_by_intra_ac_and_vectors() {
        // Two blocks across, left at 100, right at 140 (step 40).
        let mk = || {
            let mut p = vec![0u8; 16 * 8];
            for y in 0..8 {
                for x in 0..16 {
                    p[y * 16 + x] = if x < 8 { 100 } else { 140 };
                }
            }
            p
        };
        let all = |_: usize| true;
        let edges = Edges {
            vert: Some(&all),
            horz: None,
        };
        let dc = [0, 0];
        let row = |p: &[u8]| p[4..12].to_vec();
        // Both intra, no AC: skipped.
        let vz = |_: usize, _: usize| [0, 0];
        let mut p = mk();
        frame_edges(
            &mut p,
            16,
            &view(2, 1, &[true, true], &[0, 0], &dc, &vz),
            &edges,
        );
        assert_eq!(p, mk());
        // Both intra, AC on the right (n 4): p1, p0 move, q0 moves, q1 doesn't.
        let mut p = mk();
        frame_edges(
            &mut p,
            16,
            &view(2, 1, &[true, true], &[0, 4], &dc, &vz),
            &edges,
        );
        assert_eq!(row(&p), vec![100, 100, 105, 110, 130, 140, 140, 140]);
        // One intra (left, n 0): the other side doesn't move.
        let mut p = mk();
        frame_edges(
            &mut p,
            16,
            &view(2, 1, &[true, false], &[0, 0], &dc, &vz),
            &edges,
        );
        assert_eq!(row(&p), vec![100, 100, 105, 110, 140, 140, 140, 140]);
        // One intra with n 4, on each side: the intra side filters with its
        // own n (p0 or q0 moves, p1 or q1 doesn't); the other side, n 0, stays.
        for (intra, n, want) in [
            (
                [true, false],
                [4, 0],
                [100, 100, 100, 110, 140, 140, 140, 140],
            ),
            (
                [false, true],
                [0, 4],
                [100, 100, 100, 100, 130, 140, 140, 140],
            ),
        ] {
            let mut p = mk();
            frame_edges(&mut p, 16, &view(2, 1, &intra, &n, &dc, &vz), &edges);
            assert_eq!(row(&p), want, "intra {intra:?}");
        }
        // Neither intra: vectors 1 apart are left alone, 2 apart filtered at
        // full strength.
        let v1 = |x: usize, _: usize| [x as i32, 0];
        let mut p = mk();
        frame_edges(
            &mut p,
            16,
            &view(2, 1, &[false, false], &[0, 0], &dc, &v1),
            &edges,
        );
        assert_eq!(p, mk());
        let v2b = |x: usize, _: usize| [0, 2 * x as i32];
        let mut p = mk();
        frame_edges(
            &mut p,
            16,
            &view(2, 1, &[false, false], &[0, 0], &dc, &v2b),
            &edges,
        );
        assert_eq!(row(&p), vec![100, 100, 105, 110, 130, 135, 140, 140]);
        // An edge switched off is left alone.
        let none = |_: usize| false;
        let off = Edges {
            vert: Some(&none),
            horz: None,
        };
        let mut p = mk();
        frame_edges(
            &mut p,
            16,
            &view(2, 1, &[true, true], &[0, 4], &dc, &vz),
            &off,
        );
        assert_eq!(p, mk());
    }

    #[test]
    fn frame_edges_clip_and_run_vertical_before_horizontal() {
        // p1 high beside a low p0: p1 + d1 = 250 + 32 overshoots and clips.
        let mut p = vec![255u8; 16 * 8];
        for y in 0..8 {
            p[y * 16..y * 16 + 8].copy_from_slice(&[0, 0, 0, 0, 0, 0, 250, 0]);
        }
        let vz = |_: usize, _: usize| [0, 0];
        let all = |_: usize| true;
        let v = view(2, 1, &[true, true], &[1, 1], &[0, 0], &vz);
        frame_edges(
            &mut p,
            16,
            &v,
            &Edges {
                vert: Some(&all),
                horz: None,
            },
        );
        assert_eq!(&p[6..10], &[255, 64, 191, 223]);
        // Top-left block 0 (the only one with AC, so only its two edges filter),
        // the rest 255: where those edges meet, the corner shows which pass ran first.
        let intra = [true; 4];
        let dc = [0; 4];
        let n = [1u8, 0, 0, 0];
        let v = view(2, 2, &intra, &n, &dc, &vz);
        let mut p = vec![255u8; 16 * 16];
        for y in 0..8 {
            for x in 0..8 {
                p[y * 16 + x] = 0;
            }
        }
        frame_edges(
            &mut p,
            16,
            &v,
            &Edges {
                vert: Some(&all),
                horz: Some(&all),
            },
        );
        // Row 0 after the vertical pass: columns 6..9 = 32, 64, 191, 223.
        // The horizontal pass at column 6 then sees 32 above (row 7) and 255
        // below (row 8): step 223, d0 56, d1 28: row 7 col 6 = 32 + 56 = 88.
        assert_eq!(&p[0..10], &[0, 0, 0, 0, 0, 0, 32, 64, 191, 223]);
        assert_eq!(p[7 * 16 + 6], 32 + 56);
        assert_eq!(p[8 * 16 + 6], 255 - 56, "horizontal first reads 0: 191");
        // Column 8 keeps the vertical pass's q0 (the edge below it is off);
        // row 8's column 7 is the horizontal pass's q0 off 255: step 192.
        assert_eq!(p[7 * 16 + 8], 191, "horizontal first: 207");
        assert_eq!(p[8 * 16 + 7], 255 - 48, "horizontal first: 191");
    }

    /// 15.4's clip on the horizontal pass's outer pixels: one column of two
    /// blocks with the edge at row 8 (rows 6..9 are p1, p0, q0, q1), n 1 both
    /// sides. A step of +-255 gives d0 +-64 and d1 +-32, so p1 + d1 and q1 - d1
    /// reach -27 and 282. p0 + d0 and q0 - d0 stay between p0 and q0, so their
    /// clips never act.
    #[test]
    fn horizontal_frame_edges_clip_p1_and_q1_both_ways() {
        let mut p = vec![128u8; 8 * 16];
        let cols: [[u8; 4]; 4] = [
            [250, 0, 255, 255],
            [5, 255, 0, 0],
            [0, 0, 255, 5],
            [255, 255, 0, 250],
        ];
        for (x, c) in cols.iter().enumerate() {
            for (r, &v) in c.iter().enumerate() {
                p[(6 + r) * 8 + x] = v;
            }
        }
        let vz = |_: usize, _: usize| [0, 0];
        let all = |_: usize| true;
        let v = view(1, 2, &[true, true], &[1, 1], &[0, 0], &vz);
        frame_edges(
            &mut p,
            8,
            &v,
            &Edges {
                vert: Some(&all),
                horz: Some(&all),
            },
        );
        let col = |x: usize| [p[6 * 8 + x], p[7 * 8 + x], p[8 * 8 + x], p[9 * 8 + x]];
        assert_eq!(col(0), [255, 64, 191, 223], "p1 282 clips to 255");
        assert_eq!(col(1), [0, 191, 64, 32], "p1 -27 clips to 0");
        assert_eq!(col(2), [32, 64, 191, 0], "q1 -27 clips to 0");
        assert_eq!(col(3), [223, 191, 64, 255], "q1 282 clips to 255");
        assert!(p[..6 * 8].iter().chain(&p[10 * 8..]).all(|&v| v == 128));
        assert!((4..8).all(|x| col(x) == [128; 4]));
    }

    /// 15.3 on one row of flat blocks 960, 1024, 1040 under thr 192: both
    /// sides usable, and the rows above and below lie outside the plane, so
    /// each of their entries takes the own row's value in its column (not
    /// c), the vertical blend changes nothing and every row of the centre
    /// block is clip8((blend(1024, 960, 1040, x) + 4) >> 3). Column 6: (1 *
    /// -64) >> 7 = -1 and (36 * 16) >> 7 = 4 give 1027, 128; one floor over
    /// the sum (512 >> 7 = 4) would give 129. A fallback to c moves rows 0
    /// and 7 (column 0's 125 to 126).
    #[test]
    fn the_smoother_floors_each_product_and_falls_back_to_the_own_row() {
        let dc = [960, 1024, 1040];
        let intra = [true; 3];
        let n = [0u8; 3];
        let vz = |_: usize, _: usize| [0, 0];
        let v = view(3, 1, &intra, &n, &dc, &vz);
        let mut p = flat_plane(3, 1, &dc);
        smooth(&mut p, 24, &v, 192);
        let want = [125u8, 126, 127, 127, 128, 128, 128, 129];
        for py in 0..8 {
            assert_eq!(&p[py * 24 + 8..py * 24 + 16], &want, "row {py}");
        }
    }

    /// The smoother's output is clip8-ed (15.3): a lone flat block at DC
    /// 2047 blends to 2047 everywhere, and (2047 + 4) >> 3 = 256.
    #[test]
    fn the_smoother_clips_its_output() {
        let vz = |_: usize, _: usize| [0, 0];
        let v = view(1, 1, &[true], &[0], &[2047], &vz);
        let mut p = vec![0u8; 64];
        smooth(&mut p, 8, &v, 8);
        assert!(p.iter().all(|&x| x == 255), "{p:?}");
    }
}
