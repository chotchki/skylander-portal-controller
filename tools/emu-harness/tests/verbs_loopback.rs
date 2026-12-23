//! H1's verbs against an in-process fake of P1's listener with the harness series
//! in it (`rpcs3-patches/harness/0001`, `sky_harness_handle`): same checks in the
//! same order, same reply strings, same gate. It pins the wire, not the C++.
//!
//! The fake's clock is `STATE`: each one asked while running is one more flip.
//! What it writes for a screenshot, a capture or a savestate is made-up text.

#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use skylander_emu_harness::client::Client;
use skylander_emu_harness::control::Control;
use skylander_emu_harness::verbs::{Refusal, Reply, ReplyError, Verb};
use skylander_rpcs3_control::ipc::IpcPortalDriver;

/// Ends as a PNG does, which is what says a shot is whole.
const SHOT: &[u8] = b"made-up screenshot bytes\n\0\0\0\0IEND\xae\x42\x60\x82";
const STATE_BYTES: &[u8] = b"made-up savestate bytes\n";
const CAPTURE: &[u8] = b"made-up capture bytes\n";

const VERBS: [Verb; 5] = [
    Verb::PauseAt(500),
    Verb::Resume,
    Verb::RsxCap,
    Verb::Screenshot,
    Verb::SaveState,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Running,
    Paused,
    Stopped,
}

struct Emu {
    /// `SKYLANDER_HARNESS=1` in the emulator's environment.
    gate: bool,
    renderer: bool,
    status: Status,
    /// The display engine's flip counter.
    frames: u64,
    /// `g_harness_pause_at_flip`.
    pause_at: u64,
    capture_asked: bool,
    shot_pending: bool,
    /// Off: no present ever takes a screenshot request.
    presents: bool,
    /// How many `RECONNECT`s came.
    reconnects: u32,
    /// On: `SAVESTATE` answers `OK` and the emulator turns it down in its log.
    turns_saves_down: bool,
    /// The emulator's data folder.
    dir: PathBuf,
}

impl Emu {
    fn write(&self, folder: &str, name: &str, bytes: &[u8]) {
        let dir = self.dir.join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), bytes).unwrap();
    }

    fn flip(&mut self) {
        if self.status != Status::Running {
            return;
        }
        if std::mem::take(&mut self.capture_asked) {
            self.write("captures", "FAKE00000_1_capture.rrc.gz", CAPTURE);
            self.status = Status::Paused;
        }
        self.frames += 1;
        if self.pause_at != 0 && self.frames >= self.pause_at {
            if self.frames == self.pause_at {
                self.status = Status::Paused;
            }
            self.pause_at = 0;
        }
    }

    /// `sky_parse_flip`.
    fn parse_flip(arg: &str) -> Option<u64> {
        if arg.is_empty() || arg.len() > 19 || !arg.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        arg.parse().ok()
    }

    /// `sky_harness_handle`; `None` for a word that isn't one of its verbs.
    fn harness(&mut self, cmd: &str, arg: &str) -> Option<String> {
        let reply = match cmd {
            "PAUSE_AT" => match Self::parse_flip(arg) {
                None | Some(0) => "ERR bad_flip".into(),
                Some(_) if !self.renderer => "ERR no_renderer".into(),
                Some(at) if at <= self.frames => "ERR past".into(),
                Some(at) => {
                    self.pause_at = at;
                    "OK".into()
                }
            },
            "RESUME" => {
                if self.status != Status::Paused {
                    "ERR not_paused".into()
                } else {
                    self.status = Status::Running;
                    "OK".into()
                }
            }
            "RSXCAP" => {
                if !self.renderer {
                    "ERR no_renderer".into()
                } else if std::mem::replace(&mut self.capture_asked, true) {
                    "ERR busy".into()
                } else {
                    "OK".into()
                }
            }
            "SCREENSHOT" => {
                if !self.renderer {
                    "ERR no_renderer".into()
                } else if self.shot_pending {
                    "ERR busy".into()
                } else if !self.presents {
                    "ERR timeout".into()
                } else {
                    self.write("screenshots/FAKE00000", "FAKE00000_screenshot_1.png", SHOT);
                    format!("OK flip={}", self.frames)
                }
            }
            "SAVESTATE" => {
                if self.status == Status::Stopped {
                    "ERR not_running".into()
                } else if self.turns_saves_down {
                    self.write(
                        "logs",
                        "RPCS3.log",
                        b"E SYS: Failed to savestate: made up\n",
                    );
                    "OK".into()
                } else {
                    self.write(
                        "savestates/FAKE00000",
                        "FAKE00000_1.SAVESTAT.zst",
                        STATE_BYTES,
                    );
                    // The reboot from the state holds at Start Paused's 2 flips.
                    self.status = Status::Paused;
                    self.frames = 2;
                    self.pause_at = 0;
                    self.capture_asked = false;
                    "OK".into()
                }
            }
            _ => return None,
        };
        Some(reply)
    }

    /// `sky_ipc_handle`: the one product verb the tests need, then the harness's
    /// behind the gate, then P1's refusal.
    fn handle(&mut self, line: &str) -> String {
        let line = line.trim_end_matches(['\r', ' ']);
        let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
        if cmd == "STATE" {
            self.flip();
            let status = match self.status {
                Status::Running => "running",
                Status::Paused => "paused",
                Status::Stopped => "stopped",
            };
            return format!(
                "OK status={status} frames={} progr=8/8 seg=4/4",
                self.frames
            );
        }
        if cmd == "RECONNECT" {
            self.reconnects += 1;
            return "OK".into();
        }
        match self.gate.then(|| self.harness(cmd, arg)).flatten() {
            Some(reply) => reply,
            None => "ERR unknown_cmd".into(),
        }
    }
}

struct Fake {
    socket: PathBuf,
    emu: Arc<Mutex<Emu>>,
    /// Holds the socket and everything the fake writes; removed on drop.
    dir: tempfile::TempDir,
}

impl Fake {
    fn start(gate: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let emu = Arc::new(Mutex::new(Emu {
            gate,
            renderer: true,
            status: Status::Running,
            frames: 100,
            pause_at: 0,
            capture_asked: false,
            shot_pending: false,
            presents: true,
            reconnects: 0,
            turns_saves_down: false,
            dir: dir.path().to_path_buf(),
        }));
        let socket = dir.path().join("ipc.sock");
        let shared = Arc::clone(&emu);
        serve(&socket, move |stream| {
            let mut writer = stream.try_clone().unwrap();
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                let reply = shared.lock().unwrap().handle(&line);
                // P1's pushes interleave with replies.
                let pushed = format!(
                    "HB status=running frames=1 progr=8/8 seg=0/0\nPE cmd=status\n{reply}\n"
                );
                if writer.write_all(pushed.as_bytes()).is_err() {
                    break;
                }
            }
        });
        Fake { socket, emu, dir }
    }

    fn client(&self) -> Client {
        Client::new(&self.socket).with_timeout(Duration::from_secs(5))
    }

    fn set(&self, change: impl FnOnce(&mut Emu)) {
        change(&mut self.emu.lock().unwrap());
    }

    fn written(&self, path: &str) -> Vec<u8> {
        std::fs::read(self.dir.path().join(path)).unwrap()
    }

    fn control(&self) -> Control {
        Control::new(
            &self.socket,
            self.dir.path(),
            &self.dir.path().join("logs/RPCS3.log"),
        )
    }

    /// The product's own driver, on the same socket.
    fn state(&self) -> (String, u64) {
        let state = IpcPortalDriver::with_path(&self.socket)
            .with_timeout(Duration::from_secs(5))
            .read_state()
            .unwrap();
        (state.status, state.frames)
    }
}

/// Bind before returning, so a client can't lose the race; a thread a connection.
fn serve(socket: &Path, conn: impl Fn(UnixStream) + Clone + Send + 'static) {
    let listener = UnixListener::bind(socket).unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { break };
            let conn = conn.clone();
            thread::spawn(move || conn(stream));
        }
    });
}

fn refusal(result: anyhow::Result<Reply>) -> Refusal {
    let error = result.expect_err("expected a refusal");
    error
        .downcast_ref::<ReplyError>()
        .and_then(ReplyError::refusal)
        .unwrap_or_else(|| panic!("not a refusal: {error:#}"))
}

/// One raw line and its reply line, pushes skipped, for what the codec can't send.
fn ask(socket: &Path, line: &str) -> String {
    let mut stream = UnixStream::connect(socket).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(format!("{line}\n").as_bytes()).unwrap();
    BufReader::new(stream)
        .lines()
        .map(Result::unwrap)
        .find(|l| !l.starts_with("HB ") && !l.starts_with("PE "))
        .unwrap()
}

#[test]
fn a_pause_lands_on_its_flip_and_the_shot_names_it() {
    let fake = Fake::start(true);
    let client = fake.client();
    assert_eq!(client.send(Verb::PauseAt(103)).unwrap(), Reply::Done);
    assert_eq!(fake.state(), ("running".into(), 101));
    assert_eq!(fake.state(), ("running".into(), 102));
    assert_eq!(fake.state(), ("paused".into(), 103));
    assert_eq!(fake.state(), ("paused".into(), 103));

    assert_eq!(
        client.send(Verb::Screenshot).unwrap(),
        Reply::Shot { flip: 103 }
    );
    assert_eq!(
        fake.written("screenshots/FAKE00000/FAKE00000_screenshot_1.png"),
        SHOT
    );

    assert_eq!(client.send(Verb::Resume).unwrap(), Reply::Done);
    assert_eq!(fake.state(), ("running".into(), 104));
}

#[test]
fn a_target_the_counter_jumps_over_is_dropped() {
    let fake = Fake::start(true);
    assert_eq!(fake.client().send(Verb::PauseAt(103)).unwrap(), Reply::Done);
    // One flip can advance the counter by more than 1.
    fake.set(|e| e.frames = 103);
    assert_eq!(fake.state(), ("running".into(), 104));
    assert_eq!(fake.state(), ("running".into(), 105));
}

#[test]
fn a_capture_is_written_and_pauses() {
    let fake = Fake::start(true);
    assert_eq!(fake.client().send(Verb::RsxCap).unwrap(), Reply::Done);
    assert_eq!(fake.state().0, "paused");
    assert_eq!(fake.written("captures/FAKE00000_1_capture.rrc.gz"), CAPTURE);
}

#[test]
fn a_savestate_writes_its_file_and_holds_the_reboot() {
    let fake = Fake::start(true);
    assert_eq!(fake.client().send(Verb::SaveState).unwrap(), Reply::Done);
    assert_eq!(
        fake.written("savestates/FAKE00000/FAKE00000_1.SAVESTAT.zst"),
        STATE_BYTES
    );
    assert_eq!(fake.state(), ("paused".into(), 2));
}

#[test]
fn every_refusal_reaches_the_client() {
    type Setup = fn(&mut Emu);
    let cases: [(Verb, Refusal, Setup); 10] = [
        (Verb::PauseAt(0), Refusal::BadFlip, |_| {}),
        (Verb::PauseAt(500), Refusal::NoRenderer, |e| {
            e.renderer = false
        }),
        // The counter is at the target already.
        (Verb::PauseAt(100), Refusal::Past, |_| {}),
        (Verb::Resume, Refusal::NotPaused, |_| {}),
        (Verb::RsxCap, Refusal::Busy, |e| e.capture_asked = true),
        (Verb::RsxCap, Refusal::NoRenderer, |e| e.renderer = false),
        (Verb::Screenshot, Refusal::Busy, |e| e.shot_pending = true),
        (Verb::Screenshot, Refusal::NoRenderer, |e| {
            e.renderer = false
        }),
        (Verb::Screenshot, Refusal::Timeout, |e| e.presents = false),
        (Verb::SaveState, Refusal::NotRunning, |e| {
            e.status = Status::Stopped
        }),
    ];
    for (verb, expected, setup) in cases {
        let fake = Fake::start(true);
        fake.set(setup);
        assert_eq!(refusal(fake.client().send(verb)), expected, "{verb:?}");
    }
    // Every refusal the codec allows a verb is one the fake just gave it.
    for verb in VERBS {
        for r in verb.refusals() {
            assert!(
                cases
                    .iter()
                    .any(|(v, got, _)| v.name() == verb.name() && got == r),
                "{verb:?} {r:?}"
            );
        }
    }
}

#[test]
fn a_flip_the_emulator_cannot_read_is_bad_flip() {
    let fake = Fake::start(true);
    for arg in [
        "",
        " x",
        " -1",
        " 12a",
        " 1 2",
        " 12345678901234567890",
        " 0",
    ] {
        assert_eq!(
            ask(&fake.socket, &format!("PAUSE_AT{arg}")),
            "ERR bad_flip",
            "{arg:?}"
        );
    }
}

#[test]
fn without_the_variable_every_verb_is_unknown_cmd() {
    let fake = Fake::start(false);
    let client = fake.client();
    for verb in VERBS {
        assert_eq!(refusal(client.send(verb)), Refusal::UnknownCmd, "{verb:?}");
        // Byte for byte what P1 says to a word it doesn't know.
        assert_eq!(
            ask(&fake.socket, verb.encode().trim_end()),
            "ERR unknown_cmd"
        );
    }
    assert_eq!(ask(&fake.socket, "NO_SUCH_VERB"), "ERR unknown_cmd");
    // Nothing happened, and the product's verbs still answer.
    assert_eq!(fake.state(), ("running".into(), 101));
    assert!(
        std::fs::read_dir(fake.dir.path())
            .unwrap()
            .all(|e| e.unwrap().file_name() == "ipc.sock")
    );
}

/// A server that reads the request, writes `reply` and then holds the
/// connection for `hold`.
fn scripted(reply: &'static str, hold: Duration) -> (tempfile::TempDir, Client) {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("ipc.sock");
    serve(&socket, move |stream| {
        let mut writer = stream.try_clone().unwrap();
        let mut request = String::new();
        BufReader::new(stream).read_line(&mut request).unwrap();
        let _ = writer.write_all(reply.as_bytes());
        thread::sleep(hold);
    });
    let client = Client::new(&socket).with_timeout(Duration::from_millis(300));
    (dir, client)
}

fn failure(reply: &'static str, hold: Duration) -> String {
    let (_dir, client) = scripted(reply, hold);
    format!("{:#}", client.send(Verb::Resume).expect_err(reply))
}

#[test]
fn a_reply_cut_off_before_its_newline_is_not_a_reply() {
    let error = failure("OK", Duration::ZERO);
    assert!(error.contains("cut off"), "{error}");
}

#[test]
fn a_connection_closed_without_a_reply_fails() {
    let error = failure("", Duration::ZERO);
    assert!(error.contains("closed before a reply"), "{error}");
}

#[test]
fn a_silent_connection_fails() {
    let error = failure("", Duration::from_secs(5));
    assert!(error.contains("read IPC reply"), "{error}");
}

#[test]
fn a_connection_that_only_pushes_fails() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("ipc.sock");
    serve(&socket, |mut stream| {
        // Stops by itself well after the client has to have given up.
        for _ in 0..200 {
            if stream.write_all(b"PE cmd=status\n").is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    });
    let client = Client::new(&socket).with_timeout(Duration::from_millis(300));
    let error = format!("{:#}", client.send(Verb::Resume).unwrap_err());
    assert!(error.contains("only pushes"), "{error}");
}

const STEP: Duration = Duration::from_secs(5);

#[test]
fn the_pause_step_lands_on_its_flip_or_says_it_went_by() {
    let fake = Fake::start(true);
    let control = fake.control();
    assert_eq!(control.pause_at(105, STEP).unwrap().frames, 105);
    // At a pause: the next target goes in, then the run is resumed.
    assert_eq!(control.pause_at(108, STEP).unwrap().frames, 108);

    let fake = Fake::start(true);
    let jumping = Arc::clone(&fake.emu);
    thread::spawn(move || {
        while jumping.lock().unwrap().pause_at == 0 {
            thread::sleep(Duration::from_millis(1));
        }
        jumping.lock().unwrap().frames = 200;
    });
    let err = fake.control().pause_at(103, STEP).unwrap_err().to_string();
    assert!(err.contains("went by"), "{err}");
}

#[test]
fn the_shot_and_the_state_steps_copy_what_the_emulator_wrote() {
    let fake = Fake::start(true);
    let out = tempfile::tempdir().unwrap();
    let control = fake.control();
    let shot = control.screenshot(out.path(), STEP).unwrap();
    assert_eq!(shot.flip, 100);
    assert_eq!(
        shot.path,
        out.path()
            .canonicalize()
            .unwrap()
            .join("FAKE00000_screenshot_1.png")
    );
    assert_eq!(std::fs::read(&shot.path).unwrap(), SHOT);

    let saved = control.savestate(out.path(), STEP).unwrap();
    assert_eq!(std::fs::read(&saved.path).unwrap(), STATE_BYTES);
    assert_eq!(saved.rebooted.frames, 2);
    assert_eq!(fake.emu.lock().unwrap().reconnects, 1);
}

#[test]
fn a_savestate_the_emulator_turns_down_says_so_at_once() {
    let fake = Fake::start(true);
    fake.set(|e| e.turns_saves_down = true);
    let out = tempfile::tempdir().unwrap();
    let start = std::time::Instant::now();
    let err = fake
        .control()
        .savestate(out.path(), STEP)
        .unwrap_err()
        .to_string();
    assert!(err.contains("turned the savestate down"), "{err}");
    assert!(start.elapsed() < STEP, "waited out the stall instead");
}
