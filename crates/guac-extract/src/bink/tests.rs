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
    assert_eq!(wav_header(1, 44_100, 10), want.as_slice());
    let stereo = wav_header(2, 48_000, 7_680);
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
        w.samples(&[0.5, -0.25]).unwrap();
        w.samples(&[1.5 / 32_768.0, -1.0, 2.0, 0.0]).unwrap();
        let n = w.finish().unwrap();
        let (rc, rr, s) = wav_read(sink.get_ref());
        assert_eq!((rc, rr), (c, rate));
        let all = [16_384i16, -8_192, 2, -32_768, 32_767, 0];
        assert_eq!(n, limit);
        assert_eq!(s, &all[..(limit * u64::from(c)) as usize]);
    }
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
    for (v, a) in [
        (same.clone(), same.clone()),
        (same.clone(), tmp.path().join("x/../same.out")),
    ] {
        match convert(&request(&input, Some(v), Some(a.clone()))) {
            Err(ExtractError::BinkOutput { path, reason }) => {
                assert_eq!((path, reason), (a, "is the video output too"))
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(listing(tmp.path()), names);
    assert_eq!(std::fs::read(&input).unwrap(), before, "the input changed");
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

    // A Bink 2 movie gets what video::open answers for it: on a branch
    // without the Bink 2 decoder, its refusal by name.
    let kb2 = Movie::new(Family::Bink2, b'i', W, H)
        .video_flags(0x10)
        .frame(FrameSpec::new(true, vec![], vec![0; 4]))
        .build();
    let h = Header::read(&kb2, kb2.len() as u64).unwrap();
    if let Err(want) = video::open(&h) {
        let e = run("kb2.bk2", &kb2, true, false);
        assert!(e.to_string().ends_with(&want.to_string()), "{e}");
        assert_eq!(refused(e), want);
    }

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
track       id=0 rate=48000 channels=2 samples=4401
track       id=1 rate=44100 channels=1 samples=4043
track       id=5 rate=32000 channels=2 samples=2934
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
