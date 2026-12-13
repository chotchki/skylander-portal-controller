//! The fuzz inputs' layouts, read by the targets and written by guac-bink's
//! `examples/fuzz_seeds.rs`, which includes this file: one definition, so a
//! seed lands where its target reads it. Plain Rust on guac-bink's shipping
//! API, nothing from `test-fixtures`.
//!
//! Every fixed field is little-endian and reads as 0 past the input's end.
//! A packet list is `[ctl: u8][len: u16][len bytes]` repeated to the end, the
//! last packet taking what is left when the input is shorter than its `len`.
//!
//! | Target | Layout |
//! |---|---|
//! | `container` | `[first: u8][pad: u32]` then the file's bytes |
//! | `audio` | `[magic: u8][flags: u16][rate: u16][largest: u32]` then packets, `ctl` bit 0 a reset before the packet |
//! | `video1` | `[width: u16][height: u16][flags: u32]` then packets, `ctl` bit 0 the keyframe bit |
//! | `video2` | `[revision: u8][width: u16][height: u16][flags: u32]` then packets, as `video1` |
//! | `movie` | the file's bytes |

#![allow(dead_code)]

use guac_bink::Family;
use guac_bink::container::has_extra_word;

/// The four headers the container reads and a decoder exists or is planned
/// for; the audio target picks one by `magic % 4`.
pub const MAGICS: [[u8; 4]; 4] = [*b"BIKi", *b"KB2f", *b"KB2g", *b"KB2i"];

/// The Bink 2 revisions the video2 target picks by `revision % 3`.
pub const REVISIONS2: [u8; 3] = *b"gif";

fn field<const N: usize>(data: &[u8], at: usize) -> [u8; N] {
    std::array::from_fn(|k| data.get(at + k).copied().unwrap_or(0))
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(field(data, at))
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(field(data, at))
}

fn rest(data: &[u8], at: usize) -> &[u8] {
    data.get(at..).unwrap_or(&[])
}

/// A picture side from its 2-byte code: bit 15 clear gives 1 to 256 from the
/// low byte, set gives 1 to 4,096 (the container's whole range) from the low
/// 12 bits, so half of all codes stay small and quick to decode.
pub fn dimension(code: u16) -> u32 {
    if code & 0x8000 == 0 {
        1 + u32::from(code & 0xff)
    } else {
        1 + u32::from(code & 0x0fff)
    }
}

/// The code [`dimension`] reads back as `side` (1 to 4,096).
pub fn dimension_code(side: u32) -> u16 {
    assert!((1..=4096).contains(&side), "side {side}");
    if side <= 256 {
        (side - 1) as u16
    } else {
        0x8000 | (side - 1) as u16
    }
}

/// A packet list's packets in order, with their `ctl` bytes.
pub struct Packets<'a> {
    rest: &'a [u8],
}

impl<'a> Packets<'a> {
    pub fn new(rest: &'a [u8]) -> Self {
        Packets { rest }
    }
}

impl<'a> Iterator for Packets<'a> {
    type Item = (u8, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let (&ctl, after) = self.rest.split_first()?;
        let len = usize::from(u16_at(after, 0));
        let body = rest(after, 2);
        let (packet, left) = body.split_at(len.min(body.len()));
        self.rest = left;
        Some((ctl, packet))
    }
}

/// Appends a packet in the list's framing. Panics past 65,535 bytes, which
/// its u16 length can't state.
pub fn put_packet(out: &mut Vec<u8>, ctl: u8, packet: &[u8]) {
    let len = u16::try_from(packet.len()).expect("a seed packet over 65,535 bytes");
    out.push(ctl);
    out.extend(len.to_le_bytes());
    out.extend(packet);
}

/// The container target's input: the caller's first prefix length and how
/// far the file runs past the bytes the input holds (bytes the target never
/// holds, read as zeros when the reader asks for them).
pub struct Container<'a> {
    pub first: u8,
    pub pad: u32,
    pub held: &'a [u8],
}

impl<'a> Container<'a> {
    pub fn read(data: &'a [u8]) -> Self {
        Container {
            first: field::<1>(data, 0)[0],
            pad: u32_at(data, 1),
            held: rest(data, 5),
        }
    }

    pub fn write(first: u8, pad: u32, file: &[u8]) -> Vec<u8> {
        let mut out = vec![first];
        out.extend(pad.to_le_bytes());
        out.extend(file);
        out
    }
}

/// The audio target's input: the track's header fields, then its packets.
pub struct Audio<'a> {
    pub magic: [u8; 4],
    pub flags: u16,
    pub rate: u16,
    pub largest: u32,
    pub packets: Packets<'a>,
}

impl<'a> Audio<'a> {
    pub fn read(data: &'a [u8]) -> Self {
        Audio {
            magic: MAGICS[usize::from(field::<1>(data, 0)[0] % 4)],
            flags: u16_at(data, 1),
            rate: u16_at(data, 3),
            largest: u32_at(data, 5),
            packets: Packets::new(rest(data, 9)),
        }
    }

    /// The input's head; [`put_packet`] adds the packets.
    pub fn write(magic: [u8; 4], flags: u16, rate: u16, largest: u32) -> Vec<u8> {
        let pick = MAGICS
            .iter()
            .position(|m| *m == magic)
            .expect("one of MAGICS");
        let mut out = vec![pick as u8];
        out.extend(flags.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend(largest.to_le_bytes());
        out
    }
}

/// The video targets' input: the picture and the video flags, then packets.
/// `video1` has no revision byte; `video2` picks one of [`REVISIONS2`].
pub struct Video<'a> {
    pub magic: [u8; 4],
    pub width: u32,
    pub height: u32,
    pub flags: u32,
    pub packets: Packets<'a>,
}

impl<'a> Video<'a> {
    pub fn read1(data: &'a [u8]) -> Self {
        Self::read_at(*b"BIKi", data)
    }

    pub fn read2(data: &'a [u8]) -> Self {
        let rev = REVISIONS2[usize::from(field::<1>(data, 0)[0] % 3)];
        Self::read_at([b'K', b'B', b'2', rev], rest(data, 1))
    }

    fn read_at(magic: [u8; 4], data: &'a [u8]) -> Self {
        Video {
            magic,
            width: dimension(u16_at(data, 0)),
            height: dimension(u16_at(data, 2)),
            flags: u32_at(data, 4),
            packets: Packets::new(rest(data, 8)),
        }
    }

    /// `video1`'s head; [`put_packet`] adds the packets.
    pub fn write1(width: u32, height: u32, flags: u32) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(dimension_code(width).to_le_bytes());
        out.extend(dimension_code(height).to_le_bytes());
        out.extend(flags.to_le_bytes());
        out
    }

    /// `video2`'s head for revision `rev` (`g`, `i` or `f`).
    pub fn write2(rev: u8, width: u32, height: u32, flags: u32) -> Vec<u8> {
        let pick = REVISIONS2
            .iter()
            .position(|r| *r == rev)
            .expect("g, i or f");
        let mut out = vec![pick as u8];
        out.extend(Self::write1(width, height, flags));
        out
    }
}

/// One track's three table entries, as [`header`] writes them.
#[derive(Debug, Clone, Copy)]
pub struct TrackEntry {
    pub flags: u16,
    pub rate: u16,
    pub id: u32,
    pub largest: u32,
}

/// A one-frame movie the container reads whole: the header for `magic`, the
/// picture, the video flags and the tracks (the extra word where the
/// revision carries one), a two-entry index, and a frame of a 0 length word a
/// track and a 4-byte video packet. Only the header matters to
/// `video::open` and `audio::open`; the targets hand their packets to the
/// decoders straight, so a packet of any length reaches them.
pub fn header(
    magic: [u8; 4],
    width: u32,
    height: u32,
    video_flags: u32,
    tracks: &[TrackEntry],
) -> Vec<u8> {
    let family = if magic[..3] == *b"BIK" {
        Family::Bink1
    } else {
        Family::Bink2
    };
    let n = tracks.len();
    let fixed = if has_extra_word(family, magic[3]) {
        48
    } else {
        44
    };
    let index_at = fixed + 12 * n;
    let frame_at = index_at + 8;
    let frame_len = 4 * n + 4;
    let size = (frame_at + frame_len) as u32;
    let mut out = Vec::with_capacity(size as usize);
    out.extend(magic);
    for word in [
        size - 8,
        1,
        frame_len as u32,
        1,
        width,
        height,
        30,
        1,
        video_flags,
        n as u32,
    ] {
        out.extend(word.to_le_bytes());
    }
    if fixed == 48 {
        out.extend(0x0204_0c00u32.to_le_bytes());
    }
    for t in tracks {
        out.extend(t.largest.to_le_bytes());
    }
    for t in tracks {
        out.extend(t.rate.to_le_bytes());
        out.extend(t.flags.to_le_bytes());
    }
    for t in tracks {
        out.extend(t.id.to_le_bytes());
    }
    // Frame 0's offset with its keyframe bit, then the end entry.
    out.extend((frame_at as u32 | 1).to_le_bytes());
    out.extend(size.to_le_bytes());
    out.resize(size as usize, 0);
    out
}
