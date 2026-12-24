//! A fake of RPCS3's PINE server (`3rdparty/pine/pine_server.h` at the pin): one
//! client at a time, the same framing, a whole batch failed by one unmapped
//! read, and four bytes consumed after `MsgStatus`. Its status is the P1 fake's,
//! and its memory is what a test mapped. No write op: the client sends none, and
//! one that did would fail its batch.

#![allow(dead_code)]

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::fake::{Emu, Status};

/// What the two fake servers saw, in order, and whether a PINE client is on.
pub struct Trace {
    events: Mutex<Vec<String>>,
    open: AtomicUsize,
    /// Exists while a PINE client is connected, for the stand-in to look at.
    marker: PathBuf,
}

impl Trace {
    pub fn new(marker: PathBuf) -> Self {
        Self {
            events: Mutex::new(Vec::new()),
            open: AtomicUsize::new(0),
            marker,
        }
    }

    pub fn push(&self, event: impl Into<String>) {
        self.events.lock().unwrap().push(event.into());
    }

    pub fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }

    /// Waits up to two seconds for no PINE client to be connected.
    pub fn wait_closed(&self) -> bool {
        let deadline = Instant::now() + Duration::from_secs(2);
        while self.open.load(Ordering::SeqCst) > 0 {
            if Instant::now() > deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        }
        true
    }
}

pub fn serve(socket: &Path, emu: Arc<Mutex<Emu>>, trace: Arc<Trace>) {
    let listener = UnixListener::bind(socket).unwrap();
    thread::spawn(move || {
        // One client at a time, as the emulator's one thread has it.
        for stream in listener.incoming() {
            let Ok(stream) = stream else { break };
            trace.open.fetch_add(1, Ordering::SeqCst);
            std::fs::write(&trace.marker, "").unwrap();
            trace.push("pine open");
            session(stream, &emu, &trace);
            trace.push("pine close");
            let _ = std::fs::remove_file(&trace.marker);
            trace.open.fetch_sub(1, Ordering::SeqCst);
        }
    });
}

fn session(mut stream: UnixStream, emu: &Mutex<Emu>, trace: &Trace) {
    loop {
        let mut size = [0u8; 4];
        if stream.read_exact(&mut size).is_err() {
            return;
        }
        let size = u32::from_le_bytes(size) as usize;
        let mut body = vec![0; size.saturating_sub(4)];
        if stream.read_exact(&mut body).is_err() {
            return;
        }
        let mut emu = emu.lock().unwrap();
        let reply = answer(&body, &mut emu, trace);
        // Opcodes up to 0x03 read.
        if body[0] <= 0x03 && std::mem::take(&mut emu.cuts_a_read_short) {
            let _ = stream.write_all(&reply[..reply.len() - 1]);
            return;
        }
        drop(emu);
        if stream.write_all(&reply).is_err() {
            return;
        }
    }
}

fn framed(status: u8, body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 5) as u32).to_le_bytes().to_vec();
    out.push(status);
    out.extend_from_slice(body);
    out
}

fn text(out: &mut Vec<u8>, text: &str) {
    out.extend_from_slice(&((text.len() + 1) as u32).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
    out.push(0);
}

fn answer(body: &[u8], emu: &mut Emu, trace: &Trace) -> Vec<u8> {
    let (mut at, mut out, mut read) = (0, Vec::new(), false);
    while at < body.len() {
        let op = body[at];
        at += 1;
        match op {
            0x00..=0x03 => {
                let width = 1usize << op;
                let addr = u32::from_le_bytes(body[at..at + 4].try_into().unwrap());
                at += 4;
                let found = emu
                    .memory
                    .range(..=addr)
                    .next_back()
                    .and_then(|(&start, m)| {
                        let from = (addr - start) as usize;
                        m.get(from..from + width)
                    });
                let Some(bytes) = found else {
                    return framed(0xFF, &[]);
                };
                // The guest is big-endian; the value crosses little-endian.
                out.extend(bytes.iter().rev());
                read = true;
            }
            0x08 => text(&mut out, "RPCS3 fake"),
            0x0C => text(&mut out, "FAKE00000"),
            0x0F => {
                at += 4;
                let status: u32 = match emu.status {
                    Status::Running => 0,
                    // RPCS3 calls a frozen run paused here.
                    Status::Paused | Status::Frozen => 1,
                    Status::Stopped => 2,
                };
                out.extend_from_slice(&status.to_le_bytes());
            }
            _ => return framed(0xFF, &[]),
        }
    }
    if read {
        trace.push("pine read");
        if emu.resumes_under_a_read {
            emu.status = Status::Running;
        }
    }
    framed(0x00, &out)
}
