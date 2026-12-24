//! Ensure the user's RPCS3 emulator `config.yml` carries the one `Net`
//! configuration Skylanders games actually run under (PLAN 16.10.1).
//!
//! **Why this exists.** The HTPC live-debug (2026-05-30/31) traced the
//! "flapping" / freezes / "crashed on placement" to a single root cause: with
//! RPCS3 `Net: Internet enabled: Disconnected`, Skylanders: Spyro's Adventure
//! hits connect-errors on its **hardcoded `8.8.8.8` DNS probe** and
//! busy-retry-storms forever → ~96% CPU on every core → the RSX/render thread is
//! starved → the 8 s freeze-watchdog trips → restart = the "flap". The proven
//! stable mode is `Internet enabled: Connected` (the probe *connects* instead of
//! storming) + `PSN status: Disconnected` (so the game never reaches RPCN's
//! "online-required" fatal). DNS `8.8.8.8` just matches what the game hardcodes.
//!
//! **Why the controller writes it.** The v1 distribution model (PLAN 16.9.0b)
//! points RPCS3 at the *user's existing install* as `config_dir`, so these keys
//! live in the **user's** `config.yml`, not in anything we ship — the
//! controller has to ensure them at startup. This is a narrow, justified
//! exception to the 16.9.1/.2 "write no RPCS3 config" deferral: without these
//! keys the games are *unplayable* (they freeze), so it's *required* config, not
//! tuning.
//!
//! **Which file.** [`emulator_config_yml`] names it: `<config_dir>/config/config.yml`
//! on Windows, `<config_dir>/config.yml` everywhere else. The Net writer and the
//! recorder's save-state swap both go through it.
//!
//! **Never the folder.** A missing `config_dir` (a drive not plugged in, an
//! install that moved) gets nothing written at or under it: making it would
//! leave a folder holding one small config file where an install used to be.
//! [`missing_rpcs3_folder`] is what the TV and the phones are told from.
//!
//! **How.** [`ensure_rpcs3_net_config`] reads the file, sets exactly the three
//! keys (creating the `Net:` block if absent), preserves every other key
//! verbatim, and writes back only if something changed (idempotent — a second
//! run is a no-op). We deliberately do **not** pull in a YAML dependency: like
//! `games_yml`, the file is RPCS3-controlled with a predictable 2-space-indent
//! layout (every `Net:` child is a flat scalar), so a surgical line edit
//! preserves the file byte-for-byte except the keys we touch — safer than a
//! parse→reserialize round-trip that would reorder/reformat the whole file.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::config::DriverKind;

/// The three `Net:` keys we pin, written in RPCS3's own alphabetical key order
/// so an appended block matches what RPCS3 would emit on its next save.
pub(crate) const NET_KEYS: &[(&str, &str)] = &[
    ("DNS address", "8.8.8.8"),
    ("Internet enabled", "Connected"),
    ("PSN status", "Disconnected"),
];

pub use skylander_rpcs3_control::ConfigLayout;

/// The global `config.yml` the emulator will load at its next start for
/// `config_dir`.
///
/// Windows: `config/config.yml` when it exists. Else a root `config.yml` when
/// THAT exists, because `Emulator::Init` moves it in (keys and all) before
/// loading. Else `config/config.yml`, which the writer creates. A `portable/`
/// folder next to the exe overrides `config_dir` in RPCS3 and isn't handled.
pub fn emulator_config_yml(config_dir: &Path, layout: ConfigLayout) -> PathBuf {
    let root = config_dir.join("config.yml");
    match layout {
        ConfigLayout::Unix => root,
        ConfigLayout::Windows => {
            let nested = config_dir.join("config").join("config.yml");
            if nested.is_file() || !root.is_file() {
                nested
            } else {
                root
            }
        }
    }
}

/// Ensure the emulator's `config.yml` ([`emulator_config_yml`]) has the
/// proven-stable `Net` keys (see the module docs). Idempotent and surgical:
/// sets only the three keys, preserves everything else, and skips the write
/// entirely when the file is already correct. A missing file is created with
/// just the `Net:` block (RPCS3 fills the rest of its defaults on next launch).
/// Best-effort by contract — the caller treats any error as non-fatal (worst
/// case the game keeps the prior config, exactly as before this fix), so
/// failures are returned, not panicked.
fn ensure_rpcs3_net_config(config_dir: &Path) -> Result<()> {
    ensure_net_config_in(config_dir, ConfigLayout::HOST)
}

/// The startup write, for the driver this run uses. The mock driver (demo mode)
/// launches nothing and writes NOTHING into an RPCS3 folder.
pub fn ensure_net_config_for(driver: DriverKind, config_dir: &Path) -> Result<()> {
    if driver == DriverKind::Mock {
        return Ok(());
    }
    ensure_rpcs3_net_config(config_dir)
}

/// The RPCS3 folder this run is set up with, when it isn't there. The mock
/// driver (demo mode) needs none, so none is ever missing under it.
pub fn missing_rpcs3_folder(driver: DriverKind, config_dir: &Path) -> Option<PathBuf> {
    (driver != DriverKind::Mock && !config_dir.is_dir()).then(|| config_dir.to_path_buf())
}

/// What a phone is told when a launch is refused for it. No path.
pub const FOLDER_MISSING_AT_LAUNCH: &str = "The RPCS3 folder is missing. Check the TV's computer.";

pub(crate) fn ensure_net_config_in(config_dir: &Path, layout: ConfigLayout) -> Result<()> {
    if !config_dir.is_dir() {
        tracing::warn!(
            dir = %config_dir.display(),
            "the RPCS3 folder is missing: nothing is written there"
        );
        return Ok(());
    }
    write_net_config(config_dir, layout)
}

/// The write itself. Makes nothing above `config/`, so a folder that goes
/// after the check above fails the write and is not made again.
fn write_net_config(config_dir: &Path, layout: ConfigLayout) -> Result<()> {
    let path = emulator_config_yml(config_dir, layout);
    // The emulator's move of a root file fails if `config/` isn't there, and it
    // then runs on defaults. An empty folder is enough.
    if layout == ConfigLayout::Windows {
        let nested = config_dir.join("config");
        match std::fs::create_dir(&nested) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                return Err(e)
                    .with_context(|| format!("create config dir {}", nested.display()));
            }
            _ => {}
        }
    }
    let existing = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            tracing::info!(
                path = %path.display(),
                "rpcs3 config.yml absent — creating it with the Net defaults"
            );
            String::new()
        }
        Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
    };

    let merged = merge_net_config(&existing);
    if merged == existing {
        tracing::info!(path = %path.display(), "rpcs3 Net config already correct — no change");
        return Ok(());
    }

    std::fs::write(&path, &merged).with_context(|| format!("write {}", path.display()))?;
    tracing::info!(
        path = %path.display(),
        "applied RPCS3 Net config (Internet Connected + PSN Disconnected + DNS 8.8.8.8)"
    );
    Ok(())
}

/// Pure core of [`ensure_rpcs3_net_config`]: given the current `config.yml`
/// text, return the text with the three [`NET_KEYS`] set, every other key
/// preserved. Splitting the IO off keeps the merge logic unit-testable without
/// touching the filesystem.
///
/// Algorithm (line-based, indentation-aware):
///  * Find the top-level `Net:` line (indent 0). If absent, append a fresh
///    `Net:` block with all three keys.
///  * Otherwise the block runs until the next top-level key (the next non-blank
///    line whose first char isn't whitespace). Within it, replace any line whose
///    key matches one of ours; insert the ones that weren't present at the top of
///    the block. Sibling keys (DNS, IP address, …) are left untouched.
fn merge_net_config(existing: &str) -> String {
    let newline = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let had_trailing_newline = existing.is_empty() || existing.ends_with('\n');

    // Logical lines without their terminators (tolerate CRLF and LF).
    let mut lines: Vec<String> = if existing.is_empty() {
        Vec::new()
    } else {
        existing
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
            .collect()
    };
    // `split('\n')` on a trailing-newline file leaves a final "" element; drop
    // it (we re-add the trailing newline when rebuilding).
    if existing.ends_with('\n') {
        lines.pop();
    }

    match lines.iter().position(|l| l.trim_end() == "Net:") {
        None => {
            lines.push("Net:".to_string());
            for (k, v) in NET_KEYS {
                lines.push(format!("  {k}: {v}"));
            }
        }
        Some(start) => {
            // Block body = subsequent blank-or-indented lines, ending at the
            // next top-level (non-indented, non-blank) key.
            let mut end = start + 1;
            while end < lines.len()
                && (lines[end].is_empty() || lines[end].starts_with([' ', '\t']))
            {
                end += 1;
            }

            // Replace in place every target key already present; whatever's left
            // gets inserted at the top of the block.
            let mut remaining: Vec<(&str, &str)> = NET_KEYS.to_vec();
            for line in lines.iter_mut().take(end).skip(start + 1) {
                if let Some(key) = line_key(line)
                    && let Some(pos) = remaining.iter().position(|(k, _)| *k == key)
                {
                    let (k, v) = remaining.remove(pos);
                    *line = format!("  {k}: {v}");
                }
            }
            for (offset, (k, v)) in remaining.iter().enumerate() {
                lines.insert(start + 1 + offset, format!("  {k}: {v}"));
            }
        }
    }

    let mut out = lines.join(newline);
    if had_trailing_newline {
        out.push_str(newline);
    }
    out
}

/// The key portion of a `  Key: value` line (leading indent stripped, trailing
/// spaces trimmed), or `None` for a blank line or one with no `:`. We compare
/// the full key so `PSN status` never collides with `PSN Country`.
fn line_key(line: &str) -> Option<&str> {
    let (k, _) = line.trim_start().split_once(':')?;
    Some(k.trim_end())
}

// ---------------------------------------------------------------------------
// PLAN 15.12 — transient save-state config for the play-through recorder's
// in-game tier. Resuming a save state needs the ASMJIT SPU recompiler it was
// taken under + RPCS3's compatible-savestate mode — settings the user does NOT
// run generally — so the recorder swaps them in only around a recording run and
// restores afterwards. It swaps the same file the Net writer does
// ([`emulator_config_yml`]).
// ---------------------------------------------------------------------------

/// The settings a save state needs to RESUME (not just capture) — swapped into
/// the real `config.yml` transiently for the boot, restored after.
const SAVESTATE_KEYS: &[(&str, &str)] = &[
    // ASMJIT is an x86-only SPU recompiler — on Apple Silicon RPCS3 aborts the
    // Emu State Load with "Unsupported spu decoder 'Recompiler (ASMJIT)'". Only
    // force it on x86; on ARM (Apple Silicon) we leave the user's SPU decoder
    // untouched — the save state was captured with it, so it resumes cleanly
    // (e.g. Interpreter (dynamic) on this Mac). Forcing a decoder the save state
    // wasn't made with risks a resume mismatch anyway.
    #[cfg(target_arch = "x86_64")]
    ("SPU Decoder", "Recompiler (ASMJIT)"),
    ("Compatible Savestate Mode", "true"),
    // PLAN 15.12.4 — a save state captured at the in-game portal carries live
    // network sockets aimed at the (dead) Skylanders servers; on resume with
    // `Internet enabled: Connected` the game busy-retries them into a CPU-pin
    // freeze (the OPPOSITE of the first-boot config, which wants Connected). P3
    // turns the offline connect into ENETUNREACH so the game abandons online + runs.
    ("Internet enabled", "Disconnected"),
];

/// Pure core of [`apply_savestate_config`]: set the [`SAVESTATE_KEYS`] in place
/// wherever they already appear (a full `config.yml` always has them),
/// preserving indentation, every other line, line endings, and the trailing
/// newline. Unlike the `Net` merge this never inserts — the keys live in
/// different blocks (Core / Savestate) and are always present, so an absent key
/// is simply left alone.
fn set_savestate_keys(existing: &str) -> String {
    let newline = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let had_trailing_newline = existing.is_empty() || existing.ends_with('\n');
    let mut lines: Vec<String> = if existing.is_empty() {
        Vec::new()
    } else {
        existing
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
            .collect()
    };
    if existing.ends_with('\n') {
        lines.pop();
    }
    for line in lines.iter_mut() {
        if let Some(key) = line_key(line)
            && let Some((k, v)) = SAVESTATE_KEYS.iter().find(|(kk, _)| *kk == key)
        {
            let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
            *line = format!("{indent}{k}: {v}");
        }
    }
    let mut out = lines.join(newline);
    if had_trailing_newline {
        out.push_str(newline);
    }
    out
}

/// RAII guard from [`apply_savestate_config`]: restores the original config on
/// drop (and removes the backup). On a restore failure the backup is kept for
/// manual recovery.
pub struct SavestateConfigGuard {
    path: PathBuf,
    /// Where the emulator moves `path` at its start (a Windows root file only).
    moved_to: Option<PathBuf>,
    backup: PathBuf,
}

impl Drop for SavestateConfigGuard {
    fn drop(&mut self) {
        if !self.backup.exists() {
            return;
        }
        // Restore where the emulator now keeps the file, or the swapped
        // settings stay behind in the one it reads.
        let target = match &self.moved_to {
            Some(moved) if !self.path.exists() && moved.exists() => moved,
            _ => &self.path,
        };
        match std::fs::copy(&self.backup, target) {
            Ok(_) => {
                let _ = std::fs::remove_file(&self.backup);
                tracing::info!(path = %target.display(), "restored RPCS3 config after recording");
            }
            Err(e) => tracing::warn!(
                error = %e,
                backup = %self.backup.display(),
                "failed to restore RPCS3 config — backup kept for manual recovery"
            ),
        }
    }
}

/// Transiently apply the save-state settings to the emulator's global config
/// ([`emulator_config_yml`]) for the life of the returned guard (restored on
/// drop). Backs up to `config.yml.recorder-bak` and self-heals a prior crashed
/// run (a leftover backup means the live file is the modified one → restore it
/// first, then re-apply). The backup sits where the emulator will KEEP the file,
/// not where it is now, so the next run finds it even if the emulator moved a
/// Windows root file in between.
pub fn apply_savestate_config(config_dir: &Path) -> Result<SavestateConfigGuard> {
    apply_savestate_config_in(config_dir, ConfigLayout::HOST)
}

fn apply_savestate_config_in(
    config_dir: &Path,
    layout: ConfigLayout,
) -> Result<SavestateConfigGuard> {
    let config_yml = &emulator_config_yml(config_dir, layout);
    let nested = config_dir.join("config").join("config.yml");
    let moved_to = (layout == ConfigLayout::Windows && *config_yml != nested).then_some(nested);
    let backup = moved_to
        .as_ref()
        .unwrap_or(config_yml)
        .with_file_name("config.yml.recorder-bak");

    if backup.exists() {
        std::fs::copy(&backup, config_yml)
            .with_context(|| format!("restore stale backup {}", backup.display()))?;
    }
    let original = std::fs::read_to_string(config_yml)
        .with_context(|| format!("read {}", config_yml.display()))?;
    if let Some(parent) = backup.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("create config dir {}", parent.display()))?;
    }
    std::fs::write(&backup, &original)
        .with_context(|| format!("write backup {}", backup.display()))?;
    let swapped = set_savestate_keys(&original);
    std::fs::write(config_yml, &swapped)
        .with_context(|| format!("write save-state config {}", config_yml.display()))?;
    tracing::info!(
        path = %config_yml.display(),
        spu_forced = cfg!(target_arch = "x86_64"),
        "applied transient save-state config (SPU→ASMJIT on x86 / left as-is on ARM, Compatible Savestate Mode=true)"
    );
    Ok(SavestateConfigGuard {
        path: config_yml.to_path_buf(),
        moved_to,
        backup,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net_block(yaml: &str) -> Vec<String> {
        // Extract the `Net:` block's child lines for focused assertions.
        let mut out = Vec::new();
        let mut in_net = false;
        for line in yaml.lines() {
            if line.trim_end() == "Net:" {
                in_net = true;
                continue;
            }
            if in_net {
                if line.is_empty() || line.starts_with([' ', '\t']) {
                    out.push(line.to_string());
                } else {
                    break;
                }
            }
        }
        out
    }

    const OFFLINE: &str = "Net:\n  Internet enabled: Disconnected\n";

    /// A config dir holding the root file, the `config/` file, both or neither.
    fn config_dir(root: Option<&str>, nested: Option<&str>) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        if let Some(body) = root {
            std::fs::write(d.path().join("config.yml"), body).unwrap();
        }
        if let Some(body) = nested {
            std::fs::create_dir(d.path().join("config")).unwrap();
            std::fs::write(d.path().join("config").join("config.yml"), body).unwrap();
        }
        d
    }

    fn read(d: &tempfile::TempDir, rel: &str) -> Option<String> {
        std::fs::read_to_string(d.path().join(rel)).ok()
    }

    fn connected(body: Option<String>) -> bool {
        body.is_some_and(|b| b.contains("Internet enabled: Connected"))
    }

    /// The bug: a Windows install that has run keeps `config/config.yml`, and
    /// the keys went to a root file nothing reads.
    #[test]
    fn windows_writes_the_config_subfolder_file_and_makes_no_root_file() {
        let d = config_dir(None, Some(OFFLINE));
        ensure_net_config_in(d.path(), ConfigLayout::Windows).unwrap();
        assert!(connected(read(&d, "config/config.yml")));
        assert_eq!(read(&d, "config.yml"), None);
    }

    #[test]
    fn windows_with_both_files_writes_the_subfolder_one_and_leaves_the_root_one() {
        let d = config_dir(Some(OFFLINE), Some(OFFLINE));
        ensure_net_config_in(d.path(), ConfigLayout::Windows).unwrap();
        assert!(connected(read(&d, "config/config.yml")));
        assert_eq!(read(&d, "config.yml").as_deref(), Some(OFFLINE));
    }

    /// A folder that goes between the check and the write stays gone.
    #[test]
    fn the_write_makes_no_folder_that_went_after_the_check() {
        for layout in [ConfigLayout::Windows, ConfigLayout::Unix] {
            let drive = tempfile::tempdir().unwrap();
            let gone = drive.path().join("rpcs3");
            assert!(write_net_config(&gone, layout).is_err(), "{layout:?}");
            assert!(!gone.exists(), "{layout:?}");
        }
    }

    /// The emulator moves the root file in at its next start, so it gets the
    /// keys, and `config/` has to exist for the move to work.
    #[test]
    fn windows_with_only_a_root_file_writes_it_and_makes_the_subfolder() {
        let d = config_dir(Some(OFFLINE), None);
        ensure_net_config_in(d.path(), ConfigLayout::Windows).unwrap();
        assert!(connected(read(&d, "config.yml")));
        assert!(d.path().join("config").is_dir());
        assert_eq!(read(&d, "config/config.yml"), None);

        // Already correct: the folder is still made.
        std::fs::remove_dir(d.path().join("config")).unwrap();
        ensure_net_config_in(d.path(), ConfigLayout::Windows).unwrap();
        assert!(d.path().join("config").is_dir());
    }

    #[test]
    fn windows_with_neither_file_creates_the_subfolder_one() {
        let d = config_dir(None, None);
        ensure_net_config_in(d.path(), ConfigLayout::Windows).unwrap();
        assert!(connected(read(&d, "config/config.yml")));
        assert_eq!(read(&d, "config.yml"), None);
    }

    #[test]
    fn unix_writes_the_root_file_whatever_the_subfolder_holds() {
        for (root, nested) in [
            (None, None),
            (None, Some(OFFLINE)),
            (Some(OFFLINE), None),
            (Some(OFFLINE), Some(OFFLINE)),
        ] {
            let d = config_dir(root, nested);
            ensure_net_config_in(d.path(), ConfigLayout::Unix).unwrap();
            assert!(connected(read(&d, "config.yml")));
            assert_eq!(read(&d, "config/config.yml").as_deref(), nested);
            assert_eq!(d.path().join("config").exists(), nested.is_some());
        }
    }

    /// A drive that isn't plugged in, or an install that moved: a folder
    /// made here would be an RPCS3 folder holding one small config file.
    #[test]
    fn a_missing_rpcs3_folder_is_never_created() {
        for layout in [ConfigLayout::Windows, ConfigLayout::Unix] {
            let d = config_dir(None, None);
            let dir = d.path().join("drive").join("rpcs3");
            ensure_net_config_in(&dir, layout).unwrap();
            assert!(!d.path().join("drive").exists(), "{layout:?}");
        }
        let d = config_dir(None, None);
        ensure_net_config_for(DriverKind::Ipc, &d.path().join("rpcs3")).unwrap();
        assert!(!d.path().join("rpcs3").exists());
    }

    /// The public entry points use the layout of the OS they were built for.
    #[test]
    fn savestate_swap_picks_the_host_layout() {
        let d = config_dir(Some(SAVESTATE_OFF), Some(SAVESTATE_OFF));
        let guard = apply_savestate_config(d.path()).unwrap();
        let swapped = |rel| read(&d, rel).unwrap().contains("Mode: true");
        assert_eq!(swapped("config/config.yml"), cfg!(windows));
        assert_eq!(swapped("config.yml"), !cfg!(windows));
        drop(guard);
    }

    #[test]
    fn net_writer_picks_the_host_layout() {
        let d = config_dir(None, Some(OFFLINE));
        ensure_rpcs3_net_config(d.path()).unwrap();
        assert_eq!(connected(read(&d, "config/config.yml")), cfg!(windows));
        assert_eq!(connected(read(&d, "config.yml")), !cfg!(windows));
    }

    #[test]
    fn windows_write_keeps_crlf_and_is_idempotent() {
        let input = "Core:\r\n  PPU Decoder: x\r\nNet:\r\n  Internet enabled: Disconnected\r\n";
        let d = config_dir(None, Some(input));
        ensure_net_config_in(d.path(), ConfigLayout::Windows).unwrap();
        let once = read(&d, "config/config.yml").unwrap();
        assert_eq!(
            once,
            "Core:\r\n  PPU Decoder: x\r\nNet:\r\n  DNS address: 8.8.8.8\r\n  \
             PSN status: Disconnected\r\n  Internet enabled: Connected\r\n"
        );
        ensure_net_config_in(d.path(), ConfigLayout::Windows).unwrap();
        assert_eq!(read(&d, "config/config.yml").unwrap(), once);
    }

    const SAVESTATE_OFF: &str = "Savestate:\n  Compatible Savestate Mode: false\n";

    #[test]
    fn savestate_swaps_the_file_the_net_writer_picks() {
        for layout in [ConfigLayout::Windows, ConfigLayout::Unix] {
            for (root, nested) in [(true, true), (true, false), (false, true)] {
                if layout == ConfigLayout::Unix && !root {
                    continue;
                }
                let d = config_dir(
                    root.then_some(SAVESTATE_OFF),
                    nested.then_some(SAVESTATE_OFF),
                );
                let picked = emulator_config_yml(d.path(), layout);
                let guard = apply_savestate_config_in(d.path(), layout).unwrap();
                for file in [
                    d.path().join("config.yml"),
                    d.path().join("config").join("config.yml"),
                ] {
                    if !file.exists() {
                        continue;
                    }
                    let swapped = std::fs::read_to_string(&file)
                        .unwrap()
                        .contains("Mode: true");
                    assert_eq!(swapped, file == picked, "{layout:?} {}", file.display());
                }
                drop(guard);
                assert_eq!(std::fs::read_to_string(&picked).unwrap(), SAVESTATE_OFF);
            }
        }
    }

    /// The emulator moves a Windows root file into `config/` between the swap and
    /// the restore.
    #[test]
    fn savestate_restore_follows_a_root_file_the_emulator_moved() {
        let d = config_dir(Some(SAVESTATE_OFF), None);
        let guard = apply_savestate_config_in(d.path(), ConfigLayout::Windows).unwrap();
        emulator_moves_the_root_file(&d);
        drop(guard);
        assert_eq!(
            read(&d, "config/config.yml").as_deref(),
            Some(SAVESTATE_OFF)
        );
        assert_eq!(read(&d, "config.yml"), None);
    }

    fn emulator_moves_the_root_file(d: &tempfile::TempDir) {
        std::fs::rename(
            d.path().join("config.yml"),
            d.path().join("config").join("config.yml"),
        )
        .unwrap();
    }

    /// A recorder that died never dropped its guard: the next run puts the
    /// original back first, or the swapped settings become the "original".
    #[test]
    fn savestate_swap_recovers_the_original_after_a_crashed_run() {
        for (layout, root, nested, moved) in [
            (ConfigLayout::Unix, true, false, false),
            (ConfigLayout::Windows, false, true, false),
            (ConfigLayout::Windows, true, false, false),
            (ConfigLayout::Windows, true, false, true),
        ] {
            let d = config_dir(
                root.then_some(SAVESTATE_OFF),
                nested.then_some(SAVESTATE_OFF),
            );
            std::mem::forget(apply_savestate_config_in(d.path(), layout).unwrap());
            if moved {
                emulator_moves_the_root_file(&d);
            }
            let live = emulator_config_yml(d.path(), layout);
            drop(apply_savestate_config_in(d.path(), layout).unwrap());
            assert_eq!(
                std::fs::read_to_string(&live).unwrap(),
                SAVESTATE_OFF,
                "{layout:?} moved={moved}"
            );
            for left in ["config.yml.recorder-bak", "config/config.yml.recorder-bak"] {
                assert_eq!(read(&d, left), None, "{layout:?} moved={moved} {left}");
            }
        }
    }

    #[test]
    fn creates_net_block_when_file_is_empty() {
        let out = merge_net_config("");
        assert_eq!(
            out,
            "Net:\n  DNS address: 8.8.8.8\n  Internet enabled: Connected\n  PSN status: Disconnected\n"
        );
    }

    #[test]
    fn appends_net_block_when_absent_preserving_other_sections() {
        let input = "Audio:\n  Master Volume: 100\nVideo:\n  Renderer: Vulkan\n";
        let out = merge_net_config(input);
        // The pre-existing sections are untouched...
        assert!(out.starts_with(input));
        // ...and a Net block is appended with all three keys.
        assert_eq!(
            net_block(&out),
            vec![
                "  DNS address: 8.8.8.8",
                "  Internet enabled: Connected",
                "  PSN status: Disconnected",
            ]
        );
    }

    #[test]
    fn rewrites_only_the_three_keys_preserving_siblings() {
        let input = "\
Net:
  Bind address: 0.0.0.0
  DNS address: 192.168.1.1
  Internet enabled: Disconnected
  IP address: 0.0.0.0
  PSN status: Simulated
  UPNP Enabled: false
System:
  Language: English (US)
";
        let out = merge_net_config(input);
        // Our three keys flipped to the working values.
        assert!(out.contains("  DNS address: 8.8.8.8"));
        assert!(out.contains("  Internet enabled: Connected"));
        assert!(out.contains("  PSN status: Disconnected"));
        // Every sibling key (and the next section) preserved verbatim.
        assert!(out.contains("  Bind address: 0.0.0.0"));
        assert!(out.contains("  IP address: 0.0.0.0"));
        assert!(out.contains("  UPNP Enabled: false"));
        assert!(out.contains("System:\n  Language: English (US)"));
        // No duplicate keys were inserted (replace-in-place, not append).
        assert_eq!(out.matches("Internet enabled:").count(), 1);
        assert_eq!(out.matches("PSN status:").count(), 1);
        assert_eq!(out.matches("DNS address:").count(), 1);
    }

    #[test]
    fn inserts_missing_keys_into_existing_block() {
        // A Net block that has only DNS — the other two must be added, not the
        // whole block re-appended.
        let input = "Net:\n  DNS address: 8.8.8.8\n";
        let out = merge_net_config(input);
        assert_eq!(out.matches("Net:").count(), 1);
        assert!(out.contains("  Internet enabled: Connected"));
        assert!(out.contains("  PSN status: Disconnected"));
    }

    #[test]
    fn is_idempotent() {
        let input = "Audio:\n  Master Volume: 100\nNet:\n  Internet enabled: Disconnected\n";
        let once = merge_net_config(input);
        let twice = merge_net_config(&once);
        assert_eq!(once, twice, "second pass must be a no-op");
        // And an already-correct file is returned byte-for-byte unchanged.
        assert_eq!(merge_net_config(&once), once);
    }

    #[test]
    fn does_not_collide_psn_status_with_psn_country() {
        let input = "Net:\n  PSN Country: us\n  PSN status: RPCN\n";
        let out = merge_net_config(input);
        // PSN Country untouched; only PSN status rewritten.
        assert!(out.contains("  PSN Country: us"));
        assert!(out.contains("  PSN status: Disconnected"));
        assert!(!out.contains("PSN status: RPCN"));
    }

    #[test]
    fn preserves_crlf_line_endings() {
        let input = "Net:\r\n  Internet enabled: Disconnected\r\n";
        let out = merge_net_config(input);
        assert!(out.contains("\r\n"), "CRLF style should be preserved");
        assert!(out.contains("  Internet enabled: Connected\r\n"));
    }

    #[test]
    fn savestate_swap_sets_both_keys_in_place() {
        let input = "\
Core:
  PPU Decoder: Recompiler (LLVM)
  SPU Decoder: Recompiler (LLVM)
Savestate:
  Compatible Savestate Mode: false
  Maximum SaveState Files: 4
";
        let out = set_savestate_keys(input);
        // SPU override is x86-only (ASMJIT is x86); on ARM it's left as the input's.
        #[cfg(target_arch = "x86_64")]
        assert!(out.contains("  SPU Decoder: Recompiler (ASMJIT)"));
        #[cfg(not(target_arch = "x86_64"))]
        assert!(out.contains("  SPU Decoder: Recompiler (LLVM)"));
        assert!(out.contains("  Compatible Savestate Mode: true"));
        // PPU + the savestate sibling are untouched; no key duplicated.
        assert!(out.contains("  PPU Decoder: Recompiler (LLVM)"));
        assert!(out.contains("  Maximum SaveState Files: 4"));
        assert_eq!(out.matches("SPU Decoder:").count(), 1);
        assert_eq!(out.matches("Compatible Savestate Mode:").count(), 1);
    }

    #[test]
    fn savestate_swap_is_idempotent_and_keeps_crlf() {
        let input = "  SPU Decoder: Recompiler (LLVM)\r\n  Compatible Savestate Mode: false\r\n";
        let once = set_savestate_keys(input);
        #[cfg(target_arch = "x86_64")]
        assert!(once.contains("  SPU Decoder: Recompiler (ASMJIT)\r\n"));
        #[cfg(not(target_arch = "x86_64"))]
        assert!(once.contains("  SPU Decoder: Recompiler (LLVM)\r\n"));
        assert!(once.ends_with("\r\n"));
        assert_eq!(
            set_savestate_keys(&once),
            once,
            "second pass must be a no-op"
        );
    }

    #[test]
    fn savestate_swap_leaves_absent_keys_alone() {
        // No SPU Decoder line present → nothing inserted, file otherwise intact.
        let input = "Savestate:\n  Compatible Savestate Mode: false\n";
        let out = set_savestate_keys(input);
        assert!(!out.contains("SPU Decoder"));
        assert!(out.contains("  Compatible Savestate Mode: true"));
    }

    // openspec BB.2: demo writes nothing into RPCS3's folder.
    #[test]
    fn demo_writes_nothing_into_the_rpcs3_folder() {
        let d = tempfile::tempdir().unwrap();
        ensure_net_config_for(DriverKind::Mock, d.path()).unwrap();
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
        ensure_net_config_for(DriverKind::Ipc, d.path()).unwrap();
        let written = emulator_config_yml(d.path(), ConfigLayout::HOST);
        assert!(
            std::fs::read_to_string(written)
                .unwrap()
                .contains("PSN status")
        );
    }
}
