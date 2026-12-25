//! An in-process fake of P1's listener with the harness series in it
//! (`rpcs3-patches/harness/`, `sky_harness_handle` and `sky_harness_pad_handle`):
//! same checks in the same order, same reply strings, same gate, plus the
//! product's `STATE`, `STATUS`, `LOAD`, `CLEAR` and `RECONNECT`. It pins the
//! wire, not the C++.
//!
//! The fake's clock is `STATE`: each one asked while running is one more flip,
//! in which its guest reads pads 0 and 1 once each. The real binary's timing of
//! those reads isn't as even (seen live, openspec AZ.8), and the fake keeps the
//! part a client can trip over: a flip the run pauses on has no read, then or
//! later, and the flip after it has two.
//! What it writes for a screenshot, a capture or a savestate is made-up, or the
//! picture a test hands it.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use skylander_emu_harness::client::Client;
use skylander_emu_harness::control::Control;
use skylander_emu_harness::pad::{Ds3Pad, Stick};
use skylander_emu_harness::verbs::Verb;
use skylander_rpcs3_control::ipc::IpcPortalDriver;

use super::pine::Trace;

/// Ends as a PNG does, which is what says a shot is whole.
pub const SHOT: &[u8] = b"made-up screenshot bytes\n\0\0\0\0IEND\xae\x42\x60\x82";
pub const STATE_BYTES: &[u8] = b"made-up savestate bytes\n";
pub const CAPTURE: &[u8] = b"made-up capture bytes\n";

/// What P1's `LOAD` reads.
pub const FIGURE_BYTES: usize = 0x40 * 0x10;

pub const VERBS: [Verb; 8] = [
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

pub const PAD_HISTORY: u64 = 4096;
pub const PAD_MAX_ENTRIES: usize = 1 << 16;

/// One port of `g_harness_pad`.
#[derive(Default)]
pub struct Port {
    pub schedule: BTreeMap<u64, Ds3Pad>,
    /// By `flip % 4096`: the flip, what its first read got and how many it had.
    pub history: BTreeMap<u64, (u64, Ds3Pad, u32)>,
    last_flip: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Running,
    Paused,
    /// A thread of the guest died: P11 reports it, and nothing runs again.
    Frozen,
    Stopped,
}

pub struct Emu {
    /// `SKYLANDER_HARNESS=1` in the emulator's environment.
    pub gate: bool,
    pub renderer: bool,
    /// How many more `STATE`s read `starting` before the first frame.
    pub booting: u32,
    /// On: the boot is a state's, which `Start Paused` holds 2 flips in.
    pub start_paused: bool,
    pub status: Status,
    /// The display engine's flip counter.
    pub frames: u64,
    /// `g_harness_pause_at_flip`.
    pub pause_at: u64,
    pub capture_asked: bool,
    pub shot_pending: bool,
    /// Off: no present ever takes a screenshot request.
    pub presents: bool,
    /// How many `RECONNECT`s came.
    pub reconnects: u32,
    /// On: `SAVESTATE` answers `OK` and the emulator turns it down in its log.
    pub turns_saves_down: bool,
    /// As `turns_saves_down`, until the counter gets here.
    pub unsavable_before: u64,
    /// On: a state's reboot dies in the guest before its first frame.
    pub restore_freezes: bool,
    /// The last pause came on a flip whose reads hadn't happened.
    read_owed: bool,
    /// The emulator's data folder.
    pub dir: PathBuf,
    pub pads: [Port; 2],
    /// Every request line that reached the harness verbs' gate.
    pub received: Vec<String>,
    /// What a screenshot writes.
    pub shot: Vec<u8>,
    shots: u32,
    saves: u32,
    /// The portal: what each slot's `LOAD` was given and the bytes it held.
    pub slots: [Option<(PathBuf, Vec<u8>)>; 8],
    /// Guest memory PINE reads, mapped regions by start address.
    pub memory: BTreeMap<u32, Vec<u8>>,
    /// Resume right after PINE answers a read, as another client could.
    pub resumes_under_a_read: bool,
    /// Cut PINE's next answer to a read short and hang up, once.
    pub cuts_a_read_short: bool,
    /// How many `STATE`s were asked.
    pub states: u64,
    /// What happened, in the order it did.
    pub trace: Arc<Trace>,
}

impl Emu {
    fn write(&self, folder: &str, name: &str, bytes: &[u8]) {
        let dir = self.dir.join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), bytes).unwrap();
    }

    pub fn flip(&mut self) {
        if self.status != Status::Running {
            return;
        }
        if std::mem::take(&mut self.capture_asked) {
            self.write("captures", "FAKE00000_1_capture.rrc.gz", CAPTURE);
            self.status = Status::Paused;
        }
        if self.booting > 0 {
            self.booting -= 1;
            self.renderer = self.booting == 0;
            if self.renderer && self.restore_freezes {
                self.status = Status::Frozen;
            } else if self.renderer && self.start_paused {
                self.status = Status::Paused;
                self.frames = 2;
            }
            return;
        }
        self.frames += 1;
        if self.pause_at != 0 && self.frames >= self.pause_at {
            if self.frames == self.pause_at {
                self.status = Status::Paused;
            }
            self.pause_at = 0;
        }
        if self.status == Status::Paused {
            self.read_owed = true;
            return;
        }
        let reads = 1 + u32::from(std::mem::take(&mut self.read_owed));
        for port in &mut self.pads {
            // With no entry at or before this flip it's the host's input: nobody
            // is at the fake's.
            let pad = port
                .schedule
                .range(..=self.frames)
                .next_back()
                .map_or(Ds3Pad::REST, |(_, pad)| *pad);
            port.history
                .insert(self.frames % PAD_HISTORY, (self.frames, pad, reads));
            port.last_flip = Some(self.frames);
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
        let (_, pad, reads) = port
            .history
            .get(&(flip % PAD_HISTORY))
            .filter(|(at, ..)| *at == flip)
            .ok_or("no_read")?;
        Ok(format!(
            "OK flip={flip} reads={reads} differ=0 d1={:02x} d2={:02x} lx={} ly={} rx={} ry={}",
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
                // H1 asks for the status RPCS3 shows its window, which calls a
                // frozen run paused: OK, and nothing resumes.
                if self.status == Status::Frozen {
                    "OK".into()
                } else if self.status != Status::Paused {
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
                } else if self.frames == 0 {
                    // The present that took it was RPCS3's own compile screen:
                    // no game frame, so no file, and H1 answers OK all the same.
                    "OK flip=0".into()
                } else {
                    self.shots += 1;
                    let name = format!("FAKE00000_screenshot_{}.png", self.shots);
                    let shot = self.shot.clone();
                    self.write("screenshots/FAKE00000", &name, &shot);
                    format!("OK flip={}", self.frames)
                }
            }
            "SAVESTATE" => {
                if self.status == Status::Stopped {
                    "ERR not_running".into()
                } else if self.turns_saves_down || self.frames < self.unsavable_before {
                    let dir = self.dir.join("logs");
                    std::fs::create_dir_all(&dir).unwrap();
                    OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(dir.join("RPCS3.log"))
                        .and_then(|mut f| f.write_all(b"E SYS: Failed to savestate: made up\n"))
                        .unwrap();
                    "OK".into()
                } else {
                    self.saves += 1;
                    let name = format!("FAKE00000_{}.SAVESTAT.zst", self.saves);
                    self.write("savestates/FAKE00000", &name, STATE_BYTES);
                    // The reboot from the state holds at Start Paused's 2 flips.
                    self.status = Status::Paused;
                    self.frames = 2;
                    if self.restore_freezes {
                        self.status = Status::Running;
                        self.frames = 0;
                        self.booting = 2;
                    }
                    self.read_owed = false;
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

    /// The product's portal verbs, with the patches' refusals. `LOAD` takes the
    /// lowest free slot; the emulator prefers one that held the figure before.
    fn portal(&mut self, cmd: &str, arg: &str) -> Option<String> {
        Some(match cmd {
            "LOAD" => {
                let Some(slot) = (0..8).find(|&i| self.slots[i].is_none()) else {
                    return Some("ERR portal_full".into());
                };
                // P1 opens the file to read and write, locks it while it's placed,
                // and reads one whole 1 KiB figure.
                let placed = self.slots.iter().flatten();
                let locked = placed.into_iter().any(|(path, _)| path == Path::new(arg));
                let file = OpenOptions::new().read(true).write(true).open(arg);
                let Some(mut file) = file.ok().filter(|_| !locked) else {
                    return Some("ERR open_failed".into());
                };
                let mut bytes = vec![0; FIGURE_BYTES];
                if file.read_exact(&mut bytes).is_err() {
                    return Some("ERR read_failed".into());
                }
                self.slots[slot] = Some((PathBuf::from(arg), bytes));
                self.trace.push(format!("LOAD {arg}"));
                format!("OK slot={slot}")
            }
            "CLEAR" => match arg.parse::<usize>().ok().filter(|n| *n < 8) {
                Some(n) if self.slots[n].take().is_some() => {
                    self.trace.push(format!("CLEAR {n}"));
                    "OK".into()
                }
                Some(_) => "ERR not_loaded".into(),
                None => "ERR bad_slot".into(),
            },
            "STATUS" => {
                let mut reply = String::from("OK");
                for (i, slot) in self.slots.iter().enumerate() {
                    let state = if slot.is_some() { "00000001" } else { "empty" };
                    reply.push_str(&format!(" {i}:{state}"));
                }
                reply
            }
            _ => return None,
        })
    }

    /// `sky_ipc_handle`: the product verbs the tests need, then the harness's
    /// behind the gate, then P1's refusal.
    fn handle(&mut self, line: &str) -> String {
        let line = line.trim_end_matches(['\r', ' ']);
        let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
        if cmd == "STATE" {
            self.states += 1;
            self.flip();
            let status = match self.status {
                Status::Running if self.booting > 0 => "starting",
                Status::Running => "running",
                Status::Paused => "paused",
                Status::Frozen => "frozen",
                Status::Stopped => "stopped",
            };
            return format!(
                "OK status={status} frames={} progr=8/8 seg=4/4",
                self.frames
            );
        }
        if cmd == "RECONNECT" {
            self.reconnects += 1;
            self.trace.push("RECONNECT");
            return "OK".into();
        }
        if let Some(reply) = self.portal(cmd, arg) {
            return reply;
        }
        self.received.push(line.to_owned());
        if cmd == "SCREENSHOT" || cmd == "PAD_CLEAR" || cmd == "PAUSE_AT" {
            self.trace.push(line.to_owned());
        }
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

pub struct Fake {
    pub socket: PathBuf,
    pub pine: PathBuf,
    pub trace: Arc<Trace>,
    pub emu: Arc<Mutex<Emu>>,
    /// Holds the socket and everything the fake writes; removed on drop.
    pub dir: tempfile::TempDir,
}

impl Fake {
    pub fn start(gate: bool) -> Self {
        Self::start_over(gate, None)
    }

    /// As `start`, writing what the emulator writes under `data` (a home's
    /// config dir) and not beside the sockets.
    pub fn start_over(gate: bool, data: Option<&Path>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let trace = Arc::new(Trace::new(dir.path().join("pine-open")));
        let emu = Arc::new(Mutex::new(Emu {
            gate,
            renderer: true,
            booting: 0,
            start_paused: false,
            status: Status::Running,
            frames: 100,
            pause_at: 0,
            capture_asked: false,
            shot_pending: false,
            presents: true,
            reconnects: 0,
            turns_saves_down: false,
            unsavable_before: 0,
            restore_freezes: false,
            read_owed: false,
            dir: data.unwrap_or(dir.path()).to_path_buf(),
            pads: Default::default(),
            received: Vec::new(),
            shot: SHOT.to_vec(),
            shots: 0,
            saves: 0,
            slots: Default::default(),
            memory: BTreeMap::new(),
            resumes_under_a_read: false,
            cuts_a_read_short: false,
            states: 0,
            trace: Arc::clone(&trace),
        }));
        let socket = dir.path().join("ipc.sock");
        // Where the harness looks for it: RPCS3's name, beside P1's socket.
        let pine = dir.path().join("rpcs3.sock");
        super::pine::serve(&pine, Arc::clone(&emu), Arc::clone(&trace));
        let shared = Arc::clone(&emu);
        let seen = Arc::clone(&trace);
        serve(&socket, move |stream| {
            let mut writer = stream.try_clone().unwrap();
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                // The emulator's stop waits on a connected PINE client for as
                // long as it stays; the fake gives it a moment and says which.
                if line == "SAVESTATE" {
                    let state = if seen.wait_closed() { "closed" } else { "open" };
                    seen.push(format!("SAVESTATE with PINE {state}"));
                }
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
        Fake {
            socket,
            pine,
            trace,
            emu,
            dir,
        }
    }

    pub fn client(&self) -> Client {
        Client::new(&self.socket).with_timeout(Duration::from_secs(5))
    }

    pub fn set(&self, change: impl FnOnce(&mut Emu)) {
        change(&mut self.emu.lock().unwrap());
    }

    pub fn written(&self, path: &str) -> Vec<u8> {
        std::fs::read(self.dir.path().join(path)).unwrap()
    }

    pub fn control(&self) -> Control {
        Control::new(
            &self.socket,
            self.dir.path(),
            &self.dir.path().join("logs/RPCS3.log"),
        )
    }

    /// The product's own driver, on the same socket.
    pub fn state(&self) -> (String, u64) {
        let state = IpcPortalDriver::with_path(&self.socket)
            .with_timeout(Duration::from_secs(5))
            .read_state()
            .unwrap();
        (state.status, state.frames)
    }
}

/// Bind before returning, so a client can't lose the race; a thread a connection.
pub fn serve(socket: &Path, conn: impl Fn(UnixStream) + Clone + Send + 'static) {
    let listener = UnixListener::bind(socket).unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { break };
            let conn = conn.clone();
            thread::spawn(move || conn(stream));
        }
    });
}
