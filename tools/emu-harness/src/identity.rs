//! The line that says which binary a session ran: its hash, what it calls
//! itself, which patch series it holds as far as its strings say, and whatever
//! its build wrote beside it. From 2.0's `identity.rs`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};

/// The build's own record, beside the `.app` (or beside a bare binary).
pub const BUILD_RECORD: &str = "harness-build.txt";

/// A string each series compiles into the binary: P1 reads the socket's path,
/// P8 alone reads the 2x surface switch (Mac), the harness series reads its gate,
/// and H3 logs a fatal error under these words.
const MARKERS: [(&str, &str); 4] = [
    ("p1", "SKYLANDER_IPC_PATH"),
    ("p8", "SKYLANDER_SURFACE_2X"),
    ("harness", "SKYLANDER_HARNESS"),
    ("h3", "Harness: fatal error, exiting"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub binary: PathBuf,
    pub sha256: String,
    /// The series whose marker string the binary holds.
    pub series: Vec<&'static str>,
    /// What `--version` printed.
    pub version: Option<String>,
    record: Option<String>,
}

impl Identity {
    pub fn of(exe: &Path) -> Result<Self> {
        let bytes = std::fs::read(exe).with_context(|| format!("reading {}", exe.display()))?;
        let series = MARKERS
            .iter()
            .filter(|(_, marker)| holds(&bytes, marker.as_bytes()))
            .map(|(name, _)| *name)
            .collect();
        Ok(Self {
            binary: exe.to_path_buf(),
            sha256: Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            series,
            version: None,
            record: record_path(exe).and_then(|p| std::fs::read_to_string(p).ok()),
        })
    }

    pub fn has(&self, series: &str) -> bool {
        self.series.contains(&series)
    }

    /// The record's value on the line starting `key`.
    fn recorded(&self, key: &str) -> Option<&str> {
        self.record
            .as_deref()?
            .lines()
            .find_map(|l| l.strip_prefix(key).map(str::trim))
    }

    /// One line, `key=value` pairs; `?` for what isn't known.
    pub fn line(&self) -> String {
        let series = if self.series.is_empty() {
            "none".to_owned()
        } else {
            self.series.join(",")
        };
        let mut line = format!(
            "harness sha256={} version=\"{}\" series={series} base={} series-commit=\"{}\"",
            self.sha256,
            self.version.as_deref().unwrap_or("?"),
            self.recorded("upstream pin ").unwrap_or("?"),
            self.recorded("repo commit ").unwrap_or("?"),
        );
        if self.record.is_none() {
            line.push_str(&format!(" (no {BUILD_RECORD} beside the binary)"));
        } else if self.recorded("sha256 ") != Some(self.sha256.as_str()) {
            line.push_str(&format!(" (the binary doesn't match its {BUILD_RECORD})"));
        }
        line
    }
}

fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    let first = needle[0];
    haystack
        .windows(needle.len())
        .any(|w| w[0] == first && w == needle)
}

/// The bundle `exe` runs from, for `<dir>/<name>.app/Contents/MacOS/<exe>`.
pub(crate) fn app_bundle(exe: &Path) -> Option<&Path> {
    let app = exe.parent()?.parent()?.parent()?;
    app.extension().is_some_and(|e| e == "app").then_some(app)
}

fn record_path(exe: &Path) -> Option<PathBuf> {
    Some(app_bundle(exe).unwrap_or(exe).parent()?.join(BUILD_RECORD))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle(tmp: &Path, bytes: &[u8]) -> PathBuf {
        let exe = tmp.join("out/RPCS3.app/Contents/MacOS/rpcs3");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, bytes).unwrap();
        exe
    }

    // SHA-256 of "abc".
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    /// The record from the script's own `echo` lines, so its keys can't be
    /// renamed there and leave the identity line with `?`.
    fn as_build_sh_writes_it(values: &[(&str, &str)]) -> String {
        let script = include_str!("../../../rpcs3-patches/harness/build.sh");
        values
            .iter()
            .map(|(var, value)| {
                let line = script
                    .lines()
                    .filter_map(|l| l.trim().strip_prefix("echo \"")?.strip_suffix('"'))
                    .find(|l| l.ends_with(&format!("  {var}")))
                    .unwrap_or_else(|| panic!("build.sh records no {var}"));
                line.replace(var, value) + "\n"
            })
            .collect()
    }

    #[test]
    fn the_line_names_the_binary_by_its_own_hash_and_the_record_beside_it() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = bundle(tmp.path(), b"abc");
        std::fs::write(
            tmp.path().join("out").join(BUILD_RECORD),
            as_build_sh_writes_it(&[
                ("$sha", ABC),
                ("$pin", "1234abcd"),
                ("$commit", "5678 (modified)"),
            ]),
        )
        .unwrap();
        let mut id = Identity::of(&exe).unwrap();
        id.version = Some("RPCS3 9.9".into());
        assert_eq!(
            id.line(),
            format!(
                "harness sha256={ABC} version=\"RPCS3 9.9\" series=none base=1234abcd \
                 series-commit=\"5678 (modified)\""
            )
        );
        std::fs::write(&exe, b"rebuilt").unwrap();
        let line = Identity::of(&exe).unwrap().line();
        assert!(
            line.ends_with("(the binary doesn't match its harness-build.txt)"),
            "{line}"
        );
    }

    #[test]
    fn the_series_are_read_off_the_binarys_strings() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = bundle(tmp.path(), b"\0SKYLANDER_IPC_PATH\0..SKYLANDER_HARNESS\0");
        let id = Identity::of(&exe).unwrap();
        assert_eq!(id.series, ["p1", "harness"]);
        assert!(id.has("p1") && !id.has("p8") && !id.has("h3"));
        let line = id.line();
        assert!(line.contains("series=p1,harness"), "{line}");
        assert!(
            line.ends_with("(no harness-build.txt beside the binary)"),
            "{line}"
        );
    }
}
