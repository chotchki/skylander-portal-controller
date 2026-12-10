//! The coefficient coder, the residue coder, dequantisation and the integer
//! inverse DCT (video1.md, "The coefficient coder" to "The residue coder").

use crate::bits::BitReader;
use crate::error::Error;

use super::tables::COEF_SCAN;

// Work list entry kinds (video1.md, The coefficient coder). DEAD marks an
// entry removed from the list: walking past it is the same as the entries
// after it moving up one place.
const DEAD: u8 = 0;
const SPAN20: u8 = 1;
const SPAN16: u8 = 2;
const QUAD: u8 = 3;
const ONE: u8 = 4;

/// Slots in the work list's array. The live list starts at `lo` and ends at
/// `hi`; an insertion at the front takes `lo - 1`. Each scan position is
/// deferred as a ONE at most once (64 of them, the residue's quad at 0
/// included), so `lo` never goes below 0 from [`FRONT`]; at most three
/// SPAN16 splits append 9 entries after the 6 or 4 first ones.
const SLOTS: usize = 128;
const FRONT: usize = 64;

/// The work list of scan position sets, as one array with a moving front.
struct WorkList {
    kind: [u8; SLOTS],
    at: [u8; SLOTS],
    lo: usize,
    hi: usize,
}

impl WorkList {
    fn new(first: &[(u8, u8)]) -> Self {
        let mut w = WorkList {
            kind: [DEAD; SLOTS],
            at: [0; SLOTS],
            lo: FRONT,
            hi: FRONT,
        };
        for &(kind, k) in first {
            w.push_back(kind, k);
        }
        w
    }

    fn push_back(&mut self, kind: u8, k: u8) {
        self.kind[self.hi] = kind;
        self.at[self.hi] = k;
        self.hi += 1;
    }

    fn push_front(&mut self, kind: u8, k: u8) {
        self.lo -= 1;
        self.kind[self.lo] = kind;
        self.at[self.lo] = k;
    }
}

/// One block's AC coefficients (video1.md, The coefficient coder): fills
/// `c[1..64]` at natural positions; `c[0]` is the DC and stays as it is.
pub fn coefficients(r: &mut BitReader, c: &mut [i32; 64]) -> Result<(), Error> {
    let mut list = WorkList::new(&[
        (SPAN20, 4),
        (SPAN20, 24),
        (SPAN20, 44),
        (ONE, 1),
        (ONE, 2),
        (ONE, 3),
    ]);
    let levels = r.bits(4)?;
    for b in (0..levels).rev() {
        walk(&mut list, r, &mut |r: &mut BitReader, k: usize| {
            c[COEF_SCAN[k] as usize] = value(r, b)?;
            Ok(false)
        })?;
    }
    Ok(())
}

/// `value(b)`: a magnitude in `[2^b, 2^(b+1))` with its top bit implied,
/// then a sign bit, 1 negative.
#[inline]
fn value(r: &mut BitReader, b: u32) -> Result<i32, Error> {
    let m = if b == 0 {
        1
    } else {
        r.bits(b)? as i32 + (1 << b)
    };
    Ok(if r.bit()? { -m } else { m })
}

/// One level's walk of `list`, from the front as it stood when the level
/// began to the end, entries appended during the walk included; entries put
/// in front during it wait for the next level. `give(r, k)` gives scan
/// position `k` its value and answers whether the block ends there (the
/// residue's budget); the walk then stops reading at once.
fn walk(
    list: &mut WorkList,
    r: &mut BitReader,
    give: &mut dyn FnMut(&mut BitReader, usize) -> Result<bool, Error>,
) -> Result<bool, Error> {
    let mut i = list.lo;
    while i < list.hi {
        let kind = list.kind[i];
        if kind == DEAD || !r.bit()? {
            // not yet significant: left for a lower level
            i += 1;
            continue;
        }
        let k = list.at[i];
        match kind {
            SPAN20 => {
                // codes its first four at once, then is tested again at
                // once as a SPAN16 for the rest
                list.kind[i] = SPAN16;
                list.at[i] = k + 4;
                if quad(list, r, k, give)? {
                    return Ok(true);
                }
            }
            SPAN16 => {
                // four quads: the first in its place, tested again at once,
                // three at the end of the list
                list.kind[i] = QUAD;
                for d in [4, 8, 12] {
                    list.push_back(QUAD, k + d);
                }
            }
            QUAD => {
                list.kind[i] = DEAD;
                i += 1;
                if quad(list, r, k, give)? {
                    return Ok(true);
                }
            }
            _ => {
                list.kind[i] = DEAD;
                i += 1;
                if give(r, usize::from(k))? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

/// `quad(k)`: scan positions `k..k+3` in order; a 1 bit defers one as a ONE
/// at the front of the list, a 0 gives it its value now (the inverse of the
/// list's own test bit).
fn quad(
    list: &mut WorkList,
    r: &mut BitReader,
    k: u8,
    give: &mut dyn FnMut(&mut BitReader, usize) -> Result<bool, Error>,
) -> Result<bool, Error> {
    for j in 0..4 {
        if r.bit()? {
            list.push_front(ONE, k + j);
        } else if give(r, usize::from(k + j))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Type 4's correction (video1.md, The residue coder): 64 signed values at
/// natural positions, coded as bit planes from a starting mask down to 1,
/// refining values already started, stopping after `budget + 1` updates.
pub fn residue(r: &mut BitReader, budget: u32) -> Result<[i32; 64], Error> {
    let mut res = [0i32; 64];
    let mut started = [0u8; 64];
    let mut n_started = 0;
    let mut budget = budget as i32;
    let mut list = WorkList::new(&[(SPAN20, 4), (SPAN20, 24), (SPAN20, 44), (QUAD, 0)]);
    let mut mask = 1i32 << r.bits(3)?;
    loop {
        // refinement first, of the positions started at a higher mask
        for &p in &started[..n_started] {
            if r.bit()? {
                let v = &mut res[p as usize];
                *v = if *v < 0 { *v - mask } else { *v + mask };
                budget -= 1;
                if budget < 0 {
                    return Ok(res);
                }
            }
        }
        let stop = walk(&mut list, r, &mut |r: &mut BitReader, k: usize| {
            let p = COEF_SCAN[k];
            started[n_started] = p;
            n_started += 1;
            res[p as usize] = if r.bit()? { -mask } else { mask };
            budget -= 1;
            Ok(budget < 0)
        })?;
        if stop || mask == 1 {
            return Ok(res);
        }
        mask >>= 1;
    }
}

/// Dequantisation (video1.md): every coefficient times its quantiser entry,
/// the table indexed by SCAN position, the product wrapped to 32 bits and
/// shifted right by 11.
#[inline]
pub fn dequantise(c: &mut [i32; 64], q: &[u32; 64]) {
    for (k, &m) in q.iter().enumerate() {
        let p = COEF_SCAN[k] as usize;
        // Same low 32 bits as the page's unsigned multiply, read as signed.
        c[p] = c[p].wrapping_mul(m as i32) >> 11;
    }
}

/// `M(a, v)`: a multiply by a constant in 2^11 fixed point, wrapping at 32
/// bits before the shift as the page's arithmetic does.
#[inline(always)]
fn mul(a: i32, v: i32) -> i32 {
    a.wrapping_mul(v) >> 11
}

/// The page's 1-D transform of `x0..x7`, all arithmetic wrapping at 32 bits.
#[inline(always)]
fn transform(x: [i32; 8]) -> [i32; 8] {
    let e0 = x[0].wrapping_add(x[4]);
    let e1 = x[0].wrapping_sub(x[4]);
    let e2 = x[2].wrapping_add(x[6]);
    let e3 = mul(2896, x[2].wrapping_sub(x[6]));
    let o0 = x[5].wrapping_add(x[3]);
    let o1 = x[5].wrapping_sub(x[3]);
    let o2 = x[1].wrapping_add(x[7]);
    let o3 = x[1].wrapping_sub(x[7]);
    let f0 = o0.wrapping_add(o2);
    let f1 = mul(3784, o1.wrapping_add(o3));
    let f2 = mul(-5352, o1).wrapping_sub(f0).wrapping_add(f1);
    let f3 = mul(2896, o2.wrapping_sub(o0)).wrapping_sub(f2);
    let f4 = mul(2217, o3).wrapping_add(f3).wrapping_sub(f1);
    let a = e0.wrapping_add(e2);
    let b = e1.wrapping_add(e3).wrapping_sub(e2);
    let c = e1.wrapping_sub(e3).wrapping_add(e2);
    let d = e0.wrapping_sub(e2);
    [
        a.wrapping_add(f0),
        b.wrapping_add(f2),
        c.wrapping_add(f3),
        d.wrapping_sub(f4),
        d.wrapping_add(f4),
        c.wrapping_sub(f3),
        b.wrapping_sub(f2),
        a.wrapping_sub(f0),
    ]
}

/// The inverse DCT (video1.md): each column through the 1-D transform,
/// unrounded, then each row, each output rounded as `(y + 127) >> 8`. The
/// answer is that rounded value at natural positions; the put and add rules
/// take it mod 256.
pub fn idct(c: &[i32; 64]) -> [i32; 64] {
    let mut t = [0i32; 64];
    for col in 0..8 {
        let x = std::array::from_fn(|r| c[8 * r + col]);
        // A column whose x1..x7 are zero gives x0 everywhere, the same as the
        // full transform (video1.md), so it is skipped as a shortcut.
        let y = if x[1..].iter().all(|&v| v == 0) {
            [x[0]; 8]
        } else {
            transform(x)
        };
        for r in 0..8 {
            t[8 * r + col] = y[r];
        }
    }
    let mut out = [0i32; 64];
    for row in 0..8 {
        let x: [i32; 8] = t[8 * row..8 * row + 8].try_into().expect("8");
        let y = transform(x);
        for col in 0..8 {
            out[8 * row + col] = y[col].wrapping_add(127) >> 8;
        }
    }
    out
}
