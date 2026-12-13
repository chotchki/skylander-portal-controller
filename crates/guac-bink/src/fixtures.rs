//! Movies built in code (design decision 8): a container writer that lays out
//! a whole file from a family, revision, size, rate, tracks and frames, with a
//! header and index that agree with them, plus [`Movie::layout`] and
//! [`put_u32`] so a test can break one field on purpose. The codec writers
//! (audio, video) arrive with their layers and hand their packets in here.
//!
//! Nothing written here leaves the test that made it: no Bink magic is ever
//! committed (the game-magic guard).

use std::ops::Range;

use crate::container::{FIXED_LEN, has_extra_word};
use crate::error::Family;

/// One track's three table entries, as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackSpec {
    pub flags: u16,
    pub sample_rate: u16,
    pub id: u32,
    pub largest_decoded: u32,
}

impl TrackSpec {
    pub fn new(flags: u16, sample_rate: u16, id: u32, largest_decoded: u32) -> Self {
        TrackSpec {
            flags,
            sample_rate,
            id,
            largest_decoded,
        }
    }
}

/// One audio packet: the decoded-size word and the bitstream after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioSpec {
    pub decoded_bytes: u32,
    pub bitstream: Vec<u8>,
}

impl AudioSpec {
    pub fn new(decoded_bytes: u32, bitstream: Vec<u8>) -> Self {
        AudioSpec {
            decoded_bytes,
            bitstream,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameBody {
    /// One entry a track (missing entries are no audio), then the video
    /// packet; written with correct audio lengths.
    Packets {
        audio: Vec<Option<AudioSpec>>,
        video: Vec<u8>,
    },
    /// Written verbatim, for frames that are wrong on purpose.
    Raw(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameSpec {
    pub keyframe: bool,
    pub body: FrameBody,
}

impl FrameSpec {
    pub fn new(keyframe: bool, audio: Vec<Option<AudioSpec>>, video: Vec<u8>) -> Self {
        FrameSpec {
            keyframe,
            body: FrameBody::Packets { audio, video },
        }
    }

    pub fn raw(keyframe: bool, bytes: Vec<u8>) -> Self {
        FrameSpec {
            keyframe,
            body: FrameBody::Raw(bytes),
        }
    }

    fn bytes(&self, tracks: usize) -> Vec<u8> {
        match &self.body {
            FrameBody::Raw(b) => b.clone(),
            FrameBody::Packets { audio, video } => {
                assert!(
                    audio.len() <= tracks,
                    "a frame with {} audio packets in a movie of {tracks} tracks",
                    audio.len()
                );
                let mut out = Vec::new();
                for k in 0..tracks {
                    match audio.get(k).and_then(Option::as_ref) {
                        None => out.extend(0u32.to_le_bytes()),
                        Some(a) => {
                            let len = u32::try_from(4 + a.bitstream.len())
                                .expect("an audio packet under 4 GiB");
                            out.extend(len.to_le_bytes());
                            out.extend(a.decoded_bytes.to_le_bytes());
                            out.extend(&a.bitstream);
                        }
                    }
                }
                out.extend(video);
                out
            }
        }
    }
}

/// Where [`Movie::build`] put things, in file offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// The fixed part's length: 44, or 48 with the extra word.
    pub fixed_len: u64,
    pub index_at: u64,
    pub frames: Vec<Range<u64>>,
    pub file_size: u64,
}

/// A whole movie, written by [`build`](Self::build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Movie {
    pub family: Family,
    pub revision: u8,
    pub width: u32,
    pub height: u32,
    pub rate: (u32, u32),
    pub video_flags: u32,
    /// Written only for a revision that carries the word.
    pub extra: u32,
    pub tracks: Vec<TrackSpec>,
    pub frames: Vec<FrameSpec>,
}

impl Movie {
    /// No tracks, no frames, 30 frames a second, video flags 0. A movie needs
    /// at least one frame to be valid.
    pub fn new(family: Family, revision: u8, width: u32, height: u32) -> Self {
        Movie {
            family,
            revision,
            width,
            height,
            rate: (30, 1),
            video_flags: 0,
            extra: 0,
            tracks: Vec::new(),
            frames: Vec::new(),
        }
    }

    pub fn rate(mut self, numerator: u32, denominator: u32) -> Self {
        self.rate = (numerator, denominator);
        self
    }

    pub fn video_flags(mut self, flags: u32) -> Self {
        self.video_flags = flags;
        self
    }

    pub fn extra(mut self, word: u32) -> Self {
        self.extra = word;
        self
    }

    pub fn track(mut self, track: TrackSpec) -> Self {
        self.tracks.push(track);
        self
    }

    pub fn frame(mut self, frame: FrameSpec) -> Self {
        self.frames.push(frame);
        self
    }

    fn fixed_len(&self) -> usize {
        if has_extra_word(self.family, self.revision) {
            FIXED_LEN + 4
        } else {
            FIXED_LEN
        }
    }

    /// # Panics
    /// As [`build`](Self::build) does.
    pub fn layout(&self) -> Layout {
        let fixed = self.fixed_len() as u64;
        let index_at = fixed + 12 * self.tracks.len() as u64;
        let mut at = index_at + 4 * (self.frames.len() as u64 + 1);
        let frames = self
            .frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let len = f.bytes(self.tracks.len()).len() as u64;
                assert!(
                    len.is_multiple_of(2),
                    "frame {i} is {len} bytes: an odd length puts the next offset's low bit on \
                     the keyframe bit (container.md, Frame index)"
                );
                let r = at..at + len;
                at += len;
                r
            })
            .collect();
        Layout {
            fixed_len: fixed,
            index_at,
            frames,
            file_size: at,
        }
    }

    /// The file. The size field, the largest-frame field, both frame counts and
    /// the index come from the frames; a test breaks one with [`put_u32`].
    ///
    /// # Panics
    /// On a file past 4 GiB, a frame with more audio packets than tracks or a
    /// frame of odd length (the reader would take the next offset's low bit
    /// as a keyframe bit and the movie would not read back as written).
    pub fn build(&self) -> Vec<u8> {
        let n = self.tracks.len();
        let frames: Vec<Vec<u8>> = self.frames.iter().map(|f| f.bytes(n)).collect();
        let layout = self.layout();
        let w32 = |v: u64| u32::try_from(v).expect("a fixture under 4 GiB");
        let largest = frames.iter().map(Vec::len).max().unwrap_or(0) as u64;

        let mut out = Vec::with_capacity(layout.file_size as usize);
        let magic = self.family.magic();
        out.extend(magic);
        out.push(self.revision);
        for word in [
            w32(layout.file_size - 8),
            w32(self.frames.len() as u64),
            w32(largest),
            w32(self.frames.len() as u64),
            self.width,
            self.height,
            self.rate.0,
            self.rate.1,
            self.video_flags,
            w32(n as u64),
        ] {
            out.extend(word.to_le_bytes());
        }
        if self.fixed_len() > FIXED_LEN {
            out.extend(self.extra.to_le_bytes());
        }
        for t in &self.tracks {
            out.extend(t.largest_decoded.to_le_bytes());
        }
        for t in &self.tracks {
            out.extend(t.sample_rate.to_le_bytes());
            out.extend(t.flags.to_le_bytes());
        }
        for t in &self.tracks {
            out.extend(t.id.to_le_bytes());
        }
        for (f, r) in self.frames.iter().zip(&layout.frames) {
            out.extend((w32(r.start) | u32::from(f.keyframe)).to_le_bytes());
        }
        out.extend(w32(layout.file_size).to_le_bytes());
        for f in frames {
            out.extend(f);
        }
        debug_assert_eq!(out.len() as u64, layout.file_size);
        out
    }
}

/// Breaks one field of a built file: the little-endian word at `at`.
pub fn put_u32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// A few valid movies of different shapes: the property test's seeds.
pub fn seeds() -> Vec<Vec<u8>> {
    let video = |n: usize, fill: u8| vec![fill; n];
    let tone = |n: usize| (0..n as u8).collect::<Vec<u8>>();
    vec![
        // Bink 1, no audio, one keyframe.
        Movie::new(Family::Bink1, b'i', 64, 48)
            .frame(FrameSpec::new(true, vec![], video(16, 1)))
            .frame(FrameSpec::new(false, vec![], video(8, 2)))
            .frame(FrameSpec::new(false, vec![], video(4, 3)))
            .build(),
        // Bink 1 with a mono track carried ahead of the picture.
        Movie::new(Family::Bink1, b'i', 1040, 620)
            .rate(1_087_911, 33_250)
            .track(TrackSpec::new(0x5000, 44_100, 0, 2 * 34_560))
            .frame(FrameSpec::new(
                true,
                vec![Some(AudioSpec::new(2 * 34_560, tone(24)))],
                video(20, 4),
            ))
            .frame(FrameSpec::new(
                false,
                vec![Some(AudioSpec::new(2 * 1_920, tone(8)))],
                video(12, 5),
            ))
            .build(),
        // Bink 2 revision i: the extra word, three tracks, two keyframes.
        Movie::new(Family::Bink2, b'i', 1280, 720)
            .extra(0x0204_0c00)
            .track(TrackSpec::new(0x7000, 48_000, 0, 4 * 1_920))
            .track(TrackSpec::new(0x5000, 48_000, 1, 2 * 1_920))
            .track(TrackSpec::new(0x5000, 32_000, 5, 2 * 1_920))
            .frame(FrameSpec::new(
                true,
                vec![
                    Some(AudioSpec::new(4 * 36_480, tone(16))),
                    Some(AudioSpec::new(2 * 36_480, tone(12))),
                    None,
                ],
                video(32, 6),
            ))
            .frame(FrameSpec::new(false, vec![None, None, None], video(8, 7)))
            .frame(FrameSpec::new(
                true,
                vec![None, Some(AudioSpec::new(2 * 1_920, vec![])), None],
                video(4, 8),
            ))
            .build(),
        // Bink 2 revision g and f, small.
        Movie::new(Family::Bink2, b'g', 32, 32)
            .track(TrackSpec::new(0x5000, 48_000, 2, 8))
            .frame(FrameSpec::new(true, vec![None], video(4, 9)))
            .build(),
        Movie::new(Family::Bink2, b'f', 32, 32)
            .rate(25, 1)
            .frame(FrameSpec::new(true, vec![], video(8, 10)))
            .frame(FrameSpec::new(true, vec![], video(8, 11)))
            .build(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn le32(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn the_writer_lays_out_header_tables_index_and_frames() {
        let m = Movie::new(Family::Bink2, b'i', 320, 240)
            .rate(30_000, 1_001)
            .video_flags(0x10)
            .extra(0xabcd)
            .track(TrackSpec::new(0x5000, 48_000, 9, 100))
            .frame(FrameSpec::new(
                true,
                vec![Some(AudioSpec::new(64, vec![7, 7]))],
                vec![1, 2, 3, 4],
            ))
            .frame(FrameSpec::new(false, vec![None], vec![4, 5]));
        let b = m.build();
        assert_eq!(&b[..4], b"KB2i");
        let words: Vec<u32> = (4..48).step_by(4).map(|at| le32(&b, at)).collect();
        // size-8, frames, largest (length, decoded, 2 bytes of audio and 4 of
        // video: 14), frames, width, height, rate, flags, tracks, extra
        assert_eq!(
            words,
            vec![
                b.len() as u32 - 8,
                2,
                14,
                2,
                320,
                240,
                30_000,
                1_001,
                0x10,
                1,
                0xabcd
            ]
        );
        assert_eq!(le32(&b, 48), 100);
        assert_eq!(&b[52..56], &[0x80, 0xbb, 0x00, 0x50]);
        assert_eq!(le32(&b, 56), 9);
        let layout = m.layout();
        assert_eq!(layout.fixed_len, 48);
        assert_eq!(layout.index_at, 60);
        assert_eq!(layout.frames, vec![72..86, 86..92]);
        assert_eq!(layout.file_size, b.len() as u64);
        assert_eq!(le32(&b, 60), 72 | 1);
        assert_eq!(le32(&b, 64), 86);
        assert_eq!(le32(&b, 68), 92);
        assert_eq!(&b[72..86], &[6, 0, 0, 0, 64, 0, 0, 0, 7, 7, 1, 2, 3, 4]);
        assert_eq!(&b[86..], &[0, 0, 0, 0, 4, 5]);
        // and it reads back as written
        let h = crate::Header::read(&b, b.len() as u64).unwrap();
        let read: Vec<_> = h
            .frames()
            .map(|f| f.map(|f| (f.range, f.keyframe)))
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            read,
            layout
                .frames
                .into_iter()
                .zip([true, false])
                .collect::<Vec<_>>()
        );
    }

    #[test]
    #[should_panic(expected = "audio packets in a movie of")]
    fn one_more_audio_packet_than_tracks_is_a_bug() {
        Movie::new(Family::Bink2, b'g', 8, 8)
            .track(TrackSpec::new(0x5000, 48_000, 0, 8))
            .frame(FrameSpec::new(true, vec![None, None], vec![0; 4]))
            .build();
    }

    #[test]
    #[should_panic(expected = "frame 1 is 11 bytes")]
    fn a_frame_of_odd_length_is_a_bug() {
        Movie::new(Family::Bink2, b'g', 8, 8)
            .frame(FrameSpec::raw(true, vec![0; 4]))
            .frame(FrameSpec::raw(false, vec![0; 11]))
            .layout();
    }

    #[test]
    fn the_extra_word_is_left_out_where_the_revision_has_none() {
        let b = Movie::new(Family::Bink1, b'i', 8, 8)
            .extra(0xffff_ffff)
            .frame(FrameSpec::new(true, vec![], vec![]))
            .build();
        // 44 fixed + an index of two words, and no frame bytes
        assert_eq!(b.len(), 44 + 8);
        assert_eq!(le32(&b, 44), 52 | 1);
    }

    #[test]
    fn a_raw_frame_is_written_verbatim() {
        let m = Movie::new(Family::Bink2, b'g', 8, 8)
            .track(TrackSpec::new(0x5000, 48_000, 0, 8))
            .frame(FrameSpec::raw(true, vec![3, 0, 0, 0]));
        let b = m.build();
        assert_eq!(&b[b.len() - 4..], &[3, 0, 0, 0]);
    }

    #[test]
    fn put_u32_overwrites_one_word() {
        let mut b = vec![0u8; 8];
        put_u32(&mut b, 2, 0x0403_0201);
        assert_eq!(b, vec![0, 0, 1, 2, 3, 4, 0, 0]);
    }
}
