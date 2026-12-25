//! Helpers shared across the e2e regression tests.
//!
//! [`TestServer::spawn`] builds and launches the server with
//! `--features test-hooks`, scrapes the "serving on http://…" line from its
//! stdout to discover the URL, and hands back an owning handle whose `Drop`
//! kills the child. [`Phone`] wraps a fantoccini WebDriver client with
//! convenience selectors.
//!
//! The server refuses anyone who isn't paired (OpenSpec BC), and the harness
//! pairs as a phone does, by opening the join address the server logged. So
//! every call a test makes to the server goes through [`paired_client`] (the
//! harness's own browser-less client), [`Phone::http`] (as that phone) or one
//! of the helpers here, which use the first. A bare `reqwest::Client` gets a
//! `401`.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use fantoccini::{Client, ClientBuilder, Locator};
use tempfile::TempDir;

/// A running server instance plus its owned chromedriver. Both children are
/// killed when this drops.
pub struct TestServer {
    pub url: String,
    /// The URL the launcher puts in its QR, as the server logged it. It holds
    /// the pairing code: never print it.
    pub join_url: String,
    pub chromedriver_url: String,
    _child: ChildGuard,
    _chromedriver: ChildGuard,
    _tmpdir: TempDir,
    /// Whether [`TestServer::restart_server`] starts the mock server hidden.
    /// `None` for the live and IPC variants, which it doesn't restart.
    restart_hidden: Option<bool>,
    /// The mock server's own environment, given again at a restart.
    server_env: Vec<(String, String)>,
}

impl TestServer {
    /// A mock-driver server whose launcher stays off the desktop: unfocused,
    /// see-through and input-deaf (`SKYLANDER_TEST_HIDDEN`, the server's
    /// `test_hidden` module), so the suite can run on a Mac someone is using.
    ///
    /// It has no figure pack unless `SKYLANDER_E2E_PACK_ROOT` names one.
    pub fn spawn() -> Result<Self> {
        Self::spawn_mock("", true, ANY_PORT, default_mock_pack(), &[])
    }

    /// A mock server with the pack at `pack`, making new figures only of the
    /// kinds a real emulator would be given.
    pub fn spawn_with_pack_and_real_kinds(pack: &Path) -> Result<Self> {
        Self::spawn_mock(
            "",
            true,
            ANY_PORT,
            Some(pack.to_path_buf()),
            &[("SKYLANDER_TEST_REAL_KINDS", "1")],
        )
    }

    /// [`spawn`](Self::spawn) on a port of the caller's choosing, for the
    /// tests of a server that can't have it.
    pub fn spawn_on_port(port: u16) -> Result<Self> {
        Self::spawn_mock("", true, port, default_mock_pack(), &[])
    }

    /// Like [`spawn`] but appends `extra_env` to the generated `.env.dev`
    /// (newline-terminated lines, e.g. `"WINDOW_MODE=desktop\n"`). Used by
    /// the play-through recorder (PLAN 15.11), which needs the launcher in
    /// Phase-20 windowed Desktop mode.
    ///
    /// The launcher is visible here: the recorder films it.
    pub fn spawn_with_env_lines(extra_env: &str) -> Result<Self> {
        Self::spawn_mock(extra_env, false, ANY_PORT, default_mock_pack(), &[])
    }

    /// A hidden server on the real-emulator driver, set up with `folder` as its
    /// RPCS3 folder, for the tests of a folder that isn't there. No emulator
    /// runs: `RPCS3_EXE` is a source file, and the control socket is one in the
    /// server's temp dir, so it can't reach an emulator someone is playing.
    pub fn spawn_on_rpcs3_folder(folder: &Path) -> Result<Self> {
        let lines = format!(
            "SKYLANDER_PORTAL_DRIVER=ipc\nRPCS3_CONFIG_DIR={}\n",
            folder.display()
        );
        Self::spawn_mock(&lines, true, ANY_PORT, default_mock_pack(), &[])
    }

    /// A hidden server on the real-emulator driver whose "emulator" is `exe`,
    /// a stand-in the test wrote, with `rpcs3` as its RPCS3 folder and `home`
    /// as its HOME. The test answers its control socket
    /// ([`Self::ipc_socket`]).
    pub fn spawn_with_stand_in(exe: &Path, home: &Path, rpcs3: &Path) -> Result<Self> {
        let lines = format!(
            "SKYLANDER_PORTAL_DRIVER=ipc\nRPCS3_EXE={}\nRPCS3_CONFIG_DIR={}\n",
            exe.display(),
            rpcs3.display()
        );
        // A later line wins, so this RPCS3_EXE replaces the mock's.
        let mut env = vec![("HOME", home.display().to_string())];
        // The server starts through cargo, which finds itself by HOME.
        let real = PathBuf::from(std::env::var("HOME").context("HOME")?);
        for (key, default) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
            if std::env::var_os(key).is_none() {
                env.push((key, real.join(default).display().to_string()));
            }
        }
        let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
        Self::spawn_mock(&lines, true, ANY_PORT, default_mock_pack(), &env)
    }

    /// Where the server started by [`Self::spawn_with_stand_in`] looks for the
    /// emulator's control socket.
    pub fn ipc_socket(&self) -> PathBuf {
        self._tmpdir.path().join("no-emulator.sock")
    }

    /// Another launcher over the same `.env.dev` and `dev-data/`, on a port of
    /// its own, as a second start of one install is. Dropping what it returns
    /// kills it.
    pub fn second_launcher(&self) -> Result<SecondLauncher> {
        let hidden = self
            .restart_hidden
            .context("second_launcher is for the mock server only")?;
        let server_env: Vec<(&str, &str)> = self
            .server_env
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let (served, guard) =
            launch_mock_server(&repo_root()?, self._tmpdir.path(), hidden, &server_env)?;
        Ok(SecondLauncher {
            url: served.url,
            _child: guard,
        })
    }

    fn spawn_mock(
        extra_env: &str,
        hidden: bool,
        port: u16,
        pack: Option<PathBuf>,
        server_env: &[(&str, &str)],
    ) -> Result<Self> {
        let repo = repo_root()?;

        let phone_dist = repo.join("phone").join("dist");
        if !phone_dist.join("index.html").is_file() {
            bail!(
                "phone SPA not built — run `cd phone && trunk build` first (looking in {})",
                phone_dist.display()
            );
        }

        let tmp = tempfile::tempdir().context("create temp dir")?;
        link_repo_images(tmp.path(), &repo);
        let mut env = format!(
            "RPCS3_EXE={rpcs3}\nFIRMWARE_PACK_ROOT={pack}\nBIND_PORT={port}\nSKYLANDER_PORTAL_DRIVER=mock\nPHONE_DIST={phone}\n",
            rpcs3 = repo.join("crates/e2e-tests/src/lib.rs").display(), // any real file — mock doesn't launch
            pack = pack.unwrap_or_default().display(),
            phone = phone_dist.display(),
        );
        env.push_str(extra_env);
        std::fs::write(tmp.path().join(".env.dev"), env)?;

        let (Served { url, join_url }, guard) =
            launch_mock_server(&repo, tmp.path(), hidden, server_env)?;
        register(&url, &join_url);

        let (chromedriver_url, chromedriver_guard) = spawn_chromedriver()?;

        Ok(Self {
            url,
            join_url,
            chromedriver_url,
            _child: guard,
            _chromedriver: chromedriver_guard,
            _tmpdir: tmp,
            restart_hidden: Some(hidden),
            server_env: server_env
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        })
    }

    /// The harness's own cookie, `name=value`, for a test of the check itself.
    /// Never print it.
    pub async fn paired_cookie(&self) -> Result<String> {
        Ok(harness_pairing(&self.url).await?.1)
    }

    /// The address a phone opens: the join address, which pairs its browser
    /// and sends it on to the app.
    pub async fn phone_url(&self) -> anyhow::Result<String> {
        Ok(self.join_url.clone())
    }

    /// Path to this server's per-run `dev-data/` root. Lives inside the
    /// harness's temp dir (killed on drop), so tests that want to inspect
    /// working-copy files, DB state, etc. must do so before `TestServer`
    /// drops. Used by the live-multi-phone profile-isolation scenario to
    /// assert that each profile got its own `working/<profile_id>/` dir.
    pub fn dev_data_dir(&self) -> PathBuf {
        self._tmpdir.path().join("dev-data")
    }

    /// Forcibly kill the server child while keeping the chromedriver and
    /// the rest of the harness alive. Tests that want to observe phone-side
    /// behavior when the server goes away (e.g. the ConnectionLost overlay
    /// — PLAN 4.18.21) call this to simulate a sudden WS drop. After this,
    /// `self.url` no longer responds; chromedriver and the connected phone
    /// session are unaffected and remain usable until normal Drop.
    pub fn kill_server(&mut self) {
        self._child.kill_now();
    }

    /// The server's exit status once it has ended, or `None` after `within`.
    /// `cargo run` execs what it builds, so the child is the server itself.
    pub fn server_exit(&mut self, within: Duration) -> Option<std::process::ExitStatus> {
        let child = self._child.child.as_mut()?;
        let deadline = Instant::now() + within;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
                _ => return None,
            }
        }
    }

    /// Kill the server and start it again on the same port over the same
    /// `dev-data/`: the next play day, with profiles and saved layouts kept
    /// and the portal empty. Open phones keep the old page, so open a new
    /// [`Phone`] afterwards.
    pub fn restart_server(&mut self) -> Result<()> {
        self.restart_server_with(|| {})
    }

    /// [`restart_server`](Self::restart_server), calling `taken` each time the
    /// new server finds the port held, before the next try.
    ///
    /// The port is the one the first server chose, so it goes unheld between
    /// the kill and the new bind. Whatever takes it there has to let go within
    /// [`REBIND_FOR`], or the restart fails with the server's bind error.
    pub fn restart_server_with(&mut self, mut taken: impl FnMut()) -> Result<()> {
        let hidden = self
            .restart_hidden
            .context("restart_server is for the mock server only")?;
        self.kill_server();

        let env_file = self._tmpdir.path().join(".env.dev");
        let port = port_of(&self.url)?;
        let env = std::fs::read_to_string(&env_file)?;
        std::fs::write(&env_file, with_port(&env, port))?;

        let repo = repo_root()?;
        let server_env: Vec<(&str, &str)> = self
            .server_env
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let mut deadline = None;
        let (served, guard) = loop {
            match launch_mock_server(&repo, self._tmpdir.path(), hidden, &server_env) {
                Ok(started) => break started,
                Err(e) if is_bind_failure(&e) => {
                    // Counted from the first failure: the launch before it is
                    // cargo's time, not the port's.
                    let end = *deadline.get_or_insert_with(|| Instant::now() + REBIND_FOR);
                    if Instant::now() >= end {
                        return Err(e);
                    }
                    taken();
                    thread::sleep(Duration::from_millis(200));
                }
                Err(e) => return Err(e),
            }
        };
        self.url = served.url;
        self.join_url = served.join_url;
        self._child = guard;
        Ok(())
    }

    /// Spawn the server configured for **real RPCS3 + real UIA driver**. Used
    /// by the live-integration test (`tests/live_integration.rs`) — the
    /// regular mock-driver tests use [`spawn`].
    ///
    /// Requires `RPCS3_EXE` in the environment (same contract as the live
    /// lifecycle tests in `crates/rpcs3-control/tests/`). The `test-hooks`
    /// feature is still enabled for the profile hooks, but no
    /// `inject_load_outcomes` call should be made — the real driver handles its
    /// own failure modes.
    pub fn spawn_live() -> Result<Self> {
        let repo = repo_root()?;

        let rpcs3_exe = std::env::var("RPCS3_EXE")
            .map(PathBuf::from)
            .context("RPCS3_EXE env var required for live-integration tests")?;
        if !rpcs3_exe.is_file() {
            bail!(
                "RPCS3_EXE does not point to a file: {}",
                rpcs3_exe.display()
            );
        }

        let firmware = resolve_firmware_pack(&repo)?;

        let phone_dist = repo.join("phone").join("dist");
        if !phone_dist.join("index.html").is_file() {
            bail!(
                "phone SPA not built — run `cd phone && trunk build` first (looking in {})",
                phone_dist.display()
            );
        }

        // If a previous run's forced shutdown left RPCS3.buf behind, next
        // launch fails with "Another instance of RPCS3 is running". Same
        // defensive clear the live-lifecycle tests do.
        if let Some(dir) = rpcs3_exe.parent() {
            let _ = std::fs::remove_file(dir.join("RPCS3.buf"));
        }

        let tmp = tempfile::tempdir().context("create temp dir")?;
        link_repo_images(tmp.path(), &repo);
        // Omit SKYLANDER_PORTAL_DRIVER so config's default (`Uia`) wins —
        // setting it to anything else would downgrade back to the mock.
        let env = format!(
            "RPCS3_EXE={rpcs3}\nFIRMWARE_PACK_ROOT={pack}\nBIND_PORT={ANY_PORT}\nPHONE_DIST={phone}\n",
            rpcs3 = rpcs3_exe.display(),
            pack = firmware.display(),
            phone = phone_dist.display(),
        );
        std::fs::write(tmp.path().join(".env.dev"), env)?;

        let mut cmd = Command::new("cargo");
        cmd.current_dir(tmp.path())
            .env("CARGO_MANIFEST_DIR", &repo)
            .env("CARGO_TARGET_DIR", repo.join("target"))
            .args([
                "run",
                "--manifest-path",
                repo.join("Cargo.toml").to_str().unwrap(),
                "-p",
                "skylander-server",
                "--features",
                "test-hooks",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Same BUILD_TOKEN pin as `spawn` — see comment there.
            .env("BUILD_TOKEN", "e2e-test");
        // Process group + group-kill, same rationale as `spawn`.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }

        let mut child = cmd.spawn().context("spawn server via cargo run")?;
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();

        let (tx, rx) = mpsc::channel::<String>();
        spawn_reader(Some("stdout"), stdout, tx.clone());
        spawn_reader(Some("stderr"), stderr, tx);

        let guard = ChildGuard::new(child);
        let Served { url, join_url } = wait_for_url(&rx, Duration::from_secs(120))?;
        register(&url, &join_url);

        let (chromedriver_url, chromedriver_guard) = spawn_chromedriver()?;

        Ok(Self {
            url,
            join_url,
            chromedriver_url,
            _child: guard,
            _chromedriver: chromedriver_guard,
            _tmpdir: tmp,
            restart_hidden: None,
            server_env: Vec::new(),
        })
    }

    /// Spawn the server for the **IPC driver + a real patched RPCS3 booting a
    /// save state** — the play-through recorder's in-game tier (PLAN 15.12).
    /// Reads three env vars: `RPCS3_EXE` (the patched binary), `RPCS3_CONFIG_DIR`
    /// (the user's RPCS3 install — firmware, `games.yml`, the save state; pass it
    /// trailing-slashed per the RPCS3 quirk), and `SKYLANDER_BOOT_SAVESTATE` (the
    /// `.SAVESTAT(.zst)` path). The server boots that save state straight to the
    /// in-game portal with the save-state RPCS3 config (ASMJIT + Compatible
    /// Savestate Mode) swapped in transiently. `test-hooks` stays on for profile
    /// inject / unlock; the phone then drives a real `/api/launch`, which is what
    /// triggers the save-state boot.
    /// Shared IPC-server bringup. `savestate = Some(path)` boots that save state
    /// (straight to the in-game portal); `None` cold-boots the EBOOT the server
    /// resolves from games.yml (A.2.4 — the recorder then pad-navs to the portal).
    fn spawn_ipc_inner(savestate: Option<String>) -> Result<Self> {
        let repo = repo_root()?;

        let rpcs3_exe = std::env::var("RPCS3_EXE")
            .map(PathBuf::from)
            .context("RPCS3_EXE env var required for the in-game recorder scenario")?;
        if !rpcs3_exe.is_file() {
            bail!(
                "RPCS3_EXE does not point to a file: {}",
                rpcs3_exe.display()
            );
        }
        let config_dir = std::env::var("RPCS3_CONFIG_DIR").context(
            "RPCS3_CONFIG_DIR env var required (your RPCS3 install: firmware + games.yml + savestates/)",
        )?;

        let firmware = resolve_firmware_pack(&repo)?;
        let phone_dist = repo.join("phone").join("dist");
        if !phone_dist.join("index.html").is_file() {
            bail!(
                "phone SPA not built — run `cd phone && BUILD_TOKEN=e2e-test trunk build` first (looking in {})",
                phone_dist.display()
            );
        }
        // Defensive RPCS3.buf clear — a prior forced shutdown otherwise blocks
        // the next launch with "Another instance of RPCS3 is running".
        if let Some(dir) = rpcs3_exe.parent() {
            let _ = std::fs::remove_file(dir.join("RPCS3.buf"));
        }

        let tmp = tempfile::tempdir().context("create temp dir")?;
        link_repo_images(tmp.path(), &repo);
        // Savestate boot is opt-in: present → boot that state; absent → cold boot.
        let savestate_line = match &savestate {
            Some(ss) => format!("SKYLANDER_BOOT_SAVESTATE={ss}\n"),
            None => String::new(),
        };
        let env = format!(
            // WINDOW_MODE=desktop so the launcher is windowed and 20.4 fits the
            // RPCS3 game window to it — both visible in the capture (TV mode would
            // fullscreen the launcher over RPCS3, hiding the in-game portal).
            "RPCS3_EXE={rpcs3}\nRPCS3_CONFIG_DIR={cfg}\nFIRMWARE_PACK_ROOT={pack}\nBIND_PORT={ANY_PORT}\nSKYLANDER_PORTAL_DRIVER=ipc\n{ss}WINDOW_MODE=desktop\nPHONE_DIST={phone}\n",
            rpcs3 = rpcs3_exe.display(),
            cfg = config_dir,
            pack = firmware.display(),
            ss = savestate_line,
            phone = phone_dist.display(),
        );
        std::fs::write(tmp.path().join(".env.dev"), env)?;

        let mut cmd = Command::new("cargo");
        cmd.current_dir(tmp.path())
            .env("CARGO_MANIFEST_DIR", &repo)
            .env("CARGO_TARGET_DIR", repo.join("target"))
            .args([
                "run",
                "--manifest-path",
                repo.join("Cargo.toml").to_str().unwrap(),
                "-p",
                "skylander-server",
                "--features",
                "test-hooks",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("BUILD_TOKEN", "e2e-test");
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }

        let mut child = cmd.spawn().context("spawn server via cargo run")?;
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let (tx, rx) = mpsc::channel::<String>();
        spawn_reader(Some("stdout"), stdout, tx.clone());
        spawn_reader(Some("stderr"), stderr, tx);

        let guard = ChildGuard::new(child);
        let Served { url, join_url } = wait_for_url(&rx, Duration::from_secs(120))?;
        register(&url, &join_url);
        let (chromedriver_url, chromedriver_guard) = spawn_chromedriver()?;

        Ok(Self {
            url,
            join_url,
            chromedriver_url,
            _child: guard,
            _chromedriver: chromedriver_guard,
            _tmpdir: tmp,
            restart_hidden: None,
            server_env: Vec::new(),
        })
    }

    /// Boot the IPC server resuming a real save state straight to the in-game
    /// portal. Requires `RPCS3_EXE`, `RPCS3_CONFIG_DIR`, `SKYLANDER_BOOT_SAVESTATE`.
    pub fn spawn_ipc_savestate() -> Result<Self> {
        let savestate = std::env::var("SKYLANDER_BOOT_SAVESTATE")
            .context("SKYLANDER_BOOT_SAVESTATE env var required (path to the .SAVESTAT(.zst))")?;
        Self::spawn_ipc_inner(Some(savestate))
    }

    /// Cold-boot the real game (no save state) for the A.2.4 recorder flow: the
    /// server boots the EBOOT resolved from games.yml; the recorder pad-navs to
    /// the portal. Requires `RPCS3_EXE`, `RPCS3_CONFIG_DIR` (firmware + games.yml).
    pub fn spawn_ipc_cold() -> Result<Self> {
        Self::spawn_ipc_inner(None)
    }
}

/// See [`TestServer::second_launcher`].
pub struct SecondLauncher {
    pub url: String,
    _child: ChildGuard,
}

/// `cargo run` the mock-driver server in `tmp` (which holds its `.env.dev`)
/// and wait for its URL.
fn launch_mock_server(
    repo: &Path,
    tmp: &Path,
    hidden: bool,
    server_env: &[(&str, &str)],
) -> Result<(Served, ChildGuard)> {
    // Build once up front so subsequent spawns are fast; re-invoking
    // cargo run also rebuilds incrementally if source changed.
    let mut cmd = Command::new("cargo");
    cmd.current_dir(tmp)
        .env("CARGO_MANIFEST_DIR", repo)
        .env("CARGO_TARGET_DIR", repo.join("target"))
        // Pin BUILD_TOKEN so the spawned server's stale-bundle
        // check matches the phone bundle. Without this the phone's
        // baked-in `<git-hash>-dirty` value drifts away from the
        // server's whenever the working tree's dirty state changes
        // independently (e.g., editing tests after the last
        // `trunk build`), which raises a StaleVersion overlay
        // mid-test and blocks every click. Contributors should
        // build the phone the same way: `BUILD_TOKEN=e2e-test
        // trunk build`. Documented in
        // `crates/e2e-tests/README.md`.
        .env("BUILD_TOKEN", "e2e-test")
        .env("SKYLANDER_IPC_PATH", tmp.join("no-emulator.sock"))
        .envs(hidden.then_some(("SKYLANDER_TEST_HIDDEN", "1")))
        .envs(server_env.iter().copied())
        .args([
            "run",
            "--manifest-path",
            repo.join("Cargo.toml").to_str().unwrap(),
            "-p",
            "skylander-server",
            "--features",
            "test-hooks",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // A suite started in the background of a script inherits signals ignored,
    // and the server leaves an ignored one alone.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: signal(2) is async-signal-safe and the closure does no more.
        unsafe {
            cmd.pre_exec(|| {
                for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT] {
                    libc::signal(signal, libc::SIG_DFL);
                }
                Ok(())
            });
        }
    }
    // Spawn into our own process group so ChildGuard can kill the
    // entire chain (cargo + rustc + the eventual server binary)
    // atomically. Without this, killing `cargo` doesn't reliably
    // take down its descendants. PLAN 10.3.6 process-hygiene.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let mut child = cmd.spawn().context("spawn server via cargo run")?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();

    // Read both streams in parallel; scrape URL from either.
    let (tx, rx) = mpsc::channel::<String>();
    spawn_reader(Some("stdout"), stdout, tx.clone());
    spawn_reader(Some("stderr"), stderr, tx);

    let guard = ChildGuard::new(child);
    let served = wait_for_url(&rx, Duration::from_secs(120))?;

    Ok((served, guard))
}

/// What the harness keeps of a server it started: how to pair with it, and the
/// cookie that did.
struct Known {
    join_url: String,
    cookie: tokio::sync::OnceCell<String>,
}

/// By the server's `url`, so the helpers that take one can find their way in.
static SERVERS: once_cell::sync::Lazy<Mutex<HashMap<String, Arc<Known>>>> =
    once_cell::sync::Lazy::new(Default::default);

fn register(url: &str, join_url: &str) {
    let known = Known {
        join_url: join_url.to_string(),
        cookie: Default::default(),
    };
    SERVERS
        .lock()
        .expect("registry")
        .insert(url.to_string(), Arc::new(known));
}

/// The join address's `.local` name and where the server says it serves: what
/// the LAN's mDNS answers a phone. A Mac refuses that lookup to some programs
/// (Chrome for Testing under chromedriver gets `ERR_NAME_NOT_RESOLVED`), so the
/// harness answers it for its own browsers and client. The address opened is the
/// logged one, so the cookie belongs to the host a phone's would.
fn lan_name(base: &str, join_url: &str) -> Option<(String, SocketAddr)> {
    let authority = |url: &str| {
        let rest = url.strip_prefix("http://")?;
        Some(rest.split(['/', '?', '#']).next()?.to_string())
    };
    let joined = authority(join_url)?;
    let host = joined.rsplit_once(':')?.0;
    host.ends_with(".local")
        .then(|| Some((host.to_string(), authority(base)?.parse().ok()?)))?
}

/// Chrome's argument for every join name the harness has started. A test that
/// builds its own browser needs it, or the join address won't resolve.
pub fn resolver_rules() -> Option<String> {
    let servers = SERVERS.lock().expect("registry");
    let rules: BTreeSet<String> = servers
        .iter()
        .filter_map(|(base, known)| lan_name(base, &known.join_url))
        .map(|(host, at)| format!("MAP {host} {}", at.ip()))
        .collect();
    (!rules.is_empty()).then(|| {
        let rules: Vec<String> = rules.into_iter().collect();
        format!("--host-resolver-rules={}", rules.join(", "))
    })
}

/// The harness's own HTTP client for the server at `base` (a
/// [`TestServer::url`]): it opens the join address once and sends the cookie it
/// was given on every request. It has no socket and so no seat; a call that
/// acts as a phone on screen is [`Phone::http`]'s.
pub async fn paired_client(base: &str) -> Result<reqwest::Client> {
    Ok(harness_pairing(base).await?.0)
}

/// The harness's live socket to the server at `base`, as [`paired_client`]'s
/// device.
pub async fn connect_socket(
    base: &str,
) -> Result<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
> {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;

    let cookie = harness_pairing(base).await?.1;
    let mut request = format!("{}/ws", base.replacen("http://", "ws://", 1))
        .into_client_request()
        .context("socket request")?;
    let mut value: reqwest::header::HeaderValue = cookie.parse().context("cookie header")?;
    value.set_sensitive(true);
    request.headers_mut().insert(reqwest::header::COOKIE, value);
    let (socket, _) = tokio_tungstenite::connect_async(request)
        .await
        .context("open the socket")?;
    Ok(socket)
}

/// The harness's client and its `Cookie` header, pairing on first use.
async fn harness_pairing(base: &str) -> Result<(reqwest::Client, String)> {
    let known = SERVERS
        .lock()
        .expect("registry")
        .get(base)
        .cloned()
        .with_context(|| format!("no server of this harness at {base}"))?;
    let cookie = known
        .cookie
        .get_or_try_init(|| pair(base, &known.join_url))
        .await?;
    Ok((client_with(cookie)?, cookie.clone()))
}

/// What a browser does with the join address: gets it, and keeps the cookie the
/// redirect sets. No error holds the address.
async fn pair(base: &str, join_url: &str) -> Result<String> {
    let mut client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none());
    if let Some((host, at)) = lan_name(base, join_url) {
        client = client.resolve(&host, at);
    }
    let reply = client
        .build()?
        .get(join_url)
        .send()
        .await
        .map_err(|e| anyhow!("open the join address: {}", e.without_url()))?;
    if reply.status() != reqwest::StatusCode::SEE_OTHER {
        bail!("the join address answered {}", reply.status());
    }
    let set = reply
        .headers()
        .get(reqwest::header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .context("the join address set no cookie")?;
    Ok(set.split(';').next().unwrap_or_default().to_string())
}

fn client_with(cookie: &str) -> Result<reqwest::Client> {
    let mut value: reqwest::header::HeaderValue = cookie.parse().context("cookie header")?;
    value.set_sensitive(true);
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(reqwest::header::COOKIE, value);
    reqwest::Client::builder()
        .default_headers(headers)
        .build()
        .context("paired client")
}

/// `line` with any 64 hex digits in a row taken out: the pairing code, and the
/// secret half of a cookie.
fn redact(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut run = String::new();
    for c in line.chars().map(Some).chain([None]) {
        match c {
            Some(c) if c.is_ascii_hexdigit() => run.push(c),
            _ => {
                match run.len() >= 64 {
                    true => out.push_str("<hidden>"),
                    false => out.push_str(&run),
                }
                run.clear();
                out.extend(c);
            }
        }
    }
    out
}

/// Symlink the repo's scraped figure portraits into a temp server's data_root so
/// the phone's `/api/figures/:id/image?size=…` requests resolve in the recorder
/// and e2e harness (#26). The server's `data_root` defaults to `./data` relative
/// to its CWD (the temp dir), but the ~474 scraped thumbnails live in the repo's
/// `data/images/`; without this link every portrait 404s and the phone shows
/// blank bezels. Best-effort, unix-only (the recorder is macOS; a real install
/// ships the images inside its own data_root).
fn link_repo_images(tmp_path: &std::path::Path, repo: &std::path::Path) {
    let repo_images = repo.join("data").join("images");
    if !repo_images.is_dir() {
        return;
    }
    let link = tmp_path.join("data").join("images");
    if link.exists() {
        return;
    }
    if let Some(parent) = link.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(&repo_images, &link);
}

/// A chromedriver of the caller's own, on a port it chose. Returns its base
/// URL and an owning guard that kills it, and its Chromes, on drop.
fn spawn_chromedriver() -> Result<(String, ChildGuard)> {
    spawn_chromedriver_at(&locate_chromedriver()?)
}

fn spawn_chromedriver_at(bin: &Path) -> Result<(String, ChildGuard)> {
    // It binds the port it chose on 127.0.0.1 and then on ::1, and exits if
    // the second is taken, so a start gets more than one try.
    let mut tries = 1;
    loop {
        match start_chromedriver(bin) {
            Err(e) if tries < 3 => {
                eprintln!("chromedriver start {tries} failed: {e:#}");
                tries += 1;
            }
            done => return done,
        }
    }
}

/// `--port=0`: chromedriver chooses and holds its own port, then prints it.
/// Given a taken one it exits, while a connect to that port still succeeds.
fn start_chromedriver(bin: &Path) -> Result<(String, ChildGuard)> {
    let mut cmd = Command::new(bin);
    // No `--silent`: it swallows the line with the port.
    cmd.arg("--port=0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // PLAN 10.3.6: spawn into our own process group so killing the
    // chromedriver guard takes down its forked Chromes too. Without
    // this a panicked test leaves dozens of `Google Chrome Helper`
    // processes orphaned (Chris flagged this 2026-05-02).
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let mut child = cmd.spawn().with_context(|| {
        format!(
            "spawn chromedriver from {} (install via `winget install --id=Chromium.ChromeDriver` \
             or grab a matching build from https://googlechromelabs.github.io/chrome-for-testing/)",
            bin.display()
        )
    })?;
    let (tx, rx) = mpsc::channel::<String>();
    spawn_reader(None, child.stdout.take().unwrap(), tx.clone());
    spawn_reader(None, child.stderr.take().unwrap(), tx);
    let guard = ChildGuard::new(child);

    let port = wait_for_driver_port(&rx, Duration::from_secs(10))?;
    Ok((format!("http://127.0.0.1:{port}"), guard))
}

/// Forward a child's lines to `tx`, echoing them under `tag` if it has one.
/// Reads to the end either way, so the child never blocks on a full pipe.
fn spawn_reader(
    tag: Option<&'static str>,
    stream: impl std::io::Read + Send + 'static,
    tx: mpsc::Sender<String>,
) {
    thread::spawn(move || {
        let reader = BufReader::new(stream);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(tag) = tag {
                eprintln!("[{tag}] {}", redact(&line));
            }
            let _ = tx.send(line);
        }
    });
}

/// What a started server said about where it is.
#[derive(Debug)]
struct Served {
    url: String,
    join_url: String,
}

/// The server's prefix on an error it can't serve after. It stays alive with
/// the error on its launcher, so nothing but this line says it has failed.
const FATAL: &str = "fatal server error: ";

fn wait_for_url(rx: &mpsc::Receiver<String>, timeout: Duration) -> Result<Served> {
    let mut join_url = String::new();
    wait_for_line(rx, timeout, "server", |line| {
        if let Some(idx) = line.find(FATAL) {
            return Some(Err(anyhow!("server failed to start: {}", &line[idx..])));
        }
        let word_after = |label: &str| {
            let tail = &line[line.find(label)? + label.len()..];
            tail.split_whitespace().next().map(str::to_string)
        };
        if let Some(url) = word_after("phone URL ") {
            join_url = url;
        }
        let url = word_after("serving on ")?;
        Some(Ok(Served {
            url,
            join_url: std::mem::take(&mut join_url),
        }))
    })
}

fn wait_for_driver_port(rx: &mpsc::Receiver<String>, timeout: Duration) -> Result<u16> {
    wait_for_line(rx, timeout, "chromedriver", |line| {
        let tail = line.split_once("was started successfully on port ")?.1;
        let port = tail.trim().trim_end_matches('.');
        Some(
            port.parse()
                .with_context(|| format!("chromedriver's port in {line:?}")),
        )
    })
}

/// Read a child's lines until `found` has an answer. A child that exits first
/// ends the wait at once, with its last lines in the error.
fn wait_for_line<T>(
    rx: &mpsc::Receiver<String>,
    timeout: Duration,
    who: &str,
    mut found: impl FnMut(&str) -> Option<Result<T>>,
) -> Result<T> {
    let deadline = Instant::now() + timeout;
    let mut last = VecDeque::new();
    loop {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => {
                if let Some(answer) = found(&line) {
                    return answer;
                }
                last.push_back(line);
                if last.len() > 20 {
                    last.pop_front();
                }
            }
            Err(e) => {
                let what = match e {
                    mpsc::RecvTimeoutError::Timeout => format!("wasn't ready within {timeout:?}"),
                    mpsc::RecvTimeoutError::Disconnected => "exited before it was ready".into(),
                };
                bail!(
                    "{who} {what}; it last said:\n{}",
                    redact(&Vec::from(last).join("\n"))
                );
            }
        }
    }
}

/// Asks the server to have the system pick its port, so the harness never
/// hands it one that something else holds.
const ANY_PORT: u16 = 0;

/// How long a restart keeps trying for its old port.
const REBIND_FOR: Duration = Duration::from_secs(10);

fn is_bind_failure(e: &anyhow::Error) -> bool {
    e.to_string().contains(&format!("{FATAL}bind "))
}

fn port_of(url: &str) -> Result<u16> {
    url.rsplit_once(':')
        .and_then(|(_, port)| port.parse().ok())
        .with_context(|| format!("no port in {url}"))
}

/// `env` with its `BIND_PORT` line set to `port`.
fn with_port(env: &str, port: u16) -> String {
    env.lines()
        .map(|line| match line.starts_with("BIND_PORT=") {
            true => format!("BIND_PORT={port}\n"),
            false => format!("{line}\n"),
        })
        .collect()
}

/// Resolution order for the chromedriver binary:
///   1. `$CHROMEDRIVER` env var (explicit override).
///   2. `chromedriver` on PATH.
///   3. The winget install location
///      (`%LOCALAPPDATA%/Microsoft/WinGet/Packages/Chromium.ChromeDriver_*/chromedriver-win64/chromedriver.exe`).
fn locate_chromedriver() -> Result<PathBuf> {
    if let Ok(s) = std::env::var("CHROMEDRIVER") {
        let p = PathBuf::from(s);
        if p.is_file() {
            return Ok(p);
        }
        bail!("CHROMEDRIVER points at {} which doesn't exist", p.display());
    }
    #[cfg(target_os = "macos")]
    if let Some(p) = pinned_chromedriver_for_installed_chrome() {
        return Ok(p);
    }
    if let Ok(p) = which::which("chromedriver") {
        return Ok(p);
    }
    // macOS: Homebrew installs to /opt/homebrew/bin (Apple Silicon) or
    // /usr/local/bin (Intel). Cargo tests don't always inherit a shell
    // PATH that includes brew, so check both directly before failing.
    #[cfg(target_os = "macos")]
    {
        for cand in [
            "/opt/homebrew/bin/chromedriver",
            "/usr/local/bin/chromedriver",
        ] {
            let pb = PathBuf::from(cand);
            if pb.is_file() {
                return Ok(pb);
            }
        }
    }
    // Windows: winget installs ChromeDriver under
    // %LOCALAPPDATA%\Microsoft\WinGet\Packages\Chromium.ChromeDriver_*
    // — walk that one dir-deep to find the versioned subfolder.
    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let winget_root = PathBuf::from(local).join("Microsoft/WinGet/Packages");
        if let Ok(entries) = std::fs::read_dir(&winget_root) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_s = name.to_string_lossy();
                if name_s.starts_with("Chromium.ChromeDriver_") {
                    let candidate = entry
                        .path()
                        .join("chromedriver-win64")
                        .join("chromedriver.exe");
                    if candidate.is_file() {
                        return Ok(candidate);
                    }
                }
            }
        }
    }
    Err(anyhow!(
        "chromedriver not found — set $CHROMEDRIVER, add it to PATH, or install \
         via `brew install --cask chromedriver` (macOS) / \
         `winget install --id=Chromium.ChromeDriver` (Windows)"
    ))
}

/// macOS: the chromedriver pinned beside the app's runtime data whose name
/// carries the installed Chrome's major version (`chromedriver-155` for
/// Chrome 155.x). `None` when Chrome isn't in /Applications or no pinned
/// driver matches, so the caller falls back to PATH / Homebrew. Chrome
/// updates itself and Homebrew's cask stopped following it (disabled
/// 2026-09-01), so a driver per major version is kept there by hand.
#[cfg(target_os = "macos")]
fn pinned_chromedriver_for_installed_chrome() -> Option<PathBuf> {
    let out = Command::new("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
        .arg("--version")
        .output()
        .ok()?;
    let major = chrome_major_version(&String::from_utf8_lossy(&out.stdout))?;
    let home = std::env::var_os("HOME")?;
    let p = PathBuf::from(home)
        .join("Library/Application Support/skylander-portal-controller")
        .join(format!("chromedriver-{major}"));
    p.is_file().then_some(p)
}

/// Major version out of `Google Chrome 155.0.8059.85` (the `--version` line).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn chrome_major_version(version_line: &str) -> Option<u32> {
    version_line
        .split_whitespace()
        .find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))?
        .split('.')
        .next()?
        .parse()
        .ok()
}

/// The mock server's pack: none, so the suite needs no figure dumps.
fn default_mock_pack() -> Option<PathBuf> {
    std::env::var_os("SKYLANDER_E2E_PACK_ROOT").map(PathBuf::from)
}

/// Resolve the firmware pack to feed a server that drives a real emulator. The phone SPA
/// renders one `.card` per indexed figure, so the e2e suite needs a
/// real pack — `tools/inventory` has no `.sky` files and the bundled
/// fixtures don't cover enough surface area.
///
/// Resolution order:
/// 1. `$SKYLANDER_PACK_ROOT` env var (explicit override).
/// 2. `<repo>/dev-data/firmware-pack/` — the standard contributor
///    layout. Mac users + Windows users with the dev-data sibling
///    directory both land here without configuration.
/// 3. The Windows HTPC default (`C:\Users\chris\workspace\Skylanders
///    Characters Pack for RPCS3`) — kept because Chris's HTPC has
///    the pack outside the repo tree, predates the dev-data
///    convention, and is documented in CLAUDE.md.
///
/// Errors with a hint about `SKYLANDER_PACK_ROOT` if none of the
/// candidates exist.
fn resolve_firmware_pack(repo: &Path) -> Result<PathBuf> {
    if let Ok(p) = std::env::var("SKYLANDER_PACK_ROOT") {
        let pb = PathBuf::from(&p);
        if !pb.is_dir() {
            bail!(
                "SKYLANDER_PACK_ROOT={} is not an existing directory",
                pb.display()
            );
        }
        return Ok(pb);
    }
    let dev_data = repo.join("dev-data").join("firmware-pack");
    if dev_data.is_dir() {
        return Ok(dev_data);
    }
    let chris_htpc =
        PathBuf::from(r"C:\Users\chris\workspace\Skylanders Characters Pack for RPCS3");
    if chris_htpc.is_dir() {
        return Ok(chris_htpc);
    }
    bail!(
        "no firmware pack found — tried {} and {}. Set SKYLANDER_PACK_ROOT to your local pack.",
        dev_data.display(),
        chris_htpc.display(),
    )
}

fn repo_root() -> Result<PathBuf> {
    // crates/e2e-tests/ → repo root.
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest
        .ancestors()
        .nth(2)
        .ok_or_else(|| anyhow!("couldn't locate repo root from {manifest:?}"))?;
    Ok(root.to_path_buf())
}

/// RAII guard for spawned subprocesses. On Drop (or explicit
/// `kill_now`), kills the whole process group, not just the immediate
/// child. The leverage matters for chromedriver: a panicked test
/// would leave the chromedriver-spawned headless Chromes orphaned
/// because they don't share chromedriver's parent (each `Phone::new`
/// creates a new Chrome via the WebDriver session). PLAN 10.3.6
/// process-hygiene note tracked this for ages — the fix is to spawn
/// chromedriver into its own process group (`Command::process_group(0)`)
/// and `kill -KILL -<pgid>` on cleanup.
///
/// Same treatment for the server child — `cargo run` forks a chain of
/// rustc + the eventual server binary; killing only `cargo` itself
/// can leave the server process running.
struct ChildGuard {
    child: Option<Child>,
    /// Process group id of the spawned child. On Unix the child is
    /// spawned with `process_group(0)`, which makes its PID the
    /// pgid. On Windows we don't track this — std::process doesn't
    /// expose process-group control, and the existing CI doesn't
    /// run e2e on Windows. None when not on Unix.
    #[cfg(unix)]
    pgid: Option<i32>,
}

impl ChildGuard {
    fn new(child: Child) -> Self {
        #[cfg(unix)]
        let pgid = Some(child.id() as i32);
        Self {
            child: Some(child),
            #[cfg(unix)]
            pgid,
        }
    }

    /// Kill the wrapped child + its entire process group immediately
    /// and detach. Used by `TestServer::kill_server` to simulate a
    /// server crash mid-test, and by Drop to ensure no Chrome /
    /// cargo-rustc / server zombies survive a panicked test.
    fn kill_now(&mut self) {
        if let Some(mut child) = self.child.take() {
            #[cfg(unix)]
            if let Some(pgid) = self.pgid.take() {
                // `kill -KILL -<pgid>` (negative = group). SIGKILL is
                // uncatchable so the whole group dies in one syscall;
                // ignore the kill subprocess's exit (errors here mean
                // "group already gone" — fine for cleanup).
                let _ = std::process::Command::new("kill")
                    .arg("-KILL")
                    .arg(format!("-{pgid}"))
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            // Belt-and-suspenders: kill the leader directly too, in
            // case the group-kill missed it (e.g. the leader had
            // already escaped the original group).
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        self.kill_now();
    }
}

// ---------------------------------------------------------------- Phone

/// How long [`Phone::new`] gives the SPA to mount after the page's load event.
/// `goto` returns before the WASM is compiled, and the e2e bundle is a 55 MB
/// debug build that a headless Chrome compiles from cold beside the other
/// phones: 1.6 to 4.4 s measured on an M3 Max, and 6.5 s once for a third
/// phone beside a cargo build (its Chrome session included). A booted app ends the wait at once, so the cap only
/// bounds a page that never mounts.
const APP_MOUNT_TIMEOUT: Duration = Duration::from_secs(30);

/// What the pairing cookie's name starts with; a tag of the install's key
/// follows.
pub const PAIRING_COOKIE: &str = "skylander_";

/// A fantoccini `Client` bound to the server URL.
pub struct Phone {
    pub client: Client,
}

impl Phone {
    /// Connect a new headless Chrome session via the given chromedriver URL,
    /// navigate to `server_url` and wait for the SPA to mount, so a caller's
    /// own deadlines time the app and not its boot.
    pub async fn new(server_url: &str, chromedriver_url: &str) -> Result<Self> {
        let mut args = vec![
            "--headless=new".to_string(),
            "--no-sandbox".to_string(),
            "--disable-gpu".to_string(),
            "--window-size=420,900".to_string(),
        ];
        args.extend(resolver_rules());
        let caps = serde_json::json!({"goog:chromeOptions": {"args": args}});
        let client = ClientBuilder::native()
            .capabilities(caps.as_object().unwrap().clone())
            .connect(chromedriver_url)
            .await
            .with_context(|| format!("connect to chromedriver at {chromedriver_url}"))?;
        client
            .goto(server_url)
            .await
            .map_err(|e| anyhow!("open the app: {}", redact(&e.to_string())))?;
        let phone = Self { client };
        phone
            .wait_for(Locator::Css(".app"), APP_MOUNT_TIMEOUT)
            .await
            .with_context(|| format!("the phone app didn't mount within {APP_MOUNT_TIMEOUT:?}"))?;
        Ok(phone)
    }

    /// Like [`Phone::new`] but a VISIBLE (non-headless) Chrome window pinned
    /// at a fixed screen position + size, keeping the normal tab strip /
    /// omnibox. Legacy fallback with no current callers: the play-through
    /// recorder that motivated it (PLAN 15.11) moved to
    /// [`Phone::new_headed_app`] (chromeless app mode, PLAN 15.14) — kept
    /// for flows where visible browser chrome is the point (e.g. debugging
    /// navigation by hand against a harness-managed server).
    pub async fn new_headed(
        server_url: &str,
        chromedriver_url: &str,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
    ) -> Result<Self> {
        let mut args = vec![
            "--no-sandbox".to_string(),
            "--disable-gpu".to_string(),
            format!("--window-position={x},{y}"),
            format!("--window-size={w},{h}"),
            "--disable-infobars".to_string(),
        ];
        args.extend(resolver_rules());
        let caps = serde_json::json!({"goog:chromeOptions": {"args": args}});
        let client = ClientBuilder::native()
            .capabilities(caps.as_object().unwrap().clone())
            .connect(chromedriver_url)
            .await
            .with_context(|| format!("connect to chromedriver at {chromedriver_url}"))?;
        client.goto(server_url).await?;
        Ok(Self { client })
    }

    /// Like [`Phone::new_headed`] but as a **chromeless app-mode window**
    /// (`--app=<url>`: no tab strip / omnibox) with the "controlled by
    /// automated test software" banner suppressed
    /// (`excludeSwitches: ["enable-automation"]`). For the play-through
    /// recorder's framing cleanup (PLAN 15.14) — the captured phone column
    /// must show only the SPA, not browser chrome.
    ///
    /// Chrome interprets `--window-position` / `--window-size` in **DIPs**,
    /// not physical pixels, so on a scaled display the window lands off the
    /// requested rect. Callers needing physical-pixel placement must correct
    /// via Win32 afterwards (the recorder does — `stage::place_window`);
    /// `x/y/w/h` here are only the initial hint.
    ///
    /// The `goto` after connect is idempotent (the app window already opened
    /// `server_url`) but binds the WebDriver session to the app window, and
    /// app-mode windows navigate normally afterwards — mid-run `goto` calls
    /// (e.g. the mock place-figure beat's reload) need no special handling.
    pub async fn new_headed_app(
        server_url: &str,
        chromedriver_url: &str,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
    ) -> Result<Self> {
        let mut args = vec![
            "--no-sandbox".to_string(),
            "--disable-gpu".to_string(),
            format!("--app={server_url}"),
            format!("--window-position={x},{y}"),
            format!("--window-size={w},{h}"),
        ];
        args.extend(resolver_rules());
        let caps = serde_json::json!({
            "goog:chromeOptions": {
                "args": args,
                "excludeSwitches": ["enable-automation"],
            }
        });
        let client = ClientBuilder::native()
            .capabilities(caps.as_object().unwrap().clone())
            .connect(chromedriver_url)
            .await
            .with_context(|| format!("connect to chromedriver at {chromedriver_url}"))?;
        client.goto(server_url).await?;
        Ok(Self { client })
    }

    pub async fn wait_for(
        &self,
        loc: Locator<'_>,
        timeout: Duration,
    ) -> Result<fantoccini::elements::Element> {
        let deadline = Instant::now() + timeout;
        loop {
            match self.client.find(loc).await {
                Ok(e) => return Ok(e),
                Err(_) if Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    pub async fn text_in(&self, loc: Locator<'_>) -> Result<String> {
        let el = self.client.find(loc).await?;
        Ok(el.text().await.unwrap_or_default())
    }

    /// This browser's pairing cookie, `name=value`, read over WebDriver (which
    /// may read an `HttpOnly` one). Never print it.
    pub async fn cookie(&self) -> Result<String> {
        let cookies = self.client.get_all_cookies().await?;
        let ours = cookies
            .iter()
            .find(|c| c.name().starts_with(PAIRING_COOKIE))
            .context("this browser holds no pairing cookie")?;
        Ok(format!("{}={}", ours.name(), ours.value()))
    }

    /// A client that calls the server as this phone: its cookie, so its seat
    /// and its unlocked profile.
    pub async fn http(&self) -> Result<reqwest::Client> {
        client_with(&self.cookie().await?)
    }

    pub async fn close(self) -> Result<()> {
        self.client.close().await?;
        Ok(())
    }

    /// Capture a full-viewport PNG of the current page and write it to
    /// `path`. Used by the docs-site screenshot tour
    /// (`tests/screenshot_tour.rs`) — fantoccini's `screenshot()`
    /// returns the PNG bytes already encoded, so we just write them
    /// out. Parent directory must exist.
    pub async fn screenshot(&self, path: impl AsRef<std::path::Path>) -> Result<()> {
        let bytes = self.client.screenshot().await?;
        std::fs::write(path.as_ref(), bytes)
            .with_context(|| format!("write screenshot to {}", path.as_ref().display()))?;
        Ok(())
    }

    /// Dispatch a synthetic `pointerdown` + `pointerup` at the centre of the
    /// first element matching `selector`, via JS. Some controls (the portal
    /// lid grabber) listen to PointerEvents rather than `click`, and a
    /// synthetic WebDriver click doesn't reach them. Used by the screenshot
    /// tour + the play-through recorder.
    pub async fn tap_pointer(&self, selector: &str) -> Result<()> {
        let js = format!(
            r#"
            const el = document.querySelector('{sel}');
            if (!el) return null;
            const r = el.getBoundingClientRect();
            const opts = {{
                pointerId: 1, isPrimary: true, bubbles: true,
                clientX: r.left + r.width / 2,
                clientY: r.top + r.height / 2,
            }};
            el.dispatchEvent(new PointerEvent('pointerdown', opts));
            el.dispatchEvent(new PointerEvent('pointerup',   opts));
            return true;
            "#,
            sel = selector,
        );
        let _ = self.client.execute(&js, vec![]).await?;
        Ok(())
    }

    /// Click the first element matching `selector` via JS (`el.click()`),
    /// bypassing WebDriver's interactability check. Robust against controls
    /// caught mid-animation or transiently covered by a closing overlay, which
    /// fail a normal `click()` with "element not interactable" — common in a
    /// headed (non-headless) browser. Returns `false` if nothing matched.
    pub async fn js_click(&self, selector: &str) -> Result<bool> {
        let js = format!(
            "const el = document.querySelector('{sel}'); if (!el) {{ return false; }} el.click(); return true;",
            sel = selector,
        );
        Ok(self
            .client
            .execute(&js, vec![])
            .await?
            .as_bool()
            .unwrap_or(false))
    }
}

// ---------------------------------------------------------------- REST

/// Inject a sequence of MockOutcomes into the server's upcoming `load` calls.
pub async fn inject_load_outcomes(base: &str, outcomes: serde_json::Value) -> Result<()> {
    let resp = paired_client(base)
        .await?
        .post(format!("{base}/api/_test/inject_load"))
        .json(&serde_json::json!({ "outcomes": outcomes }))
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!(
            "inject_load returned {}: {}",
            resp.status(),
            resp.text().await?
        );
    }
    Ok(())
}

/// Simulate a game launch without touching RPCS3. Sets the server's current
/// game via the `test-hooks` backdoor; the phone flips out of the GamePicker.
pub async fn set_game(base: &str, current: Option<serde_json::Value>) -> Result<()> {
    let resp = paired_client(base)
        .await?
        .post(format!("{base}/api/_test/set_game"))
        .json(&serde_json::json!({ "current": current }))
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!(
            "set_game returned {}: {}",
            resp.status(),
            resp.text().await?
        );
    }
    Ok(())
}

/// Drop every phone's socket and refuse new ones (`up: false`), or let them
/// back in: what changes in between reaches a phone only if the server tells
/// it again.
pub async fn set_phone_link(base: &str, up: bool) -> Result<()> {
    post_test_hook(base, "phone_link", serde_json::json!({ "up": up })).await
}

/// What the crash supervisor leaves and broadcasts, without an emulator: a
/// `game_crashed` or `game_recovering` event, or `None` once it's over.
pub async fn set_game_trouble(base: &str, trouble: Option<serde_json::Value>) -> Result<()> {
    post_test_hook(
        base,
        "game_trouble",
        serde_json::json!({ "trouble": trouble }),
    )
    .await
}

/// Which surface the TV is told to draw: `main` (the QR or LOADING), `in_game`,
/// `crashed`, `farewell` or `server_error`.
pub async fn launcher_screen(base: &str) -> Result<String> {
    let url = format!("{base}/api/_test/screen");
    let resp = paired_client(base).await?.get(url).send().await?;
    Ok(resp.error_for_status()?.text().await?)
}

/// Holds the mock's boots (`hold`), or lets them through, failing them with
/// `fail`.
pub async fn set_boot_gate(base: &str, hold: bool, fail: bool) -> Result<()> {
    post_test_hook(
        base,
        "boot_gate",
        serde_json::json!({ "hold": hold, "fail": fail }),
    )
    .await
}

/// How many boots have reached the gate.
pub async fn boots(base: &str) -> Result<u64> {
    let url = format!("{base}/api/_test/boot_gate");
    let resp = paired_client(base).await?.get(url).send().await?;
    let body: serde_json::Value = resp.error_for_status()?.json().await?;
    body["boots"].as_u64().context("no boot count")
}

async fn post_test_hook(base: &str, hook: &str, body: serde_json::Value) -> Result<()> {
    let resp = paired_client(base)
        .await?
        .post(format!("{base}/api/_test/{hook}"))
        .json(&body)
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!("{hook} returned {}: {}", resp.status(), resp.text().await?);
    }
    Ok(())
}

/// Inject a profile via the test-hook. Returns the new profile id.
pub async fn inject_profile(base: &str, name: &str, pin: &str, color: &str) -> Result<String> {
    let resp = paired_client(base)
        .await?
        .post(format!("{base}/api/_test/inject_profile"))
        .json(&serde_json::json!({
            "name": name,
            "pin": pin,
            "color": color,
        }))
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!(
            "inject_profile returned {}: {}",
            resp.status(),
            resp.text().await?
        );
    }
    let body: serde_json::Value = resp.json().await?;
    Ok(body
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("inject_profile: no id in response"))?
        .to_string())
}

/// Flip the server session into the given profile (bypasses PIN entry).
/// When there's only one session (the typical single-phone test), this
/// seeds `pending_unlock` and also updates the most recent existing
/// session. For 2-phone tests, call this between `Phone::new`s to target
/// each phone in sequence.
pub async fn unlock_session(base: &str, profile_id: &str) -> Result<()> {
    let resp = paired_client(base)
        .await?
        .post(format!("{base}/api/_test/unlock_session"))
        .json(&serde_json::json!({ "profile_id": profile_id }))
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!(
            "unlock_session returned {}: {}",
            resp.status(),
            resp.text().await?
        );
    }
    Ok(())
}

/// Clear the server's 1-minute forced-eviction cooldown so
/// `third_connection_evicts_oldest`-style tests can back-to-back evict
/// without sleeping. Behind `test-hooks` on the server.
pub async fn clear_eviction_cooldown(base: &str) -> Result<()> {
    let resp = paired_client(base)
        .await?
        .post(format!("{base}/api/_test/clear_eviction_cooldown"))
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!(
            "clear_eviction_cooldown returned {}: {}",
            resp.status(),
            resp.text().await?
        );
    }
    Ok(())
}

/// Trigger the launcher's graceful shutdown — flips the eframe surface into the
/// Farewell screen (GOODBYE badge → ~3s countdown → window close). Posts
/// `/api/shutdown` as the harness's own client. Used by the Tour's `farewell` closer beat to
/// guarantee the Farewell surface renders regardless of the captured phone's
/// state (it can't always sign post-takeover). The real phone path is the
/// kebab's HOLD TO SHUT DOWN, exercised separately in-beat for the visual.
pub async fn post_shutdown(base: &str) -> Result<()> {
    let resp = paired_client(base)
        .await?
        .post(format!("{base}/api/shutdown"))
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!(
            "post_shutdown returned {}: {}",
            resp.status(),
            resp.text().await?
        );
    }
    Ok(())
}

/// Bind a specific session to a profile. Used by 2-phone tests that need to
/// give each phone its own independent unlock — the lighter-touch
/// `unlock_session` helper seeds `pending_unlock` which only affects the
/// next-registered session, so for phones already connected you need this
/// one. Caller supplies the session id from the phone's DOM
/// (`Phone::session_id()`).
pub async fn set_session_profile(base: &str, session_id: u64, profile_id: &str) -> Result<()> {
    let resp = paired_client(base)
        .await?
        .post(format!("{base}/api/_test/set_session_profile"))
        .json(&serde_json::json!({
            "session_id": session_id,
            "profile_id": profile_id,
        }))
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!(
            "set_session_profile returned {}: {}",
            resp.status(),
            resp.text().await?
        );
    }
    Ok(())
}

/// Inject a default "Player 1" profile and unlock the session under it. The
/// existing game-picker/portal regression scenarios use this in setup now
/// that the profile-picker is the first screen.
pub async fn unlock_default_profile(base: &str) -> Result<String> {
    // Idempotent: reuse an existing Player 1 if the test already created one
    // (e.g. this is a second call after `location.reload()`). Creating a
    // fresh profile every call breaks the resume-prompt flow because the
    // saved layout is keyed on the *old* profile id.
    let existing: Vec<serde_json::Value> = paired_client(base)
        .await?
        .get(format!("{base}/api/profiles"))
        .send()
        .await?
        .json()
        .await?;
    let id = match existing
        .iter()
        .find(|p| p.get("display_name").and_then(|v| v.as_str()) == Some("Player 1"))
        .and_then(|p| p.get("id").and_then(|v| v.as_str()))
        .map(String::from)
    {
        Some(id) => id,
        None => inject_profile(base, "Player 1", "1234", "#39d39f").await?,
    };
    unlock_session(base, &id).await?;
    Ok(id)
}

/// Fire a synthetic Kaos taunt on the screenshot-tour test-hook so
/// the kaos_swap overlay renders without waiting on the real 20-min
/// warmup timer. Hook lives behind `test-hooks` on the server.
pub async fn fire_kaos_taunt(
    base: &str,
    profile_id: &str,
    slot: u8,
    old_figure_id: &str,
    new_figure_id: &str,
    taunt: &str,
) -> Result<()> {
    let resp = paired_client(base)
        .await?
        .post(format!("{base}/api/_test/fire_kaos_taunt"))
        .json(&serde_json::json!({
            "profile_id": profile_id,
            "slot": slot,
            "old_figure_id": old_figure_id,
            "new_figure_id": new_figure_id,
            "taunt": taunt,
        }))
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!(
            "fire_kaos_taunt returned {}: {}",
            resp.status(),
            resp.text().await?
        );
    }
    Ok(())
}

/// Fire a REAL Kaos swap on demand (PLAN A.3 demo beat) — POSTs to the
/// server's `fire_kaos_swap` test hook, which runs the genuine
/// `select_swap` + `execute_kaos_swap` path: a real ClearSlot -> LoadFigure
/// on the portal (the placed figure visibly changes, in-game too) plus the
/// overlay/taunt broadcast. Unlike `fire_kaos_taunt` (overlay only), this
/// actually swaps the figure. A 200 with body "no eligible swap" means the
/// portal had nothing swappable — the caller can treat that as non-fatal.
pub async fn fire_kaos_swap(base: &str, profile_id: &str) -> Result<()> {
    let resp = paired_client(base)
        .await?
        .post(format!("{base}/api/_test/fire_kaos_swap"))
        .json(&serde_json::json!({ "profile_id": profile_id }))
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!(
            "fire_kaos_swap returned {}: {}",
            resp.status(),
            resp.text().await?
        );
    }
    Ok(())
}

/// Fire a synthetic TakenOver event for the targeted session, so the
/// Kaos takeover overlay can be screenshotted without running the
/// FIFO eviction path with a 3rd phone. `cooldown_remaining_secs = 0`
/// captures the enabled-button variant.
pub async fn fire_takeover(
    base: &str,
    session_id: u64,
    by_kaos: &str,
    cooldown_remaining_secs: u32,
) -> Result<()> {
    let resp = paired_client(base)
        .await?
        .post(format!("{base}/api/_test/fire_takeover"))
        .json(&serde_json::json!({
            "session_id": session_id,
            "by_kaos": by_kaos,
            "cooldown_remaining_secs": cooldown_remaining_secs,
        }))
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!(
            "fire_takeover returned {}: {}",
            resp.status(),
            resp.text().await?
        );
    }
    Ok(())
}

/// Convenience for the common "launch Giants" setup.
pub async fn launch_giants(base: &str) -> Result<()> {
    set_game(
        base,
        Some(serde_json::json!({
            "serial": "BLUS30968",
            "display_name": "Skylanders: Giants",
        })),
    )
    .await
}

impl Phone {
    /// Wait for the portal grid to appear (post-GamePicker). Phase 4
    /// renamed `.portal` to `.portal-p4` (PLAN 10.3.6); the old
    /// selector still appears in stale tests and gets fixed file-
    /// by-file.
    pub async fn wait_for_portal(&self, timeout: Duration) -> Result<()> {
        self.wait_for(Locator::Css(".portal-p4"), timeout).await?;
        Ok(())
    }

    /// Text inside a specific slot's name label (1-indexed).
    /// Resolves the slot by its rendered `.p4-slot-index` value rather
    /// than DOM position — PLAY_TEST PLAN 8.3 hides empty slots from
    /// the DOM (`<Show when=!is_empty>`), so a positional `:nth-of-type`
    /// would land on the wrong slot any time the lower-numbered ones
    /// were unoccupied. Reads via `innerText` so `-webkit-text-stroke`
    /// titles surface their text (WebDriver `getElementText` returns
    /// "" for those). Returns `Err` if no slot with that index is
    /// currently visible — the slot is empty (and therefore not in the
    /// DOM), or the portal hasn't rendered yet.
    pub async fn slot_text(&self, slot: u8) -> Result<String> {
        let script = format!(
            r#"
            const target = {slot};
            const slots = document.querySelectorAll('.portal-p4 .p4-slot');
            for (const s of slots) {{
              const idx = s.querySelector('.p4-slot-index');
              if (idx && Number(idx.textContent.trim()) === target) {{
                const label = s.querySelector('.p4-slot-label');
                return label ? label.innerText : '';
              }}
            }}
            return null;
            "#
        );
        let val = self.client.execute(&script, vec![]).await?;
        val.as_str()
            .map(str::to_string)
            .ok_or_else(|| anyhow!("no slot {slot} visible in the portal"))
    }

    /// Sign in as the only profile on the picker, by tapping its card and
    /// then its PIN.
    pub async fn sign_in(&self, pin: &str) -> Result<()> {
        let card = self
            .wait_for(
                Locator::Css(".profile-card:not(.add)"),
                Duration::from_secs(15),
            )
            .await?;
        card.click().await?;
        self.wait_for(Locator::Css(".pin-keypad-heraldic"), Duration::from_secs(5))
            .await?;
        // The pad submits by itself on the fourth digit.
        for d in pin.chars() {
            let key =
                format!("//button[contains(@class,'pin-hkey') and normalize-space(text())='{d}']");
            self.client
                .find(Locator::XPath(&key))
                .await?
                .click()
                .await?;
        }
        Ok(())
    }

    /// Tap the Nth slot (1-indexed).
    pub async fn tap_slot(&self, slot: u8) -> Result<()> {
        let slots = self
            .client
            .find_all(Locator::Css(".portal-p4 .p4-slot"))
            .await?;
        let idx = (slot as usize).saturating_sub(1);
        let el = slots
            .get(idx)
            .ok_or_else(|| anyhow!("no slot {slot} to tap"))?;
        el.clone().click().await?;
        Ok(())
    }

    /// Tap the first figure card whose visible name matches.
    /// Note: clicking a card now opens the [`FigureDetail`] panel
    /// (Phase-4 changed the placement model from one-tap-to-place
    /// to two-tap detail + confirm). For end-to-end "place this
    /// figure into a slot" use [`Phone::place_figure_named`].
    pub async fn tap_figure_named(&self, name: &str) -> Result<()> {
        let cards = self.client.find_all(Locator::Css(".fig-card-p4")).await?;
        for card in cards {
            let label = card
                .find(Locator::Css(".fig-name-p4"))
                .await?
                .text()
                .await
                .unwrap_or_default();
            if label == name {
                card.click().await?;
                return Ok(());
            }
        }
        Err(anyhow!("no card named {name:?}"))
    }

    /// End-to-end placement helper: tap the named card → wait for the
    /// FigureDetail panel → click the primary "place" button. Mirrors
    /// the single-user gesture of "I want this figure on the portal."
    /// PLAY_TEST PLAN 8.3 + the toy-box-lid UX moved placement off the
    /// portal-tap interaction; this helper hides the two-step dance
    /// from each test.
    pub async fn place_figure_named(&self, name: &str) -> Result<()> {
        self.tap_figure_named(name).await?;
        let place = self
            .wait_for(Locator::Css(".detail-btn-primary"), Duration::from_secs(5))
            .await?;
        place.click().await?;
        Ok(())
    }

    /// Place the first figure card the browser shows.
    /// Useful for tests that don't care which figure goes onto the
    /// portal, only that *something* gets placed (back-pressure
    /// regressions, ws-reconnect-state-survives, etc.). Same two-step
    /// shape as `place_figure_named`.
    pub async fn place_first_figure(&self) -> Result<()> {
        let card = self.client.find(Locator::Css(".fig-card-p4")).await?;
        card.click().await?;
        let place = self
            .wait_for(Locator::Css(".detail-btn-primary"), Duration::from_secs(5))
            .await?;
        place.click().await?;
        Ok(())
    }

    /// Click the remove button on a portal slot (tap the loaded slot
    /// to arm it, then tap the remove action that appears). Caller
    /// supplies the slot index; if the slot isn't currently visible
    /// (empty, hence not in the DOM per PLAY_TEST PLAN 8.3) returns
    /// `Err`.
    pub async fn remove_slot(&self, slot: u8) -> Result<()> {
        // Find the .p4-slot whose .p4-slot-index reads `slot`.
        let script = format!(
            r#"
            const target = {slot};
            const slots = document.querySelectorAll('.portal-p4 .p4-slot');
            for (const s of slots) {{
              const idx = s.querySelector('.p4-slot-index');
              if (idx && Number(idx.textContent.trim()) === target) {{
                s.click();
                return true;
              }}
            }}
            return false;
            "#
        );
        let armed = self.client.execute(&script, vec![]).await?;
        if !armed.as_bool().unwrap_or(false) {
            return Err(anyhow!("slot {slot} not visible — already empty?"));
        }
        // Wait for the remove action to surface inside that slot.
        let remove = self
            .wait_for(
                Locator::Css(".portal-p4 .p4-slot .p4-slot-action--remove"),
                Duration::from_secs(2),
            )
            .await?;
        remove.click().await?;
        Ok(())
    }

    /// Wait until slot `n` no longer appears in the portal — i.e. it
    /// went empty (`<Show when=!is_empty>` removes it from the DOM).
    /// Mirror of [`Phone::slot_text`]'s find-by-index logic.
    pub async fn wait_for_slot_empty(&self, slot: u8, timeout: Duration) -> Result<()> {
        let deadline = std::time::Instant::now() + timeout;
        while std::time::Instant::now() < deadline {
            if self.slot_text(slot).await.is_err() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Err(anyhow!(
            "slot {slot} still visible after {timeout:?} — expected to vanish"
        ))
    }

    /// Tap the toy-box lid grabber so the lid opens (Closed → Compact).
    /// Idempotent: if the lid is already open (no `.closed` modifier
    /// on `.lid-open-p4`), no-op. Required before [`Phone::open_search`]
    /// since the search toggle button is part of the lid header.
    /// Waits up to 2 s for the grabber to appear — the Browser screen
    /// briefly remounts during navigation transitions (place → portal,
    /// remove → empty), and a too-eager find races the re-render.
    pub async fn open_toy_box_lid(&self) -> Result<()> {
        // `apply_tap` cycles Closed → Compact → Expanded → Closed; we
        // only want to advance from Closed → Compact, so check first.
        let already_open = self
            .client
            .find(Locator::Css(".lid-open-p4:not(.closed)"))
            .await
            .is_ok();
        if already_open {
            return Ok(());
        }
        let grabber = self
            .wait_for(Locator::Css(".lid-grabber-p4"), Duration::from_secs(2))
            .await?;
        grabber.click().await?;
        Ok(())
    }

    /// Tap the lid grabber until the toy box is CLOSED — the portal grid then
    /// owns the viewport. Inverse of [`Phone::open_toy_box_lid`], and the only
    /// place-independent way to REVEAL the portal: otherwise the lid only
    /// closes on a successful place's `on_placed` (browser.rs), which a remove /
    /// ownership beat can't rely on. `apply_tap` cycles Closed → Compact →
    /// Expanded → Closed, so the close takes one tap from Expanded and two from
    /// Compact — loop + recheck rather than assume the entry state. Idempotent:
    /// already-closed is a no-op.
    pub async fn close_toy_box_lid(&self) -> Result<()> {
        for _ in 0..4 {
            if self
                .client
                .find(Locator::Css(".lid-open-p4.closed"))
                .await
                .is_ok()
            {
                return Ok(());
            }
            if let Ok(grabber) = self
                .wait_for(Locator::Css(".lid-grabber-p4"), Duration::from_secs(2))
                .await
            {
                grabber.click().await.ok();
            }
            tokio::time::sleep(Duration::from_millis(350)).await;
        }
        if self
            .client
            .find(Locator::Css(".lid-open-p4.closed"))
            .await
            .is_ok()
        {
            Ok(())
        } else {
            bail!("toy-box lid never reached the closed state after 4 grabber taps")
        }
    }

    /// Surface the search input so [`Phone::search`] can type into it.
    /// Two-step: open the lid (if not already open), then click
    /// `.search-toggle-p4` if `.search-input-p4` isn't already
    /// rendered. Idempotent.
    pub async fn open_search(&self) -> Result<()> {
        self.open_toy_box_lid().await?;
        // search-input-p4 lives inside `.search-expanded-p4`, which is
        // gated by `box_state == Expanded`. If the input is already
        // there we're done; otherwise toggle.
        if self
            .client
            .find(Locator::Css(".search-input-p4"))
            .await
            .is_ok()
        {
            return Ok(());
        }
        let toggle = self.client.find(Locator::Css(".search-toggle-p4")).await?;
        toggle.click().await?;
        // Wait for the input to actually mount.
        self.wait_for(Locator::Css(".search-input-p4"), Duration::from_secs(2))
            .await?;
        Ok(())
    }

    /// Filter the browser by typing into the search box. Caller is
    /// responsible for ensuring the search input is visible — call
    /// [`Phone::open_search`] first if you've just landed on the
    /// portal screen (lid starts Closed).
    pub async fn search(&self, q: &str) -> Result<()> {
        let input = self.client.find(Locator::Css(".search-input-p4")).await?;
        input.send_keys(q).await?;
        Ok(())
    }

    /// Read `element.innerText` for the first match of `selector`.
    /// Bypasses WebDriver's `getElementText`, which returns "" for
    /// elements styled with `-webkit-text-stroke` (the gold-stroked
    /// `<DisplayHeading>` titles all over the SPA hit this). Returns
    /// `None` if no element matches. PLAN 10.3.6.
    pub async fn inner_text(&self, selector: &str) -> Result<Option<String>> {
        let script = format!(
            "var el = document.querySelector({}); return el ? el.innerText : null;",
            serde_json::to_string(selector)?,
        );
        let val = self.client.execute(&script, vec![]).await?;
        Ok(val.as_str().map(str::to_string))
    }

    /// Count currently-rendered toasts.
    pub async fn toast_count(&self) -> Result<usize> {
        // `.toast` elements can briefly appear in the DOM with empty text
        // during Leptos's `<For>` transitions (the retain() on timeout vs.
        // the next render). Filter those out so tests measure only user-
        // visible toasts.
        let mut n = 0;
        for t in self.client.find_all(Locator::Css(".toast")).await? {
            if !t.text().await.unwrap_or_default().is_empty() {
                n += 1;
            }
        }
        Ok(n)
    }

    pub async fn last_toast_text(&self) -> Result<Option<String>> {
        let toasts = self.client.find_all(Locator::Css(".toast")).await?;
        Ok(match toasts.last() {
            Some(t) => Some(t.text().await.unwrap_or_default()),
            None => None,
        })
    }

    /// Poll until `predicate` returns true or timeout expires.
    /// Read the session id the server assigned this phone. Populated by the
    /// phone's `ws.rs` on receipt of `Event::Welcome`, exposed in the DOM as
    /// `<body data-session-id="..">`. Returns `None` until the WS handshake
    /// completes — callers typically `wait_until` it's non-None before
    /// using it.
    pub async fn session_id(&self) -> Result<Option<u64>> {
        let body = self.client.find(Locator::Css("body")).await?;
        let attr = body.attr("data-session-id").await?.unwrap_or_default();
        Ok(attr.parse::<u64>().ok())
    }

    pub async fn wait_until<F, Fut>(&self, timeout: Duration, mut predicate: F) -> Result<()>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = bool>,
    {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if predicate().await {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Err(anyhow!("wait_until timed out after {timeout:?}"))
    }
}

#[cfg(test)]
mod chrome_version_tests {
    use super::chrome_major_version;

    #[test]
    fn reads_the_major_from_chromes_version_line() {
        assert_eq!(
            chrome_major_version("Google Chrome 155.0.8059.85 \n"),
            Some(155)
        );
        assert_eq!(
            chrome_major_version("Google Chrome for Testing 147.0.7727.138"),
            Some(147)
        );
        assert_eq!(chrome_major_version(""), None);
        assert_eq!(chrome_major_version("Google Chrome"), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A child that printed `lines` and, with `exited`, closed its pipes.
    fn child(
        lines: &[&str],
        exited: bool,
    ) -> (mpsc::Receiver<String>, Option<mpsc::Sender<String>>) {
        let (tx, rx) = mpsc::channel();
        for line in lines {
            tx.send(line.to_string()).unwrap();
        }
        (rx, (!exited).then_some(tx))
    }

    /// Long enough that a wait which runs to it is plainly not "at once".
    const CAP: Duration = Duration::from_secs(5);

    #[test]
    fn the_server_says_where_it_is() {
        let (rx, _open) = child(
            &[
                "INFO phone URL http://mac.local:5123/?k=ab",
                "INFO serving on http://192.168.1.2:5123",
            ],
            false,
        );
        let served = wait_for_url(&rx, CAP).unwrap();
        assert_eq!(served.url, "http://192.168.1.2:5123");
        assert_eq!(served.join_url, "http://mac.local:5123/?k=ab");
    }

    #[test]
    fn the_join_name_is_answered_with_where_the_server_serves() {
        let base = "http://192.168.1.2:5123";
        let found = lan_name(base, "http://mac.local:5123/?k=ab").expect("a .local name");
        assert_eq!(found.0, "mac.local");
        assert_eq!(found.1, "192.168.1.2:5123".parse().unwrap());
        // The raw-address form of the join URL needs no answer.
        assert_eq!(lan_name(base, "http://192.168.1.2:5123/?k=ab"), None);
    }

    #[test]
    fn a_server_that_cannot_start_ends_the_wait_at_its_own_line() {
        // Still running, as the real one is: its launcher shows the error.
        let (rx, _open) = child(
            &["ERROR fatal server error: bind 192.168.1.2:5123: Address already in use"],
            false,
        );
        let start = Instant::now();
        let e = wait_for_url(&rx, CAP).unwrap_err();
        assert!(start.elapsed() < CAP, "waited {:?}", start.elapsed());
        assert!(e.to_string().contains("bind 192.168.1.2:5123"), "{e}");
        assert!(is_bind_failure(&e), "{e}");
    }

    #[test]
    fn another_fatal_error_is_not_a_taken_port() {
        let (rx, _open) = child(&["ERROR fatal server error: open profile store: no"], false);
        assert!(!is_bind_failure(&wait_for_url(&rx, CAP).unwrap_err()));
    }

    #[test]
    fn a_child_that_exits_is_reported_with_what_it_last_said() {
        let (rx, _open) = child(&["Error: load config"], true);
        let e = wait_for_url(&rx, CAP).unwrap_err().to_string();
        assert!(e.contains("exited") && e.contains("load config"), "{e}");
    }

    #[test]
    fn chromedriver_says_which_port_it_took() {
        let (rx, _open) = child(
            &[
                "Starting ChromeDriver 160.0 on port 0",
                "ChromeDriver was started successfully on port 63104.",
            ],
            false,
        );
        assert_eq!(wait_for_driver_port(&rx, CAP).unwrap(), 63104);
    }

    /// A stand-in driver that fails its first start the way the real one
    /// does when `::1` has its port, and reports a port on the second.
    #[cfg(unix)]
    #[test]
    fn chromedriver_chooses_its_port_and_gets_another_try() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("chromedriver");
        std::fs::write(
            &bin,
            "#!/bin/sh\n\
             [ \"$*\" = --port=0 ] || { echo \"asked for $*\"; exit 2; }\n\
             if [ ! -e \"$0.tried\" ]; then\n\
             : > \"$0.tried\"; echo 'IPv6 port not available. Exiting...'; exit 1\n\
             fi\n\
             echo 'ChromeDriver was started successfully on port 4321.'\n\
             exec sleep 30\n",
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let (url, _running) = spawn_chromedriver_at(&bin).unwrap();
        assert_eq!(url, "http://127.0.0.1:4321");
    }

    #[test]
    fn a_code_is_not_echoed() {
        let key = "0123456789abcdefABCDEF".repeat(3);
        let key = &key[..64];
        let line = format!("phone URL http://pc.local:1/?k={key} ok");
        assert_eq!(redact(&line), "phone URL http://pc.local:1/?k=<hidden> ok");
        assert_eq!(redact(&format!("x={key}")), "x=<hidden>");
        let short = &key[..63];
        assert_eq!(redact(short), short);
    }

    #[test]
    fn a_restart_asks_for_the_port_it_had() {
        let env = "A=1\nBIND_PORT=0\nB=2\n";
        assert_eq!(with_port(env, 5123), "A=1\nBIND_PORT=5123\nB=2\n");
        assert_eq!(port_of("http://192.168.1.2:5123").unwrap(), 5123);
    }
}
