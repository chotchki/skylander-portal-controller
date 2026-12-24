//! Real RPCS3 process lifecycle for Unix (macOS / Linux) — the IPC production
//! path. Mirrors the method surface of [`crate::process_mock`] (and the Windows
//! `process::UiaRpcsProcess`), and is wired into the cross-platform
//! [`crate::RpcsProcess`] enum as the `Unix` variant (PLAN 16.11).
//!
//! Differences from the Windows lifecycle (all deliberate):
//!   * Shutdown is SIGTERM-then-SIGKILL — no Job Objects, no `RPCS3.buf`
//!     lockfile cleanup (both Windows-only concepts).
//!   * Readiness polls the AF_UNIX IPC socket (connect probe). The patched
//!     emulator opens the listener in the `usb_device_skylander` ctor, i.e.
//!     once a Skylanders game has booted and opened the portal peripheral.
//!     (The server's actual boot-readiness gate is `driver.emu_state()
//!     .is_playable()` — see `state.rs` BootDirect — so [`wait_ready`] here is
//!     a lower-level socket probe, not the playable signal.)
//!   * **`SKYLANDER_BORDERLESS=1`.** Set on the child (see `spawn`). It drives
//!     the P8 surface-embed on macOS: the patched emulator publishes its render
//!     CAMetalLayer via a `CAContext` (instead of an on-screen game window) and
//!     the launcher hosts it INSIDE its own window via `CALayerHost`. (Earlier
//!     this was omitted while macOS window coordination was Win32-only — Phase B
//!     / P7+P8 changed that.)
//!
//! **Dropping the handle stops the emulator** (openspec BB.8), as the Windows
//! Job Object does: the product's launch leads a process group, and a handle
//! that goes while the group may still hold something SIGKILLs it. A group of
//! its own also takes the emulator out of a terminal's reach, so this process
//! passes SIGINT, SIGTERM, SIGHUP and SIGQUIT on to it. An `exit()` that drops
//! nothing (Cmd-Q, a logout's quit) kills the groups from an `atexit` hook.
//! Nothing runs in a process that is SIGKILLed or aborts: for that each launch
//! is written down and the next start ends it
//! ([`crate::RpcsProcess::record_in`], openspec AX.121).
//!
//! The launcher sets `SKYLANDER_IPC_PATH` on the child so the emulator's
//! listener and our [`crate::IpcPortalDriver`] rendezvous on the same socket
//! regardless of platform tmpdir differences (`/tmp` vs macOS `$TMPDIR`).

#![cfg(unix)]

use anyhow::Result;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Once;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};

use crate::ShutdownPath;

/// Result of a readiness poll: the emulator's IPC socket is accepting
/// connections (`Ready`) or it isn't yet within the timeout (`NotYet`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    NotYet,
}

/// How long [`end_group`] waits for the group it killed to go.
const GROUP_WAIT: Duration = Duration::from_secs(5);

/// The groups of the product's live launches, for the signal handler and the
/// exit hook: a handler can read atomics and no more. One emulator runs at a time, and a
/// launch past the last slot just isn't forwarded to.
static FORWARD: [AtomicI32; 8] = [const { AtomicI32::new(0) }; 8];
const FORWARDED: [libc::c_int; 4] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT];

/// Sets up `cmd` to lead a process group of its own, so ending the group ends
/// what it started too. A group in the background is stopped for reading the
/// terminal, so its stdin is `/dev/null`.
fn lead_a_group(cmd: &mut Command) {
    cmd.stdin(Stdio::null()).process_group(0);
}

/// Kills whatever is left of the process group `pgid` leads and waits for it to
/// go. Only for a group a child of this process was spawned to lead, and at once
/// when that child has been reaped: with no member left the number is free, and
/// later on it could name a stranger's group. A process that left the group
/// (`setsid`, `setpgid`) is out of reach.
pub fn end_group(pgid: u32) {
    let Ok(pgid) = libc::pid_t::try_from(pgid) else {
        return;
    };
    // 0 and 1 would name this process's own group and every process.
    if pgid <= 1 {
        return;
    }
    // SAFETY: kill(2) takes no memory.
    unsafe { libc::kill(-pgid, libc::SIGKILL) };
    let deadline = Instant::now() + GROUP_WAIT;
    // SAFETY: signal 0 sends nothing.
    while unsafe { libc::kill(-pgid, 0) } == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Sends `sig` on to the launched groups, then lets it do to this process what
/// it would have done: the handler is only ever put over the default.
extern "C" fn forward(sig: libc::c_int) {
    for slot in &FORWARD {
        let pgid = slot.load(Ordering::SeqCst);
        if pgid > 1 {
            // SAFETY: kill(2) is async-signal-safe.
            unsafe { libc::kill(-pgid, sig) };
        }
    }
    // SAFETY: signal(2) and raise(3) are async-signal-safe.
    unsafe {
        libc::signal(sig, libc::SIG_DFL);
        libc::raise(sig);
    }
}

/// Set once this process is on its way out through `exit()`.
static EXITING: AtomicBool = AtomicBool::new(false);

/// SIGKILLs the groups held. Reads atomics and signals and nothing else: its
/// callers may hold any of the launcher's locks.
pub(crate) fn kill_held_groups() {
    for slot in &FORWARD {
        let pgid = slot.load(Ordering::SeqCst);
        if pgid > 1 {
            // SAFETY: kill(2) takes no memory.
            unsafe { libc::kill(-pgid, libc::SIGKILL) };
        }
    }
}

/// `exit()` drops nothing. The launch and this each write before they read the
/// other's: one of the two sees a group launched meanwhile.
extern "C" fn end_at_exit() {
    EXITING.store(true, Ordering::SeqCst);
    kill_held_groups();
}

/// Sets up the exit hook and the signal forwarding, once. A signal is left
/// alone that something else handles or that is ignored.
fn install_hooks() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: atexit(3) takes a function that lives as long as the process.
        if unsafe { libc::atexit(end_at_exit) } != 0 {
            tracing::warn!("no exit hook: a quit may leave the emulator running");
        }
        for sig in FORWARDED {
            // SAFETY: a zeroed sigaction is a valid one to be written over, and
            // `forward` does only async-signal-safe things.
            unsafe {
                let mut old: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(sig, std::ptr::null(), &mut old) != 0
                    || old.sa_sigaction != libc::SIG_DFL
                {
                    continue;
                }
                let mut new: libc::sigaction = std::mem::zeroed();
                new.sa_sigaction = forward as extern "C" fn(libc::c_int) as libc::sighandler_t;
                libc::sigemptyset(&mut new.sa_mask);
                libc::sigaction(sig, &new, std::ptr::null_mut());
            }
        }
    });
}

fn forward_to(pgid: u32) {
    install_hooks();
    let Ok(pgid) = i32::try_from(pgid) else {
        return;
    };
    for slot in &FORWARD {
        if slot
            .compare_exchange(0, pgid, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            break;
        }
    }
    // Launched by a thread still running while another exits.
    if EXITING.load(Ordering::SeqCst) {
        // SAFETY: the group of the child just spawned.
        unsafe { libc::kill(-pgid, libc::SIGKILL) };
    }
}

fn stop_forwarding_to(pgid: u32) {
    let Ok(pgid) = i32::try_from(pgid) else {
        return;
    };
    for slot in &FORWARD {
        let _ = slot.compare_exchange(pgid, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// A real, supervised RPCS3 process on Unix.
#[derive(Debug)]
pub struct UnixRpcsProcess {
    child: Child,
    socket_path: PathBuf,
    /// The group this handle ends, `None` once ended and for a
    /// [`Self::launch_spec`] launch, whose caller ends its own.
    group: Option<u32>,
    /// What [`Self::record_in`] wrote, removed with the group.
    record: Option<PathBuf>,
}

/// A bundle with a Vulkan driver of its own uses that one alone. The loader reads
/// the bundle's manifests first and then Homebrew's too, so on a Mac with Homebrew
/// it loads two MoltenVKs, and with them the same Objective-C classes twice
/// (OpenSpec AY.100). Only with a manifest there: a bundle without one has to find
/// the system's driver. The loader finds its layers the same way, so a Homebrew
/// validation layer isn't seen either. For whoever starts the binary without
/// [`UnixRpcsProcess`]: the harness's `--version` probe.
#[cfg(target_os = "macos")]
pub fn keep_to_bundled_vulkan(cmd: &mut Command, exe: &Path) {
    let Some(contents) = exe.parent().and_then(Path::parent) else {
        return;
    };
    let has_manifest =
        std::fs::read_dir(contents.join("Resources/vulkan/icd.d")).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|e| e.path().extension().is_some_and(|x| x == "json"))
        });
    if has_manifest {
        cmd.env("VK_LOADER_SEARCH_ONLY_IN_BUNDLE", "1");
    }
}

impl UnixRpcsProcess {
    /// Launch the **patched** RPCS3 in **no-GUI** mode (PLAN 16.6.1 / 16.11):
    /// `--no-gui <EBOOT.BIN>` direct boot, the Skylander IPC socket at
    /// `socket_path` (`SKYLANDER_IPC_PATH`) that the controller's
    /// [`crate::IpcPortalDriver`] connects to, and `config_dir` →
    /// `RPCS3_CONFIG_DIR` (the data/config root holding firmware + `games.yml`,
    /// which may live apart from the exe). The unix twin of
    /// [`crate::process::UiaRpcsProcess::launch_no_gui`] minus the Windows-only
    /// borderless/z-order env (see the module note).
    pub fn launch_no_gui(
        exe: &Path,
        eboot: &Path,
        socket_path: &Path,
        config_dir: Option<&Path>,
    ) -> Result<Self> {
        Self::spawn(
            exe,
            socket_path,
            &["--no-gui".as_ref(), eboot.as_os_str()],
            config_dir,
        )
    }

    /// Launch with the argv and env changes in `spec` and none of the
    /// product's own (no `SKYLANDER_BORDERLESS`, no `RPCS3_CONFIG_DIR`).
    /// `SKYLANDER_IPC_PATH` comes from `spec.ipc_path`; macOS gets
    /// `KMP_DUPLICATE_LIB_OK`, and `VK_LOADER_SEARCH_ONLY_IN_BUNDLE` for a bundle
    /// with a Vulkan driver, as every launch does. `spec.env` is applied last,
    /// so it can override any of them. The child's stdin is `/dev/null`: the harness
    /// CLI holds its session on its own stdin, and a reader that shared it would
    /// take the lines and the Ctrl-D (openspec AZ.91). The socket file goes when
    /// a shutdown or wait call sees the exit. Unlike [`Self::launch_no_gui`]'s,
    /// dropping this handle does NOT kill the child: the caller ends the group.
    pub fn launch_spec(spec: &crate::LaunchSpec) -> Result<Self> {
        let mut cmd = Command::new(&spec.exe);
        cmd.args(&spec.args)
            .env("SKYLANDER_IPC_PATH", &spec.ipc_path);
        // The caller ends the group, with what the emulator started (openspec
        // AZ.61).
        lead_a_group(&mut cmd);
        #[cfg(target_os = "macos")]
        cmd.env("KMP_DUPLICATE_LIB_OK", "TRUE");
        #[cfg(target_os = "macos")]
        keep_to_bundled_vulkan(&mut cmd, &spec.exe);
        for (key, value) in &spec.env {
            match value {
                Some(v) => cmd.env(key, v),
                None => cmd.env_remove(key),
            };
        }
        let child = cmd
            .spawn()
            .map_err(|e| anyhow::anyhow!("spawn RPCS3 at {}: {e}", spec.exe.display()))?;
        tracing::info!(pid = child.id(), exe = %spec.exe.display(), "launched RPCS3 (spec)");
        Ok(Self {
            child,
            socket_path: spec.ipc_path.clone(),
            group: None,
            record: None,
        })
    }

    fn spawn(
        exe: &Path,
        socket_path: &Path,
        args: &[&std::ffi::OsStr],
        config_dir: Option<&Path>,
    ) -> Result<Self> {
        let mut cmd = Command::new(exe);
        cmd.args(args).env("SKYLANDER_IPC_PATH", socket_path);
        // PLAN Phase B: now that macOS window coordination exists (P7 WINDOW_SET
        // + the launcher fit), the game window should be borderless like Windows
        // — the launcher places + frames it. (Was omitted while coordination was
        // Win32-only; the module note above is now stale.)
        cmd.env("SKYLANDER_BORDERLESS", "1");
        // Point the patched RPCS3 at its data/config root (firmware + games.yml),
        // which may live apart from the exe (Phase 16). Omitted ⇒ RPCS3's own
        // resolution (the bundle's default / `~/.config/rpcs3`).
        if let Some(dir) = config_dir {
            cmd.env("RPCS3_CONFIG_DIR", rpcs3_config_dir_env(dir));
        }
        // macOS: RPCS3's static-linked LLVM OpenMP + the bundle's libomp.dylib
        // trip "OMP: Error #15 … multiple copies of the OpenMP runtime" → abort
        // on launch. KMP_DUPLICATE_LIB_OK is OpenMP's own escape hatch (verified:
        // `rpcs3 --version` then exits 0). Drop once libomp is de-duped in the
        // bundle (distribution polish).
        #[cfg(target_os = "macos")]
        cmd.env("KMP_DUPLICATE_LIB_OK", "TRUE");
        lead_a_group(&mut cmd);
        #[cfg(target_os = "macos")]
        keep_to_bundled_vulkan(&mut cmd, exe);
        let child = cmd
            .spawn()
            .map_err(|e| anyhow::anyhow!("spawn RPCS3 at {}: {e}", exe.display()))?;
        tracing::info!(pid = child.id(), exe = %exe.display(), "launched RPCS3 (unix)");
        let group = child.id();
        forward_to(group);
        Ok(Self {
            child,
            socket_path: socket_path.to_path_buf(),
            group: Some(group),
            record: None,
        })
    }

    /// See [`crate::RpcsProcess::record_in`]. A launch that can't be written
    /// down goes on: only a launcher killed outright would leave it behind.
    pub fn record_in(&mut self, dir: &Path) {
        let Some(group) = self.group else { return };
        match crate::leftover::write(dir, group) {
            Ok(file) => self.record = Some(file),
            Err(e) => tracing::warn!(
                pid = group,
                "couldn't write the emulator down, so a killed launcher leaves it running: {e}"
            ),
        }
    }

    /// The child PID.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Poll the IPC socket until the emulator's listener accepts a connection,
    /// or `timeout` elapses. A successful connect means the patched listener is
    /// bound (the Skylander USB device has been constructed).
    pub fn wait_ready(&self, timeout: Duration) -> Result<Readiness> {
        let deadline = Instant::now() + timeout;
        loop {
            if UnixStream::connect(&self.socket_path).is_ok() {
                return Ok(Readiness::Ready);
            }
            if Instant::now() >= deadline {
                return Ok(Readiness::NotYet);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Whether the process is still running. Reaps on exit so we don't report a
    /// dead-but-unwaited child as alive (which would defeat the supervisor), and
    /// ends what it left behind at once (see [`end_group`]).
    pub fn is_alive(&mut self) -> bool {
        let alive = matches!(self.child.try_wait(), Ok(None));
        if !alive {
            self.end_own_group();
        }
        alive
    }

    fn end_own_group(&mut self) {
        if let Some(group) = self.group.take() {
            stop_forwarding_to(group);
            end_group(group);
            // Last, so a launcher killed during the line above has left it.
            if let Some(file) = self.record.take() {
                let _ = std::fs::remove_file(file);
            }
        }
    }

    /// Graceful shutdown: SIGTERM, then wait up to `timeout` for the process to
    /// exit, else SIGKILL. Mirrors [`crate::process_mock::MockRpcsProcess::
    /// shutdown_graceful`]'s `ShutdownPath` contract so the enum arm is uniform.
    pub fn shutdown_graceful(&mut self, timeout: Duration) -> Result<ShutdownPath> {
        if let Ok(Some(_)) = self.child.try_wait() {
            self.cleanup_socket();
            return Ok(ShutdownPath::AlreadyExited);
        }
        // SAFETY: kill(2) with a PID we own and a constant signal; no memory.
        unsafe {
            libc::kill(self.child.id() as libc::pid_t, libc::SIGTERM);
        }
        // We confirmed it was alive *before* the SIGTERM above, so any exit from
        // here is OUR graceful shutdown — never `AlreadyExited`. Don't route through
        // `wait_for_exit_or_force`: its own already-exited early-return would, on a
        // fast runner that reaps the SIGTERM'd child before the check, mislabel a
        // Graceful exit as AlreadyExited (the CI race this fixes).
        Ok(self.wait_or_kill(timeout))
    }

    /// Wait up to `timeout` for the process to exit on its own; SIGKILL it if it
    /// doesn't. `Graceful` if it exited within the window, `Forced` if we had to
    /// kill it, `AlreadyExited` if it was already gone. Cleans up the socket file
    /// afterward (the emulator unlinks on its own dtor too, but a hard kill skips
    /// that).
    pub fn wait_for_exit_or_force(&mut self, timeout: Duration) -> Result<ShutdownPath> {
        if let Ok(Some(_)) = self.child.try_wait() {
            self.cleanup_socket();
            return Ok(ShutdownPath::AlreadyExited);
        }
        Ok(self.wait_or_kill(timeout))
    }

    /// Poll for exit up to `timeout`, SIGKILL if it overruns. `Graceful` if it
    /// exited within the window, `Forced` if we had to kill it. The caller has
    /// already established the process was alive (and `shutdown_graceful` has
    /// signalled it), so this deliberately never returns `AlreadyExited` — a
    /// post-SIGTERM exit is Graceful, not "already gone".
    fn wait_or_kill(&mut self, timeout: Duration) -> ShutdownPath {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                self.cleanup_socket();
                return ShutdownPath::Graceful;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        tracing::warn!(
            pid = self.child.id(),
            "RPCS3 did not exit within timeout; sending SIGKILL"
        );
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.cleanup_socket();
        ShutdownPath::Forced
    }

    fn cleanup_socket(&self) {
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

impl Drop for UnixRpcsProcess {
    fn drop(&mut self) {
        if let Some(group) = self.group {
            if matches!(self.child.try_wait(), Ok(None)) {
                // SAFETY: the group this handle's own unreaped child leads.
                unsafe { libc::kill(-(group as libc::pid_t), libc::SIGKILL) };
                // By its pid too: the wait below must not hang on a child the
                // group's signal didn't reach.
                let _ = self.child.kill();
                let _ = self.child.wait();
                self.cleanup_socket();
            }
            self.end_own_group();
        }
        // Best-effort reap so a dropped handle doesn't leak a zombie.
        let _ = self.child.try_wait();
    }
}

/// `RPCS3_CONFIG_DIR` with a trailing separator, the Windows twin's shape; only Windows RPCS3 reads the key.
fn rpcs3_config_dir_env(dir: &Path) -> std::ffi::OsString {
    let mut value = dir.as_os_str().to_os_string();
    let already_terminated = dir.as_os_str().to_string_lossy().ends_with(['/', '\\']);
    if !value.is_empty() && !already_terminated {
        value.push(std::path::MAIN_SEPARATOR_STR);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    fn tmp_sock(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("skytest-{}-{}.sock", name, std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn spawn_then_sigterm_shutdown() {
        let sock = tmp_sock("shutdown");
        // `sleep 30` stands in for the emulator: a long-lived process that
        // terminates on SIGTERM.
        let mut p = UnixRpcsProcess::spawn(Path::new("/bin/sleep"), &sock, &["30".as_ref()], None)
            .expect("spawn sleep");
        assert!(p.is_alive(), "freshly spawned process should be alive");
        assert!(p.pid() > 0);

        let path = p
            .shutdown_graceful(Duration::from_secs(5))
            .expect("graceful shutdown");
        assert_eq!(path, ShutdownPath::Graceful);
        assert!(
            !p.is_alive(),
            "process should be gone after SIGTERM shutdown"
        );

        // Idempotent: a second shutdown reports it was already gone.
        let path = p
            .shutdown_graceful(Duration::from_secs(1))
            .expect("second shutdown");
        assert_eq!(path, ShutdownPath::AlreadyExited);
    }

    #[test]
    fn wait_for_exit_or_force_kills_a_live_process() {
        let sock = tmp_sock("force");
        let mut p = UnixRpcsProcess::spawn(Path::new("/bin/sleep"), &sock, &["30".as_ref()], None)
            .expect("spawn sleep");
        // No signal sent first: `sleep 30` won't exit within the window, so it
        // must be force-killed.
        let path = p
            .wait_for_exit_or_force(Duration::from_millis(300))
            .expect("force shutdown");
        assert_eq!(path, ShutdownPath::Forced);
        assert!(!p.is_alive());
    }

    #[test]
    fn wait_ready_times_out_without_listener() {
        let sock = tmp_sock("notready");
        let mut p = UnixRpcsProcess::spawn(Path::new("/bin/sleep"), &sock, &["30".as_ref()], None)
            .expect("spawn sleep");
        // No listener bound the socket → NotYet.
        let r = p
            .wait_ready(Duration::from_millis(400))
            .expect("wait_ready ok");
        assert_eq!(r, Readiness::NotYet);
        p.shutdown_graceful(Duration::from_secs(2)).ok();
    }

    #[test]
    fn wait_ready_detects_listener() {
        let sock = tmp_sock("ready");
        let _listener = UnixListener::bind(&sock).expect("bind fake listener");
        let mut p = UnixRpcsProcess::spawn(Path::new("/bin/sleep"), &sock, &["30".as_ref()], None)
            .expect("spawn sleep");
        let r = p.wait_ready(Duration::from_secs(2)).expect("wait_ready ok");
        assert_eq!(r, Readiness::Ready);
        p.shutdown_graceful(Duration::from_secs(2)).ok();
        let _ = std::fs::remove_file(&sock);
    }

    /// Waits for a stand-in to exit, giving up once `out` has stopped growing
    /// for 5 s (or after 30 s whatever it does), and leaves no child behind.
    fn wait_or_stall(p: &mut crate::RpcsProcess, out: &Path) {
        let (mut len, mut still) = (0, 0);
        for _ in 0..1500 {
            if !p.is_alive() {
                return;
            }
            let now = std::fs::metadata(out).map_or(0, |m| m.len());
            still = if now == len { still + 1 } else { 0 };
            len = now;
            if still >= 250 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        p.wait_for_exit_or_force(Duration::ZERO).ok();
        panic!("stand-in stalled");
    }

    #[test]
    fn launch_spec_gives_the_child_the_spec_and_leaves_the_parent_alone() {
        let dir = std::env::temp_dir().join(format!("skytest-spec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let out = dir.join("seen.txt");
        let sock = dir.join("p1.sock");
        // The stand-in for the emulator: writes down what it was given.
        let script = dir.join("stand-in.sh");
        std::fs::write(
            &script,
            r#"{
for a in "$@"; do printf 'arg=%s\n' "$a"; done
printf 'HOME=%s\n' "$HOME"
printf 'ipc=%s\n' "$SKYLANDER_IPC_PATH"
printf 'set=%s\n' "${SKYTEST_SET-unset}"
printf 'back=%s\n' "${SKYTEST_BACK-unset}"
printf 'gone=%s\n' "${CARGO_PKG_NAME-unset}"
printf 'inherited=%s\n' "${CARGO_PKG_VERSION-unset}"
printf 'borderless=%s\n' "${SKYLANDER_BORDERLESS-unset}"
printf 'config=%s\n' "${RPCS3_CONFIG_DIR-unset}"
printf 'kmp=%s\n' "${KMP_DUPLICATE_LIB_OK-unset}"
} > "$SKYTEST_OUT"
"#,
        )
        .unwrap();
        // Cargo sets both for a test process, so removal and inheritance have
        // something real to act on.
        assert!(std::env::var_os("CARGO_PKG_NAME").is_some());
        assert!(std::env::var_os("CARGO_PKG_VERSION").is_some());

        let spec = crate::LaunchSpec {
            exe: PathBuf::from("/bin/sh"),
            args: vec![
                script.into(),
                "first arg".into(),
                "--second".into(),
                "third".into(),
            ],
            ipc_path: sock.clone(),
            env: vec![
                ("HOME".into(), Some(home.clone().into())),
                ("SKYTEST_OUT".into(), Some(out.clone().into())),
                ("SKYTEST_SET".into(), Some("a value".into())),
                ("SKYTEST_BACK".into(), None),
                ("SKYTEST_BACK".into(), Some("removed then set".into())),
                ("CARGO_PKG_NAME".into(), Some("set then removed".into())),
                ("CARGO_PKG_NAME".into(), None),
            ],
        };
        let before: std::collections::BTreeMap<_, _> = std::env::vars_os().collect();
        // Stands in for the listener's socket file, which a hard kill leaves.
        std::fs::write(&sock, "").unwrap();

        let mut p = crate::RpcsProcess::launch_spec(&spec).expect("spawn the stand-in");
        wait_or_stall(&mut p, &out);
        assert_eq!(
            p.wait_for_exit_or_force(Duration::ZERO).unwrap(),
            ShutdownPath::AlreadyExited
        );

        let after: std::collections::BTreeMap<_, _> = std::env::vars_os().collect();
        // Keys only: a failure must not print the environment's values.
        let changed: std::collections::BTreeSet<_> = before
            .keys()
            .chain(after.keys())
            .filter(|k| before.get(*k) != after.get(*k))
            .collect();
        assert!(changed.is_empty(), "the parent's env changed: {changed:?}");
        assert!(!sock.exists(), "the socket file outlived the child");

        // These three the launch must not add; the child has them only if this
        // process did.
        let inherited = |k: &str| std::env::var(k).unwrap_or_else(|_| "unset".into());
        let kmp = if cfg!(target_os = "macos") {
            "TRUE".to_string()
        } else {
            inherited("KMP_DUPLICATE_LIB_OK")
        };
        let want = format!(
            "arg=first arg\narg=--second\narg=third\nHOME={}\nipc={}\nset=a value\n\
             back=removed then set\ngone=unset\ninherited={}\nborderless={}\nconfig={}\nkmp={kmp}\n",
            home.display(),
            sock.display(),
            env!("CARGO_PKG_VERSION"),
            inherited("SKYLANDER_BORDERLESS"),
            inherited("RPCS3_CONFIG_DIR"),
        );
        assert_eq!(std::fs::read_to_string(&out).unwrap(), want);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn launch_spec_env_overrides_what_the_launch_sets_itself() {
        let dir = std::env::temp_dir().join(format!("skytest-spec-over-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("seen.txt");
        let script =
            r#"printf '%s|%s' "$SKYLANDER_IPC_PATH" "$KMP_DUPLICATE_LIB_OK" > "$SKYTEST_OUT""#;
        let spec = crate::LaunchSpec {
            exe: PathBuf::from("/bin/sh"),
            args: vec!["-c".into(), script.into()],
            ipc_path: dir.join("p1.sock"),
            env: vec![
                ("SKYTEST_OUT".into(), Some(out.clone().into())),
                ("SKYLANDER_IPC_PATH".into(), Some("other.sock".into())),
                ("KMP_DUPLICATE_LIB_OK".into(), Some("FALSE".into())),
            ],
        };
        let mut p = crate::RpcsProcess::launch_spec(&spec).expect("spawn the stand-in");
        wait_or_stall(&mut p, &out);
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "other.sock|FALSE");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Both launches, a bundle with a driver manifest and bundles without one.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_bundled_vulkan_driver_is_the_only_one_searched_for() {
        use std::os::unix::fs::PermissionsExt;

        assert!(std::env::var_os("VK_LOADER_SEARCH_ONLY_IN_BUNDLE").is_none());
        let dir = std::env::temp_dir().join(format!("skytest-vk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (name, file, want) in [
            ("driver", Some("MoltenVK_icd.json"), "1"),
            ("empty", None, "unset"),
            ("other", Some("readme.txt"), "unset"),
        ] {
            let contents = dir.join(name).join("x.app/Contents");
            std::fs::create_dir_all(contents.join("MacOS")).unwrap();
            let icd = contents.join("Resources/vulkan/icd.d");
            std::fs::create_dir_all(&icd).unwrap();
            if let Some(file) = file {
                std::fs::write(icd.join(file), "{}").unwrap();
            }
            let exe = contents.join("MacOS/stand-in");
            let out = contents.join("MacOS/stand-in.seen");
            std::fs::write(
                &exe,
                "#!/bin/sh\nprintf '%s' \"${VK_LOADER_SEARCH_ONLY_IN_BUNDLE-unset}\" > \"$0.seen\"\n",
            )
            .unwrap();
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
            let sock = dir.join(name).join("p1.sock");

            let mut product =
                crate::RpcsProcess::launch_no_gui(&exe, Path::new("EBOOT.BIN"), &sock, None)
                    .expect("spawn the stand-in");
            wait_or_stall(&mut product, &out);
            assert_eq!(
                std::fs::read_to_string(&out).unwrap(),
                want,
                "{name}, no-GUI"
            );

            std::fs::remove_file(&out).unwrap();
            let spec = crate::LaunchSpec {
                exe: exe.clone(),
                args: vec![],
                ipc_path: sock,
                env: vec![],
            };
            let mut harness = crate::RpcsProcess::launch_spec(&spec).expect("spawn the stand-in");
            wait_or_stall(&mut harness, &out);
            assert_eq!(std::fs::read_to_string(&out).unwrap(), want, "{name}, spec");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    const STDIN_OUT_KEY: &str = "SKYTEST_STDIN_OUT";

    /// Not a test of its own: the process
    /// `launch_spec_gives_the_child_no_stdin` starts with a line on stdin.
    #[test]
    #[ignore = "run by launch_spec_gives_the_child_no_stdin"]
    fn launches_a_stand_in_that_reads_stdin() {
        let Some(out) = std::env::var_os(STDIN_OUT_KEY) else {
            return;
        };
        let spec = crate::LaunchSpec {
            exe: PathBuf::from("/bin/sh"),
            args: vec![
                "-c".into(),
                r#"printf 'stdin=%s' "$(cat)" > "$SKYTEST_STDIN_OUT""#.into(),
            ],
            ipc_path: Path::new(&out).with_extension("sock"),
            env: Vec::new(),
        };
        let mut p = crate::RpcsProcess::launch_spec(&spec).expect("spawn the stand-in");
        wait_or_stall(&mut p, Path::new(&out));
    }

    /// A stand-in that reports what it read from stdin, launched by a process
    /// whose stdin holds a line: a git hook's does.
    #[test]
    fn launch_spec_gives_the_child_no_stdin() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("skytest-stdin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("seen.txt");
        let mut inner = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "process_unix::tests::launches_a_stand_in_that_reads_stdin",
                "--ignored",
            ])
            .env(STDIN_OUT_KEY, &out)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        // The handle is dropped here, so a child that does read it sees EOF.
        inner.stdin.take().unwrap().write_all(b"a line\n").unwrap();
        assert!(inner.wait().unwrap().success());
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "stdin=");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_dir_env_appends_trailing_separator() {
        let v = rpcs3_config_dir_env(Path::new("/Users/me/rpcs3"));
        assert_eq!(v.to_string_lossy(), "/Users/me/rpcs3/");
        // Already-terminated paths are left alone.
        let v = rpcs3_config_dir_env(Path::new("/Users/me/rpcs3/"));
        assert_eq!(v.to_string_lossy(), "/Users/me/rpcs3/");
    }
}
