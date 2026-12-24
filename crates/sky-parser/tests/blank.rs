//! The blank builder, held to the recipe in the create button's handler of the
//! emulator's `skylander_dialog.cpp`. The expected file is built here a second
//! way, byte by byte with a CRC of its own, and calls nothing the builder calls.

use skylander_core::{TagVariant, ToyTypeId};
use skylander_sky_parser::{
    BlankSerial, FigureKind, SkyFigureStats, SkyGeneration, blank_figure, decrypt_figure,
    distribute_xp, encrypt_figure_preserving_unwritten, parse, set_gold, set_xp, xp_for_level,
};

/// CRC16-CCITT/FALSE, a bit at a time.
fn crc(data: &[u8]) -> u16 {
    let mut reg: u32 = 0xFFFF;
    for byte in data {
        for bit in (0..8).rev() {
            let feed = ((reg >> 15) ^ u32::from(byte >> bit)) & 1;
            reg = (reg << 1) & 0xFFFF;
            if feed == 1 {
                reg ^= 0x1021;
            }
        }
    }
    reg as u16
}

/// The recipe, flat.
fn expected(toy: u16, variant: u16, serial: [u8; 4]) -> [u8; 1024] {
    let mut f = [0u8; 1024];
    // Sector 0's access bytes.
    f[0x36] = 0x0F;
    f[0x37] = 0x0F;
    f[0x38] = 0x0F;
    f[0x39] = 0x69;
    // Sectors 1 to 15.
    for at in [
        0x076, 0x0B6, 0x0F6, 0x136, 0x176, 0x1B6, 0x1F6, 0x236, 0x276, 0x2B6, 0x2F6, 0x336, 0x376,
        0x3B6, 0x3F6,
    ] {
        f[at] = 0x7F;
        f[at + 1] = 0x0F;
        f[at + 2] = 0x08;
        f[at + 3] = 0x69;
    }
    f[0x00] = serial[0];
    f[0x01] = serial[1];
    f[0x02] = serial[2];
    f[0x03] = serial[3];
    f[0x10] = (toy % 256) as u8;
    f[0x11] = (toy / 256) as u8;
    f[0x1C] = (variant % 256) as u8;
    f[0x1D] = (variant / 256) as u8;
    let sum = crc(&f[..0x1E]);
    f[0x1E] = (sum % 256) as u8;
    f[0x1F] = (sum / 256) as u8;
    f
}

/// (what it is, toy id, raw variant, the creator's serial worked out by hand)
const TOYS: [(&str, u16, u16, [u8; 4]); 7] = [
    ("a character: Spyro", 16, 0x0000, [0x11, 0, 0, 0]),
    ("a giant: Tree Rex", 112, 0x0000, [0x71, 0, 0, 0]),
    ("an item: Anvil Rain", 200, 0x0000, [0xC9, 0, 0, 0]),
    ("year bits: Series 2 Spyro", 16, 0x1801, [0x12, 0x18, 0, 0]),
    (
        "year bits: LightCore Warnado",
        2,
        0x2206,
        [0x07, 0x22, 0, 0],
    ),
    (
        "bits shared by id and variant: Legendary Astroblast",
        3426,
        0x4503,
        [0x64, 0x4D, 0, 0],
    ),
    (
        "the largest id: Kaos Trophy",
        3503,
        0x0000,
        [0xB0, 0x0D, 0, 0],
    ),
];

fn build(toy: u16, variant: u16) -> [u8; 1024] {
    let variant = TagVariant::new(variant);
    blank_figure(toy, variant, BlankSerial::emulator_creator(toy, variant))
}

#[test]
fn the_test_crc_is_ccitt_false() {
    assert_eq!(crc(b"123456789"), 0x29B1);
}

#[test]
fn a_blank_is_the_creators_file_byte_for_byte() {
    for (what, toy, variant, serial) in TOYS {
        let (built, want) = (build(toy, variant), expected(toy, variant, serial));
        let differ: Vec<usize> = (0..1024).filter(|&i| built[i] != want[i]).collect();
        assert!(differ.is_empty(), "{what}: bytes {differ:02X?} differ");
    }
}

#[test]
fn the_creators_serial_wraps_in_two_bytes() {
    let serial = BlankSerial::emulator_creator(0x00FF, TagVariant::new(0xFF00));
    assert_eq!(serial, BlankSerial([0, 0, 0, 0]));
}

#[test]
fn a_serial_of_the_callers_own_is_written_whole_and_sealed() {
    let serial = [0xDE, 0xAD, 0xBE, 0xEF];
    let built = blank_figure(16, TagVariant::new(0x1801), BlankSerial(serial));
    assert_eq!(built, expected(16, 0x1801, serial));
}

/// The header read back, and nothing in any data block.
fn assert_new_toy(stats: &SkyFigureStats, toy: u16, variant: u16, what: &str) {
    assert_eq!(stats.figure_id, ToyTypeId::new(toy.into()), "{what}");
    assert_eq!(stats.variant, TagVariant::new(variant), "{what}");
    assert_eq!(stats.error_byte, 0, "{what}");
    assert_eq!(stats.trading_card_id, 0, "{what}");
    assert!(stats.checksums_valid, "{what}: header checksum");
    for (i, block) in stats.raw_blocks.iter().enumerate().skip(2) {
        if i % 4 != 3 {
            assert_eq!(block, &[0; 16], "{what}: data block {i:#04X}");
        }
    }
    if stats.figure_kind == FigureKind::Standard {
        assert_eq!((stats.level, stats.gold), (1, 0), "{what}");
    }
}

#[test]
fn parse_reads_a_blank_back() {
    for (what, toy, variant, _) in TOYS {
        let stats = parse(&build(toy, variant)).expect(what);
        assert_new_toy(&stats, toy, variant, what);
    }
}

#[test]
fn any_id_and_any_variant_builds_a_file_parse_accepts() {
    let ids = (0..=u16::MAX).step_by(257).map(|id| (id, 0x3805));
    let variants = (0..=u16::MAX).step_by(257).map(|var| (16, var));
    for (toy, variant) in ids.chain(variants) {
        let stats = parse(&build(toy, variant)).expect("parses");
        assert_new_toy(&stats, toy, variant, &format!("{toy} {variant:#06X}"));
    }
}

/// The STATS route's steps on a file's bytes (`sky_edit.rs` in the server).
fn edit(file: &[u8; 1024], level: u8, gold: u16, game: SkyGeneration) -> [u8; 1024] {
    let mut bytes = *file;
    decrypt_figure(&mut bytes);
    set_gold(&mut bytes, gold);
    set_xp(&mut bytes, distribute_xp(xp_for_level(level), game));
    encrypt_figure_preserving_unwritten(&mut bytes, file);
    bytes
}

#[test]
fn an_edit_of_level_and_gold_on_a_blank_round_trips() {
    use SkyGeneration::{Giants, SuperChargers, SwapForce, TrapTeam};
    // (toy id, raw variant, level, gold, the figure's game). `parse` counts XP
    // by the variant's year code, so each level is one its year code can hold.
    let cases = [
        (16, 0x0000, 5, 300, Giants),
        (112, 0x0000, 10, 65_000, Giants),
        (2, 0x2206, 7, 1, Giants),
        (3000, 0x3000, 15, 12_345, SwapForce),
        (3426, 0x4503, 20, 0, TrapTeam),
        (3400, 0x5000, 20, 9, SuperChargers),
    ];
    for (toy, variant, level, gold, game) in cases {
        let what = format!("{toy} {variant:#06X} level {level}");
        let blank = build(toy, variant);
        let edited = edit(&blank, level, gold, game);
        let stats = parse(&edited).expect(&what);
        assert_eq!((stats.level, stats.gold), (level, gold), "{what}");
        assert!(stats.checksums_valid, "{what}");
        // The header and the trailers are the blank's still.
        assert_eq!(edited[..0x80], blank[..0x80], "{what}: sectors 0 and 1");
        for trailer in (0x30..1024).step_by(0x40) {
            assert_eq!(
                edited[trailer..trailer + 16],
                blank[trailer..trailer + 16],
                "{what}: trailer at {trailer:#05X}"
            );
        }
        // A second edit, into the other mirrors.
        let again = parse(&edit(&edited, 2, 7, game)).expect(&what);
        assert_eq!((again.level, again.gold), (2, 7), "{what}: second edit");
    }
}
