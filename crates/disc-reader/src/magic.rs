//! Telling a game file by its first bytes: what the game-magic guard
//! (`tests/no_game_bytes.rs`) refuses in this repo. From 2.0's
//! `crates/guac-extract/src/magic.rs`, less what only its census read (the
//! accepted kinds, the text sniff, the entropy count).
//!
//! The list guards the repo, not the reader: most of these formats nothing
//! here reads, and none comes off it for that reason.

/// Prefixes no file in this repo may start with. Alchemy writes its magics in
/// the platform's byte order, so IGA and IGZ come both ways round.
pub const GAME_MAGICS: &[(&[u8], &str)] = &[
    (
        b"IGA\x1a",
        "IGA archive, little-endian (Giants and Trap Team .arc/.bld)",
    ),
    (
        b"\x1aAGI",
        "IGA archive, big-endian (Swap Force, SuperChargers and Imaginators .pak)",
    ),
    (b"IGZ", "IGZ object file"),
    (b"\x01ZGI", "IGZ object file, little-endian"),
    (b"BIKi", "Bink 1 video"),
    (b"KB2", "Bink 2 video"),
    (b"FSB5", "FMOD sound bank"),
    (
        &[0x57, 0xE0, 0xE0, 0x57, 0x10, 0xC0, 0xC0, 0x10],
        "Havok packfile",
    ),
    (b"BKHD", "Wwise sound bank (Spyro's Adventure .bnk)"),
    (b"AKPK", "Wwise file package (Spyro's Adventure .pck)"),
    (b"APKF", "texture package (Spyro's Adventure .apk)"),
    (b"strm", "zlib stream file (Spyro's Adventure .str)"),
    (b"\0ASL", "shader archive (Spyro's Adventure .lsa)"),
    (
        b"SCE\0",
        "SCE container (SELF/SPRX, an encrypted executable)",
    ),
    (b"\x7fPKG", "PS3 PKG (update or DLC package)"),
    (b"NPD\0", "NPDRM EDAT/SDAT"),
    (b"\0PSF", "PARAM.SFO"),
    (b"\xdc\xa2\x4d\x00", "PS3 trophy pack (TROPHY.TRP)"),
    (b"PS3LICDA", "PS3 disc licence (LIC.DAT)"),
    (b".SFB", "PS3 disc boot file (PS3_DISC.SFB)"),
    (b"SCEUF", "PS3 system update (PS3UPDAT.PUP)"),
    (b"RRC", "RPCS3 RSX capture"),
    // Not a disc format: 2.0's extract holds the disc's textures in it,
    // and the repo holds none (test fixtures are built in code).
    (
        b"\xabKTX 20\xbb\r\n\x1a\n",
        "KTX2 texture (an extract's disc textures)",
    ),
    // A whole-memory dump plus the hdd0/hdd1 tars; RPCS3 writes it raw, gzipped
    // or zstd-compressed (`.SAVESTAT.zst`, its default), and the guard inflates both.
    (b"RPCS3SAV", "RPCS3 savestate"),
];

pub const PPC64_ELF: &str = "big-endian PPC64 ELF (a decrypted EBOOT)";
pub const EM_PPC64: u16 = 21;

fn is_ppc64_be_elf(head: &[u8]) -> bool {
    head.len() >= 20
        && head.starts_with(b"\x7fELF")
        && head[4] == 2 // ELFCLASS64
        && head[5] == 2 // ELFDATA2MSB
        && u16::from_be_bytes([head[18], head[19]]) == EM_PPC64
}

/// Not a disc format either: 2.0's extracted sounds are the disc's MPEG
/// frames as `.mp3` with no tag, so nothing but the frames says what they are.
pub const BARE_LAYER3: &str = "bare MPEG Layer III frames (the extract's sounds, AR.5)";

/// A Layer III frame header at the first byte and another where that frame
/// ends (zeros between skipped, as a bank's sample has them), of the same
/// version and rate; a first frame running past `head` counts on its header
/// alone. One header followed by anything else isn't flagged: two in step
/// are what a two-byte sync word alone can't promise.
fn is_bare_layer3(head: &[u8]) -> bool {
    use skylander_disc_formats::mpeg::{Header, Layer};
    let word = |at: usize| {
        head.get(at..at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    let Some(Ok(first)) = word(0).map(Header::decode) else {
        return false;
    };
    if first.layer != Layer::Three {
        return false;
    }
    let end = first.len();
    if end > head.len() {
        return true;
    }
    let next = end + head[end..].iter().take_while(|b| **b == 0).count();
    word(next).map(Header::decode).is_some_and(|h| {
        h.is_ok_and(|h| {
            h.layer == Layer::Three && (h.version, h.rate) == (first.version, first.rate)
        })
    })
}

/// The game format `head` starts with, or `None`. What the guard flags.
pub fn classify(head: &[u8]) -> Option<&'static str> {
    if let Some((_, what)) = GAME_MAGICS
        .iter()
        .find(|(magic, _)| head.starts_with(magic))
    {
        return Some(what);
    }
    if is_ppc64_be_elf(head) {
        return Some(PPC64_ELF);
    }
    is_bare_layer3(head).then_some(BARE_LAYER3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use skylander_disc_formats::mpeg::{Header, builder::stream};

    #[test]
    fn two_layer3_frames_in_step_are_game_and_a_lone_header_isnt() {
        // Exactly two frames, back to back and with a bank's zeros between.
        assert_eq!(classify(&stream(2, 0)), Some(BARE_LAYER3));
        assert_eq!(classify(&stream(2, 3)), Some(BARE_LAYER3));
        // A head that ends inside the first frame: its header alone.
        assert_eq!(classify(&stream(1, 0)[..64]), Some(BARE_LAYER3));
        // One frame, then zeros to the end or something else: not flagged.
        let mut lone = stream(1, 0);
        lone.extend([0u8; 16]);
        assert_eq!(classify(&lone), None);
        lone.extend(b"text");
        assert_eq!(classify(&lone), None);
        // A second header of another sample rate (48 kHz) isn't in step.
        let mut other = stream(2, 0);
        let second = stream(1, 0).len();
        other[second + 2] ^= 0b0100;
        assert!(
            Header::decode(u32::from_be_bytes(
                other[second..second + 4].try_into().unwrap()
            ))
            .is_ok()
        );
        assert_eq!(classify(&other), None);
        // A Layer I header isn't Layer III (a UTF-16 BOM decodes as one).
        assert_eq!(classify(b"\xff\xfe\x90\x00 and more bytes"), None);
    }

    #[test]
    fn a_ppc64_elf_is_game_and_a_host_elf_isnt() {
        let mut elf = vec![0u8; 64];
        elf[..4].copy_from_slice(b"\x7fELF");
        elf[4] = 2;
        elf[5] = 2;
        elf[18..20].copy_from_slice(&EM_PPC64.to_be_bytes());
        assert_eq!(classify(&elf), Some(PPC64_ELF));
        elf[5] = 1;
        elf[18..20].copy_from_slice(&62u16.to_le_bytes());
        assert_eq!(classify(&elf), None);
    }
}
