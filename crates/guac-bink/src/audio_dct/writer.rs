//! Bink Audio packets built in code (design decision 8), field by field in
//! docs/native/bink/audio.md's syntax (sections 3 to 5): blocks of channel
//! records with their head values, scale indices and runs, each block padded
//! to 32 bits. No compression is attempted: a test says exactly which bits it
//! wants, and the helpers cover the common shapes (a silent block, a block of
//! a few chosen coefficients).
//!
//! Nothing written here leaves the test that made it.

use super::{RUN_LENGTHS, TrackParams};
use crate::bits::BitWriter;

/// A head value's three fields (section 5.1): `mantissa · 2^(exponent − 23)`,
/// negated when `negative`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HeadValue {
    /// 0 to 31.
    pub exponent: u32,
    /// Under 2^23.
    pub mantissa: u32,
    pub negative: bool,
}

impl HeadValue {
    pub const ZERO: HeadValue = HeadValue {
        exponent: 0,
        mantissa: 0,
        negative: false,
    };

    pub fn new(exponent: u32, mantissa: u32, negative: bool) -> Self {
        HeadValue {
            exponent,
            mantissa,
            negative,
        }
    }
}

/// How a run's length is coded (section 5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunLength {
    /// A 0 bit: 8 coefficients.
    Short,
    /// A 1 bit and a 4-bit code: `8 · run_lengths[code]` coefficients.
    Long(u8),
}

impl RunLength {
    /// Coefficients the code asks for, before the cut at `N`.
    pub fn count(self) -> usize {
        match self {
            RunLength::Short => 8,
            RunLength::Long(code) => 8 * usize::from(RUN_LENGTHS[usize::from(code)]),
        }
    }
}

/// One run: its length code, its width, and for a width above 0 one signed
/// value a coefficient it covers (magnitude in `width` bits, then a sign bit
/// for a non-zero one). A width of 0 writes no values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub length: RunLength,
    /// 0 to 15.
    pub width: u32,
    pub values: Vec<i32>,
}

impl Run {
    pub fn zero(length: RunLength) -> Self {
        Run {
            length,
            width: 0,
            values: Vec::new(),
        }
    }

    pub fn new(length: RunLength, width: u32, values: Vec<i32>) -> Self {
        Run {
            length,
            width,
            values,
        }
    }
}

/// One channel record: two head values, one scale index a band, the runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub head: [HeadValue; 2],
    pub scales: Vec<u8>,
    pub runs: Vec<Run>,
}

/// One block: the two lead bits, then a record a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// 0 to 3; 0 on every disc block.
    pub lead: u32,
    pub channels: Vec<Channel>,
}

impl Block {
    pub fn new(channels: Vec<Channel>) -> Self {
        Block { lead: 0, channels }
    }
}

/// Writes one block's fields, no alignment.
///
/// # Panics
/// On a field that doesn't fit its width, or a run whose value count isn't
/// what its width asks for (none for width 0): a test with either has a bug.
pub fn write_block(w: &mut BitWriter, block: &Block) {
    w.put(2, block.lead);
    for ch in &block.channels {
        for h in ch.head {
            w.put(5, h.exponent);
            w.put(23, h.mantissa);
            w.put_bit(h.negative);
        }
        for &s in &ch.scales {
            w.put(8, u32::from(s));
        }
        for run in &ch.runs {
            match run.length {
                RunLength::Short => w.put_bit(false),
                RunLength::Long(code) => {
                    w.put_bit(true);
                    w.put(4, u32::from(code));
                }
            }
            w.put(4, run.width);
            if run.width == 0 {
                assert!(run.values.is_empty(), "a zero-width run with values");
            }
            for &v in &run.values {
                w.put(run.width, v.unsigned_abs());
                if v != 0 {
                    w.put_bit(v < 0);
                }
            }
        }
    }
}

/// The bitstream after the decoded-size word: each block written and padded
/// with zero bits to 32. The word is 32 bits, so this aligns as the packet.
pub fn bitstream(blocks: &[Block]) -> Vec<u8> {
    let mut w = BitWriter::new();
    for b in blocks {
        write_block(&mut w, b);
        w.align_to(32);
    }
    w.finish_words()
}

/// A whole packet: the decoded-size word, then [`bitstream`].
pub fn packet(decoded: u32, blocks: &[Block]) -> Vec<u8> {
    let mut out = decoded.to_le_bytes().to_vec();
    out.extend(bitstream(blocks));
    out
}

/// The decoded size a packet of `blocks` whole blocks states: `blocks · L · 2 · C`.
pub fn decoded_for(p: &TrackParams, blocks: usize) -> u32 {
    u32::try_from(blocks as u64 * p.block_bytes()).expect("a decoded size under 4 GiB")
}

/// Zero head values, scale index 0 everywhere and long zero-width runs of
/// 512 (code 15), the last cut at `N`: every coefficient 0.
pub fn silent_channel(p: &TrackParams) -> Channel {
    let runs = (p.transform_size() - 2).div_ceil(512);
    Channel {
        head: [HeadValue::ZERO; 2],
        scales: vec![0; p.band_count()],
        runs: (0..runs).map(|_| Run::zero(RunLength::Long(15))).collect(),
    }
}

/// Every coefficient of every channel 0, so the transform gives 0 and only
/// the crossfade with the kept tails shows in its samples.
pub fn silent_block(p: &TrackParams) -> Block {
    Block::new((0..p.channels()).map(|_| silent_channel(p)).collect())
}

/// Coefficients 2 to `N − 1` as runs of 8: width 0 where all eight are 0,
/// else `width` (which every value's magnitude must fit). `coeffs` holds
/// (index, signed magnitude) pairs; an index under 2 or at `N` and over is
/// a test bug.
pub fn short_runs(p: &TrackParams, coeffs: &[(usize, i32)], width: u32) -> Vec<Run> {
    let n = p.transform_size();
    let mut dense = vec![0i32; n];
    for &(at, v) in coeffs {
        assert!((2..n).contains(&at), "coefficient {at} outside 2 to {n}");
        dense[at] = v;
    }
    let mut runs = Vec::new();
    let mut at = 2;
    while at < n {
        let end = (at + 8).min(n);
        let vals = &dense[at..end];
        if vals.iter().all(|&v| v == 0) {
            runs.push(Run::zero(RunLength::Short));
        } else {
            runs.push(Run::new(RunLength::Short, width, vals.to_vec()));
        }
        at = end;
    }
    runs
}

/// A channel with these head values, one scale index for every band and
/// `coeffs` as [`short_runs`].
pub fn channel(
    p: &TrackParams,
    head: [HeadValue; 2],
    scale: u8,
    coeffs: &[(usize, i32)],
    width: u32,
) -> Channel {
    Channel {
        head,
        scales: vec![scale; p.band_count()],
        runs: short_runs(p, coeffs, width),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bits::BitReader;
    use crate::error::{Family, Layer};

    fn params(rate: u32, flags: u16) -> TrackParams {
        TrackParams::new(
            Family::Bink1,
            b'i',
            rate,
            flags,
            super::super::MAX_LARGEST_DECODED,
        )
        .unwrap()
    }

    #[test]
    fn a_block_is_written_field_by_field_and_padded_to_32() {
        let p = params(48_000, 0x5000);
        let mut ch = silent_channel(&p);
        ch.head[0] = HeadValue::new(23, 0x12_3456, true);
        ch.runs = vec![
            Run::new(RunLength::Short, 3, vec![1, 0, -7, 0, 0, 0, 0, 2]),
            Run::zero(RunLength::Long(15)),
            Run::zero(RunLength::Long(15)),
            Run::zero(RunLength::Long(15)),
            Run::zero(RunLength::Long(15)),
        ];
        let block = Block {
            lead: 2,
            channels: vec![ch],
        };
        let bytes = bitstream(std::slice::from_ref(&block));
        assert_eq!(bytes.len() % 4, 0);
        let mut r = BitReader::new(&bytes, Layer::Audio);
        assert_eq!(r.bits(2).unwrap(), 2);
        assert_eq!(
            (r.bits(5).unwrap(), r.bits(23).unwrap(), r.bit().unwrap()),
            (23, 0x12_3456, true)
        );
        r.skip(29).unwrap();
        for _ in 0..p.band_count() {
            assert_eq!(r.bits(8).unwrap(), 0);
        }
        // short run, width 3: 1 then its sign, 0 alone, 7 and a set sign...
        assert!(!r.bit().unwrap());
        assert_eq!(r.bits(4).unwrap(), 3);
        assert_eq!((r.bits(3).unwrap(), r.bit().unwrap()), (1, false));
        assert_eq!(r.bits(3).unwrap(), 0);
        assert_eq!((r.bits(3).unwrap(), r.bit().unwrap()), (7, true));
        for _ in 0..4 {
            assert_eq!(r.bits(3).unwrap(), 0);
        }
        assert_eq!((r.bits(3).unwrap(), r.bit().unwrap()), (2, false));
        for _ in 0..4 {
            assert_eq!(
                (r.bit().unwrap(), r.bits(4).unwrap(), r.bits(4).unwrap()),
                (true, 15, 0)
            );
        }
        let used = r.position();
        assert_eq!(bytes.len() as u64 * 8, used.next_multiple_of(32));
        assert_eq!(packet(77, &[block])[..4], 77u32.to_le_bytes());
    }

    #[test]
    fn short_runs_cover_2_to_n_and_carry_width_only_where_needed() {
        let p = params(8_000, 0x5000);
        let runs = short_runs(&p, &[(2, 1), (17, -3), (511, 1)], 2);
        let covered: usize = runs.iter().map(|r| r.length.count()).sum();
        assert_eq!(
            covered, 512,
            "the last run is cut at N: 510 coefficients in 64 runs"
        );
        assert_eq!(runs.len(), 64);
        assert_eq!(runs[0].values, vec![1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(runs[0].width, 2);
        // 17 sits in the run over 10..18, the second.
        assert_eq!(runs[1].values, vec![0, 0, 0, 0, 0, 0, 0, -3]);
        assert_eq!(runs[2], Run::zero(RunLength::Short));
        assert_eq!(runs[63].values, vec![0, 0, 0, 0, 0, 1]);
        assert_eq!(RunLength::Long(0).count(), 16);
        assert_eq!(RunLength::Long(15).count(), 512);
    }

    #[test]
    #[should_panic(expected = "zero-width run with values")]
    fn a_zero_width_run_with_values_is_a_test_bug() {
        let p = params(48_000, 0x5000);
        let mut ch = silent_channel(&p);
        ch.runs[0] = Run::new(RunLength::Short, 0, vec![1]);
        bitstream(&[Block::new(vec![ch])]);
    }
}
