//! The harness against the real patched emulator and a real dump (openspec
//! AZ.8). Every test is `#[ignore]`d and boots an emulator of its own, hidden,
//! in the `HARNESS_HOME`; without the keys each says so and passes.
//!
//! ```bash
//! cargo test -p skylander-emu-harness --test live -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! One emulator on the Mac at a time: [`Live::take`] holds a lock across tests
//! and processes, and waits while an `rpcs3` it didn't start is running.
//! Every session compares the real RPCS3 folders at its end.
//!
//! What's here of the game is its title screen: where the logo sits in the
//! picture, and that the background behind it moves. The picture itself is
//! `HARNESS_TITLE`, outside the tree.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use skylander_disc_formats::sfo::ParamSfo;
use skylander_emu_harness::EmuStatus;
use skylander_emu_harness::client::Client;
use skylander_emu_harness::control::Control;
use skylander_emu_harness::env;
use skylander_emu_harness::home::{self, HarnessHome, InitOptions, RealRpcs3};
use skylander_emu_harness::pad::{Ds3Pad, InputScript, Stick};
use skylander_emu_harness::picture::{Mask, Picture, differing_pixels, flip};
use skylander_emu_harness::runner::STEP;
use skylander_emu_harness::session::{BootOptions, Session, boot};
use skylander_emu_harness::template::{ResolutionScale, VideoSettings};
use skylander_emu_harness::verbs::{PadRead, Refusal, Reply, ReplyError, Verb};
use skylander_rpcs3_control::ShutdownPath;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The keys, and the right to run an emulator until it's dropped.
struct Live {
    exe: PathBuf,
    out: PathBuf,
    home: HarnessHome,
    real: RealRpcs3,
    title: Picture,
    _lock: std::fs::File,
    _one: MutexGuard<'static, ()>,
}

impl Live {
    /// `None`, saying which key is missing, on a machine that isn't set up.
    fn take() -> Option<Self> {
        let one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let keys: Result<Vec<PathBuf>, _> = [env::EXE, env::OUT_DIR, env::HOME, env::TITLE]
            .into_iter()
            .map(env::require)
            .collect();
        let [exe, out, home, title] = match keys {
            Ok(keys) => <[PathBuf; 4]>::try_from(keys).unwrap(),
            Err(e) => {
                eprintln!("SKIPPED, nothing was run: {e:#}");
                return None;
            }
        };
        std::fs::create_dir_all(&out).unwrap();
        let lock = std::fs::File::create(out.join(".live-tests.lock")).unwrap();
        lock.try_lock()
            .expect("another run of the live tests holds the emulator");
        wait_for_no_other_emulator();
        Some(Self {
            exe,
            out,
            home: HarnessHome::open(&home).unwrap(),
            real: RealRpcs3::of_this_user().unwrap(),
            title: Picture::load(&title).unwrap(),
            _lock: lock,
            _one: one,
        })
    }

    fn options(&self) -> BootOptions {
        BootOptions::new(&self.exe, &self.out)
    }

    fn boot(&self, home: &HarnessHome, opts: &BootOptions) -> Session {
        let started = Instant::now();
        let session = boot(home, &self.real, opts).unwrap();
        println!("{}", session.identity().line());
        println!(
            "socket open after {:.1} s; output in {}",
            started.elapsed().as_secs_f32(),
            session.out_dir().display()
        );
        session
    }

    /// How far a picture's logo is from the title's: 0.16 at most for a title
    /// shot, at scale 200, and 0.33 and up for the screens before it. A shot at
    /// a higher Resolution Scale is averaged down to the reference's size first.
    fn off_title(&self, shot: &Path) -> f64 {
        let (w, h) = (self.title.width(), self.title.height());
        let shot = image::open(shot).unwrap().into_rgb8();
        let shot = match shot.dimensions() {
            at if at == (w, h) => shot,
            _ => image::imageops::thumbnail(&shot, w, h),
        };
        let shot = Picture::from_rgb8(w, h, shot.into_raw()).unwrap();
        flip(&self.title, &shot, &AROUND_THE_LOGO).unwrap()
    }

    /// Looks every [`LOOK_EVERY`] flips until the title is up, and leaves the
    /// run paused on it.
    fn to_title(&self, session: &mut Session) -> u64 {
        let out = session.out_dir().to_path_buf();
        let control = session.control();
        let mut at = control.wait_rendering(STEP).unwrap().frames;
        while at < TITLE_BY {
            at = control.pause_at(at + LOOK_EVERY, STEP).unwrap().frames;
            let off = self.off_title(&control.screenshot(&out, STEP).unwrap().path);
            println!("flip {at}: {off:.3} from the title");
            if off <= TITLE_BOUND {
                return at;
            }
        }
        panic!("no title screen by flip {TITLE_BY}");
    }
}

const LOOK_EVERY: u64 = 200;
const TITLE_BY: u64 = 6000;
const TITLE_BOUND: f64 = 0.25;
/// All of a 1280x720 shot but the box the logo is in.
const AROUND_THE_LOGO: [Mask; 3] = [
    Mask {
        x: 0,
        y: 0,
        w: 220,
        h: 720,
    },
    Mask {
        x: 1060,
        y: 0,
        w: 220,
        h: 720,
    },
    Mask {
        x: 220,
        y: 460,
        w: 840,
        h: 260,
    },
];

/// One emulator on the Mac at a time, whoever started it.
fn wait_for_no_other_emulator() {
    let started = Instant::now();
    loop {
        let running = Command::new("/usr/bin/pgrep")
            .args(["-x", "rpcs3"])
            .output()
            .unwrap();
        if running.stdout.is_empty() {
            return;
        }
        let pids = String::from_utf8_lossy(&running.stdout)
            .trim()
            .replace('\n', " ");
        assert!(
            started.elapsed() < OTHERS_GET,
            "an rpcs3 that isn't this test's is still running (pid {pids})"
        );
        println!("waiting: an rpcs3 that isn't this test's is running (pid {pids})");
        std::thread::sleep(Duration::from_secs(15));
    }
}

const OTHERS_GET: Duration = Duration::from_secs(30 * 60);

/// The end every test wants: stopped when asked, the real folders as they were.
fn end(session: Session) {
    let pid = session.pid();
    let ended = session.end().unwrap();
    assert_eq!(ended.shutdown, ShutdownPath::Graceful);
    assert!(ended.real_entries > 0);
    // SAFETY: signal 0 sends nothing.
    assert_eq!(unsafe { libc::kill(pid as i32, 0) }, -1, "pid {pid} stayed");
    println!(
        "ended; the real folders: {} entries, unchanged",
        ended.real_entries
    );
}

/// Waits for the counter to pass `flip` on a running emulator.
fn runs_past(control: &Control, flip: u64) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let state = control.state().unwrap();
        if state.status == "running" && state.frames > flip {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "stuck short of {flip}: {state:?}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn picture(control: &Control, out: &Path) -> (u64, Picture) {
    let shot = control.screenshot(out, STEP).unwrap();
    (shot.flip, Picture::load(&shot.path).unwrap())
}

/// Removed when the test ends, passed or not.
struct FreshHome(PathBuf);

impl Drop for FreshHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "boots the harness emulator"]
fn a_fresh_home_boots_to_the_title() {
    let Some(live) = Live::take() else { return };
    let root = live.out.join(format!("fresh-home-{}", std::process::id()));
    let _gone_after = FreshHome(root.clone());
    let fresh = home::init(
        &root,
        &live.real,
        &InitOptions {
            dump: live.home.dump().to_path_buf(),
            firmware_from: live.home.config_dir(),
            gdb_port: live.home.gdb_port(),
        },
    )
    .unwrap();
    let mut session = live.boot(&fresh, &live.options());
    let started = Instant::now();
    let at = live.to_title(&mut session);
    println!(
        "the title at flip {at}, {:.0} s after the socket",
        started.elapsed().as_secs_f32()
    );
    end(session);
    // What a boot writes into a home mustn't be what the next one refuses.
    HarnessHome::open(&root)
        .unwrap()
        .check_isolated(&live.real)
        .unwrap();
}

#[test]
#[ignore = "boots the harness emulator"]
fn a_pause_holds_its_frame_and_a_resume_moves_on() {
    let Some(live) = Live::take() else { return };
    let mut session = live.boot(&live.home, &live.options());
    let control = session.control();
    let target = control.wait_rendering(STEP).unwrap().frames + 90;
    let paused = control.pause_at(target, STEP).unwrap();
    assert_eq!(
        (paused.status.as_str(), paused.frames),
        ("paused", target),
        "paused on the flip asked for"
    );
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(control.state().unwrap(), paused, "it moved while paused");
    }
    // From a pause, to the very next flip.
    let next = control.pause_at(target + 1, STEP).unwrap();
    assert_eq!((next.status.as_str(), next.frames), ("paused", target + 1));
    control.resume().unwrap();
    runs_past(&control, target + 60);
    let refused = Client::new(session.socket())
        .send(Verb::PauseAt(target))
        .unwrap_err();
    assert_eq!(refusal(&refused), Some(Refusal::Past), "{refused:#}");
    end(session);
}

fn refusal(error: &anyhow::Error) -> Option<Refusal> {
    error
        .downcast_ref::<ReplyError>()
        .and_then(ReplyError::refusal)
}

#[test]
#[ignore = "boots the harness emulator"]
fn two_shots_of_one_paused_frame_are_the_same_picture() {
    let Some(live) = Live::take() else { return };
    let mut session = live.boot(&live.home, &live.options());
    let at = live.to_title(&mut session);
    let out = session.out_dir().to_path_buf();
    let control = session.control();
    let (first_flip, first) = picture(&control, &out);
    let (second_flip, second) = picture(&control, &out);
    assert_eq!((first_flip, second_flip), (at, at));
    // Equal is every pixel's RGB. The files differ (the PNG holds its time).
    assert_eq!(differing_pixels(&first, &second, &[]).unwrap(), 0);
    // The title moves, so the comparison above could have failed.
    control.pause_at(at + 1, STEP).unwrap();
    let (next_flip, next) = picture(&control, &out);
    assert_eq!(next_flip, at + 1);
    let moved = differing_pixels(&first, &next, &[]).unwrap();
    println!("the next flip's picture differs in {moved} pixels");
    assert!(
        moved > 0,
        "nothing moved between flips {at} and {next_flip}"
    );
    end(session);
}

/// BD.1: the picture is taken ahead of the output stretch, so its size is the
/// size of the frame the game's passes drew into.
#[test]
#[ignore = "boots the harness emulator"]
fn the_resolution_scale_sets_the_size_of_the_titles_held_frame() {
    let Some(live) = Live::take() else { return };
    for (percent, size) in [(100, (1280, 720)), (200, (2560, 1440))] {
        let opts = BootOptions {
            video: VideoSettings {
                scale: Some(ResolutionScale::new(percent).unwrap()),
                ..VideoSettings::default()
            },
            ..live.options()
        };
        let mut session = live.boot(&live.home, &opts);
        let at = live.to_title(&mut session);
        let out = session.out_dir().to_path_buf();
        let (flip, shot) = picture(&session.control(), &out);
        println!("scale {percent}, title at flip {at}: {shot:?}");
        assert_eq!(flip, at, "the frame held");
        assert_eq!((shot.width(), shot.height()), size, "at scale {percent}");
        end(session);
    }
}

/// PINE's title id, status and nothing else: no address is read here.
#[test]
#[ignore = "boots the harness emulator"]
fn pine_names_the_title_the_dumps_sfo_does() {
    let Some(live) = Live::take() else { return };
    let sfo = std::fs::read(live.home.dump().join("PS3_GAME/PARAM.SFO")).unwrap();
    let sfo = ParamSfo::parse(&sfo).unwrap();
    let mut session = live.boot(&live.home, &live.options());
    let control = session.control();
    let at = control.wait_rendering(STEP).unwrap().frames + 60;
    control.pause_at(at, STEP).unwrap();
    assert_eq!(session.pine_status().unwrap(), EmuStatus::Paused);
    assert_eq!(session.pine_title_id().unwrap(), sfo.title_id().unwrap());
    println!("PINE: {}", session.pine_version().unwrap());
    // With its connection still open: the end drops it first, or the stop would
    // hang on it.
    end(session);
}

/// Every state differs from the one before it in a word or a stick, and no
/// button here does anything on the title.
const PADS: &str = "(
    steps: [
        (at: 0, pads: {0: (), 1: (right: (x: 201, y: 202))}),
        (at: 5, pads: {0: (buttons: [LeftThumb], left: (x: 11, y: 22), right: (x: 33, y: 44))}),
        (at: 9, pads: {1: (buttons: [RightThumb], left: (x: 55, y: 66))}),
        (at: 14, pads: {0: (buttons: [RightThumb])}),
        (at: 20, pads: {0: (), 1: ()}),
    ],
)";

#[test]
#[ignore = "boots the harness emulator"]
fn a_pad_scripts_presses_read_back_on_the_frames_they_were_set_for() {
    let Some(live) = Live::take() else { return };
    let mut session = live.boot(&live.home, &live.options());
    let paused = live.to_title(&mut session);
    let client = Client::new(session.socket());
    let control = session.control();
    let script = InputScript::from_ron(PADS).unwrap();
    let base = paused + 1;
    assert_eq!(control.load_pads(&script, base).unwrap(), 7);
    let last = base + script.last_offset() + 10;
    control.pause_at(last, STEP).unwrap();

    let stick = |x, y| Stick { x, y };
    let pad = |digital1, left, right| Ds3Pad {
        digital1,
        digital2: 0,
        left,
        right,
    };
    let rest = Stick::CENTRED;
    let entries: [&[(u64, Ds3Pad)]; 2] = [
        &[
            (0, Ds3Pad::REST),
            (5, pad(0x02, stick(11, 22), stick(33, 44))),
            (14, pad(0x04, rest, rest)),
            (20, Ds3Pad::REST),
        ],
        &[
            (0, pad(0, rest, stick(201, 202))),
            (9, pad(0x04, stick(55, 66), rest)),
            (20, Ds3Pad::REST),
        ],
    ];
    for (port, entries) in (0u8..).zip(entries) {
        // The flip before the script had the host's input, a pad at rest.
        let before = read(&client, port, paused - 1);
        assert!(before.is_none_or(|r| r.pad == Ds3Pad::REST), "{before:?}");
        // The guest doesn't read every flip: the ones it did must hold their
        // entry in every read, and each entry must have been read.
        let mut seen = vec![0; entries.len()];
        for flip in base..last {
            let n = entries
                .iter()
                .rposition(|(at, _)| base + at <= flip)
                .unwrap();
            let Some(got) = read(&client, port, flip) else {
                println!("port {port}: no read in flip {flip}");
                continue;
            };
            assert_eq!(got.flip, flip);
            assert_eq!(got.pad, entries[n].1, "port {port} at flip {flip}");
            assert_eq!(got.differ, 0, "port {port} at flip {flip}: {got:?}");
            seen[n] += 1;
        }
        println!("port {port}: flips read under each entry: {seen:?}");
        assert!(seen.iter().all(|&n| n > 0), "port {port}: {seen:?}");
    }
    end(session);
}

/// The first read the guest made of `port` in `flip`, if it made one.
fn read(client: &Client, port: u8, flip: u64) -> Option<PadRead> {
    match client.send(Verb::PadState {
        port,
        flip: Some(flip),
    }) {
        Ok(Reply::PadRead(read)) => Some(read),
        Ok(other) => panic!("{other:?}"),
        Err(e) => {
            assert_eq!(refusal(&e), Some(Refusal::NoRead), "{e:#}");
            None
        }
    }
}

/// Boots `state` to its first pause. RPCS3 itself now and then kills the guest's
/// main thread as it loads a good state (openspec AZ.120: the same file loads on
/// the next try), so that one failure, known by its log line, is said and tried
/// again; anything else fails.
fn boot_state(live: &Live, state: &Path) -> Session {
    const TRIES: u32 = 4;
    let opts = BootOptions {
        savestate: Some(state.to_path_buf()),
        ..live.options()
    };
    for n in 1..=TRIES {
        let mut session = live.boot(&live.home, &opts);
        let restored = session.control().restored(STEP);
        let error = match restored {
            Ok(state) => {
                assert_eq!((state.status.as_str(), state.frames), ("paused", 2));
                return session;
            }
            Err(e) => format!("{e:#}"),
        };
        let log = std::fs::read(live.home.log()).unwrap();
        let log = String::from_utf8_lossy(&log);
        assert!(
            error.contains("RPCS3 reports frozen")
                && log.contains("lv2_lwmutex::try_own()")
                && log.contains("(PPU: _sys_lwcond_signal_all)"),
            "{error}"
        );
        println!("KNOWN FAILURE (AZ.120), load {n} of {TRIES}: {error}");
        end(session);
    }
    panic!("the state froze on each of {TRIES} loads");
}

#[test]
#[ignore = "boots the harness emulator"]
fn a_savestate_loads_in_a_later_session_on_the_frame_after_the_save() {
    let Some(live) = Live::take() else { return };
    let mut session = live.boot(&live.home, &live.options());
    let title = live.to_title(&mut session);
    let out = session.out_dir().to_path_buf();
    let control = session.control();
    let (_, earlier) = picture(&control, &out);
    control.pause_at(title + 30, STEP).unwrap();
    let (_, at_save) = picture(&control, &out);
    let saved = control.savestate(&out, STEP).unwrap();
    println!(
        "saved at flip {} after {} refusals: {}",
        saved.saved_at.frames,
        saved.refused,
        saved.path.display()
    );
    assert_eq!(
        (saved.rebooted.status.as_str(), saved.rebooted.frames),
        ("paused", 2)
    );
    let (_, reboot) = picture(&control, &out);
    end(session);

    let mut session = boot_state(&live, &saved.path);
    let out = session.out_dir().to_path_buf();
    let control = session.control();
    let (loaded_flip, loaded) = picture(&control, &out);
    // Start Paused holds a loaded state 2 flips in, so the picture is the save's
    // frame and 2 flips, not the save's frame. The save's own reboot stopped at
    // the same place: pixel for pixel the same picture.
    assert_eq!(loaded_flip, 2);
    assert_eq!(differing_pixels(&reboot, &loaded, &[]).unwrap(), 0);
    // And it is the saved moment and not another of the title's: far nearer to
    // the frame saved than to the one 30 flips before it.
    let near = flip(&at_save, &loaded, &[]).unwrap();
    let far = flip(&earlier, &loaded, &[]).unwrap();
    println!("FLIP from the frame saved {near:.4}, from 30 flips before it {far:.4}");
    assert!(near * 1.5 < far, "{near} {far}");
    control.resume().unwrap();
    runs_past(&control, 62);
    end(session);
}

/// H3, the one thing that keeps a failing emulator's box off the desktop, on the
/// path that would start a second `rpcs3 --error` (openspec AZ.61). The gate is
/// on. Never run this with it off.
#[test]
#[ignore = "boots the harness emulator"]
fn a_fatal_error_ends_the_emulator_and_leaves_nothing() {
    let Some(live) = Live::take() else { return };
    let state = live.out.join("made-up.SAVESTAT.zst");
    std::fs::write(&state, b"not a savestate").unwrap();
    // Whatever kills it, H3 has to take it. It isn't always the state: a refused
    // CoreMIDI client got there first in 4 runs of 16 (openspec AZ.123). That one,
    // known by its line, is said and the state booted again.
    const TRIES: u32 = 6;
    for n in 1..=TRIES {
        let (said, log) = dies_booting(&live, &state);
        let aborted = log.contains("RPCS3 has abnormally terminated");
        if log.contains("SYS: Booting savestate from command line") && !aborted {
            return;
        }
        assert!(
            said.contains("MidiInCore::initialize: error creating OS-X MIDI client"),
            "it never came to the state, and MIDI isn't why"
        );
        println!("KNOWN FAILURE (AZ.123), boot {n} of {TRIES}: MIDI got there first");
    }
    panic!("none of {TRIES} boots came to the state");
}

/// Boots `state`, which has to end in a fatal error H3 took with nothing left
/// running. The emulator's stderr and its log.
fn dies_booting(live: &Live, state: &Path) -> (String, String) {
    let started = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_emu-harness"))
        .args(["boot", "--savestate"])
        .arg(state)
        .args(["--stall-secs", "60"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("HARNESS_EXE", &live.exe)
        .env("HARNESS_HOME", live.home.root())
        .env("HARNESS_OUT_DIR", &live.out)
        .spawn()
        .unwrap();
    // `boot` ends its session when this closes: only if the emulator is still
    // there after two minutes.
    let stdin = child.stdin.take();
    let (done, ended) = std::sync::mpsc::channel::<()>();
    let hold = std::thread::spawn(move || {
        let _ = ended.recv_timeout(Duration::from_secs(120));
        drop(stdin);
    });
    let run = child.wait_with_output().unwrap();
    let _ = done.send(());
    hold.join().unwrap();
    let said = String::from_utf8_lossy(&run.stderr).into_owned();
    println!(
        "failed after {:.1} s:\n{said}",
        started.elapsed().as_secs_f32()
    );
    assert!(!run.status.success());
    assert!(said.contains("the emulator exited"), "it stalled instead");
    let log = std::fs::read(live.home.log()).unwrap();
    let log = String::from_utf8_lossy(&log);
    // H3 says it in both places.
    let why = log
        .lines()
        .find_map(|l| l.split_once("Harness: fatal error, exiting: "))
        .expect("H3 didn't take it")
        .1;
    let on_stderr = format!("RPCS3: {why}");
    assert!(said.lines().any(|l| l == on_stderr), "not on stderr: {why}");
    // Whoever outlived it has lost its parent. Another lane may have started the
    // same binary by now; that one still has its own.
    let left = Command::new("/usr/bin/pgrep")
        .args(["-P", "1", "-f", live.exe.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(left.stdout.is_empty(), "an emulator process stayed");
    (said, log.into_owned())
}

/// The gate test, last by its name. Without the variable H3 is off too, so a
/// failing emulator would put RPCS3's box on the desktop: each verb is sent
/// once, its refusal read, and the emulator ended. Nothing here may be able to
/// fail it, a cold compile included.
#[test]
#[ignore = "boots the harness emulator"]
fn without_the_variable_every_harness_verb_is_unknown() {
    let Some(live) = Live::take() else { return };
    let compiled = live.home.cache_dir().join("cache");
    assert!(
        std::fs::read_dir(&compiled).is_ok_and(|mut d| d.next().is_some()),
        "boot the home to its title once with the gate on first: this one mustn't compile"
    );
    let opts = BootOptions {
        gate_off: true,
        ..live.options()
    };
    let mut session = live.boot(&live.home, &opts);
    let client = Client::new(session.socket());
    let control = session.control();
    let at = control.wait_rendering(STEP).unwrap().frames;
    let verbs = [
        Verb::PauseAt(at + 100_000),
        Verb::Resume,
        Verb::RsxCap,
        Verb::Screenshot,
        Verb::SaveState,
        Verb::Pad {
            port: 0,
            flip: at + 100_000,
            pad: Ds3Pad::REST,
        },
        Verb::PadClear,
        Verb::PadState {
            port: 0,
            flip: None,
        },
    ];
    let answers = verbs.map(|v| (v, client.send(v)));
    for (verb, answer) in answers {
        let error = answer.expect_err(verb.name());
        assert_eq!(
            refusal(&error),
            Some(Refusal::UnknownCmd),
            "{}: {error:#}",
            verb.name()
        );
        println!("{}: unknown_cmd", verb.name());
    }
    // The product's own verb still answers, and the run went on untouched.
    let state = control.state().unwrap();
    runs_past(&control, state.frames + 30);
    end(session);
}
