//! Proof that a session left the real RPCS3 folders alone: every entry under
//! them with its size and mtime, taken before the emulator spawns and compared
//! when the session ends. From 2.0's `snapshot.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    size: u64,
    modified: Option<SystemTime>,
    /// Hex, for a file when hashing was asked for.
    sha256: Option<String>,
}

/// What some folders held at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    dirs: Vec<PathBuf>,
    hashed: bool,
    entries: BTreeMap<PathBuf, Entry>,
}

impl Listing {
    /// Walks `dirs`, through links too: a folder moved to another disk and
    /// linked back is still the user's. A missing dir lists as empty; one that
    /// can't be read is an error. `hash` reads every file, which over the real
    /// folders is tens of GiB.
    pub fn take(dirs: &[PathBuf], hash: bool) -> Result<Self> {
        let mut entries = BTreeMap::new();
        let mut entered = BTreeSet::new();
        for dir in dirs {
            walk(dir, hash, &mut entered, &mut entries)?;
        }
        Ok(Self {
            dirs: dirs.to_vec(),
            hashed: hash,
            entries,
        })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The same folders listed again, the same way.
    pub fn again(&self) -> Result<Self> {
        Self::take(&self.dirs, self.hashed)
    }

    /// Each entry that differs in `after`, named with what differs; empty when
    /// nothing does.
    pub fn diff(&self, after: &Listing) -> Vec<String> {
        let mut out = Vec::new();
        for (path, was) in &self.entries {
            let path_shown = path.display();
            let Some(now) = after.entries.get(path) else {
                out.push(format!("removed {path_shown}"));
                continue;
            };
            let mut what = Vec::new();
            if was.size != now.size {
                what.push(format!("size {} -> {}", was.size, now.size));
            }
            if was.modified != now.modified {
                what.push("mtime".to_owned());
            }
            if was.sha256 != now.sha256 {
                what.push("contents".to_owned());
            }
            if !what.is_empty() {
                out.push(format!("changed {path_shown} ({})", what.join(", ")));
            }
        }
        for path in after.entries.keys() {
            if !self.entries.contains_key(path) {
                out.push(format!("added {}", path.display()));
            }
        }
        out
    }
}

/// `entered` holds each dir walked, by device and inode, so a link that loops
/// back ends there.
fn walk(
    path: &Path,
    hash: bool,
    entered: &mut BTreeSet<(u64, u64)>,
    out: &mut BTreeMap<PathBuf, Entry>,
) -> Result<()> {
    let listing = || format!("listing {}", path.display());
    let mut meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).with_context(listing),
    };
    // A link is what it points at; a dangling one is only itself.
    if meta.file_type().is_symlink() {
        meta = fs::metadata(path).unwrap_or(meta);
    }
    let sha256 = if hash && meta.is_file() {
        Some(sha256_file(path)?)
    } else {
        None
    };
    out.insert(
        path.to_path_buf(),
        Entry {
            size: meta.len(),
            modified: meta.modified().ok(),
            sha256,
        },
    );
    if meta.is_dir() && entered.insert((meta.dev(), meta.ino())) {
        for entry in fs::read_dir(path).with_context(listing)? {
            walk(&entry?.path(), hash, entered, out)?;
        }
    }
    Ok(())
}

/// The file's SHA-256, hex, read in pieces.
pub(crate) fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).with_context(|| format!("reading {}", path.display()))?;
    let mut sha = Sha256::new();
    io::copy(&mut file, &mut sha).with_context(|| format!("reading {}", path.display()))?;
    Ok(sha.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        tmp: tempfile::TempDir,
        dirs: [PathBuf; 2],
    }

    impl Fixture {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let dirs = [tmp.path().join("config"), tmp.path().join("cache")];
            fs::create_dir_all(dirs[0].join("dev_hdd0")).unwrap();
            fs::write(dirs[0].join("dev_hdd0/save"), "abc").unwrap();
            fs::write(dirs[0].join("config.yml"), "a").unwrap();
            Self { tmp, dirs }
        }

        fn save(&self) -> PathBuf {
            self.dirs[0].join("dev_hdd0/save")
        }

        fn take(&self, hash: bool) -> Listing {
            Listing::take(&self.dirs, hash).unwrap()
        }

        /// The lines `after` differs by, after `change`.
        fn changed_by(&self, hash: bool, change: impl FnOnce(&Self)) -> Vec<String> {
            let before = self.take(hash);
            assert_eq!(before.diff(&before.again().unwrap()), Vec::<String>::new());
            change(self);
            before.diff(&before.again().unwrap())
        }
    }

    fn set_mtime(path: &Path, to: SystemTime) {
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(to)
            .unwrap();
    }

    fn mtime(path: &Path) -> SystemTime {
        fs::metadata(path).unwrap().modified().unwrap()
    }

    fn line_for<'a>(diff: &'a [String], end: &str) -> &'a str {
        diff.iter()
            .find(|l| l.contains(end))
            .unwrap_or_else(|| panic!("nothing about {end} in {diff:?}"))
    }

    #[test]
    fn an_added_file_is_caught_and_named() {
        let fx = Fixture::new();
        let diff = fx.changed_by(false, |fx| {
            fs::write(fx.dirs[0].join("dev_hdd0/new"), "x").unwrap();
        });
        assert!(
            line_for(&diff, "dev_hdd0/new").starts_with("added "),
            "{diff:?}"
        );
    }

    #[test]
    fn a_removed_file_is_caught_and_named() {
        let fx = Fixture::new();
        let diff = fx.changed_by(false, |fx| fs::remove_file(fx.save()).unwrap());
        assert!(
            line_for(&diff, "dev_hdd0/save").starts_with("removed "),
            "{diff:?}"
        );
    }

    #[test]
    fn a_changed_size_alone_is_caught_and_named() {
        let fx = Fixture::new();
        let diff = fx.changed_by(false, |fx| {
            let was = mtime(&fx.save());
            fs::write(fx.save(), "abcd").unwrap();
            set_mtime(&fx.save(), was);
        });
        let line = line_for(&diff, "dev_hdd0/save");
        assert!(line.ends_with("(size 3 -> 4)"), "{line}");
    }

    #[test]
    fn a_changed_mtime_alone_is_caught_and_named() {
        let fx = Fixture::new();
        let diff = fx.changed_by(false, |fx| {
            let later = mtime(&fx.save()) + std::time::Duration::from_secs(2);
            set_mtime(&fx.save(), later);
        });
        assert_eq!(diff.len(), 1, "{diff:?}");
        assert!(diff[0].ends_with("dev_hdd0/save (mtime)"), "{diff:?}");
    }

    #[test]
    fn hashing_is_what_catches_same_size_same_mtime() {
        let rewrite = |fx: &Fixture| {
            let was = mtime(&fx.save());
            fs::write(fx.save(), "xyz").unwrap();
            set_mtime(&fx.save(), was);
        };
        let fx = Fixture::new();
        assert_eq!(fx.changed_by(false, rewrite), Vec::<String>::new());
        let fx = Fixture::new();
        let diff = fx.changed_by(true, rewrite);
        assert!(
            line_for(&diff, "dev_hdd0/save").ends_with("(contents)"),
            "{diff:?}"
        );
    }

    #[test]
    fn a_folder_that_appears_is_caught_and_a_link_is_followed() {
        let fx = Fixture::new();
        let diff = fx.changed_by(false, |fx| {
            fs::create_dir_all(&fx.dirs[1]).unwrap();
        });
        assert!(line_for(&diff, "cache").starts_with("added "), "{diff:?}");

        let outside = fx.tmp.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, fx.dirs[0].join("link")).unwrap();
        // A link back up, which a walk must not go round forever.
        std::os::unix::fs::symlink(&fx.dirs[0], outside.join("loop")).unwrap();
        let diff = fx.changed_by(false, |_| fs::write(outside.join("f"), "x").unwrap());
        assert!(line_for(&diff, "link/f").starts_with("added "), "{diff:?}");
    }

    #[test]
    fn a_listed_folder_that_is_itself_a_link_is_walked() {
        let fx = Fixture::new();
        let alias = fx.tmp.path().join("alias");
        std::os::unix::fs::symlink(&fx.dirs[0], &alias).unwrap();
        let before = Listing::take(std::slice::from_ref(&alias), false).unwrap();
        fs::write(fx.save(), "longer").unwrap();
        let diff = before.diff(&before.again().unwrap());
        assert!(
            line_for(&diff, "alias/dev_hdd0/save").starts_with("changed "),
            "{diff:?}"
        );
    }
}
