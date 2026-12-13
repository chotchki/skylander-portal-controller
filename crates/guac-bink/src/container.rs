//! The container both families share, as docs/native/bink/container.md lays it
//! out: the fixed header, the three track tables, the frame index and a frame's
//! split into one audio packet a track and the video packet.
//!
//! Pull-shaped (design decision 3): [`Header::read`] takes a prefix of the file
//! and the file's length, and answers with the header or with the prefix length
//! it needs; the caller reads each frame's bytes from [`Header::frame_range`] and
//! hands them to [`Header::split_frame`]. Every refusal on the page runs before
//! anything sized by the file is allocated: the index rules on the prefix's own
//! words, a frame's audio lengths in a walk that keeps nothing. Only then are the
//! track list, the index and a frame's packet list collected, and the first two
//! lie inside the prefix, so neither exceeds the input. Every range handed out
//! lies inside the file's length, so a range is a safe read size; the header's
//! own size words are not.

use std::ops::Range;

use crate::error::{Error, Family, Kind, Layer};

/// Frames a file may declare: FFmpeg's own bound (container.md, What a reader
/// refuses).
pub const MAX_FRAMES: u32 = 1_000_000;
/// Audio tracks a file may declare, same source.
pub const MAX_TRACKS: u32 = 256;
/// Width and height cap, ours (design decision 4): nothing on the discs passes
/// 1280 by 720.
pub const MAX_DIMENSION: u32 = 4096;

/// Track flag: the DCT variant; clear means RDFT (container.md, track flags).
pub const TRACK_DCT: u16 = 0x1000;
/// Track flag: stereo; clear means mono.
pub const TRACK_STEREO: u16 = 0x2000;

// Byte offsets of the fixed header's fields (container.md, Header), public so
// a test can break one.
pub const AT_SIZE: usize = 4;
pub const AT_FRAMES: usize = 8;
pub const AT_LARGEST: usize = 12;
pub const AT_FRAMES_AGAIN: usize = 16;
pub const AT_WIDTH: usize = 20;
pub const AT_HEIGHT: usize = 24;
pub const AT_RATE_NUM: usize = 28;
pub const AT_RATE_DEN: usize = 32;
pub const AT_VIDEO_FLAGS: usize = 36;
pub const AT_TRACKS: usize = 40;
pub const AT_EXTRA: usize = 44;
/// The fixed part's length without the extra word.
pub const FIXED_LEN: usize = 44;

/// Whether a header carries the extra word at byte 44: `KB2` revisions `i`,
/// `j`, `k` and `BIK` revision `k` (container.md, Header).
pub fn has_extra_word(family: Family, revision: u8) -> bool {
    match family {
        Family::Bink2 => matches!(revision, b'i' | b'j' | b'k'),
        Family::Bink1 => revision == b'k',
    }
}

/// The revisions a page exists for (container.md, What a reader refuses: "a
/// revision the decoder has no page for"): Bink 1 `i` (video1.md), Bink 2 `f`,
/// `g` and `i`.
pub fn is_supported(family: Family, revision: u8) -> bool {
    match family {
        Family::Bink1 => revision == b'i',
        Family::Bink2 => matches!(revision, b'f' | b'g' | b'i'),
    }
}

/// One audio track's three table entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Track {
    largest_decoded: u32,
    sample_rate: u16,
    flags: u16,
    id: u32,
}

impl Track {
    /// The largest decoded packet, in bytes of 16-bit PCM over all channels.
    pub fn largest_decoded_packet(&self) -> u32 {
        self.largest_decoded
    }

    /// Hz.
    pub fn sample_rate(&self) -> u32 {
        u32::from(self.sample_rate)
    }

    /// The raw flags; [`is_dct`](Self::is_dct) and [`is_stereo`](Self::is_stereo)
    /// read the two the container page defines.
    pub fn flags(&self) -> u16 {
        self.flags
    }

    /// The game's language key, not the track's position (container.md).
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn is_dct(&self) -> bool {
        self.flags & TRACK_DCT != 0
    }

    pub fn is_stereo(&self) -> bool {
        self.flags & TRACK_STEREO != 0
    }

    pub fn channels(&self) -> u16 {
        if self.is_stereo() { 2 } else { 1 }
    }
}

/// A time in seconds as an exact fraction, kept in lowest terms so equal times
/// compare equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Seconds {
    num: u64,
    den: u64,
}

impl Seconds {
    fn new(num: u64, den: u64) -> Self {
        let g = gcd(num, den).max(1);
        Seconds {
            num: num / g,
            den: den / g,
        }
    }

    pub fn numerator(&self) -> u64 {
        self.num
    }

    pub fn denominator(&self) -> u64 {
        self.den
    }

    pub fn as_f64(&self) -> f64 {
        self.num as f64 / self.den as f64
    }
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// One frame's place in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameEntry {
    pub index: u32,
    /// The frame's bytes in the file, audio packets included.
    pub range: Range<u64>,
    pub keyframe: bool,
}

/// One track's packet in a frame: the decoded-size word and the audio
/// bitstream after it. audio.md's bit reader starts at the word (it is the
/// packet's first 32-bit field), so [`bytes`](Self::bytes) keeps it;
/// [`data`](Self::data) is what follows. Either way a 32-bit alignment lands
/// on the same bits, the word being 32 bits long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioPacket<'a> {
    /// From the decoded-size word to the packet's end, at least 4 bytes.
    bytes: &'a [u8],
}

impl<'a> AudioPacket<'a> {
    /// A packet from its bytes, the decoded-size word first; `None` under 4
    /// bytes.
    pub fn new(bytes: &'a [u8]) -> Option<Self> {
        (bytes.len() >= 4).then_some(AudioPacket { bytes })
    }

    /// Bytes of 16-bit PCM this packet decodes to, all channels together.
    pub fn decoded_bytes(&self) -> u32 {
        le32(self.bytes, 0)
    }

    /// Samples a channel the packet yields: decoded bytes over 2 and over the
    /// channel count (container.md, A frame).
    pub fn samples_per_channel(&self, channels: u16) -> u32 {
        self.decoded_bytes() / 2 / u32::from(channels.max(1))
    }

    /// The whole packet, the decoded-size word included.
    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// The audio bitstream after the decoded-size word.
    pub fn data(&self) -> &'a [u8] {
        &self.bytes[4..]
    }
}

/// A frame split into its packets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameParts<'a> {
    audio: Vec<Option<AudioPacket<'a>>>,
    video: &'a [u8],
}

impl<'a> FrameParts<'a> {
    /// Track `k`'s packet (header order), `None` when the frame carries no
    /// audio for it or there is no track `k`.
    pub fn audio(&self, k: usize) -> Option<AudioPacket<'a>> {
        self.audio.get(k).copied().flatten()
    }

    /// One entry a track, in header order.
    pub fn audio_packets(&self) -> &[Option<AudioPacket<'a>>] {
        &self.audio
    }

    /// What follows the audio packets; may be empty.
    pub fn video(&self) -> &'a [u8] {
        self.video
    }
}

/// A frame's audio packets read from a prefix of the frame
/// ([`Header::split_audio`]): what placing a track's sound after a seek
/// needs from each earlier frame, without its video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameAudio<'a> {
    audio: Vec<Option<AudioPacket<'a>>>,
    video_at: usize,
}

impl<'a> FrameAudio<'a> {
    /// Track `k`'s packet (header order), `None` when the frame carries no
    /// audio for it or there is no track `k`.
    pub fn audio(&self, k: usize) -> Option<AudioPacket<'a>> {
        self.audio.get(k).copied().flatten()
    }

    /// One entry a track, in header order.
    pub fn audio_packets(&self) -> &[Option<AudioPacket<'a>>] {
        &self.audio
    }

    /// Bytes from the frame's start its audio takes: where the video packet
    /// starts, and the shortest prefix [`Header::split_audio`] answers.
    pub fn video_at(&self) -> usize {
        self.video_at
    }
}

/// A file's header, track tables and frame index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    family: Family,
    revision: u8,
    size_less_8: u32,
    frame_count: u32,
    largest_frame: u32,
    width: u32,
    height: u32,
    rate_num: u32,
    rate_den: u32,
    video_flags: u32,
    extra: Option<u32>,
    tracks: Vec<Track>,
    /// `frame_count + 1` raw entries: bit 0 the keyframe bit, the rest the offset.
    index: Vec<u32>,
    /// The file's real length, as the caller gave it.
    file_len: u64,
    /// The longest frame wholly inside `file_len`, from the index.
    longest_frame: u64,
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn err(field: &'static str, kind: Kind) -> Error {
    Error::new(Layer::Container, field, kind)
}

fn out_of_range(field: &'static str, value: u32, min: u32, max: u32, at: usize) -> Error {
    err(
        field,
        Kind::OutOfRange {
            value: i64::from(value),
            min: i64::from(min),
            max: i64::from(max),
        },
    )
    .at_byte(at as u64)
}

impl Header {
    /// Reads the header, the track tables and the whole frame index from a
    /// prefix of a file `file_len` bytes long (taken as at least the prefix).
    ///
    /// A short prefix answers [`Kind::NeedMore`] with the length to read from
    /// the file's start, never past `file_len`: at most twice when each read
    /// gives what was asked (the fixed part, then the tables and the index).
    /// A need past `file_len` is [`Kind::Truncated`] there, named by the field;
    /// bytes past what it needs are ignored.
    ///
    /// The end entry is checked against the size field plus 8, not `file_len`,
    /// so a cut-off file still reads and [`frame_range`](Self::frame_range)
    /// names its first short frame (the delta spec's cut-off movie).
    pub fn read(prefix: &[u8], file_len: u64) -> Result<Header, Error> {
        let file_len = file_len.max(prefix.len() as u64);
        // An ask past the file's end is a cut-off file, named by what it needed.
        let more = |field: &'static str, total: u64| {
            if total > file_len {
                err(field, Kind::Truncated).at_byte(file_len)
            } else {
                err(field, Kind::NeedMore { total })
            }
        };
        if prefix.len() < 4 {
            if file_len < 4 {
                return Err(err("magic", Kind::Truncated).at_byte(file_len));
            }
            // The longer fixed part, or the whole of a shorter file: no valid
            // file is shorter than 48 (an index is at least two words), and
            // asking for 44 could mean asking again.
            return Err(err(
                "header",
                Kind::NeedMore {
                    total: (FIXED_LEN as u64 + 4).min(file_len),
                },
            ));
        }
        let magic = [prefix[0], prefix[1], prefix[2], prefix[3]];
        // container.md, What a reader refuses: the wrapper by name. The page
        // names it and puts it ahead of the real magic; that its first four
        // bytes are `SMUS` is this crate's reading, a question open with the
        // page's author (AW.52).
        if &magic == b"SMUS" {
            return Err(err("magic", Kind::Unsupported("SMUS wrapper")).at_byte(0));
        }
        let family = match &magic[..3] {
            b"BIK" => Family::Bink1,
            b"KB2" => Family::Bink2,
            _ => return Err(err("magic", Kind::BadMagic { found: magic }).at_byte(0)),
        };
        let revision = magic[3];
        if !is_supported(family, revision) {
            return Err(err("revision", Kind::UnsupportedRevision { family, revision }).at_byte(3));
        }
        let fixed = if has_extra_word(family, revision) {
            FIXED_LEN + 4
        } else {
            FIXED_LEN
        };
        if prefix.len() < fixed {
            return Err(more("header", fixed as u64));
        }

        let frame_count = le32(prefix, AT_FRAMES);
        if !(1..=MAX_FRAMES).contains(&frame_count) {
            return Err(out_of_range(
                "frame count",
                frame_count,
                1,
                MAX_FRAMES,
                AT_FRAMES,
            ));
        }
        let width = le32(prefix, AT_WIDTH);
        if !(1..=MAX_DIMENSION).contains(&width) {
            return Err(out_of_range("width", width, 1, MAX_DIMENSION, AT_WIDTH));
        }
        let height = le32(prefix, AT_HEIGHT);
        if !(1..=MAX_DIMENSION).contains(&height) {
            return Err(out_of_range("height", height, 1, MAX_DIMENSION, AT_HEIGHT));
        }
        let rate_num = le32(prefix, AT_RATE_NUM);
        if rate_num == 0 {
            return Err(out_of_range("rate numerator", 0, 1, u32::MAX, AT_RATE_NUM));
        }
        let rate_den = le32(prefix, AT_RATE_DEN);
        if rate_den == 0 {
            return Err(out_of_range(
                "rate denominator",
                0,
                1,
                u32::MAX,
                AT_RATE_DEN,
            ));
        }
        let track_count = le32(prefix, AT_TRACKS);
        if track_count > MAX_TRACKS {
            return Err(out_of_range(
                "audio track count",
                track_count,
                0,
                MAX_TRACKS,
                AT_TRACKS,
            ));
        }
        let extra = (fixed > FIXED_LEN).then(|| le32(prefix, AT_EXTRA));

        // Both counts are bounded above, so these can't overflow and the
        // total stays under 4.1 MB.
        let n = track_count as usize;
        let index_at = fixed + 12 * n;
        let index_end = index_at + 4 * (frame_count as usize + 1);
        if prefix.len() < index_end {
            return Err(more("frame index", index_end as u64));
        }

        // The index rules, on the prefix's words: nothing is allocated until
        // every one holds (container.md, What a reader refuses).
        let size_less_8 = le32(prefix, AT_SIZE);
        let file_size = u64::from(size_less_8) + 8;
        let word = |i: usize| le32(prefix, index_at + 4 * i);
        let entry_at = |i: usize| (index_at + 4 * i) as u64;
        // The keyframe bit is no part of an offset, the end entry's included.
        let offset = |i: usize| u64::from(word(i) & !1);
        let mut prev = offset(0);
        if prev != index_end as u64 {
            return Err(err(
                "frame index",
                Kind::Inconsistent("the first frame does not start the byte after the index"),
            )
            .in_frame(0)
            .at_byte(entry_at(0)));
        }
        let mut longest_frame = 0;
        for i in 1..=frame_count as usize {
            let cur = offset(i);
            if cur <= prev {
                return Err(err(
                    "frame index",
                    Kind::Inconsistent("an offset is not past the one before it"),
                )
                .in_frame(i as u32 - 1)
                .at_byte(entry_at(i)));
            }
            if cur <= file_len {
                longest_frame = longest_frame.max(cur - prev);
            }
            prev = cur;
        }
        if prev != file_size {
            return Err(err(
                "frame index",
                Kind::Inconsistent("the end entry is not the size field plus 8"),
            )
            .at_byte(entry_at(frame_count as usize)));
        }

        let tracks = (0..n)
            .map(|k| Track {
                largest_decoded: le32(prefix, fixed + 4 * k),
                sample_rate: le16(prefix, fixed + 4 * n + 4 * k),
                flags: le16(prefix, fixed + 4 * n + 4 * k + 2),
                id: le32(prefix, fixed + 8 * n + 4 * k),
            })
            .collect();
        let index = (0..=frame_count as usize).map(word).collect();

        Ok(Header {
            family,
            revision,
            size_less_8,
            frame_count,
            largest_frame: le32(prefix, AT_LARGEST),
            width,
            height,
            rate_num,
            rate_den,
            video_flags: le32(prefix, AT_VIDEO_FLAGS),
            extra,
            tracks,
            index,
            file_len,
            longest_frame,
        })
    }

    pub fn family(&self) -> Family {
        self.family
    }

    /// The revision letter as its ASCII byte (`b'i'`).
    pub fn revision(&self) -> u8 {
        self.revision
    }

    pub fn frame_count(&self) -> u32 {
        self.frame_count
    }

    /// The header's largest-frame field, as the file states it (audio packets
    /// included). Not checked against the index or the file's length, so never
    /// an allocation size: [`longest_frame`](Self::longest_frame) is.
    pub fn largest_frame(&self) -> u32 {
        self.largest_frame
    }

    /// The longest frame wholly inside the file's length, measured from the
    /// index: the size of one buffer that holds any frame [`frame_range`]
    /// hands out. 0 when the file is cut before its first frame ends.
    ///
    /// [`frame_range`]: Self::frame_range
    pub fn longest_frame(&self) -> u64 {
        self.longest_frame
    }

    /// The size field plus 8: the file's length by its own header, which is
    /// also the index's end entry. Not checked against
    /// [`file_len`](Self::file_len).
    pub fn file_size(&self) -> u64 {
        u64::from(self.size_less_8) + 8
    }

    /// The file's real length, as given to [`read`](Self::read).
    pub fn file_len(&self) -> u64 {
        self.file_len
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Frames a second as (numerator, denominator), both non-zero.
    pub fn rate(&self) -> (u32, u32) {
        (self.rate_num, self.rate_den)
    }

    /// The video flags, for the video decoder; their bits are the video pages'.
    pub fn video_flags(&self) -> u32 {
        self.video_flags
    }

    /// The word at byte 44, for the revisions that carry it.
    pub fn extra(&self) -> Option<u32> {
        self.extra
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// The track with this id and its position, wherever it sits.
    pub fn track_by_id(&self, id: u32) -> Option<(usize, &Track)> {
        self.tracks.iter().enumerate().find(|(_, t)| t.id == id)
    }

    fn offset(&self, entry: usize) -> u64 {
        u64::from(self.index[entry] & !1)
    }

    /// Frame `i`'s byte range in the file, always inside the file's length.
    /// Past the last frame it is [`Kind::OutOfRange`]; a range running past
    /// the file's length is the file cut off there, [`Kind::Truncated`] naming
    /// the frame.
    pub fn frame_range(&self, i: u32) -> Result<Range<u64>, Error> {
        if i >= self.frame_count {
            return Err(err(
                "frame number",
                Kind::OutOfRange {
                    value: i64::from(i),
                    min: 0,
                    max: i64::from(self.frame_count) - 1,
                },
            ));
        }
        let range = self.offset(i as usize)..self.offset(i as usize + 1);
        if range.end > self.file_len {
            return Err(err("frame", Kind::Truncated)
                .in_frame(i)
                .at_byte(self.file_len));
        }
        Ok(range)
    }

    /// Whether frame `i` (`i` < the frame count) is a keyframe: bit 0 of its
    /// index entry, but frame 0 is one whatever its bit says (container.md,
    /// Frame index). The end entry's bit is never read. The three public
    /// readers go through here so they can't disagree.
    fn keyframe_at(&self, i: u32) -> bool {
        i == 0 || self.index[i as usize] & 1 == 1
    }

    /// Frame `i`'s keyframe flag ([`keyframe_at`](Self::keyframe_at)'s
    /// rule), `None` past the last frame.
    pub fn is_keyframe(&self, i: u32) -> Option<bool> {
        (i < self.frame_count).then(|| self.keyframe_at(i))
    }

    /// Frame `i`'s place, or [`frame_range`](Self::frame_range)'s refusal.
    pub fn frame(&self, i: u32) -> Result<FrameEntry, Error> {
        Ok(FrameEntry {
            index: i,
            range: self.frame_range(i)?,
            keyframe: self.keyframe_at(i),
        })
    }

    /// Every frame in order: a whole one's place, or the refusal of one the
    /// file is cut before the end of (and of every frame after it).
    pub fn frames(&self) -> impl Iterator<Item = Result<FrameEntry, Error>> + '_ {
        (0..self.frame_count).map(|i| self.frame(i))
    }

    /// Frames [`is_keyframe`](Self::is_keyframe) answers true for, frame 0
    /// always among them.
    pub fn keyframe_count(&self) -> u32 {
        (0..self.frame_count)
            .filter(|&i| self.keyframe_at(i))
            .count() as u32
    }

    /// When frame `i` is shown: `i` times the rate's denominator over its
    /// numerator (container.md, Time), exact.
    pub fn frame_time(&self, i: u32) -> Seconds {
        Seconds::new(
            u64::from(i) * u64::from(self.rate_den),
            u64::from(self.rate_num),
        )
    }

    pub fn frame_seconds(&self, i: u32) -> f64 {
        self.frame_time(i).as_f64()
    }

    /// The end of the last frame: the frame count's time.
    pub fn duration(&self) -> Seconds {
        self.frame_time(self.frame_count)
    }

    /// Where a player stops `track`: the movie's length at the track's rate in
    /// samples a channel, `⌊frames · rate · den / num⌋`, where RAD's converter
    /// ends a track (audio.md section 1, Where a track ends).
    ///
    /// Not the decoded words' sum
    /// ([`AudioDecoder::stated_samples`](crate::AudioDecoder::stated_samples)),
    /// the track's clock, which on the discs is this or 1 to 2 samples past it.
    ///
    /// `u128`: an accepted header can state about 2.8 · 10^20 (a million frames
    /// at 65,535 Hz and a rate of 1 / (2^32 − 1)); the product stays under 2^68.
    pub fn track_length(&self, track: &Track) -> u128 {
        u128::from(self.frame_count) * u128::from(track.sample_rate()) * u128::from(self.rate_den)
            / u128::from(self.rate_num)
    }

    /// Splits frame `i`'s bytes (exactly [`frame_range`](Self::frame_range)'s
    /// length) into one optional audio packet a track and the video packet
    /// (container.md, A frame). Fewer bytes than the range is a cut-off file
    /// and names the frame; more is refused too.
    pub fn split_frame<'a>(&self, i: u32, bytes: &'a [u8]) -> Result<FrameParts<'a>, Error> {
        let range = self.frame_range(i)?;
        let start = range.start;
        let len = range.end - range.start;
        let have = bytes.len() as u64;
        if have < len {
            return Err(err("frame", Kind::Truncated)
                .in_frame(i)
                .at_byte(start + have));
        }
        if have > len {
            return Err(err(
                "frame",
                Kind::Inconsistent("more bytes were given than the index gives the frame"),
            )
            .in_frame(i)
            .at_byte(start));
        }

        // Every refusal first, keeping nothing; then the packet list, which
        // the same walk can no longer refuse.
        let video_at = self.walk_audio(i, start, bytes.len(), bytes, |_| {})?;
        let mut audio = Vec::with_capacity(self.tracks.len());
        self.walk_audio(i, start, bytes.len(), bytes, |p| audio.push(p))?;
        Ok(FrameParts {
            audio,
            video: &bytes[video_at..],
        })
    }

    /// Frame `i`'s audio packets from a prefix of its bytes (the first
    /// `prefix.len()` of [`frame_range`](Self::frame_range)'s), so placing a
    /// track's sound after a seek reads each earlier frame's audio and never
    /// its video (audio.md sections 1 and 8).
    ///
    /// The walk is [`split_frame`](Self::split_frame)'s, so once the prefix
    /// holds what a refusal rests on (the length words up to it) it refuses
    /// alike. A prefix ending inside the audio part answers
    /// [`Kind::NeedMoreOfFrame`] naming the frame, with the length it needs
    /// counted from the frame's first byte (never the file's, which is
    /// [`Kind::NeedMore`]'s, so [`Error::needs_more`] answers `None` here):
    /// a length word, or the packet the last one announced with the next
    /// track's length word after it, so a caller that reads the track count's
    /// words first asks once a packet. An ask never runs past the audio part
    /// or the frame, and any prefix from the audio part's end to the frame's
    /// end gives the same answer.
    pub fn split_audio<'a>(&self, i: u32, prefix: &'a [u8]) -> Result<FrameAudio<'a>, Error> {
        let range = self.frame_range(i)?;
        let len = range.end - range.start;
        if prefix.len() as u64 > len {
            return Err(err(
                "frame",
                Kind::Inconsistent("more bytes were given than the index gives the frame"),
            )
            .in_frame(i)
            .at_byte(range.start));
        }
        let len = len as usize;
        let video_at = self.walk_audio(i, range.start, len, prefix, |_| {})?;
        let mut audio = Vec::with_capacity(self.tracks.len());
        self.walk_audio(i, range.start, len, prefix, |p| audio.push(p))?;
        Ok(FrameAudio { audio, video_at })
    }

    /// Walks frame `i`'s audio length words (the frame is `frame_len` bytes
    /// from file offset `start`, of which `bytes` holds a prefix), handing
    /// each track's packet to `put`; answers where the video packet starts.
    /// The refusals read the frame's length, never the prefix's, so a whole
    /// frame and a prefix refuse alike; running out of `bytes` short of the
    /// frame asks for more.
    fn walk_audio<'a>(
        &self,
        i: u32,
        start: u64,
        frame_len: usize,
        bytes: &'a [u8],
        mut put: impl FnMut(Option<AudioPacket<'a>>),
    ) -> Result<usize, Error> {
        let more = |field, total: usize| {
            err(
                field,
                Kind::NeedMoreOfFrame {
                    total: total as u64,
                },
            )
            .in_frame(i)
        };
        let mut pos = 0usize;
        for k in 0..self.tracks.len() {
            let at = start + pos as u64;
            if frame_len - pos < 4 {
                return Err(err("audio length", Kind::Truncated).in_frame(i).at_byte(at));
            }
            if bytes.len() - pos < 4 {
                return Err(more("audio length", pos + 4));
            }
            let length = le32(bytes, pos);
            pos += 4;
            if length == 0 {
                put(None);
                continue;
            }
            if length < 4 {
                return Err(err(
                    "audio length",
                    Kind::Inconsistent("under 4 and not 0, so it can't hold its decoded size"),
                )
                .in_frame(i)
                .at_byte(at));
            }
            let left = frame_len - pos;
            if length as usize > left {
                return Err(err(
                    "audio length",
                    Kind::OutOfRange {
                        value: i64::from(length),
                        min: 0,
                        max: left as i64,
                    },
                )
                .in_frame(i)
                .at_byte(at));
            }
            if length as usize > bytes.len() - pos {
                // The next track's word too, which the frame holds or the
                // walk refuses once given what the frame has.
                let next = if k + 1 < self.tracks.len() { 4 } else { 0 };
                let total = (pos + length as usize + next).min(frame_len);
                return Err(more("audio packet", total));
            }
            put(AudioPacket::new(&bytes[pos..pos + length as usize]));
            pos += length as usize;
        }
        Ok(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::At;
    use crate::fixtures::{AudioSpec, FrameSpec, Movie, TrackSpec, put_u32};

    fn two_track_bink2() -> Movie {
        Movie::new(Family::Bink2, b'i', 1280, 720)
            .rate(1_087_911, 33_250)
            .video_flags(0x0400_0000)
            .extra(0x0204_0c00)
            .track(TrackSpec::new(0x5000, 48_000, 7, 1920 * 2))
            .track(TrackSpec::new(0x7000, 44_100, 0, 1920 * 4))
            .frame(FrameSpec::new(
                true,
                vec![
                    Some(AudioSpec::new(36_480 * 2, vec![1, 2, 3, 4])),
                    Some(AudioSpec::new(8, vec![9; 8])),
                ],
                vec![0xaa; 12],
            ))
            .frame(FrameSpec::new(false, vec![None, None], vec![0xbb; 4]))
            .frame(FrameSpec::new(
                true,
                vec![None, Some(AudioSpec::new(16, vec![]))],
                vec![],
            ))
    }

    /// A whole file read as a caller with all of it would.
    fn read_ok(bytes: &[u8]) -> Header {
        Header::read(bytes, bytes.len() as u64).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn reads_every_header_field() {
        let movie = two_track_bink2();
        let bytes = movie.build();
        let h = read_ok(&bytes);
        assert_eq!(h.family(), Family::Bink2);
        assert_eq!(h.revision(), b'i');
        assert_eq!(h.frame_count(), 3);
        assert_eq!(h.width(), 1280);
        assert_eq!(h.height(), 720);
        assert_eq!(h.rate(), (1_087_911, 33_250));
        assert_eq!(h.video_flags(), 0x0400_0000);
        assert_eq!(h.extra(), Some(0x0204_0c00));
        assert_eq!(h.file_size(), bytes.len() as u64);
        assert_eq!(h.file_len(), bytes.len() as u64);
        let longest = movie
            .layout()
            .frames
            .iter()
            .map(|r| r.end - r.start)
            .max()
            .unwrap();
        assert_eq!(u64::from(h.largest_frame()), longest);
        assert_eq!(h.longest_frame(), longest);
        assert_eq!(h.tracks().len(), 2);
        let t = h.tracks()[1];
        assert_eq!(t.largest_decoded_packet(), 1920 * 4);
        assert_eq!(t.sample_rate(), 44_100);
        assert_eq!(t.flags(), 0x7000);
        assert_eq!(t.id(), 0);
        assert!(t.is_dct() && t.is_stereo());
        assert_eq!(t.channels(), 2);
        let t = h.tracks()[0];
        assert_eq!((t.id(), t.sample_rate(), t.channels()), (7, 48_000, 1));
        assert!(t.is_dct() && !t.is_stereo());
    }

    #[test]
    fn the_track_tables_are_read_from_their_own_offsets() {
        // Distinct values in each table so a table read from another's offset
        // shows.
        let movie = Movie::new(Family::Bink1, b'i', 64, 32)
            .track(TrackSpec::new(0x1000, 32_000, 11, 100))
            .track(TrackSpec::new(0x3000, 44_100, 22, 200))
            .track(TrackSpec::new(0x5000, 48_000, 33, 300))
            .frame(FrameSpec::new(true, vec![], vec![0; 4]));
        let h = read_ok(&movie.build());
        let got: Vec<_> = h
            .tracks()
            .iter()
            .map(|t| {
                (
                    t.largest_decoded_packet(),
                    t.sample_rate(),
                    t.flags(),
                    t.id(),
                )
            })
            .collect();
        assert_eq!(
            got,
            vec![
                (100, 32_000, 0x1000, 11),
                (200, 44_100, 0x3000, 22),
                (300, 48_000, 0x5000, 33)
            ]
        );
        assert!(!h.tracks()[0].is_stereo());
        assert!(h.tracks()[1].is_stereo());
        assert!(
            !Track {
                flags: 0x2000,
                ..h.tracks()[0]
            }
            .is_dct()
        );
    }

    #[test]
    fn the_extra_word_is_read_only_where_the_page_puts_it() {
        for (family, rev, has) in [
            (Family::Bink2, b'i', true),
            (Family::Bink2, b'j', true),
            (Family::Bink2, b'k', true),
            (Family::Bink1, b'k', true),
            (Family::Bink2, b'g', false),
            (Family::Bink2, b'f', false),
            (Family::Bink1, b'i', false),
            (Family::Bink2, b'h', false),
        ] {
            assert_eq!(has_extra_word(family, rev), has, "{family} {}", rev as char);
        }
        let g = Movie::new(Family::Bink2, b'g', 32, 32)
            .track(TrackSpec::new(0x5000, 48_000, 1, 8))
            .frame(FrameSpec::new(true, vec![None], vec![1; 4]));
        let h = read_ok(&g.build());
        assert_eq!(h.extra(), None);
        assert_eq!(h.tracks()[0].id(), 1);
        let b1 =
            Movie::new(Family::Bink1, b'i', 32, 32).frame(FrameSpec::new(true, vec![], vec![0; 4]));
        assert_eq!(read_ok(&b1.build()).extra(), None);
    }

    #[test]
    fn the_index_gives_each_frame_its_range_and_keyframe_bit() {
        let movie = two_track_bink2();
        let bytes = movie.build();
        let h = read_ok(&bytes);
        let layout = movie.layout();
        let got: Vec<_> = h.frames().map(Result::unwrap).collect();
        assert_eq!(got.len(), 3);
        for (i, f) in got.iter().enumerate() {
            assert_eq!(f.index, i as u32);
            assert_eq!(f.range, layout.frames[i]);
        }
        assert_eq!(
            got.iter().map(|f| f.keyframe).collect::<Vec<_>>(),
            vec![true, false, true]
        );
        assert_eq!(h.keyframe_count(), 2);
        let past = Kind::OutOfRange {
            value: 3,
            min: 0,
            max: 2,
        };
        assert_eq!(h.frame_range(3).unwrap_err().kind(), &past);
        assert_eq!(h.frame(3).unwrap_err().kind(), &past);
        assert_eq!(h.is_keyframe(3), None);
        assert_eq!(h.frame_range(2).unwrap().end, bytes.len() as u64);
    }

    #[test]
    fn the_end_entrys_bit_is_no_keyframe() {
        // container.md: the offset is the word with bit 0 cleared; the discs'
        // end entry never has the bit, and the page doesn't refuse it.
        let (m, mut bytes) = valid();
        let end_at = m.layout().index_at as usize + 4 * 3;
        let end = le32(&bytes, end_at);
        set(&mut bytes, end_at, end | 1);
        let h = read_ok(&bytes);
        assert_eq!(h.keyframe_count(), 2);
        assert_eq!(h.frames().count(), 3);
        assert_eq!(h.is_keyframe(3), None);
        assert_eq!(h.frame_range(2).unwrap().end, bytes.len() as u64);
    }

    #[test]
    fn frame_0_is_a_keyframe_whatever_its_bit() {
        // container.md, Frame index: a reader takes frame 0 as a keyframe
        // whatever its bit says, and refuses nothing for it. Every reader of
        // the flag is asked, so one that skips the rule shows; frame 1 keeps
        // its own clear bit, so the rule can't spread past frame 0.
        let m = Movie::new(Family::Bink2, b'g', 16, 16)
            .frame(FrameSpec::new(false, vec![], vec![0; 4]))
            .frame(FrameSpec::new(false, vec![], vec![0; 4]));
        let bytes = m.build();
        let index_at = m.layout().index_at as usize;
        assert_eq!(
            le32(&bytes, index_at) & 1,
            0,
            "entry 0 is built without the bit"
        );
        let h = read_ok(&bytes);
        assert_eq!(h.is_keyframe(0), Some(true));
        assert!(h.frame(0).unwrap().keyframe);
        assert!(h.frames().next().unwrap().unwrap().keyframe);
        assert_eq!(h.keyframe_count(), 1);
        assert_eq!(h.is_keyframe(1), Some(false));
        assert!(!h.frame(1).unwrap().keyframe);
    }

    #[test]
    fn a_bink_1_movie_whose_entry_0_lacks_the_bit_decodes_from_frame_0() {
        use crate::video1::writer::{Block, Picture, PlaneSpec, packet};
        let pic = |c: u8| Picture {
            y: PlaneSpec::grid(2, 2, |_, _| Block::Fill(c)),
            v: PlaneSpec::grid(1, 1, |_, _| Block::Fill(c)),
            u: PlaneSpec::grid(1, 1, |_, _| Block::Fill(c)),
        };
        let m = Movie::new(Family::Bink1, b'i', 16, 16)
            .frame(FrameSpec::new(false, vec![], packet(16, 16, &pic(10))))
            .frame(FrameSpec::new(false, vec![], packet(16, 16, &pic(20))));
        let bytes = m.build();
        let h = read_ok(&bytes);
        let mut dec = crate::video::open(&h).unwrap();
        let mut got = Vec::new();
        for f in h.frames() {
            let f = f.unwrap();
            let parts = h
                .split_frame(
                    f.index,
                    &bytes[f.range.start as usize..f.range.end as usize],
                )
                .unwrap();
            let frame = dec.decode(parts.video(), f.keyframe).unwrap();
            got.push((f.keyframe, frame.y().row(0)[0]));
        }
        assert_eq!(got, vec![(true, 10), (false, 20)]);
    }

    #[test]
    fn the_end_entry_is_checked_against_the_size_field_not_the_files_length() {
        // A whole file whose end entry is its real length while its size
        // field says 4 more: refused, by the size field.
        let (m, bytes) = valid();
        let end_at = (m.layout().index_at + 4 * 3) as usize;
        let mut b = bytes.clone();
        set(&mut b, AT_SIZE, bytes.len() as u32 + 4 - 8);
        let e = refused(&b);
        assert_eq!(
            (e.field(), e.kind()),
            (
                "frame index",
                &Kind::Inconsistent("the end entry is not the size field plus 8")
            )
        );
        assert_eq!(e.at(), Some(At::Byte(end_at as u64)));
        // A file cut short after its index reads, up to its cut: the end
        // entry agrees with the size field, not with the length given.
        let cut = m.layout().frames[1].end - 1;
        let h = Header::read(&bytes[..m.layout().frames[0].start as usize], cut).unwrap();
        assert_eq!((h.file_len(), h.file_size()), (cut, bytes.len() as u64));
        assert!(h.frame_range(0).is_ok() && h.frame_range(1).is_err());
    }

    #[test]
    fn a_cut_off_file_reads_and_names_its_short_frame() {
        // Cut 3 bytes into frame 1 (the delta spec's cut-off movie): the
        // header and frame 0 read, frame 1 and everything after are refused.
        let (m, whole) = valid();
        let layout = m.layout();
        let cut = layout.frames[1].start + 3;
        let bytes = &whole[..cut as usize];
        let h = Header::read(&whole[..layout.frames[0].start as usize], cut).unwrap();
        assert_eq!(h.file_len(), cut);
        assert_eq!(h.file_size(), whole.len() as u64, "the header's own size");
        assert_eq!(h.frame_range(0).unwrap(), layout.frames[0]);
        let r = h.frame_range(0).unwrap();
        h.split_frame(0, &bytes[r.start as usize..r.end as usize])
            .unwrap();
        for i in [1, 2] {
            let e = h.frame_range(i).unwrap_err();
            assert_eq!(e.kind(), &Kind::Truncated, "{e}");
            assert_eq!((e.frame(), e.at()), (Some(i), Some(At::Byte(cut))));
            assert_eq!(h.split_frame(i, &[]).unwrap_err(), e);
        }
        let got: Vec<bool> = h.frames().map(|f| f.is_ok()).collect();
        assert_eq!(got, vec![true, false, false]);
        assert_eq!(
            h.longest_frame(),
            layout.frames[0].end - layout.frames[0].start
        );
    }

    #[test]
    fn a_frame_the_header_puts_past_the_file_is_never_handed_out() {
        // 56 bytes that declare a 4 GB frame: the size field, the end entry
        // and the largest-frame field all say so, and the index holds.
        let m =
            Movie::new(Family::Bink2, b'g', 16, 16).frame(FrameSpec::new(true, vec![], vec![0; 4]));
        let mut bytes = m.build();
        assert_eq!(bytes.len(), 56);
        let huge = 0xffff_fff0u32;
        set(&mut bytes, AT_SIZE, huge - 8);
        set(&mut bytes, AT_LARGEST, huge);
        set(&mut bytes, 48, huge);
        let h = read_ok(&bytes);
        assert_eq!(h.largest_frame(), huge, "as written");
        assert_eq!(h.longest_frame(), 0, "nothing whole inside the file");
        let e = h.frame_range(0).unwrap_err();
        assert_eq!(e.kind(), &Kind::Truncated);
        assert_eq!((e.frame(), e.at()), (Some(0), Some(At::Byte(56))));
    }

    #[test]
    fn a_track_is_found_by_id_not_position() {
        let h = read_ok(&two_track_bink2().build());
        let (k, t) = h.track_by_id(0).unwrap();
        assert_eq!(k, 1);
        assert_eq!(t.sample_rate(), 44_100);
        assert_eq!(h.track_by_id(7).unwrap().0, 0);
        assert!(h.track_by_id(1).is_none());
    }

    /// container.md, Header (AW.171): asked for an id two tracks carry, the
    /// reader takes the FIRST in header order (RAD's DLL's rule, where RAD's
    /// converter takes the last) and reads the file whole. Ids 0, 0 and
    /// 0, 0, 7, each track a tone of its own at a rate of its own, so the
    /// last id-0 track is plainly another sound; 7 still finds its own.
    #[test]
    fn a_repeated_id_finds_the_first_track_in_header_order() {
        use crate::audio_dct::writer::HeadValue;
        use crate::audio_dct::{Decoder, TrackParams, writer as aw};
        let tone = |rate: u32, k: usize, negative: bool| {
            let p = TrackParams::new(Family::Bink2, b'g', rate, 0x5000, 1 << 16).unwrap();
            let block = aw::Block::new(vec![aw::channel(
                &p,
                [HeadValue::new(20, 1 << 22, negative), HeadValue::ZERO],
                60,
                &[(k, 7)],
                3,
            )]);
            (p.clone(), aw::decoded_for(&p, 1), aw::bitstream(&[block]))
        };
        for ids in [&[0u32, 0][..], &[0, 0, 7]] {
            let tracks: Vec<_> = [(48_000, 4, false), (44_100, 30, true), (32_000, 90, false)]
                [..ids.len()]
                .iter()
                .map(|&(rate, k, negative)| tone(rate, k, negative))
                .collect();
            let mut m = Movie::new(Family::Bink2, b'g', 16, 16);
            for (t, &id) in tracks.iter().zip(ids) {
                m = m.track(TrackSpec::new(
                    0x5000,
                    t.0.sample_rate() as u16,
                    id,
                    1 << 16,
                ));
            }
            let audio = tracks
                .iter()
                .map(|(_, d, bits)| Some(AudioSpec::new(*d, bits.clone())))
                .collect();
            let bytes = m.frame(FrameSpec::new(true, audio, vec![0; 4])).build();
            let h = read_ok(&bytes);
            let r = h.frame_range(0).unwrap();
            let parts = h
                .split_frame(0, &bytes[r.start as usize..r.end as usize])
                .unwrap();
            let sound: Vec<Vec<f32>> = tracks
                .iter()
                .enumerate()
                .map(|(k, (p, _, _))| {
                    let mut out = Vec::new();
                    let pkt = parts.audio(k).unwrap();
                    Decoder::new(p.clone())
                        .decode_packet(pkt.bytes(), &mut out)
                        .unwrap();
                    out
                })
                .collect();
            let apart = sound[0].iter().zip(&sound[1]).map(|(a, b)| (a - b).abs());
            let apart = apart.fold(0f32, f32::max);
            assert!(
                apart > 0.1,
                "{ids:?}: the id-0 tracks {apart} apart at most"
            );
            let (k, t) = h.track_by_id(0).unwrap();
            assert_eq!((k, t.sample_rate()), (0, 48_000), "{ids:?}");
            if ids.len() == 3 {
                assert_eq!(h.track_by_id(7).unwrap().0, 2);
            }
            assert_eq!(h.tracks().len(), ids.len(), "read whole");
        }
    }

    #[test]
    fn time_is_the_exact_fraction() {
        let h = read_ok(&two_track_bink2().build());
        assert_eq!(h.frame_time(0), Seconds::new(0, 1));
        let t = h.frame_time(1);
        assert_eq!((t.numerator(), t.denominator()), (33_250, 1_087_911));
        let t = h.frame_time(2);
        assert_eq!((t.numerator(), t.denominator()), (66_500, 1_087_911));
        let d = h.duration();
        // 99,750 / 1,087,911 in lowest terms
        assert_eq!((d.numerator(), d.denominator()), (33_250, 362_637));
        assert!((h.frame_seconds(1) - 33_250.0 / 1_087_911.0).abs() < 1e-15);
        // Lowest terms: 30000/1001 at frame 30 is 30 * 1,001 / 30,000, which
        // is 1,001 / 1,000.
        let ntsc = Movie::new(Family::Bink1, b'i', 32, 32)
            .rate(30_000, 1_001)
            .frame(FrameSpec::new(true, vec![], vec![0; 4]))
            .frame(FrameSpec::new(false, vec![], vec![0; 4]));
        let h = read_ok(&ntsc.build());
        let t = h.frame_time(30);
        assert_eq!((t.numerator(), t.denominator()), (1_001, 1_000));
        assert_eq!(h.duration().as_f64(), 2.0 * 1_001.0 / 30_000.0);
    }

    #[test]
    fn time_is_exact_past_32_bits() {
        // Eruptor's rate at the page's frame-count cap: 1e6 x 33,250 passes
        // 2^32 and shares no factor with 1,087,911, so it stays as multiplied.
        let h = read_ok(&two_track_bink2().build());
        let t = h.frame_time(1_000_000);
        assert_eq!(
            (t.numerator(), t.denominator()),
            (33_250_000_000, 1_087_911)
        );
        // The widest product, (2^32 - 1)^2, is odd and past 2^53, so a detour
        // through f64 lands on a neighbour.
        let slow = Movie::new(Family::Bink1, b'i', 32, 32)
            .rate(1, u32::MAX)
            .frame(FrameSpec::new(true, vec![], vec![0; 4]));
        let t = read_ok(&slow.build()).frame_time(u32::MAX);
        assert_eq!(
            (t.numerator(), t.denominator()),
            (u64::from(u32::MAX).pow(2), 1)
        );
    }

    /// AW.59, audio.md section 1 (Where a track ends): a track ends at
    /// `⌊frames · rate · den / num⌋` samples a channel, each track at its own
    /// rate. Worked by hand at rates that aren't round, where rounding to
    /// nearest or up, or dividing before the track's rate, lands elsewhere.
    #[test]
    fn a_track_ends_at_the_movies_length_at_its_rate_rounded_down() {
        // Eruptor's intro, 1,087,911 / 33,250 fps, 363 frames: 363 · 33,250 /
        // 1,087,911 s is 11.0943 s. At 48,000 Hz 532,532.53; at 44,100 Hz
        // 489,264.26; at 32,000 Hz 355,021.69 (nearest would be 355,022).
        let mut m = Movie::new(Family::Bink1, b'i', 32, 32)
            .rate(1_087_911, 33_250)
            .track(TrackSpec::new(0x5000, 48_000, 0, 8))
            .track(TrackSpec::new(0x7000, 44_100, 1, 8))
            .track(TrackSpec::new(0x7000, 32_000, 2, 8));
        m.frames = (0..363)
            .map(|i| FrameSpec::new(i == 0, vec![], vec![0; 4]))
            .collect();
        let h = read_ok(&m.build());
        let ends: Vec<u128> = h.tracks().iter().map(|t| h.track_length(t)).collect();
        assert_eq!(ends, [532_532, 489_264, 355_021]);
        // 30,000 / 1,001 fps at 48,000 Hz is 1,601.6 samples a frame: one
        // frame ends at 1,601 (not 1,602), two at 3,203 (3,203.2, not 3,204),
        // five at exactly 8,008.
        for (frames, want) in [(1, 1_601), (2, 3_203), (5, 8_008)] {
            let mut m = Movie::new(Family::Bink2, b'g', 32, 32)
                .rate(30_000, 1_001)
                .track(TrackSpec::new(0x5000, 48_000, 0, 8));
            m.frames = (0..frames)
                .map(|i| FrameSpec::new(i == 0, vec![], vec![0; 4]))
                .collect();
            let h = read_ok(&m.build());
            assert_eq!(h.track_length(&h.tracks()[0]), want, "{frames} frames");
        }
    }

    /// AW.59: at the header's bounds, a million frames of a 65,535 Hz track
    /// at a rate of 1 / (2^32 − 1) end at 281,470,681,677,825,000,000 samples
    /// (68 bits, past `u64`) and at (2^32 − 1) / 1 at 15; a track the header
    /// gives a rate of 0 ends at 0.
    #[test]
    fn a_tracks_end_is_exact_at_the_headers_bounds() {
        let mut m = Movie::new(Family::Bink2, b'g', 16, 16)
            .track(TrackSpec::new(0x5000, 65_535, 0, 8))
            .track(TrackSpec::new(0x5000, 0, 1, 8));
        m.frames = (0..MAX_FRAMES)
            .map(|i| FrameSpec::new(i == 0, vec![], vec![0; 4]))
            .collect();
        let mut bytes = m.build();
        for (num, den, want) in [
            (1, u32::MAX, 281_470_681_677_825_000_000u128),
            (u32::MAX, 1, 15),
            (1, 1, 65_535_000_000),
        ] {
            put_u32(&mut bytes, AT_RATE_NUM, num);
            put_u32(&mut bytes, AT_RATE_DEN, den);
            let h = read_ok(&bytes);
            assert_eq!(h.frame_count(), MAX_FRAMES);
            assert_eq!(h.track_length(&h.tracks()[0]), want, "{num} / {den}");
            assert_eq!(h.track_length(&h.tracks()[1]), 0, "{num} / {den}");
        }
        assert!(281_470_681_677_825_000_000u128 > u128::from(u64::MAX));
    }

    #[test]
    fn a_frame_splits_into_one_packet_a_track_and_the_video() {
        let movie = two_track_bink2();
        let bytes = movie.build();
        let h = read_ok(&bytes);
        let frame = |i: u32| {
            let r = h.frame_range(i).unwrap();
            &bytes[r.start as usize..r.end as usize]
        };
        let p = h.split_frame(0, frame(0)).unwrap();
        let a = p.audio(0).unwrap();
        assert_eq!(a.decoded_bytes(), 36_480 * 2);
        assert_eq!(a.samples_per_channel(1), 36_480);
        assert_eq!(a.data(), &[1, 2, 3, 4]);
        assert_eq!(a.bytes(), &[0x00, 0x1d, 0x01, 0x00, 1, 2, 3, 4]);
        let b = p.audio(1).unwrap();
        assert_eq!((b.decoded_bytes(), b.data()), (8, &[9u8; 8][..]));
        assert_eq!(b.bytes().len(), 12);
        assert_eq!(b.samples_per_channel(2), 2);
        assert_eq!(p.video(), &[0xaa; 12]);
        assert_eq!(p.audio_packets().len(), 2);
        assert_eq!(p.audio(2), None);

        let p = h.split_frame(1, frame(1)).unwrap();
        assert_eq!(p.audio_packets(), &[None, None]);
        assert_eq!(p.video(), &[0xbb; 4]);

        // A packet of length 4 is a decoded size and no bitstream; an empty
        // video packet is handed on, not refused.
        let p = h.split_frame(2, frame(2)).unwrap();
        assert_eq!(p.audio(0), None);
        assert_eq!(p.audio(1).unwrap().data(), &[] as &[u8]);
        assert_eq!(p.audio(1).unwrap().decoded_bytes(), 16);
        assert!(p.video().is_empty());
    }

    #[test]
    fn an_audio_packet_is_at_least_its_decoded_size_word() {
        for n in 0..4 {
            assert_eq!(AudioPacket::new(&[1, 2, 3][..n.min(3)]), None);
        }
        let p = AudioPacket::new(&[0x10, 0, 0, 0]).unwrap();
        assert_eq!(
            (p.decoded_bytes(), p.data(), p.samples_per_channel(2)),
            (16, &[][..], 4)
        );
        assert_eq!(p.samples_per_channel(0), 8, "0 channels is taken as 1");
    }

    #[test]
    fn a_short_frame_names_itself_and_where_it_ends() {
        let bytes = two_track_bink2().build();
        let h = read_ok(&bytes);
        let r = h.frame_range(1).unwrap();
        let short = &bytes[r.start as usize..r.end as usize - 1];
        let e = h.split_frame(1, short).unwrap_err();
        assert_eq!(e.kind(), &Kind::Truncated);
        assert_eq!(e.frame(), Some(1));
        assert_eq!(e.at(), Some(crate::error::At::Byte(r.end - 1)));
        let long = &bytes[r.start as usize - 1..r.end as usize];
        let e = h.split_frame(1, long).unwrap_err();
        assert!(matches!(e.kind(), Kind::Inconsistent(_)), "{e}");
        let e = h.split_frame(3, &[]).unwrap_err();
        assert_eq!(
            e.kind(),
            &Kind::OutOfRange {
                value: 3,
                min: 0,
                max: 2
            }
        );
    }

    fn one_frame(raw: Vec<u8>, tracks: usize) -> (Header, Vec<u8>) {
        let mut movie = Movie::new(Family::Bink2, b'g', 32, 32);
        for k in 0..tracks {
            movie = movie.track(TrackSpec::new(0x5000, 48_000, k as u32, 64));
        }
        let movie = movie.frame(FrameSpec::raw(true, raw.clone()));
        let h = read_ok(&movie.build());
        (h, raw)
    }

    fn words(ws: &[u32]) -> Vec<u8> {
        ws.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn an_audio_length_under_4_that_isnt_0_is_refused() {
        for bad in 1..4u32 {
            let (h, raw) = one_frame(words(&[bad, 0, 0]), 1);
            let e = h.split_frame(0, &raw).unwrap_err();
            assert!(matches!(e.kind(), Kind::Inconsistent(_)), "{bad}: {e}");
            assert_eq!(e.field(), "audio length");
            assert_eq!(e.frame(), Some(0));
        }
        let (h, raw) = one_frame(words(&[4, 0]), 1);
        assert!(h.split_frame(0, &raw).is_ok());
    }

    #[test]
    fn audio_lengths_running_past_the_frame_are_refused() {
        // length 12 with 8 bytes left after it
        let (h, raw) = one_frame(words(&[12, 0, 0]), 1);
        let e = h.split_frame(0, &raw).unwrap_err();
        assert_eq!(
            e.kind(),
            &Kind::OutOfRange {
                value: 12,
                min: 0,
                max: 8
            }
        );
        // exactly what is left is fine, leaving an empty video packet
        let (h, raw) = one_frame(words(&[8, 0, 0]), 1);
        let p = h.split_frame(0, &raw).unwrap();
        assert!(p.video().is_empty());
        // a second track's length word cut off
        let mut raw = words(&[4, 0]);
        raw.extend([0, 0]);
        let (h, raw) = one_frame(raw, 2);
        let e = h.split_frame(0, &raw).unwrap_err();
        assert_eq!(e.kind(), &Kind::Truncated);
        assert_eq!(e.field(), "audio length");
        // the second track's length word missing outright
        let (h, raw) = one_frame(words(&[4, 0]), 2);
        let e = h.split_frame(0, &raw).unwrap_err();
        assert_eq!(e.kind(), &Kind::Truncated);
        let first = h.frame_range(0).unwrap().start;
        assert_eq!(e.at(), Some(crate::error::At::Byte(first + 8)));
        // a huge length doesn't overflow anything
        let (h, raw) = one_frame(words(&[u32::MAX, 0]), 1);
        assert!(h.split_frame(0, &raw).is_err());
    }

    #[test]
    fn a_length_word_is_whole_at_4_bytes_and_cut_below() {
        // 12-byte frames: a first packet of 7, 6 or 5 leaves 1, 2 or 3 bytes
        // where the second track's length word sits.
        for (first, left) in [(7u32, 1usize), (6, 2), (5, 3)] {
            let mut raw = first.to_le_bytes().to_vec();
            raw.resize(4 + first as usize + left, 9);
            let (h, raw) = one_frame(raw, 2);
            let start = h.frame_range(0).unwrap().start;
            let e = h.split_frame(0, &raw).unwrap_err();
            assert_eq!(e.kind(), &Kind::Truncated, "{left} left: {e}");
            assert_eq!(e.field(), "audio length", "{left} left");
            assert_eq!(
                e.at(),
                Some(At::Byte(start + 4 + u64::from(first))),
                "{left} left"
            );
        }
        // exactly 4 left: a whole length word of 0 and an empty video packet
        let (h, raw) = one_frame(words(&[4, 0, 0]), 2);
        let p = h.split_frame(0, &raw).unwrap();
        assert_eq!(p.audio(1), None);
        assert!(p.video().is_empty());
    }

    #[test]
    fn audio_length_refusals_name_their_frame_and_word() {
        // Frame 1, the second track: neither the first frame nor the first
        // word, so a refusal that named either would show.
        let words_at = 8;
        for (bad, kind) in [
            (2u32, None),
            (
                12,
                Some(Kind::OutOfRange {
                    value: 12,
                    min: 0,
                    max: 4,
                }),
            ),
        ] {
            let m = Movie::new(Family::Bink2, b'g', 32, 32)
                .track(TrackSpec::new(0x5000, 48_000, 0, 64))
                .track(TrackSpec::new(0x5000, 48_000, 1, 64))
                .frame(FrameSpec::raw(true, words(&[0, 0])))
                .frame(FrameSpec::raw(false, words(&[4, 0, bad, 0])));
            let bytes = m.build();
            let h = read_ok(&bytes);
            let r = h.frame_range(1).unwrap();
            let e = h
                .split_frame(1, &bytes[r.start as usize..r.end as usize])
                .unwrap_err();
            match &kind {
                None => assert!(matches!(e.kind(), Kind::Inconsistent(_)), "{e}"),
                Some(k) => assert_eq!(e.kind(), k),
            }
            assert_eq!(e.field(), "audio length");
            assert_eq!(e.frame(), Some(1), "{bad}");
            assert_eq!(e.at(), Some(At::Byte(r.start + words_at)), "{bad}");
        }
    }

    // The refusals, each on an otherwise valid file.

    /// `bytes` is the whole file, read at once; panics if it reads.
    fn refused(bytes: &[u8]) -> Error {
        refused_prefix(bytes, bytes.len())
    }

    /// The answer to the first `n` bytes of a file that is all of `bytes`.
    fn refused_prefix(bytes: &[u8], n: usize) -> Error {
        match Header::read(&bytes[..n], bytes.len() as u64) {
            Ok(_) => panic!("read a file it should refuse"),
            Err(e) => e,
        }
    }

    fn valid() -> (Movie, Vec<u8>) {
        let m = two_track_bink2();
        let b = m.build();
        (m, b)
    }

    #[test]
    fn a_family_that_isnt_bik_or_kb2_is_refused() {
        let (_, mut bytes) = valid();
        bytes[0] = b'X';
        let e = refused(&bytes);
        assert_eq!(e.kind(), &Kind::BadMagic { found: *b"XB2i" });
        assert_eq!(e.at(), Some(crate::error::At::Byte(0)));
        for magic in [b"KB1", b"BIk", b"bik", b"\0\0\0"] {
            bytes[..3].copy_from_slice(magic);
            assert!(matches!(refused(&bytes).kind(), Kind::BadMagic { .. }));
        }
    }

    #[test]
    fn the_smus_wrapper_is_refused_by_name() {
        let mut bytes = vec![0u8; 600];
        bytes[..4].copy_from_slice(b"SMUS");
        bytes[512..516].copy_from_slice(b"BIKi");
        let e = refused(&bytes);
        assert_eq!(e.kind(), &Kind::Unsupported("SMUS wrapper"));
    }

    #[test]
    fn a_revision_without_a_page_is_refused_by_name() {
        for (magic, ok) in [
            (*b"BIKi", true),
            (*b"KB2f", true),
            (*b"KB2g", true),
            (*b"KB2i", true),
            (*b"BIKh", false),
            (*b"BIKk", false),
            (*b"BIKb", false),
            (*b"KB2a", false),
            (*b"KB2h", false),
            (*b"KB2j", false),
            (*b"KB2k", false),
            (*b"KB2I", false),
        ] {
            let family = if &magic[..3] == b"BIK" {
                Family::Bink1
            } else {
                Family::Bink2
            };
            assert_eq!(is_supported(family, magic[3]), ok, "{:?}", magic);
            if ok {
                let m = Movie::new(family, magic[3], 16, 16).frame(FrameSpec::new(
                    true,
                    vec![],
                    vec![0; 4],
                ));
                read_ok(&m.build());
            } else {
                let mut bytes = magic.to_vec();
                bytes.resize(64, 0);
                let e = refused(&bytes);
                assert_eq!(
                    e.kind(),
                    &Kind::UnsupportedRevision {
                        family,
                        revision: magic[3]
                    }
                );
                assert_eq!(e.at(), Some(crate::error::At::Byte(3)));
            }
        }
    }

    fn set(bytes: &mut [u8], at: usize, v: u32) {
        put_u32(bytes, at, v);
    }

    #[test]
    fn frame_counts_outside_1_to_a_million_are_refused() {
        // The index is read only after the counts, so the frame count alone
        // decides; 1,000,000 itself passes this check and wants its index,
        // which this small file can't hold.
        for (count, ok) in [
            (0u32, false),
            (1_000_001, false),
            (u32::MAX, false),
            (1_000_000, true),
        ] {
            let (_, mut bytes) = valid();
            set(&mut bytes, AT_FRAMES, count);
            let e = refused(&bytes);
            if ok {
                assert_eq!((e.field(), e.kind()), ("frame index", &Kind::Truncated));
            } else {
                assert_eq!(
                    e.kind(),
                    &Kind::OutOfRange {
                        value: i64::from(count),
                        min: 1,
                        max: 1_000_000
                    },
                    "{count}"
                );
                assert_eq!(e.field(), "frame count");
            }
        }
    }

    #[test]
    fn a_zero_rate_is_refused() {
        for at in [AT_RATE_NUM, AT_RATE_DEN] {
            let (_, mut bytes) = valid();
            set(&mut bytes, at, 0);
            let e = refused(&bytes);
            assert!(
                matches!(
                    e.kind(),
                    Kind::OutOfRange {
                        value: 0,
                        min: 1,
                        ..
                    }
                ),
                "{e}"
            );
            assert_eq!(e.at(), Some(crate::error::At::Byte(at as u64)));
        }
    }

    #[test]
    fn more_than_256_tracks_is_refused() {
        let (_, mut bytes) = valid();
        set(&mut bytes, AT_TRACKS, 257);
        let e = refused(&bytes);
        assert_eq!(
            e.kind(),
            &Kind::OutOfRange {
                value: 257,
                min: 0,
                max: 256
            }
        );
        // 256 passes the count and goes on to want its tables.
        set(&mut bytes, AT_TRACKS, 256);
        assert_eq!(refused(&bytes).field(), "frame index");
    }

    #[test]
    fn a_width_or_height_of_0_or_past_4096_is_refused() {
        for at in [AT_WIDTH, AT_HEIGHT] {
            for (v, ok) in [
                (0, false),
                (4097, false),
                (u32::MAX, false),
                (4096, true),
                (1, true),
            ] {
                let (_, mut bytes) = valid();
                set(&mut bytes, at, v);
                if ok {
                    read_ok(&bytes);
                } else {
                    let e = refused(&bytes);
                    assert_eq!(
                        e.kind(),
                        &Kind::OutOfRange {
                            value: i64::from(v),
                            min: 1,
                            max: 4096
                        }
                    );
                    assert_eq!(e.at(), Some(crate::error::At::Byte(at as u64)));
                }
            }
        }
    }

    #[test]
    fn the_first_frame_must_start_the_byte_after_the_index() {
        let (m, bytes) = valid();
        let at = m.layout().index_at as usize;
        for delta in [-4i64, 4] {
            let mut b = bytes.clone();
            let first = le32(&b, at) as i64 + delta;
            set(&mut b, at, first as u32);
            let e = refused(&b);
            assert!(matches!(e.kind(), Kind::Inconsistent(_)), "{e}");
            assert_eq!(e.frame(), Some(0));
            assert_eq!(e.at(), Some(crate::error::At::Byte(at as u64)));
        }
    }

    #[test]
    fn offsets_must_strictly_increase() {
        let (m, bytes) = valid();
        let at = m.layout().index_at as usize;
        // entry 2 equal to entry 1: frame 1 empty
        let mut b = bytes.clone();
        let e1 = le32(&b, at + 4) & !1;
        set(&mut b, at + 8, e1 | 1);
        let e = refused(&b);
        assert!(matches!(e.kind(), Kind::Inconsistent(_)), "{e}");
        assert_eq!(e.frame(), Some(1));
        assert_eq!(e.at(), Some(crate::error::At::Byte(at as u64 + 8)));
        // entry 2 before entry 1
        let mut b = bytes.clone();
        set(&mut b, at + 8, e1 - 4);
        assert_eq!(refused(&b).frame(), Some(1));
        // the keyframe bit is not part of the offset: entry 1 one past entry 0
        // only by its keyframe bit is still an empty frame 0
        let mut b = bytes;
        let e0 = le32(&b, at);
        set(&mut b, at + 4, e0 | 1);
        assert_eq!(refused(&b).frame(), Some(0));
    }

    #[test]
    fn the_end_entry_must_be_the_size_field_plus_8() {
        let (m, bytes) = valid();
        let layout = m.layout();
        let end_at = (layout.index_at + 4 * 3) as usize;
        let mut b = bytes.clone();
        set(&mut b, end_at, bytes.len() as u32 + 4);
        let e = refused(&b);
        assert!(matches!(e.kind(), Kind::Inconsistent(_)), "{e}");
        assert!(e.to_string().contains("size field plus 8"), "{e}");
        assert_eq!(e.at(), Some(crate::error::At::Byte(end_at as u64)));
        // the size field moved instead
        let mut b = bytes.clone();
        set(&mut b, AT_SIZE, bytes.len() as u32 - 4);
        let e = refused(&b);
        assert!(matches!(e.kind(), Kind::Inconsistent(_)), "{e}");
        assert!(e.to_string().contains("size field plus 8"), "{e}");
        // the size field at its top: no overflow in adding 8
        let mut b = bytes;
        set(&mut b, AT_SIZE, u32::MAX);
        assert!(matches!(refused(&b).kind(), Kind::Inconsistent(_)));
    }

    #[test]
    fn a_short_prefix_asks_for_the_length_it_needs() {
        let (m, bytes) = valid();
        let layout = m.layout();
        let index_end = layout.frames[0].start;
        // too short for the magic: the longer fixed part
        for n in 0..4 {
            assert_eq!(refused_prefix(&bytes, n).needs_more(), Some(48), "{n}");
        }
        // KB2i carries the extra word: 48
        for n in 4..48 {
            assert_eq!(refused_prefix(&bytes, n).needs_more(), Some(48), "{n}");
        }
        for n in 48..index_end as usize {
            assert_eq!(
                refused_prefix(&bytes, n).needs_more(),
                Some(index_end),
                "{n}"
            );
        }
        // the index's end is enough; no frame bytes are needed
        Header::read(&bytes[..index_end as usize], bytes.len() as u64).unwrap();
        // a family without the word wants 44
        let g =
            Movie::new(Family::Bink2, b'g', 32, 32).frame(FrameSpec::new(true, vec![], vec![1; 4]));
        let gb = g.build();
        assert_eq!(refused_prefix(&gb, 43).needs_more(), Some(44));
        assert_eq!(refused_prefix(&gb, 44).needs_more(), Some(44 + 8));
    }

    #[test]
    fn a_need_past_the_files_end_is_a_cut_off_file() {
        let (_, bytes) = valid();
        // KB2i, two tracks: the fixed part is 48 and the index ends at 88.
        let e = Header::read(&bytes[..48], 50).unwrap_err();
        assert_eq!((e.field(), e.kind()), ("frame index", &Kind::Truncated));
        assert_eq!(e.at(), Some(At::Byte(50)));
        // A file shorter than the fixed part: asked for whole, then refused.
        assert_eq!(Header::read(&[], 20).unwrap_err().needs_more(), Some(20));
        let e = Header::read(&bytes[..20], 20).unwrap_err();
        assert_eq!((e.field(), e.kind()), ("header", &Kind::Truncated));
        assert_eq!(e.at(), Some(At::Byte(20)));
        // Under 4 bytes there is no magic to read.
        let e = Header::read(&bytes[..3], 3).unwrap_err();
        assert_eq!((e.field(), e.kind()), ("magic", &Kind::Truncated));
        // A length under the prefix's is taken as the prefix's.
        let h = Header::read(&bytes, 0).unwrap();
        assert_eq!(h.file_len(), bytes.len() as u64);
    }

    #[test]
    fn refusals_in_the_fixed_part_come_before_asking_for_the_index() {
        // A file that declares a million frames and a zero width says what is
        // wrong rather than asking for 4 MB.
        let (_, mut bytes) = valid();
        set(&mut bytes, AT_FRAMES, 1_000_000);
        set(&mut bytes, AT_WIDTH, 0);
        let big = 1u64 << 32;
        let e = Header::read(&bytes[..48], big).unwrap_err();
        assert_eq!(e.field(), "width");
        set(&mut bytes, AT_WIDTH, 16);
        assert_eq!(
            Header::read(&bytes[..48], big).unwrap_err().needs_more(),
            Some(48 + 2 * 12 + 4 * 1_000_001)
        );
    }

    #[test]
    fn the_largest_frame_field_is_reported_as_written() {
        let (_, mut bytes) = valid();
        set(&mut bytes, AT_LARGEST, 3);
        set(&mut bytes, AT_FRAMES_AGAIN, 99);
        let h = read_ok(&bytes);
        assert_eq!(h.largest_frame(), 3);
        assert_eq!(h.frame_count(), 3);
    }

    // AW.183: a frame's audio from a prefix of it (container.md, A frame;
    // audio.md sections 1 and 8).

    fn frame_of<'b>(h: &Header, bytes: &'b [u8], i: u32) -> &'b [u8] {
        let r = h.frame_range(i).unwrap();
        &bytes[r.start as usize..r.end as usize]
    }

    /// What a caller placing sound after a seek reads of frame `i`: a length
    /// word a track to start, then each prefix the split asks for, every ask
    /// checked. Answers the split, how many asks it took and the bytes read.
    fn from_prefixes<'b>(h: &Header, frame: &'b [u8], i: u32) -> (FrameAudio<'b>, usize, usize) {
        let mut have = (4 * h.tracks().len()).min(frame.len());
        let mut asks = 0;
        loop {
            match h.split_audio(i, &frame[..have]) {
                Ok(a) => return (a, asks, have),
                Err(e) => {
                    let total = e.needs_more_of_frame().unwrap_or_else(|| panic!("{e}")) as usize;
                    assert!(total > have && total <= frame.len(), "{e}, holding {have}");
                    assert_eq!(e.frame(), Some(i), "{e}");
                    have = total;
                    asks += 1;
                }
            }
        }
    }

    #[test]
    fn a_frames_audio_reads_from_its_audio_part_alone() {
        // Frame 0: track 0's 8-byte packet and track 1's 12-byte one, 28
        // bytes with their length words; frame 1: two 0 words; frame 2: a 0
        // word, then track 1's 4-byte packet. By hand.
        let bytes = two_track_bink2().build();
        let h = read_ok(&bytes);
        let mut got = Vec::new();
        for i in 0..3 {
            let frame = frame_of(&h, &bytes, i);
            let whole = h.split_frame(i, frame).unwrap();
            let (audio, asks, read) = from_prefixes(&h, frame, i);
            assert_eq!(
                audio.video_at(),
                frame.len() - whole.video().len(),
                "frame {i}"
            );
            assert_eq!(read, audio.video_at(), "frame {i}: read past its audio");
            assert_eq!(audio.audio_packets(), whole.audio_packets(), "frame {i}");
            assert_eq!(audio.audio(1), whole.audio(1));
            assert_eq!(audio.audio(2), None);
            // Holding more, up to the whole frame, changes nothing.
            for n in audio.video_at()..=frame.len() {
                assert_eq!(h.split_audio(i, &frame[..n]).unwrap(), audio, "{n} bytes");
            }
            got.push((audio.video_at(), asks));
        }
        assert_eq!(got, [(28, 2), (8, 0), (12, 1)]);
    }

    #[test]
    fn a_prefix_short_of_the_audio_part_asks_for_more_naming_the_frame() {
        let bytes = two_track_bink2().build();
        let h = read_ok(&bytes);
        let frame = frame_of(&h, &bytes, 0);
        // Each prefix of frame 0's 28 audio bytes asks for a length word, or
        // the packet the last word announced and, after track 0's, track 1's
        // word, by hand.
        for n in 0..28 {
            let want = match n {
                0..4 => ("audio length", 4),
                4..12 => ("audio packet", 16),
                12..16 => ("audio length", 16),
                _ => ("audio packet", 28),
            };
            let e = h.split_audio(0, &frame[..n]).unwrap_err();
            assert_eq!(
                (e.field(), e.needs_more_of_frame()),
                (want.0, Some(want.1)),
                "{n} bytes"
            );
            assert_eq!(
                (e.layer(), e.frame()),
                (Layer::Container, Some(0)),
                "{n} bytes"
            );
        }
        // Frame 2, so a refusal naming frame 0 would show.
        let frame = frame_of(&h, &bytes, 2);
        let e = h.split_audio(2, &frame[..8]).unwrap_err();
        assert_eq!((e.needs_more_of_frame(), e.frame()), (Some(12), Some(2)));
    }

    /// The split's ask counts from the frame's first byte, where
    /// `Header::read`'s counts from the file's, and each says which: a caller
    /// reading `needs_more` as a file prefix never gets a frame's ask.
    #[test]
    fn a_frames_ask_counts_from_the_frame_and_says_so() {
        let bytes = two_track_bink2().build();
        let h = read_ok(&bytes);
        let frame = frame_of(&h, &bytes, 2);
        assert!(h.frame_range(2).unwrap().start > 12);
        let e = h.split_audio(2, &frame[..8]).unwrap_err();
        assert_eq!(e.needs_more(), None, "{e}");
        assert_eq!(
            (e.kind(), e.needs_more_of_frame()),
            (&Kind::NeedMoreOfFrame { total: 12 }, Some(12))
        );
        assert_eq!(
            e.to_string(),
            "the container's audio packet in frame 2 needs the first 12 bytes of the frame"
        );
    }

    #[test]
    fn the_shared_walks_refusals_equal_split_frames() {
        let mut cut = words(&[4, 0]);
        cut.extend([0, 0]);
        for (raw, tracks) in [
            (words(&[2, 0, 0]), 1),
            (words(&[12, 0, 0]), 1),
            (words(&[u32::MAX, 0]), 1),
            (cut, 2),
            (words(&[4, 0]), 2),
            (words(&[4, 0, 9, 0]), 2),
        ] {
            let (h, frame) = one_frame(raw, tracks);
            let whole = h.split_frame(0, &frame).unwrap_err();
            assert_eq!(h.split_audio(0, &frame).unwrap_err(), whole);
            // Every prefix asks for more inside the frame or refuses alike.
            let mut refused = 0;
            for n in 0..=frame.len() {
                match h.split_audio(0, &frame[..n]) {
                    Ok(a) => panic!("{whole}: {n} bytes split into {a:?}"),
                    Err(e) => match e.needs_more_of_frame() {
                        Some(total) => assert!(n < total as usize && total as usize <= frame.len()),
                        None => {
                            assert_eq!(e, whole, "{n} bytes");
                            refused += 1;
                        }
                    },
                }
            }
            assert!(refused >= 1, "{whole}");
        }
        // Past the last frame, a frame the file cuts and too many bytes.
        let (m, whole) = valid();
        let h = read_ok(&whole);
        assert_eq!(
            h.split_audio(3, &[]).unwrap_err(),
            h.split_frame(3, &[]).unwrap_err()
        );
        let long =
            &whole[m.layout().frames[1].start as usize - 1..m.layout().frames[1].end as usize];
        assert_eq!(
            h.split_audio(1, long).unwrap_err(),
            h.split_frame(1, long).unwrap_err()
        );
        let cut_at = m.layout().frames[1].start + 3;
        let h = Header::read(&whole[..m.layout().frames[0].start as usize], cut_at).unwrap();
        assert_eq!(
            h.split_audio(1, &[]).unwrap_err(),
            h.split_frame(1, &[]).unwrap_err()
        );
    }

    /// audio.md sections 1 and 8: after a seek to frame `f` a track's first
    /// packet starts at the sum of `⌊decoded / (2·C)⌋` over its packets in the
    /// frames before `f`, each word divided on its own. Read from the audio
    /// parts alone it equals the sum over split_frame's packets, the numbers
    /// worked by hand (summing the words first gives 1,501 and 7), and the
    /// clock of a decoder that played those packets.
    #[test]
    fn the_start_sample_after_a_seek_comes_from_the_audio_parts_alone() {
        use crate::audio_dct::{TrackParams, writer};
        let stereo = TrackParams::new(Family::Bink2, b'g', 48_000, 0x7000, 8_192).unwrap();
        let mono = TrackParams::new(Family::Bink2, b'g', 44_100, 0x5000, 8_192).unwrap();
        // One block each (`decoded` under a block's bytes), its word as given.
        let packet = |p: &TrackParams, decoded: u32| {
            let b = writer::packet(decoded, &[writer::silent_block(p)]);
            Some(AudioSpec::new(decoded, b[4..].to_vec()))
        };
        // Keyframes at 0, 2 and 4. Stereo: 4,003 and 2,002 (1,000 and 500),
        // 29 (7) and 8 (2); mono: 3, 5 and 7 (1, 2 and 3).
        let frames = [
            (true, packet(&stereo, 4_003), packet(&mono, 3)),
            (false, packet(&stereo, 2_002), packet(&mono, 5)),
            (true, None, packet(&mono, 7)),
            (false, packet(&stereo, 29), None),
            (true, packet(&stereo, 8), None),
        ];
        let mut m = Movie::new(Family::Bink2, b'g', 32, 32)
            .track(TrackSpec::new(0x7000, 48_000, 0, 8_192))
            .track(TrackSpec::new(0x5000, 44_100, 1, 8_192));
        for (key, a, b) in frames {
            m = m.frame(FrameSpec::new(key, vec![a, b], vec![0; 4]));
        }
        let bytes = m.build();
        let h = read_ok(&bytes);
        let mut decoders = [
            crate::audio::open(&h, 0).unwrap(),
            crate::audio::open(&h, 1).unwrap(),
        ];
        let (mut from_prefixes_sum, mut from_splits) = ([0u64; 2], [0u64; 2]);
        let mut starts = Vec::new();
        for i in 0..h.frame_count() {
            if h.is_keyframe(i) == Some(true) {
                assert_eq!(from_prefixes_sum, from_splits, "frame {i}");
                let clocks = decoders.each_ref().map(|d| d.stated_samples());
                assert_eq!(clocks, from_prefixes_sum, "frame {i}");
                starts.push((i, from_prefixes_sum));
            }
            let frame = frame_of(&h, &bytes, i);
            let (audio, _, _) = from_prefixes(&h, frame, i);
            let whole = h.split_frame(i, frame).unwrap();
            for (k, t) in h.tracks().iter().enumerate() {
                let c = t.channels();
                from_prefixes_sum[k] += audio
                    .audio(k)
                    .map_or(0, |p| u64::from(p.samples_per_channel(c)));
                from_splits[k] += whole
                    .audio(k)
                    .map_or(0, |p| u64::from(p.samples_per_channel(c)));
                if let Some(p) = whole.audio(k) {
                    decoders[k].decode(&p, &mut Vec::new()).unwrap();
                }
            }
        }
        assert_eq!(starts, [(0, [0, 0]), (2, [1_500, 3]), (4, [1_507, 6])]);
    }
}
