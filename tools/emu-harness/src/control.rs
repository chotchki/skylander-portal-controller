//! H1's verbs as steps a run takes: each sends its verb, waits on `STATE` and
//! the home's output dirs until the step has happened, and copies what RPCS3
//! wrote into the session's output dir. From 2.0's `control.rs`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use skylander_rpcs3_control::PortalDriver;
use skylander_rpcs3_control::ipc::IpcPortalDriver;
use skylander_rpcs3_control::ipc::proto::EmuState;

use crate::client::Client;
use crate::outputs::{self, Kind, Rpcs3Outputs};
use crate::pad::InputScript;
use crate::pine::{self, Pine};
use crate::rpcs3_log::LogTail;
use crate::verbs::{Reply, Verb};

/// What RPCS3 logs when it turns a savestate down after `SAVESTATE` has
/// answered `OK`. The emulator stays where it was, so only the log says so.
pub const SAVESTATE_REFUSED: &str = "Failed to savestate";

/// How many times [`Control::savestate`] asks before it gives up on a run RPCS3
/// keeps turning down.
pub const SAVE_TRIES: u32 = 10;

/// How long a wait lets `starting` stand still, whatever its stall, while the
/// emulator answers. RPCS3 compiles its shader interpreter there before the first
/// frame and `STATE` shows none of it: seconds as a rule, 106 s in the one slow
/// boot seen (openspec AZ.125), which is close to the callers' 120 s.
const STARTING: Duration = Duration::from_secs(300);

/// RPCS3 names a shot to the second and creates it exclusively, so a second one
/// inside the same second is lost.
const SHOT_SPACING: Duration = Duration::from_millis(1100);

/// A screenshot copied out, with the flip it shows.
#[derive(Debug, Clone)]
pub struct Shot {
    pub path: PathBuf,
    pub flip: u64,
}

/// A savestate copied out, and the pause its reboot reached.
#[derive(Debug, Clone)]
pub struct Saved {
    pub path: PathBuf,
    /// Where the run stood when the save was taken: past the frame it was asked
    /// on by a flip for each refusal at a pause.
    pub saved_at: EmuState,
    /// How many times RPCS3 turned it down first.
    pub refused: u32,
    pub rebooted: EmuState,
}

/// Whether `pid`, a child of this process, has exited. Leaves it to be reaped:
/// its [`Session`](crate::session::Session) does that, and ends what it left.
fn has_exited(pid: u32) -> bool {
    // SAFETY: a zeroed siginfo_t is a valid one, waitid writes no more than it,
    // and WNOWAIT leaves the child as it was. Signal 0 sends nothing.
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        let options = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
        match libc::waitid(libc::P_PID, pid, &mut info, options) {
            0 => info.si_signo != 0,
            // Reaped already.
            _ => libc::kill(pid as libc::pid_t, 0) != 0,
        }
    }
}

pub struct Control {
    socket: PathBuf,
    /// A wait ends when this reads true (a signal handler's flag).
    cancel: Option<&'static AtomicBool>,
    /// The emulator's pid, when this process started it.
    emulator: Option<u32>,
    client: Client,
    driver: IpcPortalDriver,
    outputs: Rpcs3Outputs,
    log: PathBuf,
}

impl Control {
    /// The verbs on `socket`; `config_dir` and `log` are the isolated home's.
    pub fn new(socket: &Path, config_dir: &Path, log: &Path) -> Self {
        Self {
            socket: socket.to_path_buf(),
            cancel: None,
            emulator: None,
            client: Client::new(socket),
            // On a loaded Mac a STATE has taken over 5 s to come back.
            driver: IpcPortalDriver::with_path(socket).with_timeout(Duration::from_secs(15)),
            outputs: Rpcs3Outputs::new(config_dir),
            log: log.to_path_buf(),
        }
    }

    /// Ends every wait once `flag` reads true.
    pub(crate) fn cancel_on(&mut self, flag: Option<&'static AtomicBool>) {
        self.cancel = flag;
    }

    /// Ends a wait as soon as this child of ours has exited.
    pub(crate) fn watch(&mut self, emulator: u32) {
        self.emulator = Some(emulator);
    }

    /// [`Client::load_script`] on this socket.
    pub fn load_pads(&self, script: &InputScript, base: u64) -> Result<usize> {
        self.client.load_script(script, base)
    }

    /// `len` bytes of guest memory from `addr`, refused unless the emulator is
    /// paused. The PINE connection opens and closes inside the call, so it can't
    /// be in the way of a savestate or a shutdown afterwards. A
    /// [`Session`](crate::session::Session) has one that stays open.
    pub fn read_memory(&self, addr: u32, len: usize) -> Result<Vec<u8>> {
        Pine::connect(&pine::socket_beside(&self.socket))
            .with_context(|| format!("reading {len} bytes at {addr:#010x}"))?
            .read(addr, len)
    }

    /// The product's driver on the same socket (`STATE`, `LOAD`, `CLEAR`).
    pub fn driver(&self) -> &IpcPortalDriver {
        &self.driver
    }

    pub fn state(&self) -> Result<EmuState> {
        self.driver.read_state()
    }

    fn not_cancelled(&self) -> Result<()> {
        if self.cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            bail!("interrupted while waiting on the emulator");
        }
        Ok(())
    }

    /// Polls `STATE` until `done` holds, failing on `frozen`, on a `check`
    /// error and when nothing in it has moved for `stall` ([`STARTING`] while it
    /// answers `starting`). A `STATE` that fails is retried, since RSX is gone
    /// while a savestate reboots: until the emulator is seen to have exited, or
    /// for `stall` when it isn't this process's.
    fn wait_state(
        &self,
        stall: Duration,
        mut done: impl FnMut(&EmuState) -> bool,
        mut check: impl FnMut() -> Result<()>,
    ) -> Result<EmuState> {
        let mut last: Option<EmuState> = None;
        let mut moved = Instant::now();
        let mut answered = moved;
        loop {
            self.not_cancelled()?;
            check()?;
            if let Ok(state) = self.state() {
                answered = Instant::now();
                if state.status == "frozen" {
                    bail!("RPCS3 reports frozen at frame {}", state.frames);
                }
                if done(&state) {
                    return Ok(state);
                }
                // Compile progress is movement too: a cold boot shows no
                // frame for a while.
                if last.as_ref() != Some(&state) {
                    moved = Instant::now();
                }
                last = Some(state);
            } else if self.emulator.is_some_and(has_exited) {
                bail!("the emulator exited (last state {last:?}); its stderr and log say why");
            }
            let limit = match &last {
                Some(s) if s.status == "starting" => stall.max(STARTING),
                _ => stall,
            };
            if moved.elapsed() > limit {
                bail!("nothing moved for {limit:?} (last state {last:?})");
            }
            if answered.elapsed() > stall {
                bail!("STATE hasn't answered for {stall:?} (last state {last:?})");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Waits for a first frame: the socket opens before the renderer does, and
    /// until it has, the frame verbs answer `ERR no_renderer`.
    pub fn wait_rendering(&self, stall: Duration) -> Result<EmuState> {
        self.wait_state(stall, |s| s.frames > 0, || Ok(()))
    }

    /// `PAUSE_AT flip`, then the pause: fails unless `STATE` reads paused on
    /// that flip. At a pause the target goes in first and then `RESUME`, so it
    /// can't race the counter. The emulator drops a target the counter jumps
    /// over, so running past it fails at once.
    pub fn pause_at(&self, flip: u64, stall: Duration) -> Result<EmuState> {
        let before = self.state()?;
        self.client.send(Verb::PauseAt(flip))?;
        if before.status == "paused" {
            self.resume()?;
        }
        let state = self.wait_state(
            stall,
            |s| (s.status == "paused" && s.frames >= flip) || s.frames > flip,
            || Ok(()),
        )?;
        if state.status != "paused" || state.frames != flip {
            bail!(
                "PAUSE_AT {flip} went by without a pause on it: STATE reads {} frames={}",
                state.status,
                state.frames
            );
        }
        Ok(state)
    }

    /// `RESUME`. Back means the emulator resumed, not that a flip has come.
    pub fn resume(&self) -> Result<()> {
        self.client.send(Verb::Resume)?;
        Ok(())
    }

    /// `SCREENSHOT`, then the PNG RPCS3 writes, copied into `out_dir`.
    pub fn screenshot(&self, out_dir: &Path, timeout: Duration) -> Result<Shot> {
        let before = self.outputs.list(Kind::Screenshot);
        let newest = before
            .iter()
            .filter_map(|p| p.metadata().ok()?.modified().ok())
            .max();
        if let Some(age) = newest.and_then(|t| t.elapsed().ok()) {
            std::thread::sleep(SHOT_SPACING.saturating_sub(age));
        }
        let Reply::Shot { flip } = self.client.send(Verb::Screenshot)? else {
            bail!("SCREENSHOT answered without a flip");
        };
        // While the game's modules compile, RPCS3 presents its own progress
        // screen: that takes the request, and with no game frame behind it no
        // file is written.
        if flip == 0 {
            bail!("SCREENSHOT before the game's first frame (flip=0): there is no picture of it");
        }
        let source = self
            .outputs
            .wait_new(Kind::Screenshot, &before, timeout, || self.not_cancelled())?;
        let path = outputs::copy_out(&source, out_dir)?;
        Ok(Shot { path, flip })
    }

    /// After a state boots: waits for `Start Paused`'s pause and leaves the portal
    /// alone, so a game saved with a figure on it doesn't notice the slots are
    /// empty now and runs on.
    pub fn restored_pause(&self, stall: Duration) -> Result<EmuState> {
        self.wait_state(stall, |s| s.status == "paused" && s.frames > 0, || Ok(()))
            .context("waiting for the restored state's pause")
    }

    /// After a state boots: waits for `Start Paused`'s pause, then sends P5's
    /// `RECONNECT`, without which the restored game can't see the portal.
    pub fn restored(&self, stall: Duration) -> Result<EmuState> {
        let state = self.restored_pause(stall)?;
        self.driver
            .reconnect()
            .context("RECONNECT at the restored state's pause")?;
        Ok(state)
    }

    /// `SAVESTATE`, the stop, the new state file, the reboot's `Start Paused`
    /// pause and then P5's `RECONNECT`, so the game talks to the portal again.
    /// The file is copied out as soon as it's whole, since a reboot can die in
    /// the guest after RPCS3 has written it.
    ///
    /// RPCS3 turns some down after its `OK` (an SPU thread it can't lock). Asked
    /// again at the same pause it always does, so a paused run goes one flip on
    /// before each new try, [`SAVE_TRIES`] in all; [`Saved::saved_at`] says
    /// where the save was taken.
    pub fn savestate(&self, out_dir: &Path, timeout: Duration) -> Result<Saved> {
        for refused in 0.. {
            let saved_at = self.state()?;
            if saved_at.status == "frozen" {
                bail!(
                    "RPCS3 reports frozen at frame {}: nothing to save",
                    saved_at.frames
                );
            }
            let line = match self.try_savestate(out_dir, timeout, &saved_at, refused)? {
                Ok(saved) => return Ok(saved),
                Err(line) => line,
            };
            if refused + 1 == SAVE_TRIES {
                bail!(
                    "RPCS3 turned the savestate down {SAVE_TRIES} times, last at frame {}: {}",
                    saved_at.frames,
                    line.trim()
                );
            }
            if saved_at.status == "paused" {
                self.pause_at(saved_at.frames + 1, timeout)
                    .context("a flip on, to ask for the savestate again")?;
            }
        }
        unreachable!("the last try returns")
    }

    /// One `SAVESTATE`; the inner `Err` is RPCS3's log line turning it down.
    fn try_savestate(
        &self,
        out_dir: &Path,
        timeout: Duration,
        saved_at: &EmuState,
        refused: u32,
    ) -> Result<Result<Saved, String>> {
        let before: BTreeSet<PathBuf> = self.outputs.list(Kind::SaveState);
        // From here on: a save RPCS3 turns down leaves the run where it was.
        let mut log = LogTail::new(self.log.clone());
        log.lines();
        self.client.send(Verb::SaveState)?;
        // The old session goes first: another status, or the counter starting over.
        let mut turned_down = None;
        let gone = self.wait_state(
            timeout,
            |s| !matches!(s.status.as_str(), "running" | "paused") || s.frames < saved_at.frames,
            || {
                turned_down = log
                    .lines()
                    .into_iter()
                    .find(|l| l.contains(SAVESTATE_REFUSED));
                match turned_down {
                    Some(_) => bail!("turned down"),
                    None => Ok(()),
                }
            },
        );
        if let Some(line) = turned_down {
            return Ok(Err(line));
        }
        gone?;
        let source = self
            .outputs
            .wait_new(Kind::SaveState, &before, timeout, || self.not_cancelled())?;
        let path = outputs::copy_out(&source, out_dir)?;
        let rebooted = self.restored(timeout).with_context(|| {
            format!(
                "the state is written ({}), but its reboot failed",
                path.display()
            )
        })?;
        Ok(Ok(Saved {
            path,
            saved_at: saved_at.clone(),
            refused,
            rebooted,
        }))
    }
}
