//! The DCT decoder's unit tests, on packets built in code from audio.md's
//! syntax with [`super::writer`]; expected values come from the page's
//! formulas, computed here.

use std::f64::consts::PI;

use super::transform::tests::{Rng, direct};
use super::writer::{
    self, Block, Channel, HeadValue, Run, RunLength, bitstream, channel, decoded_for, packet,
    short_runs, silent_block, silent_channel,
};
use super::*;
use crate::bits::{BitReader, BitWriter};
use crate::tables;

const TABLES: &str = include_str!("../../../../docs/native/bink/tables/audio.tables");

const MONO: u16 = 0x5000;
const STEREO: u16 = 0x7000;

fn params(rate: u32, flags: u16) -> TrackParams {
    TrackParams::new(Family::Bink1, b'i', rate, flags, MAX_LARGEST_DECODED)
        .unwrap_or_else(|e| panic!("{e}"))
}

fn decoder(rate: u32, flags: u16) -> Decoder {
    Decoder::new(params(rate, flags))
}

/// One channel record read on its own (after a block's two lead bits):
/// the coefficients and the bits the record took.
fn read_one(p: &TrackParams, ch: &Channel) -> Result<(Vec<f32>, u64), Error> {
    let mut w = BitWriter::new();
    writer::write_block(&mut w, &Block::new(vec![ch.clone()]));
    let used = w.len_bits() - 2;
    let bytes = w.finish_words();
    let mut r = BitReader::new(&bytes, Layer::Audio);
    r.skip(2).unwrap();
    let mut x = vec![f32::NAN; p.transform_size()];
    read_channel(&mut r, p, &mut x)?;
    assert_eq!(r.position() - 2, used, "the record's bits, all read");
    Ok((x, used))
}

/// Decodes into a buffer already holding samples, as a player reusing one
/// would: the count answered is this packet's alone and what was there stays.
fn decode(d: &mut Decoder, pkt: &[u8]) -> Vec<f32> {
    let mut out = vec![7.0f32; 3];
    let n = d
        .decode_packet(pkt, &mut out)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(n, out.len() - 3, "the count is what this packet appended");
    assert_eq!(out[..3], [7.0; 3], "what was there stays");
    out.split_off(3)
}

fn refusal(d: &mut Decoder, pkt: &[u8]) -> Error {
    let mut out = vec![9.0f32; 3];
    let e = d
        .decode_packet(pkt, &mut out)
        .expect_err("decoded a packet it should refuse");
    assert_eq!(out, vec![9.0; 3], "a refused packet appends nothing");
    e
}

/// A block whose channels each carry one coefficient `k` of magnitude `a`
/// at scale index `scale` (and the head values given).
fn tone(p: &TrackParams, k: usize, a: i32, scale: u8, head: [HeadValue; 2]) -> Block {
    let width = 32 - a.unsigned_abs().leading_zeros();
    Block::new(
        (0..p.channels())
            .map(|c| channel(p, head, scale, &[(k + c, a)], width))
            .collect(),
    )
}

fn one_block_packet(p: &TrackParams, b: Block) -> Vec<u8> {
    packet(decoded_for(p, 1), &[b])
}

// Tables and track parameters (audio.md section 2).

#[test]
fn the_codec_tables_are_the_pages() {
    tables::assert_table(TABLES, "critical_freqs", &CRITICAL_FREQS);
    tables::assert_table(TABLES, "run_lengths", &RUN_LENGTHS);
}

#[test]
fn band_starts_equal_the_pages_tables_at_the_disc_rates() {
    for (rate, name, n) in [
        (32_000, "bands_32000", 1024),
        (44_100, "bands_44100", 2048),
        (48_000, "bands_48000", 2048),
    ] {
        let p = params(rate, MONO);
        assert_eq!(p.transform_size(), n, "{rate}");
        assert_eq!(p.band_count(), 25, "{rate}");
        let starts: Vec<u16> = p.band_starts().iter().map(|&b| b as u16).collect();
        tables::assert_table(TABLES, name, &starts);
    }
}

#[test]
fn the_band_count_rule_at_low_rates() {
    // 8,000 Hz: half 4,000, and F[17] = 4,400 is the first at or over it.
    let p = params(8_000, MONO);
    assert_eq!((p.transform_size(), p.band_count()), (512, 18));
    let s = p.band_starts();
    assert_eq!(s.len(), 19);
    // 100·512/4000 = 12.8, 200·512/4000 = 25.6 → 24 (bit 0 cleared),
    // 3700·512/4000 = 473.6 → 472, then N.
    assert_eq!((s[0], s[1], s[2], s[3]), (2, 12, 24, 38));
    assert_eq!((s[17], s[18]), (472, 512));
    // Exactly at an edge: half 100 ≤ F[0], one band; half 101, two.
    let p = params(200, MONO);
    assert_eq!(p.band_starts(), &[2, 512]);
    let p = params(201, MONO);
    assert_eq!(p.band_starts(), &[2, 506, 512]);
    // half = (rate + 1) / 2: 15,500 ≤ F[23] at 31,000 and 30,999; not 31,001.
    assert_eq!(params(30_999, MONO).band_count(), 24);
    assert_eq!(params(31_000, MONO).band_count(), 24);
    assert_eq!(params(31_001, MONO).band_count(), 25);
    for rate in [1, 7, 4_000, 11_025, 22_050, 65_535] {
        let p = params(rate, MONO);
        let s = p.band_starts();
        assert!(s.windows(2).all(|w| w[0] < w[1]), "{rate}: {s:?}");
    }
}

#[test]
fn the_transform_size_follows_the_rate() {
    for (rate, n, ov, l) in [
        (1, 512, 32, 480),
        (22_049, 512, 32, 480),
        (22_050, 1024, 64, 960),
        (44_099, 1024, 64, 960),
        (44_100, 2048, 128, 1920),
        (65_535, 2048, 128, 1920),
    ] {
        let p = params(rate, STEREO);
        assert_eq!(
            (p.transform_size(), p.overlap(), p.block_len(), p.channels()),
            (n, ov, l, 2),
            "{rate}"
        );
    }
    assert_eq!(params(48_000, MONO).channels(), 1);
}

#[test]
fn every_coefficient_takes_its_bands_scale_at_every_shape() {
    // The decoder's band cursor (section 5.3) against b(q) at every
    // coefficient, the last band included, in short runs and in 512-long
    // runs that cross band starts mid-run. NB 1 at 200 Hz, 18 at 8,000, 23
    // at 22,050 and 25 at the disc rates.
    for rate in [48_000, 44_100, 32_000, 22_050, 8_000, 200] {
        let p = params(rate, MONO);
        let n = p.transform_size();
        // Distinct a band, so a wrong band shows as a wrong scale.
        let index = |b: usize| (3 * b) as u8;
        let ones: Vec<(usize, i32)> = (2..n).map(|q| (q, 1)).collect();
        let long: Vec<Run> = (0..(n - 2).div_ceil(512))
            .map(|i| {
                let at = 2 + 512 * i;
                Run::new(RunLength::Long(15), 1, vec![1; (at + 512).min(n) - at])
            })
            .collect();
        for (what, runs) in [("short", short_runs(&p, &ones, 1)), ("long", long)] {
            let mut ch = silent_channel(&p);
            ch.scales = (0..p.band_count()).map(index).collect();
            ch.runs = runs;
            let (x, _) = read_one(&p, &ch).unwrap();
            for (q, &v) in x.iter().enumerate().skip(2) {
                assert_eq!(
                    v,
                    p.scale(u32::from(index(p.band_of(q)))),
                    "{rate} Hz, {what} runs: coefficient {q}"
                );
            }
        }
    }
}

#[test]
fn a_coefficient_belongs_to_the_last_band_starting_at_or_below_it() {
    let p = params(48_000, MONO);
    assert_eq!(p.band_of(2), 0);
    assert_eq!(p.band_of(7), 0);
    assert_eq!(p.band_of(8), 1);
    assert_eq!(p.band_of(1321), 23);
    assert_eq!(p.band_of(1322), 24);
    assert_eq!(p.band_of(2047), 24);
}

#[test]
fn the_gain_and_the_scale_table() {
    let p = params(48_000, MONO);
    assert_eq!(p.gain(), (2048f64.sqrt() / 32_768.0) as f32);
    assert!((f64::from(p.gain()) - 0.001_381_067_9).abs() < 1e-10);
    assert_eq!(
        params(32_000, MONO).gain(),
        (1024f64.sqrt() / 32_768.0) as f32
    );
    assert_eq!(
        SCALE_STEP,
        "0.15289164787221953823".parse::<f32>().unwrap(),
        "the page's step as the nearest single"
    );
    // Q[i] is 10^(0.0664 i) times G: a 0.664 dB step. What the table means,
    // not how it rounds: an exponent kept in double lands nearer this than
    // the page's order does, so the next test pins the order.
    for i in [0u32, 1, 17, 60, 94, 95] {
        let want = 10f64.powf(0.0664 * f64::from(i)) * f64::from(p.gain());
        let got = f64::from(p.scale(i));
        assert!(
            ((got - want) / want).abs() < 2e-6,
            "Q[{i}] {got} against {want}"
        );
    }
    assert_eq!(p.scale(0), p.gain());
    // Past 95 clamps.
    for i in [96, 97, 200, 255, u32::MAX] {
        assert_eq!(p.scale(i), p.scale(95), "{i}");
    }
    assert!(p.scale(94) < p.scale(95));
}

#[test]
fn the_scale_table_is_the_pages_rounding_order_bit_for_bit() {
    // Section 2 written out: Q[i] = f32(f32(exp(f32(f32(i) · f32(step)))) · G),
    // the step parsed from the page's digits. The exp is double rounded once,
    // which the page allows; both sides call the same one.
    let step: f32 = "0.15289164787221953823".parse().unwrap();
    // At N 1024, G is 2^-10 and its product never rounds, so N 2048 and 512
    // are what pin the last rounding.
    assert_eq!(params(32_000, MONO).gain(), 1.0 / 1024.0);
    for rate in [48_000, 32_000, 8_000] {
        let p = params(rate, MONO);
        for i in 0..=95u32 {
            let e = f64::from(i as f32 * step).exp() as f32;
            assert_eq!(
                p.scale(i).to_bits(),
                (e * p.gain()).to_bits(),
                "Q[{i}] at {rate} Hz"
            );
        }
    }
}

#[test]
fn the_smallest_block_is_the_pages_608_bits_at_48_khz_stereo() {
    let p = params(48_000, STEREO);
    assert_eq!(p.min_block_bits(), 608);
    // The silent block is that block: two lead bits, then a channel
    // 58 + 200 + 4·9 bits.
    assert_eq!(bitstream(&[silent_block(&p)]).len() * 8, 608);
    let p = params(32_000, MONO);
    // 2 + 58 + 200 + 2·9 = 278 → 288.
    assert_eq!(p.min_block_bits(), 288);
    assert_eq!(bitstream(&[silent_block(&p)]).len() * 8, 288);
}

// Refusals by name (sections 2 and 9).

#[test]
fn revisions_without_the_pages_bitstream_are_refused_by_name() {
    let open = |family, rev| TrackParams::new(family, rev, 48_000, MONO, 8);
    for (family, rev) in [
        (Family::Bink1, b'i'),
        (Family::Bink2, b'f'),
        (Family::Bink2, b'g'),
        (Family::Bink2, b'i'),
    ] {
        open(family, rev).unwrap_or_else(|e| panic!("{e}"));
    }
    let e = open(Family::Bink1, b'b').unwrap_err();
    assert_eq!(
        (e.layer(), e.field(), e.kind()),
        (
            Layer::Audio,
            "revision",
            &Kind::Unsupported("the revision b audio bitstream")
        )
    );
    for rev in *b"noz" {
        let e = open(Family::Bink2, rev).unwrap_err();
        assert_eq!(
            e.kind(),
            &Kind::Unsupported("Bink Audio 2"),
            "{}",
            rev as char
        );
    }
    for (family, rev) in [
        (Family::Bink1, b'k'),
        (Family::Bink1, b'f'),
        (Family::Bink2, b'h'),
        (Family::Bink2, b'm'),
        (Family::Bink2, b'b'),
        (Family::Bink2, b'N'),
    ] {
        let e = open(family, rev).unwrap_err();
        assert_eq!(
            e.kind(),
            &Kind::UnsupportedRevision {
                family,
                revision: rev
            }
        );
    }
}

#[test]
fn rdft_unknown_flag_bits_and_a_rate_outside_the_field_are_refused_by_name() {
    let open = |rate, flags| TrackParams::new(Family::Bink2, b'g', rate, flags, 8);
    for flags in [0x0000, 0x2000, 0x4000, 0x6000] {
        let e = open(48_000, flags).unwrap_err();
        assert_eq!(
            (e.field(), e.kind()),
            ("track flags", &Kind::Unsupported("RDFT audio")),
            "{flags:#x}"
        );
    }
    for flags in [0x1001, 0x5800, 0x9000, 0xf000, 0x7fff] {
        let e = open(48_000, flags).unwrap_err();
        assert_eq!(
            e.kind(),
            &Kind::Unsupported("a track flag bit outside 0x7000"),
            "{flags:#x}"
        );
    }
    for flags in [0x1000, 0x3000, 0x5000, 0x7000] {
        open(48_000, flags).unwrap();
    }
    for rate in [0, 65_536, u32::MAX] {
        let e = open(rate, MONO).unwrap_err();
        assert_eq!(
            (e.field(), e.kind()),
            (
                "sample rate",
                &Kind::OutOfRange {
                    value: i64::from(rate),
                    min: 1,
                    max: 65_535
                }
            )
        );
    }
}

#[test]
fn packet_lengths_under_8_or_off_a_word_are_refused() {
    let mut d = decoder(48_000, MONO);
    for len in [4usize, 5, 7] {
        let e = refusal(&mut d, &vec![0; len]);
        assert_eq!(e.field(), "packet length", "{len}");
    }
    let p = params(48_000, MONO);
    let mut pkt = one_block_packet(&p, silent_block(&p));
    pkt.extend([0, 0]);
    let e = refusal(&mut d, &pkt);
    assert_eq!(
        (e.field(), e.kind()),
        (
            "packet length",
            &Kind::Inconsistent("not a whole number of 32-bit words")
        )
    );
}

#[test]
fn a_decoded_size_over_the_headers_or_of_0_is_refused() {
    let p = TrackParams::new(Family::Bink1, b'i', 48_000, MONO, 3_840).unwrap();
    let mut d = Decoder::new(p.clone());
    let ok = one_block_packet(&p, silent_block(&p));
    decode(&mut d, &ok);
    // Each word is past 3,840 (0x0f00) in one byte alone: 0, 2 or 3 (byte 1
    // is the maximum's own, and the packet above reads it). Every byte of the
    // word counts (section 3).
    for over_by in [3_841u32, 0x0001_0000 + 3_840, 0x0100_0000 + 3_840] {
        let mut over = ok.clone();
        over[..4].copy_from_slice(&over_by.to_le_bytes());
        let e = refusal(&mut d, &over);
        assert_eq!(
            (e.field(), e.kind()),
            (
                "decoded size",
                &Kind::OutOfRange {
                    value: i64::from(over_by),
                    min: 1,
                    max: 3_840
                }
            ),
            "{over_by:#x}"
        );
        assert_eq!(d.stated_samples(), 1_920, "{over_by:#x}");
    }
    let mut zero = ok;
    zero[..4].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(refusal(&mut d, &zero).field(), "decoded size");
}

/// AW.134: a track whose header word is 0 fits no packet, so it is refused
/// when it is opened, by that field (container.md, What a reader refuses;
/// audio.md section 9, check 1), at every rate and channel shape; a word of 1
/// opens, and its packet's "outside 1 to 1" is a range that holds a value.
#[test]
fn a_track_whose_largest_decoded_packet_is_0_is_refused_when_opened() {
    for (rate, flags) in [
        (48_000, MONO),
        (44_100, STEREO),
        (32_000, STEREO),
        (200, MONO),
    ] {
        let e = TrackParams::new(Family::Bink1, b'i', rate, flags, 0).unwrap_err();
        assert_eq!(
            (e.layer(), e.field(), e.kind()),
            (
                Layer::Audio,
                "largest decoded packet",
                &Kind::OutOfRange {
                    value: 0,
                    min: 1,
                    max: 4_194_304
                }
            ),
            "{rate} Hz {flags:#x}"
        );
    }
    let p = TrackParams::new(Family::Bink1, b'i', 48_000, MONO, 1).unwrap();
    let e = refusal(
        &mut Decoder::new(p.clone()),
        &one_block_packet(&p, silent_block(&p)),
    );
    assert_eq!(
        (e.field(), e.kind()),
        (
            "decoded size",
            &Kind::OutOfRange {
                value: 3_840,
                min: 1,
                max: 1
            }
        )
    );
}

/// AW.70: the header's word is capped at 4 MiB (container.md, What a reader
/// refuses; audio.md section 9, check 1), refused by that field before
/// anything else of the track is worked out.
#[test]
fn a_largest_decoded_packet_past_4_mib_is_refused() {
    assert_eq!(MAX_LARGEST_DECODED, 4_194_304);
    let open = |word| TrackParams::new(Family::Bink2, b'i', 48_000, STEREO, word);
    for word in [1, 145_920, MAX_LARGEST_DECODED] {
        assert_eq!(open(word).unwrap().largest_decoded(), word);
    }
    for word in [MAX_LARGEST_DECODED + 1, 2 * MAX_LARGEST_DECODED, u32::MAX] {
        let e = open(word).unwrap_err();
        assert_eq!(
            (e.layer(), e.field(), e.kind()),
            (
                Layer::Audio,
                "largest decoded packet",
                &Kind::OutOfRange {
                    value: i64::from(word),
                    min: 1,
                    max: 4_194_304
                }
            ),
            "{word}"
        );
    }
}

/// At the cap a packet's output stays under twice the cap plus a block
/// (audio.md section 9): the most blocks the cap states, silent, decode to
/// 547 blocks stereo and 1,093 mono at 48 kHz; a 1 MiB packet of zeros
/// stating the cap is refused and holds no more.
#[test]
fn at_the_cap_a_packet_holds_under_twice_the_cap_and_a_block() {
    for (flags, blocks, held) in [(STEREO, 547, 8_401_920), (MONO, 1_093, 8_394_240)] {
        let p = TrackParams::new(Family::Bink2, b'g', 48_000, flags, MAX_LARGEST_DECODED).unwrap();
        let bound = 2 * (u64::from(MAX_LARGEST_DECODED) + p.block_bytes());
        assert_eq!(p.max_blocks(), blocks, "{flags:#x}");
        let silent = packet(
            MAX_LARGEST_DECODED,
            &vec![silent_block(&p); blocks as usize],
        );
        let mut out = Vec::new();
        let n = Decoder::new(p.clone())
            .decode_packet(&silent, &mut out)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(n, blocks as usize * p.block_len() * p.channels());
        let bytes = 4 * out.capacity() as u64;
        assert_eq!(bytes, held, "{flags:#x}");
        assert!(bytes <= bound, "{flags:#x}: {bytes} past {bound}");

        let mut zeros = vec![0u8; 1 << 20];
        zeros[..4].copy_from_slice(&MAX_LARGEST_DECODED.to_le_bytes());
        let mut out = Vec::new();
        Decoder::new(p.clone())
            .decode_packet(&zeros, &mut out)
            .expect_err("a megabyte of zeros");
        assert!(out.is_empty());
        let bytes = 4 * out.capacity() as u64;
        assert!(
            bytes <= bound,
            "{flags:#x}: refused holding {bytes} past {bound}"
        );
    }
}

#[test]
fn more_blocks_than_the_packet_can_hold_is_refused_before_decoding() {
    let p = params(48_000, STEREO);
    let mut d = Decoder::new(p.clone());
    // Two minimal blocks hold 2 · 608 bits; a third stated can't fit.
    let blocks = [silent_block(&p), silent_block(&p)];
    let pkt = packet(decoded_for(&p, 3), &blocks);
    let e = refusal(&mut d, &pkt);
    assert_eq!(
        (e.field(), e.kind()),
        (
            "block count",
            &Kind::OutOfRange {
                value: 3,
                min: 1,
                max: 2
            }
        )
    );
    assert!(d.work.is_none(), "refused before anything was allocated");
    let pkt = packet(decoded_for(&p, 2), &blocks);
    assert_eq!(decode(&mut d, &pkt).len(), 2 * 1920 * 2);
}

#[test]
fn the_block_count_is_the_decoded_words_whole_blocks_rounded_up() {
    let p = params(48_000, STEREO);
    let blocks = [silent_block(&p), silent_block(&p)];
    let whole = decoded_for(&p, 2);
    // Short of two whole blocks (a track's last packet) still means two.
    for decoded in [whole, whole - 4, decoded_for(&p, 1) + 4] {
        let mut d = Decoder::new(p.clone());
        let out = decode(&mut d, &packet(decoded, &blocks));
        assert_eq!(out.len(), 2 * 1920 * 2, "{decoded}");
        assert_eq!(d.stated_samples(), u64::from(decoded) / 4);
    }
    // States one block: the second is one too many.
    let mut d = Decoder::new(p.clone());
    let e = refusal(&mut d, &packet(decoded_for(&p, 1), &blocks));
    assert_eq!(
        (e.field(), e.kind()),
        (
            "block count",
            &Kind::Inconsistent("the packet holds more blocks than its decoded size states")
        )
    );
    // A whole word of padding past the last block is a block too many.
    let mut padded = packet(decoded_for(&p, 2), &blocks);
    padded.extend([0; 4]);
    assert_eq!(refusal(&mut d, &padded).field(), "block count");
    // States three, room for three, and the packet ends after two busy
    // blocks: fewer blocks than stated.
    let busy: Vec<(usize, i32)> = (2..400).map(|q| (q, 1)).collect();
    let busy_block = Block::new(vec![
        channel(&p, [HeadValue::ZERO; 2], 0, &busy, 1),
        channel(&p, [HeadValue::ZERO; 2], 0, &busy, 1),
    ]);
    let ends_early = packet(
        decoded_for(&p, 3),
        &[busy_block.clone(), busy_block.clone()],
    );
    assert!((ends_early.len() as u64 * 8 - 32) / p.min_block_bits() >= 3);
    let e = refusal(&mut d, &ends_early);
    assert_eq!(
        (e.field(), e.kind()),
        (
            "block count",
            &Kind::Inconsistent("the packet ends before the blocks its decoded size states")
        )
    );
    assert_eq!(
        e.at(),
        Some(crate::error::At::Bit(ends_early.len() as u64 * 8))
    );
}

#[test]
fn a_field_past_the_packets_end_is_refused_naming_it() {
    let p = params(48_000, MONO);
    let mut d = decoder(48_000, MONO);
    let full = one_block_packet(&p, tone(&p, 40, 3, 50, [HeadValue::ZERO; 2]));
    // Cut whole words off the end: each cut lands inside a field, until the
    // packet is too short for even a minimal block.
    for words in 1..(full.len() - 8) / 4 {
        let cut = &full[..full.len() - 4 * words];
        let e = refusal(&mut d, cut);
        if (cut.len() as u64 * 8 - 32) < p.min_block_bits() {
            // No room for one block: said so, never as "outside 1 to 0".
            assert_eq!(
                (e.field(), e.kind()),
                (
                    "packet length",
                    &Kind::Inconsistent("too short for one minimal block")
                ),
                "{words}: {e}"
            );
            assert!(!e.to_string().contains("1 to 0"), "{e}");
            continue;
        }
        assert_eq!(e.kind(), &Kind::Truncated, "{words}: {e}");
        assert!(
            [
                "head value exponent",
                "head value mantissa",
                "head value sign",
                "scale index",
                "run length",
                "run width",
                "magnitude",
                "sign",
            ]
            .contains(&e.field()),
            "{words}: {e}"
        );
        assert!(matches!(e.at(), Some(crate::error::At::Bit(b)) if b <= cut.len() as u64 * 8));
    }
}

// The block syntax (sections 3 to 5).

#[test]
fn head_values_are_mantissa_times_two_to_the_exponent_less_23_signed() {
    let p = params(48_000, MONO);
    let g = p.gain();
    for (e, m, neg, v) in [
        (23, 5, false, 5.0f32),
        (23, 5, true, -5.0),
        (0, 1 << 22, false, 0.5),
        (24, 3, true, -6.0),
        (31, 1, false, 256.0),
        (31, 0x7f_ffff, true, -(0x7f_ffff as f32) * 256.0),
        (10, 0x40_0000, false, 512.0),
        (23, 0, true, 0.0),
    ] {
        let mut ch = silent_channel(&p);
        ch.head = [HeadValue::new(e, m, neg), HeadValue::new(23, 7, false)];
        let (x, _) = read_one(&p, &ch).unwrap();
        assert_eq!(x[0], v * g, "e {e} m {m:#x} neg {neg}");
        assert_eq!(x[1], 7.0 * g);
        assert!(x[2..].iter().all(|&c| c == 0.0));
    }
}

#[test]
fn head_values_are_not_scaled_by_a_band() {
    let p = params(48_000, MONO);
    let mut ch = channel(&p, [HeadValue::new(23, 9, false); 2], 77, &[(2, 1)], 1);
    ch.scales[0] = 95;
    let (x, _) = read_one(&p, &ch).unwrap();
    assert_eq!((x[0], x[1]), (9.0 * p.gain(), 9.0 * p.gain()));
    assert_eq!(x[2], p.scale(95));
}

#[test]
fn scale_indices_past_95_clamp_in_the_bitstream() {
    let p = params(44_100, MONO);
    let at = |index: u8| {
        let ch = channel(&p, [HeadValue::ZERO; 2], index, &[(300, -2)], 2);
        read_one(&p, &ch).unwrap().0[300]
    };
    assert_eq!(at(95), -2.0 * p.scale(95));
    assert_eq!(at(96), at(95));
    assert_eq!(at(255), at(95));
    assert_eq!(at(94), -2.0 * p.scale(94));
    assert_ne!(at(94), at(95));
}

#[test]
fn a_short_run_is_8_coefficients_each_sign_right_after_its_magnitude() {
    let p = params(48_000, MONO);
    let mut ch = silent_channel(&p);
    let vals = vec![1, 0, -1, 0, 5, -7, 0, 3];
    ch.scales = (0..25).map(|b| 10 + b as u8).collect();
    ch.runs = vec![Run::new(RunLength::Short, 3, vals.clone())];
    ch.runs.extend(short_runs(&p, &[], 1).into_iter().skip(1));
    let (x, used) = read_one(&p, &ch).unwrap();
    // Coefficients 2..10: 2..8 in band 0 and 8, 9 in band 1.
    for (i, &v) in vals.iter().enumerate() {
        let q = 2 + i;
        let s = p.scale(10 + p.band_of(q) as u32);
        assert_eq!(x[q], s * v as f32, "coefficient {q}");
    }
    // 58 + 200 head and scale bits, 5 + 8·3 + 5 signs, then 255 zero runs.
    assert_eq!(used, 58 + 200 + 5 + 24 + 5 + 255 * 5);
}

#[test]
fn a_zero_width_run_reads_nothing_more() {
    let p = params(48_000, MONO);
    let silent = read_one(&p, &silent_channel(&p)).unwrap();
    assert!(silent.0.iter().all(|&c| c == 0.0));
    // Four long runs of 9 bits each, nothing after the width.
    assert_eq!(silent.1, 58 + 200 + 4 * 9);
    let mut ch = silent_channel(&p);
    ch.runs = vec![
        Run::zero(RunLength::Short),
        Run::new(RunLength::Short, 1, vec![1, 0, 0, 0, 0, 0, 0, 1]),
    ];
    ch.runs.extend(short_runs(&p, &[], 1).into_iter().skip(2));
    let (x, _) = read_one(&p, &ch).unwrap();
    assert!(x[2..10].iter().all(|&c| c == 0.0));
    assert_eq!((x[10], x[17]), (p.scale(0), p.scale(0)));
}

#[test]
fn a_long_run_is_8_times_its_table_entry() {
    let p = params(48_000, MONO);
    for code in 0..16u8 {
        let count = 8 * usize::from(RUN_LENGTHS[usize::from(code)]);
        let mut ch = silent_channel(&p);
        // One run of `count`, all magnitude 1, then a marked coefficient.
        ch.runs = vec![Run::new(RunLength::Long(code), 1, vec![1; count])];
        let rest = short_runs(&p, &[(2 + count, 1)], 2);
        // short_runs starts at 2; keep the ones from 2 + count on.
        ch.runs.extend(rest.into_iter().skip(count / 8));
        let (x, _) = read_one(&p, &ch).unwrap();
        assert!(
            x[2..2 + count].iter().all(|&c| c == p.scale(0)),
            "code {code}"
        );
        assert_eq!(x[2 + count], p.scale(0), "code {code}: the next run");
        assert_eq!(x[3 + count], 0.0, "code {code}");
    }
}

#[test]
fn the_last_run_is_cut_at_the_transform_size() {
    // 8,000 Hz: N = 512, so a long run of 512 from coefficient 2 covers 510.
    let p = params(8_000, MONO);
    let mut ch = silent_channel(&p);
    ch.runs = vec![Run::new(RunLength::Long(15), 2, vec![-3; 510])];
    let (x, used) = read_one(&p, &ch).unwrap();
    assert!(x[2..].iter().all(|&c| c == -3.0 * p.scale(0)));
    assert_eq!(used, 58 + 8 * 18 + 9 + 510 * 3);
    // A short run cut too: 2..506 in short runs, then one of 6.
    let p = params(48_000, MONO);
    let mut ch = silent_channel(&p);
    ch.runs = vec![Run::zero(RunLength::Long(15)); 3];
    ch.runs.extend((0..63).map(|_| Run::zero(RunLength::Short)));
    ch.runs.push(Run::new(RunLength::Short, 1, vec![1; 6]));
    let (x, _) = read_one(&p, &ch).unwrap();
    assert!(x[2042..].iter().all(|&c| c == p.scale(0)));
    assert!(x[..2042].iter().all(|&c| c == 0.0));
}

#[test]
fn a_run_crossing_a_band_start_switches_scale_at_that_coefficient() {
    let p = params(48_000, MONO);
    // bands_48000: 2 8 16 24 ... A long run of 16 from 2 covers 2..18,
    // crossing the starts at 8 and 16.
    let mut ch = silent_channel(&p);
    ch.scales = (0..25).map(|b| (3 * b) as u8).collect();
    ch.runs = vec![Run::new(RunLength::Long(0), 1, vec![1; 16])];
    let rest = short_runs(&p, &[], 1);
    ch.runs.extend(rest.into_iter().skip(2));
    let (x, _) = read_one(&p, &ch).unwrap();
    let want: Vec<f32> = (2..18)
        .map(|q| {
            p.scale(if q < 8 {
                0
            } else if q < 16 {
                3
            } else {
                6
            })
        })
        .collect();
    assert_eq!(x[2..18], want[..]);
    // After a zero-width run that skips a band start, the next run's band
    // catches up: 24..32 is band 3.
    let mut ch = silent_channel(&p);
    ch.scales = (0..25).map(|b| (3 * b) as u8).collect();
    ch.runs = vec![
        Run::zero(RunLength::Long(0)),
        Run::zero(RunLength::Short),
        Run::new(RunLength::Short, 1, vec![1; 8]),
    ];
    ch.runs.extend(short_runs(&p, &[], 1).into_iter().skip(4));
    let (x, _) = read_one(&p, &ch).unwrap();
    assert_eq!(x[26], p.scale(9));
    assert_eq!(x[33], p.scale(9), "34 starts band 4");
}

#[test]
fn the_lead_bits_are_read_once_a_block_and_ignored() {
    let p = params(48_000, STEREO);
    let mut b = tone(&p, 100, 5, 40, [HeadValue::ZERO; 2]);
    let plain = decode(
        &mut Decoder::new(p.clone()),
        &one_block_packet(&p, b.clone()),
    );
    for lead in 1..4 {
        b.lead = lead;
        let got = decode(
            &mut Decoder::new(p.clone()),
            &one_block_packet(&p, b.clone()),
        );
        assert_eq!(got, plain, "lead {lead}");
    }
}

#[test]
fn each_block_aligns_to_32_bits_from_the_packets_start_whatever_the_padding() {
    let p = params(44_100, MONO);
    let b1 = tone(&p, 200, 3, 40, [HeadValue::ZERO; 2]);
    let b2 = tone(&p, 333, -6, 45, [HeadValue::new(20, 99, true); 2]);
    let zeros = packet(decoded_for(&p, 2), &[b1.clone(), b2.clone()]);
    // The same blocks with the padding after each set to ones.
    let mut w = BitWriter::new();
    w.put(32, decoded_for(&p, 2));
    for b in [&b1, &b2] {
        writer::write_block(&mut w, b);
        assert!(
            !w.len_bits().is_multiple_of(32),
            "the test needs padding to fill"
        );
        while !w.len_bits().is_multiple_of(32) {
            w.put_bit(true);
        }
    }
    let ones = w.finish();
    assert_eq!(ones.len(), zeros.len());
    assert_ne!(ones, zeros);
    let a = decode(&mut Decoder::new(p.clone()), &zeros);
    let b = decode(&mut Decoder::new(p.clone()), &ones);
    assert_eq!(a, b);
    // And the second block is the second block: decoded alone after the
    // first, it gives the same samples.
    let mut d = Decoder::new(p.clone());
    let mut each = decode(&mut d, &one_block_packet(&p, b1));
    each.extend(decode(&mut d, &one_block_packet(&p, b2)));
    assert_eq!(a, each);
}

#[test]
fn a_packet_of_several_blocks_is_those_blocks_in_order() {
    for (rate, flags) in [(48_000, STEREO), (32_000, MONO), (11_025, STEREO)] {
        let p = params(rate, flags);
        let blocks: Vec<Block> = (0..4)
            .map(|i| {
                tone(
                    &p,
                    10 + 37 * i,
                    1 + i as i32,
                    30 + i as u8,
                    [HeadValue::ZERO; 2],
                )
            })
            .collect();
        let together = decode(
            &mut Decoder::new(p.clone()),
            &packet(decoded_for(&p, 4), &blocks),
        );
        assert_eq!(together.len(), 4 * p.block_len() * p.channels());
        let mut d = Decoder::new(p.clone());
        let mut apart = Vec::new();
        for b in &blocks {
            apart.extend(decode(&mut d, &one_block_packet(&p, b.clone())));
        }
        assert_eq!(together, apart, "{rate}");
        assert_eq!(d.stated_samples(), 4 * p.block_len() as u64);
    }
}

// The transform and the crossfade (sections 6 and 7).

/// The check on the decoder's FFT route: the page's sum, rounded to f32.
fn y_of(x: &[f32]) -> Vec<f32> {
    direct(x).into_iter().map(|v| v as f32).collect()
}

#[test]
fn the_crossfade_weights_count_over_interleaved_samples() {
    let ov = 8;
    let l = 24;
    // Tail all 1, new block all 0: each sample is the tail's weight.
    for channels in [1usize, 2] {
        let mut out = vec![f32::NAN; l * channels];
        for c in 0..channels {
            let y = vec![0.0f32; l + ov];
            let mut tail = vec![1.0f32; ov];
            crossfade(&y, &mut tail, false, c, channels, &mut out);
        }
        let w = (ov * channels) as f32;
        for k in 0..ov {
            for c in 0..channels {
                let j = (c + k * channels) as f32;
                assert_eq!(
                    out[k * channels + c],
                    (w - j) / w,
                    "C {channels} c {c} k {k}"
                );
            }
        }
        assert!(out[ov * channels..].iter().all(|&v| v == 0.0));
    }
    // Mono k/OV; stereo left k/OV, right (2k + 1)/(2 OV): half a step later.
    let mut out = vec![0.0; l * 2];
    let y = vec![1.0f32; l + ov];
    for c in 0..2 {
        crossfade(&y, &mut vec![0.0; ov], false, c, 2, &mut out);
    }
    assert_eq!((out[0], out[1]), (0.0, 1.0 / 16.0));
    assert_eq!((out[2], out[3]), (1.0 / 8.0, 3.0 / 16.0));
    let mut out = vec![0.0; l];
    crossfade(&y, &mut vec![0.0; ov], false, 0, 1, &mut out);
    assert_eq!(
        (out[0], out[1], out[7], out[8]),
        (0.0, 1.0 / 8.0, 7.0 / 8.0, 1.0)
    );
}

#[test]
fn the_crossfade_rounds_in_the_pages_order() {
    // Section 7's written order, f32(f32(f32(T·(W − j)) + f32(y·j)) / W), at
    // every OV, mono and stereo: pinned for traceability, not accuracy.
    let mut rng = Rng(0xc055_fade);
    for ov in [32usize, 64, 128] {
        let l = 15 * ov;
        for channels in [1usize, 2] {
            for c in 0..channels {
                let y: Vec<f32> = (0..l + ov).map(|_| rng.unit()).collect();
                let t: Vec<f32> = (0..ov).map(|_| rng.unit()).collect();
                let mut tail = t.clone();
                let mut out = vec![f32::NAN; l * channels];
                crossfade(&y, &mut tail, false, c, channels, &mut out);
                let w = (ov * channels) as f32;
                for k in 0..l {
                    let want = if k < ov {
                        let j = (c + k * channels) as f32;
                        ((t[k] * (w - j)) + (y[k] * j)) / w
                    } else {
                        y[k]
                    };
                    assert_eq!(
                        out[k * channels + c].to_bits(),
                        want.to_bits(),
                        "OV {ov} C {channels} channel {c} sample {k}"
                    );
                }
                assert_eq!(tail[..], y[l..]);
            }
        }
    }
}

#[test]
fn the_first_block_passes_through_and_every_block_keeps_its_raw_tail() {
    let ov = 4;
    let y: Vec<f32> = (0..16).map(|i| i as f32 + 0.5).collect();
    let mut tail = vec![-1.0f32; ov];
    let mut out = vec![0.0f32; 12];
    crossfade(&y, &mut tail, true, 0, 1, &mut out);
    assert_eq!(out, y[..12].to_vec(), "unfaded: no fade-in from silence");
    assert_eq!(tail, y[12..].to_vec());
    let y2 = vec![0.0f32; 16];
    crossfade(&y2, &mut tail, false, 0, 1, &mut out);
    assert_eq!(tail, vec![0.0; 4], "the raw transform output, not a blend");
    assert_eq!(out[0], 12.5, "weight 1 on the old tail at n = 0");
}

#[test]
fn a_synthetic_tone_is_the_pages_formula_sample_for_sample() {
    // One coefficient k of magnitude a at scale index s in each channel
    // (k + 1 on the right) and a DC head value: y[n] = (2/N)(X[0] + X[k]
    // cos(πk(2n + 1)/(2N))), then the crossfade with the last block's tail.
    for (rate, flags) in [(48_000, STEREO), (44_100, MONO), (32_000, STEREO)] {
        let p = params(rate, flags);
        let (n, ov, l, cc) = (p.transform_size(), p.overlap(), p.block_len(), p.channels());
        let (k, a, s) = (37usize, 5i32, 60u8);
        let head = [HeadValue::new(20, 3_000, false), HeadValue::ZERO];
        let mut d = Decoder::new(p.clone());
        let b1 = tone(&p, k, a, s, head);
        let b2 = tone(&p, k, -a, s, head);
        let out = decode(&mut d, &packet(decoded_for(&p, 2), &[b1, b2]));
        let x0 = 3_000.0 * 2f32.powi(-3) * p.gain();
        let ys: Vec<Vec<Vec<f32>>> = [a, -a]
            .iter()
            .map(|&amp| {
                (0..cc)
                    .map(|c| {
                        let xk = p.scale(u32::from(s)) * amp as f32;
                        (0..n)
                            .map(|i| {
                                let ang = PI * ((k + c) * (2 * i + 1)) as f64 / (2 * n) as f64;
                                (2.0 / n as f64 * (f64::from(x0) + f64::from(xk) * ang.cos()))
                                    as f32
                            })
                            .collect()
                    })
                    .collect()
            })
            .collect();
        let w = (ov * cc) as f32;
        let mut worst = 0.0f32;
        for (b, y) in ys.iter().enumerate() {
            for i in 0..l {
                for c in 0..cc {
                    let want = if b == 0 || i >= ov {
                        y[c][i]
                    } else {
                        let j = (c + i * cc) as f32;
                        (ys[0][c][l + i] * (w - j) + y[c][i] * j) / w
                    };
                    let got = out[(b * l + i) * cc + c];
                    worst = worst.max((got - want).abs());
                }
            }
        }
        // The sum's f64 rounding against the FFT's, both rounded to f32 once:
        // a few ulps at most where samples reach 0.07.
        assert!(worst <= 3e-8, "{rate} {flags:#x}: {worst:e}");
    }
}

#[test]
fn a_decoded_channel_is_the_direct_transform_of_its_coefficients() {
    let p = params(48_000, STEREO);
    let mut rng = Rng(0xb10c);
    let coeffs: Vec<(usize, i32)> = (0..60)
        .map(|_| {
            (
                2 + (rng.next() % 2046) as usize,
                (rng.next() % 200) as i32 - 100,
            )
        })
        .collect();
    let ch = channel(
        &p,
        [
            HeadValue::new(22, 12_345, true),
            HeadValue::new(21, 777, false),
        ],
        33,
        &coeffs,
        8,
    );
    let (x, _) = read_one(&p, &ch).unwrap();
    let out = decode(
        &mut Decoder::new(p.clone()),
        &one_block_packet(&p, Block::new(vec![ch.clone(), ch])),
    );
    let y = y_of(&x);
    for i in 0..p.block_len() {
        for c in 0..2 {
            let got = out[i * 2 + c];
            assert!((got - y[i]).abs() <= 1e-7 * y[i].abs().max(1.0), "{i}");
        }
    }
}

// The state between packets (sections 1 and 8).

fn three_packets(p: &TrackParams) -> [Vec<u8>; 3] {
    [
        one_block_packet(p, tone(p, 50, 9, 50, [HeadValue::ZERO; 2])),
        one_block_packet(p, tone(p, 90, -4, 55, [HeadValue::new(21, 5, true); 2])),
        one_block_packet(p, tone(p, 700, 2, 70, [HeadValue::ZERO; 2])),
    ]
}

#[test]
fn a_frame_without_a_packet_leaves_the_state_alone() {
    let p = params(48_000, STEREO);
    let [a, b, c] = three_packets(&p);
    let mut d = Decoder::new(p.clone());
    decode(&mut d, &a);
    // no packet in this frame: nothing is called
    let skipped = decode(&mut d, &c);
    let mut fresh = Decoder::new(p.clone());
    decode(&mut fresh, &a);
    assert_eq!(skipped, decode(&mut fresh, &c));
    let mut other = Decoder::new(p.clone());
    decode(&mut other, &a);
    decode(&mut other, &b);
    assert_ne!(
        skipped,
        decode(&mut other, &c),
        "the crossfade reads the last block decoded"
    );
}

#[test]
fn a_reset_starts_unfaded_and_restarts_the_stated_count() {
    let p = params(48_000, STEREO);
    let [a, b, _] = three_packets(&p);
    let mut d = Decoder::new(p.clone());
    decode(&mut d, &a);
    assert_eq!(d.stated_samples(), 1920);
    d.reset();
    assert_eq!(d.stated_samples(), 0);
    let after = decode(&mut d, &b);
    assert_eq!(after, decode(&mut Decoder::new(p.clone()), &b));
    assert_eq!(d.stated_samples(), 1920);
    let mut on = Decoder::new(p.clone());
    decode(&mut on, &a);
    assert_ne!(after, decode(&mut on, &b));
    // Through the trait too, into one buffer: each count is what that packet
    // appended.
    let mut boxed: Box<dyn AudioDecoder> = Box::new(Decoder::new(p.clone()));
    let mut out = Vec::new();
    let first = boxed
        .decode(&AudioPacket::new(&a).unwrap(), &mut out)
        .unwrap();
    assert_eq!(first, out.len());
    boxed.reset();
    assert_eq!(boxed.stated_samples(), 0);
    let n = boxed
        .decode(&AudioPacket::new(&b).unwrap(), &mut out)
        .unwrap();
    assert_eq!(n, after.len(), "the count is what this packet appended");
    assert_eq!(out[first..], after[..]);
    assert_eq!((boxed.channels(), boxed.sample_rate()), (2, 48_000));
}

/// audio.md section 8, After a seek, as the player's rule reads: reset (the
/// first-block flag set), find packet `m` holding sample `s` (the last whose
/// first sample on the clock is at most `s`), decode the packet before it
/// and throw its samples away, then decode from `m` on and drop what comes
/// before `s`. Answers the samples from `s` on, interleaved.
fn after_a_seek(d: &mut Decoder, packets: &[Vec<u8>], clock: &[usize], s: usize) -> Vec<f32> {
    d.reset();
    let m = clock.iter().rposition(|&c| c <= s).unwrap();
    if m > 0 {
        decode(d, &packets[m - 1]);
    }
    let mut out = Vec::new();
    for p in &packets[m..] {
        out.extend(decode(d, p));
    }
    out.split_off((s - clock[m]) * d.params().channels())
}

/// AW.174: after a seek to any sample `s`, the rule in [`after_a_seek`]
/// gives every sample from `s` on as a continuous decode gives it, bit for
/// bit, on a built stereo track of seven packets of 4, 1, 2, 1, 1, 3 and 1
/// blocks, each block a tone of its own. The seek points sit at a packet's
/// first sample and inside its crossfade (where the priming packet's tail
/// is read), inside the track's first packet (where nothing primes and the
/// flag alone keeps the first block unfaded), inside a packet's later
/// blocks and at the track's last sample. One decoder serves every seek,
/// after the whole track, so a stale tail would show.
#[test]
fn a_seek_primed_with_the_packet_before_plays_the_continuous_decode() {
    let p = params(48_000, STEREO);
    let (l, ov, c) = (p.block_len(), p.overlap(), p.channels());
    let mut salt = 0;
    let packets: Vec<Vec<u8>> = [4, 1, 2, 1, 1, 3, 1]
        .iter()
        .map(|&n| {
            let blocks: Vec<Block> = (0..n)
                .map(|_| {
                    salt += 1;
                    let head = [HeadValue::new(20, 1 << 22, salt % 2 == 0), HeadValue::ZERO];
                    tone(
                        &p,
                        3 + 11 * salt,
                        5 + salt as i32 % 3,
                        50 + salt as u8,
                        head,
                    )
                })
                .collect();
            packet(decoded_for(&p, n), &blocks)
        })
        .collect();
    let mut d = Decoder::new(p.clone());
    let (mut whole, mut clock) = (Vec::new(), Vec::new());
    for pk in &packets {
        clock.push(whole.len() / c);
        whole.extend(decode(&mut d, pk));
    }
    assert_eq!(clock, [0, 4 * l, 5 * l, 7 * l, 8 * l, 9 * l, 12 * l]);
    let end = whole.len() / c;
    let seeks = [
        0,
        7,
        ov - 1,
        ov,
        l + 3,
        clock[1],
        clock[1] + 5,
        clock[1] + ov - 1,
        clock[1] + ov,
        clock[2] - 1,
        clock[3],
        clock[3] - l + 2,
        clock[5] + 70,
        clock[5] + 2 * l + 1,
        clock[6],
        end - 1,
    ];
    for s in seeks {
        let got = after_a_seek(&mut d, &packets, &clock, s);
        let want = &whole[s * c..];
        assert_eq!(got.len(), want.len(), "seek to {s}");
        let unequal = got
            .iter()
            .zip(want)
            .position(|(a, b)| a.to_bits() != b.to_bits());
        assert_eq!(unequal, None, "seek to {s}: first unequal value");
    }
}

#[test]
fn a_refused_packet_leaves_the_state_as_it_was() {
    let p = params(48_000, STEREO);
    let [a, b, c] = three_packets(&p);
    let mut want = Decoder::new(p.clone());
    decode(&mut want, &a);
    let want_c = decode(&mut want, &c);
    // b's block decodes whole before the refusal: stated as no block at all
    // past it (decoded 1 block, a second block follows).
    let mut two = b.clone();
    two.extend_from_slice(&b[4..]);
    let mut short_last = b.clone();
    short_last[..4].copy_from_slice(&decoded_for(&p, 2).to_le_bytes());
    short_last.extend_from_slice(&b[4..b.len() - 8]);
    for (what, bad) in [
        ("a block too many", two),
        ("a second block cut short", short_last),
    ] {
        let mut d = Decoder::new(p.clone());
        decode(&mut d, &a);
        let stated = d.stated_samples();
        refusal(&mut d, &bad);
        assert_eq!(d.stated_samples(), stated, "{what}");
        assert_eq!(decode(&mut d, &c), want_c, "{what}");
    }
    // A refusal as the very first packet keeps the first-block flag, both
    // when no block finished and when one did (a block too many).
    let mut cut = a.clone();
    cut.truncate(a.len() - 4);
    let mut first_two = a.clone();
    first_two.extend_from_slice(&a[4..]);
    for bad in [cut, first_two] {
        let mut d = Decoder::new(p.clone());
        refusal(&mut d, &bad);
        assert_eq!(decode(&mut d, &c), decode(&mut Decoder::new(p.clone()), &c));
    }
}

#[test]
fn the_stated_count_sums_each_packets_decoded_word() {
    // Section 1: a packet stands for decoded / (2·C) samples a channel, so a
    // word off a whole sample frame counts its whole frames, packet by packet.
    // The remainder of 3 in a middle packet and the last tells that from a
    // ceiling, from rounding to nearest and from flooring the summed bytes.
    let p = params(44_100, STEREO);
    let [a, mut b, mut c] = three_packets(&p);
    b[..4].copy_from_slice(&(decoded_for(&p, 1) - 1).to_le_bytes());
    c[..4].copy_from_slice(&(4 * 700u32 + 3).to_le_bytes());
    let mut d = Decoder::new(p.clone());
    let mut total = 0;
    for pkt in [&a, &b, &c] {
        total += decode(&mut d, pkt).len();
    }
    assert_eq!(total, 3 * 1920 * 2, "whole blocks, never trimmed");
    assert_eq!(d.stated_samples(), 1920 + 1919 + 700);
    // Mono, where 2·C is 2: 1,919 bytes are 959 samples.
    let p = params(32_000, MONO);
    let mut d = Decoder::new(p.clone());
    decode(&mut d, &packet(decoded_for(&p, 1) - 1, &[silent_block(&p)]));
    assert_eq!(d.stated_samples(), 959);
}

#[test]
fn state_bytes_bounds_what_the_first_packet_allocates() {
    for (rate, flags) in [(48_000, STEREO), (8_000, MONO)] {
        let p = params(rate, flags);
        let mut d = Decoder::new(p.clone());
        decode(&mut d, &one_block_packet(&p, silent_block(&p)));
        let w = d.work.as_ref().unwrap();
        let held = Dct3::heap_bytes(p.transform_size())
            + 4 * (w.x.capacity() + w.y.capacity() + d.tails.capacity() + d.saved_tails.capacity());
        assert_eq!(Decoder::state_bytes(&p), held, "{rate}");
    }
}
