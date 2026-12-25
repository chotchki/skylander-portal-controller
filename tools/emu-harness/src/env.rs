//! The harness's dev keys: the process environment first, then the worktree's
//! own `.env.dev`. From 2.0's `env.rs`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// The patched emulator's binary, `.../RPCS3.app/Contents/MacOS/rpcs3`.
pub const EXE: &str = "HARNESS_EXE";
/// The isolated HOME `home init` builds.
pub const HOME: &str = "HARNESS_HOME";
/// A savestate the live tests boot from.
pub const SAVESTATE: &str = "HARNESS_SAVESTATE";
/// A `.sky` file the live tests place (read, never written).
pub const FIGURE: &str = "HARNESS_FIGURE";
/// A picture of the game's title screen, which the live tests know it by.
pub const TITLE: &str = "HARNESS_TITLE";
/// Where each session's screenshots, savestates and logs land.
pub const OUT_DIR: &str = "HARNESS_OUT_DIR";

/// `key` from the environment, else from the worktree's `.env.dev`. An empty
/// value counts as unset.
pub fn key(key: &str) -> Option<String> {
    let dotenv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.env.dev");
    resolve(
        key,
        std::env::var(key).ok(),
        std::fs::read_to_string(dotenv).ok().as_deref(),
    )
}

/// The path `name` holds; the error names the key.
pub fn require(name: &str) -> Result<PathBuf> {
    named(name, key(name))
}

fn named(name: &str, value: Option<String>) -> Result<PathBuf> {
    value
        .map(PathBuf::from)
        .with_context(|| format!("set {name} (in the environment or the worktree's .env.dev)"))
}

/// A variable that is set, even to nothing, decides: `.env.dev` is the fallback
/// for an unset one only.
fn resolve(key: &str, var: Option<String>, dotenv: Option<&str>) -> Option<String> {
    match var {
        Some(value) => (!value.is_empty()).then_some(value),
        None => dotenv_value(dotenv?, key),
    }
}

/// The value `.env.dev` text gives `key`: the last `KEY=value` line wins, as a
/// shell's `source` would have it, and surrounding quotes are dropped.
fn dotenv_value(text: &str, key: &str) -> Option<String> {
    text.lines()
        .rev()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with('#') {
                return None;
            }
            let (k, v) = line.split_once('=')?;
            (k.trim() == key).then(|| v.trim().trim_matches('"').to_owned())
        })
        .find(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotenv_lines_resolve_the_last_uncommented_value() {
        let text = "# HARNESS_HOME=/commented\nHARNESS_HOME=/a\nOTHER=1\nHARNESS_HOME = \"/b c\"\nEMPTY=\n";
        assert_eq!(dotenv_value(text, HOME).as_deref(), Some("/b c"));
        assert_eq!(dotenv_value(text, "OTHER").as_deref(), Some("1"));
        assert_eq!(dotenv_value(text, "EMPTY"), None);
        assert_eq!(dotenv_value(text, "MISSING"), None);
    }

    #[test]
    fn the_environment_wins_over_the_file_even_when_empty() {
        let file = Some("HARNESS_EXE=/from-file\n");
        assert_eq!(
            resolve(EXE, Some("/from-env".into()), file).as_deref(),
            Some("/from-env")
        );
        assert_eq!(resolve(EXE, Some(String::new()), file), None);
        assert_eq!(resolve(EXE, None, file).as_deref(), Some("/from-file"));
        assert_eq!(resolve(EXE, None, None), None);
    }

    #[test]
    fn a_missing_key_is_named() {
        for name in [EXE, HOME, SAVESTATE, FIGURE, TITLE, OUT_DIR] {
            let err = named(name, None).unwrap_err().to_string();
            assert!(err.contains(name), "{err}");
        }
        assert_eq!(named(HOME, Some("/h".into())).unwrap(), PathBuf::from("/h"));
    }
}
