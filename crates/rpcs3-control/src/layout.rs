//! Where the emulator keeps its files under its data folder, which differs by
//! system.

/// `fs::get_config_dir(true)` in RPCS3 adds `config/` on Windows only. A value
/// rather than a `cfg!` so both layouts are tested on every OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigLayout {
    Windows,
    Unix,
}

impl ConfigLayout {
    /// The layout of the emulator this build drives.
    pub const HOST: Self = if cfg!(windows) {
        Self::Windows
    } else {
        Self::Unix
    };
}
