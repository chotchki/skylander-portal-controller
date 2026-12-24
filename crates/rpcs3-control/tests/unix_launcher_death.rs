//! What is left of an emulator when the process holding it dies with nothing
//! dropped (openspec AX.121). A second copy of this test binary plays the
//! launcher and a shell script the emulator; no RPCS3 runs here.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use skylander_rpcs3_control::{LaunchSpec, RpcsProcess};

/// Writes its own pid and a child's beside itself, then waits on the child.
const HOLDS: &str = "sleep 300 & echo $! > \"$0.child\"\necho $$ > \"$0.pid\"\nwait\n";

const EXE: &str = "LAUNCHER_DEATH_TEST_EXE";
const END: &str = "LAUNCHER_DEATH_TEST_END";

fn stand_in(dir: &Path, name: &str) -> PathBuf {
    let exe = dir.join(name);
    // bash and not sh: macOS's sh execs another shell just after it starts.
    std::fs::write(&exe, format!("#!/bin/bash\n{HOLDS}")).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    exe
}

fn launch(exe: &Path) -> RpcsProcess {
    let sock = exe.with_extension("sock");
    RpcsProcess::launch_no_gui(exe, &exe.with_file_name("EBOOT.BIN"), &sock, None).unwrap()
}

fn records_of(exe: &Path) -> PathBuf {
    exe.with_file_name("records")
}

/// The number written to `<exe>.<kind>`, waiting for it a while.
fn written(exe: &Path, kind: &str) -> i32 {
    let file = exe.with_extension(kind);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(text) = std::fs::read_to_string(&file)
            && text.ends_with('\n')
        {
            return text.trim().parse().unwrap();
        }
        assert!(Instant::now() < deadline, "no {}", file.display());
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 sends nothing.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// Fails when `pid` is still there after 10 s, and doesn't leave it behind.
fn gone(pid: i32, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while alive(pid) {
        if Instant::now() > deadline {
            // SAFETY: a pid this test started.
            unsafe { libc::kill(pid, libc::SIGKILL) };
            panic!("{what} {pid} is still running");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Run by `exit()` before the launch's own hook was, so after it: a thread
/// still launching while the process goes.
extern "C" fn launch_late() {
    let Some(exe) = std::env::var_os(EXE) else {
        return;
    };
    let exe = PathBuf::from(exe).with_file_name("late");
    let process = launch(&exe);
    std::fs::write(exe.with_extension("late"), format!("{}\n", process.pid())).unwrap();
    std::mem::forget(process);
}

/// Not a test of its own: the launcher the tests below start.
#[test]
#[ignore = "run by the tests in this file"]
fn holds_an_emulator_and_dies() {
    let Some(exe) = std::env::var_os(EXE) else {
        return;
    };
    let exe = PathBuf::from(exe);
    let end = std::env::var(END).unwrap();
    if end == "exit_and_launch_late" {
        // SAFETY: atexit(3) takes a function that lives as long as the process.
        unsafe { libc::atexit(launch_late) };
    }
    let mut process = if end == "exit_holding_a_spec_launch" {
        RpcsProcess::launch_spec(&LaunchSpec {
            exe: exe.clone(),
            args: Vec::new(),
            ipc_path: exe.with_extension("sock"),
            env: Vec::new(),
        })
        .unwrap()
    } else {
        launch(&exe)
    };
    process.record_in(&records_of(&exe));
    written(&exe, "pid");
    written(&exe, "child");
    std::fs::write(exe.with_extension("held"), "1\n").unwrap();
    match end.as_str() {
        "wait" => std::thread::sleep(Duration::from_secs(60)),
        "end_launched_then_launch" => {
            skylander_rpcs3_control::end_launched();
            let deadline = Instant::now() + Duration::from_secs(10);
            while process.is_alive() {
                assert!(Instant::now() < deadline, "the stand-in wasn't ended");
                std::thread::sleep(Duration::from_millis(20));
            }
            let mut next = launch(&exe.with_file_name("late"));
            std::thread::sleep(Duration::from_millis(500));
            assert!(next.is_alive(), "the next launch was ended too");
            drop(next);
            std::process::exit(0);
        }
        _ => std::process::exit(0),
    }
}

/// A launcher holding a stand-in that dies `end`'s way. Whatever of the
/// stand-in is left when this drops is killed.
struct Launcher {
    child: Child,
    emulator: [i32; 2],
    exe: PathBuf,
    _dir: tempfile::TempDir,
}

impl Launcher {
    fn start(end: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let exe = stand_in(dir.path(), "rpcs3");
        stand_in(dir.path(), "late");
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "holds_an_emulator_and_dies", "--ignored"])
            .env(EXE, &exe)
            .env(END, end)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let emulator = [written(&exe, "pid"), written(&exe, "child")];
        written(&exe, "held");
        Self {
            child,
            emulator,
            exe,
            _dir: dir,
        }
    }

    /// Waits for the launcher to be gone and reaped.
    fn ends(&mut self) -> std::process::ExitStatus {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "the launcher stayed");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn emulator_is_gone(&self) {
        gone(self.emulator[0], "the stand-in");
        gone(self.emulator[1], "its child");
    }
}

impl Drop for Launcher {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // The late launch's too: a broken end leaves both of it.
        let late = self.exe.with_file_name("late");
        let late = ["pid", "child"].map(|kind| {
            let text = std::fs::read_to_string(late.with_extension(kind)).ok()?;
            text.trim().parse().ok()
        });
        for pid in self.emulator.into_iter().chain(late.into_iter().flatten()) {
            if alive(pid) {
                // SAFETY: a pid this test's launcher started.
                unsafe { libc::kill(pid, libc::SIGKILL) };
            }
        }
    }
}

#[test]
fn an_exit_that_drops_nothing_ends_the_emulator_and_what_it_started() {
    let mut launcher = Launcher::start("exit");
    assert!(launcher.ends().success());
    launcher.emulator_is_gone();
}

#[test]
fn a_launch_made_while_the_process_exits_is_ended_too() {
    let mut launcher = Launcher::start("exit_and_launch_late");
    assert!(launcher.ends().success());
    let late = written(&launcher.exe.with_file_name("late"), "late");
    gone(late, "the late stand-in");
    launcher.emulator_is_gone();
}

/// The harness's launch is its caller's to end (openspec AZ.61).
#[test]
fn an_exit_leaves_a_spec_launch_to_its_caller() {
    let mut launcher = Launcher::start("exit_holding_a_spec_launch");
    assert!(launcher.ends().success());
    std::thread::sleep(Duration::from_millis(300));
    assert!(launcher.emulator.iter().all(|&pid| alive(pid)));
}

#[cfg(target_os = "macos")]
#[test]
fn the_next_start_ends_what_a_killed_launcher_left() {
    let mut launcher = Launcher::start("wait");
    let records = records_of(&launcher.exe);
    launcher.child.kill().unwrap();
    launcher.ends();
    assert!(
        launcher.emulator.iter().all(|&pid| alive(pid)),
        "nothing was left to end"
    );
    skylander_rpcs3_control::end_leftovers(&records);
    launcher.emulator_is_gone();
    assert_eq!(std::fs::read_dir(&records).unwrap().count(), 0);
}

/// The record lives as long as the emulator does.
#[cfg(target_os = "macos")]
#[test]
fn a_record_goes_with_its_emulator() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = stand_in(tmp.path(), "rpcs3");
    let records = records_of(&exe);
    let count = || std::fs::read_dir(&records).map_or(0, |d| d.count());
    let start = || {
        for kind in ["pid", "child"] {
            let _ = std::fs::remove_file(exe.with_extension(kind));
        }
        let mut process = launch(&exe);
        process.record_in(&records);
        let pids = [written(&exe, "pid"), written(&exe, "child")];
        let file = records.join(format!("{}.emulator", pids[0]));
        assert!(file.is_file(), "no record");
        assert_eq!(count(), 1);
        (process, pids)
    };

    // A clean quit.
    let (mut process, pids) = start();
    process.shutdown_graceful(Duration::from_secs(5)).unwrap();
    drop(process);
    assert_eq!(count(), 0, "a clean quit left its record");

    // A dropped handle.
    let (process, _) = start();
    drop(process);
    assert_eq!(count(), 0, "a drop left its record");

    // A crash, as the supervisor sees it.
    let (mut process, crashed) = start();
    // SAFETY: the stand-in this test started.
    unsafe { libc::kill(crashed[0], libc::SIGKILL) };
    let deadline = Instant::now() + Duration::from_secs(10);
    while process.is_alive() {
        assert!(Instant::now() < deadline, "the stand-in didn't die");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(count(), 0, "a crash left its record");
    gone(pids[1], "a child");
    gone(crashed[1], "a child");
}

/// What the launcher's panic hook calls. It isn't the end of the process by
/// itself: a panic that something catches leaves a launcher that can launch.
#[test]
fn ending_what_is_launched_kills_it_and_allows_another() {
    let mut launcher = Launcher::start("end_launched_then_launch");
    assert!(launcher.ends().success());
    launcher.emulator_is_gone();
}
