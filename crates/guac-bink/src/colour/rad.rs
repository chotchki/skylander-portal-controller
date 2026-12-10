//! RAD's converter's arithmetic, exactly as
//! [colour.md](../../../../../docs/native/bink/colour.md) states it: the
//! judge's ruler (openspec AW.17, design decision 5). Our planes put through
//! this equal RAD's BMPs pixel for pixel wherever the planes are RAD's.
//!
//! Test and harness code only (`cfg(test)` or the `harness` feature): a player
//! draws with [`super::to_rgba`], never with a converter's dither.
//!
//! Written per pixel, the page's formulas line for line, for reading against
//! the page rather than for speed. colour.md's OPEN lines hold here too: an
//! odd width or height follows the formulas as written (no disc has one), and
//! the dither is anchored to the top-left.

use super::{Range, check_chroma};
use crate::frame::{Frame, Plane};

/// The dither by cell `(y & 1) * 2 + (x & 1)`, in eighths of a step:
/// (y0, x0), (y0, x1), (y1, x0), (y1, x1).
pub const DITHER: [i32; 4] = [0, 4, 6, 2];

/// Chroma's zero in sixteenths (128 times the weights' sum of 16).
const CENTRE16: i32 = 2048;

/// One colour term: a 12-bit coefficient (over 4096) and its rounding offset,
/// `(coef * (c16 - 2048) + offset) >> 13`, rounded to an eighth of a step on
/// its own before the sum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Term {
    coef: i32,
    offset: i32,
}

impl Term {
    fn of(self, c16: i32) -> i32 {
        (self.coef * (c16 - CENTRE16) + self.offset) >> 13
    }
}

/// A range's terms and the constant each channel adds, from colour.md's One
/// pixel. The luma term is per range in [`base`].
struct Constants {
    r_v: Term,
    g_u: Term,
    g_v: Term,
    b_u: Term,
    r_add: i32,
    g_add: i32,
    b_add: i32,
}

const FULL: Constants = Constants {
    r_v: Term {
        coef: 5743,
        offset: 6144,
    },
    g_u: Term {
        coef: -1410,
        offset: 4096,
    },
    g_v: Term {
        coef: -2925,
        offset: 6144,
    },
    b_u: Term {
        coef: 7258,
        offset: 4096,
    },
    r_add: -6,
    g_add: 3,
    b_add: -8,
};

const LIMITED: Constants = Constants {
    r_v: Term {
        coef: 6536,
        offset: 0,
    },
    g_u: Term {
        coef: -1603,
        offset: 2048,
    },
    g_v: Term {
        coef: -3332,
        offset: 0,
    },
    b_u: Term {
        coef: 8265,
        offset: 2048,
    },
    r_add: -7,
    g_add: 4,
    b_add: -9,
};

/// Luma in eighths of a step: `8*Y` in full range, `(4768*(Y-16)) >> 9` in
/// limited.
fn base(range: Range, luma: u8) -> i32 {
    let y = i32::from(luma);
    match range {
        Range::Full => 8 * y,
        Range::Limited => (4768 * (y - 16)) >> 9,
    }
}

/// The chroma sum output pixel (`x`, `y`) reads from `plane`, in sixteenths
/// (0 to 4080): colour.md's Chroma upsampling, the 9/3/3/1 weights with the
/// neighbour on the pixel's side and the edge sample repeated past an edge.
///
/// # Panics
/// When (`x`, `y`) lies outside the picture `plane` is the chroma of, or the
/// plane is empty.
pub fn upsample16(plane: &Plane, x: usize, y: usize) -> i32 {
    let (cw, ch) = (plane.width(), plane.height());
    let (cx, cy) = (x >> 1, y >> 1);
    let cx2 = if x & 1 == 0 {
        cx.saturating_sub(1)
    } else {
        (cx + 1).min(cw - 1)
    };
    let cy2 = if y & 1 == 0 {
        cy.saturating_sub(1)
    } else {
        (cy + 1).min(ch - 1)
    };
    let s = |c: usize, r: usize| i32::from(plane.row(r)[c]);
    9 * s(cx, cy) + 3 * s(cx2, cy) + 3 * s(cx, cy2) + s(cx2, cy2)
}

/// One pixel: luma `luma`, chroma sums `u16` and `v16`, at (`x`, `y`) for the
/// dither cell. colour.md's One pixel, then the final shift and clamp.
pub fn pixel(range: Range, luma: u8, u16: i32, v16: i32, x: usize, y: usize) -> [u8; 3] {
    let k = match range {
        Range::Full => &FULL,
        Range::Limited => &LIMITED,
    };
    let d = DITHER[(y & 1) * 2 + (x & 1)];
    let base = base(range, luma);
    let r = base + k.r_v.of(v16) + d + k.r_add;
    let g = base + k.g_u.of(u16) + k.g_v.of(v16) + d + k.g_add;
    let b = base + k.b_u.of(u16) + d + k.b_add;
    let out = |s: i32| (s >> 3).clamp(0, 255) as u8;
    [out(r), out(g), out(b)]
}

/// Bytes [`to_rgb`] writes for `frame`: 3 a pixel, rows packed.
pub fn rgb_len(frame: &Frame) -> usize {
    frame.width() * frame.height() * 3
}

/// Converts `frame` to RGB8 in `out` (row by row from the top-left, R, G, B)
/// as RAD's converter does.
///
/// # Panics
/// When `out` isn't [`rgb_len`] bytes, or a chroma plane isn't half the picture
/// rounded up.
pub fn to_rgb(frame: &Frame, range: Range, out: &mut [u8]) {
    let (w, h) = (frame.width(), frame.height());
    assert_eq!(
        out.len(),
        rgb_len(frame),
        "an RGB buffer of {} bytes for a {w}x{h} picture",
        out.len()
    );
    // No columns, no row to chunk; a picture without rows has an empty buffer.
    if w == 0 {
        return;
    }
    check_chroma(frame);
    for (y, row) in out.chunks_exact_mut(w * 3).enumerate() {
        let luma = frame.y().row(y);
        for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let u16 = upsample16(frame.u(), x, y);
            let v16 = upsample16(frame.v(), x, y);
            *px = pixel(range, luma[x], u16, v16, x, y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour::tests::{frame, pixel_frame, zeros};

    fn rgb(f: &Frame, range: Range) -> Vec<u8> {
        let mut out = vec![0x55; rgb_len(f)];
        to_rgb(f, range, &mut out);
        out
    }

    fn at(out: &[u8], w: usize, x: usize, y: usize) -> [u8; 3] {
        let i = 3 * (y * w + x);
        [out[i], out[i + 1], out[i + 2]]
    }

    /// The pixel in dither cell `cell` of a built frame reading `u16` and
    /// `v16`, converted as a whole frame.
    fn one(range: Range, luma: u8, u16: i32, v16: i32, cell: usize) -> [u8; 3] {
        let (f, x, y) = pixel_frame(luma, u16, v16, cell);
        at(&rgb(&f, range), 6, x, y)
    }

    /// A 2 by 2 flat frame, by cell: (y0, x0), (y0, x1), (y1, x0), (y1, x1).
    fn cells(range: Range, luma: u8, u: u8, v: u8) -> [[u8; 3]; 4] {
        let f = frame(2, 2, |_, _| luma, |_, _| u, |_, _| v);
        let out = rgb(&f, range);
        [
            at(&out, 2, 0, 0),
            at(&out, 2, 1, 0),
            at(&out, 2, 0, 1),
            at(&out, 2, 1, 1),
        ]
    }

    #[test]
    fn full_range_grey_is_not_grey_and_shows_the_dither_cells() {
        // colour.md: full-range grey Y gives R = Y-1 (Y in cell y1x0), G = Y
        // (Y+1 in cell y1x0) and B = Y-1, clamped.
        for luma in [0u8, 1, 2, 77, 128, 200, 254, 255] {
            let y = i32::from(luma);
            let c = |v: i32| v.clamp(0, 255) as u8;
            let want = |cell: usize| {
                let lift = i32::from(cell == 2);
                [c(y - 1 + lift), c(y + lift), c(y - 1)]
            };
            let got = cells(Range::Full, luma, 128, 128);
            for (cell, px) in got.iter().enumerate() {
                assert_eq!(*px, want(cell), "Y {luma} cell {cell}");
            }
        }
        // Spelled out once: Y 128.
        assert_eq!(
            cells(Range::Full, 128, 128, 128),
            [
                [127, 128, 127],
                [127, 128, 127],
                [128, 129, 127],
                [127, 128, 127]
            ]
        );
    }

    #[test]
    fn limited_range_black_and_white_are_not_grey() {
        // colour.md: limited Y 16 gives (0, 0 or 1, 0), Y 235 (254, 255, 253
        // or 254). Which cells take the 1 and the 254 is the dither's order.
        assert_eq!(
            cells(Range::Limited, 16, 128, 128),
            [[0, 0, 0], [0, 1, 0], [0, 1, 0], [0, 0, 0]]
        );
        assert_eq!(
            cells(Range::Limited, 235, 128, 128),
            [
                [254, 255, 253],
                [254, 255, 254],
                [254, 255, 254],
                [254, 255, 254]
            ]
        );
        // Mid grey: base = floor(149 * 110 / 16) = 1024 eighths, so R = (1017
        // + d) >> 3 is 127 in every cell, G = (1028 + d) >> 3 is 129 where d
        // is 4 or 6 and B = (1015 + d) >> 3 is 126 only where d is 0.
        assert_eq!(
            cells(Range::Limited, 126, 128, 128),
            [
                [127, 128, 126],
                [127, 129, 127],
                [127, 129, 127],
                [127, 128, 127]
            ]
        );
    }

    #[test]
    fn a_fraction_crosses_cell_y1x0_first_and_y0x0_never() {
        // colour.md: a value one step up in 0 to 3 cells as its fraction
        // grows, (y1,x0) first, then (y0,x1), (y1,x1), and (y0,x0) never.
        // Limited Y walks G's fraction: base is floor(149 * (Y - 16) / 16).
        let ups = |luma: u8| {
            let c = cells(Range::Limited, luma, 128, 128);
            let low = c.iter().map(|p| p[1]).min().unwrap();
            c.map(|p| p[1] > low)
        };
        // Y 17: base 9, G sum 13 + d: cells 13, 17, 19, 15 eighths, so only
        // y0x1 and y1x0 pass 16.
        assert_eq!(ups(17), [false, true, true, false]);
        // Y 18: base 18, G sum 22 + d: 22, 26, 28, 24: three cells past 24.
        assert_eq!(ups(18), [false, true, true, true]);
        // Y 19: base 27, 31 + d: 31, 35, 37, 33: three past 32.
        assert_eq!(ups(19), [false, true, true, true]);
        // Y 20: base 37, 41 + d: 41, 45, 47, 43: none reach 48.
        assert_eq!(ups(20), [false, false, false, false]);
        // Y 21: base 46, 50 + d: 50, 54, 56, 52: only y1x0 reaches 56.
        assert_eq!(ups(21), [false, false, true, false]);
    }

    #[test]
    fn chroma_steps_take_the_9_3_3_1_weights_and_repeat_the_edges() {
        // Chroma 4 by 4 under an 8 by 8 picture: a step across columns (40,
        // 0, 160, 200) in U and down rows in V, flat the other way.
        let steps = [40u8, 0, 160, 200];
        let f = frame(8, 8, |_, _| 128, |cx, _| steps[cx], |_, cy| steps[cy]);
        // Even x reads its own column at 12 and the one to its left at 4, odd
        // x the one to its right; columns past the edge repeat the edge one
        // (x 0 is 16*40, where mirroring would give 12*40 + 4*0 = 480; x 7 is
        // 16*200, not 12*200 + 4*160 = 3040).
        let sums = [640, 480, 160, 640, 1920, 2720, 3040, 3200];
        for (x, &s) in sums.iter().enumerate() {
            for y in 0..8 {
                assert_eq!(upsample16(f.u(), x, y), s, "U ({x}, {y})");
                assert_eq!(upsample16(f.v(), y, x), s, "V ({y}, {x})");
            }
        }
        // Not separable rounding: one sample of 1 among zeros, at each weight.
        let dot = frame(
            8,
            8,
            |_, _| 0,
            |cx, cy| u8::from((cx, cy) == (1, 1)),
            |_, _| 0,
        );
        // Pixel (2, 2) reads (1, 1) at 9, (3, 2) at 9, (2, 1) and (3, 1)
        // read it at 3 as their vertical neighbour, (1, 2) and (1, 3) at 3 as
        // their horizontal one, (1, 1) at 1 as its diagonal.
        for ((x, y), w) in [
            ((2, 2), 9),
            ((3, 3), 9),
            ((2, 1), 3),
            ((1, 2), 3),
            ((1, 1), 1),
            ((4, 4), 1),
            ((0, 0), 0),
            ((5, 2), 0),
        ] {
            assert_eq!(upsample16(dot.u(), x, y), w, "({x}, {y})");
        }
        // And the step through the colour: B = (8*128 + ((7258 * (u16 - 2048)
        // + 4096) >> 13) + d - 8) >> 3, clamped. x 4 row 0: u16 1920, term
        // (-929024 + 4096) >> 13 = -113, (1024 - 113 + 0 - 8) >> 3 = 112.
        let out = rgb(&f, Range::Full);
        assert_eq!(at(&out, 8, 4, 0)[2], 112);
        // x 5 row 0 (cell y0x1, d 4): u16 2720, term (4877376 + 4096) >> 13 =
        // 595, (1024 + 595 + 4 - 8) >> 3 = 201.
        assert_eq!(at(&out, 8, 5, 0)[2], 201);
    }

    #[test]
    fn saturation_clamps_at_both_ends() {
        // Full: Y 255 and Cr 255 (v16 4080) takes R to 432 before the clamp,
        // Y 0 and Cr 0 to -180; white keeps its -1 on R and B (2034 >> 3).
        // Limited: Y 0 is under black and Y 255 over white whatever the cell.
        assert_eq!(one(Range::Full, 255, 2048, 4080, 0), [255, 164, 254]);
        assert_eq!(one(Range::Full, 0, 2048, 0, 2), [0, 92, 0]);
        assert_eq!(one(Range::Full, 255, 0, 2048, 0), [254, 255, 27]);
        assert_eq!(one(Range::Full, 255, 4080, 2048, 1), [254, 212, 255]);
        assert_eq!(one(Range::Limited, 0, 2048, 2048, 2), [0, 0, 0]);
        assert_eq!(one(Range::Limited, 255, 2048, 2048, 2), [255, 255, 255]);
        assert_eq!(one(Range::Limited, 255, 4080, 4080, 3), [255, 125, 255]);
    }

    /// Inputs that pin every constant of colour.md's One pixel: for each
    /// coefficient, rounding offset, channel constant, dither entry and the
    /// chroma centre, moved by one either way, some row here changes. Found by
    /// a search over the page's formulas (an exhaustive one at each term's
    /// rounding boundary); expected values are the page's arithmetic.
    /// (luma, u16, v16, cell, RGB).
    const FULL_PINS: [(u8, i32, i32, usize, [u8; 3]); 9] = [
        (249, 0, 3331, 2, [255, 237, 22]),
        (61, 251, 3770, 2, [211, 23, 0]),
        (2, 3458, 3268, 2, [109, 0, 157]),
        (116, 1079, 3831, 3, [255, 58, 7]),
        (0, 4005, 0, 3, [0, 50, 216]),
        (17, 2169, 3922, 1, [181, 0, 29]),
        (149, 2123, 3251, 2, [254, 94, 157]),
        (148, 1719, 2327, 3, [172, 143, 110]),
        (69, 1913, 3245, 0, [173, 18, 53]),
    ];
    const LIMITED_PINS: [(u8, i32, i32, usize, [u8; 3]); 12] = [
        (166, 2602, 851, 2, [54, 222, 244]),
        (141, 1779, 1024, 1, [43, 205, 110]),
        (56, 3030, 56, 2, [0, 125, 170]),
        (19, 3128, 1456, 1, [0, 7, 138]),
        (172, 0, 3642, 0, [255, 151, 0]),
        (3, 3992, 0, 3, [0, 42, 229]),
        (243, 0, 3308, 3, [255, 250, 5]),
        (3, 3591, 313, 2, [0, 36, 178]),
        (35, 3735, 2115, 3, [28, 0, 233]),
        (130, 1428, 3308, 2, [255, 84, 54]),
        (71, 1932, 2818, 0, [139, 28, 48]),
        (45, 1017, 2205, 1, [49, 51, 0]),
    ];

    #[test]
    fn every_constant_is_pinned_to_the_unit() {
        for (range, pins) in [
            (Range::Full, &FULL_PINS[..]),
            (Range::Limited, &LIMITED_PINS[..]),
        ] {
            for &(luma, u16, v16, cell, want) in pins {
                assert_eq!(
                    one(range, luma, u16, v16, cell),
                    want,
                    "{range:?} Y {luma} u16 {u16} v16 {v16} cell {cell}"
                );
            }
        }
    }

    #[test]
    fn a_pixel_is_the_frames_pixel() {
        // `pixel` alone agrees with the frame path on the pins, so a harness
        // calling either gets the page's arithmetic.
        for &(luma, u16, v16, cell, want) in &FULL_PINS {
            assert_eq!(
                pixel(Range::Full, luma, u16, v16, cell & 1, cell >> 1),
                want
            );
        }
        for &(luma, u16, v16, cell, want) in &LIMITED_PINS {
            assert_eq!(
                pixel(
                    Range::Limited,
                    luma,
                    u16,
                    v16,
                    4 + (cell & 1),
                    6 + (cell >> 1)
                ),
                want
            );
        }
    }

    #[test]
    fn odd_sizes_follow_the_formulas_as_written() {
        // 5 by 3, chroma 3 by 2 (colour.md, Open: unmeasured on RAD). The last
        // column (x 4, even) reads cx 2 and its left neighbour; the last row
        // (y 2, even) reads cy 1 and the row above.
        let f = frame(
            5,
            3,
            |_, _| 90,
            |cx, cy| (cx * 50 + cy * 30) as u8,
            |_, _| 128,
        );
        assert_eq!(upsample16(f.u(), 4, 2), 9 * 130 + 3 * 80 + 3 * 100 + 50);
        let out = rgb(&f, Range::Limited);
        assert_eq!(out.len(), 45);
        assert_eq!(
            at(&out, 5, 4, 2),
            pixel(
                Range::Limited,
                90,
                9 * 130 + 3 * 80 + 3 * 100 + 50,
                2048,
                4,
                2
            )
        );
    }

    #[test]
    fn an_empty_picture_writes_nothing() {
        for (w, h) in [(0, 0), (0, 4), (4, 0)] {
            let f = zeros(w, h);
            assert_eq!(rgb_len(&f), 0, "{w}x{h}");
            for range in [Range::Full, Range::Limited] {
                to_rgb(&f, range, &mut []);
            }
        }
    }

    #[test]
    #[should_panic(expected = "an RGB buffer of 11 bytes for a 2x2 picture")]
    fn a_buffer_of_another_length_is_a_harness_bug() {
        let f = frame(2, 2, |_, _| 0, |_, _| 0, |_, _| 0);
        to_rgb(&f, Range::Full, &mut [0; 11]);
    }
}
