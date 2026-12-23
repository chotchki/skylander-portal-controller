//! The texture decoder over every character archive of a real Giants disc
//! dump. Ignored by default; the dump is only read. `DISC_GIANTS_DUMP` (the
//! folder holding `PS3_GAME`) comes from the environment, else the workspace's
//! `.env.dev` (`crates/disc-reader/README.md` gives the command). Counts only:
//! nothing decoded is written anywhere.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use skylander_disc_formats::FormatError;
use skylander_disc_formats::iga::Archive;
use skylander_disc_formats::igz::layouts::{Image2, read_all};
use skylander_disc_formats::igz::{Igz, MAGIC};
use skylander_disc_formats::texture::{Format, Texture, level_dim};

/// `PS3_GAME/USRDIR/character` under `DISC_GIANTS_DUMP`.
fn character_dir() -> PathBuf {
    let key = "DISC_GIANTS_DUMP";
    let dotenv = || {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.env.dev");
        let text = fs::read_to_string(path).ok()?;
        text.lines().find_map(|line| {
            let (k, v) = line.trim().split_once('=')?;
            (k.trim() == key).then(|| v.trim().trim_matches('"').to_owned())
        })
    };
    let root = std::env::var(key)
        .ok()
        .or_else(dotenv)
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| panic!("set {key} (in the environment or the workspace's .env.dev)"));
    let dir = Path::new(&root).join("PS3_GAME/USRDIR/character");
    assert!(dir.is_dir(), "no PS3_GAME/USRDIR/character under {root}");
    dir
}

#[derive(Default)]
struct Census {
    igz: usize,
    images: usize,
    decoded: usize,
    levels: usize,
    /// Decoded images by the disc's format name.
    by_format: BTreeMap<&'static str, usize>,
    /// Refused images by format name and reason.
    refused: BTreeMap<(String, String), usize>,
    /// Each mipped format's levels beside the level above.
    mips: BTreeMap<&'static str, Mips>,
    /// Single-level images that are one colour all over, by format.
    flat_single: BTreeMap<&'static str, usize>,
    /// L8 images whose rows all read the same.
    l8_even_rows: usize,
}

/// Sums of [`mip_distance`] over `pairs` levels.
#[derive(Default)]
struct Mips {
    pairs: usize,
    near: f64,
    mirrored: f64,
}

impl Census {
    /// One archive: every `igImage2` of every IGZ entry, read and every level
    /// decoded. A container that won't read fails the test.
    fn take(&mut self, path: &Path) {
        let name = path.display();
        let bytes = fs::read(path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let archive = Archive::parse(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        for entry in archive.entries() {
            let data = archive
                .read(entry)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            if !data.starts_with(MAGIC) {
                continue;
            }
            let igz = Igz::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
            self.igz += 1;
            for (i, image) in read_all::<Image2>(&igz) {
                self.images += 1;
                let format = image.as_ref().ok().and_then(Image2::format_name);
                match image.and_then(|_| decode(&igz, i)) {
                    Ok((texture, levels)) => {
                        self.decoded += 1;
                        self.levels += levels.len();
                        let format = format.expect("a decoded image has a known format");
                        self.look(&texture, format, &levels);
                        *self.by_format.entry(format).or_default() += 1;
                    }
                    Err(e) => {
                        let why = format!("{}: {}", e.field, e.kind);
                        let format = format.unwrap_or("unknown").to_owned();
                        *self.refused.entry((format, why)).or_default() += 1;
                    }
                }
            }
        }
    }

    /// What the pixels themselves show, so a decode that is only the right
    /// length doesn't pass: how near each level is to the one above it halved
    /// (levels under 4 texels a side left out), and an L8's rows. A linear
    /// image has one level, so all it shows here is that it isn't one flat
    /// colour; its blocks go through the same decoder.
    fn look(&mut self, t: &Texture, format: &'static str, levels: &[Vec<u8>]) {
        if t.format == Format::R8Unorm {
            let row = t.width as usize * 4;
            let same = levels[0].chunks(row).all(|r| r == &levels[0][..row]);
            self.l8_even_rows += usize::from(same);
            return;
        }
        if levels.len() == 1 {
            let texels = levels[0].as_chunks::<4>().0;
            let flat = texels.iter().all(|t| t == &texels[0]);
            *self.flat_single.entry(format).or_default() += usize::from(flat);
        }
        let dims = |l: usize| {
            let side = |side| level_dim(side, l as u32) as usize;
            (side(t.width), side(t.height))
        };
        for (l, pair) in levels.windows(2).enumerate() {
            let (big, small) = (dims(l), dims(l + 1));
            if small.0 < 4 || small.1 < 4 {
                break;
            }
            let mips = self.mips.entry(format).or_default();
            mips.pairs += 1;
            mips.near += mip_distance(&pair[0], big, &pair[1], small, false);
            mips.mirrored += mip_distance(&pair[0], big, &pair[1], small, true);
        }
    }

    fn add(&mut self, other: Self) {
        self.l8_even_rows += other.l8_even_rows;
        for (k, n) in other.flat_single {
            *self.flat_single.entry(k).or_default() += n;
        }
        for (k, m) in other.mips {
            let mips = self.mips.entry(k).or_default();
            mips.pairs += m.pairs;
            mips.near += m.near;
            mips.mirrored += m.mirrored;
        }
        self.igz += other.igz;
        self.images += other.images;
        self.decoded += other.decoded;
        self.levels += other.levels;
        for (k, n) in other.by_format {
            *self.by_format.entry(k).or_default() += n;
        }
        for (k, n) in other.refused {
            *self.refused.entry(k).or_default() += n;
        }
    }
}

/// Untiles the image and decodes each level to RGBA8.
fn decode(igz: &Igz<'_>, image: usize) -> Result<(Texture, Vec<Vec<u8>>), FormatError> {
    let t = Texture::read(igz, image)?;
    let mut levels = Vec::with_capacity(t.levels.len());
    for level in 0..t.levels.len() {
        let rgba = t.rgba8(level)?;
        let (w, h) = (
            level_dim(t.width, level as u32),
            level_dim(t.height, level as u32),
        );
        assert_eq!(rgba.len(), w as usize * h as usize * 4);
        levels.push(rgba);
    }
    Ok((t, levels))
}

/// How far `small` is from `big` halved (each texel against the mean of the
/// four it covers), a channel's mean difference out of 255; `mirrored` reads
/// `small` from its far corner instead.
fn mip_distance(
    big: &[u8],
    (bw, bh): (usize, usize),
    small: &[u8],
    (w, h): (usize, usize),
    mirrored: bool,
) -> f64 {
    let mut sum = 0u64;
    for y in 0..h {
        for x in 0..w {
            let at = if mirrored {
                (h - 1 - y) * w + (w - 1 - x)
            } else {
                y * w + x
            };
            let (x1, y1) = ((2 * x + 1).min(bw - 1), (2 * y + 1).min(bh - 1));
            for c in 0..4 {
                let four: u32 = [(2 * x, 2 * y), (x1, 2 * y), (2 * x, y1), (x1, y1)]
                    .iter()
                    .map(|&(x, y)| u32::from(big[(y * bw + x) * 4 + c]))
                    .sum();
                sum += u64::from((four / 4).abs_diff(u32::from(small[at * 4 + c])));
            }
        }
    }
    sum as f64 / (w * h * 4) as f64
}

#[test]
#[ignore = "reads the Giants dump at DISC_GIANTS_DUMP"]
fn every_character_texture_decodes() {
    let mut paths: Vec<PathBuf> = fs::read_dir(character_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "bld" || e == "arc"))
        .collect();
    paths.sort();

    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let mut census = Census::default();
    std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut c = Census::default();
                    while let Some(path) = paths.get(next.fetch_add(1, Ordering::Relaxed)) {
                        c.take(path);
                    }
                    c
                })
            })
            .collect();
        for w in workers {
            census.add(w.join().unwrap());
        }
    });

    println!(
        "{} archives, {} IGZ, {} igImage2: {} decoded ({} levels), {} refused",
        paths.len(),
        census.igz,
        census.images,
        census.decoded,
        census.levels,
        census.refused.values().sum::<usize>()
    );
    println!("decoded by format: {:?}", census.by_format);
    println!("refused: {:?}", census.refused);
    for (format, m) in &census.mips {
        let mean = |sum: f64| sum / m.pairs as f64;
        println!(
            "{format}: {} levels beside the one above, {:.2} of 255 apart, {:.2} mirrored",
            m.pairs,
            mean(m.near),
            mean(m.mirrored)
        );
    }
    println!("flat single-level images: {:?}", census.flat_single);
    println!("L8 with every row the same: {}", census.l8_even_rows);
    // Every one decodes: a refusal shows above by format and reason.
    assert!(census.refused.is_empty(), "{:?}", census.refused);
    assert_eq!(census.decoded, census.images);
    // The known disc's counts, so a walk that skips archives, entries or
    // objects doesn't pass on what's left.
    assert_eq!(
        (paths.len(), census.igz, census.images, census.levels),
        (227, 2122, 4527, 20044)
    );
    assert_eq!(
        census.by_format,
        BTreeMap::from([
            ("dxt1_big_ps3", 20),
            ("dxt1_tile_big_ps3", 1283),
            ("dxt5_big_ps3", 1056),
            ("dxt5_tile_big_ps3", 2158),
            ("l8_tile_big_ps3", 10),
        ])
    );
    // And they decode to pictures: a level looks like the one above it halved
    // (3.7 to 4.1 of 255 apart here, about 24 with the level mirrored), and the
    // L8 ramps are two equal rows once unswizzled.
    assert_eq!(census.mips.len(), 2, "both tiled DXT formats carry mips");
    for (format, m) in &census.mips {
        assert!(m.near < 6.0 * m.pairs as f64, "{format}");
        assert!(m.near * 3.0 < m.mirrored, "{format}");
    }
    assert_eq!(census.l8_even_rows, 10);
    for linear in ["dxt1_big_ps3", "dxt5_big_ps3"] {
        assert_eq!(census.flat_single[linear], 0, "{linear}: a flat image");
    }
}
