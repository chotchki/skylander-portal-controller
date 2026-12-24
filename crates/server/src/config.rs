//! Runtime configuration.
//!
//! - Dev builds (`dev-tools` feature, default): read `.env.dev` at startup.
//! - Release builds: read `%APPDATA%/skylander-portal-controller/config.json`,
//!   or kick off the first-launch egui wizard when that file is missing
//!   (see `crate::wizard`).

#[cfg(feature = "dev-tools")]
use std::collections::HashMap;
use std::path::PathBuf;

#[cfg(feature = "dev-tools")]
use anyhow::Context;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::wizard::{PersistedConfig, PersistedDriverKind};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[allow(dead_code)] // used for game launching in Phase 3
    pub rpcs3_exe: PathBuf,
    /// RPCS3 data/config root (holds `config/games.yml`, firmware, dev_hdd0).
    /// Defaults to `rpcs3_exe.parent()`; set independently via `RPCS3_CONFIG_DIR`
    /// when the patched binary lives apart from its config (Phase 16). Used to read
    /// `games.yml` and passed to the patched RPCS3 as `RPCS3_CONFIG_DIR`.
    pub config_dir: PathBuf,
    pub firmware_pack_root: PathBuf,
    pub bind_port: u16,
    pub driver_kind: DriverKind,
    /// Launcher window presentation (PLAN 20) — TV (fullscreen) vs Desktop
    /// (resizable window). Consumed by `main.rs` for the eframe viewport.
    pub window_mode: WindowMode,
    /// 2× (1440p) render pass for the macOS surface-embed (PLAN S). When true the
    /// launcher sets `SKYLANDER_SURFACE_2X` so the patched RPCS3 renders 2560×1440.
    /// Konami-gated admin toggle; applies on next launcher boot.
    pub render_2x: bool,
    /// Directory where the log file(s) live. Differs dev vs release.
    pub log_dir: PathBuf,
    /// Directory containing the phone SPA's built assets.
    pub phone_dist_dir: PathBuf,
    /// Root of committed static data bundles: `images/<figure_id>/{hero,thumb}.png`,
    /// `figures.json`, `figures.manual.json`. Defaults to `<repo>/data/`.
    pub data_root: PathBuf,
    /// 32-byte HMAC-SHA256 key shared with the phone via the TV's QR fragment
    /// (`?k=<hex>` query param). Every mutating REST request carries an HMAC + timestamp
    /// header computed with this key (PLAN 3.13). Stable across restarts —
    /// regenerating invalidates any phone that still has the old QR cached.
    #[serde(with = "hex_key")]
    pub hmac_key: Vec<u8>,
}

/// Serde helper: persist `hmac_key` as a hex string in `config.json`.
mod hex_key {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&hex::encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s = String::deserialize(d)?;
        hex::decode(&s).map_err(serde::de::Error::custom)
    }
}

/// Generate a fresh 32-byte HMAC key using the OS RNG. Called once at
/// first-launch (dev or release) if the persisted config doesn't have one.
pub fn generate_hmac_key() -> Vec<u8> {
    use rand_core::{OsRng, RngCore};
    let mut key = vec![0u8; 32];
    OsRng.fill_bytes(&mut key);
    key
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)] // Mock only exists under `dev-tools`; kept for config-file round-trip
pub enum DriverKind {
    /// Legacy GUI-automation driver (UI Automation against the Skylanders Manager
    /// dialog). Demoted to a fallback in Phase 16 (16.5.2.3) — opt-in via
    /// `SKYLANDER_PORTAL_DRIVER=uia`, kept for dev against a *stock* RPCS3.
    Uia,
    /// Patched-RPCS3 IPC driver (Phase 16) — cross-platform AF_UNIX portal control,
    /// no GUI/dialog. **The production default on Windows** (16.5.2.3); the no-GUI
    /// launch + window coordination (PLAN 16.6) is proven on the HTPC.
    Ipc,
    Mock,
}

/// How the launcher presents its window (PLAN 20). Chosen once in the
/// first-launch wizard, persisted in `config.json`, default [`WindowMode::Tv`]
/// so existing installs keep the fullscreen living-room behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WindowMode {
    /// Living-room / Steam Big Picture: fullscreen launcher overlaying RPCS3,
    /// the family drives the portal from phones. The original experience.
    #[default]
    Tv,
    /// Desktop app: the launcher is a normal resizable window that still sits
    /// above the emulator (PLAN 20.4). For a user at a desk; portal control via
    /// a browser on the same PC.
    Desktop,
}

/// Which system's setup and loader rules apply. A value rather than a `cfg!` so
/// both are tested on every OS (CI's push jobs run no Mac).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    Mac,
    /// Windows, and every non-shipping target.
    Windows,
}

impl System {
    pub const HOST: Self = if cfg!(target_os = "macos") {
        Self::Mac
    } else {
        Self::Windows
    };
}

/// What the release loader is told about the machine it runs on.
pub struct ReleaseEnv {
    pub config_path: PathBuf,
    pub runtime_dir: PathBuf,
    pub system: System,
    /// `SKYLANDER_PORTAL_DRIVER=mock` (PLAN 19.2).
    pub force_mock: bool,
    /// `--reconfigure` (A.8.10).
    pub reconfigure: bool,
    /// The emulator nested in the Mac `.app`; unused on Windows.
    pub bundled_rpcs3_exe: PathBuf,
    /// The one folder a Mac's emulator keeps its data in
    /// ([`mac_rpcs3_dir`](crate::paths::mac_rpcs3_dir)), `None` without a
    /// `HOME`; unused on Windows.
    pub mac_rpcs3_dir: Option<PathBuf>,
}

/// `software_gl` is the GPU-less signal from [`crate::gl_fallback`] — release
/// builds use it to steer the wizard into demo mode. Dev builds read paths from
/// `.env.dev` and never show the wizard, so they ignore it. `reconfigure`
/// (the `--reconfigure` flag) forces the wizard even when config.json exists
/// (release only; dev ignores it for the same reason it ignores the wizard).
#[cfg(feature = "dev-tools")]
pub fn load(_software_gl: bool, _reconfigure: bool) -> Result<Config> {
    let env = read_env_file(".env.dev").unwrap_or_default();
    load_dev(&env, load_or_create_dev_hmac_key)
}

/// The dev loader over `.env.dev`'s keys. It takes the folders as written:
/// the release loader's rules about a Mac's one folder aren't applied here.
#[cfg(feature = "dev-tools")]
fn load_dev(
    env: &HashMap<String, String>,
    hmac_key: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<Config> {
    let rpcs3_exe = require_path(env, "RPCS3_EXE")?;
    // `FIRMWARE_PACK_ROOT` is optional (PLAN 6.5.4): a zero-collection
    // boot is valid (Imaginators "instant Skylander" flow, for one). Empty / unset collapses to
    // PathBuf::new(); `skylander_indexer::scan()` already returns Ok(vec![])
    // for a missing root, so main.rs's boot path is safe without changes.
    let firmware_pack_root = env
        .get("FIRMWARE_PACK_ROOT")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_default();

    let bind_port: u16 = env
        .get("BIND_PORT")
        .map(|s| s.parse())
        .transpose()
        .context("BIND_PORT must be an integer")?
        .unwrap_or(8765);

    let driver_kind = match env.get("SKYLANDER_PORTAL_DRIVER").map(String::as_str) {
        Some("mock") => DriverKind::Mock,
        Some("ipc") => DriverKind::Ipc,
        Some("uia") => DriverKind::Uia,
        // Phase 16 / Phase U: IPC (patched RPCS3 over AF_UNIX) is the production
        // default on BOTH shipping targets — Windows and macOS now bundle + drive
        // the patched binary, so dev `cargo run` mirrors prod. `=mock` (in-memory
        // demo portal) and `=uia` (legacy GUI automation vs a *stock* RPCS3) are
        // explicit opt-ins (`.env.dev` / `.env.dev.mock` set them). Linux isn't a
        // shipping target, so it keeps the Mock default — CI / non-target builds
        // shouldn't try to spawn an emulator they can't build.
        _ => {
            #[cfg(any(windows, target_os = "macos"))]
            {
                DriverKind::Ipc
            }
            #[cfg(not(any(windows, target_os = "macos")))]
            {
                DriverKind::Mock
            }
        }
    };

    let log_dir = PathBuf::from("logs");
    let phone_dist_dir = env
        .get("PHONE_DIST")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("phone/dist"));
    let data_root = env
        .get("DATA_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data"));

    // PLAN 20: dev parity for Desktop window mode via `.env.dev` (`WINDOW_MODE=
    // desktop`). Default Tv — `cargo run` stays fullscreen like the HTPC.
    let window_mode = match env.get("WINDOW_MODE").map(|s| s.as_str()) {
        Some("desktop") => WindowMode::Desktop,
        _ => WindowMode::Tv,
    };
    // PLAN S: dev parity for the 2× render pass via `.env.dev` (`RENDER_2X=1`).
    let render_2x = matches!(env.get("RENDER_2X").map(|s| s.as_str()), Some("1" | "true"));

    // HMAC key lives in `./dev-data/hmac.key` so it survives `cargo clean`
    // but regenerates on `rm -rf dev-data/`. Dev mode doesn't push through
    // the full config.json round-trip because `.env.dev` is the source of
    // truth; the key is the one piece of runtime state that can't live in
    // .env.dev without committing secrets.
    let hmac_key = hmac_key()?;

    // Phase 16: the patched RPCS3 can live apart from its data/config root, so
    // RPCS3_CONFIG_DIR is independent. Default to the exe's parent (a normal
    // install keeps `config/` next to the exe).
    let config_dir = env
        .get("RPCS3_CONFIG_DIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            rpcs3_exe
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."))
        });

    Ok(Config {
        rpcs3_exe,
        config_dir,
        firmware_pack_root,
        bind_port,
        driver_kind,
        window_mode,
        render_2x,
        log_dir,
        phone_dist_dir,
        data_root,
        hmac_key,
    })
}

#[cfg(feature = "dev-tools")]
fn load_or_create_dev_hmac_key() -> Result<Vec<u8>> {
    let path = PathBuf::from("dev-data").join("hmac.key");
    if let Ok(raw) = std::fs::read_to_string(&path) {
        let decoded = hex::decode(raw.trim())
            .with_context(|| format!("parse hex from {}", path.display()))?;
        if decoded.len() == 32 {
            return Ok(decoded);
        }
        // Wrong length; regenerate.
    }
    let key = generate_hmac_key();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    std::fs::write(&path, hex::encode(&key))
        .with_context(|| format!("write {}", path.display()))?;
    Ok(key)
}

/// Whether the first-launch wizard should run, given we're already past the
/// demo-mode (`force_mock`) short-circuit: there's no persisted config to read,
/// OR `--reconfigure` forces a re-run over an existing one (A.8.10). Pure +
/// ungated so it's unit-tested in the default (dev-tools) lane even though its
/// only caller outside tests is [`load_release`].
#[cfg_attr(feature = "dev-tools", allow(dead_code))]
fn wizard_needed(config_exists: bool, reconfigure: bool) -> bool {
    !config_exists || reconfigure
}

#[cfg(not(feature = "dev-tools"))]
pub fn load(software_gl: bool, reconfigure: bool) -> Result<Config> {
    use crate::{paths, wizard};

    // Explicit demo-mode override (PLAN 19.2): `SKYLANDER_PORTAL_DRIVER=mock`
    // forces the dummy driver on any machine — no RPCS3, no firmware, no
    // games — for a recorded demo or a quick PC-only look (issue #2).
    let force_mock = std::env::var("SKYLANDER_PORTAL_DRIVER")
        .map(|v| v.eq_ignore_ascii_case("mock"))
        .unwrap_or(false);
    #[cfg(target_os = "macos")]
    let bundled_rpcs3_exe = paths::bundled_rpcs3_exe();
    #[cfg(not(target_os = "macos"))]
    let bundled_rpcs3_exe = PathBuf::new();

    let env = ReleaseEnv {
        config_path: paths::config_json_path()?,
        runtime_dir: paths::resolve_runtime_dir()?,
        system: System::HOST,
        force_mock,
        reconfigure,
        bundled_rpcs3_exe,
        mac_rpcs3_dir: paths::mac_rpcs3_dir(),
    };
    load_release(&env, |existing| {
        wizard::run_wizard_blocking(existing, &env.runtime_dir, software_gl)
    })
}

/// The release loader, apart from the feature gate so the default test run
/// reaches it. `run_wizard` is handed the saved config when there is a readable
/// one, and what it returns is written to `config.json`.
#[cfg_attr(feature = "dev-tools", allow(dead_code))]
pub fn load_release(
    env: &ReleaseEnv,
    run_wizard: impl FnOnce(Option<&PersistedConfig>) -> Result<PersistedConfig>,
) -> Result<Config> {
    use crate::paths;
    use anyhow::Context;

    let config_path = &env.config_path;

    let persisted = if env.force_mock {
        // Short-circuits BEFORE reading or writing config.json so it's
        // transient: unset the var and the next launch is back to the real
        // install. The synthesised config already carries an HMAC key, so the
        // block below doesn't persist anything either.
        PersistedConfig::mock_default(&env.runtime_dir)
    } else if wizard_needed(config_path.exists(), env.reconfigure) {
        // First launch (no config.json) OR `--reconfigure` over an existing one
        // (A.8.10), which edits what it finds. A config that can't be read is
        // replaced: this is the way out of a broken one.
        let existing = config_path
            .exists()
            .then(|| PersistedConfig::read(config_path))
            .and_then(|read| {
                read.map_err(|e| {
                    warn!(
                        "can't read {}, setup starts over: {e:#}",
                        config_path.display()
                    )
                })
                .ok()
            });
        let chosen = run_wizard(existing.as_ref())?;
        chosen.write(config_path)?;
        chosen
    } else {
        PersistedConfig::read(config_path).with_context(|| {
            format!(
                "can't read {} — delete it (or pass --reconfigure) to run setup again",
                config_path.display()
            )
        })?
    };

    // Ensure the persisted config has an HMAC key. The wizard writes a
    // fresh one on first launch; older configs (pre-3.13) won't have the
    // field. `PersistedConfig` keeps `hmac_key` as `Option<Vec<u8>>` with a
    // `#[serde(default)]`, so the `None` case here means a config from a
    // server version before this feature existed — regenerate + persist.
    let hmac_key: Vec<u8> = match persisted.hmac_key {
        Some(ref k) if k.len() == 32 => k.clone(),
        _ => {
            let k = generate_hmac_key();
            let mut updated = persisted.clone();
            updated.hmac_key = Some(k.clone());
            updated.write(config_path)?;
            k
        }
    };

    // PLAN 10.8.4: data_root + phone_dist_dir are derived from the
    // binary location, not user preferences. Always recompute from
    // `current_exe()` on launch so an MSI upgrade or relocation
    // (e.g. "C:\emuluators\portal_controller\" → "C:\Program Files\
    // Skylander Portal Controller\") doesn't leave the persisted
    // config pointing at the old install dir. The persisted values
    // in config.json are kept (write_through) so external tools can
    // still inspect, but the runtime resolution always wins.
    let exe_parent = paths::app_asset_dir();
    let phone_dist_dir = exe_parent.join("phone-dist");
    // PLAN U.5: macOS bundles `data/` under Contents/Resources/ (codesign won't
    // accept it beside the Mach-O in Contents/MacOS/); `app_data_root()` resolves
    // it there. Windows/Linux: unchanged (`<exe_parent>/data`).
    let data_root = paths::app_data_root();
    if persisted.phone_dist_dir != phone_dist_dir || persisted.data_root != data_root {
        info!(
            old_data_root = %persisted.data_root.display(),
            new_data_root = %data_root.display(),
            "overriding stale data_root/phone_dist_dir from config.json with current_exe-derived paths",
        );
    }

    // Phase 16 bundled-RPCS3 model: the portal *control* binary is ALWAYS the
    // patched RPCS3 we ship with the app, driven over IPC. Neither is a user
    // preference — both are determined by the install layout — so, exactly like
    // data_root/phone_dist_dir above (PLAN 10.8.4), recompute them every launch
    // instead of trusting config.json. This transparently repairs configs written
    // by pre-16.5.2.3 / pre-16.9 versions, which persisted `driver_kind: uia`
    // pointed at the user's *stock* RPCS3 (no IPC listener, so figures never
    // load). The user's stock install is still used — as `config_dir` (games.yml
    // + firmware). Working copies live under the runtime dir keyed by
    // profile+figure id, so nothing here rewrites a `.sky`.
    let (rpcs3_exe, driver_kind, config_dir) = match env.system {
        System::Windows => migrate_install_paths(&persisted, &exe_parent),
        System::Mac => migrate_install_paths_macos(
            &persisted,
            &env.bundled_rpcs3_exe,
            env.force_mock,
            env.mac_rpcs3_dir.as_deref(),
        ),
    };
    // Only a Mac replaces a saved folder; demo has none to compare.
    let saved = &persisted.config_dir;
    if driver_kind != DriverKind::Mock && !saved.as_os_str().is_empty() && *saved != config_dir {
        info!(
            saved = %saved.display(),
            used = %config_dir.display(),
            "a Mac's RPCS3 has one data folder, using it in place of the saved one",
        );
    }
    let persisted_equiv = match driver_kind {
        DriverKind::Ipc => PersistedDriverKind::Ipc,
        DriverKind::Uia => PersistedDriverKind::Uia,
        DriverKind::Mock => PersistedDriverKind::Mock,
    };
    if persisted.driver_kind != persisted_equiv || persisted.rpcs3_exe != rpcs3_exe {
        info!(
            old_rpcs3_exe = %persisted.rpcs3_exe.display(),
            new_rpcs3_exe = %rpcs3_exe.display(),
            old_driver = ?persisted.driver_kind,
            new_driver = ?driver_kind,
            demo_chosen = persisted.demo_chosen,
            "the install layout decides the emulator and driver over config.json (working copies untouched)",
        );
    }

    Ok(Config {
        rpcs3_exe,
        config_dir,
        firmware_pack_root: persisted.firmware_pack_root,
        bind_port: persisted.bind_port,
        driver_kind,
        window_mode: persisted.window_mode,
        render_2x: persisted.render_2x,
        log_dir: persisted.log_dir,
        phone_dist_dir,
        data_root,
        hmac_key,
    })
}

/// (Windows) Resolve the install-layout-derived RPCS3 fields from the persisted
/// config plus the running binary's parent dir. Pure; touches no files.
///
/// A saved demo choice, or a saved Mock driver (on Windows only the wizard's
/// demo page ever wrote one), stays demo: no emulator, no RPCS3 folder.
///
/// Otherwise the control binary is ALWAYS the patched RPCS3 shipped at
/// `<exe_parent>/rpcs3/rpcs3.exe` and the driver is IPC, which repairs pre-IPC
/// configs that pinned `driver_kind: uia` to the user's *stock* RPCS3. The
/// returned `config_dir` (the user's install: games.yml + firmware) is the
/// persisted one, falling back to the persisted stock `rpcs3_exe`'s parent for
/// pre-16.9 configs that have none.
///
/// Returns `(rpcs3_exe, driver_kind, config_dir)`.
#[cfg_attr(feature = "dev-tools", allow(dead_code))]
fn migrate_install_paths(
    persisted: &PersistedConfig,
    exe_parent: &std::path::Path,
) -> (PathBuf, DriverKind, PathBuf) {
    if persisted.demo_chosen || matches!(persisted.driver_kind, PersistedDriverKind::Mock) {
        return (PathBuf::new(), DriverKind::Mock, PathBuf::new());
    }
    let rpcs3_exe = exe_parent.join("rpcs3").join("rpcs3.exe");
    let config_dir = if persisted.config_dir.as_os_str().is_empty() {
        persisted
            .rpcs3_exe
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        persisted.config_dir.clone()
    };
    (rpcs3_exe, DriverKind::Ipc, config_dir)
}

/// (macOS) The twin of [`migrate_install_paths`]. In order:
///
/// 1. demo chosen in setup (`demo_chosen`), or `force_mock`
///    (`SKYLANDER_PORTAL_DRIVER=mock`): Mock;
/// 2. else the bundled emulator if there is one: IPC, on `own_dir`
///    ([`mac_rpcs3_dir`](crate::paths::mac_rpcs3_dir)) whatever `config_dir`
///    was saved, as the emulator reads no other (the saved file is left as it
///    is; without a `HOME` the saved one is all there is);
/// 3. else Mock, so a build without the emulator still boots.
///
/// The persisted `driver_kind` is deliberately NOT read: mock-only releases
/// wrote `mock` on their own, and those installs move to the real emulator once
/// it's bundled. `demo_chosen` is what tells a chosen demo from those.
///
/// Returns `(rpcs3_exe, driver_kind, config_dir)`.
#[cfg_attr(feature = "dev-tools", allow(dead_code))]
fn migrate_install_paths_macos(
    persisted: &PersistedConfig,
    bundled_rpcs3_exe: &std::path::Path,
    force_mock: bool,
    own_dir: Option<&std::path::Path>,
) -> (PathBuf, DriverKind, PathBuf) {
    if persisted.demo_chosen || force_mock || !bundled_rpcs3_exe.exists() {
        return (PathBuf::new(), DriverKind::Mock, PathBuf::new());
    }
    let config_dir = own_dir.map_or_else(|| persisted.config_dir.clone(), |dir| dir.to_path_buf());
    (bundled_rpcs3_exe.to_path_buf(), DriverKind::Ipc, config_dir)
}

#[cfg(feature = "dev-tools")]
fn require_path(env: &HashMap<String, String>, key: &str) -> Result<PathBuf> {
    env.get(key)
        .map(PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("missing {key} in .env.dev"))
}

#[cfg(feature = "dev-tools")]
fn read_env_file(path: &str) -> Result<HashMap<String, String>> {
    let raw = std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
    let mut out = HashMap::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            out.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    // A.8.10 — the `--reconfigure` gate. The wizard runs on first launch (no
    // config) OR when `--reconfigure` forces a re-run; an existing config with
    // no flag is read as-is. (The demo-mode `force_mock` short-circuit lives
    // upstream of this in `load`, so it isn't a parameter here.)
    #[test]
    fn reconfigure_forces_the_wizard() {
        assert!(wizard_needed(false, false), "first launch → wizard");
        assert!(
            wizard_needed(false, true),
            "first launch, flag set → wizard"
        );
        assert!(
            wizard_needed(true, true),
            "--reconfigure over an existing config → wizard"
        );
        assert!(
            !wizard_needed(true, false),
            "existing config, no flag → read it, no wizard"
        );
    }

    // PLAN 20.6 — the window-mode wire form is a contract shared by config.json,
    // the `/api/launcher/window-mode` request/response bodies, AND the phone's
    // hand-mirrored `model::WindowMode` enum. Pin it so a rename can't silently
    // desync the phone (which can't share this crate).
    #[test]
    fn window_mode_json_wire_form() {
        assert_eq!(serde_json::to_string(&WindowMode::Tv).unwrap(), "\"tv\"");
        assert_eq!(
            serde_json::to_string(&WindowMode::Desktop).unwrap(),
            "\"desktop\"",
        );
        let parsed: WindowMode = serde_json::from_str("\"desktop\"").unwrap();
        assert_eq!(parsed, WindowMode::Desktop);
        // Existing installs (no persisted value) keep the fullscreen TV mode.
        assert_eq!(WindowMode::default(), WindowMode::Tv);
    }

    // ---- Each config.json that has shipped (openspec BB.2) ----------------
    //
    // Literal JSON, as the releases wrote it, so a serde change that stops
    // reading one fails here. Every shape predates `demo_chosen` but the last.

    const KEY_HEX: &str = "0101010101010101010101010101010101010101010101010101010101010101";

    fn saved(body: &str) -> PersistedConfig {
        let json = format!(
            r#"{{ "firmware_pack_root": "", "bind_port": 8765, "log_dir": "logs",
                 "phone_dist_dir": "phone", "data_root": "data", "hmac_key": "{KEY_HEX}",
                 {body} }}"#
        );
        serde_json::from_str(&json).expect("a shipped config parses")
    }

    /// v1.0.0 to v1.6.0 on Windows: UIA against the user's own binary, before
    /// `config_dir`.
    fn v1_0_uia() -> PersistedConfig {
        saved(r#""rpcs3_exe": "stock/rpcs3.exe", "driver_kind": "uia""#)
    }

    /// v1.2.0 on a Mac: the first mock config the app wrote by itself, before
    /// `config_dir`, `window_mode` and `render_2x` existed.
    fn mac_first_mock_only() -> PersistedConfig {
        saved(r#""rpcs3_exe": "", "driver_kind": "mock""#)
    }

    /// The same as v1.9.12 to v1.9.18 wrote it. The demo page of v1.9.19 to
    /// v1.10.0 wrote these bytes too, so those installs move like any other.
    fn mac_mock_only() -> PersistedConfig {
        saved(
            r#""rpcs3_exe": "", "config_dir": "", "driver_kind": "mock",
               "window_mode": "tv", "render_2x": false"#,
        )
    }

    /// v1.7.0 on: a real setup.
    fn real_ipc() -> PersistedConfig {
        saved(
            r#""rpcs3_exe": "app/rpcs3/rpcs3.exe", "config_dir": "users-rpcs3", "driver_kind": "ipc""#,
        )
    }

    /// The wizard's demo page from this version on.
    fn demo_from_wizard() -> PersistedConfig {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("config.json");
        PersistedConfig::demo(d.path()).write(&path).unwrap();
        PersistedConfig::read(&path).unwrap()
    }

    fn bundled_emulator(tmp: &Path) -> PathBuf {
        let exe = tmp.join("Contents/Resources/rpcs3/RPCS3.app/Contents/MacOS/rpcs3");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, b"stub").unwrap();
        exe
    }

    /// Stands in for the Mac's one folder; the loader only hands it on.
    const OWN: &str = "the-macs-own-rpcs3";

    fn own() -> Option<&'static Path> {
        Some(Path::new(OWN))
    }

    fn mock() -> (PathBuf, DriverKind, PathBuf) {
        (PathBuf::new(), DriverKind::Mock, PathBuf::new())
    }

    #[test]
    fn mac_demo_from_the_wizard_stays_demo_beside_a_bundled_emulator() {
        let tmp = tempfile::tempdir().unwrap();
        let bundled = bundled_emulator(tmp.path());
        let demo = demo_from_wizard();
        assert!(demo.demo_chosen, "the choice survives the file");
        assert_eq!(
            migrate_install_paths_macos(&demo, &bundled, false, own()),
            mock()
        );
    }

    #[test]
    fn windows_demo_from_the_wizard_stays_demo() {
        assert_eq!(
            migrate_install_paths(&demo_from_wizard(), Path::new("app")),
            mock()
        );
    }

    // The choice outranks a saved driver on both systems.
    #[test]
    fn a_demo_choice_outranks_the_saved_driver() {
        let tmp = tempfile::tempdir().unwrap();
        let bundled = bundled_emulator(tmp.path());
        let mut cfg = real_ipc();
        cfg.demo_chosen = true;
        assert_eq!(
            migrate_install_paths_macos(&cfg, &bundled, false, own()),
            mock()
        );
        assert_eq!(migrate_install_paths(&cfg, Path::new("app")), mock());
    }

    #[test]
    fn mac_mock_only_config_moves_to_the_bundled_emulator() {
        let tmp = tempfile::tempdir().unwrap();
        let bundled = bundled_emulator(tmp.path());
        for old in [mac_first_mock_only(), mac_mock_only()] {
            assert!(!old.demo_chosen);
            assert_eq!(
                migrate_install_paths_macos(&old, &bundled, false, own()),
                (bundled.clone(), DriverKind::Ipc, PathBuf::from(OWN))
            );
        }
    }

    #[test]
    fn mac_real_config_drives_the_bundled_emulator_on_the_macs_one_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let bundled = bundled_emulator(tmp.path());
        // It saved `users-rpcs3`.
        assert_eq!(
            migrate_install_paths_macos(&real_ipc(), &bundled, false, own()),
            (bundled.clone(), DriverKind::Ipc, PathBuf::from(OWN))
        );
        // With no HOME to find the folder under, the saved one is all there is.
        assert_eq!(
            migrate_install_paths_macos(&real_ipc(), &bundled, false, None),
            (bundled, DriverKind::Ipc, PathBuf::from("users-rpcs3"))
        );
    }

    #[test]
    fn mac_without_a_bundled_emulator_is_mock() {
        let tmp = tempfile::tempdir().unwrap();
        let absent = tmp.path().join("rpcs3/rpcs3.app/Contents/MacOS/rpcs3");
        assert_eq!(
            migrate_install_paths_macos(&real_ipc(), &absent, false, own()),
            mock()
        );
    }

    // `SKYLANDER_PORTAL_DRIVER=mock` wins even when the emulator is bundled.
    #[test]
    fn mac_env_override_forces_mock_even_when_bundled() {
        let tmp = tempfile::tempdir().unwrap();
        let bundled = bundled_emulator(tmp.path());
        assert_eq!(
            migrate_install_paths_macos(&real_ipc(), &bundled, true, own()),
            mock()
        );
    }

    // The reported bug: an older wizard persisted the UIA driver pointed at the
    // user's *stock* RPCS3 and no `config_dir`; the wizard is skipped on upgrade,
    // so without migration figures never load.
    #[test]
    fn windows_pre_ipc_config_moves_to_the_bundled_emulator() {
        let app = Path::new("app");
        assert_eq!(
            migrate_install_paths(&v1_0_uia(), app),
            (
                app.join("rpcs3").join("rpcs3.exe"),
                DriverKind::Ipc,
                PathBuf::from("stock")
            )
        );
    }

    #[test]
    fn windows_real_config_keeps_its_folder_and_rebinds_the_emulator() {
        let app = Path::new("moved-app");
        assert_eq!(
            migrate_install_paths(&real_ipc(), app),
            (
                app.join("rpcs3").join("rpcs3.exe"),
                DriverKind::Ipc,
                PathBuf::from("users-rpcs3")
            )
        );
    }

    // PLAN 19.3: on Windows a saved Mock was always chosen, marker or not.
    #[test]
    fn windows_saved_mock_stays_mock_without_the_marker() {
        assert_eq!(
            migrate_install_paths(&mac_mock_only(), Path::new("app")),
            mock()
        );
    }

    // ---- The release loader -----------------------------------------------

    fn release_env(dir: &Path, system: System) -> ReleaseEnv {
        ReleaseEnv {
            config_path: dir.join("config.json"),
            runtime_dir: dir.to_path_buf(),
            system,
            force_mock: false,
            reconfigure: false,
            bundled_rpcs3_exe: bundled_emulator(dir),
            // Not made: the loader creates nothing.
            mac_rpcs3_dir: Some(dir.join("home/Library/Application Support/rpcs3")),
        }
    }

    // Demo holds on the run that chose it and on the next, on both systems.
    #[test]
    fn a_demo_choice_holds_on_the_first_run_and_the_next() {
        for system in [System::Mac, System::Windows] {
            let d = tempfile::tempdir().unwrap();
            let env = release_env(d.path(), system);
            let first = load_release(&env, |existing| {
                assert!(existing.is_none());
                Ok(PersistedConfig::demo(d.path()))
            })
            .unwrap();
            let second = load_release(&env, |_| panic!("no wizard on the next launch")).unwrap();
            for cfg in [first, second] {
                assert_eq!(cfg.driver_kind, DriverKind::Mock, "{system:?}");
                assert_eq!(cfg.config_dir, PathBuf::new(), "{system:?}");
            }
        }
    }

    #[test]
    fn a_config_that_wont_parse_is_an_error_naming_the_file() {
        let d = tempfile::tempdir().unwrap();
        let env = release_env(d.path(), System::HOST);
        std::fs::write(&env.config_path, "{ not json").unwrap();
        let err = load_release(&env, |_| panic!("no wizard")).unwrap_err();
        let err = format!("{err:#}");
        assert!(err.contains("config.json"), "{err}");
        assert!(err.contains("key must be a string"), "{err}");
    }

    // `--reconfigure` is also the way out of a broken config.
    #[test]
    fn reconfigure_over_a_broken_config_starts_over() {
        let d = tempfile::tempdir().unwrap();
        let mut env = release_env(d.path(), System::HOST);
        env.reconfigure = true;
        std::fs::write(&env.config_path, "{ not json").unwrap();
        load_release(&env, |existing| {
            assert!(existing.is_none());
            Ok(PersistedConfig::demo(d.path()))
        })
        .unwrap();
        PersistedConfig::read(&env.config_path).expect("rewritten");
    }

    // A cancelled wizard is an error for `load_logged` to show, and leaves the
    // saved config as it was.
    #[test]
    fn a_cancelled_reconfigure_keeps_the_config() {
        let d = tempfile::tempdir().unwrap();
        let mut env = release_env(d.path(), System::HOST);
        env.reconfigure = true;
        real_ipc().write(&env.config_path).unwrap();
        let err = load_release(&env, |_| anyhow::bail!("cancelled")).unwrap_err();
        assert_eq!(err.to_string(), "cancelled");
        assert_eq!(PersistedConfig::read(&env.config_path).unwrap(), real_ipc());
    }

    #[test]
    fn a_config_with_no_key_gets_one_written() {
        let d = tempfile::tempdir().unwrap();
        let env = release_env(d.path(), System::HOST);
        let mut keyless = real_ipc();
        keyless.hmac_key = None;
        keyless.write(&env.config_path).unwrap();
        let cfg = load_release(&env, |_| panic!("no wizard")).unwrap();
        assert_eq!(
            PersistedConfig::read(&env.config_path).unwrap().hmac_key,
            Some(cfg.hmac_key)
        );
    }

    #[test]
    fn the_env_override_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let mut env = release_env(d.path(), System::HOST);
        env.force_mock = true;
        let cfg = load_release(&env, |_| panic!("no wizard")).unwrap();
        assert_eq!(cfg.driver_kind, DriverKind::Mock);
        assert!(!env.config_path.exists());
    }

    // ---- A Mac's one folder (openspec BB.40) -------------------------------

    #[derive(Clone, Default)]
    struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for Captured {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// What `run` logs on this thread.
    fn logged<T>(run: impl FnOnce() -> T) -> (T, String) {
        let out = Captured::default();
        let writer = out.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        // A second live dispatcher: with only one, a call site another test's
        // thread reaches first is cached as never wanted.
        let _other = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());
        let value = tracing::subscriber::with_default(subscriber, run);
        let text = String::from_utf8(out.0.lock().unwrap().clone()).unwrap();
        (value, text)
    }

    const REPLACED: &str = "using it in place of the saved one";

    /// A real setup that saved `folder`, loaded by `system`'s rules.
    fn load_saved_folder(env: &ReleaseEnv, folder: &Path) -> (Config, String) {
        let mut cfg = real_ipc();
        cfg.config_dir = folder.to_path_buf();
        cfg.write(&env.config_path).unwrap();
        let before = std::fs::read(&env.config_path).unwrap();
        let (cfg, log) = logged(|| load_release(env, |_| panic!("no wizard")).unwrap());
        assert_eq!(
            std::fs::read(&env.config_path).unwrap(),
            before,
            "rewritten"
        );
        (cfg, log)
    }

    #[test]
    fn a_mac_config_with_a_picked_folder_loads_on_the_macs_one() {
        let d = tempfile::tempdir().unwrap();
        let env = release_env(d.path(), System::Mac);
        let own = env.mac_rpcs3_dir.clone().unwrap();
        let picked = d.path().join("once-picked");

        let (cfg, log) = load_saved_folder(&env, &picked);

        assert_eq!(cfg.driver_kind, DriverKind::Ipc);
        assert_eq!(cfg.config_dir, own);
        let lines: Vec<_> = log.lines().filter(|l| l.contains(REPLACED)).collect();
        assert_eq!(lines.len(), 1, "{log}");
        for folder in [&picked, &own] {
            let name = folder.display().to_string();
            assert!(lines[0].contains(&name), "{name}: {}", lines[0]);
        }
        assert!(
            !own.exists() && !picked.exists(),
            "the loader made a folder"
        );
    }

    #[test]
    fn a_folder_that_is_used_as_saved_is_not_logged() {
        let d = tempfile::tempdir().unwrap();
        let env = release_env(d.path(), System::Mac);
        let own = env.mac_rpcs3_dir.clone().unwrap();
        for saved in [own.clone(), PathBuf::new()] {
            let (cfg, log) = load_saved_folder(&env, &saved);
            assert_eq!(cfg.config_dir, own);
            assert!(!log.contains(REPLACED), "{saved:?}: {log}");
        }
    }

    // Windows has a folder to choose, and demo uses none.
    #[test]
    fn windows_and_demo_read_what_they_read_before() {
        let d = tempfile::tempdir().unwrap();
        let picked = d.path().join("once-picked");

        let windows = release_env(d.path(), System::Windows);
        let (cfg, log) = load_saved_folder(&windows, &picked);
        assert_eq!(cfg.config_dir, picked);
        assert!(!log.contains(REPLACED), "{log}");

        let mut mac = release_env(d.path(), System::Mac);
        mac.force_mock = true;
        let (cfg, log) = load_saved_folder(&mac, &picked);
        assert_eq!(
            (cfg.driver_kind, cfg.config_dir),
            (DriverKind::Mock, PathBuf::new())
        );
        assert!(!log.contains(REPLACED), "{log}");

        mac.force_mock = false;
        let mut demo = real_ipc();
        demo.demo_chosen = true;
        demo.write(&mac.config_path).unwrap();
        let (cfg, log) = logged(|| load_release(&mac, |_| panic!("no wizard")).unwrap());
        assert_eq!(cfg.config_dir, PathBuf::new());
        assert!(!log.contains(REPLACED), "{log}");
    }

    // The dev runs and the e2e harness name folders of their own, on this Mac.
    #[cfg(feature = "dev-tools")]
    #[test]
    fn the_dev_loader_takes_the_folder_it_is_given() {
        for driver in ["ipc", "uia", "mock"] {
            let env: HashMap<String, String> = [
                ("RPCS3_EXE", "harness/rpcs3"),
                ("RPCS3_CONFIG_DIR", "harness/data"),
                ("SKYLANDER_PORTAL_DRIVER", driver),
            ]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into();
            let cfg = load_dev(&env, || Ok(vec![1; 32])).unwrap();
            assert_eq!(cfg.config_dir, PathBuf::from("harness/data"), "{driver}");
        }
    }
}
