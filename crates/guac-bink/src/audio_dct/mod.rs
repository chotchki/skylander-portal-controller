//! Bink Audio's DCT variant (docs/native/bink/audio.md, the bitstream the page
//! calls BA1), written from that page alone: a track's parameters from its
//! rate and flags, a packet's blocks, each channel's coefficients, the inverse
//! transform, the crossfade between blocks and the state between packets.
//!
//! The core here takes plain values and packet bytes, so it doesn't depend on
//! the container's types or on [`crate::audio::AudioDecoder`]'s exact shape;
//! the adapter at the bottom implements the trait.
//!
//! Output is whole blocks: `L` samples a channel each, interleaved left first,
//! in the reference's float scale and unclipped, as FFmpeg's (the pass
//! compares those). A player stops a track at the movie's length,
//! [`crate::Header::track_length`] (audio.md section 1, Where a track ends).
//! The decoder keeps a different fact, the running total of the packets'
//! decoded words ([`Decoder::stated_samples`]): the track's clock, where the
//! next packet's first sample plays.

use crate::audio::AudioDecoder;
use crate::bits::BitReader;
use crate::container::AudioPacket;
use crate::error::{Error, Family, Kind, Layer};

mod exact;
mod transform;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod writer;

use transform::Dct3;

/// `critical_freqs` of docs/native/bink/tables/audio.tables: the band edges'
/// frequencies in Hz (audio.md, Bands).
pub const CRITICAL_FREQS: [u16; 25] = [
    100, 200, 300, 400, 510, 630, 770, 920, 1080, 1270, 1480, 1720, 2000, 2320, 2700, 3150, 3700,
    4400, 5300, 6400, 7700, 9500, 12000, 15500, 24500,
];

/// `run_lengths` of audio.tables: a long run is 8 times the entry its 4-bit
/// code picks (audio.md section 5.3).
pub const RUN_LENGTHS: [u8; 16] = [2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15, 16, 32, 64];

/// Track flag: the DCT variant; clear is RDFT, refused (audio.md section 2).
pub const FLAG_DCT: u16 = 0x1000;
/// Track flag: set, two channels a block (left record first); clear, one.
pub const FLAG_STEREO: u16 = 0x2000;
/// Track flag "16-bit": no effect on the bitstream, ignored.
pub const FLAG_16BIT: u16 = 0x4000;
/// Every flag bit the page defines; any other set is refused (section 9).
pub const KNOWN_FLAGS: u16 = FLAG_DCT | FLAG_STEREO | FLAG_16BIT;

/// Scale indices past this clamp to it (section 5.2).
pub const MAX_SCALE: usize = 95;

/// The decoder's cap on a track's largest decoded packet, the header's word:
/// 4 MiB (container.md, What a reader refuses; audio.md section 9, check 1).
/// A track past it, or with a word of 0, is refused when it is opened and the
/// file reads on. The discs run from 69,120 to 145,920. It bounds a packet's
/// output under 8 MiB plus a block.
pub const MAX_LARGEST_DECODED: u32 = 4 << 20;

/// The scale table's step, `0.0664 · ln 10`, as the single it is used as
/// (section 2, Gain and scales). A test pins it to the page's digits.
const SCALE_STEP: f32 = 0.152_891_65;

/// Bits of a block's lead field, read once a block (section 5).
const LEAD_BITS: u32 = 2;

/// Whether this family and revision carry the page's bitstream: `BIKi`,
/// `KB2f`, `KB2g` and `KB2i`. `BIKb`'s older bitstream and Bink Audio 2
/// (`KB2n` and later) are refused by name, any other revision as having no
/// page (section 2, Which bitstream a revision carries).
pub fn check_revision(family: Family, revision: u8) -> Result<(), Error> {
    let refuse = |kind| Err(Error::new(Layer::Audio, "revision", kind));
    match (family, revision) {
        (Family::Bink1, b'i') | (Family::Bink2, b'f' | b'g' | b'i') => Ok(()),
        (Family::Bink1, b'b') => refuse(Kind::Unsupported("the revision b audio bitstream")),
        (Family::Bink2, b'n'..=b'z') => refuse(Kind::Unsupported("Bink Audio 2")),
        _ => refuse(Kind::UnsupportedRevision { family, revision }),
    }
}

/// What a track's rate and flags fix (audio.md section 2), and the header's
/// largest decoded packet, which bounds every packet (section 9).
#[derive(Debug, Clone, PartialEq)]
pub struct TrackParams {
    channels: usize,
    rate: u32,
    /// `N`: coefficients a channel a block.
    n: usize,
    /// `NB`.
    band_count: usize,
    /// `band[0 ..= NB]`; past `NB` unused.
    bands: [usize; CRITICAL_FREQS.len() + 1],
    /// `G`.
    gain: f32,
    /// `Q[0 ..= 95]`.
    scales: [f32; MAX_SCALE + 1],
    largest_decoded: u32,
}

impl TrackParams {
    /// A track of this file's family and revision with this rate (Hz), flags
    /// and largest decoded packet (bytes of 16-bit PCM, the header's word).
    /// Refused by name: a revision without this bitstream, RDFT, a flag bit
    /// outside `0x7000`, a rate outside 1 to 65,535 (the field is a u16), a
    /// largest decoded packet outside 1 to [`MAX_LARGEST_DECODED`] (0 leaves
    /// no packet that fits, so the track can't yield a sample). Every check
    /// comes before anything is computed or allocated.
    pub fn new(
        family: Family,
        revision: u8,
        rate: u32,
        flags: u16,
        largest_decoded: u32,
    ) -> Result<Self, Error> {
        check_revision(family, revision)?;
        if flags & FLAG_DCT == 0 {
            return Err(Error::new(
                Layer::Audio,
                "track flags",
                Kind::Unsupported("RDFT audio"),
            ));
        }
        if flags & !KNOWN_FLAGS != 0 {
            return Err(Error::new(
                Layer::Audio,
                "track flags",
                Kind::Unsupported("a track flag bit outside 0x7000"),
            ));
        }
        if !(1..=u32::from(u16::MAX)).contains(&rate) {
            return Err(Error::new(
                Layer::Audio,
                "sample rate",
                Kind::OutOfRange {
                    value: i64::from(rate),
                    min: 1,
                    max: i64::from(u16::MAX),
                },
            ));
        }
        // container.md, What a reader refuses: 0 or past the cap refuses this
        // track alone (audio.md section 9, check 1).
        if !(1..=MAX_LARGEST_DECODED).contains(&largest_decoded) {
            return Err(Error::new(
                Layer::Audio,
                "largest decoded packet",
                Kind::OutOfRange {
                    value: i64::from(largest_decoded),
                    min: 1,
                    max: i64::from(MAX_LARGEST_DECODED),
                },
            ));
        }
        let channels = if flags & FLAG_STEREO != 0 { 2 } else { 1 };
        let n = transform_size(rate);
        let (band_count, bands) = bands(rate, n);
        let gain = gain(n);
        let mut scales = [0.0; MAX_SCALE + 1];
        for (i, q) in scales.iter_mut().enumerate() {
            // Q[i] = f32(f32(exp(f32(f32(i) · f32(step)))) · G), `exp` the
            // double nearest the real value (section 2), made without a libm
            // (AW.172).
            let x = i as f32 * SCALE_STEP;
            *q = (exact::exp(f64::from(x)) as f32) * gain;
        }
        Ok(TrackParams {
            channels,
            rate,
            n,
            band_count,
            bands,
            gain,
            scales,
            largest_decoded,
        })
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    /// `N`.
    pub fn transform_size(&self) -> usize {
        self.n
    }

    /// `OV = N / 16`: samples a channel crossfaded between blocks.
    pub fn overlap(&self) -> usize {
        self.n / 16
    }

    /// `L = N − OV`: samples a channel each block yields.
    pub fn block_len(&self) -> usize {
        self.n - self.overlap()
    }

    /// `NB`.
    pub fn band_count(&self) -> usize {
        self.band_count
    }

    /// `band[0 ..= NB]`, coefficient indices, the last `N`.
    pub fn band_starts(&self) -> &[usize] {
        &self.bands[..=self.band_count]
    }

    /// `G`.
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// `S` for a coded scale index: `Q[min(index, 95)]`.
    pub fn scale(&self, index: u32) -> f32 {
        self.scales[(index as usize).min(MAX_SCALE)]
    }

    pub fn largest_decoded(&self) -> u32 {
        self.largest_decoded
    }

    /// Bytes of 16-bit PCM one block stands for: `L · 2 · C`.
    pub fn block_bytes(&self) -> u64 {
        (self.block_len() * 2 * self.channels) as u64
    }

    /// The fewest bits a block can take, aligned up to 32 (section 9): two
    /// lead bits and, a channel, 58 bits of head values, 8 a band and one
    /// long zero-width run (9 bits) for each 512 coefficients.
    pub fn min_block_bits(&self) -> u64 {
        let runs = (self.n - 2).div_ceil(512);
        let bits = 2 + self.channels * (58 + 8 * self.band_count + 9 * runs);
        (bits as u64).next_multiple_of(32)
    }

    /// The most blocks a packet of a decoded size up to the header's largest
    /// can state, so the most samples (all channels) one packet appends is
    /// this times `L · C`.
    pub fn max_blocks(&self) -> u64 {
        u64::from(self.largest_decoded).div_ceil(self.block_bytes())
    }

    /// The band of coefficient `p` (2 ≤ `p` < `N`): the largest `b` < `NB`
    /// with `band[b] ≤ p` (section 2, Bands).
    pub fn band_of(&self, p: usize) -> usize {
        (0..self.band_count)
            .rev()
            .find(|&b| self.bands[b] <= p)
            .unwrap_or(0)
    }
}

/// `N` by rate (section 2, Derived parameters).
fn transform_size(rate: u32) -> usize {
    if rate < 22_050 {
        512
    } else if rate < 44_100 {
        1024
    } else {
        2048
    }
}

/// `NB` and `band[0 ..= NB]` (section 2, Bands): `NB` is the smallest `n` in
/// 1 to 24 with `half ≤ F[n − 1]`, else 25; each inner start is
/// `F[b − 1] · N / half` with bit 0 cleared.
fn bands(rate: u32, n: usize) -> (usize, [usize; CRITICAL_FREQS.len() + 1]) {
    let half = (rate as usize).div_ceil(2);
    let nb = (1..CRITICAL_FREQS.len())
        .find(|&k| half <= usize::from(CRITICAL_FREQS[k - 1]))
        .unwrap_or(CRITICAL_FREQS.len());
    let mut starts = [0; CRITICAL_FREQS.len() + 1];
    starts[0] = 2;
    for b in 1..nb {
        starts[b] = (usize::from(CRITICAL_FREQS[b - 1]) * n / half) & !1;
    }
    starts[nb] = n;
    (nb, starts)
}

/// `G = f32(N / (sqrt(N) · 32768))`, computed in double (section 2).
fn gain(n: usize) -> f32 {
    let n = n as f64;
    (n / (n.sqrt() * 32_768.0)) as f32
}

/// `2^(e − 23)` exactly, for `e` in 0 to 31 (section 5.1).
fn pow2_minus_23(e: u32) -> f32 {
    debug_assert!(e < 32);
    f32::from_bits((e + 127 - 23) << 23)
}

/// One channel record (sections 5.1 to 5.3) into `x`, `N` coefficients.
fn read_channel(r: &mut BitReader<'_>, p: &TrackParams, x: &mut [f32]) -> Result<(), Error> {
    let n = p.n;
    debug_assert_eq!(x.len(), n);
    for h in x.iter_mut().take(2) {
        let e = r.bits(5).map_err(|e| e.for_field("head value exponent"))?;
        let m = r.bits(23).map_err(|e| e.for_field("head value mantissa"))?;
        let negative = r.bit().map_err(|e| e.for_field("head value sign"))?;
        // m · 2^(e − 23) is exact in f32: m < 2^23 and no leading 1 is implied.
        let v = m as f32 * pow2_minus_23(e);
        let v = if negative { -v } else { v };
        *h = v * p.gain;
    }
    let mut scale = [0.0f32; CRITICAL_FREQS.len()];
    for s in scale.iter_mut().take(p.band_count) {
        let index = r.bits(8).map_err(|e| e.for_field("scale index"))?;
        *s = p.scale(index);
    }
    // Runs ignore band starts; the band cursor follows the coefficient index
    // and switches scale at the coefficient where a band starts (5.3).
    let mut at = 2;
    let mut band = 0;
    while at < n {
        let long = r.bit().map_err(|e| e.for_field("run length"))?;
        let count = if long {
            let code = r.bits(4).map_err(|e| e.for_field("run length"))?;
            8 * usize::from(RUN_LENGTHS[code as usize])
        } else {
            8
        };
        let end = (at + count).min(n);
        let width = r.bits(4).map_err(|e| e.for_field("run width"))?;
        if width == 0 {
            x[at..end].fill(0.0);
        } else {
            for (q, c) in x.iter_mut().enumerate().take(end).skip(at) {
                while band + 1 < p.band_count && p.bands[band + 1] <= q {
                    band += 1;
                }
                let a = r.bits(width).map_err(|e| e.for_field("magnitude"))?;
                *c = if a == 0 {
                    0.0
                } else {
                    // a < 2^15, exact in f32; one single-precision product.
                    let v = scale[band] * a as f32;
                    if r.bit().map_err(|e| e.for_field("sign"))? {
                        -v
                    } else {
                        v
                    }
                };
            }
        }
        at = end;
    }
    Ok(())
}

/// One channel's block into the output (section 7): crossfaded with the kept
/// tail unless this is the first block, then the tail replaced. `out` holds
/// `L · C` interleaved samples; channel `c` writes every `C`-th from `c`.
fn crossfade(y: &[f32], tail: &mut [f32], first: bool, c: usize, channels: usize, out: &mut [f32]) {
    let ov = tail.len();
    let l = y.len() - ov;
    debug_assert_eq!(out.len(), l * channels);
    let w = (ov * channels) as f32;
    for (k, &v) in y[..l].iter().enumerate() {
        out[k * channels + c] = if !first && k < ov {
            // Weights count over the interleaved samples: the right channel
            // sits half a step after the left.
            let j = (c + k * channels) as f32;
            (tail[k] * (w - j) + v * j) / w
        } else {
            v
        };
    }
    tail.copy_from_slice(&y[l..]);
}

/// A track's decoder: the parameters, the kept tails and the first-block
/// flag (section 8), and work buffers allocated on the first packet.
#[derive(Debug, Clone)]
pub struct Decoder {
    p: TrackParams,
    first: bool,
    /// `C · OV`, channel by channel.
    tails: Vec<f32>,
    /// Packet-wide copies of the tails and the flag, restored on a refusal.
    saved_tails: Vec<f32>,
    work: Option<Work>,
    stated: u64,
}

#[derive(Debug, Clone)]
struct Work {
    transform: Dct3,
    /// `N` coefficients, one channel at a time.
    x: Vec<f32>,
    /// `C · N` transform outputs.
    y: Vec<f32>,
}

impl Decoder {
    /// Opens with the first-block flag set. Allocates nothing past itself
    /// until the first packet.
    pub fn new(params: TrackParams) -> Self {
        Decoder {
            p: params,
            first: true,
            tails: Vec::new(),
            saved_tails: Vec::new(),
            work: None,
            stated: 0,
        }
    }

    pub fn params(&self) -> &TrackParams {
        &self.p
    }

    /// Heap bytes the decoder's state takes once a packet has been decoded:
    /// the transform's tables and buffers, the coefficients, the outputs and
    /// two copies of the tails. A bound fixed by `N` and `C` alone.
    pub fn state_bytes(p: &TrackParams) -> usize {
        let f = std::mem::size_of::<f32>();
        Dct3::heap_bytes(p.n) + f * (p.n + p.channels * p.n + 2 * p.channels * p.overlap())
    }

    /// Samples a channel the packets accepted since open or the last
    /// [`reset`](Self::reset) state by their decoded words: each packet's
    /// `decoded / (2·C)` rounded down, then summed (section 1). The track's
    /// clock: the next packet's first sample. Not where the track ends, which
    /// is [`crate::Header::track_length`]; on the discs this total is that
    /// length or 1 to 2 samples past it.
    pub fn stated_samples(&self) -> u64 {
        self.stated
    }

    /// After a seek or any other jump in the packet sequence (section 8): the
    /// first-block flag set, so the next block passes through unfaded, and
    /// the stated count restarts. The tails stay as they are: the caller
    /// primes them by decoding the packet before the one holding the target
    /// sample and throwing its samples away (section 8, After a seek, and
    /// [`crate::audio::AudioDecoder::reset`]).
    pub fn reset(&mut self) {
        self.first = true;
        self.stated = 0;
    }

    /// Decodes one packet (its decoded-size word first, as the frame holds it)
    /// and appends its blocks' samples to `out`, interleaved. Answers the
    /// count appended (all channels). A refused packet appends nothing and
    /// leaves the state as it was (section 8).
    pub fn decode_packet(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, Error> {
        let blocks = self.check_packet(packet)?;
        let start = out.len();
        let first = self.first;
        if self.work.is_none() {
            let (n, c, ov) = (self.p.n, self.p.channels, self.p.overlap());
            self.tails = vec![0.0; c * ov];
            self.saved_tails = vec![0.0; c * ov];
            self.work = Some(Work {
                transform: Dct3::new(n),
                x: vec![0.0; n],
                y: vec![0.0; c * n],
            });
        }
        self.saved_tails.copy_from_slice(&self.tails);
        match self.decode_blocks(packet, blocks, out) {
            Ok(()) => {
                let decoded = u64::from(le32(packet));
                self.stated += decoded / (2 * self.p.channels as u64);
                Ok(out.len() - start)
            }
            Err(e) => {
                out.truncate(start);
                self.tails.copy_from_slice(&self.saved_tails);
                self.first = first;
                Err(e)
            }
        }
    }

    /// The packet-level limits of section 9 that need no decoding; answers
    /// the block count its decoded size states.
    fn check_packet(&self, packet: &[u8]) -> Result<u64, Error> {
        let len = packet.len();
        if len < 8 {
            return Err(Error::new(
                Layer::Audio,
                "packet length",
                Kind::Inconsistent("under 8 bytes, so no block follows the decoded size"),
            ));
        }
        if !len.is_multiple_of(4) {
            return Err(Error::new(
                Layer::Audio,
                "packet length",
                Kind::Inconsistent("not a whole number of 32-bit words"),
            ));
        }
        let decoded = le32(packet);
        // `largest_decoded` is at least 1 (`TrackParams::new`), so this range
        // is never empty.
        if decoded > self.p.largest_decoded {
            return Err(Error::new(
                Layer::Audio,
                "decoded size",
                Kind::OutOfRange {
                    value: i64::from(decoded),
                    min: 1,
                    max: i64::from(self.p.largest_decoded),
                },
            )
            .at_byte(0));
        }
        if decoded == 0 {
            return Err(Error::new(
                Layer::Audio,
                "decoded size",
                Kind::Inconsistent("0 states no block, and a packet holds at least one"),
            )
            .at_byte(0));
        }
        let blocks = u64::from(decoded).div_ceil(self.p.block_bytes());
        let room = (8 * len as u64 - 32) / self.p.min_block_bits();
        if room == 0 {
            // The range below would read "1 to 0".
            return Err(Error::new(
                Layer::Audio,
                "packet length",
                Kind::Inconsistent("too short for one minimal block"),
            ));
        }
        if blocks > room {
            return Err(Error::new(
                Layer::Audio,
                "block count",
                Kind::OutOfRange {
                    value: blocks as i64,
                    min: 1,
                    max: room as i64,
                },
            )
            .at_byte(0));
        }
        Ok(blocks)
    }

    /// Section 4's loop: blocks from bit 32, each aligned up to 32 after it,
    /// until the packet's end lands exactly on an alignment.
    fn decode_blocks(
        &mut self,
        packet: &[u8],
        blocks: u64,
        out: &mut Vec<f32>,
    ) -> Result<(), Error> {
        let p = &self.p;
        let (c_count, n, l) = (p.channels, p.n, p.block_len());
        let ov = p.overlap();
        let work = self.work.as_mut().expect("allocated before the blocks");
        out.reserve(blocks as usize * l * c_count);
        let mut r = BitReader::new(packet, Layer::Audio);
        r.skip(32)?;
        let mut done = 0u64;
        loop {
            if done == blocks {
                return Err(Error::new(
                    Layer::Audio,
                    "block count",
                    Kind::Inconsistent("the packet holds more blocks than its decoded size states"),
                )
                .at_bit(r.position()));
            }
            r.skip(u64::from(LEAD_BITS))
                .map_err(|e| e.for_field("lead bits"))?;
            for c in 0..c_count {
                read_channel(&mut r, p, &mut work.x)?;
                work.transform.run(&work.x, &mut work.y[c * n..(c + 1) * n]);
            }
            let at = out.len();
            out.resize(at + l * c_count, 0.0);
            for c in 0..c_count {
                crossfade(
                    &work.y[c * n..(c + 1) * n],
                    &mut self.tails[c * ov..(c + 1) * ov],
                    self.first,
                    c,
                    c_count,
                    &mut out[at..],
                );
            }
            self.first = false;
            done += 1;
            r.align_to(32).map_err(|e| e.for_field("block alignment"))?;
            if r.bits_left() == 0 {
                break;
            }
        }
        if done != blocks {
            return Err(Error::new(
                Layer::Audio,
                "block count",
                Kind::Inconsistent("the packet ends before the blocks its decoded size states"),
            )
            .at_bit(r.position()));
        }
        Ok(())
    }
}

fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// The adapter: the crate's audio seam over the core.
impl AudioDecoder for Decoder {
    fn decode(&mut self, packet: &AudioPacket<'_>, out: &mut Vec<f32>) -> Result<usize, Error> {
        self.decode_packet(packet.bytes(), out)
    }

    fn channels(&self) -> u16 {
        self.p.channels as u16
    }

    fn sample_rate(&self) -> u32 {
        self.p.rate
    }

    fn reset(&mut self) {
        Decoder::reset(self);
    }

    fn stated_samples(&self) -> u64 {
        Decoder::stated_samples(self)
    }
}

#[cfg(test)]
mod tests;
