//! The syntax elements of video2.md sections 8.1, 9 and 15.5, each a function
//! of the reader and what it predicts from. Nothing here reconstructs a pixel.

use super::reader::{Code, Reader};
use super::tables::{CHROMA_CBP_REUSE, MV_CODE};

/// The four macroblock types (section 8.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MbType {
    Intra,
    Skip,
    Motion,
    Residual,
}

/// A row's block-type list as it starts (section 7).
pub const TYPE_LIST: [MbType; 4] = [
    MbType::Motion,
    MbType::Residual,
    MbType::Skip,
    MbType::Intra,
];

/// Section 8.1: `zeros(3)` picks entry 0, 1, 3 or 2 of the row's list; an
/// entry past 0 then swaps one place toward the front.
pub fn block_type(r: &mut Reader<'_>, list: &mut [MbType; 4]) -> MbType {
    let entry = [0, 1, 3, 2][r.zeros(3) as usize];
    let t = list[entry];
    if entry > 0 {
        list.swap(entry - 1, entry);
    }
    t
}

/// Section 9.1, the quantiser delta: a unary count of ZEROS with two
/// extensions, then a sign when not 0.
pub fn dq(r: &mut Reader<'_>) -> i32 {
    let mut n = r.zeros(4) as i32;
    if n == 3 {
        n += i32::from(r.bit());
    } else if n == 4 {
        n += r.bits(5) as i32 + 1;
    }
    if n != 0 && r.bit() {
        n = -n;
    }
    n
}

/// Section 9.2: a luma CBP against its history `prev`. Bits 0-15 say which
/// blocks carry AC, bits 16-31 pick each block's run code table.
pub fn luma_cbp(r: &mut Reader<'_>, prev: u32) -> u32 {
    let mut count = (prev & 0xffff).count_ones();
    let mut flip = 0;
    if count >= 8 {
        count = 16 - count;
        flip = 0xffff;
    }
    let mut p = 0;
    if !r.bit() {
        if count >= 4 {
            p = r.bits(16);
        } else {
            for nibble in 0..4 {
                if !r.bit() {
                    p |= r.bits(4) << (4 * nibble);
                }
            }
        }
    }
    p ^= flip;
    // The codebook bit: g and i always read it (section 9.2, probe V6).
    if r.bit() {
        p |= p << 16;
    }
    p
}

/// Section 9.3: a chroma CBP against its history, reused (codebook bits kept)
/// or coded afresh.
pub fn chroma_cbp(r: &mut Reader<'_>, prev: u32) -> u32 {
    if r.bit() {
        (prev & 0xf_0000) | u32::from(CHROMA_CBP_REUSE[(prev & 0xf) as usize])
    } else {
        let mut p = r.bits(4);
        if r.bit() {
            p |= p << 16;
        }
        p
    }
}

/// Section 9.4, one DC level: up to eleven ones, an ignored bit after the
/// eleventh, magnitude bits past four, the sign last.
pub fn dc_level(r: &mut Reader<'_>) -> i32 {
    let n = r.ones(11);
    if n == 11 {
        r.skip(1);
    }
    let mut v = n as i32;
    if n >= 4 {
        v = (1 << (n - 3)) + r.bits(n - 3) as i32 + 2;
    }
    if v != 0 && r.bit() {
        v = -v;
    }
    v
}

/// Section 9.5, one block's AC levels: `put(scan index, level)` for each, in
/// scan order. Answers the AC count (the levels read).
#[inline]
pub fn ac_block(r: &mut Reader<'_>, runs: &Code, mut put: impl FnMut(usize, i32)) -> u32 {
    let mut i = 1usize;
    let mut free = 0;
    let mut count = 0;
    while i < 64 {
        let run = if free > 0 {
            free -= 1;
            0
        } else {
            match runs.read(r) {
                12 => break,
                11 => r.bits(6) as usize,
                13 => {
                    free = 6;
                    0
                }
                s => s as usize,
            }
        };
        i += run;
        if i >= 64 {
            break;
        }
        let mut m = r.ones(12) as i32 + 1;
        if m >= 4 {
            m = (1 << (m - 3)) + r.bits((m - 3) as u32) as i32 + 2;
        }
        if r.bit() {
            m = -m;
        }
        put(i, m);
        count += 1;
        i += 1;
    }
    count
}

/// Section 9.6, one vector component in half luma pixels: a code from
/// `mv_code`, or its escape (symbol 15) with a unary width and a sign in bit 0.
pub fn mv_component(r: &mut Reader<'_>, code: &Code) -> i32 {
    let s = code.read(r) as usize;
    if s != 15 {
        return i32::from(MV_CODE[s][2]);
    }
    let u = r.zeros(12);
    let t = r.bits(u + 4);
    let mag = (8i32 << u) + (t >> 1) as i32;
    if t & 1 == 1 { mag } else { -mag }
}

/// Section 9.6: a bit for one vector or four, then every x, then every y.
/// Answers how many and the deltas (the unread ones 0).
pub fn vectors(r: &mut Reader<'_>, code: &Code) -> (usize, [[i32; 2]; 4]) {
    let count = if r.bit() { 1 } else { 4 };
    let mut d = [[0; 2]; 4];
    for axis in 0..2 {
        for v in d.iter_mut().take(count) {
            v[axis] = mv_component(r, code);
        }
    }
    (count, d)
}

/// Section 15.5, one edge map over `n` lines: `off[i]` for lines 1 to n - 1
/// (true = the line is NOT filtered). `None` when a run is longer than the
/// lines left (section 17 refuses the frame).
pub fn edge_map(r: &mut Reader<'_>, n: usize, off: &mut [bool]) -> Option<()> {
    off.fill(false);
    if !r.bit() {
        for o in off.iter_mut().take(n).skip(1) {
            *o = r.bit();
        }
        return Some(());
    }
    let mut pos = 1;
    let mut carry: Option<bool> = None;
    while pos < n {
        let left = n - pos;
        let w = if left < 16 { 4 } else { 5 };
        if !r.bit() {
            let cnt = left.min(5);
            off[pos] = match carry {
                Some(v) => v,
                None => r.bit(),
            };
            for o in &mut off[pos + 1..pos + cnt] {
                *o = r.bit();
            }
            pos += cnt;
            carry = None;
        } else {
            let (v, base) = match carry {
                Some(v) => (v, w + 1),
                None => (r.bit(), w + 2),
            };
            let mut longest = false;
            let len = if left <= base {
                left
            } else {
                let c = r.bits(w as u32) as usize;
                longest = c == (1 << w) - 1;
                base + c
            };
            if len > left {
                return None;
            }
            off[pos..pos + len].fill(v);
            pos += len;
            carry = (pos < n && !longest).then_some(!v);
        }
    }
    Some(())
}
