//! Element and whole-packet tests against values worked out by hand from
//! video2.md. Packets come from the writer; each expectation is the page's
//! arithmetic done here, not the decoder's.

use super::decode::{
    Decoder, Geometry, LastEdge, PaddingQuadrant, Revision, packet_words, slice_rows,
};
use super::reader::{Code, Reader};
use super::syntax::{self, MbType, TYPE_LIST};
use super::tables::{AC_RUN_CODE0, AC_RUN_CODE1, MV_CODE};
use super::writer::{self, FrameSpec, MbSpec, PlaneSpec, Vectors};
use crate::bits::BitWriter;
use crate::error::Kind;
use crate::frame::Frame;

/// Bit 13 with both edge directions and the smoother off: the frame filters
/// do nothing, so pixels show the reconstruction alone.
const PLAIN: u32 = 0xe000;
/// Bit 13 alone: smoother off, both edge directions on, no maps.
const EDGES: u32 = 0x2000;
/// Vertical edges on, horizontal off.
const VERT: u32 = 0xa000;

fn code(t: &[[u16; 2]]) -> Code {
    Code::new(
        &t.iter()
            .map(|r| (u32::from(r[0]), u32::from(r[1])))
            .collect::<Vec<_>>(),
    )
}

fn mv_code() -> Code {
    Code::new(
        &MV_CODE
            .iter()
            .map(|r| (r[0] as u32, r[1] as u32))
            .collect::<Vec<_>>(),
    )
}

fn put_mv_symbol(w: &mut BitWriter, s: usize) {
    w.put(MV_CODE[s][0] as u32, MV_CODE[s][1] as u32);
}

fn put_run_symbol(w: &mut BitWriter, t: &[[u16; 2]; 14], s: usize) {
    w.put(u32::from(t[s][0]), u32::from(t[s][1]));
}

fn decoder(rev: u8, w: u32, h: u32) -> Decoder {
    Decoder::new(rev, w, h, 0x10).unwrap()
}

fn key(rev: u8, w: u32, h: u32, flags: u32, mbs: Vec<MbSpec>) -> Vec<u8> {
    writer::packet(rev, w, h, 0x10, true, &FrameSpec::new(flags, mbs))
}

fn inter(rev: u8, w: u32, h: u32, flags: u32, mbs: Vec<MbSpec>) -> Vec<u8> {
    writer::packet(rev, w, h, 0x10, false, &FrameSpec::new(flags, mbs))
}

/// Internal plane `p` (0 Y, 1 C1 = V, 2 C2 = U) at (x, y), padding included.
fn px(f: &Frame, p: usize, x: usize, y: usize) -> u8 {
    let plane = &f.planes()[[0, 2, 1][p]];
    plane.data()[y * plane.stride() + x]
}

/// A flat block's pixel for DC `d` (section 1's DC unit).
fn level(d: i32) -> u8 {
    ((8 * d + 32) >> 6).clamp(0, 255) as u8
}

/// Y levels with the first block's level `first` and the rest 0, so that
/// prediction carries one DC across the whole plane.
fn y_first(first: i32) -> PlaneSpec {
    let mut y = [0; 16];
    y[0] = first;
    PlaneSpec::dc(&y)
}

fn intra(dq: i32, y: PlaneSpec) -> MbSpec {
    MbSpec::Intra {
        dq,
        planes: [y, PlaneSpec::default(), PlaneSpec::default()],
    }
}

// ---- 6. packet words and slices ----

#[test]
fn packet_words_for_g_and_i() {
    for vf in 0..4 {
        assert_eq!(packet_words(Revision::G, vf), 2, "g always carries two");
    }
    let words: Vec<usize> = (0..4).map(|vf| packet_words(Revision::I, vf)).collect();
    assert_eq!(words, vec![2, 3, 4, 8]);
}

#[test]
fn slice_rows_for_g_split_at_the_floor_of_half() {
    let rows = |h| slice_rows(Revision::G, &Geometry::new(64, h), 2);
    assert_eq!(
        rows(720),
        vec![0, 11, 23],
        "a 720-line file splits at row 11"
    );
    assert_eq!(rows(620), vec![0, 10, 20]);
    assert_eq!(rows(160), vec![0, 2, 5], "H = 160: ByroRedux measured 2");
    assert_eq!(rows(128), vec![0, 2, 4], "4 rows: two slices");
    assert_eq!(rows(96), vec![0, 3], "under 4 rows: one slice");
    assert_eq!(rows(32), vec![0, 1]);
}

#[test]
fn slice_rows_for_i_take_the_even_split() {
    let rows = |h, s| slice_rows(Revision::I, &Geometry::new(64, h), s);
    assert_eq!(
        rows(720, 2),
        vec![0, 12, 23],
        "ceil(23 / 2) = 12, one more than g"
    );
    assert_eq!(rows(576, 2), vec![0, 9, 18]);
    assert_eq!(rows(1088, 4), vec![0, 9, 18, 26, 34], "34 rows: 9, 9, 8, 8");
    assert_eq!(rows(32, 2), vec![0, 1, 1], "one row: slice 2 is empty");
}

/// A `g` packet always carries two words; with one slice the second is 0
/// and the macroblocks start at bit 64 (section 6.1, the 32 by 32 file).
#[test]
fn a_one_slice_g_packet_still_carries_two_words() {
    let p = key(b'g', 32, 32, PLAIN, vec![MbSpec::flat(0, 0, 0, 0)]);
    assert_eq!(&p[4..8], &[0, 0, 0, 0]);
    let mut d = decoder(b'g', 32, 32);
    d.decode_packet(&p, true).unwrap();
    assert_eq!(d.frame_bits().slice_starts, vec![64]);
}

/// Slice 2 starts at the 32-bit boundary after slice 1's last macroblock,
/// which is where its offset word points: `g` at row 2 of 4, `i` at row 2
/// of 3 (the ceiling; `g` would take row 1).
#[test]
fn slice_two_starts_on_the_boundary_after_slice_one() {
    for (rev, h) in [(b'g', 128u32), (b'i', 96)] {
        let mbs = (0..h / 32)
            .map(|i| MbSpec::flat(0, i as i32, 1, -1))
            .collect();
        let p = key(rev, 32, h, PLAIN, mbs);
        let mut d = decoder(rev, 32, h);
        assert_eq!(d.slice_rows()[1], 2);
        d.decode_packet(&p, true).unwrap();
        let bits = d.frame_bits().clone();
        assert_eq!(bits.slice_starts.len(), 2);
        assert_eq!(bits.slice_starts[1], bits.slice_ends[0].div_ceil(32) * 32);
        let offset = u32::from_le_bytes(p[4..8].try_into().unwrap());
        assert_eq!(
            bits.slice_starts[1],
            8 * u64::from(offset),
            "{}",
            rev as char
        );
        assert!(bits.end <= 8 * p.len() as u64);
    }
}

/// Section 17's packet limits: shorter than its header words, macroblocks
/// past the end, a slice boundary past the end, an inter frame first.
#[test]
fn the_packet_limits_of_section_17() {
    let mut d = decoder(b'g', 32, 32);
    let e = d.decode_packet(&[0; 7], true).unwrap_err();
    assert_eq!((e.field(), e.kind()), ("packet header", &Kind::Truncated));
    let p = key(b'g', 32, 32, PLAIN, vec![MbSpec::flat(0, 0, 0, 0)]);
    let e = d.decode_packet(&p[..8], true).unwrap_err();
    assert_eq!((e.field(), e.kind()), ("macroblock", &Kind::Truncated));
    let mut d = decoder(b'g', 32, 32);
    let e = d.decode_packet(&p, false).unwrap_err();
    assert_eq!(e.field(), "reference");
    // Slice 1 whole, slice 2's boundary past the end.
    let mbs = (0..4).map(|i| MbSpec::flat(i, 3, 0, 0)).collect();
    let p = key(b'g', 32, 128, PLAIN, mbs);
    let mut d = decoder(b'g', 32, 128);
    d.decode_packet(&p, true).unwrap();
    let end1 = d.frame_bits().slice_ends[0];
    assert_ne!(
        end1 % 32,
        0,
        "the fixture's slice 1 must not end on a boundary"
    );
    let cut = &p[..end1.div_ceil(8) as usize];
    let e = d.decode_packet(cut, true).unwrap_err();
    assert_eq!(e.field(), "slice start");
}

#[test]
fn frame_flags_the_page_refuses_or_ignores() {
    let mut d = decoder(b'g', 32, 32);
    let mut p = key(b'g', 32, 32, PLAIN, vec![MbSpec::flat(0, 0, 0, 0)]);
    let with = |p: &mut Vec<u8>, f: u32| p[0..4].copy_from_slice(&f.to_le_bytes());
    with(&mut p, 0xc000);
    let e = d.decode_packet(&p, true).unwrap_err();
    assert!(
        matches!(e.kind(), Kind::Unsupported(w) if w.contains("13")),
        "{e}"
    );
    with(&mut p, PLAIN | 1 << 16);
    let e = d.decode_packet(&p, true).unwrap_err();
    assert!(
        matches!(e.kind(), Kind::Unsupported(w) if w.contains("16")),
        "{e}"
    );
    // Bits 8-12 and 19-31 are ignored, and 17 and 18 in g.
    with(&mut p, PLAIN | 0x1f00 | 0xfff8_0000 | 3 << 17);
    d.decode_packet(&p, true).unwrap();
    let mut d = decoder(b'i', 32, 32);
    let mut p = key(b'i', 32, 32, PLAIN, vec![MbSpec::flat(0, 0, 0, 0)]);
    with(&mut p, PLAIN | 1 << 18);
    let e = d.decode_packet(&p, true).unwrap_err();
    assert!(
        matches!(e.kind(), Kind::Unsupported(w) if w.contains("18")),
        "{e}"
    );
}

#[test]
fn video_flags_and_revisions_refused_by_name() {
    let refused = |rev: u8, vf: u32| match Decoder::new(rev, 32, 32, vf) {
        Err(e) => e.to_string(),
        Ok(_) => String::new(),
    };
    assert!(refused(b'g', 0x10 | 1 << 20).contains("alpha plane"));
    assert!(refused(b'i', 1 << 20).contains("alpha plane"));
    assert!(refused(b'g', 1 << 28).contains("doubled"));
    assert!(
        refused(b'g', 0x11).contains("does not list"),
        "bit 0 is i's"
    );
    assert!(refused(b'i', 0x4).contains("does not list"));
    assert!(refused(b'h', 0x10).contains("revision h"));
    assert!(refused(b'j', 0x10).contains("revision j"));
    assert_eq!(refused(b'i', 0x13), "");
    assert_eq!(refused(b'g', 0), "", "bit 4 changes nothing in the planes");
}

// ---- 8.1 block types ----

#[test]
fn the_block_type_list_moves_a_type_one_place_forward() {
    let mut w = BitWriter::new();
    for bits in ["1", "01", "001", "000", "01", "1"] {
        for c in bits.chars() {
            w.put_bit(c == '1');
        }
    }
    let bytes = w.finish_words();
    let mut r = Reader::new(&bytes, 0);
    let mut list = TYPE_LIST;
    use MbType::*;
    let want = [
        (Motion, [Motion, Residual, Skip, Intra]),
        (Residual, [Residual, Motion, Skip, Intra]),
        (Intra, [Residual, Motion, Intra, Skip]),
        (Intra, [Residual, Intra, Motion, Skip]),
        (Intra, [Intra, Residual, Motion, Skip]),
        (Intra, [Intra, Residual, Motion, Skip]),
    ];
    for (i, (t, l)) in want.into_iter().enumerate() {
        assert_eq!(syntax::block_type(&mut r, &mut list), t, "read {i}");
        assert_eq!(list, l, "after read {i}");
    }
}

// ---- 9. elements ----

#[test]
fn the_quantiser_delta_counts_zeros() {
    let mut w = BitWriter::new();
    let values = [0, 1, -1, 2, 3, -3, 4, -4, 5, 20, -36, 36];
    for v in values {
        writer::put_dq(&mut w, v);
    }
    // By hand: "0001", then "1" makes 4, sign "1": -4.
    for b in [false, false, false, true, true, true] {
        w.put_bit(b);
    }
    // "0000" (the limit) and 5 bits of 31: 4 + 31 + 1 = 36.
    w.put(4, 0);
    w.put(5, 31);
    w.put_bit(false);
    let bytes = w.finish_words();
    let mut r = Reader::new(&bytes, 0);
    for v in values {
        assert_eq!(syntax::dq(&mut r), v);
    }
    assert_eq!(syntax::dq(&mut r), -4);
    assert_eq!(syntax::dq(&mut r), 36);
}

/// Every path of 9.2, by hand: the "nothing coded" bit, 16 raw bits when the
/// history has 4 to 12 blocks, a skip bit and a nibble under 4, the flip from
/// 8 up, the codebook bit, and the history's high half not counting.
#[test]
fn the_luma_cbp_paths() {
    let mut w = BitWriter::new();
    // history 0: "1" (nothing), codebook "0".
    w.put_bit(true);
    w.put_bit(false);
    // history 0xffff (16, flipped): "1" gives 0 ^ 0xffff, codebook "1".
    w.put_bit(true);
    w.put_bit(true);
    // history 0x000f (4): "0", 16 bits, codebook "0".
    w.put_bit(false);
    w.put(16, 0x1234);
    w.put_bit(false);
    // history 0x0001 (1): "0", nibbles "0"+a, "1", "0"+5, "1", codebook "1".
    w.put_bit(false);
    w.put_bit(false);
    w.put(4, 0xa);
    w.put_bit(true);
    w.put_bit(false);
    w.put(4, 0x5);
    w.put_bit(true);
    w.put_bit(true);
    // history 0xfff0 (12: flipped, counts as 4): "0", 16 bits 0x00ff.
    w.put_bit(false);
    w.put(16, 0x00ff);
    w.put_bit(false);
    // history 0xff00 (8: flipped, counts as 8): "0", 16 bits 0x0f0f.
    w.put_bit(false);
    w.put(16, 0x0f0f);
    w.put_bit(false);
    // history 0xffff_0000 (0 low bits): "1", codebook "0".
    w.put_bit(true);
    w.put_bit(false);
    let bytes = w.finish_words();
    let mut r = Reader::new(&bytes, 0);
    assert_eq!(syntax::luma_cbp(&mut r, 0), 0);
    assert_eq!(syntax::luma_cbp(&mut r, 0xffff), 0xffff_ffff);
    assert_eq!(syntax::luma_cbp(&mut r, 0x000f), 0x1234);
    assert_eq!(syntax::luma_cbp(&mut r, 0x0001), 0x050a_050a);
    assert_eq!(syntax::luma_cbp(&mut r, 0xfff0), 0xff00);
    assert_eq!(syntax::luma_cbp(&mut r, 0xff00), 0xf0f0);
    assert_eq!(syntax::luma_cbp(&mut r, 0xffff_0000), 0);
    assert_eq!(r.pos(), 2 + 2 + 18 + 14 + 18 + 18 + 2);
}

#[test]
fn the_chroma_cbp_reuses_or_codes_afresh() {
    let mut w = BitWriter::new();
    w.put_bit(true); // reuse of 0b0011: 15, codebook bits kept
    w.put_bit(true); // reuse of 0b0100: 0
    w.put_bit(false); // fresh 0b1001 with the codebook bit
    w.put(4, 0b1001);
    w.put_bit(true);
    w.put_bit(false); // fresh without it
    w.put(4, 0b0110);
    w.put_bit(false);
    let bytes = w.finish_words();
    let mut r = Reader::new(&bytes, 0);
    assert_eq!(syntax::chroma_cbp(&mut r, 0x0005_0003), 0x0005_000f);
    assert_eq!(syntax::chroma_cbp(&mut r, 0x000f_0004), 0x000f_0000);
    assert_eq!(syntax::chroma_cbp(&mut r, 0xffff), 0x0009_0009);
    assert_eq!(syntax::chroma_cbp(&mut r, 0), 0b0110);
}

#[test]
fn dc_levels_code_small_values_in_unary_and_large_ones_with_bits() {
    let values = [0, 1, -2, 3, 4, -5, 6, 9, -10, 257, -258, 513];
    let mut w = BitWriter::new();
    for v in values {
        writer::put_dc_level(&mut w, v);
    }
    let bytes = w.finish_words();
    let mut r = Reader::new(&bytes, 0);
    for v in values {
        assert_eq!(syntax::dc_level(&mut r), v);
    }
    // The eleventh one: 11 ones, one ignored bit (1 here), 8 bits, sign.
    let mut w = BitWriter::new();
    w.put(11, 0x7ff);
    w.put_bit(true);
    w.put(8, 200);
    w.put_bit(true);
    let bytes = w.finish_words();
    let mut r = Reader::new(&bytes, 0);
    assert_eq!(syntax::dc_level(&mut r), -(256 + 200 + 2));
    assert_eq!(r.pos(), 21, "the ignored bit is consumed");
    // 5 by hand: four ones, a zero, one bit 1 (2 + 1 + 2), sign 0.
    let mut w = BitWriter::new();
    w.put(5, 0b01111);
    w.put_bit(true);
    w.put_bit(false);
    let bytes = w.finish_words();
    assert_eq!(syntax::dc_level(&mut Reader::new(&bytes, 0)), 5);
}

/// 9.5: runs 0 to 10 by symbol, 11 with 6 bits, 13 for seven levels in a
/// row with no run codes, 12 to end, a run past 63 ending with no level;
/// levels in unary then bits with the sign always read; both tables.
#[test]
fn ac_blocks_read_runs_escapes_and_levels() {
    for (codebook, table) in [(false, &AC_RUN_CODE0), (true, &AC_RUN_CODE1)] {
        let runs = code(table);
        // Scan 1 (run 0), 12 (run 10), 40 (run 27, symbol 11), 63 (run 22,
        // symbol 11) with no end code after index 63.
        let levels = [(1, 3), (12, -1), (40, 2049), (63, -4)];
        let mut w = BitWriter::new();
        writer::put_ac_block(&mut w, &levels, codebook);
        put_run_symbol(&mut w, table, 13);
        for v in [5, 1, -1, 2, -2, 3, -3] {
            writer::put_ac_level(&mut w, v);
        }
        put_run_symbol(&mut w, table, 12);
        put_run_symbol(&mut w, table, 11);
        w.put(6, 63);
        // Twelve ones take no terminator: 1024 + 10 bits + 2.
        put_run_symbol(&mut w, table, 0);
        w.put(12, 0xfff);
        w.put(10, 1023);
        w.put_bit(false);
        put_run_symbol(&mut w, table, 12);
        let bytes = w.finish_words();
        let mut r = Reader::new(&bytes, 0);
        let mut block = || {
            let mut got = Vec::new();
            let n = syntax::ac_block(&mut r, &runs, |i, l| got.push((i, l)));
            assert_eq!(n as usize, got.len());
            got
        };
        assert_eq!(block(), levels.to_vec(), "codebook {codebook}");
        assert_eq!(
            block(),
            vec![(1, 5), (2, 1), (3, -1), (4, 2), (5, -2), (6, 3), (7, -3)],
            "symbol 13: this level and six more"
        );
        assert_eq!(block(), vec![], "a run past 63 ends the block");
        assert_eq!(block(), vec![(1, 2049)]);
    }
}

#[test]
fn vector_components_and_their_escape() {
    let mv = mv_code();
    let values = [
        0,
        1,
        -1,
        7,
        -7,
        8,
        -8,
        15,
        16,
        -17,
        100,
        -1000,
        32768 + 32767,
    ];
    let mut w = BitWriter::new();
    for v in values {
        writer::put_mv_component(&mut w, v);
    }
    // The escape with u = 1 ("01") and t = 0b00111: 16 + 3, t odd: +19.
    put_mv_symbol(&mut w, 15);
    w.put(2, 0b10);
    w.put(5, 0b00111);
    // u = 0 ("1"), t = 0b0110: 8 + 3, t even: -11.
    put_mv_symbol(&mut w, 15);
    w.put_bit(true);
    w.put(4, 0b0110);
    let bytes = w.finish_words();
    let mut r = Reader::new(&bytes, 0);
    for v in values {
        assert_eq!(syntax::mv_component(&mut r, &mv), v);
    }
    assert_eq!(syntax::mv_component(&mut r, &mv), 19);
    assert_eq!(syntax::mv_component(&mut r, &mv), -11);
}

#[test]
fn vectors_come_all_x_then_all_y() {
    let mv = mv_code();
    let mut w = BitWriter::new();
    writer::put_vectors(&mut w, &Vectors::Four([[1, 2], [3, 4], [5, 6], [7, -1]]));
    writer::put_vectors(&mut w, &Vectors::One([-3, 9]));
    // By hand: "0", x0..x3 = 0 ("1" each), y0..y3 = 1 (symbol 1, "011").
    w.put_bit(false);
    w.put(4, 0b1111);
    for _ in 0..4 {
        put_mv_symbol(&mut w, 1);
    }
    let bytes = w.finish_words();
    let mut r = Reader::new(&bytes, 0);
    assert_eq!(
        syntax::vectors(&mut r, &mv),
        (4, [[1, 2], [3, 4], [5, 6], [7, -1]])
    );
    assert_eq!(
        syntax::vectors(&mut r, &mv),
        (1, [[-3, 9], [0, 0], [0, 0], [0, 0]])
    );
    assert_eq!(syntax::vectors(&mut r, &mv), (4, [[0, 1]; 4]));
}

/// 15.5: the plain form a bit a line, and the coded form's groups, runs,
/// carries and the longest-run rule, each worked by hand.
#[test]
fn edge_maps_plain_and_coded() {
    let mut off = vec![false; 40];
    let mut w = BitWriter::new();
    w.put_bit(false);
    for b in [true, false, true, true, false] {
        w.put_bit(b);
    }
    let bytes = w.finish_words();
    let mut r = Reader::new(&bytes, 0);
    syntax::edge_map(&mut r, 6, &mut off).unwrap();
    assert_eq!(&off[..6], &[false, true, false, true, true, false]);
    assert_eq!(r.pos(), 6);
    // n = 20: a run of v = 1 (left 19, w 5, base 7) of 7 + 3; the carry (0)
    // starts a group of 5 with 4 bits read; then a run with a value bit
    // takes the last 4 (left 4 <= base 6).
    let mut w = BitWriter::new();
    w.put_bit(true);
    w.put_bit(true);
    w.put_bit(true);
    w.put(5, 3);
    w.put_bit(false);
    for b in [true, false, false, true] {
        w.put_bit(b);
    }
    w.put_bit(true);
    w.put_bit(true);
    let bytes = w.finish_words();
    let mut r = Reader::new(&bytes, 0);
    syntax::edge_map(&mut r, 20, &mut off).unwrap();
    let mut want = [false; 20];
    want[1..11].fill(true);
    want[12] = true;
    want[15] = true;
    want[16..20].fill(true);
    assert_eq!(&off[..20], &want[..]);
    assert_eq!(r.pos(), 15);
    // n = 40: a longest run (v 0, 7 + 31 = 38) leaves no carry, so the last
    // line's run reads its value bit.
    let mut w = BitWriter::new();
    w.put_bit(true);
    w.put_bit(true);
    w.put_bit(false);
    w.put(5, 31);
    w.put_bit(true);
    w.put_bit(false);
    let bytes = w.finish_words();
    let mut r = Reader::new(&bytes, 0);
    syntax::edge_map(&mut r, 40, &mut off).unwrap();
    assert!(
        off[1..40].iter().all(|&o| !o),
        "a carry would have made line 39 a 1"
    );
    assert_eq!(r.pos(), 10);
    // n = 30: runs carrying the flipped value with base w + 1: 7 ones, 6 + 2
    // zeros, then (left 14, w 4) 5 + 9 ones.
    let mut w = BitWriter::new();
    w.put_bit(true);
    w.put_bit(true);
    w.put_bit(true);
    w.put(5, 0);
    w.put_bit(true);
    w.put(5, 2);
    w.put_bit(true);
    w.put(4, 9);
    let bytes = w.finish_words();
    let mut r = Reader::new(&bytes, 0);
    syntax::edge_map(&mut r, 30, &mut off).unwrap();
    assert!(off[1..8].iter().all(|&o| o));
    assert!(off[8..16].iter().all(|&o| !o));
    assert!(off[16..30].iter().all(|&o| o));
    // A run longer than the lines left (38 > 29) is refused.
    let mut w = BitWriter::new();
    w.put_bit(true);
    w.put_bit(true);
    w.put_bit(true);
    w.put(5, 31);
    let bytes = w.finish_words();
    assert!(syntax::edge_map(&mut Reader::new(&bytes, 0), 30, &mut off).is_none());
}

// ---- 10, 11, 12. quantisers, DCs and AC through whole keyframes ----

/// 10: 16 for a slice's first MB, the left one along its first row, the top
/// one down column 0, the median inside; the residual map holds predictions.
#[test]
fn quantiser_prediction() {
    let dqs = [2, 1, -3, 5, 0, -1, 0, 2, 0];
    let mbs = dqs.iter().map(|&dq| MbSpec::flat(dq, 0, 0, 0)).collect();
    let mut d = decoder(b'g', 96, 96);
    d.decode_packet(&key(b'g', 96, 96, PLAIN, mbs), true)
        .unwrap();
    let want = [18, 19, 16, 23, 19, 18, 23, 25, 19];
    for (i, &q) in want.iter().enumerate() {
        assert_eq!(d.quantisers(i % 3, i / 3), (q, 16), "MB {i}");
    }
    for dq in [21, -17] {
        let p = key(b'g', 32, 32, PLAIN, vec![MbSpec::flat(dq, 0, 0, 0)]);
        let e = decoder(b'g', 32, 32).decode_packet(&p, true).unwrap_err();
        assert_eq!(e.field(), "quantiser", "dq {dq}");
    }
}

/// 11.2 at each of its rows, worked by hand at q 20 (32 DC units a level):
/// none (1024), L only, T only, the clamped gradient, across MB edges.
#[test]
fn intra_dc_prediction_across_the_grid() {
    let mut y0 = [0; 16];
    y0[0] = 2; // (0,0): 1024 + 64 = 1088
    y0[1] = -1; // (1,0): L only, 1088 - 32 = 1056
    y0[2] = 1; // (0,1): T only, 1088 + 32 = 1120
    let mbs = vec![
        intra(4, PlaneSpec::dc(&y0)),
        MbSpec::flat(0, 0, 0, 0),
        MbSpec::flat(0, 0, 0, 0),
        MbSpec::flat(0, 0, 0, 0),
    ];
    let mut d = decoder(b'g', 64, 64);
    let f = d
        .decode_packet(&key(b'g', 64, 64, PLAIN, mbs), true)
        .unwrap();
    assert_eq!(px(f, 0, 0, 0), level(1088));
    for (bx, by, dc) in [
        (0, 0, 1088),
        (1, 0, 1056),
        (0, 1, 1120),
        (1, 1, 1088), // grad(1120, 1056, 1088)
        (2, 0, 1056),
        (3, 0, 1056),
        (1, 2, 1088), // grad(L 1120, T 1088, TL 1120)
        (4, 0, 1056), // MB 1: L only, across the MB edge
        (0, 4, 1120), // MB 2: T only, from MB 0's (0, 3)
    ] {
        assert_eq!(d.block(0, bx, by), (true, 0, dc), "Y block ({bx}, {by})");
    }
    assert_eq!(d.block(1, 0, 0).2, 1024, "chroma with no levels: 1024");
}

/// The clamp to 0..=2047, and later blocks predicting from the clamped value.
#[test]
fn intra_dcs_clamp_and_predict_from_the_clamp() {
    for (first, second, want) in [(-33, 1, [0, 32]), (40, -1, [2047, 2015])] {
        let mut y = [0; 16];
        y[0] = first;
        y[1] = second;
        let mut d = decoder(b'g', 32, 32);
        d.decode_packet(
            &key(b'g', 32, 32, PLAIN, vec![intra(4, PlaneSpec::dc(&y))]),
            true,
        )
        .unwrap();
        assert_eq!([d.block(0, 0, 0).2, d.block(0, 1, 0).2], want);
    }
}

/// Nothing predicts across a slice's top edge: a `g` picture of 4 rows has
/// its second slice at row 2, whose first MB predicts q 16 and whose first
/// block row takes no T.
#[test]
fn slices_start_their_predictions_afresh() {
    let mbs = vec![
        intra(3, y_first(5)),
        intra(2, y_first(-3)),
        MbSpec::flat(0, 0, 0, 0),
        MbSpec::flat(0, 0, 0, 0),
    ];
    let mut d = decoder(b'g', 32, 128);
    d.decode_packet(&key(b'g', 32, 128, PLAIN, mbs), true)
        .unwrap();
    assert_eq!(d.quantisers(0, 1).0, 21, "row 1: top only, 19 + 2");
    assert_eq!(d.quantisers(0, 2).0, 16, "row 2: a slice's first MB");
    assert_ne!(d.block(0, 0, 7).2, 1024);
    assert_ne!(d.block(0, 1, 7).2, 1024);
    assert_eq!(d.block(0, 0, 8).2, 1024, "no neighbour at all");
    assert_eq!(
        d.block(0, 1, 8).2,
        1024,
        "L only, not the gradient with row 7"
    );
}

/// An intra block with one AC level, through dequantisation and the
/// transform to its pixels: q 8, a level of 10 at scan index 1 (raster 1)
/// is (13130 << 2 + 64) >> 7 = 410 with the luma matrix; the row pass on
/// [8224, 410, 0, ...] gives 8224 + [487, 410, 283, 102, -102, -283, -410,
/// -487], every column flat, >> 6.
#[test]
fn an_intra_block_with_ac_reaches_its_pixels() {
    let y = PlaneSpec {
        dc: None,
        ac: vec![(0, vec![(1, 10)])],
        codebook: false,
        reuse: false,
    };
    let mut d = decoder(b'g', 32, 32);
    let f = d
        .decode_packet(&key(b'g', 32, 32, PLAIN, vec![intra(-8, y)]), true)
        .unwrap();
    let want = [136, 134, 132, 130, 126, 124, 122, 120];
    for y in 0..8 {
        let row: Vec<u8> = (0..8).map(|x| px(f, 0, x, y)).collect();
        assert_eq!(row, want, "row {y}");
    }
    assert_eq!(px(f, 0, 8, 0), 128, "the next block has no AC");
    assert_eq!(d.block(0, 0, 0), (true, 1, 1024));
}

/// The same level through the chroma matrix and the second run table:
/// (11930 << 2 + 64) >> 7 = 373; the row pass gives 8224 + [443, 373, 257,
/// 93, -93, -257, -373, -443].
#[test]
fn chroma_dequantises_with_its_own_matrix() {
    let c = PlaneSpec {
        dc: None,
        ac: vec![(0, vec![(1, 10)])],
        codebook: true,
        reuse: false,
    };
    let mb = MbSpec::Intra {
        dq: -8,
        planes: [PlaneSpec::default(), c, PlaneSpec::default()],
    };
    let mut d = decoder(b'g', 32, 32);
    let f = d
        .decode_packet(&key(b'g', 32, 32, PLAIN, vec![mb]), true)
        .unwrap();
    let row: Vec<u8> = (0..8).map(|x| px(f, 1, x, 0)).collect();
    assert_eq!(row, vec![135, 134, 132, 129, 127, 124, 122, 121]);
    assert_eq!(px(f, 2, 0, 0), 128, "C2 untouched");
}

// ---- 13. motion ----

/// A keyframe whose every block has its own flat level, so that a fetch from
/// the wrong place shows. Answers the decoder and the reference's planes in
/// frame order (Y, U, V).
fn textured(rev: u8, w: u32, h: u32) -> (Decoder, Vec<u8>) {
    let geo = Geometry::new(w as usize, h as usize);
    let mut mbs = Vec::new();
    for i in 0..geo.mbw * geo.mbh {
        let y: Vec<i32> = (0..16).map(|k| ((k * 5 + i * 3) % 7) as i32 - 3).collect();
        let c1 = [((i * 2) % 5) as i32 - 2, 1, -1, 2];
        let c2 = [1, ((i * 3) % 5) as i32 - 2, 0, -2];
        mbs.push(MbSpec::Intra {
            dq: if i == 0 { 4 } else { 0 },
            planes: [PlaneSpec::dc(&y), PlaneSpec::dc(&c1), PlaneSpec::dc(&c2)],
        });
    }
    let p = key(rev, w, h, PLAIN, mbs);
    let mut d = decoder(rev, w, h);
    let f = d.decode_packet(&p, true).unwrap();
    let planes = f
        .planes()
        .iter()
        .flat_map(|pl| pl.data().to_vec())
        .collect();
    (d, planes)
}

/// Internal plane `p` of `textured`'s reference at (x, y).
fn ref_px(planes: &[u8], geo: &Geometry, p: usize, x: usize, y: usize) -> u8 {
    let ys = geo.pw * geo.ph;
    let base = match p {
        0 => 0,
        1 => ys + ys / 4,
        _ => ys,
    };
    let stride = if p == 0 { geo.pw } else { geo.pw / 2 };
    planes[base + y * stride + x]
}

/// 13.2's table row by row, and the 0, 2, 1, 3 order of a slice's first row,
/// worked by hand in the comments.
#[test]
fn vector_prediction() {
    let (mut d, _) = textured(b'g', 128, 64);
    let mbs = vec![
        // q0 (0,0) + (1,1); q2 V(0,0) + (3,3) = (4,4); q1 V(0,0) + (2,2) =
        // (3,3); q3 med((4,4), (3,3), (1,1)) + (4,4) = (7,7).
        MbSpec::Motion(Vectors::Four([[1, 1], [2, 2], [3, 3], [4, 4]])),
        // q0 (2,0): med((3,3), (1,1), (7,7)) + (20,0) = (23,3). q2 (2,1):
        // med((7,7), (23,3), (3,3)) + (0,10) = (7,13). q1 (3,0): med((23,3),
        // (3,3), (7,13)) = (7,3), only with q2 decoded first. q3 (3,1):
        // med((7,13), (7,3), (23,3)) = (7,3).
        MbSpec::Motion(Vectors::Four([[20, 0], [0, 0], [0, 10], [0, 0]])),
        // INTRA: q0 (4,0) = med((7,3), (23,3), (7,3)) = (7,3), stored.
        MbSpec::flat(0, 0, 0, 0),
        MbSpec::Skip,
        // q0 (0,2): med(V(0,1) (4,4), V(0,0) (1,1), V(1,1) (7,7)) + (5,-5).
        MbSpec::Motion(Vectors::One([5, -5])),
        // q0 (2,2): med((9,-1), (7,13), (7,7)) + (1,1) = (8,8).
        MbSpec::Motion(Vectors::One([1, 1])),
        MbSpec::Skip,
        MbSpec::Skip,
    ];
    d.decode_packet(&inter(b'g', 128, 64, PLAIN, mbs), false)
        .unwrap();
    let v = |qx, qy| d.vector(qx, qy);
    assert_eq!(
        [v(0, 0), v(1, 0), v(0, 1), v(1, 1)],
        [[1, 1], [3, 3], [4, 4], [7, 7]]
    );
    assert_eq!(
        [v(2, 0), v(3, 0), v(2, 1), v(3, 1)],
        [[23, 3], [7, 3], [7, 13], [7, 3]]
    );
    assert_eq!(v(4, 0), [7, 3], "an INTRA MB stores its predictions");
    assert_eq!([v(6, 0), v(7, 1)], [[0, 0], [0, 0]], "SKIP stores (0, 0)");
    assert_eq!([v(0, 2), v(1, 2), v(0, 3), v(1, 3)], [[9, -1]; 4]);
    assert_eq!(v(2, 2), [8, 8]);
}

/// Column 0 below a slice's second quadrant row, and a second slice starting
/// its prediction from (0, 0).
#[test]
fn vector_prediction_down_column_0_and_at_a_slice_top() {
    let (mut d, _) = textured(b'g', 32, 128);
    let mbs = vec![
        // q0 (2,0), q2 (8,0), q1 (6,0), q3 med((8,0), (6,0), (2,0)) + 8 = (14,0).
        MbSpec::Motion(Vectors::Four([[2, 0], [4, 0], [6, 0], [8, 0]])),
        // q0 (0,2): med(V(0,1) 8, V(0,0) 2, V(1,1) 14) + 1 = (9, 0).
        MbSpec::Motion(Vectors::One([1, 0])),
        // Slice 2's first: (0, 0) + delta.
        MbSpec::Motion(Vectors::One([3, -2])),
        MbSpec::Skip,
    ];
    d.decode_packet(&inter(b'g', 32, 128, PLAIN, mbs), false)
        .unwrap();
    assert_eq!(d.vector(1, 1), [14, 0]);
    assert_eq!(d.vector(0, 2), [9, 0]);
    assert_eq!(d.vector(0, 4), [3, -2]);
}

/// MOTION fetches the reference at the vector, chroma at the luma vector
/// read in quarter pels; SKIP copies in place.
#[test]
fn motion_compensation_reads_the_reference_at_the_vector() {
    let (mut d, r) = textured(b'g', 64, 64);
    let geo = d.geometry();
    // 16 half pels = 8 pixels right, 8 = 4 down; chroma 4 right, 2 down.
    let mbs = vec![
        MbSpec::Motion(Vectors::One([16, 8])),
        MbSpec::Skip,
        MbSpec::Skip,
        MbSpec::Skip,
    ];
    let f = d
        .decode_packet(&inter(b'g', 64, 64, PLAIN, mbs), false)
        .unwrap();
    for (x, y) in [(0, 0), (7, 3), (15, 15), (31, 31)] {
        assert_eq!(
            px(f, 0, x, y),
            ref_px(&r, &geo, 0, x + 8, y + 4),
            "Y ({x}, {y})"
        );
    }
    for p in [1, 2] {
        for (x, y) in [(0, 0), (5, 7), (15, 15)] {
            assert_eq!(
                px(f, p, x, y),
                ref_px(&r, &geo, p, x + 4, y + 2),
                "plane {p}"
            );
        }
    }
    assert_eq!(px(f, 0, 40, 40), ref_px(&r, &geo, 0, 40, 40));
}

/// SKIP's (0, 0) goes through 13.4 too: a quadrant wholly below H16 fetches
/// from H16 - 16, in `g` and in `i` alike, and with the reference's
/// padding-quadrant fault on as well (V18: it moves even components by the
/// rule).
#[test]
fn a_quadrant_below_h16_is_fetched_from_higher_up() {
    for (rev, mode) in [
        (b'g', PaddingQuadrant::FollowRule),
        (b'g', PaddingQuadrant::KeepHalfPel),
        (b'i', PaddingQuadrant::FollowRule),
    ] {
        // 32 by 48: PH 64, H16 48. Rows 48..63 read rows 32..47.
        let (mut d, r) = textured(rev, 32, 48);
        d.set_padding_quadrants(mode);
        let geo = d.geometry();
        let flags = if rev == b'i' { PLAIN | 1 << 17 } else { PLAIN };
        let p = inter(rev, 32, 48, flags, vec![MbSpec::Skip, MbSpec::Skip]);
        let f = d.decode_packet(&p, false).unwrap();
        for (x, y) in [(0, 48), (20, 55), (31, 63)] {
            assert_eq!(
                px(f, 0, x, y),
                ref_px(&r, &geo, 0, x, y - 16),
                "{}",
                rev as char
            );
        }
        assert_eq!(px(f, 0, 3, 40), ref_px(&r, &geo, 0, 3, 40));
        assert_ne!(ref_px(&r, &geo, 0, 0, 48), ref_px(&r, &geo, 0, 0, 32));
        // Chroma follows the adjusted vector: rows 24..31 from 16..23.
        for (x, y) in [(0, 24), (9, 31)] {
            assert_eq!(px(f, 1, x, y), ref_px(&r, &geo, 1, x, y - 8));
        }
    }
}

/// The reference's padding-quadrant fault (13.4, V18), behind its test-only
/// switch. 32 by 48: H16 = 48, N - 19 = 29 and N - 21 = 27 down, 13 and 11
/// across; MB (0, 1) sits under a SKIP in the one slice, so q0 = d0,
/// q1 = med(q0, 0, 0) + d1, q2 = med(q0, 0, q1) + d2, q3 = med(q2, q1, q0) +
/// d3. With d = (0, -5) twice, (27, -32), (0, -30): q0 = q1 = (0, -5),
/// visible, s = 32 - 3 = 29 down; q2 = (27, -37), padding, s = 13 across and
/// 48 - 19 = 29 down; q3 = (0, -35), padding, s = 30 down. The rule takes
/// every start at N - 19 or past it to whole pel at N - 21; the switch keeps
/// q2's vertical half pel alone, and only in `g`.
#[test]
fn the_reference_keeps_a_padding_quadrants_half_pel_at_n_19() {
    let mbs = || {
        vec![
            MbSpec::Skip,
            MbSpec::Motion(Vectors::Four([[0, -5], [0, -5], [27, -32], [0, -30]])),
        ]
    };
    let decode = |rev: u8, flags: u32, mode| {
        let (mut d, r) = textured(rev, 32, 48);
        d.set_padding_quadrants(mode);
        let f = d
            .decode_packet(&inter(rev, 32, 48, flags, mbs()), false)
            .unwrap()
            .clone();
        // `i` splits the two rows into two slices (6.3), so its q1 and q3
        // differ; q2 = q0 + d2 either way.
        let v = [
            d.vector(0, 2),
            d.vector(1, 2),
            d.vector(0, 3),
            d.vector(1, 3),
        ];
        if rev == b'g' {
            assert_eq!(v, [[0, -5], [0, -5], [27, -37], [0, -35]]);
        }
        assert_eq!(v[2], [27, -37]);
        (f, r)
    };
    let geo = Geometry::new(32, 48);
    let (rule, r) = decode(b'g', PLAIN, PaddingQuadrant::FollowRule);
    let (fault, _) = decode(b'g', PLAIN, PaddingQuadrant::KeepHalfPel);
    let at = |x, y| i32::from(ref_px(&r, &geo, 0, x, y));
    let mut halves_seen = 0;
    for j in 0..16 {
        for x in 0..16 {
            // q0 visible at N-19: whole pel at 27 in both.
            for f in [&rule, &fault] {
                assert_eq!(
                    i32::from(px(f, 0, x, 32 + j)),
                    at(x, 27 + j),
                    "q0 ({x}, {j})"
                );
            }
            // q2 padding at N-19 both ways: across, whole pel at 11 in both;
            // down, the rule's whole pel at 27 or the fault's half pel at 29.
            let c = x + 11;
            assert_eq!(i32::from(px(&rule, 0, x, 48 + j)), at(c, 27 + j));
            let half = super::motion::six_tap(
                at(c, 27 + j),
                at(c, 28 + j),
                at(c, 29 + j),
                at(c, 30 + j),
                at(c, 31 + j),
                at(c, 32 + j),
            )
            .clamp(0, 255);
            assert_eq!(i32::from(px(&fault, 0, x, 48 + j)), half, "q2 ({x}, {j})");
            halves_seen += usize::from(half != at(c, 27 + j));
            // q3 padding at N-18: the rule in both.
            for f in [&rule, &fault] {
                assert_eq!(i32::from(px(f, 0, 16 + x, 48 + j)), at(16 + x, 27 + j));
            }
        }
    }
    assert!(halves_seen > 0, "the fixture tells the half pel from 27");
    assert_ne!(rule, fault, "the switch changes q2");
    // Revision `i` without flag 17 takes the `g` rule (6.2) but not the fault.
    let (i_rule, _) = decode(b'i', PLAIN, PaddingQuadrant::FollowRule);
    let (i_switch, _) = decode(b'i', PLAIN, PaddingQuadrant::KeepHalfPel);
    assert_eq!(i_switch, i_rule);
    assert_eq!(i32::from(px(&i_rule, 0, 0, 48)), at(11, 27));
}

/// The `g` rule and the flag-17 clamp part on an odd vector at the right
/// edge (13.4): 64 wide, quadrant x0 = 48 with m = 1 has s = 48 past
/// N - 20 = 44: `g` takes s = 43 whole pel, `i` clamps to N - 19 = 45 and
/// keeps the half pel.
#[test]
fn g_and_i_part_on_a_half_pel_leaving_the_picture() {
    // Flag 17 in a `g` frame changes nothing (the `g` DLL ignores it).
    for (rev, flags) in [
        (b'g', PLAIN),
        (b'g', PLAIN | 1 << 17),
        (b'i', PLAIN | 1 << 17),
    ] {
        let (mut d, r) = textured(rev, 64, 32);
        let geo = d.geometry();
        let mbs = vec![MbSpec::Skip, MbSpec::Motion(Vectors::One([1, 0]))];
        let f = d
            .decode_packet(&inter(rev, 64, 32, flags, mbs), false)
            .unwrap();
        let at = |x| i32::from(ref_px(&r, &geo, 0, x, 0));
        let want = if rev == b'g' {
            at(43)
        } else {
            super::motion::six_tap(at(43), at(44), at(45), at(46), at(47), at(48)).clamp(0, 255)
        };
        assert_eq!(i32::from(px(f, 0, 48, 0)), want, "{}", rev as char);
        // Quadrant x0 = 32 (s = 32) keeps its half pel in both.
        let kept =
            super::motion::six_tap(at(30), at(31), at(32), at(33), at(34), at(35)).clamp(0, 255);
        assert_eq!(i32::from(px(f, 0, 32, 0)), kept);
        // Chroma takes the ADJUSTED vector in quarter pels: g's m' = -10 reads
        // from x 24 - 3 = 21 at fraction 2, i's -5 from 22 at fraction 3.
        let c = |x| i32::from(ref_px(&r, &geo, 1, x, 0));
        let want = if rev == b'g' {
            (8 * c(21) + 8 * c(22) + 8) >> 4
        } else {
            (4 * c(22) + 12 * c(23) + 8) >> 4
        };
        assert_eq!(i32::from(px(f, 1, 24, 0)), want, "{} chroma", rev as char);
        assert_ne!(c(23), c(24), "the fixture's chroma blocks differ");
    }
}

// ---- 8.2, 11.3, 14: RESIDUAL ----

/// Residual DCs predict inside the MB from 0 and the residual edge filter
/// runs across an internal edge whose DCs differ by over 32. At q 20: blocks
/// (0,0) 64 -> 8, (1,0) L 64 + 64 = 128 -> 16, (0,1) T 64, (1,1) grad(64,
/// 128, 64) = 128, the rest 128. The edge at x = 8 in rows 0-15: step 8, d0
/// 2, d1 1.
#[test]
fn a_residual_macroblock_adds_a_filtered_residual() {
    let mut y = [0; 16];
    y[0] = 2;
    y[1] = 2;
    let run = |flags| {
        let mut d = decoder(b'g', 32, 32);
        d.decode_packet(
            &key(b'g', 32, 32, PLAIN, vec![MbSpec::flat(0, 0, 0, 0)]),
            true,
        )
        .unwrap();
        let mb = MbSpec::Residual {
            vectors: Vectors::One([0, 0]),
            dq: 4,
            luma: PlaneSpec::dc(&y),
            chroma: None,
        };
        let f = d
            .decode_packet(&inter(b'g', 32, 32, flags, vec![mb]), false)
            .unwrap();
        let row: Vec<u8> = (0..12).map(|x| px(f, 0, x, 0)).collect();
        let c = px(f, 1, 0, 0);
        (row, d.quantisers(0, 0), c, d.block(0, 1, 0))
    };
    let (row, q, c, b) = run(VERT);
    assert_eq!(
        row,
        vec![136, 136, 136, 136, 136, 136, 137, 138, 142, 143, 144, 144]
    );
    assert_eq!(
        q,
        (16, 20),
        "RESIDUAL codes the residual map, holds intra's"
    );
    assert_eq!(c, 128, "chroma present = 0: prediction only");
    assert!(!b.0 && b.1 == 0, "not intra, no AC");
    let (row, _, _, _) = run(PLAIN);
    assert_eq!(
        row,
        vec![136, 136, 136, 136, 136, 136, 136, 136, 144, 144, 144, 144],
        "flag 14"
    );
    // Chroma present: C1's first block at DC 64 adds 8, C2 adds nothing.
    let mut d = decoder(b'g', 32, 32);
    d.decode_packet(
        &key(b'g', 32, 32, PLAIN, vec![MbSpec::flat(0, 0, 0, 0)]),
        true,
    )
    .unwrap();
    let mb = MbSpec::Residual {
        vectors: Vectors::One([0, 0]),
        dq: 4,
        luma: PlaneSpec::default(),
        chroma: Some([PlaneSpec::dc(&[2, 0, 0, 0]), PlaneSpec::default()]),
    };
    let f = d
        .decode_packet(&inter(b'g', 32, 32, PLAIN, vec![mb]), false)
        .unwrap();
    assert_eq!(
        [px(f, 1, 0, 0), px(f, 1, 15, 15), px(f, 2, 0, 0)],
        [136, 136, 128]
    );
    assert_eq!(px(f, 0, 0, 0), 128);
}

/// Residual DCs clamp to +-1023 and later blocks predict from the clamp: at
/// q 20 a level of 40 is 1280, clamped to 1023 (+128); the next block's -2
/// gives 959 (+120), where predicting from 1280 would give 1023 again.
#[test]
fn residual_dcs_clamp_at_1023() {
    for (base, first, second, want) in [(-16, 40, -2, [192, 184]), (16, -40, 2, [64, 72])] {
        let mut d = decoder(b'g', 32, 32);
        // The reference: 1024 + 32 * base, flat.
        d.decode_packet(
            &key(b'g', 32, 32, PLAIN, vec![intra(4, y_first(base))]),
            true,
        )
        .unwrap();
        let mut y = [0; 16];
        y[0] = first;
        y[1] = second;
        let mb = MbSpec::Residual {
            vectors: Vectors::One([0, 0]),
            dq: 4,
            luma: PlaneSpec::dc(&y),
            chroma: None,
        };
        let f = d
            .decode_packet(&inter(b'g', 32, 32, PLAIN, vec![mb]), false)
            .unwrap();
        assert_eq!([px(f, 0, 0, 0), px(f, 0, 8, 0)], want, "base {base}");
    }
}

/// The CBP histories a row keeps (8.3): INTRA after a RESIDUAL row-mate
/// predicts from the last INTRA CBP (a chroma reuse giving 15), and the
/// RESIDUAL chroma history drops to 0 when chroma is absent (a reuse of 0
/// after it). A decoder holding either wrong reads AC the writer never wrote
/// and desyncs: its last bit leaves the packet's last word.
#[test]
fn row_histories_hold_the_last_coded_cbp_of_their_kind() {
    let (mut d, _) = textured(b'g', 160, 32);
    let luma = |blocks: &[usize]| PlaneSpec {
        dc: Some(vec![1; 16]),
        ac: blocks.iter().map(|&b| (b, vec![(3, 1)])).collect(),
        codebook: false,
        reuse: false,
    };
    let chroma = |b: usize| PlaneSpec {
        dc: None,
        ac: vec![(b, vec![(2, -1)]), (b ^ 1, vec![(1, 1)])],
        codebook: false,
        reuse: false,
    };
    let reuse = |blocks: &[usize]| PlaneSpec {
        dc: None,
        ac: blocks.iter().map(|&b| (b, vec![(1, 1)])).collect(),
        codebook: false,
        reuse: true,
    };
    let mbs = vec![
        MbSpec::Intra {
            dq: 0,
            planes: [luma(&[0, 1, 2, 3, 4, 5, 6, 7, 8]), chroma(0), chroma(2)],
        },
        MbSpec::Residual {
            vectors: Vectors::One([2, 0]),
            dq: 1,
            luma: luma(&[1, 2]),
            chroma: Some([chroma(1), chroma(3)]),
        },
        MbSpec::Intra {
            dq: 0,
            planes: [luma(&[15]), reuse(&[0, 1, 2, 3]), reuse(&[0, 1, 2, 3])],
        },
        MbSpec::Residual {
            vectors: Vectors::One([0, 0]),
            dq: 0,
            luma: luma(&[]),
            chroma: None,
        },
        MbSpec::Residual {
            vectors: Vectors::One([0, 2]),
            dq: 0,
            luma: luma(&[4]),
            chroma: Some([reuse(&[]), reuse(&[])]),
        },
    ];
    let p = inter(b'g', 160, 32, PLAIN, mbs);
    d.decode_packet(&p, false).unwrap();
    let end = d.frame_bits().end;
    let len = 8 * p.len() as u64;
    assert!(end <= len && end + 32 > len, "ended at bit {end} of {len}");
    assert_eq!(d.block(0, 0, 0).1, 1, "INTRA AC count");
    assert_eq!(d.block(1, 4, 0).1, 1, "the reused CBP coded C1 block 0");
    assert_eq!(
        d.block(1, 8, 0).1,
        0,
        "RESIDUAL chroma reused from 0: no AC"
    );
}

// ---- 15. frame filters through whole frames ----

/// A keyframe whose every block has one AC level (so every edge between
/// intra blocks is filtered) and DCs that differ across edges.
fn busy(rev: u8, w: u32, h: u32, flags: u32, maps: Option<(Vec<bool>, Vec<bool>)>) -> Vec<u8> {
    let geo = Geometry::new(w as usize, h as usize);
    let mut mbs = Vec::new();
    for i in 0..geo.mbw * geo.mbh {
        let plane = |n: usize, seed: usize| PlaneSpec {
            dc: Some(
                (0..n)
                    .map(|k| ((k * 7 + seed * 3 + i * 5) % 9) as i32 - 4)
                    .collect(),
            ),
            ac: (0..n).map(|k| (k, vec![(5, 2)])).collect(),
            codebook: false,
            reuse: false,
        };
        mbs.push(MbSpec::Intra {
            dq: if i == 0 { 8 } else { 0 },
            planes: [plane(16, 0), plane(4, 1), plane(4, 2)],
        });
    }
    let mut spec = FrameSpec::new(flags, mbs);
    if let Some((h, v)) = maps {
        spec.h_map = h;
        spec.v_map = v;
    }
    writer::packet(rev, w, h, 0x10, true, &spec)
}

/// Every plane of a keyframe's decode, in frame order (Y, U, V).
fn decode_all(rev: u8, w: u32, h: u32, p: &[u8], last: LastEdge) -> Vec<Vec<u8>> {
    let mut d = decoder(rev, w, h);
    d.set_last_edge(last);
    let f = d.decode_packet(p, true).unwrap();
    f.planes().iter().map(|pl| pl.data().to_vec()).collect()
}

/// 15.4's H16 limit: on a 48-line `g` picture (PH 64) the horizontal edges at
/// y = 48 and 56 stay unfiltered and y = 40 is filtered; chroma's at 8 and
/// 16 are filtered, 24 not (16 * 3 is not under 48).
#[test]
fn horizontal_edges_stop_at_h16() {
    let off = decode_all(
        b'g',
        32,
        48,
        &busy(b'g', 32, 48, PLAIN, None),
        LastEdge::FollowMap,
    );
    let on = decode_all(
        b'g',
        32,
        48,
        &busy(b'g', 32, 48, EDGES, None),
        LastEdge::FollowMap,
    );
    // Column 4 is touched by no vertical edge, so only horizontal edges move it.
    let y = |p: &Vec<Vec<u8>>, r: usize| p[0][r * 32 + 4];
    assert!(
        (38..42).any(|r| y(&on, r) != y(&off, r)),
        "y = 40 is filtered"
    );
    for r in (46..50).chain(54..58) {
        assert_eq!(y(&on, r), y(&off, r), "row {r} past H16");
    }
    // Frame plane 2 is C1 (V), 16 wide.
    let c = |p: &Vec<Vec<u8>>, r: usize| p[2][r * 16 + 4];
    assert!((6..10).any(|r| c(&on, r) != c(&off, r)));
    assert!((14..18).any(|r| c(&on, r) != c(&off, r)));
    for r in 22..26 {
        assert_eq!(c(&on, r), c(&off, r), "chroma row {r}");
    }
}

/// 15.5: lines a map switches off are left alone, luma by line and chroma by
/// the co-located even line; the map's last line follows its flag even where
/// it is the plane's last horizontal edge (H16 = PH, the 576-line case of
/// V14), and the open reference's quirk filters that one line anyway.
#[test]
fn edge_maps_switch_lines_off() {
    // 64 by 64 i: H16 = PH = 64, n_h = 8 (line 7 at y = 56 is the plane's
    // last horizontal edge), n_v = 8.
    let mut h = vec![false; 8];
    h[2] = true; // y = 16, chroma y = 8
    h[3] = true; // y = 24
    h[7] = true; // y = 56
    let mut v = vec![false; 8];
    v[4] = true; // x = 32, chroma x = 16
    let with = busy(b'i', 64, 64, EDGES | 1 << 16 | 1 << 17, Some((h, v)));
    let follow = decode_all(b'i', 64, 64, &with, LastEdge::FollowMap);
    let quirk = decode_all(b'i', 64, 64, &with, LastEdge::AlwaysFiltered);
    let off = decode_all(
        b'i',
        64,
        64,
        &busy(b'i', 64, 64, PLAIN, None),
        LastEdge::FollowMap,
    );
    let all = busy(b'i', 64, 64, EDGES | 1 << 17, None);
    let on = decode_all(b'i', 64, 64, &all, LastEdge::FollowMap);
    let y = |p: &Vec<Vec<u8>>, x: usize, r: usize| p[0][r * 64 + x];
    // Vertical edges at row 4, where no horizontal edge reaches.
    for x in 30..34 {
        assert_eq!(y(&follow, x, 4), y(&off, x, 4), "x = 32 is off");
    }
    assert!((6..10).any(|x| y(&on, x, 4) != y(&off, x, 4)));
    for x in 6..10 {
        assert_eq!(y(&follow, x, 4), y(&on, x, 4), "x = 8 is on");
    }
    // Horizontal edges down column 4, where no vertical edge reaches.
    for r in 22..26 {
        assert_eq!(y(&follow, 4, r), y(&off, 4, r), "y = 24 is off");
        assert_eq!(
            y(&quirk, 4, r),
            y(&off, 4, r),
            "the quirk is the last line only"
        );
    }
    assert!((54..58).any(|r| y(&on, 4, r) != y(&off, 4, r)));
    for r in 54..58 {
        assert_eq!(y(&follow, 4, r), y(&off, 4, r), "y = 56 follows its flag");
        assert_eq!(y(&quirk, 4, r), y(&on, 4, r), "the quirk filters y = 56");
    }
    // Chroma (C1 is frame plane 2, 32 wide).
    let c = |p: &Vec<Vec<u8>>, x: usize, r: usize| p[2][r * 32 + x];
    for x in 14..18 {
        assert_eq!(
            c(&follow, x, 2),
            c(&off, x, 2),
            "chroma x = 16 (line 4) is off"
        );
    }
    for r in 6..10 {
        assert_eq!(
            c(&follow, 4, r),
            c(&off, 4, r),
            "chroma y = 8 (line 2) is off"
        );
    }
    assert!(
        (22..26).any(|r| c(&follow, 4, r) != c(&off, 4, r)),
        "chroma y = 24: line 6"
    );
}

/// The smoother's threshold comes from the frame flags' low byte, compared
/// as LESS than: two flat MBs 64 DC units apart are smoothed at 9 levels (72)
/// and not at 8 (64). Block (3, 0) (DC 1024) blends toward its right
/// neighbour (1088): its last column takes W[0] = 52 of the step, 1024 + (52
/// * 64 >> 7) = 1050, (1050 + 4) >> 3 = 131; its first column W[7] = 0.
#[test]
fn the_smoother_reads_its_threshold_from_the_flags() {
    let mbs = vec![MbSpec::flat(4, 0, 0, 0), intra(0, y_first(2))];
    let decode = |low: u32| {
        let p = key(b'g', 64, 32, PLAIN | low, mbs.clone());
        let mut d = decoder(b'g', 64, 32);
        let f = d.decode_packet(&p, true).unwrap();
        (0..64).map(|x| px(f, 0, x, 3)).collect::<Vec<u8>>()
    };
    let flat: Vec<u8> = (0..64).map(|x| if x < 32 { 128 } else { 136 }).collect();
    assert_eq!(decode(0), flat);
    assert_eq!(decode(8), flat, "64 is not less than 64");
    let smooth = decode(9);
    assert_eq!(smooth[31], 131);
    assert_eq!(smooth[24], 128);
}

/// The frame edge filter's vector rule wired to the right quadrants: two
/// quadrants 2 half pels apart filter the luma edge between them (x = 16) and
/// chroma's (x = 8), and leave the edge inside a quadrant (x = 8) alone.
#[test]
fn inter_edges_follow_the_quadrant_vectors() {
    let run = |flags: u32| {
        let (mut d, _) = textured(b'g', 32, 32);
        // Stored: q0 (0,0), q2 (0,0), q1 (2,0), q3 med((0,0), (2,0), (0,0)) +
        // (2,0) = (2,0).
        let mbs = vec![MbSpec::Motion(Vectors::Four([
            [0, 0],
            [2, 0],
            [0, 0],
            [2, 0],
        ]))];
        let f = d
            .decode_packet(&inter(b'g', 32, 32, flags, mbs), false)
            .unwrap();
        f.planes()
            .iter()
            .map(|pl| pl.data().to_vec())
            .collect::<Vec<_>>()
    };
    let off = run(PLAIN);
    let on = run(VERT);
    let y = |p: &Vec<Vec<u8>>, x: usize| p[0][4 * 32 + x];
    assert!(
        (14..18).any(|x| y(&on, x) != y(&off, x)),
        "x = 16 between quadrants"
    );
    for x in 6..10 {
        assert_eq!(y(&on, x), y(&off, x), "x = 8 inside quadrant 0");
    }
    let c = |p: &Vec<Vec<u8>>, x: usize| p[2][4 * 16 + x];
    assert!(
        (6..10).any(|x| c(&on, x) != c(&off, x)),
        "chroma x = 8 between quadrants"
    );
}

/// Section 16: only the reference crosses frames, so a decode begun at a
/// keyframe gives the frames a decode that ran up to it gives.
#[test]
fn a_decode_from_a_keyframe_forgets_what_came_before() {
    let (mut d, _) = textured(b'i', 64, 64);
    let k = busy(b'i', 64, 64, EDGES | 1 << 17, None);
    let m = inter(
        b'i',
        64,
        64,
        EDGES | 1 << 17 | 0x18,
        vec![
            MbSpec::Motion(Vectors::One([3, -5])),
            MbSpec::Skip,
            MbSpec::flat(0, 1, 1, 1),
            MbSpec::Motion(Vectors::Four([[1, 1], [-9, 2], [0, 0], [17, -3]])),
        ],
    );
    d.decode_packet(&k, true).unwrap();
    let a = d.decode_packet(&m, false).unwrap().clone();
    let mut fresh = decoder(b'i', 64, 64);
    fresh.decode_packet(&k, true).unwrap();
    let b = fresh.decode_packet(&m, false).unwrap().clone();
    assert_eq!(a, b);
}

/// A refused frame keeps the reference: the next inter frame decodes from
/// the last good one.
#[test]
fn a_refused_frame_keeps_the_reference() {
    let (mut d, r) = textured(b'g', 32, 32);
    let geo = d.geometry();
    let bad = key(b'g', 32, 32, PLAIN, vec![MbSpec::flat(21, 0, 0, 0)]);
    d.decode_packet(&bad, true).unwrap_err();
    let f = d
        .decode_packet(&inter(b'g', 32, 32, PLAIN, vec![MbSpec::Skip]), false)
        .unwrap();
    assert_eq!(px(f, 0, 9, 9), ref_px(&r, &geo, 0, 9, 9));
    assert_eq!(px(f, 0, 25, 3), ref_px(&r, &geo, 0, 25, 3));
}

/// SKIP stores (0, 0) over whatever the quadrant held in an earlier frame,
/// and the next macroblock predicts from it.
#[test]
fn skip_stores_zero_vectors() {
    let (mut d, _) = textured(b'g', 64, 32);
    let first = vec![MbSpec::Motion(Vectors::One([6, 6])), MbSpec::Skip];
    d.decode_packet(&inter(b'g', 64, 32, PLAIN, first), false)
        .unwrap();
    assert_eq!(d.vector(1, 1), [6, 6]);
    let second = vec![MbSpec::Skip, MbSpec::Motion(Vectors::One([0, 0]))];
    d.decode_packet(&inter(b'g', 64, 32, PLAIN, second), false)
        .unwrap();
    assert_eq!(d.vector(1, 1), [0, 0]);
    assert_eq!(d.vector(2, 0), [0, 0], "predicted from the SKIP's (0, 0)");
}

/// Chroma's fractions are the luma vector's low two bits: (2, 3) half pels
/// is chroma fraction (2, 3) at the same whole place, weights 2, 2, 6 and 6
/// over A, B, C, D. On MB row 1's quadrant 0 (the vector stays inside, so no
/// edge rule moves it), across a block corner where the samples differ.
#[test]
fn chroma_reads_quarter_pel_fractions() {
    let (mut d, r) = textured(b'g', 64, 64);
    let geo = d.geometry();
    let mbs = vec![
        MbSpec::Skip,
        MbSpec::Skip,
        MbSpec::Motion(Vectors::One([2, 3])),
        MbSpec::Skip,
    ];
    let f = d
        .decode_packet(&inter(b'g', 64, 64, PLAIN, mbs), false)
        .unwrap();
    for p in [1, 2] {
        let at = |x, y| i32::from(ref_px(&r, &geo, p, x, y));
        for (x, y) in [(7, 23), (7, 19), (3, 23), (0, 16)] {
            let want =
                (2 * at(x, y) + 2 * at(x + 1, y) + 6 * at(x, y + 1) + 6 * at(x + 1, y + 1) + 8)
                    >> 4;
            assert_eq!(i32::from(px(f, p, x, y)), want, "plane {p} ({x}, {y})");
        }
        assert_ne!(
            at(7, 23),
            at(8, 24),
            "the fixture's blocks differ at the corner"
        );
    }
    assert_eq!(d.vector(0, 2), [2, 3]);
}

/// Flag 17 in a `g` frame changes nothing (13.4: the `g` DLL ignores it),
/// on a reference with texture inside its blocks, where the `g` rule's whole
/// pel at x 43 and the clamp's half pel at 45 give different pixels.
#[test]
fn flag_17_leaves_a_g_frame_alone() {
    let k = busy(b'g', 64, 32, PLAIN, None);
    let mbs = vec![MbSpec::Skip, MbSpec::Motion(Vectors::One([1, 0]))];
    let run = |flags: u32| {
        let mut d = decoder(b'g', 64, 32);
        let r: Vec<u8> = d.decode_packet(&k, true).unwrap().y().data().to_vec();
        let f = d
            .decode_packet(&inter(b'g', 64, 32, flags, mbs.clone()), false)
            .unwrap();
        (r, f.clone())
    };
    let (r, plain) = run(PLAIN);
    let (_, with17) = run(PLAIN | 1 << 17);
    assert_eq!(plain, with17);
    let at = |x: usize| i32::from(r[x]);
    let clamp = super::motion::six_tap(at(43), at(44), at(45), at(46), at(47), at(48));
    assert_eq!(i32::from(plain.y().data()[48]), at(43));
    assert_ne!(
        clamp.clamp(0, 255),
        at(43),
        "the fixture tells the rules apart"
    );
}
