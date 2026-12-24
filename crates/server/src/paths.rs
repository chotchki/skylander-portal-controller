//! Shared resolver for runtime-state roots.
//!
//! Per `CLAUDE.md`, runtime state lives under:
//!   - Release: `%APPDATA%\skylander-portal-controller\`
//!   - Dev (`dev-tools`): `./dev-data/` relative to CWD.
//!
//! All callers that touch the DB, working-copies, or `config.json` route
//! through here so the dev/release split stays consistent across the crate.

use std::path::PathBuf;

use anyhow::{Context, Result};

/// Directory holding the launcher's shipped assets (`data/`, `phone-dist/`,
/// `rpcs3/`) — normally the exe's own folder. The software-GL fallback
/// re-execs a copy of the exe from the `mesa/` subdir (PLAN 19), so that child
/// would otherwise resolve assets against `mesa/`; it gets the real install
/// dir back via the [`crate::gl_fallback::APP_DIR_ENV`] env var. Every
/// exe-relative asset path goes through here so the re-exec child stays
/// correct.
pub fn app_asset_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(crate::gl_fallback::APP_DIR_ENV) {
        return PathBuf::from(dir);
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The one folder a Mac's RPCS3 keeps its data in: firmware, `games.yml`,
/// `config.yml`, saves. It reads `HOME` and nothing else moves it
/// (`fs::get_config_dir`, `Utilities/File.cpp` at pin `717274790b`; a
/// `portable` folder beside the app is the exception, not handled). `None`
/// without a `HOME`.
pub fn mac_rpcs3_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support/rpcs3"))
}

/// Path to the bundled, *patched* RPCS3 control binary shipped inside the app
/// (the IPC production path — NEVER user-prompted; the wizard only asks for the
/// user's existing RPCS3 *data dir*). macOS analogue of the Windows
/// `<app>/rpcs3/rpcs3.exe` placement: the nested `RPCS3.app` lives under
/// `Contents/Resources/rpcs3/`, because codesign rejects non-Mach-O payloads
/// inside `Contents/MacOS/` (the same constraint [`app_data_root`] works
/// around). Falls back to a flat `<exe_parent>/rpcs3/...` for non-bundle dev /
/// raw-tar extracts.
///
/// SHARED CONTRACT (U.5.1 ↔ U.6): the first-launch wizard persists this value
/// and `config::load`'s per-launch macOS migration recomputes the identical
/// value, so a `.app` relocation is picked up rather than left stale (mirrors
/// Windows' `migrate_install_paths`). Both call sites MUST route through this one
/// fn. No existence check on the fallback — callers test `.exists()` to decide
/// IPC-vs-Mock. Pure, so it compiles everywhere and the Mac rules are tested
/// on Windows too.
pub fn bundled_rpcs3_exe() -> PathBuf {
    bundled_rpcs3_exe_in(&app_asset_dir())
}

/// Spelled to the letter, as a Mac volume can be case-sensitive and there any other
/// spelling finds nothing and the app quietly runs the mock. `tools/build-macos-app.sh`
/// nests the emulator as `RPCS3.app`; the build and its tarball call it `rpcs3.app`,
/// which is what a flat extract has.
fn bundled_rpcs3_exe_in(exe_parent: &std::path::Path) -> PathBuf {
    const BIN: &str = "Contents/MacOS/rpcs3";
    exe_parent
        .parent() // Contents/MacOS -> Contents
        .map(|contents| contents.join("Resources/rpcs3/RPCS3.app").join(BIN))
        .filter(|p| p.exists())
        .unwrap_or_else(|| exe_parent.join("rpcs3/rpcs3.app").join(BIN))
}

/// Resolve the shipped `data/` root (figure portraits + box-art + figures.json).
/// Inside a macOS `.app`, non-Mach-O content lives under `Contents/Resources/`
/// (codesign rejects it under `Contents/MacOS/`), so prefer
/// `Contents/Resources/data` when present; otherwise (Windows flat install, raw
/// tarball, `cargo run`) fall back to `<exe_parent>/data`. PLAN U.5: the macOS
/// release bundle places `data/` in Resources, but `config::load` was hard-coding
/// `<exe_parent>/data` (= `Contents/MacOS/data`, which doesn't exist) — breaking
/// art on the signed mac build.
pub fn app_data_root() -> PathBuf {
    let exe_parent = app_asset_dir();
    #[cfg(target_os = "macos")]
    {
        if let Some(contents) = exe_parent.parent() {
            let res = contents.join("Resources").join("data");
            if res.is_dir() {
                return res;
            }
        }
    }
    exe_parent.join("data")
}

/// Resolve the base runtime-state directory. Creates it if missing.
pub fn resolve_runtime_dir() -> Result<PathBuf> {
    let dir = runtime_dir_unchecked()?;
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("create runtime dir {}", dir.display()))?;
    Ok(dir)
}

/// Resolve the base runtime-state directory *without* creating it. Used by
/// the first-launch wizard so we can test for config presence before
/// side-effecting the filesystem.
pub fn runtime_dir_unchecked() -> Result<PathBuf> {
    #[cfg(feature = "dev-tools")]
    {
        Ok(PathBuf::from("dev-data"))
    }
    #[cfg(not(feature = "dev-tools"))]
    {
        use directories::ProjectDirs;
        let proj = ProjectDirs::from("", "", "skylander-portal-controller")
            .ok_or_else(|| anyhow::anyhow!("couldn't resolve runtime dir via directories crate"))?;
        // The right path differs per OS; the `directories` crate's
        // `config_dir()` returns a per-platform "canonical" location
        // that we need to massage into our project's chosen layout.
        //
        // - Windows: `config_dir()` =
        //   `%APPDATA%\skylander-portal-controller\config\`. We want
        //   `%APPDATA%\skylander-portal-controller\` per CLAUDE.md, so
        //   walk up one level. `data_dir()` ends in `\data` — same
        //   issue, also wrong shape for us.
        // - macOS: `config_dir()` =
        //   `~/Library/Application Support/skylander-portal-controller/`,
        //   which is already the right level — DON'T walk up
        //   (would land in `~/Library/Application Support/` and pollute
        //   the user's home directory with a stray `config.json`).
        #[cfg(windows)]
        {
            let root = proj
                .config_dir()
                .parent()
                .unwrap_or_else(|| proj.config_dir())
                .to_path_buf();
            Ok(root)
        }
        #[cfg(not(windows))]
        {
            Ok(proj.config_dir().to_path_buf())
        }
    }
}

/// Path to the persisted `config.json`. Does NOT create the file.
pub fn config_json_path() -> Result<PathBuf> {
    Ok(runtime_dir_unchecked()?.join("config.json"))
}

/// Path to the SQLite DB. Creates the parent directory.
pub fn db_path() -> Result<PathBuf> {
    Ok(resolve_runtime_dir()?.join("db.sqlite"))
}

/// Path to the logs directory. Creates it.
pub fn log_dir() -> Result<PathBuf> {
    let dir = if cfg!(feature = "dev-tools") {
        PathBuf::from("logs")
    } else {
        resolve_runtime_dir()?.join("logs")
    };
    std::fs::create_dir_all(&dir).ok();
    Ok(dir)
}

/// The folder every working copy is under. Not created here.
pub fn working_root() -> Result<PathBuf> {
    Ok(resolve_runtime_dir()?.join("working"))
}

/// Directory holding per-profile working copies of `.sky` files. Shaped as
/// `<runtime_root>/working/<profile_id>/`. PLAN 3.11.1. Lazy-creates.
pub fn working_copy_dir(profile_id: &str) -> Result<PathBuf> {
    let dir = working_root()?.join(profile_id);
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("create working-copy dir {}", dir.display()))?;
    Ok(dir)
}

/// Path to a specific figure's working copy under a profile:
/// `<runtime_root>/working/<profile_id>/<figure_id>.sky`. Does NOT create
/// the file — callers decide whether to fork from the pack or expect it to
/// exist.
pub fn working_copy_path(profile_id: &str, figure_id: &str) -> Result<PathBuf> {
    Ok(working_copy_dir(profile_id)?.join(format!("{figure_id}.sky")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn working_copy_path_shape() {
        let p = working_copy_path("alice", "deadbeef").unwrap();
        let s = p.to_string_lossy().replace('\\', "/");
        assert!(
            s.ends_with("/working/alice/deadbeef.sky"),
            "unexpected: {s}"
        );
    }

    #[test]
    fn working_copy_dir_is_created() {
        let d = working_copy_dir("bob").unwrap();
        assert!(d.is_dir(), "dir was not created: {}", d.display());
    }

    // The disk these tests run on ignores case, so the name is compared as text with
    // the one the packaging script writes.
    #[cfg(target_os = "macos")]
    #[test]
    fn bundled_emulator_is_looked_up_by_the_name_the_package_gives_it() {
        let script = include_str!("../../../tools/build-macos-app.sh");
        let packed = script
            .lines()
            .find_map(|l| {
                l.trim()
                    .strip_prefix("ditto \"$RPCS3_APP_SRC\" \"$APP/Contents/")
            })
            .and_then(|l| l.strip_suffix('"'))
            .expect("the line that nests the emulator");

        let tmp = tempfile::tempdir().unwrap();
        let contents = tmp.path().join("Some.app/Contents");
        let exe = contents.join(packed).join("Contents/MacOS/rpcs3");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, b"stub").unwrap();

        let found = bundled_rpcs3_exe_in(&contents.join("MacOS"));
        assert_eq!(found.as_os_str(), exe.as_os_str());
    }
}
