//! Prefix codes and symbol maps (video1.md, "Prefix codes and symbol maps"):
//! every Huffman-coded value is a leaf of one of 16 fixed code tables, looked
//! up through a 16-entry map the plane header carries.

use crate::bits::BitReader;
use crate::error::Error;

use super::tables::{TREE_CODES, TREE_LENGTHS};

/// The longest codeword, in bits (video1.md: lengths 1 to 7).
const PEEK: u32 = 7;

/// For each code table, each 7-bit window to `leaf | length << 4`: a leaf
/// matches when its codeword equals the window's low `length` bits, codeword
/// bit 0 being the first bit read (video1.md, The 16 code tables). The tables
/// are complete and prefix-free (tested in `tables.rs`), so every window has
/// exactly one leaf.
const LOOKUP: [[u8; 128]; 16] = build_lookup();

const fn build_lookup() -> [[u8; 128]; 16] {
    let mut out = [[0u8; 128]; 16];
    let mut t = 0;
    while t < 16 {
        let mut leaf = 0;
        while leaf < 16 {
            let len = TREE_LENGTHS[t][leaf] as usize;
            let code = TREE_CODES[t][leaf] as usize;
            let mut high = 0;
            while high < 1 << (PEEK as usize - len) {
                out[t][code | high << len] = leaf as u8 | (len as u8) << 4;
                high += 1;
            }
            leaf += 1;
        }
        t += 1;
    }
    out
}

/// How a coder's map was coded, for the counts a disc walk reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapKind {
    /// Code table 0: the map is 0..15 and nothing more is read.
    Table0,
    /// An explicit head of this many values.
    Head(u8),
    /// This many interleave passes.
    Passes(u8),
}

/// A code table and the map from its leaves to values (video1.md, `sym`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coder {
    table: u8,
    map: [u8; 16],
}

impl Default for Coder {
    fn default() -> Self {
        Coder {
            table: 0,
            map: IDENTITY,
        }
    }
}

const IDENTITY: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

impl Coder {
    /// A coder with a given table and map, for tests that need one without
    /// reading it.
    #[cfg(test)]
    pub fn with_map(table: u8, map: [u8; 16]) -> Coder {
        Coder { table, map }
    }

    #[cfg(test)]
    pub fn table(&self) -> u8 {
        self.table
    }

    #[cfg(test)]
    pub fn map(&self) -> &[u8; 16] {
        &self.map
    }

    /// `read_coder()`: a 4-bit table number, then for tables 1 to 15 a bit
    /// choosing an explicit head (1) or interleave passes (0).
    pub fn read(r: &mut BitReader) -> Result<(Coder, MapKind), Error> {
        let table = r.bits(4)? as u8;
        let mut map = IDENTITY;
        if table == 0 {
            // Reads nothing more, not even the head/interleave bit.
            return Ok((Coder { table, map }, MapKind::Table0));
        }
        if r.bit()? {
            let n = r.bits(3)? as usize + 1;
            let mut used = [false; 16];
            let mut len = 0;
            for _ in 0..n {
                let v = r.bits(4)? as u8;
                // Values may repeat in a hostile stream: the map is still the
                // head, then the values it lacks in ascending order, cut at 16.
                map[len] = v;
                len += 1;
                used[v as usize] = true;
            }
            for v in 0..16u8 {
                if len == 16 {
                    break;
                }
                if !used[v as usize] {
                    map[len] = v;
                    len += 1;
                }
            }
            Ok((Coder { table, map }, MapKind::Head(n as u8)))
        } else {
            let passes = r.bits(2)? + 1;
            let mut w = 1;
            for _ in 0..passes {
                // Every group merges from the map as it stood when the pass
                // began; groups are disjoint, so merging in place is the same.
                let mut s = 0;
                while s < 16 {
                    let merged = interleave(r, &map[s..s + w], &map[s + w..s + 2 * w])?;
                    map[s..s + 2 * w].copy_from_slice(&merged[..2 * w]);
                    s += 2 * w;
                }
                w *= 2;
            }
            Ok((Coder { table, map }, MapKind::Passes(passes as u8)))
        }
    }

    /// `sym(coder)`: one leaf through the coder's table, as its mapped value.
    #[inline]
    pub fn sym(&self, r: &mut BitReader) -> Result<u8, Error> {
        // A peek past the packet's end reads zeros; only the matched length
        // is consumed, and consuming past the end is the error.
        let e = LOOKUP[self.table as usize][r.peek(PEEK)? as usize];
        r.skip(u64::from(e >> 4))?;
        Ok(self.map[(e & 15) as usize])
    }
}

/// `interleave(A, B)`: one bit an output entry while both have entries left,
/// 0 taking from `a` and 1 from `b`, then whichever is left in order.
fn interleave(r: &mut BitReader, a: &[u8], b: &[u8]) -> Result<[u8; 16], Error> {
    let mut out = [0u8; 16];
    let (mut i, mut j, mut n) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        if r.bit()? {
            out[n] = b[j];
            j += 1;
        } else {
            out[n] = a[i];
            i += 1;
        }
        n += 1;
    }
    for &v in a[i..].iter().chain(&b[j..]) {
        out[n] = v;
        n += 1;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bits::BitWriter;
    use crate::error::{Kind, Layer};

    fn reader(bytes: &[u8]) -> BitReader<'_> {
        BitReader::new(bytes, Layer::Video1)
    }

    fn bits(list: &[(u32, u32)]) -> Vec<u8> {
        let mut w = BitWriter::new();
        for &(n, v) in list {
            w.put(n, v);
        }
        w.finish()
    }

    #[test]
    fn table_0_reads_nothing_more_and_maps_each_leaf_to_itself() {
        // table 0, then a nibble that would be a head bit and a count
        let b = bits(&[(4, 0), (4, 0b1111)]);
        let mut r = reader(&b);
        let (c, kind) = Coder::read(&mut r).unwrap();
        assert_eq!(kind, MapKind::Table0);
        assert_eq!(r.position(), 4, "nothing past the table number");
        assert_eq!(c.map(), &IDENTITY);
        // and the nibble is a raw 4-bit symbol
        assert_eq!(c.sym(&mut r).unwrap(), 15);
        assert_eq!(r.position(), 8);
    }

    #[test]
    fn an_explicit_head_then_the_missing_values_ascending() {
        // table 3, head bit 1, n = 3 (bits 2), head 9 2 15
        let b = bits(&[(4, 3), (1, 1), (3, 2), (4, 9), (4, 2), (4, 15)]);
        let mut r = reader(&b);
        let (c, kind) = Coder::read(&mut r).unwrap();
        assert_eq!(kind, MapKind::Head(3));
        assert_eq!(c.table(), 3);
        assert_eq!(
            c.map(),
            &[9, 2, 15, 0, 1, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14]
        );
        assert_eq!(r.position(), 4 + 1 + 3 + 12);
    }

    #[test]
    fn a_head_of_eight_with_repeats_is_cut_at_sixteen() {
        // head 5 5 5 5 5 5 5 1: distinct 5 and 1, then the other 14, cut at 16
        let mut list = vec![(4, 1), (1, 1), (3, 7)];
        list.extend([5, 5, 5, 5, 5, 5, 5, 1].map(|v| (4, v)));
        let b = bits(&list);
        let mut r = reader(&b);
        let (c, kind) = Coder::read(&mut r).unwrap();
        assert_eq!(kind, MapKind::Head(8));
        assert_eq!(c.map(), &[5, 5, 5, 5, 5, 5, 5, 1, 0, 2, 3, 4, 6, 7, 8, 9]);
    }

    /// One pass merges pairs: bits 1 swap a pair, 0 keep it (one bit a pair,
    /// since after the first pick one side is empty).
    #[test]
    fn one_interleave_pass_swaps_the_pairs_whose_bit_is_set() {
        let mut list = vec![(4, 7), (1, 0), (2, 0)];
        // pairs (0,1) (2,3) ... (14,15): swap the 2nd and the 8th
        for p in 0..8 {
            list.push((1, u32::from(p == 1 || p == 7)));
        }
        let b = bits(&list);
        let mut r = reader(&b);
        let (c, kind) = Coder::read(&mut r).unwrap();
        assert_eq!(kind, MapKind::Passes(1));
        assert_eq!(
            c.map(),
            &[0, 1, 3, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15, 14]
        );
        assert_eq!(r.position(), 4 + 1 + 2 + 8);
    }

    /// Two passes, worked by hand from the page's pseudocode. Pass 0 (w = 1)
    /// swaps pair 0 only: [1 0 2 3 4 ...]. Pass 1 (w = 2) merges [1 0] with
    /// [2 3] by bits 1 0 1 (B, A, B; A has 0 left): 2 1 3 0. The other three
    /// quads merge with bits 0 0 (A, A, then B whole): unchanged.
    #[test]
    fn two_interleave_passes_merge_from_the_map_as_the_pass_began() {
        let mut list = vec![(4, 2), (1, 0), (2, 1)];
        list.push((1, 1));
        for _ in 1..8 {
            list.push((1, 0));
        }
        list.extend([(1, 1), (1, 0), (1, 1)]);
        for _ in 0..3 {
            list.extend([(1, 0), (1, 0)]);
        }
        let b = bits(&list);
        let mut r = reader(&b);
        let (c, kind) = Coder::read(&mut r).unwrap();
        assert_eq!(kind, MapKind::Passes(2));
        assert_eq!(
            c.map(),
            &[2, 1, 3, 0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
        );
        assert_eq!(r.position(), 7 + 8 + 3 + 6);
    }

    /// Four passes, every bit 1: each merge takes all of B, then A follows
    /// without a bit. Worked by hand: pass 0 gives 1 0 3 2 5 4 ...; pass 1
    /// 3 2 1 0 7 6 5 4 ...; pass 2 7 6 5 4 3 2 1 0 15 ... 8; pass 3 15 14 ...
    /// 0. Bits read: 8 + 4*2 + 2*4 + 8 = 32.
    #[test]
    fn four_interleave_passes_with_every_bit_set_reverse_the_map() {
        let mut list = vec![(4, 15), (1, 0), (2, 3)];
        for _ in 0..32 {
            list.push((1, 1));
        }
        list.push((4, 0b1010));
        let b = bits(&list);
        let mut r = reader(&b);
        let (c, kind) = Coder::read(&mut r).unwrap();
        assert_eq!(kind, MapKind::Passes(4));
        assert_eq!(
            c.map(),
            &[15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0]
        );
        assert_eq!(
            r.position(),
            7 + 32,
            "one bit an entry while both sides last"
        );
    }

    /// Three passes, all bits 0, read 8 + 8 + 8 bits and leave the map as it
    /// was: A always empties first.
    #[test]
    fn three_passes_of_zero_bits_keep_the_order() {
        let mut list = vec![(4, 5), (1, 0), (2, 2)];
        for _ in 0..24 {
            list.push((1, 0));
        }
        list.push((1, 1));
        let b = bits(&list);
        let mut r = reader(&b);
        let (c, kind) = Coder::read(&mut r).unwrap();
        assert_eq!(kind, MapKind::Passes(3));
        assert_eq!(c.map(), &IDENTITY);
        assert_eq!(r.position(), 7 + 24);
    }

    /// Every leaf of every table decodes from its codeword, followed by
    /// arbitrary bits, consuming exactly its length.
    #[test]
    fn every_leaf_of_every_table_decodes_from_its_codeword() {
        for t in 0..16u8 {
            for leaf in 0..16usize {
                let len = u32::from(TREE_LENGTHS[t as usize][leaf]);
                let code = u32::from(TREE_CODES[t as usize][leaf]);
                for tail in [0u32, 0x7f] {
                    let b = bits(&[(len, code), (7, tail)]);
                    let mut r = reader(&b);
                    let mut map = IDENTITY;
                    map.reverse();
                    let c = Coder { table: t, map };
                    assert_eq!(
                        c.sym(&mut r).unwrap(),
                        15 - leaf as u8,
                        "table {t} leaf {leaf}"
                    );
                    assert_eq!(r.position(), u64::from(len), "table {t} leaf {leaf}");
                }
            }
        }
    }

    /// Table 7's shortest code, by hand: leaf 0 is the one-bit code 0, leaf 1
    /// is 3 bits `1 0 0` read first-bit-low (value 1), leaf 15 the 6-bit 63.
    #[test]
    fn table_7_by_hand() {
        let c = Coder {
            table: 7,
            map: IDENTITY,
        };
        let b = bits(&[(1, 0), (3, 1), (6, 63), (2, 0)]);
        let mut r = reader(&b);
        assert_eq!(c.sym(&mut r).unwrap(), 0);
        assert_eq!(c.sym(&mut r).unwrap(), 1);
        assert_eq!(c.sym(&mut r).unwrap(), 15);
        assert_eq!(r.position(), 10);
    }

    /// Near the packet's end a peek looks past it; only consuming past it fails.
    #[test]
    fn a_short_code_at_the_very_end_decodes_and_a_cut_one_fails() {
        let c = Coder {
            table: 7,
            map: IDENTITY,
        };
        // 7 bits of padding, then leaf 0 (one bit, 0) as the byte's last bit
        let b = [0x7f];
        let mut r = reader(&b);
        r.skip(7).unwrap();
        assert_eq!(c.sym(&mut r).unwrap(), 0);
        // the window reads 1 then zeros past the end: leaf 1's 3-bit code,
        // with 1 bit left
        let b = [0xff];
        let mut r = reader(&b);
        r.skip(7).unwrap();
        let e = c.sym(&mut r).unwrap_err();
        assert_eq!(e.kind(), &Kind::Truncated);
    }
}
