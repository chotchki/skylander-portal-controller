//! The decoder proper: a packet's header words and slices (video2.md section
//! 6), the macroblock loop (7 to 13) and the frame filters (15), with the
//! state section 7 says lasts a slice, a row, a frame or the stream.

use super::filter::{self, BlockView, Edges};
use super::motion;
use super::reader::{Code, Reader};
use super::recon::{self, clip8, med};
use super::syntax::{self, MbType, TYPE_LIST};
use super::tables::{
    AC_MULT_INTER, AC_MULT_INTRA_CHROMA, AC_MULT_INTRA_LUMA, AC_RUN_CODE0, AC_RUN_CODE1,
    LUMA_BLOCK_POS, MV_CODE, SCAN, SLICE_COUNT,
};
use crate::error::{Error, Kind, Layer};
use crate::frame::{Frame, Plane};

/// The two revisions this page decodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Revision {
    G,
    I,
}

/// Frame flag bits (section 6.2).
pub mod flags {
    /// The flat-block smoother's threshold in pixel levels; 0 is off.
    pub const SMOOTH: u32 = 0xff;
    /// Must be set: the newer syntax.
    pub const NEWER: u32 = 1 << 13;
    /// No filtering across vertical block edges, both stages.
    pub const NO_VERT: u32 = 1 << 14;
    /// No filtering across horizontal block edges, both stages.
    pub const NO_HORZ: u32 = 1 << 15;
    /// Edge maps precede slice 1 (revision `i`).
    pub const EDGE_MAPS: u32 = 1 << 16;
    /// Vectors leaving the picture are clamped (revision `i`).
    pub const CLAMP: u32 = 1 << 17;
    /// Revision `j`'s switch (6.2's table), never on the discs (V2). Ignored
    /// in `g`; refused in `i` by 6.2's Rules line and section 17, since RAD's
    /// converter neither ignores it nor decodes it `j`'s way (V19). What RAD
    /// parses under it is the page's `OPEN:` (openspec AW.105).
    pub const J_ONLY: u32 = 1 << 18;
}

/// Video flag bits (section 3) this page knows: bit 4 (colour range, no
/// effect on the planes) and, for `i`, bits 0-1 (the slice count).
pub const VIDEO_FLAG_RANGE: u32 = 0x10;

/// Section 4's sizes, in pixels and macroblocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub width: usize,
    pub height: usize,
    /// The padded picture: width and height up to multiples of 32.
    pub pw: usize,
    pub ph: usize,
    pub mbw: usize,
    pub mbh: usize,
    /// Height up to a multiple of 16: the vertical bound of motion and of the
    /// horizontal edge filter.
    pub h16: usize,
}

impl Geometry {
    pub fn new(width: usize, height: usize) -> Geometry {
        let pw = width.div_ceil(32) * 32;
        let ph = height.div_ceil(32) * 32;
        Geometry {
            width,
            height,
            pw,
            ph,
            mbw: pw / 32,
            mbh: ph / 32,
            h16: height.div_ceil(16) * 16,
        }
    }
}

/// Section 6.1's S: the packet's header words. `g` always carries two, a
/// one-slice picture included; `i` takes `slice_count[video flags & 3]`.
pub fn packet_words(rev: Revision, video_flags: u32) -> usize {
    match rev {
        Revision::G => 2,
        Revision::I => usize::from(SLICE_COUNT[(video_flags & 3) as usize]),
    }
}

/// Section 6.3: each slice's first macroblock row, then MBH. `g` splits at
/// the floor of half (one slice under 4 rows); `i` runs the even split, which
/// gives its first slice the ceiling of half with S = 2.
pub fn slice_rows(rev: Revision, geo: &Geometry, words: usize) -> Vec<usize> {
    let mbh = geo.mbh;
    match rev {
        Revision::G if mbh < 4 => vec![0, mbh],
        Revision::G => vec![0, mbh / 2, mbh],
        Revision::I => {
            let s = words;
            let mut rows = vec![0usize; s + 1];
            let mut start = 0usize;
            let mut end = geo.ph + 32 * s - 1;
            for k in 0..s - 1 {
                start += ((end - start) / (s - k)) & !31;
                end -= 32;
                // A slice past the picture has no rows: it reads nothing.
                rows[k + 1] = (start / 32).min(mbh);
            }
            rows[s] = mbh;
            rows
        }
    }
}

/// An upper bound of the heap a decoder of this picture holds once it has
/// decoded (two padded frames, the per-block state, the maps), for the
/// hostile-input budget (design decision 4).
pub fn heap_bound(width: usize, height: usize) -> usize {
    let geo = Geometry::new(width, height);
    let pixels = geo.pw * geo.ph;
    // Two frames of 1.5 bytes a pixel; block state of 6 bytes a luma block
    // and half that again for chroma (9/64 a pixel, counted as 12/64 for a
    // margin); vectors and maps; scratch (about 15.5 KB of it is fixed).
    3 * pixels + pixels * 12 / 64 + 16 * geo.mbw * geo.mbh * 4 + 64 * 1024
}

fn err(field: &'static str, kind: Kind) -> Error {
    Error::new(Layer::Video2, field, kind)
}

/// The three prefix codes, built once a decoder from the page's tables.
#[derive(Debug, Clone)]
struct Codes {
    run0: Code,
    run1: Code,
    mv: Code,
}

impl Codes {
    fn new() -> Codes {
        let rows = |t: &[[u16; 2]]| {
            t.iter()
                .map(|r| (u32::from(r[0]), u32::from(r[1])))
                .collect::<Vec<_>>()
        };
        let mv: Vec<(u32, u32)> = MV_CODE.iter().map(|r| (r[0] as u32, r[1] as u32)).collect();
        Codes {
            run0: Code::new(&rows(&AC_RUN_CODE0)),
            run1: Code::new(&rows(&AC_RUN_CODE1)),
            mv: Code::new(&mv),
        }
    }
}

/// Section 15.2's per-block state of one plane, frame-wide (revision `f`'s
/// too, video2f.md 7).
#[derive(Debug, Clone)]
pub(super) struct Blocks {
    pub(super) bw: usize,
    pub(super) bh: usize,
    pub(super) intra: Vec<bool>,
    pub(super) n: Vec<u8>,
    pub(super) dc: Vec<i32>,
}

impl Blocks {
    pub(super) fn new(bw: usize, bh: usize) -> Blocks {
        Blocks {
            bw,
            bh,
            intra: vec![false; bw * bh],
            n: vec![0; bw * bh],
            dc: vec![0; bw * bh],
        }
    }
}

/// What a frame's decode leaves for a caller checking the bitstream's shape
/// (the slice offset words are section 6.1's desync alarm).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FrameBits {
    /// The bit each slice with rows started at.
    pub slice_starts: Vec<u64>,
    /// The bit after each such slice's last macroblock.
    pub slice_ends: Vec<u64>,
    /// The bit after the last macroblock.
    pub end: u64,
}

impl FrameBits {
    /// Room for `slices` slices' starts and ends, so writing a frame's
    /// record never allocates (AW.241); nothing once the room is there.
    pub(super) fn make_room(&mut self, slices: usize) {
        for v in [&mut self.slice_starts, &mut self.slice_ends] {
            v.reserve_exact(slices.saturating_sub(v.len()));
        }
    }
}

/// The six CBP histories of a row (section 8.3), by kind.
const IY: usize = 0;
const IC1: usize = 1;
const IC2: usize = 2;
const RY: usize = 3;
const RC1: usize = 4;
const RC2: usize = 5;

/// A row's state: CBP histories and the block-type list (section 7).
struct Row {
    hist: [u32; 6],
    types: [MbType; 4],
}

/// Internal plane order is the coding order: Y, C1 (Cr), C2 (Cb). A frame
/// holds Y, U, V, so C1 is its plane 2 and C2 its plane 1 (section 4).
pub(super) const FRAME_PLANE: [usize; 3] = [0, 2, 1];

/// Everything sized by the picture, allocated on the first decode so that
/// opening a decoder costs nothing (a hostile header can't make `open` big).
struct State {
    cur: Frame,
    prev: Frame,
    blocks: [Blocks; 3],
    /// Quadrant vectors, (2 MBW) by (2 MBH): what prediction and the frame
    /// filter read.
    qvec: Vec<[i32; 2]>,
    q_intra: Vec<i32>,
    q_res: Vec<i32>,
    h_off: Vec<bool>,
    v_off: Vec<bool>,
    /// One macroblock's coefficients: Y blocks 0-15 in coding order, C1 16-19,
    /// C2 20-23. Zeroed after use, since a coded block's array starts at zero
    /// (12.1).
    coef: Vec<[i32; 64]>,
    level: [i32; 24],
    count: [u8; 24],
    /// A RESIDUAL macroblock's residual per plane: 32 by 32, 16 by 16 twice.
    res: [Vec<i32>; 3],
    /// A macroblock whose decode is described in `log`, for a lane chasing a
    /// difference (set under `test-fixtures`).
    watch: Option<(usize, usize)>,
    log: Vec<String>,
    /// The decoder's [`PaddingQuadrant`], copied in at each packet.
    #[cfg(any(test, feature = "test-fixtures"))]
    padding: PaddingQuadrant,
}

impl State {
    fn new(geo: &Geometry) -> State {
        let (lw, lh) = (geo.pw / 8, geo.ph / 8);
        State {
            cur: padded_frame(geo),
            prev: padded_frame(geo),
            blocks: [
                Blocks::new(lw, lh),
                Blocks::new(lw / 2, lh / 2),
                Blocks::new(lw / 2, lh / 2),
            ],
            qvec: vec![[0, 0]; 4 * geo.mbw * geo.mbh],
            q_intra: vec![0; geo.mbw * geo.mbh],
            q_res: vec![0; geo.mbw * geo.mbh],
            h_off: vec![false; geo.h16 / 8 + 1],
            v_off: vec![false; geo.pw / 8 + 1],
            coef: vec![[0; 64]; 24],
            level: [0; 24],
            count: [0; 24],
            res: [vec![0; 32 * 32], vec![0; 16 * 16], vec![0; 16 * 16]],
            watch: None,
            log: Vec::new(),
            #[cfg(any(test, feature = "test-fixtures"))]
            padding: PaddingQuadrant::FollowRule,
        }
    }
}

/// Where the macroblock being decoded sits and what its frame says.
#[derive(Clone, Copy)]
struct Mb {
    x: usize,
    y: usize,
    /// The slice's first macroblock row.
    top: usize,
    flags: u32,
    key: bool,
}

/// Which matrix dequantises a plane's AC (section 12.1).
#[derive(Clone, Copy)]
enum Matrix {
    IntraLuma,
    IntraChroma,
    Inter,
}

impl Matrix {
    fn table(self) -> &'static [[u16; 64]; 4] {
        match self {
            Matrix::IntraLuma => &AC_MULT_INTRA_LUMA,
            Matrix::IntraChroma => &AC_MULT_INTRA_CHROMA,
            Matrix::Inter => &AC_MULT_INTER,
        }
    }
}

/// Whether the reference's quirk at the plane's last horizontal edge is on:
/// the open reference filters the last edge-map line whatever its flag says
/// when that line is the plane's last horizontal edge (video2.md 15.5, V14).
/// RAD doesn't; only a comparison with the open reference wants it, so the
/// shipping build has the map's rule alone (`AlwaysFiltered` and the
/// re-export are test builds only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LastEdge {
    #[default]
    FollowMap,
    #[cfg(any(test, feature = "test-fixtures"))]
    AlwaysFiltered,
}

impl LastEdge {
    /// Whether the quirk is on: never in a shipping build.
    fn quirk(self) -> bool {
        #[cfg(any(test, feature = "test-fixtures"))]
        return self == LastEdge::AlwaysFiltered;
        #[cfg(not(any(test, feature = "test-fixtures")))]
        {
            let LastEdge::FollowMap = self;
            false
        }
    }
}

/// Whether the reference's fault in `g`'s padding quadrants is on: it keeps
/// the half pel of an odd vertical component starting at N-19 in a quadrant
/// wholly below H16, where the rule (and RAD) moves it (video2.md 13.4, V18).
/// Only a comparison with the open reference wants it: test builds only.
#[cfg(any(test, feature = "test-fixtures"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PaddingQuadrant {
    #[default]
    FollowRule,
    KeepHalfPel,
}

/// A Bink 2 `g` or `i` video decoder, independent of the crate's decoder
/// trait (a thin adapter in `video2` implements it).
pub struct Decoder {
    rev: Revision,
    geo: Geometry,
    words: usize,
    slices: Vec<usize>,
    codes: Codes,
    state: Option<Box<State>>,
    have_ref: bool,
    last_edge: LastEdge,
    #[cfg(any(test, feature = "test-fixtures"))]
    padding: PaddingQuadrant,
    frame_filters: bool,
    /// The last decoded frame's record, and the one being written: swapped
    /// in once a frame's slices all decode, so a refusal leaves the record
    /// whole. Both are sized for the slice count on the first decode, a few
    /// words each, so no later frame allocates (AW.241).
    bits: FrameBits,
    next: FrameBits,
}

impl Decoder {
    /// A decoder for `revision` (`g` or `i`) at `width` by `height` with the
    /// header's video flags, or a refusal by name (section 3).
    pub fn new(revision: u8, width: u32, height: u32, video_flags: u32) -> Result<Decoder, Error> {
        let rev = match revision {
            b'g' => Revision::G,
            b'i' => Revision::I,
            other => {
                return Err(err(
                    "revision",
                    Kind::UnsupportedRevision {
                        family: crate::error::Family::Bink2,
                        revision: other,
                    },
                ));
            }
        };
        if video_flags & (1 << 20) != 0 {
            return Err(err("video flags", Kind::Unsupported("alpha plane")));
        }
        if rev == Revision::G && video_flags & (0x7 << 28) != 0 {
            return Err(err(
                "video flags",
                Kind::Unsupported("a doubled frame (video flags bits 28 to 30)"),
            ));
        }
        let known = match rev {
            Revision::G => VIDEO_FLAG_RANGE,
            Revision::I => VIDEO_FLAG_RANGE | 3,
        };
        if video_flags & !known != 0 {
            return Err(err(
                "video flags",
                Kind::Unsupported("video flag bits video2.md does not list"),
            ));
        }
        // Section 17 takes the sizes from container.md: each side on its own.
        let max = crate::container::MAX_DIMENSION;
        for (field, v) in [("width", width), ("height", height)] {
            if !(1..=max).contains(&v) {
                return Err(err(
                    field,
                    Kind::OutOfRange {
                        value: i64::from(v),
                        min: 1,
                        max: i64::from(max),
                    },
                ));
            }
        }
        let geo = Geometry::new(width as usize, height as usize);
        let words = packet_words(rev, video_flags);
        let slices = slice_rows(rev, &geo, words);
        Ok(Decoder {
            rev,
            geo,
            words,
            slices,
            codes: Codes::new(),
            state: None,
            have_ref: false,
            last_edge: LastEdge::FollowMap,
            #[cfg(any(test, feature = "test-fixtures"))]
            padding: PaddingQuadrant::FollowRule,
            frame_filters: true,
            bits: FrameBits::default(),
            next: FrameBits::default(),
        })
    }

    pub fn geometry(&self) -> Geometry {
        self.geo
    }

    pub fn revision(&self) -> Revision {
        self.rev
    }

    /// The header words a packet carries (section 6.1's S).
    pub fn packet_words(&self) -> usize {
        self.words
    }

    /// Each slice's first row, then MBH.
    pub fn slice_rows(&self) -> &[usize] {
        &self.slices
    }

    /// Where the last decoded frame's slices started and its macroblocks
    /// ended, in bits from the packet's start. A refused frame leaves it as
    /// it was.
    pub fn frame_bits(&self) -> &FrameBits {
        &self.bits
    }

    /// Describes macroblock (x, y)'s decode in every later frame, read back
    /// by [`watched`](Self::watched): a lane's tool for chasing a difference.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn watch(&mut self, mb: Option<(usize, usize)>) {
        let geo = self.geo;
        let st = self.state.get_or_insert_with(|| Box::new(State::new(&geo)));
        st.watch = mb;
        st.log.clear();
    }

    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn watched(&self) -> &[String] {
        self.state.as_ref().map_or(&[], |s| &s.log)
    }

    /// Turns the in-loop frame filters off (section 15), so a keyframe can be
    /// measured against the reference before them (AW.11). Never off by
    /// default.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn set_frame_filters(&mut self, on: bool) {
        self.frame_filters = on;
    }

    /// Reproduces the open reference's fault at the last horizontal edge
    /// (video2.md 15.5) so that its planes can be compared byte for byte on
    /// the 576-line files. Never on by default: RAD follows the map.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn set_last_edge(&mut self, mode: LastEdge) {
        self.last_edge = mode;
    }

    /// Reproduces the open reference's fault in `g`'s padding quadrants
    /// (video2.md 13.4, V18) so that its planes can be compared byte for byte
    /// on the `g` files. Never on by default: RAD follows the rule.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn set_padding_quadrants(&mut self, mode: PaddingQuadrant) {
        self.padding = mode;
    }

    /// Decodes one video packet with its index keyframe bit. A refused frame
    /// leaves the reference as it was (section 17).
    pub fn decode_packet(&mut self, packet: &[u8], keyframe: bool) -> Result<&Frame, Error> {
        if !keyframe && !self.have_ref {
            return Err(err(
                "reference",
                Kind::Inconsistent("an inter frame with no decoded frame before it"),
            ));
        }
        let head = 4 * self.words;
        if packet.len() < head {
            return Err(err("packet header", Kind::Truncated).at_byte(packet.len() as u64));
        }
        let flags = u32::from_le_bytes([packet[0], packet[1], packet[2], packet[3]]);
        if flags & flags::NEWER == 0 {
            return Err(err(
                "frame flags",
                Kind::Unsupported("a frame without flag 13 (the older syntax)"),
            ));
        }
        if self.rev == Revision::G && flags & flags::EDGE_MAPS != 0 {
            return Err(err(
                "frame flags",
                Kind::Unsupported("edge maps (flag 16) in revision g"),
            ));
        }
        // 6.2's Rules and section 17 refuse flag 18 in `i` (V19); what RAD
        // parses under it is the page's `OPEN:`.
        if self.rev == Revision::I && flags & flags::J_ONLY != 0 {
            return Err(err(
                "frame flags",
                Kind::Unsupported("flag 18 (revision j's) in revision i"),
            ));
        }
        let geo = self.geo;
        let st = self.state.get_or_insert_with(|| Box::new(State::new(&geo)));
        let slices = self.slices.len() - 1;
        self.bits.make_room(slices);
        self.next.make_room(slices);
        #[cfg(any(test, feature = "test-fixtures"))]
        {
            st.padding = self.padding;
        }
        let mut r = Reader::new(packet, 8 * head as u64);
        let maps = self.rev == Revision::I && flags & flags::EDGE_MAPS != 0;
        if maps {
            // Horizontal-edge map first, then the vertical one (section 15.5).
            if flags & flags::NO_HORZ == 0
                && syntax::edge_map(&mut r, geo.h16 / 8, &mut st.h_off).is_none()
            {
                return Err(err(
                    "horizontal edge map",
                    Kind::Inconsistent("a run longer than the lines left"),
                )
                .at_bit(r.pos()));
            }
            if flags & flags::NO_VERT == 0
                && syntax::edge_map(&mut r, geo.pw / 8, &mut st.v_off).is_none()
            {
                return Err(err(
                    "vertical edge map",
                    Kind::Inconsistent("a run longer than the lines left"),
                )
                .at_bit(r.pos()));
            }
            if r.past_end() {
                return Err(err("edge map", Kind::Truncated).at_bit(r.len_bits()));
            }
        }
        self.next.slice_starts.clear();
        self.next.slice_ends.clear();
        for k in 0..slices {
            let (first, end) = (self.slices[k], self.slices[k + 1]);
            if first >= end {
                // No rows: reads nothing and takes no alignment (6.3).
                continue;
            }
            if k > 0 {
                r.align32();
            }
            if r.pos() > r.len_bits() {
                return Err(err("slice start", Kind::Truncated).at_bit(r.pos()));
            }
            self.next.slice_starts.push(r.pos());
            for y in first..end {
                let mut row = Row {
                    hist: [0; 6],
                    types: TYPE_LIST,
                };
                for x in 0..geo.mbw {
                    let mb = Mb {
                        x,
                        y,
                        top: first,
                        flags,
                        key: keyframe,
                    };
                    st.macroblock(&self.codes, &geo, self.rev, &mut r, &mut row, mb)?;
                    if r.past_end() {
                        return Err(err("macroblock", Kind::Truncated).at_bit(r.len_bits()));
                    }
                }
            }
            self.next.slice_ends.push(r.pos());
        }
        self.next.end = r.pos();
        // Every refusal is behind: the record is this frame's from here.
        std::mem::swap(&mut self.bits, &mut self.next);
        if self.frame_filters {
            st.filters(&geo, flags, maps, self.last_edge);
        }
        std::mem::swap(&mut st.cur, &mut st.prev);
        self.have_ref = true;
        Ok(&st.prev)
    }
}

/// The plane data of a frame, by internal plane.
pub(super) fn plane(f: &Frame, p: usize) -> &[u8] {
    f.planes()[FRAME_PLANE[p]].data()
}

pub(super) fn plane_mut(f: &mut Frame, p: usize) -> &mut [u8] {
    f.planes_mut()[FRAME_PLANE[p]].data_mut()
}

/// Section 4: all three planes kept at the padded size, since the padding is
/// decoded, filtered and read by motion, with the visible size the picture's.
pub(super) fn padded_frame(geo: &Geometry) -> Frame {
    let (cw, ch) = (geo.width.div_ceil(2), geo.height.div_ceil(2));
    let chroma = || Plane::padded(cw, ch, geo.pw / 2, geo.ph / 2);
    Frame::new(
        Plane::padded(geo.width, geo.height, geo.pw, geo.ph),
        chroma(),
        chroma(),
    )
}

/// Block `b` (coding order) of plane `p`: its index in a macroblock's
/// scratch arrays (Y 0-15, C1 16-19, C2 20-23) and its column and row in the
/// macroblock's block grid (section 4).
pub(super) fn local(p: usize, b: usize) -> (usize, usize, usize) {
    if p == 0 {
        let pos = usize::from(LUMA_BLOCK_POS[b]);
        (b, pos & 3, pos >> 2)
    } else {
        (12 + 4 * p + b, b & 1, b >> 1)
    }
}

/// Sections 13.5 and 13.6 for quadrant `k` of macroblock (`mbx`, `mby`):
/// its 16 by 16 luma and two 8 by 8 chroma predictions from `src` into `dst`,
/// with the vector `(mx, my)` in half luma pels already edge-adjusted (13.4).
/// Revision `f` shares it (video2f.md 6.3).
pub(super) fn compensate_quadrant(
    src: &Frame,
    dst: &mut Frame,
    mbx: usize,
    mby: usize,
    k: usize,
    mx: i64,
    my: i64,
) {
    let x0 = 32 * mbx + 16 * (k & 1);
    let y0 = 32 * mby + 16 * (k >> 1);
    let ys = src.planes()[0].stride();
    let yrows = src.planes()[0].rows();
    motion::luma(
        &mut plane_mut(dst, 0)[y0 * ys + x0..],
        ys,
        plane(src, 0),
        ys,
        yrows,
        x0 as i64 + (mx >> 1),
        y0 as i64 + (my >> 1),
        mx & 1 == 1,
        my & 1 == 1,
    );
    let (cx0, cy0) = (16 * mbx + 8 * (k & 1), 16 * mby + 8 * (k >> 1));
    for (p, &fp) in FRAME_PLANE.iter().enumerate().skip(1) {
        let cs = src.planes()[fp].stride();
        let crows = src.planes()[fp].rows();
        motion::chroma(
            &mut plane_mut(dst, p)[cy0 * cs + cx0..],
            cs,
            plane(src, p),
            cs,
            crows,
            cx0 as i64 + (mx >> 2),
            cy0 as i64 + (my >> 2),
            (mx & 3) as i32,
            (my & 3) as i32,
        );
    }
}

/// Section 8.3 step 1 and 15.2 for a non-INTRA macroblock (video2f.md 4 for
/// `f`): every block's offered DC from the reconstructed pixels of `cur`,
/// not intra, its AC count from `counts` (which no rule reads).
pub(super) fn offer(
    cur: &Frame,
    blocks: &mut [Blocks; 3],
    mbx: usize,
    mby: usize,
    counts: &[u8; 24],
) {
    for (p, &fp) in FRAME_PLANE.iter().enumerate() {
        let (n_blocks, size) = if p == 0 { (16, 4) } else { (4, 2) };
        let stride = cur.planes()[fp].stride();
        for b in 0..n_blocks {
            let (k, lx, ly) = local(p, b);
            let (gx, gy) = (size * mbx + lx, size * mby + ly);
            let dc = recon::offered_dc(&plane(cur, p)[8 * gy * stride + 8 * gx..], stride);
            let bs = &mut blocks[p];
            let idx = gy * bs.bw + gx;
            bs.dc[idx] = dc;
            bs.intra[idx] = false;
            bs.n[idx] = counts[k];
        }
    }
}

/// A smoother of section 15.1's first pass: 15.3's, or revision `f`'s own
/// (video2f.md 7.1). Takes a plane, its stride, its block state and the
/// threshold in DC units.
pub(super) type Smoother<'a> = &'a dyn Fn(&mut [u8], usize, &BlockView<'_>, i32);

/// Section 15 over each whole padded plane of `cur`: the smoother when the
/// frame flags' low byte isn't 0, then vertical edges unless flag 14, then
/// horizontal ones unless flag 15, horizontal edges at or past H16 never.
/// `maps` are the horizontal and vertical edge maps when frame flag 16 put
/// them in the packet (15.5). Revision `f` runs the same passes, with no maps
/// and its own smoother (video2f.md 7).
#[allow(clippy::too_many_arguments)]
pub(super) fn frame_filters(
    cur: &mut Frame,
    blocks: &[Blocks; 3],
    qvec: &[[i32; 2]],
    geo: &Geometry,
    f: u32,
    maps: Option<(&[bool], &[bool])>,
    last_edge: LastEdge,
    smooth: Smoother<'_>,
) {
    let qw = 2 * geo.mbw;
    let n_h = geo.h16 / 8;
    for (p, bs) in blocks.iter().enumerate() {
        let scale = if p == 0 { 1 } else { 2 };
        let luma_vec = |bx: usize, by: usize| qvec[(by >> 1) * qw + (bx >> 1)];
        let chroma_vec = |bx: usize, by: usize| qvec[by * qw + bx];
        let vector: &dyn Fn(usize, usize) -> [i32; 2] =
            if p == 0 { &luma_vec } else { &chroma_vec };
        let view = BlockView {
            bw: bs.bw,
            bh: bs.bh,
            intra: &bs.intra,
            n: &bs.n,
            dc: &bs.dc,
            vector,
        };
        let stride = cur.planes()[FRAME_PLANE[p]].stride();
        let data = plane_mut(cur, p);
        if f & flags::SMOOTH != 0 {
            smooth(data, stride, &view, 8 * (f & flags::SMOOTH) as i32);
        }
        let vert = |bx: usize| maps.is_none_or(|(_, v_off)| !v_off[scale * bx]);
        let quirk = last_edge.quirk() && geo.h16 == geo.ph;
        let horz = |by: usize| {
            let line = scale * by;
            line < n_h && maps.is_none_or(|(h_off, _)| !h_off[line] || (quirk && line == n_h - 1))
        };
        let edges = Edges {
            vert: (f & flags::NO_VERT == 0).then_some(&vert as &dyn Fn(usize) -> bool),
            horz: (f & flags::NO_HORZ == 0).then_some(&horz as &dyn Fn(usize) -> bool),
        };
        filter::frame_edges(data, stride, &view, &edges);
    }
}

/// Section 12.4's ADD for one plane of a RESIDUAL macroblock: the `size` by
/// `size` residual `res` onto the prediction at (`x0`, `y0`), each sum
/// clipped.
#[inline]
fn add_residual(dst: &mut [u8], stride: usize, x0: usize, y0: usize, size: usize, res: &[i32]) {
    // A residual row and a plane row resliced once each (AW.261): no bounds
    // check left in the pixel loop, so a whole row runs in the vector body.
    for (y, from) in res[..size * size].chunks_exact(size).enumerate() {
        let line = &mut dst[(y0 + y) * stride + x0..][..size];
        for (px, &r) in line.iter_mut().zip(from) {
            *px = clip8(i32::from(*px) + r);
        }
    }
}

/// [`add_residual`] as it was before AW.261, indexed a pixel: the oracle
/// the row form is held to.
#[cfg(test)]
fn add_residual_by_index(
    dst: &mut [u8],
    stride: usize,
    x0: usize,
    y0: usize,
    size: usize,
    res: &[i32],
) {
    for y in 0..size {
        let line = &mut dst[(y0 + y) * stride + x0..][..size];
        for (x, px) in line.iter_mut().enumerate() {
            *px = clip8(i32::from(*px) + res[y * size + x]);
        }
    }
}

/// Section 10's quantiser prediction for macroblock `i` of a map.
fn predict_q(map: &[i32], mbw: usize, mb: &Mb) -> i32 {
    let i = mb.y * mbw + mb.x;
    match (mb.x > 0, mb.y > mb.top) {
        (false, false) => 16,
        (true, false) => map[i - 1],
        (false, true) => map[i - mbw],
        (true, true) => med(map[i - 1], map[i - mbw], map[i - mbw - 1]),
    }
}

impl State {
    fn macroblock(
        &mut self,
        codes: &Codes,
        geo: &Geometry,
        rev: Revision,
        r: &mut Reader<'_>,
        row: &mut Row,
        mb: Mb,
    ) -> Result<(), Error> {
        let start = r.pos();
        let ty = if mb.key {
            MbType::Intra
        } else {
            syntax::block_type(r, &mut row.types)
        };
        let i = mb.y * geo.mbw + mb.x;
        let result = self.macroblock_body(codes, geo, rev, r, row, mb, ty, i);
        if self.watch == Some((mb.x, mb.y)) {
            let qw = 2 * geo.mbw;
            let v: Vec<[i32; 2]> = (0..4)
                .map(|k| self.qvec[(2 * mb.y + (k >> 1)) * qw + 2 * mb.x + (k & 1)])
                .collect();
            self.log.push(format!(
                "{ty:?} bits {start}..{} q (intra {}, residual {}) vectors {v:?} counts {:?} flags {:#x}",
                r.pos(),
                self.q_intra[i],
                self.q_res[i],
                self.count,
                mb.flags
            ));
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn macroblock_body(
        &mut self,
        codes: &Codes,
        geo: &Geometry,
        rev: Revision,
        r: &mut Reader<'_>,
        row: &mut Row,
        mb: Mb,
        ty: MbType,
        i: usize,
    ) -> Result<(), Error> {
        match ty {
            MbType::Intra => {
                if !mb.key {
                    self.vectors(geo, &mb, None)?;
                }
                let q = predict_q(&self.q_intra, geo.mbw, &mb) + syntax::dq(r);
                check_q(q, r)?;
                let cy = syntax::luma_cbp(r, row.hist[IY]);
                self.plane_levels(r, codes, 0, 16, cy, q, Matrix::IntraLuma);
                let c1 = syntax::chroma_cbp(r, row.hist[IC1]);
                self.plane_levels(r, codes, 16, 4, c1, q, Matrix::IntraChroma);
                let c2 = syntax::chroma_cbp(r, row.hist[IC2]);
                self.plane_levels(r, codes, 20, 4, c2, q, Matrix::IntraChroma);
                row.hist[IY] = cy;
                row.hist[IC1] = c1;
                row.hist[IC2] = c2;
                for p in 0..3 {
                    self.intra_plane(p, q, &mb);
                }
                let held = predict_q(&self.q_res, geo.mbw, &mb);
                self.q_intra[i] = q;
                self.q_res[i] = held;
            }
            MbType::Skip | MbType::Motion | MbType::Residual => {
                let v = if ty == MbType::Skip {
                    self.store_skip(geo, &mb);
                    [[0, 0]; 4]
                } else {
                    let d = syntax::vectors(r, &codes.mv);
                    self.vectors(geo, &mb, Some(d))?
                };
                self.predict(geo, rev, &mb, &v);
                let held_intra = predict_q(&self.q_intra, geo.mbw, &mb);
                let mut held_res = predict_q(&self.q_res, geo.mbw, &mb);
                let mut counts = [0u8; 24];
                if ty == MbType::Residual {
                    let q = held_res + syntax::dq(r);
                    check_q(q, r)?;
                    held_res = q;
                    let cy = syntax::luma_cbp(r, row.hist[RY]);
                    self.plane_levels(r, codes, 0, 16, cy, q, Matrix::Inter);
                    row.hist[RY] = cy;
                    let chroma = r.bit();
                    if chroma {
                        let c1 = syntax::chroma_cbp(r, row.hist[RC1]);
                        self.plane_levels(r, codes, 16, 4, c1, q, Matrix::Inter);
                        let c2 = syntax::chroma_cbp(r, row.hist[RC2]);
                        self.plane_levels(r, codes, 20, 4, c2, q, Matrix::Inter);
                        row.hist[RC1] = c1;
                        row.hist[RC2] = c2;
                    } else {
                        row.hist[RC1] = 0;
                        row.hist[RC2] = 0;
                    }
                    let planes = if chroma { 3 } else { 1 };
                    for p in 0..planes {
                        self.residual_plane(p, q, &mb);
                    }
                    counts = self.count;
                    if !chroma {
                        counts[16..].fill(0);
                    }
                }
                self.q_intra[i] = held_intra;
                self.q_res[i] = held_res;
                offer(&self.cur, &mut self.blocks, mb.x, mb.y, &counts);
            }
        }
        Ok(())
    }

    /// Section 9.4-9.5 for one plane: the DC flag and levels, then each coded
    /// block's AC, dequantised (12.1) into `coef` at the scan's places.
    #[allow(clippy::too_many_arguments)]
    fn plane_levels(
        &mut self,
        r: &mut Reader<'_>,
        codes: &Codes,
        first: usize,
        blocks: usize,
        cbp: u32,
        q: i32,
        matrix: Matrix,
    ) {
        let with_dc = r.bit();
        for b in 0..blocks {
            self.level[first + b] = if with_dc { syntax::dc_level(r) } else { 0 };
        }
        let m = &matrix.table()[(q & 3) as usize];
        for b in 0..blocks {
            let k = first + b;
            if cbp & (1 << b) == 0 {
                self.count[k] = 0;
                continue;
            }
            let runs = if cbp & (1 << (16 + b)) != 0 {
                &codes.run1
            } else {
                &codes.run0
            };
            let coef = &mut self.coef[k];
            let n = syntax::ac_block(r, runs, |i, level| {
                let pos = usize::from(SCAN[i]);
                coef[pos] = recon::ac_coef(level, m[pos], q);
            });
            self.count[k] = n as u8;
        }
    }

    /// One block's pixels from its DC and AC: `8 * dc + 32` in the DC slot,
    /// then the transform, or the flat value when there is no AC (exact,
    /// section 12.3). Answers the 64 outputs; the coefficients are zeroed.
    fn block_out(&mut self, k: usize, dc: i32, out: &mut [i32; 64]) {
        if self.count[k] == 0 {
            out.fill((8 * dc + 32) >> 6);
            return;
        }
        let coef = &mut self.coef[k];
        coef[0] = 8 * dc + 32;
        recon::idct(coef, out);
        coef.fill(0);
    }

    /// Section 11.2 and 12.4 for one plane of an INTRA macroblock: DCs
    /// predicted across the frame's block grid, then PUT.
    fn intra_plane(&mut self, p: usize, q: i32, mb: &Mb) {
        let (blocks, size) = if p == 0 { (16, 4) } else { (4, 2) };
        let mut out = [0i32; 64];
        for b in 0..blocks {
            let (k, lx, ly) = local(p, b);
            let bs = &self.blocks[p];
            let (gx, gy) = (size * mb.x + lx, size * mb.y + ly);
            let idx = gy * bs.bw + gx;
            let first_row = size * mb.top;
            let l = (gx > 0).then(|| bs.dc[idx - 1]);
            let t = (gy > first_row).then(|| bs.dc[idx - bs.bw]);
            let tl = (gx > 0 && gy > first_row).then(|| bs.dc[idx - bs.bw - 1]);
            let pred = recon::predict_dc(l, t, tl, 1024);
            let dc = (pred + recon::dc_delta(self.level[k], q)).clamp(0, 2047);
            let bs = &mut self.blocks[p];
            bs.dc[idx] = dc;
            bs.intra[idx] = true;
            bs.n[idx] = self.count[k];
            self.block_out(k, dc, &mut out);
            let stride = self.cur.planes()[FRAME_PLANE[p]].stride();
            let dst = plane_mut(&mut self.cur, p);
            for y in 0..8 {
                let line = &mut dst[(8 * gy + y) * stride + 8 * gx..][..8];
                for (x, px) in line.iter_mut().enumerate() {
                    *px = clip8(out[y * 8 + x]);
                }
            }
        }
    }

    /// Sections 11.3, 12, 14 and 12.4 for one coded plane of a RESIDUAL
    /// macroblock: DCs predicted inside the macroblock from 0, the residual
    /// edge filter, then ADD onto the prediction already in place.
    fn residual_plane(&mut self, p: usize, q: i32, mb: &Mb) {
        let (blocks, nb) = if p == 0 { (16, 4) } else { (4, 2) };
        let size = 8 * nb;
        let mut dcs = [0i32; 16];
        let mut ns = [0u32; 16];
        let mut out = [0i32; 64];
        let mut res = std::mem::take(&mut self.res[p]);
        for b in 0..blocks {
            let (k, lx, ly) = local(p, b);
            let li = ly * nb + lx;
            let l = (lx > 0).then(|| dcs[li - 1]);
            let t = (ly > 0).then(|| dcs[li - nb]);
            let tl = (lx > 0 && ly > 0).then(|| dcs[li - nb - 1]);
            let pred = recon::predict_dc(l, t, tl, 0);
            let dc = (pred + recon::dc_delta(self.level[k], q)).clamp(-1023, 1023);
            dcs[li] = dc;
            ns[li] = u32::from(self.count[k]);
            self.block_out(k, dc, &mut out);
            for y in 0..8 {
                res[(8 * ly + y) * size + 8 * lx..][..8].copy_from_slice(&out[y * 8..y * 8 + 8]);
            }
        }
        let f = mb.flags;
        filter::residual_edges(
            &mut res,
            size,
            &ns[..blocks],
            &dcs[..blocks],
            f & flags::NO_VERT != 0,
            f & flags::NO_HORZ != 0,
        );
        let stride = self.cur.planes()[FRAME_PLANE[p]].stride();
        let dst = plane_mut(&mut self.cur, p);
        add_residual(dst, stride, size * mb.x, size * mb.y, size, &res);
        self.res[p] = res;
    }

    /// A SKIP macroblock's stored vectors: four (0, 0) (sections 8.2, 13.1).
    fn store_skip(&mut self, geo: &Geometry, mb: &Mb) {
        let qw = 2 * geo.mbw;
        for k in 0..4 {
            self.qvec[(2 * mb.y + (k >> 1)) * qw + 2 * mb.x + (k & 1)] = [0, 0];
        }
    }

    /// Section 13.2: each quadrant's vector, its predictor plus its delta
    /// (`None`: INTRA's four zero deltas), stored for later prediction and the
    /// frame filter. Answers the four.
    fn vectors(
        &mut self,
        geo: &Geometry,
        mb: &Mb,
        coded: Option<(usize, [[i32; 2]; 4])>,
    ) -> Result<[[i32; 2]; 4], Error> {
        let qw = 2 * geo.mbw;
        let top = 2 * mb.top;
        let (count, d) = coded.unwrap_or((4, [[0, 0]; 4]));
        let at = |qx: usize, qy: usize| qy * qw + qx;
        let add = |p: [i32; 2], d: [i32; 2]| -> Result<[i32; 2], Error> {
            match (p[0].checked_add(d[0]), p[1].checked_add(d[1])) {
                (Some(x), Some(y)) => Ok([x, y]),
                _ => Err(err(
                    "motion vector",
                    Kind::Inconsistent("a component past 32 bits"),
                )),
            }
        };
        let order = if mb.y == mb.top {
            [0, 2, 1, 3]
        } else {
            [0, 1, 2, 3]
        };
        let mut out = [[0; 2]; 4];
        for (step, &k) in order.iter().enumerate() {
            let (qx, qy) = (2 * mb.x + (k & 1), 2 * mb.y + (k >> 1));
            if count == 1 && step > 0 {
                out[k] = out[0];
                self.qvec[at(qx, qy)] = out[0];
                continue;
            }
            let v = |x: usize, y: usize| self.qvec[at(x, y)];
            let m = |a: [i32; 2], b: [i32; 2], c: [i32; 2]| {
                [med(a[0], b[0], c[0]), med(a[1], b[1], c[1])]
            };
            let pred = if qx > 0 && qy > top {
                m(v(qx - 1, qy), v(qx, qy - 1), v(qx - 1, qy - 1))
            } else if qy == top {
                match qx {
                    0 => [0, 0],
                    1 => v(0, top),
                    _ => m(v(qx - 1, top), v(qx - 2, top), v(qx - 1, top + 1)),
                }
            } else if qy == top + 1 {
                v(0, top)
            } else {
                m(v(0, qy - 1), v(0, qy - 2), v(1, qy - 1))
            };
            out[k] = add(pred, d[if count == 1 { 0 } else { k }])?;
            self.qvec[at(qx, qy)] = out[k];
        }
        Ok(out)
    }

    /// Sections 13.4-13.6: the prediction of all three planes from the
    /// reference with each quadrant's vector, edge-adjusted.
    fn predict(&mut self, geo: &Geometry, rev: Revision, mb: &Mb, v: &[[i32; 2]; 4]) {
        let clamp = rev == Revision::I && mb.flags & flags::CLAMP != 0;
        let adjust = if clamp {
            motion::adjust_clamp
        } else {
            motion::adjust_g
        };
        for (k, vk) in v.iter().enumerate() {
            let x0 = 32 * mb.x + 16 * (k & 1);
            let y0 = 32 * mb.y + 16 * (k >> 1);
            let mx = adjust(x0 as i64, i64::from(vk[0]), geo.pw as i64);
            let my = adjust(y0 as i64, i64::from(vk[1]), geo.h16 as i64);
            // The open reference's padding fault (V18), a test's switch only.
            #[cfg(any(test, feature = "test-fixtures"))]
            let my = if rev == Revision::G
                && self.padding == PaddingQuadrant::KeepHalfPel
                && y0 >= geo.h16
            {
                motion::adjust_g_padding_fault(y0 as i64, i64::from(vk[1]), geo.h16 as i64)
            } else {
                my
            };
            compensate_quadrant(&self.prev, &mut self.cur, mb.x, mb.y, k, mx, my);
        }
    }

    /// Section 15 with 15.3's smoother and the frame's edge maps, if any.
    fn filters(&mut self, geo: &Geometry, f: u32, maps: bool, last_edge: LastEdge) {
        let maps = maps.then_some((&self.h_off[..], &self.v_off[..]));
        frame_filters(
            &mut self.cur,
            &self.blocks,
            &self.qvec,
            geo,
            f,
            maps,
            last_edge,
            &filter::smooth,
        );
    }
}

/// Section 10's range check on a coded quantiser. One read past the packet's
/// end is no coded value: zeros give a delta of +5 (9.1), so a prediction of
/// 32 or more leaves the range there, and that frame is a truncation
/// (sections 5 and 17), refused as a macroblock read past the packet's last
/// bit.
fn check_q(q: i32, r: &Reader<'_>) -> Result<(), Error> {
    if (0..=36).contains(&q) {
        Ok(())
    } else if r.past_end() {
        Err(err("macroblock", Kind::Truncated).at_bit(r.len_bits()))
    } else {
        Err(err(
            "quantiser",
            Kind::OutOfRange {
                value: i64::from(q),
                min: 0,
                max: 36,
            },
        )
        .at_bit(r.pos()))
    }
}

/// Test hooks: the state section 7 keeps, read back.
#[cfg(test)]
impl Decoder {
    /// Plane `p` (0 Y, 1 C1, 2 C2) block (bx, by): intra, AC count, DC.
    pub(super) fn block(&self, p: usize, bx: usize, by: usize) -> (bool, u8, i32) {
        let b = &self.state.as_ref().unwrap().blocks[p];
        let i = by * b.bw + bx;
        (b.intra[i], b.n[i], b.dc[i])
    }

    /// Macroblock (x, y)'s intra and residual quantiser map values.
    pub(super) fn quantisers(&self, x: usize, y: usize) -> (i32, i32) {
        let st = self.state.as_ref().unwrap();
        let i = y * self.geo.mbw + x;
        (st.q_intra[i], st.q_res[i])
    }

    /// The stored vector of quadrant (qx, qy).
    pub(super) fn vector(&self, qx: usize, qy: usize) -> [i32; 2] {
        self.state.as_ref().unwrap().qvec[qy * 2 * self.geo.mbw + qx]
    }
}

/// AW.261's oracle tests for the kernels rewritten here.
#[cfg(test)]
mod kernel_tests {
    use super::*;

    /// SplitMix64.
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

    /// The row form of ADD equals the indexed loop it replaced on 1,000,000
    /// random residuals of both sizes (32 for luma, 16 for chroma) at every
    /// macroblock place of a padded plane, and on residuals of every extreme
    /// over every prediction extreme: 0, ±255 and ±256 either side of the
    /// clip, `i32::MIN` and the largest a pixel can be added to without the
    /// sum passing `i32`.
    #[test]
    fn the_residual_add_by_rows_equals_the_indexed_one() {
        let mut rng = Rng(0x0261_add0);
        let (stride, rows) = (96usize, 96usize);
        let plane: Vec<u8> = (0..stride * rows).map(|_| rng.next() as u8).collect();
        let edges = [0, 1, -1, 255, -255, 256, -256, i32::MIN, i32::MAX - 255];
        let mut cases = 0u64;
        let check = |size: usize, x0: usize, y0: usize, res: &[i32], base: &[u8]| {
            let (mut got, mut want) = (base.to_vec(), base.to_vec());
            add_residual(&mut got, stride, x0, y0, size, res);
            add_residual_by_index(&mut want, stride, x0, y0, size, res);
            assert_eq!(got, want, "size {size} at ({x0}, {y0})");
        };
        for i in 0..1_000_000u64 {
            let size = if i % 2 == 0 { 32 } else { 16 };
            let (x0, y0) = (
                size * rng.below((stride / size) as u64) as usize,
                size * rng.below((rows / size) as u64) as usize,
            );
            let res: Vec<i32> = (0..size * size)
                .map(|_| match rng.below(8) {
                    0 => edges[rng.below(edges.len() as u64) as usize],
                    1..=3 => rng.below(1 << 12) as i32 - (1 << 11),
                    _ => rng.below(1 << 9) as i32 - (1 << 8),
                })
                .collect();
            check(size, x0, y0, &res, &plane);
            cases += 1;
        }
        for fill in [0u8, 255, 128] {
            let base = vec![fill; stride * rows];
            for &e in &edges {
                for size in [16, 32] {
                    check(size, size, size, &vec![e; size * size], &base);
                    cases += 1;
                }
            }
        }
        assert!(cases > 1_000_000);
    }
}
