//! One plane of a Bink 1 video packet (video1.md, "A plane" and "Blocks"):
//! its 23 coders, its nine bundles refilled at each block row, and the
//! sixteen block codes, written into the frame being decoded from the stream
//! and the previous frame.

use crate::bits::BitReader;
use crate::error::{Error, Kind, Layer};

use super::coder::Coder;
use super::dct;
use super::tables::{RUN_SCANS, TYPE_REPEAT_LENGTHS};

// The nine bundles, in refill order (video1.md, A plane).
pub const TYPES: usize = 0;
pub const SUBTYPES: usize = 1;
pub const COLOURS: usize = 2;
pub const PATTERNS: usize = 3;
pub const MOVE_X: usize = 4;
pub const MOVE_Y: usize = 5;
pub const INTRA_DC: usize = 6;
pub const INTER_DC: usize = 7;
pub const RUNS: usize = 8;
pub const BUNDLES: usize = 9;

/// Each bundle's name, as an error's field.
pub const BUNDLE_NAMES: [&str; BUNDLES] = [
    "TYPES bundle",
    "SUBTYPES bundle",
    "COLOURS bundle",
    "PATTERNS bundle",
    "MOVE_X bundle",
    "MOVE_Y bundle",
    "INTRA_DC bundle",
    "INTER_DC bundle",
    "RUNS bundle",
];

// The 23 coders, in reading order: TYPES, SUBTYPES, COLOUR_HIGH[0..15],
// COLOUR_LOW, PATTERN, MOVE_X, MOVE_Y, RUN.
const C_TYPES: usize = 0;
const C_SUBTYPES: usize = 1;
const C_COLOUR_HIGH: usize = 2;
const C_COLOUR_LOW: usize = 18;
const C_PATTERN: usize = 19;
const C_MOVE_X: usize = 20;
const C_MOVE_Y: usize = 21;
const C_RUN: usize = 22;
pub const CODERS: usize = 23;

/// A plane's block grid and its bundles' count-field widths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geom {
    /// The grid's size in 8×8 blocks, not pixels.
    pub bw: usize,
    pub bh: usize,
    /// Each bundle's count-field width in bits, in bundle order.
    pub widths: [u32; BUNDLES],
}

/// `floor(log2(x))` for `x > 0`.
fn fl(x: usize) -> u32 {
    usize::BITS - 1 - x.leading_zeros()
}

impl Geom {
    /// The grid `bw` by `bh` with count fields for the count-field width `wc`
    /// (video1.md, Planes and the block grid; Bundles and the refill rule).
    pub fn new(wc: usize, bw: usize, bh: usize) -> Geom {
        let wa = wc.max(8).div_ceil(8) * 8;
        let by8 = fl(wa / 8 + 511) + 1;
        let mut widths = [by8; BUNDLES];
        widths[SUBTYPES] = fl(wa / 16 + 511) + 1;
        widths[COLOURS] = fl(64 * bw + 511) + 1;
        widths[PATTERNS] = fl(8 * bw + 511) + 1;
        widths[RUNS] = fl(48 * bw + 511) + 1;
        Geom { bw, bh, widths }
    }
}

/// A queue of decoded values blocks take from in order. Its buffer is
/// allocated once, for the widest count field the picture has, so a refill
/// never allocates (tests/properties.rs counts allocation calls per decode).
#[derive(Debug, Clone)]
struct Bundle {
    values: Vec<i16>,
    next: usize,
    closed: bool,
}

/// What a plane carries from its header to its last block: the coders, the
/// bundles and the colour context.
#[derive(Debug, Clone)]
pub struct PlaneState {
    coders: [Coder; CODERS],
    bundles: [Bundle; BUNDLES],
    colour_context: u8,
    #[cfg(any(test, feature = "test-fixtures"))]
    pub stats: Option<Box<super::stats::Stats>>,
}

/// Counts an event into the stats when they are on (test builds only).
macro_rules! count {
    ($state:expr, |$s:ident| $body:expr) => {
        #[cfg(any(test, feature = "test-fixtures"))]
        {
            if let Some($s) = $state.stats.as_deref_mut() {
                $body;
            }
        }
    };
}
pub(super) use count;

fn corrupt(field: &'static str, what: &'static str, r: &BitReader) -> Error {
    Error::new(Layer::Video1, field, Kind::Inconsistent(what)).at_bit(r.position())
}

/// Words of a block row's bit set of scaled-block columns: 512 bits, a bit a
/// column of the widest grid the crate's size cap allows.
const ROW_WORDS: usize = 8;
const _: () = assert!(
    (crate::container::MAX_DIMENSION as usize).div_ceil(8) <= 64 * ROW_WORDS,
    "a row's scaled-block columns must fit the bit set"
);

/// The columns of one block row where a scaled block was decoded, on the
/// stack: the stray check needs the row above's alone, so nothing is
/// allocated a packet.
#[derive(Clone, Copy, Default)]
struct ScaledColumns([u64; ROW_WORDS]);

impl ScaledColumns {
    fn add(&mut self, bx: usize) {
        self.0[bx / 64] |= 1 << (bx % 64);
    }

    fn has(&self, bx: usize) -> bool {
        self.0[bx / 64] & (1 << (bx % 64)) != 0
    }
}

/// An 8×8 tile, natural positions `row * 8 + column`.
type Tile = [u8; 64];

impl PlaneState {
    /// Bundles with room for a count field of each width in `widths` (the
    /// luma plane's, the widest).
    pub fn new(widths: &[u32; BUNDLES]) -> PlaneState {
        let bundle = |w: u32| Bundle {
            values: Vec::with_capacity((1usize << w) - 1),
            next: 0,
            closed: false,
        };
        PlaneState {
            coders: [Coder::default(); CODERS],
            bundles: widths.map(bundle),
            colour_context: 0,
            #[cfg(any(test, feature = "test-fixtures"))]
            stats: None,
        }
    }

    /// Decodes one plane into `dst` (a buffer of whole blocks, `stride` bytes
    /// a row) from `r`, copying from `prev` (the same plane of the previous
    /// frame, `None` before the first), and aligns `r` to 32 bits.
    pub fn decode(
        &mut self,
        r: &mut BitReader,
        g: &Geom,
        dst: &mut [u8],
        prev: Option<&[u8]>,
        stride: usize,
    ) -> Result<(), Error> {
        for c in 0..CODERS {
            let (coder, kind) = Coder::read(r)?;
            self.coders[c] = coder;
            count!(self, |s| s.coder(kind));
            let _ = kind;
        }
        // Nothing crosses from one plane to the next but the bit position.
        self.colour_context = 0;
        for b in &mut self.bundles {
            b.values.clear();
            b.next = 0;
            b.closed = false;
        }
        debug_assert!(g.bw <= 64 * ROW_WORDS, "a grid wider than the size cap");
        let mut above = ScaledColumns::default();
        for by in 0..g.bh {
            for b in 0..BUNDLES {
                self.refill(r, b, g.widths[b])?;
            }
            let mut here = ScaledColumns::default();
            let mut bx = 0;
            while bx < g.bw {
                let t = self.take(TYPES, r)?;
                if t == 1 && (by % 2 == 1 || bx % 2 == 1) {
                    // A lower half: valid only on an odd row, at a column
                    // where the row above decoded a scaled block, whose
                    // pixels it leaves as that block wrote them. Anything
                    // else is a stray, which would leave its two blocks
                    // unwritten, so it is refused (video1.md, Blocks).
                    if by % 2 == 0 {
                        return Err(corrupt(
                            "block type",
                            "a stray type-1 entry at an odd column of an even row",
                            r,
                        ));
                    }
                    if !above.has(bx) {
                        return Err(corrupt(
                            "block type",
                            "a stray type-1 entry on an odd row with no scaled block starting above it",
                            r,
                        ));
                    }
                    count!(self, |s| s.scaled_lower_halves += 1);
                    bx += 2;
                    continue;
                }
                let blk = Block {
                    x: 8 * bx,
                    y: 8 * by,
                    g,
                    stride,
                };
                match t {
                    0 => {
                        let src = self.reference(prev, r)?;
                        let tile = copy_tile(src, stride, blk.x, blk.y);
                        put(dst, stride, blk.x, blk.y, &tile);
                    }
                    1 => {
                        count!(self, |s| s.edge_scaled(
                            g.bw % 2 == 1 && bx == g.bw - 1,
                            g.bh % 2 == 1 && by == g.bh - 1
                        ));
                        let tile = self.scaled_tile(r)?;
                        put_scaled(dst, stride, blk.x, blk.y, &tile);
                    }
                    2 => {
                        let tile = self.motion_tile(r, prev, &blk)?;
                        put(dst, stride, blk.x, blk.y, &tile);
                    }
                    3 => {
                        let tile = self.run_tile(r)?;
                        put(dst, stride, blk.x, blk.y, &tile);
                    }
                    4 => {
                        let mut tile = self.motion_tile(r, prev, &blk)?;
                        let budget = r.bits(7)?;
                        let res = dct::residue(r, budget)?;
                        count!(self, |s| s.residue(res.wraps));
                        // (P + R) mod 256, R a signed byte.
                        for (p, v) in tile.iter_mut().zip(res.values) {
                            *p = p.wrapping_add_signed(v);
                        }
                        put(dst, stride, blk.x, blk.y, &tile);
                    }
                    5 => {
                        let tile = self.intra_tile(r)?;
                        put(dst, stride, blk.x, blk.y, &tile);
                    }
                    6 => {
                        let c = self.take(COLOURS, r)? as u8;
                        put(dst, stride, blk.x, blk.y, &[c; 64]);
                    }
                    7 => {
                        let mut tile = self.motion_tile(r, prev, &blk)?;
                        let mut c = [0i32; 64];
                        c[0] = i32::from(self.take(INTER_DC, r)?);
                        dct::coefficients(r, &mut c)?;
                        let q = r.bits(4)? as usize;
                        dct::dequantise_by_position(&mut c, &dct::INTER_QUANT_BY_POSITION[q]);
                        let y = dct::idct(&c);
                        // ADD rule: the motion copy plus the IDCT, mod 256.
                        for (p, v) in tile.iter_mut().zip(y) {
                            let sum = i32::from(*p).wrapping_add(v);
                            count!(self, |s| s.add_wrap(sum));
                            *p = sum as u8;
                        }
                        put(dst, stride, blk.x, blk.y, &tile);
                    }
                    8 => {
                        let tile = self.pattern_tile(r)?;
                        put(dst, stride, blk.x, blk.y, &tile);
                    }
                    9 => {
                        let tile = self.raw_tile(r)?;
                        put(dst, stride, blk.x, blk.y, &tile);
                    }
                    _ => {
                        return Err(Error::new(
                            Layer::Video1,
                            "block type",
                            Kind::OutOfRange {
                                value: i64::from(t),
                                min: 0,
                                max: 9,
                            },
                        )
                        .at_bit(r.position()));
                    }
                }
                count!(self, |s| s.block(t));
                if t == 1 {
                    here.add(bx);
                    bx += 2;
                } else {
                    bx += 1;
                }
            }
            above = here;
        }
        count!(self, |s| s.plane_end(
            self.bundles.iter().any(|b| b.next < b.values.len())
        ));
        r.align_to(32)
    }

    /// The refill rule (video1.md, Bundles and the refill rule): a closed or
    /// non-empty bundle reads nothing; an empty one reads a count, closing
    /// for the rest of the plane on 0, else decoding that many values.
    fn refill(&mut self, r: &mut BitReader, b: usize, width: u32) -> Result<(), Error> {
        let bundle = &mut self.bundles[b];
        if bundle.closed || bundle.next < bundle.values.len() {
            return Ok(());
        }
        bundle.values.clear();
        bundle.next = 0;
        let count = r.bits(width)? as usize;
        if count == 0 {
            bundle.closed = true;
            return Ok(());
        }
        let out = &mut bundle.values;
        let one_for_all = match b {
            TYPES => read_types(r, &self.coders[C_TYPES], count, out, b)?,
            SUBTYPES => read_types(r, &self.coders[C_SUBTYPES], count, out, b)?,
            COLOURS => {
                let one = r.bit()?;
                for _ in 0..if one { 1 } else { count } {
                    let ctx = usize::from(self.colour_context);
                    let high = self.coders[C_COLOUR_HIGH + ctx].sym(r)?;
                    self.colour_context = high;
                    let low = self.coders[C_COLOUR_LOW].sym(r)?;
                    out.push(i16::from(high) * 16 + i16::from(low));
                }
                if one {
                    out.resize(count, out[0]);
                }
                one
            }
            PATTERNS => {
                let c = &self.coders[C_PATTERN];
                for _ in 0..count {
                    let low = c.sym(r)?;
                    let high = c.sym(r)?;
                    out.push(i16::from(high) * 16 + i16::from(low));
                }
                false
            }
            MOVE_X | MOVE_Y => {
                let c = &self.coders[if b == MOVE_X { C_MOVE_X } else { C_MOVE_Y }];
                let one = r.bit()?;
                for _ in 0..if one { 1 } else { count } {
                    let m = if one { r.bits(4)? as u8 } else { c.sym(r)? };
                    let v = i16::from(m);
                    out.push(if m != 0 && r.bit()? { -v } else { v });
                }
                if one {
                    out.resize(count, out[0]);
                }
                one
            }
            INTRA_DC | INTER_DC => {
                read_dc(r, b == INTRA_DC, count, out)?;
                false
            }
            _ => {
                let one = r.bit()?;
                if one {
                    let v = r.bits(4)? as i16;
                    out.resize(count, v);
                } else {
                    let c = &self.coders[C_RUN];
                    for _ in 0..count {
                        out.push(i16::from(c.sym(r)?));
                    }
                }
                one
            }
        };
        count!(self, |s| s.refill(b, one_for_all));
        let _ = one_for_all;
        Ok(())
    }

    /// The next value of bundle `b`; taking from an empty or closed bundle is
    /// corruption.
    #[inline]
    fn take(&mut self, b: usize, r: &BitReader) -> Result<i16, Error> {
        let bundle = &mut self.bundles[b];
        match bundle.values.get(bundle.next) {
            Some(&v) => {
                bundle.next += 1;
                Ok(v)
            }
            None => Err(corrupt(
                BUNDLE_NAMES[b],
                "a block took from an empty or closed bundle",
                r,
            )),
        }
    }

    fn reference<'p>(&self, prev: Option<&'p [u8]>, r: &BitReader) -> Result<&'p [u8], Error> {
        prev.ok_or_else(|| {
            corrupt(
                "reference frame",
                "a skip, motion, residue or inter block in the first frame decoded",
                r,
            )
        })
    }

    /// Motion's copy: MOVE_X, then MOVE_Y, and the 8×8 of the previous frame
    /// at that whole-pixel offset, which must lie inside the plane's grid
    /// (video1.md, Range).
    fn motion_tile(
        &mut self,
        r: &BitReader,
        prev: Option<&[u8]>,
        blk: &Block,
    ) -> Result<Tile, Error> {
        let mx = i64::from(self.take(MOVE_X, r)?);
        let my = i64::from(self.take(MOVE_Y, r)?);
        let src = self.reference(prev, r)?;
        let sx = blk.x as i64 + mx;
        let sy = blk.y as i64 + my;
        let (gw, gh) = (8 * blk.g.bw as i64, 8 * blk.g.bh as i64);
        if sx < 0 || sx + 8 > gw || sy < 0 || sy + 8 > gh {
            return Err(corrupt(
                "motion source",
                "the source block lies outside the plane's grid",
                r,
            ));
        }
        count!(self, |s| s.motion_sources += 1);
        Ok(copy_tile(src, blk.stride, sx as usize, sy as usize))
    }

    /// Type 1's tile, by its sub-type: run, intra DCT, fill, pattern or raw.
    fn scaled_tile(&mut self, r: &mut BitReader) -> Result<Tile, Error> {
        let s = self.take(SUBTYPES, r)?;
        count!(self, |st| st.subtype(s));
        match s {
            3 => self.run_tile(r),
            5 => self.intra_tile(r),
            6 => Ok([self.take(COLOURS, r)? as u8; 64]),
            8 => self.pattern_tile(r),
            9 => self.raw_tile(r),
            _ => Err(corrupt(
                "scaled block's sub-type",
                "not run (3), intra (5), fill (6), pattern (8) or raw (9)",
                r,
            )),
        }
    }

    /// Type 3 (video1.md, Type 3, run): a 4-bit scan choice, then runs of
    /// RUNS + 1 positions, each one colour (bit 1) or a colour a position
    /// (bit 0), until 63 or more are done; a 64th left alone takes its own.
    fn run_tile(&mut self, r: &mut BitReader) -> Result<Tile, Error> {
        let scan = &RUN_SCANS[r.bits(4)? as usize];
        let mut t = [0u8; 64];
        let mut i = 0;
        loop {
            let n = self.take(RUNS, r)? as usize + 1;
            if i + n > 64 {
                return Err(corrupt("run block", "its runs pass 64 positions", r));
            }
            if r.bit()? {
                let c = self.take(COLOURS, r)? as u8;
                for &p in &scan[i..i + n] {
                    t[p as usize] = c;
                }
            } else {
                for &p in &scan[i..i + n] {
                    t[p as usize] = self.take(COLOURS, r)? as u8;
                }
            }
            i += n;
            if i >= 63 {
                break;
            }
        }
        if i == 63 {
            t[scan[63] as usize] = self.take(COLOURS, r)? as u8;
        }
        Ok(t)
    }

    /// Type 5: INTRA_DC, the coefficients, a 4-bit quantiser, and the IDCT
    /// written with the put rule (mod 256, no clamp).
    fn intra_tile(&mut self, r: &mut BitReader) -> Result<Tile, Error> {
        let mut c = [0i32; 64];
        c[0] = i32::from(self.take(INTRA_DC, r)?);
        dct::coefficients(r, &mut c)?;
        let q = r.bits(4)? as usize;
        dct::dequantise_by_position(&mut c, &dct::INTRA_QUANT_BY_POSITION[q]);
        let y = dct::idct(&c);
        count!(self, |s| s.put_wrap(&y));
        Ok(y.map(|v| v as u8))
    }

    /// Type 8: two colours, then a row mask a row, bit `j` choosing the
    /// second colour for column `j`.
    fn pattern_tile(&mut self, r: &BitReader) -> Result<Tile, Error> {
        let c0 = self.take(COLOURS, r)? as u8;
        let c1 = self.take(COLOURS, r)? as u8;
        let mut t = [0u8; 64];
        for row in 0..8 {
            let m = self.take(PATTERNS, r)?;
            for j in 0..8 {
                t[row * 8 + j] = if (m >> j) & 1 == 1 { c1 } else { c0 };
            }
        }
        Ok(t)
    }

    /// Type 9: 64 colours, row by row.
    fn raw_tile(&mut self, r: &BitReader) -> Result<Tile, Error> {
        let mut t = [0u8; 64];
        for p in &mut t {
            *p = self.take(COLOURS, r)? as u8;
        }
        Ok(t)
    }
}

/// Where a block sits, for the blocks that read the previous frame.
struct Block<'g> {
    x: usize,
    y: usize,
    g: &'g Geom,
    stride: usize,
}

/// TYPES and SUBTYPES (video1.md, Block types and sub-types): one raw value
/// for all, or symbols where 12 to 15 repeat the last literal of this refill
/// (0 before any) 4, 8, 12 or 32 times. Answers whether it was one for all.
fn read_types(
    r: &mut BitReader,
    coder: &Coder,
    count: usize,
    out: &mut Vec<i16>,
    b: usize,
) -> Result<bool, Error> {
    if r.bit()? {
        // raw, NOT through the map
        let v = r.bits(4)? as i16;
        out.resize(count, v);
        return Ok(true);
    }
    let mut last = 0i16;
    while out.len() < count {
        let s = coder.sym(r)?;
        if s < 12 {
            last = i16::from(s);
            out.push(last);
        } else {
            let n = usize::from(TYPE_REPEAT_LENGTHS[usize::from(s - 12)]);
            if n > count - out.len() {
                return Err(corrupt(
                    BUNDLE_NAMES[b],
                    "a repeat queues more values than the refill's count",
                    r,
                ));
            }
            out.resize(out.len() + n, last);
        }
    }
    Ok(false)
}

/// INTRA_DC and INTER_DC (video1.md, DC values): a first value, then groups
/// of up to 8 deltas sharing a 4-bit width, the running value kept within
/// 16 bits.
fn read_dc(r: &mut BitReader, intra: bool, count: usize, out: &mut Vec<i16>) -> Result<(), Error> {
    let mut v = if intra {
        r.bits(11)? as i32
    } else {
        let m = r.bits(10)? as i32;
        if m != 0 && r.bit()? { -m } else { m }
    };
    out.push(v as i16);
    let mut left = count - 1;
    while left > 0 {
        let g = left.min(8);
        let width = r.bits(4)?;
        for _ in 0..g {
            if width != 0 {
                let d = r.bits(width)? as i32;
                let d = if d != 0 && r.bit()? { -d } else { d };
                v += d;
                if !(-32768..=32767).contains(&v) {
                    let b = if intra { INTRA_DC } else { INTER_DC };
                    return Err(Error::new(
                        Layer::Video1,
                        BUNDLE_NAMES[b],
                        Kind::OutOfRange {
                            value: i64::from(v),
                            min: -32768,
                            max: 32767,
                        },
                    )
                    .at_bit(r.position()));
                }
            }
            out.push(v as i16);
        }
        left -= g;
    }
    Ok(())
}

fn copy_tile(src: &[u8], stride: usize, x: usize, y: usize) -> Tile {
    let mut t = [0u8; 64];
    for row in 0..8 {
        let at = (y + row) * stride + x;
        t[row * 8..row * 8 + 8].copy_from_slice(&src[at..at + 8]);
    }
    t
}

fn put(dst: &mut [u8], stride: usize, x: usize, y: usize, t: &Tile) {
    for row in 0..8 {
        let at = (y + row) * stride + x;
        dst[at..at + 8].copy_from_slice(&t[row * 8..row * 8 + 8]);
    }
}

/// The tile doubled both ways over 16×16: pixel `(2r + i, 2c + j)` is
/// `t[r][c]`.
fn put_scaled(dst: &mut [u8], stride: usize, x: usize, y: usize, t: &Tile) {
    for row in 0..8 {
        let mut line = [0u8; 16];
        for col in 0..8 {
            line[2 * col] = t[row * 8 + col];
            line[2 * col + 1] = t[row * 8 + col];
        }
        for i in 0..2 {
            let at = (y + 2 * row + i) * stride + x;
            dst[at..at + 16].copy_from_slice(&line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bits::BitWriter;

    const W: u32 = 10;
    const REVERSED: [u8; 16] = [15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0];

    fn state() -> PlaneState {
        PlaneState::new(&[W; BUNDLES])
    }

    fn bits(list: &[(u32, u32)]) -> Vec<u8> {
        let mut w = BitWriter::new();
        for &(n, v) in list {
            w.put(n, v);
        }
        // trailing ones, so a reader that runs on reads something non-zero
        w.put(16, 0xffff);
        w.finish()
    }

    /// Refills bundle `b` (count width 10) from `stream`: what it queued and
    /// the bits it read.
    fn refill(st: &mut PlaneState, b: usize, stream: &[(u32, u32)]) -> (Vec<i16>, u64) {
        let bytes = bits(stream);
        let mut r = BitReader::new(&bytes, Layer::Video1);
        st.refill(&mut r, b, W).unwrap();
        let bun = &st.bundles[b];
        (bun.values[bun.next..].to_vec(), r.position())
    }

    fn refill_err(st: &mut PlaneState, b: usize, stream: &[(u32, u32)]) -> Error {
        let bytes = bits(stream);
        let mut r = BitReader::new(&bytes, Layer::Video1);
        st.refill(&mut r, b, W).unwrap_err()
    }

    fn take_all(st: &mut PlaneState, b: usize) {
        let r = BitReader::new(&[], Layer::Video1);
        while st.take(b, &r).is_ok() {}
    }

    /// video1.md's table of count-field widths on the discs, row by row:
    /// TYPES, SUBTYPES, COLOURS, PATTERNS, MOVE_* and *_DC, RUNS.
    #[test]
    fn count_field_widths_match_the_pages_table() {
        let rows: [((usize, usize), bool, [u32; 6]); 8] = [
            ((1280, 720), true, [10, 10, 14, 11, 10, 13]),
            ((1280, 720), false, [10, 10, 13, 11, 10, 13]),
            ((1040, 620), true, [10, 10, 14, 11, 10, 13]),
            ((1040, 620), false, [10, 10, 13, 11, 10, 12]),
            ((1024, 576), true, [10, 10, 14, 11, 10, 13]),
            ((1024, 576), false, [10, 10, 13, 10, 10, 12]),
            ((640, 480), true, [10, 10, 13, 11, 10, 13]),
            ((640, 480), false, [10, 10, 12, 10, 10, 12]),
        ];
        for ((w, h), luma, want) in rows {
            let g = if luma {
                Geom::new(w, w.div_ceil(8), h.div_ceil(8))
            } else {
                Geom::new(w >> 1, w.div_ceil(16), h.div_ceil(16))
            };
            let got = [
                g.widths[TYPES],
                g.widths[SUBTYPES],
                g.widths[COLOURS],
                g.widths[PATTERNS],
                g.widths[MOVE_X],
                g.widths[RUNS],
            ];
            assert_eq!(got, want, "{w}x{h} luma {luma}");
            for b in [MOVE_Y, INTRA_DC, INTER_DC] {
                assert_eq!(g.widths[b], want[4], "{w}x{h} luma {luma}");
            }
        }
    }

    /// `Wa` is `max(Wc, 8)` rounded up to a multiple of 8: a count width of
    /// 12 is taken as 16, so SUBTYPES is fl(1 + 511) + 1 = 10, where 12 / 16
    /// would give 9; 8 or less gives 9.
    #[test]
    fn the_count_width_is_rounded_up_to_eight() {
        assert_eq!(Geom::new(12, 2, 1).widths[SUBTYPES], 10);
        assert_eq!(Geom::new(8, 1, 1).widths[SUBTYPES], 9);
        assert_eq!(Geom::new(2, 1, 1).widths[SUBTYPES], 9);
        let g = Geom::new(2, 1, 1);
        assert_eq!(g.widths[TYPES], 10, "fl(1 + 511) + 1");
        assert_eq!(g.widths[COLOURS], 10, "fl(64 + 511) + 1");
    }

    /// The disc rows leave RUNS' 48 free from 45 to 48, COLOURS' 64 from 61
    /// to 89 and the Wa/8 divisor from 3 to 8. One grid each side of where a
    /// formula crosses a power of two pins each, worked by hand.
    #[test]
    fn count_widths_flip_where_the_formulas_cross_a_power_of_two() {
        // RUNS: 48·75 + 511 = 4111, so 13 (47·75 + 511 = 4036 would give 12);
        // bw 160's 8191 in the disc rows bounds it from above.
        assert_eq!(Geom::new(600, 75, 1).widths[RUNS], 13);
        // COLOURS: 64·120 + 511 = 8191, so 13; 64·121 + 511 = 8255, so 14.
        assert_eq!(Geom::new(960, 120, 1).widths[COLOURS], 13);
        assert_eq!(Geom::new(968, 121, 1).widths[COLOURS], 14);
        // At the 4096 cap Wa/8 + 511 = 1023 is still 10 (Wa/7 would be 11),
        // and Wa/16 + 511 = 767 too: both are 10 from Wa 16 to the cap.
        let g = Geom::new(4096, 512, 1);
        for b in [TYPES, SUBTYPES, MOVE_X, MOVE_Y, INTRA_DC, INTER_DC] {
            assert_eq!(g.widths[b], 10, "{}", BUNDLE_NAMES[b]);
        }
    }

    #[test]
    fn types_are_symbols_through_the_map() {
        let mut st = state();
        st.coders[C_TYPES] = Coder::with_map(0, REVERSED);
        // [3, 9, 0, 11, 10] through the reversed map are leaves 12 6 15 4 5
        let (v, pos) = refill(
            &mut st,
            TYPES,
            &[(W, 5), (1, 0), (4, 12), (4, 6), (4, 15), (4, 4), (4, 5)],
        );
        assert_eq!(v, [3, 9, 0, 11, 10]);
        assert_eq!(pos, 10 + 1 + 20);
    }

    #[test]
    fn one_type_for_all_is_raw_and_skips_the_map() {
        let mut st = state();
        st.coders[C_SUBTYPES] = Coder::with_map(0, REVERSED);
        let (v, pos) = refill(&mut st, SUBTYPES, &[(W, 7), (1, 1), (4, 13)]);
        assert_eq!(v, [13; 7]);
        assert_eq!(pos, 15);
    }

    /// Symbols 12 to 15 repeat the last literal 4, 8, 12 and 32 times.
    #[test]
    fn type_repeats_queue_the_last_literal() {
        let mut st = state();
        let (v, pos) = refill(
            &mut st,
            TYPES,
            &[
                (W, 58),
                (1, 0),
                (4, 5),
                (4, 12),
                (4, 13),
                (4, 2),
                (4, 15),
                (4, 14),
            ],
        );
        let mut want = vec![5; 1 + 4 + 8];
        want.extend([2; 1 + 32 + 12]);
        assert_eq!(v, want);
        assert_eq!(pos, 10 + 1 + 24);
    }

    /// `last` starts at 0 on every refill: a repeat before any literal
    /// repeats 0, even after a refill that ended on 7.
    #[test]
    fn a_repeat_before_any_literal_repeats_zero() {
        let mut st = state();
        let (v, _) = refill(&mut st, SUBTYPES, &[(W, 1), (1, 0), (4, 7)]);
        assert_eq!(v, [7]);
        take_all(&mut st, SUBTYPES);
        let (v, _) = refill(&mut st, SUBTYPES, &[(W, 4), (1, 0), (4, 12)]);
        assert_eq!(v, [0; 4]);
    }

    #[test]
    fn a_repeat_past_the_count_is_refused() {
        for b in [TYPES, SUBTYPES] {
            let e = refill_err(&mut state(), b, &[(W, 3), (1, 0), (4, 12)]);
            assert_eq!(e.field(), BUNDLE_NAMES[b]);
            assert_eq!(
                e.kind(),
                &Kind::Inconsistent("a repeat queues more values than the refill's count")
            );
        }
        // the check is against what is left of the count: two literals and a
        // repeat of 4 make 6 of 5
        let e = refill_err(
            &mut state(),
            TYPES,
            &[(W, 5), (1, 0), (4, 2), (4, 3), (4, 12)],
        );
        assert_eq!(e.field(), "TYPES bundle");
        // exactly the count is fine
        let (v, _) = refill(&mut state(), TYPES, &[(W, 4), (1, 0), (4, 12)]);
        assert_eq!(v.len(), 4);
        let (v, _) = refill(&mut state(), TYPES, &[(W, 5), (1, 0), (4, 2), (4, 12)]);
        assert_eq!(v, [2; 5]);
    }

    /// The high nibble goes through COLOUR_HIGH[context], the context being
    /// the previous colour's high nibble; it starts at 0 and carries from
    /// one refill to the next.
    #[test]
    fn colours_pick_the_high_coder_by_the_previous_high_nibble() {
        let mut st = state();
        let shifted: [u8; 16] = std::array::from_fn(|i| ((i + 1) % 16) as u8);
        st.coders[C_COLOUR_HIGH + 3] = Coder::with_map(0, REVERSED);
        st.coders[C_COLOUR_HIGH + 4] = Coder::with_map(0, shifted);
        // 0x35 (context 0), 0xd1 (context 3: leaf 2 is 13), 0x44 (context 13)
        let (v, pos) = refill(
            &mut st,
            COLOURS,
            &[
                (W, 3),
                (1, 0),
                (4, 3),
                (4, 5),
                (4, 2),
                (4, 1),
                (4, 4),
                (4, 4),
            ],
        );
        assert_eq!(v, [0x35, 0xd1, 0x44]);
        assert_eq!(pos, 10 + 1 + 24);
        assert_eq!(st.colour_context, 4);
        take_all(&mut st, COLOURS);
        // context 4 carries: leaf 6 is 7 there, so 0x70 (0x60 had it reset)
        let (v, _) = refill(&mut st, COLOURS, &[(W, 1), (1, 0), (4, 6), (4, 0)]);
        assert_eq!(v, [0x70]);
    }

    #[test]
    fn one_colour_for_all_is_coded_once_and_sets_the_context() {
        let mut st = state();
        st.coders[C_COLOUR_LOW] = Coder::with_map(0, REVERSED);
        let (v, pos) = refill(&mut st, COLOURS, &[(W, 5), (1, 1), (4, 9), (4, 6)]);
        assert_eq!(v, [0x99; 5]);
        assert_eq!(pos, 10 + 1 + 8);
        assert_eq!(st.colour_context, 9);
    }

    #[test]
    fn patterns_are_low_nibble_then_high() {
        let mut st = state();
        let (v, pos) = refill(
            &mut st,
            PATTERNS,
            &[(W, 2), (4, 0xa), (4, 0x5), (4, 0x0), (4, 0xf)],
        );
        assert_eq!(v, [0x5a, 0xf0]);
        assert_eq!(pos, 10 + 16, "no one-for-all bit");
    }

    /// A magnitude through the coder, then a sign bit only when it isn't 0.
    #[test]
    fn motion_reads_a_sign_only_for_a_magnitude() {
        let mut st = state();
        let (v, pos) = refill(
            &mut st,
            MOVE_X,
            &[
                (W, 4),
                (1, 0),
                (4, 3),
                (1, 1),
                (4, 0),
                (4, 15),
                (1, 0),
                (4, 7),
                (1, 1),
            ],
        );
        assert_eq!(v, [-3, 0, 15, -7]);
        assert_eq!(pos, 10 + 1 + 5 + 4 + 5 + 5);
        // MOVE_Y uses its own coder
        st.coders[C_MOVE_Y] = Coder::with_map(0, REVERSED);
        let (v, _) = refill(&mut st, MOVE_Y, &[(W, 1), (1, 0), (4, 12), (1, 0)]);
        assert_eq!(v, [3]);
    }

    #[test]
    fn one_motion_for_all_is_raw_with_its_sign() {
        let mut st = state();
        st.coders[C_MOVE_X] = Coder::with_map(0, REVERSED);
        let (v, pos) = refill(&mut st, MOVE_X, &[(W, 6), (1, 1), (4, 9), (1, 1)]);
        assert_eq!(v, [-9; 6]);
        assert_eq!(pos, 16);
        take_all(&mut st, MOVE_X);
        let (v, pos) = refill(&mut st, MOVE_X, &[(W, 2), (1, 1), (4, 0)]);
        assert_eq!(v, [0, 0]);
        assert_eq!(pos, 15, "no sign bit after a zero");
    }

    #[test]
    fn runs_are_symbols_or_one_raw_value() {
        let mut st = state();
        st.coders[C_RUN] = Coder::with_map(0, REVERSED);
        let (v, pos) = refill(&mut st, RUNS, &[(W, 3), (1, 0), (4, 15), (4, 0), (4, 11)]);
        assert_eq!(v, [0, 15, 4]);
        assert_eq!(pos, 10 + 1 + 12);
        take_all(&mut st, RUNS);
        let (v, pos) = refill(&mut st, RUNS, &[(W, 5), (1, 1), (4, 11)]);
        assert_eq!(v, [11; 5]);
        assert_eq!(pos, 15);
    }

    /// An 11-bit first value, then groups of up to 8 deltas behind a 4-bit
    /// width, a sign bit only for a non-zero delta; width 0 repeats.
    #[test]
    fn intra_dc_is_a_delta_chain() {
        let mut st = state();
        let (v, pos) = refill(
            &mut st,
            INTRA_DC,
            &[
                (W, 10),
                (11, 2000),
                (4, 5),
                (5, 3),
                (1, 0),
                (5, 0),
                (5, 31),
                (1, 1),
                (5, 16),
                (1, 0),
                (5, 1),
                (1, 1),
                (5, 0),
                (5, 7),
                (1, 0),
                (5, 7),
                (1, 1),
                (4, 0),
            ],
        );
        assert_eq!(
            v,
            [2000, 2003, 2003, 1972, 1988, 1987, 1987, 1994, 1987, 1987]
        );
        assert_eq!(pos, 10 + 11 + 4 + 46 + 4);
    }

    #[test]
    fn inter_dc_starts_signed_in_10_bits() {
        let mut st = state();
        let (v, pos) = refill(
            &mut st,
            INTER_DC,
            &[(W, 2), (10, 1000), (1, 1), (4, 1), (1, 1), (1, 0)],
        );
        assert_eq!(v, [-1000, -999]);
        assert_eq!(pos, 10 + 11 + 4 + 2);
        take_all(&mut st, INTER_DC);
        let (v, pos) = refill(&mut st, INTER_DC, &[(W, 1), (10, 0)]);
        assert_eq!(v, [0]);
        assert_eq!(pos, 20, "no sign bit after a zero");
    }

    /// One past each end of -32768..32767 is refused; both ends themselves
    /// are fine.
    #[test]
    fn a_dc_leaving_16_bits_is_refused() {
        let e = refill_err(
            &mut state(),
            INTRA_DC,
            &[(W, 2), (11, 2047), (4, 15), (15, 30721), (1, 0)],
        );
        assert_eq!(e.field(), "INTRA_DC bundle");
        assert_eq!(
            e.kind(),
            &Kind::OutOfRange {
                value: 32768,
                min: -32768,
                max: 32767
            }
        );
        let e = refill_err(
            &mut state(),
            INTER_DC,
            &[(W, 2), (10, 1023), (1, 1), (4, 15), (15, 31746), (1, 1)],
        );
        assert_eq!(e.field(), "INTER_DC bundle");
        assert_eq!(
            e.kind(),
            &Kind::OutOfRange {
                value: -32769,
                min: -32768,
                max: 32767
            }
        );
        let (v, _) = refill(
            &mut state(),
            INTRA_DC,
            &[(W, 2), (11, 2047), (4, 15), (15, 30720), (1, 0)],
        );
        assert_eq!(v, [2047, 32767]);
        let (v, _) = refill(
            &mut state(),
            INTER_DC,
            &[(W, 2), (10, 1023), (1, 1), (4, 15), (15, 31745), (1, 1)],
        );
        assert_eq!(v, [-1023, -32768]);
    }

    /// A refill reads a count only from an empty, open bundle; a count of 0
    /// closes it for the rest of the plane.
    #[test]
    fn the_refill_rule() {
        let mut st = state();
        let (v, pos) = refill(&mut st, RUNS, &[(W, 3), (1, 1), (4, 2)]);
        assert_eq!((v.len(), pos), (3, 15));
        let r = BitReader::new(&[], Layer::Video1);
        st.take(RUNS, &r).unwrap();
        st.take(RUNS, &r).unwrap();
        // one left: reads nothing
        let (v, pos) = refill(&mut st, RUNS, &[(W, 9)]);
        assert_eq!((v, pos), (vec![2], 0));
        st.take(RUNS, &r).unwrap();
        // empty: reads a count of 0 and closes
        let (v, pos) = refill(&mut st, RUNS, &[(W, 0)]);
        assert_eq!((v.len(), pos), (0, 10));
        // closed: reads nothing, even with a count waiting
        let (v, pos) = refill(&mut st, RUNS, &[(W, 4), (1, 1), (4, 1)]);
        assert_eq!((v.len(), pos), (0, 0));
        let e = st.take(RUNS, &r).unwrap_err();
        assert_eq!(e.field(), "RUNS bundle");
        assert_eq!(
            e.kind(),
            &Kind::Inconsistent("a block took from an empty or closed bundle")
        );
        // never filled: empty
        let e = state().take(COLOURS, &r).unwrap_err();
        assert_eq!(e.field(), "COLOURS bundle");
    }
}
