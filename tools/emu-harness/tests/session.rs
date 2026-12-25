//! The launch and the session against a shell script playing the emulator. No
//! RPCS3 runs here and nothing outside a tempdir is read.

#![cfg(unix)]

mod common;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{CHILD, MARKERS, SERVE, World, alive, gone, put};
use skylander_emu_harness::home::{self, HomeLock, InitOptions, SESSION};
use skylander_emu_harness::session::{self, BootOptions, boot};
use skylander_emu_harness::template::{Anisotropy, ResolutionScale, VideoSettings};
use skylander_rpcs3_control::ShutdownPath;

fn refusal(world: &World, opts: &BootOptions) -> String {
    match boot(&world.home, &world.real, opts) {
        Ok(session) => {
            let _ = session.end();
            panic!("booted");
        }
        Err(e) => format!("{e:#}"),
    }
}

/// Takes the home's lock, which waits out a copy of the old descriptor in a
/// child another test is spawning.
fn let_go(world: &World) {
    HomeLock::acquire(world.home.root(), "a test").expect("the lock was let go");
}

fn seen_value<'a>(seen: &'a str, key: &str) -> &'a str {
    seen.lines()
        .find_map(|l| l.strip_prefix(key))
        .unwrap_or_else(|| panic!("no {key} in {seen}"))
}

#[test]
fn a_boot_runs_the_emulator_in_the_home_hidden_and_ends_clean() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", SERVE);
    let session = boot(&world.home, &world.real, &world.options(exe)).unwrap();
    let pid = world.emulator_pid();
    assert_eq!(pid, session.pid() as i32);

    let seen = world.seen();
    assert!(
        seen.starts_with(&format!(
            "arg=--no-gui\narg={}\n",
            world.home.eboot().display()
        )),
        "{seen}"
    );
    assert_eq!(
        seen_value(&seen, "HOME="),
        world.home.root().to_str().unwrap()
    );
    assert_eq!(seen_value(&seen, "harness="), "1");
    assert_eq!(seen_value(&seen, "borderless="), "1");
    assert_eq!(seen_value(&seen, "surface2x="), "unset");
    assert_eq!(seen_value(&seen, "config="), "unset");
    let run = session.socket().parent().unwrap().to_path_buf();
    assert_eq!(seen_value(&seen, "TMPDIR="), format!("{}/", run.display()));

    let out = session.out_dir().to_path_buf();
    assert!(out.starts_with(world.root.join("out")));
    let identity = std::fs::read_to_string(out.join("identity.txt")).unwrap();
    assert!(
        identity.contains("version=\"RPCS3 stand-in\""),
        "{identity}"
    );
    assert!(identity.contains("series=p1,p8,harness,h3"), "{identity}");
    assert_eq!(
        session::running(&world.home).unwrap(),
        (session.socket().to_path_buf(), out.clone())
    );
    // What the emulator writes while it runs is collected at the end.
    put(
        &world.home.config_dir().join("screenshots/BLUS00001/a.png"),
        "shot",
    );
    put(
        &world
            .home
            .config_dir()
            .join("savestates/BLUS00001/a.SAVESTAT.zst"),
        "state",
    );
    put(&world.home.log(), "a line\n");

    let ended = session.end().unwrap();
    assert_eq!(ended.shutdown, ShutdownPath::Graceful);
    assert!(ended.real_entries > 5);
    assert!(!alive(pid));
    assert!(!run.exists(), "the run dir stayed");
    assert!(!world.home.root().join(SESSION).exists());
    let_go(&world);
    for (file, text) in [
        ("a.png", "shot"),
        ("a.SAVESTAT.zst", "state"),
        ("RPCS3.log", "a line\n"),
    ] {
        assert_eq!(std::fs::read_to_string(out.join(file)).unwrap(), text);
    }
    let report = std::fs::read_to_string(out.join("real-folders.txt")).unwrap();
    assert!(report.ends_with("entries, unchanged\n"), "{report}");
}

/// The pre-push hook runs these tests with the refs being pushed on stdin.
#[test]
fn the_stand_in_outlives_its_probes_whatever_is_on_stdin() {
    let tmp = tempfile::tempdir().unwrap();
    for n in 0..5 {
        let socket = tmp.path().join(format!("{n}.sock"));
        let mut child = Command::new("/bin/sh")
            .args(["-c", SERVE])
            .env("SKYLANDER_IPC_PATH", &socket)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        // The handle is dropped here, so the line is followed by EOF.
        let wrote = child.stdin.take().unwrap().write_all(b"a line\n");
        let deadline = Instant::now() + Duration::from_secs(10);
        while UnixStream::connect(&socket).is_err() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(200));
        let exited = child.try_wait().unwrap();
        let _ = child.kill();
        let _ = child.wait();
        assert!(exited.is_none(), "probe {n} ended it: {exited:?}");
        assert!(socket.exists(), "it never listened");
        // It may close its stdin before the line is written.
        assert!(wrote.is_ok() || wrote.is_err_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe));
    }
}

#[test]
fn a_boot_checks_the_home_again_and_writes_its_config_again() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", SERVE);
    let config = world.home.config_dir();
    std::fs::write(config.join("config.yml"), "Audio:\n  Renderer: Cubeb\n").unwrap();
    boot(&world.home, &world.real, &world.options(exe.clone()))
        .unwrap()
        .end()
        .unwrap();
    let written = std::fs::read_to_string(config.join("config.yml")).unwrap();
    assert!(written.contains("Renderer: \"Null\""), "{written}");

    std::fs::remove_file(world.home.root().join("pid")).unwrap();
    std::os::unix::fs::symlink(world.real.config_dir(), config.join("dev_hdd0/link")).unwrap();
    let err = refusal(&world, &world.options(exe));
    assert!(err.contains("is a link"), "{err}");
    assert!(!world.home.root().join("pid").exists(), "it ran");
}

/// The config is the one thing that carries them, and it's written per boot.
#[test]
fn a_boots_scale_and_anisotropy_reach_its_config_and_not_the_next_boots() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", SERVE);
    let written = |video| {
        let opts = BootOptions {
            video,
            ..world.options(exe.clone())
        };
        let session = boot(&world.home, &world.real, &opts).unwrap();
        let text = std::fs::read_to_string(world.home.config_dir().join("config.yml")).unwrap();
        session.end().unwrap();
        text
    };
    let sharp = written(VideoSettings {
        scale: Some(ResolutionScale::new(200).unwrap()),
        anisotropy: Some(Anisotropy::new(16).unwrap()),
        ..VideoSettings::default()
    });
    assert!(sharp.contains("\n  Resolution Scale: 200\n"), "{sharp}");
    assert!(
        sharp.contains("\n  Anisotropic Filter Override: 16\n"),
        "{sharp}"
    );
    let plain = written(VideoSettings::default());
    assert!(!plain.contains("Resolution Scale"), "{plain}");
    assert!(!plain.contains("Anisotropic"), "{plain}");
}

#[test]
fn the_gate_off_boot_leaves_the_variable_unset_and_still_hides_the_window() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", SERVE);
    let opts = BootOptions {
        gate_off: true,
        ..world.options(exe)
    };
    let session = boot(&world.home, &world.real, &opts).unwrap();
    let seen = world.seen();
    assert_eq!(seen_value(&seen, "harness="), "unset");
    assert_eq!(seen_value(&seen, "borderless="), "1");
    session.end().unwrap();
}

#[test]
fn a_savestate_boot_takes_a_copy_of_the_state() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", SERVE);
    let state = world.root.join("kept/a.SAVESTAT.zst");
    put(&state, "state");
    let opts = BootOptions {
        savestate: Some(state.clone()),
        ..world.options(exe)
    };
    let session = boot(&world.home, &world.real, &opts).unwrap();
    let copy = session.socket().with_file_name("a.SAVESTAT.zst");
    assert!(
        world
            .seen()
            .contains(&format!("arg=--savestate\narg={}\n", copy.display()))
    );
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "state");
    session.end().unwrap();
    assert_eq!(std::fs::read_to_string(&state).unwrap(), "state");
}

/// From 2.0's `failed_boot.rs`.
#[test]
fn an_emulator_that_exits_early_is_reported_with_its_log_tail() {
    let world = World::new();
    let exe = world.stand_in(
        "rpcs3",
        r#"printf 'first line\nF SYS: made-up fatal error\n' > "$HOME/Library/Caches/rpcs3/RPCS3.log"
[ "$(uname)" = Darwin ] || cp "$HOME/Library/Caches/rpcs3/RPCS3.log" "$HOME/.cache/rpcs3/RPCS3.log"
exit 3"#,
    );
    // Limits far off, so a busy machine's slow boot can't pass for waiting one
    // out (openspec AZ.116).
    let opts = BootOptions {
        ready_timeout: Duration::from_secs(120),
        stall: Duration::from_secs(120),
        ..world.options(exe)
    };
    let start = Instant::now();
    let err = refusal(&world, &opts);
    assert!(err.contains("exited before its socket opened"), "{err}");
    assert!(err.contains("F SYS: made-up fatal error"), "{err}");
    assert!(
        start.elapsed() < Duration::from_secs(60),
        "waited for the stall instead of seeing the exit"
    );
    let_go(&world);
    // The log is kept, and no run dir is left.
    let out = std::fs::read_dir(world.root.join("out"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(out.join("RPCS3.log").is_file());
    let run = seen_value(&world.seen(), "TMPDIR=").to_owned();
    assert!(!Path::new(&run).exists(), "{run}");
}

#[test]
fn an_emulator_that_never_opens_its_socket_stalls_out_and_is_stopped() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", "exec sleep 60");
    // The cap is far off the stall, so which of the two ended the wait shows
    // even when a busy machine is slow to boot (openspec AZ.116).
    let opts = BootOptions {
        ready_timeout: Duration::from_secs(120),
        stall: Duration::from_secs(2),
        ..world.options(exe)
    };
    let start = Instant::now();
    let err = refusal(&world, &opts);
    assert!(err.contains("no socket"), "{err}");
    assert!(start.elapsed() < Duration::from_secs(60), "{err}");
    gone(world.emulator_pid());
}

#[test]
fn a_second_emulator_on_one_home_is_refused_naming_the_holder() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", SERVE);
    let opts = world.options(exe);
    let first = boot(&world.home, &world.real, &opts).unwrap();
    let pid = world.emulator_pid();
    let err = refusal(&world, &opts);
    assert!(err.contains("one emulator a home"), "{err}");
    assert!(
        err.contains(&format!("pid {} (boot)", std::process::id())),
        "{err}"
    );
    assert!(alive(pid), "the refusal reached the running one");
    let err = home::init(
        world.home.root(),
        &world.real,
        &InitOptions {
            dump: world.home.dump().to_path_buf(),
            firmware_from: world.real.config_dir().to_path_buf(),
            gdb_port: 2399,
        },
    )
    .unwrap_err();
    assert!(format!("{err:#}").contains("one emulator a home"));
    first.end().unwrap();
    boot(&world.home, &world.real, &opts)
        .unwrap()
        .end()
        .unwrap();
}

#[test]
fn an_emulator_that_outlived_its_harness_blocks_the_next_boot() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", SERVE);
    let held = std::fs::File::create(world.home.cache_dir().join("RPCS3.buf")).unwrap();
    held.lock().unwrap();
    let err = refusal(&world, &world.options(exe));
    assert!(err.contains("an RPCS3 is running"), "{err}");
    assert!(!world.home.root().join("pid").exists());
}

#[test]
fn a_held_gdb_port_refuses_the_boot_without_connecting_to_it() {
    for which in ["home", "real"] {
        let mut world = World::new();
        let exe = world.stand_in("rpcs3", SERVE);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        if which == "real" {
            world.real = world.real.clone().with_gdb_port(port);
        } else {
            world.home = home::init(
                world.home.root(),
                &world.real,
                &InitOptions {
                    dump: world.home.dump().to_path_buf(),
                    firmware_from: world.real.config_dir().to_path_buf(),
                    gdb_port: port,
                },
            )
            .unwrap();
        }
        let err = refusal(&world, &world.options(exe));
        assert!(err.contains("GDB stub"), "{which}: {err}");
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock,
            "the probe connected"
        );
        assert!(!world.home.root().join("pid").exists());
    }
}

#[test]
fn a_binary_that_cannot_run_hidden_from_where_it_is_is_refused() {
    let world = World::new();
    let err = refusal(&world, &world.options(world.root.join("bin/none")));
    assert!(err.contains("no emulator binary"), "{err}");

    let plain = world.root.join("bin/plain");
    put(&plain, "data");
    let err = refusal(&world, &world.options(plain));
    assert!(err.contains("isn't an executable file"), "{err}");

    let broken = world.root.join("bin/broken");
    put(
        &broken,
        format!("#!/bin/sh\n{MARKERS}\necho 'no library' >&2\nexit 1\n"),
    );
    make_executable(&broken);
    let err = refusal(&world, &world.options(broken));
    assert!(err.contains("doesn't run from where it is"), "{err}");
    assert!(err.contains("no library"), "{err}");

    if cfg!(target_os = "macos") {
        let no_p8 = world.root.join("bin/no-p8");
        put(&no_p8, "#!/bin/sh\necho 'RPCS3'\n");
        make_executable(&no_p8);
        let err = refusal(&world, &world.options(no_p8));
        assert!(err.contains("doesn't hold P8"), "{err}");

        let no_h3 = world.root.join("bin/no-h3");
        put(
            &no_h3,
            "#!/bin/sh\n# SKYLANDER_SURFACE_2X SKYLANDER_HARNESS\necho 'RPCS3'\n",
        );
        make_executable(&no_h3);
        let err = refusal(&world, &world.options(no_h3));
        assert!(err.contains("doesn't hold H3"), "{err}");
    }

    let exe = world.stand_in("rpcs3", SERVE);
    std::fs::create_dir_all(world.root.join("bin/portable")).unwrap();
    let err = refusal(&world, &world.options(exe));
    assert!(err.contains("portable/"), "{err}");
}

fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn outputs_never_land_in_a_work_tree_or_the_real_folders() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", SERVE);
    let inside = Path::new(env!("CARGO_MANIFEST_DIR")).join("no-such-out");
    for (out_root, want) in [
        (inside.clone(), "git work tree"),
        (world.real.config_dir().join("out"), "overlaps the real"),
        (world.root.join("dump/out"), "overlaps the dump"),
    ] {
        let opts = BootOptions {
            out_root: out_root.clone(),
            ..world.options(exe.clone())
        };
        let err = refusal(&world, &opts);
        assert!(err.contains(want), "{err}");
        assert!(!out_root.exists());
    }
}

#[test]
fn a_real_folder_that_is_not_there_is_not_checked_against_nothing() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", SERVE);
    std::fs::remove_dir_all(world.real.config_dir()).unwrap();
    let err = refusal(&world, &world.options(exe));
    assert!(err.contains("would be of nothing"), "{err}");
}

/// The stand-in plays a run that reaches out of its home.
#[test]
fn a_session_that_changed_the_real_folders_or_the_dump_fails_naming_them() {
    for target in ["user-save", "dump"] {
        let world = World::new();
        let path = if target == "dump" {
            world.root.join("dump/PS3_GAME/USRDIR/EBOOT.BIN")
        } else {
            world.real.config_dir().join("dev_hdd0/save")
        };
        let exe = world.stand_in(
            "rpcs3",
            &format!("echo more >> '{}'\n{SERVE}", path.display()),
        );
        let session = boot(&world.home, &world.real, &world.options(exe)).unwrap();
        let out = session.out_dir().to_path_buf();
        let err = format!("{:#}", session.end().unwrap_err());
        assert!(err.contains("changed during the session"), "{err}");
        assert!(
            err.contains(&format!("changed {}", path.display())),
            "{err}"
        );
        let report = std::fs::read_to_string(out.join("real-folders.txt")).unwrap();
        assert!(report.contains(&path.display().to_string()), "{report}");
        gone(world.emulator_pid());
    }
}

#[test]
fn a_boot_that_fails_after_changing_the_real_folders_says_both() {
    let world = World::new();
    let added = world.real.config_dir().join("added");
    let exe = world.stand_in("rpcs3", &format!("echo x > '{}'\nexit 3", added.display()));
    let err = refusal(&world, &world.options(exe));
    assert!(err.contains("exited before"), "{err}");
    assert!(err.contains(&format!("added {}", added.display())), "{err}");
}

#[test]
fn a_session_dropped_without_end_still_stops_the_emulator_and_checks() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", SERVE);
    let session = boot(&world.home, &world.real, &world.options(exe.clone())).unwrap();
    let pid = world.emulator_pid();
    drop(session);
    gone(pid);

    let session = boot(&world.home, &world.real, &world.options(exe)).unwrap();
    let pid = world.emulator_pid();
    put(&world.real.config_dir().join("new"), "x");
    let panic = catch_unwind(AssertUnwindSafe(|| drop(session))).unwrap_err();
    let said = panic.downcast_ref::<String>().unwrap();
    assert!(said.contains("dropped without end()"), "{said}");
    assert!(said.contains("added "), "{said}");
    gone(pid);
}

#[test]
fn a_panic_with_a_session_open_leaves_no_emulator() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", SERVE);
    let mut pid = 0;
    let panic = catch_unwind(AssertUnwindSafe(|| {
        let _session = boot(&world.home, &world.real, &world.options(exe)).unwrap();
        pid = world.emulator_pid();
        assert!(alive(pid));
        panic!("a test failed");
    }))
    .unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"a test failed"));
    gone(pid);
}

#[test]
fn a_session_that_ends_leaves_nothing_the_emulator_started() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", &format!("{CHILD}{SERVE}"));
    for dropped in [false, true] {
        let session = boot(&world.home, &world.real, &world.options(exe.clone())).unwrap();
        let (pid, child) = (world.emulator_pid(), world.child_pid("child"));
        assert!(alive(child));
        if dropped {
            drop(session);
        } else {
            session.end().unwrap();
        }
        gone(pid);
        gone(child);
    }
}

/// Not left for the session's end: by then the group's number may be another's.
#[test]
fn an_emulator_seen_to_have_died_has_its_child_ended_there_and_then() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", &format!("{CHILD}{SERVE}"));
    let mut session = boot(&world.home, &world.real, &world.options(exe)).unwrap();
    // SAFETY: the stand-in this session started.
    unsafe { libc::kill(world.emulator_pid(), libc::SIGKILL) };
    let deadline = Instant::now() + Duration::from_secs(5);
    while session.check_alive().is_ok() {
        assert!(Instant::now() < deadline, "the stand-in didn't die");
        std::thread::sleep(Duration::from_millis(20));
    }
    gone(world.child_pid("child"));
    session.end().unwrap();
}

/// Seen live (openspec AZ.123): the emulator died a moment after its socket
/// opened, and a wait took it for one that was still starting.
#[test]
fn a_wait_on_an_emulator_that_has_exited_ends_there_and_then() {
    let world = World::new();
    let exe = world.stand_in("rpcs3", SERVE);
    let mut session = boot(&world.home, &world.real, &world.options(exe)).unwrap();
    let pid = world.emulator_pid();
    // SAFETY: the stand-in this test's session started.
    unsafe { libc::kill(pid, libc::SIGKILL) };
    let stall = Duration::from_secs(20);
    let start = Instant::now();
    let err = session.control().wait_rendering(stall).unwrap_err();
    assert!(
        format!("{err:#}").contains("the emulator exited"),
        "{err:#}"
    );
    // Seen, and left for the session to reap; reaped, it still reads as gone.
    let err = session.check_alive().unwrap_err();
    assert!(
        format!("{err:#}").contains("the emulator exited"),
        "{err:#}"
    );
    let err = session.control().wait_rendering(stall).unwrap_err();
    assert!(
        format!("{err:#}").contains("the emulator exited"),
        "{err:#}"
    );
    assert!(start.elapsed() < stall, "waited out the stall instead");
    assert_eq!(session.end().unwrap().shutdown, ShutdownPath::AlreadyExited);
}

/// Both ways a boot fails: the emulator exits, or never opens its socket.
#[test]
fn a_failed_boot_leaves_nothing_the_emulator_started() {
    for (body, want) in [
        ("exit 3", "exited before its socket opened"),
        ("exec sleep 300", "no socket"),
    ] {
        let world = World::new();
        let exe = world.stand_in("rpcs3", &format!("{CHILD}{body}"));
        let opts = BootOptions {
            stall: Duration::from_secs(2),
            ..world.options(exe)
        };
        let err = refusal(&world, &opts);
        assert!(err.contains(want), "{err}");
        gone(world.emulator_pid());
        gone(world.child_pid("child"));
    }
}

/// The `--version` probe is the emulator too. A child it leaves holds its output
/// pipes, which the probe reads to their end.
#[test]
fn a_child_of_the_version_probe_is_ended_and_not_waited_for() {
    let world = World::new();
    let exe = world.root.join("bin/probes");
    put(
        &exe,
        format!(
            "#!/bin/sh\n\
             {MARKERS}\n\
             case \"$*\" in *--version*)\n\
             sleep 45 & echo $! > \"$HOME/probe-child\"\n\
             echo 'RPCS3 stand-in'; exit 0;; esac\n\
             {SERVE}\n"
        ),
    );
    make_executable(&exe);
    let start = Instant::now();
    let session = boot(&world.home, &world.real, &world.options(exe)).unwrap();
    assert!(start.elapsed() < Duration::from_secs(30), "waited on it");
    gone(world.child_pid("probe-child"));
    session.end().unwrap();
}

const ROOT_KEY: &str = "EMU_HARNESS_TEST_INTERRUPT";
/// Set to have the held session's emulator die first, leaving its child.
const DIED_KEY: &str = "EMU_HARNESS_TEST_EMULATOR_DIED";
/// Set to give the stand-in a child that SIGTERM doesn't stop.
const DEAF_KEY: &str = "EMU_HARNESS_TEST_DEAF_CHILD";

/// Not a test of its own: the process `interrupting_the_harness_process_stops_the_emulator`
/// starts and kills.
#[test]
#[ignore = "run by interrupting_the_harness_process_stops_the_emulator"]
fn holds_a_session_to_be_killed() {
    let Ok(said) = std::env::var(ROOT_KEY) else {
        return;
    };
    let world = World::new();
    let child = if std::env::var_os(DEAF_KEY).is_some() {
        "sh -c 'trap \"\" TERM; exec sleep 300' & echo $! > \"$HOME/child\"\n"
    } else {
        CHILD
    };
    let exe = world.stand_in("rpcs3", &format!("{child}{SERVE}"));
    let session = boot(&world.home, &world.real, &world.options(exe)).unwrap();
    if std::env::var_os(DIED_KEY).is_some() {
        let pid = world.emulator_pid();
        // Reaped here, so its pid is nobody's, and unseen by the session, which
        // would end the child itself.
        // SAFETY: the stand-in this test's session started, and no status asked.
        unsafe {
            libc::kill(pid, libc::SIGKILL);
            assert_eq!(libc::waitpid(pid, std::ptr::null_mut(), 0), pid);
        }
    }
    // Its tempdirs outlive it, so the one that kills it removes them.
    std::fs::write(
        &said,
        format!(
            "{}\n{}\n{}\n{}\n",
            world.emulator_pid(),
            world.root.display(),
            session.socket().parent().unwrap().display(),
            world.child_pid("child")
        ),
    )
    .unwrap();
    std::thread::sleep(Duration::from_secs(60));
}

/// An interrupt or a kill runs no destructor: the watchdog is what stops the
/// emulator and what it started, the emulator gone already or not.
#[test]
fn interrupting_the_harness_process_stops_the_emulator() {
    for (signal, died, deaf) in [
        (libc::SIGINT, false, false),
        (libc::SIGTERM, false, true),
        (libc::SIGKILL, false, false),
        (libc::SIGKILL, true, false),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let said = tmp.path().join("said");
        let mut harness = Command::new(std::env::current_exe().unwrap());
        harness
            .args(["--exact", "holds_a_session_to_be_killed", "--ignored"])
            .env(ROOT_KEY, &said)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        if died {
            harness.env(DIED_KEY, "1");
        }
        if deaf {
            harness.env(DEAF_KEY, "1");
        }
        // A suite started in the background of a script inherits SIGINT ignored
        // and hands that down, so the signal would do nothing here.
        // SAFETY: signal(2) is async-signal-safe and the closure does no more.
        unsafe {
            harness.pre_exec(move || {
                libc::signal(signal, libc::SIG_DFL);
                Ok(())
            });
        }
        let mut harness = harness.spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let text = loop {
            match std::fs::read_to_string(&said) {
                Ok(text) if text.lines().count() == 4 => break text,
                _ => {}
            }
            if harness.try_wait().unwrap().is_some() || Instant::now() > deadline {
                let _ = harness.kill();
                let mut err = String::new();
                harness
                    .stderr
                    .take()
                    .unwrap()
                    .read_to_string(&mut err)
                    .unwrap();
                panic!("the harness process never booted: {err}");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let mut lines = text.lines();
        let pid: i32 = lines.next().unwrap().parse().unwrap();
        let (root, run) = (lines.next().unwrap(), lines.next().unwrap());
        let child: i32 = lines.next().unwrap().parse().unwrap();
        assert_eq!(alive(pid), !died);
        assert!(alive(child));
        // SAFETY: the process this test just started.
        unsafe { libc::kill(harness.id() as i32, signal) };
        let killed = Instant::now();
        // Shown when the test fails, to say which case and which process.
        eprintln!("case signal={signal} died={died} deaf={deaf} emulator={pid} child={child}");
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            if let Some(status) = harness.try_wait().unwrap() {
                break Some(status);
            }
            if Instant::now() > deadline {
                let _ = harness.kill();
                let _ = harness.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        gone(pid);
        eprintln!("  emulator {pid} gone at {:?}", killed.elapsed());
        gone(child);
        eprintln!("  child {child} gone at {:?}", killed.elapsed());
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(run);
        // Died of this signal, so no destructor ran.
        assert_eq!(status.and_then(|s| s.signal()), Some(signal));
    }
}
