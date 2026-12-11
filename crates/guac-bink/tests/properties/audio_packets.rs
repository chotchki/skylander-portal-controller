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

/// Rate, flags and the blocks the header's largest decoded packet allows, a
/// shape: the discs' three rates, 48 kHz stereo at the discs' 19-block first
/// packet (audio.md section 9) so the heap is measured at that size, `N` 512
/// at 8,000 Hz, and the band counts no disc rate gives, `NB` 1 (200 Hz), 23
/// (22,050 Hz) and 24 (30,000 Hz).
const SHAPES: [(u32, u16, u64); 7] = [
    (48_000, 0x7000, 19),
    (44_100, 0x5000, 4),
    (32_000, 0x7000, 4),
    (8_000, 0x5000, 4),
    (200, 0x5000, 4),
    (22_050, 0x7000, 4),
    (30_000, 0x5000, 4),
];

/// Blocks a packet holds at most where its every cut or every refusal is
/// decoded, so the 19-block shape doesn't multiply the run's length.
const SHORT_PACKET: u64 = 4;

fn params(rate: u32, flags: u16, blocks: u64) -> TrackParams {
    // Any word in range: the probe is for the block's size alone.
    let probe = TrackParams::new(Family::Bink2, b'g', rate, flags, 1).unwrap();
    let largest = (blocks * probe.block_bytes()) as u32;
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

/// A valid packet of 1 to `most` random blocks; its decoded size states that
/// many, a little short of whole now and then.
fn random_packet(rng: &mut Rng, p: &TrackParams, most: u64) -> Vec<u8> {
    let blocks = 1 + rng.below(most as usize);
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

/// What one case came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Accepted,
    /// Refused, naming this field.
    Refused(&'static str),
}

/// Samples a case's output holds before its decode, as a player reusing one
/// buffer would have: the count answered and a refusal are both judged
/// against them.
const HELD: usize = 5;

/// One decode measured on a clone of `warm`: no panic, the heap within
/// [`budget`], the count answered what was appended, nothing appended when
/// refused, and a refused packet leaving the decoder as it was (the next good
/// packet decodes as on `warm`).
fn check(warm: &Decoder, p: &TrackParams, bad: &[u8], next: &[u8]) -> Result<Outcome, String> {
    check_with(warm, p, bad, next, 0)
}

/// [`check`] from any `start`, the heap allowed `extra` bytes over
/// [`budget`]: a fresh decoder allocates its state on its first packet.
fn check_with(
    start: &Decoder,
    p: &TrackParams,
    bad: &[u8],
    next: &[u8],
    extra: usize,
) -> Result<Outcome, String> {
    let warm = start;
    let mut d = warm.clone();
    let mut out = vec![0.25f32; HELD];
    let mut result = None;
    let peak = peak_heap_of(|| {
        result = Some(panic::catch_unwind(AssertUnwindSafe(|| {
            d.decode_packet(black_box(bad), &mut out)
        })));
    });
    if out[..HELD.min(out.len())] != [0.25; HELD] {
        return Err("the samples held before the decode changed".into());
    }
    let outcome = match result {
        Some(Ok(Ok(n))) => {
            let per = p.block_len() * p.channels();
            if n != out.len() - HELD || n == 0 || !n.is_multiple_of(per) {
                return Err(format!(
                    "accepted with {n} samples answered, {} appended",
                    out.len() - HELD
                ));
            }
            if let Some(v) = out.iter().find(|v| !v.is_finite()) {
                return Err(format!("accepted with a sample {v}"));
            }
            Outcome::Accepted
        }
        Some(Ok(Err(e))) => {
            if out.len() != HELD {
                return Err(format!(
                    "refused with {} samples appended",
                    out.len() - HELD
                ));
            }
            let (mut after, mut before) = (Vec::new(), Vec::new());
            d.decode_packet(next, &mut after)
                .map_err(|e| format!("a good packet after the refusal: {e}"))?;
            warm.clone().decode_packet(next, &mut before).unwrap();
            if after != before {
                return Err("a refused packet changed the decoder's state".into());
            }
            Outcome::Refused(e.field())
        }
        _ => return Err(format!("panicked on a {}-byte packet", bad.len())),
    };
    let limit = budget(p) + extra;
    if peak > limit {
        return Err(format!(
            "peaked at {peak} heap bytes on a {}-byte packet (budget {limit})",
            bad.len()
        ));
    }
    Ok(outcome)
}

/// A decoder that has decoded one packet, so its state is allocated and its
/// tails are not zero; and a good packet to follow any case.
fn warm(rng: &mut Rng, p: &TrackParams) -> (Decoder, Vec<u8>) {
    let mut d = Decoder::new(p.clone());
    d.decode_packet(&random_packet(rng, p, SHORT_PACKET), &mut Vec::new())
        .unwrap();
    (d, random_packet(rng, p, SHORT_PACKET))
}

#[test]
fn valid_random_packets_decode_whole() {
    let mut rng = Rng(0xa0d1_0010);
    for &(rate, flags, most) in &SHAPES {
        let p = params(rate, flags, most);
        let (d, next) = warm(&mut rng, &p);
        for case in 0..cases(64) {
            let pkt = random_packet(&mut rng, &p, most);
            let outcome = check(&d, &p, &pkt, &next)
                .unwrap_or_else(|e| panic!("{rate} {flags:#x} case {case}: {e}"));
            assert_eq!(
                outcome,
                Outcome::Accepted,
                "{rate} {flags:#x} case {case}: refused a valid packet"
            );
        }
    }
}

#[test]
fn every_truncation_of_valid_packets() {
    let mut rng = Rng(0xa0d1_0011);
    for &(rate, flags, most) in &SHAPES {
        let p = params(rate, flags, most);
        let (d, next) = warm(&mut rng, &p);
        for which in 0..4 {
            let pkt = random_packet(&mut rng, &p, SHORT_PACKET);
            // Every byte for the first and last 64, every word between.
            for cut in 0..pkt.len() {
                if cut > 64 && cut + 64 < pkt.len() && cut % 4 != 0 {
                    continue;
                }
                let outcome = check(&d, &p, &pkt[..cut], &next).unwrap_or_else(|e| {
                    panic!("{rate} {flags:#x} packet {which} cut at {cut}: {e}")
                });
                assert_ne!(
                    outcome,
                    Outcome::Accepted,
                    "{rate} {flags:#x} packet {which}: accepted a cut at {cut}"
                );
            }
        }
    }
}

#[test]
fn random_bytes_as_packets() {
    let mut rng = Rng(0xa0d1_0012);
    let (mut total, mut past_the_words) = (0, 0);
    for &(rate, flags, most) in &SHAPES {
        let p = params(rate, flags, most);
        let (d, next) = warm(&mut rng, &p);
        for case in 0..cases(2_048) {
            // Whole words 7 times in 8, past the length check; any length the
            // rest, for that check.
            let len = if rng.below(8) == 0 {
                rng.below(4_096)
            } else {
                4 * rng.below(1_024)
            };
            let mut bad = rng.bytes(len);
            // A random word is almost never a decoded size the track allows,
            // so 7 cases in 8 state one.
            if len >= 4 && rng.below(8) != 0 {
                let decoded = 1 + rng.below(p.largest_decoded() as usize) as u32;
                bad[..4].copy_from_slice(&decoded.to_le_bytes());
            }
            let outcome = check(&d, &p, &bad, &next)
                .unwrap_or_else(|e| panic!("{rate} {flags:#x} random case {case}: {e}"));
            total += 1;
            past_the_words += usize::from(!matches!(
                outcome,
                Outcome::Refused("packet length" | "decoded size")
            ));
        }
    }
    // Bytes refused at the first two words test those checks alone.
    assert!(
        2 * past_the_words > total,
        "{past_the_words} of {total} got past the length and decoded size"
    );
}

#[test]
fn mutated_valid_packets() {
    let mut rng = Rng(0xa0d1_0013);
    let mut accepted = 0;
    let mut total = 0;
    for &(rate, flags, most) in &SHAPES {
        let p = params(rate, flags, most);
        let (d, next) = warm(&mut rng, &p);
        for case in 0..cases(2_048) {
            let mut bad = random_packet(&mut rng, &p, SHORT_PACKET);
            damage(&mut rng, &mut bad);
            let outcome = check(&d, &p, &bad, &next)
                .unwrap_or_else(|e| panic!("{rate} {flags:#x} mutated case {case}: {e}"));
            accepted += usize::from(outcome == Outcome::Accepted);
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

/// A packet's damage: one to four flipped bits (the bitstream's commonest)
/// or [`mutate`]'s edits.
fn damage(rng: &mut Rng, bad: &mut Vec<u8>) {
    for _ in 0..1 + rng.below(4) {
        if rng.below(2) == 0 && !bad.is_empty() {
            let at = rng.below(bad.len());
            bad[at] ^= 1 << rng.below(8);
        } else {
            mutate(rng, bad);
        }
    }
}

/// AW.54 on a fresh decoder (audio.md section 8): with the first-block flag
/// still set, a refused packet must leave it set, so the next good packet
/// starts unfaded as on a decoder that never saw the refusal. The warm runs
/// above can't see the flag, which a decoded packet has already cleared.
#[test]
fn mutated_packets_on_a_fresh_decoder() {
    let mut rng = Rng(0xa0d1_0015);
    let (mut refused, mut total) = (0, 0);
    for &(rate, flags, _) in &SHAPES {
        let p = params(rate, flags, SHORT_PACKET);
        let fresh = Decoder::new(p.clone());
        let next = random_packet(&mut rng, &p, SHORT_PACKET);
        for case in 0..cases(512) {
            let mut bad = random_packet(&mut rng, &p, SHORT_PACKET);
            damage(&mut rng, &mut bad);
            let outcome = check_with(&fresh, &p, &bad, &next, Decoder::state_bytes(&p))
                .unwrap_or_else(|e| panic!("{rate} {flags:#x} fresh case {case}: {e}"));
            refused += usize::from(outcome != Outcome::Accepted);
            total += 1;
        }
    }
    // Measured 2026-12-11: 2,290 of 3,584 refused.
    println!("fresh decoder: {refused} of {total} refused");
    assert!(2 * refused >= total, "{refused} of {total} refused");
}

/// AW.70: a track declaring the cap, 48 kHz stereo and mono. Every packet,
/// the most blocks the cap states and a few MiB of random or damaged bytes,
/// decodes from a fresh decoder within its state and two times the cap plus
/// a block (audio.md section 9), whatever it answers.
#[test]
fn a_track_at_the_cap_holds_a_packet_to_twice_the_cap_and_a_block() {
    use guac_bink::audio_dct::MAX_LARGEST_DECODED as CAP;
    use guac_bink::audio_dct::writer::{decoded_for, silent_block};
    let mut rng = Rng(0xa0d1_0016);
    for flags in [0x7000u16, 0x5000] {
        let p = TrackParams::new(Family::Bink2, b'g', 48_000, flags, CAP).unwrap();
        let bound = Decoder::state_bytes(&p) + 2 * (CAP as usize + p.block_bytes() as usize);
        let most = p.max_blocks() as usize;
        assert!(
            decoded_for(&p, most) > CAP,
            "{flags:#x}: the last block is partial"
        );
        let silent = packet(CAP, &vec![silent_block(&p); most]);
        let mut inputs = vec![silent.clone()];
        for _ in 0..cases(4) {
            let mut bad = silent.clone();
            damage(&mut rng, &mut bad);
            inputs.push(bad);
            let len = 4 * (1 + rng.below(1 << 20));
            let mut bytes = rng.bytes(len);
            let decoded = if rng.below(2) == 0 {
                CAP
            } else {
                1 + rng.below(CAP as usize) as u32
            };
            bytes[..4].copy_from_slice(&decoded.to_le_bytes());
            inputs.push(bytes);
        }
        let mut zeros = vec![0u8; 1 << 20];
        zeros[..4].copy_from_slice(&CAP.to_le_bytes());
        inputs.push(zeros);
        for (i, bad) in inputs.iter().enumerate() {
            let mut d = Decoder::new(p.clone());
            let mut out = Vec::new();
            let mut result = None;
            let peak = peak_heap_of(|| {
                result = Some(panic::catch_unwind(AssertUnwindSafe(|| {
                    d.decode_packet(black_box(bad), &mut out)
                })));
            });
            let result = result
                .unwrap()
                .unwrap_or_else(|_| panic!("{flags:#x} case {i}: panicked"));
            assert!(
                peak <= bound,
                "{flags:#x} case {i} ({} bytes): {peak} heap bytes past {bound}",
                bad.len()
            );
            match (i, result) {
                (0, Ok(n)) => assert_eq!(n, most * p.block_len() * p.channels()),
                (0, Err(e)) => panic!("{flags:#x}: the cap's silent packet refused: {e}"),
                (_, Err(_)) => assert!(out.is_empty(), "{flags:#x} case {i}: refused with output"),
                (_, Ok(_)) => {}
            }
        }
    }
}

/// Through the crate's seam: opening allocates next to nothing, and the
/// first packet takes the decoder's state (sized by `N` and `C` alone) plus
/// its output.
#[test]
fn opening_and_the_first_packet_stay_within_the_state_bound() {
    let mut rng = Rng(0xa0d1_0014);
    for &(rate, flags, most) in &SHAPES {
        let p = params(rate, flags, most);
        let bytes = Movie::new(Family::Bink2, b'g', 16, 16)
            .track(TrackSpec::new(flags, rate as u16, 0, p.largest_decoded()))
            .frame(FrameSpec::new(true, vec![], vec![0; 4]))
            .build();
        let h = Header::read(&bytes, bytes.len() as u64).unwrap();
        let pkt = random_packet(&mut rng, &p, most);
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
