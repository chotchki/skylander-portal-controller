//! A launcher that dies doesn't leave its emulator running (openspec AX.121).
//!
//! Each test starts a hidden launcher on the real-emulator driver with a shell
//! script for an emulator, launches a game, ends the launcher one way and looks
//! for the script. No RPCS3 runs here, and nothing is signalled that the test
//! didn't start.
//!
//! No run here leaves a macOS crash report (openspec AX.146): the launcher is
//! told to end with `_exit` wherever a signal would dump core, and the stand-ins
//! leave on SIGQUIT instead of dumping.
//!
//! What stands in for what: `exit` and `quit` are `exit()` from inside the
//! event loop and AppKit's own `terminate:`, which is what Cmd-Q and a
//! logout's quit call. Neither gesture is performed.

#![cfg(target_os = "macos")]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use skylander_e2e_tests::{TestServer, paired_client};

/// Writes its own pid and a child's beside itself, then waits on the child. The
/// child takes SIGINT and SIGQUIT again, which bash has a background job ignore.
/// Both leave on SIGQUIT by exiting, where its default files a crash report,
/// and each says so in a `.quit` file first.
/// The child writes its own pid once its handlers are in, so a signal sent
/// after the pid is read finds them.
const HOLDS: &str = r#"trap 'echo > "$0.pid.quit"; exit 131' QUIT
perl -e '$SIG{INT} = "DEFAULT"; $SIG{QUIT} = sub { open Q, ">", "$ARGV[0].quit"; exit 131 }; open F, ">", $ARGV[0]; print F "$$\n"; close F; sleep 300' "$0.child" &
echo $$ > "$0.pid"
wait
"#;
/// [`HOLDS`], ignoring the signals a launcher passes on.
const DEAF: &str = r#"trap '' INT TERM HUP QUIT
sleep 300 & echo $! > "$0.child"
echo $$ > "$0.pid"
wait
"#;

/// A launcher with a game up on a stand-in emulator.
struct Rig {
    server: TestServer,
    launcher: i32,
    leader: i32,
    child: i32,
    /// The stand-in, beside which it writes its files.
    exe: PathBuf,
    _tmp: tempfile::TempDir,
}

impl Drop for Rig {
    /// Whatever a failed test left of its own stand-in.
    fn drop(&mut self) {
        for pid in [self.leader, self.child] {
            if alive(pid) {
                signal("KILL", pid);
            }
        }
    }
}

/// Running: a zombie has ended, and whoever started it hasn't looked yet.
fn alive(pid: i32) -> bool {
    Command::new("/bin/ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .is_ok_and(|o| o.status.success() && !o.stdout.trim_ascii().starts_with(b"Z"))
}

fn signal(name: &str, pid: i32) {
    let _ = Command::new("/bin/kill")
        .args([&format!("-{name}"), &pid.to_string()])
        .stderr(Stdio::null())
        .status();
}

/// Whether `pid` goes within `within`.
fn goes(pid: i32, within: Duration) -> bool {
    let deadline = Instant::now() + within;
    while alive(pid) {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

fn written(file: &Path) -> i32 {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(text) = std::fs::read_to_string(file)
            && text.ends_with('\n')
        {
            return text.trim().parse().unwrap();
        }
        assert!(Instant::now() < deadline, "no {}", file.display());
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Answers `STATE` as a game that renders, and refuses the rest.
fn answer_state(socket: &Path) {
    let listener = UnixListener::bind(socket).expect("bind the fake emulator socket");
    std::thread::spawn(move || {
        let mut frames = 0u64;
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            let mut reader = BufReader::new(&stream);
            while matches!(reader.read_line(&mut line), Ok(n) if n > 0) {
                frames += 1;
                let reply = if line.trim() == "STATE" {
                    format!("OK status=running frames={frames} progr=1/1 seg=0/0\n")
                } else {
                    "ERR not in this stand-in\n".to_string()
                };
                if (&stream).write_all(reply.as_bytes()).is_err() {
                    break;
                }
                line.clear();
            }
        }
    });
}

async fn rig(body: &str) -> Rig {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let rpcs3 = home.join("Library/Application Support/rpcs3");
    for file in ["sys/external/liblv2.sprx", "vsh/etc/version.txt"] {
        let path = rpcs3.join("dev_flash").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "release:04.9200:\n").unwrap();
    }
    let usrdir = rpcs3.join("game/PS3_GAME/USRDIR");
    std::fs::create_dir_all(&usrdir).unwrap();
    std::fs::write(usrdir.join("EBOOT.BIN"), "not a game").unwrap();
    std::fs::write(rpcs3.join("games.yml"), "BLUS30968: game\n").unwrap();
    let exe = tmp.path().join("rpcs3");
    // bash and not sh: macOS's sh execs another shell just after it starts.
    std::fs::write(&exe, format!("#!/bin/bash\n{body}")).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();

    let server = TestServer::spawn_with_stand_in(&exe, &home, &rpcs3).expect("spawn server");
    answer_state(&server.ipc_socket());
    let launcher = pid_of(&server).await;
    let reply = paired_client(&server.url)
        .await
        .expect("pair")
        .post(format!("{}/api/launch", server.url))
        .json(&serde_json::json!({ "serial": "BLUS30968" }))
        .send()
        .await
        .expect("launch");
    let status = reply.status();
    assert!(
        status.is_success(),
        "the launch: {status} {}",
        reply.text().await.unwrap_or_default()
    );
    let leader = written(&exe.with_extension("pid"));
    let child = written(&exe.with_extension("child"));
    assert!(alive(leader) && alive(child), "the stand-in isn't up");
    let rig = Rig {
        server,
        launcher,
        leader,
        child,
        exe,
        _tmp: tmp,
    };
    // After the launch, which is what installs the handler this goes over.
    rig.die(serde_json::json!({"how": "no_report"})).await;
    rig
}

async fn pid_of(server: &TestServer) -> i32 {
    let body: serde_json::Value = paired_client(&server.url)
        .await
        .expect("pair")
        .get(format!("{}/api/_test/die", server.url))
        .send()
        .await
        .expect("the launcher's pid")
        .json()
        .await
        .expect("the pid");
    body["pid"].as_i64().expect("a pid") as i32
}

impl Rig {
    async fn die(&self, body: serde_json::Value) {
        // The reply can be lost with the process.
        let _ = paired_client(&self.server.url)
            .await
            .expect("pair")
            .post(format!("{}/api/_test/die", self.server.url))
            .json(&body)
            .send()
            .await;
    }

    /// The launcher left by `_exit` where `signal` would have dumped core, so
    /// macOS filed nothing for it.
    fn launcher_exited_quietly(&mut self, case: &str, signal: i32) {
        let status = self.server.server_exit(Duration::from_secs(20));
        assert_eq!(
            status.and_then(|s| s.code()),
            Some(128 + signal),
            "{case}: {status:?}"
        );
    }

    /// The stand-in and its child left by their handlers: the signal's default
    /// would have ended them just as well, with a crash report for each.
    fn emulator_exited_quietly(&self, case: &str) {
        for who in ["pid.quit", "child.quit"] {
            let said = self.exe.with_extension(who).is_file();
            assert!(said, "{case}: no .{who}, so macOS filed a report for it");
        }
    }

    fn launcher_goes(&self, case: &str) {
        assert!(
            goes(self.launcher, Duration::from_secs(20)),
            "{case}: the launcher is still running"
        );
    }

    /// The stand-in and its child are gone, or soon are.
    fn emulator_is_gone(&self, case: &str) {
        let leader = goes(self.leader, Duration::from_secs(5));
        let child = goes(self.child, Duration::from_secs(5));
        println!("AX121 {case}: stand-in gone={leader} its child gone={child}");
        assert!(leader && child, "{case}: the emulator is left running");
    }

    /// The launcher is gone and the emulator isn't: the next start ends it.
    fn next_start_ends_it(&mut self, case: &str) {
        let left = alive(self.leader);
        println!("AX121 {case}: after the launcher, stand-in alive={left}");
        assert!(left, "{case}: nothing was left for the next start to end");
        self.server.restart_server().expect("the next start");
        self.emulator_is_gone(&format!("{case}, after the next start"));
    }
}

async fn dumps(case: &str, signal: i32, die: impl AsyncFnOnce(&Rig)) -> Rig {
    let mut rig = rig(HOLDS).await;
    die(&rig).await;
    rig.launcher_goes(case);
    rig.launcher_exited_quietly(case, signal);
    rig.emulator_is_gone(case);
    rig
}

async fn ends_by(case: &str, how: serde_json::Value) {
    let rig = rig(HOLDS).await;
    rig.die(how).await;
    rig.launcher_goes(case);
    rig.emulator_is_gone(case);
}

async fn ends_by_signal(name: &str) {
    let rig = rig(HOLDS).await;
    signal(name, rig.launcher);
    rig.launcher_goes(name);
    rig.emulator_is_gone(name);
}

macro_rules! dies {
    ($($test:ident => $body:expr;)*) => {$(
        #[tokio::test(flavor = "current_thread")]
        #[ignore = "spawns full server (cargo build)"]
        async fn $test() {
            $body.await;
        }
    )*};
}

dies! {
    the_window_closing_ends_the_emulator =>
        ends_by("close", serde_json::json!({"how": "close"}));
    a_panic_on_the_main_thread_ends_the_emulator =>
        dumps("panic on main", libc::SIGABRT, async |rig| {
            rig.die(serde_json::json!({"how": "panic_main"})).await
        });
    exit_from_inside_the_event_loop_ends_the_emulator =>
        ends_by("exit()", serde_json::json!({"how": "exit"}));
    quit_as_cmd_q_does_ends_the_emulator =>
        ends_by("terminate:", serde_json::json!({"how": "quit"}));
    a_window_closed_after_the_server_panicked_ends_the_emulator =>
        ends_by("server panic, close", serde_json::json!({"how": "panic_server", "then": "close"}));
    a_quit_after_the_server_panicked_ends_the_emulator =>
        ends_by("server panic, quit", serde_json::json!({"how": "panic_server", "then": "quit"}));
    sigint_ends_the_emulator => ends_by_signal("INT");
    sigterm_ends_the_emulator => ends_by_signal("TERM");
    sighup_ends_the_emulator => ends_by_signal("HUP");
    sigquit_ends_the_emulator => async {
        dumps("QUIT", libc::SIGQUIT, async |rig| signal("QUIT", rig.launcher))
            .await
            .emulator_exited_quietly("QUIT");
    };
}

/// Nothing in a killed process runs, so the next start does it.
#[tokio::test(flavor = "current_thread")]
#[ignore = "spawns full server (cargo build)"]
async fn the_next_start_ends_what_a_killed_launcher_left() {
    let mut rig = rig(HOLDS).await;
    signal("KILL", rig.launcher);
    rig.launcher_goes("SIGKILL");
    rig.next_start_ends_it("SIGKILL");
}

/// A start that gets no further than its config has ended the leftover: a
/// setup window can stay open for as long as someone leaves it.
#[tokio::test(flavor = "current_thread")]
#[ignore = "spawns full server (cargo build)"]
async fn a_start_whose_config_doesnt_load_ends_what_was_left() {
    let mut rig = rig(HOLDS).await;
    signal("KILL", rig.launcher);
    rig.launcher_goes("SIGKILL");
    assert!(alive(rig.leader), "nothing was left to end");
    let env_file = rig.server.dev_data_dir().with_file_name(".env.dev");
    let env = std::fs::read_to_string(&env_file).unwrap();
    let without: String = env
        .lines()
        .filter(|l| !l.starts_with("RPCS3_EXE="))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&env_file, without).unwrap();
    assert!(
        rig.server.restart_server().is_err(),
        "the config loaded without its emulator"
    );
    rig.emulator_is_gone("SIGKILL, after a start whose config doesn't load");
}

/// It isn't refused (its port is its own), and the emulator isn't its to end.
#[tokio::test(flavor = "current_thread")]
#[ignore = "spawns full server (cargo build)"]
async fn a_second_launcher_on_the_same_data_leaves_the_firsts_emulator() {
    let rig = rig(HOLDS).await;
    // Serving, so it has looked for leftovers already.
    let second = rig.server.second_launcher().expect("a second launcher");
    assert_ne!(second.url, rig.server.url);
    assert!(
        alive(rig.leader) && alive(rig.child),
        "the second launcher ended the first one's emulator"
    );
    // And the record is still there for whoever starts after the first dies.
    let records = rig.server.dev_data_dir().join("emulators");
    assert!(records.join(format!("{}.emulator", rig.leader)).is_file());
}

/// A signal is passed on once with no SIGKILL behind it.
#[tokio::test(flavor = "current_thread")]
#[ignore = "spawns full server (cargo build)"]
async fn the_next_start_ends_an_emulator_that_ignored_the_signal() {
    let mut rig = rig(DEAF).await;
    signal("TERM", rig.launcher);
    rig.launcher_goes("SIGTERM, deaf emulator");
    rig.next_start_ends_it("SIGTERM, deaf emulator");
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "spawns full server (cargo build)"]
async fn the_next_start_ends_what_an_aborted_launcher_left() {
    let mut rig = rig(HOLDS).await;
    rig.die(serde_json::json!({"how": "abort"})).await;
    rig.launcher_goes("abort()");
    rig.launcher_exited_quietly("abort()", libc::SIGABRT);
    rig.next_start_ends_it("abort()");
}
