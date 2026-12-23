//! The harness verbs against an in-process fake of P1's listener with the harness
//! series in it (`rpcs3-patches/harness/`, `sky_harness_handle` and
//! `sky_harness_pad_handle`): same checks in the same order, same reply strings,
//! same gate. It pins the wire, not the C++.
//!
//! The fake's clock is `STATE`: each one asked while running is one more flip,
//! in which its guest reads pads 0 and 1 once each.
//! What it writes for a screenshot, a capture or a savestate is made-up text.

#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use common::{World, put};
use skylander_emu_harness::client::Client;
use skylander_emu_harness::control::Control;
use skylander_emu_harness::home::{HomeLock, SESSION};
use skylander_emu_harness::pad::{Ds3Pad, InputScript, Stick};
use skylander_emu_harness::verbs::{PadRead, Refusal, Reply, ReplyError, Verb};
use skylander_rpcs3_control::ipc::IpcPortalDriver;

/// Ends as a PNG does, which is what says a shot is whole.
const SHOT: &[u8] = b"made-up screenshot bytes\n\0\0\0\0IEND\xae\x42\x60\x82";
const STATE_BYTES: &[u8] = b"made-up savestate bytes\n";
const CAPTURE: &[u8] = b"made-up capture bytes\n";

const VERBS: [Verb; 8] = [
    Verb::PauseAt(500),
    Verb::Resume,
    Verb::RsxCap,
    Verb::Screenshot,
    Verb::SaveState,
    Verb::Pad {
        port: 0,
        flip: 500,
        pad: Ds3Pad::REST,
    },
    Verb::PadClear,
    Verb::PadState {
        port: 0,
        flip: None,
    },
];

const PAD_HISTORY: u64 = 4096;
const PAD_MAX_ENTRIES: usize = 1 << 16;

/// One port of `g_harness_pad`.
#[derive(Default)]
struct Port {
    schedule: BTreeMap<u64, Ds3Pad>,
    /// By `flip % 4096`: the flip and what its one read got.
    history: BTreeMap<u64, (u64, Ds3Pad)>,
    last_flip: Option<u64>,
}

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
    pads: [Port; 2],
    /// Every request line that reached the harness verbs' gate.
    received: Vec<String>,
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
        for port in &mut self.pads {
            // With no entry at or before this flip it's the host's input: nobody
            // is at the fake's.
            let pad = port
                .schedule
                .range(..=self.frames)
                .next_back()
                .map_or(Ds3Pad::REST, |(_, pad)| *pad);
            port.history
                .insert(self.frames % PAD_HISTORY, (self.frames, pad));
            port.last_flip = Some(self.frames);
        }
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

    /// `sky_parse_num`.
    fn parse_num(arg: &str, base: u32, digits: usize, max: u32) -> Option<u32> {
        if arg.is_empty() || arg.len() > digits || !arg.chars().all(|c| c.is_digit(base)) {
            return None;
        }
        u32::from_str_radix(arg, base).ok().filter(|v| *v <= max)
    }

    /// `sky_harness_pad_handle`; `None` for a word that isn't one of its verbs.
    fn pad(&mut self, cmd: &str, arg: &str) -> Option<String> {
        let words: Vec<&str> = arg.split(' ').collect();
        let reply = match cmd {
            "PAD" => self
                .pad_set(&words)
                .map_or_else(|reason| format!("ERR {reason}"), |()| "OK".into()),
            "PAD_CLEAR" => {
                if !arg.is_empty() {
                    "ERR bad_args".into()
                } else {
                    for port in &mut self.pads {
                        port.schedule.clear();
                    }
                    "OK".into()
                }
            }
            "PAD_STATE" => self
                .pad_state(if arg.is_empty() { &[] } else { &words })
                .unwrap_or_else(|reason| format!("ERR {reason}")),
            _ => return None,
        };
        Some(reply)
    }

    fn pad_set(&mut self, w: &[&str]) -> Result<(), &'static str> {
        if w.len() != 8 {
            return Err("bad_args");
        }
        let port = Self::parse_num(w[0], 10, 1, 1).ok_or("bad_port")?;
        let flip = Self::parse_flip(w[1])
            .filter(|f| *f != 0)
            .ok_or("bad_flip")?;
        let word = |s| Self::parse_num(s, 16, 4, 0xff).map(|v| v as u8);
        let (Some(digital1), Some(digital2)) = (word(w[2]), word(w[3])) else {
            return Err("bad_button");
        };
        let axis = |s| {
            Self::parse_num(s, 10, 3, 255)
                .map(|v| v as u8)
                .ok_or("bad_axis")
        };
        let pad = Ds3Pad {
            digital1,
            digital2,
            left: Stick {
                x: axis(w[4])?,
                y: axis(w[5])?,
            },
            right: Stick {
                x: axis(w[6])?,
                y: axis(w[7])?,
            },
        };
        if !self.renderer {
            return Err("no_renderer");
        }
        // This flip's reads may have happened, so it's past too.
        if flip <= self.frames {
            return Err("past");
        }
        let schedule = &mut self.pads[port as usize].schedule;
        if !schedule.contains_key(&flip) && schedule.len() >= PAD_MAX_ENTRIES {
            return Err("full");
        }
        schedule.insert(flip, pad);
        Ok(())
    }

    fn pad_state(&self, w: &[&str]) -> Result<String, &'static str> {
        if w.is_empty() || w.len() > 2 {
            return Err("bad_args");
        }
        let port = &self.pads[Self::parse_num(w[0], 10, 1, 1).ok_or("bad_port")? as usize];
        let flip = match w.get(1) {
            Some(arg) => Some(Self::parse_flip(arg).ok_or("bad_flip")?),
            None => port.last_flip,
        };
        let flip = flip.ok_or("no_read")?;
        let (_, pad) = port
            .history
            .get(&(flip % PAD_HISTORY))
            .filter(|(at, _)| *at == flip)
            .ok_or("no_read")?;
        Ok(format!(
            "OK flip={flip} reads=1 differ=0 d1={:02x} d2={:02x} lx={} ly={} rx={} ry={}",
            pad.digital1, pad.digital2, pad.left.x, pad.left.y, pad.right.x, pad.right.y
        ))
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
                    // A new emulation session drops the schedules and the reads.
                    self.pads = Default::default();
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
        self.received.push(line.to_owned());
        match self
            .gate
            .then(|| self.harness(cmd, arg).or_else(|| self.pad(cmd, arg)))
            .flatten()
        {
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
            pads: Default::default(),
            received: Vec::new(),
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
    fn pad(port: u8, flip: u64) -> Verb {
        Verb::Pad {
            port,
            flip,
            pad: Ds3Pad::REST,
        }
    }
    const STATE_0: Verb = Verb::PadState {
        port: 0,
        flip: None,
    };
    let cases: [(Verb, Refusal, Setup); 19] = [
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
        (pad(2, 500), Refusal::BadPort, |_| {}),
        (pad(0, 0), Refusal::BadFlip, |_| {}),
        (pad(0, 500), Refusal::NoRenderer, |e| e.renderer = false),
        // Behind the counter, and at it.
        (pad(0, 99), Refusal::Past, |_| {}),
        (pad(1, 100), Refusal::Past, |_| {}),
        (pad(0, 1_000_000), Refusal::Full, |e| {
            e.pads[0].schedule = (1..=PAD_MAX_ENTRIES as u64)
                .map(|f| (f, Ds3Pad::REST))
                .collect();
        }),
        (
            Verb::PadState {
                port: 2,
                flip: None,
            },
            Refusal::BadPort,
            |_| {},
        ),
        (
            Verb::PadState {
                port: 0,
                flip: Some(u64::MAX),
            },
            Refusal::BadFlip,
            |_| {},
        ),
        // The guest hasn't read anything yet.
        (STATE_0, Refusal::NoRead, |_| {}),
    ];
    // What the codec can't send: a word too wide, a missing or an extra field.
    let raw = [
        (Verb::PadClear, Refusal::BadArgs, "PAD_CLEAR 0"),
        (pad(0, 500), Refusal::BadArgs, "PAD 0 500 00 00 128 128 128"),
        (
            pad(0, 500),
            Refusal::BadButton,
            "PAD 0 500 100 00 128 128 128 128",
        ),
        (
            pad(0, 500),
            Refusal::BadButton,
            "PAD 0 500 00 0g 128 128 128 128",
        ),
        (
            pad(0, 500),
            Refusal::BadAxis,
            "PAD 0 500 00 00 128 128 128 256",
        ),
        (STATE_0, Refusal::BadArgs, "PAD_STATE"),
        (STATE_0, Refusal::BadArgs, "PAD_STATE 0 1 2"),
    ];
    for (verb, expected, line) in raw {
        let fake = Fake::start(true);
        assert!(verb.refusals().contains(&expected), "{line}");
        assert_eq!(
            ask(&fake.socket, line),
            format!("ERR {}", expected.wire()),
            "{line}"
        );
    }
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
                    .map(|(v, got, _)| (v, got))
                    .chain(raw.iter().map(|(v, got, _)| (v, got)))
                    .any(|(v, got)| v.name() == verb.name() && got == r),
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

// A made-up sequence.
const SCRIPT: &str = "(steps: [
    (at: 0, pads: {0: (left: (x: 10, y: 20), right: (x: 30, y: 40)), 1: ()}),
    (at: 2, pads: {1: (buttons: [South, Start])}),
    (at: 3, pads: {0: (buttons: [DPadLeft])}),
])";

/// Ask `STATE` until the fake's counter is at `flip`.
fn run_to(fake: &Fake, flip: u64) {
    for _ in 0..100 {
        if fake.state().1 >= flip {
            return;
        }
    }
    panic!("the fake never reached {flip}");
}

fn read(client: &Client, port: u8, flip: u64) -> PadRead {
    match client
        .send(Verb::PadState {
            port,
            flip: Some(flip),
        })
        .unwrap()
    {
        Reply::PadRead(read) => read,
        other => panic!("{other:?}"),
    }
}

fn holds(digital1: u8, digital2: u8, left: (u8, u8), right: (u8, u8)) -> Ds3Pad {
    Ds3Pad {
        digital1,
        digital2,
        left: Stick {
            x: left.0,
            y: left.1,
        },
        right: Stick {
            x: right.0,
            y: right.1,
        },
    }
}

#[test]
fn a_loaded_script_reads_back_frame_by_frame_and_clears() {
    let fake = Fake::start(true);
    let client = fake.client();
    let script = InputScript::from_ron(SCRIPT).unwrap();
    assert_eq!(client.send(Verb::PauseAt(102)).unwrap(), Reply::Done);
    run_to(&fake, 102);
    fake.set(|e| e.received.clear());

    assert_eq!(client.load_script(&script, 103).unwrap(), 4);
    fake.set(|e| {
        assert_eq!(
            e.received,
            [
                "PAD_CLEAR",
                "PAD 0 103 00 00 10 20 30 40",
                "PAD 0 106 80 00 128 128 128 128",
                "PAD 1 103 00 00 128 128 128 128",
                "PAD 1 105 08 40 128 128 128 128",
            ]
        );
    });

    assert_eq!(client.send(Verb::Resume).unwrap(), Reply::Done);
    run_to(&fake, 108);

    let first = holds(0, 0, (10, 20), (30, 40));
    let left = holds(0x80, 0, (128, 128), (128, 128));
    let pressed = holds(0x08, 0x40, (128, 128), (128, 128));
    // Flip 102 came before the script: the host's input.
    for (flip, port0, port1) in [
        (102, Ds3Pad::REST, Ds3Pad::REST),
        (103, first, Ds3Pad::REST),
        (104, first, Ds3Pad::REST),
        (105, first, pressed),
        (106, left, pressed),
        (108, left, pressed),
    ] {
        assert_eq!(read(&client, 0, flip).pad, port0, "port 0 at {flip}");
        assert_eq!(read(&client, 1, flip).pad, port1, "port 1 at {flip}");
    }
    let last = client
        .send(Verb::PadState {
            port: 0,
            flip: None,
        })
        .unwrap();
    assert_eq!(
        last,
        Reply::PadRead(PadRead {
            flip: 108,
            reads: 1,
            differ: 0,
            pad: left
        })
    );

    assert_eq!(client.send(Verb::PadClear).unwrap(), Reply::Done);
    run_to(&fake, 109);
    assert_eq!(read(&client, 0, 109).pad, Ds3Pad::REST);
    assert_eq!(read(&client, 1, 109).pad, Ds3Pad::REST);
    // What was read before the clear stays readable.
    assert_eq!(read(&client, 0, 108).pad, left);
}

#[test]
fn an_entry_on_the_next_flip_is_in_and_one_on_this_flip_is_past() {
    let fake = Fake::start(true);
    let client = fake.client();
    let at = |flip| Verb::Pad {
        port: 1,
        flip,
        pad: holds(1, 2, (3, 4), (5, 6)),
    };
    assert_eq!(refusal(client.send(at(100))), Refusal::Past);
    assert_eq!(client.send(at(101)).unwrap(), Reply::Done);
    run_to(&fake, 101);
    assert_eq!(read(&client, 1, 101).pad, holds(1, 2, (3, 4), (5, 6)));
    assert_eq!(read(&client, 0, 101).pad, Ds3Pad::REST);
}

#[test]
fn an_entry_on_a_taken_flip_replaces_it_even_in_a_full_schedule() {
    let fake = Fake::start(true);
    let client = fake.client();
    let at = |flip, pad| Verb::Pad { port: 0, flip, pad };
    fake.set(|e| {
        e.pads[0].schedule = (101..101 + PAD_MAX_ENTRIES as u64)
            .map(|f| (f, Ds3Pad::REST))
            .collect();
    });
    let pad = holds(1, 2, (3, 4), (5, 6));
    assert_eq!(refusal(client.send(at(1_000_000, pad))), Refusal::Full);
    assert_eq!(client.send(at(101, pad)).unwrap(), Reply::Done);
    run_to(&fake, 101);
    assert_eq!(read(&client, 0, 101).pad, pad);
}

#[test]
fn a_read_4096_flips_back_is_gone() {
    let fake = Fake::start(true);
    let client = fake.client();
    run_to(&fake, 101);
    fake.set(|e| (0..PAD_HISTORY - 1).for_each(|_| e.flip()));
    assert_eq!(read(&client, 0, 101).flip, 101);
    fake.set(Emu::flip);
    let gone = client.send(Verb::PadState {
        port: 0,
        flip: Some(101),
    });
    assert_eq!(refusal(gone), Refusal::NoRead);
}

#[test]
fn a_load_whose_clear_fails_too_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("ipc.sock");
    // The first PAD_CLEAR goes through, the PAD is refused, then nothing answers.
    let replies = Arc::new(Mutex::new(vec!["ERR past\n", "OK\n"]));
    serve(&socket, move |stream| {
        let mut request = String::new();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        reader.read_line(&mut request).unwrap();
        if let Some(reply) = replies.lock().unwrap().pop() {
            let _ = (&stream).write_all(reply.as_bytes());
        }
    });
    let client = Client::new(&socket).with_timeout(Duration::from_secs(5));
    let script = InputScript::from_ron("(steps: [(at: 0, pads: {0: ()})])").unwrap();
    let error = format!("{:#}", client.load_script(&script, 101).unwrap_err());
    assert!(error.contains("may still be loaded"), "{error}");
    assert!(error.contains("refused PAD: past"), "{error}");
}

#[test]
fn a_load_refused_part_way_leaves_nothing_scheduled() {
    let fake = Fake::start(true);
    let client = fake.client();
    // Port 0's entries are ahead of the counter; port 1's first one is at it.
    let script = InputScript::from_ron(
        "(steps: [(at: 5, pads: {0: (buttons: [North])}), (at: 0, pads: {1: ()})])",
    )
    .unwrap();
    let error = client.load_script(&script, 100).unwrap_err();
    assert_eq!(
        error
            .downcast_ref::<ReplyError>()
            .and_then(ReplyError::refusal),
        Some(Refusal::Past),
        "{error:#}"
    );
    assert!(format!("{error:#}").contains("PAD 1 100"), "{error:#}");
    fake.set(|e| assert!(e.pads.iter().all(|p| p.schedule.is_empty())));
}

#[test]
fn a_script_that_overflows_sends_nothing() {
    let fake = Fake::start(true);
    let script =
        InputScript::from_ron("(steps: [(at: 18446744073709551615, pads: {0: ()})])").unwrap();
    let error = fake.client().load_script(&script, 101).unwrap_err();
    assert!(error.to_string().contains("offset"), "{error:#}");
    fake.set(|e| assert!(e.received.is_empty(), "{:?}", e.received));
}

#[test]
fn a_savestate_drops_the_schedules_and_the_reads() {
    let fake = Fake::start(true);
    let client = fake.client();
    let script = InputScript::from_ron(SCRIPT).unwrap();
    client.load_script(&script, 101).unwrap();
    run_to(&fake, 101);
    assert_eq!(client.send(Verb::SaveState).unwrap(), Reply::Done);
    fake.set(|e| assert!(e.pads.iter().all(|p| p.schedule.is_empty())));
    let gone = client.send(Verb::PadState {
        port: 0,
        flip: None,
    });
    assert_eq!(refusal(gone), Refusal::NoRead);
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

// The CLI's pad commands, from the binary to this fake.

/// The binary against `world`'s home, with `fake`'s socket as its session when
/// `held`.
fn pad_cli(world: &World, args: &[&str]) -> (bool, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_emu-harness"))
        .env("HOME", world.root.join("user"))
        .env("HARNESS_HOME", world.home.root())
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

/// Makes `fake` the session running in `world`'s home, as `boot` records one.
fn hold_session(world: &World, fake: &Fake) -> HomeLock {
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

fn script_file(world: &World, name: &str, text: &str) -> String {
    let path = world.root.join(name);
    put(&path, text);
    path.to_str().unwrap().to_owned()
}

#[test]
fn the_pad_commands_reach_the_socket_from_the_binary() {
    let world = World::new();
    let fake = Fake::start(true);
    let _session = hold_session(&world, &fake);
    let script = script_file(&world, "a.ron", SCRIPT);

    let (ok, text) = pad_cli(&world, &["pad-load", &script, "103"]);
    assert!(ok, "{text}");
    assert!(text.contains("loaded 4 PAD lines from frame 103"), "{text}");
    fake.set(|e| {
        assert_eq!(e.received[0], "PAD_CLEAR");
        assert_eq!(e.received[1], "PAD 0 103 00 00 10 20 30 40");
        e.received.clear();
    });

    run_to(&fake, 108);
    let (ok, text) = pad_cli(&world, &["pad-state", "0", "103"]);
    assert!(ok, "{text}");
    assert_eq!(
        text,
        "flip=103 reads=1 differ=0 d1=00 d2=00 lx=10 ly=20 rx=30 ry=40\n"
    );
    let (ok, text) = pad_cli(&world, &["pad-state", "1"]);
    assert!(ok, "{text}");
    assert!(text.contains(" d1=08 d2=40 "), "{text}");
    fake.set(|e| {
        assert_eq!(e.received, ["PAD_STATE 0 103", "PAD_STATE 1"]);
        assert!(!e.pads[0].schedule.is_empty());
        e.received.clear();
    });

    let (ok, text) = pad_cli(&world, &["pad-clear"]);
    assert!(ok && text == "cleared\n", "{text}");
    fake.set(|e| {
        assert_eq!(e.received, ["PAD_CLEAR"]);
        assert!(e.pads.iter().all(|p| p.schedule.is_empty()));
    });
}

/// `pad-load` over a loaded schedule replaces it and adds nothing to it.
#[test]
fn a_second_pad_load_clears_the_first_ones_schedule() {
    let world = World::new();
    let fake = Fake::start(true);
    let _session = hold_session(&world, &fake);
    let first = script_file(&world, "a.ron", SCRIPT);
    let second = script_file(&world, "b.ron", "(steps: [(at: 0, pads: {0: ()})])");

    let (ok, text) = pad_cli(&world, &["pad-load", &first, "103"]);
    assert!(ok, "{text}");
    let (ok, text) = pad_cli(&world, &["pad-load", &second, "200"]);
    assert!(ok, "{text}");
    fake.set(|e| {
        assert_eq!(e.pads[0].schedule.keys().collect::<Vec<_>>(), [&200]);
        assert!(e.pads[1].schedule.is_empty());
    });
}

#[test]
fn a_script_that_does_not_load_is_refused_naming_the_line() {
    let world = World::new();
    let fake = Fake::start(true);
    let _session = hold_session(&world, &fake);
    let bad = script_file(
        &world,
        "bad.ron",
        "(steps: [\n  (at: 0, pads: {0: ()}),\n  (at: 1, pads: {0: (buttons: [Cross])}),\n])",
    );

    let (ok, text) = pad_cli(&world, &["pad-load", &bad, "200"]);
    assert!(!ok, "{text}");
    assert!(text.contains("bad.ron: line 3: "), "{text}");
    fake.set(|e| assert_eq!(e.received, Vec::<String>::new()));
}

#[test]
fn a_pad_command_with_no_session_is_refused() {
    let world = World::new();
    let script = script_file(&world, "a.ron", SCRIPT);
    for args in [
        &["pad-load", &script, "200"][..],
        &["pad-clear"],
        &["pad-state", "0"],
    ] {
        let (ok, text) = pad_cli(&world, args);
        assert!(
            !ok && text.contains("no session is running"),
            "{args:?}: {text}"
        );
    }
}
