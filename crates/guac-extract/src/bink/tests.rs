//! The bink verbs on movies built in code by guac-bink's writers (nothing
//! from a disc): each writer's bytes worked out from the open formats, the
//! pictures and samples against the crate's own decode, each refusal, and
//! what a failure leaves.

use std::io::Cursor;

use guac_bink::audio_dct::TrackParams;
use guac_bink::audio_dct::writer::{self as aw, HeadValue};
use guac_bink::fixtures::{AudioSpec, FrameSpec, Movie, TrackSpec};
use guac_bink::video1::writer::{self as vw, Block, Picture, PlaneSpec};
use guac_bink::{Family, Frame, Plane};

use super::*;

const W: u32 = 32;
const H: u32 = 24;
/// Eruptor's rate (container.md, Time): not round.
const ERUPTOR: (u32, u32) = (1_087_911, 33_250);
const MONO: u16 = 0x5000;
const STEREO: u16 = 0x7000;

fn raw(seed: usize) -> Block {
    Block::Raw(std::array::from_fn(|i| (seed * 37 + i * 7) as u8))
}

/// Three 32 by 24 pictures that differ: a keyframe of raw luma blocks and
/// filled chroma, then skips with one fill (it reads the reference), then
/// raw luma again. The chroma grid is 2 by 2 blocks, 16 by 16 decoded and 16
/// by 12 shown, so the writer has to drop rows.
fn picture(i: usize) -> Picture {
    let fill = |c: usize| Block::Fill(c as u8);
    match i % 3 {
        0 => Picture {
            y: PlaneSpec::grid(4, 3, |x, y| raw(x + 4 * y)),
            v: PlaneSpec::grid(2, 2, |x, y| fill(100 + x + 2 * y)),
            u: PlaneSpec::grid(2, 2, |x, y| fill(50 + x + 2 * y)),
        },
        1 => Picture {
            y: PlaneSpec::grid(4, 3, |x, y| {
                if (x, y) == (1, 1) {
                    fill(7)
                } else {
                    Block::Skip
                }
            }),
            v: PlaneSpec::grid(2, 2, |_, _| Block::Skip),
            u: PlaneSpec::grid(2, 2, |_, _| fill(9)),
        },
        _ => Picture {
            y: PlaneSpec::grid(4, 3, |x, y| raw(3 + x * y)),
            v: PlaneSpec::grid(2, 2, |_, _| fill(200)),
            u: PlaneSpec::grid(2, 2, |_, _| Block::Skip),
        },
    }
}

/// One track of a built movie: its table entries, a tone that tells it from
/// the others, and how many blocks each frame's packet holds (0: none).
#[derive(Clone)]
struct T {
    id: u32,
    flags: u16,
    rate: u16,
    tone: i32,
    blocks: Vec<usize>,
}

impl T {
    fn new(id: u32, flags: u16, rate: u16, tone: i32, blocks: &[usize]) -> T {
        T {
            id,
            flags,
            rate,
            tone,
            blocks: blocks.to_vec(),
        }
    }

    fn params(&self) -> TrackParams {
        TrackParams::new(
            Family::Bink1,
            b'i',
            u32::from(self.rate),
            self.flags,
            guac_bink::audio_dct::MAX_LARGEST_DECODED,
        )
        .unwrap()
    }

    /// A block with a few coefficients set, so its samples aren't silence
    /// and differ from another tone's.
    fn block(&self) -> aw::Block {
        let p = self.params();
        aw::Block::new(
            (0..p.channels())
                .map(|c| {
                    aw::channel(
                        &p,
                        [HeadValue::new(20, 1 << 22, self.tone < 0), HeadValue::ZERO],
                        40,
                        &[(4 + c, 3 + self.tone.abs()), (9 + 2 * c, -2)],
                        3,
                    )
                })
                .collect(),
        )
    }

    fn packet(&self, frame: usize) -> Option<AudioSpec> {
        let n = *self.blocks.get(frame)?;
        (n > 0).then(|| {
            let blocks = vec![self.block(); n];
            AudioSpec::new(aw::decoded_for(&self.params(), n), aw::bitstream(&blocks))
        })
    }
}

/// A Bink 1 movie of `frames` pictures at `rate` with these tracks.
fn movie(tracks: &[T], frames: usize, rate: (u32, u32)) -> Vec<u8> {
    let mut m = Movie::new(Family::Bink1, b'i', W, H).rate(rate.0, rate.1);
    for t in tracks {
        let largest = aw::decoded_for(&t.params(), 8);
        m = m.track(TrackSpec::new(t.flags, t.rate, t.id, largest));
    }
    for f in 0..frames {
        let audio = tracks.iter().map(|t| t.packet(f)).collect();
        let video = vw::packet(W as usize, H as usize, &picture(f));
        m = m.frame(FrameSpec::new(f == 0, audio, video));
    }
    m.build()
}

fn source(bytes: &[u8]) -> Source<Cursor<Vec<u8>>> {
    Source::new(Cursor::new(bytes.to_vec()), bytes.len() as u64, "m.bik").unwrap()
}

/// The movie through [`Plan`] into memory: the result, the Y4M and the WAV.
fn convert_mem(bytes: &[u8], want: Want) -> (Result<Converted>, Vec<u8>, Vec<u8>) {
    let mut src = source(bytes);
    let mut y4m = Vec::new();
    let mut wav = Cursor::new(Vec::new());
    let r = Plan::prepare(Path::new("m.bik"), src.header(), want).and_then(|plan| {
        plan.run(
            &mut src,
            Some((&mut y4m, Path::new("v.y4m"))),
            Some((&mut wav, Path::new("a.wav"))),
        )
    });
    (r, y4m, wav.into_inner())
}

fn want_all(track: Option<u32>) -> Want {
    Want {
        video: true,
        audio: true,
        track,
    }
}

/// Every picture the crate's own decoder gives, as tightly packed 4:2:0.
fn own_pictures(bytes: &[u8]) -> Vec<Vec<u8>> {
    let h = Header::read(bytes, bytes.len() as u64).unwrap();
    let mut dec = video::open(&h).unwrap();
    h.frames()
        .map(|f| {
            let f = f.unwrap();
            let r = f.range.start as usize..f.range.end as usize;
            let parts = h.split_frame(f.index, &bytes[r]).unwrap();
            let mut out = Vec::new();
            dec.decode(parts.video(), f.keyframe)
                .unwrap()
                .write_i420(&mut out);
            out
        })
        .collect()
}

/// Every sample the crate's own decoder gives track `k`, as 16-bit by
/// audio.md section 7's rule, and its channel count.
fn own_samples(bytes: &[u8], k: usize) -> (Vec<i16>, u16) {
    let h = Header::read(bytes, bytes.len() as u64).unwrap();
    let mut dec = audio::open(&h, k).unwrap();
    let mut floats = Vec::new();
    for f in h.frames() {
        let f = f.unwrap();
        let r = f.range.start as usize..f.range.end as usize;
        if let Some(p) = h.split_frame(f.index, &bytes[r]).unwrap().audio(k) {
            dec.decode(&p, &mut floats).unwrap();
        }
    }
    let mut out = Vec::new();
    audio::to_i16(&floats, &mut out);
    (out, dec.channels())
}

/// A Y4M's header line and its frames' payloads, each checked to follow
/// `FRAME\n` and be `len` bytes, with nothing left over.
fn y4m_frames(y4m: &[u8], len: usize) -> (String, Vec<Vec<u8>>) {
    let nl = y4m.iter().position(|&b| b == b'\n').unwrap();
    let head = String::from_utf8(y4m[..=nl].to_vec()).unwrap();
    let mut rest = &y4m[nl + 1..];
    let mut frames = Vec::new();
    while !rest.is_empty() {
        assert!(rest.starts_with(b"FRAME\n"), "a frame without its tag");
        assert!(rest.len() >= 6 + len, "a short last frame");
        frames.push(rest[6..6 + len].to_vec());
        rest = &rest[6 + len..];
    }
    (head, frames)
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// A WAV's fields read back by RIFF's layout: channels, rate and samples,
/// every size and derived field checked against the bytes there.
fn wav_read(wav: &[u8]) -> (u16, u32, Vec<i16>) {
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(le32(wav, 4) as usize, wav.len() - 8, "the RIFF size");
    assert_eq!(&wav[8..16], b"WAVEfmt ");
    assert_eq!((le32(wav, 16), le16(wav, 20)), (16, 1), "PCM's fmt chunk");
    let (c, rate) = (le16(wav, 22), le32(wav, 24));
    assert_eq!(le32(wav, 28), rate * 2 * u32::from(c), "the byte rate");
    assert_eq!((le16(wav, 32), le16(wav, 34)), (2 * c, 16), "block, bits");
    assert_eq!(&wav[36..40], b"data");
    assert_eq!(le32(wav, 40) as usize, wav.len() - 44, "the data size");
    let samples = wav[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&b| i16::from_le_bytes(b))
        .collect();
    (c, rate, samples)
}

#[test]
fn the_y4m_header_carries_the_rate_as_its_fraction_and_the_range() {
    assert_eq!(
        y4m_header(1280, 720, (30, 1), Range::Limited),
        "YUV4MPEG2 W1280 H720 F30:1 C420jpeg XCOLORRANGE=LIMITED\n"
    );
    // Neither reduced (2:2 stays) nor rounded.
    assert_eq!(
        y4m_header(1040, 620, ERUPTOR, Range::Full),
        "YUV4MPEG2 W1040 H620 F1087911:33250 C420jpeg XCOLORRANGE=FULL\n"
    );
    assert_eq!(
        y4m_header(2, 4, (2, 2), Range::Limited),
        "YUV4MPEG2 W2 H4 F2:2 C420jpeg XCOLORRANGE=LIMITED\n"
    );
    // The range off the header's video flag 0x10 (colour.md, Which range).
    let header = |family, rev, flags| {
        let b = Movie::new(family, rev, 64, 48)
            .rate(ERUPTOR.0, ERUPTOR.1)
            .video_flags(flags)
            .frame(FrameSpec::new(true, vec![], vec![0; 4]))
            .build();
        Header::read(&b, b.len() as u64).unwrap()
    };
    for (family, rev, flags, range) in [
        (Family::Bink1, b'i', 0, "LIMITED"),
        (Family::Bink2, b'g', 0x10, "FULL"),
        (Family::Bink2, b'i', 0x10 | 0x4, "FULL"),
        (Family::Bink2, b'f', 0x4, "LIMITED"),
    ] {
        assert_eq!(
            y4m_header_for(&header(family, rev, flags)),
            format!("YUV4MPEG2 W64 H48 F1087911:33250 C420jpeg XCOLORRANGE={range}\n")
        );
    }
}

#[test]
fn every_frame_once_with_the_crates_own_planes() {
    let bytes = movie(&[], 5, ERUPTOR);
    let (r, y4m, _) = convert_mem(
        &bytes,
        Want {
            video: true,
            ..Want::default()
        },
    );
    assert_eq!(
        r.unwrap(),
        Converted {
            frames: 5,
            audio: None
        }
    );
    let own = own_pictures(&bytes);
    // A frame's payload: luma at the picture's size, chroma at half of it.
    let len = 32 * 24 + 2 * 16 * 12;
    let (head, frames) = y4m_frames(&y4m, len);
    assert_eq!(
        head,
        "YUV4MPEG2 W32 H24 F1087911:33250 C420jpeg XCOLORRANGE=LIMITED\n"
    );
    assert_eq!(frames.len(), 5);
    assert_eq!(frames, own);
    // The movie's pictures differ, so an order or a repeat would show.
    assert!(own.windows(2).all(|w| w[0] != w[1]));
}

fn plane(w: usize, h: usize, base: u8) -> Plane {
    let mut p = Plane::padded(w, h, w + 3, h + 1);
    for (i, b) in p.data_mut().iter_mut().enumerate() {
        *b = base.wrapping_add(i as u8);
    }
    p
}

#[test]
fn an_odd_picture_has_chroma_of_half_its_size_rounded_up() {
    let header = y4m_header(5, 3, (30, 1), Range::Limited);
    assert_eq!(
        header,
        "YUV4MPEG2 W5 H3 F30:1 C420jpeg XCOLORRANGE=LIMITED\n"
    );
    let mut out = Vec::new();
    let mut y = Y4m::start(&mut out, &header, 5, 3).unwrap();
    let f = Frame::new(plane(5, 3, 0), plane(3, 2, 100), plane(3, 2, 200));
    y.frame(&f).unwrap();
    assert_eq!(y.frames(), 1);
    // Rows of 5 out of a stride of 8, then 3 out of 6: the padding dropped.
    let mut want = header.into_bytes();
    want.extend(b"FRAME\n");
    want.extend([0, 1, 2, 3, 4, 8, 9, 10, 11, 12, 16, 17, 18, 19, 20]);
    want.extend([100, 101, 102, 106, 107, 108]);
    want.extend([200, 201, 202, 206, 207, 208]);
    assert_eq!(out, want);

    // Chroma of half the size rounded down, a plane of the other size or a
    // picture of another size would not read back as this stream's.
    for (f, at) in [
        (
            Frame::new(plane(5, 3, 0), plane(2, 1, 0), plane(2, 1, 0)),
            "a 2x1 plane in a 5x3 Y4M stream, which holds 3x2 there",
        ),
        (
            Frame::new(plane(5, 3, 0), plane(3, 2, 0), plane(3, 1, 0)),
            "a 3x1 plane",
        ),
        (
            Frame::new(plane(4, 3, 0), plane(2, 2, 0), plane(2, 2, 0)),
            "a 4x3 plane in a 5x3 Y4M stream, which holds 5x3 there",
        ),
    ] {
        let mut out = Vec::new();
        let mut y = Y4m::start(&mut out, "", 5, 3).unwrap();
        let e = y.frame(&f).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        assert!(e.to_string().starts_with(at), "{e}");
        assert_eq!(y.frames(), 0);
        assert!(
            out.is_empty(),
            "a refused picture wrote {} bytes",
            out.len()
        );
    }
}

#[test]
fn the_wav_header_says_its_sizes_mono_and_stereo() {
    let mut want = b"RIFF".to_vec();
    want.extend((36u32 + 10).to_le_bytes());
    want.extend(b"WAVEfmt ");
    want.extend(16u32.to_le_bytes());
    want.extend([1, 0, 1, 0]); // PCM, mono
    want.extend(44_100u32.to_le_bytes());
    want.extend(88_200u32.to_le_bytes());
    want.extend([2, 0, 16, 0]);
    want.extend(b"data");
    want.extend(10u32.to_le_bytes());
    assert_eq!(wav_header(1, 44_100, 10).unwrap(), want.as_slice());
    let stereo = wav_header(2, 48_000, 7_680).unwrap();
    assert_eq!(le32(&stereo, 4), 36 + 7_680);
    assert_eq!(le16(&stereo, 22), 2);
    assert_eq!(le32(&stereo, 24), 48_000);
    assert_eq!(le32(&stereo, 28), 192_000);
    assert_eq!(le16(&stereo, 32), 4);
    assert_eq!(le32(&stereo, 40), 7_680);

    // Through the writer: the sizes are what was written, the samples
    // audio.md section 7's 16-bit values, a channel's count cut at the limit.
    for (c, rate, limit) in [(1u16, 44_100u32, 3u64), (2, 48_000, 2)] {
        let mut sink = Cursor::new(Vec::new());
        let mut w = Wav::start(&mut sink, c, rate, limit).unwrap();
        w.samples(&[0.5, -0.25], u64::MAX).unwrap();
        w.samples(&[1.5 / 32_768.0, -1.0, 2.0, 0.0], u64::MAX)
            .unwrap();
        let n = w.finish().unwrap();
        let (rc, rr, s) = wav_read(sink.get_ref());
        assert_eq!((rc, rr), (c, rate));
        let all = [16_384i16, -8_192, 2, -32_768, 32_767, 0];
        assert_eq!(n, limit);
        assert_eq!(s, &all[..(limit * u64::from(c)) as usize]);
    }
    // `upto` caps what the WAV holds after a call, under the limit: a call
    // whose `upto` is at or below what it holds writes nothing.
    let mut sink = Cursor::new(Vec::new());
    let mut w = Wav::start(&mut sink, 1, 44_100, 10).unwrap();
    w.samples(&[0.5, -0.25, 1.0, -1.0], 2).unwrap();
    w.samples(&[0.125], 1).unwrap();
    w.samples(&[0.125, 0.25], 3).unwrap();
    assert_eq!(w.finish().unwrap(), 3);
    assert_eq!(wav_read(sink.get_ref()).2, [16_384, -8_192, 4_096]);
}

/// What a WAV's 32-bit sizes hold, and what happens past it: refused by the
/// movie's own length before anything is written (no RF64 is written).
#[test]
fn a_wav_past_4_gib_is_refused_before_anything_is_written() {
    let max = u32::MAX - 36;
    assert_eq!(wav_data_bytes(u128::from(max / 2), 1), Some(max - 1));
    assert_eq!(wav_data_bytes(u128::from(max / 2 + 1), 1), None);
    assert_eq!(wav_data_bytes(u128::from(max / 4), 2), Some(max - 3));
    assert_eq!(wav_data_bytes(u128::from(max / 4 + 1), 2), None);
    assert_eq!(wav_data_bytes(u128::MAX, 2), None);
    // Products that wrap to 0 in 128 bits.
    assert_eq!(wav_data_bytes(1 << 126, 2), None);
    assert_eq!(wav_data_bytes(1 << 127, 1), None);
    assert_eq!(wav_data_bytes(0, 2), Some(0));

    // One frame at a rate of 1 / (2^32 - 1): 206,158,430,160,000 samples a
    // channel at 48 kHz (AW.59's rule), 824 TB of stereo 16-bit.
    let bytes = movie(&[T::new(0, STEREO, 48_000, 0, &[1])], 1, (1, u32::MAX));
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("m.bik");
    std::fs::write(&input, &bytes).unwrap();
    let e = convert(&Request {
        input,
        video: Some(tmp.path().join("v.y4m")),
        audio: Some(tmp.path().join("a.wav")),
        track: None,
    })
    .unwrap_err();
    match &e {
        ExtractError::WavTooLarge {
            samples, channels, ..
        } => assert_eq!((*samples, *channels), (206_158_430_160_000, 2)),
        other => panic!("{other}"),
    }
    assert_eq!(listing(tmp.path()), ["m.bik"]);
}

/// A folder's names, sorted so a test compares the list whole.
fn listing(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// AW.59's end: `⌊frames · rate · den / num⌋` samples a channel, 4,401 at
/// 48 kHz over 3 frames at Eruptor's rate. A track whose packets decode past
/// it is cut there; one that decodes short of it ends where it ends.
#[test]
fn a_wav_ends_at_the_movies_length() {
    for flags in [MONO, STEREO] {
        // 3 blocks (5,760 samples) in frame 0: past the end.
        let past = movie(&[T::new(0, flags, 48_000, 1, &[3])], 3, ERUPTOR);
        let (r, _, wav) = convert_mem(&past, want_all(None));
        let t = r.unwrap().audio.unwrap();
        assert_eq!((t.length, t.written, t.decoded), (4_401, 4_401, 5_760));
        let (own, c) = own_samples(&past, 0);
        assert_eq!(own.len(), 5_760 * usize::from(c));
        let (rc, rate, s) = wav_read(&wav);
        assert_eq!((rc, rate), (c, 48_000));
        assert_eq!(s, &own[..4_401 * usize::from(c)]);
        assert!(s.iter().any(|&v| v != 0), "a silent track proves nothing");

        // 1 block in frame 0 and 1 in frame 2 (3,840): short of the end.
        let short = movie(&[T::new(0, flags, 48_000, 1, &[1, 0, 1])], 3, ERUPTOR);
        let (r, _, wav) = convert_mem(&short, want_all(None));
        let t = r.unwrap().audio.unwrap();
        assert_eq!((t.length, t.written, t.decoded), (4_401, 3_840, 3_840));
        let (own, _) = own_samples(&short, 0);
        assert_eq!(wav_read(&wav).2, own);
    }
}

/// audio.md section 1 as restated 2026-12-11 (AW.156): a track's samples run
/// out at its `decoded` sum, `Σ ⌊decoded / (2·C)⌋`, not at its last block's
/// end, so the WAV holds the lesser of that and the movie's length, nothing
/// padded after. A packet's samples past its own `decoded` are dropped, so
/// the next packet's first sample is the sum before it (section 1, Time).
#[test]
fn a_wav_ends_at_the_decoded_sum_and_drops_what_a_packet_doesnt_state() {
    for flags in [MONO, STEREO] {
        let t = T::new(0, flags, 48_000, 1, &[]);
        let p = t.params();
        let c = p.channels();
        let packet = |blocks: usize, samples: usize| {
            let bytes = u32::try_from(samples * 2 * c).unwrap();
            AudioSpec::new(bytes, aw::bitstream(&vec![t.block(); blocks]))
        };
        let build = |rate: (u32, u32), packets: Vec<Option<AudioSpec>>, frames: usize| {
            let largest = aw::decoded_for(&p, 8);
            let mut m = Movie::new(Family::Bink1, b'i', W, H)
                .rate(rate.0, rate.1)
                .track(TrackSpec::new(flags, 48_000, 0, largest));
            for f in 0..frames {
                let audio = vec![packets.get(f).cloned().flatten()];
                m = m.frame(FrameSpec::new(
                    f == 0,
                    audio,
                    vw::packet(32, 24, &picture(f)),
                ));
            }
            m.build()
        };
        // [probe:short]'s shape: 40 frames at 30 fps (64,000 samples a
        // channel), one packet of 3 blocks (5,760) stating 3,940.
        let short = build((30, 1), vec![Some(packet(3, 3_940))], 40);
        let (r, _, wav) = convert_mem(&short, want_all(None));
        let tr = r.unwrap().audio.unwrap();
        assert_eq!((tr.length, tr.written, tr.decoded), (64_000, 3_940, 5_760));
        let (own, _) = own_samples(&short, 0);
        assert_eq!(own.len(), 5_760 * c);
        assert_eq!(wav_read(&wav).2, &own[..3_940 * c]);

        // A packet short in the middle: 2 blocks (3,840) stating 3,000, then
        // 1 whole block; the movie (3 frames at Eruptor's rate) ends at 4,401.
        let mid = build(
            ERUPTOR,
            vec![Some(packet(2, 3_000)), Some(packet(1, 1_920))],
            3,
        );
        let (r, _, wav) = convert_mem(&mid, want_all(None));
        let tr = r.unwrap().audio.unwrap();
        assert_eq!((tr.length, tr.written, tr.decoded), (4_401, 4_401, 5_760));
        let (own, _) = own_samples(&mid, 0);
        let want = [&own[..3_000 * c], &own[3_840 * c..(3_840 + 1_401) * c]].concat();
        assert_eq!(wav_read(&wav).2, want);
        assert!(
            want.iter().any(|&v| v != 0),
            "a silent track proves nothing"
        );
    }
}

#[test]
fn a_track_is_taken_by_its_id_wherever_it_sits() {
    let tracks = [
        T::new(0, STEREO, 48_000, 0, &[2, 1]),
        T::new(1, MONO, 48_000, -1, &[2, 1]),
        T::new(5, STEREO, 48_000, 3, &[2, 1]),
    ];
    let bytes = movie(&tracks, 2, (30, 1));
    let own: Vec<Vec<i16>> = (0..3).map(|k| own_samples(&bytes, k).0).collect();
    assert!(own[0] != own[2], "tracks 0 and 2 decode alike");
    for (id, k) in [(0, 0), (1, 1), (5, 2)] {
        let (r, _, wav) = convert_mem(&bytes, want_all(Some(id)));
        let t = r.unwrap().audio.unwrap();
        assert_eq!((t.id, t.position), (id, k));
        // 2 frames at 30 fps end at 3,200 samples a channel.
        let c = tracks[k].params().channels();
        assert_eq!(wav_read(&wav).2, &own[k][..3_200 * c], "id {id}");
    }
}

/// container.md, Header (restated 2026-12-11, pinned at AW.171): asked for an
/// id two tracks carry, the first in header order is taken (RAD's DLL's rule;
/// RAD's converter takes the last) and the file isn't refused. Ids 4, 0, 0;
/// 0, 0; and 0, 0, 7, where 7 still takes its own; each track a tone of its
/// own, so the last id-0 track is plainly another sound.
#[test]
fn a_repeated_id_takes_the_first_track_in_header_order() {
    for ids in [&[4u32, 0, 0][..], &[0, 0], &[0, 0, 7]] {
        let tones = [(MONO, 0), (STEREO, 2), (STEREO, -3)];
        let tracks: Vec<T> = ids
            .iter()
            .zip(tones)
            .map(|(&id, (flags, tone))| T::new(id, flags, 48_000, tone, &[2, 1]))
            .collect();
        let bytes = movie(&tracks, 2, (30, 1));
        let first = ids.iter().position(|&id| id == 0).unwrap();
        let own: Vec<Vec<i16>> = (0..ids.len()).map(|k| own_samples(&bytes, k).0).collect();
        // 2 frames at 30 fps end at 3,200 samples a channel.
        let n = 3_200 * tracks[first].params().channels();
        for (k, o) in own.iter().enumerate() {
            if k != first && ids[k] == 0 {
                let apart = o
                    .iter()
                    .zip(&own[first])
                    .map(|(&a, &b)| (i32::from(a) - i32::from(b)).unsigned_abs());
                assert!(
                    apart.max() > Some(100),
                    "{ids:?}: the id-0 tracks sound alike"
                );
            }
        }
        let (r, _, wav) = convert_mem(&bytes, want_all(Some(0)));
        let t = r.unwrap().audio.unwrap();
        assert_eq!((t.id, t.position), (0, first), "{ids:?}");
        assert_eq!(wav_read(&wav).2, &own[first][..n], "{ids:?}");
        if let Some(seven) = ids.iter().position(|&id| id == 7) {
            let (r, _, _) = convert_mem(&bytes, want_all(Some(7)));
            assert_eq!(r.unwrap().audio.unwrap().position, seven);
        }
    }
}

#[test]
fn an_id_the_movie_lacks_is_refused_naming_every_id_in_header_order() {
    let tracks = [
        T::new(0, STEREO, 48_000, 0, &[1]),
        T::new(1, MONO, 48_000, 1, &[1]),
        T::new(5, STEREO, 48_000, 2, &[1]),
    ];
    let bytes = movie(&tracks, 1, (30, 1));
    let (r, y4m, wav) = convert_mem(&bytes, want_all(Some(3)));
    let e = r.unwrap_err();
    assert_eq!(
        e.to_string(),
        "GUAC-E-BINK-TRACK: m.bik: no audio track has id 3; the movie's ids, in header order: \
         0, 1, 5"
    );
    assert!(y4m.is_empty() && wav.is_empty(), "a refusal wrote");

    // In header order, not sorted.
    let mut shuffled = tracks.clone();
    shuffled.swap(0, 2);
    let (r, _, _) = convert_mem(&movie(&shuffled, 1, (30, 1)), want_all(Some(2)));
    assert!(
        r.unwrap_err()
            .to_string()
            .ends_with("in header order: 5, 1, 0"),
        "not in header order"
    );
}

#[test]
fn without_track_the_only_track_is_taken_and_several_are_refused() {
    let one = movie(&[T::new(7, MONO, 44_100, 1, &[1])], 1, (30, 1));
    let (r, _, wav) = convert_mem(&one, want_all(None));
    let t = r.unwrap().audio.unwrap();
    assert_eq!((t.id, t.position, t.rate, t.channels), (7, 0, 44_100, 1));
    // 1 frame at 30 fps: 1,470 samples.
    assert_eq!(wav_read(&wav).2, &own_samples(&one, 0).0[..1_470]);

    let tracks = [
        T::new(0, STEREO, 48_000, 0, &[1]),
        T::new(1, MONO, 48_000, 1, &[1]),
        T::new(5, STEREO, 48_000, 2, &[1]),
    ];
    let (r, y4m, wav) = convert_mem(&movie(&tracks, 1, (30, 1)), want_all(None));
    assert_eq!(
        r.unwrap_err().to_string(),
        "GUAC-E-BINK-TRACK: m.bik: the movie has 3 audio tracks, so --track has to pick one; \
         their ids, in header order: 0, 1, 5"
    );
    assert!(y4m.is_empty() && wav.is_empty());

    for asked in [None, Some(0)] {
        let (r, _, _) = convert_mem(&movie(&[], 1, (30, 1)), want_all(asked));
        assert_eq!(
            r.unwrap_err().to_string(),
            "GUAC-E-BINK-TRACK: m.bik: the movie has no audio tracks"
        );
    }
    // Video alone never asks for a track.
    let (r, _, wav) = convert_mem(
        &movie(&tracks, 1, (30, 1)),
        Want {
            video: true,
            ..Want::default()
        },
    );
    assert_eq!(r.unwrap().audio, None);
    assert!(wav.is_empty());
}

/// A movie with one track on disk in a fresh folder outside any checkout.
fn on_disk() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("m.bik");
    std::fs::write(
        &input,
        movie(&[T::new(0, STEREO, 48_000, 1, &[2, 1, 1])], 3, ERUPTOR),
    )
    .unwrap();
    (tmp, input)
}

fn request(input: &Path, video: Option<PathBuf>, audio: Option<PathBuf>) -> Request {
    Request {
        input: input.to_path_buf(),
        video,
        audio,
        track: None,
    }
}

#[test]
fn a_conversion_leaves_its_two_outputs_and_nothing_else() {
    let (tmp, input) = on_disk();
    let (v, a) = (tmp.path().join("m.y4m"), tmp.path().join("m.wav"));
    let r = convert(&request(&input, Some(v.clone()), Some(a.clone()))).unwrap();
    assert_eq!(listing(tmp.path()), ["m.bik", "m.wav", "m.y4m"]);
    let (_, mem_y4m, mem_wav) = convert_mem(&std::fs::read(&input).unwrap(), want_all(None));
    assert_eq!(std::fs::read(&v).unwrap(), mem_y4m);
    assert_eq!(std::fs::read(&a).unwrap(), mem_wav);
    assert_eq!(r.video, Some((v, mem_y4m.len() as u64)));
    assert_eq!(r.audio, Some((a, mem_wav.len() as u64)));
    assert_eq!(r.converted.frames, 3);

    // Either output alone.
    let only = tmp.path().join("only.wav");
    convert(&request(&input, None, Some(only.clone()))).unwrap();
    assert_eq!(std::fs::read(&only).unwrap(), mem_wav);
    let only = tmp.path().join("only.y4m");
    convert(&request(&input, Some(only.clone()), None)).unwrap();
    assert_eq!(std::fs::read(&only).unwrap(), mem_y4m);
    assert_eq!(
        listing(tmp.path()),
        ["m.bik", "m.wav", "m.y4m", "only.wav", "only.y4m"]
    );
}

#[test]
fn nothing_to_write_is_refused() {
    let (tmp, input) = on_disk();
    let e = convert(&request(&input, None, None)).unwrap_err();
    assert!(matches!(e, ExtractError::BinkOutput { .. }), "{e}");
    assert_eq!(listing(tmp.path()), ["m.bik"]);
}

/// The extract root's rule ([`root::enclosing_git_tree`]), for an output: a
/// `.git` in an ancestor of the path as written or as resolved.
#[test]
fn an_output_in_a_checkout_is_refused_before_anything_is_written() {
    let (tmp, input) = on_disk();
    let repo = tmp.path().join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join("sub")).unwrap();
    let outside = tmp.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(repo.join("sub"), outside.join("link")).unwrap();

    let mut cases = vec![
        repo.join("m.y4m"),
        // A parent that doesn't exist yet.
        repo.join("not/yet/m.y4m"),
    ];
    if cfg!(unix) {
        // A parent that is a symlink into the checkout.
        cases.push(outside.join("link/m.y4m"));
        cases.push(outside.join("link/new/m.y4m"));
        // A `..` after it: the kernel reads it after the link, so this is
        // the checkout's own folder, not `outside`.
        cases.push(outside.join("link").join("..").join("m.y4m"));
        cases.push(outside.join("link").join("..").join("new/m.y4m"));
    }
    for out in cases {
        for req in [
            request(&input, Some(out.clone()), None),
            request(&input, None, Some(out.clone())),
            request(&input, Some(tmp.path().join("ok.y4m")), Some(out.clone())),
        ] {
            match convert(&req) {
                Err(ExtractError::OutputInCheckout { repo: found, .. }) => assert_eq!(
                    found.canonicalize().unwrap(),
                    repo.canonicalize().unwrap(),
                    "{}",
                    out.display()
                ),
                other => panic!("{}: {other:?}", out.display()),
            }
        }
        assert_eq!(listing(tmp.path()), ["m.bik", "outside", "repo"]);
        assert_eq!(listing(&repo), [".git", "sub"]);
        assert!(listing(&repo.join("sub")).is_empty());
    }
    // A relative path is taken from the current folder, which for this test
    // is the crate's own, inside the repo's working tree.
    let cwd = std::env::current_dir().unwrap();
    if let Some(tree) = root::enclosing_git_tree(&cwd) {
        let name = format!("aw16-relative-{}.y4m", std::process::id());
        let r = convert(&request(&input, Some(PathBuf::from(&name)), None));
        let made = cwd.join(&name).exists();
        let _ = std::fs::remove_file(cwd.join(&name));
        assert!(!made, "wrote {name} into the checkout");
        match r {
            Err(ExtractError::OutputInCheckout { repo: found, .. }) => assert_eq!(found, tree),
            other => panic!("{other:?}"),
        }
    }

    // Beside the checkout is fine.
    convert(&request(&input, Some(outside.join("m.y4m")), None)).unwrap();
    assert_eq!(listing(&outside).first().map(String::as_str), Some("link"));
    assert!(outside.join("m.y4m").is_file());
}

#[test]
fn an_output_that_is_the_input_or_both_outputs_one_file_is_refused() {
    let (tmp, input) = on_disk();
    let before = std::fs::read(&input).unwrap();
    let dotted = tmp.path().join(".").join("m.bik");
    let mut is_input = vec![input.clone(), dotted];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&input, tmp.path().join("sym.bik")).unwrap();
        std::fs::hard_link(&input, tmp.path().join("hard.bik")).unwrap();
        is_input.push(tmp.path().join("sym.bik"));
        is_input.push(tmp.path().join("hard.bik"));
    }
    // `x/../same.out` is reachable once `x` exists. With `a/l` a link to
    // `b/sub`, `a/l/../x.out` is `b/x.out` to the kernel.
    std::fs::create_dir(tmp.path().join("x")).unwrap();
    std::fs::create_dir_all(tmp.path().join("b/sub")).unwrap();
    std::fs::create_dir(tmp.path().join("a")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(tmp.path().join("b/sub"), tmp.path().join("a/l")).unwrap();
    let names = listing(tmp.path());
    for out in &is_input {
        for req in [
            request(&input, Some(out.clone()), None),
            request(&input, None, Some(out.clone())),
        ] {
            match convert(&req) {
                Err(ExtractError::BinkOutput { path, reason }) => {
                    assert_eq!(
                        (path, reason),
                        (out.clone(), "is the movie being converted")
                    )
                }
                other => panic!("{}: {other:?}", out.display()),
            }
        }
    }
    let same = tmp.path().join("same.out");
    let mut pairs = vec![
        (same.clone(), same.clone()),
        (same.clone(), tmp.path().join("x/../same.out")),
    ];
    if cfg!(unix) {
        let through = tmp.path().join("a/l").join("..").join("x.out");
        pairs.push((through.clone(), tmp.path().join("b/x.out")));
        pairs.push((tmp.path().join("b/x.out"), through));
    }
    // A pair the paths show is refused before the movie is opened, so a
    // movie that doesn't exist gets the same answer.
    let missing = tmp.path().join("none.bik");
    for (v, a) in &pairs {
        match convert(&request(&missing, Some(v.clone()), Some(a.clone()))) {
            Err(ExtractError::BinkOutput { path, reason }) => {
                assert_eq!((&path, reason), (a, "is the video output too"), "{v:?}")
            }
            other => panic!("{v:?} and {a:?}: {other:?}"),
        }
    }
    // Two spellings one file system takes as one name (APFS folds case):
    // only the kernel can say, so the files it opens are compared, after
    // the movie is opened.
    if folds_case(tmp.path()) {
        pairs.push((tmp.path().join("OUT.bin"), tmp.path().join("out.bin")));
    }
    for (v, a) in pairs {
        match convert(&request(&input, Some(v.clone()), Some(a.clone()))) {
            Err(ExtractError::BinkOutput { path, reason }) => {
                assert_eq!(
                    (path, reason),
                    (a.clone(), "is the video output too"),
                    "{v:?}"
                )
            }
            other => panic!("{v:?} and {a:?}: {other:?}"),
        }
        assert_eq!(listing(tmp.path()), names, "{v:?} and {a:?}");
        assert!(listing(&tmp.path().join("b")) == ["sub"], "{v:?} and {a:?}");
    }
    assert_eq!(std::fs::read(&input).unwrap(), before, "the input changed");
}

/// APFS's default folds case and most Linux file systems don't, so the
/// test asks the folder's own.
fn folds_case(dir: &Path) -> bool {
    let probe = dir.join("CaseProbe");
    std::fs::write(&probe, b"").unwrap();
    let folds = dir.join("caseprobe").exists();
    std::fs::remove_file(&probe).unwrap();
    folds
}

/// The partial file is made new or not at all: a link someone left at its
/// name (`<name>.partial-<pid>`) is never followed, so nothing lands where
/// it leads, and the conversion is refused before a frame is read.
#[cfg(unix)]
#[test]
fn a_link_at_the_partial_name_is_not_followed() {
    let (tmp, input) = on_disk();
    let repo = tmp.path().join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join("sub")).unwrap();
    let victim = repo.join("sub/victim.y4m");
    std::fs::write(&victim, b"precious").unwrap();
    let outside = tmp.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let planted = outside.join(format!("m.y4m.partial-{}", std::process::id()));
    std::os::unix::fs::symlink(&victim, &planted).unwrap();
    match convert(&request(&input, Some(outside.join("m.y4m")), None)) {
        Err(ExtractError::BinkOutput { path, reason }) => {
            assert_eq!(path.file_name(), planted.file_name());
            assert_eq!(
                reason,
                "already exists: a killed run's partial file, or a link"
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(std::fs::read(&victim).unwrap(), b"precious");
    assert!(planted.symlink_metadata().unwrap().file_type().is_symlink());
    assert_eq!(
        listing(&outside),
        [planted.file_name().unwrap().to_str().unwrap()]
    );

    // The WAV's partial name taken while the Y4M's is free: the leftover's
    // refusal, not "the video output too", and the Y4M's partial removed.
    let wav_planted = outside.join(format!("m.wav.partial-{}", std::process::id()));
    std::os::unix::fs::symlink(&victim, &wav_planted).unwrap();
    let req = request(
        &input,
        Some(outside.join("ok.y4m")),
        Some(outside.join("m.wav")),
    );
    match convert(&req) {
        Err(ExtractError::BinkOutput { path, reason }) => {
            assert_eq!(path.file_name(), wav_planted.file_name());
            assert_eq!(
                reason,
                "already exists: a killed run's partial file, or a link"
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(std::fs::read(&victim).unwrap(), b"precious");
    let names = [&wav_planted, &planted].map(|p| p.file_name().unwrap().to_str().unwrap());
    assert_eq!(listing(&outside), names);
}

/// A folder where an output goes, or a pipe or device where the WAV goes,
/// is refused before the movie is even opened: a folder would otherwise
/// cost the whole decode and then fail the rename, and a WAV writes its
/// sizes last, so it needs a file it can seek back in.
#[test]
fn a_folder_or_for_the_wav_a_stream_is_refused_before_the_movie_is_read() {
    let (tmp, input) = on_disk();
    let missing = tmp.path().join("none.bik");
    let folder = tmp.path().join("adir");
    std::fs::create_dir(&folder).unwrap();
    let (v, a) = (tmp.path().join("v.y4m"), tmp.path().join("a.wav"));
    std::fs::write(&v, b"earlier y4m").unwrap();
    std::fs::write(&a, b"earlier wav").unwrap();
    let names = listing(tmp.path());
    for (movie, video, audio) in [
        (&missing, Some(folder.clone()), None),
        (&input, Some(v.clone()), Some(folder.clone())),
        (&input, Some(folder.clone()), Some(a.clone())),
        (&input, None, Some(folder.clone())),
    ] {
        match convert(&request(movie, video, audio)) {
            Err(ExtractError::BinkOutput { path, reason }) => {
                assert_eq!((path, reason), (folder.clone(), "is a folder"))
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(listing(tmp.path()), names);
        assert!(listing(&folder).is_empty());
        assert_eq!(std::fs::read(&v).unwrap(), b"earlier y4m");
        assert_eq!(std::fs::read(&a).unwrap(), b"earlier wav");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        let fifo = tmp.path().join("pipe.wav");
        mkfifo(&fifo);
        for out in [PathBuf::from("/dev/null"), fifo.clone()] {
            match convert(&request(&missing, None, Some(out.clone()))) {
                Err(ExtractError::BinkOutput { path, reason }) => assert_eq!(
                    (path, reason),
                    (
                        out.clone(),
                        "is a pipe or a device, and a WAV writes its sizes last, so it needs a \
                         file it can seek back in"
                    )
                ),
                other => panic!("{other:?}"),
            }
        }
        assert!(
            std::fs::symlink_metadata(&fifo)
                .unwrap()
                .file_type()
                .is_fifo()
        );
    }
}

#[cfg(unix)]
fn mkfifo(at: &Path) {
    let ok = std::process::Command::new("mkfifo")
        .arg(at)
        .status()
        .unwrap()
        .success();
    assert!(ok, "mkfifo {}", at.display());
}

/// Clears a file's user-immutable flag when dropped, so the temp folder can
/// go.
#[cfg(target_os = "macos")]
struct Immutable(PathBuf);

#[cfg(target_os = "macos")]
impl Immutable {
    fn set(path: &Path) -> Immutable {
        let ok = std::process::Command::new("chflags")
            .arg("uchg")
            .arg(path)
            .status()
            .unwrap()
            .success();
        assert!(ok, "chflags uchg {}", path.display());
        Immutable(path.to_path_buf())
    }
}

#[cfg(target_os = "macos")]
impl Drop for Immutable {
    fn drop(&mut self) {
        let _ = std::process::Command::new("chflags")
            .arg("nouchg")
            .arg(&self.0)
            .status();
    }
}

/// The two renames are a pair: when the WAV's fails after the Y4M's was
/// made (a WAV file the user made immutable, which no check before the
/// decode can see), the Y4M's name gets back what it held, and nothing is
/// left beside it.
#[cfg(target_os = "macos")]
#[test]
fn a_failed_second_rename_puts_the_first_output_back() {
    for earlier in [true, false] {
        let (tmp, input) = on_disk();
        let (v, a) = (tmp.path().join("v.y4m"), tmp.path().join("a.wav"));
        if earlier {
            std::fs::write(&v, b"earlier y4m").unwrap();
        }
        std::fs::write(&a, b"earlier wav").unwrap();
        let names = listing(tmp.path());
        let _flag = Immutable::set(&a);
        match convert(&request(&input, Some(v.clone()), Some(a.clone()))) {
            Err(ExtractError::Io { path, source }) => {
                assert_eq!(path, a);
                assert_eq!(source.kind(), io::ErrorKind::PermissionDenied, "{source}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(listing(tmp.path()), names, "earlier {earlier}");
        if earlier {
            assert_eq!(std::fs::read(&v).unwrap(), b"earlier y4m");
        }
        assert_eq!(std::fs::read(&a).unwrap(), b"earlier wav");
    }
}

/// [`commit`] on its own, a partial file taken away before it runs so its
/// rename fails while every name holds a plain file: the names asked for
/// change together or not at all, a file under a name is never removed,
/// and nothing is left beside them.
#[cfg(unix)]
#[test]
fn the_renames_change_both_names_or_neither() {
    let tmp = tempfile::tempdir().unwrap();
    let (v, a) = (tmp.path().join("v.y4m"), tmp.path().join("a.wav"));
    let run = |earlier: bool, gone: Option<usize>| {
        for p in [&v, &a] {
            let _ = std::fs::remove_file(p);
        }
        if earlier {
            std::fs::write(&v, "earlier y4m").unwrap();
        }
        std::fs::write(&a, "earlier wav").unwrap();
        let mut outs: Vec<Output> = Vec::new();
        for (p, wav, bytes) in [(&v, false, &b"new y4m"[..]), (&a, true, b"new wav!")] {
            let mut o = Output::create(Target::check(p, wav).unwrap(), outs.first()).unwrap();
            o.sink().0.write_all(bytes).unwrap();
            outs.push(o);
        }
        if let Some(k) = gone {
            std::fs::remove_file(outs[k].tmp.as_ref().unwrap()).unwrap();
        }
        commit(outs)
    };
    let text = |p: &Path| std::fs::read_to_string(p).unwrap();
    let failed_at = |e: ExtractError, at: &Path| match e {
        ExtractError::Io { path, source } => {
            assert_eq!(
                (path.as_path(), source.kind()),
                (at, io::ErrorKind::NotFound)
            )
        }
        other => panic!("{other}"),
    };

    // The WAV's rename fails: the Y4M's name gets its earlier file back
    // from aside, and the WAV's keeps what it held.
    failed_at(run(true, Some(1)).unwrap_err(), &a);
    assert_eq!(
        (text(&v), text(&a)),
        ("earlier y4m".into(), "earlier wav".into())
    );
    assert_eq!(listing(tmp.path()), ["a.wav", "v.y4m"]);
    // Nothing was under the Y4M's name: the new one goes.
    failed_at(run(false, Some(1)).unwrap_err(), &a);
    assert_eq!(text(&a), "earlier wav");
    assert_eq!(listing(tmp.path()), ["a.wav"]);
    // The Y4M's own rename fails: its earlier file comes back from aside.
    failed_at(run(true, Some(0)).unwrap_err(), &v);
    assert_eq!(
        (text(&v), text(&a)),
        ("earlier y4m".into(), "earlier wav".into())
    );
    assert_eq!(listing(tmp.path()), ["a.wav", "v.y4m"]);
    // Both whole: both replaced, each size what was written, nothing aside.
    let r = run(true, None).unwrap();
    assert_eq!(r, [(v.clone(), 7), (a.clone(), 8)]);
    assert_eq!((text(&v), text(&a)), ("new y4m".into(), "new wav!".into()));
    assert_eq!(listing(tmp.path()), ["a.wav", "v.y4m"]);
}

/// A Y4M goes straight into a pipe or a character device, with no partial
/// file beside it: a player or an encoder can read it as it comes.
#[cfg(unix)]
#[test]
fn a_y4m_streams_into_a_pipe_or_a_device() {
    use std::os::unix::fs::FileTypeExt;
    let (tmp, input) = on_disk();
    let (_, want, _) = convert_mem(
        &std::fs::read(&input).unwrap(),
        Want {
            video: true,
            ..Want::default()
        },
    );
    let r = convert(&request(&input, Some("/dev/null".into()), None)).unwrap();
    assert_eq!(r.video, Some(("/dev/null".into(), want.len() as u64)));
    assert_eq!(listing(tmp.path()), ["m.bik"]);

    let fifo = tmp.path().join("v.y4m");
    mkfifo(&fifo);
    let (done, got) = std::sync::mpsc::channel();
    let reader = {
        let fifo = fifo.clone();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            File::open(&fifo).unwrap().read_to_end(&mut bytes).unwrap();
            done.send(bytes).unwrap();
        })
    };
    let r = convert(&request(&input, Some(fifo.clone()), None));
    let bytes = got
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap_or_else(|_| {
            // The reader still waits for a writer: let it go, then fail.
            drop(File::options().write(true).open(&fifo));
            reader.join().unwrap();
            panic!("nothing was written into the pipe: {r:?}")
        });
    assert_eq!(r.unwrap().video, Some((fifo.clone(), want.len() as u64)));
    assert!(bytes == want, "the pipe read {} bytes", bytes.len());
    assert!(
        std::fs::symlink_metadata(&fifo)
            .unwrap()
            .file_type()
            .is_fifo()
    );
    assert_eq!(listing(tmp.path()), ["m.bik", "v.y4m"]);
}

/// A file already under an output's name is replaced once the whole movie
/// converts, whatever its mode. A symbolic link there is followed, as every
/// check reads it: the file it leads to is replaced and the link kept. A hard
/// link's other name keeps the earlier bytes.
#[test]
fn an_existing_output_is_replaced_whole_and_a_link_followed() {
    let (tmp, input) = on_disk();
    let (_, want, wav) = convert_mem(&std::fs::read(&input).unwrap(), want_all(None));
    let (v, a) = (tmp.path().join("v.y4m"), tmp.path().join("a.wav"));
    std::fs::write(&v, b"earlier y4m").unwrap();
    std::fs::write(&a, b"earlier wav").unwrap();
    for p in [&v, &a] {
        let mut perms = std::fs::metadata(p).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(p, perms).unwrap();
    }
    convert(&request(&input, Some(v.clone()), Some(a.clone()))).unwrap();
    assert_eq!(std::fs::read(&v).unwrap(), want);
    assert_eq!(std::fs::read(&a).unwrap(), wav);
    assert_eq!(listing(tmp.path()), ["a.wav", "m.bik", "v.y4m"]);
    #[cfg(unix)]
    {
        let elsewhere = tmp.path().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        let real = elsewhere.join("real.y4m");
        std::fs::write(&real, b"earlier y4m").unwrap();
        let link = tmp.path().join("link.y4m");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let r = convert(&request(&input, Some(link.clone()), None)).unwrap();
        assert_eq!(r.video, Some((link.clone(), want.len() as u64)));
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&real).unwrap(), want);
        assert_eq!(listing(&elsewhere), ["real.y4m"]);

        let (h1, h2) = (tmp.path().join("h1.y4m"), tmp.path().join("h2.y4m"));
        std::fs::write(&h1, b"earlier y4m").unwrap();
        std::fs::hard_link(&h1, &h2).unwrap();
        convert(&request(&input, Some(h1.clone()), None)).unwrap();
        assert_eq!(std::fs::read(&h1).unwrap(), want);
        assert_eq!(std::fs::read(&h2).unwrap(), b"earlier y4m");

        // A link that leads nowhere is replaced, not followed: the checks
        // can't resolve it, so nothing is made where it pointed.
        let dangling = tmp.path().join("dangling.y4m");
        std::os::unix::fs::symlink(elsewhere.join("gone/missing.y4m"), &dangling).unwrap();
        convert(&request(&input, Some(dangling.clone()), None)).unwrap();
        assert!(dangling.symlink_metadata().unwrap().is_file());
        assert_eq!(std::fs::read(&dangling).unwrap(), want);
        assert_eq!(listing(&elsewhere), ["real.y4m"]);
    }
}

/// An output whose last part is `.` or `..`, or that ends in a separator,
/// names a folder, and a `..` after a folder that doesn't exist names
/// nothing the kernel can reach: each refused before the movie is opened,
/// so the movie here doesn't exist at all.
#[test]
fn an_output_naming_no_file_is_refused_before_the_movie_is_read() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("sub")).unwrap();
    let missing = tmp.path().join("none.bik");
    let ok = tmp.path().join("ok.y4m");
    let sep = std::path::MAIN_SEPARATOR;
    let cases = [
        (tmp.path().join("sub").join(".."), "names no file"),
        (
            PathBuf::from(format!("{}{sep}.", tmp.path().join("sub").display())),
            "names no file",
        ),
        (
            PathBuf::from(format!("{}{sep}", tmp.path().join("x.y4m").display())),
            "names no file",
        ),
        (PathBuf::new(), "names no file"),
        (
            tmp.path().join("y").join("..").join("same.out"),
            "has a `..` after a folder that does not exist",
        ),
    ];
    for (out, why) in cases {
        for req in [
            request(&missing, Some(out.clone()), None),
            request(&missing, None, Some(out.clone())),
            request(&missing, Some(ok.clone()), Some(out.clone())),
        ] {
            match convert(&req) {
                Err(ExtractError::BinkOutput { path, reason }) => {
                    assert_eq!((path, reason), (out.clone(), why))
                }
                other => panic!("{out:?}: {other:?}"),
            }
        }
        assert_eq!(listing(tmp.path()), ["sub"]);
        assert!(listing(&tmp.path().join("sub")).is_empty());
    }
}

/// A WAV's `fmt ` fields at their edges (AW.156): block align is `2 ×
/// channels` in a u16 and byte rate `rate × block align` in a u32, so 32,767
/// channels fit and 32,768 don't, and at 32,767 channels (block 65,534) a
/// rate of 65,538 fits and 65,539 doesn't; 0 channels says nothing. Past an
/// edge `wav_header` answers `None` and [`Wav::start`], which is public,
/// refuses with nothing written: no overflow, so no panic in a debug build.
#[test]
fn a_wav_header_past_its_fields_is_refused_not_overflowed() {
    let fits = |c: u16, rate: u32| {
        let h = wav_header(c, rate, 0)?;
        assert_eq!((le16(&h, 22), le32(&h, 24), le16(&h, 32)), (c, rate, 2 * c));
        assert_eq!(u64::from(le32(&h, 28)), u64::from(rate) * 2 * u64::from(c));
        Some(())
    };
    assert_eq!(fits(32_767, 65_538), Some(()));
    assert_eq!(fits(32_767, 65_539), None);
    assert_eq!(fits(32_768, 1), None);
    assert_eq!(fits(u16::MAX, 48_000), None);
    assert_eq!(fits(0, 48_000), None);
    assert_eq!(fits(2, u32::MAX / 4), Some(()));
    assert_eq!(fits(2, u32::MAX / 4 + 1), None);
    assert_eq!(fits(1, u32::MAX / 2 + 1), None);
    for (c, rate) in [(32_768, 48_000), (u16::MAX, 1), (0, 48_000), (2, u32::MAX)] {
        let mut sink = Cursor::new(Vec::new());
        let e = Wav::start(&mut sink, c, rate, 0)
            .err()
            .unwrap_or_else(|| panic!("{c} channels at {rate} Hz started"));
        assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{c} at {rate}");
        assert!(sink.get_ref().is_empty(), "{c} at {rate} wrote");
    }
    let mut sink = Cursor::new(Vec::new());
    let w = Wav::start(&mut sink, 32_767, 65_538, 0).unwrap();
    assert_eq!(w.finish().unwrap(), 0);
    assert_eq!(sink.get_ref().len(), 44);
}

/// [`Wav::start`] checks its own limit, since `Wav` is public: past what a
/// WAV's sizes hold it writes nothing. The edge depends on the channels.
#[test]
fn wav_start_refuses_a_limit_past_4_gib() {
    let max = u64::from(u32::MAX - 36);
    // Mono still fits at the stereo edge's first sample past it.
    assert!(wav_data_bytes(u128::from(max / 4 + 1), 1).is_some());
    for (channels, limit) in [(2, max / 4 + 1), (1, max / 2 + 1), (2, u64::MAX)] {
        let mut sink = Cursor::new(Vec::new());
        let e = Wav::start(&mut sink, channels, 48_000, limit)
            .err()
            .expect("started past 4 GiB");
        assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{channels}: {limit}");
        assert!(
            sink.get_ref().is_empty(),
            "wrote {} bytes",
            sink.get_ref().len()
        );
    }
    let mut sink = Cursor::new(Vec::new());
    Wav::start(&mut sink, 2, 48_000, max / 4).unwrap();
    assert_eq!(le32(sink.get_ref(), 40), (max / 4 * 4) as u32);
}

/// A decoder that answers one picture for every packet: [`Plan::run`] on a
/// header [`video::open`] may refuse.
struct Constant(Frame);

impl VideoDecoder for Constant {
    fn decode(&mut self, _: &[u8], _: bool) -> std::result::Result<&Frame, guac_bink::Error> {
        Ok(&self.0)
    }
}

/// The Y4M's range comes off the header's video flag 0x10 where the run
/// writes it, for any family: a `KB2f` both ways (colour.md measures it
/// with and without), so neither a fixed range nor one by family passes.
#[test]
fn run_writes_the_range_off_the_headers_flag() {
    for (rev, flags, range) in [
        (b'g', 0x10, "FULL"),
        (b'f', 0x10, "FULL"),
        (b'f', 0x4, "LIMITED"),
    ] {
        let bytes = Movie::new(Family::Bink2, rev, W, H)
            .rate(ERUPTOR.0, ERUPTOR.1)
            .video_flags(flags)
            .frame(FrameSpec::new(true, vec![], vec![0; 4]))
            .build();
        let mut src = source(&bytes);
        let plan = Plan {
            video: Some(Box::new(Constant(Frame::new(
                plane(32, 24, 0),
                plane(16, 12, 100),
                plane(16, 12, 200),
            )))),
            audio: None,
        };
        let mut y4m = Vec::new();
        let r = plan
            .run(&mut src, Some((&mut y4m, Path::new("v.y4m"))), None)
            .unwrap();
        assert_eq!(r.frames, 1);
        let (head, frames) = y4m_frames(&y4m, 32 * 24 + 2 * 16 * 12);
        assert_eq!(
            head,
            format!("YUV4MPEG2 W32 H24 F1087911:33250 C420jpeg XCOLORRANGE={range}\n"),
            "KB2{} flags {flags:#x}",
            rev as char
        );
        assert_eq!(frames.len(), 1);
    }
}

/// The 4 GiB check sizes the WAV by its track's channels: one length past a
/// stereo WAV's edge and inside a mono one's. One frame at a rate of 48,000
/// over N gives a 48 kHz track exactly N samples a channel (AW.59's rule).
#[test]
fn the_size_check_counts_the_tracks_channels() {
    // (2^32 - 1 - 36) / 4 + 1: a stereo WAV's first length past the edge.
    let n = 1_073_741_815;
    let stereo = movie(&[T::new(0, STEREO, 48_000, 1, &[1])], 1, (48_000, n));
    let (r, y4m, wav) = convert_mem(&stereo, want_all(None));
    match r.unwrap_err() {
        ExtractError::WavTooLarge {
            samples, channels, ..
        } => assert_eq!((samples, channels), (u128::from(n), 2)),
        other => panic!("{other}"),
    }
    assert!(y4m.is_empty() && wav.is_empty(), "a refusal wrote");
    // The same length in mono converts: the length is the limit, and the
    // one block the packet holds is what is written.
    let mono = movie(&[T::new(0, MONO, 48_000, 1, &[1])], 1, (48_000, n));
    let (r, _, wav) = convert_mem(&mono, want_all(None));
    let t = r.unwrap().audio.unwrap();
    assert_eq!((t.channels, t.length, t.written), (1, u64::from(n), 1_920));
    assert_eq!(wav_read(&wav).2, own_samples(&mono, 0).0);
    // Mono one past its own edge.
    let past = 2_147_483_630;
    let mono = movie(&[T::new(0, MONO, 48_000, 1, &[1])], 1, (48_000, past));
    let (r, y4m, wav) = convert_mem(&mono, want_all(None));
    match r.unwrap_err() {
        ExtractError::WavTooLarge {
            samples, channels, ..
        } => assert_eq!((samples, channels), (u128::from(past), 1)),
        other => panic!("{other}"),
    }
    assert!(y4m.is_empty() && wav.is_empty(), "a refusal wrote");
}

/// `--audio` alone never opens the video: a movie whose video is refused
/// (here an alpha plane, which video1.md's Scope refuses for good) still
/// gives its sound, which is how a Bink 2 movie's sound converts before its
/// video decoder exists.
#[test]
fn audio_alone_converts_when_the_video_is_refused() {
    let t = T::new(0, STEREO, 48_000, 1, &[2]);
    let bytes = Movie::new(Family::Bink1, b'i', W, H)
        .rate(30, 1)
        .video_flags(guac_bink::video1::FLAG_ALPHA)
        .track(TrackSpec::new(
            t.flags,
            t.rate,
            t.id,
            aw::decoded_for(&t.params(), 8),
        ))
        .frame(FrameSpec::new(true, vec![t.packet(0)], vec![0; 4]))
        .build();
    let audio_only = Want {
        audio: true,
        ..Want::default()
    };
    let (r, y4m, wav) = convert_mem(&bytes, audio_only);
    let track = r.unwrap().audio.unwrap();
    assert!(y4m.is_empty());
    // 1 frame at 30 fps: 1,600 samples a channel of the 3,840 decoded.
    assert_eq!((track.written, track.decoded), (1_600, 3_840));
    let (own, c) = own_samples(&bytes, 0);
    assert_eq!(wav_read(&wav).2, &own[..1_600 * usize::from(c)]);
    assert!(own.iter().any(|&v| v != 0), "a silent track proves nothing");

    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("alpha.bik");
    std::fs::write(&input, &bytes).unwrap();
    let out = tmp.path().join("a.wav");
    convert(&request(&input, None, Some(out.clone()))).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), wav);
    // The video is refused when it is asked for.
    let (r, _, _) = convert_mem(&bytes, want_all(None));
    match r.unwrap_err() {
        ExtractError::BinkRefused { source, .. } => {
            assert_eq!(source.kind(), &guac_bink::Kind::Unsupported("alpha plane"))
        }
        other => panic!("{other}"),
    }
}

#[test]
fn what_the_decoders_refuse_comes_back_named() {
    let tmp = tempfile::tempdir().unwrap();
    let run = |name: &str, bytes: &[u8], video: bool, audio: bool| {
        let input = tmp.path().join(name);
        std::fs::write(&input, bytes).unwrap();
        let out = |ext| Some(tmp.path().join(format!("{name}.{ext}")));
        convert(&request(
            &input,
            if video { out("y4m") } else { None },
            if audio { out("wav") } else { None },
        ))
        .unwrap_err()
    };
    let refused = |e: ExtractError| match e {
        ExtractError::BinkRefused { source, .. } => source,
        other => panic!("{other}"),
    };

    // Bink 1 with the alpha flag (video1.md, Scope).
    let alpha = Movie::new(Family::Bink1, b'i', W, H)
        .video_flags(guac_bink::video1::FLAG_ALPHA)
        .frame(FrameSpec::new(true, vec![], vec![0; 4]))
        .build();
    let e = refused(run("alpha.bik", &alpha, true, false));
    assert_eq!(e.kind(), &guac_bink::Kind::Unsupported("alpha plane"));
    // The movie is refused before any output is opened: into a folder that
    // doesn't exist, the refusal is still the decoder's, not the folder's.
    let input = tmp.path().join("alpha.bik");
    let into_nothing = Some(tmp.path().join("no/such/folder/a.y4m"));
    let e = refused(convert(&request(&input, into_nothing, None)).unwrap_err());
    assert_eq!(e.kind(), &guac_bink::Kind::Unsupported("alpha plane"));

    // Bink 2 with the alpha flag (video2.md section 3): refused by name
    // whatever revisions open, so the check always runs (openspec AW.216;
    // the `KB2i` it built opens since the Bink 2 merge).
    let kb2 = Movie::new(Family::Bink2, b'g', W, H)
        .video_flags(0x10 | 1 << 20)
        .frame(FrameSpec::new(true, vec![], vec![0; 4]))
        .build();
    let h = Header::read(&kb2, kb2.len() as u64).unwrap();
    let Err(want) = video::open(&h) else {
        panic!("KB2g with alpha opened")
    };
    let e = run("kb2.bk2", &kb2, true, false);
    assert!(e.to_string().ends_with(&want.to_string()), "{e}");
    let e = refused(e);
    assert_eq!(e, want);
    assert_eq!(
        (e.layer(), e.field(), e.kind()),
        (
            guac_bink::Layer::Video2,
            "video flags",
            &guac_bink::Kind::Unsupported("alpha plane")
        )
    );

    // An RDFT track and a track whose largest-packet word is 0 (audio.md
    // section 9), each refused when opened.
    for (name, flags, word, what) in [
        ("rdft.bik", 0x4000, 7_680, "RDFT audio"),
        ("zero.bik", MONO, 0, "largest decoded packet"),
    ] {
        let bytes = Movie::new(Family::Bink1, b'i', W, H)
            .track(TrackSpec::new(flags, 48_000, 0, word))
            .frame(FrameSpec::new(true, vec![None], vec![0; 4]))
            .build();
        let e = refused(run(name, &bytes, true, true));
        assert!(e.to_string().contains(what), "{e}");
    }

    // Not a Bink movie: the container's refusal, before any output exists.
    let e = refused(run(
        "not.bik",
        b"RIFF and then some bytes, not a movie",
        true,
        true,
    ));
    assert!(matches!(e.kind(), guac_bink::Kind::BadMagic { .. }), "{e}");

    let mut names = listing(tmp.path());
    names.retain(|n| {
        !["alpha.bik", "kb2.bk2", "rdft.bik", "zero.bik", "not.bik"].contains(&n.as_str())
    });
    assert!(names.is_empty(), "left behind: {names:?}");
}

/// A Bink 2 revision no disc carries, `j`, now that `f`, `g` and `i` open
/// (openspec AW.14): refused by name as the container reads its header,
/// ahead of `video::open`'s last arm, which refuses the same pair (AW.86).
/// The refusal reaches `convert`'s error by its full name, an earlier file
/// under the output's name is kept and nothing else is left (AW.216; the
/// `KB2f` this built opens since the revision `f` merge).
#[test]
fn a_bink_2_revision_with_no_decoder_is_refused_by_name_and_leaves_an_earlier_file() {
    let kb2j = Movie::new(Family::Bink2, b'j', W, H)
        .video_flags(0x10)
        .frame(FrameSpec::new(true, vec![], vec![0; 4]))
        .build();
    let want = Header::read(&kb2j, kb2j.len() as u64)
        .expect_err("KB2j opens now: move this check to a pair the crate still refuses");
    assert_eq!(
        want.kind(),
        &guac_bink::Kind::UnsupportedRevision {
            family: Family::Bink2,
            revision: b'j'
        }
    );
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("kb2j.bk2");
    std::fs::write(&input, &kb2j).unwrap();
    let y4m = tmp.path().join("kb2j.y4m");
    std::fs::write(&y4m, b"earlier y4m").unwrap();
    let e = convert(&request(&input, Some(y4m.clone()), None)).unwrap_err();
    assert!(e.to_string().ends_with("(Bink 2 revision j)"), "{e}");
    match e {
        ExtractError::BinkRefused { source, .. } => assert_eq!(source, want),
        other => panic!("{other}"),
    }
    assert_eq!(std::fs::read(&y4m).unwrap(), b"earlier y4m");
    assert_eq!(listing(tmp.path()), ["kb2j.bk2", "kb2j.y4m"]);
}

/// Each frame's keyframe bit off the index reaches the Bink 2 decoder (design
/// decision 3; video2.md 6.2 reads no block types on a keyframe, section 16
/// refuses an inter frame with nothing before it). Bink 1 never reads the
/// bit, so only a Bink 2 movie shows it: `seed_stream`'s K M M K M M, every
/// picture distinct (64 by 48, four macroblocks, so the last inter frame's
/// SKIP doesn't repeat the one before), and what `Plan::run` writes must be
/// the crate's own decode, whose bits come from `Header::frames` (AW.217).
#[test]
fn run_hands_bink_2_each_frames_own_keyframe_bit() {
    use guac_bink::video2::writer::seed_stream;
    let (w, h) = (64, 48);
    for rev in *b"gi" {
        let r = rev as char;
        let mut m = Movie::new(Family::Bink2, rev, w, h)
            .rate(ERUPTOR.0, ERUPTOR.1)
            .video_flags(0x10);
        for (packet, key) in seed_stream(rev, w, h, 0x10) {
            m = m.frame(FrameSpec::new(key, vec![], packet));
        }
        let bytes = m.build();
        let own = own_pictures(&bytes);
        for a in 0..own.len() {
            for b in a + 1..own.len() {
                assert_ne!(own[a], own[b], "KB2{r} pictures {a} and {b}");
            }
        }
        let want = Want {
            video: true,
            ..Want::default()
        };
        let (result, y4m, _) = convert_mem(&bytes, want);
        assert_eq!(result.unwrap().frames, 6, "KB2{r}");
        let (_, frames) = y4m_frames(&y4m, 64 * 48 + 2 * 32 * 24);
        assert!(frames == own, "KB2{r}: not the crate's own decode");
    }
}

/// The delta spec's cut-off movie: the frames before the cut convert, the
/// error names the frame that is short, and on disk nothing is left.
#[test]
fn a_cut_off_movie_converts_up_to_the_cut_and_names_the_short_frame() {
    let whole = movie(&[T::new(0, STEREO, 48_000, 1, &[2, 1, 1, 1])], 4, ERUPTOR);
    let h = Header::read(&whole, whole.len() as u64).unwrap();
    let cut_in = h.frame_range(2).unwrap();
    let cut = &whole[..(cut_in.start + 5) as usize];

    let (r, y4m, wav) = convert_mem(cut, want_all(None));
    let e = match r.unwrap_err() {
        ExtractError::BinkRefused { source, .. } => source,
        other => panic!("{other}"),
    };
    assert_eq!(e.frame(), Some(2), "{e}");
    assert_eq!(e.kind(), &guac_bink::Kind::Truncated);
    let len = 32 * 24 + 2 * 16 * 12;
    let (_, frames) = y4m_frames(&y4m, len);
    assert_eq!(frames, own_pictures(&whole)[..2]);
    // Frames 0 and 1 carried 3 blocks; the WAV's header is still the one
    // written at the start, so it is read raw: 44 bytes and the samples.
    let (own, c) = own_samples(&whole, 0);
    let written: Vec<i16> = wav[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&b| i16::from_le_bytes(b))
        .collect();
    assert_eq!(written, &own[..3 * 1_920 * usize::from(c)]);

    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("cut.bik");
    std::fs::write(&input, cut).unwrap();
    let (v, a) = (tmp.path().join("cut.y4m"), tmp.path().join("cut.wav"));
    let e = convert(&request(&input, Some(v.clone()), Some(a.clone()))).unwrap_err();
    assert!(
        e.to_string().contains("frame in frame 2"),
        "the message names the frame: {e}"
    );
    assert_eq!(listing(tmp.path()), ["cut.bik"]);

    // An earlier output under the name asked for stays as it was.
    std::fs::write(&v, "earlier y4m").unwrap();
    std::fs::write(&a, "earlier wav").unwrap();
    convert(&request(&input, Some(v.clone()), Some(a.clone()))).unwrap_err();
    assert_eq!(listing(tmp.path()), ["cut.bik", "cut.wav", "cut.y4m"]);
    assert_eq!(std::fs::read(&v).unwrap(), b"earlier y4m");
    assert_eq!(std::fs::read(&a).unwrap(), b"earlier wav");
}

/// A packet a decoder refuses part way: the error names its frame, the
/// frames before it are written, and on disk nothing is left.
#[test]
fn a_packet_a_decoder_refuses_part_way_names_its_frame() {
    let t = T::new(0, STEREO, 48_000, 1, &[2, 1, 1, 1]);
    let p = t.params();
    let build = |broken_video: bool| {
        let mut m = Movie::new(Family::Bink1, b'i', W, H)
            .rate(ERUPTOR.0, ERUPTOR.1)
            .track(TrackSpec::new(
                t.flags,
                t.rate,
                t.id,
                aw::decoded_for(&p, 8),
            ));
        for f in 0..4 {
            let mut audio = t.packet(f);
            let mut video = vw::packet(W as usize, H as usize, &picture(f));
            if broken_video && f == 2 {
                // The lead word alone: the luma plane runs out of bits.
                video = vec![0; 4];
            }
            if !broken_video && f == 1 {
                // Nine blocks' worth stated against a word of eight (audio.md
                // section 9).
                audio = Some(AudioSpec::new(
                    aw::decoded_for(&p, 9),
                    aw::bitstream(&[t.block()]),
                ));
            }
            m = m.frame(FrameSpec::new(f == 0, vec![audio], video));
        }
        m.build()
    };
    let whole = movie(std::slice::from_ref(&t), 4, ERUPTOR);
    let len = 32 * 24 + 2 * 16 * 12;
    for (broken_video, frame, layer) in [
        (true, 2, guac_bink::Layer::Video1),
        (false, 1, guac_bink::Layer::Audio),
    ] {
        let bytes = build(broken_video);
        let (r, y4m, wav) = convert_mem(&bytes, want_all(None));
        let e = match r.unwrap_err() {
            ExtractError::BinkRefused { source, .. } => source,
            other => panic!("{other}"),
        };
        assert_eq!((e.frame(), e.layer()), (Some(frame), layer), "{e}");
        // A frame's picture goes before its audio, so the frame whose audio
        // was refused has its picture written.
        let pictures = if broken_video { frame } else { frame + 1 } as usize;
        let (_, frames) = y4m_frames(&y4m, len);
        assert_eq!(frames, own_pictures(&whole)[..pictures]);
        // Frame 0's two blocks are in the WAV, and frame 1's when the video
        // broke first.
        let blocks = if broken_video { 3 } else { 2 };
        let written = wav[44..].len() / 2;
        assert_eq!(written, blocks * 1_920 * 2);

        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("m.bik");
        std::fs::write(&input, &bytes).unwrap();
        let e = convert(&request(
            &input,
            Some(tmp.path().join("m.y4m")),
            Some(tmp.path().join("m.wav")),
        ))
        .unwrap_err();
        assert!(
            e.to_string().contains(&format!(" in frame {frame} ")),
            "the message names the frame: {e}"
        );
        assert_eq!(listing(tmp.path()), ["m.bik"]);
    }
}

/// A reader that counts what it is asked for.
struct Counting {
    inner: Cursor<Vec<u8>>,
    largest: usize,
    total: usize,
}

impl Read for Counting {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.largest = self.largest.max(buf.len());
        let n = self.inner.read(buf)?;
        self.total += n;
        Ok(n)
    }
}

impl Seek for Counting {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.inner.seek(to)
    }
}

/// Bounded and streaming: the header's prefix, then each frame by its range,
/// every byte read once and no read longer than the prefix or a frame.
#[test]
fn the_movie_is_read_a_frame_at_a_time() {
    let bytes = movie(
        &[T::new(0, MONO, 48_000, 1, &[2, 1, 1, 1, 1, 1])],
        6,
        ERUPTOR,
    );
    let h = Header::read(&bytes, bytes.len() as u64).unwrap();
    let index_end = h.frame_range(0).unwrap().start as usize;
    let mut src = Source::new(
        Counting {
            inner: Cursor::new(bytes.clone()),
            largest: 0,
            total: 0,
        },
        bytes.len() as u64,
        "m.bik",
    )
    .unwrap();
    let plan = Plan::prepare(Path::new("m.bik"), src.header(), want_all(None)).unwrap();
    let (mut v, mut a) = (io::sink(), Cursor::new(Vec::new()));
    plan.run(
        &mut src,
        Some((&mut v, Path::new("v"))),
        Some((&mut a, Path::new("a"))),
    )
    .unwrap();
    let r = &src.reader;
    assert_eq!(r.total, bytes.len(), "every byte once");
    let bound = index_end.max(h.longest_frame() as usize);
    assert!(
        r.largest <= bound,
        "a read of {} bytes, over {bound}",
        r.largest
    );
    assert!(bound < bytes.len() / 2);
}

#[test]
fn info_prints_the_header_for_a_person_and_a_script() {
    let tracks = [
        T::new(0, STEREO, 48_000, 0, &[1]),
        T::new(1, MONO, 44_100, 1, &[1]),
        T::new(5, STEREO, 32_000, 2, &[1]),
    ];
    let bytes = movie(&tracks, 3, ERUPTOR);
    // 3 frames at 33,250 / 1,087,911 s: 99,750 / 1,087,911 = 33,250 /
    // 362,637 s; each track ⌊3 · rate · 33,250 / 1,087,911⌋.
    assert_eq!(
        info_text(&Header::read(&bytes, bytes.len() as u64).unwrap()),
        "\
family      BIK (Bink 1)
revision    i
size        32x24
rate        1087911/33250 (32.719128 fps)
frames      3
keyframes   1
length      33250/362637 (0.091689 s)
range       limited (video flag 0x10 clear)
track       id=0 position=0 rate=48000 channels=2 samples=4401
track       id=1 position=1 rate=44100 channels=1 samples=4043
track       id=5 position=2 rate=32000 channels=2 samples=2934
"
    );
    let kb2 = Movie::new(Family::Bink2, b'g', 1040, 620)
        .rate(30_000, 1_001)
        .video_flags(0x10)
        .frame(FrameSpec::new(true, vec![], vec![0; 4]))
        .frame(FrameSpec::new(true, vec![], vec![0; 4]))
        .build();
    let text = info_text(&Header::read(&kb2, kb2.len() as u64).unwrap());
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        [
            "family      KB2 (Bink 2)",
            "revision    g",
            "size        1040x620",
            "rate        30000/1001 (29.970030 fps)",
            "frames      2",
            "keyframes   2",
            "length      1001/15000 (0.066733 s)",
            "range       full (video flag 0x10 set)",
        ]
    );

    // Through the file: the prefix alone is read.
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("kb2.bk2");
    std::fs::write(&path, &kb2).unwrap();
    assert_eq!(info(&path).unwrap(), text);
    let e = info(&tmp.path().join("missing.bik")).unwrap_err();
    assert!(matches!(e, ExtractError::Io { .. }), "{e}");
}

/// `bink convert`'s lines: the Y4M's frames and bytes, and the track with
/// the three counts apart (written, the movie's length and decoded), which
/// on this movie all differ.
#[test]
fn the_report_names_each_output_and_the_tracks_three_counts() {
    let (tmp, input) = on_disk();
    let (v, a) = (tmp.path().join("m.y4m"), tmp.path().join("m.wav"));
    let r = convert(&request(&input, Some(v.clone()), Some(a.clone()))).unwrap();
    let (y, w) = (
        std::fs::metadata(&v).unwrap().len(),
        std::fs::metadata(&a).unwrap().len(),
    );
    // 2 + 1 + 1 blocks of 1,920 decoded; the movie ends at 4,401.
    assert_eq!(
        report_text(&r),
        format!(
            "video       {} (3 frames, {y} bytes)\n\
             audio       {} (track id 0, position 0, 48000 Hz, 2 channels, 4401 samples a \
             channel of the movie's 4401, 7680 decoded, {w} bytes)\n",
            v.display(),
            a.display()
        )
    );
    let short = Report {
        converted: Converted {
            frames: 0,
            audio: Some(Track {
                id: 5,
                position: 2,
                channels: 1,
                rate: 44_100,
                length: 4_043,
                written: 3_840,
                decoded: 3_840,
            }),
        },
        video: None,
        audio: Some((PathBuf::from("s.wav"), 7_724)),
    };
    assert_eq!(
        report_text(&short),
        "audio       s.wav (track id 5, position 2, 44100 Hz, 1 channel, 3840 samples a \
         channel of the movie's 4043, 3840 decoded, 7724 bytes)\n"
    );
}

/// The dumps are read in place and never written: an output in one (beside
/// the movie, anywhere under `PS3_GAME`, at its root, in a folder not made
/// yet, or through a link into it) is refused before anything is written,
/// naming the dump. A folder beside the folder of dumps is fine. (The dump
/// sits in `discs/` so that folder, not the shared temp folder, holds it.)
#[test]
fn an_output_inside_a_dump_is_refused_before_anything_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = tmp.path().join("discs/dump");
    let movies = dump.join("PS3_GAME/USRDIR/movies");
    std::fs::create_dir_all(&movies).unwrap();
    // An empty PARAM.SFO is enough: its place marks a dump.
    std::fs::write(dump.join("PS3_GAME/PARAM.SFO"), b"").unwrap();
    let input = movies.join("m.bik");
    std::fs::write(
        &input,
        movie(&[T::new(0, STEREO, 48_000, 1, &[2, 1, 1])], 3, ERUPTOR),
    )
    .unwrap();
    let mut cases = vec![
        movies.join("m.y4m"),
        dump.join("PS3_GAME/m.wav"),
        dump.join("m.out"),
        dump.join("PS3_GAME/USRDIR/not/yet/m.out"),
    ];
    let beside = tmp.path().join("beside");
    std::fs::create_dir(&beside).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dump.join("PS3_GAME/USRDIR"), beside.join("link")).unwrap();
        cases.push(beside.join("link/m.out"));
    }
    let walk = |dir: &Path| -> Vec<String> {
        let mut all = Vec::new();
        for d in [
            dir.to_path_buf(),
            dir.join("PS3_GAME"),
            dir.join("PS3_GAME/USRDIR"),
            movies.clone(),
        ] {
            all.extend(listing(&d));
        }
        all
    };
    let before = walk(&dump);
    for out in cases {
        for req in [
            request(&input, Some(out.clone()), None),
            request(&input, None, Some(out.clone())),
            request(&input, Some(beside.join("ok.y4m")), Some(out.clone())),
        ] {
            match convert(&req) {
                Err(ExtractError::OutputInDump { dump: found, .. }) => assert_eq!(
                    found.canonicalize().unwrap(),
                    dump.canonicalize().unwrap(),
                    "{}",
                    out.display()
                ),
                other => panic!("{}: {other:?}", out.display()),
            }
        }
        assert_eq!(walk(&dump), before, "{}", out.display());
    }
    convert(&request(&input, Some(beside.join("m.y4m")), None)).unwrap();
    assert!(beside.join("m.y4m").is_file());
}

/// Every name under `dir`, folders and links included, links not followed:
/// what a refused conversion must leave as it was.
fn tree(dir: &Path) -> Vec<String> {
    let mut all = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let p = e.path();
            all.push(p.strip_prefix(dir).unwrap().display().to_string());
            if e.file_type().unwrap().is_dir() {
                stack.push(p);
            }
        }
    }
    all.sort();
    all
}

/// AW.155's layout, built in a temp folder outside any git tree: `discs/`
/// holding `GameA` (a dump), `GameB` (its dump `BLUS00000` a level down)
/// and `Pack` (no dump), a built movie in each dump, `elsewhere/` for links
/// and `sibling/` beside `discs/`.
struct Discs {
    _tmp: tempfile::TempDir,
    /// The temp folder, physical.
    t: PathBuf,
}

impl Discs {
    fn new() -> Discs {
        let tmp = tempfile::tempdir().unwrap();
        let t = tmp.path().canonicalize().unwrap();
        let bytes = movie(&[T::new(0, STEREO, 48_000, 1, &[2, 1, 1])], 3, ERUPTOR);
        for dump in ["discs/GameA", "discs/GameB/BLUS00000"] {
            let movies = t.join(dump).join("PS3_GAME/USRDIR/movies");
            std::fs::create_dir_all(&movies).unwrap();
            std::fs::write(t.join(dump).join("PS3_GAME/PARAM.SFO"), b"").unwrap();
            std::fs::write(movies.join("m.bik"), &bytes).unwrap();
        }
        for dir in ["discs/Pack/sub", "elsewhere", "sibling"] {
            std::fs::create_dir_all(t.join(dir)).unwrap();
        }
        Discs { _tmp: tmp, t }
    }

    fn at(&self, rel: &str) -> PathBuf {
        self.t.join(rel)
    }

    /// A link at `elsewhere/<name>` to `target` (relative to the temp folder).
    #[cfg(unix)]
    fn link(&self, name: &str, target: &str) -> PathBuf {
        let at = self.at("elsewhere").join(name);
        if at.symlink_metadata().is_err() {
            std::os::unix::fs::symlink(self.at(target), &at).unwrap();
        }
        at
    }
}

/// AW.155: a movie read from a dump may not be written under the folder
/// holding that dump: `discs/` itself, a folder beside the dump with none
/// (`Pack`), a title folder holding another dump a level down (`GameB`), a
/// folder not made yet, and inside the dump (its own refusal, naming it).
/// Each directly, through a link to its folder and through a `..` after a
/// link (which the kernel takes after the link: a text fold reads it as
/// `elsewhere/`), for `--video`, `--audio` and both, from a movie in
/// `GameA`'s dump (the folder is its parent), in `GameB`'s (its parent
/// widened, since `discs/` holds `GameA` beside it) and through a link into
/// `GameA`'s, plain and with a `..` after it. Nothing is written; beside
/// `discs/` is written.
#[test]
fn the_folder_holding_the_inputs_dump_is_refused_before_anything_is_written() {
    let d = Discs::new();
    let discs = d.at("discs");
    let game_a = d.at("discs/GameA");
    let usrdir = "discs/GameA/PS3_GAME/USRDIR";
    let mut inputs = vec![
        (d.at(&format!("{usrdir}/movies/m.bik")), game_a.clone()),
        (
            d.at("discs/GameB/BLUS00000/PS3_GAME/USRDIR/movies/m.bik"),
            d.at("discs/GameB/BLUS00000"),
        ),
    ];
    // (the output, whether it is inside GameA's dump)
    let mut outputs: Vec<(PathBuf, bool)> = [
        ("discs", false),
        ("discs/Pack", false),
        ("discs/GameB", false),
        (usrdir, true),
        ("discs/new", false),
    ]
    .iter()
    .map(|&(dir, in_a)| (d.at(dir).join("x.y4m"), in_a))
    .collect();
    #[cfg(unix)]
    {
        inputs.push((
            d.link("to-usrdir", usrdir).join("movies/m.bik"),
            game_a.clone(),
        ));
        // A `..` after a link into GameA's dump, which a text fold reads as
        // `elsewhere/movies/m.bik`, in no dump (AW.160).
        inputs.push((
            d.link("in-usrdir", &format!("{usrdir}/movies"))
                .join("../movies/m.bik"),
            game_a.clone(),
        ));
        // A link to the output's folder (to `discs/` for the one not made).
        for (name, target, rel, in_a) in [
            ("to-discs", "discs", "x.y4m", false),
            ("to-pack", "discs/Pack", "x.y4m", false),
            ("to-gameb", "discs/GameB", "x.y4m", false),
            ("to-usrdir", usrdir, "x.y4m", true),
            ("to-discs", "discs", "new/x.y4m", false),
        ] {
            outputs.push((d.link(name, target).join(rel), in_a));
        }
        // A `..` after a link to a folder inside the output's folder.
        let movies = format!("{usrdir}/movies");
        for (name, target, rel, in_a) in [
            ("in-discs", "discs/Pack", "x.y4m", false),
            ("in-pack", "discs/Pack/sub", "x.y4m", false),
            ("in-gameb", "discs/GameB/BLUS00000", "x.y4m", false),
            ("in-usrdir", movies.as_str(), "x.y4m", true),
            ("in-discs", "discs/Pack", "new/x.y4m", false),
        ] {
            outputs.push((d.link(name, target).join("..").join(rel), in_a));
        }
    }
    let before = tree(&d.t);
    let ok = d.at("sibling/ok.y4m");
    for (input, dump) in &inputs {
        for (out, in_a) in &outputs {
            for req in [
                request(input, Some(out.clone()), None),
                request(input, None, Some(out.clone())),
                request(input, Some(ok.clone()), Some(out.clone())),
            ] {
                let what = format!("{} from {}", out.display(), input.display());
                match convert(&req) {
                    Err(ExtractError::OutputInDump { dump: found, .. }) if *in_a => {
                        assert_eq!(found.canonicalize().unwrap(), game_a, "{what}")
                    }
                    Err(ExtractError::OutputInDumpsFolder {
                        folder, dump: from, ..
                    }) if !in_a => {
                        assert_eq!((&folder, &from), (&discs, dump), "{what}")
                    }
                    other => panic!("{what}: {other:?}"),
                }
                assert_eq!(tree(&d.t), before, "{what}");
            }
        }
        // Refused before the movie is read: one asked for a track it lacks
        // still gets the folder's refusal, not the track's.
        let mut req = request(input, None, Some(d.at("discs/x.wav")));
        req.track = Some(99);
        assert!(
            matches!(convert(&req), Err(ExtractError::OutputInDumpsFolder { .. })),
            "{}",
            input.display()
        );
        // Beside the folder of dumps is written.
        let r = convert(&request(
            input,
            Some(ok.clone()),
            Some(d.at("sibling/ok.wav")),
        ));
        assert_eq!(r.unwrap().converted.frames, 3);
        assert_eq!(listing(&d.at("sibling")), ["ok.wav", "ok.y4m"]);
        for f in ["ok.wav", "ok.y4m"] {
            std::fs::remove_file(d.at("sibling").join(f)).unwrap();
        }
    }
    // And before a movie that isn't there is opened: the refusal, not an
    // IO error about the missing file.
    let missing = d.at(&format!("{usrdir}/movies/none.bik"));
    match convert(&request(&missing, Some(d.at("discs/x.y4m")), None)) {
        Err(ExtractError::OutputInDumpsFolder { folder, .. }) => assert_eq!(folder, discs),
        other => panic!("{other:?}"),
    }
    assert_eq!(tree(&d.t), before);

    // An input in no dump adds no rule: a loose movie beside the dumps
    // converts beside itself (the known limit: that folder is guarded only
    // inside each dump).
    std::fs::copy(&inputs[0].0, d.at("discs/loose.bik")).unwrap();
    convert(&request(
        &d.at("discs/loose.bik"),
        Some(d.at("discs/loose.y4m")),
        Some(d.at("discs/Pack/loose.wav")),
    ))
    .unwrap();
    assert!(d.at("discs/loose.y4m").is_file() && d.at("discs/Pack/loose.wav").is_file());
}

/// AW.155's folder on macOS spelled through the Data volume's firmlink
/// (`/System/Volumes/Data/private/var/...`), which `realpath` keeps, so
/// the folder is matched by device and inode, not by text.
#[cfg(target_os = "macos")]
#[test]
fn the_folder_of_dumps_is_matched_by_inode_whatever_its_spelling() {
    let d = Discs::new();
    let data = Path::new("/System/Volumes/Data").join(d.t.strip_prefix("/").unwrap());
    if !data.is_dir() {
        return;
    }
    let input = d.at("discs/GameA/PS3_GAME/USRDIR/movies/m.bik");
    let before = tree(&d.t);
    for out in [data.join("discs/x.y4m"), data.join("discs/Pack/x.y4m")] {
        match convert(&request(&input, Some(out.clone()), None)) {
            Err(ExtractError::OutputInDumpsFolder { folder, .. }) => {
                assert_eq!(folder, d.at("discs"))
            }
            other => panic!("{}: {other:?}", out.display()),
        }
    }
    assert_eq!(tree(&d.t), before);
    convert(&request(&input, Some(data.join("sibling/x.y4m")), None)).unwrap();
    assert!(d.at("sibling/x.y4m").is_file());
}

/// AW.160: a movie under a dump nested inside `GameA` is read from `GameA`,
/// a dump directly in `discs/`, so `discs/` is its folder. Keyed on the
/// nearest `PS3_GAME/PARAM.SFO`, the fence was `GameA`'s `USRDIR` (inside
/// the dump, guarded already) and `discs/` was written.
#[test]
fn a_dump_inside_a_dump_fences_the_outer_ones_folder() {
    let d = Discs::new();
    let inner = d.at("discs/GameA/PS3_GAME/USRDIR/inner");
    let movies = inner.join("PS3_GAME/USRDIR/movies");
    std::fs::create_dir_all(&movies).unwrap();
    std::fs::write(inner.join("PS3_GAME/PARAM.SFO"), b"").unwrap();
    let input = movies.join("m.bik");
    std::fs::copy(d.at("discs/GameA/PS3_GAME/USRDIR/movies/m.bik"), &input).unwrap();
    assert_eq!(dumps_folder(&input).unwrap(), Some(d.at("discs")));
    let before = tree(&d.t);
    for out in [d.at("discs/x.y4m"), d.at("discs/Pack/x.y4m")] {
        for req in [
            request(&input, Some(out.clone()), None),
            request(&input, None, Some(out.clone())),
        ] {
            match convert(&req) {
                Err(ExtractError::OutputInDumpsFolder { folder, dump, .. }) => {
                    assert_eq!((folder, dump), (d.at("discs"), d.at("discs/GameA")))
                }
                other => panic!("{}: {other:?}", out.display()),
            }
            assert_eq!(tree(&d.t), before, "{}", out.display());
        }
    }
}

/// AW.155's folder is the dump's parent alone when nothing beside that
/// parent is a dump: a lone dump refuses `games/out/` and writes
/// `elsewhere/`, and `top/discs/GameA` with nothing but `other/` beside
/// `discs/` writes `top/other/`. `bink::dumps_folder` says the same.
#[test]
fn a_lone_dumps_folder_is_its_parent_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let t = tmp.path().canonicalize().unwrap();
    let bytes = movie(&[T::new(0, STEREO, 48_000, 1, &[2, 1, 1])], 3, ERUPTOR);
    for (dump, refused, written) in [
        ("a/games/Giants", "a/games/out", "a/elsewhere"),
        ("b/top/discs/GameA", "b/top/discs/out", "b/top/other"),
    ] {
        let movies = t.join(dump).join("PS3_GAME/USRDIR/movies");
        std::fs::create_dir_all(&movies).unwrap();
        std::fs::write(t.join(dump).join("PS3_GAME/PARAM.SFO"), b"").unwrap();
        let input = movies.join("m.bik");
        std::fs::write(&input, &bytes).unwrap();
        for dir in [refused, written] {
            std::fs::create_dir_all(t.join(dir)).unwrap();
        }
        let folder = t.join(dump).parent().unwrap().to_path_buf();
        assert_eq!(dumps_folder(&input).unwrap(), Some(folder.clone()));
        for req in [
            request(&input, Some(t.join(refused).join("x.y4m")), None),
            request(&input, None, Some(t.join(refused).join("x.wav"))),
        ] {
            match convert(&req) {
                Err(ExtractError::OutputInDumpsFolder { folder: f, .. }) => assert_eq!(f, folder),
                other => panic!("{dump}: {other:?}"),
            }
        }
        assert!(listing(&t.join(refused)).is_empty(), "{dump}");
        convert(&request(
            &input,
            Some(t.join(written).join("x.y4m")),
            Some(t.join(written).join("x.wav")),
        ))
        .unwrap();
        assert_eq!(listing(&t.join(written)), ["x.wav", "x.y4m"], "{dump}");
    }
    let loose = t.join("loose.bik");
    std::fs::write(&loose, &bytes).unwrap();
    assert_eq!(dumps_folder(&loose).unwrap(), None);
}

/// `refuse_output`, the check a caller making a folder for its outputs runs
/// (the disc test's scratch folder), is the rule `convert` checks an output
/// with: a checkout, a dump and the input's folder of dumps refused, on the
/// physical path; elsewhere passes and nothing is made.
#[test]
fn refuse_output_is_converts_rule() {
    let d = Discs::new();
    let input = d.at("discs/GameB/BLUS00000/PS3_GAME/USRDIR/movies/m.bik");
    std::fs::create_dir_all(d.at("repo/.git")).unwrap();
    let before = tree(&d.t);
    let refused = |p: &Path| refuse_output(&input, p).unwrap_err();
    assert!(matches!(
        refused(&d.at("discs/Pack/scratch")),
        ExtractError::OutputInDumpsFolder { .. }
    ));
    assert!(matches!(
        refused(&d.at("discs/GameA/scratch")),
        ExtractError::OutputInDump { .. }
    ));
    assert!(matches!(
        refused(&d.at("repo/scratch")),
        ExtractError::OutputInCheckout { .. }
    ));
    assert!(matches!(
        refused(&d.at("y/../scratch")),
        ExtractError::BinkOutput { .. }
    ));
    #[cfg(unix)]
    {
        assert!(matches!(
            refused(&d.link("in-pack", "discs/Pack/sub").join("../scratch")),
            ExtractError::OutputInDumpsFolder { .. }
        ));
        // The public answer reads the input's physical path too.
        let movies = "discs/GameA/PS3_GAME/USRDIR/movies";
        let spelled = d.link("in-usrdir", movies).join("../movies/m.bik");
        assert_eq!(dumps_folder(&spelled).unwrap(), Some(d.at("discs")));
    }
    refuse_output(&input, &d.at("sibling/scratch/new")).unwrap();
    let mut after = tree(&d.t);
    after.retain(|n| !n.starts_with("elsewhere/"));
    assert_eq!(after, before);
}
