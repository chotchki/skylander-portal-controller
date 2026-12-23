//! The two questions asked of a path before the harness writes there: is it
//! inside a git work tree (what an emulator run produces is game data), and
//! does it overlap a folder that must never be written. The work-tree refusal
//! is from 2.0's capture tool, widened from this repo to any.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};

/// `path` with every existing part resolved through its links; what doesn't
/// exist yet is kept as written. `..` below the deepest existing dir and a
/// dangling link are refused, since neither says where a write would land.
pub fn physical(path: &Path) -> Result<PathBuf> {
    let abs = std::path::absolute(path)?;
    let existing = abs
        .ancestors()
        .find(|a| a.symlink_metadata().is_ok())
        .context("path has no existing ancestor")?;
    let tail = abs.strip_prefix(existing)?;
    if tail.components().any(|c| matches!(c, Component::ParentDir)) {
        bail!(
            "refusing {}: `..` below its deepest existing dir",
            path.display()
        );
    }
    let mut out = existing.canonicalize().with_context(|| {
        format!(
            "refusing {}: {} doesn't resolve (a dangling link?)",
            path.display(),
            existing.display()
        )
    })?;
    if !tail.as_os_str().is_empty() {
        out.push(tail);
    }
    Ok(out)
}

/// The physical form of `path`, refused when it sits inside any git work tree.
/// Every path the harness writes goes through here.
pub fn outside_checkout(path: &Path) -> Result<PathBuf> {
    let target = physical(path)?;
    if let Some(root) = target.ancestors().find(|a| a.join(".git").exists()) {
        bail!(
            "refusing to write {} inside a git work tree ({}): what an emulator run holds is game data",
            path.display(),
            root.display()
        );
    }
    Ok(target)
}

/// Whether one of two physical paths holds the other (or they're the same).
/// Compared by name without regard to case, as the Mac's filesystem does, and
/// by device and inode, which sees through firmlinks.
pub fn overlaps(a: &Path, b: &Path) -> bool {
    holds(a, b) || holds(b, a)
}

fn holds(outer: &Path, inner: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    if lower(inner).starts_with(lower(outer)) {
        return true;
    }
    let Ok(outer) = fs::metadata(outer) else {
        return false;
    };
    inner
        .ancestors()
        .filter_map(|a| fs::metadata(a).ok())
        .any(|m| (m.dev(), m.ino()) == (outer.dev(), outer.ino()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    /// This crate's own dir, inside the worktree the tests run from.
    fn here() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn a_path_inside_a_work_tree_is_refused_however_it_is_spelled() {
        let tmp = tempfile::tempdir().unwrap();
        let link = tmp.path().join("in");
        symlink(here(), &link).unwrap();
        for inside in [
            here(),
            here().join("no-such-dir/shot.png"),
            link.join("state.SAVESTAT.zst"),
        ] {
            let err = outside_checkout(&inside).unwrap_err().to_string();
            assert!(err.contains("git work tree"), "{err}");
        }
        assert!(!here().join("no-such-dir").exists());
        // Any work tree, not just this repo's; a `.git` file marks a worktree.
        let other = tmp.path().join("other");
        fs::create_dir_all(other.join("deep")).unwrap();
        fs::write(other.join(".git"), "gitdir: /elsewhere").unwrap();
        assert!(outside_checkout(&other.join("deep/out")).is_err());
        assert!(outside_checkout(&tmp.path().join("plain/out")).is_ok());
    }

    #[test]
    fn a_dangling_link_and_a_late_dotdot_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dangling = tmp.path().join("dangling");
        symlink(here().join("not-made-yet"), &dangling).unwrap();
        let err = outside_checkout(&dangling).unwrap_err().to_string();
        assert!(err.contains("doesn't resolve"), "{err}");
        let err = outside_checkout(&tmp.path().join("new/../x"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("`..`"), "{err}");
    }

    #[test]
    fn overlap_is_either_direction_and_sees_case() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let real = root.join("Real");
        fs::create_dir_all(real.join("inner")).unwrap();
        fs::create_dir_all(root.join("apart")).unwrap();
        assert!(overlaps(&real, &real));
        assert!(overlaps(&real.join("inner/home"), &real), "inside");
        assert!(overlaps(&root, &real), "around");
        assert!(overlaps(&root.join("real/new"), &real), "by case");
        assert!(!overlaps(&root.join("apart"), &real));
        assert!(!overlaps(&root.join("Real-not"), &real));
    }
}
