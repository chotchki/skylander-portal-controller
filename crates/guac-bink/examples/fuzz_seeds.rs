//! Writes a seed corpus for every target in `crates/guac-bink/fuzz/`, built
//! by the crate's own writers, so the fuzzer starts past each layer's magic
//! and syntax instead of hunting for them:
//!
//! `cargo run -p guac-bink --features test-fixtures --example fuzz_seeds`
//!
//! Output lands in `crates/guac-bink/fuzz/corpus/<target>/` (gitignored), or
//! under the directory given as the first argument, replacing the `seed-*`
//! files an earlier run left there. Every movie seed starts with a Bink
//! magic, so none may ever be tracked (the game-magic guard). Each seed is
//! read back through its target's layout and decoded through the public API
//! once, and the counts are printed (refusals among them, and those after an
//! accepted packet, the ones that could leave a trace on what follows), so a
//! seed that stopped reaching its decoder or its refusal checks shows here.

use std::path::{Path, PathBuf};

use guac_bink::audio_dct::TrackParams;
use guac_bink::audio_dct::writer::{self as aw, HeadValue};
use guac_bink::fixtures::{self, AudioSpec, FrameSpec, Movie, TrackSpec};
use guac_bink::video1::writer::{self as v1, Block, Dct, Picture, PlaneSpec, Residue};
use guac_bink::video2::revf::writer as v2f;
use guac_bink::video2::writer as v2;
use guac_bink::{AudioPacket, Family, Header, audio, video};

#[path = "../fuzz/common/input.rs"]
mod input;

fn family(magic: [u8; 4]) -> Family {
    if magic[..3] == *b"BIK" {
        Family::Bink1
    } else {
        Family::Bink2
    }
}

/// A track's parameters with room for `blocks` whole blocks a packet.
fn params(magic: [u8; 4], rate: u32, flags: u16, blocks: u64) -> TrackParams {
    let probe = TrackParams::new(family(magic), magic[3], rate, flags, 1).unwrap();
    let largest = (blocks * probe.block_bytes()) as u32;
    TrackParams::new(family(magic), magic[3], rate, flags, largest).unwrap()
}

/// A block of a few coefficients in every channel.
fn tone(p: &TrackParams, salt: i32) -> aw::Block {
    let head = [
        HeadValue::new(12, 0x40_0000, salt < 0),
        HeadValue::new(3, 0x12_3456, false),
    ];
    let coeffs = [
        (5, 3 * salt.signum()),
        (17 + salt.unsigned_abs() as usize, -2),
    ];
    aw::Block::new(
        (0..p.channels())
            .map(|_| aw::channel(p, head, 40, &coeffs, 3))
            .collect(),
    )
}

/// Four packets of a track: two blocks, one, a reset then one, and a last
/// one stating less than its block (a track's short end, audio.md section 1).
fn track_packets(p: &TrackParams) -> Vec<(u8, Vec<u8>)> {
    let short = aw::decoded_for(p, 1) - 2 * 7 * p.channels() as u32;
    vec![
        (
            0,
            aw::packet(aw::decoded_for(p, 2), &[aw::silent_block(p), tone(p, 1)]),
        ),
        (0, aw::packet(aw::decoded_for(p, 1), &[tone(p, -2)])),
        (1, aw::packet(aw::decoded_for(p, 1), &[aw::silent_block(p)])),
        (0, aw::packet(short, &[tone(p, 3)])),
    ]
}

/// A stream's video packets with their keyframe bits.
type Stream = Vec<(Vec<u8>, bool)>;

/// Bink 1 streams of a keyframe (raw, intra, pattern and fill blocks) and two
/// inter frames (skip, motion, residue, inter and fill), on a 40 by 40 grid
/// (luma 5 by 5, chroma 3 by 3) and a 104 by 62 one (neither whole blocks).
fn bink1_streams() -> Vec<(u32, u32, Stream)> {
    let ramp: [u8; 64] = std::array::from_fn(|i| (i * 3) as u8);
    let mut ac = Dct::dc(700, 3);
    ac.coefficients[1] = -9;
    ac.coefficients[20] = 40;
    let residue = Residue {
        start: 3,
        budget: 40,
        values: std::array::from_fn(|i| (i as i16 % 13) - 6),
    };
    let key = |bw, bh, cw, ch| Picture {
        y: PlaneSpec::grid(bw, bh, |x, y| match (x + y) % 4 {
            0 => Block::Raw(ramp),
            1 => Block::Intra(ac.clone()),
            2 => Block::Pattern {
                colours: [4, 250],
                rows: [1, 2, 4, 8, 16, 32, 64, 128],
            },
            _ => Block::Fill((x * 7 + y) as u8),
        }),
        v: PlaneSpec::grid(cw, ch, |x, _| Block::Fill(90 + x as u8)),
        u: PlaneSpec::grid(cw, ch, |_, y| Block::Fill(120 + y as u8)),
    };
    let inter = |bw, bh, cw, ch| Picture {
        y: PlaneSpec::grid(bw, bh, |x, y| match (x + 2 * y) % 5 {
            0 => Block::Skip,
            1 => Block::Motion {
                mx: if x > 0 { -3 } else { 2 },
                my: if y > 0 { -1 } else { 4 },
            },
            2 => Block::Residue {
                mx: 0,
                my: 0,
                residue: residue.clone(),
            },
            3 => Block::Inter {
                mx: 0,
                my: 0,
                dct: ac.clone(),
            },
            _ => Block::Fill(200),
        }),
        v: PlaneSpec::grid(cw, ch, |_, _| Block::Skip),
        u: PlaneSpec::grid(cw, ch, |x, _| {
            if x > 0 {
                Block::Motion { mx: -8, my: 0 }
            } else {
                Block::Skip
            }
        }),
    };
    [(40, 40, 5, 5, 3, 3), (104, 62, 13, 8, 7, 4)]
        .into_iter()
        .map(|(w, h, bw, bh, cw, ch)| {
            let packets = vec![
                (
                    v1::packet(w as usize, h as usize, &key(bw, bh, cw, ch)),
                    true,
                ),
                (
                    v1::packet(w as usize, h as usize, &inter(bw, bh, cw, ch)),
                    false,
                ),
                (
                    v1::packet(w as usize, h as usize, &inter(bw, bh, cw, ch)),
                    false,
                ),
            ];
            (w, h, packets)
        })
        .collect()
}

/// Bink 2 streams of six packets (K1 M1 M2 K2 M3 M4) in the shapes the
/// property tests use: `g` of two slices, of one and padded, `i` with two,
/// three and eight slices, and `f` from its own writer ([`bink2f_streams`]).
fn bink2_streams() -> Vec<(u8, u32, u32, u32, Stream)> {
    let mut out: Vec<_> = [
        (b'g', 64, 128, 0x10),
        (b'g', 32, 32, 0x10),
        (b'g', 72, 150, 0x10),
        (b'i', 80, 72, 0x10),
        (b'i', 64, 128, 0x11),
        (b'i', 96, 160, 0x13),
    ]
    .into_iter()
    .map(|(rev, w, h, vf)| (rev, w, h, vf, v2::seed_stream(rev, w, h, vf)))
    .collect();
    out.extend(bink2f_streams());
    out
}

/// A revision `f` plane of DCs `q`-quantised over `n` blocks, one with AC.
fn f_plane(q: i32, n: usize, salt: usize) -> v2f::PlaneSpec {
    v2f::PlaneSpec {
        ac: vec![v2f::AcSpec {
            block: salt % n,
            codebook: salt.is_multiple_of(2),
            levels: vec![(1, 3), (2, 0), (20, -40)],
        }],
        ..v2f::PlaneSpec::dc(q, &(0..n).map(|k| (k as i32 % 5) - 2).collect::<Vec<_>>())
    }
}

/// Revision `f` streams in the property tests' two seed shapes, 64 by 96
/// (two slices, full range) and 32 by 32 (one, limited): a keyframe of DC,
/// AC and coded zeros, inter frames of every macroblock type under flags
/// `0x20` and `0xc000`, the three again from the keyframe (K M1 M2 K M1 M2).
/// Odd packets are padded to even, as `v2::seed_stream`'s are.
fn bink2f_streams() -> Vec<(u8, u32, u32, u32, Stream)> {
    use v2f::{MbSpec, VectorSpec};
    let mut out = Vec::new();
    for (w, h, vf) in [(64u32, 96u32, 0x10u32), (32, 32, 0)] {
        let n = (w as usize / 32) * (h as usize / 32);
        let key: Vec<MbSpec> = (0..n)
            .map(|i| {
                MbSpec::Intra([
                    f_plane(5 + i as i32 % 4, 16, i),
                    f_plane(8, 4, i + 1),
                    f_plane(3, 4, i),
                ])
            })
            .collect();
        let inter: Vec<MbSpec> = (0..n)
            .map(|i| match i % 4 {
                0 => MbSpec::Motion(VectorSpec {
                    deltas: [[3, -1], [40, 2], [-9, 0], [1, 77]],
                    start: [16 * (i as i32 % 3), -32],
                }),
                1 => MbSpec::Skip,
                2 => MbSpec::Residual(
                    VectorSpec {
                        deltas: [[-5, 6]; 4],
                        start: [0, 0],
                    },
                    [
                        f_plane(2, 16, i),
                        f_plane(4, 4, i),
                        v2f::PlaneSpec::dc(9, &[1, 1, 1, 1]),
                    ],
                ),
                _ => MbSpec::flat(7, 1, 0, -1),
            })
            .collect();
        let key_flags = if vf == 0 { 0xc000 } else { 0x20 };
        let even = |mut p: Vec<u8>| {
            if !p.len().is_multiple_of(2) {
                p.push(0);
            }
            p
        };
        let k = even(v2f::packet(
            w,
            h,
            true,
            &v2f::FrameSpec::new(key_flags, key),
        ));
        let m1 = even(v2f::packet(
            w,
            h,
            false,
            &v2f::FrameSpec::new(0x20, inter.clone()),
        ));
        let m2 = even(v2f::packet(
            w,
            h,
            false,
            &v2f::FrameSpec::new(0xc000, inter),
        ));
        let stream = [(k, true), (m1, false), (m2, false)];
        out.push((b'f', w, h, vf, [stream.clone(), stream].concat()));
    }
    out
}

/// Whole movies of real packets: picture and sound interleaved as the discs
/// carry them.
fn movies() -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let (w, h, b1) = bink1_streams().swap_remove(0);
    let tracks = [(*b"BIKi", 48_000, 0x7000, 0u32)];
    out.push(movie(*b"BIKi", w, h, 0, &tracks, &b1));
    for (rev, w, h, vf, packets) in bink2_streams() {
        let magic = [b'K', b'B', b'2', rev];
        let tracks = match rev {
            b'g' => vec![(magic, 44_100, 0x5000, 0)],
            b'i' => vec![(magic, 48_000, 0x7000, 0), (magic, 32_000, 0x5000, 5)],
            _ => vec![(magic, 48_000, 0x5000, 3)],
        };
        out.push(movie(magic, w, h, vf, &tracks, &packets));
    }
    out
}

/// A movie of these video packets, each track's packets spread over its
/// frames from frame 0.
fn movie(
    magic: [u8; 4],
    w: u32,
    h: u32,
    vf: u32,
    tracks: &[([u8; 4], u32, u16, u32)],
    video: &[(Vec<u8>, bool)],
) -> Vec<u8> {
    let mut m = Movie::new(family(magic), magic[3], w, h).video_flags(vf);
    if magic == *b"KB2i" {
        m = m.extra(0x0204_0c00);
    }
    let mut per_track = Vec::new();
    for &(mg, rate, flags, id) in tracks {
        let p = params(mg, rate, flags, 4);
        m = m.track(TrackSpec::new(flags, rate as u16, id, p.largest_decoded()));
        per_track.push(track_packets(&p));
    }
    for (i, (packet, key)) in video.iter().enumerate() {
        let audio = per_track
            .iter()
            .map(|ps| {
                ps.get(i).map(|(_, p)| {
                    AudioSpec::new(
                        u32::from_le_bytes(p[..4].try_into().unwrap()),
                        p[4..].to_vec(),
                    )
                })
            })
            .collect();
        m = m.frame(FrameSpec::new(*key, audio, packet.clone()));
    }
    m.build()
}

/// The movie with frame 1's first audio length word past the frame, which
/// the split refuses naming frame 1 after frame 0 has decoded.
fn bad_length_word(m: &[u8]) -> Vec<u8> {
    let h = Header::read(m, m.len() as u64).unwrap();
    assert!(!h.tracks().is_empty() && h.frame_count() > 1);
    let at = h.frame_range(1).unwrap().start as usize;
    let mut out = m.to_vec();
    out[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    out
}

/// The movie with frame 1's first audio packet running to the frame's end,
/// so the next track's length word lies past it: the split refuses, and a
/// short prefix's ask for the packet and that word stops at the frame's end
/// (`split_audio`, AW.296).
fn packet_to_the_end(m: &[u8]) -> Vec<u8> {
    let h = Header::read(m, m.len() as u64).unwrap();
    assert!(h.tracks().len() > 1 && h.frame_count() > 1);
    let r = h.frame_range(1).unwrap();
    let (at, len) = (r.start as usize, (r.end - r.start) as u32);
    let mut out = m.to_vec();
    out[at..at + 4].copy_from_slice(&(len - 4).to_le_bytes());
    out
}

/// A stream with its first inter packet also sent cut in half just before
/// it: a refusal after a decoded frame, whose trace (if it left one) the
/// next packet shows against a decoder that never saw it.
fn with_cut_inter(packets: &[(Vec<u8>, bool)]) -> Stream {
    let mut out = packets.to_vec();
    let (p, _) = &packets[1];
    out.insert(1, (p[..p.len() / 2].to_vec(), false));
    out
}

fn write(root: &Path, target: &str, seeds: &[Vec<u8>]) -> std::io::Result<()> {
    let dir = root.join(target);
    std::fs::create_dir_all(&dir)?;
    // An earlier run's extra seeds would otherwise stay and be replayed;
    // what libFuzzer grew (named by hash) stays.
    for entry in std::fs::read_dir(&dir)? {
        let path = entry?.path();
        let ours = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("seed-"));
        if ours {
            std::fs::remove_file(path)?;
        }
    }
    for (i, seed) in seeds.iter().enumerate() {
        std::fs::write(dir.join(format!("seed-{i}")), seed)?;
    }
    Ok(())
}

/// What a codec target's seeds reach: packets, those decoded, and refusals
/// after a decoded packet (since open or a reset).
#[derive(Debug, Default, Clone, Copy)]
struct Reach {
    packets: usize,
    decoded: usize,
    refused_after_one: usize,
}

impl Reach {
    fn add(self, o: Reach) -> Reach {
        Reach {
            packets: self.packets + o.packets,
            decoded: self.decoded + o.decoded,
            refused_after_one: self.refused_after_one + o.refused_after_one,
        }
    }

    fn line(&self, target: &str, seeds: usize) -> String {
        format!(
            "{target}: {seeds} seeds, {} of {} packets decoded, {} refused, {} of those after a \
             decoded one",
            self.decoded,
            self.packets,
            self.packets - self.decoded,
            self.refused_after_one
        )
    }
}

/// One decoder from `video::open` fed a video seed's packets as its target
/// feeds them; a header `open` refuses counts every packet refused.
fn video_reach(v: input::Video<'_>) -> Reach {
    let file = input::header(v.magic, v.width, v.height, v.flags, &[]);
    let h = Header::read(&file, file.len() as u64).unwrap();
    let Ok(mut d) = video::open(&h) else {
        return Reach {
            packets: v.packets.count(),
            ..Reach::default()
        };
    };
    let mut r = Reach::default();
    for (ctl, p) in v.packets {
        r.packets += 1;
        if d.decode(p, ctl & 1 == 1).is_ok() {
            r.decoded += 1;
        } else if r.decoded > 0 {
            r.refused_after_one += 1;
        }
    }
    r
}

/// What the movie target's pass reaches on a seed (fuzz_targets/movie.rs):
/// video frames and audio packets decoded, and where and why it stopped.
fn movie_reach(m: &[u8]) -> (usize, usize, Option<String>) {
    let h = Header::read(m, m.len() as u64).unwrap();
    let mut picture = video::open(&h).ok();
    let mut tracks: Vec<_> = (0..h.tracks().len())
        .filter_map(|k| audio::open(&h, k).ok().map(|d| (k, d)))
        .collect();
    let (mut frames, mut packets) = (0, 0);
    for i in 0..h.frame_count() {
        let r = h.frame_range(i).unwrap();
        let parts = match h.split_frame(i, &m[r.start as usize..r.end as usize]) {
            Ok(p) => p,
            Err(e) => return (frames, packets, Some(e.to_string())),
        };
        if let Some(d) = picture.as_mut() {
            match d.decode(parts.video(), h.is_keyframe(i) == Some(true)) {
                Ok(_) => frames += 1,
                Err(e) => return (frames, packets, Some(format!("frame {i}: {e}"))),
            }
        }
        for (k, d) in &mut tracks {
            let Some(p) = parts.audio(*k) else { continue };
            match d.decode(&p, &mut Vec::new()) {
                Ok(_) => packets += 1,
                Err(e) => return (frames, packets, Some(format!("frame {i}: {e}"))),
            }
        }
    }
    (frames, packets, None)
}

fn main() -> std::io::Result<()> {
    let root = std::env::args().nth(1).map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fuzz/corpus"),
        PathBuf::from,
    );
    // The fixtures' movies (filler for video, so a decoder refuses their
    // frame 0), the movies of real packets, and each real one again with a
    // split refused at frame 1.
    let fixture = fixtures::seeds();
    let real = movies();
    let refused: Vec<Vec<u8>> = real.iter().map(|m| bad_length_word(m)).collect();

    // container: each movie whole, cut inside its last frame, and cut there
    // with the rest of its length stated as bytes the target never holds;
    // then the refused-split movies whole, and each movie of several tracks
    // with frame 1's first packet running to the frame's end.
    let mut seeds = Vec::new();
    for m in fixture.iter().chain(&real) {
        let h = Header::read(m, m.len() as u64).unwrap();
        let last = h.frame_range(h.frame_count() - 1).unwrap();
        let cut = ((last.start + last.end) / 2) as usize;
        seeds.push(input::Container::write(0, 0, m));
        seeds.push(input::Container::write(48, 0, &m[..cut]));
        seeds.push(input::Container::write(
            255,
            (m.len() - cut) as u32,
            &m[..cut],
        ));
    }
    seeds.extend(refused.iter().map(|m| input::Container::write(0, 0, m)));
    for m in &real {
        if Header::read(m, m.len() as u64).unwrap().tracks().len() > 1 {
            seeds.push(input::Container::write(0, 0, &packet_to_the_end(m)));
        }
    }
    let (mut read, mut splits, mut split_refused) = (0, 0, 0);
    for s in &seeds {
        let c = input::Container::read(s);
        let Ok(h) = Header::read(c.held, c.held.len() as u64 + u64::from(c.pad)) else {
            continue;
        };
        read += 1;
        for i in 0..h.frame_count() {
            let Ok(r) = h.frame_range(i) else { continue };
            let Some(frame) = c.held.get(r.start as usize..r.end as usize) else {
                continue;
            };
            splits += 1;
            split_refused += usize::from(h.split_frame(i, frame).is_err());
        }
    }
    println!(
        "container: {} seeds, {read} whose header reads, {split_refused} of {splits} splits refused",
        seeds.len()
    );
    write(&root, "container", &seeds)?;

    // audio: every header magic at the discs' three rates and two the discs
    // lack, mono and stereo; each again with the two-block packet sent 4
    // bytes short after it, so its first block decodes and its second runs
    // out, and the next packet shows whether the refusal left the tails and
    // the first-block flag as they were.
    let mut seeds = Vec::new();
    for magic in input::MAGICS {
        for (rate, flags) in [
            (48_000, 0x7000),
            (44_100, 0x5000),
            (32_000, 0x7000),
            (22_050, 0x5000),
            (8_000, 0x7000),
        ] {
            let p = params(magic, rate, flags, 4);
            let packets = track_packets(&p);
            for cut in [false, true] {
                let mut s = input::Audio::write(magic, flags, rate as u16, p.largest_decoded());
                for (i, (ctl, packet)) in packets.iter().enumerate() {
                    input::put_packet(&mut s, *ctl, packet);
                    if cut && i == 0 {
                        input::put_packet(&mut s, 0, &packet[..packet.len() - 4]);
                    }
                }
                seeds.push(s);
            }
        }
    }
    let mut reach = Reach::default();
    for s in &seeds {
        let a = input::Audio::read(s);
        let track = input::TrackEntry {
            flags: a.flags,
            rate: a.rate,
            id: 0,
            largest: a.largest,
        };
        let file = input::header(a.magic, 16, 16, 0, &[track]);
        let mut d = audio::open(&Header::read(&file, file.len() as u64).unwrap(), 0).unwrap();
        let mut since_reset = 0;
        for (ctl, bytes) in a.packets {
            if ctl & 1 == 1 {
                d.reset();
                since_reset = 0;
            }
            reach.packets += 1;
            if d.decode(&AudioPacket::new(bytes).unwrap(), &mut Vec::new())
                .is_ok()
            {
                reach.decoded += 1;
                since_reset += 1;
            } else if since_reset > 0 {
                reach.refused_after_one += 1;
            }
        }
    }
    println!("{}", reach.line("audio", seeds.len()));
    write(&root, "audio", &seeds)?;

    // video1 and video2: each stream, the same stream with frame 0's
    // keyframe bit cleared (a fresh decoder's first inter frame), and the
    // stream with its first inter packet also sent cut in half before it.
    let streams = |packets: &Stream| {
        let flipped = packets
            .iter()
            .enumerate()
            .map(|(i, (p, key))| (p.clone(), *key && i != 0))
            .collect();
        [packets.clone(), flipped, with_cut_inter(packets)]
    };
    let mut seeds = Vec::new();
    for (w, h, packets) in bink1_streams() {
        for stream in streams(&packets) {
            let mut s = input::Video::write1(w, h, 0);
            for (p, key) in &stream {
                input::put_packet(&mut s, u8::from(*key), p);
            }
            seeds.push(s);
        }
    }
    let reach = seeds
        .iter()
        .map(|s| video_reach(input::Video::read1(s)))
        .fold(Reach::default(), Reach::add);
    println!("{}", reach.line("video1", seeds.len()));
    write(&root, "video1", &seeds)?;

    let mut seeds = Vec::new();
    for (rev, w, h, vf, packets) in bink2_streams() {
        for stream in streams(&packets) {
            let mut s = input::Video::write2(rev, w, h, vf);
            for (p, key) in &stream {
                input::put_packet(&mut s, u8::from(*key), p);
            }
            seeds.push(s);
        }
    }
    let reach = seeds
        .iter()
        .map(|s| video_reach(input::Video::read2(s)))
        .fold(Reach::default(), Reach::add);
    println!("{}", reach.line("video2", seeds.len()));
    write(&root, "video2", &seeds)?;

    // movie: the fixtures' movies decode nothing (a decoder refuses frame 0,
    // which ends the pass) but are its only seeds whose picture decoder
    // refuses a packet; the refused copies reach its stop at a refused split.
    let seeds: Vec<Vec<u8>> = fixture.into_iter().chain(real).chain(refused).collect();
    let (mut frames, mut packets, mut stopped) = (0, 0, 0);
    for (i, m) in seeds.iter().enumerate() {
        let (f, p, stop) = movie_reach(m);
        let magic = String::from_utf8_lossy(&m[..4]).into_owned();
        let end = stop.as_deref().unwrap_or("the end");
        println!("  movie seed-{i} ({magic}): {f} frames, {p} audio packets, stopped at {end}");
        frames += f;
        packets += p;
        stopped += usize::from(stop.is_some());
    }
    println!(
        "movie: {} seeds, {frames} video frames and {packets} audio packets decoded, {stopped} \
         stopped by a refusal",
        seeds.len()
    );
    write(&root, "movie", &seeds)?;
    println!("written under {}", root.display());
    Ok(())
}
