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
/// Horizontal edges on, vertical off.
const HORZ: u32 = 0x6000;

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

/// Sections 16 and 17: a refused frame is no decoded predecessor, so a first
/// keyframe refused leaves no reference and the next inter frame is refused
/// too, whether the keyframe stopped at its header or at its last macroblock
/// (32 by 128 `g`: slices [0, 2) and [2, 4); MB 3 predicts 16 from MB 2, top
/// only, and adds 21: 37 leaves 0..36, after slice 1 decoded whole).
#[test]
fn a_refused_first_keyframe_leaves_no_reference() {
    let skip = inter(b'g', 32, 128, PLAIN, vec![MbSpec::Skip; 4]);
    let whole = key(
        b'g',
        32,
        128,
        PLAIN,
        [0, 0, 0, 0].map(|dq| MbSpec::flat(dq, 0, 0, 0)).to_vec(),
    );
    let last = key(
        b'g',
        32,
        128,
        PLAIN,
        [0, 0, 0, 21].map(|dq| MbSpec::flat(dq, 0, 0, 0)).to_vec(),
    );
    for (bad, field) in [(&whole[..8], "macroblock"), (&last[..], "quantiser")] {
        let mut d = decoder(b'g', 32, 128);
        let e = d.decode_packet(bad, true).unwrap_err();
        assert_eq!(e.field(), field);
        let e = d.decode_packet(&skip, false).unwrap_err();
        assert_eq!(e.field(), "reference", "after a refusal at the {field}");
    }
    let mut d = decoder(b'g', 32, 128);
    d.decode_packet(&whole, true).unwrap();
    d.decode_packet(&skip, false).unwrap();
}

/// A packet cut where a macroblock ends, at a predicted quantiser of 32 or
/// more, is a truncation (sections 5 and 17), refused as a macroblock read
/// past the packet at its last bit: the next macroblock's delta is read past
/// the end, where zeros give +5 (9.1: `zeros(4)` hits its limit, then
/// `bits(5)` of 0 and no sign bit), a quantiser outside 0..36 that was never
/// coded. MB 0 adds 16 to its prediction of 16 and MB 1 predicts 32 from its
/// left (section 10). MB 0's end is where the same MB alone in a 32 by 32
/// picture ends its slice; of 32 pairs of DC levels in its first two blocks
/// the test keeps those whose end falls on a byte, so a cut can land on it.
#[test]
fn a_cut_where_a_macroblock_ends_is_refused_as_truncated_not_at_a_quantiser() {
    use crate::error::At;
    for rev in *b"gi" {
        let mut cuts = 0;
        for level in 0..32 {
            let mut y = [0; 16];
            (y[0], y[1]) = (level / 4, level % 4);
            let mb0 = intra(16, PlaneSpec::dc(&y));
            let alone = key(rev, 32, 32, PLAIN, vec![mb0.clone()]);
            let mut d = decoder(rev, 32, 32);
            d.decode_packet(&alone, true).unwrap();
            let end = d.frame_bits().slice_ends[0];
            if !end.is_multiple_of(8) {
                continue;
            }
            let p = key(rev, 64, 32, PLAIN, vec![mb0, intra(0, y_first(1))]);
            let mut d = decoder(rev, 64, 32);
            d.decode_packet(&p, true).unwrap();
            assert_eq!(d.quantisers(1, 0), (32, 16), "the whole packet");
            let cut = &p[..(end / 8) as usize];
            let e = d.decode_packet(cut, true).unwrap_err();
            assert_eq!(
                (e.field(), e.kind(), e.at()),
                ("macroblock", &Kind::Truncated, Some(At::Bit(end))),
                "{} level {level}: {e}",
                rev as char
            );
            cuts += 1;
        }
        assert!(
            cuts >= 2,
            "{}: {cuts} levels end MB 0 on a byte",
            rev as char
        );
    }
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
    // Bits 8-12 and 19-31 are ignored, and 17 and 18 in g (6.2's Rules).
    with(&mut p, PLAIN | 0x1f00 | 0xfff8_0000 | 3 << 17);
    d.decode_packet(&p, true).unwrap();
    // 6.2's Rules and section 17 refuse 18 in i: RAD neither ignores it nor
    // decodes it j's way (V19).
    let mut d = decoder(b'i', 32, 32);
    let mut p = key(b'i', 32, 32, PLAIN, vec![MbSpec::flat(0, 0, 0, 0)]);
    with(&mut p, PLAIN | 1 << 18);
    let e = d.decode_packet(&p, true).unwrap_err();
    assert!(
        matches!(e.kind(), Kind::Unsupported(w) if w.contains("18")),
        "{e}"
    );
}

/// Section 17 takes the sizes from container.md (1 to 4096 each way): a
/// direct caller's size out of range is refused a side at a time, naming the
/// side and the value refused, as the container does.
#[test]
fn a_size_out_of_range_is_refused_naming_its_side() {
    for (w, h, field, value) in [
        (0, 100, "width", 0),
        (100, 0, "height", 0),
        (0, 0, "width", 0),
        (5000, 100, "width", 5000),
        (100, 5000, "height", 5000),
        (4097, 4096, "width", 4097),
        (4096, 4097, "height", 4097),
    ] {
        for rev in *b"gi" {
            let Err(e) = Decoder::new(rev, w, h, 0x10) else {
                panic!("{w} by {h} opened")
            };
            assert_eq!(e.field(), field, "{w} by {h}");
            assert_eq!(
                e.kind(),
                &Kind::OutOfRange {
                    value,
                    min: 1,
                    max: 4096
                },
                "{w} by {h}"
            );
        }
    }
    for (w, h) in [(1, 1), (4096, 4096), (1, 4096), (4096, 1)] {
        assert!(Decoder::new(b'g', w, h, 0x10).is_ok(), "{w} by {h}");
    }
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
        // i = 63 at the loop top: after a level at 62 the end code is still
        // read, and so is a run-0 level at 63 (no end code after it); symbol
        // 13 from 57 reaches 63 with one free level left.
        writer::put_ac_block(&mut w, &[(62, 6)], codebook);
        writer::put_ac_block(&mut w, &[(62, -7), (63, 8)], codebook);
        put_run_symbol(&mut w, table, 11);
        w.put(6, 55);
        writer::put_ac_level(&mut w, 9);
        put_run_symbol(&mut w, table, 13);
        for v in [10, 11, 12, 13, 14, 15, 16] {
            writer::put_ac_level(&mut w, v);
        }
        writer::put_ac_block(&mut w, &[(2, -5)], codebook);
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
        assert_eq!(block(), vec![(62, 6)], "the end code at 63 is read");
        assert_eq!(block(), vec![(62, -7), (63, 8)]);
        assert_eq!(
            block(),
            (56..64).zip(9..17).collect::<Vec<_>>(),
            "symbol 13 at 57 runs to 63"
        );
        assert_eq!(block(), vec![(2, -5)], "nothing left over");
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

/// 15.5's two boundaries from both sides, each map starting with the coded
/// bit and a run bit: `w` is 5 with exactly 16 lines left and 4 with 15; a
/// run reads no length when the lines left are at most its base (w + 2, or
/// w + 1 after a carry), and one when they are one more.
#[test]
fn edge_map_boundaries() {
    let run = |n: usize, put: &dyn Fn(&mut BitWriter)| {
        let mut w = BitWriter::new();
        w.put_bit(true);
        w.put_bit(true);
        put(&mut w);
        let bytes = w.finish_words();
        let mut r = Reader::new(&bytes, 0);
        let mut off = vec![false; n];
        let ok = syntax::edge_map(&mut r, n, &mut off).is_some();
        (ok, off, r.pos())
    };
    // n 17, 16 left: w 5, base 7, v 1 and a length of 9: 16 lines, 8 bits.
    // Reading 4 bits there takes 9 as 15 lines and the fifth bit as a group
    // that flips line 16 through the carry, in the same 8 bits.
    let (ok, off, pos) = run(17, &|w| {
        w.put_bit(true);
        w.put(5, 9);
    });
    assert!(
        ok && off[1..17].iter().all(|&o| o) && pos == 8,
        "{off:?} {pos}"
    );
    // n 16, 15 left: w 4, base 6, length 9: 15 lines in 7 bits.
    let (ok, off, pos) = run(16, &|w| {
        w.put_bit(true);
        w.put(4, 9);
    });
    assert!(
        ok && off[1..16].iter().all(|&o| o) && pos == 7,
        "{off:?} {pos}"
    );
    // n 7, 6 left = base: no length read.
    let (ok, off, pos) = run(7, &|w| {
        w.put_bit(true);
        w.put(4, 15);
    });
    assert!(
        ok && off[1..7].iter().all(|&o| o) && pos == 3,
        "{off:?} {pos}"
    );
    // n 8, 7 left = base + 1: a length of 1 is read.
    let (ok, off, pos) = run(8, &|w| {
        w.put_bit(true);
        w.put(4, 1);
        w.put(4, 15);
    });
    assert!(
        ok && off[1..8].iter().all(|&o| o) && pos == 7,
        "{off:?} {pos}"
    );
    // n 13: 7 ones, then a run on the carried 0 with 5 left = w + 1: no
    // length read, 5 zeros, 8 bits in all.
    let (ok, off, pos) = run(13, &|w| {
        w.put_bit(true);
        w.put(4, 1);
        w.put_bit(true);
        w.put(4, 15);
    });
    assert!(ok && pos == 8, "{off:?} {pos}");
    assert!(off[1..8].iter().all(|&o| o) && off[8..13].iter().all(|&o| !o));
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

/// Section 10's range decodes to both ends in both maps. A slice's first MB
/// predicts 16, so dq 20 codes 36 and dq -16 codes 0. INTRA: a DC level of 1
/// is (dc_mult[36] = 524288 + 512) >> 10 = 512 at q 36 and, through 11.1's
/// floor of 8, (4096 + 512) >> 10 = 4 at q 0. RESIDUAL over a flat 128: the
/// residual DC 512 adds (4096 + 32) >> 6 = 64 and 4 adds 1; one past each end
/// is refused in either map.
#[test]
fn the_quantiser_range_decodes_to_both_ends() {
    for (dq, q, dc, px_res) in [(20, 36, 1536, 192), (-16, 0, 1028, 129)] {
        let mut d = decoder(b'g', 32, 32);
        d.decode_packet(&key(b'g', 32, 32, PLAIN, vec![intra(dq, y_first(1))]), true)
            .unwrap_or_else(|e| panic!("intra dq {dq}: {e}"));
        assert_eq!(d.quantisers(0, 0), (q, 16), "intra dq {dq}");
        assert_eq!(d.block(0, 0, 0).2, dc, "intra dq {dq}");
        let mut d = decoder(b'g', 32, 32);
        d.decode_packet(
            &key(b'g', 32, 32, PLAIN, vec![MbSpec::flat(0, 0, 0, 0)]),
            true,
        )
        .unwrap();
        let mb = MbSpec::Residual {
            vectors: Vectors::One([0, 0]),
            dq,
            luma: y_first(1),
            chroma: None,
        };
        let f = d
            .decode_packet(&inter(b'g', 32, 32, PLAIN, vec![mb]), false)
            .unwrap_or_else(|e| panic!("residual dq {dq}: {e}"));
        assert_eq!(px(f, 0, 0, 0), px_res, "residual dq {dq}");
        assert_eq!(d.quantisers(0, 0), (16, q), "residual dq {dq}");
    }
    for dq in [21, -17] {
        let mut d = decoder(b'g', 32, 32);
        d.decode_packet(
            &key(b'g', 32, 32, PLAIN, vec![MbSpec::flat(0, 0, 0, 0)]),
            true,
        )
        .unwrap();
        let mb = MbSpec::Residual {
            vectors: Vectors::One([0, 0]),
            dq,
            luma: PlaneSpec::default(),
            chroma: None,
        };
        let e = d
            .decode_packet(&inter(b'g', 32, 32, PLAIN, vec![mb]), false)
            .unwrap_err();
        assert_eq!(e.field(), "quantiser", "residual dq {dq}");
    }
}

/// What each type holds in the two quantiser maps (8.3's table), in an
/// inter frame whose residual q isn't 16: RESIDUAL codes the residual map
/// (16 + 3), INTRA codes the intra map (16 + 2) and holds its residual
/// prediction (19, from the left), MOTION holds both predictions, and the
/// last RESIDUAL predicts 19 from MOTION's held value and adds -1.
#[test]
fn every_type_holds_both_quantiser_maps() {
    let (mut d, _) = textured(b'g', 128, 32);
    let mbs = vec![
        MbSpec::Residual {
            vectors: Vectors::One([0, 0]),
            dq: 3,
            luma: PlaneSpec::default(),
            chroma: None,
        },
        intra(2, PlaneSpec::default()),
        MbSpec::Motion(Vectors::One([0, 0])),
        MbSpec::Residual {
            vectors: Vectors::One([0, 0]),
            dq: -1,
            luma: PlaneSpec::default(),
            chroma: None,
        },
    ];
    d.decode_packet(&inter(b'g', 128, 32, PLAIN, mbs), false)
        .unwrap();
    let q: Vec<(i32, i32)> = (0..4).map(|x| d.quantisers(x, 0)).collect();
    assert_eq!(q, [(16, 19), (18, 19), (18, 19), (18, 18)]);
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
/// PUT clips (12.4): DC 2047 comes out as (16376 + 32) >> 6 = 256, so 255.
#[test]
fn intra_dcs_clamp_and_predict_from_the_clamp() {
    for (first, second, want, pixel) in [(-33, 1, [0, 32], 0), (40, -1, [2047, 2015], 255)] {
        let mut y = [0; 16];
        y[0] = first;
        y[1] = second;
        let mut d = decoder(b'g', 32, 32);
        let f = d
            .decode_packet(
                &key(b'g', 32, 32, PLAIN, vec![intra(4, PlaneSpec::dc(&y))]),
                true,
            )
            .unwrap();
        assert_eq!(px(f, 0, 0, 0), pixel);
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
    // Chroma's slice top is block row 2 * 2 = 4 (11.2: two chroma block rows
    // a macroblock), both ways. At q 20 a level is 32 DC units: C1 levels 3
    // in MB row 1 make (0, 3) T only, 1024 + 96; MB row 2's level 2 at (0, 4)
    // takes no T across the slice top (1088, not 1120 + 64), and (0, 5) and
    // (1, 5) do take the row above inside the slice (1088, not 1024).
    let c1 = |dq: i32, levels: [i32; 4]| MbSpec::Intra {
        dq,
        planes: [
            PlaneSpec::default(),
            PlaneSpec::dc(&levels),
            PlaneSpec::default(),
        ],
    };
    let mbs = vec![
        c1(4, [0; 4]),
        c1(0, [3, 0, 0, 0]),
        c1(4, [2, 0, 0, 0]),
        MbSpec::flat(0, 0, 0, 0),
    ];
    let mut d = decoder(b'g', 32, 128);
    d.decode_packet(&key(b'g', 32, 128, PLAIN, mbs), true)
        .unwrap();
    let c = |bx, by| d.block(1, bx, by).2;
    assert_eq!(c(0, 3), 1120, "T only inside slice 1");
    assert_eq!(c(0, 4), 1088, "no T across the slice top");
    assert_eq!([c(0, 5), c(1, 5)], [1088, 1088], "T inside slice 2");
}

/// An intra block with one AC level, through dequantisation and the
/// transform to its pixels: q 8, a level of 10 at scan index 1 (raster 1)
/// is (13130 << 2 + 64) >> 7 = 410 with the luma matrix; the row pass on
/// [8224, 410, 0, ...] gives 8224 + [487, 410, 283, 102, -102, -283, -410,
/// -487], every column flat, >> 6. The next MB's block 0 (q 8 again) codes
/// 10 at scan 2 (raster 8, 1432): 448 down the first column, so 8224 + [532,
/// 448, 308, 112, ...] >> 6 down every column, and nothing of the first
/// block's 410 left in the coefficients (12.1: a coded block's array starts
/// at zero).
#[test]
fn an_intra_block_with_ac_reaches_its_pixels() {
    let ac = |scan: usize| PlaneSpec {
        dc: None,
        ac: vec![(0, vec![(scan, 10)])],
        codebook: false,
        reuse: false,
    };
    let mut d = decoder(b'g', 64, 32);
    let f = d
        .decode_packet(
            &key(b'g', 64, 32, PLAIN, vec![intra(-8, ac(1)), intra(0, ac(2))]),
            true,
        )
        .unwrap();
    let want = [136, 134, 132, 130, 126, 124, 122, 120];
    for y in 0..8 {
        let row: Vec<u8> = (0..8).map(|x| px(f, 0, x, y)).collect();
        assert_eq!(row, want, "row {y}");
    }
    assert_eq!(px(f, 0, 8, 0), 128, "the next block has no AC");
    let want = [136, 135, 133, 130, 126, 123, 121, 120];
    for (y, &v) in want.iter().enumerate() {
        let row: Vec<u8> = (32..40).map(|x| px(f, 0, x, y)).collect();
        assert_eq!(row, [v; 8], "the second MB's row {y}");
    }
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

/// One level of 10 at scan index 6 (raster 3, row 0 column 3), where all
/// three matrices differ in every row.
fn scan6() -> PlaneSpec {
    PlaneSpec {
        dc: None,
        ac: vec![(0, vec![(6, 10)])],
        codebook: false,
        reuse: false,
    }
}

/// Block 0's row 0 of plane `p` (it is the same on every row: a raster-3
/// coefficient alone in row 0 leaves the columns flat).
fn row0(f: &Frame, p: usize) -> Vec<u8> {
    (0..8).map(|x| px(f, p, x, 0)).collect()
}

/// 12.1's matrix by type and plane, and its row by q & 3. INTRA at q 9 (row
/// 1, shift 2): Y takes ac_mult_intra_luma[1][3] = 1606, so the coefficient
/// is (16060 << 2 + 64) >> 7 = 502; C1 and C2 take ac_mult_intra_chroma[1][3]
/// = 2620, so 819. RESIDUAL at q 18 (row 2, shift 4) over a flat 128 takes
/// ac_mult_inter[2][3] = 1193 in every plane, (11930 << 4 + 64) >> 7 = 1491,
/// on a DC term of 32. With s3 = c alone: o0 = D(c) + E(c), o1 = C(c) - c, o2
/// = C(-c) - c, o3 = E(c) - D(c), and each output is the DC term plus o0, o1,
/// o2, o3, then the same negated in reverse, shifted by 6.
#[test]
fn ac_matrices_by_type_plane_and_quantiser_row() {
    let mut d = decoder(b'g', 32, 32);
    let mb = MbSpec::Intra {
        dq: -7,
        planes: [scan6(), scan6(), scan6()],
    };
    let f = d
        .decode_packet(&key(b'g', 32, 32, PLAIN, vec![mb]), true)
        .unwrap();
    assert_eq!(row0(f, 0), [139, 126, 115, 121, 135, 141, 130, 117], "Y");
    for p in [1, 2] {
        let want = [146, 124, 106, 116, 140, 150, 132, 110];
        assert_eq!(row0(f, p), want, "intra chroma plane {p}");
    }
    let mut d = decoder(b'g', 32, 32);
    d.decode_packet(
        &key(b'g', 32, 32, PLAIN, vec![MbSpec::flat(0, 0, 0, 0)]),
        true,
    )
    .unwrap();
    let mb = MbSpec::Residual {
        vectors: Vectors::One([0, 0]),
        dq: 2,
        luma: scan6(),
        chroma: Some([scan6(), scan6()]),
    };
    let f = d
        .decode_packet(&inter(b'g', 32, 32, PLAIN, vec![mb]), false)
        .unwrap();
    for p in 0..3 {
        let want = [161, 121, 89, 106, 150, 167, 135, 95];
        assert_eq!(row0(f, p), want, "residual plane {p}");
    }
    assert_eq!(d.quantisers(0, 0).1, 18);
}

/// Section 4: chroma blocks run in raster order, 1 top-right, 2 bottom-left.
/// At q 20 a level of 2 is 64 DC units. INTRA (11.2): C1's level on block 1
/// gives (1, 0) L only 1088, (0, 1) T only 1024, (1, 1) grad(1024, 1088,
/// 1024) = 1088; C2's on block 2 mirrors it. RESIDUAL (11.3, PLAIN) has the
/// same shape from 0.
#[test]
fn chroma_blocks_run_in_raster_order() {
    let corners = |f: &Frame, p| [px(f, p, 8, 0), px(f, p, 0, 8), px(f, p, 8, 8)];
    let mb = MbSpec::Intra {
        dq: 4,
        planes: [
            PlaneSpec::default(),
            PlaneSpec::dc(&[0, 2, 0, 0]),
            PlaneSpec::dc(&[0, 0, 2, 0]),
        ],
    };
    let mut d = decoder(b'g', 32, 32);
    let f = d
        .decode_packet(&key(b'g', 32, 32, PLAIN, vec![mb]), true)
        .unwrap();
    assert_eq!(
        corners(f, 1),
        [136, 128, 136],
        "intra C1: block 1 top-right"
    );
    assert_eq!(
        corners(f, 2),
        [128, 136, 136],
        "intra C2: block 2 bottom-left"
    );
    assert_eq!([d.block(1, 1, 0).2, d.block(1, 0, 1).2], [1088, 1024]);
    let mb = MbSpec::Residual {
        vectors: Vectors::One([0, 0]),
        dq: 4,
        luma: PlaneSpec::default(),
        chroma: Some([PlaneSpec::dc(&[0, 2, 0, 0]), PlaneSpec::dc(&[0, 0, 2, 0])]),
    };
    let mut d = decoder(b'g', 32, 32);
    d.decode_packet(
        &key(b'g', 32, 32, PLAIN, vec![MbSpec::flat(0, 0, 0, 0)]),
        true,
    )
    .unwrap();
    let f = d
        .decode_packet(&inter(b'g', 32, 32, PLAIN, vec![mb]), false)
        .unwrap();
    assert_eq!(corners(f, 1), [136, 128, 136], "residual C1");
    assert_eq!(corners(f, 2), [128, 136, 136], "residual C2");
}

/// A flat block at its rounding tie (12.3's shortcut): q 8 gives 4 DC units a
/// level, so levels +1 and -1 put the DC at 1028 and 1020, where 8 * dc + 32
/// is a multiple of 64: 129 and 128 exactly.
#[test]
fn a_flat_block_rounds_at_its_tie() {
    for (first, dc, want) in [(1, 1028, 129), (-1, 1020, 128)] {
        let mut d = decoder(b'g', 32, 32);
        let f = d
            .decode_packet(
                &key(b'g', 32, 32, PLAIN, vec![intra(-8, y_first(first))]),
                true,
            )
            .unwrap();
        assert_eq!(px(f, 0, 0, 0), want, "level {first}");
        assert_eq!(d.block(0, 0, 0), (true, 0, dc), "level {first}");
    }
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
        // (3,3); q3 med((4,4), (3,3), (1,1)) + (4,-4) = (7,-1).
        MbSpec::Motion(Vectors::Four([[1, 1], [2, 2], [3, 3], [4, -4]])),
        // q0 (2,0): med((3,3), (1,1), V(1,1) (7,-1)) + (20,0) = (23,1);
        // V(0,1) (4,4) as the third tap would give (23,3). q2 (2,1):
        // med((7,-1), (23,1), (3,3)) + (0,10) = (7,11). q1 (3,0): med((23,1),
        // (3,3), V(2,1) (7,11)) = (7,3), only with q2 decoded first; V(1,1)
        // as the third tap would give (7,1). q3 (3,1): med((7,11), (7,3),
        // (23,1)) = (7,3).
        MbSpec::Motion(Vectors::Four([[20, 0], [0, 0], [0, 10], [0, 0]])),
        // INTRA: q0 (4,0) = med((7,3), (23,1), (7,3)) = (7,3), stored.
        MbSpec::flat(0, 0, 0, 0),
        MbSpec::Skip,
        // q0 (0,2): med(V(0,1) (4,4), V(0,0) (1,1), V(1,1) (7,-1)) + (5,-5)
        // = (9,-4).
        MbSpec::Motion(Vectors::One([5, -5])),
        // q0 (2,2): med((9,-4), (7,11), (7,-1)) + (1,1) = (8,0).
        MbSpec::Motion(Vectors::One([1, 1])),
        MbSpec::Skip,
        MbSpec::Skip,
    ];
    d.decode_packet(&inter(b'g', 128, 64, PLAIN, mbs), false)
        .unwrap();
    let v = |qx, qy| d.vector(qx, qy);
    assert_eq!(
        [v(0, 0), v(1, 0), v(0, 1), v(1, 1)],
        [[1, 1], [3, 3], [4, 4], [7, -1]]
    );
    assert_eq!(
        [v(2, 0), v(3, 0), v(2, 1), v(3, 1)],
        [[23, 1], [7, 3], [7, 11], [7, 3]]
    );
    assert_eq!(v(4, 0), [7, 3], "an INTRA MB stores its predictions");
    assert_eq!([v(6, 0), v(7, 1)], [[0, 0], [0, 0]], "SKIP stores (0, 0)");
    assert_eq!([v(0, 2), v(1, 2), v(0, 3), v(1, 3)], [[9, -4]; 4]);
    assert_eq!(v(2, 2), [8, 0]);
}

/// 8.2 INTRA step 1 and 13.2: an INTRA MB in an inter frame stores four
/// predicted vectors, not one. 64 by 64 `g`, one slice; MB (1, 0) codes four
/// vectors (slice-first-row order 0, 2, 1, 3) and stores V(2,0) = V(3,0) =
/// (0,0), V(2,1) = (10,0), V(3,1) = (20,0). INTRA MB (1, 1), under a SKIP to
/// its left: q0 med(0, (10,0), 0) = 0, q1 med(0, (20,0), (10,0)) = (10,0),
/// q2 med(0, 0, 0) = 0, q3 med(0, (10,0), 0) = 0. One vector would put (0,0)
/// at (3, 2).
#[test]
fn an_inter_intra_mb_stores_four_predicted_vectors() {
    let (mut d, _) = textured(b'g', 64, 64);
    let mbs = vec![
        MbSpec::Skip,
        MbSpec::Motion(Vectors::Four([[0, 0], [0, 0], [10, 0], [20, 0]])),
        MbSpec::Skip,
        MbSpec::flat(0, 0, 0, 0),
    ];
    d.decode_packet(&inter(b'g', 64, 64, PLAIN, mbs), false)
        .unwrap();
    let v = |qx, qy| d.vector(qx, qy);
    assert_eq!([v(2, 1), v(3, 1)], [[10, 0], [20, 0]]);
    assert_eq!(
        [v(2, 2), v(3, 2), v(2, 3), v(3, 3)],
        [[0, 0], [10, 0], [0, 0], [0, 0]]
    );
}

/// 8.3 step 1, 11.2 and 11.4: an INTRA MB of an inter frame predicts from
/// the DCs its non-intra neighbours offer, taken after their residual is
/// added. 64 by 32, both MBs flat at 128 in the keyframe; then MB 0 is a
/// RESIDUAL at q 20 whose Y and C1 levels of 2 make every residual DC 64, so
/// +8 on every Y and C1 pixel (filters off), and MB 1 an INTRA with zero
/// deltas. Its blocks predict 8 * 136 = 1088 from MB 0's offers, where the
/// keyframe's stale 1024 would stand without them; C2 had no residual.
#[test]
fn an_inter_intra_mb_predicts_from_offered_dcs() {
    let mut d = decoder(b'g', 64, 32);
    let flat = vec![MbSpec::flat(0, 0, 0, 0), MbSpec::flat(0, 0, 0, 0)];
    d.decode_packet(&key(b'g', 64, 32, PLAIN, flat), true)
        .unwrap();
    let mbs = vec![
        MbSpec::Residual {
            vectors: Vectors::One([0, 0]),
            dq: 4,
            luma: y_first(2),
            chroma: Some([PlaneSpec::dc(&[2, 0, 0, 0]), PlaneSpec::default()]),
        },
        MbSpec::flat(0, 0, 0, 0),
    ];
    let f = d
        .decode_packet(&inter(b'g', 64, 32, PLAIN, mbs), false)
        .unwrap();
    assert_eq!(px(f, 0, 31, 0), 136);
    let (intra, _, offer) = d.block(0, 3, 0);
    assert_eq!((intra, offer), (false, 1088), "the offer");
    assert_eq!(d.block(0, 4, 0), (true, 0, 1088), "L only, from the offer");
    assert_eq!(d.block(0, 4, 1), (true, 0, 1088), "the gradient of offers");
    assert_eq!(d.block(1, 2, 0), (true, 0, 1088), "the C1 offer");
    assert_eq!(d.block(2, 2, 0).2, 1024, "C2 had no residual");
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

/// 13.4's bound across is PW, not W: 40 wide, so PW 64 (N - 16 = 48), with
/// 48 (a multiple of 16) and 40 between. One vector of 48 half pels: quadrant
/// 0 (x0 0) starts at 24 and quadrant 1 (x0 16) at 40, both kept under N =
/// PW. A bound of W would move quadrant 1 to 24, one of 48 to 32. An even
/// vector keeps the six-tap filter out of it; `g`'s rule and `i`'s clamp
/// agree there.
#[test]
fn the_bound_across_is_pw_not_w() {
    for (rev, flags) in [(b'g', PLAIN), (b'i', PLAIN | 1 << 17)] {
        let (mut d, r) = textured(rev, 40, 32);
        let geo = d.geometry();
        assert_eq!((geo.width, geo.pw), (40, 64));
        let at = |x| ref_px(&r, &geo, 0, x, 0);
        assert!(
            at(40) != at(24) && at(40) != at(32),
            "the fixture tells them apart"
        );
        let mbs = vec![MbSpec::Motion(Vectors::One([48, 0])), MbSpec::Skip];
        let f = d
            .decode_packet(&inter(rev, 40, 32, flags, mbs), false)
            .unwrap();
        assert_eq!(px(f, 0, 0, 0), at(24), "{}", rev as char);
        assert_eq!(px(f, 0, 16, 0), at(40), "{}", rev as char);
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

/// Section 14's horizontal pass inside a decode: flag 15 alone switches it,
/// and an AC count opens an edge. RESIDUAL at q 0 (4 DC units a level) over
/// a flat 128: coding block 2 (raster (0, 1)) codes 50, so block row 0 is 0
/// and rows 1 to 3 predict 200 (residual 25); coding block 15 (3, 3) adds 8,
/// 232 (29); coding block 13, raster (3, 2), carries one AC level that keeps
/// it flat at 25. At y = 8 the step is 25: d0 6, d1 3. At y = 24, x 24..31,
/// the DCs differ by exactly 32, so only (3, 2)'s AC count opens the edge:
/// step 4, d0 1, d1 1, and its n of 1 moves p1 as well.
#[test]
fn the_residual_horizontal_pass_follows_flag_15_and_the_ac_counts() {
    let mut y = [0; 16];
    y[2] = 50;
    y[15] = 8;
    let run = |flags: u32| {
        let mut d = decoder(b'g', 32, 32);
        d.decode_packet(
            &key(b'g', 32, 32, PLAIN, vec![MbSpec::flat(0, 0, 0, 0)]),
            true,
        )
        .unwrap();
        let mb = MbSpec::Residual {
            vectors: Vectors::One([0, 0]),
            dq: -16,
            luma: PlaneSpec {
                dc: Some(y.to_vec()),
                ac: vec![(13, vec![(1, 1)])],
                codebook: false,
                reuse: false,
            },
            chroma: None,
        };
        let f = d
            .decode_packet(&inter(b'g', 32, 32, flags, vec![mb]), false)
            .unwrap();
        let col = |x: usize, rows: std::ops::Range<usize>| -> Vec<u8> {
            rows.map(|r| px(f, 0, x, r)).collect()
        };
        (col(4, 5..11), col(28, 21..27))
    };
    let (c4, c28) = run(HORZ);
    assert_eq!(c4, [128, 131, 134, 147, 150, 153], "y = 8 under 0x6000");
    assert_eq!(c28, [153, 154, 154, 156, 156, 157], "y = 24 under 0x6000");
    let (c4, c28) = run(VERT);
    assert_eq!(
        c4,
        [128, 128, 128, 153, 153, 153],
        "flag 15: no horizontal pass"
    );
    assert_eq!(c28, [153, 153, 153, 157, 157, 157]);
}

/// Residual DCs clamp to +-1023 and later blocks predict from the clamp: at
/// q 20 a level of 40 is 1280, clamped to 1023 (+128); the next block's -2
/// gives 959 (+120), where predicting from 1280 would give 1023 again. ADD
/// clips (12.4): over 192 those make 320 and 312, under 64 -64 and -56.
#[test]
fn residual_dcs_clamp_at_1023() {
    for (base, first, second, want) in [
        (-16, 40, -2, [192, 184]),
        (16, -40, 2, [64, 72]),
        (16, 40, -2, [255, 255]),
        (-16, -40, 2, [0, 0]),
    ] {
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

/// The rest of 8.3's table, each history kept apart from its neighbours:
/// RY holds 9 bits, so the next RESIDUAL's luma CBP takes the flip and the
/// 16 raw bits; RC1 and RC2 (one bit and two) and IC1 and IC2 (two and one)
/// each reuse into a different CBP (0 or 15), so a history stored from the
/// wrong plane reads AC the writer never wrote. And INTRA holds its residual
/// q prediction (20, from the RESIDUAL left of it), which the next RESIDUAL
/// predicts from.
#[test]
fn every_history_holds_its_own_plane() {
    let (mut d, _) = textured(b'g', 160, 32);
    let plane = |blocks: &[usize], reuse: bool| PlaneSpec {
        dc: None,
        ac: blocks.iter().map(|&b| (b, vec![(1, 1)])).collect(),
        codebook: false,
        reuse,
    };
    let residual = |dq: i32, luma: &[usize], chroma: Option<[PlaneSpec; 2]>| MbSpec::Residual {
        vectors: Vectors::One([0, 0]),
        dq,
        luma: plane(luma, false),
        chroma,
    };
    let mbs = vec![
        residual(
            4,
            &[0, 1, 2, 3, 4, 5, 6, 7, 8],
            Some([plane(&[0], false), plane(&[0, 1], false)]),
        ),
        MbSpec::Intra {
            dq: 0,
            planes: [
                plane(&[0], false),
                plane(&[0, 1], false),
                plane(&[2], false),
            ],
        },
        residual(0, &[15], Some([plane(&[], true), plane(&[3], false)])),
        MbSpec::Intra {
            dq: 0,
            planes: [
                plane(&[], false),
                plane(&[0, 1, 2, 3], true),
                plane(&[], true),
            ],
        },
        residual(2, &[5], None),
    ];
    let p = inter(b'g', 160, 32, PLAIN, mbs);
    d.decode_packet(&p, false).unwrap();
    let (end, len) = (d.frame_bits().end, 8 * p.len() as u64);
    assert!(end <= len && end + 32 > len, "ended at bit {end} of {len}");
    assert_eq!(
        d.quantisers(1, 0).1,
        20,
        "INTRA holds its residual prediction"
    );
    assert_eq!(d.quantisers(2, 0).1, 20);
    assert_eq!(d.quantisers(4, 0).1, 22);
    // MB 3's C1 reuse gave 15 from IC1's two bits: four intra blocks with AC
    // (a RESIDUAL block's count is read by no rule, 15.2, so none is asked).
    let n: Vec<u8> = [(6, 0), (7, 0), (6, 1), (7, 1)]
        .map(|(bx, by)| d.block(1, bx, by).1)
        .to_vec();
    assert_eq!(n, [1, 1, 1, 1], "MB 3's C1");
    assert_eq!(d.block(2, 6, 0).1, 0, "MB 3's C2 reused from one bit");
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
/// 16 are filtered, 24 not (16 * 3 is not under 48), in both chroma planes
/// and every column. At 64 lines (H16 = PH) chroma's y = 24 is filtered.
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
    // Chroma's y = 24 against a decode with the vertical edges alone, so the
    // edges at x = 8 can't hide a horizontal one: whole rows, both planes.
    let dec = |h: u32, f: u32| {
        decode_all(
            b'g',
            32,
            h,
            &busy(b'g', 32, h, f, None),
            LastEdge::FollowMap,
        )
    };
    let (on, vert) = (dec(48, EDGES), dec(48, VERT));
    for p in 1..3 {
        for r in 22..26 {
            assert_eq!(
                on[p][r * 16..][..16],
                vert[p][r * 16..][..16],
                "plane {p} row {r}"
            );
        }
    }
    let (on, vert) = (dec(64, EDGES), dec(64, VERT));
    for p in 1..3 {
        assert!(
            (22..26).any(|r| on[p][r * 16..][..16] != vert[p][r * 16..][..16]),
            "plane {p}: the edge is live where H16 = PH"
        );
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

/// 15.5 and 16: a frame without flag 16 filters every edge of an enabled
/// direction, whatever map an earlier frame left. Both frames are keyframes,
/// so the second depends on no reference: its decode after a mapped frame
/// equals a fresh decoder's, and that one filters y = 24 and x = 32, the
/// lines the first frame's maps switched off.
#[test]
fn a_frame_without_maps_reads_no_earlier_map() {
    let mut h = vec![false; 8];
    h[3] = true; // y = 24
    let mut v = vec![false; 8];
    v[4] = true; // x = 32
    let first = busy(b'i', 64, 64, EDGES | 1 << 16 | 1 << 17, Some((h, v)));
    let second = busy(b'i', 64, 64, EDGES | 1 << 17, None);
    let fresh = decode_all(b'i', 64, 64, &second, LastEdge::FollowMap);
    let off = decode_all(
        b'i',
        64,
        64,
        &busy(b'i', 64, 64, PLAIN | 1 << 17, None),
        LastEdge::FollowMap,
    );
    let y = |p: &Vec<Vec<u8>>, x: usize, r: usize| p[0][r * 64 + x];
    assert!(
        (22..26).any(|r| y(&fresh, 4, r) != y(&off, 4, r)),
        "y = 24 on"
    );
    assert!(
        (30..34).any(|x| y(&fresh, x, 4) != y(&off, x, 4)),
        "x = 32 on"
    );
    let mut d = decoder(b'i', 64, 64);
    d.decode_packet(&first, true).unwrap();
    let f = d.decode_packet(&second, true).unwrap();
    let after: Vec<Vec<u8>> = f.planes().iter().map(|pl| pl.data().to_vec()).collect();
    assert_eq!(
        after, fresh,
        "the first frame's maps leaked into the second"
    );
}

/// The open reference's last-edge fault (15.5, V14) behind its switch moves
/// one luma line and only where H16 = PH. 64 by 64: lines 6 (y 48, chroma y
/// 24) and 7 (y 56, the plane's last edge) off; the switch filters y = 56
/// alone, rows 54..57, and chroma still follows the map. 64 by 48: H16 48 <
/// PH 64, the map's last line (5, y 40) off; the switch changes nothing.
#[test]
fn the_last_edge_switch_moves_one_luma_line_where_h16_is_ph() {
    let flags = EDGES | 1 << 16 | 1 << 17;
    let mut h = vec![false; 8];
    h[6] = true;
    h[7] = true;
    let p = busy(b'i', 64, 64, flags, Some((h, vec![false; 8])));
    let follow = decode_all(b'i', 64, 64, &p, LastEdge::FollowMap);
    let quirk = decode_all(b'i', 64, 64, &p, LastEdge::AlwaysFiltered);
    assert_eq!(quirk[1..], follow[1..], "chroma follows the map");
    let rows: Vec<usize> = (0..64)
        .filter(|&r| quirk[0][r * 64..(r + 1) * 64] != follow[0][r * 64..(r + 1) * 64])
        .collect();
    assert_eq!(rows, [54, 55, 56, 57], "y = 56 alone");
    let mut h = vec![false; 6];
    h[5] = true;
    let p = busy(b'i', 64, 48, flags, Some((h, vec![false; 8])));
    let follow = decode_all(b'i', 64, 48, &p, LastEdge::FollowMap);
    let quirk = decode_all(b'i', 64, 48, &p, LastEdge::AlwaysFiltered);
    let all_on = busy(b'i', 64, 48, flags, Some((vec![false; 6], vec![false; 8])));
    let on = decode_all(b'i', 64, 48, &all_on, LastEdge::FollowMap);
    assert_ne!(on[0], follow[0], "line 5 off shows");
    assert_eq!(quirk, follow, "H16 < PH: the switch changes nothing");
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

/// 15.1's order: the smoother, then the edge filter. 64 by 32 `g`: MB 0 is
/// flat at 128 (DC 1024) and MB 1 gives every block one AC level, so block
/// (3, 0) is the plane's flat block beside an intra block with n 1. The
/// smoother leaves it at 128 (its usable neighbours share its DC), then the
/// edge at x = 32 (intra both sides, (0, 1)) moves it: unfiltered, row 3
/// reads q0 163 and q1 156 there, so step 35, d0 9, d1 4: x 30..33 = 132, 137,
/// 154, 152. The other order smooths 30 and 31 back to 128.
#[test]
fn the_smoother_runs_before_the_edge_filter() {
    let mut y = [0; 16];
    y[0] = 6;
    let busy_mb = MbSpec::Intra {
        dq: 0,
        planes: [
            PlaneSpec {
                dc: Some(y.to_vec()),
                ac: (0..16).map(|k| (k, vec![(5, 2)])).collect(),
                codebook: false,
                reuse: false,
            },
            PlaneSpec::default(),
            PlaneSpec::default(),
        ],
    };
    let decode = |flags: u32| {
        let p = key(
            b'g',
            64,
            32,
            flags,
            vec![MbSpec::flat(4, 0, 0, 0), busy_mb.clone()],
        );
        let mut d = decoder(b'g', 64, 32);
        let f = d.decode_packet(&p, true).unwrap();
        (0..64).map(|x| px(f, 0, x, 3)).collect::<Vec<u8>>()
    };
    let plain = decode(PLAIN);
    assert_eq!([plain[32], plain[33]], [163, 156], "the unfiltered q0, q1");
    assert_eq!(
        &decode(PLAIN | 0x18)[24..32],
        &[128; 8],
        "the smoother alone"
    );
    assert_eq!(&decode(EDGES | 0x18)[30..34], &[132, 137, 154, 152]);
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

/// 12.1 and 17: the largest levels a stream can carry decode without
/// overflow. q 36 (dq 20 on a slice's first MB), every block of every plane
/// with 63 AC levels of 2049 (all positive, then alternating) and DC levels
/// of 513: an INTRA keyframe, then a RESIDUAL with chroma. The transform's
/// inputs pass 2^24, so this runs its 64-bit lanes (a 32-bit pass would
/// overflow, a panic in a test build).
#[test]
fn the_largest_levels_a_stream_carries_decode() {
    for alt in [false, true] {
        let levels: Vec<(usize, i32)> = (1..64)
            .map(|i| (i, if alt && i % 2 == 1 { -2049 } else { 2049 }))
            .collect();
        let plane = |n: usize| PlaneSpec {
            dc: Some(vec![513; n]),
            ac: (0..n).map(|b| (b, levels.clone())).collect(),
            codebook: alt,
            reuse: false,
        };
        let mut d = decoder(b'g', 32, 32);
        let mb = MbSpec::Intra {
            dq: 20,
            planes: [plane(16), plane(4), plane(4)],
        };
        d.decode_packet(&key(b'g', 32, 32, PLAIN, vec![mb]), true)
            .unwrap();
        assert_eq!(d.quantisers(0, 0), (36, 16));
        assert_eq!(d.block(0, 3, 3).1, 63, "alt {alt}");
        let mb = MbSpec::Residual {
            vectors: Vectors::One([0, 0]),
            dq: 20,
            luma: plane(16),
            chroma: Some([plane(4), plane(4)]),
        };
        d.decode_packet(&inter(b'g', 32, 32, EDGES, vec![mb]), false)
            .unwrap();
        assert_eq!(d.quantisers(0, 0), (16, 36));
    }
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

/// `frame_bits` describes the last frame that decoded (sections 16 and 17: a
/// refused frame is no decoded predecessor). A refusal inside the slices (a
/// cut in slice 1, a cut in the last slice, the last macroblock's quantiser
/// past 36) leaves the keyframe's record whole: two slices of `g` 72 by 150
/// and eight of `i` 96 by 160 at video flags 0x13.
#[test]
fn a_refusal_in_the_slices_keeps_the_last_decoded_record() {
    for (rev, w, h, vf) in [(b'g', 72u32, 150u32, 0x10u32), (b'i', 96, 160, 0x13)] {
        let s = writer::seed_stream(rev, w, h, vf);
        let (k1, m1) = (&s[0].0, &s[1].0);
        let mut d = Decoder::new(rev, w, h, vf).unwrap();
        d.decode_packet(k1, true).unwrap();
        let k1_bits = d.frame_bits().clone();
        d.decode_packet(m1, false).unwrap();
        let m1_bits = d.frame_bits().clone();
        assert_ne!(k1_bits, m1_bits);
        let last = m1_bits.slice_starts.len() - 1;
        assert!(last > 0, "{}: more than one slice", rev as char);
        let mid = |k: usize| ((m1_bits.slice_starts[k] + m1_bits.slice_ends[k]) / 2 / 8) as usize;
        let geo = Geometry::new(w as usize, h as usize);
        let n = geo.mbw * geo.mbh;
        let mut q = writer::seed_inter(n, 1);
        q[n - 1] = MbSpec::flat(21, 0, 0, 0);
        let quantiser = writer::packet(rev, w, h, vf, false, &writer::seed_frame(rev, w, h, q, 1));
        for (bad, field) in [
            (&m1[..mid(0)], "macroblock"),
            (&m1[..mid(last)], "macroblock"),
            (&quantiser[..], "quantiser"),
        ] {
            let mut d = Decoder::new(rev, w, h, vf).unwrap();
            d.decode_packet(k1, true).unwrap();
            let e = d.decode_packet(bad, false).unwrap_err();
            assert_eq!(e.field(), field, "{}", rev as char);
            assert_eq!(d.frame_bits(), &k1_bits, "{} {field}", rev as char);
        }
    }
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
