//! Pure parsers over the byte formats on the user's own disc dump, for what the
//! controller reads off it: the figure roster, the figure portraits and the
//! textures. The game itself still runs in the emulator; nothing here draws,
//! scripts or plays it.
//!
//! Every parser takes `&[u8]` and returns a typed value or a [`FormatError`]
//! naming the format, the field and the offset. No I/O, no `unsafe`, and every
//! length read from a file is checked against what the input holds before
//! anything is allocated for it. Each parser registers in [`registry`]
//! (`test-fixtures` feature), which the property test (`tests/properties.rs`)
//! walks, so a new one is fuzzed from the day it lands.
//!
//! These came from the 2.0 branch's `crates/guac-formats`, cut to what the
//! controller reads (openspec AX.6). Box ids in the comments (AB.3, AQ.36 and
//! the like) are 2.0's, readable with `git show 2.0:openspec/...`.
//!
//! | Module | 2.0 path under `crates/guac-formats/` |
//! |---|---|
//! | `reader` | `src/reader.rs` |
//! | `error` | `src/error.rs` |
//! | [`sfo`] | `src/sfo.rs`, `src/sfo/` |
//! | [`iga`] | `src/iga.rs`, `src/iga/` |
//! | [`igz`] | `src/igz.rs`, `src/igz/{builder,tests}.rs` |
//! | [`igz::layouts`] | `src/igz/layouts.rs`, `src/igz/layouts/{image,script,sprite,tfb,ops,material}.rs` (`Attr` from `edge.rs`) |
//! | [`exports`] | `src/exports.rs`, `src/exports/` |
//! | [`language`] | `src/language.rs`, `src/language/` |
//! | [`toys`] | `src/toys.rs`, `src/toys/` |
//! | [`roster`] | `src/roster.rs`, `src/roster/` |
//! | [`texture`] | `src/texture.rs`, `src/texture/{bc,builder,tests}.rs` |
//! | [`mpeg`] | `src/mpeg.rs`, `src/mpeg/` |
//! | [`registry`] | `src/registry.rs` |

#![forbid(unsafe_code)]

mod error;
pub mod exports;
pub mod iga;
pub mod igz;
pub mod language;
pub mod mpeg;
mod reader;
pub mod roster;
pub mod sfo;
pub mod texture;
pub mod toys;

#[cfg(feature = "test-fixtures")]
pub mod registry;

pub use error::{ErrorKind, FormatError};

/// FNV-1a 32: a `.bld`'s TOC hashes names with it, and IGZ imports name
/// objects and namespaces by it.
pub fn fnv1a32(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811C_9DC5, |h, b| {
        (h ^ u32::from(*b)).wrapping_mul(0x0100_0193)
    })
}
