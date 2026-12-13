//! The bit reader of docs/native/bink/video1.md, "Reading bits": bit `k` of a
//! packet is bit `k mod 8` (from the least significant) of byte `k div 8`, and
//! `bits(n)` returns the next `n` bits with the first one read as the result's
//! least significant bit. Reading past the packet's end is an error, never
//! zeros (the page: it is corruption).
//!
//! The page reads at most 15 bits at once; this reader takes up to 32, which
//! costs nothing and leaves room for the other pages. Alignment between planes
//! is the decoder's to ask for ([`BitReader::align_to`]); the reader never aligns
//! by itself.

use crate::error::{Error, Kind, Layer};

/// The widest read: the answer is a `u32`.
pub const MAX_READ: u32 = 32;

#[derive(Debug, Clone)]
pub struct BitReader<'a> {
    data: &'a [u8],
    /// Bits consumed from the start of `data`.
    pos: u64,
    layer: Layer,
}

impl<'a> BitReader<'a> {
    /// A reader over one packet; its errors name `layer`.
    pub fn new(data: &'a [u8], layer: Layer) -> Self {
        BitReader {
            data,
            pos: 0,
            layer,
        }
    }

    pub fn position(&self) -> u64 {
        self.pos
    }

    /// Bits left before the packet's end.
    pub fn bits_left(&self) -> u64 {
        self.len_bits() - self.pos
    }

    fn len_bits(&self) -> u64 {
        self.data.len() as u64 * 8
    }

    fn truncated(&self) -> Error {
        Error::new(self.layer, "bitstream", Kind::Truncated).at_bit(self.pos)
    }

    fn too_wide(&self, n: u32) -> Error {
        Error::new(
            self.layer,
            "bit count",
            Kind::OutOfRange {
                value: i64::from(n),
                min: 0,
                max: i64::from(MAX_READ),
            },
        )
        .at_bit(self.pos)
    }

    /// The `n` bits at the position, zero past the packet's end, without
    /// checking either.
    fn window(&self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        // n <= 32 and the shift <= 7, so 5 bytes always hold the window.
        let byte = (self.pos / 8) as usize;
        let shift = (self.pos % 8) as u32;
        // A fixed 8-byte copy while 8 bytes remain: no run-time length, so no
        // memcpy call on that path (AW.260). The packet's last 7 bytes take
        // `tail`'s padded copy, whose run-time length still calls memcpy.
        let word = match self.data.get(byte..).and_then(<[u8]>::first_chunk::<8>) {
            Some(w) => *w,
            None => self.tail(byte),
        };
        let v = u64::from_le_bytes(word) >> shift;
        (v & ((1u64 << n) - 1)) as u32
    }

    /// The bytes from `byte` on, fewer than 8, zero-padded to 8.
    #[cold]
    fn tail(&self, byte: usize) -> [u8; 8] {
        let mut word = [0u8; 8];
        if byte < self.data.len() {
            let take = (self.data.len() - byte).min(8);
            word[..take].copy_from_slice(&self.data[byte..byte + take]);
        }
        word
    }

    /// [`window`](Self::window) as it read before AW.260, every read through
    /// a padded copy: the oracle the fixed read is held to.
    #[cfg(test)]
    fn window_padded(&self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let byte = (self.pos / 8) as usize;
        let shift = (self.pos % 8) as u32;
        let mut word = [0u8; 8];
        if byte < self.data.len() {
            let take = (self.data.len() - byte).min(8);
            word[..take].copy_from_slice(&self.data[byte..byte + take]);
        }
        let v = u64::from_le_bytes(word) >> shift;
        (v & ((1u64 << n) - 1)) as u32
    }

    /// The next `n` bits (0 to 32), the first one read as bit 0 of the answer.
    pub fn bits(&mut self, n: u32) -> Result<u32, Error> {
        if n > MAX_READ {
            return Err(self.too_wide(n));
        }
        if u64::from(n) > self.bits_left() {
            return Err(self.truncated());
        }
        let v = self.window(n);
        self.pos += u64::from(n);
        Ok(v)
    }

    pub fn bit(&mut self) -> Result<bool, Error> {
        Ok(self.bits(1)? == 1)
    }

    /// The next `n` bits without consuming them, zero past the packet's end so
    /// a prefix-code lookup can look further than the code it finds. Consuming
    /// past the end is still the error ([`bits`](Self::bits), [`skip`](Self::skip)).
    pub fn peek(&self, n: u32) -> Result<u32, Error> {
        if n > MAX_READ {
            return Err(self.too_wide(n));
        }
        Ok(self.window(n))
    }

    /// Consumes `n` bits; past the end it errs and stays put.
    pub fn skip(&mut self, n: u64) -> Result<(), Error> {
        if n > self.bits_left() {
            return Err(self.truncated());
        }
        self.pos += n;
        Ok(())
    }

    /// Moves to the next multiple of `step` bits from the packet's start, or
    /// stays where it is on one. A `step` of 0 is taken as 1.
    pub fn align_to(&mut self, step: u64) -> Result<(), Error> {
        let step = step.max(1);
        let rem = self.pos % step;
        if rem == 0 {
            return Ok(());
        }
        self.skip(step - rem)
    }
}

/// Writes bits in the reader's order, for tests that build packets in code.
#[cfg(any(test, feature = "test-fixtures"))]
#[derive(Debug, Clone, Default)]
pub struct BitWriter {
    bytes: Vec<u8>,
    /// In bits; the last byte may be partly written.
    len: u64,
}

#[cfg(any(test, feature = "test-fixtures"))]
impl BitWriter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len_bits(&self) -> u64 {
        self.len
    }

    /// Writes the low `n` bits of `value` (n up to 32), bit 0 first.
    ///
    /// # Panics
    /// On `n` over 32 or a `value` with bits set at or above `n`: a test that
    /// does either has a bug, and silently masking would hide it.
    pub fn put(&mut self, n: u32, value: u32) {
        assert!(n <= MAX_READ, "BitWriter::put of {n} bits");
        assert!(
            n == 32 || value >> n == 0,
            "BitWriter::put: {value:#x} does not fit in {n} bits"
        );
        for i in 0..n {
            self.put_bit((value >> i) & 1 == 1);
        }
    }

    pub fn put_bit(&mut self, bit: bool) {
        let byte = (self.len / 8) as usize;
        if byte == self.bytes.len() {
            self.bytes.push(0);
        }
        if bit {
            self.bytes[byte] |= 1 << (self.len % 8);
        }
        self.len += 1;
    }

    /// Zero bits up to the next multiple of `step` bits (0 taken as 1), by the
    /// reader's arithmetic, so losing the clamp divides by zero rather than
    /// looping.
    pub fn align_to(&mut self, step: u64) {
        let step = step.max(1);
        let rem = self.len % step;
        if rem != 0 {
            for _ in rem..step {
                self.put_bit(false);
            }
        }
    }

    /// The bytes, the last one padded with zero bits.
    pub fn finish(self) -> Vec<u8> {
        self.bytes
    }

    /// The bytes padded with zero bits to a whole number of 32-bit words, the
    /// shape every packet on the discs has.
    pub fn finish_words(mut self) -> Vec<u8> {
        self.align_to(32);
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reader(bytes: &[u8]) -> BitReader<'_> {
        BitReader::new(bytes, Layer::Video1)
    }

    #[test]
    fn bits_come_from_the_low_end_of_each_byte_first() {
        // 0b1011_0110: bits 0.. are 0,1,1,0,1,1,0,1.
        let bytes = [0b1011_0110];
        let mut r = reader(&bytes);
        assert_eq!(r.bits(1).unwrap(), 0);
        assert_eq!(r.bits(1).unwrap(), 1);
        // the next three bits read 1,0,1: the first is the answer's bit 0.
        assert_eq!(r.bits(3).unwrap(), 0b101);
        assert_eq!(r.bits(3).unwrap(), 0b101);
        assert_eq!(r.bits_left(), 0);
    }

    #[test]
    fn a_read_spans_bytes_little_endian() {
        let bytes = [0x34, 0x12, 0xff];
        let mut r = reader(&bytes);
        assert_eq!(r.bits(4).unwrap(), 0x4);
        assert_eq!(r.bits(12).unwrap(), 0x123);
        assert_eq!(r.position(), 16);
        assert_eq!(r.bits(8).unwrap(), 0xff);
    }

    #[test]
    fn thirty_two_bits_at_every_shift() {
        let bytes = [0x78, 0x56, 0x34, 0x12, 0xab];
        for shift in 0..8u32 {
            let mut r = reader(&bytes);
            r.skip(u64::from(shift)).unwrap();
            let all = u64::from_le_bytes([0x78, 0x56, 0x34, 0x12, 0xab, 0, 0, 0]);
            assert_eq!(
                r.peek(32).unwrap(),
                (all >> shift) as u32,
                "peek, shift {shift}"
            );
            assert_eq!(r.position(), u64::from(shift));
            assert_eq!(r.bits(32).unwrap(), (all >> shift) as u32, "shift {shift}");
        }
    }

    #[test]
    fn reading_past_the_end_is_an_error_and_does_not_move() {
        let bytes = [0xff, 0x01];
        let mut r = reader(&bytes);
        r.bits(10).unwrap();
        let e = r.bits(7).unwrap_err();
        assert_eq!(e.kind(), &Kind::Truncated);
        assert_eq!(e.layer(), Layer::Video1);
        assert_eq!(e.at(), Some(crate::error::At::Bit(10)));
        assert_eq!(r.position(), 10);
        // exactly the bits left is fine
        assert_eq!(r.bits(6).unwrap(), 0);
        assert!(r.bit().is_err());
        assert!(r.skip(1).is_err());
    }

    #[test]
    fn zero_bits_read_nothing_even_at_the_end() {
        let mut r = reader(&[]);
        assert_eq!(r.bits(0).unwrap(), 0);
        assert_eq!(r.peek(0).unwrap(), 0);
        assert_eq!(r.position(), 0);
    }

    #[test]
    fn more_than_32_bits_is_refused() {
        let bytes = [0u8; 8];
        let mut r = reader(&bytes);
        let e = r.bits(33).unwrap_err();
        assert!(matches!(e.kind(), Kind::OutOfRange { value: 33, .. }));
        assert!(r.peek(33).is_err());
    }

    #[test]
    fn peek_does_not_consume_and_pads_with_zeros() {
        let bytes = [0b0000_0101];
        let mut r = reader(&bytes);
        assert_eq!(r.peek(3).unwrap(), 0b101);
        assert_eq!(r.position(), 0);
        r.skip(6).unwrap();
        // two real bits (0, 0) then zeros past the end
        assert_eq!(r.peek(12).unwrap(), 0);
        let bytes = [0xc0];
        let mut r = reader(&bytes);
        r.skip(6).unwrap();
        assert_eq!(r.peek(12).unwrap(), 0b11);
        // a 32-bit window past the end: 19 real bits, then 13 zeros
        let bytes = [0x78, 0x56, 0x34];
        let mut r = reader(&bytes);
        r.skip(5).unwrap();
        assert_eq!(r.peek(32).unwrap(), 0x34_5678 >> 5);
    }

    /// AW.260: the fixed 8-byte read equals the padded copy it replaced on
    /// every buffer of 0 to 17 bytes (both ends of a packet, the 8-byte read
    /// and the tail, and the switch between them), at every bit position up to
    /// the end and every width 0 to 32, in four fillings; and `bits` and
    /// `peek` answer and refuse as the padded reader's arithmetic says.
    #[test]
    fn the_fixed_read_equals_the_padded_one_near_both_ends() {
        let mut seed = 0x0260_b175_u64;
        let mut random = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as u8
        };
        let mut checked = 0u64;
        for len in 0..=17usize {
            let fills: [Vec<u8>; 4] = [
                (0..len).map(|_| random()).collect(),
                vec![0xff; len],
                (0..len)
                    .map(|i| if i % 2 == 0 { 0xaa } else { 0x55 })
                    .collect(),
                (0..len).map(|i| i as u8 + 1).collect(),
            ];
            for bytes in &fills {
                for pos in 0..=8 * len as u64 {
                    for n in 0..=MAX_READ + 1 {
                        let mut r = reader(bytes);
                        r.pos = pos;
                        if n <= MAX_READ {
                            let want = r.window_padded(n);
                            assert_eq!(r.window(n), want, "len {len} pos {pos} n {n}");
                            assert_eq!(r.peek(n).unwrap(), want);
                            if u64::from(n) <= 8 * len as u64 - pos {
                                assert_eq!(r.bits(n).unwrap(), want);
                                assert_eq!(r.position(), pos + u64::from(n));
                            } else {
                                assert_eq!(r.bits(n).unwrap_err().kind(), &Kind::Truncated);
                                assert_eq!(r.position(), pos);
                            }
                        } else {
                            assert!(matches!(
                                r.bits(n).unwrap_err().kind(),
                                Kind::OutOfRange { value: 33, .. }
                            ));
                            assert!(r.peek(n).is_err());
                            assert_eq!(r.position(), pos);
                        }
                        checked += 1;
                    }
                }
            }
        }
        // 18 lengths, 4 fillings, every position 0 ..= 8 * len, 34 widths.
        assert_eq!(
            checked,
            4 * 34 * (0..=17u64).map(|l| 8 * l + 1).sum::<u64>()
        );
    }

    #[test]
    fn the_writers_align_to_0_is_a_no_op() {
        let mut w = BitWriter::new();
        w.put(3, 0b101);
        w.align_to(0);
        assert_eq!(w.len_bits(), 3);
        w.align_to(1);
        assert_eq!(w.len_bits(), 3);
        assert_eq!(w.finish(), vec![0b101]);
    }

    #[test]
    fn align_moves_to_the_next_multiple_from_the_start() {
        let bytes = [0u8; 8];
        let mut r = reader(&bytes);
        r.align_to(32).unwrap();
        assert_eq!(r.position(), 0);
        r.bits(5).unwrap();
        r.align_to(32).unwrap();
        assert_eq!(r.position(), 32);
        r.bits(1).unwrap();
        r.align_to(0).unwrap();
        assert_eq!(r.position(), 33);
        r.align_to(8).unwrap();
        assert_eq!(r.position(), 40);
        r.bits(1).unwrap();
        assert!(r.align_to(64).is_ok());
        assert_eq!(r.position(), 64);
        r.bits(1).unwrap_err();
        let mut r = reader(&bytes[..3]);
        r.bits(1).unwrap();
        assert!(r.align_to(32).is_err());
    }

    #[test]
    fn the_writer_round_trips_through_the_reader() {
        let mut w = BitWriter::new();
        let items: &[(u32, u32)] = &[
            (1, 1),
            (3, 0b101),
            (15, 0x7abc),
            (32, 0xdead_beef),
            (0, 0),
            (7, 0x55),
            (12, 0xfff),
        ];
        for &(n, v) in items {
            w.put(n, v);
        }
        let total: u64 = items.iter().map(|&(n, _)| u64::from(n)).sum();
        assert_eq!(w.len_bits(), total);
        let bytes = w.finish_words();
        assert_eq!(bytes.len() % 4, 0);
        let mut r = reader(&bytes);
        for &(n, v) in items {
            assert_eq!(r.bits(n).unwrap(), v, "{n} bits");
        }
        assert!(r.bits_left() < 32);
        assert_eq!(r.bits(r.bits_left() as u32).unwrap(), 0);
    }

    #[test]
    fn the_writer_puts_the_first_bit_in_bit_zero() {
        let mut w = BitWriter::new();
        w.put_bit(true);
        w.put(2, 0b10);
        w.align_to(8);
        w.put(4, 0xa);
        assert_eq!(w.finish(), vec![0b0000_0101, 0x0a]);
    }

    #[test]
    #[should_panic(expected = "does not fit")]
    fn the_writer_refuses_a_value_wider_than_its_count() {
        BitWriter::new().put(3, 8);
    }
}
