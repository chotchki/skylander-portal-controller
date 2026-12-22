//! The texture decoder over every character archive of a real Giants disc
//! dump. Ignored by default; the dump is only read. `DISC_GIANTS_DUMP` (the
//! folder holding `PS3_GAME`) comes from the environment, else the workspace's
//! `.env.dev` (`crates/disc-reader/README.md` gives the command). Counts only:
//! nothing decoded is written anywhere.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use skylander_disc_formats::iga::Archive;
use skylander_disc_formats::igz::layouts::{Image2, read_all};
use skylander_disc_formats::igz::{Igz, MAGIC};
use skylander_disc_formats::texture::{Texture, level_dim};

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
                    Ok(levels) => {
                        self.decoded += 1;
                        self.levels += levels;
                        *self
                            .by_format
                            .entry(format.expect("a decoded image has a known format"))
                            .or_default() += 1;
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

    fn add(&mut self, other: Self) {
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

/// Untiles the image and decodes each level to RGBA8; the level count.
fn decode(igz: &Igz<'_>, image: usize) -> Result<usize, skylander_disc_formats::FormatError> {
    let t = Texture::read(igz, image)?;
    for level in 0..t.levels.len() {
        let rgba = t.rgba8(level)?;
        let (w, h) = (
            level_dim(t.width, level as u32),
            level_dim(t.height, level as u32),
        );
        assert_eq!(rgba.len(), w as usize * h as usize * 4);
    }
    Ok(t.levels.len())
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
}
