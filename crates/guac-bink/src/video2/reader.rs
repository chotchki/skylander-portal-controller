//! The bit reader of video2.md section 5, shaped for the macroblock loop.
//!
//! Bits come least significant first: bit `k` of the packet is bit `k mod 8` of
//! byte `k div 8`. Reads past the packet's end give zeros and keep counting, so
//! every element reader stays a bounded loop; the decoder checks
//! [`Reader::past_end`] after the edge maps and after every macroblock and
//! refuses the frame there (section 5: a frame whose macroblocks read past the
//! packet's last bit is refused). Every loop reading bits is bounded by the
//! syntax itself (at most 64 coefficients, unary codes capped at 12), so the
//! zeros can't spin.

/// A prefix code table (section 5, `code(T)`): a lookup over the next
/// `width` bits giving each symbol and its length.
#[derive(Debug, Clone)]
pub(crate) struct Code {
    /// `(symbol, length)` for every `width`-bit window.
    table: Vec<(u8, u8)>,
    width: u32,
}

impl Code {
    /// From `(length, value)` rows, symbol = row, the first bit read in bit 0
    /// of the value (video2.tables' layout).
    ///
    /// # Panics
    /// When the rows don't make a complete prefix code: the tables are the
    /// page's constants, checked by test, so this is a build-time bug.
    pub(crate) fn new(rows: &[(u32, u32)]) -> Code {
        let width = rows.iter().map(|r| r.0).max().unwrap_or(1);
        let mut table = vec![(u8::MAX, 0u8); 1 << width];
        for (sym, &(len, val)) in rows.iter().enumerate() {
            for high in 0..1u32 << (width - len) {
                let idx = (val | (high << len)) as usize;
                assert_eq!(table[idx].0, u8::MAX, "codes overlap at {idx}");
                table[idx] = (sym as u8, len as u8);
            }
        }
        assert!(
            table.iter().all(|e| e.0 != u8::MAX),
            "an incomplete prefix code"
        );
        Code { table, width }
    }

    #[inline]
    pub(crate) fn read(&self, r: &mut Reader<'_>) -> u32 {
        let (sym, len) = self.table[(r.peek() & ((1 << self.width) - 1)) as usize];
        r.pos += u64::from(len);
        u32::from(sym)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pos: u64,
}

impl<'a> Reader<'a> {
    /// A reader over the whole packet, starting `pos` bits in.
    pub(crate) fn new(data: &'a [u8], pos: u64) -> Self {
        Reader { data, pos }
    }

    pub(crate) fn pos(&self) -> u64 {
        self.pos
    }

    pub(crate) fn len_bits(&self) -> u64 {
        self.data.len() as u64 * 8
    }

    /// Whether more bits were read than the packet has.
    pub(crate) fn past_end(&self) -> bool {
        self.pos > self.len_bits()
    }

    /// The next 57 bits or more, the first in bit 0; zeros past the end.
    #[inline]
    pub(crate) fn peek(&self) -> u64 {
        let byte = (self.pos >> 3) as usize;
        let shift = (self.pos & 7) as u32;
        let word = match self.data.get(byte..byte + 8) {
            Some(s) => {
                let mut b = [0u8; 8];
                b.copy_from_slice(s);
                u64::from_le_bytes(b)
            }
            None => {
                let mut b = [0u8; 8];
                if let Some(tail) = self.data.get(byte..) {
                    b[..tail.len()].copy_from_slice(tail);
                }
                u64::from_le_bytes(b)
            }
        };
        word >> shift
    }

    /// `bits(n)` for n up to 32: the first bit read is bit 0 of the answer.
    #[inline]
    pub(crate) fn bits(&mut self, n: u32) -> u32 {
        debug_assert!(n <= 32);
        if n == 0 {
            return 0;
        }
        let v = (self.peek() & ((1u64 << n) - 1)) as u32;
        self.pos += u64::from(n);
        v
    }

    #[inline]
    pub(crate) fn bit(&mut self) -> bool {
        self.bits(1) == 1
    }

    pub(crate) fn skip(&mut self, n: u32) {
        self.pos += u64::from(n);
    }

    /// Up to the next multiple of 32 bits from the packet's start, or no move
    /// on one.
    pub(crate) fn align32(&mut self) {
        self.pos = self.pos.div_ceil(32) * 32;
    }

    /// `ones(max)`: 1 bits counted up to a 0, which is consumed; `max` ones
    /// stop it with nothing more consumed.
    #[inline]
    pub(crate) fn ones(&mut self, max: u32) -> u32 {
        let run = (!self.peek()).trailing_zeros();
        if run >= max {
            self.pos += u64::from(max);
            max
        } else {
            self.pos += u64::from(run) + 1;
            run
        }
    }

    /// `zeros(max)`: [`ones`](Self::ones) with 0 and 1 swapped.
    #[inline]
    pub(crate) fn zeros(&mut self, max: u32) -> u32 {
        let run = self.peek().trailing_zeros();
        if run >= max {
            self.pos += u64::from(max);
            max
        } else {
            self.pos += u64::from(run) + 1;
            run
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bits::BitWriter;

    #[test]
    fn bits_come_lsb_first_and_zeros_follow_the_end() {
        let mut r = Reader::new(&[0b1011_0110, 0x01], 0);
        assert_eq!(r.bits(1), 0);
        assert_eq!(r.bits(3), 0b011);
        assert_eq!(r.bits(5), 0b1_1011);
        assert!(!r.past_end());
        assert_eq!(r.bits(7), 0);
        assert_eq!(r.pos(), 16);
        assert!(!r.past_end(), "exactly the packet is not past it");
        assert_eq!(r.bits(32), 0);
        assert!(r.past_end());
    }

    #[test]
    fn unary_counts_stop_at_their_limit_without_the_terminator() {
        let mut w = BitWriter::new();
        // ones(11) over 3 ones then a 0; then 11 ones then a 1 (not consumed).
        w.put(4, 0b0111);
        w.put(12, 0xfff);
        // zeros(4): two zeros then a 1; then four zeros then a 0.
        w.put(3, 0b100);
        w.put(5, 0);
        let bytes = w.finish_words();
        let mut r = Reader::new(&bytes, 0);
        assert_eq!(r.ones(11), 3);
        assert_eq!(r.pos(), 4);
        assert_eq!(r.ones(11), 11);
        assert_eq!(r.pos(), 15, "the limit consumes no terminator");
        assert!(r.bit());
        assert_eq!(r.zeros(4), 2);
        assert_eq!(r.pos(), 19);
        assert_eq!(r.zeros(4), 4);
        assert_eq!(r.pos(), 23);
    }

    #[test]
    fn align32_counts_from_the_packet_start() {
        let bytes = [0u8; 16];
        let mut r = Reader::new(&bytes, 64);
        r.align32();
        assert_eq!(r.pos(), 64, "on a boundary it stays");
        r.skip(1);
        r.align32();
        assert_eq!(r.pos(), 96);
    }

    #[test]
    fn a_code_reads_the_symbol_whose_bits_come_first() {
        // symbols: 0 = "1", 1 = "01", 2 = "00" (first-read bit in bit 0).
        let code = Code::new(&[(1, 1), (2, 2), (2, 0)]);
        let mut w = BitWriter::new();
        w.put(2, 0); // symbol 2
        w.put(1, 1); // symbol 0
        w.put(2, 2); // symbol 1
        let bytes = w.finish_words();
        let mut r = Reader::new(&bytes, 0);
        assert_eq!(code.read(&mut r), 2);
        assert_eq!(code.read(&mut r), 0);
        assert_eq!(code.read(&mut r), 1);
        assert_eq!(r.pos(), 5);
    }

    #[test]
    #[should_panic(expected = "incomplete")]
    fn an_incomplete_code_is_a_bug() {
        Code::new(&[(1, 1), (2, 2)]);
    }
}
