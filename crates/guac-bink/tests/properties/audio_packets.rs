//! Hostile packets into Bink Audio's decoder (design decision 4, AW.9):
//! random bytes, every truncation of valid packets and mutated valid packets,
//! asserting no panic, nothing appended by a refused packet, the state left as
//! it was by one, and a heap peak within what the track's declared largest
//! packet can state. Valid packets come from the crate's writer with random
//! content, so the cases reach every field.

use std::hint::black_box;
use std::panic::{self, AssertUnwindSafe};

use guac_bink::audio_dct::writer::{Block, Channel, HeadValue, Run, RunLength, packet};
use guac_bink::audio_dct::{Decoder, TrackParams};
use guac_bink::fixtures::{FrameSpec, Movie, TrackSpec};
use guac_bink::{AudioPacket, Family, Header, audio};

use super::{Rng, cases, mutate, peak_heap_of};

/// Rate and flags of each shape tried: the discs' three rates in mono and
/// stereo, and `N` 512.
const SHAPES: [(u32, u16); 4] = [
    (48_000, 0x7000),
    (44_100, 0x5000),
    (32_000, 0x7000),
    (8_000, 0x5000),
];

/// Blocks a packet's decoded size may state at most in these tracks.
const MOST_BLOCKS: u64 = 4;

fn params(rate: u32, flags: u16) -> TrackParams {
    let probe = TrackParams::new(Family::Bink2, b'g', rate, flags, 0).unwrap();
    let largest = (MOST_BLOCKS * probe.block_bytes()) as u32;
    TrackParams::new(Family::Bink2, b'g', rate, flags, largest).unwrap()
}

/// The heap one packet's decode may take on a decoder already holding its
/// state: the most samples a packet can state, as f32, and a little slack.
fn budget(p: &TrackParams) -> usize {
    (p.max_blocks() as usize) * p.block_len() * p.channels() * 4 + 1024
}

fn random_channel(rng: &mut Rng, p: &TrackParams) -> Channel {
    let mut head = [HeadValue::ZERO; 2];
    for h in &mut head {
        *h = HeadValue::new(
            rng.below(32) as u32,
            (rng.next() as u32) & 0x7f_ffff,
            rng.below(2) == 1,
        );
    }
    let scales = (0..p.band_count()).map(|_| rng.next() as u8).collect();
    let n = p.transform_size();
    let mut runs = Vec::new();
    let mut at = 2;
    while at < n {
        let length = if rng.below(3) == 0 {
            RunLength::Long(rng.below(16) as u8)
        } else {
            RunLength::Short
        };
        let end = (at + length.count()).min(n);
        // Mostly narrow runs, as on the discs; now and then up to 15 bits.
        let width = match rng.below(8) {
            0..=2 => 0,
            3..=6 => 1 + rng.below(8) as u32,
            _ => 1 + rng.below(15) as u32,
        };
        if width == 0 {
            runs.push(Run::zero(length));
        } else {
            let values = (at..end)
                .map(|_| {
                    let m = (rng.next() as u32 & ((1 << width) - 1)) as i32;
                    if rng.below(2) == 0 { m } else { -m }
                })
                .collect();
            runs.push(Run::new(length, width, values));
        }
        at = end;
    }
    Channel { head, scales, runs }
}

/// A valid packet of 1 to [`MOST_BLOCKS`] random blocks; its decoded size
/// states that many, a little short of whole now and then.
fn random_packet(rng: &mut Rng, p: &TrackParams) -> Vec<u8> {
    let blocks = 1 + rng.below(MOST_BLOCKS as usize);
    let content: Vec<Block> = (0..blocks)
        .map(|_| {
            let mut b = Block::new((0..p.channels()).map(|_| random_channel(rng, p)).collect());
            b.lead = rng.below(4) as u32;
            b
        })
        .collect();
    let whole = blocks as u64 * p.block_bytes();
    let short = 2 * p.channels() as u64 * rng.below(p.block_len()) as u64;
    packet((whole - short) as u32, &content)
}

/// One decode measured on a clone of `warm`: no panic, the heap within
/// [`budget`], nothing appended when refused, and a refused packet leaving
/// the decoder as it was (the next good packet decodes as on `warm`).
fn check(warm: &Decoder, p: &TrackParams, bad: &[u8], next: &[u8]) -> Result<bool, String> {
    let mut d = warm.clone();
    let mut out = Vec::new();
    let mut result = None;
    let peak = peak_heap_of(|| {
        result = Some(panic::catch_unwind(AssertUnwindSafe(|| {
            d.decode_packet(black_box(bad), &mut out)
        })));
    });
    let accepted = match result {
        Some(Ok(Ok(n))) => {
            let per = p.block_len() * p.channels();
            if n != out.len() || n == 0 || !n.is_multiple_of(per) {
                return Err(format!(
                    "accepted with {n} samples appended, {} held",
                    out.len()
                ));
            }
            if let Some(v) = out.iter().find(|v| !v.is_finite()) {
                return Err(format!("accepted with a sample {v}"));
            }
            true
        }
        Some(Ok(Err(_))) => {
            if !out.is_empty() {
                return Err(format!("refused with {} samples appended", out.len()));
            }
            let (mut after, mut before) = (Vec::new(), Vec::new());
            d.decode_packet(next, &mut after)
                .map_err(|e| format!("a good packet after the refusal: {e}"))?;
            warm.clone().decode_packet(next, &mut before).unwrap();
            if after != before {
                return Err("a refused packet changed the decoder's state".into());
            }
            false
        }
        _ => return Err(format!("panicked on a {}-byte packet", bad.len())),
    };
    let limit = budget(p);
    if peak > limit {
        return Err(format!(
            "peaked at {peak} heap bytes on a {}-byte packet (budget {limit})",
            bad.len()
        ));
    }
    Ok(accepted)
}

/// A decoder that has decoded one packet, so its state is allocated and its
/// tails are not zero; and a good packet to follow any case.
fn warm(rng: &mut Rng, p: &TrackParams) -> (Decoder, Vec<u8>) {
    let mut d = Decoder::new(p.clone());
    d.decode_packet(&random_packet(rng, p), &mut Vec::new())
        .unwrap();
    (d, random_packet(rng, p))
}

#[test]
fn valid_random_packets_decode_whole() {
    let mut rng = Rng(0xa0d1_0010);
    for &(rate, flags) in &SHAPES {
        let p = params(rate, flags);
        let (d, next) = warm(&mut rng, &p);
        for case in 0..cases(64) {
            let pkt = random_packet(&mut rng, &p);
            let ok = check(&d, &p, &pkt, &next)
                .unwrap_or_else(|e| panic!("{rate} {flags:#x} case {case}: {e}"));
            assert!(ok, "{rate} {flags:#x} case {case}: refused a valid packet");
        }
    }
}

#[test]
fn every_truncation_of_valid_packets() {
    let mut rng = Rng(0xa0d1_0011);
    for &(rate, flags) in &SHAPES {
        let p = params(rate, flags);
        let (d, next) = warm(&mut rng, &p);
        for which in 0..4 {
            let pkt = random_packet(&mut rng, &p);
            // Every byte for the first and last 64, every word between.
            for cut in 0..pkt.len() {
                if cut > 64 && cut + 64 < pkt.len() && cut % 4 != 0 {
                    continue;
                }
                let ok = check(&d, &p, &pkt[..cut], &next).unwrap_or_else(|e| {
                    panic!("{rate} {flags:#x} packet {which} cut at {cut}: {e}")
                });
                assert!(
                    !ok,
                    "{rate} {flags:#x} packet {which}: accepted a cut at {cut}"
                );
            }
        }
    }
}

#[test]
fn random_bytes_as_packets() {
    let mut rng = Rng(0xa0d1_0012);
    for &(rate, flags) in &SHAPES {
        let p = params(rate, flags);
        let (d, next) = warm(&mut rng, &p);
        for case in 0..cases(2_048) {
            let len = rng.below(4_096);
            let mut bad = rng.bytes(len);
            // Most random words are far past the declared largest, so half
            // the cases state a decoded size the track allows.
            if len >= 4 && rng.below(2) == 0 {
                let decoded = 1 + rng.below(p.largest_decoded() as usize) as u32;
                bad[..4].copy_from_slice(&decoded.to_le_bytes());
            }
            check(&d, &p, &bad, &next)
                .unwrap_or_else(|e| panic!("{rate} {flags:#x} random case {case}: {e}"));
        }
    }
}

#[test]
fn mutated_valid_packets() {
    let mut rng = Rng(0xa0d1_0013);
    let mut accepted = 0;
    let mut total = 0;
    for &(rate, flags) in &SHAPES {
        let p = params(rate, flags);
        let (d, next) = warm(&mut rng, &p);
        for case in 0..cases(2_048) {
            let mut bad = random_packet(&mut rng, &p);
            for _ in 0..1 + rng.below(4) {
                if rng.below(2) == 0 && !bad.is_empty() {
                    // a flipped bit, the bitstream's commonest damage
                    let at = rng.below(bad.len());
                    bad[at] ^= 1 << rng.below(8);
                } else {
                    mutate(&mut rng, &mut bad);
                }
            }
            let ok = check(&d, &p, &bad, &next)
                .unwrap_or_else(|e| panic!("{rate} {flags:#x} mutated case {case}: {e}"));
            accepted += usize::from(ok);
            total += 1;
        }
    }
    // A flipped magnitude bit still parses, so some are accepted; a pass
    // that accepted none or all would mean the mutations missed.
    assert!(
        accepted > 0 && accepted < total,
        "{accepted} of {total} accepted"
    );
}

/// Through the crate's seam: opening allocates next to nothing, and the
/// first packet takes the decoder's state (sized by `N` and `C` alone) plus
/// its output.
#[test]
fn opening_and_the_first_packet_stay_within_the_state_bound() {
    let mut rng = Rng(0xa0d1_0014);
    for &(rate, flags) in &SHAPES {
        let p = params(rate, flags);
        let bytes = Movie::new(Family::Bink2, b'g', 16, 16)
            .track(TrackSpec::new(flags, rate as u16, 0, p.largest_decoded()))
            .frame(FrameSpec::new(true, vec![], vec![0; 4]))
            .build();
        let h = Header::read(&bytes).unwrap();
        let pkt = random_packet(&mut rng, &p);
        let mut opened = None;
        let peak = peak_heap_of(|| opened = Some(audio::open(&h, 0).unwrap()));
        assert!(peak <= 2_048, "{rate}: opening took {peak} bytes");
        let mut d = opened.unwrap();
        let mut out = Vec::new();
        let peak = peak_heap_of(|| {
            d.decode(&AudioPacket::new(&pkt).unwrap(), &mut out)
                .unwrap();
        });
        let limit = Decoder::state_bytes(&p) + budget(&p);
        assert!(peak <= limit, "{rate}: {peak} past {limit}");
        assert!(Decoder::state_bytes(&p) <= 256 << 10, "{rate}");
    }
}
