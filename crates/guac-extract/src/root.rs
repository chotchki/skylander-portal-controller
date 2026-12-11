//! Where extracted files go (design decision 5), and the refusal that keeps
//! them out of any git checkout.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use crate::error::{ExtractError, Result};
use allowed::Allowed;

/// How the extract root is chosen. The caller picks by its own build: a dev
/// build of guacamole has its data root inside the checkout, so it can't
/// derive one from it.
#[derive(Debug, Clone)]
pub enum RootMode {
    /// `extract/` under guacamole's data root. `GUAC_EXTRACT_DIR` is ignored.
    Release { data_root: PathBuf },
    /// `GUAC_EXTRACT_DIR`'s value, required: no default.
    Dev { extract_dir: Option<OsString> },
}

/// An extract root that was outside every git working tree it's checked
/// against when it was resolved. The only way to get one is through that check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractRoot {
    path: PathBuf,
    /// Release only: the data root, where the walk for a `.git` stops (AB.18).
    ceiling: Option<PathBuf>,
}

impl ExtractRoot {
    /// Release refuses only a `.git` at or below the data root: the OS data
    /// dir is never inside this repo, which is what the refusal protects, and
    /// a home folder kept under git (`git init ~`) mustn't block every Giants
    /// pick (openspec AB.18). Dev refuses one in any ancestor.
    pub fn resolve(mode: RootMode) -> Result<Self> {
        match mode {
            RootMode::Release { data_root } => {
                let ceiling = absolute(&data_root)?;
                Self::check(ceiling.join("extract"), Some(ceiling))
            }
            RootMode::Dev { extract_dir } => match extract_dir {
                Some(dir) if !dir.is_empty() => Self::checked(PathBuf::from(dir)),
                _ => Err(ExtractError::NoExtractDir),
            },
        }
    }

    /// Makes `path` absolute and refuses it inside any git working tree.
    pub fn checked(path: impl AsRef<Path>) -> Result<Self> {
        Self::check(absolute(path.as_ref())?, None)
    }

    fn check(path: PathBuf, ceiling: Option<PathBuf>) -> Result<Self> {
        let root = Self { path, ceiling };
        root.ensure_outside_checkouts()?;
        Ok(root)
    }

    /// The check again, as it was resolved: at use, since the root may have
    /// been resolved long before.
    pub(crate) fn ensure_outside_checkouts(&self) -> Result<()> {
        match git_tree_within(&self.path, self.ceiling.as_deref()) {
            Some(repo) => Err(ExtractError::InCheckout {
                root: self.path.clone(),
                repo,
            }),
            None => Ok(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Where an unknown-dump report goes: beside the root (its parent).
    pub fn report_dir(&self) -> &Path {
        self.path.parent().unwrap_or(&self.path)
    }
}

/// `path` made absolute with `.` and `..` folded by text, which a symlinked
/// parent makes a different folder from the one the kernel reaches: for the
/// extract root, whose folders guac-extract makes itself.
pub(crate) fn absolute(path: &Path) -> Result<PathBuf> {
    Ok(normalize(
        &std::path::absolute(path).map_err(ExtractError::io(path))?,
    ))
}

/// The nearest folder at or above `path` holding a `.git` (a repo's dir, or a
/// worktree's or submodule's file), looked for both along `path` as written and
/// along its resolved form, so a symlink into a checkout is caught too. `path`
/// needn't exist.
pub fn enclosing_git_tree(path: &Path) -> Option<PathBuf> {
    git_tree_within(path, None)
}

/// The nearest folder at or above `path` that is a disc dump, one holding
/// `PS3_GAME/PARAM.SFO` (the file [`crate::dump`] identifies a dump by),
/// looked for along `path` as written and resolved as [`enclosing_git_tree`]
/// does. `path` needn't exist. A folder of dumps that isn't one itself
/// (`game_discs/`) isn't found: [`dumps_folder`] guards that one, for a movie
/// read from one of its dumps.
pub fn enclosing_dump(path: &Path) -> Option<PathBuf> {
    let find = |p: &Path| p.ancestors().find(|d| is_dump(d)).map(Path::to_path_buf);
    find(path).or_else(|| find(&resolved(path)?))
}

/// The mark of a dump is the file [`crate::dump`] reads its title from.
fn is_dump(dir: &Path) -> bool {
    dir.join("PS3_GAME").join("PARAM.SFO").is_file()
}

/// The dump a movie at `physical` (a path [`resolved`] already) is read
/// from: the OUTERMOST folder on that path holding `PS3_GAME/PARAM.SFO`,
/// walked along that path alone, since the kernel reads the movie there and
/// not where a link's spelling says. Outermost, since a marker nested inside
/// a dump would put the folder of dumps inside the dump and leave the outer
/// dump's own folder writable.
pub(crate) fn dump_of(physical: &Path) -> Option<PathBuf> {
    physical
        .ancestors()
        .filter(|d| is_dump(d))
        .last()
        .map(Path::to_path_buf)
}

/// The folder holding the dump `dump` (physical, [`dump_of`]'s), which a
/// conversion of a movie read from that dump may not write under (openspec
/// AW.155): the dump's parent, widened once to the parent's own parent when
/// that holds another dump beside the parent (a child that is a dump, or has
/// one as a direct child: a title folder with its dump a level down, Spyro's
/// Adventure's shape in RPCS3's `game_discs/`).
///
/// A folder [`off_limits`] is never the answer and never listed: `None` when
/// the parent is one, asked before anything is listed, and no widening into
/// a grandparent that is one ([`Allowed`] keeps that order). Otherwise the
/// only folders listed are the grandparent and each of its children, links
/// not followed, so nothing unrelated to the input is looked into. With
/// `None` the dump's own marker still guards it ([`enclosing_dump`]).
pub(crate) fn dumps_folder(dump: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let parent = Allowed::new(dump.parent()?, home)?;
    let wide = (parent.path().parent())
        .and_then(|g| Allowed::new(g, home))
        .filter(|g| holds_another_dump(g, parent.path()));
    Some(wide.unwrap_or(parent).path().to_path_buf())
}

/// In a module of its own so its field is private there: [`Allowed::new`] is
/// the only way to make one, which the compiler enforces (openspec AW.215).
mod allowed {
    use std::path::Path;

    /// A folder [`off_limits`](super::off_limits) passed: the only kind
    /// [`dumps_folder`](super::dumps_folder) answers and
    /// [`holds_another_dump`](super::holds_another_dump) lists, so no order
    /// of calls lists home or a folder holding it. Its real child folders
    /// can't be either, since a child holding home makes its parent hold it;
    /// a link isn't followed.
    pub(super) struct Allowed<'a>(&'a Path);

    impl<'a> Allowed<'a> {
        pub(super) fn new(dir: &'a Path, home: Option<&Path>) -> Option<Self> {
            (!super::off_limits(dir, home)).then_some(Self(dir))
        }

        pub(super) fn path(&self) -> &'a Path {
            self.0
        }
    }
}

/// A folder that is never a folder of dumps: a filesystem root (no parent,
/// or on unix a device of its own, a mount point), the home folder or a
/// folder holding it ([`holds_home`]). Taking one would refuse a whole disk
/// or a whole home.
fn off_limits(dir: &Path, home: Option<&Path>) -> bool {
    if home.is_some_and(|h| holds_home(dir, h)) {
        return true;
    }
    let Some(parent) = dir.parent() else {
        return true;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let dev = |p: &Path| std::fs::metadata(p).ok().map(|m| m.dev());
        if let (Some(a), Some(b)) = (dev(dir), dev(parent)) {
            return a != b;
        }
    }
    let _ = parent;
    false
}

/// Whether `dir` is `home` or holds it, in any spelling: by text, or (unix)
/// by home's device and inode found at `dir` joined with the part of home
/// below one of its ancestors. macOS's `realpath` keeps the Data volume's
/// firmlink spelling (`/System/Volumes/Data/...`), so one folder has two
/// physical spellings, and the Data volume's root holds home without being
/// any ancestor of home's spelling (it shares `/`'s device, a different
/// inode). Only paths named like home under `dir` are stat-ed, nothing is
/// listed. A link under `dir` leading to home counts as holding it: the
/// cautious side, no folder rule, the dump's marker still guarding the dump.
fn holds_home(dir: &Path, home: &Path) -> bool {
    if home.starts_with(dir) {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let id = |p: &Path| std::fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
        if let Some(h) = id(home) {
            return home
                .ancestors()
                .filter_map(|a| home.strip_prefix(a).ok())
                .any(|rest| id(&dir.join(rest)) == Some(h));
        }
    }
    false
}

/// Whether `grand` has a child other than `parent` that is a dump or holds
/// one as a direct child. Real folders only (a link isn't followed); a
/// folder that can't be listed counts as holding none.
fn holds_another_dump(grand: &Allowed<'_>, parent: &Path) -> bool {
    let folders = |dir: &Path| -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .collect()
    };
    folders(grand.path())
        .into_iter()
        .filter(|c| c.file_name() != parent.file_name())
        .any(|c| is_dump(&c) || folders(&c).iter().any(|x| is_dump(x)))
}

/// [`enclosing_git_tree`], looking no higher than `ceiling` (itself included)
/// when there is one: along `path` as written up to `ceiling` as written, and
/// along their resolved forms. The resolved ceiling is the ceiling's parent
/// resolved plus its own name, so a symlink at or below it (the ceiling
/// itself, or a folder under it) that leads out from under it gets every
/// ancestor of where it leads checked: otherwise `extract/` linked into a
/// checkout would pass.
fn git_tree_within(path: &Path, ceiling: Option<&Path>) -> Option<PathBuf> {
    let has_git = |dir: &Path| dir.join(".git").symlink_metadata().is_ok();
    let find = |path: &Path, ceiling: Option<&Path>| {
        path.ancestors()
            .take_while(|a| ceiling.is_none_or(|c| a.starts_with(c)))
            .find(|a| has_git(a))
            .map(Path::to_path_buf)
    };
    find(path, ceiling).or_else(|| {
        let path = resolved(path)?;
        let ceiling = ceiling
            .and_then(|c| Some(resolved(c.parent()?)?.join(c.file_name()?)))
            .filter(|c| path.starts_with(c));
        find(&path, ceiling.as_deref())
    })
}

/// Drops `.` and folds `..` lexically, so the ancestor walk sees real names.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// `path` with its longest existing prefix canonicalized and the rest appended.
pub(crate) fn resolved(path: &Path) -> Option<PathBuf> {
    let mut rest = Vec::new();
    let mut base = path;
    loop {
        if let Ok(canon) = base.canonicalize() {
            return Some(rest.iter().rev().fold(canon, |p, c| p.join(c)));
        }
        rest.push(base.file_name()?);
        base = base.parent()?;
    }
}

/// Refuses a root inside the dump or a dump inside the root: the first would
/// write into the dump, the second could delete from it when a stale identity
/// dir is rebuilt. On unix, by (dev, inode) as well as by path: macOS
/// `realpath` keeps a firmlink spelling (`/System/Volumes/Data/...`), so two
/// spellings of one folder can differ as strings.
pub(crate) fn check_disjoint(root: &ExtractRoot, dump: &Path) -> Result<()> {
    let overlap = || ExtractError::OverlapsDump {
        root: root.path().to_path_buf(),
        dump: dump.to_path_buf(),
    };
    let r = resolved(root.path()).ok_or_else(overlap)?;
    let d = dump
        .canonicalize()
        .map_err(|e| ExtractError::unreadable(dump, e))?;
    if r.starts_with(&d) || d.starts_with(&r) {
        return Err(overlap());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let id = |p: &Path| std::fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
        let dump_id = id(&d).ok_or_else(overlap)?;
        if r.ancestors().filter_map(id).any(|a| a == dump_id) {
            return Err(overlap());
        }
        if let Some(root_id) = id(&r)
            && d.ancestors().filter_map(id).any(|a| a == root_id)
        {
            return Err(overlap());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_without_the_variable_is_refused() {
        for extract_dir in [None, Some(OsString::new())] {
            assert!(matches!(
                ExtractRoot::resolve(RootMode::Dev { extract_dir }),
                Err(ExtractError::NoExtractDir)
            ));
        }
    }

    #[test]
    fn release_is_extract_under_the_data_root() {
        let tmp = tempfile::tempdir().unwrap();
        let root = ExtractRoot::resolve(RootMode::Release {
            data_root: tmp.path().join("guacamole"),
        })
        .unwrap();
        assert_eq!(root.path(), tmp.path().join("guacamole/extract"));
        assert_eq!(root.report_dir(), tmp.path().join("guacamole"));
    }

    #[test]
    fn a_worktree_git_file_counts() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join(".git"), "gitdir: elsewhere\n").unwrap();
        let err = ExtractRoot::checked(tmp.path().join("a/b")).unwrap_err();
        assert!(matches!(err, ExtractError::InCheckout { .. }), "{err}");
    }

    /// AB.18: release looks for a `.git` no higher than the data root, dev in
    /// every ancestor.
    #[test]
    fn release_stops_at_the_data_root_and_dev_does_not() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(home.join(".git")).unwrap();
        let data_root = home.join("Library/Application Support/guacamole");
        let release = || {
            ExtractRoot::resolve(RootMode::Release {
                data_root: data_root.clone(),
            })
        };
        assert_eq!(release().unwrap().path(), data_root.join("extract"));
        let dev = ExtractRoot::resolve(RootMode::Dev {
            extract_dir: Some(data_root.join("extract").into()),
        });
        match dev.unwrap_err() {
            ExtractError::InCheckout { repo, .. } => assert_eq!(repo, home),
            other => panic!("{other}"),
        }
        assert!(ExtractRoot::checked(data_root.join("extract")).is_err());

        for at in [data_root.clone(), data_root.join("extract")] {
            std::fs::create_dir_all(&at).unwrap();
            std::fs::write(at.join(".git"), "gitdir: elsewhere\n").unwrap();
            match release().unwrap_err() {
                ExtractError::InCheckout { repo, .. } => assert_eq!(repo, at),
                other => panic!("{other}"),
            }
            std::fs::remove_file(at.join(".git")).unwrap();
        }
        release().unwrap();
    }

    /// AB.18's review: the release walk stops at the data root only while the
    /// root's real folder is under the data root's. A symlink at or below the
    /// data root that leads elsewhere (`extract/` itself, or the data root)
    /// gets every ancestor checked, so neither can point into a checkout.
    #[cfg(unix)]
    #[test]
    fn a_release_root_symlinked_out_of_the_data_root_gets_the_full_walk() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        let in_repo = repo.join("dev-data/guacamole/extract");
        std::fs::create_dir_all(&in_repo).unwrap();
        let repo_canon = repo.canonicalize().unwrap();
        let release = |data_root: &Path| {
            ExtractRoot::resolve(RootMode::Release {
                data_root: data_root.to_path_buf(),
            })
        };
        let refused_by_repo = |r: Result<ExtractRoot>| match r {
            Err(ExtractError::InCheckout { repo: found, .. }) => assert_eq!(found, repo_canon),
            other => panic!("{other:?}"),
        };

        // `extract/` a symlink into the checkout.
        let data_root = tmp.path().join("support/guacamole");
        std::fs::create_dir_all(&data_root).unwrap();
        symlink(&in_repo, data_root.join("extract")).unwrap();
        refused_by_repo(release(&data_root));

        // The data root itself a symlink into the checkout.
        let linked = tmp.path().join("support/linked");
        symlink(repo.join("dev-data/guacamole"), &linked).unwrap();
        refused_by_repo(release(&linked));

        // Swapped in after the resolve: refused at use.
        let later = tmp.path().join("support/later");
        std::fs::create_dir_all(&later).unwrap();
        let root = release(&later).unwrap();
        symlink(&in_repo, later.join("extract")).unwrap();
        refused_by_repo(root.ensure_outside_checkouts().map(|()| root.clone()));

        // A symlink out of the data root to a folder in no checkout is fine,
        // and so is one that stays under the data root with the home in git.
        let elsewhere = tmp.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let out = tmp.path().join("support/out");
        std::fs::create_dir_all(&out).unwrap();
        symlink(&elsewhere, out.join("extract")).unwrap();
        release(&out).unwrap();
        let home = tmp.path().join("home");
        let inner = home.join("Library/Application Support/guacamole");
        std::fs::create_dir_all(home.join(".git")).unwrap();
        std::fs::create_dir_all(inner.join("cache")).unwrap();
        symlink(inner.join("cache"), inner.join("extract")).unwrap();
        release(&inner).unwrap();
    }

    /// A dump is the folder holding `PS3_GAME/PARAM.SFO`, found from a path
    /// under it as written (folders not made yet included) and through a link
    /// into it; a folder holding dumps is not one.
    #[cfg(unix)]
    #[test]
    fn a_dump_is_found_as_written_and_through_a_link() {
        let tmp = tempfile::tempdir().unwrap();
        let dump = tmp.path().join("discs/dump");
        std::fs::create_dir_all(dump.join("PS3_GAME/USRDIR")).unwrap();
        std::fs::write(dump.join("PS3_GAME/PARAM.SFO"), b"").unwrap();
        assert_eq!(
            enclosing_dump(&dump.join("PS3_GAME/USRDIR/not/yet/x")),
            Some(dump.clone())
        );
        let outside = tmp.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(dump.join("PS3_GAME"), outside.join("link")).unwrap();
        assert_eq!(
            enclosing_dump(&outside.join("link/x")),
            Some(dump.canonicalize().unwrap())
        );
        assert_eq!(enclosing_dump(&tmp.path().join("discs/x")), None);
        assert_eq!(enclosing_dump(&outside.join("x")), None);
    }

    fn make_dump(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir.join("PS3_GAME")).unwrap();
        std::fs::write(dir.join("PS3_GAME/PARAM.SFO"), b"").unwrap();
        dir.canonicalize().unwrap()
    }

    /// AW.155's folder of dumps: the dump's parent, widened once when the
    /// grandparent holds another dump beside the parent, directly or a level
    /// down; never the home folder, a folder holding it or a filesystem root.
    #[test]
    fn the_folder_of_dumps_is_the_parent_widened_once() {
        let tmp = tempfile::tempdir().unwrap();
        let t = tmp.path().canonicalize().unwrap();
        // A dump directly in its folder, and one a level down beside it.
        let a = make_dump(&t.join("one/discs/GameA"));
        let b = make_dump(&t.join("one/discs/GameB/BLUS00000"));
        std::fs::create_dir_all(t.join("one/discs/Pack")).unwrap();
        assert_eq!(dumps_folder(&a, None), Some(t.join("one/discs")));
        assert_eq!(dumps_folder(&b, None), Some(t.join("one/discs")));
        // A dump beside `discs` widens GameA's folder to `one`, and GameB's,
        // widened once already, stays `discs`.
        make_dump(&t.join("one/Loose"));
        assert_eq!(dumps_folder(&a, None), Some(t.join("one")));
        assert_eq!(dumps_folder(&b, None), Some(t.join("one/discs")));
        // Nothing beside: the parent alone.
        let lone = make_dump(&t.join("two/games/Giants"));
        std::fs::create_dir_all(t.join("two/elsewhere/x")).unwrap();
        assert_eq!(dumps_folder(&lone, None), Some(t.join("two/games")));
        let nested = make_dump(&t.join("three/Title/BLUS00002"));
        assert_eq!(dumps_folder(&nested, None), Some(t.join("three/Title")));
        // A dump two levels down beside isn't looked for.
        make_dump(&t.join("three/Other/x/BLUS00003"));
        assert_eq!(dumps_folder(&nested, None), Some(t.join("three/Title")));
        // A link beside isn't followed.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&a, t.join("three/link")).unwrap();
            assert_eq!(dumps_folder(&nested, None), Some(t.join("three/Title")));
        }
        // A dump a level down beside the title folder, and none directly:
        // looked for under each child, so it widens.
        make_dump(&t.join("three/Other2/BLUS00004"));
        assert_eq!(dumps_folder(&nested, None), Some(t.join("three")));

        // The home folder, a folder holding it and a filesystem root are
        // never one, and the grandparent home isn't listed to widen into.
        // Every home here sits two levels under `t`, so no answer, right or
        // mutated, reaches the system's temp folder, which other tests share.
        let home = t.join("u/home");
        let in_home = make_dump(&home.join("GameA"));
        assert_eq!(dumps_folder(&in_home, Some(&home)), None);
        let titled = make_dump(&home.join("GameB/BLUS00000"));
        assert_eq!(dumps_folder(&titled, Some(&home)), Some(home.join("GameB")));
        assert_eq!(dumps_folder(&titled, None), Some(home.clone()));
        // `u` holds home.
        let above = make_dump(&t.join("u/GameC"));
        assert_eq!(dumps_folder(&above, Some(&home)), None);
        // A folder two levels above home holds it too: as the dump's parent,
        // and as the grandparent with another dump beside the parent.
        let deep = t.join("four/a/home");
        std::fs::create_dir_all(&deep).unwrap();
        let four = make_dump(&t.join("four/Game"));
        assert_eq!(dumps_folder(&four, Some(&deep)), None);
        let five_home = t.join("five/a/home");
        std::fs::create_dir_all(&five_home).unwrap();
        let five = make_dump(&t.join("five/b/Game"));
        make_dump(&t.join("five/Loose"));
        assert_eq!(
            dumps_folder(&five, Some(&five_home)),
            Some(t.join("five/b"))
        );
        // The mark is the file: a `PS3_GAME` without `PARAM.SFO`, or with a
        // folder by that name, beside the parent or a level down, isn't one.
        let six = make_dump(&t.join("six/games/Giants"));
        std::fs::create_dir_all(t.join("six/Half/PS3_GAME/USRDIR")).unwrap();
        std::fs::create_dir_all(t.join("six/Title/BLUS00005/PS3_GAME")).unwrap();
        std::fs::create_dir_all(t.join("six/Odd/PS3_GAME/PARAM.SFO")).unwrap();
        assert_eq!(dumps_folder(&six, None), Some(t.join("six/games")));
        assert_eq!(enclosing_dump(&t.join("six/Half/PS3_GAME/USRDIR/x")), None);
        assert_eq!(dump_of(&t.join("six/Odd/PS3_GAME/x")), None);
        assert!(off_limits(Path::new("/"), None));
        #[cfg(unix)]
        assert!(off_limits(Path::new("/dev"), None), "a mount point");
        assert!(!off_limits(&t, None));
    }

    /// AW.160: home and every folder holding it are off limits however
    /// either is spelled. macOS's `realpath` keeps the Data volume's firmlink
    /// spelling (`/System/Volumes/Data/private/var/...`), so a dump read that
    /// way and a home spelled the usual way (or the other way round) differ
    /// as text, and home was taken for an ordinary folder: listed, one level
    /// under each child looked into (`Documents` among them) and widened into.
    #[cfg(target_os = "macos")]
    #[test]
    fn home_is_off_limits_however_it_is_spelled() {
        let tmp = tempfile::tempdir().unwrap();
        let t = tmp.path().canonicalize().unwrap();
        let data = |p: &Path| Path::new("/System/Volumes/Data").join(p.strip_prefix("/").unwrap());
        if !data(&t).is_dir() {
            return;
        }
        let home = t.join("u/home");
        // Home's only other dump sits a level under `Documents/`: reading it
        // means home's children were listed.
        let a = make_dump(&home.join("games/GameA"));
        make_dump(&home.join("Documents/GameD"));
        let games = |d: &Path| Some(d.parent().unwrap().to_path_buf());
        for (dump, h) in [
            (a.clone(), home.clone()),
            (data(&a), home.clone()),
            (a.clone(), data(&home)),
            (data(&a), data(&home)),
        ] {
            assert_eq!(
                dumps_folder(&dump, Some(&h)),
                games(&dump),
                "{} with home {}",
                dump.display(),
                h.display()
            );
        }
        // A dump directly in home gives no folder in any spelling.
        let c = make_dump(&home.join("GameC"));
        for (dump, h) in [(data(&c), home.clone()), (c.clone(), data(&home))] {
            assert_eq!(dumps_folder(&dump, Some(&h)), None, "{}", dump.display());
        }
        // A holder spelled through the firmlink, and the Data volume's root,
        // which shares `/`'s device here and is no inode of home's ancestors
        // as `realpath` spells them.
        assert!(off_limits(&data(&t), Some(&home)));
        assert!(off_limits(&data(&home), Some(&home)));
        assert!(off_limits(Path::new("/System/Volumes/Data"), Some(&home)));
        assert!(!off_limits(&data(&t.join("u/home/games")), Some(&home)));
    }

    /// AW.160: the dump a movie is read from is the OUTERMOST on its
    /// physical path. A `PS3_GAME/PARAM.SFO` nested inside a dump would
    /// otherwise fence that inner folder's parent, inside the outer dump,
    /// and leave the outer dump's own folder writable.
    #[test]
    fn a_dump_inside_a_dump_reads_as_the_outer_one() {
        let tmp = tempfile::tempdir().unwrap();
        let t = tmp.path().canonicalize().unwrap();
        let outer = make_dump(&t.join("discs/GameA"));
        let inner = make_dump(&outer.join("PS3_GAME/USRDIR/inner"));
        assert_eq!(
            dump_of(&inner.join("PS3_GAME/USRDIR/movies/m.bik")),
            Some(outer.clone())
        );
        assert_eq!(dump_of(&inner), Some(outer.clone()));
        assert_eq!(dump_of(&outer.join("PS3_GAME/USRDIR/m.bik")), Some(outer));
        assert_eq!(dump_of(&t.join("discs/x")), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_into_a_checkout_counts() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("sub")).unwrap();
        let outside = tmp.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(repo.join("sub"), outside.join("link")).unwrap();
        let err = ExtractRoot::checked(outside.join("link/extract")).unwrap_err();
        match err {
            ExtractError::InCheckout { repo: found, .. } => {
                assert_eq!(found, repo.canonicalize().unwrap())
            }
            other => panic!("{other}"),
        }
    }
}
