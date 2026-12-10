//! A decoded frame to RGBA for a player (openspec AW.17, design decision 10):
//! BT.601 in the range the header's video flag `0x10` gives, chroma upsampled
//! bilinearly with RAD's siting, no dither, one rounding at the end.
//!
//! What the range flag means and where the chroma samples sit are measured
//! ([colour.md](../../../../docs/native/bink/colour.md), Which range and
//! Chroma upsampling). The matrix is NOT measured: it is the standard BT.601
//! matrix of each range, since colour.md describes what RAD's converter does
//! and RAD's arithmetic (its dither and per-term rounding) is a converter's,
//! not what a player should draw with. That arithmetic, exact, is the judge's
//! ruler in [`rad`] (behind the `harness` feature).

use crate::container::Header;
use crate::frame::{Frame, Plane};

#[cfg(any(test, feature = "harness"))]
pub mod rad;

/// Header video flag `0x10` (bytes 36-39): set means full range, clear means
/// limited (colour.md, Which range).
pub const FULL_RANGE_FLAG: u32 = 0x10;

/// Which values of Y, Cb and Cr span black to white.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Range {
    /// Y from 16 to 235 and chroma from 16 to 240 (every Bink 1 file, `KB2f`
    /// with the flag clear).
    Limited,
    /// Every value, 0 to 255 (every `KB2g` and `KB2i` file).
    Full,
}

impl Range {
    pub fn from_video_flags(flags: u32) -> Range {
        if flags & FULL_RANGE_FLAG != 0 {
            Range::Full
        } else {
            Range::Limited
        }
    }

    /// One range for the whole movie: the flag lives in the header, so no
    /// frame can change it.
    pub fn of(header: &Header) -> Range {
        Range::from_video_flags(header.video_flags())
    }
}

/// Bytes [`to_rgba`] writes for `frame`: 4 a pixel, rows packed.
pub fn rgba_len(frame: &Frame) -> usize {
    frame.width() * frame.height() * 4
}

/// The size colour.md gives a chroma plane: half the picture, rounded up.
pub(crate) fn chroma_size(frame: &Frame) -> (usize, usize) {
    (frame.width().div_ceil(2), frame.height().div_ceil(2))
}

/// # Panics
/// When a chroma plane isn't [`chroma_size`]: the crate's decoders make the
/// frame, so that is a decoder bug.
pub(crate) fn check_chroma(frame: &Frame) -> (usize, usize) {
    let (cw, ch) = chroma_size(frame);
    for p in [frame.u(), frame.v()] {
        assert!(
            (p.width(), p.height()) == (cw, ch),
            "a {}x{} picture with a {}x{} chroma plane, not {cw}x{ch}",
            frame.width(),
            frame.height(),
            p.width(),
            p.height()
        );
    }
    (cw, ch)
}

/// The two chroma rows output row `y` reads: its own (`y >> 1`) and the
/// neighbour on its side, the edge row repeated past either edge
/// (colour.md, Chroma upsampling: `cy` and `cy'`).
pub(crate) fn chroma_rows(y: usize, ch: usize) -> (usize, usize) {
    let cy = y >> 1;
    let near = if y & 1 == 0 {
        cy.saturating_sub(1)
    } else {
        (cy + 1).min(ch - 1)
    };
    (cy, near)
}

// The standard BT.601 matrix (Kr 0.299, Kb 0.114), each coefficient times
// 2^16 rounded to the nearest. Full range: R = Y + 1.402 Cr, G = Y - 0.344136
// Cb - 0.714136 Cr, B = Y + 1.772 Cb. Limited range scales Y by 255/219 and
// the chroma terms by 255/224. Not measured: colour.md's constants are RAD's.
const FULL_RV: i32 = 91_881;
const FULL_GU: i32 = 22_553;
const FULL_GV: i32 = 46_802;
const FULL_BU: i32 = 116_130;
const LIMITED_Y: i32 = 76_309;
const LIMITED_RV: i32 = 104_597;
const LIMITED_GU: i32 = 25_675;
const LIMITED_GV: i32 = 53_279;
const LIMITED_BU: i32 = 132_201;

/// Chroma's zero, in sixteenths: 128 times the 9/3/3/1 weights' sum.
const CENTRE16: i32 = 2048;
/// Sums are in units of 2^-20 of an output step: coefficients at 2^-16 times
/// chroma at 2^-4.
const SHIFT: u32 = 20;
const HALF: i32 = 1 << (SHIFT - 1);

/// Chroma columns upsampled in one pass: two output pixels each, so a pass
/// covers 512 pixels with its buffers on the stack.
const PASS: usize = 256;

fn to_byte(v: i32) -> u8 {
    ((v + HALF) >> SHIFT).clamp(0, 255) as u8
}

/// Converts `frame` to RGBA8 in `out` (row by row from the top-left, alpha
/// 255), allocating nothing.
///
/// The arithmetic, exactly (integers; `>>` is an arithmetic shift, a floor):
///
/// ```text
/// u16, v16 = 9*C[cy][cx] + 3*C[cy][cx'] + 3*C[cy'][cx] + C[cy'][cx']
///            colour.md's chroma upsampling, edges replicated, kept at 1/16
/// cb = u16 - 2048,  cr = v16 - 2048                    (Cb - 128, Cr - 128 in 1/16)
///
/// full:     y20 = Y << 20
///           R = y20 + 91881*cr        G = y20 - 22553*cb - 46802*cr
///           B = y20 + 116130*cb
/// limited:  y20 = 76309 * 16 * (Y - 16)
///           R = y20 + 104597*cr       G = y20 - 25675*cb - 53279*cr
///           B = y20 + 132201*cb
///
/// each channel = clamp((sum + 2^19) >> 20, 0, 255)
/// ```
///
/// Units: a coefficient is over 2^16 and chroma is in sixteenths, so each sum
/// is in 2^-20 of an output step and is rounded to the nearest step once, at
/// the end (a half rounds up). No sum passes 2^30. The coefficients are the
/// standard BT.601 matrix of each range rounded to 1/65536, NOT a measured
/// rule: colour.md measures the range flag and the chroma siting, and its
/// matrix is RAD's converter's (openspec AW.110 asks the page to own this
/// one). Against RAD's own frames it sits within 2 levels on every channel,
/// with RAD's R and B about a level lower on average (AW.17's note).
///
/// # Panics
/// When `out` isn't [`rgba_len`] bytes, or a chroma plane isn't half the
/// picture rounded up.
pub fn to_rgba(frame: &Frame, range: Range, out: &mut [u8]) {
    let (w, h) = (frame.width(), frame.height());
    assert_eq!(
        out.len(),
        rgba_len(frame),
        "an RGBA buffer of {} bytes for a {w}x{h} picture",
        out.len()
    );
    // No columns, no row to chunk. A picture without rows needs no guard: its
    // buffer is empty, so the row loop never runs.
    if w == 0 {
        return;
    }
    let (cw, ch) = check_chroma(frame);
    let mut u16s = [0i32; 2 * PASS];
    let mut v16s = [0i32; 2 * PASS];
    for (y, row) in out.chunks_exact_mut(w * 4).enumerate() {
        let (cy, near) = chroma_rows(y, ch);
        let luma = frame.y().row(y);
        let mut c0 = 0;
        while c0 < cw {
            let c1 = (c0 + PASS).min(cw);
            let x0 = 2 * c0;
            let n = (2 * c1).min(w) - x0;
            upsample_pass(frame.u(), cy, near, c0, c1, &mut u16s[..n]);
            upsample_pass(frame.v(), cy, near, c0, c1, &mut v16s[..n]);
            let ys = &luma[x0..x0 + n];
            let px = &mut row[4 * x0..4 * (x0 + n)];
            match range {
                Range::Full => full_pass(ys, &u16s[..n], &v16s[..n], px),
                Range::Limited => limited_pass(ys, &u16s[..n], &v16s[..n], px),
            }
            c0 = c1;
        }
    }
}

/// Chroma columns `c0..c1` of rows `cy` and `near` to the sixteenths of the
/// output pixels they cover (`out.len()` of them from `2 * c0`): a vertical
/// 3:1 blend, then a horizontal 3:1 blend with the neighbour on each pixel's
/// side, which together are the 9/3/3/1 weights.
fn upsample_pass(plane: &Plane, cy: usize, near: usize, c0: usize, c1: usize, out: &mut [i32]) {
    let (own, other) = (plane.row(cy), plane.row(near));
    let column = |c: usize| 3 * i32::from(own[c]) + i32::from(other[c]);
    // The pass's blended columns with one more on each side, the edge column
    // repeated past an edge, so each output pixel reads a window of three.
    let n = c1 - c0;
    let mut cols = [0i32; PASS + 2];
    cols[0] = column(c0.saturating_sub(1));
    for ((d, &a), &b) in cols[1..=n].iter_mut().zip(&own[c0..c1]).zip(&other[c0..c1]) {
        *d = 3 * i32::from(a) + i32::from(b);
    }
    cols[n + 1] = column(c1.min(plane.width() - 1));
    let (pairs, odd) = out.as_chunks_mut::<2>();
    for (p, w) in pairs.iter_mut().zip(cols.windows(3)) {
        *p = [3 * w[1] + w[0], 3 * w[1] + w[2]];
    }
    // An odd picture's last pixel is the left half of its pair.
    if let [last] = odd {
        let k = pairs.len();
        *last = 3 * cols[k + 1] + cols[k];
    }
}

fn full_pass(ys: &[u8], us: &[i32], vs: &[i32], out: &mut [u8]) {
    for (((&y, &u), &v), px) in ys.iter().zip(us).zip(vs).zip(out.as_chunks_mut::<4>().0) {
        let (cb, cr) = (u - CENTRE16, v - CENTRE16);
        let y20 = i32::from(y) << SHIFT;
        px[0] = to_byte(y20 + FULL_RV * cr);
        px[1] = to_byte(y20 - FULL_GU * cb - FULL_GV * cr);
        px[2] = to_byte(y20 + FULL_BU * cb);
        px[3] = 255;
    }
}

fn limited_pass(ys: &[u8], us: &[i32], vs: &[i32], out: &mut [u8]) {
    for (((&y, &u), &v), px) in ys.iter().zip(us).zip(vs).zip(out.as_chunks_mut::<4>().0) {
        let (cb, cr) = (u - CENTRE16, v - CENTRE16);
        let y20 = LIMITED_Y * 16 * (i32::from(y) - 16);
        px[0] = to_byte(y20 + LIMITED_RV * cr);
        px[1] = to_byte(y20 - LIMITED_GU * cb - LIMITED_GV * cr);
        px[2] = to_byte(y20 + LIMITED_BU * cb);
        px[3] = 255;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::fixtures::{FrameSpec, Movie};
    use crate::{Family, Header};

    /// A `w` by `h` frame: luma from `luma(x, y)`, chroma from `u(cx, cy)` and
    /// `v(cx, cy)`, in buffers with padding filled with 0xee.
    pub(crate) fn frame(
        w: usize,
        h: usize,
        luma: impl Fn(usize, usize) -> u8,
        u: impl Fn(usize, usize) -> u8,
        v: impl Fn(usize, usize) -> u8,
    ) -> Frame {
        let fill = |w: usize, h: usize, f: &dyn Fn(usize, usize) -> u8| {
            let mut p = Plane::padded(w, h, w + 5, h + 2);
            p.data_mut().fill(0xee);
            for y in 0..h {
                for (x, s) in p.row_mut(y).iter_mut().enumerate() {
                    *s = f(x, y);
                }
            }
            p
        };
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        Frame::new(fill(w, h, &luma), fill(cw, ch, &u), fill(cw, ch, &v))
    }

    /// Four chroma samples whose 9/3/3/1 sum is `c16` (0 to 4080).
    pub(crate) fn quad(c16: i32) -> [u8; 4] {
        assert!((0..=4080).contains(&c16), "{c16}");
        let q = ((c16 - 255).max(0) + 14) / 15;
        let d = c16 - 15 * q;
        [q as u8, q as u8, q as u8, d as u8]
    }

    /// A 6 by 6 frame of luma `luma` whose pixel in dither cell `cell`
    /// (`(y & 1) * 2 + (x & 1)`) reads chroma sums `u16` and `v16`, and that
    /// pixel's position. The pixel is (2 or 3, 2 or 3), so it reads chroma
    /// sample (1, 1) and a neighbour on each side inside the plane.
    pub(crate) fn pixel_frame(luma: u8, u16: i32, v16: i32, cell: usize) -> (Frame, usize, usize) {
        let (x, y) = (2 + (cell & 1), 2 + (cell >> 1));
        let side = |p: usize| if p & 1 == 0 { 0 } else { 2 };
        let (nx, ny) = (side(x), side(y));
        let place = move |q: [u8; 4]| {
            move |cx: usize, cy: usize| match (cx, cy) {
                (1, 1) => q[0],
                (c, 1) if c == nx => q[1],
                (1, r) if r == ny => q[2],
                (c, r) if (c, r) == (nx, ny) => q[3],
                _ => 0x5a,
            }
        };
        let f = frame(6, 6, |_, _| luma, place(quad(u16)), place(quad(v16)));
        (f, x, y)
    }

    fn rgba(f: &Frame, range: Range) -> Vec<u8> {
        let mut out = vec![0x55; rgba_len(f)];
        to_rgba(f, range, &mut out);
        out
    }

    fn at(out: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
        let i = 4 * (y * w + x);
        [out[i], out[i + 1], out[i + 2], out[i + 3]]
    }

    fn flat(w: usize, h: usize, y: u8, u: u8, v: u8) -> Frame {
        frame(w, h, |_, _| y, |_, _| u, |_, _| v)
    }

    fn one(range: Range, luma: u8, u16: i32, v16: i32) -> [u8; 4] {
        let (f, x, y) = pixel_frame(luma, u16, v16, 0);
        at(&rgba(&f, range), 6, x, y)
    }

    #[test]
    fn a_built_pixel_reads_the_chroma_sums_it_was_built_with() {
        for c16 in [0, 1, 15, 16, 255, 256, 2047, 2048, 3825, 4079, 4080] {
            let q = quad(c16).map(i32::from);
            assert_eq!(9 * q[0] + 3 * q[1] + 3 * q[2] + q[3], c16);
            for cell in 0..4 {
                let (f, x, y) = pixel_frame(7, c16, 4080 - c16, cell);
                assert_eq!(((y & 1) * 2 + (x & 1)), cell);
                assert_eq!(rad::upsample16(f.u(), x, y), c16, "cell {cell}");
                assert_eq!(rad::upsample16(f.v(), x, y), 4080 - c16, "cell {cell}");
                assert_eq!(f.y().row(y)[x], 7);
            }
        }
    }

    #[test]
    fn the_flag_0x10_picks_full_range() {
        assert_eq!(Range::from_video_flags(0x10), Range::Full);
        assert_eq!(Range::from_video_flags(0xffff_ffef), Range::Limited);
        assert_eq!(Range::from_video_flags(0), Range::Limited);
        assert_eq!(Range::from_video_flags(0x0400_0010), Range::Full);
        for (flags, range) in [(0x10, Range::Full), (0x0400_0000, Range::Limited)] {
            let bytes = Movie::new(Family::Bink2, b'g', 16, 16)
                .video_flags(flags)
                .frame(FrameSpec::new(true, vec![], vec![0; 4]))
                .build();
            let h = Header::read(&bytes, bytes.len() as u64).unwrap();
            assert_eq!(Range::of(&h), range, "{flags:#x}");
        }
    }

    #[test]
    fn grey_stays_grey_and_alpha_is_opaque() {
        // Full range: Y is the grey. Limited: 16 is black, 235 white, and the
        // steps between are 255/219 of a level, rounded to the nearest.
        for (range, y, grey) in [
            (Range::Full, 0, 0),
            (Range::Full, 1, 1),
            (Range::Full, 128, 128),
            (Range::Full, 254, 254),
            (Range::Full, 255, 255),
            (Range::Limited, 15, 0),
            (Range::Limited, 16, 0),
            (Range::Limited, 17, 1),
            (Range::Limited, 126, 128),
            (Range::Limited, 235, 255),
            (Range::Limited, 236, 255),
        ] {
            let f = flat(4, 2, y, 128, 128);
            let out = rgba(&f, range);
            for px in out.as_chunks::<4>().0 {
                assert_eq!(*px, [grey, grey, grey, 255], "{range:?} Y {y}");
            }
        }
    }

    #[test]
    fn rounds_once_to_the_nearest() {
        // Limited Y 20 is 4.658 levels and Y 18 2.329: rounding, not a floor.
        let out = rgba(&flat(2, 2, 20, 128, 128), Range::Limited);
        assert_eq!(&out[..4], [5, 5, 5, 255]);
        let out = rgba(&flat(2, 2, 18, 128, 128), Range::Limited);
        assert_eq!(&out[..4], [2, 2, 2, 255]);
        // u16 2055 is Cb 0.4375: B = 100 + 1.772 * 0.4375 = 100.775, so 101.
        // Chroma rounded to whole levels first (128) or floored (128) gives
        // 100. u16 2063 is Cb 0.9375: B 101.66, so 102, where a floor gives
        // 100.
        assert_eq!(one(Range::Full, 100, 2055, 2048), [100, 100, 101, 255]);
        assert_eq!(one(Range::Full, 100, 2063, 2048), [100, 100, 102, 255]);
    }

    #[test]
    fn a_half_rounds_up_and_just_under_rounds_down() {
        // Sums in 2^-20 of a step, from the doc comment's arithmetic, each
        // pinning the rounding and y20's exact value (one off moves the row):
        // full Y 0, cb -2006, cr -1285: G = 22553*2006 + 46802*1285 =
        // 105,381,888, 100.5 steps exactly, so 101.
        assert_eq!(one(Range::Full, 0, 42, 763), [0, 101, 0, 255]);
        // Full Y 0, cb -1935, cr -1252: G = 102,236,159, one under 97.5
        // steps, so 97 (a +1 anywhere in the sum makes it 98).
        assert_eq!(one(Range::Full, 0, 113, 796), [0, 97, 0, 255]);
        // Limited Y 41, cr 1648: R = 76309*16*25 + 104597*1648 = 202,899,456,
        // 193.5 steps; Y 33, cb 1584: B = 76309*16*17 + 132201*1584 =
        // 230,162,432, 219.5 steps.
        assert_eq!(one(Range::Limited, 41, 2048, 3696), [194, 0, 29, 255]);
        assert_eq!(one(Range::Limited, 33, 3632, 2048), [20, 0, 220, 255]);
        // Limited Y 99, cr 239: G = 76309*16*83 - 53279*239 = 88,604,671,
        // one under 84.5 steps, so 84. Limited R and B land one under a half
        // for no input that rounds inside 0 to 255 (searched over every Y and
        // chroma sum), so G carries it.
        assert_eq!(one(Range::Limited, 99, 2048, 2287), [120, 84, 97, 255]);
    }

    #[test]
    fn each_coefficient_is_the_standard_matrix() {
        // Far from the clamps: Full, Cr 127 levels over: R = 1.402 * 127 =
        // 178.054 from black, G = 128 - 0.714136 * 127 = 37.305 from mid grey.
        let flat_one = |range, y: u8, u: u8, v: u8| at(&rgba(&flat(2, 2, y, u, v), range), 2, 0, 0);
        assert_eq!(flat_one(Range::Full, 0, 128, 255), [178, 0, 0, 255]);
        assert_eq!(flat_one(Range::Full, 128, 128, 255), [255, 37, 128, 255]);
        // Cb 128 under: B = 255 - 1.772 * 128 = 28.184; G = 100 + 0.344136 *
        // 128 = 144.049.
        assert_eq!(flat_one(Range::Full, 255, 0, 128), [255, 255, 28, 255]);
        assert_eq!(flat_one(Range::Full, 100, 0, 128), [100, 144, 0, 255]);
        // Limited, black and Cr 240: R = 1.596027 * 112 = 178.755; Y 126 and
        // Cr 16: G = 128.08 + 0.812968 * 112 = 219.14; Cb 16: G = 128.08 +
        // 0.391762 * 112 = 171.96; Cb 240: B = 2.017232 * 112 = 225.93.
        assert_eq!(flat_one(Range::Limited, 16, 128, 240), [179, 0, 0, 255]);
        assert_eq!(flat_one(Range::Limited, 126, 128, 16), [0, 219, 128, 255]);
        assert_eq!(flat_one(Range::Limited, 126, 16, 128), [128, 172, 0, 255]);
        assert_eq!(flat_one(Range::Limited, 16, 240, 128), [0, 0, 226, 255]);
        // Each coefficient pinned to the unit: inputs whose sum sits within a
        // chroma value of a half step, so a coefficient one off in 65,536
        // rounds the other way (found by an exhaustive search over Y and the
        // chroma sum of the doc comment's arithmetic, two inputs a constant).
        for (range, luma, u16, v16, rgb) in [
            (Range::Full, 0, 2048, 3252, [105, 0, 0]),
            (Range::Full, 0, 2048, 3058, [89, 0, 0]),
            (Range::Full, 0, 165, 2048, [0, 40, 0]),
            (Range::Full, 0, 72, 2048, [0, 43, 0]),
            (Range::Full, 0, 2048, 939, [0, 49, 0]),
            (Range::Full, 0, 2048, 110, [0, 87, 0]),
            (Range::Full, 0, 3127, 2048, [0, 0, 119]),
            (Range::Full, 0, 3741, 2048, [0, 0, 188]),
            (Range::Limited, 22, 2048, 1993, [1, 10, 7]),
            (Range::Limited, 21, 2910, 2048, [6, 0, 115]),
            (Range::Limited, 0, 2048, 2330, [9, 0, 0]),
            (Range::Limited, 0, 2048, 2731, [50, 0, 0]),
            (Range::Limited, 0, 695, 2048, [0, 14, 0]),
            (Range::Limited, 0, 164, 2048, [0, 28, 0]),
            (Range::Limited, 0, 2048, 38, [0, 83, 0]),
            (Range::Limited, 0, 2048, 97, [0, 81, 0]),
            (Range::Limited, 0, 2517, 2048, [0, 0, 40]),
            (Range::Limited, 0, 2866, 2048, [0, 0, 85]),
        ] {
            let [r, g, b] = rgb;
            assert_eq!(
                one(range, luma, u16, v16),
                [r, g, b, 255],
                "{range:?} Y {luma} u16 {u16} v16 {v16}"
            );
        }
    }

    #[test]
    fn chroma_sits_between_luma_samples_with_the_edges_repeated() {
        // An 8 by 8 picture, chroma 4 by 4: U steps across columns (40, 0,
        // 160, 200) and V down rows (the same values), flat the other way.
        // Full range, Y 128: B = 128 + 1.772 * (u16 / 16 - 128) carries u16,
        // R the same for v16.
        let steps = [40u8, 0, 160, 200];
        let f = frame(8, 8, |_, _| 128, |cx, _| steps[cx], |_, cy| steps[cy]);
        let out = rgba(&f, Range::Full);
        // u16 at x 0 to 7: the edge sample repeated (16 * 40; mirroring would
        // give 12 * 40 + 4 * 0), then each sample at 12 with its neighbour on
        // the pixel's side at 4, the last edge repeated again (16 * 200).
        let sums = [640, 480, 160, 640, 1920, 2720, 3040, 3200];
        let blues = [0, 0, 0, 0, 114, 202, 238, 255];
        for x in 0..8 {
            assert_eq!(rad::upsample16(f.u(), x, 3), sums[x], "u16 at x {x}");
            assert_eq!(at(&out, 8, x, 3)[2], blues[x], "B at x {x}");
            assert_eq!(rad::upsample16(f.v(), 3, x), sums[x], "v16 at y {x}");
            // R from the same sums down the rows: 1.402 in place of 1.772.
            let r = ((128 << 20) + FULL_RV * (sums[x] - 2048) + (1 << 19)) >> 20;
            assert_eq!(
                i32::from(at(&out, 8, 3, x)[0]),
                r.clamp(0, 255),
                "R at y {x}"
            );
        }
    }

    #[test]
    fn odd_sizes_read_the_last_chroma_sample_for_the_last_pixel() {
        // 7 by 5: chroma 4 by 3, the last column and row half covered.
        let f = frame(
            7,
            5,
            |_, _| 128,
            |cx, cy| (cx * 40 + cy * 20) as u8,
            |_, _| 128,
        );
        let out = rgba(&f, Range::Full);
        assert_eq!(out.len(), 7 * 5 * 4);
        // x 6 (even, cx 3, its neighbour cx 2), y 4 (even, cy 2, neighbour 1):
        // u16 = 9*160 + 3*120 + 3*140 + 100 = 2320, Cb 17: B 158.12.
        assert_eq!(at(&out, 7, 6, 4), [128, 122, 158, 255]);
    }

    #[test]
    fn wide_pictures_cross_passes_with_the_same_arithmetic() {
        // Wider than a pass (512 pixels): every pixel against a per-pixel
        // reading of the doc comment's arithmetic, so the passes' seams can't
        // drift.
        let (w, h) = (2 * 2 * PASS + 6, 3);
        let f = frame(
            w,
            h,
            |x, y| (x * 7 + y * 13) as u8,
            |cx, cy| (cx * 11 + cy * 3) as u8,
            |cx, cy| (cx * 5 + cy * 29 + 7) as u8,
        );
        for range in [Range::Full, Range::Limited] {
            let out = rgba(&f, range);
            let (rv, gu, gv, bu) = match range {
                Range::Full => (FULL_RV, FULL_GU, FULL_GV, FULL_BU),
                Range::Limited => (LIMITED_RV, LIMITED_GU, LIMITED_GV, LIMITED_BU),
            };
            for y in 0..h {
                for x in 0..w {
                    let cb = rad::upsample16(f.u(), x, y) - 2048;
                    let cr = rad::upsample16(f.v(), x, y) - 2048;
                    let luma = i32::from(f.y().row(y)[x]);
                    let y20 = match range {
                        Range::Full => luma << 20,
                        Range::Limited => 76_309 * 16 * (luma - 16),
                    };
                    let round = |s: i32| ((s + (1 << 19)) >> 20).clamp(0, 255) as u8;
                    let want = [
                        round(y20 + rv * cr),
                        round(y20 - gu * cb - gv * cr),
                        round(y20 + bu * cb),
                        255,
                    ];
                    assert_eq!(at(&out, w, x, y), want, "{range:?} ({x}, {y})");
                }
            }
        }
    }

    /// A `w` by `h` frame of zeros with chroma half its size, rounded up.
    pub(crate) fn zeros(w: usize, h: usize) -> Frame {
        let c = || Plane::new(w.div_ceil(2), h.div_ceil(2));
        Frame::new(Plane::new(w, h), c(), c())
    }

    #[test]
    fn an_empty_picture_writes_nothing() {
        // No columns, no rows, or neither: an empty buffer and no panic.
        for (w, h) in [(0, 0), (0, 4), (4, 0)] {
            let f = zeros(w, h);
            assert_eq!(rgba_len(&f), 0, "{w}x{h}");
            for range in [Range::Full, Range::Limited] {
                to_rgba(&f, range, &mut []);
            }
        }
    }

    /// What `f` panicked with, or `None`.
    pub(crate) fn panic_message(f: impl FnOnce()) -> Option<String> {
        let p = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).err()?;
        Some(
            p.downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default(),
        )
    }

    #[test]
    fn a_chroma_plane_of_another_size_is_a_decoder_bug_in_either_conversion() {
        // A 4 by 4 picture wants 2 by 2 chroma. Each plane wrong alone, in
        // each direction; a short plane keeps its buffer's rows, so a check
        // that let it through would read padding rather than panic.
        let short = || Plane::padded(2, 1, 2, 2);
        for (u_wrong, wrong) in [
            (true, Plane::new(3, 2)),
            (true, Plane::new(1, 2)),
            (true, Plane::new(2, 3)),
            (true, short()),
            (false, Plane::new(3, 2)),
            (false, Plane::new(1, 2)),
            (false, Plane::new(2, 3)),
            (false, short()),
        ] {
            let (cw, ch) = (wrong.width(), wrong.height());
            let f = if u_wrong {
                Frame::new(Plane::new(4, 4), wrong, Plane::new(2, 2))
            } else {
                Frame::new(Plane::new(4, 4), Plane::new(2, 2), wrong)
            };
            let want = Some(format!(
                "a 4x4 picture with a {cw}x{ch} chroma plane, not 2x2"
            ));
            let plane = if u_wrong { "U" } else { "V" };
            for range in [Range::Full, Range::Limited] {
                let player = panic_message(|| to_rgba(&f, range, &mut [0; 64]));
                assert_eq!(player, want, "to_rgba, {plane} {cw}x{ch}");
                let exact = panic_message(|| rad::to_rgb(&f, range, &mut [0; 48]));
                assert_eq!(exact, want, "rad::to_rgb, {plane} {cw}x{ch}");
            }
        }
    }

    #[test]
    #[should_panic(expected = "an RGBA buffer of 15 bytes for a 2x2 picture")]
    fn a_buffer_of_another_length_is_a_caller_bug() {
        to_rgba(&flat(2, 2, 0, 0, 0), Range::Full, &mut [0; 15]);
    }

    #[test]
    #[should_panic(expected = "a 3x3 picture with a 1x2 chroma plane, not 2x2")]
    fn chroma_of_another_size_is_a_decoder_bug() {
        let f = Frame::new(Plane::new(3, 3), Plane::new(1, 2), Plane::new(2, 2));
        to_rgba(&f, Range::Full, &mut [0; 36]);
    }
}
