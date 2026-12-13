//! AW.17's disc check: the judge over runs of three movies, the reference
//! decoder's planes put through RAD's exact arithmetic against RAD's own
//! frames (0 differing pixels asked), and the player's conversion measured
//! against the same frames. Then the judge over our own Bink 2 planes, a `g`
//! and an `i` file at each size on the discs (openspec AW.179), and the
//! player's conversion timed at 1280 by 720.
//!
//! `#[ignore]`d: they read the dumps (`GUAC_DUMP_DIRS`), run the references
//! (`GUAC_FFMPEG`, `GUAC_BINK2_REF`) and RAD (`GUAC_BINK_RAD_FRAMES`, writing
//! under `GUAC_BINK_RAD_OUT`, which the judge empties again), each from the
//! process environment or the repo's `.env.dev`. Run under `--profile disc`.
//! Nothing decoded is written by the test itself: the reference's planes come
//! over a pipe and RAD's frames are removed once compared.

use std::path::{Path, PathBuf};
use std::time::Instant;

use guac_bink::colour::{Range, rad, rgba_len, to_rgba};
use guac_bink::harness::dev_env;
use guac_bink::harness::judge::{
    JudgeOptions, JudgeOutcome, OurPlanes, PixelDiff, ReferencePlanes, bias, judge, range_name,
};
use guac_bink::{Frame, Header, Plane, video};

fn dump_dirs() -> Vec<PathBuf> {
    let dirs = dev_env("GUAC_DUMP_DIRS").expect(
        "GUAC_DUMP_DIRS is unset (process env or .env.dev): name the folder(s) holding the disc \
         dumps, colon-separated",
    );
    dirs.to_string_lossy()
        .split(':')
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// A movie the box names, found by its path under a dump and its header.
struct Wanted {
    /// Under a dump's own folder.
    rel: &'static str,
    tag: &'static str,
    size: (u32, u32),
    frames: u32,
    range: Range,
    /// (first, count).
    runs: &'static [(u32, u32)],
    /// Judge keyframes alone: the open reference leaves RAD on every `f`
    /// inter frame (video2f.md 11 items 1 and 2) and on 16 of the 149 `f`
    /// keyframes (items 3 and 4), so a movie flagged this way judges
    /// keyframes outside those 16.
    keyframes_only: bool,
}

const WANTED: [Wanted; 3] = [
    // Giants: Bink 1, limited.
    Wanted {
        rel: "PS3_GAME/USRDIR/movies/cynder.mov",
        tag: "BIKi",
        size: (1280, 720),
        frames: 310,
        range: Range::Limited,
        runs: &[(0, 40), (135, 40)],
        keyframes_only: false,
    },
    // Trap Team: KB2i at 1280 by 720, where the open reference agrees with
    // RAD (AW.2), flagged full.
    Wanted {
        rel: "PS3_GAME/USRDIR/movies/soulgem_475.mov",
        tag: "KB2i",
        size: (1280, 720),
        frames: 344,
        range: Range::Full,
        runs: &[(0, 40), (152, 40)],
        keyframes_only: false,
    },
    // Swap Force: an unflagged KB2f, limited, keyframes only (the open
    // reference equals the page on all 13 of this file's keyframes, none of
    // video2f.md 11's 16, and on none of its 322 inter frames, the README's
    // count): frame 0 alone, a run of one
    // (rad-frames.sh takes one since AW.111), then keyframes 11 and 12.
    Wanted {
        rel: "PS3_GAME/USRDIR/archives/soul_gem_ninjini_mix_360.bk2",
        tag: "KB2f",
        size: (1280, 704),
        frames: 335,
        range: Range::Limited,
        runs: &[(0, 1), (11, 2)],
        keyframes_only: true,
    },
];

fn header(path: &Path) -> Header {
    let bytes = std::fs::read(path).unwrap();
    Header::read(&bytes, bytes.len() as u64).unwrap()
}

/// The one file under any dump whose path ends `w.rel` and whose header is
/// the one named.
fn find(w: &Wanted) -> (PathBuf, Header) {
    let mut found = Vec::new();
    for dir in dump_dirs() {
        for game in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = game.path().join(w.rel);
            if !p.is_file() {
                continue;
            }
            let h = header(&p);
            let tag = format!(
                "{}{}",
                String::from_utf8_lossy(&h.family().magic()),
                char::from(h.revision())
            );
            if tag == w.tag && (h.width(), h.height()) == w.size && h.frame_count() == w.frames {
                found.push((p, h));
            }
        }
    }
    assert_eq!(
        found.len(),
        1,
        "{}: {} matches under GUAC_DUMP_DIRS",
        w.rel,
        found.len()
    );
    found.pop().unwrap()
}

#[test]
#[ignore = "reads three disc movies, runs the references and RAD's converter"]
fn the_exact_arithmetic_equals_rads_frames_and_the_player_is_within_the_dither() {
    let opts = JudgeOptions {
        env: dev_env,
        ..JudgeOptions::default()
    };
    let mut bad = Vec::new();
    let mut all_player = PixelDiff::default();
    for w in &WANTED {
        let (path, h) = find(w);
        assert_eq!(Range::of(&h), w.range, "{}", w.rel);
        if w.keyframes_only {
            // Every frame of these runs is a keyframe, so each is judged.
            for &(first, count) in w.runs {
                for k in first..first + count {
                    assert_eq!(h.is_keyframe(k), Some(true), "{} frame {k}", w.rel);
                }
            }
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let mut file_player = PixelDiff::default();
        for &(first, count) in w.runs {
            let mut planes = ReferencePlanes::new(&path, dev_env);
            let started = Instant::now();
            let r = judge(&path, first, count, &mut planes, &opts);
            // The run's line over the frames judged alone, so an inter frame
            // the open reference gets wrong can't read as the run's result;
            // the failure check below still takes every frame.
            let mut shown = r.clone();
            if w.keyframes_only {
                shown
                    .frames
                    .retain(|j| h.is_keyframe(j.frame) == Some(true));
            }
            let skipped = if shown.frames.len() < r.frames.len() {
                "  (keyframes alone; the inter frames shown below, not judged)"
            } else {
                ""
            };
            println!(
                "{}{skipped}  ({:.1} s)",
                shown.line(&name),
                started.elapsed().as_secs_f64()
            );
            if r.outcome != JudgeOutcome::Judged || r.frames.len() != count as usize {
                bad.push(r.line(&name));
            }
            for j in &r.frames {
                let judged = !w.keyframes_only || h.is_keyframe(j.frame) == Some(true);
                let note = if judged {
                    ""
                } else {
                    " (not a keyframe: not judged)"
                };
                println!("  {name} {j}{note}");
                if !judged {
                    continue;
                }
                if !j.exact.is_equal() {
                    bad.push(format!("{name} {j}"));
                }
                file_player.add(&j.player);
                all_player.add(&j.player);
            }
        }
        println!(
            "{name} {}: player over every frame judged: largest {}, {:.2}% of {} pixels \
             differ, {}",
            range_name(w.range),
            file_player.largest,
            100.0 * file_player.share(),
            file_player.pixels,
            bias(&file_player)
        );
    }
    println!(
        "player over all frames judged: largest {}, {:.2}% of {} pixels differ, {}",
        all_player.largest,
        100.0 * all_player.share(),
        all_player.pixels,
        bias(&all_player)
    );
    assert!(bad.is_empty(), "runs not equal to RAD:\n{}", bad.join("\n"));
    assert!(
        all_player.largest <= 2,
        "the player's conversion is {} from RAD's somewhere, past the dither's reach of 2",
        all_player.largest
    );
}

/// Our Bink 2 decoder as it ships (both reference switches off), judged:
/// `g` at 1040 by 620, 1280 by 720 and 32 by 32, `i` at 1280 by 720 and
/// 1024 by 576. `fg1_outro` from frame 128, where the open reference leaves
/// RAD by its padding-quadrant fault (V18); `c510_bossoutro`'s three runs
/// where it leaves RAD by its last-edge fault (V14, the spec's "A movie the
/// open reference gets wrong"); `pvploading` whole, which it misreads (V8,
/// the spec's "A one-macroblock movie"); cowboy and `cyos` as merge-2
/// judged them.
const OURS: [Wanted; 5] = [
    Wanted {
        rel: "PS3_GAME/USRDIR/archives/fg1_outro.bk2",
        tag: "KB2g",
        size: (1040, 620),
        frames: 297,
        range: Range::Full,
        runs: &[(128, 40)],
        keyframes_only: false,
    },
    Wanted {
        rel: "PS3_GAME/USRDIR/archives/soul_gem_cowboy_mix_360.bk2",
        tag: "KB2g",
        size: (1280, 720),
        frames: 358,
        range: Range::Full,
        runs: &[(0, 40), (159, 40), (318, 40)],
        keyframes_only: false,
    },
    Wanted {
        rel: "PS3_GAME/USRDIR/archives/pvploading.bk2",
        tag: "KB2g",
        size: (32, 32),
        frames: 360,
        range: Range::Full,
        runs: &[(0, 360)],
        keyframes_only: false,
    },
    Wanted {
        rel: "PS3_GAME/USRDIR/archives/cyos_class_preview_doubler.bk2",
        tag: "KB2i",
        size: (1280, 720),
        frames: 268,
        range: Range::Full,
        runs: &[(0, 40), (114, 40), (228, 40)],
        keyframes_only: false,
    },
    Wanted {
        rel: "PS3_GAME/USRDIR/archives/c510_bossoutro.bk2",
        tag: "KB2i",
        size: (1024, 576),
        frames: 281,
        range: Range::Full,
        runs: &[(0, 40), (120, 40), (241, 40)],
        keyframes_only: false,
    },
];

/// Whether every visible sample of every frame of the movie at `path`, by
/// our decoder, is full-range black: Y 0, U and V 128 (video2.md V15, RAD's
/// black on `pvploading`). Answers the frames decoded.
fn every_frame_black(path: &Path, h: &Header) -> Result<u32, String> {
    let bytes = std::fs::read(path).unwrap();
    let mut d = video::open(h).map_err(|e| e.to_string())?;
    let mut n = 0;
    for f in h.frames() {
        let f = f.map_err(|e| e.to_string())?;
        let parts = h
            .split_frame(
                f.index,
                &bytes[f.range.start as usize..f.range.end as usize],
            )
            .map_err(|e| e.to_string())?;
        let frame = d
            .decode(parts.video(), f.keyframe)
            .map_err(|e| e.to_string())?;
        for (p, want) in [(frame.y(), 0), (frame.u(), 128), (frame.v(), 128)] {
            if let Some(y) = (0..p.height()).find(|&y| p.row(y).iter().any(|&s| s != want)) {
                return Err(format!(
                    "frame {}: a sample of row {y} isn't {want}",
                    f.index
                ));
            }
        }
        n += 1;
    }
    Ok(n)
}

/// AW.179: our Bink 2 planes, the decoder as it ships, through colour.md's
/// arithmetic equal RAD's frames on every frame judged (0 differing pixels),
/// and `pvploading`'s planes are black.
#[test]
#[ignore = "reads five disc movies and runs RAD's converter over our planes"]
fn our_bink2_planes_equal_rads_frames() {
    let opts = JudgeOptions {
        env: dev_env,
        ..JudgeOptions::default()
    };
    let mut bad = Vec::new();
    let mut judged = 0;
    for w in &OURS {
        let (path, h) = find(w);
        assert_eq!(Range::of(&h), w.range, "{}", w.rel);
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        for &(first, count) in w.runs {
            let mut planes = OurPlanes::new(&path);
            let started = Instant::now();
            let r = judge(&path, first, count, &mut planes, &opts);
            println!(
                "{}  ({:.1} s)",
                r.line(&name),
                started.elapsed().as_secs_f64()
            );
            if r.outcome != JudgeOutcome::Judged || r.frames.len() != count as usize {
                bad.push(r.line(&name));
            }
            for j in &r.frames {
                judged += 1;
                if !j.exact.is_equal() {
                    bad.push(format!("{name} {j}"));
                }
            }
        }
    }
    let (path, h) = find(&OURS[2]);
    match every_frame_black(&path, &h) {
        Ok(n) => println!("pvploading.bk2: {n} frames, every visible sample black"),
        Err(e) => bad.push(format!("pvploading.bk2: {e}")),
    }
    println!("{judged} frames judged");
    assert!(bad.is_empty(), "not RAD's frames:\n{}", bad.join("\n"));
}

/// A 1280 by 720 frame of busy planes: gradients crossed with a hash, so the
/// clamps and every chroma path see a spread of values.
fn busy_frame() -> Frame {
    let (w, h) = (1280, 720);
    let fill = |w: usize, h: usize, salt: usize| {
        let mut p = Plane::new(w, h);
        for y in 0..h {
            for (x, s) in p.row_mut(y).iter_mut().enumerate() {
                let n = ((x * 2_654_435_761) ^ (y * 40_503) ^ salt).wrapping_mul(2_246_822_519);
                *s = ((x + y) as u8).wrapping_add((n >> 24) as u8 & 0x3f);
            }
        }
        p
    };
    Frame::new(fill(w, h, 1), fill(w / 2, h / 2, 2), fill(w / 2, h / 2, 3))
}

#[test]
#[ignore = "a timing: meaningful under --profile disc on a quiet machine"]
fn the_players_conversion_per_frame_at_720p() {
    let frame = busy_frame();
    let mut out = vec![0u8; rgba_len(&frame)];
    let load = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "vm.loadavg"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    for range in [Range::Full, Range::Limited] {
        for _ in 0..20 {
            to_rgba(&frame, range, &mut out);
        }
        let mut ms: Vec<f64> = (0..300)
            .map(|_| {
                let t = Instant::now();
                to_rgba(std::hint::black_box(&frame), range, &mut out);
                std::hint::black_box(&out);
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        let mean = ms.iter().sum::<f64>() / ms.len() as f64;
        println!(
            "player {}: mean {mean:.3} ms, min {:.3}, median {:.3}, 95th {:.3} a 1280x720 frame \
             on one thread (load {load})",
            range_name(range),
            ms[0],
            ms[ms.len() / 2],
            ms[ms.len() * 95 / 100]
        );
    }
    let mut rgb = vec![0u8; rad::rgb_len(&frame)];
    let t = Instant::now();
    for _ in 0..10 {
        rad::to_rgb(std::hint::black_box(&frame), Range::Full, &mut rgb);
    }
    println!(
        "RAD's exact arithmetic (the judge's, per pixel): {:.2} ms a frame",
        t.elapsed().as_secs_f64() * 1e3 / 10.0
    );
}
