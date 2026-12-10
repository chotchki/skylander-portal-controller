//! One plane of a Bink 1 video packet (video1.md, "A plane" and "Blocks"):
//! its 23 coders, its nine bundles refilled at each block row, and the
//! sixteen block codes, written into the frame being decoded from the stream
//! and the previous frame.

use crate::bits::BitReader;
use crate::error::{Error, Kind, Layer};

use super::coder::Coder;
use super::dct;
use super::tables::{INTER_QUANT, INTRA_QUANT, RUN_SCANS, TYPE_REPEAT_LENGTHS};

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
/// never allocates.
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
        for by in 0..g.bh {
            for b in 0..BUNDLES {
                self.refill(r, b, g.widths[b])?;
            }
            let mut bx = 0;
            while bx < g.bw {
                let t = self.take(TYPES, r)?;
                if t == 1 && (by % 2 == 1 || bx % 2 == 1) {
                    // The lower half of a scaled block (or a stray copy at an
                    // odd column): advance past its two columns, nothing else.
                    count!(self, |s| s.scaled_entry_skipped(by % 2 == 0));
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
                        count!(self, |s| s.residue(&res));
                        for (p, v) in tile.iter_mut().zip(res) {
                            *p = (i32::from(*p) + v) as u8;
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
                        dct::dequantise(&mut c, &INTER_QUANT[q]);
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
                bx += if t == 1 { 2 } else { 1 };
            }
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
        count!(self, |s| s.motion_sources += 1);
        if sx < 0 || sx + 8 > gw || sy < 0 || sy + 8 > gh {
            return Err(corrupt(
                "motion source",
                "the source block lies outside the plane's grid",
                r,
            ));
        }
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
        dct::dequantise(&mut c, &INTRA_QUANT[q]);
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
