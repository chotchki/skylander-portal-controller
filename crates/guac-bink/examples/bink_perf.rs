//! The perf pass's tool (openspec AW.170, AW.172, AW.260 to AW.262): what a
//! build decodes and how fast, on whole files read in place, so two builds
//! (another commit, another target, x86-64 under Rosetta 2) compare on every
//! plane and sample without anything decoded being written. Run by hand:
//!
//! ```text
//! cargo build -p guac-bink --features harness --profile disc --example bink_perf
//! bink_perf hash [--rgba] <file>...
//! bink_perf time video <file>...
//! bink_perf time audio <file>...
//! bink_perf time colour <file> <frames>
//! ```
//!
//! - `hash`: 64-bit FNV-1a, one line each: every plane's visible rows over
//!   every frame (Y, U and V a stream each) and the three planes' whole
//!   buffers (padding included, which later frames predict from); with
//!   `--rgba` the player's RGBA of every frame in both ranges too (two thirds
//!   of the hashing); every sample's bits of every audio track, a line a
//!   track. Two builds equal on every line decoded the same bits.
//! - `time video`: milliseconds a frame by AW.20's method
//!   (`tests/common/mod.rs`, the speed tests' own).
//! - `time audio`: every packet of every track in file order, each track on
//!   its own fresh decoder, by the same method a packet, with the whole
//!   file's time and how many times real time that is.
//! - `time colour`: the player's conversion of the first `frames` frames (0
//!   for all) by the same method, a range at a time.
//!
//! Every timing is one thread and prints the 1-minute load beside it.

#[path = "../tests/common/mod.rs"]
mod common;

use std::hint::black_box;
use std::process::ExitCode;

use guac_bink::colour::{Range, rgba_len, to_rgba};
use guac_bink::{AudioDecoder, AudioPacket, Frame, Header, audio, video};

const USAGE: &str = "usage: bink_perf hash [--rgba] <file>...\n       bink_perf time <video|audio> <file>...\n       bink_perf time colour <file> <frames>";

/// The checker's hash (check-merge-4's `planehash` and the audit's tools use
/// the same), so a line here compares with theirs.
struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn add(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }
}

fn read(path: &str) -> (Header, Vec<u8>) {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let header = Header::read(&bytes, bytes.len() as u64).expect("header");
    (header, bytes)
}

/// Every frame's video packet and keyframe bit, and every track's packets in
/// file order as (track position, bytes).
type Packets = (Vec<(Vec<u8>, bool)>, Vec<(usize, Vec<u8>)>);

fn packets(header: &Header, bytes: &[u8]) -> Packets {
    let (mut video, mut sound) = (Vec::new(), Vec::new());
    for f in header.frames() {
        let f = f.expect("frame");
        let parts = header
            .split_frame(
                f.index,
                &bytes[f.range.start as usize..f.range.end as usize],
            )
            .expect("split");
        video.push((parts.video().to_vec(), f.keyframe));
        for k in 0..header.tracks().len() {
            if let Some(p) = parts.audio(k) {
                sound.push((k, p.bytes().to_vec()));
            }
        }
    }
    (video, sound)
}

fn hash(path: &str, with_rgba: bool) {
    let (header, bytes) = read(path);
    let (video, sound) = packets(&header, &bytes);
    drop(bytes);
    let mut planes = [Fnv::new(), Fnv::new(), Fnv::new()];
    let mut buffers = Fnv::new();
    let mut rgba = [Fnv::new(), Fnv::new()];
    let mut out = Vec::new();
    let mut d = video::open(&header).expect("open video");
    for (p, k) in &video {
        let f: &Frame = d.decode(p, *k).expect("decode");
        for (h, plane) in planes.iter_mut().zip(f.planes()) {
            for y in 0..plane.height() {
                h.add(plane.row(y));
            }
            buffers.add(plane.data());
        }
        if with_rgba {
            out.resize(rgba_len(f), 0);
            for (h, range) in rgba.iter_mut().zip([Range::Limited, Range::Full]) {
                to_rgba(f, range, &mut out);
                h.add(&out);
            }
        }
    }
    let rgba = if with_rgba {
        format!(" rgba limited {:016x} full {:016x}", rgba[0].0, rgba[1].0)
    } else {
        String::new()
    };
    println!(
        "{path}: {}x{} {} frames: Y {:016x} U {:016x} V {:016x} buffers {:016x}{rgba}",
        header.width(),
        header.height(),
        video.len(),
        planes[0].0,
        planes[1].0,
        planes[2].0,
        buffers.0,
    );
    let tracks = header.tracks();
    let mut decoders: Vec<Box<dyn AudioDecoder>> = (0..tracks.len())
        .map(|k| audio::open(&header, k).expect("open audio"))
        .collect();
    let mut sums: Vec<(Fnv, u64)> = (0..tracks.len()).map(|_| (Fnv::new(), 0)).collect();
    let mut samples = Vec::new();
    for (k, p) in &sound {
        samples.clear();
        decoders[*k]
            .decode(&AudioPacket::new(p).expect("packet"), &mut samples)
            .expect("decode audio");
        for s in &samples {
            sums[*k].0.add(&s.to_bits().to_le_bytes());
        }
        sums[*k].1 += samples.len() as u64;
    }
    for (k, (h, n)) in sums.iter().enumerate() {
        println!(
            "{path}: track {k} id {} {n} samples {:016x}",
            tracks[k].id(),
            h.0
        );
    }
}

fn time_video(path: &str) {
    let (header, bytes) = read(path);
    let (video, _) = packets(&header, &bytes);
    drop(bytes);
    let speed = common::milliseconds_a_frame(
        &video,
        || video::open(&header).expect("open video"),
        |d, p, k| {
            black_box(d.decode(p, k).expect("decode"));
        },
    );
    println!(
        "video {path}: {}x{}, {speed}",
        header.width(),
        header.height()
    );
}

fn time_audio(path: &str) {
    let (header, bytes) = read(path);
    let (_, sound) = packets(&header, &bytes);
    drop(bytes);
    let tracks = header.tracks();
    let seconds: f64 = sound
        .iter()
        .map(|(k, p)| {
            let t = &tracks[*k];
            let n = AudioPacket::new(p)
                .expect("packet")
                .samples_per_channel(t.channels());
            f64::from(n) / f64::from(t.sample_rate())
        })
        .sum();
    let mut samples = Vec::with_capacity(1 << 16);
    let speed = common::milliseconds_an_item(
        &sound,
        || {
            (0..tracks.len())
                .map(|k| audio::open(&header, k).expect("open audio"))
                .collect::<Vec<_>>()
        },
        |d, (k, p)| {
            samples.clear();
            d[*k]
                .decode(&AudioPacket::new(p).expect("packet"), &mut samples)
                .expect("decode audio");
            black_box(&samples);
        },
    );
    let whole = speed.mean * speed.frames as f64 / 1e3;
    println!(
        "audio {path}: {} tracks, {:.1} s of sound, {whole:.4} s a pass ({:.0} times real time); \
         a packet: {speed}",
        tracks.len(),
        seconds,
        seconds / whole
    );
}

fn time_colour(path: &str, frames: usize) {
    let (header, bytes) = read(path);
    let (video, _) = packets(&header, &bytes);
    drop(bytes);
    let mut d = video::open(&header).expect("open video");
    let take = if frames == 0 { video.len() } else { frames };
    let pictures: Vec<Frame> = video
        .iter()
        .take(take)
        .map(|(p, k)| d.decode(p, *k).expect("decode").clone())
        .collect();
    for range in [Range::Limited, Range::Full] {
        let speed = common::milliseconds_an_item(
            &pictures,
            || vec![0u8; rgba_len(&pictures[0])],
            |out, f| {
                to_rgba(black_box(f), range, out);
                black_box(&*out);
            },
        );
        println!(
            "colour {path} {range:?}: {}x{}, {speed}",
            header.width(),
            header.height()
        );
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["hash", "--rgba", files @ ..] if !files.is_empty() => {
            files.iter().for_each(|f| hash(f, true))
        }
        ["hash", files @ ..] if !files.is_empty() => files.iter().for_each(|f| hash(f, false)),
        ["time", "video", files @ ..] if !files.is_empty() => {
            files.iter().for_each(|f| time_video(f))
        }
        ["time", "audio", files @ ..] if !files.is_empty() => {
            files.iter().for_each(|f| time_audio(f))
        }
        ["time", "colour", file, frames] => match frames.parse() {
            Ok(n) => time_colour(file, n),
            Err(_) => {
                eprintln!("{USAGE}");
                return ExitCode::from(64);
            }
        },
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(64);
        }
    }
    ExitCode::SUCCESS
}
