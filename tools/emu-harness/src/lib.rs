//! The Rust side of the emulator test harness (openspec AZ): dev-only tooling
//! that boots the patched emulator for a test, holds it still, looks at its
//! screen and feeds it input. Knows no game. Unix only; empty elsewhere.
//!
//! - [`home`]: the isolated HOME the emulator runs in, and its refusals.
//! - [`session`]: preflight, launch, the watchdog that outlives this process,
//!   and the check that the real RPCS3 folders came through untouched. The
//!   emulator runs in a process group of its own, ended with it.
//! - [`verbs`], [`client`], [`control`]: the wire of
//!   `rpcs3-patches/harness/`, and the steps built on it.
//! - [`pad`]: the pad-script file.
//! - `pine` (private): paused reads of guest memory over RPCS3's PINE server,
//!   reached through a [`session::Session`], which owns the connection, or
//!   [`control::Control::read_memory`], which keeps none.
//! - [`picture`]: screenshots judged by FLIP against a reference.
//! - [`script`], [`runner`]: a whole scripted session, boot to end.
//! - [`env`], [`paths`]: the `HARNESS_*` keys and the refusal to write inside
//!   a git work tree.
//!
//! The `emu-harness` binary is the CLI: `home init --dump <dir>`, then `boot`
//! (which holds the session until stdin closes) and, from another shell,
//! `state`, `pause-at <flip>`, `resume`, `screenshot`, `savestate`,
//! `read <addr> <len>`,
//! `pad-load <script.ron> <frame>` (clears both ports' schedules first),
//! `pad-clear` and `pad-state <port> [<frame>]`. `run <script>` boots, plays a
//! script and ends; `compare <a> <b>` judges two pictures.
#![cfg(unix)]

pub mod client;
pub mod control;
pub mod env;
pub mod home;
pub mod identity;
pub mod listing;
pub mod outputs;
pub mod pad;
pub mod paths;
pub mod picture;
mod pine;
pub mod rpcs3_log;
pub mod runner;
pub mod script;
pub mod session;
pub mod template;
pub mod verbs;

pub use pine::{EmuStatus, ScanResult, Span};
