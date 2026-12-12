//! Writes a seed corpus for every target in `crates/guac-bink/fuzz/`, built
//! by the crate's own writers, so the fuzzer starts past each layer's magic
//! and syntax instead of hunting for them:
//!
//! `cargo run -p guac-bink --features test-fixtures --example fuzz_seeds`
//!
//! Output lands in `crates/guac-bink/fuzz/corpus/<target>/` (gitignored), or
//! under the directory given as the first argument. Every movie seed starts
//! with a Bink magic, so none may ever be tracked (the game-magic guard).
//! Each seed is read back through its target's layout and decoded through
//! the public API once, and the counts are printed, so a seed that stopped
//! reaching its decoder shows here.

use std::path::{Path, PathBuf};

use guac_bink::audio_dct::TrackParams;
use guac_bink::audio_dct::writer::{self as aw, HeadValue};
use guac_bink::fixtures::{self, AudioSpec, FrameSpec, Movie, TrackSpec};
use guac_bink::video1::writer::{self as v1, Block, Dct, Picture, PlaneSpec, Residue};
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
/// three and eight slices. `f` has no writer on this branch, so its one seed
/// carries a `g` stream and seeds only `video::open`.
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
    out.push((b'f', 32, 32, 0x10, v2::seed_stream(b'g', 32, 32, 0x10)));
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

fn write(root: &Path, target: &str, seeds: &[Vec<u8>]) -> std::io::Result<()> {
    let dir = root.join(target);
    std::fs::create_dir_all(&dir)?;
    for (i, seed) in seeds.iter().enumerate() {
        std::fs::write(dir.join(format!("seed-{i}")), seed)?;
    }
    Ok(())
}

/// Packets a video seed's decoder took, through its target's layout.
fn decoded_video(v: input::Video<'_>) -> (usize, usize) {
    let file = input::header(v.magic, v.width, v.height, v.flags, &[]);
    let h = Header::read(&file, file.len() as u64).unwrap();
    let Ok(mut d) = video::open(&h) else {
        return (v.packets.count(), 0);
    };
    v.packets.fold((0, 0), |(n, ok), (ctl, p)| {
        (n + 1, ok + usize::from(d.decode(p, ctl & 1 == 1).is_ok()))
    })
}

fn main() -> std::io::Result<()> {
    let root = std::env::args().nth(1).map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fuzz/corpus"),
        PathBuf::from,
    );
    let movies: Vec<Vec<u8>> = fixtures::seeds().into_iter().chain(movies()).collect();

    // container: each movie whole, cut inside its last frame, and cut there
    // with the rest of its length stated as bytes the target never holds.
    let mut seeds = Vec::new();
    for m in &movies {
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
    let read = seeds.iter().filter(|s| {
        let c = input::Container::read(s);
        Header::read(c.held, c.held.len() as u64 + u64::from(c.pad)).is_ok()
    });
    println!(
        "container: {} seeds, {} whose header reads",
        seeds.len(),
        read.count()
    );
    write(&root, "container", &seeds)?;

    // audio: every header magic at the discs' three rates and two the discs
    // lack, mono and stereo.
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
            let mut s = input::Audio::write(magic, flags, rate as u16, p.largest_decoded());
            for (ctl, packet) in track_packets(&p) {
                input::put_packet(&mut s, ctl, &packet);
            }
            seeds.push(s);
        }
    }
    let (mut packets, mut ok) = (0, 0);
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
        for (ctl, bytes) in a.packets {
            if ctl & 1 == 1 {
                d.reset();
            }
            packets += 1;
            ok += usize::from(
                d.decode(&AudioPacket::new(bytes).unwrap(), &mut Vec::new())
                    .is_ok(),
            );
        }
    }
    println!(
        "audio: {} seeds, {ok} of {packets} packets decoded",
        seeds.len()
    );
    write(&root, "audio", &seeds)?;

    // video1 and video2: each stream, and the same stream with frame 0's
    // keyframe bit cleared (a fresh decoder's first inter frame).
    let mut seeds = Vec::new();
    for (w, h, packets) in bink1_streams() {
        for flip in [false, true] {
            let mut s = input::Video::write1(w, h, 0);
            for (i, (p, key)) in packets.iter().enumerate() {
                input::put_packet(&mut s, u8::from(*key && !(flip && i == 0)), p);
            }
            seeds.push(s);
        }
    }
    let (n, ok) = seeds
        .iter()
        .map(|s| decoded_video(input::Video::read1(s)))
        .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    println!("video1: {} seeds, {ok} of {n} packets decoded", seeds.len());
    write(&root, "video1", &seeds)?;

    let mut seeds = Vec::new();
    for (rev, w, h, vf, packets) in bink2_streams() {
        for flip in [false, true] {
            let mut s = input::Video::write2(rev, w, h, vf);
            for (i, (p, key)) in packets.iter().enumerate() {
                input::put_packet(&mut s, u8::from(*key && !(flip && i == 0)), p);
            }
            seeds.push(s);
        }
    }
    let (n, ok) = seeds
        .iter()
        .map(|s| decoded_video(input::Video::read2(s)))
        .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    println!("video2: {} seeds, {ok} of {n} packets decoded", seeds.len());
    write(&root, "video2", &seeds)?;

    // movie: the files themselves.
    let split = movies.iter().filter(|m| {
        let h = Header::read(m, m.len() as u64).unwrap();
        h.frames().all(|f| {
            let f = f.unwrap();
            h.split_frame(f.index, &m[f.range.start as usize..f.range.end as usize])
                .is_ok()
        })
    });
    println!(
        "movie: {} seeds, {} split whole",
        movies.len(),
        split.count()
    );
    write(&root, "movie", &movies)?;
    println!("written under {}", root.display());
    Ok(())
}
