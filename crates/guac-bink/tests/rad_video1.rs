//! AW.58 against RAD: a Bink 1 movie built by the crate's own writer, its
//! residue blocks started at mask 128 and refined past 127, judged by RAD's
//! own converter (design decision 5's third rung). Our planes through
//! colour.md's exact arithmetic must equal RAD's frames on every pixel. RAD
//! keeps residue values as signed bytes (video1.md, The residue coder); stock
//! FFmpeg's 16-bit values put the same blocks elsewhere, counted beside it so
//! the movie is shown to tell the two rules apart.
//!
//! `#[ignore]`d: it runs RAD (`GUAC_BINK_RAD_FRAMES`, writing under
//! `GUAC_BINK_RAD_OUT`) and stock FFmpeg (`GUAC_FFMPEG`), each from the
//! process environment or the repo's `.env.dev`. The built movie goes in a
//! folder of its own under `GUAC_BINK_RAD_OUT`, refused inside a git working
//! tree, and is removed with RAD's frames. Nothing here is game data.

use std::path::{Path, PathBuf};

use guac_bink::harness::dev_env;
use guac_bink::harness::judge::{
    JudgeOptions, JudgeOutcome, OurPlanes, PlaneSource, RAD_OUT_KEY, ReferencePlanes, judge,
};
use guac_bink::video1::Decoder;
use guac_bink::video1::writer::{Block, Picture, PlaneSpec, Residue, movie};
use guac_bink::{Frame, Header};

/// xorshift64, fixed seed: the same movie every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// A residue block at (bx, by) of a `bw` by `bh` grid: motion inside the grid,
/// a start at mask 128 on three blocks in four (the rest anywhere from 1 to
/// 64), values at about half the positions with magnitudes up to the start's
/// reach, and a budget that is most often the most it can be.
fn residue_block(rng: &mut Rng, bx: usize, by: usize, bw: usize, bh: usize) -> Block {
    let shift = |rng: &mut Rng, at: usize, blocks: usize| {
        let lo = -(8 * at as i64).min(8);
        let hi = (8 * (blocks - 1 - at) as i64).min(8);
        (lo + rng.below((hi - lo + 1) as u64) as i64) as i8
    };
    let (mx, my) = (shift(rng, bx, bw), shift(rng, by, bh));
    let start = if rng.below(4) < 3 {
        7
    } else {
        rng.below(7) as u8
    };
    let mut values = [0i16; 64];
    for v in &mut values {
        if rng.below(2) == 0 {
            let m = rng.below(2 << start) as i16;
            *v = if rng.below(2) == 0 { m } else { -m };
        }
    }
    let budget = if rng.below(3) == 0 {
        rng.below(128) as u8
    } else {
        127
    };
    Block::Residue {
        mx,
        my,
        residue: Residue {
            start,
            budget,
            values,
        },
    }
}

const W: usize = 64;
const H: usize = 64;
const FRAMES: usize = 4;

/// A raw keyframe of random pixels, then three frames of residue blocks only,
/// every plane.
fn pictures() -> Vec<Picture> {
    let mut rng = Rng(0x5eed_a058_0000_0001);
    let (bw, bh) = (W / 8, H / 8);
    let (cw, ch) = (W / 16, H / 16);
    let mut raw = |n: usize| {
        PlaneSpec::new(
            (0..n)
                .map(|_| {
                    (0..n)
                        .map(|_| Block::Raw(std::array::from_fn(|_| rng.next() as u8)))
                        .collect()
                })
                .collect(),
        )
    };
    let mut pics = vec![Picture {
        y: raw(bw),
        v: raw(cw),
        u: raw(cw),
    }];
    for _ in 1..FRAMES {
        let mut plane = |bw: usize, bh: usize| {
            PlaneSpec::new(
                (0..bh)
                    .map(|by| {
                        (0..bw)
                            .map(|bx| residue_block(&mut rng, bx, by, bw, bh))
                            .collect()
                    })
                    .collect(),
            )
        };
        let y = plane(bw, bh);
        let v = plane(cw, ch);
        let u = plane(cw, ch);
        pics.push(Picture { y, v, u });
    }
    pics
}

/// Removes the built movie's folder however the test ends.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The git working tree `dir` lies in, if any: a `.git` of either kind (a
/// folder, or the file a linked worktree holds) at or above it.
fn git_tree(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|a| a.join(".git").exists())
        .map(Path::to_path_buf)
}

fn differing(a: &Frame, b: &Frame) -> u64 {
    [(a.y(), b.y()), (a.u(), b.u()), (a.v(), b.v())]
        .iter()
        .map(|(p, q)| {
            (0..p.height())
                .map(|y| {
                    p.row(y)
                        .iter()
                        .zip(q.row(y))
                        .filter(|(s, t)| s != t)
                        .count() as u64
                })
                .sum::<u64>()
        })
        .sum()
}

#[test]
#[ignore = "runs RAD's converter and stock FFmpeg on a movie built here"]
fn residue_values_past_127_equal_rads_frames() {
    let bytes = movie(W as u32, H as u32, &pictures());
    let header = Header::read(&bytes, bytes.len() as u64).unwrap();

    // What the movie exercises, through our decoder's counters.
    let mut d = Decoder::for_header(&header).unwrap();
    d.count_into(true);
    for f in header.frames() {
        let f = f.unwrap();
        let parts = header
            .split_frame(
                f.index,
                &bytes[f.range.start as usize..f.range.end as usize],
            )
            .unwrap();
        d.decode_packet(parts.video())
            .unwrap_or_else(|e| panic!("frame {}: {e}", f.index));
    }
    let s = d.stats().unwrap();
    let residues = s.blocks[4];
    println!(
        "built: {W}x{H}, {FRAMES} frames, {} bytes; {residues} residue blocks, {} wraps",
        bytes.len(),
        s.residue_wraps
    );
    assert_eq!(residues, 3 * (8 * 8 + 2 * 4 * 4));
    assert!(
        s.residue_wraps > 100,
        "{} wraps: the movie barely reaches past 127",
        s.residue_wraps
    );

    let root = dev_env(RAD_OUT_KEY)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("{RAD_OUT_KEY} is unset (process env or .env.dev)"));
    let root = root.canonicalize().unwrap();
    if let Some(repo) = git_tree(&root) {
        panic!(
            "{} lies inside the git working tree {}: a built Bink movie must never land there",
            root.display(),
            repo.display()
        );
    }
    let folder = Folder(root.join(format!("aw58-residue-{}", std::process::id())));
    std::fs::create_dir(&folder.0).unwrap();
    let path = folder.0.join("residue.bik");
    std::fs::write(&path, &bytes).unwrap();

    let opts = JudgeOptions {
        env: dev_env,
        ..JudgeOptions::default()
    };
    let r = judge(&path, 0, FRAMES as u32, &mut OurPlanes::new(&path), &opts);
    println!("{}", r.line("residue.bik"));
    for j in &r.frames {
        println!("  {j}");
    }

    // FFmpeg's planes against ours: where its 16-bit values put the residue.
    let mut ours = OurPlanes::new(&path);
    let mut theirs = ReferencePlanes::new(&path, dev_env);
    let mut off = Vec::new();
    for i in 0..FRAMES as u32 {
        let a = ours.frame(i).unwrap().clone();
        let b = theirs
            .frame(i)
            .unwrap_or_else(|e| panic!("FFmpeg, frame {i}: {e}"));
        off.push(differing(&a, b));
    }
    let samples = FRAMES as u64 * (W * H + 2 * (W / 2) * (H / 2)) as u64;
    println!(
        "stock FFmpeg against ours, samples differing a frame: {off:?} of {} a frame \
         ({} of {samples} in all)",
        samples / FRAMES as u64,
        off.iter().sum::<u64>()
    );

    assert_eq!(r.outcome, JudgeOutcome::Judged, "{}", r.line("residue.bik"));
    assert_eq!(r.frames.len(), FRAMES);
    let exact = r.exact_total();
    assert!(
        r.frames.iter().all(|j| j.exact.is_equal()),
        "{} differing pixels against RAD",
        exact.differing
    );
    assert_eq!(off[0], 0, "the raw keyframe is the same under either rule");
    assert!(
        off[1..].iter().all(|&n| n > 0),
        "every residue frame tells the rules apart: {off:?}"
    );
}
