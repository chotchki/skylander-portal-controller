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

use common::fake::{FIGURE_BYTES, Fake, Status};
use common::{SERVE, World, gone, put, stand_in_over};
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

/// Points the world's home at `fake` as a session some `boot` is holding.
fn holding(world: &World, fake: &Fake) -> HomeLock {
    let lock = HomeLock::acquire(world.home.root(), "a test").unwrap();
    put(
        &world.home.root().join(SESSION),
        format!(
            "socket={}\nout={}\n",
            fake.socket.display(),
            fake.dir.path().display()
        ),
    );
    lock
}

#[test]
fn state_prints_the_frame_counter_of_the_held_session_with_the_gate_on_or_off() {
    let world = World::new();
    let (ok, text) = run(cli(&world).arg("state"));
    assert!(!ok && text.contains("no session is running"), "{text}");

    for gate in [true, false] {
        let fake = Fake::start(gate);
        let _lock = holding(&world, &fake);
        // The fake's clock: it starts on 100 and each running STATE is a flip.
        let (ok, text) = run(cli(&world).arg("state"));
        assert!(ok, "{text}");
        assert_eq!(text, "status=running frames=101 progr=8/8 seg=4/4\n");
        fake.set(|e| e.status = Status::Paused);
        let (ok, text) = run(cli(&world).arg("state"));
        assert!(ok, "{text}");
        assert_eq!(text, "status=paused frames=101 progr=8/8 seg=4/4\n");

        let (ok, text) = run(cli(&world).args(["state", "101"]));
        assert!(!ok && text.contains("usage:"), "{text}");
    }
}

#[test]
fn the_usage_says_what_gate_off_costs_and_that_state_works_either_way() {
    let world = World::new();
    let (ok, text) = run(&mut cli(&world));
    assert!(!ok, "{text}");
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for want in [
        "every harness verb is refused, and a fatal error opens a DIALOG on the desktop",
        "STATE (status, frames, compile progress), with the gate on or off",
    ] {
        assert!(flat.contains(want), "{want}: {text}");
    }
    let run_usage = &text[text.find("  run <script.ron>").unwrap()..];
    assert!(!run_usage.contains("--gate-off"), "{text}");
}

#[test]
fn run_refuses_gate_off_before_anything_boots() {
    let world = World::new();
    world.stand_in("rpcs3", SERVE);
    let script = world.root.join("script/run.ron");
    put(&script, "(steps: [Boot()])");
    let (ok, text) = run(cli(&world).arg("run").arg(&script).arg("--gate-off"));
    assert!(!ok, "{text}");
    for want in [
        "run takes no --gate-off",
        "a fatal error opens a dialog on the desktop",
        "Use `boot --gate-off`",
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
    assert!(!world.home.root().join("pid").exists(), "it booted");
}

#[test]
fn a_scale_or_anisotropy_rpcs3_would_not_take_boots_nothing() {
    let world = World::new();
    world.stand_in("rpcs3", SERVE);
    let script = world.root.join("script/run.ron");
    put(&script, "(steps: [Boot(scale: 801)])");
    let script = script.to_str().unwrap();
    for (args, says) in [
        (["boot", "--scale", "801"], "25 to 800"),
        (["boot", "--scale", "2x"], "--scale takes a percentage"),
        (["boot", "--anisotropy", "3"], "is one of"),
        (
            ["boot", "--video", "Minimum Scalable Dimension=0"],
            "is 1 to 1024",
        ),
        // `run`'s are the script's own.
        (
            ["run", script, "--hash-contents"],
            "line 1: RPCS3's Resolution",
        ),
    ] {
        let (ok, text) = run(cli(&world).args(args));
        assert!(!ok && text.contains(says), "{args:?}: {text}");
    }
    // The flags themselves, over a script `run` would otherwise boot.
    let good = world.root.join("script/good.ron");
    put(&good, "(steps: [Boot()])");
    let good = good.to_str().unwrap();
    for flag in [
        ["--scale", "200"],
        ["--anisotropy", "16"],
        ["--video", "Minimum Scalable Dimension=512"],
    ] {
        let (ok, text) = run(cli(&world).args(["run", good]).args(flag));
        assert!(!ok && text.contains("usage:"), "{flag:?}: {text}");
    }
    assert!(!world.home.root().join("pid").exists(), "it booted");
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
fn boot_still_takes_gate_off_and_leaves_the_variable_unset() {
    let _booting = BOOTING.lock().unwrap_or_else(PoisonError::into_inner);
    if another_rpcs3_is_running() {
        return;
    }
    let world = World::new();
    world.stand_in("rpcs3", SERVE);
    // Stdin is null, so the session ends as soon as it's up.
    let (ok, text) = run(cli(&world).args(["boot", "--gate-off"]));
    assert!(ok, "{text}");
    assert!(
        world.seen().lines().any(|l| l == "harness=unset"),
        "{}",
        world.seen()
    );
}

#[test]
fn boots_video_flags_reach_the_config() {
    let _booting = BOOTING.lock().unwrap_or_else(PoisonError::into_inner);
    if another_rpcs3_is_running() {
        return;
    }
    let world = World::new();
    world.stand_in("rpcs3", SERVE);
    let (ok, text) = run(cli(&world).args([
        "boot",
        "--scale",
        "200",
        "--anisotropy",
        "16",
        "--video",
        "Minimum Scalable Dimension=512",
        "--video",
        "Shader Precision=Ultra",
    ]));
    assert!(ok, "{text}");
    let config = world.home.config_dir().join("config.yml");
    let written = std::fs::read_to_string(config).unwrap();
    assert!(written.contains("\n  Resolution Scale: 200\n"), "{written}");
    assert!(
        written.contains("\n  Anisotropic Filter Override: 16\n"),
        "{written}"
    );
    assert!(
        written.contains("\n  Minimum Scalable Dimension: 512\n  Shader Precision: Ultra\n"),
        "{written}"
    );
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

/// A gradient PNG, `shift` setting one channel so two of them differ.
fn png(path: &std::path::Path, shift: u8) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    image::RgbImage::from_fn(32, 32, |x, y| {
        image::Rgb([(x * 7) as u8, (y * 7) as u8, shift])
    })
    .save(path)
    .unwrap();
}

#[test]
fn compare_scores_two_pictures_and_holds_them_to_a_bound_or_to_equality() {
    let world = World::new();
    let (a, b) = (world.root.join("a.png"), world.root.join("b.png"));
    png(&a, 10);
    png(&b, 250);
    let compare = |other: &std::path::Path, flags: &[&str]| {
        run(cli(&world).arg("compare").arg(&a).arg(other).args(flags))
    };
    let (ok, text) = compare(&a, &[]);
    assert!(ok && text.contains("FLIP 0.00000"), "{text}");
    let (ok, text) = compare(&b, &[]);
    assert!(ok && text.contains("FLIP 0."), "{text}");
    let (ok, text) = compare(&b, &["--bound", "0.01"]);
    assert!(!ok && text.contains("over the bound 0.01"), "{text}");
    let (ok, text) = compare(&b, &["--bound", "0.99"]);
    assert!(ok && text.contains("bound 0.99"), "{text}");
    let (ok, text) = compare(&a, &["--exact"]);
    assert!(ok && text.contains("equal"), "{text}");
    let (ok, text) = compare(&b, &["--exact"]);
    assert!(!ok && text.contains("1024 pixels differ"), "{text}");
    let (ok, text) = compare(&b, &["--exact", "--mask", "0,0,32,16"]);
    assert!(!ok && text.contains("512 pixels differ"), "{text}");
    for bad in [
        &["--mask", "1,2,3"][..],
        &["--exact", "--bound", "0.1"],
        &["--what"],
    ] {
        let (ok, text) = compare(&a, bad);
        assert!(!ok, "{bad:?}: {text}");
    }
    let tree = world.root.join("tree");
    std::fs::create_dir_all(tree.join(".git")).unwrap();
    png(&tree.join("ref.png"), 10);
    let (ok, text) = compare(&tree.join("ref.png"), &[]);
    assert!(!ok && text.contains("git work tree"), "{text}");
}

#[test]
fn read_prints_paused_memory_from_the_held_session() {
    let world = World::new();
    let fake = Fake::start(true);
    fake.set(|e| {
        e.memory.insert(0x1000, (0..64).collect());
    });
    let _lock = HomeLock::acquire(world.home.root(), "a test").unwrap();
    put(
        &world.home.root().join(SESSION),
        format!(
            "socket={}\nout={}\n",
            fake.socket.display(),
            fake.dir.path().display()
        ),
    );
    let (ok, text) = run(cli(&world).args(["read", "0x1000", "18"]));
    assert!(!ok && text.contains("Running before the read"), "{text}");
    assert!(text.contains("reading 18 bytes at 0x00001000"), "{text}");
    fake.set(|e| e.status = Status::Paused);
    let (ok, text) = run(cli(&world).args(["read", "4096", "18"]));
    assert!(ok, "{text}");
    assert_eq!(
        text,
        "00001000  00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f\n00001010  10 11\n"
    );
    for (addr, len) in [
        ("x", "4"),
        ("0x1000", "0"),
        ("0x1000", "65537"),
        ("4294967296", "1"),
    ] {
        let (ok, text) = run(cli(&world).args(["read", addr, len]));
        assert!(!ok, "{addr} {len}: {text}");
    }
}

#[test]
fn run_plays_a_session_script_and_says_how_each_step_went() {
    let _booting = BOOTING.lock().unwrap_or_else(PoisonError::into_inner);
    if another_rpcs3_is_running() {
        return;
    }
    let world = World::new();
    let fake = Fake::start_over(true, Some(&world.home.config_dir()));
    stand_in_over(&world, &fake);
    let folder = world.root.join("script");
    put(&folder.join("figure.sky"), [0x5A; FIGURE_BYTES]);
    let script = folder.join("run.ron");
    put(
        &script,
        "(steps: [Boot(), WaitFrame(frame: 120), Load(figure: \"figure.sky\"), Clear(slot: 0)])",
    );
    let (ok, text) = run(cli(&world).arg("run").arg(&script));
    assert!(ok, "{text}");
    for line in [
        "step 2: paused at frame 120",
        "step 4: cleared slot 0",
        "passed (",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    assert!(text.contains("entries, unchanged"), "{text}");
    gone(world.emulator_pid());

    // A script's savestate is its own business: the flag is `boot`'s.
    let (ok, text) = run(cli(&world)
        .arg("run")
        .arg(&script)
        .args(["--savestate", "x"]));
    assert!(!ok && text.contains("usage:"), "{text}");
    // A bad script is refused before anything boots.
    std::fs::remove_file(world.home.root().join("pid")).unwrap();
    put(
        &script,
        "(steps: [\n Boot(),\n Load(figure: \"none.sky\"),\n])",
    );
    let (ok, text) = run(cli(&world).arg("run").arg(&script));
    assert!(!ok && text.contains("line 3: no file at"), "{text}");
    assert!(!world.home.root().join("pid").exists(), "it booted");
}

/// An interrupt that killed the CLI outright would skip the real folders' check.
#[test]
fn an_interrupt_during_a_script_ends_its_session_and_checks() {
    let _booting = BOOTING.lock().unwrap_or_else(PoisonError::into_inner);
    if another_rpcs3_is_running() {
        return;
    }
    let world = World::new();
    let fake = Fake::start_over(true, Some(&world.home.config_dir()));
    // No frame ever comes, so the wait lasts until something ends it.
    fake.set(|e| e.status = Status::Stopped);
    stand_in_over(&world, &fake);
    let script = world.root.join("script/run.ron");
    put(&script, "(steps: [Boot(), WaitFrame(frame: 5000)])");
    let mut child = cli(&world)
        .arg("run")
        .arg(&script)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    while !line.starts_with("booted") {
        line.clear();
        assert!(out.read_line(&mut line).unwrap() > 0, "it ended early");
    }
    let pid = world.emulator_pid();
    // SAFETY: the process this test just started.
    unsafe { libc::kill(child.id() as i32, libc::SIGINT) };
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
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
    assert!(text.contains("interrupted"), "{text}");
    assert!(text.contains("real entries unchanged"), "{text}");
    gone(pid);
}
