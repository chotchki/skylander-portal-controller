//! `guac-extract bink info` and `guac-extract bink convert` (openspec AW.16,
//! design decision 11): a Bink movie's header, and the movie as Y4M and WAV
//! decoded by guac-bink, a dev tool's verbs.
//!
//! `convert` streams: the header's prefix, then one frame at a time by its
//! range in the index, holding one frame's bytes, one decoded picture and one
//! packet's samples, never the movie. Video reaches guac-bink through
//! [`video::open`] alone, so a family that opens there converts here with no
//! change. [`info_text`] says how `info` reads, [`convert`] what a failure
//! leaves on disk.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use guac_bink::colour::Range;
use guac_bink::{AudioDecoder, Frame, Header, VideoDecoder, audio, video};

use crate::error::{ExtractError, Result};
use crate::root;

/// A movie open for reading: the file, its header (the header's prefix read
/// and nothing past it) and its path for the errors.
pub struct Source<R> {
    reader: R,
    header: Header,
    path: PathBuf,
}

impl Source<File> {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).map_err(ExtractError::io(path))?;
        let len = file.metadata().map_err(ExtractError::io(path))?.len();
        Source::new(file, len, path)
    }
}

impl<R: Read + Seek> Source<R> {
    /// Reads the header from `reader`, `len` bytes long: the prefix the
    /// container asks for and no more (at most the header, the track tables
    /// and the index, container.md).
    pub fn new(mut reader: R, len: u64, path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let mut prefix = Vec::new();
        loop {
            match Header::read(&prefix, len) {
                Ok(header) => {
                    return Ok(Source {
                        reader,
                        header,
                        path,
                    });
                }
                Err(e) => {
                    // The container never asks past `len`, and its asks
                    // grow; anything else is its refusal.
                    let Some(total) = e.needs_more().filter(|&t| t > prefix.len() as u64) else {
                        return Err(refused(&path, e));
                    };
                    let have = prefix.len();
                    prefix.resize(total as usize, 0);
                    reader
                        .seek(SeekFrom::Start(have as u64))
                        .and_then(|_| reader.read_exact(&mut prefix[have..]))
                        .map_err(ExtractError::io(&path))?;
                }
            }
        }
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn refused(path: &Path, source: guac_bink::Error) -> ExtractError {
    ExtractError::BinkRefused {
        path: path.to_path_buf(),
        source,
    }
}

/// Frame `i`'s bytes into `buf`, read by its range in the index. A frame the
/// file is cut before the end of is guac-bink's refusal naming it.
fn read_frame<R: Read + Seek>(
    reader: &mut R,
    header: &Header,
    path: &Path,
    i: u32,
    buf: &mut Vec<u8>,
) -> Result<()> {
    let range = header.frame_range(i).map_err(|e| refused(path, e))?;
    // A range lies inside the file's length, so it is a safe read size.
    buf.resize((range.end - range.start) as usize, 0);
    reader
        .seek(SeekFrom::Start(range.start))
        .and_then(|_| reader.read_exact(buf))
        .map_err(ExtractError::io(path))
}

/// `bink info`'s lines, for a person and a script alike: one line a field, a
/// one-word key padded to 12 columns (as the other verbs print), then the
/// value. A value's first field is exact (an integer, a fraction or a word)
/// and a decimal for a person follows in parentheses. Each track gets a
/// `track` line of `key=value` pairs, in header order, its `position` in
/// that order beside its `id`: `--track` takes the id, a tool like ffmpeg
/// (`-map 0:a:N`) the position.
pub fn info_text(h: &Header) -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    let mut line = |key: &str, value: String| {
        let _ = writeln!(s, "{key:<12}{value}");
    };
    let magic = h.family().magic();
    line(
        "family",
        format!("{} ({})", String::from_utf8_lossy(&magic), h.family()),
    );
    line("revision", (h.revision() as char).to_string());
    line("size", format!("{}x{}", h.width(), h.height()));
    let (num, den) = h.rate();
    line(
        "rate",
        format!("{num}/{den} ({:.6} fps)", f64::from(num) / f64::from(den)),
    );
    line("frames", h.frame_count().to_string());
    line("keyframes", h.keyframe_count().to_string());
    // container.md, Time: the frame count over the rate, from the fraction.
    let length = h.duration();
    line(
        "length",
        format!(
            "{}/{} ({:.6} s)",
            length.numerator(),
            length.denominator(),
            length.as_f64()
        ),
    );
    // colour.md, Which range: header video flag 0x10.
    line(
        "range",
        match Range::of(h) {
            Range::Limited => "limited (video flag 0x10 clear)".to_owned(),
            Range::Full => "full (video flag 0x10 set)".to_owned(),
        },
    );
    for (position, t) in h.tracks().iter().enumerate() {
        line(
            "track",
            format!(
                "id={} position={position} rate={} channels={} samples={}",
                t.id(),
                t.sample_rate(),
                t.channels(),
                h.track_length(t)
            ),
        );
    }
    s
}

/// `bink info <file>`: [`info_text`] of the file's header, read from its
/// prefix alone.
pub fn info(path: &Path) -> Result<String> {
    Ok(info_text(Source::open(path)?.header()))
}

/// Y4M's stream header (the public YUV4MPEG2 description): `W` and `H` the
/// picture's own size, `F` the rate exactly as the movie's header states it
/// (numerator:denominator, neither reduced nor rounded), the 4:2:0 tag and
/// `XCOLORRANGE`, which stock FFmpeg reads back. No `I` or `A`: no page says
/// the interlacing or the pixel aspect, and Y4M takes an absent tag as unknown.
pub fn y4m_header(width: u32, height: u32, rate: (u32, u32), range: Range) -> String {
    // C420jpeg: chroma centred between its four luma samples (the JPEG and
    // MPEG-1 siting), which colour.md's 9/3/3/1 upsample implies (Chroma
    // upsampling). C420mpeg2 and C420paldv site it on luma columns instead.
    let range = match range {
        Range::Limited => "LIMITED",
        Range::Full => "FULL",
    };
    format!(
        "YUV4MPEG2 W{width} H{height} F{}:{} C420jpeg XCOLORRANGE={range}\n",
        rate.0, rate.1
    )
}

/// [`y4m_header`] for a movie: its size, its rate and the range colour.md
/// reads off its header.
pub fn y4m_header_for(h: &Header) -> String {
    y4m_header(h.width(), h.height(), h.rate(), Range::of(h))
}

/// A Y4M stream: the header line, then `FRAME` and the three planes a
/// picture, tightly packed (Y, then Cb, then Cr).
pub struct Y4m<'w> {
    out: &'w mut dyn Write,
    width: usize,
    height: usize,
    frames: u32,
}

impl<'w> Y4m<'w> {
    /// Writes `header` (a [`y4m_header`]) for pictures of `width` by
    /// `height`.
    pub fn start(
        out: &'w mut dyn Write,
        header: &str,
        width: usize,
        height: usize,
    ) -> io::Result<Self> {
        out.write_all(header.as_bytes())?;
        Ok(Y4m {
            out,
            width,
            height,
            frames: 0,
        })
    }

    /// One picture. A picture of another size, or with chroma planes other
    /// than half its size rounded up (the size 4:2:0 gives an odd picture),
    /// is refused: it would not read back as the stream's.
    pub fn frame(&mut self, f: &Frame) -> io::Result<()> {
        let (cw, ch) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let shapes = [(self.width, self.height), (cw, ch), (cw, ch)];
        for (p, (w, h)) in f.planes().iter().zip(shapes) {
            if (p.width(), p.height()) != (w, h) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "a {}x{} plane in a {}x{} Y4M stream, which holds {w}x{h} there",
                        p.width(),
                        p.height(),
                        self.width,
                        self.height
                    ),
                ));
            }
        }
        self.out.write_all(b"FRAME\n")?;
        for p in f.planes() {
            for y in 0..p.height() {
                self.out.write_all(p.row(y))?;
            }
        }
        self.frames += 1;
        Ok(())
    }

    pub fn frames(&self) -> u32 {
        self.frames
    }
}

/// What a WAV is written to: the sizes go in last, so it seeks back.
pub trait WavSink: Write + Seek {}

impl<T: Write + Seek> WavSink for T {}

/// Bytes the RIFF size field counts beside the data: `WAVE`, the 24-byte
/// `fmt ` chunk and the data chunk's own 8.
const RIFF_OVERHEAD: u32 = 36;

/// Bytes of 16-bit PCM that `samples` a channel take, or `None` past what a
/// WAV's 32-bit RIFF size holds (the data plus [`RIFF_OVERHEAD`]).
pub fn wav_data_bytes(samples: u128, channels: u16) -> Option<u32> {
    let bytes = samples.checked_mul(2 * u128::from(channels))?;
    u32::try_from(bytes)
        .ok()
        .filter(|&b| b <= u32::MAX - RIFF_OVERHEAD)
}

/// The 44-byte header of a 16-bit PCM WAV holding `data_bytes` of samples
/// (RIFF's `fmt ` chunk, format 1), or `None` where its fields can't say
/// it: no channels, a block align (`2 × channels`) past a u16, a byte rate
/// (`rate × block align`) past a u32, or a RIFF size past a u32.
fn wav_header(channels: u16, rate: u32, data_bytes: u32) -> Option<[u8; 44]> {
    if channels == 0 {
        return None;
    }
    let block = channels.checked_mul(2)?;
    let byte_rate = rate.checked_mul(u32::from(block))?;
    let riff = RIFF_OVERHEAD.checked_add(data_bytes)?;
    let mut h = [0u8; 44];
    let fields: [(&[u8], usize); 13] = [
        (b"RIFF", 0),
        (&riff.to_le_bytes(), 4),
        (b"WAVE", 8),
        (b"fmt ", 12),
        (&16u32.to_le_bytes(), 16),
        (&1u16.to_le_bytes(), 20),
        (&channels.to_le_bytes(), 22),
        (&rate.to_le_bytes(), 24),
        (&byte_rate.to_le_bytes(), 28),
        (&block.to_le_bytes(), 32),
        (&16u16.to_le_bytes(), 34),
        (b"data", 36),
        (&data_bytes.to_le_bytes(), 40),
    ];
    for (bytes, at) in fields {
        h[at..at + bytes.len()].copy_from_slice(bytes);
    }
    Some(h)
}

/// A 16-bit PCM WAV written as samples come: at most `limit` samples a
/// channel, the rest dropped, and the sizes written by [`finish`](Self::finish).
pub struct Wav<'w> {
    out: &'w mut dyn WavSink,
    channels: u16,
    rate: u32,
    limit: u64,
    written: u64,
    pcm: Vec<i16>,
    bytes: Vec<u8>,
}

impl<'w> Wav<'w> {
    /// `limit`'s bytes must pass [`wav_data_bytes`], which the caller checks
    /// before anything is written. Refused with nothing written: a limit
    /// past that, and a channel count or rate a WAV's `fmt ` fields can't
    /// hold (0 channels, 32,768 or more, or a byte rate past a u32).
    pub fn start(
        out: &'w mut dyn WavSink,
        channels: u16,
        rate: u32,
        limit: u64,
    ) -> io::Result<Self> {
        let bytes = wav_data_bytes(u128::from(limit), channels)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "past a WAV's 4 GiB"))?;
        let header = wav_header(channels, rate, bytes).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{channels} channels at {rate} Hz don't fit a WAV's fmt chunk"),
            )
        })?;
        out.write_all(&header)?;
        Ok(Wav {
            out,
            channels,
            rate,
            limit,
            written: 0,
            pcm: Vec::new(),
            bytes: Vec::new(),
        })
    }

    /// Interleaved samples in the decoder's float scale, as 16-bit by
    /// audio.md section 7's rule ([`audio::to_i16`]), while the WAV holds
    /// fewer than `upto` a channel and its limit; the rest are dropped.
    pub fn samples(&mut self, interleaved: &[f32], upto: u64) -> io::Result<()> {
        let c = usize::from(self.channels);
        let end = self.limit.min(upto).max(self.written);
        let room = usize::try_from(end - self.written).unwrap_or(usize::MAX);
        let take = (interleaved.len() / c).min(room);
        self.pcm.clear();
        audio::to_i16(&interleaved[..take * c], &mut self.pcm);
        self.bytes.clear();
        self.bytes
            .extend(self.pcm.iter().flat_map(|s| s.to_le_bytes()));
        self.out.write_all(&self.bytes)?;
        self.written += take as u64;
        Ok(())
    }

    /// Writes the header again with the sizes of what was written and
    /// answers the samples a channel.
    pub fn finish(self) -> io::Result<u64> {
        // `written` is at most `limit`, and `start` checked its bytes and
        // the header's fields, so this header is one `start` could write.
        let bytes = (self.written * 2 * u64::from(self.channels)) as u32;
        let header = wav_header(self.channels, self.rate, bytes)
            .ok_or_else(|| io::Error::other("a WAV header start accepted no longer fits"))?;
        self.out.seek(SeekFrom::Start(0))?;
        self.out.write_all(&header)?;
        self.out.flush()?;
        Ok(self.written)
    }
}

/// Why `--audio` has no track to take, `ids` the movie's in header order
/// (the delta spec's "An id the movie lacks").
pub fn track_reason(asked: Option<u32>, ids: &[u32]) -> String {
    let list = ids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    match (asked, ids.len()) {
        (_, 0) => "the movie has no audio tracks".to_owned(),
        (Some(id), _) => {
            format!("no audio track has id {id}; the movie's ids, in header order: {list}")
        }
        (None, n) => format!(
            "the movie has {n} audio tracks, so --track has to pick one; their ids, in header \
             order: {list}"
        ),
    }
}

/// The position of the track `--audio` takes: the one with id `asked`, the
/// first in header order as [`Header::track_by_id`] finds it, or with no id
/// the movie's only track. A track is chosen by its id, never its position
/// (container.md, Header).
pub fn choose_track(path: &Path, header: &Header, asked: Option<u32>) -> Result<usize> {
    let found = match asked {
        Some(id) => header.track_by_id(id).map(|(k, _)| k),
        None => (header.tracks().len() == 1).then_some(0),
    };
    found.ok_or_else(|| ExtractError::BinkTrack {
        path: path.to_path_buf(),
        asked,
        ids: header.tracks().iter().map(|t| t.id()).collect(),
    })
}

/// Which outputs a conversion writes, and the id of the track its WAV takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Want {
    pub video: bool,
    pub audio: bool,
    /// The audio track's id; `None` takes the only one.
    pub track: Option<u32>,
}

struct AudioPlan {
    decoder: Box<dyn AudioDecoder>,
    position: usize,
    id: u32,
    channels: u16,
    rate: u32,
    length: u64,
    decoded: u64,
}

/// A conversion with every refusal made: the decoders open, the track
/// chosen and the WAV's size checked, nothing yet read past the header.
pub struct Plan {
    video: Option<Box<dyn VideoDecoder>>,
    audio: Option<AudioPlan>,
}

/// The pictures a conversion wrote, and the track when it wrote one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converted {
    /// Pictures written.
    pub frames: u32,
    pub audio: Option<Track>,
}

/// The audio track as written: which one, at what rate, and its three counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub id: u32,
    /// Its place in header order.
    pub position: usize,
    pub channels: u16,
    pub rate: u32,
    /// The movie's length at the track's rate ([`Header::track_length`]).
    pub length: u64,
    /// Samples a channel written: the length, or the packets' `decoded` sum
    /// where that is less (audio.md section 1), nothing padded after.
    pub written: u64,
    /// Samples a channel the packets decoded, in whole blocks (what stock
    /// FFmpeg outputs).
    pub decoded: u64,
}

impl Plan {
    /// Every refusal that needs no frame: the track (by id), the decoders
    /// [`video::open`] and [`audio::open`] give or refuse by name, and a WAV
    /// past 4 GiB by the movie's own length.
    pub fn prepare(path: &Path, header: &Header, want: Want) -> Result<Plan> {
        let audio = if want.audio {
            let position = choose_track(path, header, want.track)?;
            let t = &header.tracks()[position];
            let length = header.track_length(t);
            if wav_data_bytes(length, t.channels()).is_none() {
                return Err(ExtractError::WavTooLarge {
                    path: path.to_path_buf(),
                    samples: length,
                    channels: t.channels(),
                });
            }
            let decoder = audio::open(header, position).map_err(|e| refused(path, e))?;
            Some(AudioPlan {
                channels: decoder.channels(),
                rate: decoder.sample_rate(),
                decoder,
                position,
                id: t.id(),
                // Under 4 GiB of bytes, checked above.
                length: length as u64,
                decoded: 0,
            })
        } else {
            None
        };
        let video = if want.video {
            Some(video::open(header).map_err(|e| refused(path, e))?)
        } else {
            None
        };
        Ok(Plan { video, audio })
    }

    /// Converts every frame in order into the outputs given (a planned
    /// output without a sink is skipped), each with the path its errors
    /// name. On an error the sinks hold what was written up to the frame
    /// the error names.
    pub fn run<R: Read + Seek>(
        mut self,
        src: &mut Source<R>,
        video_out: Option<(&mut dyn Write, &Path)>,
        audio_out: Option<(&mut dyn WavSink, &Path)>,
    ) -> Result<Converted> {
        let Source {
            reader,
            header,
            path,
        } = src;
        let mut y4m = match (&self.video, video_out) {
            (Some(_), Some((out, at))) => {
                let text = y4m_header_for(header);
                let (w, h) = (header.width() as usize, header.height() as usize);
                Some((
                    Y4m::start(out, &text, w, h).map_err(ExtractError::io(at))?,
                    at,
                ))
            }
            _ => None,
        };
        let mut wav = match (&self.audio, audio_out) {
            (Some(a), Some((out, at))) => Some((
                Wav::start(out, a.channels, a.rate, a.length).map_err(ExtractError::io(at))?,
                at,
            )),
            _ => None,
        };
        let mut buf = Vec::new();
        let mut samples = Vec::new();
        for i in 0..header.frame_count() {
            read_frame(reader, header, path, i, &mut buf)?;
            let parts = header.split_frame(i, &buf).map_err(|e| refused(path, e))?;
            if let (Some(dec), Some((y, at))) = (self.video.as_mut(), y4m.as_mut()) {
                let keyframe = header.is_keyframe(i) == Some(true);
                let frame = dec
                    .decode(parts.video(), keyframe)
                    .map_err(|e| refused(path, e.in_frame(i)))?;
                y.frame(frame).map_err(ExtractError::io(*at))?;
            }
            if let (Some(a), Some((w, at))) = (self.audio.as_mut(), wav.as_mut())
                && let Some(packet) = parts.audio(a.position)
            {
                samples.clear();
                a.decoder
                    .decode(&packet, &mut samples)
                    .map_err(|e| refused(path, e.in_frame(i)))?;
                a.decoded += samples.len() as u64 / u64::from(a.channels);
                // audio.md section 1: no sample past the packets' `decoded`
                // sum, so a packet's own excess is dropped and the next one
                // starts at that sum.
                let stated = a.decoder.stated_samples();
                w.samples(&samples, stated).map_err(ExtractError::io(*at))?;
            }
        }
        let frames = match y4m {
            Some((y, at)) => {
                y.out.flush().map_err(ExtractError::io(at))?;
                y.frames()
            }
            None => 0,
        };
        let audio = match (self.audio, wav) {
            (Some(a), Some((w, at))) => Some(Track {
                written: w.finish().map_err(ExtractError::io(at))?,
                id: a.id,
                position: a.position,
                channels: a.channels,
                rate: a.rate,
                length: a.length,
                decoded: a.decoded,
            }),
            _ => None,
        };
        Ok(Converted { frames, audio })
    }
}

/// `bink convert`'s arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub input: PathBuf,
    pub video: Option<PathBuf>,
    pub audio: Option<PathBuf>,
    pub track: Option<u32>,
}

/// What `bink convert` wrote, where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub converted: Converted,
    /// The Y4M's path and size in bytes.
    pub video: Option<(PathBuf, u64)>,
    /// The WAV's path and size in bytes.
    pub audio: Option<(PathBuf, u64)>,
}

/// `bink convert`'s lines for what it wrote, keyed as [`info_text`]'s are:
/// the Y4M's frames and bytes, and the track (its id and its position in
/// header order, as `info` prints them) with its three counts apart
/// (samples a channel written, the movie's length at the track's rate, and
/// decoded in whole blocks), since a WAV that stops short shows only there.
pub fn report_text(r: &Report) -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    if let Some((path, bytes)) = &r.video {
        let _ = writeln!(
            s,
            "{:<12}{} ({} frames, {bytes} bytes)",
            "video",
            path.display(),
            r.converted.frames
        );
    }
    if let (Some((path, bytes)), Some(t)) = (&r.audio, &r.converted.audio) {
        let _ = writeln!(
            s,
            "{:<12}{} (track id {}, position {}, {} Hz, {} {}, {} samples a channel of the \
             movie's {}, {} decoded, {bytes} bytes)",
            "audio",
            path.display(),
            t.id,
            t.position,
            t.rate,
            t.channels,
            if t.channels == 1 {
                "channel"
            } else {
                "channels"
            },
            t.written,
            t.length,
            t.decoded
        );
    }
    s
}

/// `path` as the kernel reads it: absolute, each symlink of its existing
/// prefix resolved and every `..` taken after the links before it, so
/// `link/..` is the parent of the link's target. `None` for a `..` after a
/// folder that doesn't exist, which no write reaches either. A check must
/// read this: [`root::absolute`] folds `..` by text, which a symlinked parent
/// makes a different folder from the one the write lands in. (Unix; on
/// Windows `std::path::absolute` folds `..` by text too.)
fn physical(path: &Path) -> Result<Option<PathBuf>> {
    let abs = std::path::absolute(path).map_err(ExtractError::io(path))?;
    Ok(root::resolved(&abs))
}

/// Where a conversion of one movie may not write: inside a git working tree
/// (a converted movie is game data), inside a disc dump, and under the
/// folder holding the dump the movie is read from ([`root::dumps_folder`],
/// openspec AW.155). Every check reads physical paths ([`physical`]).
struct Fence {
    /// The dump the input is read from (the outermost on its physical path,
    /// [`root::dump_of`]), and the folder holding it.
    dumps: Option<(PathBuf, PathBuf)>,
}

impl Fence {
    /// The fence for `input`, read off its physical path (an input reached
    /// through a link is read where the link leads; one in no dump adds no
    /// folder). `home`, as `HOME` names it (`USERPROFILE` on Windows), is
    /// never a folder of dumps.
    ///
    /// `home` is canonicalised to be spelled as [`physical`] spells the
    /// input, which only Windows needs: on unix home is also matched by
    /// device and inode ([`root::dumps_folder`]), so the Mac's tests pass
    /// without it, and the text match left on Windows is the bring-up's to
    /// check.
    fn of(input: &Path) -> Result<Fence> {
        let home = std::env::home_dir().and_then(|h| h.canonicalize().ok());
        let dumps = physical(input)?
            .and_then(|at| root::dump_of(&at))
            .and_then(|dump| {
                let folder = root::dumps_folder(&dump, home.as_deref())?;
                Some((dump, folder))
            });
        Ok(Fence { dumps })
    }

    /// Refuses the physical path `at` in that order: the checkout, then a
    /// dump by its own marker (naming the dump, input's or not), then the
    /// input's folder of dumps.
    fn refuse(&self, at: &Path) -> Result<()> {
        if let Some(repo) = root::enclosing_git_tree(at) {
            return Err(ExtractError::OutputInCheckout {
                path: at.to_path_buf(),
                repo,
            });
        }
        if let Some(dump) = root::enclosing_dump(at) {
            return Err(ExtractError::OutputInDump {
                path: at.to_path_buf(),
                dump,
            });
        }
        if let Some((dump, folder)) = &self.dumps
            && under(at, folder)
        {
            return Err(ExtractError::OutputInDumpsFolder {
                path: at.to_path_buf(),
                folder: folder.clone(),
                dump: dump.clone(),
            });
        }
        Ok(())
    }
}

/// Whether the physical path `at` is `folder` or under it: by its text, or
/// (on unix) by an existing ancestor with `folder`'s device and inode, since
/// macOS keeps a firmlink's spelling (`/System/Volumes/Data/...`) through
/// `realpath`, so one folder has two physical spellings.
fn under(at: &Path, folder: &Path) -> bool {
    if at.starts_with(folder) {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let id = |p: &Path| std::fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
        if let Some(f) = id(folder) {
            return at.ancestors().filter_map(id).any(|a| a == f);
        }
    }
    false
}

/// Refuses `path` as a place `bink convert` of `input` writes into, by the
/// rule `convert` checks each output with: inside a git working tree, inside
/// a disc dump, or under the folder holding the dump `input` is read from
/// (openspec AW.155), each on the path the kernel reaches ([`physical`]). A
/// path no write reaches (a `..` after a missing folder) is refused too.
/// For a caller making a folder its outputs then go in.
pub fn refuse_output(input: &Path, path: &Path) -> Result<()> {
    let at = physical(path)?.ok_or_else(|| ExtractError::BinkOutput {
        path: path.to_path_buf(),
        reason: "has a `..` after a folder that does not exist",
    })?;
    Fence::of(input)?.refuse(&at)
}

/// The folder a conversion of `input` may not write under because it holds
/// the dump `input` is read from (openspec AW.155): `None` for an input in
/// no dump, or one whose dump's parent is a filesystem root, the home folder
/// or a folder holding it ([`root::dumps_folder`]).
///
/// Limits, said and not fixed:
/// - The home folder is the one `HOME` names (`USERPROFILE` on Windows),
///   trusted. Set to a missing or wrong path, the real home is no longer
///   kept out: a dump directly in it makes it the folder of dumps, and for a
///   dump in a child of it home's children and one level under each are
///   listed, home becoming the folder when another dump turns up. Knowing
///   the real home without `HOME` takes the user database (`getpwuid`),
///   which std doesn't expose: a dependency or `unsafe`.
/// - Only the folder holding the dumps is fenced, not the folder around it:
///   on chotchki's Mac an output in `rpcs3/dev_hdd0/`, beside `game_discs/`,
///   is written.
/// - A folder of dumps the input is NOT read from is guarded only inside
///   each dump.
pub fn dumps_folder(input: &Path) -> Result<Option<PathBuf>> {
    Ok(Fence::of(input)?.dumps.map(|(_, folder)| folder))
}

/// Whether two physical paths are one file: one path, or (on unix, where
/// both exist) one inode, which a hard link shares and so do two names a
/// file system folds to one.
fn same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let id = |p: &Path| std::fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
        if let (Some(x), Some(y)) = (id(a), id(b)) {
            return x == y;
        }
    }
    false
}

/// How an output is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    /// Under a partial name beside it, renamed over it at the end: nothing
    /// there yet, a regular file, or a link that leads nowhere.
    Rename,
    /// Straight in: a pipe or a character device, read as it comes. A Y4M
    /// only, since a WAV seeks back to write its sizes.
    Stream,
}

#[cfg(unix)]
fn is_stream(t: &std::fs::FileType) -> bool {
    use std::os::unix::fs::FileTypeExt;
    t.is_fifo() || t.is_char_device()
}

#[cfg(not(unix))]
fn is_stream(_: &std::fs::FileType) -> bool {
    false
}

/// An output: the path asked for (what the report and errors name), the
/// path the kernel writes ([`physical`], what every check reads and the
/// write uses) and how it is written.
struct Target {
    asked: PathBuf,
    at: PathBuf,
    how: How,
}

impl Target {
    /// Every refusal the path alone decides, so none costs a decode; the
    /// checkout and dump walks are [`Fence::refuse`]'s.
    fn check(asked: &Path, wav: bool) -> Result<Target> {
        let refuse = |reason| ExtractError::BinkOutput {
            path: asked.to_path_buf(),
            reason,
        };
        // `.`, `..` and a trailing separator name a folder; Path::file_name
        // would read `sub/.` and `sub/` as `sub`.
        let bytes = asked.as_os_str().as_encoded_bytes();
        let last = bytes
            .rsplit(|&b| std::path::is_separator(char::from(b)))
            .next()
            .unwrap_or_default();
        if matches!(last, b"" | b"." | b"..") {
            return Err(refuse("names no file"));
        }
        let at = physical(asked)?
            .ok_or_else(|| refuse("has a `..` after a folder that does not exist"))?;
        let how = match std::fs::symlink_metadata(&at) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => How::Rename,
            Err(e) => return Err(ExtractError::io(asked)(e)),
            // `at` resolves every link that leads somewhere, so a link here
            // leads nowhere and the rename replaces it.
            Ok(m) if m.is_file() || m.is_symlink() => How::Rename,
            Ok(m) if m.is_dir() => return Err(refuse("is a folder")),
            Ok(m) if is_stream(&m.file_type()) => {
                if wav {
                    return Err(refuse(
                        "is a pipe or a device, and a WAV writes its sizes last, so it needs a \
                         file it can seek back in",
                    ));
                }
                How::Stream
            }
            Ok(_) => return Err(refuse("is neither a file, a pipe nor a character device")),
        };
        // macOS names a descriptor's file `/dev/fd/<its name>` (`/dev/stdout`
        // with stdout redirected to a file): its real place, which the
        // checkout and dump checks need, isn't on that path, and no file can
        // be made beside it there.
        if how == How::Rename && at.starts_with("/dev") {
            return Err(refuse(
                "leads to a file reached through a descriptor (`/dev/stdout` redirected to a \
                 file), whose place can't be checked against a checkout or a dump: name the file \
                 itself, or a pipe",
            ));
        }
        Ok(Target {
            asked: asked.to_path_buf(),
            at,
            how,
        })
    }
}

/// A file keeping the furthest byte written: an output's size, which a
/// pipe's or a device's metadata doesn't give.
struct Counted {
    file: File,
    at: u64,
    end: u64,
}

impl Write for Counted {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.file.write(buf)?;
        self.at += n as u64;
        self.end = self.end.max(self.at);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Seek for Counted {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.at = self.file.seek(to)?;
        Ok(self.at)
    }
}

/// An output being written: a file under its partial name
/// (`<name>.partial-<pid>` beside where it goes, removed when dropped before
/// [`commit`]), or a stream written straight in.
struct Output {
    target: Target,
    /// The partial file until it is renamed; `None` for a stream.
    tmp: Option<PathBuf>,
    out: Option<BufWriter<Counted>>,
}

impl Output {
    /// `first` is the output opened before this one, which a file system
    /// that folds two names to one can make this one's file too.
    fn create(target: Target, first: Option<&Output>) -> Result<Output> {
        let (file, tmp) = match target.how {
            // A pipe's open waits for its reader, as a pipe does.
            How::Stream => {
                let file = File::options()
                    .write(true)
                    .open(&target.at)
                    .map_err(ExtractError::io(&target.asked))?;
                (file, None)
            }
            How::Rename => {
                let Some(name) = target.at.file_name() else {
                    return Err(ExtractError::BinkOutput {
                        path: target.asked,
                        reason: "names no file",
                    });
                };
                let mut tmp_name = OsString::from(name);
                tmp_name.push(format!(".partial-{}", std::process::id()));
                let tmp = target.at.with_file_name(tmp_name);
                // New or nothing (O_EXCL): a link at the name isn't followed
                // and a file there isn't truncated.
                match File::options().write(true).create_new(true).open(&tmp) {
                    Ok(file) => (file, Some(tmp)),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                        let (path, reason) = if first.is_some_and(|o| o.is_partial(&tmp)) {
                            (target.asked, "is the video output too")
                        } else {
                            (
                                tmp,
                                "already exists: a killed run's partial file, or a link",
                            )
                        };
                        return Err(ExtractError::BinkOutput { path, reason });
                    }
                    Err(e) => return Err(ExtractError::io(&tmp)(e)),
                }
            }
        };
        let counted = Counted {
            file,
            at: 0,
            end: 0,
        };
        Ok(Output {
            target,
            tmp,
            out: Some(BufWriter::with_capacity(1 << 20, counted)),
        })
    }

    /// Whether `path` is this output's partial file, by device and inode:
    /// the kernel decides what two spellings name, not the text.
    fn is_partial(&self, path: &Path) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let id = |m: std::fs::Metadata| (m.dev(), m.ino());
            let ours = (self.tmp.as_ref())
                .and(self.out.as_ref())
                .and_then(|o| o.get_ref().file.metadata().ok())
                .map(id);
            ours.is_some() && ours == std::fs::symlink_metadata(path).ok().map(id)
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            false
        }
    }

    /// The writer and the path its errors name.
    fn sink(&mut self) -> (&mut BufWriter<Counted>, &Path) {
        let out = self
            .out
            .as_mut()
            .expect("an output is written before its commit");
        (out, &self.target.asked)
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        drop(self.out.take());
        if let Some(tmp) = &self.tmp {
            let _ = std::fs::remove_file(tmp);
        }
    }
}

/// Flushes every output, then renames each partial file over its name in
/// order; answers each output's path asked for and its size. The renames
/// are a pair: when one fails, the ones made before it are put back, an
/// earlier file under such a name having been kept aside as
/// `<name>.earlier-<pid>` until the last rename is made.
fn commit(mut outputs: Vec<Output>) -> Result<Vec<(PathBuf, u64)>> {
    let mut sizes = Vec::with_capacity(outputs.len());
    for o in &mut outputs {
        let w = o.out.take().expect("committed once");
        let counted = w
            .into_inner()
            .map_err(|e| ExtractError::io(&o.target.asked)(e.into_error()))?;
        sizes.push(counted.end);
    }
    let last = outputs.iter().rposition(|o| o.tmp.is_some());
    // Each rename made: its name and where an earlier file there waits.
    let mut made: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    for (i, o) in outputs.iter_mut().enumerate() {
        let Some(tmp) = o.tmp.clone() else {
            continue;
        };
        let at = o.target.at.clone();
        let mut aside = None;
        if Some(i) != last && std::fs::symlink_metadata(&at).is_ok() {
            let mut name = at.file_name().unwrap_or_default().to_os_string();
            name.push(format!(".earlier-{}", std::process::id()));
            let to = at.with_file_name(name);
            if let Err(e) = std::fs::rename(&at, &to) {
                put_back(&made);
                return Err(ExtractError::io(&o.target.asked)(e));
            }
            aside = Some(to);
        }
        if let Err(e) = std::fs::rename(&tmp, &at) {
            // This name kept what it held unless it was moved aside.
            if let Some(a) = &aside {
                let _ = std::fs::rename(a, &at);
            }
            put_back(&made);
            return Err(ExtractError::io(&o.target.asked)(e));
        }
        // Renamed: nothing left for drop to remove.
        o.tmp = None;
        made.push((at, aside));
    }
    for aside in made.iter().filter_map(|(_, a)| a.as_ref()) {
        let _ = std::fs::remove_file(aside);
    }
    Ok(outputs
        .iter()
        .zip(sizes)
        .map(|(o, n)| (o.target.asked.clone(), n))
        .collect())
}

/// Undoes renames, newest first: the earlier file back under its name, or
/// the new one removed where nothing was there. A failure here leaves the
/// earlier file as `<name>.earlier-<pid>`.
fn put_back(made: &[(PathBuf, Option<PathBuf>)]) {
    for (at, aside) in made.iter().rev() {
        let _ = match aside {
            Some(a) => std::fs::rename(a, at),
            None => std::fs::remove_file(at),
        };
    }
}

/// `bink convert`: every refusal first, then the movie in one pass.
///
/// Refused before the movie is opened, so at no decode's cost: nothing to
/// write; an output naming no file (`.`, `..`, a trailing separator) or
/// reached only through a `..` after a missing folder; one that is a folder,
/// or for the WAV a pipe or device (its sizes go in last), or anything but a
/// file, a pipe or a character device; a file reached through a descriptor's
/// name under `/dev` (macOS's `/dev/stdout` with stdout redirected to a
/// file), whose real place no check can read; one inside a git working tree
/// or a disc dump; one under the folder holding the dump the movie is read
/// from (the outermost dump on its path; [`root::dumps_folder`]:
/// `game_discs/` for any of its dumps, openspec AW.155), a movie in no dump
/// adding no such folder; the input as
/// an output; both outputs one file. Every check reads the path the kernel
/// writes ([`physical`]), the input's included. Then [`Plan::prepare`]'s, in
/// its order: the track (`--track`'s id, or the only one), the WAV's size
/// by the movie's length, the audio decoder, the video decoder. Then, as the
/// outputs open, a name the file system takes for the other output's (APFS
/// folds case) and a partial name already taken.
///
/// Known limit: a folder of dumps the movie is NOT read from is guarded only
/// inside each dump, by its `PS3_GAME/PARAM.SFO`.
///
/// A file is written as `<name>.partial-<pid>` beside it and renamed over the
/// name asked for once the whole movie converted, replacing a file there
/// whatever its mode. A link at the name that leads somewhere is followed,
/// as the checks follow it: the file it leads to is replaced and the link
/// kept. A link that leads nowhere is itself replaced by the file, and
/// nothing is made where it pointed. A hard link's other names keep the
/// earlier bytes. A Y4M into a pipe or character device is written straight
/// in, `--video /dev/stdout` into a pipe included.
///
/// What a failure leaves: part way (a movie cut short, a packet a decoder
/// refuses, a write that fails) the partial files are removed and the error
/// names the frame. A rename that fails at the end puts back the one made
/// before it ([`commit`]). Either way nothing new is left under a name asked
/// for and an earlier file there stays as it was; a stream's reader keeps
/// what it was sent. Only a killed process, or a rename that can't be put
/// back, leaves a `.partial-<pid>` or `.earlier-<pid>` file.
pub fn convert(req: &Request) -> Result<Report> {
    if req.video.is_none() && req.audio.is_none() {
        return Err(ExtractError::BinkOutput {
            path: req.input.clone(),
            reason: "nothing to write: give --video, --audio or both",
        });
    }
    let video = (req.video.as_deref())
        .map(|p| Target::check(p, false))
        .transpose()?;
    let audio = (req.audio.as_deref())
        .map(|p| Target::check(p, true))
        .transpose()?;
    let fence = Fence::of(&req.input)?;
    for t in video.iter().chain(&audio) {
        fence.refuse(&t.at)?;
        // The input exists, so its inode decides however it is spelled.
        if same_file(&req.input, &t.at) {
            return Err(ExtractError::BinkOutput {
                path: t.asked.clone(),
                reason: "is the movie being converted",
            });
        }
    }
    if let (Some(v), Some(a)) = (&video, &audio)
        && same_file(&v.at, &a.at)
    {
        return Err(ExtractError::BinkOutput {
            path: a.asked.clone(),
            reason: "is the video output too",
        });
    }
    let mut src = Source::open(&req.input)?;
    let plan = Plan::prepare(
        &req.input,
        src.header(),
        Want {
            video: video.is_some(),
            audio: audio.is_some(),
            track: req.track,
        },
    )?;
    let mut video = video.map(|t| Output::create(t, None)).transpose()?;
    let mut audio = (audio.map(|t| Output::create(t, video.as_ref()))).transpose()?;
    let v = video.as_mut().map(|o| {
        let (w, at) = o.sink();
        (w as &mut dyn Write, at)
    });
    let a = audio.as_mut().map(|o| {
        let (w, at) = o.sink();
        (w as &mut dyn WavSink, at)
    });
    // On an error the outputs drop here, removing their partial files.
    let converted = plan.run(&mut src, v, a)?;
    let wants = (video.is_some(), audio.is_some());
    let mut written = commit(video.into_iter().chain(audio).collect())?.into_iter();
    Ok(Report {
        converted,
        video: wants.0.then(|| written.next()).flatten(),
        audio: wants.1.then(|| written.next()).flatten(),
    })
}

#[cfg(test)]
mod tests;
