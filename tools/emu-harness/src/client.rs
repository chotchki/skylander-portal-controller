//! The harness verbs over P1's socket, one connection a request.
//!
//! The round trip is a copy of `IpcPortalDriver::roundtrip`'s few lines, which
//! are private to the shipped crate; this one also refuses a reply cut off
//! before its newline and gives up on a connection that only ever pushes.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use skylander_rpcs3_control::ipc::proto::{is_heartbeat, is_portal_event};

use crate::pad::InputScript;
use crate::verbs::{Reply, Verb, parse_reply};

/// How long the emulator waits for a present on `SCREENSHOT` before `ERR timeout`.
const EMULATOR_SHOT_WAIT: Duration = Duration::from_secs(5);

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

// Shorter, and `SCREENSHOT`'s own refusal would never reach the caller.
const _: () = assert!(DEFAULT_TIMEOUT.as_secs() > EMULATOR_SHOT_WAIT.as_secs());

/// A client on the patched emulator's socket.
#[derive(Debug, Clone)]
pub struct Client {
    path: PathBuf,
    timeout: Duration,
}

impl Client {
    pub fn new(socket: impl Into<PathBuf>) -> Self {
        Self {
            path: socket.into(),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// How long a silent connection, or one that only pushes, is waited on.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Send `verb` and parse its reply. A refusal is a
    /// [`ReplyError`](crate::verbs::ReplyError) inside the error.
    pub fn send(&self, verb: Verb) -> Result<Reply> {
        let line = self.roundtrip(&verb.encode())?;
        Ok(parse_reply(verb, &line)?)
    }

    /// Replace both ports' schedules with `script`, its offset 0 on frame
    /// `base`: `PAD_CLEAR`, then port 0's `PAD` lines, then port 1's. Returns
    /// how many `PAD` lines went in.
    ///
    /// Load at a pause with `base` ahead of the counter: the emulator refuses
    /// an entry at or behind it. Nothing here checks the pause. The clear also
    /// takes the flip the run is paused at, whose reads come after the resume,
    /// so a second script lets go of what the first one held there. An offset that overflows refuses the script
    /// before anything is sent; a refusal part way sends `PAD_CLEAR` again, so
    /// it leaves the host's input and never half a script.
    pub fn load_script(&self, script: &InputScript, base: u64) -> Result<usize> {
        let verbs = script.verbs(base)?;
        self.send(Verb::PadClear)?;
        for &verb in &verbs {
            if let Err(error) = self.send(verb) {
                let error = error.context(format!("loading: {}", verb.encode().trim_end()));
                return Err(match self.send(Verb::PadClear) {
                    Ok(_) => error,
                    Err(clear) => error.context(format!(
                        "PAD_CLEAR failed too ({clear:#}): part of the script may still be loaded"
                    )),
                });
            }
        }
        Ok(verbs.len())
    }

    /// The first line after `request` that isn't a push.
    fn roundtrip(&self, request: &str) -> Result<String> {
        let start = Instant::now();
        let mut stream = UnixStream::connect(&self.path)
            .with_context(|| format!("connect RPCS3 IPC socket {}", self.path.display()))?;
        stream.set_read_timeout(Some(self.timeout))?;
        stream.set_write_timeout(Some(self.timeout))?;
        stream
            .write_all(request.as_bytes())
            .context("send IPC request")?;

        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line).context("read IPC reply")? == 0 {
                bail!("RPCS3 IPC connection closed before a reply");
            }
            let Some(whole) = line.strip_suffix('\n') else {
                bail!("RPCS3 IPC reply cut off: {line:?}");
            };
            let trimmed = whole.trim_end_matches('\r');
            if !(trimmed.is_empty() || is_heartbeat(trimmed) || is_portal_event(trimmed)) {
                return Ok(trimmed.to_owned());
            }
            if start.elapsed() > self.timeout {
                bail!("RPCS3 IPC sent only pushes for {:?}", self.timeout);
            }
        }
    }
}
