//! The judge (openspec AW.17, design decision 5's third rung): a run of a
//! movie's frames put through RAD's converter and through RAD's exact
//! arithmetic ([`crate::colour::rad`]) from planes of our choosing, compared
//! pixel for pixel. Equal RGB is the measure where the open references aren't
//! (colour.md: 0 differing pixels in 3.29 billion wherever the decode is
//! right). The same frames through the player's conversion
//! ([`crate::colour::to_rgba`]) are measured beside it, as a distance.
//!
//! Where the planes come from is a [`PlaneSource`]: [`ReferencePlanes`] (the
//! reference decoder's, over the harness's pipe) or [`OurPlanes`] (the crate's
//! decoder), so the judge stays as it is when the decoders land.
//!
//! RAD runs as `<program> <file> <first> <count> <outdir>`, the program named
//! by [`RAD_FRAMES_KEY`] (the research folder's `rad-frames.sh`), into an
//! empty folder the judge makes under [`RAD_OUT_KEY`] and removes once read.
//! RAD's frames are decoded game pictures, so the judge refuses an output
//! folder inside a git working tree and never writes anything else.

use std::ffi::OsString;
use std::fmt;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::{
    DEFAULT_STALL, Env, Halt, Movie, MovieInfo, RefCommand, Reference, Stop, Verdict, key,
    process_env, refused_by_name, video_program,
};
use crate::colour::{self, Range, rad};
use crate::compare::RawLayout;
use crate::container::Header;
use crate::error::Error;
use crate::frame::{Frame, Plane};
use crate::video::{self, VideoDecoder};

/// Names the program that writes RAD's frames for a run: `rad-frames.sh` in
/// the research folder's `bink-ref/bin/` (its `notes/REFERENCE.md`). No
/// default: it is a tool outside the tree (design decision 6).
pub const RAD_FRAMES_KEY: &str = "GUAC_BINK_RAD_FRAMES";
/// Names the folder RAD's frames go under, which the RAD program accepts
/// (`bink-ref/out/` for `rad-frames.sh`). No default.
pub const RAD_OUT_KEY: &str = "GUAC_BINK_RAD_OUT";
/// How long RAD may take over one run before it is stopped. 40 frames at
/// 1280 by 720 take about 5 s on the M3 Max.
pub const DEFAULT_RAD_TIMEOUT: Duration = Duration::from_secs(600);
/// Enough of RAD's output for a report's first line, bounded so a chatty
/// program can't grow the heap.
const OUTPUT_KEPT: usize = 4096;

/// Feeds the judge each frame's planes: the reference decoder's today, the
/// crate's own once a decoder lands.
pub trait PlaneSource {
    /// Frame `i`'s planes. The judge asks for its frames once each, in order,
    /// so a source may decode forward from the movie's start.
    fn frame(&mut self, i: u32) -> Result<&Frame, PlanesError>;
}

/// A decoder that refused the movie, or a reference that ended, stalled or
/// wouldn't start.
#[derive(Debug, Clone, PartialEq)]
pub enum PlanesError {
    /// Refused by name (a decoder not written yet): nothing to judge.
    Unsupported(Error),
    Failed(String),
}

impl fmt::Display for PlanesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlanesError::Unsupported(e) => write!(f, "unsupported: {e}"),
            PlanesError::Failed(why) => f.write_str(why),
        }
    }
}

fn stop_error(s: Stop) -> PlanesError {
    match s {
        Stop::Io(e) => PlanesError::Failed(format!("could not read the file: {e}")),
        Stop::Refused(e) if refused_by_name(&e) => PlanesError::Unsupported(e),
        Stop::Refused(e) => PlanesError::Failed(format!("refused: {e}")),
    }
}

fn backwards(i: u32, next: u32) -> PlanesError {
    PlanesError::Failed(format!(
        "frame {i} asked for after frame {}: planes are read forward",
        next - 1
    ))
}

/// The reference decoder's planes ([`video_program`] for the movie's family,
/// or a command given), read off its stdout from frame 0 on, the frames
/// before the one asked for read and dropped. The reference starts at the
/// first frame asked for and stops when this is dropped.
pub struct ReferencePlanes {
    path: PathBuf,
    env: Env,
    command: Option<RefCommand>,
    stall: Duration,
    running: Option<Running>,
}

struct Running {
    reference: Reference,
    layout: RawLayout,
    bytes: Vec<u8>,
    frame: Frame,
    next: u32,
}

impl ReferencePlanes {
    /// `path`'s reference, named by `env` as the harness names it.
    pub fn new(path: &Path, env: Env) -> Self {
        ReferencePlanes {
            path: path.to_path_buf(),
            env,
            command: None,
            stall: DEFAULT_STALL,
            running: None,
        }
    }

    /// The reference run as `command`, which writes packed 4:2:0 frames.
    pub fn with_command(path: &Path, command: RefCommand) -> Self {
        ReferencePlanes {
            command: Some(command),
            ..ReferencePlanes::new(path, process_env)
        }
    }

    /// How long the reference may write nothing before it is called stalled.
    pub fn stall(mut self, stall: Duration) -> Self {
        self.stall = stall;
        self
    }

    fn start(&self) -> Result<Running, PlanesError> {
        let movie = Movie::open(&self.path).map_err(stop_error)?;
        let (w, h) = (
            movie.header.width() as usize,
            movie.header.height() as usize,
        );
        let command = match &self.command {
            Some(c) => c.clone(),
            None => RefCommand::video(
                video_program(movie.header.family(), self.env).map_err(PlanesError::Failed)?,
                &self.path,
            ),
        };
        let reference = Reference::start(&command, self.stall).map_err(|e| {
            PlanesError::Failed(format!(
                "the reference {} would not start: {e}",
                command.program.to_string_lossy()
            ))
        })?;
        let layout = RawLayout::yuv420p(w, h);
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        Ok(Running {
            reference,
            layout,
            bytes: vec![0; layout.frame_len()],
            frame: Frame::new(Plane::new(w, h), Plane::new(cw, ch), Plane::new(cw, ch)),
            next: 0,
        })
    }
}

impl Running {
    fn read_next(&mut self) -> Result<(), PlanesError> {
        let got = match self.reference.read_full(&mut self.bytes) {
            Ok(n) => n,
            Err(Halt::Io(e)) => {
                return Err(PlanesError::Failed(format!(
                    "reading the reference's output: {e}"
                )));
            }
            Err(Halt::Stalled { got }) => {
                return Err(PlanesError::Failed(format!(
                    "the reference stalled {got} bytes into frame {}",
                    self.next
                )));
            }
        };
        if got < self.bytes.len() {
            return Err(PlanesError::Failed(format!(
                "the reference ended {got} bytes into frame {}",
                self.next
            )));
        }
        self.next += 1;
        Ok(())
    }

    fn unpack(&mut self) {
        let mut at = 0;
        for (plane, (w, h)) in self.frame.planes_mut().iter_mut().zip(self.layout.planes()) {
            for y in 0..h {
                plane.row_mut(y).copy_from_slice(&self.bytes[at..at + w]);
                at += w;
            }
        }
    }
}

impl PlaneSource for ReferencePlanes {
    fn frame(&mut self, i: u32) -> Result<&Frame, PlanesError> {
        if self.running.is_none() {
            self.running = Some(self.start()?);
        }
        let run = self.running.as_mut().expect("started above");
        if i < run.next {
            return Err(backwards(i, run.next));
        }
        while run.next <= i {
            run.read_next()?;
        }
        run.unpack();
        Ok(&run.frame)
    }
}

/// What opens the crate's video decoder for a header: [`video::open`], or a
/// test's.
pub type OpenVideoFn = fn(&Header) -> Result<Box<dyn VideoDecoder>, Error>;

/// The crate's own decoder's planes, decoded from frame 0 on. A decoder that
/// refuses the movie by name answers [`PlanesError::Unsupported`].
pub struct OurPlanes {
    path: PathBuf,
    open: OpenVideoFn,
    decoding: Option<Decoding>,
}

struct Decoding {
    movie: Movie,
    decoder: Box<dyn VideoDecoder>,
    next: u32,
}

impl OurPlanes {
    pub fn new(path: &Path) -> Self {
        OurPlanes::with_decoder(path, video::open)
    }

    pub fn with_decoder(path: &Path, open: OpenVideoFn) -> Self {
        OurPlanes {
            path: path.to_path_buf(),
            open,
            decoding: None,
        }
    }
}

impl Decoding {
    fn decode_next(&mut self) -> Result<&Frame, PlanesError> {
        let j = self.next;
        let keyframe = self.movie.header.is_keyframe(j) == Some(true);
        let parts = self.movie.frame(j).map_err(stop_error)?;
        let frame = self
            .decoder
            .decode(parts.video(), keyframe)
            .map_err(|e| PlanesError::Failed(format!("our decoder failed: {}", e.in_frame(j))))?;
        self.next += 1;
        Ok(frame)
    }
}

impl PlaneSource for OurPlanes {
    fn frame(&mut self, i: u32) -> Result<&Frame, PlanesError> {
        if self.decoding.is_none() {
            let movie = Movie::open(&self.path).map_err(stop_error)?;
            let decoder = (self.open)(&movie.header).map_err(|e| {
                if refused_by_name(&e) {
                    PlanesError::Unsupported(e)
                } else {
                    PlanesError::Failed(format!("our decoder would not open: {e}"))
                }
            })?;
            self.decoding = Some(Decoding {
                movie,
                decoder,
                next: 0,
            });
        }
        let d = self.decoding.as_mut().expect("opened above");
        if i < d.next {
            return Err(backwards(i, d.next));
        }
        while d.next < i {
            d.decode_next()?;
        }
        d.decode_next()
    }
}

/// RAD's program, its output folder and its time bound, each from the
/// environment unless given.
#[derive(Debug, Clone)]
pub struct JudgeOptions {
    /// Where [`RAD_FRAMES_KEY`] and [`RAD_OUT_KEY`] are looked up.
    pub env: Env,
    /// RAD's program and any leading arguments, used as given (the judge adds
    /// the file, the first frame, the count and the output folder); `None`
    /// takes the program from [`RAD_FRAMES_KEY`].
    pub rad: Option<RefCommand>,
    /// The folder RAD's frames go under; `None` takes it from [`RAD_OUT_KEY`].
    pub out_root: Option<PathBuf>,
    /// How long RAD may take before it is stopped.
    pub timeout: Duration,
}

impl Default for JudgeOptions {
    fn default() -> Self {
        JudgeOptions {
            env: process_env,
            rad: None,
            out_root: None,
            timeout: DEFAULT_RAD_TIMEOUT,
        }
    }
}

/// One differing pixel, counted from the top-left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelMismatch {
    pub x: usize,
    pub y: usize,
    pub ours: [u8; 3],
    pub rad: [u8; 3],
}

impl fmt::Display for PixelMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c] = self.ours;
        let [d, e, g] = self.rad;
        write!(
            f,
            "({}, {}): ours ({a}, {b}, {c}), RAD's ({d}, {e}, {g})",
            self.x, self.y
        )
    }
}

/// One frame's RGB against RAD's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PixelDiff {
    pub pixels: u64,
    /// Pixels with any channel different.
    pub differing: u64,
    /// The largest channel difference, 0 when none differ.
    pub largest: u8,
    /// The first differing pixel, row by row from the top-left.
    pub first: Option<PixelMismatch>,
    /// Ours less RAD's, summed over every pixel, R, G and B: a bias shows
    /// here where the counts alone can't tell it from noise.
    pub signed: [i64; 3],
}

impl PixelDiff {
    pub fn is_equal(&self) -> bool {
        self.differing == 0
    }

    /// The share of pixels that differ, from 0 to 1.
    pub fn share(&self) -> f64 {
        if self.pixels == 0 {
            0.0
        } else {
            self.differing as f64 / self.pixels as f64
        }
    }

    /// Ours less RAD's on average, R, G and B, in levels.
    pub fn mean_signed(&self) -> [f64; 3] {
        self.signed.map(|s| {
            if self.pixels == 0 {
                0.0
            } else {
                s as f64 / self.pixels as f64
            }
        })
    }

    /// Adds another frame's counts, sums and largest difference (not its
    /// first mismatch).
    pub fn add(&mut self, other: &PixelDiff) {
        self.pixels += other.pixels;
        self.differing += other.differing;
        self.largest = self.largest.max(other.largest);
        for (s, o) in self.signed.iter_mut().zip(other.signed) {
            *s += o;
        }
    }
}

impl fmt::Display for PixelDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_equal() {
            return f.write_str("equal");
        }
        write!(
            f,
            "{} of {} pixels differ ({:.3}%), largest {}",
            self.differing,
            self.pixels,
            100.0 * self.share(),
            self.largest
        )?;
        if let Some(m) = &self.first {
            write!(f, ", first at {m}")?;
        }
        Ok(())
    }
}

/// `ours` (`channels` bytes a pixel, R, G and B first) against RAD's RGB,
/// both `width` pixels a row from the top-left.
///
/// # Panics
/// When the two hold different pixel counts: the judge sizes both from one
/// picture.
pub fn compare_rgb(ours: &[u8], channels: usize, theirs: &[u8], width: usize) -> PixelDiff {
    assert_eq!(
        ours.len() / channels,
        theirs.len() / 3,
        "pixel counts differ"
    );
    let mut d = PixelDiff {
        pixels: (theirs.len() / 3) as u64,
        ..PixelDiff::default()
    };
    for (i, (a, &b)) in ours
        .chunks_exact(channels)
        .zip(theirs.as_chunks::<3>().0)
        .enumerate()
    {
        let a = [a[0], a[1], a[2]];
        if a == b {
            continue;
        }
        d.differing += 1;
        for ((p, q), s) in a.iter().zip(b).zip(&mut d.signed) {
            d.largest = d.largest.max(p.abs_diff(q));
            *s += i64::from(*p) - i64::from(q);
        }
        if d.first.is_none() {
            d.first = Some(PixelMismatch {
                x: i % width.max(1),
                y: i / width.max(1),
                ours: a,
                rad: b,
            });
        }
    }
    d
}

/// One frame judged: RAD's exact arithmetic (the verdict) and the player's
/// conversion (a distance), each against RAD's frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameJudgement {
    pub frame: u32,
    pub exact: PixelDiff,
    pub player: PixelDiff,
}

impl fmt::Display for FrameJudgement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "frame {}: exact {}; player {} of {} pixels differ ({:.2}%), largest {}, {}",
            self.frame,
            self.exact,
            self.player.differing,
            self.player.pixels,
            100.0 * self.player.share(),
            self.player.largest,
            bias(&self.player)
        )
    }
}

/// "ours less RAD's R +0.62 G -0.10 B +0.80": the mean signed difference.
pub fn bias(d: &PixelDiff) -> String {
    let [r, g, b] = d.mean_signed();
    format!("ours less RAD's R {r:+.2} G {g:+.2} B {b:+.2}")
}

/// A 24-bit BMP's pixels, top row first, R, G, B.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bmp {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// A BMP refused before its pixels are read: short, or a header field this
/// reader doesn't take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BmpError {
    /// Shorter than the headers or the pixels they declare.
    Truncated { need: u64, have: u64 },
    /// A header field this reader doesn't take, in words.
    Field(String),
}

impl fmt::Display for BmpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BmpError::Truncated { need, have } => {
                write!(f, "{have} bytes where the BMP needs {need}")
            }
            BmpError::Field(why) => f.write_str(why),
        }
    }
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Reads an uncompressed 24-bit BMP as RAD writes them: the 14-byte file
/// header, an info header of 40 bytes or more, rows of B, G, R padded to 4
/// bytes, bottom row first (or top first when the height is negative).
/// Every size it declares is checked against the bytes before a read: the
/// file size field equals the length, the image size field is 0 or the rows'
/// bytes, and the rows end inside the file.
pub fn read_bmp24(b: &[u8]) -> Result<Bmp, BmpError> {
    let have = b.len() as u64;
    let field = |why: String| Err(BmpError::Field(why));
    if b.len() < 2 || &b[..2] != b"BM" {
        return field("not a BMP: the first two bytes aren't \"BM\"".into());
    }
    if b.len() < 54 {
        return Err(BmpError::Truncated { need: 54, have });
    }
    let size = u64::from(le32(b, 2));
    if size != have {
        return field(format!("the file size field is {size}, the file {have}"));
    }
    let offset = u64::from(le32(b, 10));
    let info = u64::from(le32(b, 14));
    if info < 40 || 14 + info > offset {
        return field(format!(
            "an info header of {info} bytes with the pixels at {offset}"
        ));
    }
    let width = le32(b, 18) as i32;
    let height = le32(b, 22) as i32;
    if width <= 0 || height == 0 {
        return field(format!("a {width} by {height} picture"));
    }
    let (planes, depth, compression) = (le16(b, 26), le16(b, 28), le32(b, 30));
    if planes != 1 || depth != 24 || compression != 0 {
        return field(format!(
            "{planes} planes, {depth} bits a pixel, compression {compression}: not uncompressed \
             24-bit"
        ));
    }
    let (w, h) = (
        u64::from(width.unsigned_abs()),
        u64::from(height.unsigned_abs()),
    );
    let row = (w * 3).div_ceil(4) * 4;
    let image = row * h;
    let stated = u64::from(le32(b, 34));
    if stated != 0 && stated != image {
        return field(format!(
            "the image size field is {stated}, the rows {image} bytes"
        ));
    }
    if offset + image > have {
        return Err(BmpError::Truncated {
            need: offset + image,
            have,
        });
    }
    let (w, h, row, offset) = (w as usize, h as usize, row as usize, offset as usize);
    let mut rgb = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        let stored = if height > 0 { h - 1 - y } else { y };
        let at = offset + stored * row;
        for px in b[at..at + 3 * w].as_chunks::<3>().0 {
            rgb.extend_from_slice(&[px[2], px[1], px[0]]);
        }
    }
    Ok(Bmp {
        width: w,
        height: h,
        rgb,
    })
}

/// Judged, or the one reason a run stopped short of judging every frame.
#[derive(Debug, Clone, PartialEq)]
pub enum JudgeOutcome {
    /// Every frame asked for was judged; the frames say how each compared.
    Judged,
    /// A key the run needs is unset or empty.
    NoKey(&'static str),
    /// The output folder lies inside a git working tree (`repo`), where RAD's
    /// decoded frames must never land.
    OutInsideGit {
        out: PathBuf,
        repo: PathBuf,
    },
    /// The frames asked for aren't all in the movie.
    NotInMovie {
        first: u32,
        count: u32,
        frames: u32,
    },
    /// The movie or our planes were refused by name.
    Unsupported(Error),
    /// The source gave no planes for this frame.
    Planes {
        frame: u32,
        why: String,
    },
    /// Our planes or RAD's frame aren't the header's picture.
    Shape {
        frame: u32,
        what: &'static str,
        size: (usize, usize),
        header: (usize, usize),
    },
    RadWontStart(String),
    RadFailed {
        exit: String,
        output: String,
    },
    RadTimedOut {
        after: Duration,
        output: String,
    },
    /// RAD exited cleanly without writing this frame.
    MissingFrame {
        frame: u32,
    },
    Bmp {
        frame: u32,
        why: BmpError,
    },
    Container(Error),
    Io(String),
}

fn first_line(s: &str) -> &str {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
}

impl fmt::Display for JudgeOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let output = |f: &mut fmt::Formatter<'_>, s: &str| match first_line(s) {
            "" => Ok(()),
            line => write!(f, ": {line}"),
        };
        match self {
            JudgeOutcome::Judged => f.write_str("judged"),
            JudgeOutcome::NoKey(k) => write!(f, "{k} is unset"),
            JudgeOutcome::OutInsideGit { out, repo } => write!(
                f,
                "{} lies inside the git working tree {}: RAD's frames are game pictures",
                out.display(),
                repo.display()
            ),
            JudgeOutcome::NotInMovie {
                first,
                count,
                frames,
            } => write!(
                f,
                "frames {first} to {} asked for, the movie has {frames}",
                u64::from(*first) + u64::from(*count).max(1) - 1
            ),
            JudgeOutcome::Unsupported(e) => write!(f, "unsupported: {e}"),
            JudgeOutcome::Planes { frame, why } => write!(f, "no planes for frame {frame}: {why}"),
            JudgeOutcome::Shape {
                frame,
                what,
                size: (w, h),
                header: (hw, hh),
            } => write!(
                f,
                "frame {frame}: {what} {w}x{h}, the header's picture {hw}x{hh}"
            ),
            JudgeOutcome::RadWontStart(why) => write!(f, "RAD's program would not start: {why}"),
            JudgeOutcome::RadFailed { exit, output: out } => {
                write!(f, "RAD's program {exit}")?;
                output(f, out)
            }
            JudgeOutcome::RadTimedOut { after, output: out } => {
                write!(
                    f,
                    "RAD's program ran past {:.0} s and was stopped",
                    after.as_secs_f64()
                )?;
                output(f, out)
            }
            JudgeOutcome::MissingFrame { frame } => {
                write!(f, "RAD's program wrote no frame {frame}")
            }
            JudgeOutcome::Bmp { frame, why } => write!(f, "RAD's frame {frame}: {why}"),
            JudgeOutcome::Container(e) => write!(f, "refused: {e}"),
            JudgeOutcome::Io(e) => f.write_str(e),
        }
    }
}

/// A judge run: the movie, the frames asked for, each frame judged before the
/// outcome, and the outcome.
#[derive(Debug, Clone, PartialEq)]
pub struct JudgeReport {
    pub movie: Option<MovieInfo>,
    pub range: Option<Range>,
    pub first: u32,
    pub count: u32,
    pub frames: Vec<FrameJudgement>,
    pub outcome: JudgeOutcome,
}

impl JudgeReport {
    /// Equal when every frame asked for was judged and the exact arithmetic
    /// equals RAD on each; Differs when they were judged and one doesn't.
    pub fn verdict(&self) -> Verdict {
        match &self.outcome {
            JudgeOutcome::Judged if self.frames.iter().all(|j| j.exact.is_equal()) => {
                Verdict::Equal
            }
            JudgeOutcome::Judged => Verdict::Differs,
            JudgeOutcome::Unsupported(_) => Verdict::Unsupported,
            _ => Verdict::Error,
        }
    }

    /// The exact arithmetic's counts over every frame judged.
    pub fn exact_total(&self) -> PixelDiff {
        let mut t = PixelDiff::default();
        for j in &self.frames {
            t.add(&j.exact);
        }
        t
    }

    /// The player's conversion's counts over every frame judged.
    pub fn player_total(&self) -> PixelDiff {
        let mut t = PixelDiff::default();
        for j in &self.frames {
            t.add(&j.player);
        }
        t
    }

    /// One line: `name`, the movie, the run, how many frames were judged and
    /// equal, the player's distance and the outcome when it isn't judged.
    pub fn line(&self, name: &str) -> String {
        let movie = match (&self.movie, self.range) {
            (Some(m), Some(r)) => format!("  {m} {}", range_name(r)),
            (Some(m), None) => format!("  {m}"),
            _ => String::new(),
        };
        let last = u64::from(self.first) + u64::from(self.count).max(1) - 1;
        let equal = self.frames.iter().filter(|j| j.exact.is_equal()).count();
        let p = self.player_total();
        let mut s = format!(
            "{name}{movie}  frames {}-{last}  {}/{} judged, {equal} equal  player: largest {}, \
             {:.2}% of pixels differ, {}",
            self.first,
            self.frames.len(),
            self.count,
            p.largest,
            100.0 * p.share(),
            bias(&p)
        );
        if self.outcome != JudgeOutcome::Judged {
            s.push_str(&format!("  {}", self.outcome));
        }
        s
    }
}

/// "full" or "limited".
pub fn range_name(r: Range) -> &'static str {
    match r {
        Range::Full => "full",
        Range::Limited => "limited",
    }
}

/// Judges frames `first` to `first + count - 1` of `path`: RAD's frames
/// against `planes` through the exact arithmetic (and the player's
/// conversion), in the movie's own range.
///
/// In order: the header, the frames asked for, the keys, the output folder's
/// place, the first frame's planes (so a source that refuses stops the run
/// before RAD starts), RAD into a folder of its own, then each frame. RAD's
/// folder is removed whatever the outcome once it exists.
pub fn judge(
    path: &Path,
    first: u32,
    count: u32,
    planes: &mut dyn PlaneSource,
    opts: &JudgeOptions,
) -> JudgeReport {
    let mut report = JudgeReport {
        movie: None,
        range: None,
        first,
        count,
        frames: Vec::new(),
        outcome: JudgeOutcome::Judged,
    };
    report.outcome = run(path, planes, opts, &mut report);
    report
}

/// A folder of RAD's frames, removed with everything in it when dropped.
struct OutDir(PathBuf);

impl Drop for OutDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The git working tree `dir` (already absolute) lies in, if any: the first
/// folder at or above it, itself included, holding a `.git` of either kind (a
/// folder in a checkout, a file naming the gitdir in a linked worktree, which
/// every lane under guac-lanes is).
fn git_tree(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|a| a.join(".git").exists())
        .map(Path::to_path_buf)
}

/// A new empty folder under `root`, named `judge-<process>-<n>`.
fn make_out_dir(root: &Path) -> std::io::Result<OutDir> {
    static N: AtomicU32 = AtomicU32::new(0);
    make_out_dir_with(root, || N.fetch_add(1, Ordering::Relaxed))
}

/// [`make_out_dir`] with its numbers from `next`: a name already taken (a run
/// of the same process id killed before its folder went) is passed over.
fn make_out_dir_with(root: &Path, mut next: impl FnMut() -> u32) -> std::io::Result<OutDir> {
    loop {
        let dir = root.join(format!("judge-{}-{}", std::process::id(), next()));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(OutDir(dir)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

/// Our side of one frame: the planes, checked against the header's picture,
/// through both conversions.
struct Ours {
    exact: Vec<u8>,
    player: Vec<u8>,
}

impl Ours {
    fn convert(
        &mut self,
        planes: &mut dyn PlaneSource,
        i: u32,
        range: Range,
        size: (usize, usize),
    ) -> Result<(), JudgeOutcome> {
        let f = planes.frame(i).map_err(|e| match e {
            PlanesError::Unsupported(e) => JudgeOutcome::Unsupported(e),
            PlanesError::Failed(why) => JudgeOutcome::Planes { frame: i, why },
        })?;
        let chroma = colour::chroma_size(f);
        let fits = (f.width(), f.height()) == size
            && [f.u(), f.v()]
                .iter()
                .all(|p| (p.width(), p.height()) == chroma);
        if !fits {
            return Err(JudgeOutcome::Shape {
                frame: i,
                what: "our planes are",
                size: (f.width(), f.height()),
                header: size,
            });
        }
        self.exact.resize(rad::rgb_len(f), 0);
        rad::to_rgb(f, range, &mut self.exact);
        self.player.resize(colour::rgba_len(f), 0);
        colour::to_rgba(f, range, &mut self.player);
        Ok(())
    }
}

fn run(
    path: &Path,
    planes: &mut dyn PlaneSource,
    opts: &JudgeOptions,
    report: &mut JudgeReport,
) -> JudgeOutcome {
    let movie = match Movie::open(path) {
        Ok(m) => m,
        Err(Stop::Io(e)) => return JudgeOutcome::Io(format!("could not read the file: {e}")),
        Err(Stop::Refused(e)) if refused_by_name(&e) => return JudgeOutcome::Unsupported(e),
        Err(Stop::Refused(e)) => return JudgeOutcome::Container(e),
    };
    let info = MovieInfo::of(&movie.header);
    let range = Range::of(&movie.header);
    report.movie = Some(info);
    report.range = Some(range);
    let (first, count) = (report.first, report.count);
    if count == 0 || u64::from(first) + u64::from(count) > u64::from(info.frames) {
        return JudgeOutcome::NotInMovie {
            first,
            count,
            frames: info.frames,
        };
    }
    let size = (info.width as usize, info.height as usize);
    let rad = match &opts.rad {
        Some(c) => c.clone(),
        None => match key(opts.env, RAD_FRAMES_KEY) {
            Some(p) => RefCommand::new(p, Vec::<OsString>::new()),
            None => return JudgeOutcome::NoKey(RAD_FRAMES_KEY),
        },
    };
    let Some(root) = opts
        .out_root
        .clone()
        .or_else(|| key(opts.env, RAD_OUT_KEY).map(PathBuf::from))
    else {
        return JudgeOutcome::NoKey(RAD_OUT_KEY);
    };
    let root = match std::fs::canonicalize(&root) {
        Ok(r) => r,
        Err(e) => return JudgeOutcome::Io(format!("{}: {e}", root.display())),
    };
    if let Some(repo) = git_tree(&root) {
        return JudgeOutcome::OutInsideGit { out: root, repo };
    }
    let mut ours = Ours {
        exact: Vec::new(),
        player: Vec::new(),
    };
    if let Err(o) = ours.convert(planes, first, range, size) {
        return o;
    }
    let out = match make_out_dir(&root) {
        Ok(d) => d,
        Err(e) => return JudgeOutcome::Io(format!("a folder under {}: {e}", root.display())),
    };
    let mut cmd = rad;
    cmd.args.extend([
        path.as_os_str().to_os_string(),
        first.to_string().into(),
        count.to_string().into(),
        out.0.as_os_str().to_os_string(),
    ]);
    if let Err(o) = run_rad(&cmd, opts.timeout) {
        return o;
    }
    for k in 0..count {
        let i = first + k;
        if k > 0
            && let Err(o) = ours.convert(planes, i, range, size)
        {
            return o;
        }
        let file = out.0.join(format!("frame-{i:05}.bmp"));
        let bytes = match std::fs::read(&file) {
            Ok(b) => b,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return JudgeOutcome::MissingFrame { frame: i };
            }
            Err(e) => return JudgeOutcome::Io(format!("{}: {e}", file.display())),
        };
        let bmp = match read_bmp24(&bytes) {
            Ok(b) => b,
            Err(why) => return JudgeOutcome::Bmp { frame: i, why },
        };
        if (bmp.width, bmp.height) != size {
            return JudgeOutcome::Shape {
                frame: i,
                what: "RAD's frame is",
                size: (bmp.width, bmp.height),
                header: size,
            };
        }
        report.frames.push(FrameJudgement {
            frame: i,
            exact: compare_rgb(&ours.exact, 3, &bmp.rgb, size.0),
            player: compare_rgb(&ours.player, 4, &bmp.rgb, size.0),
        });
    }
    JudgeOutcome::Judged
}

/// Reads a pipe on a thread of its own, keeping the first [`OUTPUT_KEPT`]
/// bytes in `kept`.
fn keep(mut pipe: impl Read + Send + 'static, kept: Arc<Mutex<Vec<u8>>>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    let mut k = kept.lock().unwrap_or_else(PoisonError::into_inner);
                    let room = OUTPUT_KEPT.saturating_sub(k.len());
                    k.extend_from_slice(&chunk[..n.min(room)]);
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    })
}

/// Stops `child` and its process group (on unix it was started in one of its
/// own, so a wrapper's children stop too).
fn kill_group(child: &mut Child) {
    #[cfg(unix)]
    let _ = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{}", child.id())])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
}

/// Runs RAD's program to its end within `timeout`.
fn run_rad(cmd: &RefCommand, timeout: Duration) -> Result<(), JudgeOutcome> {
    let mut command = Command::new(&cmd.program);
    command
        .args(&cmd.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().map_err(|e| {
        JudgeOutcome::RadWontStart(format!("{}: {e}", cmd.program.to_string_lossy()))
    })?;
    let kept = Arc::new(Mutex::new(Vec::new()));
    let readers = [
        keep(child.stdout.take().expect("piped"), Arc::clone(&kept)),
        keep(child.stderr.take().expect("piped"), Arc::clone(&kept)),
    ];
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                kill_group(&mut child);
                let _ = child.wait();
                break None;
            }
            Err(_) => break None,
        }
    };
    // A child of the program may hold the pipes: wait a little, then go on
    // with what came.
    let settle = Instant::now() + Duration::from_secs(2);
    while readers.iter().any(|r| !r.is_finished()) && Instant::now() < settle {
        thread::sleep(Duration::from_millis(10));
    }
    let output =
        String::from_utf8_lossy(&kept.lock().unwrap_or_else(PoisonError::into_inner)).into_owned();
    match status {
        Some(s) if s.success() => Ok(()),
        Some(s) => Err(JudgeOutcome::RadFailed {
            exit: format!("exited with {s}"),
            output,
        }),
        None => Err(JudgeOutcome::RadTimedOut {
            after: timeout,
            output,
        }),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::Family;
    use crate::colour::tests::frame as built;
    use crate::fixtures::{FrameSpec, Movie as MovieSpec};

    /// A folder under the system's temp dir, removed when dropped: synthetic
    /// movies, built BMPs and the fake RAD's output, nothing from a disc.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Scratch {
            static N: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "guac-bink-judge-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }

        fn dir(&self, name: &str) -> PathBuf {
            let d = self.0.join(name);
            std::fs::create_dir_all(&d).unwrap();
            d
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A BMP as RAD writes them: bottom row first, B, G, R, rows padded to 4.
    fn bmp(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
        let row = (w * 3).div_ceil(4) * 4;
        let image = row * h;
        let mut b = Vec::new();
        b.extend_from_slice(b"BM");
        b.extend((54 + image as u32).to_le_bytes());
        b.extend([0; 4]);
        b.extend(54u32.to_le_bytes());
        b.extend(40u32.to_le_bytes());
        b.extend((w as i32).to_le_bytes());
        b.extend((h as i32).to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(24u16.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend((image as u32).to_le_bytes());
        b.extend([0; 16]);
        for y in (0..h).rev() {
            for px in rgb[y * w * 3..(y + 1) * w * 3].as_chunks::<3>().0 {
                b.extend([px[2], px[1], px[0]]);
            }
            b.extend(std::iter::repeat_n(0u8, row - 3 * w));
        }
        b
    }

    const W: usize = 10;
    const H: usize = 6;
    const FRAMES: u32 = 5;

    /// Frame `i` of the fake source: every sample varies, so a frame or a
    /// pixel out of place shows.
    fn planes(i: u32) -> Frame {
        let s = i as usize;
        built(
            W,
            H,
            |x, y| (x * 23 + y * 7 + s * 31) as u8,
            |x, y| (x * 41 + y * 13 + s * 5 + 60) as u8,
            |x, y| (x * 17 + y * 29 + s * 11 + 90) as u8,
        )
    }

    struct Fake {
        frames: Vec<Frame>,
        asked: Vec<u32>,
    }

    impl Fake {
        fn new() -> Fake {
            Fake {
                frames: (0..FRAMES).map(planes).collect(),
                asked: Vec::new(),
            }
        }
    }

    impl PlaneSource for Fake {
        fn frame(&mut self, i: u32) -> Result<&Frame, PlanesError> {
            self.asked.push(i);
            Ok(&self.frames[i as usize])
        }
    }

    fn movie(s: &Scratch, flags: u32) -> PathBuf {
        let mut m = MovieSpec::new(Family::Bink2, b'g', W as u32, H as u32).video_flags(flags);
        for i in 0..FRAMES {
            m = m.frame(FrameSpec::new(i == 0, vec![], vec![i as u8, 0, 0, 0]));
        }
        let p = s.0.join("a movie.bk2");
        std::fs::write(&p, m.build()).unwrap();
        p
    }

    /// RAD's frames as prepared BMPs: frame `i`'s planes through the exact
    /// arithmetic, in `dir` as `frame-NNNNN.bmp`.
    fn prepare(dir: &Path, range: Range, frames: impl IntoIterator<Item = u32>) {
        for i in frames {
            let f = planes(i);
            let mut rgb = vec![0; rad::rgb_len(&f)];
            rad::to_rgb(&f, range, &mut rgb);
            std::fs::write(dir.join(format!("frame-{i:05}.bmp")), bmp(W, H, &rgb)).unwrap();
        }
    }

    /// The fake RAD: `/bin/sh` copying the prepared frames into the folder the
    /// judge names last, and leaving a mark that it ran.
    fn fake_rad(prepared: &Path) -> RefCommand {
        RefCommand::new(
            "/bin/sh",
            [
                OsString::from("-c"),
                OsString::from("cp \"$0\"/frame-*.bmp \"$4\"/ && touch \"$0\"/../ran"),
                prepared.as_os_str().to_os_string(),
            ],
        )
    }

    fn opts(rad: RefCommand, out: &Path) -> JudgeOptions {
        JudgeOptions {
            env: no_env,
            rad: Some(rad),
            out_root: Some(out.to_path_buf()),
            timeout: Duration::from_secs(30),
        }
    }

    fn no_env(_: &str) -> Option<OsString> {
        None
    }

    fn left_behind(out: &Path) -> Vec<String> {
        std::fs::read_dir(out)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn equal_frames_are_judged_equal_and_rads_folder_goes() {
        for (flags, range) in [(0x10, Range::Full), (0, Range::Limited)] {
            let s = Scratch::new();
            let path = movie(&s, flags);
            let prep = s.dir("prep");
            prepare(&prep, range, 1..4);
            let out = s.dir("out");
            let mut fake = Fake::new();
            let r = judge(&path, 1, 3, &mut fake, &opts(fake_rad(&prep), &out));
            assert_eq!(r.outcome, JudgeOutcome::Judged, "{}", r.line("m"));
            assert_eq!(r.verdict(), Verdict::Equal);
            assert_eq!(r.range, Some(range));
            assert_eq!(fake.asked, [1, 2, 3], "each frame once, in order");
            assert_eq!(
                r.frames.iter().map(|j| j.frame).collect::<Vec<_>>(),
                [1, 2, 3]
            );
            for j in &r.frames {
                assert_eq!(j.exact.pixels, (W * H) as u64);
                assert!(j.exact.is_equal(), "{j}");
                assert!(j.player.largest <= 2, "{j}");
            }
            assert!(left_behind(&out).is_empty(), "{:?}", left_behind(&out));
            assert!(s.0.join("ran").exists());
        }
    }

    #[test]
    fn one_differing_pixel_is_named_by_frame_position_and_both_colours() {
        let s = Scratch::new();
        let path = movie(&s, 0x10);
        let prep = s.dir("prep");
        prepare(&prep, Range::Full, 0..3);
        // Frame 1, pixel (7, 4): one channel moved by 3.
        let f = prep.join("frame-00001.bmp");
        let mut b = std::fs::read(&f).unwrap();
        let row = (W * 3).div_ceil(4) * 4;
        let at = 54 + (H - 1 - 4) * row + 7 * 3;
        let before = [b[at + 2], b[at + 1], b[at]];
        b[at + 1] = b[at + 1].wrapping_add(3);
        std::fs::write(&f, b).unwrap();
        let out = s.dir("out");
        let r = judge(&path, 0, 3, &mut Fake::new(), &opts(fake_rad(&prep), &out));
        assert_eq!(r.outcome, JudgeOutcome::Judged);
        assert_eq!(r.verdict(), Verdict::Differs);
        assert!(r.frames[0].exact.is_equal() && r.frames[2].exact.is_equal());
        let d = r.frames[1].exact;
        assert_eq!((d.differing, d.largest), (1, 3));
        let m = d.first.unwrap();
        assert_eq!((m.x, m.y, m.ours), (7, 4, before));
        assert_eq!(m.rad, [before[0], before[1].wrapping_add(3), before[2]]);
        assert_eq!(r.exact_total().differing, 1);
        // The line counts the frames that equal RAD's, not the frames judged.
        let line = r.line("m");
        assert!(
            line.contains("  frames 0-2  3/3 judged, 2 equal  player: "),
            "{line}"
        );
        assert!(
            r.frames[1].to_string().starts_with(&format!(
                "frame 1: exact 1 of 60 pixels differ (1.667%), largest 3, first at (7, 4): ours \
                 ({}, {}, {}), RAD's",
                before[0], before[1], before[2]
            )),
            "{}",
            r.frames[1]
        );
        assert!(left_behind(&out).is_empty());
    }

    #[test]
    fn a_frame_rad_did_not_write_is_named() {
        let s = Scratch::new();
        let path = movie(&s, 0);
        let prep = s.dir("prep");
        prepare(&prep, Range::Limited, [2, 4]);
        let out = s.dir("out");
        let r = judge(&path, 2, 3, &mut Fake::new(), &opts(fake_rad(&prep), &out));
        assert_eq!(r.outcome, JudgeOutcome::MissingFrame { frame: 3 });
        assert_eq!(r.verdict(), Verdict::Error);
        assert_eq!(r.frames.len(), 1, "frame 2 was judged first");
        assert!(
            r.line("m").ends_with("RAD's program wrote no frame 3"),
            "{}",
            r.line("m")
        );
        assert!(left_behind(&out).is_empty());
    }

    fn only_frames_key(k: &str) -> Option<OsString> {
        (k == RAD_FRAMES_KEY).then(|| OsString::from("/bin/true"))
    }

    fn empty_keys(_: &str) -> Option<OsString> {
        Some(OsString::new())
    }

    #[test]
    fn a_missing_key_is_named_before_anything_runs() {
        let s = Scratch::new();
        let path = movie(&s, 0);
        for (env, missing) in [
            (no_env as Env, RAD_FRAMES_KEY),
            (empty_keys, RAD_FRAMES_KEY),
            (only_frames_key, RAD_OUT_KEY),
        ] {
            let o = JudgeOptions {
                env,
                ..JudgeOptions::default()
            };
            let mut fake = Fake::new();
            let r = judge(&path, 0, 1, &mut fake, &o);
            assert_eq!(r.outcome, JudgeOutcome::NoKey(missing));
            assert_eq!(r.outcome.to_string(), format!("{missing} is unset"));
            // A run stopped before its first frame: zeros, not NaN.
            assert_eq!(
                r.line("m"),
                format!(
                    "m  KB2g 10x6 limited  frames 0-0  0/1 judged, 0 equal  player: largest 0, \
                     0.00% of pixels differ, ours less RAD's R +0.00 G +0.00 B +0.00  {missing} \
                     is unset"
                )
            );
            assert!(fake.asked.is_empty(), "no planes asked for");
            assert_eq!(r.verdict(), Verdict::Error);
        }
    }

    #[test]
    fn our_side_refusing_stops_the_run_before_rad() {
        struct Refuses;
        impl PlaneSource for Refuses {
            fn frame(&mut self, _: u32) -> Result<&Frame, PlanesError> {
                Err(PlanesError::Unsupported(Error::new(
                    crate::Layer::Video2,
                    "decoder",
                    crate::Kind::Unsupported("Bink 2 revision g video, not written yet"),
                )))
            }
        }
        let s = Scratch::new();
        let path = movie(&s, 0x10);
        let prep = s.dir("prep");
        let out = s.dir("out");
        let r = judge(&path, 0, 2, &mut Refuses, &opts(fake_rad(&prep), &out));
        assert!(
            matches!(r.outcome, JudgeOutcome::Unsupported(_)),
            "{:?}",
            r.outcome
        );
        assert_eq!(r.verdict(), Verdict::Unsupported);
        assert!(!s.0.join("ran").exists(), "RAD ran");
        assert!(left_behind(&out).is_empty());
    }

    #[test]
    fn rad_failing_or_running_long_is_an_error_and_its_folder_goes() {
        let s = Scratch::new();
        let path = movie(&s, 0);
        let out = s.dir("out");
        let fails = RefCommand::new("/bin/sh", ["-c", "echo no bottle >&2; exit 3"]);
        let r = judge(&path, 0, 1, &mut Fake::new(), &opts(fails, &out));
        match &r.outcome {
            JudgeOutcome::RadFailed { exit, output } => {
                assert!(exit.contains('3'), "{exit}");
                assert_eq!(output.trim(), "no bottle");
            }
            o => panic!("{o:?}"),
        }
        assert!(r.line("m").ends_with(": no bottle"), "{}", r.line("m"));
        let mut o = opts(RefCommand::new("/bin/sh", ["-c", "sleep 30"]), &out);
        o.timeout = Duration::from_secs(1);
        let started = Instant::now();
        let r = judge(&path, 0, 1, &mut Fake::new(), &o);
        assert!(
            matches!(r.outcome, JudgeOutcome::RadTimedOut { .. }),
            "{:?}",
            r.outcome
        );
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
        let nowhere = RefCommand::new("/no/such/rad-frames.sh", Vec::<OsString>::new());
        let r = judge(&path, 0, 1, &mut Fake::new(), &opts(nowhere, &out));
        assert!(
            matches!(r.outcome, JudgeOutcome::RadWontStart(_)),
            "{:?}",
            r.outcome
        );
        assert!(left_behind(&out).is_empty(), "{:?}", left_behind(&out));
    }

    #[test]
    fn rad_is_told_the_file_the_run_and_an_empty_folder_of_its_own() {
        let s = Scratch::new();
        let path = movie(&s, 0);
        let out = s.dir("out");
        let log = s.0.join("args");
        // Writes its four arguments and whether the folder was empty, then
        // fails so the judge stops there.
        let rad = RefCommand::new(
            "/bin/sh",
            [
                OsString::from("-c"),
                OsString::from(
                    "printf '%s|%s|%s|%s|%s' \"$1\" \"$2\" \"$3\" \"$(basename \"$4\")\" \"$(ls \
                     -A \"$4\")\" > \"$0\"; exit 1",
                ),
                log.as_os_str().to_os_string(),
            ],
        );
        let r = judge(&path, 1, 3, &mut Fake::new(), &opts(rad, &out));
        assert!(matches!(r.outcome, JudgeOutcome::RadFailed { .. }));
        let args = std::fs::read_to_string(&log).unwrap();
        let parts: Vec<&str> = args.split('|').collect();
        assert_eq!(parts[0], path.to_str().unwrap());
        assert_eq!(&parts[1..3], ["1", "3"]);
        assert!(parts[3].starts_with("judge-"), "{}", parts[3]);
        assert_eq!(parts[4], "", "the folder was empty");
    }

    #[test]
    fn an_output_folder_inside_a_git_tree_is_refused() {
        // A checkout's `.git` is a folder and a linked worktree's (every lane
        // under guac-lanes) a file naming the gitdir; either above the output
        // root, or in the root itself.
        for (kind, in_root) in [("folder", false), ("file", false), ("folder", true)] {
            let s = Scratch::new();
            let path = movie(&s, 0);
            let out = s.dir("out");
            let tree = if in_root { out.clone() } else { s.0.clone() };
            if kind == "file" {
                std::fs::write(tree.join(".git"), "gitdir: /elsewhere/.git/worktrees/x\n").unwrap();
            } else {
                std::fs::create_dir_all(tree.join(".git")).unwrap();
            }
            let prep = s.dir("prep");
            let r = judge(&path, 0, 1, &mut Fake::new(), &opts(fake_rad(&prep), &out));
            match &r.outcome {
                JudgeOutcome::OutInsideGit { repo, .. } => {
                    assert_eq!(repo, &std::fs::canonicalize(&tree).unwrap(), "a {kind}");
                }
                o => panic!(".git a {kind}, in the root {in_root}: {o:?}"),
            }
            assert!(!s.0.join("ran").exists(), "RAD ran: .git a {kind}");
        }
    }

    #[test]
    fn frames_outside_the_movie_are_refused() {
        let s = Scratch::new();
        let path = movie(&s, 0);
        let out = s.dir("out");
        let prep = s.dir("prep");
        // Each with the last frame its message names: a count of 0 reads as
        // one frame, and the sum can't overflow.
        for (first, count, last) in [
            (3, 3, "5"),
            (0, 0, "0"),
            (5, 1, "5"),
            (u32::MAX, 2, "4294967296"),
        ] {
            let r = judge(
                &path,
                first,
                count,
                &mut Fake::new(),
                &opts(fake_rad(&prep), &out),
            );
            assert_eq!(
                r.outcome,
                JudgeOutcome::NotInMovie {
                    first,
                    count,
                    frames: FRAMES
                }
            );
            assert_eq!(
                r.outcome.to_string(),
                format!("frames {first} to {last} asked for, the movie has 5")
            );
        }
        // Frames 3 and 4 end at the last: taken, and RAD (given 4 alone) is
        // then asked for 3.
        prepare(&prep, Range::Limited, [4]);
        let r = judge(&path, 3, 2, &mut Fake::new(), &opts(fake_rad(&prep), &out));
        assert_eq!(r.outcome, JudgeOutcome::MissingFrame { frame: 3 });
    }

    #[test]
    fn a_frame_of_another_size_is_a_shape_error() {
        let s = Scratch::new();
        let path = movie(&s, 0x10);
        let prep = s.dir("prep");
        std::fs::write(
            prep.join("frame-00000.bmp"),
            bmp(W, H - 1, &[0; W * (H - 1) * 3]),
        )
        .unwrap();
        let out = s.dir("out");
        let r = judge(&path, 0, 1, &mut Fake::new(), &opts(fake_rad(&prep), &out));
        assert_eq!(
            r.outcome,
            JudgeOutcome::Shape {
                frame: 0,
                what: "RAD's frame is",
                size: (W, H - 1),
                header: (W, H)
            }
        );
        struct Small(Frame);
        impl PlaneSource for Small {
            fn frame(&mut self, _: u32) -> Result<&Frame, PlanesError> {
                Ok(&self.0)
            }
        }
        let mut small = Small(built(W, H - 2, |_, _| 0, |_, _| 0, |_, _| 0));
        let r = judge(&path, 0, 1, &mut small, &opts(fake_rad(&prep), &out));
        assert_eq!(
            r.outcome,
            JudgeOutcome::Shape {
                frame: 0,
                what: "our planes are",
                size: (W, H - 2),
                header: (W, H)
            }
        );
        // A chroma plane of another size, U or V alone: a Shape outcome, never
        // the conversions' panic.
        for u_wrong in [true, false] {
            let (good, bad) = (Plane::new(W / 2, H / 2), Plane::new(W / 2 + 1, H / 2));
            let (u, v) = if u_wrong { (bad, good) } else { (good, bad) };
            let r = judge(
                &path,
                0,
                1,
                &mut Small(Frame::new(Plane::new(W, H), u, v)),
                &opts(fake_rad(&prep), &out),
            );
            assert!(
                matches!(
                    r.outcome,
                    JudgeOutcome::Shape {
                        what: "our planes are",
                        ..
                    }
                ),
                "U wrong {u_wrong}: {:?}",
                r.outcome
            );
        }
        let odd_chroma = Frame::new(
            Plane::new(W, H),
            Plane::new(W / 2, H / 2 + 1),
            Plane::new(W / 2, H / 2),
        );
        let r = judge(
            &path,
            0,
            1,
            &mut Small(odd_chroma),
            &opts(fake_rad(&prep), &out),
        );
        assert!(matches!(
            r.outcome,
            JudgeOutcome::Shape {
                what: "our planes are",
                ..
            }
        ));
    }

    #[test]
    fn the_reference_decoders_planes_feed_the_judge() {
        // The reference as /bin/cat of packed 4:2:0 frames 0 to 4: the judge
        // asks for 2 and 3, so frames 0 and 1 are read and dropped.
        let s = Scratch::new();
        let path = movie(&s, 0x10);
        let mut packed = Vec::new();
        let mut one = Vec::new();
        for i in 0..FRAMES {
            planes(i).write_i420(&mut one);
            packed.extend_from_slice(&one);
        }
        let yuv = s.0.join("ref frames.yuv");
        std::fs::write(&yuv, &packed).unwrap();
        let prep = s.dir("prep");
        prepare(&prep, Range::Full, 2..4);
        let out = s.dir("out");
        let mut source = ReferencePlanes::with_command(&path, RefCommand::new("/bin/cat", [&yuv]));
        let r = judge(&path, 2, 2, &mut source, &opts(fake_rad(&prep), &out));
        assert_eq!(r.verdict(), Verdict::Equal, "{}", r.line("m"));
        assert_eq!(r.frames.len(), 2);
        // Backwards is refused, and a reference that runs out names its frame.
        assert!(matches!(source.frame(1), Err(PlanesError::Failed(w)) if w.contains("forward")));
        let mut short = ReferencePlanes::with_command(&path, RefCommand::new("/bin/cat", [&yuv]))
            .stall(Duration::from_secs(5));
        assert!(
            matches!(short.frame(FRAMES), Err(PlanesError::Failed(w)) if w == "the reference ended 0 bytes into frame 5")
        );
        // Ending inside a frame is named with its byte count: the buffer would
        // hold the new bytes and the last frame's tail, never to be judged.
        let len = planes(0).i420_len();
        for cut in [len / 2, len - 1] {
            let mut part = packed[..len].to_vec();
            part.extend_from_slice(&packed[len..len + cut]);
            let cut_file = s.0.join(format!("cut {cut}.yuv"));
            std::fs::write(&cut_file, &part).unwrap();
            let mut cut_ref =
                ReferencePlanes::with_command(&path, RefCommand::new("/bin/cat", [&cut_file]))
                    .stall(Duration::from_secs(5));
            assert!(cut_ref.frame(0).is_ok(), "{cut}");
            match cut_ref.frame(1) {
                Err(PlanesError::Failed(w)) => {
                    assert_eq!(w, format!("the reference ended {cut} bytes into frame 1"));
                }
                Err(e) => panic!("{cut}: {e}"),
                Ok(_) => panic!("{cut}: frame 1 taken from {cut} of its {len} bytes"),
            }
        }
        // Without a command it takes GUAC_BINK2_REF, and says so when unset.
        let mut unset = ReferencePlanes::new(&path, no_env);
        assert!(
            matches!(unset.frame(0), Err(PlanesError::Failed(w)) if w.starts_with("GUAC_BINK2_REF is unset"))
        );
    }

    #[test]
    fn our_decoders_planes_feed_the_judge() {
        // A fake decoder whose packet [seed, ..] makes `planes(seed)`.
        struct Seeded(Frame);
        impl VideoDecoder for Seeded {
            fn decode(&mut self, packet: &[u8], _: bool) -> Result<&Frame, Error> {
                self.0 = planes(u32::from(packet[0]));
                Ok(&self.0)
            }
        }
        fn open_seeded(_: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
            Ok(Box::new(Seeded(planes(0))))
        }
        let s = Scratch::new();
        let path = movie(&s, 0);
        let prep = s.dir("prep");
        prepare(&prep, Range::Limited, 3..5);
        let out = s.dir("out");
        let mut ours = OurPlanes::with_decoder(&path, open_seeded);
        let r = judge(&path, 3, 2, &mut ours, &opts(fake_rad(&prep), &out));
        assert_eq!(r.verdict(), Verdict::Equal, "{}", r.line("m"));
        // A decoder that refuses by name is unsupported, any other refusal a
        // failure.
        fn refuses(_: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
            Err(Error::new(
                crate::Layer::Video2,
                "decoder",
                crate::Kind::Unsupported("not written yet"),
            ))
        }
        fn breaks(_: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
            Err(Error::new(
                crate::Layer::Video2,
                "x",
                crate::Kind::Truncated,
            ))
        }
        assert!(matches!(
            OurPlanes::with_decoder(&path, refuses).frame(0),
            Err(PlanesError::Unsupported(_))
        ));
        assert!(matches!(
            OurPlanes::with_decoder(&path, breaks).frame(0),
            Err(PlanesError::Failed(w)) if w.starts_with("our decoder would not open")
        ));
    }

    #[test]
    fn our_decoder_is_handed_each_frames_index_keyframe_bit() {
        // Keyframes 0 and 3 of 5, each packet [seed, its keyframe bit, 0, 0].
        // The decoder refuses a packet whose bit isn't the one it is handed,
        // so a run through frames 0 to 4 covers both keyframes and the inter
        // frames between and after them.
        struct Checks(Frame);
        impl VideoDecoder for Checks {
            fn decode(&mut self, packet: &[u8], keyframe: bool) -> Result<&Frame, Error> {
                if packet[1] != u8::from(keyframe) {
                    return Err(Error::new(
                        crate::Layer::Video2,
                        "keyframe",
                        crate::Kind::Inconsistent("the index's keyframe bit"),
                    ));
                }
                self.0 = planes(u32::from(packet[0]));
                Ok(&self.0)
            }
        }
        fn open_checks(_: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
            Ok(Box::new(Checks(planes(0))))
        }
        let s = Scratch::new();
        let mut m = MovieSpec::new(Family::Bink2, b'g', W as u32, H as u32);
        for i in 0..FRAMES {
            let key = i == 0 || i == 3;
            m = m.frame(FrameSpec::new(
                key,
                vec![],
                vec![i as u8, u8::from(key), 0, 0],
            ));
        }
        let path = s.0.join("keyed.bk2");
        std::fs::write(&path, m.build()).unwrap();
        let prep = s.dir("prep");
        prepare(&prep, Range::Limited, 3..5);
        let out = s.dir("out");
        let mut ours = OurPlanes::with_decoder(&path, open_checks);
        let r = judge(&path, 3, 2, &mut ours, &opts(fake_rad(&prep), &out));
        assert_eq!(r.verdict(), Verdict::Equal, "{}", r.line("m"));
    }

    #[test]
    fn a_movie_refused_by_name_is_unsupported_to_either_source() {
        // The container refuses both before any decoder or reference starts.
        fn never(_: &Header) -> Result<Box<dyn VideoDecoder>, Error> {
            unreachable!("the movie is refused before a decoder opens")
        }
        let s = Scratch::new();
        for magic in [b"SMUS", b"KB2z"] {
            let mut bytes = vec![0u8; 128];
            bytes[..4].copy_from_slice(magic);
            let name = String::from_utf8_lossy(magic).into_owned();
            let path = s.0.join(&name);
            std::fs::write(&path, bytes).unwrap();
            let ours = OurPlanes::with_decoder(&path, never).frame(0).err();
            assert!(
                matches!(ours, Some(PlanesError::Unsupported(_))),
                "{name}, ours: {ours:?}"
            );
            let never_runs = RefCommand::new("/bin/true", Vec::<OsString>::new());
            let theirs = ReferencePlanes::with_command(&path, never_runs)
                .frame(0)
                .err();
            assert!(
                matches!(theirs, Some(PlanesError::Unsupported(_))),
                "{name}, the reference: {theirs:?}"
            );
        }
    }

    #[test]
    fn the_player_distance_is_the_players_conversion_against_rads_frame() {
        // The built frames tell the two conversions apart (the player differs
        // from the exact arithmetic on most pixels), so a judge measuring the
        // player with the exact conversion, or totalling or printing the
        // exact counts as the player's, shows.
        for (flags, range) in [(0x10, Range::Full), (0, Range::Limited)] {
            let s = Scratch::new();
            let path = movie(&s, flags);
            let prep = s.dir("prep");
            prepare(&prep, range, 0..3);
            let out = s.dir("out");
            let r = judge(&path, 0, 3, &mut Fake::new(), &opts(fake_rad(&prep), &out));
            assert_eq!(r.verdict(), Verdict::Equal, "{}", r.line("m"));
            let mut total = PixelDiff::default();
            for j in &r.frames {
                let f = planes(j.frame);
                let mut theirs = vec![0; rad::rgb_len(&f)];
                rad::to_rgb(&f, range, &mut theirs);
                let mut player = vec![0; colour::rgba_len(&f)];
                colour::to_rgba(&f, range, &mut player);
                let want = compare_rgb(&player, 4, &theirs, W);
                assert!(want.differing > 0, "{range:?} frame {}", j.frame);
                assert_eq!(j.player, want, "{range:?} frame {}", j.frame);
                let shown = format!(
                    "; player {} of {} pixels differ",
                    want.differing, want.pixels
                );
                assert!(j.to_string().contains(&shown), "{j}");
                total.add(&want);
            }
            let t = r.player_total();
            assert_eq!(
                (t.pixels, t.differing, t.largest, t.signed),
                (total.pixels, total.differing, total.largest, total.signed)
            );
        }
    }

    #[test]
    fn rads_output_is_kept_to_its_bound() {
        // 100,000 bytes on stderr, then a failure: the report keeps the first
        // OUTPUT_KEPT. The pipe holds 64 KiB, so the reader has taken more than
        // the bound before the program can exit.
        let s = Scratch::new();
        let path = movie(&s, 0);
        let out = s.dir("out");
        let chatty = RefCommand::new(
            "/bin/sh",
            ["-c", "head -c 100000 /dev/zero | tr '\\0' x >&2; exit 3"],
        );
        let r = judge(&path, 0, 1, &mut Fake::new(), &opts(chatty, &out));
        match &r.outcome {
            JudgeOutcome::RadFailed { output, .. } => {
                assert_eq!(output.len(), OUTPUT_KEPT, "kept {}", output.len());
            }
            o => panic!("{o:?}"),
        }
        assert!(left_behind(&out).is_empty());
    }

    #[test]
    fn a_timeout_stops_what_rad_started() {
        // rad-frames.sh is a wrapper (RAD runs under wine): a program that
        // leaves a child and waits on it. Stopping the program alone would
        // leave the child running; its group goes.
        let s = Scratch::new();
        let path = movie(&s, 0);
        let out = s.dir("out");
        let pid_file = s.0.join("pid");
        let rad = RefCommand::new(
            "/bin/sh",
            [
                OsString::from("-c"),
                OsString::from("sleep 30 & echo $! > \"$0\"; wait"),
                pid_file.as_os_str().to_os_string(),
            ],
        );
        let mut o = opts(rad, &out);
        o.timeout = Duration::from_secs(1);
        let r = judge(&path, 0, 1, &mut Fake::new(), &o);
        assert!(
            matches!(r.outcome, JudgeOutcome::RadTimedOut { .. }),
            "{:?}",
            r.outcome
        );
        let pid = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .to_string();
        let alive = || {
            Command::new("/bin/kill")
                .args(["-0", &pid])
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        };
        // Killed is not yet reaped: give its new parent a moment.
        let t = Instant::now();
        while alive() && t.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(20));
        }
        let outlived = alive();
        let _ = Command::new("/bin/kill").args(["-KILL", &pid]).status();
        assert!(!outlived, "RAD's child {pid} outlived the timeout");
        assert!(left_behind(&out).is_empty());
    }

    #[test]
    fn a_folder_left_by_a_killed_run_is_passed_over() {
        let s = Scratch::new();
        let root = s.dir("out");
        let name = |n: u32| root.join(format!("judge-{}-{n}", std::process::id()));
        for n in 0..2 {
            std::fs::create_dir(name(n)).unwrap();
        }
        let mut n = 0;
        let dir = make_out_dir_with(&root, || {
            n += 1;
            n - 1
        })
        .unwrap();
        assert_eq!(dir.0, name(2));
        assert!(dir.0.is_dir());
        drop(dir);
        assert!(!name(2).exists(), "removed when dropped");
        assert!(name(0).is_dir() && name(1).is_dir(), "the others are left");
        // Any other failure is the answer, not a reason to try the next name.
        assert!(make_out_dir_with(&s.0.join("nowhere"), || 0).is_err());
    }

    #[test]
    fn compare_rgb_counts_pixels_takes_the_largest_channel_and_ignores_alpha() {
        let theirs = [10, 20, 30, 40, 50, 60, 70, 80, 90, 1, 2, 3];
        let ours = [10, 20, 30, 0, 40, 50, 61, 9, 70, 75, 90, 9, 1, 2, 3, 7];
        let d = compare_rgb(&ours, 4, &theirs, 2);
        assert_eq!((d.pixels, d.differing, d.largest), (4, 2, 5));
        // Ours less theirs: B +1 on pixel 1, G -5 on pixel 2.
        assert_eq!(d.signed, [0, -5, 1]);
        assert_eq!(d.mean_signed(), [0.0, -1.25, 0.25]);
        assert_eq!(bias(&d), "ours less RAD's R +0.00 G -1.25 B +0.25");
        // A later frame with a smaller largest difference keeps the larger.
        let mut two = d;
        two.add(&PixelDiff { largest: 1, ..d });
        assert_eq!(
            (two.pixels, two.differing, two.largest, two.signed),
            (8, 4, 5, [0, -10, 2])
        );
        assert_eq!(
            d.first,
            Some(PixelMismatch {
                x: 1,
                y: 0,
                ours: [40, 50, 61],
                rad: [40, 50, 60]
            })
        );
        assert_eq!(d.share(), 0.5);
        // No pixels: zeros, not NaN.
        assert_eq!(PixelDiff::default().share(), 0.0);
        assert_eq!(PixelDiff::default().mean_signed(), [0.0; 3]);
        let same = compare_rgb(&theirs, 3, &theirs, 2);
        assert!(same.is_equal() && same.first.is_none());
        assert_eq!(same.to_string(), "equal");
        // The second differing pixel of a 2-wide picture is on row 1.
        let mut later = theirs;
        later[9] = 0;
        let d = compare_rgb(&theirs, 3, &later, 2);
        assert_eq!(d.first.map(|m| (m.x, m.y)), Some((1, 1)));
    }

    #[test]
    #[should_panic(expected = "pixel counts differ")]
    fn compare_rgb_refuses_unequal_pixel_counts() {
        compare_rgb(&[0; 8], 4, &[0; 3], 1);
    }

    fn rgb_of(w: usize, h: usize) -> Vec<u8> {
        (0..w * h * 3).map(|i| (i * 7 + 3) as u8).collect()
    }

    #[test]
    fn a_bmp_is_read_bottom_up_with_its_row_padding() {
        // Width 3: 9 bytes of a row, padded to 12.
        let rgb = rgb_of(3, 2);
        let b = bmp(3, 2, &rgb);
        assert_eq!(b.len(), 54 + 24);
        let got = read_bmp24(&b).unwrap();
        assert_eq!((got.width, got.height), (3, 2));
        assert_eq!(got.rgb, rgb);
        // Widths that pad by 1, 2 and 3 bytes, and none.
        for w in [1, 2, 3, 4, 5] {
            let rgb = rgb_of(w, 3);
            assert_eq!(read_bmp24(&bmp(w, 3, &rgb)).unwrap().rgb, rgb, "width {w}");
        }
        // A negative height is top-down.
        let mut td = bmp(2, 2, &rgb_of(2, 2));
        td[22..26].copy_from_slice(&(-2i32).to_le_bytes());
        let got = read_bmp24(&td).unwrap().rgb;
        let want = rgb_of(2, 2);
        assert_eq!(&got[..6], &want[6..], "row 0 stored first is the top");
        assert_eq!(&got[6..], &want[..6]);
        // An info header past 40 bytes, the pixels after it.
        let base = bmp(2, 1, &rgb_of(2, 1));
        let mut long = base[..54].to_vec();
        long.extend([0; 68]);
        long.extend(&base[54..]);
        let n = long.len() as u32;
        long[2..6].copy_from_slice(&n.to_le_bytes());
        long[10..14].copy_from_slice(&122u32.to_le_bytes());
        long[14..18].copy_from_slice(&108u32.to_le_bytes());
        assert_eq!(read_bmp24(&long).unwrap().rgb, rgb_of(2, 1));
    }

    #[test]
    fn a_bmp_that_isnt_what_it_says_is_refused() {
        let good = bmp(3, 2, &rgb_of(3, 2));
        let with = |at: usize, bytes: &[u8]| {
            let mut b = good.clone();
            b[at..at + bytes.len()].copy_from_slice(bytes);
            b
        };
        let field = |b: &[u8], has: &str| match read_bmp24(b) {
            Err(BmpError::Field(w)) => assert!(w.contains(has), "{w}"),
            r => panic!("{has}: {r:?}"),
        };
        field(b"PNG", "\"BM\"");
        field(&with(0, b"BN"), "\"BM\"");
        // Truncated: under the headers, and inside the pixels (the size field
        // made to agree, so only the rows overrun).
        assert_eq!(
            read_bmp24(&good[..40]),
            Err(BmpError::Truncated { need: 54, have: 40 })
        );
        let mut cut = good[..good.len() - 1].to_vec();
        let n = cut.len() as u32;
        cut[2..6].copy_from_slice(&n.to_le_bytes());
        cut[34..38].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            read_bmp24(&cut),
            Err(BmpError::Truncated { need: 78, have: 77 })
        );
        // A size field that disagrees with the file, an image size that
        // disagrees with the rows.
        field(&with(2, &79u32.to_le_bytes()), "file size field is 79");
        let mut longer = good.clone();
        longer.push(0);
        field(&longer, "file size field is 78, the file 79");
        field(
            &with(34, &18u32.to_le_bytes()),
            "image size field is 18, the rows 24",
        );
        field(
            &with(34, &30u32.to_le_bytes()),
            "image size field is 30, the rows 24",
        );
        // Bit depth, compression, planes, sizes.
        field(&with(28, &32u16.to_le_bytes()), "32 bits a pixel");
        field(&with(28, &8u16.to_le_bytes()), "8 bits a pixel");
        field(&with(30, &1u32.to_le_bytes()), "compression 1");
        field(&with(26, &2u16.to_le_bytes()), "2 planes");
        field(&with(18, &0i32.to_le_bytes()), "a 0 by 2 picture");
        field(&with(18, &(-3i32).to_le_bytes()), "a -3 by 2 picture");
        field(&with(22, &0i32.to_le_bytes()), "a 3 by 0 picture");
        field(&with(14, &12u32.to_le_bytes()), "info header of 12 bytes");
        field(&with(10, &50u32.to_le_bytes()), "pixels at 50");
        // Rows declared past the file: a height of 3 with the image size field
        // left at 0.
        let mut tall = with(22, &3i32.to_le_bytes());
        tall[34..38].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            read_bmp24(&tall),
            Err(BmpError::Truncated { need: 90, have: 78 })
        );
        // A huge width can't overflow its way past the length check.
        let mut wide = with(18, &i32::MAX.to_le_bytes());
        wide[34..38].copy_from_slice(&0u32.to_le_bytes());
        assert!(matches!(read_bmp24(&wide), Err(BmpError::Truncated { .. })));
    }

    #[test]
    fn a_report_line_names_the_movie_run_and_distance() {
        let s = Scratch::new();
        let path = movie(&s, 0x10);
        let prep = s.dir("prep");
        prepare(&prep, Range::Full, 0..2);
        let out = s.dir("out");
        let r = judge(&path, 0, 2, &mut Fake::new(), &opts(fake_rad(&prep), &out));
        let line = r.line("a movie.bk2");
        assert!(
            line.starts_with(
                "a movie.bk2  KB2g 10x6 full  frames 0-1  2/2 judged, 2 equal  player: largest "
            ),
            "{line}"
        );
        assert!(!line.contains("judged  judged"), "{line}");
        let t = r.player_total();
        assert_eq!(t.pixels, 120);
        assert_eq!(
            r.exact_total(),
            PixelDiff {
                pixels: 120,
                ..PixelDiff::default()
            }
        );
    }
}
