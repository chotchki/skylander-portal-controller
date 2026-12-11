//! The decoder on packets built by the writer: each block code with its
//! output worked by hand from video1.md, the edges of a size that isn't
//! whole blocks, motion at the grid's edges, the plane order, every refusal
//! by name, and a whole movie through the container.

use super::writer::{
    Block, CoderSpec, Coding, Dct, Picture, PlaneSpec, Refill, Residue, Run, RunBlock, Tile,
};
use super::*;
use crate::fixtures::put_u32;

fn fill(c: u8) -> Block {
    Block::Fill(c)
}

/// The smallest picture with a block grid in every plane, which keeps a
/// test's blocks few enough to work out by hand.
fn pic16(y: [[Block; 2]; 2], v: Block, u: Block) -> Picture {
    Picture {
        y: PlaneSpec::new(y.into_iter().map(Vec::from).collect()),
        v: PlaneSpec::new(vec![vec![v]]),
        u: PlaneSpec::new(vec![vec![u]]),
    }
}

/// Luma alone matters: chroma filled with 128.
fn luma16(y: [[Block; 2]; 2]) -> Picture {
    pic16(y, fill(128), fill(128))
}

fn decoder(width: u32, height: u32) -> Decoder {
    Decoder::new(b'i', width, height, 0).unwrap()
}

/// Decodes the pictures in order. Each frame is cloned, since the decoder
/// reuses its two buffers.
fn decode(width: u32, height: u32, pics: &[Picture]) -> Result<Vec<Frame>, Error> {
    let mut d = decoder(width, height);
    pics.iter()
        .map(|p| {
            let packet = writer::packet(width as usize, height as usize, p);
            d.decode_packet(&packet).cloned()
        })
        .collect()
}

fn decode_err(width: u32, height: u32, pics: &[Picture]) -> Error {
    decode(width, height, pics).expect_err("decoded a broken stream")
}

/// The 8 by 8 block at (bx, by) of a plane, natural order.
fn block(p: &Plane, bx: usize, by: usize) -> [u8; 64] {
    std::array::from_fn(|i| p.row(8 * by + i / 8)[8 * bx + i % 8])
}

fn rows8(rows: [[u8; 8]; 8]) -> [u8; 64] {
    std::array::from_fn(|i| rows[i / 8][i % 8])
}

fn each_row(row: [u8; 8]) -> [u8; 64] {
    rows8([row; 8])
}

/// A raw block whose every pixel names its own position, so a misplaced one
/// shows.
fn ramp(base: u8) -> [u8; 64] {
    std::array::from_fn(|i| base.wrapping_add(i as u8))
}

fn values(at: &[(usize, i16)]) -> [i16; 64] {
    let mut v = [0i16; 64];
    for &(p, x) in at {
        v[p] = x;
    }
    v
}

// ---- One test a block code -------------------------------------------------

#[test]
fn type_6_fill_and_type_9_raw() {
    let f = &decode(
        16,
        16,
        &[luma16([
            [fill(7), Block::Raw(ramp(100))],
            [fill(0), fill(255)],
        ])],
    )
    .unwrap()[0];
    assert_eq!(block(f.y(), 0, 0), [7; 64]);
    assert_eq!(block(f.y(), 1, 0), ramp(100), "row by row, left to right");
    assert_eq!(block(f.y(), 0, 1), [0; 64]);
    assert_eq!(block(f.y(), 1, 1), [255; 64]);
}

/// Bit `j` of a row's mask picks the second colour for column `j`.
#[test]
fn type_8_pattern() {
    let pat = Block::Pattern {
        colours: [10, 200],
        rows: [0x01, 0x80, 0xff, 0x00, 0x55, 0xaa, 0x0f, 0xf0],
    };
    let f = &decode(16, 16, &[luma16([[pat, fill(1)], [fill(2), fill(3)]])]).unwrap()[0];
    let (a, b) = (10, 200);
    assert_eq!(
        block(f.y(), 0, 0),
        rows8([
            [b, a, a, a, a, a, a, a],
            [a, a, a, a, a, a, a, b],
            [b, b, b, b, b, b, b, b],
            [a, a, a, a, a, a, a, a],
            [b, a, b, a, b, a, b, a],
            [a, b, a, b, a, b, a, b],
            [b, b, b, b, a, a, a, a],
            [a, a, a, a, b, b, b, b],
        ])
    );
}

/// Scan 0 is the column snake (run_scans row 0): 16 of colour 7 fill
/// columns 0 and 1; 1..16 run down column 2 and up column 3; 200 fills
/// columns 4 and 5; 15 of 9 fill column 6 and column 7 from row 7 up to row
/// 1. That is 63, so position 7 (row 0, column 7) takes its own colour, 77.
#[test]
fn type_3_run_ending_at_63_takes_a_last_colour() {
    let run = RunBlock {
        scan: 0,
        runs: vec![
            Run::Same { len: 16, colour: 7 },
            Run::Each((1..=16).collect()),
            Run::Same {
                len: 16,
                colour: 200,
            },
            Run::Same { len: 15, colour: 9 },
        ],
        last: Some(77),
    };
    let f = &decode(
        16,
        16,
        &[luma16([[Block::Run(run), fill(1)], [fill(2), fill(3)]])],
    )
    .unwrap()[0];
    let want: [[u8; 8]; 8] = std::array::from_fn(|r| {
        [
            7,
            7,
            1 + r as u8,
            16 - r as u8,
            200,
            200,
            9,
            if r == 0 { 77 } else { 9 },
        ]
    });
    assert_eq!(block(f.y(), 0, 0), rows8(want));
    assert_eq!(block(f.y(), 1, 0), [1; 64], "the next block reads on");
}

/// Scan 7 is the row snake: four runs of a colour a position fill all 64,
/// so no last colour is read.
#[test]
fn type_3_run_over_all_64_with_another_scan() {
    let colours: Vec<u8> = (100..164).collect();
    let run = RunBlock {
        scan: 7,
        runs: colours.chunks(16).map(|c| Run::Each(c.to_vec())).collect(),
        last: None,
    };
    let f = &decode(
        16,
        16,
        &[luma16([[Block::Run(run), fill(1)], [fill(2), fill(3)]])],
    )
    .unwrap()[0];
    let want: [[u8; 8]; 8] = std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            let k = if r % 2 == 0 { c } else { 7 - c };
            100 + (8 * r + k) as u8
        })
    });
    assert_eq!(block(f.y(), 0, 0), rows8(want));
    assert_eq!(block(f.y(), 1, 0), [1; 64]);
}

/// Every scan choice 0..15 names its own run_scans row: four runs of a
/// colour a position, the colour 100 + step, each landing at
/// run_scans[choice][step] (the table itself is pinned by tables.rs).
#[test]
fn type_3_run_reads_every_scan_choice() {
    let colours: Vec<u8> = (100..164).collect();
    for s in 0..16u8 {
        let run = RunBlock {
            scan: s,
            runs: colours.chunks(16).map(|c| Run::Each(c.to_vec())).collect(),
            last: None,
        };
        let f = &decode(
            16,
            16,
            &[luma16([[Block::Run(run), fill(1)], [fill(2), fill(3)]])],
        )
        .unwrap()[0];
        let got = block(f.y(), 0, 0);
        for k in 0..64 {
            let p = tables::RUN_SCANS[usize::from(s)][k] as usize;
            assert_eq!(got[p], 100 + k as u8, "scan {s}, step {k}");
        }
    }
}

/// DC 1000 at quantiser 0 dequantises to 32000, every output 125; with 46
/// at natural 1 (2041 dequantised) the rows are 133 132 130 127 123 120
/// 118 117 (dct.rs works both through).
#[test]
fn type_5_intra() {
    let mut ac = Dct::dc(1000, 0);
    ac.coefficients[1] = 46;
    let f = &decode(
        16,
        16,
        &[luma16([
            [Block::Intra(Dct::dc(1000, 0)), Block::Intra(ac)],
            [fill(2), fill(3)],
        ])],
    )
    .unwrap()[0];
    assert_eq!(block(f.y(), 0, 0), [125; 64]);
    assert_eq!(
        block(f.y(), 1, 0),
        each_row([133, 132, 130, 127, 123, 120, 118, 117])
    );
}

/// The PUT rule wraps instead of clamping. 46 at natural 1 dequantises to
/// 2041; with DC 0 each row is y = 2041 1730 1156 406 -406 -1156 -1730
/// -2041, rounded 8 7 5 2 -2 -5 -7 -8, and the negative ones wrap.
#[test]
fn type_5_intra_wraps_below_zero() {
    let mut ac = Dct::dc(0, 0);
    ac.coefficients[1] = 46;
    let f = &decode(
        16,
        16,
        &[luma16([[Block::Intra(ac), fill(1)], [fill(2), fill(3)]])],
    )
    .unwrap()[0];
    assert_eq!(
        block(f.y(), 0, 0),
        each_row([8, 7, 5, 2, 254, 251, 249, 248])
    );
}

#[test]
fn type_0_skip_copies_the_previous_frame() {
    let f = decode(
        16,
        16,
        &[
            pic16(
                [[fill(10), fill(20)], [fill(30), fill(40)]],
                fill(50),
                fill(60),
            ),
            pic16(
                [[Block::Skip, fill(99)], [Block::Skip, Block::Skip]],
                Block::Skip,
                Block::Skip,
            ),
        ],
    )
    .unwrap();
    let g = &f[1];
    assert_eq!(block(g.y(), 0, 0), [10; 64]);
    assert_eq!(block(g.y(), 1, 0), [99; 64]);
    assert_eq!(block(g.y(), 0, 1), [30; 64]);
    assert_eq!(block(g.y(), 1, 1), [40; 64]);
    assert_eq!((g.v().row(3)[3], g.u().row(3)[3]), (50, 60));
}

/// The luma of frame 0 is `x + 16 y`; motion copies the 8 by 8 at the
/// block's place plus (mx, my), whole pixels.
#[test]
fn type_2_motion() {
    let gradient = |bx: usize, by: usize| {
        Block::Raw(std::array::from_fn(|i| {
            (8 * bx + i % 8 + 16 * (8 * by + i / 8)) as u8
        }))
    };
    let f = decode(
        16,
        16,
        &[
            luma16([
                [gradient(0, 0), gradient(1, 0)],
                [gradient(0, 1), gradient(1, 1)],
            ]),
            luma16([
                [
                    Block::Motion { mx: 3, my: 5 },
                    Block::Motion { mx: -8, my: 8 },
                ],
                [
                    Block::Motion { mx: 8, my: -8 },
                    Block::Motion { mx: 0, my: 0 },
                ],
            ]),
        ],
    )
    .unwrap();
    let src = |x: usize, y: usize| -> [u8; 64] {
        std::array::from_fn(|i| (x + i % 8 + 16 * (y + i / 8)) as u8)
    };
    let g = &f[1];
    assert_eq!(block(g.y(), 0, 0), src(3, 5));
    assert_eq!(block(g.y(), 1, 0), src(0, 8));
    assert_eq!(block(g.y(), 0, 1), src(8, 0));
    assert_eq!(block(g.y(), 1, 1), src(8, 8));
}

/// The residue of dct.rs's hand-worked stream (natural 0 is +3, 1 is -3, 3
/// is +1) added to a copy of 100; +3 on 254 wraps to 1; a budget of 0 stops
/// after the one update it allows (-1 at natural 63, the last of quad 60).
#[test]
fn type_4_residue() {
    let res = |start, budget, v: &[(usize, i16)]| Residue {
        start,
        budget,
        values: values(v),
    };
    let f = decode(
        16,
        16,
        &[
            luma16([[fill(100), fill(254)], [fill(0), fill(0)]]),
            luma16([
                [
                    Block::Residue {
                        mx: 0,
                        my: 0,
                        residue: res(1, 127, &[(0, 3), (1, -3), (3, 1)]),
                    },
                    Block::Residue {
                        mx: 0,
                        my: 0,
                        residue: res(1, 127, &[(0, 3)]),
                    },
                ],
                [
                    Block::Residue {
                        mx: 8,
                        my: -8,
                        residue: res(0, 0, &[(63, -1)]),
                    },
                    Block::Skip,
                ],
            ]),
        ],
    )
    .unwrap();
    let g = &f[1];
    let mut want = [100u8; 64];
    want[0] = 103;
    want[1] = 97;
    want[3] = 101;
    assert_eq!(block(g.y(), 0, 0), want);
    let mut want = [254u8; 64];
    want[0] = 1;
    assert_eq!(block(g.y(), 1, 0), want);
    let mut want = [254u8; 64];
    want[63] = 253;
    assert_eq!(block(g.y(), 0, 1), want);
    assert_eq!(block(g.y(), 1, 1), [0; 64]);
}

/// AW.58, video1.md (The residue coder): a residue started at mask 128 keeps
/// signed bytes. Aimed at 192 with a budget of 1 (the page's `residue128`:
/// +128 read as -128, refined down to -192, read as +64), 100 becomes 164,
/// RAD's pixel, where FFmpeg's 16-bit 192 gives 36. Aimed at 224 with a
/// budget of 2, one refinement more takes +64 up to +96: 100 becomes 196, not
/// FFmpeg's 68. Aimed at -192 (-128, then -192 read as +64): 100 becomes 164,
/// the one byte both rules give.
#[test]
fn type_4_residue_values_past_127_are_signed_bytes() {
    let res = |budget, v: i16| Residue {
        start: 7,
        budget,
        values: values(&[(0, v)]),
    };
    let on = |r| Block::Residue {
        mx: 0,
        my: 0,
        residue: r,
    };
    let f = decode(
        16,
        16,
        &[
            luma16([[fill(100), fill(100)], [fill(100), fill(9)]]),
            luma16([
                [on(res(1, 192)), on(res(2, 224))],
                [on(res(1, -192)), Block::Skip],
            ]),
        ],
    )
    .unwrap();
    let g = &f[1];
    for (bx, by, pixel) in [(0, 0, 164), (1, 0, 196), (0, 1, 164)] {
        let mut want = [100u8; 64];
        want[0] = pixel;
        assert_eq!(block(g.y(), bx, by), want, "block ({bx}, {by})");
    }
    assert_eq!(block(g.y(), 1, 1), [9; 64]);
}

/// The ADD rule wraps: 46 at natural 1 at inter quantiser 0 dequantises to
/// 2169, whose rows round to 8 7 5 2 -2 -5 -7 -8; on 250 that is 258 → 2
/// and on 3, -2 → 254. A DC of -3 at quantiser 7 is -480, rounding to -2.
#[test]
fn type_7_inter_adds_and_wraps() {
    let mut ac = Dct::dc(0, 0);
    ac.coefficients[1] = 46;
    let f = decode(
        16,
        16,
        &[
            luma16([[fill(250), fill(3)], [fill(100), fill(100)]]),
            luma16([
                [
                    Block::Inter {
                        mx: 0,
                        my: 0,
                        dct: ac.clone(),
                    },
                    Block::Inter {
                        mx: 0,
                        my: 0,
                        dct: ac,
                    },
                ],
                [
                    Block::Inter {
                        mx: 8,
                        my: -8,
                        dct: Dct::dc(-3, 7),
                    },
                    Block::Skip,
                ],
            ]),
        ],
    )
    .unwrap();
    let g = &f[1];
    assert_eq!(
        block(g.y(), 0, 0),
        each_row([2, 1, 255, 252, 248, 245, 243, 242])
    );
    assert_eq!(
        block(g.y(), 1, 0),
        each_row([11, 10, 8, 5, 1, 254, 252, 251])
    );
    assert_eq!(block(g.y(), 0, 1), [1; 64], "3 from (8, 0), minus 2");
    assert_eq!(block(g.y(), 1, 1), [100; 64]);
}

/// Type 1 on row 0 covers the 16 by 16, its tile doubled; the type-1 entry
/// below it only advances. Every sub-type: raw, fill, pattern, run, intra.
#[test]
fn type_1_scaled_with_each_sub_type() {
    let colours: Vec<u8> = (100..164).collect();
    let mut ac = Dct::dc(1000, 0);
    ac.coefficients[1] = 46;
    let cases: [(Tile, [u8; 64]); 5] = [
        (Tile::Raw(ramp(0)), ramp(0)),
        (Tile::Fill(42), [42; 64]),
        (
            Tile::Pattern {
                colours: [1, 2],
                rows: [0x0f; 8],
            },
            each_row([2, 2, 2, 2, 1, 1, 1, 1]),
        ),
        (
            Tile::Run(RunBlock {
                scan: 7,
                runs: colours.chunks(16).map(|c| Run::Each(c.to_vec())).collect(),
                last: None,
            }),
            rows8(std::array::from_fn(|r| {
                std::array::from_fn(|c| 100 + (8 * r + if r % 2 == 0 { c } else { 7 - c }) as u8)
            })),
        ),
        (
            Tile::Intra(ac),
            each_row([133, 132, 130, 127, 123, 120, 118, 117]),
        ),
    ];
    for (tile, t) in cases {
        let name = format!("{tile:?}");
        let y = PlaneSpec::new(vec![vec![Block::Scaled(tile)], vec![Block::ScaledLower]]);
        let pic = Picture {
            y,
            v: PlaneSpec::new(vec![vec![fill(0)]]),
            u: PlaneSpec::new(vec![vec![fill(0)]]),
        };
        let mut d = decoder(16, 16);
        d.count_into(true);
        let f = d.decode_packet(&writer::packet(16, 16, &pic)).unwrap();
        for y in 0..16 {
            for x in 0..16 {
                assert_eq!(
                    f.y().row(y)[x],
                    t[(y / 2) * 8 + x / 2],
                    "{name} at ({x}, {y})"
                );
            }
        }
        let s = d.stats().unwrap();
        assert_eq!((s.blocks[1], s.scaled_lower_halves), (1, 1), "{name}");
    }
}

/// Quantisers 8 to 15 through the bitstream's 4-bit field. A DC alone
/// dequantises to `d · Q[0] >> 11`, every output `(y + 127) >> 8`: intra 100
/// at q 8 (0x60000) is 19200, so 75 (q 0 would give 12); intra 40 at q 15
/// (0x2C0000) is 56320, so 220 (q 7: 25); inter 5 at q 8 is 960, +4 on 100
/// (q 0: +1); inter -3 at q 15 is -4224, -17 on 100 (q 7: -2).
#[test]
fn quantisers_8_to_15_are_read_whole() {
    let f = decode(
        16,
        16,
        &[
            luma16([[fill(100), fill(100)], [fill(100), fill(100)]]),
            luma16([
                [Block::Intra(Dct::dc(100, 8)), Block::Intra(Dct::dc(40, 15))],
                [
                    Block::Inter {
                        mx: 0,
                        my: 0,
                        dct: Dct::dc(5, 8),
                    },
                    Block::Inter {
                        mx: 0,
                        my: 0,
                        dct: Dct::dc(-3, 15),
                    },
                ],
            ]),
        ],
    )
    .unwrap();
    let g = f[1].y();
    assert_eq!(block(g, 0, 0), [75; 64], "intra q 8");
    assert_eq!(block(g, 1, 0), [220; 64], "intra q 15");
    assert_eq!(block(g, 0, 1), [104; 64], "inter q 8");
    assert_eq!(block(g, 1, 1), [83; 64], "inter q 15");
}

/// The quantiser tables differ in their AC entries: 100 at natural 1 is
/// 4715 at inter quantiser 0 (0x017946) and 4438 at intra quantiser 0
/// (0x016315). Worked by hand, 4715 gives f1 8711, f2 3996, f3 6667 - 3996
/// = 2671, f4 5104 + 2671 - 8711 = -936, so rows round to 18 16 10 4 -4 -10
/// -16 -18; 4438 gives f1 8199, f2 3761, f3 6275 - 3761 = 2514, f4 4804 +
/// 2514 - 8199 = -881, so 17 15 10 3 -3 -10 -15 -17.
#[test]
fn inter_and_intra_blocks_take_their_own_quantisers() {
    let mut ac = Dct::dc(0, 0);
    ac.coefficients[1] = 100;
    let f = decode(
        16,
        16,
        &[
            luma16([[fill(100), fill(0)], [fill(0), fill(0)]]),
            luma16([
                [
                    Block::Inter {
                        mx: 0,
                        my: 0,
                        dct: ac.clone(),
                    },
                    Block::Intra(ac),
                ],
                [Block::Skip, Block::Skip],
            ]),
        ],
    )
    .unwrap();
    assert_eq!(
        block(f[1].y(), 0, 0),
        each_row([118, 116, 110, 104, 96, 90, 84, 82])
    );
    assert_eq!(
        block(f[1].y(), 1, 0),
        each_row([17, 15, 10, 3, 253, 246, 241, 239])
    );
}

/// A 32 by `8 · rows.len()` picture: luma these rows, chroma fills.
fn luma32(rows: Vec<Vec<Block>>) -> Picture {
    let h = rows.len().div_ceil(2);
    Picture {
        y: PlaneSpec::new(rows),
        v: PlaneSpec::grid(2, h, |_, _| fill(9)),
        u: PlaneSpec::grid(2, h, |_, _| fill(9)),
    }
}

/// A type-1 entry at an odd column of an even row is a stray (video1.md,
/// Blocks): refused, where it used to step two columns and leave them as the
/// buffer held them.
#[test]
fn a_type_1_at_an_odd_column_of_an_even_row_is_refused() {
    let pic = luma32(vec![
        vec![fill(1), Block::ScaledLower, fill(4)],
        vec![fill(5), fill(6), fill(7), fill(8)],
    ]);
    let e = decode_err(32, 16, &[pic]);
    assert_eq!(
        (e.field(), e.kind()),
        (
            "block type",
            &Kind::Inconsistent("a stray type-1 entry at an odd column of an even row")
        )
    );
}

/// On an odd row a type-1 entry is a lower half only at a column where the
/// row above decoded a scaled block; anywhere else it is an orphan, refused.
/// Row 1's entry at column 2 sits beside a scaled block (column 0), at
/// column 1 inside one's span but not at its start, and row 3's under a row
/// that decoded none, two rows below one that did.
#[test]
fn a_type_1_on_an_odd_row_with_no_scaled_block_above_is_refused() {
    let scaled = || Block::Scaled(Tile::Fill(5));
    let orphan = Kind::Inconsistent(
        "a stray type-1 entry on an odd row with no scaled block starting above it",
    );
    for (name, rows, h) in [
        (
            "beside",
            vec![
                vec![scaled(), fill(1), fill(2)],
                vec![Block::ScaledLower, Block::ScaledLower],
            ],
            16,
        ),
        (
            "odd column",
            vec![
                vec![scaled(), fill(1), fill(2)],
                vec![fill(3), Block::ScaledLower, fill(4)],
            ],
            16,
        ),
        (
            "two rows down",
            vec![
                vec![scaled(), fill(1), fill(2)],
                vec![Block::ScaledLower, fill(3), fill(4)],
                vec![fill(5), fill(6), fill(7), fill(8)],
                vec![Block::ScaledLower, fill(3), fill(4)],
            ],
            32,
        ),
    ] {
        let e = decode_err(32, h, &[luma32(rows)]);
        assert_eq!((e.field(), e.kind()), ("block type", &orphan), "{name}");
    }
    // The lower half under its own scaled block, and an 8×8 block decoding
    // over the other lower-half position, both decode.
    let pic = luma32(vec![
        vec![scaled(), scaled()],
        vec![Block::ScaledLower, fill(3), fill(4)],
    ]);
    let f = &decode(32, 16, &[pic]).unwrap()[0];
    for (bx, by, c) in [(0, 0, 5), (1, 1, 5), (2, 1, 3), (3, 1, 4), (3, 0, 5)] {
        assert_eq!(block(f.y(), bx, by), [c; 64], "block ({bx}, {by})");
    }
}

/// The trait's contract (video.rs): after a refused frame the next packet
/// decodes as on a decoder that never saw it. The refused frame writes 97
/// over luma rows 8-15 before code 10 stops it; the next frame's row 1 is a
/// lone type-1 entry, which writes nothing, so a decoder that let it through
/// would show the 97s on one decoder and zeros on the other.
#[test]
fn a_frame_after_a_refusal_decodes_as_if_it_never_came() {
    let key = luma16([[fill(10), fill(20)], [fill(30), fill(40)]]);
    let bad = luma16([[fill(99), fill(98)], [fill(97), Block::Code(10)]]);
    let stray = Picture {
        y: PlaneSpec::new(vec![vec![fill(1), fill(2)], vec![Block::ScaledLower]]),
        v: PlaneSpec::new(vec![vec![fill(3)]]),
        u: PlaneSpec::new(vec![vec![fill(4)]]),
    };
    let packet = |p: &Picture| writer::packet(16, 16, p);
    let outcome = |pics: &[&Picture]| {
        let mut d: Box<dyn VideoDecoder> = Box::new(decoder(16, 16));
        let mut last = None;
        for p in pics {
            last = Some(match d.decode(&packet(p), false) {
                Ok(f) => Ok(f.clone()),
                Err(e) => Err(e.to_string()),
            });
        }
        last.unwrap()
    };
    let saw = outcome(&[&key, &bad, &stray]);
    let never = outcome(&[&key, &stray]);
    assert_eq!(saw, never);
    assert!(saw.is_err(), "the lone type-1 entry is refused");
    assert!(
        outcome(&[&key, &bad]).is_err(),
        "the refused frame is refused"
    );
}

#[test]
fn codes_10_to_15_are_refused() {
    for code in 10..=15u8 {
        let mut pic = luma16([[Block::Code(code), fill(1)], [fill(2), fill(3)]]);
        if code >= 12 {
            // 12-15 come only through one value for all
            pic.y = PlaneSpec::grid(2, 2, |_, _| Block::Code(code)).coded(Coding::OneForAll);
        }
        let e = decode_err(16, 16, &[pic]);
        assert_eq!(e.field(), "block type", "{code}");
        assert_eq!(
            e.kind(),
            &Kind::OutOfRange {
                value: i64::from(code),
                min: 0,
                max: 9
            }
        );
    }
}

#[test]
fn a_scaled_sub_type_outside_3_5_6_8_9_is_refused() {
    for s in [0u8, 1, 2, 4, 7, 10, 11, 12, 15] {
        let mut y = PlaneSpec::new(vec![
            vec![Block::Scaled(Tile::Code(s))],
            vec![Block::ScaledLower],
        ]);
        if s >= 12 {
            y = y.coded(Coding::OneForAll);
        }
        let pic = Picture {
            y,
            v: PlaneSpec::new(vec![vec![fill(0)]]),
            u: PlaneSpec::new(vec![vec![fill(0)]]),
        };
        let e = decode_err(16, 16, &[pic]);
        assert_eq!(e.field(), "scaled block's sub-type", "{s}");
        assert!(matches!(e.kind(), Kind::Inconsistent(_)));
    }
}

#[test]
fn a_run_block_past_64_positions_is_refused() {
    let same = |len| Run::Same { len, colour: 1 };
    let run = RunBlock {
        scan: 0,
        runs: vec![same(16), same(16), same(16), same(1), same(16)],
        last: None,
    };
    let e = decode_err(
        16,
        16,
        &[luma16([[Block::Run(run), fill(1)], [fill(2), fill(3)]])],
    );
    assert_eq!(e.field(), "run block");
    assert_eq!(e.kind(), &Kind::Inconsistent("its runs pass 64 positions"));
}

// ---- The bundles across rows, the coders, the codings -----------------------

/// A 64 by 48 picture of every block that needs no reference, decoded with
/// table-0 coders and plain per-row refills, then again coded every other
/// way the page allows: other code tables with heads and interleaves, one
/// value for all, type repeats, refills that run rows ahead. Every packet
/// differs and every decode is the same.
#[test]
fn every_coding_of_the_same_picture_decodes_the_same() {
    let colours: Vec<u8> = (0..64).map(|i| (i * 37 % 251) as u8).collect();
    let pick = |bx: usize, by: usize| -> Block {
        if by == 5 {
            // eight of a type: a literal and a repeat of 4 when repeats are on
            return fill(77);
        }
        match (bx + 3 * by) % 7 {
            0 | 1 => fill((bx * 16 + by) as u8),
            2 => Block::Raw(ramp((bx + by) as u8)),
            3 => Block::Pattern {
                colours: [bx as u8, 255 - by as u8],
                rows: [0x13, 0x57, 0x9b, 0xdf, 0x24, 0x68, 0xac, 0xe0],
            },
            4 => Block::Run(RunBlock {
                scan: ((bx + by) % 16) as u8,
                runs: vec![
                    Run::Same { len: 9, colour: 3 },
                    Run::Each(colours[..13].to_vec()),
                    Run::Same { len: 16, colour: 9 },
                    Run::Same {
                        len: 16,
                        colour: 200,
                    },
                    Run::Each(colours[20..29].to_vec()),
                ],
                last: Some(66),
            }),
            5 => fill(5),
            _ => {
                let mut d = Dct::dc(500 + 10 * bx as i16, (by % 16) as u8);
                d.coefficients[9] = -5;
                d.coefficients[63] = 2;
                Block::Intra(d)
            }
        }
    };
    // A 4 by 3 chroma grid: scaled blocks on row 0, their lower halves on
    // row 1, and the odd grid's last row coded 8 by 8, as the discs do.
    let chroma = |seed: u8| {
        let scaled = |k: u8| Block::Scaled(Tile::Fill(seed.wrapping_add(k)));
        PlaneSpec::new(vec![
            vec![scaled(0), scaled(1)],
            vec![Block::ScaledLower, Block::ScaledLower],
            vec![
                fill(seed),
                Block::Raw(ramp(seed)),
                fill(seed),
                Block::Raw(ramp(1)),
            ],
        ])
    };
    let base = Picture {
        y: PlaneSpec::grid(8, 6, pick),
        v: chroma(30),
        u: chroma(60),
    };
    let reference = decode(64, 48, std::slice::from_ref(&base))
        .unwrap()
        .remove(0);

    let coders = [
        CoderSpec::Head {
            table: 5,
            head: vec![6, 9],
        },
        CoderSpec::Passes {
            table: 2,
            passes: 2,
            bits: vec![true, false, true, true, false, true],
        },
    ];
    let mut variants: Vec<(&str, Picture)> = Vec::new();
    for (name, coding, refill) in [
        ("one for all", Coding::OneForAll, Refill::PerRow),
        ("repeats", Coding::Repeats, Refill::PerRow),
        ("ahead", Coding::Plain, Refill::Ahead),
        ("repeats ahead", Coding::Repeats, Refill::Ahead),
    ] {
        let mut p = base.clone();
        for plane in [&mut p.y, &mut p.v, &mut p.u] {
            *plane = plane.clone().coded(coding).refill(refill);
        }
        variants.push((name, p));
    }
    let mut p = base.clone();
    for plane in [&mut p.y, &mut p.v, &mut p.u] {
        for (i, c) in plane.coders.iter_mut().enumerate() {
            *c = match i % 5 {
                0 => coders[0].clone(),
                1 => coders[1].clone(),
                2 => CoderSpec::Passes {
                    table: (i % 15 + 1) as u8,
                    passes: 4,
                    bits: (0..40).map(|k| (k * 7 + i) % 3 == 0).collect(),
                },
                3 => CoderSpec::Head {
                    table: 15,
                    head: vec![15, 0, 7, 8, 3, 12, 1, 9],
                },
                _ => CoderSpec::Passes {
                    table: 9,
                    passes: 3,
                    bits: vec![true; 24],
                },
            };
        }
    }
    variants.push(("other coders", p));

    let plain = writer::packet(64, 48, &base);
    for (name, pic) in &variants {
        let packet = writer::packet(64, 48, pic);
        assert_ne!(packet, plain, "{name} wrote the plain packet");
        let mut d = decoder(64, 48);
        d.count_into(true);
        let got = d.decode_packet(&packet).unwrap();
        assert_eq!(got, &reference, "{name}");
        let s = d.stats().unwrap();
        if *name == "ahead" {
            assert!(s.refills[plane::TYPES] < 6 + 3 + 3, "{name}: {s}");
        }
    }
}

/// A refill may serve several rows; its values wait until they are used up
/// (video1.md's Giants frame 1 refills TYPES once for four rows).
#[test]
fn one_refill_serves_several_rows() {
    let pic = Picture {
        y: PlaneSpec::grid(4, 6, |bx, by| fill((bx + 4 * by) as u8)).refill(Refill::Ahead),
        v: PlaneSpec::grid(2, 3, |_, _| fill(1)),
        u: PlaneSpec::grid(2, 3, |_, _| fill(2)),
    };
    let mut d = decoder(32, 48);
    d.count_into(true);
    let f = d.decode_packet(&writer::packet(32, 48, &pic)).unwrap();
    for by in 0..6 {
        for bx in 0..4 {
            assert_eq!(block(f.y(), bx, by), [(bx + 4 * by) as u8; 64]);
        }
    }
    let s = d.stats().unwrap();
    // luma: one TYPES and one COLOURS refill for all six rows; chroma one
    // a row each
    assert_eq!(s.refills[plane::TYPES], 1 + 3 + 3);
    assert_eq!(s.refills[plane::COLOURS], 1 + 3 + 3);
}

// ---- Edges, motion range, plane order ---------------------------------------

/// 1040 by 620: luma 130 by 78 blocks, the last block row half shown
/// (rows 616-623 decoded, 616-619 shown); chroma 65 by 39, both odd, its
/// scaled blocks at column 64 and on row 38 writing 8 pixels past the grid
/// (decoded as FFmpeg does, video1.md, Edges). Then motion from the half
/// row (allowed: the source lies inside the grid) and one past it (refused).
#[test]
fn a_size_that_is_not_whole_blocks() {
    let colour = |bx: usize, by: usize| (bx / 2 + 7 * (by / 2)) as u8;
    let chroma = |base: u8| {
        PlaneSpec::new(
            (0..39)
                .map(|by| {
                    (0..65)
                        .step_by(2)
                        .map(|bx| {
                            if by % 2 == 0 {
                                Block::Scaled(Tile::Fill(colour(bx, by).wrapping_add(base)))
                            } else {
                                Block::ScaledLower
                            }
                        })
                        .collect()
                })
                .collect(),
        )
    };
    let key = Picture {
        y: PlaneSpec::grid(130, 78, |_, by| fill(by as u8)),
        v: chroma(0),
        u: chroma(100),
    };
    let skip_luma = |f: &dyn Fn(usize, usize) -> Block| PlaneSpec::grid(130, 78, f);
    let skip_chroma = || PlaneSpec::grid(65, 39, |_, _| Block::Skip);
    let inter = Picture {
        y: skip_luma(&|bx, by| match (bx, by) {
            (1, 76) => Block::Motion { mx: 0, my: 8 },
            (129, 77) => Block::Motion { mx: -8, my: -8 },
            _ => Block::Skip,
        }),
        v: skip_chroma(),
        u: skip_chroma(),
    };
    let mut d = decoder(1040, 620);
    d.count_into(true);
    let f = d
        .decode_packet(&writer::packet(1040, 620, &key))
        .unwrap()
        .clone();
    assert_eq!((f.y().width(), f.y().height()), (1040, 620));
    assert_eq!((f.u().width(), f.u().height()), (520, 310));
    assert_eq!((f.v().width(), f.v().height()), (520, 310));
    for y in [0, 7, 8, 615, 616, 619] {
        assert!(
            f.y().row(y).iter().all(|&p| p == (y / 8) as u8),
            "luma row {y}"
        );
    }
    for y in [0, 15, 16, 287, 288, 303, 304, 309] {
        for x in [0, 15, 16, 511, 512, 519] {
            let c = colour(2 * (x / 16), 2 * (y / 16));
            assert_eq!(f.v().row(y)[x], c, "V at ({x}, {y})");
            assert_eq!(f.u().row(y)[x], c.wrapping_add(100), "U at ({x}, {y})");
        }
    }
    let s = d.stats().unwrap();
    assert_eq!(
        s.scaled_at_right_edge,
        2 * 20,
        "column 64 on rows 0, 2 .. 38"
    );
    assert_eq!(
        s.scaled_at_bottom_edge,
        2 * 33,
        "row 38, columns 0, 2 .. 64"
    );

    let g = d.decode_packet(&writer::packet(1040, 620, &inter)).unwrap();
    // rows 616-623 (colour 77) copied up to 608-615 at columns 8-15
    assert_eq!(block(g.y(), 1, 76), [77; 64]);
    assert_eq!(block(g.y(), 0, 76), [76; 64]);
    // the bottom-right block from (1024, 608): colour 76, shown to row 619
    for y in 616..620 {
        assert!(g.y().row(y)[1032..].iter().all(|&p| p == 76), "row {y}");
    }

    let past = Picture {
        y: skip_luma(&|bx, by| match (bx, by) {
            (0, 76) => Block::Motion { mx: 0, my: 9 },
            _ => Block::Skip,
        }),
        v: skip_chroma(),
        u: skip_chroma(),
    };
    let e = d
        .decode_packet(&writer::packet(1040, 620, &past))
        .unwrap_err();
    assert_eq!(e.field(), "motion source");
}

/// A source exactly at the grid's edges is fine; a pixel past any edge is
/// refused.
#[test]
fn motion_at_the_grids_edges() {
    let key = luma16([[fill(1), fill(2)], [fill(3), fill(4)]]);
    let ok = luma16([
        [
            Block::Motion { mx: 0, my: 8 },
            Block::Motion { mx: -8, my: 0 },
        ],
        [
            Block::Motion { mx: 8, my: -8 },
            Block::Motion { mx: -8, my: -8 },
        ],
    ]);
    let f = decode(16, 16, &[key.clone(), ok]).unwrap();
    assert_eq!(block(f[1].y(), 0, 0), [3; 64]);
    assert_eq!(block(f[1].y(), 1, 0), [1; 64]);
    assert_eq!(block(f[1].y(), 0, 1), [2; 64]);
    assert_eq!(block(f[1].y(), 1, 1), [1; 64]);
    for (at, mx, my) in [
        ((0, 0), -1, 0),
        ((0, 0), 0, -1),
        ((1, 0), 1, 0),
        ((0, 1), 0, 1),
        ((1, 1), 1, 1),
        ((0, 0), -15, -15),
        ((1, 1), 15, 15),
    ] {
        let rows: [[Block; 2]; 2] = std::array::from_fn(|by| {
            std::array::from_fn(|bx| {
                if (bx, by) == at {
                    Block::Motion { mx, my }
                } else {
                    Block::Skip
                }
            })
        });
        let e = decode_err(16, 16, &[key.clone(), luma16(rows)]);
        assert_eq!(e.field(), "motion source", "{at:?} {mx} {my}");
        assert_eq!(
            e.kind(),
            &Kind::Inconsistent("the source block lies outside the plane's grid")
        );
    }
    // An odd grid's buffer is rounded up to an even block count (mod.rs's
    // buffer); a source in that padding is still outside the grid (video1.md,
    // Range). 16 by 16's chroma grid is 1 by 1 in a 2 by 2 buffer.
    let skips = || [[Block::Skip, Block::Skip], [Block::Skip, Block::Skip]];
    for (mx, my) in [(1, 0), (8, 0), (0, 1), (0, 8)] {
        let pic = pic16(skips(), Block::Motion { mx, my }, Block::Skip);
        let e = decode_err(16, 16, &[key.clone(), pic]);
        assert_eq!(e.field(), "motion source", "V ({mx}, {my})");
        assert_eq!(
            e.kind(),
            &Kind::Inconsistent("the source block lies outside the plane's grid")
        );
    }
    // inter and residue take the same check
    for b in [
        Block::Inter {
            mx: -1,
            my: 0,
            dct: Dct::dc(0, 0),
        },
        Block::Residue {
            mx: 0,
            my: -1,
            residue: Residue {
                start: 0,
                budget: 0,
                values: [0; 64],
            },
        },
    ] {
        let e = decode_err(
            16,
            16,
            &[
                key.clone(),
                luma16([[b, Block::Skip], [Block::Skip, Block::Skip]]),
            ],
        );
        assert_eq!(e.field(), "motion source");
    }
}

/// The first coded chroma plane is the output's V, the second its U, and
/// the frame writes Y, U, V.
#[test]
fn the_first_chroma_plane_is_v() {
    let pic = pic16([[fill(1), fill(1)], [fill(1), fill(1)]], fill(50), fill(60));
    let f = &decode(16, 16, &[pic]).unwrap()[0];
    assert_eq!(f.v().row(0), &[50; 8]);
    assert_eq!(f.u().row(0), &[60; 8]);
    let mut out = Vec::new();
    f.write_i420(&mut out);
    assert_eq!(out.len(), 256 + 64 + 64);
    assert_eq!((out[0], out[256], out[320]), (1, 60, 50));
}

/// A packet's lead word is the byte where the luma plane ends; the decoder
/// reads it only as a cross-check, and the writer sets it right.
#[test]
fn the_lead_word_and_the_packets_end() {
    let pic = luma16([[fill(1), Block::Raw(ramp(0))], [fill(2), fill(3)]]);
    let packet = writer::packet(16, 16, &pic);
    let mut d = decoder(16, 16);
    d.count_into(true);
    d.decode_packet(&packet).unwrap();
    let s = d.stats().unwrap();
    assert_eq!(
        (
            s.lead_word_mismatches,
            s.packets_not_ending_at_the_third_plane
        ),
        (0, 0)
    );
    // a wrong lead word decodes the same, counted
    let mut bad = packet.clone();
    put_u32(&mut bad, 0, 4);
    let mut e = decoder(16, 16);
    e.count_into(true);
    e.decode_packet(&bad).unwrap();
    assert_eq!(e.stats().unwrap().lead_word_mismatches, 1);
    // words past the third plane are left alone, counted
    let mut long = packet;
    long.extend([0; 8]);
    d.decode_packet(&long).unwrap();
    assert_eq!(d.stats().unwrap().packets_not_ending_at_the_third_plane, 1);
}

// ---- Refusals ----------------------------------------------------------------

#[test]
fn other_revisions_are_refused_by_name() {
    for rev in [b'b', b'd', b'f', b'g', b'h', b'k', b'j', 0] {
        let e = Decoder::new(rev, 16, 16, 0).unwrap_err();
        assert_eq!(
            e.kind(),
            &Kind::UnsupportedRevision {
                family: Family::Bink1,
                revision: rev
            }
        );
        assert_eq!(e.layer(), Layer::Video1);
    }
}

/// A Bink 2 header is refused under its own family, through `for_header` and
/// the module's `open` alike. KB2i with flags 0 is the case `Decoder::new`
/// alone would take, its revision byte being `i`.
#[test]
fn a_bink_2_header_is_refused_by_its_own_family() {
    use crate::fixtures::{FrameSpec, Movie};
    for rev in *b"fgi" {
        let bytes = Movie::new(Family::Bink2, rev, 16, 16)
            .frame(FrameSpec::new(true, vec![], vec![0; 4]))
            .build();
        let h = Header::read(&bytes, bytes.len() as u64).unwrap();
        let want = Kind::UnsupportedRevision {
            family: Family::Bink2,
            revision: rev,
        };
        let e = Decoder::for_header(&h).unwrap_err();
        assert_eq!((e.kind(), e.layer()), (&want, Layer::Video1));
        let Err(e) = open(&h) else {
            panic!("video1::open took KB2{}", rev as char)
        };
        assert_eq!(e.kind(), &want);
    }
}

#[test]
fn every_set_flag_bit_is_refused_by_name() {
    for (flags, name) in [
        (FLAG_ALPHA, "alpha plane"),
        (FLAG_GRAYSCALE, "grayscale"),
        (1 << 28, "scaling"),
        (1 << 29, "scaling"),
        (1 << 30, "scaling"),
        (FLAG_ALPHA | 1, "alpha plane"),
        (FLAG_GRAYSCALE | FLAG_SCALING, "grayscale"),
        (1, "video flag bit 0"),
        (0x10, "video flag bit 4"),
        (1 << 31, "video flag bit 31"),
        (0x0040_0000 | 0x8000_0000, "video flag bit 22"),
    ] {
        let e = Decoder::new(b'i', 16, 16, flags).unwrap_err();
        assert_eq!(e.field(), "video flags", "{flags:#x}");
        assert_eq!(e.kind(), &Kind::Unsupported(name), "{flags:#x}");
    }
}

#[test]
fn an_odd_or_out_of_range_size_is_refused() {
    let e = Decoder::new(b'i', 17, 16, 0).unwrap_err();
    assert_eq!(
        (e.field(), e.kind()),
        ("width", &Kind::Unsupported("an odd width"))
    );
    let e = Decoder::new(b'i', 16, 1039, 0).unwrap_err();
    assert_eq!(
        (e.field(), e.kind()),
        ("height", &Kind::Unsupported("an odd height"))
    );
    for (w, h, field) in [
        (0, 16, "width"),
        (16, 0, "height"),
        (4098, 16, "width"),
        (16, 4098, "height"),
    ] {
        let e = Decoder::new(b'i', w, h, 0).unwrap_err();
        assert_eq!(e.field(), field);
        assert!(matches!(
            e.kind(),
            Kind::OutOfRange {
                min: 1,
                max: 4096,
                ..
            }
        ));
    }
    assert!(Decoder::new(b'i', 4096, 2, 0).is_ok());
}

#[test]
fn a_packet_that_runs_out_is_refused() {
    let mut d = decoder(16, 16);
    let e = d.decode_packet(&[]).unwrap_err();
    assert_eq!((e.field(), e.kind()), ("lead word", &Kind::Truncated));
    let pic = luma16([[fill(1), Block::Raw(ramp(0))], [fill(2), fill(3)]]);
    let packet = writer::packet(16, 16, &pic);
    let lead = u32::from_le_bytes(packet[..4].try_into().unwrap()) as usize;
    // cut after luma, and cut one word short of the end
    for cut in [lead, packet.len() - 4, 6] {
        let e = d.decode_packet(&packet[..cut]).unwrap_err();
        assert_eq!(e.kind(), &Kind::Truncated, "cut at {cut}");
    }
    d.decode_packet(&packet).unwrap();
}

#[test]
fn a_block_that_needs_a_previous_frame_is_refused_in_the_first() {
    for b in [
        Block::Skip,
        Block::Motion { mx: 0, my: 0 },
        Block::Inter {
            mx: 0,
            my: 0,
            dct: Dct::dc(0, 0),
        },
        Block::Residue {
            mx: 0,
            my: 0,
            residue: Residue {
                start: 0,
                budget: 0,
                values: [0; 64],
            },
        },
    ] {
        let e = decode_err(16, 16, &[luma16([[fill(1), b], [fill(2), fill(3)]])]);
        assert_eq!(e.field(), "reference frame");
    }
}

/// Taking from a bundle that a refill closed, or never filled, is refused.
#[test]
fn a_take_from_a_closed_or_empty_bundle_is_refused() {
    let mut w = crate::bits::BitWriter::new();
    w.put(32, 0);
    let mut p = writer::PlaneWriter::new(&mut w, 16, 2, 2);
    p.coders(&vec![CoderSpec::Table0; 23]);
    // row 0: two fills, but COLOURS sends one value then nothing; the rest close
    p.refill(plane::TYPES, &[6, 6], Coding::Plain);
    p.count(plane::SUBTYPES, 0);
    p.refill(plane::COLOURS, &[9], Coding::Plain);
    for b in 3..9 {
        p.count(b, 0);
    }
    p.bits().align_to(32);
    let bytes = w.finish_words();
    let e = decoder(16, 16).decode_packet(&bytes).unwrap_err();
    assert_eq!(e.field(), "COLOURS bundle");
    assert_eq!(
        e.kind(),
        &Kind::Inconsistent("a block took from an empty or closed bundle")
    );
    // TYPES closed at row 0: the first block has no type
    let mut w = crate::bits::BitWriter::new();
    w.put(32, 0);
    let mut p = writer::PlaneWriter::new(&mut w, 16, 2, 2);
    p.coders(&vec![CoderSpec::Table0; 23]);
    for b in 0..9 {
        p.count(b, 0);
    }
    let e = decoder(16, 16)
        .decode_packet(&w.finish_words())
        .unwrap_err();
    assert_eq!(e.field(), "TYPES bundle");
}

/// A frame that fails leaves the reference alone: the next frame's skips
/// copy the last good one.
#[test]
fn a_failed_frame_keeps_the_last_good_reference() {
    let mut d = decoder(16, 16);
    let key = luma16([[fill(10), fill(20)], [fill(30), fill(40)]]);
    d.decode_packet(&writer::packet(16, 16, &key)).unwrap();
    let bad = luma16([[fill(99), Block::Code(10)], [fill(99), fill(99)]]);
    assert!(d.decode_packet(&writer::packet(16, 16, &bad)).is_err());
    let skip = pic16(
        [[Block::Skip, Block::Skip], [Block::Skip, Block::Skip]],
        Block::Skip,
        Block::Skip,
    );
    let f = d.decode_packet(&writer::packet(16, 16, &skip)).unwrap();
    assert_eq!(block(f.y(), 0, 0), [10; 64]);
    assert_eq!(block(f.y(), 1, 1), [40; 64]);
}

// ---- A whole movie ------------------------------------------------------------

/// A keyframe of fill and raw blocks and an inter frame of skip and motion
/// blocks, laid out by the container writer, read back through the header,
/// the frame split and the crate's video seam.
#[test]
fn a_whole_movie_round_trips_through_the_container() {
    let key_luma = |bx: usize, by: usize| {
        if (bx + by).is_multiple_of(2) {
            fill((10 * (bx + 4 * by)) as u8)
        } else {
            Block::Raw(ramp((bx * 64) as u8))
        }
    };
    let key = Picture {
        y: PlaneSpec::grid(4, 4, key_luma),
        v: PlaneSpec::grid(2, 2, |bx, by| fill((bx + 2 * by) as u8)),
        u: PlaneSpec::grid(2, 2, |bx, _| Block::Raw(ramp(bx as u8))),
    };
    let inter = Picture {
        // every block copies the one to its left (the first column skips)
        y: PlaneSpec::grid(4, 4, |bx, _| {
            if bx == 0 {
                Block::Skip
            } else {
                Block::Motion { mx: -8, my: 0 }
            }
        }),
        v: PlaneSpec::grid(2, 2, |_, by| {
            if by == 0 {
                Block::Motion { mx: 0, my: 8 }
            } else {
                Block::Skip
            }
        }),
        u: PlaneSpec::grid(2, 2, |_, _| Block::Skip),
    };
    let bytes = writer::movie(32, 32, &[key, inter]);
    let header = Header::read(&bytes, bytes.len() as u64).unwrap();
    assert_eq!(header.frame_count(), 2);
    let mut dec = crate::video::open(&header).unwrap();
    let mut frames = Vec::new();
    for fe in header.frames() {
        let fe = fe.unwrap();
        let parts = header
            .split_frame(
                fe.index,
                &bytes[fe.range.start as usize..fe.range.end as usize],
            )
            .unwrap();
        frames.push(dec.decode(parts.video(), fe.keyframe).unwrap().clone());
    }
    let want_key = |bx: usize, by: usize| -> [u8; 64] {
        if (bx + by).is_multiple_of(2) {
            [(10 * (bx + 4 * by)) as u8; 64]
        } else {
            ramp((bx * 64) as u8)
        }
    };
    for by in 0..4 {
        for bx in 0..4 {
            assert_eq!(block(frames[0].y(), bx, by), want_key(bx, by));
            let from = if bx == 0 { 0 } else { bx - 1 };
            assert_eq!(
                block(frames[1].y(), bx, by),
                want_key(from, by),
                "({bx}, {by})"
            );
        }
    }
    for by in 0..2 {
        for bx in 0..2 {
            assert_eq!(block(frames[0].v(), bx, by), [(bx + 2 * by) as u8; 64]);
            assert_eq!(block(frames[1].v(), bx, by), [(bx + 2) as u8; 64]);
            assert_eq!(block(frames[0].u(), bx, by), ramp(bx as u8));
            assert_eq!(block(frames[1].u(), bx, by), ramp(bx as u8));
        }
    }
}

#[test]
fn the_heap_bound_covers_the_buffers() {
    for (w, h) in [
        (16u32, 16u32),
        (1040, 620),
        (1280, 720),
        (4096, 4096),
        (2, 2),
    ] {
        let d = decoder(w, h);
        let frames: usize = d
            .frames
            .iter()
            .flat_map(|f| f.planes().iter())
            .map(|p| p.data().len())
            .sum();
        let bundles: usize = (0..plane::BUNDLES)
            .map(|b| 2 * ((1usize << d.luma.widths[b]) - 1))
            .sum();
        let (w, h) = (w as usize, h as usize);
        assert!(frames + bundles <= bound(w, h), "{w}x{h}");
        assert!(bound(w, h) <= frames + bundles + 4096, "{w}x{h}");
    }
}

/// At the cap, by hand: luma 512 by 512 blocks and chroma 256 by 256 make
/// two frames of 2 · 64 · (262,144 + 2 · 65,536) = 50,331,648 bytes; the
/// count widths at 4096 are 10 (six bundles), 16 (COLOURS), 13 (PATTERNS)
/// and 15 (RUNS), so 2 · (6 · 1023 + 65,535 + 8191 + 32,767) = 225,262; plus
/// 4096.
#[test]
fn the_heap_bound_at_the_cap_by_hand() {
    use crate::fixtures::{FrameSpec, Movie};
    let bytes = Movie::new(Family::Bink1, b'i', 4096, 4096)
        .frame(FrameSpec::new(true, vec![], vec![0; 4]))
        .build();
    let h = Header::read(&bytes, bytes.len() as u64).unwrap();
    assert_eq!(heap_bound(&h), 50_561_006);
}

// ---- The counters behind the disc run's page facts --------------------------

/// The PUT and ADD wraps and the residue's past-127 count, each at its edge.
///
/// PUT: 46 at natural 1 (intra q 0) gives rows 8 7 5 2 -2 -5 -7 -8, four
/// outside 0..255 a row (32); DC 2044 is 255 everywhere and DC 0 is 0
/// everywhere (none); DC 2047 is 256 everywhere (64). ADD: the same AC at
/// inter q 0 on 250 gives 258 257 255 ... (two a row, 16), on 3 gives 11 10
/// 8 5 1 -2 -4 -5 (three a row, 24), and DC -3 at q 7 (-2) on 2 gives exactly
/// 0 (none). The residue -200, 128 and 127 has two past 127.
#[test]
fn the_wrap_counters_count_at_their_edges() {
    let mut ac = Dct::dc(0, 0);
    ac.coefficients[1] = 46;
    let intra = luma16([
        [Block::Intra(ac.clone()), Block::Intra(Dct::dc(2044, 0))],
        [Block::Intra(Dct::dc(2047, 0)), Block::Intra(Dct::dc(0, 0))],
    ]);
    let mut d = decoder(16, 16);
    d.count_into(true);
    let f = d.decode_packet(&writer::packet(16, 16, &intra)).unwrap();
    assert_eq!(block(f.y(), 1, 0), [255; 64]);
    assert_eq!(block(f.y(), 0, 1), [0; 64], "256 wraps to 0");
    assert_eq!(d.stats().unwrap().put_wraps, 32 + 64);

    let mut d = decoder(16, 16);
    d.count_into(true);
    let key = luma16([[fill(250), fill(3)], [fill(2), fill(100)]]);
    d.decode_packet(&writer::packet(16, 16, &key)).unwrap();
    let inter = |dct| Block::Inter { mx: 0, my: 0, dct };
    let residue = Residue {
        start: 7,
        budget: 127,
        values: values(&[(0, -200), (1, 128), (2, 127)]),
    };
    let pic = luma16([
        [inter(ac.clone()), inter(ac)],
        [
            inter(Dct::dc(-3, 7)),
            Block::Residue {
                mx: 0,
                my: 0,
                residue,
            },
        ],
    ]);
    let f = d.decode_packet(&writer::packet(16, 16, &pic)).unwrap();
    assert_eq!(block(f.y(), 0, 1), [0; 64]);
    // As signed bytes (video1.md, The residue coder): -200 starts at -128,
    // its refinement at 64 wraps -192 to +64 and the one at 8 makes +72;
    // +128 wraps to -128 at its start; +127 starts at mask 64 and never wraps.
    assert_eq!(
        &f.y().row(8)[8..11],
        &[172, 228, 227],
        "100 + 72, - 128, + 127"
    );
    let s = d.stats().unwrap();
    assert_eq!((s.add_wraps, s.put_wraps), (16 + 24, 0));
    assert_eq!(
        s.residue_wraps, 2,
        "the refinement of -200 at 64, the start of 128"
    );
}

/// Refills and their one-for-all path by bundle, coders by how their map
/// is coded, scaled sub-types, blocks by code. A 32 by 16 picture: luma two
/// scaled fills of one colour, coded one for all (TYPES twice, SUBTYPES and
/// COLOURS once each); V a run block of four equal runs coded one for all
/// (RUNS takes it, TYPES and COLOURS can't) and a fill; U two plain fills
/// through a 3-pass TYPES coder and a head COLOUR_LOW coder.
#[test]
fn the_refill_and_coder_counters() {
    let run = RunBlock {
        scan: 0,
        runs: (0..4)
            .map(|k| Run::Same {
                len: 16,
                colour: 10 + k,
            })
            .collect(),
        last: None,
    };
    let pic = Picture {
        y: PlaneSpec::new(vec![
            vec![Block::Scaled(Tile::Fill(5)), Block::Scaled(Tile::Fill(5))],
            vec![Block::ScaledLower, Block::ScaledLower],
        ])
        .coded(Coding::OneForAll),
        v: PlaneSpec::new(vec![vec![Block::Run(run), fill(9)]]).coded(Coding::OneForAll),
        u: PlaneSpec::new(vec![vec![fill(1), fill(2)]])
            .coder(
                writer::CODER_TYPES,
                CoderSpec::Passes {
                    table: 2,
                    passes: 3,
                    bits: vec![true, false, false, true, true, false, true],
                },
            )
            .coder(
                writer::CODER_COLOUR_LOW,
                CoderSpec::Head {
                    table: 5,
                    head: vec![2, 1],
                },
            ),
    };
    let mut d = decoder(32, 16);
    d.count_into(true);
    d.decode_packet(&writer::packet(32, 16, &pic)).unwrap();
    let s = d.stats().unwrap();
    use plane::{COLOURS, RUNS, SUBTYPES, TYPES};
    let mut refills = [0; plane::BUNDLES];
    let mut one = [0; plane::BUNDLES];
    (refills[TYPES], one[TYPES]) = (4, 2);
    (refills[SUBTYPES], one[SUBTYPES]) = (1, 1);
    (refills[COLOURS], one[COLOURS]) = (3, 1);
    (refills[RUNS], one[RUNS]) = (1, 1);
    assert_eq!((s.refills, s.one_for_all), (refills, one));
    assert_eq!(
        (s.coders_table0, s.coders_head, s.coders_passes),
        (67, 1, [0, 0, 1, 0])
    );
    let mut subtypes = [0; 16];
    subtypes[6] = 2;
    assert_eq!(s.subtypes, subtypes);
    let mut blocks = [0; 16];
    (blocks[1], blocks[3], blocks[6]) = (2, 1, 3);
    assert_eq!(s.blocks, blocks);
    assert_eq!((s.scaled_lower_halves, s.frames, s.planes), (2, 1, 3));
}

/// Motion sources are counted once they pass the grid check, one a motion,
/// residue or inter block; a refused one isn't.
#[test]
fn the_motion_and_block_counters() {
    let mut d = decoder(16, 16);
    d.count_into(true);
    let key = luma16([[fill(1), fill(2)], [fill(3), fill(4)]]);
    d.decode_packet(&writer::packet(16, 16, &key)).unwrap();
    let run = RunBlock {
        scan: 5,
        runs: vec![Run::Same { len: 16, colour: 7 }; 4],
        last: None,
    };
    let pic = luma16([
        [
            Block::Motion { mx: 0, my: 0 },
            Block::Inter {
                mx: 0,
                my: 0,
                dct: Dct::dc(0, 0),
            },
        ],
        [
            Block::Residue {
                mx: 0,
                my: 0,
                residue: Residue {
                    start: 0,
                    budget: 0,
                    values: [0; 64],
                },
            },
            Block::Run(run),
        ],
    ]);
    d.decode_packet(&writer::packet(16, 16, &pic)).unwrap();
    let s = d.stats().unwrap();
    assert_eq!(s.motion_sources, 3);
    let mut blocks = [0; 16];
    (blocks[2], blocks[3], blocks[4], blocks[6], blocks[7]) = (1, 1, 1, 4 + 2 + 2, 1);
    assert_eq!(s.blocks, blocks);
    let past = luma16([
        [
            Block::Motion { mx: 0, my: 0 },
            Block::Motion { mx: 1, my: 0 },
        ],
        [Block::Skip, Block::Skip],
    ]);
    d.decode_packet(&writer::packet(16, 16, &past)).unwrap_err();
    assert_eq!(d.stats().unwrap().motion_sources, 4);
}

/// A plane whose COLOURS refill sends one value more than its blocks take
/// ends with it queued, counted; the writer's own packets leave none.
#[test]
fn a_value_left_queued_is_counted() {
    let mut w = crate::bits::BitWriter::new();
    w.put(32, 0);
    let mut p = writer::PlaneWriter::new(&mut w, 16, 2, 2);
    p.coders(&vec![CoderSpec::Table0; 23]);
    // row 0: two fills, five colours; row 1: two fills from those left
    p.refill(plane::TYPES, &[6, 6], Coding::Plain);
    p.count(plane::SUBTYPES, 0);
    p.refill(plane::COLOURS, &[1, 2, 3, 4, 5], Coding::Plain);
    for b in 3..9 {
        p.count(b, 0);
    }
    p.refill(plane::TYPES, &[6, 6], Coding::Plain);
    p.bits().align_to(32);
    for _ in 0..2 {
        let mut c = writer::PlaneWriter::new(&mut w, 8, 1, 1);
        c.plane(&PlaneSpec::new(vec![vec![fill(9)]]));
    }
    let bytes = w.finish_words();
    let mut d = decoder(16, 16);
    d.count_into(true);
    let f = d.decode_packet(&bytes).unwrap();
    assert_eq!(block(f.y(), 1, 1), [4; 64]);
    let s = d.stats().unwrap();
    assert_eq!((s.planes, s.planes_with_leftovers), (3, 1));
    let mut d = decoder(16, 16);
    d.count_into(true);
    let pic = luma16([[fill(1), fill(2)], [fill(3), fill(4)]]);
    d.decode_packet(&writer::packet(16, 16, &pic)).unwrap();
    assert_eq!(d.stats().unwrap().planes_with_leftovers, 0);
}
