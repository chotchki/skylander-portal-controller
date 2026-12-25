//! Library surface. `main.rs` wires these modules together into the binary;
//! integration tests under `tests/` import what they need directly.

pub mod badge;
pub mod badge_text;
pub mod compositor;
pub mod config;
pub mod display_mode;
pub mod embedded_assets;
pub mod firewall;
pub mod firmware;
pub mod fonts;
pub mod gl_fallback;
pub mod holder;
pub mod http;
pub mod kaos;
pub mod library;
pub mod listen;
pub mod logging;
pub mod mdns;
mod pairing;
pub mod palette;
pub mod paths;
mod phone_words;
pub mod profiles;
pub mod round_qr;
pub mod rpcs3_config;
pub mod rpcs3_folder;
#[cfg(feature = "sky-stats")]
pub mod sky_edit;
#[cfg(feature = "sky-stats")]
pub mod sky_stats;
pub mod startup;
pub mod state;
#[cfg(feature = "test-hooks")]
pub mod test_exit;
pub mod test_hidden;
#[cfg(test)]
mod test_log;
pub mod ui;
pub mod vortex;
pub mod wizard;
pub mod working_copies;
