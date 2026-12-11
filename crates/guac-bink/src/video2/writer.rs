//! Bink 2 `g` and `i` video packets built in code from video2.md's syntax
//! (design decision 8), for the unit tests here and the property test: an
//! intra frame of chosen DC and AC levels, an inter frame of SKIP, MOTION,
//! RESIDUAL and INTRA macroblocks, edge maps in their plain form. It makes no
//! attempt at compression: each element takes the simplest code that reads
//! back to the value asked for.
//!
//! The writer keeps the decoder's row state (CBP histories, the block-type
//! list) so each CBP and type is written against what the decoder will
//! predict from.

use super::decode::{Geometry, Revision, packet_words, slice_rows};
use super::syntax::{MbType, TYPE_LIST};
use super::tables::{AC_RUN_CODE0, AC_RUN_CODE1, CHROMA_CBP_REUSE, MV_CODE};
use crate::bits::BitWriter;

/// One plane of one macroblock.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaneSpec {
    /// One DC level a block (16 for Y, 4 for chroma) in block order; `None`
    /// writes the DC flag as 0.
    pub dc: Option<Vec<i32>>,
    /// The blocks with AC data (block order index) and their levels as
    /// (scan index 1 to 63, level). A block listed with no levels is coded
    /// and ends at once.
    pub ac: Vec<(usize, Vec<(usize, i32)>)>,
    /// The codebook bit: the coded blocks read `ac_run_code1`.
    pub codebook: bool,
    /// Chroma only: code the CBP as a reuse of the history; it must give the
    /// same CBP the levels ask for.
    pub reuse: bool,
}

impl PlaneSpec {
    /// DC levels only, no AC.
    pub fn dc(levels: &[i32]) -> PlaneSpec {
        PlaneSpec {
            dc: Some(levels.to_vec()),
            ..PlaneSpec::default()
        }
    }

    fn cbp_low(&self) -> u32 {
        self.ac.iter().fold(0, |p, (b, _)| p | 1 << b)
    }
}

/// A MOTION or RESIDUAL macroblock's coded deltas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vectors {
    One([i32; 2]),
    Four([[i32; 2]; 4]),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MbSpec {
    Intra {
        dq: i32,
        planes: [PlaneSpec; 3],
    },
    Skip,
    Motion(Vectors),
    Residual {
        vectors: Vectors,
        dq: i32,
        luma: PlaneSpec,
        /// C1 then C2; `None` writes chroma present = 0.
        chroma: Option<[PlaneSpec; 2]>,
    },
}

impl MbSpec {
    /// An INTRA macroblock of DC levels alone, the same in every block of a
    /// plane, with quantiser delta `dq`.
    pub fn flat(dq: i32, y: i32, c1: i32, c2: i32) -> MbSpec {
        MbSpec::Intra {
            dq,
            planes: [
                PlaneSpec::dc(&[y; 16]),
                PlaneSpec::dc(&[c1; 4]),
                PlaneSpec::dc(&[c2; 4]),
            ],
        }
    }

    fn ty(&self) -> MbType {
        match self {
            MbSpec::Intra { .. } => MbType::Intra,
            MbSpec::Skip => MbType::Skip,
            MbSpec::Motion(_) => MbType::Motion,
            MbSpec::Residual { .. } => MbType::Residual,
        }
    }
}

/// One frame's packet contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameSpec {
    pub flags: u32,
    /// `off` for lines 0 to n - 1 (line 0 unused), written in the plain form
    /// when frame flag 16 asks for maps: horizontal over H16/8 lines, vertical
    /// over PW/8.
    pub h_map: Vec<bool>,
    pub v_map: Vec<bool>,
    /// Every macroblock in raster order.
    pub mbs: Vec<MbSpec>,
}

impl FrameSpec {
    pub fn new(flags: u32, mbs: Vec<MbSpec>) -> FrameSpec {
        FrameSpec {
            flags,
            h_map: Vec::new(),
            v_map: Vec::new(),
            mbs,
        }
    }
}

/// Writes `len` bits of a code whose first bit is bit 0 of `value`.
fn put_code(w: &mut BitWriter, row: [u16; 2]) {
    w.put(u32::from(row[0]), u32::from(row[1]));
}

fn put_ones(w: &mut BitWriter, n: u32) {
    for _ in 0..n {
        w.put_bit(true);
    }
}

/// Section 9.1 backwards.
pub fn put_dq(w: &mut BitWriter, dq: i32) {
    let n = dq.unsigned_abs();
    match n {
        0..=2 => {
            w.put(n, 0);
            w.put_bit(true);
        }
        3 | 4 => {
            w.put(3, 0);
            w.put_bit(true);
            w.put_bit(n == 4);
        }
        5..=36 => {
            w.put(4, 0);
            w.put(5, n - 5);
        }
        _ => panic!("a quantiser delta of {dq}"),
    }
    if n != 0 {
        w.put_bit(dq < 0);
    }
}

/// Section 9.2 backwards: the low 16 bits `p` against the history `prev`,
/// with the codebook bit. Answers the CBP the decoder will read.
pub fn put_luma_cbp(w: &mut BitWriter, prev: u32, p: u32, codebook: bool) -> u32 {
    let mut count = (prev & 0xffff).count_ones();
    let mut flip = 0;
    if count >= 8 {
        count = 16 - count;
        flip = 0xffff;
    }
    let read = p ^ flip;
    if read == 0 {
        w.put_bit(true);
    } else {
        w.put_bit(false);
        if count >= 4 {
            w.put(16, read);
        } else {
            for nibble in 0..4 {
                let v = (read >> (4 * nibble)) & 0xf;
                if v == 0 {
                    w.put_bit(true);
                } else {
                    w.put_bit(false);
                    w.put(4, v);
                }
            }
        }
    }
    w.put_bit(codebook);
    if codebook { p | p << 16 } else { p }
}

/// Section 9.3 backwards.
pub fn put_chroma_cbp(w: &mut BitWriter, prev: u32, p: u32, codebook: bool, reuse: bool) -> u32 {
    let want = if codebook { p | p << 16 } else { p };
    if reuse {
        let got = (prev & 0xf_0000) | u32::from(CHROMA_CBP_REUSE[(prev & 0xf) as usize]);
        assert_eq!(
            got, want,
            "a reused chroma CBP gives {got:#x}, not {want:#x}"
        );
        w.put_bit(true);
        return got;
    }
    w.put_bit(false);
    w.put(4, p);
    w.put_bit(codebook);
    want
}

/// Section 9.4 backwards (the eleventh one's extra bit written as 0).
pub fn put_dc_level(w: &mut BitWriter, v: i32) {
    let a = v.unsigned_abs();
    assert!(a <= 513, "a DC level of {v}");
    if a <= 3 {
        put_ones(w, a);
        w.put_bit(false);
    } else {
        let k = 31 - (a - 2).leading_zeros();
        let n = k + 3;
        put_ones(w, n);
        w.put_bit(false);
        w.put(k, a - 2 - (1 << k));
    }
    if a != 0 {
        w.put_bit(v < 0);
    }
}

/// One AC level of section 9.5 backwards.
pub fn put_ac_level(w: &mut BitWriter, v: i32) {
    let a = v.unsigned_abs();
    assert!((1..=2049).contains(&a), "an AC level of {v}");
    if a <= 3 {
        put_ones(w, a - 1);
        w.put_bit(false);
    } else {
        let k = 31 - (a - 2).leading_zeros();
        let ones = k + 2;
        put_ones(w, ones);
        if ones < 12 {
            w.put_bit(false);
        }
        w.put(k, a - 2 - (1 << k));
    }
    w.put_bit(v < 0);
}

/// One block's AC (section 9.5 backwards): runs of 10 or less take their own
/// symbol, longer ones symbol 11 and 6 bits; end of block unless the last
/// level sits at scan index 63.
pub fn put_ac_block(w: &mut BitWriter, levels: &[(usize, i32)], codebook: bool) {
    let table = if codebook {
        &AC_RUN_CODE1
    } else {
        &AC_RUN_CODE0
    };
    let mut sorted = levels.to_vec();
    sorted.sort_by_key(|l| l.0);
    let mut i = 1;
    for (pos, level) in sorted {
        assert!(pos >= i && pos < 64, "scan index {pos} after {i}");
        let run = pos - i;
        if run <= 10 {
            put_code(w, table[run]);
        } else {
            put_code(w, table[11]);
            w.put(6, run as u32);
        }
        put_ac_level(w, level);
        i = pos + 1;
    }
    if i < 64 {
        put_code(w, table[12]);
    }
}

/// One vector component (section 9.6 backwards).
pub fn put_mv_component(w: &mut BitWriter, v: i32) {
    if (-7..=7).contains(&v) {
        let sym = (0..15).find(|&s| i32::from(MV_CODE[s][2]) == v).unwrap();
        w.put(MV_CODE[sym][0] as u32, MV_CODE[sym][1] as u32);
        return;
    }
    w.put(MV_CODE[15][0] as u32, MV_CODE[15][1] as u32);
    let a = v.unsigned_abs();
    let u = 31 - (a / 8).leading_zeros();
    assert!(u <= 12, "a vector component of {v}");
    w.put(u, 0);
    if u < 12 {
        w.put_bit(true);
    }
    let t = ((a - (8 << u)) << 1) | u32::from(v > 0);
    w.put(u + 4, t);
}

pub fn put_vectors(w: &mut BitWriter, v: &Vectors) {
    match v {
        Vectors::One(d) => {
            w.put_bit(true);
            put_mv_component(w, d[0]);
            put_mv_component(w, d[1]);
        }
        Vectors::Four(d) => {
            w.put_bit(false);
            for axis in 0..2 {
                for q in d {
                    put_mv_component(w, q[axis]);
                }
            }
        }
    }
}

/// Section 8.1 backwards: the type's place in the row's list, then the swap.
pub fn put_block_type(w: &mut BitWriter, list: &mut [MbType; 4], t: MbType) {
    let j = list.iter().position(|&x| x == t).unwrap();
    match j {
        0 => w.put(1, 1),
        1 => w.put(2, 0b10),
        3 => w.put(3, 0b100),
        _ => w.put(3, 0),
    }
    if j > 0 {
        list.swap(j - 1, j);
    }
}

/// A plane's CBP (luma or chroma), DC flag, levels and AC, against history
/// `prev`. Answers the CBP written.
fn put_plane(w: &mut BitWriter, luma: bool, prev: u32, spec: &PlaneSpec) -> u32 {
    let blocks = if luma { 16 } else { 4 };
    let p = spec.cbp_low();
    let cbp = if luma {
        put_luma_cbp(w, prev, p, spec.codebook)
    } else {
        put_chroma_cbp(w, prev, p, spec.codebook, spec.reuse)
    };
    w.put_bit(spec.dc.is_some());
    if let Some(dc) = &spec.dc {
        assert_eq!(dc.len(), blocks, "DC levels a block");
        for &v in dc {
            put_dc_level(w, v);
        }
    }
    let mut ac = spec.ac.clone();
    ac.sort_by_key(|a| a.0);
    for (b, levels) in &ac {
        put_ac_block(w, levels, cbp & (1 << (16 + b)) != 0);
    }
    cbp
}

struct Row {
    hist: [u32; 6],
    types: [MbType; 4],
}

fn put_mb(w: &mut BitWriter, row: &mut Row, key: bool, mb: &MbSpec) {
    if key {
        assert!(
            matches!(mb, MbSpec::Intra { .. }),
            "a keyframe is all INTRA"
        );
    } else {
        put_block_type(w, &mut row.types, mb.ty());
    }
    match mb {
        MbSpec::Intra { dq, planes } => {
            put_dq(w, *dq);
            row.hist[0] = put_plane(w, true, row.hist[0], &planes[0]);
            row.hist[1] = put_plane(w, false, row.hist[1], &planes[1]);
            row.hist[2] = put_plane(w, false, row.hist[2], &planes[2]);
        }
        MbSpec::Skip => {}
        MbSpec::Motion(v) => put_vectors(w, v),
        MbSpec::Residual {
            vectors,
            dq,
            luma,
            chroma,
        } => {
            put_vectors(w, vectors);
            put_dq(w, *dq);
            row.hist[3] = put_plane(w, true, row.hist[3], luma);
            w.put_bit(chroma.is_some());
            match chroma {
                Some([c1, c2]) => {
                    row.hist[4] = put_plane(w, false, row.hist[4], c1);
                    row.hist[5] = put_plane(w, false, row.hist[5], c2);
                }
                None => {
                    row.hist[4] = 0;
                    row.hist[5] = 0;
                }
            }
        }
    }
}

/// A seed keyframe's macroblocks: DC levels in every block, two AC levels in
/// one luma block a macroblock (the codebook bit alternating), `salt` moving
/// the levels and the first quantiser so no two keyframes are alike.
pub fn seed_key(n: usize, salt: usize) -> Vec<MbSpec> {
    (0..n)
        .map(|i| MbSpec::Intra {
            dq: if i == 0 { 4 + salt as i32 } else { 0 },
            planes: [
                PlaneSpec {
                    dc: Some(
                        (0..16)
                            .map(|k| ((k * 5 + i * 3 + salt) % 9) as i32 - 4)
                            .collect(),
                    ),
                    ac: vec![((i + salt) % 16, vec![(1, 3), (9, -7)])],
                    codebook: (i + salt).is_multiple_of(2),
                    reuse: false,
                },
                PlaneSpec::dc(&[1, -1, (salt % 3) as i32, 0]),
                PlaneSpec::dc(&[0, 2, -2, (salt % 2) as i32]),
            ],
        })
        .collect()
}

/// A seed inter frame's macroblocks: SKIP, MOTION of four vectors, RESIDUAL,
/// INTRA and MOTION of one vector in turn, `salt` shifting the turn and the
/// vectors.
pub fn seed_inter(n: usize, salt: usize) -> Vec<MbSpec> {
    (0..n)
        .map(|i| match (i + salt) % 5 {
            0 => MbSpec::Skip,
            1 => MbSpec::Motion(Vectors::Four([
                [3 + salt as i32, -1],
                [9, 2],
                [-9, salt as i32],
                [1, 7],
            ])),
            2 => MbSpec::Residual {
                vectors: Vectors::One([-5, 6 - salt as i32]),
                dq: 1,
                luma: PlaneSpec {
                    dc: Some(vec![2; 16]),
                    ac: vec![(3, vec![(5, 7)])],
                    codebook: false,
                    reuse: false,
                },
                chroma: Some([PlaneSpec::dc(&[1, 1, 1, 1]), PlaneSpec::default()]),
            },
            3 => MbSpec::flat(0, 1, salt as i32, -1),
            _ => MbSpec::Motion(Vectors::One([salt as i32 * 3 - 4, 5])),
        })
        .collect()
}

/// A seed frame of these macroblocks: the discs' most common flags words
/// (`g` 0x2018, `i` 0x32018, so `i` carries both edge maps), and in `i` maps
/// that `salt` moves.
pub fn seed_frame(rev: u8, width: u32, height: u32, mbs: Vec<MbSpec>, salt: usize) -> FrameSpec {
    let geo = Geometry::new(width as usize, height as usize);
    let mut f = FrameSpec::new(if rev == b'g' { 0x2018 } else { 0x32018 }, mbs);
    if rev == b'i' {
        f.h_map = (0..geo.h16 / 8).map(|l| (l + salt) % 3 == 1).collect();
        f.v_map = (0..geo.pw / 8).map(|l| (l + salt) % 4 == 2).collect();
    }
    f
}

/// Six packets with their keyframe bits, K1 M1 M2 K2 M3 M4, each keyframe and
/// inter frame of its own salt: a stream with a second keyframe to seek to,
/// for the decoder seam's contracts (openspec AW.130) and seeking.
pub fn seed_stream(rev: u8, width: u32, height: u32, video_flags: u32) -> Vec<(Vec<u8>, bool)> {
    let geo = Geometry::new(width as usize, height as usize);
    let n = geo.mbw * geo.mbh;
    [
        (true, 0),
        (false, 1),
        (false, 2),
        (true, 3),
        (false, 4),
        (false, 0),
    ]
    .into_iter()
    .map(|(key, salt)| {
        let mbs = if key {
            seed_key(n, salt)
        } else {
            seed_inter(n, salt)
        };
        let f = seed_frame(rev, width, height, mbs, salt);
        (packet(rev, width, height, video_flags, key, &f), key)
    })
    .collect()
}

/// Two whole movies (video flags 0x10) that the open reference's two
/// reproducible faults change, for the harness's tests of what it measures:
///
/// - `g` 64 by 112 (H16 112, PH 128, two slices, so not the one-slice
///   picture the reference misreads, 6.1): a keyframe of distinct flat
///   blocks, then an inter frame of SKIPs but its last row. There MB (0, 3)
///   codes quadrant 3, wholly in the padding, an odd vertical component
///   starting at N-19 (the reference keeps its half pel, the rule moves it to
///   N-21, 13.4 and V18), and MB (1, 3) is a flat INTRA whose padding blocks
///   predict their DCs from those pixels' offered DCs (11.2, 11.4). The
///   smoother at threshold 255 carries the DCs into the last visible block
///   row (15.3), as on the discs' bottom macroblock rows.
/// - `i` 64 by 64 (H16 = PH): one keyframe of blocks with AC, every edge on
///   but lines 6 and 7 of the horizontal map, line 7 being the plane's last
///   horizontal edge, which the reference filters anyway (15.5, V14).
pub fn fault_movies() -> [Vec<u8>; 2] {
    use crate::error::Family;
    use crate::fixtures::{FrameSpec as Container, Movie};
    const PLAIN: u32 = 0xe000;
    let geo = Geometry::new(64, 112);
    let flat: Vec<MbSpec> = (0..geo.mbw * geo.mbh)
        .map(|i| {
            let y: Vec<i32> = (0..16).map(|k| ((k * 5 + i * 3) % 7) as i32 - 3).collect();
            let c1 = [((i * 2) % 5) as i32 - 2, 1, -1, 2];
            let c2 = [1, ((i * 3) % 5) as i32 - 2, 0, -2];
            MbSpec::Intra {
                dq: if i == 0 { 4 } else { 0 },
                planes: [PlaneSpec::dc(&y), PlaneSpec::dc(&c1), PlaneSpec::dc(&c2)],
            }
        })
        .collect();
    let mut motion = vec![MbSpec::Skip; 6];
    motion.push(MbSpec::Motion(Vectors::Four([
        [0, 0],
        [0, 0],
        [0, 0],
        [0, -37],
    ])));
    motion.push(MbSpec::flat(0, 0, 0, 0));
    let g = Movie::new(Family::Bink2, b'g', 64, 112)
        .video_flags(0x10)
        .frame(Container::new(
            true,
            vec![],
            packet(b'g', 64, 112, 0x10, true, &FrameSpec::new(PLAIN, flat)),
        ))
        .frame(Container::new(
            false,
            vec![],
            packet(
                b'g',
                64,
                112,
                0x10,
                false,
                &FrameSpec::new(PLAIN | 0xff, motion),
            ),
        ))
        .build();
    let geo = Geometry::new(64, 64);
    let busy: Vec<MbSpec> = (0..geo.mbw * geo.mbh)
        .map(|i| {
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
            MbSpec::Intra {
                dq: if i == 0 { 8 } else { 0 },
                planes: [plane(16, 0), plane(4, 1), plane(4, 2)],
            }
        })
        .collect();
    let mut spec = FrameSpec::new(0x2000 | 1 << 16 | 1 << 17, busy);
    spec.h_map = vec![false; 8];
    spec.h_map[6] = true;
    spec.h_map[7] = true;
    spec.v_map = vec![false; 8];
    let i = Movie::new(Family::Bink2, b'i', 64, 64)
        .video_flags(0x10)
        .frame(Container::new(
            true,
            vec![],
            packet(b'i', 64, 64, 0x10, true, &spec),
        ))
        .build();
    [g, i]
}

/// A whole video packet for a `g` or `i` movie of this size and video flags:
/// the flags word, the slice offset words (each later slice's byte offset),
/// the edge maps when frame flag 16 is set (`i`), and every slice from its
/// boundary, padded to whole words.
///
/// # Panics
/// On a revision other than `g` or `i`, a macroblock count other than the
/// picture's, or a value no code can carry.
pub fn packet(
    revision: u8,
    width: u32,
    height: u32,
    video_flags: u32,
    keyframe: bool,
    frame: &FrameSpec,
) -> Vec<u8> {
    let rev = match revision {
        b'g' => Revision::G,
        b'i' => Revision::I,
        r => panic!("revision {r}"),
    };
    let geo = Geometry::new(width as usize, height as usize);
    assert_eq!(frame.mbs.len(), geo.mbw * geo.mbh, "one spec a macroblock");
    let words = packet_words(rev, video_flags);
    let rows = slice_rows(rev, &geo, words);
    let mut w = BitWriter::new();
    w.put(32, frame.flags);
    for _ in 1..words {
        w.put(32, 0);
    }
    if rev == Revision::I && frame.flags & (1 << 16) != 0 {
        let maps = [
            (1 << 15, &frame.h_map, geo.h16 / 8),
            (1 << 14, &frame.v_map, geo.pw / 8),
        ];
        for (off_bit, map, n) in maps {
            if frame.flags & off_bit != 0 {
                continue;
            }
            w.put_bit(false);
            for i in 1..n {
                w.put_bit(map.get(i).copied().unwrap_or(false));
            }
        }
    }
    let mut offsets = Vec::new();
    for k in 0..rows.len() - 1 {
        let (first, end) = (rows[k], rows[k + 1]);
        if k > 0 && first < end {
            w.align_to(32);
        }
        if k > 0 {
            offsets.push((w.len_bits() / 8) as u32);
        }
        for y in first..end {
            let mut row = Row {
                hist: [0; 6],
                types: TYPE_LIST,
            };
            for x in 0..geo.mbw {
                put_mb(&mut w, &mut row, keyframe, &frame.mbs[y * geo.mbw + x]);
            }
        }
    }
    let mut bytes = w.finish_words();
    for (k, off) in offsets.iter().enumerate().take(words - 1) {
        bytes[4 + 4 * k..8 + 4 * k].copy_from_slice(&off.to_le_bytes());
    }
    bytes
}
