//! Reads the user's own disc dump, opened read-only and never written, for what
//! the controller wants off it: which disc it is, and its figure roster and
//! portraits, written into a cache outside any git working tree. The game
//! itself still runs in the emulator; nothing here draws, scripts or plays it.
//! Nothing in the product calls this crate yet.
//!
//! [`root::CacheRoot`] resolves and checks where output goes, [`open`] hashes
//! the dump, checks it against [`known::KNOWN_DUMPS`] and opens its identity
//! dir, and [`driver::write_roster`] writes the roster and portraits into it
//! and marks it complete. The parsing is `skylander-disc-formats`'; this crate
//! owns the filesystem, the hashing and the manifest.
//!
//! These came from the 2.0 branch's `crates/guac-extract` and `crates/guac-ir`,
//! cut to the roster (openspec AX.7). Box ids in the comments (AB.18, AS.4 and
//! the like) are 2.0's, readable with `git show 2.0:openspec/...`.
//!
//! | Module | 2.0 path |
//! |---|---|
//! | [`dump`] | `crates/guac-extract/src/dump.rs` |
//! | [`known`] | `crates/guac-extract/src/known.rs` |
//! | `report` | `crates/guac-extract/src/report.rs` |
//! | [`root`] | `crates/guac-extract/src/root.rs` |
//! | [`extract`] | `crates/guac-extract/src/extract.rs` |
//! | [`roster`] | `crates/guac-extract/src/roster.rs` |
//! | [`driver`] | `crates/guac-extract/src/stages.rs` (`roster_stage`, `put`) |
//! | [`format`](mod@format) | `crates/guac-extract/src/intros.rs` (`IrFormat`) |
//! | `error` | `crates/guac-extract/src/error.rs` |
//! | [`magic`] | `crates/guac-extract/src/magic.rs` (its guard: `tests/no_game_bytes.rs`) |
//! | [`ir`] | `crates/guac-ir/src/lib.rs` (version header, RON and postcard) |
//! | [`ir::identity`] | `crates/guac-ir/src/identity.rs` |
//! | [`ir::roster`] | `crates/guac-ir/src/roster.rs` |

#![forbid(unsafe_code)]

pub mod driver;
pub mod dump;
mod error;
pub mod extract;
pub mod format;
pub mod ir;
pub mod known;
pub mod magic;
mod report;
pub mod root;
pub mod roster;

pub use error::{DiscError, Result};
pub use extract::{DirState, IdentityDir, Manifest, Opened, Stale, open};
pub use ir::IR_VERSION;
pub use root::{CacheRoot, RootMode};

/// The cache folder's layout version. A manifest written under another layout
/// or [`IR_VERSION`] is stale and its identity dir is deleted and rebuilt. 1
/// holds `manifest.json`, `ir/roster.{ron,postcard}` and
/// `portraits/<figure id>.png`.
pub const LAYOUT_VERSION: u32 = 1;

/// The parts a complete cache holds (the manifest's `parts`), each recorded
/// once its files are in.
pub const PARTS: [&str; 2] = [roster::ROSTER, roster::PORTRAITS];
