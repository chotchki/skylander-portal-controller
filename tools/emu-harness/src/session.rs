//! One emulator run, from the preflight to the check that the real RPCS3
//! folders came through untouched. From 2.0's `launch.rs`.
//!
//! [`boot`] is the only maker of a [`Session`], and it lists the real folders
//! before it spawns anything, so a session can't exist without the listing to
//! compare against. [`Session::end`] compares it, and a session dropped without
//! `end` compares all the same and panics on a difference.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::marker::PhantomData;
use std::net::{SocketAddr, TcpListener};
use std::ops::Deref;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result, anyhow, bail};
use skylander_rpcs3_control::{LaunchSpec, RpcsProcess, ShutdownPath, end_group};

use crate::control::{Control, Saved};
use crate::home::{HarnessHome, HomeLock, RealRpcs3, SESSION};
use crate::identity::{Identity, app_bundle};
use crate::listing::Listing;
use crate::outputs::{self, Kind, Rpcs3Outputs};
use crate::paths::{outside_checkout, overlaps, physical};
use crate::pine::{self, EmuStatus, Pine, ScanResult, Span};
use crate::rpcs3_log;
use crate::template::VideoSettings;

/// The longest path an AF_UNIX socket takes on macOS (`sun_path` is 104 bytes
/// with its NUL).
const MAX_SOCKET_PATH: usize = 103;
/// How long the emulator gets to exit on SIGTERM before SIGKILL.
const STOP_WAIT: Duration = Duration::from_secs(10);
const PROBE_WAIT: Duration = Duration::from_secs(60);
const LOG_TAIL: usize = 40;

static RUNS: AtomicU32 = AtomicU32::new(0);
/// Held over every spawn and every port probe here: macOS marks a new pipe or
/// socket close-on-exec in a second step, and a child spawned between the two
/// keeps it for life. It could be the pipe another thread's watchdog waits on
/// for its EOF, or a probe's listener.
static SPAWNING: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone)]
pub struct BootOptions {
    /// The patched emulator's binary.
    pub exe: PathBuf,
    /// A dir per session is made under this.
    pub out_root: PathBuf,
    /// Boot this state (a copy of it) instead of the dump's executable.
    pub savestate: Option<PathBuf>,
    /// RPCS3's scale, anisotropy and other video keys for this boot alone.
    pub video: VideoSettings,
    /// Boots without `SKYLANDER_HARNESS=1`, so every harness verb answers
    /// `ERR unknown_cmd` (the live gate test).
    pub gate_off: bool,
    /// Compare the real folders' file contents too, not just size and mtime.
    pub hash_contents: bool,
    /// The cap on the wait for the emulator's socket.
    pub ready_timeout: Duration,
    /// The wait ends sooner when RPCS3's log hasn't grown for this long.
    pub stall: Duration,
    /// The wait ends as soon as this reads true (a signal handler's flag).
    pub cancel: Option<&'static AtomicBool>,
}

impl BootOptions {
    pub fn new(exe: impl Into<PathBuf>, out_root: impl Into<PathBuf>) -> Self {
        Self {
            exe: exe.into(),
            out_root: out_root.into(),
            savestate: None,
            video: VideoSettings::default(),
            gate_off: false,
            hash_contents: false,
            // Seen to open in 3 to 4 s, a cold home included: the game's modules
            // compile after it.
            ready_timeout: Duration::from_secs(900),
            stall: Duration::from_secs(180),
            cancel: None,
        }
    }
}

/// What a session that ended cleanly leaves behind.
#[derive(Debug, Clone)]
pub struct Ended {
    pub shutdown: ShutdownPath,
    /// How many entries of the real folders were compared.
    pub real_entries: usize,
    pub out_dir: PathBuf,
}

/// A running emulator. However it goes (`end`, a drop, a panic, this process
/// being killed) the emulator is stopped, and what it started with it.
///
/// The session is the only holder of a PINE connection that outlives a call:
/// an open one blocks the emulator's stop, so [`Self::savestate`],
/// [`Self::control`] and the end drop it first.
#[must_use = "call `end` to check the real folders and collect the outputs"]
#[derive(Debug)]
pub struct Session {
    emulator: Emulator,
    before: Listing,
    home: HarnessHome,
    run_dir: PathBuf,
    socket: PathBuf,
    out_dir: PathBuf,
    identity: Identity,
    /// What the home's output folders held at boot.
    baseline: Vec<(Kind, BTreeSet<PathBuf>)>,
    ended: bool,
    /// Opened by the first read, dropped before anything that stops the
    /// emulator.
    pine: Option<Pine>,
    cancel: Option<&'static AtomicBool>,
    _lock: HomeLock,
}

/// Boots the emulator from `home` and waits for its socket. The real folders
/// (`real`) and the dump are listed first and compared when the session ends,
/// a boot that fails included.
pub fn boot(home: &HarnessHome, real: &RealRpcs3, opts: &BootOptions) -> Result<Session> {
    if !real.config_dir().is_dir() {
        bail!(
            "no RPCS3 folder at {}: the real-folder check would be of nothing",
            real.config_dir().display()
        );
    }
    let exe = runnable(&opts.exe)?;
    home.check_isolated(real)?;
    let lock = HomeLock::acquire(home.root(), "boot")?;
    home.refuse_running_emulator()?;
    let out_root = outside_checkout(&opts.out_root)?;
    real.refuse_overlap(&out_root)?;
    if overlaps(&out_root, home.dump()) {
        bail!(
            "refusing {}: it overlaps the dump {}, which is only read",
            out_root.display(),
            home.dump().display()
        );
    }

    let mut watched = real.dirs().to_vec();
    if !watched
        .iter()
        .any(|d| physical(d).is_ok_and(|d| home.dump().starts_with(d)))
    {
        watched.push(home.dump().to_path_buf());
    }
    let before = Listing::take(&watched, opts.hash_contents)?;

    match start(&exe, home, real, opts, &out_root) {
        Ok(Started {
            emulator,
            run_dir,
            socket,
            out_dir,
            identity,
            baseline,
        }) => Ok(Session {
            emulator,
            before,
            home: home.clone(),
            run_dir,
            socket,
            out_dir,
            identity,
            baseline,
            ended: false,
            pine: None,
            cancel: opts.cancel,
            _lock: lock,
        }),
        Err(e) => {
            let after = before
                .again()
                .with_context(|| format!("{e:#}\nand the real folders can't be listed again"))?;
            let diff = before.diff(&after);
            if diff.is_empty() {
                Err(e)
            } else {
                Err(anyhow!("{e:#}\n{}", changed_report(&diff)))
            }
        }
    }
}

struct Started {
    emulator: Emulator,
    run_dir: PathBuf,
    socket: PathBuf,
    out_dir: PathBuf,
    identity: Identity,
    baseline: Vec<(Kind, BTreeSet<PathBuf>)>,
}

/// Everything from the preflight to a ready emulator; the run dir goes again
/// when any of it fails.
fn start(
    exe: &Path,
    home: &HarnessHome,
    real: &RealRpcs3,
    opts: &BootOptions,
    out_root: &Path,
) -> Result<Started> {
    let mut identity = Identity::of(exe)?;
    if cfg!(target_os = "macos") && !identity.has("p8") {
        bail!(
            "{} doesn't hold P8: it would open its game window on the desktop",
            exe.display()
        );
    }
    if cfg!(target_os = "macos") && !identity.has("h3") {
        bail!(
            "{} doesn't hold H3: a fatal error would open a dialog on the desktop",
            exe.display()
        );
    }
    for addr in [
        SocketAddr::new(std::net::Ipv4Addr::LOCALHOST.into(), home.gdb_port()),
        real.gdb_stub(),
    ] {
        if port_held(addr) {
            bail!(
                "something holds {addr}, an RPCS3 GDB stub: another RPCS3 is running; stop it first"
            );
        }
    }
    if opts.savestate.is_none() && !home.eboot().is_file() {
        bail!("no {} to boot", home.eboot().display());
    }
    home.write_config(&opts.video)?;

    let n = RUNS.fetch_add(1, Ordering::Relaxed);
    let run_dir =
        outside_checkout(&std::env::temp_dir())?.join(format!("emh-{}-{n}", std::process::id()));
    if overlaps(&run_dir, home.root()) {
        // RPCS3 refuses a config dir under its temp dir.
        bail!(
            "the run's TMPDIR {} and the home {} must sit apart",
            run_dir.display(),
            home.root().display()
        );
    }
    real.refuse_overlap(&run_dir)?;
    let socket = run_dir.join("p1.sock");
    check_socket_lengths(&run_dir)?;
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let out_dir = out_root.join(format!(
        "{}-{stamp}-{}-{n}",
        home.title_id(),
        std::process::id()
    ));
    let started = (|| {
        fresh_run_dir(&run_dir)?;
        std::fs::create_dir_all(&out_dir)
            .with_context(|| format!("creating {}", out_dir.display()))?;
        let savestate = match &opts.savestate {
            Some(state) => {
                // RPCS3 only reads a state it boots, but the source may be one
                // worth keeping.
                let name = state
                    .file_name()
                    .context("savestate path has no file name")?;
                let copy = run_dir.join(name);
                std::fs::copy(state, &copy)
                    .with_context(|| format!("copying {}", state.display()))?;
                Some(copy)
            }
            None => None,
        };
        let spec = spec(
            exe,
            home,
            &run_dir,
            &socket,
            savestate.as_deref(),
            opts.gate_off,
        );
        identity.version = probe(&spec, PROBE_WAIT)?;
        std::fs::write(out_dir.join("identity.txt"), identity.line() + "\n")?;

        let outputs = Rpcs3Outputs::new(home.config_dir());
        let baseline = Kind::ALL.map(|k| (k, outputs.list(k))).to_vec();
        // RPCS3 rewrites it at start; a stale one would pass for this boot's.
        let _ = std::fs::remove_file(home.log());
        let mut emulator = Emulator::spawn(&spec)?;
        emulator.wait_ready(&socket, &home.log(), opts)?;
        std::fs::write(
            home.root().join(SESSION),
            format!("socket={}\nout={}\n", socket.display(), out_dir.display()),
        )?;
        anyhow::Ok((emulator, baseline))
    })();
    match started {
        Ok((emulator, baseline)) => Ok(Started {
            emulator,
            run_dir,
            socket,
            out_dir,
            identity,
            baseline,
        }),
        Err(e) => {
            // The log of a failed boot is the evidence.
            if home.log().is_file() {
                let _ = outputs::copy_out(&home.log(), &out_dir);
            }
            let _ = std::fs::remove_dir_all(&run_dir);
            Err(e)
        }
    }
}

/// Makes `dir` empty. Its name is this process's pid and a count of its own, so
/// anything there was left by a harness that was killed and whose pid this is
/// now; its socket files would keep the emulator from binding (openspec AZ.115).
fn fresh_run_dir(dir: &Path) -> Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(e).with_context(|| format!("clearing {}", dir.display()));
        }
        _ => {}
    }
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))
}

/// Refuses a run dir whose sockets AF_UNIX can't take. PINE's is the longer:
/// RPCS3 binds `$TMPDIR` (ours ends in `/`), `/` and `rpcs3.sock`.
fn check_socket_lengths(run_dir: &Path) -> Result<()> {
    let len = run_dir.as_os_str().len() + 2 + pine::SOCKET_NAME.len();
    if len > MAX_SOCKET_PATH {
        bail!(
            "the PINE socket under {} would be {len} bytes, past what AF_UNIX takes \
             ({MAX_SOCKET_PATH}); use a shorter TMPDIR",
            run_dir.display()
        );
    }
    Ok(())
}

/// The argv and env of one boot. The window stays hidden
/// (`SKYLANDER_BORDERLESS`, P8), always: the harness looks through
/// `SCREENSHOT`.
fn spec(
    exe: &Path,
    home: &HarnessHome,
    run_dir: &Path,
    socket: &Path,
    savestate: Option<&Path>,
    gate_off: bool,
) -> LaunchSpec {
    let mut args: Vec<OsString> = vec!["--no-gui".into()];
    match savestate {
        Some(state) => {
            args.push("--savestate".into());
            args.push(state.into());
        }
        None => args.push(home.eboot().into()),
    }
    let mut tmpdir = run_dir.as_os_str().to_os_string();
    tmpdir.push("/");
    let set = |k: &str, v: OsString| (OsString::from(k), Some(v));
    let unset = |k: &str| (OsString::from(k), None);
    let env = vec![
        set("HOME", home.root().into()),
        set("TMPDIR", tmpdir),
        if gate_off {
            unset("SKYLANDER_HARNESS")
        } else {
            set("SKYLANDER_HARNESS", "1".into())
        },
        set("SKYLANDER_BORDERLESS", "1".into()),
        // Any value turns P8's 2560x1440 surface on.
        unset("SKYLANDER_SURFACE_2X"),
        // Each could point RPCS3 somewhere other than the home, or (the
        // session type, off the Mac) make its window start shown.
        unset("RPCS3_CONFIG_DIR"),
        unset("XDG_CONFIG_HOME"),
        unset("XDG_CACHE_HOME"),
        unset("XDG_SESSION_TYPE"),
    ];
    LaunchSpec {
        exe: exe.to_path_buf(),
        args,
        ipc_path: socket.to_path_buf(),
        env,
    }
}

/// The binary, when it's a program this user can run and nothing beside it
/// would send RPCS3 past `HOME`.
fn runnable(exe: &Path) -> Result<PathBuf> {
    let meta = std::fs::metadata(exe)
        .with_context(|| format!("no emulator binary at {}", exe.display()))?;
    if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
        bail!("{} isn't an executable file", exe.display());
    }
    let physical = exe.canonicalize()?;
    // A `portable/` dir beside the .app (or a bare binary) is RPCS3's config
    // dir whatever HOME says.
    for at in [exe, physical.as_path()] {
        for dir in [app_bundle(at).and_then(Path::parent), at.parent()]
            .into_iter()
            .flatten()
        {
            if dir.join("portable").is_dir() {
                bail!(
                    "{} holds a portable/ dir, which RPCS3 would use instead of the isolated home",
                    dir.display()
                );
            }
        }
    }
    Ok(physical)
}

/// Whether something listens on `addr`, found by binding it, never by
/// connecting: RPCS3's GDB stub pauses the emulator on every connection. Asked
/// again for a moment, since another harness's probe holds it for an instant.
fn port_held(addr: SocketAddr) -> bool {
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        let bound = {
            let _spawning = SPAWNING.lock().unwrap_or_else(PoisonError::into_inner);
            TcpListener::bind(addr).map(drop)
        };
        if !matches!(bound, Err(e) if e.kind() == std::io::ErrorKind::AddrInUse) {
            return false;
        }
        if Instant::now() > deadline {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Runs the binary's `--version` in the boot's own environment: what a missing
/// library or a refused signature fails at, before a boot waits on it.
fn probe(spec: &LaunchSpec, wait: Duration) -> Result<Option<String>> {
    let mut cmd = Command::new(&spec.exe);
    cmd.args(["--headless", "--version"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "macos")]
    {
        // As every launch sets them: RPCS3's two OpenMP runtimes, and one Vulkan
        // driver (`--version` opens it too).
        cmd.env("KMP_DUPLICATE_LIB_OK", "TRUE");
        skylander_rpcs3_control::process_unix::keep_to_bundled_vulkan(&mut cmd, &spec.exe);
    }
    for (key, value) in &spec.env {
        match value {
            Some(v) => cmd.env(key, v),
            None => cmd.env_remove(key),
        };
    }
    // A group of its own, as the boot's, ended below with whatever it started.
    cmd.process_group(0);
    let (mut child, mut watchdog) = {
        let _spawning = SPAWNING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut watchdog = Watchdog::start()?;
        let child = cmd
            .spawn()
            .with_context(|| format!("{} doesn't run", spec.exe.display()))?;
        watchdog.watch(child.id())?;
        (child, watchdog)
    };
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_string(&mut text);
            }
            text
        })
    };
    let out = drain(child.stdout.take().map(|p| Box::new(p) as _));
    let err = drain(child.stderr.take().map(|p| Box::new(p) as _));
    let deadline = Instant::now() + wait;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() > deadline {
            end_group(child.id());
            let _ = child.wait();
            watchdog.stand_down();
            bail!("{} --version didn't exit in {wait:?}", spec.exe.display());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    // Before the pipes are drained: a child it left holds them open.
    end_group(child.id());
    watchdog.stand_down();
    let (out, err) = (
        out.join().unwrap_or_default(),
        err.join().unwrap_or_default(),
    );
    if !status.success() {
        bail!(
            "{} doesn't run from where it is (--version: {status}):\n{}",
            spec.exe.display(),
            err.trim()
        );
    }
    // The binary prints `Debugger: 0` ahead of it.
    Ok(out
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("RPCS3 "))
        .map(str::to_owned))
}

/// A process of its own that stops the emulator when this one goes without
/// having done it: an interrupt or a kill runs no destructor. It waits on a pipe
/// from here, which the kernel closes however this process ends, and it sits in
/// its own process group so a terminal's Ctrl-C passes it by.
#[derive(Debug)]
struct Watchdog {
    child: Child,
    stdin: Option<ChildStdin>,
}

/// Takes the pid, which leads a process group, notes when that process started,
/// then waits for `stop` or EOF. On EOF it signals the whole group, unless the
/// pid is by then another process's: a number isn't given out again while a
/// group under it has a member, so that group is gone. An exited leader leaves
/// its children in the group. A start it couldn't read would never match, and
/// the group would be left running, so it doesn't arm and the boot fails.
///
/// `$1` is how many seconds the group has between SIGTERM and SIGKILL, read off
/// the clock and not counted in polls: every poll starts a program or two, and at
/// macOS's background priority a hundred of them took two to three times the ten
/// seconds they stood for (openspec AY.104). The clock is in whole seconds, so the
/// SIGKILL comes after `$1` to `$1 + 1` seconds, plus the one poll running then.
/// The clock counts a Mac's sleep too: a group caught by one gets its SIGKILL on
/// waking, which only ends it sooner.
const WATCHDOG: &str = r#"trap '' INT TERM HUP QUIT
read -r pid || exit 0
born=$(ps -o lstart= -p "$pid")
[ -n "$born" ] || exit 1
echo armed
if read -r word && [ "$word" = stop ]; then exit 0; fi
now=$(ps -o lstart= -p "$pid")
[ -z "$now" ] || [ "$now" = "$born" ] || exit 0
kill -s TERM -- "-$pid" || exit 0
end=$(($(date +%s) + $1))
while kill -0 -- "-$pid" && [ "$(date +%s)" -le "$end" ]; do sleep 0.1; done
kill -s KILL -- "-$pid"
"#;

impl Watchdog {
    fn start() -> Result<Self> {
        Self::start_with(STOP_WAIT, "/usr/bin:/bin".as_ref())
    }

    /// `grace` is how long the group has after SIGTERM, `path` where the
    /// script's `ps`, `date` and `sleep` are found.
    fn start_with(grace: Duration, path: &std::ffi::OsStr) -> Result<Self> {
        let mut child = Command::new("/bin/sh")
            .args(["-c", WATCHDOG, "watchdog", &grace.as_secs().to_string()])
            .env("PATH", path)
            .env("LC_ALL", "C")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .context("starting the watchdog")?;
        let stdin = child.stdin.take();
        Ok(Self { child, stdin })
    }

    /// Back once it holds `pid`, which leads a group and isn't reaped yet. When
    /// it can't, the group is ended here: nothing would stop it later.
    fn watch(&mut self, pid: u32) -> Result<()> {
        let armed = self.arm(pid);
        if armed.is_err() {
            end_group(pid);
        }
        armed
    }

    fn arm(&mut self, pid: u32) -> Result<()> {
        let stdin = self.stdin.as_mut().context("the watchdog has no pipe")?;
        writeln!(stdin, "{pid}").context("arming the watchdog")?;
        let mut line = String::new();
        if let Some(out) = self.child.stdout.as_mut() {
            BufReader::new(out).read_line(&mut line)?;
        }
        if line.trim() != "armed" {
            bail!("the watchdog didn't arm");
        }
        Ok(())
    }

    /// The process is stopped already: leave without signalling anything.
    fn stand_down(&mut self) {
        if let Some(mut stdin) = self.stdin.take() {
            let _ = writeln!(stdin, "stop");
        }
        let _ = self.child.wait();
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let _ = self.child.wait();
    }
}

/// The emulator process and its watchdog; dropping it stops both, and anything
/// the emulator started.
#[derive(Debug)]
struct Emulator {
    process: Option<RpcsProcess>,
    /// The process group the emulator leads, until it has been ended: when the
    /// emulator's exit is first seen, or by `stop`.
    group: Option<u32>,
    watchdog: Watchdog,
}

impl Emulator {
    fn spawn(spec: &LaunchSpec) -> Result<Self> {
        let _spawning = SPAWNING.lock().unwrap_or_else(PoisonError::into_inner);
        let watchdog = Watchdog::start()?;
        let mut emulator = Self {
            process: None,
            group: None,
            watchdog,
        };
        let process = RpcsProcess::launch_spec(spec)?;
        let pid = process.pid();
        emulator.process = Some(process);
        emulator.group = Some(pid);
        emulator.watchdog.watch(pid)?;
        Ok(emulator)
    }

    fn pid(&self) -> u32 {
        self.process.as_ref().map_or(0, RpcsProcess::pid)
    }

    /// Reaps an emulator that has exited, and ends what it left.
    fn is_alive(&mut self) -> bool {
        let alive = self.process.as_mut().is_some_and(RpcsProcess::is_alive);
        if !alive {
            self.end_group();
        }
        alive
    }

    fn end_group(&mut self) {
        if let Some(group) = self.group.take() {
            end_group(group);
        }
    }

    /// Waits for P1's socket to take a connection, failing as soon as the
    /// process exits, on `cancel`, when the log stops growing for `stall` and at
    /// `ready_timeout`.
    fn wait_ready(&mut self, socket: &Path, log: &Path, opts: &BootOptions) -> Result<()> {
        let (timeout, stall) = (opts.ready_timeout, opts.stall);
        let deadline = Instant::now() + timeout;
        let (mut len, mut moved) = (0, Instant::now());
        loop {
            if !self.is_alive() {
                bail!(
                    "the emulator exited before its socket opened; the end of its log:\n{}",
                    rpcs3_log::tail(log, LOG_TAIL)
                );
            }
            if UnixStream::connect(socket).is_ok() {
                return Ok(());
            }
            if opts.cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
                bail!("interrupted before the emulator's socket opened");
            }
            let now = std::fs::metadata(log).map_or(0, |m| m.len());
            if now != len {
                (len, moved) = (now, Instant::now());
            }
            if Instant::now() > deadline || moved.elapsed() > stall {
                bail!(
                    "no socket after {:?}, the log still for {:?}; the end of it:\n{}",
                    timeout,
                    moved.elapsed(),
                    rpcs3_log::tail(log, LOG_TAIL)
                );
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn stop(&mut self) -> Result<ShutdownPath> {
        let outcome = match self.process.take() {
            Some(mut p) => p.shutdown_graceful(STOP_WAIT),
            None => Ok(ShutdownPath::AlreadyExited),
        };
        // After the leader, so a graceful exit is told apart from a signal's.
        self.end_group();
        self.watchdog.stand_down();
        outcome
    }
}

impl Drop for Emulator {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn changed_report(diff: &[String]) -> String {
    format!(
        "the real RPCS3 folders (or the dump) changed during the session:\n{}",
        diff.join("\n")
    )
}

impl Session {
    pub fn pid(&self) -> u32 {
        self.emulator.pid()
    }

    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// This session's dir under the output root.
    pub fn out_dir(&self) -> &Path {
        &self.out_dir
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    /// The verbs on this session's emulator, the savestate among them. Drops the
    /// PINE connection, and none can be opened while the returned control is
    /// held, since it borrows the session.
    pub fn control(&mut self) -> SessionControl<'_> {
        self.pine = None;
        SessionControl {
            control: self.new_control(),
            _session: PhantomData,
        }
    }

    fn new_control(&self) -> Control {
        let mut control = Control::new(&self.socket, &self.home.config_dir(), &self.home.log());
        control.cancel_on(self.cancel);
        control.watch(self.emulator.pid());
        control
    }

    /// [`Control::savestate`] into this session's dir, the PINE connection
    /// dropped first.
    pub fn savestate(&mut self, timeout: Duration) -> Result<Saved> {
        self.pine = None;
        self.new_control().savestate(&self.out_dir, timeout)
    }

    fn pine(&mut self) -> Result<&mut Pine> {
        if self.pine.as_ref().is_some_and(Pine::is_poisoned) {
            self.pine = None;
        }
        match &mut self.pine {
            Some(pine) => Ok(pine),
            empty => Ok(empty.insert(Pine::connect(&pine::socket_beside(&self.socket))?)),
        }
    }

    /// `len` bytes of guest memory from `addr`, refused unless the emulator is
    /// paused.
    pub fn read_memory(&mut self, addr: u32, len: usize) -> Result<Vec<u8>> {
        self.pine()
            .with_context(|| format!("reading {len} bytes at {addr:#010x}"))?
            .read(addr, len)
    }

    /// Where `pattern` starts in `spans`, on multiples of `align`; refused
    /// unless the emulator is paused.
    pub fn scan(&mut self, spans: &[Span], pattern: &[u8], align: u32) -> Result<ScanResult> {
        self.pine()
            .context("connecting for a scan")?
            .scan(spans, pattern, align)
    }

    /// RPCS3's version, as PINE says it.
    pub fn pine_version(&mut self) -> Result<String> {
        self.pine()?.version()
    }

    /// The running game's title id, as PINE says it.
    pub fn pine_title_id(&mut self) -> Result<String> {
        self.pine()?.title_id()
    }

    pub fn pine_status(&mut self) -> Result<EmuStatus> {
        self.pine()?.status()
    }

    /// Fails with the end of the log when the emulator has exited.
    pub fn check_alive(&mut self) -> Result<()> {
        if !self.emulator.is_alive() {
            bail!(
                "the emulator exited; the end of its log:\n{}",
                rpcs3_log::tail(&self.home.log(), LOG_TAIL)
            );
        }
        Ok(())
    }

    /// Stops the emulator, collects what it wrote and compares the real folders
    /// with their listing from before the boot. A difference fails the session,
    /// naming the entries.
    pub fn end(mut self) -> Result<Ended> {
        self.finish()
    }

    fn finish(&mut self) -> Result<Ended> {
        self.ended = true;
        // First: the emulator's stop waits on a connected PINE client.
        self.pine = None;
        let shutdown = self.emulator.stop();
        let collected = self.collect();
        // Before any error of the two above: the check must run.
        let diff = self.before.diff(&self.before.again()?);
        let _ = std::fs::remove_dir_all(&self.run_dir);
        let _ = std::fs::remove_file(self.home.root().join(SESSION));
        let report = if diff.is_empty() {
            format!("{} entries, unchanged\n", self.before.len())
        } else {
            changed_report(&diff) + "\n"
        };
        let written = std::fs::write(self.out_dir.join("real-folders.txt"), report);
        if !diff.is_empty() {
            bail!("{}", changed_report(&diff));
        }
        written?;
        collected?;
        Ok(Ended {
            shutdown: shutdown?,
            real_entries: self.before.len(),
            out_dir: self.out_dir.clone(),
        })
    }

    /// Screenshots, captures and states made since the boot that no verb copied
    /// out already, and RPCS3's log.
    fn collect(&self) -> Result<()> {
        let outputs = Rpcs3Outputs::new(self.home.config_dir());
        for (kind, before) in &self.baseline {
            for file in outputs.list(*kind).difference(before) {
                let copied = file
                    .file_name()
                    .is_some_and(|n| self.out_dir.join(n).exists());
                if !copied {
                    outputs::copy_out(file, &self.out_dir)?;
                }
            }
        }
        if self.home.log().is_file() {
            outputs::copy_out(&self.home.log(), &self.out_dir)?;
        }
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.ended {
            return;
        }
        if let Err(e) = self.finish() {
            if std::thread::panicking() {
                eprintln!("emulator session: {e:#}");
            } else {
                panic!("emulator session dropped without end(): {e:#}");
            }
        }
    }
}

/// [`Session::control`]'s: the verbs, borrowing the session.
pub struct SessionControl<'s> {
    control: Control,
    _session: PhantomData<&'s mut Session>,
}

impl Deref for SessionControl<'_> {
    type Target = Control;

    fn deref(&self) -> &Control {
        &self.control
    }
}

/// The socket and output dir of the session running in `home`.
pub fn running(home: &HarnessHome) -> Result<(PathBuf, PathBuf)> {
    if !HomeLock::is_held(home.root()) {
        bail!(
            "no session is running in {} (start one with `emu-harness boot`)",
            home.root().display()
        );
    }
    let path = home.root().join(SESSION);
    let text = std::fs::read_to_string(&path).context("the session in this home isn't up yet")?;
    let field = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key))
            .map(PathBuf::from)
            .with_context(|| format!("{} has no {key} line", path.display()))
    };
    Ok((field("socket=")?, field("out=")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    #[test]
    fn a_run_dir_left_by_a_killed_harness_is_emptied() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("emh-1-0");
        // Made fresh when there's nothing there.
        fresh_run_dir(&dir).unwrap();
        // A dropped listener leaves its socket file, as a killed one does.
        let socket = dir.join("p1.sock");
        drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
        assert!(socket.exists());
        fresh_run_dir(&dir).unwrap();
        assert!(dir.is_dir() && !socket.exists());
    }

    #[test]
    fn a_run_dir_too_long_for_the_pine_socket_is_refused() {
        // 90 + "//rpcs3.sock" is 102 bytes, 92 + it is 104.
        assert!(check_socket_lengths(Path::new(&"a".repeat(90))).is_ok());
        assert!(check_socket_lengths(Path::new(&"a".repeat(91))).is_ok());
        let err = check_socket_lengths(Path::new(&"a".repeat(92))).unwrap_err();
        assert!(err.to_string().contains("shorter TMPDIR"), "{err}");
    }

    /// The driver manifest is what turns the key on, as in a launch.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_probe_keeps_to_the_bundles_vulkan_driver() {
        let tmp = tempfile::tempdir().unwrap();
        let contents = tmp.path().join("x.app/Contents");
        std::fs::create_dir_all(contents.join("MacOS")).unwrap();
        let exe = contents.join("MacOS/stand-in");
        std::fs::write(
            &exe,
            // As the real binary prints it: the probe keeps only the `RPCS3 ` line.
            "#!/bin/sh\necho \"Debugger: 0\"\necho \"RPCS3 only=${VK_LOADER_SEARCH_ONLY_IN_BUNDLE-unset}\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let spec = LaunchSpec {
            exe,
            ipc_path: tmp.path().join("p1.sock"),
            ..LaunchSpec::default()
        };
        let seen = || probe(&spec, Duration::from_secs(20)).unwrap();
        assert_eq!(seen().as_deref(), Some("RPCS3 only=unset"));
        let icd = contents.join("Resources/vulkan/icd.d");
        std::fs::create_dir_all(&icd).unwrap();
        std::fs::write(icd.join("MoltenVK_icd.json"), "{}").unwrap();
        assert_eq!(seen().as_deref(), Some("RPCS3 only=1"));
    }

    /// A `--version` that never exits, as one stuck behind a box would.
    #[test]
    fn a_probe_that_hangs_is_ended_with_what_it_started() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("hangs");
        let child = tmp.path().join("child");
        std::fs::write(
            &exe,
            "#!/bin/sh\nsleep 45 & echo $! > \"$CHILD\"\nexec sleep 45\n",
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let spec = LaunchSpec {
            exe,
            args: Vec::new(),
            ipc_path: tmp.path().join("p1.sock"),
            env: vec![("CHILD".into(), Some(child.clone().into()))],
        };
        let err = probe(&spec, Duration::from_secs(2)).unwrap_err();
        assert!(err.to_string().contains("didn't exit in 2s"), "{err:#}");
        let pid: libc::pid_t = std::fs::read_to_string(&child)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // `probe` waited until nothing in the group could be signalled, which a
        // killed child not yet reaped can't be (EPERM), while its pid still
        // answers. So the reaping, launchd's, gets a moment (openspec AZ.112).
        let deadline = Instant::now() + Duration::from_secs(5);
        // SAFETY: signal 0 sends nothing.
        while unsafe { libc::kill(pid, 0) } == 0 {
            assert!(Instant::now() < deadline, "pid {pid} outlived it");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A machine where each of the watchdog's polls takes a second, against a
    /// group that SIGTERM doesn't stop.
    #[test]
    fn the_watchdog_kills_on_time_however_slow_its_polls_are() {
        let tmp = tempfile::tempdir().unwrap();
        let slow = tmp.path().join("sleep");
        std::fs::write(&slow, "#!/bin/sh\nexec /bin/sleep 1\n").unwrap();
        std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut path = tmp.path().as_os_str().to_owned();
        path.push(":/usr/bin:/bin");

        let ready = tmp.path().join("deaf");
        let mut deaf = Command::new("/bin/sh")
            .args(["-c", "trap '' TERM; : > \"$0\"; exec /bin/sleep 60"])
            .arg(&ready)
            .process_group(0)
            .spawn()
            .unwrap();
        let waited = Instant::now();
        while !ready.exists() {
            assert!(
                waited.elapsed() < Duration::from_secs(10),
                "it never started"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut watchdog = Watchdog::start_with(Duration::from_secs(2), &path).unwrap();
        watchdog.watch(deaf.id()).unwrap();
        // The harness going: the watchdog's pipe closes. Drop waits for it.
        let start = Instant::now();
        drop(watchdog);
        let took = start.elapsed();
        let status = deaf.wait().unwrap();
        assert_eq!(status.signal(), Some(libc::SIGKILL), "{status}");
        assert!(took >= Duration::from_secs(2), "cut short: {took:?}");
        // 2 s, the clock's 1, one poll of 1, and the rest for a busy machine.
        // The grace counted in 0.1 s polls would take 20.
        assert!(took < Duration::from_secs(15), "{took:?}");
    }

    /// Armed with no start to compare, it would leave the group running.
    #[test]
    fn a_watchdog_that_cannot_read_the_emulators_start_does_not_arm() {
        let tmp = tempfile::tempdir().unwrap();
        let ps = tmp.path().join("ps");
        std::fs::write(&ps, "#!/bin/sh\nexit 1\n").unwrap();
        std::fs::set_permissions(&ps, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut path = tmp.path().as_os_str().to_owned();
        path.push(":/usr/bin:/bin");
        let mut emulator = Command::new("/bin/sleep")
            .arg("60")
            .process_group(0)
            .spawn()
            .unwrap();
        let mut watchdog = Watchdog::start_with(Duration::from_secs(2), &path).unwrap();
        let armed = watchdog.watch(emulator.id());
        let ended = emulator.try_wait().unwrap();
        let _ = emulator.kill();
        let _ = emulator.wait();
        let err = armed.unwrap_err().to_string();
        assert!(err.contains("didn't arm"), "{err}");
        let signal = ended.and_then(|s| s.signal());
        assert_eq!(signal, Some(libc::SIGKILL), "left running");
    }

    /// Checked on the spec, not on a child: a child only shows a removal when
    /// the key was in the environment to begin with.
    #[test]
    fn the_launch_sets_and_removes_what_keeps_a_run_in_its_home_and_hidden() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let home = crate::home::tests::made(&root);
        let run = root.join("run");
        for gate_off in [false, true] {
            let spec = spec(
                Path::new("/x/rpcs3"),
                &home,
                &run,
                &run.join("p1.sock"),
                None,
                gate_off,
            );
            let mut run_slash = run.clone().into_os_string();
            run_slash.push("/");
            let want: [(&str, Option<OsString>); 9] = [
                ("HOME", Some(home.root().into())),
                ("TMPDIR", Some(run_slash)),
                ("SKYLANDER_HARNESS", (!gate_off).then(|| "1".into())),
                ("SKYLANDER_BORDERLESS", Some("1".into())),
                ("SKYLANDER_SURFACE_2X", None),
                ("RPCS3_CONFIG_DIR", None),
                ("XDG_CONFIG_HOME", None),
                ("XDG_CACHE_HOME", None),
                ("XDG_SESSION_TYPE", None),
            ];
            assert_eq!(spec.env, want.map(|(k, v)| (OsString::from(k), v)));
            // Moving the socket through the env would leave the probe behind.
            assert_eq!(spec.ipc_path, run.join("p1.sock"));
        }
    }
}
