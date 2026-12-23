//! Reading RPCS3's own log in the isolated home, the evidence a run goes by
//! when nothing reaches a display. From 2.0's `rpcs3_log.rs`.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The end of the log, at most `lines` lines, for an error message.
pub fn tail(path: &Path, lines: usize) -> String {
    const WINDOW: u64 = 64 * 1024;
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = std::fs::File::open(path)?;
        let len = file.metadata()?.len();
        file.seek(SeekFrom::Start(len.saturating_sub(WINDOW)))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    match read() {
        Ok(bytes) if !bytes.is_empty() => {
            let text = String::from_utf8_lossy(&bytes);
            let all: Vec<&str> = text.lines().collect();
            all[all.len().saturating_sub(lines)..].join("\n")
        }
        _ => format!("(nothing in {}; stderr may say why)", path.display()),
    }
}

/// The lines RPCS3 has appended to its log since the last call.
#[derive(Debug)]
pub struct LogTail {
    path: PathBuf,
    offset: u64,
    partial: String,
}

impl LogTail {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: 0,
            partial: String::new(),
        }
    }

    /// Whole lines only: a line still being written waits for the next call.
    pub fn lines(&mut self) -> Vec<String> {
        let Ok(mut file) = std::fs::File::open(&self.path) else {
            return Vec::new();
        };
        // RPCS3 rewrites its log at every start: a shorter file is a new one.
        if file.metadata().is_ok_and(|m| m.len() < self.offset) {
            self.offset = 0;
            self.partial.clear();
        }
        let mut bytes = Vec::new();
        if file.seek(SeekFrom::Start(self.offset)).is_err() || file.read_to_end(&mut bytes).is_err()
        {
            return Vec::new();
        }
        self.offset += bytes.len() as u64;
        self.partial.push_str(&String::from_utf8_lossy(&bytes));
        let Some(end) = self.partial.rfind('\n') else {
            return Vec::new();
        };
        let complete: Vec<String> = self.partial[..end].lines().map(str::to_owned).collect();
        self.partial.drain(..=end);
        complete
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_tail_hands_over_whole_lines_once() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("RPCS3.log");
        let mut log = LogTail::new(path.clone());
        assert!(log.lines().is_empty(), "no file yet");
        assert!(tail(&path, 3).contains("nothing in"));
        std::fs::write(&path, "one\ntw").unwrap();
        assert_eq!(log.lines(), ["one"]);
        std::fs::write(&path, "one\ntwo\nthree\n").unwrap();
        assert_eq!(log.lines(), ["two", "three"]);
        assert!(log.lines().is_empty());
        assert_eq!(tail(&path, 2), "two\nthree");
        std::fs::write(&path, "new\n").unwrap();
        assert_eq!(log.lines(), ["new"], "a rewritten log starts over");
    }
}
