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
/// `track` line of `key=value` pairs, in header order.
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
    for t in h.tracks() {
        line(
            "track",
            format!(
                "id={} rate={} channels={} samples={}",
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
/// (RIFF's `fmt ` chunk, format 1).
pub fn wav_header(channels: u16, rate: u32, data_bytes: u32) -> [u8; 44] {
    let mut h = [0u8; 44];
    let block = 2 * channels;
    let fields: [(&[u8], usize); 13] = [
        (b"RIFF", 0),
        (&(RIFF_OVERHEAD + data_bytes).to_le_bytes(), 4),
        (b"WAVE", 8),
        (b"fmt ", 12),
        (&16u32.to_le_bytes(), 16),
        (&1u16.to_le_bytes(), 20),
        (&channels.to_le_bytes(), 22),
        (&rate.to_le_bytes(), 24),
        (&(rate * u32::from(block)).to_le_bytes(), 28),
        (&block.to_le_bytes(), 32),
        (&16u16.to_le_bytes(), 34),
        (b"data", 36),
        (&data_bytes.to_le_bytes(), 40),
    ];
    for (bytes, at) in fields {
        h[at..at + bytes.len()].copy_from_slice(bytes);
    }
    h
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
    /// before anything is written.
    pub fn start(
        out: &'w mut dyn WavSink,
        channels: u16,
        rate: u32,
        limit: u64,
    ) -> io::Result<Self> {
        let bytes = wav_data_bytes(u128::from(limit), channels)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "past a WAV's 4 GiB"))?;
        out.write_all(&wav_header(channels, rate, bytes))?;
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
    /// audio.md section 7's rule ([`audio::to_i16`]), up to the limit.
    pub fn samples(&mut self, interleaved: &[f32]) -> io::Result<()> {
        let c = usize::from(self.channels);
        let room = usize::try_from(self.limit - self.written).unwrap_or(usize::MAX);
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
        // `written` is at most `limit`, whose bytes `start` checked.
        let bytes = (self.written * 2 * u64::from(self.channels)) as u32;
        self.out.seek(SeekFrom::Start(0))?;
        self.out
            .write_all(&wav_header(self.channels, self.rate, bytes))?;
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
    /// Samples a channel written: the length, or what the packets decoded
    /// where that is less.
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
                w.samples(&samples).map_err(ExtractError::io(*at))?;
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

/// Refuses `path` inside a git working tree by the extract root's rule
/// ([`root::enclosing_git_tree`]: along the path as written and resolved, so
/// a symlinked parent counts and a parent need not exist yet).
pub fn refuse_in_checkout(path: &Path) -> Result<()> {
    let path = root::absolute(path)?;
    match root::enclosing_git_tree(&path) {
        Some(repo) => Err(ExtractError::OutputInCheckout { path, repo }),
        None => Ok(()),
    }
}

/// Whether two paths name one file: the same path once resolved, or (on
/// unix, where both exist) the same inode, which a hard link shares.
fn same_file(a: &Path, b: &Path) -> Result<bool> {
    let (ra, rb) = (
        root::resolved(&root::absolute(a)?),
        root::resolved(&root::absolute(b)?),
    );
    if ra.is_some() && ra == rb {
        return Ok(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let id = |p: &Path| std::fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
        if let (Some(x), Some(y)) = (id(a), id(b)) {
            return Ok(x == y);
        }
    }
    Ok(false)
}

/// An output being written under its partial name, removed when dropped
/// before [`commit`](Self::commit).
struct Partial {
    target: PathBuf,
    tmp: PathBuf,
    out: Option<BufWriter<File>>,
}

impl Partial {
    fn create(target: &Path) -> Result<Partial> {
        let Some(name) = target.file_name() else {
            return Err(ExtractError::BinkOutput {
                path: target.to_path_buf(),
                reason: "names no file",
            });
        };
        let mut tmp_name = OsString::from(name);
        tmp_name.push(format!(".partial-{}", std::process::id()));
        let tmp = target.with_file_name(tmp_name);
        let file = File::create(&tmp).map_err(ExtractError::io(&tmp))?;
        Ok(Partial {
            target: target.to_path_buf(),
            tmp,
            out: Some(BufWriter::with_capacity(1 << 20, file)),
        })
    }

    fn out(&mut self) -> &mut BufWriter<File> {
        self.out
            .as_mut()
            .expect("a partial is written before its commit")
    }

    /// Flushes and renames to the name asked for; answers the size.
    fn commit(mut self) -> Result<(PathBuf, u64)> {
        let file = self
            .out
            .take()
            .expect("committed once")
            .into_inner()
            .map_err(|e| ExtractError::io(&self.tmp)(e.into_error()))?;
        let bytes = file.metadata().map_err(ExtractError::io(&self.tmp))?.len();
        drop(file);
        std::fs::rename(&self.tmp, &self.target).map_err(ExtractError::io(&self.target))?;
        // Renamed: nothing left for drop to remove.
        self.tmp = PathBuf::new();
        Ok((self.target.clone(), bytes))
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        drop(self.out.take());
        if !self.tmp.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.tmp);
        }
    }
}

/// `bink convert`: every refusal first (nothing to write, an output inside a
/// git working tree, an output that is the input, both outputs one file,
/// then [`Plan::prepare`]'s), so a refusal writes nothing; then the movie in
/// one pass.
///
/// What a failure leaves: each output is written as `<name>.partial-<pid>`
/// beside it and renamed only once the whole movie converted, so the name
/// asked for appears only for a whole conversion. A failure part way (a movie
/// cut short, a packet a decoder refuses, a write that fails) removes the
/// partial files and the error names the frame: nothing new is left, and an
/// earlier file under the name asked for stays as it was. Only a killed
/// process leaves a `.partial-<pid>` file.
pub fn convert(req: &Request) -> Result<Report> {
    if req.video.is_none() && req.audio.is_none() {
        return Err(ExtractError::BinkOutput {
            path: req.input.clone(),
            reason: "nothing to write: give --video, --audio or both",
        });
    }
    let outputs = [req.video.as_deref(), req.audio.as_deref()];
    for out in outputs.into_iter().flatten() {
        refuse_in_checkout(out)?;
        if same_file(&req.input, out)? {
            return Err(ExtractError::BinkOutput {
                path: out.to_path_buf(),
                reason: "is the movie being converted",
            });
        }
    }
    if let [Some(v), Some(a)] = outputs
        && same_file(v, a)?
    {
        return Err(ExtractError::BinkOutput {
            path: a.to_path_buf(),
            reason: "is the video output too",
        });
    }
    let mut src = Source::open(&req.input)?;
    let plan = Plan::prepare(
        &req.input,
        src.header(),
        Want {
            video: req.video.is_some(),
            audio: req.audio.is_some(),
            track: req.track,
        },
    )?;
    let mut video = req.video.as_deref().map(Partial::create).transpose()?;
    let mut audio = req.audio.as_deref().map(Partial::create).transpose()?;
    let v = (video.as_mut())
        .zip(req.video.as_deref())
        .map(|(p, at)| (p.out() as &mut dyn Write, at));
    let a = (audio.as_mut())
        .zip(req.audio.as_deref())
        .map(|(p, at)| (p.out() as &mut dyn WavSink, at));
    // On an error the partials drop here, removing their files.
    let converted = plan.run(&mut src, v, a)?;
    let video = video.map(Partial::commit).transpose()?;
    let audio = audio.map(Partial::commit).transpose()?;
    Ok(Report {
        converted,
        video,
        audio,
    })
}

#[cfg(test)]
mod tests;
