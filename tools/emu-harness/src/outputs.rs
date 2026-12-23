//! The files RPCS3 writes for the harness's verbs, found under the isolated
//! home's config dir and copied into a session's output dir. A capture and a
//! state are committed by rename, so one under its final name is whole; a
//! screenshot is created first and written after its encode, so it counts once
//! its bytes end in `IEND`. From 2.0's `outputs.rs`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::paths::outside_checkout;

/// Which kind of file, by where RPCS3 puts it and how its name ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Screenshot,
    Capture,
    SaveState,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Screenshot, Kind::Capture, Kind::SaveState];

    /// The dir under RPCS3's config dir; screenshots and states sit one level
    /// deeper, in a dir per title.
    pub fn dir(self) -> &'static str {
        match self {
            Kind::Screenshot => "screenshots",
            Kind::Capture => "captures",
            Kind::SaveState => "savestates",
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            Kind::Screenshot => ".png",
            Kind::Capture => "_capture.rrc.gz",
            Kind::SaveState => ".SAVESTAT.zst",
        }
    }
}

/// The home's output folders, watched for what a verb makes appear.
#[derive(Debug, Clone)]
pub struct Rpcs3Outputs {
    config_dir: PathBuf,
}

impl Rpcs3Outputs {
    pub fn new(config_dir: impl Into<PathBuf>) -> Self {
        Self {
            config_dir: config_dir.into(),
        }
    }

    pub fn dir(&self, kind: Kind) -> PathBuf {
        self.config_dir.join(kind.dir())
    }

    /// Every file of `kind` there now, a title dir deep. A dir that doesn't
    /// exist yet lists empty.
    pub fn list(&self, kind: Kind) -> BTreeSet<PathBuf> {
        let mut out = BTreeSet::new();
        list_into(&self.dir(kind), kind.suffix(), 2, &mut out);
        out
    }

    /// Waits for a file of `kind` that isn't in `before` and is whole; the
    /// newest-named when several are. A failing `check` ends the wait.
    pub fn wait_new(
        &self,
        kind: Kind,
        before: &BTreeSet<PathBuf>,
        timeout: Duration,
        mut check: impl FnMut() -> Result<()>,
    ) -> Result<PathBuf> {
        let deadline = Instant::now() + timeout;
        loop {
            check()?;
            let fresh = self
                .list(kind)
                .into_iter()
                .filter(|p| !before.contains(p) && is_whole(kind, p))
                .max();
            if let Some(path) = fresh {
                return Ok(path);
            }
            if Instant::now() > deadline {
                bail!(
                    "no new {:?} under {} after {timeout:?} (RPCS3's log says why)",
                    kind,
                    self.dir(kind).display()
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn list_into(dir: &Path, suffix: &str, depth: u32, out: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() && depth > 1 {
            list_into(&path, suffix, depth - 1, out);
        } else if kind.is_file() && entry.file_name().to_string_lossy().ends_with(suffix) {
            out.insert(path);
        }
    }
}

/// The 12 bytes a PNG ends with: `IEND`'s empty chunk and its CRC.
const PNG_END: [u8; 12] = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82];

fn is_whole(kind: Kind, path: &Path) -> bool {
    match kind {
        Kind::Screenshot => {
            fs::read(path).is_ok_and(|b| b.len() > PNG_END.len() && b.ends_with(&PNG_END))
        }
        Kind::Capture | Kind::SaveState => true,
    }
}

/// Copies `file` into `out_dir` under its own name, refusing to write inside a
/// git work tree. The whole destination is checked, so a link already sitting
/// there can't carry the write into one.
pub fn copy_out(file: &Path, out_dir: &Path) -> Result<PathBuf> {
    let name = file.file_name().context("output file has no name")?;
    let copy = outside_checkout(&out_dir.join(name))?;
    if let Some(dir) = copy.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    fs::copy(file, &copy)
        .with_context(|| format!("copying {} to {}", file.display(), copy.display()))?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole_png() -> Vec<u8> {
        [b"not really a picture".as_slice(), &PNG_END].concat()
    }

    #[test]
    fn new_files_are_found_by_kind_a_title_dir_deep_and_only_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let outputs = Rpcs3Outputs::new(tmp.path());
        for kind in Kind::ALL {
            assert!(outputs.list(kind).is_empty());
        }
        let shots = tmp.path().join("screenshots/BLUS00000");
        let states = tmp.path().join("savestates/BLUS00000");
        fs::create_dir_all(&shots).unwrap();
        fs::create_dir_all(&states).unwrap();
        fs::write(shots.join("a_1.png"), whole_png()).unwrap();
        let before = outputs.list(Kind::Screenshot);
        assert_eq!(before.len(), 1);

        let new_shot = shots.join("a_2.png");
        let bytes = whole_png();
        fs::write(&new_shot, &bytes[..bytes.len() - 1]).unwrap();
        let err = outputs
            .wait_new(
                Kind::Screenshot,
                &before,
                Duration::from_millis(150),
                || Ok(()),
            )
            .unwrap_err()
            .to_string();
        assert!(err.contains("no new Screenshot"), "{err}");
        fs::write(&new_shot, bytes).unwrap();
        let found = outputs
            .wait_new(Kind::Screenshot, &before, Duration::from_secs(1), || Ok(()))
            .unwrap();
        assert_eq!(found, new_shot);

        fs::write(states.join("a.SAVESTAT.zst.7xQ.tmp"), b"partial").unwrap();
        assert!(outputs.list(Kind::SaveState).is_empty());
        let state = states.join("a.SAVESTAT.zst");
        fs::write(&state, b"state").unwrap();
        assert_eq!(outputs.list(Kind::SaveState), BTreeSet::from([state]));
    }

    #[test]
    fn a_savestate_and_a_screenshot_are_never_copied_into_a_work_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        for name in ["BLUS00000_1.SAVESTAT.zst", "BLUS00000_shot.png"] {
            let file = tmp.path().join(name);
            fs::write(&file, b"x").unwrap();
            let copy = copy_out(&file, &tmp.path().join("out/run")).unwrap();
            assert_eq!(fs::read(&copy).unwrap(), b"x");

            let inside = here.join("no-such-output");
            let err = copy_out(&file, &inside).unwrap_err().to_string();
            assert!(err.contains("git work tree"), "{err}");
            assert!(!inside.exists());
        }
        // A link already at the destination, pointing into a work tree (a
        // stand-in one: a broken check must not overwrite a real file).
        let file = tmp.path().join("linked.SAVESTAT.zst");
        fs::write(&file, b"x").unwrap();
        let tree = tmp.path().join("tree");
        fs::create_dir_all(tree.join(".git")).unwrap();
        fs::write(tree.join("tracked"), b"mine").unwrap();
        let out = tmp.path().join("out2");
        fs::create_dir_all(&out).unwrap();
        std::os::unix::fs::symlink(tree.join("tracked"), out.join("linked.SAVESTAT.zst")).unwrap();
        let err = copy_out(&file, &out).unwrap_err().to_string();
        assert!(err.contains("git work tree"), "{err}");
        assert_eq!(fs::read(tree.join("tracked")).unwrap(), b"mine");
    }
}
