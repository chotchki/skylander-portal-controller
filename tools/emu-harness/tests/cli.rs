//! The `emu-harness` binary itself, over the same stand-ins: `HOME` points it at
//! a temp folder in place of the real one, and every `HARNESS_*` key is set, so
//! nothing falls through to a `.env.dev`.

#![cfg(unix)]

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use common::{SERVE, World, gone, put};
use skylander_emu_harness::home::{HomeLock, SESSION};

fn cli(world: &World) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_emu-harness"));
    cmd.env("HOME", world.root.join("user"))
        .env("HARNESS_HOME", world.home.root())
        .env("HARNESS_EXE", world.root.join("bin/rpcs3"))
        .env("HARNESS_OUT_DIR", world.root.join("out"))
        .stdin(Stdio::null());
    cmd
}

fn run(cmd: &mut Command) -> (bool, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = cmd.output().unwrap();
    let text = String::from_utf8_lossy(&stdout).into_owned() + &String::from_utf8_lossy(&stderr);
    (status.success(), text)
}

#[test]
fn home_init_takes_a_dump_and_a_firmware_source() {
    let world = World::new();
    let home = world.root.join("another");
    let (ok, text) = run(cli(&world)
        .args(["--home"])
        .arg(&home)
        .args(["home", "init", "--gdb-port", "2398", "--dump"])
        .arg(world.root.join("dump")));
    assert!(ok, "{text}");
    assert!(text.contains("BLUS00001"), "{text}");
    assert!(
        home.join(".emu-harness-home").is_file(),
        "--home was not used"
    );

    let (ok, text) = run(cli(&world).args(["home", "init"]));
    assert!(!ok && text.contains("--dump"), "{text}");
}

#[test]
fn a_missing_key_is_named() {
    let world = World::new();
    for key in ["HARNESS_HOME", "HARNESS_EXE", "HARNESS_OUT_DIR"] {
        // Set and empty, so an `.env.dev` in the worktree can't fill it.
        let (ok, text) = run(cli(&world).env(key, "").arg("boot"));
        assert!(!ok && text.contains(&format!("set {key}")), "{key}: {text}");
    }
}

#[test]
fn a_step_needs_a_session_and_goes_to_its_socket() {
    let world = World::new();
    let (ok, text) = run(cli(&world).arg("resume"));
    assert!(!ok && text.contains("no session is running"), "{text}");

    // A held home with a session file, the socket a one-reply fake.
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("p1.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let asked = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        (&stream).write_all(b"OK\n").unwrap();
        line
    });
    let _lock = HomeLock::acquire(world.home.root(), "a test").unwrap();
    put(
        &world.home.root().join(SESSION),
        format!(
            "socket={}\nout={}\n",
            socket.display(),
            dir.path().display()
        ),
    );
    let (ok, text) = run(cli(&world).arg("resume"));
    assert!(ok && text.contains("resumed"), "{text}");
    assert_eq!(asked.join().unwrap(), "RESUME\n");
}

/// Held by each test that boots, since every boot binds RPCS3's one stock port.
static BOOTING: Mutex<()> = Mutex::new(());

/// `boot` probes RPCS3's stock GDB port and the CLI has no way to move it, so
/// with an RPCS3 running on this machine it refuses, which is right.
fn another_rpcs3_is_running() -> bool {
    let held = std::net::TcpListener::bind("127.0.0.1:2345").is_err();
    if held {
        eprintln!("something holds 127.0.0.1:2345: the CLI's boot isn't exercised");
    }
    held
}

/// Reads `boot`'s output up to the line that says it's holding.
fn booted(child: &mut Child) -> String {
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut seen = String::new();
    loop {
        let mut line = String::new();
        if out.read_line(&mut line).unwrap() == 0 {
            let mut err = String::new();
            child
                .stderr
                .take()
                .unwrap()
                .read_to_string(&mut err)
                .unwrap();
            panic!("boot ended early: {seen}{err}");
        }
        seen.push_str(&line);
        if line.starts_with("booted pid") {
            // Keep draining, so the child's later lines have somewhere to go.
            let rest = std::thread::spawn(move || {
                let mut rest = String::new();
                let _ = out.read_to_string(&mut rest);
                rest
            });
            REST.with(|r| *r.borrow_mut() = Some(rest));
            return seen;
        }
    }
}

thread_local! {
    static REST: std::cell::RefCell<Option<std::thread::JoinHandle<String>>> =
        const { std::cell::RefCell::new(None) };
}

#[test]
fn boot_holds_until_stdin_closes_or_an_interrupt_and_then_checks() {
    let _booting = BOOTING.lock().unwrap_or_else(PoisonError::into_inner);
    if another_rpcs3_is_running() {
        return;
    }
    let world = World::new();
    world.stand_in("rpcs3", SERVE);
    for interrupt in [false, true] {
        let mut child = cli(&world)
            .arg("boot")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let said = booted(&mut child);
        assert!(said.contains("harness sha256="), "{said}");
        let pid = world.emulator_pid();
        std::thread::sleep(Duration::from_millis(300));
        assert!(child.try_wait().unwrap().is_none(), "it didn't hold");
        if interrupt {
            // SAFETY: the process this test just started.
            unsafe { libc::kill(child.id() as i32, libc::SIGINT) };
        } else {
            drop(child.stdin.take());
        }
        // The stdin handle stays open over the wait when interrupting.
        let stdin = child.stdin.take();
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if std::time::Instant::now() > deadline {
                let _ = child.kill();
                panic!("boot didn't end (interrupt: {interrupt})");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        drop(stdin);
        let rest = REST
            .with(|r| r.borrow_mut().take())
            .unwrap()
            .join()
            .unwrap();
        assert!(status.success(), "interrupt: {interrupt}: {rest}");
        assert!(rest.contains("entries, unchanged"), "{rest}");
        gone(pid);
    }
}

/// Ignoring it would leave SIGKILL as the only way out of a stuck boot, and
/// that skips the check of the real folders.
#[test]
fn an_interrupt_while_the_emulator_is_still_coming_up_ends_the_boot_and_checks() {
    let _booting = BOOTING.lock().unwrap_or_else(PoisonError::into_inner);
    if another_rpcs3_is_running() {
        return;
    }
    let world = World::new();
    let touched = world.root.join("user").join("touched");
    // Changes a real folder, then never opens its socket.
    world.stand_in(
        "rpcs3",
        &format!(
            "echo x > '{}'\necho x > '{}'\nexec sleep 60",
            world.real.config_dir().join("added").display(),
            touched.display()
        ),
    );
    let mut child = cli(&world)
        .arg("boot")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !touched.exists() {
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            panic!("the stand-in never ran");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let pid = world.emulator_pid();
    // SAFETY: the process this test just started.
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            gone(pid);
            panic!("the interrupt was ignored");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let Output { status, stderr, .. } = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&stderr);
    assert!(!status.success());
    assert!(text.contains("interrupted before"), "{text}");
    assert!(text.contains("added "), "{text}");
    gone(pid);
}

/// A savestate boot's copy and both sockets land in the run dir, under TMPDIR.
#[test]
fn a_run_dir_in_a_work_tree_or_the_real_folders_is_refused() {
    let _booting = BOOTING.lock().unwrap_or_else(PoisonError::into_inner);
    if another_rpcs3_is_running() {
        return;
    }
    let world = World::new();
    world.stand_in("rpcs3", SERVE);
    let tree = world.root.join("tree");
    std::fs::create_dir_all(tree.join(".git")).unwrap();
    for (tmpdir, want) in [
        (tree, "git work tree"),
        (world.real.config_dir().to_path_buf(), "overlaps the real"),
    ] {
        let before = std::fs::read_dir(&tmpdir).unwrap().count();
        let (ok, text) = run(cli(&world).env("TMPDIR", &tmpdir).arg("boot"));
        assert!(!ok && text.contains(want), "{want}: {text}");
        assert_eq!(std::fs::read_dir(&tmpdir).unwrap().count(), before);
        assert!(!world.home.root().join("pid").exists(), "it ran");
    }
}
