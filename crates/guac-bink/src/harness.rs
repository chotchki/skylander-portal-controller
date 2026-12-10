//! The comparison harness's runner (AW.8, design decision 5): one file's video,
//! or one of its audio tracks, decoded by ours and by a reference program side
//! by side, frame by frame, over a pipe. The only I/O in the crate, behind the
//! `harness` feature, which nothing that ships turns on.
//!
//! The file is read one frame's range at a time and the reference's stdout one
//! frame (or one packet's samples) at a time, so neither is ever whole in
//! memory, and nothing decoded is written anywhere. The comparing itself is
//! [`crate::compare`]'s. Two front ends call [`compare_video`] and
//! [`compare_audio`]: the `#[ignore]`d disc tests and `examples/bink_cmp.rs`.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};

use crate::audio::{self, AudioDecoder};
use crate::compare::{FrameDiff, RawLayout, ShapeMismatch, SoundCompare, SoundDiff, compare_frame};
use crate::container::{FrameParts, Header};
use crate::error::{Error, Family, Kind, Layer};
use crate::video::{self, VideoDecoder};

/// Names stock FFmpeg, the reference for Bink 1 pictures and for every audio
/// track (docs/native/bink/README.md, What the decoder is checked against).
pub const FFMPEG_KEY: &str = "GUAC_FFMPEG";
/// Where Homebrew puts FFmpeg on the Mac, used when [`FFMPEG_KEY`] is unset.
pub const DEFAULT_FFMPEG: &str = "/opt/homebrew/bin/ffmpeg";
/// Names the Bink 2 reference decoder. No default: it is a build outside the
/// tree (design decision 6).
pub const BINK2_KEY: &str = "GUAC_BINK2_REF";
/// Sound's default tolerance in float units, audio.md's pass (What was
/// checked) past a track's first [`HEAD_SAMPLES`] samples a channel.
pub const DEFAULT_TOLERANCE: f64 = 2.0e-5;
/// audio.md's pass at a track's start: a channel's samples 0 to 3 of the
/// first block sit within [`DEFAULT_HEAD_TOLERANCE`], since FFmpeg's own
/// rounding peaks there and the unfaded first block shows it (section 6).
pub const HEAD_SAMPLES: u64 = 4;
pub const DEFAULT_HEAD_TOLERANCE: f64 = 1.0e-4;
/// The reference's stderr kept for a report; the rest is read and dropped.
const STDERR_KEPT: usize = 4096;
/// Bytes of sound drained past our stream's end before the count is called a
/// lower bound: 16 million values, far past any plausible overrun.
const AUDIO_DRAIN_CAP: u64 = 64 << 20;

/// A reference program and its arguments, run directly (never through a
/// shell, so a path with spaces stays one argument).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefCommand {
    pub program: OsString,
    pub args: Vec<OsString>,
}

/// `file:` and the path: the protocol prefix keeps a path with a colon from
/// being read as some other protocol.
fn input_arg(path: &Path) -> OsString {
    let mut a = OsString::from("file:");
    a.push(path.as_os_str());
    a
}

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

impl RefCommand {
    pub fn new<P: AsRef<OsStr>, A: AsRef<OsStr>>(
        program: P,
        args: impl IntoIterator<Item = A>,
    ) -> Self {
        RefCommand {
            program: program.as_ref().to_os_string(),
            args: args
                .into_iter()
                .map(|a| a.as_ref().to_os_string())
                .collect(),
        }
    }

    /// `path`'s first video stream as raw planar 4:2:0 on stdout, every
    /// decoded frame once.
    pub fn video(program: impl AsRef<OsStr>, path: &Path) -> Self {
        let mut a = args(&["-nostdin", "-v", "error", "-i"]);
        a.push(input_arg(path));
        a.extend(args(&[
            "-map",
            "0:v:0",
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p",
            "-",
        ]));
        RefCommand::new(program, a)
    }

    /// `path`'s audio track at position `track` as interleaved little-endian
    /// 32-bit floats on stdout.
    pub fn audio(program: impl AsRef<OsStr>, path: &Path, track: usize) -> Self {
        let mut a = args(&["-nostdin", "-v", "error", "-i"]);
        a.push(input_arg(path));
        a.push("-map".into());
        a.push(format!("0:a:{track}").into());
        a.extend(args(&["-f", "f32le", "-"]));
        RefCommand::new(program, a)
    }
}

impl fmt::Display for RefCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let show = |s: &OsStr| {
            let s = s.to_string_lossy();
            if s.contains(' ') {
                format!("'{s}'")
            } else {
                s.into_owned()
            }
        };
        f.write_str(&show(&self.program))?;
        for a in &self.args {
            write!(f, " {}", show(a))?;
        }
        Ok(())
    }
}

/// Where reference keys are looked up: [`process_env`], or a test's own.
pub type Env = fn(&str) -> Option<OsString>;

/// Reads the real environment; a test passes its own [`Env`] instead, since
/// edition 2024 makes setting a variable `unsafe`.
pub fn process_env(key: &str) -> Option<OsString> {
    std::env::var_os(key)
}

fn key(env: Env, name: &str) -> Option<OsString> {
    env(name).filter(|v| !v.is_empty())
}

/// The program that decodes a family's pictures: [`FFMPEG_KEY`] (or
/// [`DEFAULT_FFMPEG`]) for Bink 1, [`BINK2_KEY`] for Bink 2, which has no
/// default, so its absence is the answer.
pub fn video_program(family: Family, env: Env) -> Result<OsString, String> {
    match family {
        Family::Bink1 => Ok(audio_program(env)),
        Family::Bink2 => key(env, BINK2_KEY).ok_or_else(|| {
            format!(
                "{BINK2_KEY} is unset: it names the Bink 2 reference decoder (design decision 6)"
            )
        }),
    }
}

/// The program that decodes sound of both families: stock FFmpeg.
pub fn audio_program(env: Env) -> OsString {
    key(env, FFMPEG_KEY).unwrap_or_else(|| DEFAULT_FFMPEG.into())
}

/// What a run does besides its file.
#[derive(Debug, Clone)]
pub struct Options {
    /// Stop each file after this many frames; `None` compares every frame and
    /// then checks that the reference gives no more.
    pub frames: Option<u32>,
    /// The whole reference command, used as given; `None` builds it from
    /// [`env`](Self::env) ([`video_program`], [`audio_program`]).
    pub reference: Option<RefCommand>,
    pub env: Env,
    /// Video only: read the reference's frames without decoding ours, which
    /// checks the reference and the harness's framing on a real file.
    pub reference_only: bool,
    /// Sound only: the largest difference, in float units, still equal past
    /// a track's first [`HEAD_SAMPLES`] samples a channel.
    pub tolerance: f64,
    /// Sound only: the same for those first samples.
    pub head_tolerance: f64,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            frames: None,
            reference: None,
            env: process_env,
            reference_only: false,
            tolerance: DEFAULT_TOLERANCE,
            head_tolerance: DEFAULT_HEAD_TOLERANCE,
        }
    }
}

/// How a run ended, for tallies and exit codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Verdict {
    /// Everything compared was equal (or, reference only, counted right).
    Equal,
    /// Our side refused the movie by name (a decoder not written yet, an
    /// alpha plane), so nothing compared.
    Unsupported,
    /// Nothing to compare: the file has no audio track at that position.
    Skipped,
    /// A frame, a sample or the reference's length disagreed.
    Differs,
    /// Something failed: the file, our decoder or the reference.
    Error,
}

/// The header's facts a report line shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovieInfo {
    pub family: Family,
    pub revision: u8,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub tracks: usize,
}

impl MovieInfo {
    fn of(h: &Header) -> Self {
        MovieInfo {
            family: h.family(),
            revision: h.revision(),
            width: h.width(),
            height: h.height(),
            frames: h.frame_count(),
            tracks: h.tracks().len(),
        }
    }

    /// The first four bytes as text: `BIKi`, `KB2g`.
    pub fn tag(&self) -> String {
        let m = self.family.magic();
        format!(
            "{}{}",
            String::from_utf8_lossy(&m),
            char::from(self.revision)
        )
    }
}

impl fmt::Display for MovieInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}x{}", self.tag(), self.width, self.height)
    }
}

fn refused_by_name(e: &Error) -> bool {
    matches!(
        e.kind(),
        Kind::Unsupported(_) | Kind::UnsupportedRevision { .. }
    )
}

/// The first line of the reference's stderr that says something.
fn first_line(s: &str) -> &str {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
}

fn with_stderr(f: &mut fmt::Formatter<'_>, stderr: &str) -> fmt::Result {
    match first_line(stderr) {
        "" => Ok(()),
        line => write!(f, ": {line}"),
    }
}

/// How one file's video compared.
#[derive(Debug, Clone, PartialEq)]
pub enum VideoOutcome {
    /// Every frame compared is equal and the reference gave no more.
    /// `stopped`: the frame limit ended the run first, so the reference's
    /// length went unchecked.
    Equal {
        stopped: bool,
    },
    /// Reference only: it gave every frame asked for, at the header's size.
    Counted {
        stopped: bool,
    },
    Differs {
        frame: u32,
        diff: FrameDiff,
    },
    /// Our planes aren't the reference's size.
    Shape {
        frame: u32,
        shape: ShapeMismatch,
    },
    /// The reference's stream ended `partial` bytes into frame `frames`,
    /// `expected` having been asked for.
    ReferenceShort {
        frames: u32,
        partial: usize,
        expected: u32,
        exit: String,
        stderr: String,
    },
    /// The reference gave this much more after the header's last frame; at
    /// least this much when `at_least` (it was stopped).
    ReferenceLong {
        frames: u32,
        extra_frames: u64,
        extra_bytes: u64,
        at_least: bool,
    },
    /// The reference gave every frame, then exited with an error.
    ReferenceFailed {
        exit: String,
        stderr: String,
    },
    /// No reference to run: its key is unset or the program wouldn't start.
    NoReference(String),
    /// Our side refused the movie by name before decoding a frame.
    Unsupported(Error),
    /// Our decoder failed; the error names the frame.
    Ours(Error),
    /// The container refused the file or one of its frames.
    Container(Error),
    Io(String),
}

impl VideoOutcome {
    pub fn verdict(&self) -> Verdict {
        match self {
            VideoOutcome::Equal { .. } | VideoOutcome::Counted { .. } => Verdict::Equal,
            VideoOutcome::Unsupported(_) => Verdict::Unsupported,
            VideoOutcome::Ours(e) if refused_by_name(e) => Verdict::Unsupported,
            VideoOutcome::Differs { .. }
            | VideoOutcome::Shape { .. }
            | VideoOutcome::ReferenceShort { .. }
            | VideoOutcome::ReferenceLong { .. } => Verdict::Differs,
            VideoOutcome::ReferenceFailed { .. }
            | VideoOutcome::NoReference(_)
            | VideoOutcome::Ours(_)
            | VideoOutcome::Container(_)
            | VideoOutcome::Io(_) => Verdict::Error,
        }
    }
}

impl fmt::Display for VideoOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let limit = |stopped: bool| {
            if stopped {
                " (stopped at the limit)"
            } else {
                ""
            }
        };
        match self {
            VideoOutcome::Equal { stopped } => write!(f, "equal{}", limit(*stopped)),
            VideoOutcome::Counted { stopped } => {
                write!(f, "the reference gave every frame{}", limit(*stopped))
            }
            VideoOutcome::Differs { frame, diff } => write!(f, "frame {frame} differs: {diff}"),
            VideoOutcome::Shape { frame, shape } => write!(f, "frame {frame}'s {shape}"),
            VideoOutcome::ReferenceShort {
                frames,
                partial,
                expected,
                exit,
                stderr,
            } => {
                write!(f, "the reference ended after {frames} frames")?;
                if *partial > 0 {
                    write!(f, " and {partial} bytes of another")?;
                }
                write!(f, " where {expected} were asked for ({exit})")?;
                with_stderr(f, stderr)
            }
            VideoOutcome::ReferenceLong {
                frames,
                extra_frames,
                extra_bytes,
                at_least,
            } => {
                let more = if *at_least { "at least " } else { "" };
                write!(
                    f,
                    "the reference ran long: {more}{} frames",
                    u64::from(*frames) + extra_frames
                )?;
                if *extra_bytes > 0 {
                    write!(f, " and {extra_bytes} bytes")?;
                }
                write!(f, " where the header has {frames}")
            }
            VideoOutcome::ReferenceFailed { exit, stderr } => {
                write!(f, "the reference gave every frame, then {exit}")?;
                with_stderr(f, stderr)
            }
            VideoOutcome::NoReference(why) => write!(f, "no reference: {why}"),
            VideoOutcome::Unsupported(e) => write!(f, "unsupported: {e}"),
            VideoOutcome::Ours(e) => write!(f, "our decoder failed: {e}"),
            VideoOutcome::Container(e) => write!(f, "refused: {e}"),
            VideoOutcome::Io(e) => write!(f, "could not read the file: {e}"),
        }
    }
}

/// One file's video against the reference's.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoReport {
    /// `None` when the header didn't read.
    pub movie: Option<MovieInfo>,
    /// Frames found equal (or, reference only, read) before the outcome.
    pub compared: u32,
    pub outcome: VideoOutcome,
}

impl VideoReport {
    pub fn verdict(&self) -> Verdict {
        self.outcome.verdict()
    }

    /// One line: `name`, the movie's tag and size, frames compared of the
    /// file's, the outcome.
    pub fn line(&self, name: &str) -> String {
        match &self.movie {
            Some(m) => format!(
                "{name}  {m}  {}/{} frames  {}",
                self.compared, m.frames, self.outcome
            ),
            None => format!("{name}  {}", self.outcome),
        }
    }
}

/// How one audio track compared.
#[derive(Debug, Clone, PartialEq)]
pub enum AudioOutcome {
    /// Same sample count, nothing past the tolerance. `stopped`: the frame
    /// limit ended the run, so the reference's length went unchecked.
    Equal {
        diff: SoundDiff,
        stopped: bool,
    },
    Differs {
        diff: SoundDiff,
        /// The frame whose packet held the first value past the tolerance.
        first_frame: Option<u32>,
        /// The frame whose packet the reference's stream ended inside.
        reference_ended_in: Option<u32>,
        /// Bytes at the reference's end that make no whole value.
        stray_bytes: u64,
        /// The reference's count is a lower bound (it was stopped).
        at_least: bool,
    },
    ReferenceFailed {
        exit: String,
        stderr: String,
    },
    NoReference(String),
    /// The file has no track at that position.
    NoTrack {
        tracks: usize,
    },
    Unsupported(Error),
    Ours(Error),
    Container(Error),
    Io(String),
}

impl AudioOutcome {
    pub fn verdict(&self) -> Verdict {
        match self {
            AudioOutcome::Equal { .. } => Verdict::Equal,
            AudioOutcome::Unsupported(_) => Verdict::Unsupported,
            AudioOutcome::Ours(e) if refused_by_name(e) => Verdict::Unsupported,
            AudioOutcome::NoTrack { .. } => Verdict::Skipped,
            AudioOutcome::Differs { .. } => Verdict::Differs,
            AudioOutcome::ReferenceFailed { .. }
            | AudioOutcome::NoReference(_)
            | AudioOutcome::Ours(_)
            | AudioOutcome::Container(_)
            | AudioOutcome::Io(_) => Verdict::Error,
        }
    }
}

impl fmt::Display for AudioOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioOutcome::Equal { diff, stopped } => {
                write!(f, "equal, {diff}")?;
                if *stopped {
                    f.write_str(" (stopped at the limit)")?;
                }
                Ok(())
            }
            AudioOutcome::Differs {
                diff,
                first_frame,
                reference_ended_in,
                stray_bytes,
                at_least,
            } => {
                write!(f, "differs: {diff}")?;
                if let Some(i) = first_frame {
                    write!(f, ", in frame {i}'s packet")?;
                }
                if let Some(i) = reference_ended_in {
                    write!(f, "; the reference ended inside frame {i}'s packet")?;
                }
                if *stray_bytes > 0 {
                    write!(f, "; {stray_bytes} stray bytes at the reference's end")?;
                }
                if *at_least {
                    f.write_str("; the reference was stopped, so its count is a lower bound")?;
                }
                Ok(())
            }
            AudioOutcome::ReferenceFailed { exit, stderr } => {
                write!(f, "the reference {exit}")?;
                with_stderr(f, stderr)
            }
            AudioOutcome::NoReference(why) => write!(f, "no reference: {why}"),
            AudioOutcome::NoTrack { tracks } => {
                write!(f, "no such track: the movie has {tracks}")
            }
            AudioOutcome::Unsupported(e) => write!(f, "unsupported: {e}"),
            AudioOutcome::Ours(e) => write!(f, "our decoder failed: {e}"),
            AudioOutcome::Container(e) => write!(f, "refused: {e}"),
            AudioOutcome::Io(e) => write!(f, "could not read the file: {e}"),
        }
    }
}

/// One audio track against the reference's.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioReport {
    pub movie: Option<MovieInfo>,
    /// The track's position in the header.
    pub track: usize,
    /// The track's id, when it exists.
    pub id: Option<u32>,
    /// Frames read before the outcome.
    pub frames_read: u32,
    /// The frame whose packet held the largest difference, if any differs.
    pub largest_in_frame: Option<u32>,
    pub outcome: AudioOutcome,
}

impl AudioReport {
    pub fn verdict(&self) -> Verdict {
        self.outcome.verdict()
    }

    /// One line: `name`, the movie's tag, the track, frames read of the
    /// file's, the outcome.
    pub fn line(&self, name: &str) -> String {
        let track = match self.id {
            Some(id) => format!("track {} (id {id})", self.track),
            None => format!("track {}", self.track),
        };
        match &self.movie {
            Some(m) => format!(
                "{name}  {}  {track}  {}/{} frames  {}",
                m.tag(),
                self.frames_read,
                m.frames,
                self.outcome
            ),
            None => format!("{name}  {track}  {}", self.outcome),
        }
    }
}

/// Why a file couldn't be read.
enum Stop {
    Io(String),
    Refused(Error),
}

/// A movie read the way design decision 3 asks: a prefix for the header,
/// then one frame's range at a time into one reused buffer.
struct Movie {
    file: File,
    header: Header,
    buf: Vec<u8>,
}

impl Movie {
    fn open(path: &Path) -> Result<Movie, Stop> {
        let io = |e: io::Error| Stop::Io(e.to_string());
        let mut file = File::open(path).map_err(io)?;
        let len = file.metadata().map_err(io)?.len();
        let mut head = Vec::new();
        let mut want = 64;
        let header = loop {
            head.clear();
            file.seek(SeekFrom::Start(0)).map_err(io)?;
            file.by_ref()
                .take(want)
                .read_to_end(&mut head)
                .map_err(io)?;
            match Header::read(&head) {
                Ok(h) => break h,
                Err(e) => match e.needs_more() {
                    Some(total) if total <= len && total > head.len() as u64 => want = total,
                    // The file is shorter than its own header says.
                    Some(_) => {
                        return Err(Stop::Refused(
                            Error::new(Layer::Container, e.field(), Kind::Truncated).at_byte(len),
                        ));
                    }
                    None => return Err(Stop::Refused(e)),
                },
            }
        };
        Ok(Movie {
            file,
            header,
            buf: Vec::new(),
        })
    }

    /// Frame `i`'s packets, read from its range alone. A file cut short gives
    /// fewer bytes, which the split refuses naming the frame.
    fn frame(&mut self, i: u32) -> Result<FrameParts<'_>, Stop> {
        let io = |e: io::Error| Stop::Io(e.to_string());
        let range = self
            .header
            .frame_range(i)
            .expect("the runner asks only for frames the header has");
        self.file.seek(SeekFrom::Start(range.start)).map_err(io)?;
        self.buf.clear();
        self.file
            .by_ref()
            .take(range.end - range.start)
            .read_to_end(&mut self.buf)
            .map_err(io)?;
        self.header.split_frame(i, &self.buf).map_err(Stop::Refused)
    }
}

/// How the reference ended.
struct Finished {
    status: Option<ExitStatus>,
    stderr: String,
}

impl Finished {
    fn ok(&self) -> bool {
        self.status.is_some_and(|s| s.success())
    }

    fn exit(&self) -> String {
        match self.status {
            Some(s) if s.success() => "exited cleanly".into(),
            Some(s) => format!("exited with {s}"),
            None => "could not be waited for".into(),
        }
    }
}

/// A running reference: its stdout read here, its stderr on a thread so a
/// chatty reference never blocks. Dropped unfinished, it is killed.
struct Reference {
    child: Child,
    stdout: Option<ChildStdout>,
    stderr: Option<JoinHandle<Vec<u8>>>,
    done: bool,
}

impl Reference {
    fn start(cmd: &RefCommand) -> io::Result<Reference> {
        let mut child = Command::new(&cmd.program)
            .args(&cmd.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let stdout = child.stdout.take();
        let mut err = child.stderr.take().expect("stderr is piped");
        let stderr = thread::spawn(move || {
            let mut kept = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                match err.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        let room = STDERR_KEPT.saturating_sub(kept.len());
                        kept.extend_from_slice(&chunk[..n.min(room)]);
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            kept
        });
        Ok(Reference {
            child,
            stdout,
            stderr: Some(stderr),
            done: false,
        })
    }

    /// Reads until `buf` is full or the stream ends; answers the bytes read.
    fn read_full(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(out) = self.stdout.as_mut() else {
            return Ok(0);
        };
        let mut got = 0;
        while got < buf.len() {
            match out.read(&mut buf[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(got)
    }

    /// Reads and drops what is left, up to `cap` bytes: how many there were,
    /// and whether the cap came first.
    fn drain(&mut self, cap: u64) -> io::Result<(u64, bool)> {
        let mut scratch = vec![0u8; 1 << 16];
        let mut total = 0u64;
        while total < cap {
            let n = scratch.len().min((cap - total) as usize);
            let got = self.read_full(&mut scratch[..n])?;
            total += got as u64;
            if got < n {
                return Ok((total, false));
            }
        }
        // At the cap: one byte more says whether the stream really ends here.
        let more = self.read_full(&mut scratch[..1])?;
        Ok((total, more > 0))
    }

    /// Waits for the reference, whose stdout has ended or which was killed.
    fn finish(mut self) -> Finished {
        self.stdout = None;
        let status = self.child.wait().ok();
        let stderr = self
            .stderr
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        self.done = true;
        Finished {
            status,
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        }
    }

    /// Stops a reference that may still be writing.
    fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.finish();
    }
}

impl Drop for Reference {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// What opens our video decoder for a header: [`video::open`], or a test's.
pub type OpenVideo = dyn Fn(&Header) -> Result<Box<dyn VideoDecoder>, Error>;
/// What opens our audio decoder for a header's track: [`audio::open`], or a
/// test's.
pub type OpenAudio = dyn Fn(&Header, usize) -> Result<Box<dyn AudioDecoder>, Error>;

/// One file's video with the crate's own decoder against the reference.
pub fn compare_video(path: &Path, opts: &Options) -> VideoReport {
    compare_video_with(path, opts, &video::open)
}

/// [`compare_video`] with the decoder `open` gives.
///
/// In order: the header (from a prefix), the reference command, our decoder
/// (a refusal by name ends it here, before anything starts), the reference.
/// Then frame by frame: our decode, the reference's frame, the comparison,
/// stopping at the first difference. Past the last frame the reference must
/// end too.
pub fn compare_video_with(path: &Path, opts: &Options, open: &OpenVideo) -> VideoReport {
    let mut report = VideoReport {
        movie: None,
        compared: 0,
        outcome: VideoOutcome::Equal { stopped: false },
    };
    report.outcome = run_video(path, opts, open, &mut report);
    report
}

fn run_video(
    path: &Path,
    opts: &Options,
    open: &OpenVideo,
    report: &mut VideoReport,
) -> VideoOutcome {
    let mut movie = match Movie::open(path) {
        Ok(m) => m,
        Err(Stop::Io(e)) => return VideoOutcome::Io(e),
        Err(Stop::Refused(e)) if refused_by_name(&e) => return VideoOutcome::Unsupported(e),
        Err(Stop::Refused(e)) => return VideoOutcome::Container(e),
    };
    let info = MovieInfo::of(&movie.header);
    report.movie = Some(info);
    let cmd = match &opts.reference {
        Some(c) => c.clone(),
        None => match video_program(info.family, opts.env) {
            Ok(p) => RefCommand::video(p, path),
            Err(why) => return VideoOutcome::NoReference(why),
        },
    };
    let mut ours = None;
    if !opts.reference_only {
        match open(&movie.header) {
            Ok(d) => ours = Some(d),
            Err(e) if refused_by_name(&e) => return VideoOutcome::Unsupported(e),
            Err(e) => return VideoOutcome::Ours(e),
        }
    }
    let layout = RawLayout::yuv420p(info.width as usize, info.height as usize);
    let want = opts.frames.map_or(info.frames, |n| n.min(info.frames));
    let stopped = want < info.frames;
    let mut reference = match Reference::start(&cmd) {
        Ok(r) => r,
        Err(e) => {
            return VideoOutcome::NoReference(format!(
                "{} would not start: {e}",
                cmd.program.to_string_lossy()
            ));
        }
    };
    let mut theirs = vec![0u8; layout.frame_len()];
    for i in 0..want {
        let frame = match ours.as_mut() {
            None => None,
            Some(decoder) => {
                let keyframe = movie.header.is_keyframe(i) == Some(true);
                let parts = match movie.frame(i) {
                    Ok(p) => p,
                    Err(Stop::Io(e)) => return VideoOutcome::Io(e),
                    Err(Stop::Refused(e)) => return VideoOutcome::Container(e),
                };
                match decoder.decode(parts.video(), keyframe) {
                    Ok(f) => Some(f),
                    Err(e) => return VideoOutcome::Ours(e.in_frame(i)),
                }
            }
        };
        let got = match reference.read_full(&mut theirs) {
            Ok(n) => n,
            Err(e) => return VideoOutcome::NoReference(format!("reading its output: {e}")),
        };
        if got < theirs.len() {
            let end = reference.finish();
            return VideoOutcome::ReferenceShort {
                frames: i,
                partial: got,
                expected: want,
                exit: end.exit(),
                stderr: end.stderr,
            };
        }
        if let Some(frame) = frame {
            match compare_frame(frame, &theirs, layout) {
                Err(shape) => return VideoOutcome::Shape { frame: i, shape },
                Ok(diff) if !diff.is_equal() => return VideoOutcome::Differs { frame: i, diff },
                Ok(_) => {}
            }
        }
        report.compared += 1;
    }
    let done = |stopped| {
        if opts.reference_only {
            VideoOutcome::Counted { stopped }
        } else {
            VideoOutcome::Equal { stopped }
        }
    };
    if stopped {
        reference.stop();
        return done(true);
    }
    let len = layout.frame_len() as u64;
    let cap = len * u64::from(info.frames.max(16));
    let (extra, at_least) = match reference.drain(cap) {
        Ok(d) => d,
        Err(e) => return VideoOutcome::NoReference(format!("reading its output: {e}")),
    };
    if at_least {
        reference.stop();
    } else {
        let end = reference.finish();
        if extra == 0 && !end.ok() {
            return VideoOutcome::ReferenceFailed {
                exit: end.exit(),
                stderr: end.stderr,
            };
        }
    }
    if extra > 0 {
        return VideoOutcome::ReferenceLong {
            frames: info.frames,
            extra_frames: extra / len,
            extra_bytes: extra % len,
            at_least,
        };
    }
    done(false)
}

/// Track `track` (its position in the header) with the crate's own decoder
/// against the reference.
pub fn compare_audio(path: &Path, track: usize, opts: &Options) -> AudioReport {
    compare_audio_with(path, track, opts, &audio::open)
}

/// [`compare_audio`] with the decoder `open` gives.
///
/// Every packet of the track is decoded and the same number of values read
/// from the reference's stream; the comparison runs to the end (it doesn't
/// stop at the first value past the tolerance) so the counts and the largest
/// difference cover the whole track.
pub fn compare_audio_with(
    path: &Path,
    track: usize,
    opts: &Options,
    open: &OpenAudio,
) -> AudioReport {
    let mut report = AudioReport {
        movie: None,
        track,
        id: None,
        frames_read: 0,
        largest_in_frame: None,
        outcome: AudioOutcome::NoTrack { tracks: 0 },
    };
    report.outcome = run_audio(path, track, opts, open, &mut report);
    report
}

fn run_audio(
    path: &Path,
    track: usize,
    opts: &Options,
    open: &OpenAudio,
    report: &mut AudioReport,
) -> AudioOutcome {
    let mut movie = match Movie::open(path) {
        Ok(m) => m,
        Err(Stop::Io(e)) => return AudioOutcome::Io(e),
        Err(Stop::Refused(e)) if refused_by_name(&e) => return AudioOutcome::Unsupported(e),
        Err(Stop::Refused(e)) => return AudioOutcome::Container(e),
    };
    let info = MovieInfo::of(&movie.header);
    report.movie = Some(info);
    let Some(t) = movie.header.tracks().get(track).copied() else {
        return AudioOutcome::NoTrack {
            tracks: info.tracks,
        };
    };
    report.id = Some(t.id());
    let cmd = match &opts.reference {
        Some(c) => c.clone(),
        None => RefCommand::audio(audio_program(opts.env), path, track),
    };
    let mut decoder = match open(&movie.header, track) {
        Ok(d) => d,
        Err(e) if refused_by_name(&e) => return AudioOutcome::Unsupported(e),
        Err(e) => return AudioOutcome::Ours(e),
    };
    let want = opts.frames.map_or(info.frames, |n| n.min(info.frames));
    let stopped = want < info.frames;
    let mut reference = match Reference::start(&cmd) {
        Ok(r) => r,
        Err(e) => {
            return AudioOutcome::NoReference(format!(
                "{} would not start: {e}",
                cmd.program.to_string_lossy()
            ));
        }
    };
    // The run starts at frame 0, so the stream's head is the track's.
    let mut cmp = SoundCompare::new(decoder.channels(), opts.tolerance)
        .with_head(HEAD_SAMPLES, opts.head_tolerance);
    let (mut ours, mut bytes, mut theirs) = (Vec::new(), Vec::new(), Vec::new());
    let (mut ours_total, mut theirs_total) = (0u64, 0u64);
    let (mut first_frame, mut ended_in, mut stray) = (None, None, 0u64);
    for i in 0..want {
        let parts = match movie.frame(i) {
            Ok(p) => p,
            Err(Stop::Io(e)) => return AudioOutcome::Io(e),
            Err(Stop::Refused(e)) => return AudioOutcome::Container(e),
        };
        if let Some(packet) = parts.audio(track) {
            ours.clear();
            if let Err(e) = decoder.decode(&packet, &mut ours) {
                return AudioOutcome::Ours(e.in_frame(i));
            }
            ours_total += ours.len() as u64;
            if ended_in.is_none() {
                bytes.resize(ours.len() * 4, 0);
                let got = match reference.read_full(&mut bytes) {
                    Ok(n) => n,
                    Err(e) => {
                        return AudioOutcome::NoReference(format!("reading its output: {e}"));
                    }
                };
                let whole = got / 4;
                theirs.clear();
                let (values, _) = bytes[..whole * 4].as_chunks::<4>();
                theirs.extend(values.iter().map(|b| f32::from_le_bytes(*b)));
                theirs_total += whole as u64;
                let (had, largest) = (cmp.first_over().is_some(), cmp.largest());
                cmp.feed(&ours[..whole], &theirs);
                if !had && cmp.first_over().is_some() {
                    first_frame = Some(i);
                }
                if cmp.largest() > largest {
                    report.largest_in_frame = Some(i);
                }
                if got < bytes.len() {
                    ended_in = Some(i);
                    stray = (got % 4) as u64;
                }
            }
        }
        report.frames_read += 1;
    }
    let mut at_least = false;
    if stopped {
        reference.stop();
    } else {
        if ended_in.is_none() {
            let (extra, cut) = match reference.drain(AUDIO_DRAIN_CAP) {
                Ok(d) => d,
                Err(e) => return AudioOutcome::NoReference(format!("reading its output: {e}")),
            };
            theirs_total += extra / 4;
            stray = extra % 4;
            at_least = cut;
        }
        if at_least {
            reference.stop();
        } else {
            let end = reference.finish();
            if !end.ok() {
                return AudioOutcome::ReferenceFailed {
                    exit: end.exit(),
                    stderr: end.stderr,
                };
            }
        }
    }
    let diff = cmp.finish(ours_total, theirs_total);
    if diff.is_equal() && stray == 0 && !at_least {
        AudioOutcome::Equal { diff, stopped }
    } else {
        AudioOutcome::Differs {
            diff,
            first_frame,
            reference_ended_in: ended_in,
            stray_bytes: stray,
            at_least,
        }
    }
}

/// A file found by [`bink_files`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinkFile {
    pub path: PathBuf,
    /// Its first four bytes (zeros past a shorter file's end).
    pub magic: [u8; 4],
}

impl BinkFile {
    /// The first four bytes as text: `BIKi`, `KB2g`.
    pub fn tag(&self) -> String {
        String::from_utf8_lossy(&self.magic).into_owned()
    }

    fn read(path: PathBuf) -> io::Result<BinkFile> {
        let mut head = Vec::with_capacity(4);
        File::open(&path)?.take(4).read_to_end(&mut head)?;
        let mut magic = [0u8; 4];
        magic[..head.len()].copy_from_slice(&head);
        Ok(BinkFile { path, magic })
    }

    fn is_bink(&self) -> bool {
        matches!(&self.magic[..3], b"BIK" | b"KB2")
    }
}

/// Every file under the folder `root` whose first three bytes are `BIK` or
/// `KB2`, whatever its name (a `.mov`, a `.bk2` or an `.avi` on the discs),
/// sorted by path, symlinks not followed. A `root` that is a file is taken
/// whatever it holds, so a single non-Bink file gets the header reader's
/// refusal instead of silence.
pub fn bink_files(root: &Path) -> io::Result<Vec<BinkFile>> {
    if std::fs::metadata(root)?.is_file() {
        return Ok(vec![BinkFile::read(root.to_path_buf())?]);
    }
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let ty = entry.file_type()?;
            if ty.is_dir() {
                stack.push(entry.path());
            } else if ty.is_file() {
                let f = BinkFile::read(entry.path())?;
                if f.is_bink() {
                    found.push(f);
                }
            }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

#[cfg(all(test, unix))]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;
    use crate::compare::{Mismatch, PlaneDiff, PlaneName};
    use crate::container::AudioPacket;
    use crate::fixtures::{AudioSpec, FrameSpec, Movie as MovieSpec, TrackSpec};
    use crate::frame::{Frame, Plane};

    /// A folder under the system's temp dir, removed when dropped. It holds
    /// synthetic movies and the fake reference's prepared bytes, nothing
    /// decoded from a disc.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Scratch {
            static N: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "guac-bink-harness-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }

        fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let p = self.0.join(name);
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&p, bytes).unwrap();
            p
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const W: u32 = 40;
    const H: u32 = 36;

    /// The fake decoder's picture for a seed: every sample distinct enough,
    /// in buffers with padding filled with 0xee so a harness that read the
    /// padding would see a difference.
    fn picture(w: usize, h: usize, seed: u8) -> Frame {
        let fill = |w: usize, h: usize, base: u8| {
            let mut p = Plane::padded(w, h, w + 3, h + 1);
            p.data_mut().fill(0xee);
            for y in 0..h {
                for (x, s) in p.row_mut(y).iter_mut().enumerate() {
                    *s = base
                        .wrapping_add(seed.wrapping_mul(7))
                        .wrapping_add((x + 3 * y) as u8);
                }
            }
            p
        };
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        Frame::new(fill(w, h, 0), fill(cw, ch, 80), fill(cw, ch, 160))
    }

    /// Video packet `[seed, keyframe bit, 0, 0]` makes [`picture`]; seed 0xff
    /// is an error, and so is a keyframe bit that isn't the one passed in.
    struct FakeVideo {
        w: usize,
        h: usize,
        frame: Frame,
    }

    impl VideoDecoder for FakeVideo {
        fn decode(&mut self, packet: &[u8], keyframe: bool) -> Result<&Frame, Error> {
            let fail = |why| {
                Err(Error::new(
                    Layer::Video1,
                    "fake packet",
                    Kind::Inconsistent(why),
                ))
            };
            match packet {
                [0xff, ..] => fail("told to fail"),
                [seed, key, ..] if *key == u8::from(keyframe) => {
                    self.frame = picture(self.w, self.h, *seed);
                    Ok(&self.frame)
                }
                [_, _, ..] => fail("the keyframe bit is not the packet's"),
                _ => fail("not a fake video packet"),
            }
        }
    }

    fn open_fake(h: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
        let (w, hh) = (h.width() as usize, h.height() as usize);
        Ok(Box::new(FakeVideo {
            w,
            h: hh,
            frame: picture(w, hh, 0),
        }))
    }

    const SEEDS: [u8; 5] = [1, 2, 3, 4, 5];
    const KEYS: [bool; 5] = [true, false, false, true, false];

    /// Five frames of the fake's packets, with an audio track whose packets
    /// start 0xff, so a runner that handed the decoder the whole frame and
    /// not the video packet fails.
    fn video_spec(family: Family, revision: u8, seeds: &[u8]) -> MovieSpec {
        let mut m =
            MovieSpec::new(family, revision, W, H).track(TrackSpec::new(0x5000, 48_000, 0, 64));
        for (i, &seed) in seeds.iter().enumerate() {
            let key = KEYS[i % KEYS.len()] || i == 0;
            let audio = (i % 2 == 0).then(|| AudioSpec::new(64, vec![0xff; 8]));
            m = m.frame(FrameSpec::new(
                key,
                vec![audio],
                vec![seed, u8::from(key), 0, 0],
            ));
        }
        m
    }

    fn video_movie(family: Family, revision: u8, seeds: &[u8]) -> Vec<u8> {
        video_spec(family, revision, seeds).build()
    }

    fn reference_frames(seeds: &[u8]) -> Vec<u8> {
        let mut all = Vec::new();
        let mut one = Vec::new();
        for &s in seeds {
            picture(W as usize, H as usize, s).write_i420(&mut one);
            all.extend_from_slice(&one);
        }
        all
    }

    fn frame_len() -> usize {
        RawLayout::yuv420p(W as usize, H as usize).frame_len()
    }

    /// The movie and `/bin/cat` of the prepared reference bytes, both under
    /// names with spaces, which only survive passed as one argument each.
    fn setup(reference: &[u8]) -> (Scratch, PathBuf, Options) {
        let s = Scratch::new();
        let movie = s.put("a movie.bik", &video_movie(Family::Bink1, b'i', &SEEDS));
        let refs = s.put("ref frames.yuv", reference);
        let opts = Options {
            reference: Some(RefCommand::new("/bin/cat", [refs])),
            ..Options::default()
        };
        (s, movie, opts)
    }

    fn no_env(_: &str) -> Option<OsString> {
        None
    }

    fn empty_env(_: &str) -> Option<OsString> {
        Some(OsString::new())
    }

    fn some_env(k: &str) -> Option<OsString> {
        match k {
            FFMPEG_KEY => Some("/x/ffmpeg".into()),
            BINK2_KEY => Some("/y/librempeg".into()),
            _ => None,
        }
    }

    #[test]
    fn equal_streams_are_equal_frame_by_frame() {
        let (_s, movie, opts) = setup(&reference_frames(&SEEDS));
        let r = compare_video_with(&movie, &opts, &open_fake);
        assert_eq!(
            r.outcome,
            VideoOutcome::Equal { stopped: false },
            "{}",
            r.line("m")
        );
        assert_eq!(r.compared, 5);
        assert_eq!(r.verdict(), Verdict::Equal);
        let m = r.movie.unwrap();
        assert_eq!((m.width, m.height, m.frames, m.tracks), (W, H, 5, 1));
        assert_eq!(m.tag(), "BIKi");
        assert_eq!(
            r.line("a movie.bik"),
            "a movie.bik  BIKi 40x36  5/5 frames  equal"
        );
    }

    #[test]
    fn one_flipped_byte_names_its_frame_plane_position_and_both_values() {
        let mut refs = reference_frames(&SEEDS);
        // Frame 2, U plane (20 by 18), x 17 and y 9.
        let at = 2 * frame_len() + 40 * 36 + 9 * 20 + 17;
        let ours = picture(40, 36, 3).u().row(9)[17];
        refs[at] = ours ^ 0x10;
        let (_s, movie, opts) = setup(&refs);
        let r = compare_video_with(&movie, &opts, &open_fake);
        let VideoOutcome::Differs { frame, diff } = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert_eq!(*frame, 2);
        assert_eq!(
            diff.first,
            Some(Mismatch {
                plane: PlaneName::U,
                x: 17,
                y: 9,
                ours,
                theirs: ours ^ 0x10
            })
        );
        assert_eq!(
            diff.planes[1],
            PlaneDiff {
                differing: 1,
                largest: 0x10
            }
        );
        assert_eq!(r.compared, 2, "frames 0 and 1 were equal");
        assert_eq!(r.verdict(), Verdict::Differs);
        let line = r.line("a movie.bik");
        assert!(
            line.contains(&format!(
                "2/5 frames  frame 2 differs: U plane at (17, 9): ours {ours}, theirs {}; \
                 8x8 block (2, 1) of the U plane, 32x32 macroblock (1, 0)",
                ours ^ 0x10
            )),
            "{line}"
        );
    }

    #[test]
    fn a_reference_that_ends_early_is_named_by_frame_count() {
        let mut refs = reference_frames(&SEEDS[..3]);
        refs.extend_from_slice(&[0; 10]);
        let (_s, movie, opts) = setup(&refs);
        let r = compare_video_with(&movie, &opts, &open_fake);
        let VideoOutcome::ReferenceShort {
            frames,
            partial,
            expected,
            exit,
            ..
        } = &r.outcome
        else {
            panic!("{}", r.line("m"))
        };
        assert_eq!((*frames, *partial, *expected), (3, 10, 5));
        assert_eq!(exit, "exited cleanly");
        assert_eq!(r.compared, 3);
        assert_eq!(r.verdict(), Verdict::Differs);
        assert!(
            r.line("m").ends_with(
                "the reference ended after 3 frames and 10 bytes of another where 5 were asked \
                 for (exited cleanly)"
            ),
            "{}",
            r.line("m")
        );
    }

    #[test]
    fn a_reference_that_runs_long_is_named_by_frame_count() {
        let mut refs = reference_frames(&SEEDS);
        refs.extend(reference_frames(&[9, 9]));
        refs.extend_from_slice(&[1; 7]);
        let (_s, movie, opts) = setup(&refs);
        let r = compare_video_with(&movie, &opts, &open_fake);
        assert_eq!(
            r.outcome,
            VideoOutcome::ReferenceLong {
                frames: 5,
                extra_frames: 2,
                extra_bytes: 7,
                at_least: false
            },
            "{}",
            r.line("m")
        );
        assert_eq!(r.compared, 5);
        assert_eq!(r.verdict(), Verdict::Differs);
        assert!(
            r.line("m")
                .ends_with("the reference ran long: 7 frames and 7 bytes where the header has 5"),
            "{}",
            r.line("m")
        );
    }

    #[test]
    fn a_reference_that_never_ends_is_stopped_and_called_a_lower_bound() {
        // /dev/zero: frames of zeros forever. Reference only, so no frame
        // differs first.
        let s = Scratch::new();
        let movie = s.put("m.bik", &video_movie(Family::Bink1, b'i', &SEEDS));
        let opts = Options {
            reference: Some(RefCommand::new("/bin/cat", ["/dev/zero"])),
            reference_only: true,
            ..Options::default()
        };
        let r = compare_video_with(&movie, &opts, &open_fake);
        assert_eq!(
            r.outcome,
            VideoOutcome::ReferenceLong {
                frames: 5,
                extra_frames: 16,
                extra_bytes: 0,
                at_least: true
            },
            "{}",
            r.line("m")
        );
        assert!(
            r.line("m").contains("at least 21 frames"),
            "{}",
            r.line("m")
        );
    }

    #[test]
    fn a_missing_reference_command_is_named() {
        let (_s, movie, mut opts) = setup(&[]);
        opts.reference = Some(RefCommand::new(
            "/nonexistent/guac-bink-no-such-reference",
            ["x"],
        ));
        let r = compare_video_with(&movie, &opts, &open_fake);
        let VideoOutcome::NoReference(why) = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert!(
            why.starts_with("/nonexistent/guac-bink-no-such-reference would not start"),
            "{why}"
        );
        assert_eq!(r.verdict(), Verdict::Error);
        assert_eq!(r.compared, 0);
    }

    #[test]
    fn our_decoder_failing_at_frame_k_names_frame_k() {
        let s = Scratch::new();
        let movie = s.put(
            "m.bik",
            &video_movie(Family::Bink1, b'i', &[1, 2, 3, 0xff, 5]),
        );
        let refs = s.put("r", &reference_frames(&SEEDS));
        let opts = Options {
            reference: Some(RefCommand::new("/bin/cat", [refs])),
            ..Options::default()
        };
        let r = compare_video_with(&movie, &opts, &open_fake);
        let VideoOutcome::Ours(e) = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert_eq!(e.frame(), Some(3));
        assert_eq!(e.kind(), &Kind::Inconsistent("told to fail"));
        assert_eq!(r.compared, 3);
        assert_eq!(r.verdict(), Verdict::Error);
        assert!(
            r.line("m")
                .ends_with("our decoder failed: Bink 1 video's fake packet in frame 3 is inconsistent: told to fail"),
            "{}",
            r.line("m")
        );
    }

    #[test]
    fn the_frame_limit_stops_early_without_calling_the_reference_long() {
        let (_s, movie, mut opts) = setup(&reference_frames(&SEEDS));
        opts.frames = Some(2);
        let r = compare_video_with(&movie, &opts, &open_fake);
        assert_eq!(r.outcome, VideoOutcome::Equal { stopped: true });
        assert_eq!(r.compared, 2);
        assert!(
            r.line("m")
                .ends_with("2/5 frames  equal (stopped at the limit)")
        );
        // A limit past the file is the file.
        opts.frames = Some(50);
        let r = compare_video_with(&movie, &opts, &open_fake);
        assert_eq!(r.outcome, VideoOutcome::Equal { stopped: false });
        assert_eq!(r.compared, 5);
    }

    #[test]
    fn a_reference_that_fails_after_every_frame_is_an_error() {
        let s = Scratch::new();
        let movie = s.put("m.bik", &video_movie(Family::Bink1, b'i', &SEEDS));
        let refs = s.put("r r", &reference_frames(&SEEDS));
        let script = "cat \"$1\"; echo 'it broke' >&2; exit 3";
        let opts = Options {
            reference: Some(RefCommand::new(
                "/bin/sh",
                [
                    OsStr::new("-c"),
                    OsStr::new(script),
                    OsStr::new("sh"),
                    refs.as_os_str(),
                ],
            )),
            ..Options::default()
        };
        let r = compare_video_with(&movie, &opts, &open_fake);
        let VideoOutcome::ReferenceFailed { exit, stderr } = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert!(exit.contains('3'), "{exit}");
        assert_eq!(stderr.trim(), "it broke");
        assert_eq!(r.compared, 5);
        assert_eq!(r.verdict(), Verdict::Error);
        assert!(r.line("m").ends_with(": it broke"), "{}", r.line("m"));
    }

    #[test]
    fn planes_of_another_size_are_a_shape_mismatch_at_their_frame() {
        let (_s, movie, opts) = setup(&reference_frames(&SEEDS));
        let open = |_: &Header| -> Result<Box<dyn VideoDecoder>, Error> {
            Ok(Box::new(FakeVideo {
                w: 40,
                h: 34,
                frame: picture(40, 34, 0),
            }))
        };
        let r = compare_video_with(&movie, &opts, &open);
        let VideoOutcome::Shape { frame, shape } = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert_eq!(*frame, 0);
        assert_eq!(shape.ours[0], (40, 34));
        assert_eq!(r.verdict(), Verdict::Differs);
    }

    #[test]
    fn reference_only_counts_the_references_frames() {
        let (_s, movie, mut opts) = setup(&reference_frames(&SEEDS));
        opts.reference_only = true;
        let refuse = |_: &Header| -> Result<Box<dyn VideoDecoder>, Error> {
            panic!("reference only opened our decoder")
        };
        let r = compare_video_with(&movie, &opts, &refuse);
        assert_eq!(r.outcome, VideoOutcome::Counted { stopped: false });
        assert_eq!(r.compared, 5);
        assert_eq!(r.verdict(), Verdict::Equal);
        assert!(
            r.line("m")
                .ends_with("5/5 frames  the reference gave every frame"),
            "{}",
            r.line("m")
        );
        let (_s, movie, mut opts) = setup(&reference_frames(&SEEDS[..4]));
        opts.reference_only = true;
        let r = compare_video_with(&movie, &opts, &refuse);
        assert!(
            matches!(
                r.outcome,
                VideoOutcome::ReferenceShort {
                    frames: 4,
                    partial: 0,
                    ..
                }
            ),
            "{}",
            r.line("m")
        );
    }

    #[test]
    fn an_unwritten_decoder_is_unsupported_before_the_reference_starts() {
        // The reference is missing; were it started first the answer would
        // be "would not start".
        let (_s, movie, mut opts) = setup(&[]);
        opts.reference = Some(RefCommand::new("/nonexistent/guac-bink-ref", ["x"]));
        let r = compare_video(&movie, &opts);
        let VideoOutcome::Unsupported(e) = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert_eq!(e.layer(), Layer::Video1);
        assert_eq!(r.verdict(), Verdict::Unsupported);
        assert_eq!(r.compared, 0);
        assert!(
            r.line("m.bik")
                .starts_with("m.bik  BIKi 40x36  0/5 frames  unsupported: "),
            "{}",
            r.line("m.bik")
        );
    }

    #[test]
    fn a_bink2_comparison_without_its_key_says_the_key_is_missing() {
        let s = Scratch::new();
        let movie = s.put("m.bk2", &video_movie(Family::Bink2, b'g', &SEEDS));
        for env in [no_env as Env, empty_env] {
            let opts = Options {
                env,
                ..Options::default()
            };
            let r = compare_video_with(&movie, &opts, &open_fake);
            let VideoOutcome::NoReference(why) = &r.outcome else {
                panic!("{}", r.line("m"))
            };
            assert!(why.starts_with("GUAC_BINK2_REF is unset"), "{why}");
            assert_eq!(r.verdict(), Verdict::Error);
        }
    }

    #[test]
    fn a_file_that_is_not_bink_or_is_cut_short_is_refused() {
        let s = Scratch::new();
        let opts = Options::default();
        let r = compare_video_with(&s.put("x.mov", b"RIFF and more"), &opts, &open_fake);
        assert!(
            matches!(&r.outcome, VideoOutcome::Container(e) if matches!(e.kind(), Kind::BadMagic { .. })),
            "{}",
            r.line("x")
        );
        assert_eq!(r.movie, None);
        assert_eq!(r.line("x.mov"), format!("x.mov  {}", r.outcome));
        // Cut inside the index: the header asks for more than the file has.
        let whole = video_movie(Family::Bink1, b'i', &SEEDS);
        let r = compare_video_with(&s.put("cut.bik", &whole[..60]), &opts, &open_fake);
        let VideoOutcome::Container(e) = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert_eq!(
            (e.kind(), e.at()),
            (&Kind::Truncated, Some(crate::At::Byte(60)))
        );
        // Cut inside frame 3: frames 0 to 2 compare, frame 3 is named.
        let layout = video_spec(Family::Bink1, b'i', &SEEDS).layout();
        let end = layout.frames[3].start as usize + 2;
        let movie = s.put("cut frame.bik", &whole[..end]);
        let refs = s.put("r", &reference_frames(&SEEDS));
        let opts = Options {
            reference: Some(RefCommand::new("/bin/cat", [refs])),
            ..Options::default()
        };
        let r = compare_video_with(&movie, &opts, &open_fake);
        let VideoOutcome::Container(e) = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert_eq!(e.frame(), Some(3));
        assert_eq!(r.compared, 3);
    }

    #[test]
    fn the_reference_commands_are_the_briefs_with_the_path_whole() {
        let p = Path::new("/a b/c:d e.mov");
        let v = RefCommand::video("/x/ffmpeg", p);
        let want: Vec<OsString> = [
            "-nostdin",
            "-v",
            "error",
            "-i",
            "file:/a b/c:d e.mov",
            "-map",
            "0:v:0",
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p",
            "-",
        ]
        .iter()
        .map(OsString::from)
        .collect();
        assert_eq!(v.program, "/x/ffmpeg");
        assert_eq!(v.args, want);
        let a = RefCommand::audio("/x/ffmpeg", p, 3);
        let want: Vec<OsString> = [
            "-nostdin",
            "-v",
            "error",
            "-i",
            "file:/a b/c:d e.mov",
            "-map",
            "0:a:3",
            "-f",
            "f32le",
            "-",
        ]
        .iter()
        .map(OsString::from)
        .collect();
        assert_eq!(a.args, want);
        assert_eq!(
            a.to_string(),
            "/x/ffmpeg -nostdin -v error -i 'file:/a b/c:d e.mov' -map 0:a:3 -f f32le -"
        );
    }

    #[test]
    fn the_programs_come_from_the_keys_by_family() {
        assert_eq!(
            video_program(Family::Bink1, no_env).unwrap(),
            DEFAULT_FFMPEG
        );
        assert_eq!(
            video_program(Family::Bink1, empty_env).unwrap(),
            DEFAULT_FFMPEG
        );
        assert_eq!(video_program(Family::Bink1, some_env).unwrap(), "/x/ffmpeg");
        assert_eq!(
            video_program(Family::Bink2, some_env).unwrap(),
            "/y/librempeg"
        );
        assert!(video_program(Family::Bink2, no_env).is_err());
        // Sound of both families is stock FFmpeg's.
        assert_eq!(audio_program(some_env), "/x/ffmpeg");
        assert_eq!(audio_program(no_env), DEFAULT_FFMPEG);
    }

    // Sound. Track 1 is stereo and the one compared; track 0's packets
    // would give other counts, so comparing the wrong track shows.

    fn sound(seed: u8, i: usize) -> f32 {
        (f32::from(seed) * 0.37 + i as f32 * 0.011).sin() * 0.5
    }

    /// Packet data `[seed]` gives `decoded bytes / 2` values of [`sound`];
    /// `[0xff]` is an error.
    struct FakeAudio(u16);

    impl AudioDecoder for FakeAudio {
        fn decode(&mut self, packet: &AudioPacket<'_>, out: &mut Vec<f32>) -> Result<usize, Error> {
            let seed = packet.data().first().copied().unwrap_or(0);
            if seed == 0xff {
                return Err(Error::new(
                    Layer::Audio,
                    "fake packet",
                    Kind::Inconsistent("told to fail"),
                ));
            }
            let n = packet.decoded_bytes() as usize / 2;
            out.extend((0..n).map(|i| sound(seed, i)));
            Ok(n)
        }

        fn channels(&self) -> u16 {
            self.0
        }

        fn sample_rate(&self) -> u32 {
            48_000
        }

        fn reset(&mut self) {}

        fn stated_samples(&self) -> u64 {
            0
        }
    }

    fn open_fake_audio(h: &Header, track: usize) -> Result<Box<dyn AudioDecoder>, Error> {
        Ok(Box::new(FakeAudio(h.tracks()[track].channels())))
    }

    /// Track 1's packets: (frame, seed, values).
    const PACKETS: [(u32, u8, usize); 3] = [(0, 1, 24), (2, 2, 10), (3, 3, 6)];

    fn audio_movie(fail_at: Option<u32>) -> Vec<u8> {
        let mut m = MovieSpec::new(Family::Bink2, b'i', 16, 16)
            .track(TrackSpec::new(0x5000, 48_000, 7, 64))
            .track(TrackSpec::new(0x7000, 48_000, 3, 64));
        for i in 0..5u32 {
            let packet = PACKETS.iter().find(|p| p.0 == i).map(|&(_, seed, n)| {
                let seed = if fail_at == Some(i) { 0xff } else { seed };
                AudioSpec::new(2 * n as u32, vec![seed, 0, 0, 0])
            });
            let other = Some(AudioSpec::new(2 * 5, vec![9, 0, 0, 0]));
            m = m.frame(FrameSpec::new(i == 0, vec![other, packet], vec![0; 4]));
        }
        m.build()
    }

    fn reference_sound() -> Vec<f32> {
        PACKETS
            .iter()
            .flat_map(|&(_, seed, n)| (0..n).map(move |i| sound(seed, i)))
            .collect()
    }

    fn f32le(v: &[f32]) -> Vec<u8> {
        v.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    fn audio_setup(reference: &[u8], fail_at: Option<u32>) -> (Scratch, PathBuf, Options) {
        let s = Scratch::new();
        let movie = s.put("a movie.bk2", &audio_movie(fail_at));
        let refs = s.put("ref sound.f32", reference);
        let opts = Options {
            reference: Some(RefCommand::new("/bin/cat", [refs])),
            ..Options::default()
        };
        (s, movie, opts)
    }

    #[test]
    fn equal_sound_is_equal_with_its_counts() {
        let (_s, movie, opts) = audio_setup(&f32le(&reference_sound()), None);
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        let AudioOutcome::Equal { diff, stopped } = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert!(!stopped);
        assert_eq!((diff.ours, diff.theirs, diff.channels), (40, 40, 2));
        assert_eq!(diff.largest, 0.0);
        assert_eq!(r.largest_in_frame, None);
        assert_eq!(
            (r.id, r.frames_read, r.verdict()),
            (Some(3), 5, Verdict::Equal)
        );
        assert_eq!(
            r.line("a movie.bk2"),
            "a movie.bk2  KB2i  track 1 (id 3)  5/5 frames  equal, 20 samples a channel each, \
             largest difference 0.000 of a 16-bit step"
        );
    }

    #[test]
    fn a_value_past_the_tolerance_is_named_with_its_frame() {
        let mut theirs = reference_sound();
        theirs[24 + 3] += 0.5;
        theirs[24 + 5] += 1.0e-6;
        let (_s, movie, opts) = audio_setup(&f32le(&theirs), None);
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        let AudioOutcome::Differs {
            diff,
            first_frame,
            reference_ended_in,
            stray_bytes,
            at_least,
        } = &r.outcome
        else {
            panic!("{}", r.line("m"))
        };
        let m = diff.first_over.unwrap();
        assert_eq!((m.index, m.sample(), m.channel()), (27, 13, 1));
        assert_eq!(*first_frame, Some(2));
        assert_eq!(r.largest_in_frame, Some(2));
        assert_eq!(
            (*reference_ended_in, *stray_bytes, *at_least),
            (None, 0, false)
        );
        assert_eq!((diff.ours, diff.theirs), (40, 40));
        assert!((diff.largest - 0.5).abs() < 1e-6, "{}", diff.largest);
        assert_eq!(r.verdict(), Verdict::Differs);
        assert!(
            r.line("m").contains("sample 13 of channel 1"),
            "{}",
            r.line("m")
        );
        assert!(
            r.line("m").contains("in frame 2's packet"),
            "{}",
            r.line("m")
        );
    }

    #[test]
    fn the_largest_difference_is_placed_by_frame_apart_from_the_first() {
        let mut theirs = reference_sound();
        // Frame 0's packet holds values 0..24, frame 2's 24..34, frame 3's
        // 34..40. Value 9 is sample 4 of channel 1, past the head.
        theirs[9] += 1.0e-4;
        theirs[26] += 0.25;
        theirs[36] += 0.5;
        theirs[37] += 0.5;
        let (_s, movie, opts) = audio_setup(&f32le(&theirs), None);
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        let AudioOutcome::Differs {
            diff, first_frame, ..
        } = &r.outcome
        else {
            panic!("{}", r.line("m"))
        };
        assert_eq!(*first_frame, Some(0));
        assert_eq!(diff.first_over.unwrap().index, 9);
        assert_eq!(r.largest_in_frame, Some(3));
        assert_eq!(diff.largest_at.unwrap().index, 36);
    }

    #[test]
    fn a_tracks_first_four_samples_take_the_head_tolerance() {
        let mut theirs = reference_sound();
        // Stereo: values 0 to 7 are a channel's samples 0 to 3.
        theirs[7] += 5.0e-5;
        let (s, movie, opts) = audio_setup(&f32le(&theirs), None);
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        let AudioOutcome::Equal { diff, .. } = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert_eq!(diff.largest_at.map(|m| m.index), Some(7));
        assert_eq!(
            (diff.head, diff.head_tolerance, diff.tolerance),
            (4, 1.0e-4, 2.0e-5)
        );
        assert_eq!(diff.largest_past_head, 0.0);
        let tight = Options {
            head_tolerance: 2.0e-5,
            ..opts.clone()
        };
        let r = compare_audio_with(&movie, 1, &tight, &open_fake_audio);
        assert_eq!(r.verdict(), Verdict::Differs, "{}", r.line("m"));
        // Sample 4 of channel 0 is past the head.
        theirs[8] += 5.0e-5;
        let refs = s.put("ref sound 2.f32", &f32le(&theirs));
        let opts = Options {
            reference: Some(RefCommand::new("/bin/cat", [refs])),
            ..opts
        };
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        let AudioOutcome::Differs { diff, .. } = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert_eq!(diff.first_over.map(|m| m.index), Some(8), "{}", r.line("m"));
    }

    #[test]
    fn a_difference_within_the_tolerance_is_equal_and_measured() {
        let mut theirs = reference_sound();
        theirs[30] += 1.0e-5;
        let (_s, movie, opts) = audio_setup(&f32le(&theirs), None);
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        let AudioOutcome::Equal { diff, .. } = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert!(
            diff.largest > 5.0e-6 && diff.largest < 2.0e-5,
            "{}",
            diff.largest
        );
        assert_eq!(
            (r.largest_in_frame, diff.largest_at.map(|m| m.index)),
            (Some(2), Some(30))
        );
        let tight = Options {
            tolerance: 1.0e-6,
            ..opts
        };
        let r = compare_audio_with(&movie, 1, &tight, &open_fake_audio);
        assert_eq!(r.verdict(), Verdict::Differs, "{}", r.line("m"));
    }

    #[test]
    fn sound_from_a_reference_that_ends_early_is_counted_short() {
        let mut bytes = f32le(&reference_sound()[..24]);
        bytes.extend_from_slice(&[1, 2]);
        let (_s, movie, opts) = audio_setup(&bytes, None);
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        let AudioOutcome::Differs {
            diff,
            reference_ended_in,
            stray_bytes,
            first_frame,
            ..
        } = &r.outcome
        else {
            panic!("{}", r.line("m"))
        };
        assert_eq!((diff.ours, diff.theirs), (40, 24));
        assert_eq!(diff.samples_per_channel(), (20, 12));
        assert_eq!(
            (*reference_ended_in, *stray_bytes, *first_frame),
            (Some(2), 2, None)
        );
        assert_eq!(r.frames_read, 5, "ours is decoded to the end for its count");
        assert!(
            r.line("m")
                .contains("ours 20 samples a channel, the reference's 12"),
            "{}",
            r.line("m")
        );
    }

    #[test]
    fn sound_from_a_reference_that_runs_long_is_counted_long() {
        let mut theirs = reference_sound();
        theirs.extend([0.25; 6]);
        let mut bytes = f32le(&theirs);
        bytes.push(7);
        let (_s, movie, opts) = audio_setup(&bytes, None);
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        let AudioOutcome::Differs {
            diff,
            reference_ended_in,
            stray_bytes,
            ..
        } = &r.outcome
        else {
            panic!("{}", r.line("m"))
        };
        assert_eq!((diff.ours, diff.theirs), (40, 46));
        assert_eq!((*reference_ended_in, *stray_bytes), (None, 1));
        assert!(
            diff.first_over.is_none(),
            "the extra values compare with nothing"
        );
    }

    #[test]
    fn our_audio_decoder_failing_at_frame_k_names_frame_k() {
        let (_s, movie, opts) = audio_setup(&f32le(&reference_sound()), Some(3));
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        let AudioOutcome::Ours(e) = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert_eq!(e.frame(), Some(3));
        assert_eq!(r.frames_read, 3);
        assert_eq!(r.verdict(), Verdict::Error);
    }

    #[test]
    fn sound_stops_at_the_frame_limit() {
        let (_s, movie, mut opts) = audio_setup(&f32le(&reference_sound()), None);
        opts.frames = Some(3);
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        let AudioOutcome::Equal { diff, stopped } = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert!(*stopped);
        assert_eq!((diff.ours, diff.theirs), (34, 34));
        assert_eq!(r.frames_read, 3);
    }

    #[test]
    fn a_missing_track_the_crates_decoder_and_a_failing_reference() {
        let (_s, movie, mut opts) = audio_setup(&f32le(&reference_sound()), None);
        let r = compare_audio_with(&movie, 2, &opts, &open_fake_audio);
        assert_eq!(r.outcome, AudioOutcome::NoTrack { tracks: 2 });
        assert_eq!((r.verdict(), r.id), (Verdict::Skipped, None));
        // The crate's own decoder opens the track and refuses the fake's
        // packets (a 4-byte bitstream holds no block), naming frame 0.
        let r = compare_audio(&movie, 1, &opts);
        assert!(
            matches!(&r.outcome, AudioOutcome::Ours(e)
                if e.layer() == Layer::Audio && e.frame() == Some(0)),
            "{}",
            r.line("m")
        );
        assert_eq!(r.verdict(), Verdict::Error);
        opts.reference = Some(RefCommand::new("/bin/sh", ["-c", "exit 4"]));
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        assert!(
            matches!(&r.outcome, AudioOutcome::ReferenceFailed { exit, .. } if exit.contains('4')),
            "{}",
            r.line("m")
        );
        opts.reference = Some(RefCommand::new("/nonexistent/guac-bink-ref", ["x"]));
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        assert!(
            matches!(&r.outcome, AudioOutcome::NoReference(w) if w.contains("would not start")),
            "{}",
            r.line("m")
        );
    }

    #[test]
    fn bink_files_are_found_by_their_first_bytes_not_their_names() {
        let s = Scratch::new();
        s.put("a.mov", b"BIKi and the rest");
        s.put("b.bk2", b"KB2g");
        s.put("c.bik", b"RIFF, named like one");
        s.put("sub/deeper/d.avi", b"KB2i");
        s.put("e.mov", b"BI");
        s.put("f", b"");
        s.put("sub/g.txt", b"BIK");
        let found = bink_files(&s.0).unwrap();
        let names: Vec<(String, String)> = found
            .iter()
            .map(|f| {
                let rel = f.path.strip_prefix(&s.0).unwrap();
                (rel.to_string_lossy().into_owned(), f.tag())
            })
            .collect();
        assert_eq!(
            names,
            vec![
                ("a.mov".into(), "BIKi".into()),
                ("b.bk2".into(), "KB2g".into()),
                ("sub/deeper/d.avi".into(), "KB2i".into()),
                ("sub/g.txt".into(), "BIK\0".into()),
            ]
        );
        // One file is taken whatever it holds.
        let one = bink_files(&s.0.join("c.bik")).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(&one[0].magic, b"RIFF");
    }

    #[test]
    fn a_frame_larger_than_a_pipes_buffer_is_read_whole() {
        // 320 by 256 is 122,880 bytes a frame, past what a pipe holds, so
        // each frame takes several reads.
        let s = Scratch::new();
        let movie = MovieSpec::new(Family::Bink1, b'i', 320, 256)
            .frame(FrameSpec::new(true, vec![], vec![7, 1, 0, 0]))
            .frame(FrameSpec::new(false, vec![], vec![8, 0, 0, 0]))
            .build();
        let movie = s.put("big.bik", &movie);
        let (mut refs, mut one) = (Vec::new(), Vec::new());
        for seed in [7, 8] {
            picture(320, 256, seed).write_i420(&mut one);
            refs.extend_from_slice(&one);
        }
        let refs = s.put("big.yuv", &refs);
        let opts = Options {
            reference: Some(RefCommand::new("/bin/cat", [refs])),
            ..Options::default()
        };
        let r = compare_video_with(&movie, &opts, &open_fake);
        assert_eq!(
            r.outcome,
            VideoOutcome::Equal { stopped: false },
            "{}",
            r.line("m")
        );
        assert_eq!(r.compared, 2);
    }

    #[test]
    fn sound_with_stray_bytes_at_its_end_is_not_equal() {
        let mut bytes = f32le(&reference_sound());
        bytes.extend_from_slice(&[0, 0]);
        let (_s, movie, opts) = audio_setup(&bytes, None);
        let r = compare_audio_with(&movie, 1, &opts, &open_fake_audio);
        let AudioOutcome::Differs {
            diff,
            reference_ended_in,
            stray_bytes,
            ..
        } = &r.outcome
        else {
            panic!("{}", r.line("m"))
        };
        assert_eq!((diff.ours, diff.theirs, *stray_bytes), (40, 40, 2));
        assert_eq!((*reference_ended_in, diff.first_over), (None, None));
        assert!(
            r.line("m")
                .ends_with("; 2 stray bytes at the reference's end"),
            "{}",
            r.line("m")
        );
    }

    #[test]
    fn a_refusal_by_name_mid_stream_is_unsupported_not_an_error() {
        struct Partial(FakeVideo);
        impl VideoDecoder for Partial {
            fn decode(&mut self, packet: &[u8], keyframe: bool) -> Result<&Frame, Error> {
                if packet.first() == Some(&3) {
                    return Err(Error::new(
                        Layer::Video1,
                        "block type",
                        Kind::Unsupported("a block type not written yet"),
                    ));
                }
                self.0.decode(packet, keyframe)
            }
        }
        let (_s, movie, opts) = setup(&reference_frames(&SEEDS));
        let open = |h: &Header| -> Result<Box<dyn VideoDecoder>, Error> {
            let (w, hh) = (h.width() as usize, h.height() as usize);
            Ok(Box::new(Partial(FakeVideo {
                w,
                h: hh,
                frame: picture(w, hh, 0),
            })))
        };
        let r = compare_video_with(&movie, &opts, &open);
        assert!(
            matches!(&r.outcome, VideoOutcome::Ours(e) if e.frame() == Some(2)),
            "{}",
            r.line("m")
        );
        assert_eq!((r.verdict(), r.compared), (Verdict::Unsupported, 2));

        struct Refusing;
        impl AudioDecoder for Refusing {
            fn decode(&mut self, _: &AudioPacket<'_>, _: &mut Vec<f32>) -> Result<usize, Error> {
                Err(Error::new(
                    Layer::Audio,
                    "band",
                    Kind::Unsupported("not written yet"),
                ))
            }
            fn channels(&self) -> u16 {
                2
            }
            fn sample_rate(&self) -> u32 {
                48_000
            }
            fn reset(&mut self) {}
            fn stated_samples(&self) -> u64 {
                0
            }
        }
        let (_s, movie, opts) = audio_setup(&f32le(&reference_sound()), None);
        let open = |_: &Header, _: usize| -> Result<Box<dyn AudioDecoder>, Error> {
            Ok(Box::new(Refusing))
        };
        let r = compare_audio_with(&movie, 1, &opts, &open);
        assert!(
            matches!(&r.outcome, AudioOutcome::Ours(e) if e.frame() == Some(0)),
            "{}",
            r.line("m")
        );
        assert_eq!(r.verdict(), Verdict::Unsupported);
    }

    thread_local! {
        static FAKE_FFMPEG: std::cell::RefCell<Option<OsString>> =
            const { std::cell::RefCell::new(None) };
    }

    /// An environment whose GUAC_FFMPEG is this thread's fake (an [`Env`] is a
    /// plain function, so it can't capture the path).
    fn fake_env(k: &str) -> Option<OsString> {
        match k {
            FFMPEG_KEY => FAKE_FFMPEG.with(|f| f.borrow().clone()),
            _ => None,
        }
    }

    #[test]
    fn the_reference_comes_from_the_environment_with_its_arguments_whole() {
        use std::os::unix::fs::PermissionsExt;
        let (s, movie, _) = setup(&reference_frames(&SEEDS));
        let amovie = s.put("a movie.bk2", &audio_movie(None));
        s.put("ref sound.f32", &f32le(&reference_sound()));
        // Writes its arguments one a line beside itself, then answers like the
        // reference with the prepared bytes.
        let script = s.put(
            "fake ffmpeg",
            b"#!/bin/sh\nd=$(dirname \"$0\")\nprintf '%s\\n' \"$@\" > \"$0.args\"\n\
              case \"$*\" in\n  *f32le*) exec cat \"$d/ref sound.f32\" ;;\n  \
              *) exec cat \"$d/ref frames.yuv\" ;;\nesac\n",
        );
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        FAKE_FFMPEG.with(|f| *f.borrow_mut() = Some(script.clone().into()));
        let opts = Options {
            env: fake_env,
            ..Options::default()
        };
        let recorded = || {
            std::fs::read_to_string(s.0.join("fake ffmpeg.args"))
                .unwrap()
                .lines()
                .map(OsString::from)
                .collect::<Vec<_>>()
        };
        let r = compare_video_with(&movie, &opts, &open_fake);
        assert_eq!(
            r.outcome,
            VideoOutcome::Equal { stopped: false },
            "{}",
            r.line("m")
        );
        assert_eq!(recorded(), RefCommand::video(&script, &movie).args);
        let r = compare_audio_with(&amovie, 1, &opts, &open_fake_audio);
        assert!(
            matches!(r.outcome, AudioOutcome::Equal { .. }),
            "{}",
            r.line("m")
        );
        assert_eq!(recorded(), RefCommand::audio(&script, &amovie, 1).args);
    }

    #[test]
    fn the_references_stderr_is_kept_to_its_first_4096_bytes() {
        let s = Scratch::new();
        let movie = s.put("m.bik", &video_movie(Family::Bink1, b'i', &SEEDS));
        let refs = s.put("r", &reference_frames(&SEEDS));
        let script = "cat \"$1\"; i=0; while [ $i -lt 400 ]; do echo \"line $i of noise\" >&2; \
                      i=$((i+1)); done; exit 3";
        let opts = Options {
            reference: Some(RefCommand::new(
                "/bin/sh",
                [
                    OsStr::new("-c"),
                    OsStr::new(script),
                    OsStr::new("sh"),
                    refs.as_os_str(),
                ],
            )),
            ..Options::default()
        };
        let r = compare_video_with(&movie, &opts, &open_fake);
        let VideoOutcome::ReferenceFailed { stderr, .. } = &r.outcome else {
            panic!("{}", r.line("m"))
        };
        assert_eq!(stderr.len(), STDERR_KEPT);
        assert!(stderr.starts_with("line 0 of noise\nline 1 of noise\n"));
        assert!(
            r.line("m").ends_with(": line 0 of noise"),
            "{}",
            r.line("m")
        );
    }
}
