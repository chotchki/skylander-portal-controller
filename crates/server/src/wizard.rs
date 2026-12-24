//! First-launch config wizard (release builds only).
//!
//! Runs a small egui viewport to collect the RPCS3 executable path and the
//! firmware-pack root, validates them, and writes `config.json` under the
//! resolved runtime dir. Dev builds skip this entirely — they read
//! `.env.dev` in [`crate::config::load`].
//!
//! The wizard is intentionally plain: PLAN 3.15.5 covers the Skylanders
//! aesthetic pass for the launcher, and this wizard should be easy to
//! re-theme alongside the launcher later.

use std::path::{Path, PathBuf};
#[cfg(not(feature = "dev-tools"))]
use std::time::Instant;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::config::{System, WindowMode};
use crate::firmware::Firmware;
use crate::rpcs3_config::ConfigLayout;

// ---- Validation ----------------------------------------------------------

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ValidationError {
    #[error("path does not exist")]
    NotFound,
    #[error("expected a file, got a directory")]
    ExpectedFile,
    #[error("expected a directory, got a file")]
    ExpectedDirectory,
    #[error("file is not named rpcs3.exe")]
    NotRpcs3Exe,
    #[error("no .sky files found anywhere under this directory")]
    NoSkyFiles,
}

/// True if `p` points at an existing `rpcs3.exe` file.
pub fn validate_rpcs3_path(p: &Path) -> Result<(), ValidationError> {
    if !p.exists() {
        return Err(ValidationError::NotFound);
    }
    if !p.is_file() {
        return Err(ValidationError::ExpectedFile);
    }
    match p.file_name().and_then(|s| s.to_str()) {
        Some(n) if n.eq_ignore_ascii_case("rpcs3.exe") => Ok(()),
        _ => Err(ValidationError::NotRpcs3Exe),
    }
}

/// True if `p` is a directory containing at least one `.sky` file (recursive).
pub fn validate_firmware_pack(p: &Path) -> Result<(), ValidationError> {
    if !p.exists() {
        return Err(ValidationError::NotFound);
    }
    if !p.is_dir() {
        return Err(ValidationError::ExpectedDirectory);
    }
    let found = walkdir::WalkDir::new(p)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .any(|e| {
            e.file_type().is_file()
                && e.path()
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.eq_ignore_ascii_case("sky"))
                    .unwrap_or(false)
        });
    if found {
        Ok(())
    } else {
        Err(ValidationError::NoSkyFiles)
    }
}

/// Outcome of checking an RPCS3 install for a *recognized* Skylanders game. The
/// wizard validates the binary, but an install with no supported game in its
/// library can't launch anything — and the serial→game map
/// (`core::game_of_origin_from_serial`) is currently US-centric, so a non-US
/// edition reads as unrecognized. **Advisory only**: a "none recognized" result
/// asks the user for logs (so we can add the edition) rather than blocking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupportedGameCheck {
    /// `n` games in `games.yml` map to a known Skylanders title.
    Recognized(usize),
    /// `total` games present, but none are recognized Skylanders serials.
    NoneRecognized(usize),
    /// No `games.yml` / empty RPCS3 library.
    NoGames,
}

/// Where the emulator reads `games.yml` under its data folder: at the root,
/// but on Windows `config/games.yml`, or a root file only while there is none
/// (it moves that one in, `Emu/games_config.cpp`).
fn games_yml_path(data_dir: &Path, layout: ConfigLayout) -> PathBuf {
    let root = data_dir.join("games.yml");
    match layout {
        ConfigLayout::Unix => root,
        ConfigLayout::Windows => {
            let nested = data_dir.join("config").join("games.yml");
            if nested.is_file() || !root.is_file() {
                nested
            } else {
                root
            }
        }
    }
}

/// Look for a recognized Skylanders game in the `games.yml` the emulator would
/// read from `data_dir`.
pub fn check_supported_game(data_dir: &Path, layout: ConfigLayout) -> SupportedGameCheck {
    let map = skylander_rpcs3_control::games_yml::read_games_yml_at(
        &games_yml_path(data_dir, layout),
        data_dir,
    )
    .unwrap_or_default();
    let total = map.len();
    if total == 0 {
        return SupportedGameCheck::NoGames;
    }
    let recognized = map
        .keys()
        .filter(|s| {
            skylander_core::game_of_origin_from_serial(&skylander_core::GameSerial::new(s.as_str()))
                .is_some()
        })
        .count();
    if recognized > 0 {
        SupportedGameCheck::Recognized(recognized)
    } else {
        SupportedGameCheck::NoneRecognized(total)
    }
}

/// How setup colours one of its lines.
#[cfg_attr(feature = "dev-tools", allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Ok,
    Warn,
    Info,
}

/// What the RPCS3 page says about firmware. Advisory: setup goes on either way.
#[cfg_attr(feature = "dev-tools", allow(dead_code))]
fn firmware_line(firmware: &Firmware) -> (Tone, String) {
    match firmware {
        Firmware::Installed(version) => (
            Tone::Ok,
            match version {
                Some(v) => format!("PS3 firmware {v} found."),
                None => "PS3 firmware found.".to_string(),
            },
        ),
        Firmware::Missing => (
            Tone::Warn,
            "PS3 firmware isn't installed in RPCS3 yet. Open RPCS3 and use File, \
             Install Firmware. You can finish setup first, but games won't start until \
             you have."
                .to_string(),
        ),
        Firmware::Unknown(_) => (
            Tone::Info,
            "Couldn't check for PS3 firmware. If a game won't start, open RPCS3 and \
             use File, Install Firmware."
                .to_string(),
        ),
    }
}

// ---- Heuristic defaults --------------------------------------------------

/// Best-guess RPCS3 install path. Returns the first candidate that exists
/// and validates, else None.
pub fn default_rpcs3_path_guess() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    // Chris's known HTPC layout (per CLAUDE.md — "C:\emuluators\rpcs3").
    candidates.push(PathBuf::from(r"C:\emuluators\rpcs3\rpcs3.exe"));
    candidates.push(PathBuf::from(r"C:\emulators\rpcs3\rpcs3.exe"));

    // %PROGRAMFILES%\RPCS3\rpcs3.exe
    if let Some(pf) = std::env::var_os("PROGRAMFILES") {
        candidates.push(PathBuf::from(pf).join("RPCS3").join("rpcs3.exe"));
    }
    if let Some(pf) = std::env::var_os("PROGRAMFILES(X86)") {
        candidates.push(PathBuf::from(pf).join("RPCS3").join("rpcs3.exe"));
    }

    candidates
        .into_iter()
        .find(|p| validate_rpcs3_path(p).is_ok())
}

/// Best-guess firmware-pack path. Returns the first candidate that exists
/// and contains a `.sky` file, else None.
pub fn default_firmware_pack_guess() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    // Chris's known HTPC pack.
    candidates.push(PathBuf::from(
        r"C:\Users\chris\workspace\Skylanders Characters Pack for RPCS3",
    ));

    if let Some(home) = std::env::var_os("USERPROFILE") {
        let home = PathBuf::from(home);
        candidates.push(
            home.join("Documents")
                .join("Skylanders Characters Pack for RPCS3"),
        );
        candidates.push(
            home.join("Downloads")
                .join("Skylanders Characters Pack for RPCS3"),
        );
    }

    candidates
        .into_iter()
        .find(|p| validate_firmware_pack(p).is_ok())
}

// ---- The words of the pages that differ by system ------------------------

/// The first page's paragraph.
#[cfg_attr(feature = "dev-tools", allow(dead_code))]
fn welcome_text(system: System) -> &'static str {
    match system {
        System::Mac => {
            "This app uses the RPCS3 folder already on this Mac. A Skylanders firmware \
             pack is optional - without one, figures never played here can't be \
             placed yet."
        }
        System::Windows => {
            "We need your RPCS3 install path. A Skylanders firmware pack is optional - \
             without one, figures never played here can't be placed yet."
        }
    }
}

/// The RPCS3 page's paragraphs. Only Windows asks for anything: a Mac's
/// emulator has one data folder and nothing moves it.
#[cfg_attr(feature = "dev-tools", allow(dead_code))]
fn rpcs3_intro(system: System) -> [&'static str; 3] {
    let ask = match system {
        System::Mac => {
            "RPCS3 on a Mac keeps everything in one folder, and this app uses it. \
             There is nothing to choose."
        }
        System::Windows => {
            "Path to your existing RPCS3 (rpcs3.exe). Your games and firmware are read \
             from the folder it's in."
        }
    };
    [
        ask,
        "Games run in a copy of RPCS3 that comes with this app, so you don't need to set \
         that up. It uses your RPCS3 folder, where your firmware, games and game saves \
         already are.",
        WRITES_NOTE,
    ]
}

/// What setup says the app changes in the user's RPCS3 config, by the names
/// RPCS3's settings screen uses and, in brackets, the `config.yml` keys
/// ([`NET_KEYS`](crate::rpcs3_config), `rpcs3_config.rs`).
const WRITES_NOTE: &str = "\
This app also sets three network settings in your RPCS3 config. In RPCS3's settings, \
under Network:\n\
\u{2022} Network Status (Internet enabled): Connected\n\
\u{2022} DNS (DNS address): 8.8.8.8\n\
\u{2022} PSN Status (PSN status): Disconnected\n\
A Skylanders game stalls at start when the emulator says there is no network, and \
Disconnected keeps it from asking for an online sign-in. The app sets these every time \
it starts (demo mode changes nothing) and does not put your old values back.";

/// What a Mac's page says about its one folder.
#[cfg_attr(feature = "dev-tools", allow(dead_code))]
fn mac_folder_line(folder: &Path) -> (Tone, String) {
    if folder.is_dir() {
        (Tone::Ok, format!("RPCS3 folder: {}", folder.display()))
    } else {
        (
            Tone::Warn,
            format!(
                "RPCS3 folder not found: {}. Install RPCS3, open it once, then open \
                 this page again.",
                folder.display()
            ),
        )
    }
}

/// What the page says about the games in the library.
#[cfg_attr(feature = "dev-tools", allow(dead_code))]
fn game_lines(system: System, check: SupportedGameCheck) -> Vec<(Tone, String)> {
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    match check {
        SupportedGameCheck::Recognized(n) => vec![(
            Tone::Ok,
            format!(
                "Found {n} supported Skylanders game{} in your library.",
                plural(n)
            ),
        )],
        SupportedGameCheck::NoneRecognized(total) => {
            let logs = match system {
                System::Mac => "~/Library/Application Support/skylander-portal-controller/logs/",
                System::Windows => "%APPDATA%\\skylander-portal-controller\\logs\\",
            };
            vec![
                (
                    Tone::Warn,
                    format!(
                        "Found {total} game{} in your RPCS3 library, but none are \
                         recognized Skylanders titles — the app likely won't work here.",
                        plural(total)
                    ),
                ),
                (
                    Tone::Info,
                    format!(
                        "If you DO have a Skylanders game installed (especially a non-US \
                         edition), this is likely a gap on our end — please report it \
                         with your logs ({logs}) at \
                         github.com/chotchki/skylander-portal-controller/issues so we \
                         can add it."
                    ),
                ),
            ]
        }
        SupportedGameCheck::NoGames => vec![(
            Tone::Info,
            "No PS3 games found in your RPCS3 library yet — boot a Skylanders game in \
             RPCS3 once so it's added, then continue."
                .to_string(),
        )],
    }
}

// ---- Persisted JSON shape ------------------------------------------------

/// On-disk `config.json` shape. Mirrors [`crate::config::Config`] but owns
/// the serde contract so the runtime Config can grow non-persisted fields
/// without invalidating user configs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersistedConfig {
    pub rpcs3_exe: PathBuf,
    /// RPCS3 data/config root — `games.yml`, installed firmware, per-game
    /// configs. Phase 16 v1 (16.9-lite): the control binary is *our bundled
    /// patched RPCS3*, but firmware + games come from the user's *existing*
    /// RPCS3 install, so this points there (decoupled from `rpcs3_exe`).
    /// `#[serde(default)]` (empty) for pre-16.9 configs → `config::load`
    /// falls back to `rpcs3_exe.parent()`.
    #[serde(default)]
    pub config_dir: PathBuf,
    pub firmware_pack_root: PathBuf,
    pub bind_port: u16,
    pub driver_kind: PersistedDriverKind,
    pub log_dir: PathBuf,
    pub phone_dist_dir: PathBuf,
    pub data_root: PathBuf,
    /// 32-byte HMAC key, serialised as a hex string. `Option` for backwards
    /// compat with pre-3.13 configs; the release `config::load()` path
    /// regenerates and persists if missing.
    #[serde(default, with = "crate::wizard::hex_key_opt")]
    pub hmac_key: Option<Vec<u8>>,
    /// Launcher window presentation (PLAN 20). `#[serde(default)]` so pre-20
    /// configs load as `Tv` (the prior fullscreen behaviour).
    #[serde(default)]
    pub window_mode: crate::config::WindowMode,
    /// 2× (1440p) render pass for the macOS surface-embed (PLAN S). `#[serde(default)]`
    /// so pre-S configs load as `false`. Toggled via the Konami-gated admin UI.
    #[serde(default)]
    pub render_2x: bool,
    /// The user picked demo mode in setup. No config shipped before this field
    /// has it, which is how a chosen demo is told from the `mock` a mock-only
    /// Mac release wrote by itself (openspec BB.2).
    #[serde(default)]
    pub demo_chosen: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PersistedDriverKind {
    Uia,
    Ipc,
    Mock,
}

impl PersistedConfig {
    /// Build a persisted config from the wizard's user-entered paths plus
    /// sensible derived defaults for everything else.
    ///
    /// Phase 16 v1 (16.9-lite): the user points at *their existing* RPCS3
    /// install (`install_rpcs3_exe`) — we use it only for its data/config root
    /// (`config_dir` = its parent: `games.yml` + installed firmware live there).
    /// Portal **control** runs our *bundled patched* RPCS3 staged next to the
    /// app at `<app>/rpcs3/rpcs3.exe`, so `rpcs3_exe` is set to that, not the
    /// user's stock binary (stock RPCS3 has no IPC listener).
    pub fn from_user_paths(
        install_rpcs3_exe: PathBuf,
        firmware_pack_root: PathBuf,
        window_mode: crate::config::WindowMode,
        runtime_dir: &Path,
    ) -> Self {
        let exe_parent = crate::paths::app_asset_dir();

        // Control binary = the bundled patched RPCS3 (release packaging stages it
        // under `<app>/rpcs3/`). Data/config root = the user's existing install.
        let bundled_rpcs3 = exe_parent.join("rpcs3").join("rpcs3.exe");
        let config_dir = install_rpcs3_exe
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or(install_rpcs3_exe);

        PersistedConfig {
            rpcs3_exe: bundled_rpcs3,
            config_dir,
            firmware_pack_root,
            bind_port: 8765,
            // Phase 16 (16.5.2.3): a Windows end-user install ships the *patched*
            // RPCS3, so first-launch persists the IPC driver. (Stock-RPCS3 dev can
            // still force the legacy path with SKYLANDER_PORTAL_DRIVER=uia.)
            driver_kind: PersistedDriverKind::Ipc,
            log_dir: runtime_dir.join("logs"),
            phone_dist_dir: exe_parent.join("phone-dist"),
            data_root: exe_parent.join("data"),
            hmac_key: Some(crate::config::generate_hmac_key()),
            window_mode,
            render_2x: false,
            demo_chosen: false,
        }
    }

    /// macOS twin of [`from_user_paths`]. The user points at their existing RPCS3
    /// **data/config root** directly (no `rpcs3.exe` on macOS), so `config_dir`
    /// is the prompted dir verbatim. Portal **control** still runs the bundled
    /// patched RPCS3 nested in the launcher `.app`
    /// ([`crate::paths::bundled_rpcs3_exe`]), driven over IPC.
    pub fn from_user_config_dir(
        config_dir: PathBuf,
        firmware_pack_root: PathBuf,
        window_mode: crate::config::WindowMode,
        runtime_dir: &Path,
    ) -> Self {
        let exe_parent = crate::paths::app_asset_dir();
        PersistedConfig {
            rpcs3_exe: crate::paths::bundled_rpcs3_exe(),
            config_dir,
            firmware_pack_root,
            bind_port: 8765,
            driver_kind: PersistedDriverKind::Ipc,
            log_dir: runtime_dir.join("logs"),
            phone_dist_dir: exe_parent.join("phone-dist"),
            // Static data ships under Contents/Resources/ inside the .app
            // (codesign rejects non-Mach-O payloads in Contents/MacOS/);
            // `app_data_root` resolves it there, matching `config::load`'s
            // per-launch recompute so the persisted value isn't immediately
            // discarded as "stale".
            data_root: crate::paths::app_data_root(),
            hmac_key: Some(crate::config::generate_hmac_key()),
            window_mode,
            render_2x: false,
            demo_chosen: false,
        }
    }

    /// Build a no-RPCS3 **mock-driver** config. Used by (a) the macOS
    /// production build, which has no AXUIElement driver (PLAN 10.6), and
    /// (b) the Windows demo / no-GPU path (PLAN 19): the dummy driver needs
    /// no RPCS3 binary, firmware, or games — `rpcs3_exe` +
    /// `firmware_pack_root` are empty and `driver_kind` is `Mock`. The phone
    /// bundle + tracked data ship next to the binary in the release artifact.
    ///
    /// The user can later replace this `config.json` if they want a
    /// different bind port, custom data path, etc. — re-running the
    /// app picks up the edited file on next launch.
    pub fn mock_default(runtime_dir: &Path) -> Self {
        let exe_parent = crate::paths::app_asset_dir();

        // Inside a `.app` bundle, `current_exe` is
        // `Contents/MacOS/skylander-portal-controller`, so the data
        // dir lives one level up at `Contents/Resources/data`. Apple's
        // expectation is that `Contents/MacOS/` contains only Mach-O
        // executables — anything else there trips `codesign --deep`
        // ("code object is not signed at all" / "In subcomponent: ..."
        // walking non-binary files). PLAN 10.6 / v1.4.4 release fix.
        // Fall back to `<exe_parent>/data` when we're not inside a
        // bundle (dev `cargo run`, raw zip extracts, future tests).
        let resources_data = exe_parent
            .parent()
            .map(|contents| contents.join("Resources").join("data"))
            .filter(|p| p.is_dir());
        let data_root = resources_data.unwrap_or_else(|| exe_parent.join("data"));

        PersistedConfig {
            rpcs3_exe: PathBuf::new(),
            config_dir: PathBuf::new(), // mock driver — no RPCS3, unused
            firmware_pack_root: PathBuf::new(),
            bind_port: 8765,
            driver_kind: PersistedDriverKind::Mock,
            log_dir: runtime_dir.join("logs"),
            phone_dist_dir: exe_parent.join("phone-dist"),
            data_root,
            hmac_key: Some(crate::config::generate_hmac_key()),
            window_mode: crate::config::WindowMode::Tv,
            render_2x: false,
            demo_chosen: false,
        }
    }

    /// What the wizard's demo page saves: [`mock_default`](Self::mock_default)
    /// marked as a choice, so the loader keeps it.
    pub fn demo(runtime_dir: &Path) -> Self {
        PersistedConfig {
            demo_chosen: true,
            ..Self::mock_default(runtime_dir)
        }
    }

    /// The RPCS3 folder this config points at. `None` for a demo or mock config
    /// that never had one.
    fn install_dir(&self) -> Option<PathBuf> {
        if !self.config_dir.as_os_str().is_empty() {
            Some(self.config_dir.clone())
        } else if self.driver_kind == PersistedDriverKind::Mock {
            None
        } else {
            // Pre-16.9: no `config_dir`, the user's own binary in `rpcs3_exe`.
            self.rpcs3_exe.parent().map(Path::to_path_buf)
        }
    }

    /// Carry over from `old` what setup never asks for.
    ///
    /// | Field | Running setup again |
    /// |---|---|
    /// | `hmac_key`, `bind_port`, `render_2x` | kept: paired phones keep working |
    /// | `log_dir` | kept |
    /// | `config_dir`, `firmware_pack_root`, `window_mode` | on the form, which starts from the saved value |
    /// | `driver_kind`, `demo_chosen` | decided by the page setup finishes on |
    /// | `rpcs3_exe`, `phone_dist_dir`, `data_root` | from the install layout, as at every launch |
    fn keep_unasked(&mut self, old: &PersistedConfig) {
        if old.hmac_key.as_ref().is_some_and(|k| k.len() == 32) {
            self.hmac_key = old.hmac_key.clone();
        }
        self.bind_port = old.bind_port;
        self.render_2x = old.render_2x;
        if !old.log_dir.as_os_str().is_empty() {
            self.log_dir = old.log_dir.clone();
        }
    }

    pub fn read(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }
}

/// Serde helper for `Option<Vec<u8>>` as a hex string — mirrors
/// `config::hex_key` but optional.
mod hex_key_opt {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match bytes {
            Some(b) => s.serialize_some(&hex::encode(b)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
        let maybe = Option::<String>::deserialize(d)?;
        match maybe {
            Some(s) => hex::decode(&s).map(Some).map_err(serde::de::Error::custom),
            None => Ok(None),
        }
    }
}

// ---- What the wizard's pages edit ----------------------------------------

/// The wizard's answers, apart from its screens so the default test run reaches
/// them. Starts from the saved config when there is one (`--reconfigure`).
#[cfg_attr(feature = "dev-tools", allow(dead_code))]
#[derive(Debug, Clone)]
struct WizardForm {
    system: System,
    /// Windows: the path to `rpcs3.exe`. macOS: the emulator's data folder,
    /// which no page edits.
    rpcs3_input: String,
    pack_input: String,
    window_mode: WindowMode,
    saved: Option<PersistedConfig>,
}

#[cfg_attr(feature = "dev-tools", allow(dead_code))]
impl WizardForm {
    /// `rpcs3_guess` and `pack_guess` fill only what no saved config answers,
    /// but on a Mac `rpcs3_guess` is the emulator's folder and replaces a saved
    /// one, which the emulator never read.
    fn new(
        system: System,
        saved: Option<&PersistedConfig>,
        rpcs3_guess: Option<PathBuf>,
        pack_guess: Option<PathBuf>,
    ) -> Self {
        let text = |p: PathBuf| p.display().to_string();
        let saved_dir = saved.and_then(PersistedConfig::install_dir);
        let rpcs3 = match system {
            System::Mac => rpcs3_guess.or(saved_dir),
            System::Windows => saved_dir.map(|dir| dir.join("rpcs3.exe")).or(rpcs3_guess),
        };
        // A saved empty pack is an answer ("skipped"), except from a demo,
        // which never showed the pack page.
        let pack = match saved {
            Some(old)
                if !old.firmware_pack_root.as_os_str().is_empty()
                    || old.driver_kind != PersistedDriverKind::Mock =>
            {
                Some(old.firmware_pack_root.clone())
            }
            _ => pack_guess,
        };
        WizardForm {
            system,
            rpcs3_input: rpcs3.map(text).unwrap_or_default(),
            pack_input: pack.map(text).unwrap_or_default(),
            window_mode: saved.map(|old| old.window_mode).unwrap_or_default(),
            saved: saved.cloned(),
        }
    }

    fn rpcs3_path(&self) -> PathBuf {
        PathBuf::from(self.rpcs3_input.trim())
    }

    fn pack_path(&self) -> PathBuf {
        PathBuf::from(self.pack_input.trim())
    }

    /// The config a full setup saves.
    fn finish(&self, runtime_dir: &Path) -> PersistedConfig {
        let build = match self.system {
            System::Mac => PersistedConfig::from_user_config_dir,
            System::Windows => PersistedConfig::from_user_paths,
        };
        let mut cfg = build(
            self.rpcs3_path(),
            self.pack_path(),
            self.window_mode,
            runtime_dir,
        );
        if let Some(old) = &self.saved {
            cfg.keep_unasked(old);
        }
        cfg
    }

    /// The config the demo page saves. It asks nothing, so a saved config's
    /// answers stay for the next full setup to start from.
    fn finish_demo(&self, runtime_dir: &Path) -> PersistedConfig {
        let mut cfg = PersistedConfig::demo(runtime_dir);
        if let Some(old) = &self.saved {
            cfg.keep_unasked(old);
            cfg.config_dir = old.install_dir().unwrap_or_default();
            cfg.firmware_pack_root = old.firmware_pack_root.clone();
            cfg.window_mode = old.window_mode;
        }
        cfg
    }
}

// ---- egui wizard (release-only) ------------------------------------------

/// The column every setup page is laid out in: centred and capped in width, so
/// the form reads at 10 ft without stretching across an 86" TV.
#[cfg_attr(feature = "dev-tools", allow(dead_code))]
fn page_column(ui: &mut egui::Ui, add_page: impl FnOnce(&mut egui::Ui)) {
    let rect = ui.max_rect();
    let col_w = (rect.width() * 0.6).clamp(720.0, 1100.0);
    ui.vertical_centered(|ui| {
        ui.add_space(rect.height() * 0.08);
        // The height left on the screen: a scroll area given none shows its page
        // through a 64-point strip.
        ui.allocate_ui_with_layout(
            egui::vec2(col_w, ui.available_height()),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                // A short screen scrolls to reach the buttons.
                egui::ScrollArea::vertical().show(ui, add_page);
            },
        );
    });
}

/// `software_gl` is true when [`crate::gl_fallback`] routed the launcher onto
/// the bundled Mesa software renderer — i.e. there's no GPU. In that case the
/// wizard opens straight on the demo-mode page (RPCS3 can't run without a GPU),
/// and the copy explains why. Either way the Welcome page offers an explicit
/// "TRY DEMO MODE" entry (PLAN 19.4).
#[cfg(not(feature = "dev-tools"))]
pub fn run_wizard_blocking(
    saved: Option<&PersistedConfig>,
    runtime_dir: &Path,
    software_gl: bool,
) -> Result<PersistedConfig> {
    use std::sync::{Arc, Mutex};

    use crate::{firmware, fonts, palette, vortex};

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Page {
        Welcome,
        /// Dummy-driver path: no RPCS3 needed. Reached automatically when
        /// there's no GPU, or via the Welcome "TRY DEMO MODE" button.
        Demo,
        Rpcs3,
        FirmwarePack,
        /// PLAN 20 — pick TV (fullscreen) vs Desktop (windowed) launcher.
        Display,
        Done,
    }

    struct WizardState {
        page: Page,
        form: WizardForm,
        result: Option<PersistedConfig>,
        cancelled: bool,
        runtime_dir: PathBuf,
        /// No hardware GPU — the launcher is on the Mesa software renderer
        /// (PLAN 19). Drives the demo-page copy and makes Demo the start page.
        software_gl: bool,
        /// Memoized supported-game advisory: recognize a Skylanders game in the
        /// chosen install, not just the binary. Recomputed only when
        /// `form.rpcs3_input` differs from `game_check_for`, so games.yml isn't
        /// re-read every frame.
        game_check_for: String,
        game_check: Option<SupportedGameCheck>,
        firmware: Option<Firmware>,
    }

    impl WizardState {
        /// Looks again each time, so what was fixed meanwhile shows.
        fn open_rpcs3_page(&mut self) {
            self.game_check = None;
            self.firmware = None;
            self.game_check_for = String::new();
            self.page = Page::Rpcs3;
        }
        /// A Mac asks for nothing, so there is nothing to get wrong.
        fn rpcs3_valid(&self) -> Result<(), ValidationError> {
            match self.form.system {
                System::Mac => Ok(()),
                System::Windows => validate_rpcs3_path(&self.form.rpcs3_path()),
            }
        }
        /// Empty input is now **explicitly valid** — it means "skip the
        /// pack, start empty". Non-empty goes through the normal validator.
        fn pack_valid(&self) -> Result<(), ValidationError> {
            if self.form.pack_input.trim().is_empty() {
                Ok(())
            } else {
                validate_firmware_pack(&self.form.pack_path())
            }
        }
        fn pack_skipped(&self) -> bool {
            self.form.pack_input.trim().is_empty()
        }
        /// Memoized supported-game check for the current `form.rpcs3_input`. `None`
        /// until a valid `rpcs3.exe` is entered; recomputes (one games.yml read)
        /// only when the path changes, never per frame.
        fn supported_game(&mut self) -> Option<SupportedGameCheck> {
            if self.rpcs3_valid().is_err() {
                return None;
            }
            if self.game_check_for != self.form.rpcs3_input {
                self.game_check_for = self.form.rpcs3_input.clone();
                let dir = match self.form.system {
                    System::Mac => Some(self.form.rpcs3_path()),
                    System::Windows => self.form.rpcs3_path().parent().map(Path::to_path_buf),
                };
                self.game_check = Some(dir.as_ref().map_or(SupportedGameCheck::NoGames, |dir| {
                    check_supported_game(dir, ConfigLayout::HOST)
                }));
                self.firmware = dir.map(|dir| firmware::check(&dir, ConfigLayout::HOST));
            }
            self.game_check
        }
    }

    #[cfg(target_os = "macos")]
    let rpcs3_guess = crate::paths::mac_rpcs3_dir();
    #[cfg(not(target_os = "macos"))]
    let rpcs3_guess = default_rpcs3_path_guess();
    let form = WizardForm::new(
        System::HOST,
        saved,
        rpcs3_guess,
        default_firmware_pack_guess(),
    );

    let state = Arc::new(Mutex::new(WizardState {
        // No GPU → RPCS3 can't run, so open straight on the demo page.
        page: if software_gl {
            Page::Demo
        } else {
            Page::Welcome
        },
        form,
        result: None,
        cancelled: false,
        runtime_dir: runtime_dir.to_path_buf(),
        software_gl,
        game_check_for: String::new(),
        game_check: None,
        firmware: None,
    }));

    struct App {
        state: Arc<Mutex<WizardState>>,
        /// Animation clock for the starfield backdrop. Separate from any
        /// wall-clock — driven from `Instant::now()` at app mount.
        started: Instant,
    }

    impl eframe::App for App {
        fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
            // Starfield drifts at 60Hz like the launcher. Without an
            // explicit repaint cadence egui would only repaint on input.
            ctx.request_repaint_after(std::time::Duration::from_millis(16));

            // Esc as a global cancel — fullscreen removes the title-bar X,
            // so keyboard escape is the only always-visible bail-out.
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                let mut s = self.state.lock().unwrap();
                s.cancelled = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }

            let time_s = self.started.elapsed().as_secs_f32();
            let mut s = self.state.lock().unwrap();

            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(palette::SF_3))
                .show(ctx, |ui| {
                    let rect = ui.max_rect();
                    vortex::paint_sky_background(ui.painter(), rect);
                    vortex::paint_starfield(ui.painter(), rect, time_s);

                    page_column(ui, |ui| match s.page {
                        Page::Welcome => render_welcome(ui, ctx, &mut s),
                        Page::Demo => render_demo(ui, ctx, &mut s),
                        Page::Rpcs3 => render_rpcs3(ui, &mut s),
                        Page::FirmwarePack => render_pack(ui, &mut s),
                        Page::Display => render_display(ui, &mut s),
                        Page::Done => render_done(ui, ctx),
                    });
                });
        }
    }

    // ---- Per-page renderers ------------------------------------------

    fn titan(size: f32) -> egui::FontId {
        egui::FontId::new(size, egui::FontFamily::Name(fonts::TITAN_ONE.into()))
    }

    fn heading(ui: &mut egui::Ui, text: &str) {
        ui.label(
            egui::RichText::new(text)
                .font(titan(palette::HEADING_LG * 0.6))
                .color(palette::GOLD_BRIGHT),
        );
        ui.add_space(4.0);
    }

    fn subhead(ui: &mut egui::Ui, text: &str) {
        ui.label(
            egui::RichText::new(text)
                .font(titan(palette::SUBHEAD))
                .color(palette::GOLD_2),
        );
    }

    fn body(ui: &mut egui::Ui, text: &str) {
        ui.label(
            egui::RichText::new(text)
                .size(palette::BODY)
                .color(palette::TEXT),
        );
    }

    /// Rounded gold-outlined singleline input sized for TV viewing.
    fn styled_input(ui: &mut egui::Ui, buf: &mut String, width: f32) {
        let prev_stroke = ui.style().visuals.widgets.inactive.bg_stroke;
        ui.style_mut().visuals.widgets.inactive.bg_stroke =
            egui::Stroke::new(1.5_f32, palette::GOLD_SHADOW);
        ui.style_mut().visuals.widgets.hovered.bg_stroke =
            egui::Stroke::new(1.5_f32, palette::GOLD_MID);
        ui.style_mut().visuals.widgets.active.bg_stroke = egui::Stroke::new(2.0_f32, palette::GOLD);
        ui.add(
            egui::TextEdit::singleline(buf)
                .desired_width(width)
                .font(egui::FontId::proportional(palette::BODY))
                .text_color(palette::TEXT)
                .margin(egui::vec2(10.0, 8.0)),
        );
        ui.style_mut().visuals.widgets.inactive.bg_stroke = prev_stroke;
    }

    fn primary_button(ui: &mut egui::Ui, enabled: bool, label: &str) -> egui::Response {
        let btn = egui::Button::new(
            egui::RichText::new(label)
                .font(titan(palette::SUBHEAD))
                .color(palette::SF_3),
        )
        .fill(palette::GOLD)
        .rounding(egui::Rounding::same(10.0))
        .min_size(egui::vec2(180.0, 52.0));
        ui.add_enabled(enabled, btn)
    }

    fn ghost_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
        let btn = egui::Button::new(
            egui::RichText::new(label)
                .font(titan(palette::SUBHEAD))
                .color(palette::GOLD_BRIGHT),
        )
        .fill(egui::Color32::TRANSPARENT)
        .stroke(egui::Stroke::new(1.5_f32, palette::GOLD_SHADOW))
        .rounding(egui::Rounding::same(10.0))
        .min_size(egui::vec2(140.0, 52.0));
        ui.add(btn)
    }

    fn status_ok(ui: &mut egui::Ui, text: &str) {
        ui.label(
            egui::RichText::new(text)
                .size(palette::BODY)
                .color(palette::SUCCESS_GLOW),
        );
    }

    fn status_err(ui: &mut egui::Ui, text: &str) {
        ui.label(
            egui::RichText::new(text)
                .size(palette::BODY)
                .color(palette::DANGER),
        );
    }

    fn status_info(ui: &mut egui::Ui, text: &str) {
        ui.label(
            egui::RichText::new(text)
                .size(palette::BODY)
                .color(palette::TEXT_DIM),
        );
    }

    fn status_line(ui: &mut egui::Ui, (tone, text): &(Tone, String)) {
        match tone {
            Tone::Ok => status_ok(ui, text),
            Tone::Warn => status_err(ui, text),
            Tone::Info => status_info(ui, text),
        }
    }

    fn render_welcome(ui: &mut egui::Ui, ctx: &egui::Context, s: &mut WizardState) {
        ui.label(
            egui::RichText::new("SKYLANDER PORTAL CONTROLLER")
                .font(titan(palette::HEADING_LG))
                .color(palette::GOLD_BRIGHT),
        );
        ui.add_space(8.0);
        subhead(ui, "FIRST LAUNCH, ABOUT 30 SECONDS");
        ui.add_space(28.0);
        body(ui, welcome_text(s.form.system));
        ui.add_space(48.0);
        ui.horizontal(|ui| {
            if primary_button(ui, true, "NEXT").clicked() {
                s.open_rpcs3_page();
            }
            ui.add_space(12.0);
            // Demo mode: skip RPCS3 entirely and run a built-in dummy portal.
            // For a quick look, a recorded demo, or the PC-only ask (issue #2).
            if ghost_button(ui, "TRY DEMO MODE").clicked() {
                s.page = Page::Demo;
            }
            ui.add_space(12.0);
            if ghost_button(ui, "CANCEL").clicked() {
                s.cancelled = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    /// Demo / dummy-driver page. Reached automatically when there's no GPU
    /// (RPCS3 can't run), or from the Welcome "TRY DEMO MODE" button. Persists
    /// a `Mock` config (no RPCS3, firmware, or games) and finishes. PLAN 19.4.
    fn render_demo(ui: &mut egui::Ui, ctx: &egui::Context, s: &mut WizardState) {
        if s.software_gl {
            heading(ui, "NO GPU DETECTED");
            ui.add_space(8.0);
            body(
                ui,
                "This PC has no hardware graphics, so the emulator (RPCS3) can't run \
                 here. Skylander Portal Controller will start in DEMO MODE with a \
                 built-in dummy portal - perfect for trying the interface.",
            );
            ui.add_space(12.0);
            status_info(
                ui,
                "Launching games and controlling a real portal need a GPU plus your \
                 own RPCS3 install. Set SKYLANDER_GL=hardware to override this check.",
            );
        } else {
            heading(ui, "DEMO MODE");
            ui.add_space(8.0);
            body(
                ui,
                "Run with a built-in dummy portal - no RPCS3, firmware, or games \
                 needed. Great for a quick look or recording a demo. Re-run setup any \
                 time to connect your real RPCS3.",
            );
        }
        ui.add_space(48.0);
        ui.horizontal(|ui| {
            if primary_button(ui, true, "START DEMO MODE").clicked() {
                s.result = Some(s.form.finish_demo(&s.runtime_dir));
                s.page = Page::Done;
            }
            ui.add_space(12.0);
            // Escape hatch: a user who knows they have a GPU the probe missed
            // (or who wants full setup anyway) can proceed to the RPCS3 path.
            if ghost_button(ui, "FULL SETUP INSTEAD").clicked() {
                s.page = Page::Welcome;
            }
            ui.add_space(12.0);
            if ghost_button(ui, "CANCEL").clicked() {
                s.cancelled = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    fn render_rpcs3(ui: &mut egui::Ui, s: &mut WizardState) {
        heading(ui, "STEP 1 OF 3");
        subhead(ui, "RPCS3");
        ui.add_space(24.0);
        for (i, paragraph) in rpcs3_intro(s.form.system).into_iter().enumerate() {
            if i > 0 {
                ui.add_space(6.0);
            }
            body(ui, paragraph);
        }
        ui.add_space(10.0);
        match s.form.system {
            System::Mac => status_line(ui, &mac_folder_line(&s.form.rpcs3_path())),
            System::Windows => {
                ui.horizontal(|ui| {
                    styled_input(ui, &mut s.form.rpcs3_input, 620.0);
                    ui.add_space(8.0);
                    if ghost_button(ui, "BROWSE").clicked()
                        && let Some(p) = rfd::FileDialog::new()
                            .add_filter("rpcs3.exe", &["exe"])
                            .set_title("Select rpcs3.exe")
                            .pick_file()
                    {
                        s.form.rpcs3_input = p.display().to_string();
                    }
                });
                ui.add_space(12.0);
                match s.rpcs3_valid() {
                    Ok(()) => status_ok(ui, "rpcs3.exe found."),
                    Err(e) => status_err(ui, &e.to_string()),
                }
            }
        }
        // The binary alone isn't enough — check the install actually has a
        // recognized Skylanders game. Advisory only (NEXT stays enabled): the
        // recognized-serial set is region-incomplete, so a false "unrecognized"
        // asks for logs rather than trapping the user.
        if let Some(check) = s.supported_game() {
            ui.add_space(6.0);
            for line in game_lines(s.form.system, check) {
                status_line(ui, &line);
            }
        }
        if s.rpcs3_valid().is_ok()
            && let Some(found) = &s.firmware
        {
            ui.add_space(6.0);
            status_line(ui, &firmware_line(found));
        }
        ui.add_space(36.0);
        ui.horizontal(|ui| {
            if ghost_button(ui, "BACK").clicked() {
                s.page = Page::Welcome;
            }
            ui.add_space(12.0);
            if primary_button(ui, s.rpcs3_valid().is_ok(), "NEXT").clicked() {
                s.page = Page::FirmwarePack;
            }
        });
    }

    fn render_pack(ui: &mut egui::Ui, s: &mut WizardState) {
        heading(ui, "STEP 2 OF 3");
        subhead(ui, "FIRMWARE PACK (OPTIONAL)");
        ui.add_space(24.0);
        body(
            ui,
            "Pick the folder with your .sky files. You can leave this blank and re-run \
             setup any time to add one.",
        );
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            styled_input(ui, &mut s.form.pack_input, 620.0);
            ui.add_space(8.0);
            if ghost_button(ui, "BROWSE").clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .set_title("Select firmware pack folder")
                    .pick_folder()
            {
                s.form.pack_input = p.display().to_string();
            }
            if !s.pack_skipped() {
                ui.add_space(8.0);
                if ghost_button(ui, "CLEAR").clicked() {
                    s.form.pack_input.clear();
                }
            }
        });
        ui.add_space(12.0);
        if s.pack_skipped() {
            status_info(
                ui,
                "Skipping the pack - only figures already played here can be placed.",
            );
        } else {
            match s.pack_valid() {
                Ok(()) => status_ok(ui, ".sky files found."),
                Err(e) => status_err(ui, &e.to_string()),
            }
        }
        ui.add_space(36.0);
        ui.horizontal(|ui| {
            if ghost_button(ui, "BACK").clicked() {
                s.open_rpcs3_page();
            }
            ui.add_space(12.0);
            let label = if s.pack_skipped() {
                "NEXT (SKIP PACK)"
            } else {
                "NEXT"
            };
            if primary_button(ui, s.pack_valid().is_ok(), label).clicked() {
                s.page = Page::Display;
            }
        });
    }

    /// PLAN 20 — final setup step: choose TV (fullscreen) vs Desktop (windowed)
    /// launcher. Builds the `PersistedConfig` with the chosen `window_mode`.
    fn render_display(ui: &mut egui::Ui, s: &mut WizardState) {
        heading(ui, "STEP 3 OF 3");
        subhead(ui, "HOW WILL YOU USE THIS?");
        ui.add_space(24.0);
        body(
            ui,
            "Pick how the launcher window behaves. Re-run setup any time to change it.",
        );
        ui.add_space(20.0);

        // Living-room (TV) option — fullscreen, phone-driven (the default).
        let tv_label = "LIVING ROOM - TV + PHONES";
        let tv = if matches!(s.form.window_mode, WindowMode::Tv) {
            primary_button(ui, true, tv_label)
        } else {
            ghost_button(ui, tv_label)
        };
        if tv.clicked() {
            s.form.window_mode = WindowMode::Tv;
        }
        ui.add_space(4.0);
        status_info(
            ui,
            "Fullscreen on the TV; the family drives the portal from their phones (scan the QR).",
        );
        ui.add_space(16.0);

        // Desktop option — a normal resizable window; portal control via a browser.
        let desk_label = "DESKTOP - WINDOWED APP";
        let desk = if matches!(s.form.window_mode, WindowMode::Desktop) {
            primary_button(ui, true, desk_label)
        } else {
            ghost_button(ui, desk_label)
        };
        if desk.clicked() {
            s.form.window_mode = WindowMode::Desktop;
        }
        ui.add_space(4.0);
        status_info(
            ui,
            "A resizable window on this PC; control the portal from a web browser on the same machine.",
        );
        ui.add_space(36.0);

        ui.horizontal(|ui| {
            if ghost_button(ui, "BACK").clicked() {
                s.page = Page::FirmwarePack;
            }
            ui.add_space(12.0);
            if primary_button(ui, true, "FINISH").clicked() {
                // macOS prompts for the data/config root directly (config_dir);
                // Windows prompts for rpcs3.exe and derives config_dir from its
                // parent. Control is the bundled patched RPCS3 on both.
                let cfg = s.form.finish(&s.runtime_dir);
                s.result = Some(cfg);
                s.page = Page::Done;
            }
        });
    }

    fn render_done(ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(
            egui::RichText::new("ALL SET!")
                .font(titan(palette::HEADING_LG))
                .color(palette::GOLD_BRIGHT),
        );
        ui.add_space(12.0);
        body(ui, "Config saved. Launching the server...");
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    let state_for_app = state.clone();
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Skylander Portal Controller — Setup")
            .with_fullscreen(true),
        ..Default::default()
    };
    eframe::run_native(
        "skylander-portal-controller-wizard",
        native_options,
        Box::new(move |cc| {
            // Pull in the launcher's palette (starfield blues + gold
            // accents) and Titan One display face so the wizard and the
            // launcher read as one piece.
            palette::apply(&cc.egui_ctx);
            fonts::register(&cc.egui_ctx);
            Ok(Box::new(App {
                state: state_for_app,
                started: Instant::now(),
            }))
        }),
    )
    .map_err(|e| anyhow::anyhow!("wizard eframe error: {e}"))?;

    let guard = state.lock().unwrap();
    if guard.cancelled || guard.result.is_none() {
        anyhow::bail!(
            "Setup was cancelled and nothing was saved. Start the app again to continue."
        );
    }
    Ok(guard.result.clone().unwrap())
}

// ---- Tests ---------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn rpcs3_validator_accepts_named_exe() {
        let d = tempdir().unwrap();
        let p = d.path().join("rpcs3.exe");
        std::fs::write(&p, b"stub").unwrap();
        assert_eq!(validate_rpcs3_path(&p), Ok(()));
    }

    #[test]
    fn rpcs3_validator_rejects_missing() {
        let d = tempdir().unwrap();
        let p = d.path().join("nope.exe");
        assert_eq!(validate_rpcs3_path(&p), Err(ValidationError::NotFound));
    }

    #[test]
    fn rpcs3_validator_rejects_directory() {
        let d = tempdir().unwrap();
        // Directory passed where file expected.
        assert_eq!(
            validate_rpcs3_path(d.path()),
            Err(ValidationError::ExpectedFile)
        );
    }

    #[test]
    fn rpcs3_validator_rejects_wrong_name() {
        let d = tempdir().unwrap();
        let p = d.path().join("totally-not-rpcs3.exe");
        std::fs::write(&p, b"stub").unwrap();
        assert_eq!(validate_rpcs3_path(&p), Err(ValidationError::NotRpcs3Exe));
    }

    #[test]
    fn supported_game_recognized() {
        let d = tempdir().unwrap();
        let cfg = d.path().join("config");
        std::fs::create_dir_all(&cfg).unwrap();
        // One recognized (Spyro, BLUS30779) + one unknown serial.
        std::fs::write(
            cfg.join("games.yml"),
            "BLUS30779: /games/spyro\nNOPE00000: /games/other\n",
        )
        .unwrap();
        assert_eq!(
            check_supported_game(d.path(), ConfigLayout::Windows),
            SupportedGameCheck::Recognized(1)
        );
    }

    #[test]
    fn supported_game_none_recognized() {
        let d = tempdir().unwrap();
        let cfg = d.path().join("config");
        std::fs::create_dir_all(&cfg).unwrap();
        // Two games, neither a recognized serial (e.g. non-US / digital editions).
        std::fs::write(
            cfg.join("games.yml"),
            "BLES01290: /games/eu-spyro\nNPUB00000: /games/digital\n",
        )
        .unwrap();
        assert_eq!(
            check_supported_game(d.path(), ConfigLayout::Windows),
            SupportedGameCheck::NoneRecognized(2)
        );
    }

    #[test]
    fn supported_game_no_library() {
        // No config/games.yml at all → empty library.
        let d = tempdir().unwrap();
        for layout in [ConfigLayout::Windows, ConfigLayout::Unix] {
            assert_eq!(
                check_supported_game(d.path(), layout),
                SupportedGameCheck::NoGames
            );
        }
    }

    // ---- The Mac page (openspec BB.3) -------------------------------------

    fn games_at(path: &Path, body: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    // A Mac's emulator reads `games.yml` at the root and nowhere else.
    #[test]
    fn a_mac_counts_the_root_games_yml_only() {
        let root = tempdir().unwrap();
        games_at(&root.path().join("games.yml"), "BLUS30968: /g/giants\n");
        let nested = tempdir().unwrap();
        games_at(
            &nested.path().join("config/games.yml"),
            "BLUS30968: /g/giants\n",
        );
        assert_eq!(
            check_supported_game(root.path(), ConfigLayout::Unix),
            SupportedGameCheck::Recognized(1)
        );
        assert_eq!(
            check_supported_game(nested.path(), ConfigLayout::Unix),
            SupportedGameCheck::NoGames
        );
    }

    // Windows reads `config/`; a root file counts only while there is none.
    #[test]
    fn windows_counts_config_games_yml_ahead_of_a_root_one() {
        let d = tempdir().unwrap();
        games_at(&d.path().join("games.yml"), "BLUS30968: /g/giants\n");
        assert_eq!(
            check_supported_game(d.path(), ConfigLayout::Windows),
            SupportedGameCheck::Recognized(1)
        );
        games_at(&d.path().join("config/games.yml"), "NOPE00000: /g/x\n");
        assert_eq!(
            check_supported_game(d.path(), ConfigLayout::Windows),
            SupportedGameCheck::NoneRecognized(1)
        );
    }

    /// Everything the RPCS3 and first pages can say on `system`.
    fn every_line(system: System) -> Vec<String> {
        let here = tempdir().unwrap();
        let mut all = vec![welcome_text(system).to_string()];
        all.extend(rpcs3_intro(system).map(String::from));
        if system == System::Mac {
            all.push(mac_folder_line(Path::new("/Users/k/rpcs3")).1);
            all.push(
                mac_folder_line(here.path())
                    .1
                    .replace(&here.path().display().to_string(), ""),
            );
        }
        for check in [
            SupportedGameCheck::Recognized(1),
            SupportedGameCheck::NoneRecognized(2),
            SupportedGameCheck::NoGames,
        ] {
            all.extend(game_lines(system, check).into_iter().map(|l| l.1));
        }
        for found in [
            Firmware::Installed(Some("4.89".into())),
            Firmware::Installed(None),
            Firmware::Missing,
            Firmware::Unknown("why".into()),
        ] {
            all.push(firmware_line(&found).1);
        }
        all
    }

    #[test]
    fn the_mac_pages_name_no_path_a_mac_doesnt_have() {
        for line in every_line(System::Mac) {
            for windows_only in ["\\", "config/", "rpcs3.exe", "%APPDATA%", "install path"] {
                assert!(!line.contains(windows_only), "{windows_only:?} in {line:?}");
            }
        }
    }

    #[test]
    fn the_windows_pages_name_no_mac_path() {
        for line in every_line(System::Windows) {
            for mac_only in ["~/", "Library/", "on a Mac", "config/games.yml"] {
                assert!(!line.contains(mac_only), "{mac_only:?} in {line:?}");
            }
        }
    }

    /// Lay a page of `page_h` points out on a `screen`, and say what part of
    /// the screen shows it.
    fn page_viewport(screen: egui::Vec2, page_h: f32) -> egui::Rect {
        let ctx = egui::Context::default();
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)),
            ..Default::default()
        };
        let mut seen = egui::Rect::NOTHING;
        // Twice: a scroll area settles its size on the second frame.
        for _ in 0..2 {
            let _ = ctx.run(input(), |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| {
                        page_column(ui, |ui| {
                            let page = egui::vec2(ui.available_width(), page_h);
                            let (rect, _) = ui.allocate_exact_size(page, egui::Sense::hover());
                            seen = rect.intersect(ui.clip_rect());
                        });
                    });
            });
        }
        seen
    }

    // A page that fits shows whole; one that doesn't scrolls in what's left of
    // the screen and not in a strip of it.
    #[test]
    fn a_setup_page_gets_the_whole_screen() {
        let tv = page_viewport(egui::vec2(1920.0, 1080.0), 700.0);
        assert!(tv.height() >= 700.0, "{tv:?}");
        let laptop = page_viewport(egui::vec2(1280.0, 720.0), 900.0);
        assert!(laptop.height() >= 600.0, "{laptop:?}");
        assert!(laptop.max.y <= 720.0, "{laptop:?}");
    }

    // Setup says what it writes (openspec BB.9).
    #[test]
    fn the_rpcs3_page_names_every_setting_the_app_writes() {
        for system in [System::Mac, System::Windows] {
            let page = rpcs3_intro(system).join("\n");
            assert_eq!(crate::rpcs3_config::NET_KEYS.len(), 3);
            for (key, value) in crate::rpcs3_config::NET_KEYS {
                assert!(page.contains(&format!("({key}): {value}")), "{key}: {page}");
            }
            assert!(page.contains("does not put your old values back"), "{page}");
            assert!(!page.contains("only to find"), "{page}");
        }
    }

    // Whatever folder was saved, a Mac's setup saves the emulator's.
    #[test]
    fn a_mac_reconfigure_saves_the_emulators_folder() {
        let d = tempdir().unwrap();
        let mut saved = lived_in(System::Mac, d.path());
        saved.config_dir = d.path().join("once-picked");
        let form = WizardForm::new(System::Mac, Some(&saved), Some("the-one".into()), None);
        let again = form.finish(d.path());
        assert_eq!(again.config_dir, PathBuf::from("the-one"));
        assert_eq!(again.hmac_key, saved.hmac_key);
    }

    #[test]
    fn firmware_pack_accepts_dir_with_sky() {
        let d = tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("sub").join("nested")).unwrap();
        std::fs::write(d.path().join("sub").join("nested").join("test.sky"), b"").unwrap();
        assert_eq!(validate_firmware_pack(d.path()), Ok(()));
    }

    #[test]
    fn firmware_pack_rejects_empty() {
        let d = tempdir().unwrap();
        assert_eq!(
            validate_firmware_pack(d.path()),
            Err(ValidationError::NoSkyFiles)
        );
    }

    #[test]
    fn firmware_pack_rejects_nonexistent() {
        let p = PathBuf::from(r"C:\definitely\not\a\real\path\zzz");
        assert_eq!(validate_firmware_pack(&p), Err(ValidationError::NotFound));
    }

    #[test]
    fn firmware_pack_rejects_file() {
        let d = tempdir().unwrap();
        let p = d.path().join("a.sky");
        std::fs::write(&p, b"").unwrap();
        assert_eq!(
            validate_firmware_pack(&p),
            Err(ValidationError::ExpectedDirectory)
        );
    }

    #[test]
    fn firmware_pack_rejects_dir_without_sky() {
        let d = tempdir().unwrap();
        std::fs::write(d.path().join("readme.txt"), b"").unwrap();
        std::fs::write(d.path().join("poster.png"), b"").unwrap();
        assert_eq!(
            validate_firmware_pack(d.path()),
            Err(ValidationError::NoSkyFiles)
        );
    }

    #[test]
    fn defaults_return_option() {
        // These probe real filesystem candidates and may return Some or None
        // depending on the test host. Just exercise the candidate list and
        // assert the result is a valid Option (no panic, no error).
        let _ = default_rpcs3_path_guess();
        let _ = default_firmware_pack_guess();
    }

    // PLAN 20.2: a config.json written before the window-mode step has no
    // `window_mode` key — it must default to Tv (the prior fullscreen behaviour).
    #[test]
    fn persisted_config_defaults_window_mode_to_tv_when_absent() {
        let json = r#"{
            "rpcs3_exe": "C:/rpcs3/rpcs3.exe",
            "firmware_pack_root": "C:/pack",
            "bind_port": 8765,
            "driver_kind": "ipc",
            "log_dir": "C:/logs",
            "phone_dist_dir": "C:/phone",
            "data_root": "C:/data"
        }"#;
        let cfg: PersistedConfig = serde_json::from_str(json).unwrap();
        assert_eq!(cfg.window_mode, crate::config::WindowMode::Tv);
    }

    #[test]
    fn persisted_config_roundtrips_desktop_window_mode() {
        let runtime = tempdir().unwrap();
        let mut cfg = PersistedConfig::mock_default(runtime.path());
        cfg.window_mode = crate::config::WindowMode::Desktop;
        let json = serde_json::to_string(&cfg).unwrap();
        let back: PersistedConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.window_mode, crate::config::WindowMode::Desktop);
    }

    #[test]
    fn from_user_paths_carries_window_mode() {
        let runtime = tempdir().unwrap();
        let cfg = PersistedConfig::from_user_paths(
            PathBuf::from("C:/rpcs3/rpcs3.exe"),
            PathBuf::from("C:/pack"),
            crate::config::WindowMode::Desktop,
            runtime.path(),
        );
        assert_eq!(cfg.window_mode, crate::config::WindowMode::Desktop);
    }

    #[test]
    fn mock_default_window_mode_is_tv() {
        let runtime = tempdir().unwrap();
        let cfg = PersistedConfig::mock_default(runtime.path());
        assert_eq!(cfg.window_mode, crate::config::WindowMode::Tv);
    }

    #[test]
    fn persisted_config_round_trip() {
        let d = tempdir().unwrap();
        let rpcs3 = d.path().join("rpcs3.exe");
        std::fs::write(&rpcs3, b"").unwrap();
        let pack = d.path().join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join("a.sky"), b"").unwrap();

        let cfg = PersistedConfig::from_user_paths(
            rpcs3.clone(),
            pack.clone(),
            crate::config::WindowMode::Tv,
            d.path(),
        );
        let json_path = d.path().join("config.json");
        cfg.write(&json_path).unwrap();

        let reloaded = PersistedConfig::read(&json_path).unwrap();
        assert_eq!(cfg, reloaded);
        // v1 (16.9-lite): the user's pointed rpcs3.exe becomes the data/config
        // root (`config_dir` = its parent); control uses the bundled patched
        // binary, so `rpcs3_exe` is derived (…/rpcs3/rpcs3.exe), not the input.
        assert_eq!(reloaded.config_dir, rpcs3.parent().unwrap());
        assert_eq!(
            reloaded.rpcs3_exe.file_name().unwrap(),
            std::ffi::OsStr::new("rpcs3.exe")
        );
        assert!(reloaded.rpcs3_exe.parent().unwrap().ends_with("rpcs3"));
        assert_eq!(reloaded.firmware_pack_root, pack);
        assert_eq!(reloaded.bind_port, 8765);
        assert_eq!(reloaded.driver_kind, PersistedDriverKind::Ipc);
    }

    // U.6: the mac constructor takes the data/config root verbatim (no .parent())
    // and seeds IPC against the bundled patched RPCS3 (file_name == "rpcs3", no
    // `.exe`).
    #[cfg(target_os = "macos")]
    #[test]
    fn from_user_config_dir_sets_ipc_and_keeps_config_dir_verbatim() {
        let d = tempdir().unwrap();
        let cfg_root = d.path().join("rpcs3-data");
        std::fs::create_dir_all(&cfg_root).unwrap();
        let cfg = PersistedConfig::from_user_config_dir(
            cfg_root.clone(),
            PathBuf::new(),
            crate::config::WindowMode::Tv,
            d.path(),
        );
        assert_eq!(cfg.driver_kind, PersistedDriverKind::Ipc);
        assert_eq!(cfg.config_dir, cfg_root); // verbatim — no .parent()
        assert_eq!(
            cfg.rpcs3_exe.file_name().unwrap(),
            std::ffi::OsStr::new("rpcs3")
        );
    }

    // ---- Running setup again (openspec BB.6) -------------------------------

    /// A config as a full setup leaves it, then edited by everything setup
    /// doesn't ask about: a moved port, the 2x toggle, a log folder.
    fn lived_in(system: System, dir: &Path) -> PersistedConfig {
        type Build = fn(PathBuf, PathBuf, WindowMode, &Path) -> PersistedConfig;
        let pack = dir.join("pack");
        let (install, build): (PathBuf, Build) = match system {
            System::Mac => (
                dir.join("rpcs3-data"),
                PersistedConfig::from_user_config_dir,
            ),
            System::Windows => (
                dir.join("rpcs3").join("rpcs3.exe"),
                PersistedConfig::from_user_paths,
            ),
        };
        let mut cfg = build(install, pack, WindowMode::Desktop, dir);
        cfg.bind_port = 9123;
        cfg.render_2x = true;
        cfg.log_dir = dir.join("my-logs");
        cfg
    }

    /// Setup run again with nothing changed: guesses that differ from what is
    /// saved, so one leaking into the form shows.
    fn rerun(system: System, saved: &PersistedConfig) -> WizardForm {
        let found = match system {
            System::Mac => saved.config_dir.clone(),
            System::Windows => PathBuf::from("guessed/rpcs3.exe"),
        };
        WizardForm::new(
            system,
            Some(saved),
            Some(found),
            Some(PathBuf::from("guessed-pack")),
        )
    }

    #[test]
    fn reconfigure_with_nothing_changed_writes_back_an_equal_config() {
        for system in [System::Mac, System::Windows] {
            let d = tempdir().unwrap();
            let saved = lived_in(system, d.path());
            let again = rerun(system, &saved).finish(d.path());
            assert_eq!(again, saved, "{system:?}");
        }
    }

    // The same through the loader and the file, as `--reconfigure` runs it.
    #[test]
    fn reconfigure_through_the_loader_leaves_the_file_equal() {
        for system in [System::Mac, System::Windows] {
            let d = tempdir().unwrap();
            let env = crate::config::ReleaseEnv {
                config_path: d.path().join("config.json"),
                runtime_dir: d.path().to_path_buf(),
                system,
                force_mock: false,
                reconfigure: true,
                bundled_rpcs3_exe: d.path().join("absent"),
            };
            let saved = lived_in(system, d.path());
            saved.write(&env.config_path).unwrap();
            let cfg = crate::config::load_release(&env, |existing| {
                Ok(rerun(system, existing.expect("the saved config")).finish(d.path()))
            })
            .unwrap();
            assert_eq!(Some(&cfg.hmac_key), saved.hmac_key.as_ref());
            assert_eq!(PersistedConfig::read(&env.config_path).unwrap(), saved);
        }
    }

    #[test]
    fn a_first_run_takes_the_guesses_and_makes_a_new_key() {
        let d = tempdir().unwrap();
        let form = WizardForm::new(
            System::Windows,
            None,
            Some(PathBuf::from("guessed/rpcs3.exe")),
            Some(PathBuf::from("guessed-pack")),
        );
        assert_eq!(form.rpcs3_input, "guessed/rpcs3.exe");
        assert_eq!(form.pack_input, "guessed-pack");
        let (a, b) = (form.finish(d.path()), form.finish(d.path()));
        assert_eq!(a.bind_port, 8765);
        assert!(!a.render_2x);
        assert_eq!(a.hmac_key.as_ref().map(Vec::len), Some(32));
        assert_ne!(a.hmac_key, b.hmac_key, "each first run makes its own");
    }

    #[test]
    fn a_skipped_pack_stays_skipped() {
        let d = tempdir().unwrap();
        let mut saved = lived_in(System::Windows, d.path());
        saved.firmware_pack_root = PathBuf::new();
        let form = rerun(System::Windows, &saved);
        assert_eq!(form.pack_input, "");
    }

    #[test]
    fn a_change_on_the_form_is_saved_and_the_rest_kept() {
        let d = tempdir().unwrap();
        let saved = lived_in(System::Mac, d.path());
        let mut form = rerun(System::Mac, &saved);
        form.rpcs3_input = "elsewhere".into();
        form.window_mode = WindowMode::Tv;
        let again = form.finish(d.path());
        assert_eq!(again.config_dir, PathBuf::from("elsewhere"));
        assert_eq!(again.window_mode, WindowMode::Tv);
        assert_eq!(again.hmac_key, saved.hmac_key);
        assert_eq!(again.bind_port, 9123);
        assert!(again.render_2x);
    }

    // Demo chosen on a second run keeps the pairing too, and switching back
    // starts from the same answers.
    #[test]
    fn demo_on_a_rerun_keeps_the_pairing_and_the_answers() {
        for system in [System::Mac, System::Windows] {
            let d = tempdir().unwrap();
            let saved = lived_in(system, d.path());
            let demo = rerun(system, &saved).finish_demo(d.path());
            assert!(demo.demo_chosen);
            assert_eq!(demo.driver_kind, PersistedDriverKind::Mock);
            assert_eq!(demo.hmac_key, saved.hmac_key);
            assert_eq!(demo.bind_port, 9123);
            assert!(demo.render_2x);
            let back = rerun(system, &demo).finish(d.path());
            assert_eq!(back, saved, "{system:?}");
        }
    }

    // A first-run demo never asked for a pack or a folder, so the next full
    // setup guesses both.
    #[test]
    fn full_setup_after_a_first_run_demo_takes_the_guesses() {
        let d = tempdir().unwrap();
        let demo = PersistedConfig::demo(d.path());
        let form = rerun(System::Windows, &demo);
        assert_eq!(form.rpcs3_input, "guessed/rpcs3.exe");
        assert_eq!(form.pack_input, "guessed-pack");
        assert!(!form.finish(d.path()).demo_chosen);
    }

    // Pre-16.9 configs have no `config_dir`: the form names the user's binary.
    #[test]
    fn a_config_with_no_folder_starts_from_its_binary() {
        let d = tempdir().unwrap();
        let mut saved = lived_in(System::Windows, d.path());
        saved.config_dir = PathBuf::new();
        saved.rpcs3_exe = d.path().join("stock").join("rpcs3.exe");
        saved.driver_kind = PersistedDriverKind::Uia;
        let form = rerun(System::Windows, &saved);
        assert_eq!(form.rpcs3_path(), saved.rpcs3_exe);
    }
}
