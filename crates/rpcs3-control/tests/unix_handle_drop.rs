//! What the product's Unix launch does with the emulator when its handle goes,
//! or when the process holding it is signalled (openspec BB.8). A shell script
//! plays the emulator; no RPCS3 runs here.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use skylander_rpcs3_control::{LaunchSpec, RpcsProcess};

/// Writes its own pid and a child's beside itself, then waits on the child.
const HOLDS: &str = "sleep 300 & echo $! > \"$0.child\"\necho $$ > \"$0.pid\"\nwait\n";

fn stand_in(dir: &Path, body: &str) -> PathBuf {
    let exe = dir.join("rpcs3");
    std::fs::write(&exe, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    exe
}

fn launch(exe: &Path) -> RpcsProcess {
    let sock = exe.with_file_name("p1.sock");
    RpcsProcess::launch_no_gui(exe, &exe.with_file_name("EBOOT.BIN"), &sock, None).unwrap()
}

/// The pid written to `<exe>.<kind>`, waiting for it a while.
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

#[test]
fn a_dropped_handle_stops_the_emulator_and_what_it_started() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = stand_in(tmp.path(), HOLDS);
    let sock = exe.with_file_name("p1.sock");
    std::fs::write(&sock, "").unwrap();
    let process = launch(&exe);
    let (leader, child) = (written(&exe, "pid"), written(&exe, "child"));
    let start = Instant::now();
    drop(process);
    // Not by waiting out a stand-in that wasn't reached.
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "the drop took {:?}",
        start.elapsed()
    );
    gone(leader, "the stand-in");
    gone(child, "its child");
    assert!(!sock.exists(), "the socket file outlived the child");
}

/// A crash, as the server's supervisor sees it: by `is_alive`.
#[test]
fn an_emulator_seen_to_have_exited_leaves_nothing_it_started() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = stand_in(tmp.path(), "sleep 300 & echo $! > \"$0.child\"\nexit 3\n");
    let mut process = launch(&exe);
    let child = written(&exe, "child");
    let deadline = Instant::now() + Duration::from_secs(10);
    while process.is_alive() {
        assert!(Instant::now() < deadline, "the stand-in didn't exit");
        std::thread::sleep(Duration::from_millis(20));
    }
    gone(child, "its child");
}

/// The handle dropped without anyone having looked: the exit is found then.
#[test]
fn a_dropped_handle_whose_emulator_already_exited_ends_what_it_left() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = stand_in(tmp.path(), "sleep 300 & echo $! > \"$0.child\"\nexit 3\n");
    let process = launch(&exe);
    let child = written(&exe, "child");
    std::thread::sleep(Duration::from_millis(300));
    drop(process);
    gone(child, "its child");
}

/// The harness ends its own emulator's group (openspec AZ.61), and its tests
/// hold it to that.
#[test]
fn a_dropped_spec_launch_is_left_to_its_caller() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = stand_in(tmp.path(), HOLDS);
    let spec = LaunchSpec {
        exe: exe.clone(),
        args: Vec::new(),
        ipc_path: exe.with_file_name("p1.sock"),
        env: Vec::new(),
    };
    let process = RpcsProcess::launch_spec(&spec).unwrap();
    let (leader, child) = (written(&exe, "pid"), written(&exe, "child"));
    drop(process);
    std::thread::sleep(Duration::from_millis(300));
    let stayed = alive(leader) && alive(child);
    // SAFETY: the group the stand-in this test started leads.
    unsafe { libc::kill(-leader, libc::SIGKILL) };
    assert!(stayed, "the drop reached the spec launch's child");
}

const HOLD_KEY: &str = "RPCS3_CONTROL_TEST_HOLD";

/// Not a test of its own: the process
/// `a_signal_to_the_process_holding_the_emulator_reaches_it` starts and signals.
#[test]
#[ignore = "run by a_signal_to_the_process_holding_the_emulator_reaches_it"]
fn holds_an_emulator_to_be_signalled() {
    let Some(exe) = std::env::var_os(HOLD_KEY) else {
        return;
    };
    let exe = PathBuf::from(exe);
    let _process = launch(&exe);
    // After the launch, which is what registers the group for the signals: the
    // stand-in's own pid file can come before that.
    std::fs::write(exe.with_extension("held"), "1\n").unwrap();
    std::thread::sleep(Duration::from_secs(60));
}

/// A terminal's signals go to the foreground group, which the emulator has left.
#[test]
fn a_signal_to_the_process_holding_the_emulator_reaches_it() {
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT] {
        let tmp = tempfile::tempdir().unwrap();
        let exe = stand_in(tmp.path(), "echo $$ > \"$0.pid\"\nexec sleep 300\n");
        let mut holder = Command::new(std::env::current_exe().unwrap());
        holder
            .args(["--exact", "holds_an_emulator_to_be_signalled", "--ignored"])
            .env(HOLD_KEY, &exe)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // A suite started in the background of a script inherits signals
        // ignored, which the launch leaves alone.
        // SAFETY: signal(2) is async-signal-safe and the closure does no more.
        unsafe {
            holder.pre_exec(move || {
                libc::signal(signal, libc::SIG_DFL);
                Ok(())
            });
        }
        let mut holder = holder.spawn().unwrap();
        let emulator = written(&exe, "pid");
        written(&exe, "held");
        // SAFETY: the process this test just started.
        unsafe { libc::kill(holder.id() as i32, signal) };
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            if let Some(status) = holder.try_wait().unwrap() {
                break Some(status);
            }
            if Instant::now() > deadline {
                let _ = holder.kill();
                let _ = holder.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        gone(emulator, &format!("after signal {signal}, the stand-in"));
        assert_eq!(status.and_then(|s| s.signal()), Some(signal));
    }
}
