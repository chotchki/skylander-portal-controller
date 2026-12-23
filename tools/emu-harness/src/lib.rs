//! The Rust side of the emulator test harness (openspec AZ): dev-only, speaks
//! the verbs of `rpcs3-patches/harness/` to an emulator that has that series
//! applied and `SKYLANDER_HARNESS=1` in its environment. Knows no game.
//!
//! Unix only; empty elsewhere.
#![cfg(unix)]

pub mod client;
pub mod verbs;
