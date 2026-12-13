//! Revision `f`'s decoder proper, in video2f.md's order: the packet and its
//! slices (2), the state a slice starts with (3), the macroblock layer (4),
//! a coded plane (5), motion (6), the filters (7) and what crosses frames
//! (8). What `f` shares with `g` and `i` (the page's section 1) is called
//! from `video2`, never copied.

use super::super::decode::{
    Blocks, FrameBits, Geometry, LastEdge, compensate_quadrant, frame_filters, local, offer,
    padded_frame, plane_mut,
};
use super::super::filter;
use super::super::motion;
use super::super::reader::Reader;
use super::super::recon::{clip8, med, predict_dc};
use super::recon::{self, Dequant, Matrix, Smoother};
#[cfg(any(test, feature = "test-fixtures"))]
use super::recon::{DequantOrder, TransformOps};
use super::syntax::{self, Codes, MbType, Start};
use super::tables::{F_DC_SCALE, F_SCAN_CHROMA, F_SCAN_LUMA};
use crate::error::{Error, Kind, Layer};
use crate::frame::Frame;

#[cfg(any(test, feature = "test-fixtures"))]
use super::stats::Stats;

/// Counts into the decoder's stats when they are on (test builds only).
macro_rules! count {
    ($stats:expr, |$s:ident| $body:expr) => {
        #[cfg(any(test, feature = "test-fixtures"))]
        {
            if let Some($s) = $stats.as_deref_mut() {
                $body;
            }
        }
        #[cfg(not(any(test, feature = "test-fixtures")))]
        {
            let _ = &$stats;
        }
    };
}

/// Frame flag bits (video2f.md 2.1): `g`'s meanings (video2.md 6.2) minus
/// bit 13, which `f` never sets.
pub mod flags {
    /// The flat-block smoother's threshold in pixel levels; 0 is off.
    pub const SMOOTH: u32 = 0xff;
    /// No filtering across vertical block edges.
    pub const NO_VERT: u32 = 1 << 14;
    /// No filtering across horizontal block edges.
    pub const NO_HORZ: u32 = 1 << 15;
    /// Every bit 2.1 reads. Any of bits 8-13 or 16-31 refuses the frame.
    pub const KNOWN: u32 = SMOOTH | NO_VERT | NO_HORZ;
}

/// Video flag bit 4, the display range: no effect on the planes (video2.md
/// 3, which video2f.md 1 shares).
pub const VIDEO_FLAG_RANGE: u32 = 0x10;
/// Video flag bit 20: an alpha plane, refused (video2f.md 1's video-flags row
/// and 13 item 1).
pub const VIDEO_FLAG_ALPHA: u32 = 1 << 20;

/// Section 2's two slices: the first takes `((H/2 + 16) & ~31) / 32` rows,
/// the second the rest. Answers each slice's first row, then MBH; a 32-line
/// picture's second slice is empty.
pub fn slice_rows(geo: &Geometry) -> [usize; 3] {
    let first = ((geo.height / 2 + 16) & !31) / 32;
    [0, first.min(geo.mbh), geo.mbh]
}

/// An upper bound of the heap a decoder of this picture holds once it has
/// decoded: two padded frames, the per-block state, the quadrant vectors,
/// and about 33 KB of tables and scratch (the dequantiser, the smoother's
/// weights, the codes, one macroblock's coefficients).
pub fn heap_bound(width: usize, height: usize) -> usize {
    let geo = Geometry::new(width, height);
    let pixels = geo.pw * geo.ph;
    3 * pixels + pixels * 12 / 64 + 32 * geo.mbw * geo.mbh + 64 * 1024
}

fn err(field: &'static str, kind: Kind) -> Error {
    Error::new(Layer::Video2, field, kind)
}

/// The six (plane, kind) pairs of section 3: Y, C1, C2 intra, then residual.
fn pair(p: usize, residual: bool) -> usize {
    p + 3 * usize::from(residual)
}

/// A macroblock row's state (section 3): six quantisers starting at 8 and
/// six CBP histories starting at 0.
struct Row {
    q: [i32; 6],
    hist: [u32; 6],
}

impl Row {
    fn new() -> Row {
        Row {
            q: [8; 6],
            hist: [0; 6],
        }
    }
}

/// A macroblock's column and row, its slice's first row and whether its
/// frame is a keyframe (whose macroblocks are all INTRA and read no type).
#[derive(Clone, Copy)]
struct Mb {
    x: usize,
    y: usize,
    /// The slice's first macroblock row.
    top: usize,
    key: bool,
}

impl Mb {
    /// The slice's first macroblock: its first row, column 0 (section 4).
    fn first(&self) -> bool {
        self.y == self.top && self.x == 0
    }
}

/// Everything sized by the picture, allocated on the first decode so that
/// opening a decoder costs nothing (a hostile header can't make `open` big).
struct State {
    cur: Frame,
    prev: Frame,
    blocks: [Blocks; 3],
    /// Quadrant vectors, (2 MBW) by (2 MBH).
    qvec: Vec<[i32; 2]>,
    /// One plane's coefficients, by the scratch index of `local`: Y blocks
    /// 0-15, C1 16-19, C2 20-23. Zero but where a level is being placed: a
    /// plane's blocks are each transformed (or found DC-only) and cleared
    /// before the next plane reads, and a frame is refused only before a
    /// plane's levels (its quantiser, out of range or read past the end) or
    /// after a whole macroblock (a read past the end), so no refusal leaves a
    /// level behind.
    coef: Box<[[f32; 64]; 24]>,
    /// DC levels, the slice-start value added (5.4).
    level: [i32; 24],
    /// Non-zero AC levels a block (5.5).
    count: [u8; 24],
    /// [`TransformOps::Separate`] but under a test's switch, copied in at
    /// each packet.
    #[cfg(any(test, feature = "test-fixtures"))]
    ops: TransformOps,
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
            coef: Box::new([[0.0; 64]; 24]),
            level: [0; 24],
            count: [0; 24],
            #[cfg(any(test, feature = "test-fixtures"))]
            ops: TransformOps::Separate,
        }
    }
}

/// The fixed tables a decoder builds on its first decode, with the
/// dequantiser order copied in at each packet.
struct Tables {
    codes: Codes,
    deq: Dequant,
    smoother: Smoother,
    /// [`DequantOrder::Premultiplied`] but under a test's switch.
    #[cfg(any(test, feature = "test-fixtures"))]
    order: DequantOrder,
}

impl Tables {
    fn new() -> Tables {
        Tables {
            codes: Codes::new(),
            deq: Dequant::new(),
            smoother: Smoother::new(),
            #[cfg(any(test, feature = "test-fixtures"))]
            order: DequantOrder::Premultiplied,
        }
    }
}

/// A Bink 2 revision `f` video decoder.
pub struct Decoder {
    geo: Geometry,
    rows: [usize; 3],
    tables: Option<Box<Tables>>,
    /// The test switches' settings (test builds only).
    #[cfg(any(test, feature = "test-fixtures"))]
    order: DequantOrder,
    #[cfg(any(test, feature = "test-fixtures"))]
    ops: TransformOps,
    state: Option<Box<State>>,
    have_ref: bool,
    /// The last decoded frame's record, and the one being written: swapped
    /// in once both slices decode, so a refusal leaves the record whole
    /// (AW.225), each sized for two slices on the first decode (AW.241).
    bits: FrameBits,
    next: FrameBits,
    #[cfg(any(test, feature = "test-fixtures"))]
    stats: Option<Box<Stats>>,
}

impl Decoder {
    /// A decoder for a `KB2f` picture of `width` by `height` with the
    /// header's video flags, or a refusal by name: alpha, video flags other
    /// than bit 4, and sizes that need padding (no disc file has one, so the
    /// page leaves padding unmeasured: video2f.md 2 and 13 item 1).
    pub fn new(width: u32, height: u32, video_flags: u32) -> Result<Decoder, Error> {
        if video_flags & VIDEO_FLAG_ALPHA != 0 {
            return Err(err("video flags", Kind::Unsupported("alpha plane")));
        }
        if video_flags & !VIDEO_FLAG_RANGE != 0 {
            return Err(err(
                "video flags",
                Kind::Unsupported("video flag bits video2f.md does not list"),
            ));
        }
        // container.md's sizes, each side on its own (AW.180's rule, AW.225).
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
        if !width.is_multiple_of(32) || !height.is_multiple_of(32) {
            return Err(err(
                "picture size",
                Kind::Unsupported("a revision f size that is not a multiple of 32 (padding)"),
            ));
        }
        let geo = Geometry::new(width as usize, height as usize);
        Ok(Decoder {
            geo,
            rows: slice_rows(&geo),
            tables: None,
            #[cfg(any(test, feature = "test-fixtures"))]
            order: DequantOrder::Premultiplied,
            #[cfg(any(test, feature = "test-fixtures"))]
            ops: TransformOps::Separate,
            state: None,
            have_ref: false,
            bits: FrameBits::default(),
            next: FrameBits::default(),
            #[cfg(any(test, feature = "test-fixtures"))]
            stats: None,
        })
    }

    pub fn geometry(&self) -> Geometry {
        self.geo
    }

    /// Each slice's first row, then MBH.
    pub fn slice_rows(&self) -> [usize; 3] {
        self.rows
    }

    /// Where the last decoded frame's slices started and its macroblocks
    /// ended, in bits from the packet's start. A refused frame leaves it as
    /// it was.
    pub fn frame_bits(&self) -> &FrameBits {
        &self.bits
    }

    /// Dequantises in the patch's order, `(v * scale) * M`, which the open
    /// reference may take on keyframes where RAD premultiplies (video2f.md
    /// 5.6 and 11), so that its planes can be compared byte for byte. Never
    /// on by default.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn set_dequant_order(&mut self, order: DequantOrder) {
        self.order = order;
    }

    /// Fuses the transform's three multiply-adds as the open reference does
    /// on keyframes (video2f.md 11 item 4); with [`Self::set_dequant_order`]'s
    /// `LevelFirst` its keyframe planes (F13). Never on by default.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn set_transform_ops(&mut self, ops: TransformOps) {
        self.ops = ops;
    }

    /// Turns the decode's counters on (test builds only), from zero.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn count_into(&mut self, on: bool) {
        self.stats = on.then(Box::default);
    }

    /// What the decode has met since [`count_into`](Self::count_into).
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn stats(&self) -> Option<&Stats> {
        self.stats.as_deref()
    }

    /// Decodes one video packet with its index keyframe bit. A refused frame
    /// leaves the reference as it was (video2.md 16 and 17, which video2f.md
    /// 8 and 9 keep).
    pub fn decode_packet(&mut self, packet: &[u8], keyframe: bool) -> Result<&Frame, Error> {
        if !keyframe && !self.have_ref {
            return Err(err(
                "reference",
                Kind::Inconsistent("an inter frame with no decoded frame before it"),
            ));
        }
        if packet.len() < 8 {
            return Err(err("packet header", Kind::Truncated).at_byte(packet.len() as u64));
        }
        let word = |at: usize| {
            u32::from_le_bytes([packet[at], packet[at + 1], packet[at + 2], packet[at + 3]])
        };
        let flags = word(0);
        if flags & !flags::KNOWN != 0 {
            return Err(err(
                "frame flags",
                Kind::Unsupported("frame flag bits video2f.md 2.1 does not list (8-13, 16-31)"),
            ));
        }
        let geo = self.geo;
        let st = self.state.get_or_insert_with(|| Box::new(State::new(&geo)));
        let t = self.tables.get_or_insert_with(|| Box::new(Tables::new()));
        #[cfg(any(test, feature = "test-fixtures"))]
        {
            t.order = self.order;
            st.ops = self.ops;
        }
        self.bits.make_room(2);
        self.next.make_room(2);
        let mut r = Reader::new(packet, 64);
        self.next.slice_starts.clear();
        self.next.slice_ends.clear();
        for k in 0..2 {
            let (first, end) = (self.rows[k], self.rows[k + 1]);
            if first >= end {
                // An empty slice is read not at all.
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
                let mut row = Row::new();
                for x in 0..geo.mbw {
                    let mb = Mb {
                        x,
                        y,
                        top: first,
                        key: keyframe,
                    };
                    #[cfg(any(test, feature = "test-fixtures"))]
                    let stats = &mut self.stats;
                    #[cfg(not(any(test, feature = "test-fixtures")))]
                    let stats = &mut ();
                    st.macroblock(t, &geo, &mut r, &mut row, mb, stats)?;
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
        let smoother = &t.smoother;
        // The smoother's sums, counted only while the stats are on.
        #[cfg(any(test, feature = "test-fixtures"))]
        let sums = self
            .stats
            .is_some()
            .then(|| std::cell::Cell::new([0u64; 3]));
        frame_filters(
            &mut st.cur,
            &st.blocks,
            &st.qvec,
            &geo,
            flags,
            None,
            // Dead for `f`: the last-edge quirk acts only on an edge map's
            // last line, and `f` has no edge maps (the `None` above), so no
            // value here changes a sample.
            LastEdge::FollowMap,
            &|data, stride, view, thr| {
                filter::smooth_with(data, stride, view, thr, |g, block, s| {
                    #[cfg(any(test, feature = "test-fixtures"))]
                    if let Some(sums) = &sums {
                        smoother.surface_seen(g, block, s, |acc| {
                            if let Some(k) = super::stats::low_sum(acc) {
                                let mut n = sums.get();
                                n[k] += 1;
                                sums.set(n);
                            }
                        });
                        return;
                    }
                    smoother.surface(g, block, s)
                });
            },
        );
        #[cfg(any(test, feature = "test-fixtures"))]
        if let Some(s) = self.stats.as_deref_mut() {
            s.frame(flags, keyframe, word(4), &self.bits, packet.len());
            if let Some(sums) = sums {
                for (a, b) in s.smooth_low_sums.iter_mut().zip(sums.get()) {
                    *a += b;
                }
            }
        }
        std::mem::swap(&mut st.cur, &mut st.prev);
        self.have_ref = true;
        Ok(&st.prev)
    }
}

/// The stats a macroblock counts into: the decoder's under test builds,
/// nothing otherwise.
#[cfg(any(test, feature = "test-fixtures"))]
type StatsRef = Option<Box<Stats>>;
#[cfg(not(any(test, feature = "test-fixtures")))]
type StatsRef = ();

impl State {
    fn macroblock(
        &mut self,
        t: &Tables,
        geo: &Geometry,
        r: &mut Reader<'_>,
        row: &mut Row,
        mb: Mb,
        stats: &mut StatsRef,
    ) -> Result<(), Error> {
        let ty = if mb.key {
            MbType::Intra
        } else {
            syntax::mb_type(r)
        };
        count!(stats, |s| s.mb_types[ty as usize] += 1);
        match ty {
            MbType::Intra => {
                if !mb.key {
                    // Stored so later macroblocks predict from them (section
                    // 4); an INTRA macroblock codes no deltas.
                    self.vectors(geo, &mb, [[0, 0]; 4])?;
                }
                for p in 0..3 {
                    let (q, from_zero) =
                        self.coded_plane(t, r, row, p, false, mb.first(), stats)?;
                    self.intra_plane(p, q, &mb, from_zero);
                }
            }
            // A non-INTRA block's AC count is read by no rule (video2.md
            // 15.2), so every one is offered with 0.
            MbType::Skip => {
                let v = self.vectors_skip(geo, &mb);
                self.compensate(geo, &mb, &v, stats);
                offer(&self.cur, &mut self.blocks, mb.x, mb.y, &[0; 24]);
            }
            MbType::Motion | MbType::Residual => {
                let d = syntax::vectors(r, mb.first());
                let v = self.vectors(geo, &mb, d)?;
                self.compensate(geo, &mb, &v, stats);
                if ty == MbType::Residual {
                    // All three planes, always: no chroma-present bit.
                    for p in 0..3 {
                        let (q, _) = self.coded_plane(t, r, row, p, true, mb.first(), stats)?;
                        self.residual_plane(p, q, &mb, stats);
                    }
                }
                offer(&self.cur, &mut self.blocks, mb.x, mb.y, &[0; 24]);
            }
        }
        Ok(())
    }

    /// Section 5 for plane `p` (0 Y, 1 C1, 2 C2): CBP, quantiser delta, DC
    /// levels (with the slice-start value of an intra plane in the slice's
    /// first macroblock, `first`; never a residual one, 5.4), then each coded
    /// block's AC, dequantised into
    /// `coef`. Answers the plane's quantiser and whether block 0 predicts
    /// from 0 (5.4's `b >= 10`).
    #[allow(clippy::too_many_arguments)]
    fn coded_plane(
        &mut self,
        t: &Tables,
        r: &mut Reader<'_>,
        row: &mut Row,
        p: usize,
        residual: bool,
        first: bool,
        stats: &mut StatsRef,
    ) -> Result<(i32, bool), Error> {
        let k = pair(p, residual);
        let cbp = if p == 0 {
            syntax::luma_cbp(r, row.hist[k])
        } else {
            syntax::chroma_cbp(r, row.hist[k])
        };
        row.hist[k] = cbp;
        let q = row.q[k] + syntax::dq(r, &t.codes);
        if !(0..=15).contains(&q) {
            // Read past the packet's end: zeros, which `f_dq_code` reads as +8.
            // That frame is a truncation (video2.md 5 and 17, which video2f.md
            // 9 keeps), not a coded quantiser.
            if r.past_end() {
                return Err(err("macroblock", Kind::Truncated).at_bit(r.len_bits()));
            }
            return Err(err(
                "quantiser",
                Kind::OutOfRange {
                    value: i64::from(q),
                    min: 0,
                    max: 15,
                },
            )
            .at_bit(r.pos()));
        }
        row.q[k] = q;
        count!(stats, |s| s.quantisers[k][q as usize] += 1);
        let (first_k, n) = if p == 0 { (0, 16) } else { (12 + 4 * p, 4) };
        let w = syntax::dc_levels(r, &mut self.level[first_k..first_k + n]);
        let mut from_zero = false;
        if first && !residual {
            match syntax::dc_start(r, q, w) {
                Start::Add(v) => self.level[first_k] += v,
                Start::FromZero => from_zero = true,
            }
            count!(stats, |s| s.slice_start(from_zero));
        }
        let matrix = match (p, residual) {
            (0, false) => Matrix::LumaIntra,
            (0, true) => Matrix::LumaInter,
            _ => Matrix::Chroma,
        };
        let scales = t.deq.row(matrix, q);
        let scan = if p == 0 { &F_SCAN_LUMA } else { &F_SCAN_CHROMA };
        for b in 0..n {
            let kb = first_k + b;
            if cbp & (1 << b) == 0 {
                self.count[kb] = 0;
                continue;
            }
            let book = usize::from(cbp & (1 << (16 + b)) != 0);
            let coef = &mut self.coef[kb];
            let nz = syntax::ac_block(r, &t.codes.level[book], &t.codes.run[book], |i, v| {
                let pos = usize::from(scan[i]);
                coef[pos] = recon::ac_coef(v, scales[pos]);
                // The patch's product order, a test's switch only (5.6, 11).
                #[cfg(any(test, feature = "test-fixtures"))]
                if t.order == DequantOrder::LevelFirst {
                    coef[pos] = t.deq.level_first(matrix, q, v, pos);
                }
            });
            self.count[kb] = nz as u8;
            count!(stats, |s| s.zero_level_blocks += u64::from(nz == 0));
        }
        Ok((q, from_zero))
    }

    /// One block's 64 transform outputs from its DC and its coefficients,
    /// which are zeroed again. A block with no non-zero level comes out flat
    /// at its DC term: every other input is 0 (a coded zero places 0.0), so
    /// the transform passes it through unchanged (5.7: the DC gain is 1), and
    /// its coefficients are already zero.
    fn block_out(&mut self, k: usize, dc: i32, out: &mut [f32; 64]) {
        if self.count[k] == 0 {
            out.fill(recon::dc_term(dc));
            return;
        }
        #[cfg(any(test, feature = "test-fixtures"))]
        let fused = self.ops == TransformOps::Fused;
        let coef = &mut self.coef[k];
        coef[0] = recon::dc_term(dc);
        // The open reference's fused multiply-adds, a test's switch only
        // (video2f.md 11 item 4).
        #[cfg(any(test, feature = "test-fixtures"))]
        if fused {
            recon::idct_with::<recon::Fused>(coef, out);
        } else {
            recon::idct(coef, out);
        }
        #[cfg(not(any(test, feature = "test-fixtures")))]
        recon::idct(coef, out);
        coef.fill(0.0);
    }

    /// 5.4 and 5.8 for one plane of an INTRA macroblock: DCs predicted across
    /// the frame's block grid in float32 (video2.md 11.2), then the
    /// transform and PUT.
    fn intra_plane(&mut self, p: usize, q: i32, mb: &Mb, from_zero: bool) {
        let (blocks, size) = if p == 0 { (16, 4) } else { (4, 2) };
        let scale = f32::from_bits(F_DC_SCALE[q as usize]);
        let none = if from_zero { 0.0 } else { 1024.0 };
        let mut out = [0f32; 64];
        for b in 0..blocks {
            let (k, lx, ly) = local(p, b);
            let bs = &self.blocks[p];
            let (gx, gy) = (size * mb.x + lx, size * mb.y + ly);
            let idx = gy * bs.bw + gx;
            let first_row = size * mb.top;
            let l = (gx > 0).then(|| bs.dc[idx - 1] as f32);
            let t = (gy > first_row).then(|| bs.dc[idx - bs.bw] as f32);
            let tl = (gx > 0 && gy > first_row).then(|| bs.dc[idx - bs.bw - 1] as f32);
            let pred = predict_dc(l, t, tl, none);
            // Whole numbers below 2^24 throughout, so the float32 sum and
            // clamp are exact and the DC converts back without loss.
            let dc = (pred + self.level[k] as f32 * scale).clamp(0.0, 2047.0) as i32;
            let bs = &mut self.blocks[p];
            bs.dc[idx] = dc;
            bs.intra[idx] = true;
            bs.n[idx] = self.count[k];
            self.block_out(k, dc, &mut out);
            let stride = self.cur.planes()[super::super::decode::FRAME_PLANE[p]].stride();
            let dst = plane_mut(&mut self.cur, p);
            recon::put_block(&mut dst[8 * gy * stride + 8 * gx..], stride, &out);
        }
    }

    /// 5.4 and 5.8 for one plane of a RESIDUAL macroblock: DCs predicted
    /// inside the macroblock from 0 in float32 (video2.md 11.3), then each
    /// quadrant added onto the prediction in place, through the transform if
    /// any of its blocks read a non-zero AC level, by 5.8's DC-only rule if
    /// none did. No residual edge filter (section 7).
    fn residual_plane(&mut self, p: usize, q: i32, mb: &Mb, stats: &mut StatsRef) {
        let (blocks, nb) = if p == 0 { (16, 4) } else { (4, 2) };
        let scale = f32::from_bits(F_DC_SCALE[q as usize]);
        let mut dcs = [0i32; 16];
        let mut dc_of = [0i32; 24];
        for b in 0..blocks {
            let (k, lx, ly) = local(p, b);
            let li = ly * nb + lx;
            let l = (lx > 0).then(|| dcs[li - 1] as f32);
            let t = (ly > 0).then(|| dcs[li - nb] as f32);
            let tl = (lx > 0 && ly > 0).then(|| dcs[li - nb - 1] as f32);
            let pred = predict_dc(l, t, tl, 0.0);
            let dc = (pred + self.level[k] as f32 * scale).clamp(-1023.0, 1023.0) as i32;
            dcs[li] = dc;
            dc_of[k] = dc;
        }
        let stride = self.cur.planes()[super::super::decode::FRAME_PLANE[p]].stride();
        let mut out = [0f32; 64];
        // Luma's quadrants are blocks 4g .. 4g+3; chroma's one is all four.
        for quad in 0..blocks / 4 {
            let with_ac = (4 * quad..4 * quad + 4).any(|b| self.count[local(p, b).0] > 0);
            count!(stats, |s| s.quadrant(
                with_ac,
                (4 * quad..4 * quad + 4).map(|b| dc_of[local(p, b).0])
            ));
            for b in 4 * quad..4 * quad + 4 {
                let (k, lx, ly) = local(p, b);
                let (x0, y0) = (8 * (nb * mb.x + lx), 8 * (nb * mb.y + ly));
                if with_ac {
                    self.block_out(k, dc_of[k], &mut out);
                    let dst = plane_mut(&mut self.cur, p);
                    recon::add_block(&mut dst[y0 * stride + x0..], stride, &out);
                } else {
                    // No non-zero level: the coefficients are already zero.
                    let add = recon::dc_only(dc_of[k]);
                    let dst = plane_mut(&mut self.cur, p);
                    for y in 0..8 {
                        let line = &mut dst[(y0 + y) * stride + x0..][..8];
                        for px in line.iter_mut() {
                            *px = clip8(i32::from(*px) + add);
                        }
                    }
                }
            }
        }
    }

    /// A SKIP macroblock predicts nothing and stores (0, 0) for its
    /// neighbours to predict from (6.2).
    fn vectors_skip(&mut self, geo: &Geometry, mb: &Mb) -> [[i32; 2]; 4] {
        let qw = 2 * geo.mbw;
        for k in 0..4 {
            self.qvec[(2 * mb.y + (k >> 1)) * qw + 2 * mb.x + (k & 1)] = [0, 0];
        }
        [[0, 0]; 4]
    }

    /// Section 6.2: each quadrant's vector from the deltas `d` and the
    /// stored vectors of the left, top and top-left macroblocks, per
    /// component, by the macroblock's place in its slice; stored. A sum past
    /// 32 bits refuses the frame (video2.md 17).
    fn vectors(
        &mut self,
        geo: &Geometry,
        mb: &Mb,
        d: [[i32; 2]; 4],
    ) -> Result<[[i32; 2]; 4], Error> {
        let qw = 2 * geo.mbw;
        let (qx, qy) = (2 * mb.x, 2 * mb.y);
        let at = |x: usize, y: usize| y * qw + x;
        let add = |a: i32, b: i32| {
            a.checked_add(b).ok_or_else(|| {
                err(
                    "motion vector",
                    Kind::Inconsistent("a component past 32 bits"),
                )
            })
        };
        let mut c = [[0i32; 2]; 4];
        let first_row = mb.y == mb.top;
        for axis in 0..2 {
            let v = |x: usize, y: usize| self.qvec[at(x, y)][axis];
            let d: [i32; 4] = std::array::from_fn(|k| d[k][axis]);
            let out = if first_row && mb.x == 0 {
                d
            } else if first_row {
                let (l0, l1, l3) = (v(qx - 2, qy), v(qx - 1, qy), v(qx - 1, qy + 1));
                let c0 = add(d[0], med(l0, l1, l3))?;
                let c2 = add(d[2], med(l1, l3, c0))?;
                let c1 = add(d[1], med(l1, c0, c2))?;
                let c3 = add(d[3], med(c0, c1, c2))?;
                [c0, c1, c2, c3]
            } else {
                let (t2, t3) = (v(qx, qy - 1), v(qx + 1, qy - 1));
                let c0 = if mb.x == 0 {
                    add(d[0], med(v(qx, qy - 2), t2, t3))?
                } else {
                    add(d[0], med(v(qx - 1, qy - 1), t2, v(qx - 1, qy)))?
                };
                let c1 = add(d[1], med(t2, t3, c0))?;
                let c2 = add(d[2], med(t2, c0, c1))?;
                let c3 = add(d[3], med(c0, c1, c2))?;
                [c0, c1, c2, c3]
            };
            for k in 0..4 {
                c[k][axis] = out[k];
            }
        }
        for (k, ck) in c.iter().enumerate() {
            self.qvec[at(qx + (k & 1), qy + (k >> 1))] = *ck;
        }
        Ok(c)
    }

    /// Section 6.3: `g`'s edge rule on each axis (no padding on any `f` size,
    /// so it moves only vectors that really leave the picture), then `g`'s
    /// interpolation of all three planes from the reference.
    fn compensate(&mut self, geo: &Geometry, mb: &Mb, v: &[[i32; 2]; 4], stats: &mut StatsRef) {
        for (k, vk) in v.iter().enumerate() {
            let x0 = (32 * mb.x + 16 * (k & 1)) as i64;
            let y0 = (32 * mb.y + 16 * (k >> 1)) as i64;
            let mx = motion::adjust_g(x0, i64::from(vk[0]), geo.pw as i64);
            let my = motion::adjust_g(y0, i64::from(vk[1]), geo.h16 as i64);
            count!(stats, |s| {
                s.vectors_moved[0] += u64::from(mx != i64::from(vk[0]));
                s.vectors_moved[1] += u64::from(my != i64::from(vk[1]));
            });
            compensate_quadrant(&self.prev, &mut self.cur, mb.x, mb.y, k, mx, my);
        }
    }
}

/// Test hooks: the state the page keeps, read back.
#[cfg(test)]
impl Decoder {
    /// Plane `p` (0 Y, 1 C1, 2 C2) block (bx, by): intra, AC count, DC.
    pub(super) fn block(&self, p: usize, bx: usize, by: usize) -> (bool, u8, i32) {
        let b = &self.state.as_ref().unwrap().blocks[p];
        let i = by * b.bw + bx;
        (b.intra[i], b.n[i], b.dc[i])
    }

    /// The stored vector of quadrant (qx, qy).
    pub(super) fn vector(&self, qx: usize, qy: usize) -> [i32; 2] {
        self.state.as_ref().unwrap().qvec[qy * 2 * self.geo.mbw + qx]
    }
}
