//! Loopback integration test for `IpcPortalDriver` (PLAN 16.5).
//!
//! Spins up an **in-process fake AF_UNIX server** that speaks the patched-RPCS3
//! protocol (P1-P11, plus interleaved `HB` / `PE` pushes), points the driver at
//! it, and asserts the connect → send → parse round-trips. The fake is the
//! executable spec of `sky_ipc_handle` in `rpcs3-patches/`: for every verb the
//! driver sends it answers with the emulator's reply and refusal strings. No real
//! RPCS3 needed, so unlike the `live*` suites this is **not `#[ignore]`d** — it
//! runs in CI on Windows + macOS (both ship AF_UNIX).

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(windows)]
use uds_windows::{UnixListener, UnixStream};

use skylander_core::{SlotIndex, SlotState};
use skylander_rpcs3_control::PortalDriver;
use skylander_rpcs3_control::ipc::IpcPortalDriver;
use skylander_rpcs3_control::ipc::proto::{self, PadButton};

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// Unique short socket path under the temp dir (AF_UNIX sun_path is ~108 bytes,
/// so keep it short). Per-process + per-call counter avoids collisions.
fn unique_sock() -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("sky-ipc-{}-{}.sock", std::process::id(), n))
}

/// The native window handle the fake publishes once its window exists.
const WINDOW_HANDLE: u64 = 0x0012_0412;

/// Why the next `LOAD` is refused: the emulator's refusals that a fake portal
/// can't produce by itself.
#[derive(Clone, Copy)]
enum LoadRefusal {
    /// The portal filled between the free-slot check and the load.
    FilledAfterCheck,
    OpenFailed,
    ReadFailed,
}

/// A figure on the fake portal.
struct Placed {
    serial: u32,
    /// The emulator keeps this file open and locked until the slot is cleared.
    path: String,
}

/// Emulator-side state. Persists across the (one-per-op) connections the driver
/// opens; a test flips the fields to get the refusals.
#[derive(Default)]
struct Emu {
    slots: [Option<Placed>; 8],
    /// The serial each slot last held, kept across `CLEAR`.
    last_id: [u32; 8],
    /// No game window yet: no handle, nothing to tile, no surface.
    no_window: bool,
    /// The guest has no pad connected.
    no_pad: bool,
    refuse_next_load: Option<LoadRefusal>,
    /// The flip counter `STATE` reports; one more each time it's asked.
    frames: u64,
    /// The renderer isn't built yet: `STATE` says `ready` and no frames (P10).
    booting: bool,
    /// RPCS3 froze the game on a fatal error: `STATE` says `frozen` (P11) and the
    /// counter stops.
    frozen: bool,
}

/// A running fake: its socket, every `LOAD` arg it received and its state.
struct Fake {
    path: PathBuf,
    loads: Arc<Mutex<Vec<String>>>,
    emu: Arc<Mutex<Emu>>,
}

/// Bind a fake P1 server (synchronously, before returning, so the driver can't
/// lose a connect race), then service connections on a detached thread.
/// `prepend_hb` / `prepend_pe` push an `HB` / `PE` line before every reply, to
/// exercise the driver's push-skip.
fn spawn_fake(prepend_hb: bool, prepend_pe: bool) -> Fake {
    let path = unique_sock();
    let _ = std::fs::remove_file(&path); // AF_UNIX bind needs no stale file
    let listener = UnixListener::bind(&path).expect("bind fake IPC socket");

    let loads: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let loads_srv = Arc::clone(&loads);

    // Behind a Mutex so each connection can be serviced on its own thread (below).
    let emu: Arc<Mutex<Emu>> = Arc::default();
    let emu_srv = Arc::clone(&emu);

    thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(stream) = conn else { break };
            // One thread per connection. The driver opens a fresh connection per op;
            // a single-threaded accept loop that stays inside one connection's read
            // loop can starve acceptance of the next op's connection under parallel
            // CI load, which surfaced as a uds_windows read timeout (os error 10060)
            // on `load_clear_status_roundtrip`. Per-connection threads accept + reply
            // immediately regardless of any lingering connection.
            let loads_conn = Arc::clone(&loads_srv);
            let emu_conn = Arc::clone(&emu_srv);
            thread::spawn(move || {
                let mut writer = stream.try_clone().expect("clone fake conn");
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break, // client closed after its one op
                        Ok(_) => {}
                    }
                    let cmd = line.trim_end_matches(['\r', '\n', ' ']);
                    if let Some(arg) = cmd.strip_prefix("LOAD ") {
                        loads_conn.lock().unwrap().push(arg.to_string());
                    }
                    let reply = handle(cmd, &mut emu_conn.lock().unwrap());
                    if prepend_hb {
                        let _ = writer.write_all(b"HB status=running frames=1 progr=8/8 seg=0/0\n");
                    }
                    if prepend_pe {
                        // P4 portal-event push interleaved before the reply.
                        let _ = writer.write_all(b"PE cmd=status\n");
                    }
                    if writer.write_all(reply.as_bytes()).is_err() {
                        break;
                    }
                }
            });
        }
    });

    Fake { path, loads, emu }
}

/// A fake with no `PE` pushes, for the tests that leave its state alone.
fn spawn_fake_server(prepend_hb: bool) -> (PathBuf, Arc<Mutex<Vec<String>>>) {
    let fake = spawn_fake(prepend_hb, false);
    (fake.path, fake.loads)
}

/// Send one raw line and return the reply, for requests the typed driver can't
/// make.
fn ask(sock: &Path, line: &str) -> String {
    let mut stream = UnixStream::connect(sock).expect("connect fake");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream.write_all(format!("{line}\n").as_bytes()).unwrap();
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).unwrap();
    reply.trim_end().to_string()
}

/// Bind a server that, on each connection, immediately writes the given push
/// lines (each newline-terminated) and then idles — modelling the patched
/// emulator's *unsolicited* push feed (1 Hz `HB` + `PE`), which `watch_events`
/// reads on a connection that sends nothing.
fn spawn_pushing_server(lines: &'static [&'static str]) -> PathBuf {
    let path = unique_sock();
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("bind fake IPC socket");
    thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(mut stream) = conn else { break };
            thread::spawn(move || {
                for l in lines {
                    if stream.write_all(l.as_bytes()).is_err() {
                        return;
                    }
                    if stream.write_all(b"\n").is_err() {
                        return;
                    }
                }
                // Idle so the client read times out and re-checks its deadline,
                // exactly like the real emulator between pushes.
                thread::sleep(Duration::from_secs(2));
            });
        }
    });
    path
}

/// C's `atoi`, which the emulator parses numbers with: leading digits, else 0.
fn atoi(s: &str) -> i64 {
    let s = s.trim_start();
    let (sign, digits) = match s.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, s.strip_prefix('+').unwrap_or(s)),
    };
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    sign * digits[..end].parse::<i64>().unwrap_or(0)
}

/// The names `sky_resolve_pad_button` knows, spelled out here rather than taken
/// from `PadButton` so the two can disagree.
const PAD_NAMES: [&str; 12] = [
    "CROSS", "CIRCLE", "SQUARE", "TRIANGLE", "L1", "R1", "START", "SELECT", "UP", "DOWN", "LEFT",
    "RIGHT",
];

/// `sky_ipc_handle` over the fake emulator: same verbs, same checks in the same
/// order, same reply strings.
fn handle(cmd: &str, emu: &mut Emu) -> String {
    let (verb, arg) = cmd.split_once(' ').unwrap_or((cmd, ""));
    match verb {
        "PING" => "PONG\n".to_string(),
        "STATE" if emu.booting => "OK status=ready frames=0 progr=0/0 seg=0/0\n".to_string(),
        "STATE" => {
            let status = if emu.frozen { "frozen" } else { "running" };
            emu.frames += u64::from(!emu.frozen);
            format!(
                "OK status={status} frames={} progr=8/8 seg=4/4\n",
                emu.frames
            )
        }
        // `%llX` of the handle, 0 until there's a window.
        "WINDOW" => {
            let handle = if emu.no_window { 0 } else { WINDOW_HANDLE };
            format!("OK handle={handle:X}\n")
        }
        "STATUS" => {
            let mut s = String::from("OK");
            for (i, slot) in emu.slots.iter().enumerate() {
                match slot {
                    Some(p) => s.push_str(&format!(" {i}:{:08X}", p.serial)),
                    None => s.push_str(&format!(" {i}:empty")),
                }
            }
            s.push('\n');
            s
        }
        "LOAD" => {
            if emu.slots.iter().all(Option::is_some) {
                return "ERR portal_full\n".to_string();
            }
            // A placed figure's file is open and locked, so the same path can't
            // be placed twice.
            if arg.is_empty() || emu.slots.iter().flatten().any(|p| p.path == arg) {
                return "ERR open_failed\n".to_string();
            }
            match emu.refuse_next_load.take() {
                Some(LoadRefusal::OpenFailed) => return "ERR open_failed\n".to_string(),
                Some(LoadRefusal::ReadFailed) => return "ERR read_failed\n".to_string(),
                Some(LoadRefusal::FilledAfterCheck) => return "ERR portal_full\n".to_string(),
                None => {}
            }
            let serial = arg
                .bytes()
                .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
            // Like `load_skylander`: the free slot that last held this figure,
            // else the lowest free one.
            let free = |i: &usize| emu.slots[*i].is_none();
            let i = (0..8)
                .filter(free)
                .find(|i| emu.last_id[*i] == serial)
                .or_else(|| (0..8).find(free))
                .expect("a free slot, checked above");
            emu.slots[i] = Some(Placed {
                serial,
                path: arg.to_string(),
            });
            emu.last_id[i] = serial;
            format!("OK slot={i}\n")
        }
        "CLEAR" => {
            let slot = if arg.is_empty() { -1 } else { atoi(arg) };
            match usize::try_from(slot) {
                Ok(n) if n < 8 => {
                    if emu.slots[n].take().is_some() {
                        "OK\n".to_string()
                    } else {
                        "ERR not_loaded\n".to_string()
                    }
                }
                _ => "ERR bad_slot\n".to_string(),
            }
        }
        "RECONNECT" => "OK\n".to_string(),
        // P6: "BUTTON_PRESS <NAME> <MS>"; a missing duration is 120. The real
        // emulator holds the button that long before it answers.
        "BUTTON_PRESS" => {
            let (name, ms) = match arg.split_once(' ') {
                Some((name, ms)) => (name, atoi(ms)),
                None => (arg, 120),
            };
            let refusal = if !PAD_NAMES.contains(&name) {
                "ERR unknown_button\n"
            } else if !(1..=5000).contains(&ms) {
                "ERR bad_duration\n"
            } else if emu.no_pad {
                "ERR pad_not_ready\n"
            } else {
                "OK\n"
            };
            refusal.to_string()
        }
        // P8: the CAMetalLayer's CAContextID (decimal) and the surface's size in
        // points; `context=0` with no size until it's published.
        "SURFACE" if emu.no_window => "OK context=0\n".to_string(),
        "SURFACE" => "OK context=456586159 size=1280x720\n".to_string(),
        // P7: "WINDOW_SET <x> <y> <w> <h>"; the geometry is checked before the
        // window is.
        "WINDOW_SET" => {
            let mut parts = arg.split_whitespace();
            match (
                parts.next().and_then(|v| v.parse::<i32>().ok()),
                parts.next().and_then(|v| v.parse::<i32>().ok()),
                parts.next().and_then(|v| v.parse::<i32>().ok()),
                parts.next().and_then(|v| v.parse::<i32>().ok()),
            ) {
                (Some(_x), Some(_y), Some(w), Some(h)) if w >= 160 && h >= 90 => {
                    if emu.no_window {
                        "ERR no_window\n".to_string()
                    } else {
                        "OK\n".to_string()
                    }
                }
                _ => "ERR invalid_geometry\n".to_string(),
            }
        }
        _ => "ERR unknown_cmd\n".to_string(),
    }
}

#[test]
fn state_has_no_frames_while_the_emulator_is_ready() {
    let fake = spawn_fake(false, false);
    fake.emu.lock().unwrap().booting = true;
    let d = IpcPortalDriver::with_path(&fake.path);
    let s = d.read_state().unwrap();
    assert_eq!((s.status.as_str(), s.frames), ("ready", 0));
    assert!(!s.is_playable());

    let _ = std::fs::remove_file(&fake.path);
}

#[test]
fn state_says_frozen_for_a_frozen_game() {
    let fake = spawn_fake(false, false);
    let d = IpcPortalDriver::with_path(&fake.path);
    let before = d.read_state().unwrap();
    assert!(before.is_playable());

    fake.emu.lock().unwrap().frozen = true;
    let after = d.emu_state().unwrap().expect("the IPC driver has a state");
    assert_eq!(after.status, "frozen");
    assert_eq!(after.frames, before.frames, "a frozen game draws nothing");
    assert!(!after.is_playable());

    let _ = std::fs::remove_file(&fake.path);
}

#[test]
fn press_button_round_trips() {
    let (sock, _loads) = spawn_fake_server(false);
    let d = IpcPortalDriver::with_path(&sock);
    d.press_button(PadButton::Cross, 120)
        .expect("BUTTON_PRESS CROSS 120 should ack OK");

    let _ = std::fs::remove_file(&sock);
}

#[test]
fn window_set_round_trips() {
    let (sock, _loads) = spawn_fake_server(false);
    let d = IpcPortalDriver::with_path(&sock);
    d.window_set(0, 24, 1280, 720)
        .expect("WINDOW_SET 0 24 1280 720 should ack OK");

    let _ = std::fs::remove_file(&sock);
}

#[test]
fn surface_round_trips() {
    let (sock, _loads) = spawn_fake_server(false);
    let d = IpcPortalDriver::with_path(&sock);
    // The fake publishes the fixed id 456_586_159 + native size 1280×720 points.
    let s = d.surface().unwrap();
    assert_eq!(s.context_id, 456_586_159);
    assert_eq!((s.width, s.height), (1280, 720));
    // The trait method maps a non-zero id to Some (game_surface is what the
    // launcher's state poller calls; the size rides along for the scale fit).
    let gs = d.game_surface().unwrap().expect("non-zero id → Some");
    assert_eq!(gs.context_id, 456_586_159);
    assert_eq!((gs.width, gs.height), (1280, 720));

    let _ = std::fs::remove_file(&sock);
}

#[test]
fn load_clear_status_roundtrip() {
    let (sock, _loads) = spawn_fake_server(false);
    let d = IpcPortalDriver::with_path(&sock);

    // All empty initially.
    let slots = d.read_slots().unwrap();
    assert!(slots.iter().all(|s| matches!(s, SlotState::Empty)));

    // Load with a *hint* of slot 3 — the emulator assigns slot 0 (first-free).
    let name = d
        .load(
            SlotIndex::new(3).unwrap(),
            &PathBuf::from("/pack/Fire/Spyro.sky"),
        )
        .unwrap();
    assert_eq!(name, "Spyro");

    // Read back: figure landed in the emulator-assigned slot 0, named Spyro;
    // the hint slot 3 stays empty — the emulator owns numbering.
    let slots = d.read_slots().unwrap();
    match &slots[0] {
        SlotState::Loaded { display_name, .. } => assert_eq!(display_name, "Spyro"),
        other => panic!("expected slot 0 Loaded, got {other:?}"),
    }
    assert!(
        matches!(slots[3], SlotState::Empty),
        "hint slot must stay empty"
    );

    // Clear the assigned slot.
    d.clear(SlotIndex::new(0).unwrap()).unwrap();
    assert!(
        d.read_slots()
            .unwrap()
            .iter()
            .all(|s| matches!(s, SlotState::Empty))
    );

    let _ = std::fs::remove_file(&sock);
}

#[test]
fn heartbeats_are_skipped_before_reply() {
    let (sock, _loads) = spawn_fake_server(true); // server prepends HB before every reply
    let d = IpcPortalDriver::with_path(&sock);

    let name = d
        .load(SlotIndex::new(0).unwrap(), &PathBuf::from("Eruptor.sky"))
        .unwrap();
    assert_eq!(name, "Eruptor", "HB noise must not corrupt the reply");

    let slots = d.read_slots().unwrap();
    assert!(
        matches!(&slots[0], SlotState::Loaded { display_name, .. } if display_name == "Eruptor")
    );

    let _ = std::fs::remove_file(&sock);
}

#[test]
fn clear_empty_slot_surfaces_emulator_error() {
    let (sock, _loads) = spawn_fake_server(false);
    let d = IpcPortalDriver::with_path(&sock);

    let err = d.clear(SlotIndex::new(2).unwrap()).unwrap_err().to_string();
    assert!(err.contains("not_loaded"), "got: {err}");

    let _ = std::fs::remove_file(&sock);
}

#[test]
fn ping_pongs() {
    let (sock, _loads) = spawn_fake_server(false);
    let d = IpcPortalDriver::with_path(&sock);
    d.ping().expect("PING should PONG");
    let _ = std::fs::remove_file(&sock);
}

#[test]
fn portal_full_is_an_error() {
    let (sock, _loads) = spawn_fake_server(false);
    let d = IpcPortalDriver::with_path(&sock);
    // Fill all 8 slots, then the 9th load must error.
    for i in 0..8 {
        d.load(
            SlotIndex::new(0).unwrap(),
            &PathBuf::from(format!("/p/F{i}.sky")),
        )
        .unwrap();
    }
    let err = d
        .load(
            SlotIndex::new(0).unwrap(),
            &PathBuf::from("/p/overflow.sky"),
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("portal_full"), "got: {err}");
    let _ = std::fs::remove_file(&sock);
}

#[test]
fn load_path_is_sent_absolute() {
    // The patched RPCS3 P1 `LOAD` handler opens the path arg against *its own*
    // process CWD — which is not the server's. A server-relative working-copy path
    // (`dev-data/working/…/x.sky`) therefore resolves to nothing and the emulator
    // answers `ERR open_failed`. The driver must absolutize before sending. (Live
    // bug, 2026-05-30: figures failed to place with exactly that error.)
    let (sock, loads) = spawn_fake_server(false);
    let d = IpcPortalDriver::with_path(&sock);

    d.load(
        SlotIndex::new(0).unwrap(),
        &PathBuf::from("dev-data/working/profile/fig.sky"), // deliberately relative
    )
    .unwrap();

    let received = loads.lock().unwrap();
    assert_eq!(received.len(), 1, "expected exactly one LOAD on the wire");
    assert!(
        Path::new(&received[0]).is_absolute(),
        "driver must send an absolute path, got {:?}",
        received[0]
    );

    drop(received);
    let _ = std::fs::remove_file(&sock);
}

#[test]
fn portal_events_are_skipped_before_reply() {
    // A `PE` portal-event push (P4) interleaved before a reply must be skipped by
    // the driver's roundtrip exactly like an `HB` — otherwise a live run
    // mis-parses the push as the command's answer. Push BOTH before every reply.
    let sock = spawn_fake(true, true).path;
    let d = IpcPortalDriver::with_path(&sock);

    d.ping().expect("HB+PE pushes before PONG must be skipped");
    let name = d
        .load(SlotIndex::new(0).unwrap(), &PathBuf::from("Eruptor.sky"))
        .unwrap();
    assert_eq!(name, "Eruptor", "PE noise must not corrupt the reply");

    let _ = std::fs::remove_file(&sock);
}

#[test]
fn reconnect_roundtrips_ok() {
    // P5: the RECONNECT command (portal hot-plug cycle) round-trips to OK.
    let (sock, _loads) = spawn_fake_server(false);
    let d = IpcPortalDriver::with_path(&sock);
    d.reconnect().expect("RECONNECT should return OK");
    let _ = std::fs::remove_file(&sock);
}

#[test]
fn watch_events_surfaces_portal_events() {
    // The diagnostic tail must receive the emulator's *unsolicited* pushes
    // (HB + PE) on a connection that sends nothing. (PLAN 15.12 P4.)
    static PUSHES: &[&str] = &[
        "HB status=running frames=10 progr=8/8 seg=0/0",
        "PE cmd=activate",
        "PE cmd=status",
        "PE cmd=query",
    ];
    let sock = spawn_pushing_server(PUSHES);
    let d = IpcPortalDriver::with_path(&sock);

    let seen = Mutex::new(Vec::<String>::new());
    d.watch_events(Duration::from_millis(900), |_elapsed, line| {
        seen.lock().unwrap().push(line.to_string());
    })
    .unwrap();

    let seen = seen.into_inner().unwrap();
    assert!(
        seen.iter().any(|l| l == "PE cmd=activate"),
        "activate push not surfaced; got {seen:?}"
    );
    assert!(
        seen.iter().any(|l| l.starts_with("PE cmd=query")),
        "query push not surfaced; got {seen:?}"
    );

    let _ = std::fs::remove_file(&sock);
}

fn slot(n: u8) -> SlotIndex {
    SlotIndex::new(n).unwrap()
}

#[test]
fn state_reads_the_reply_not_the_heartbeat() {
    // `HB` carries the same fields as a `STATE` reply, so only the prefix tells
    // them apart. The fake's heartbeat says frames=1.
    let fake = spawn_fake(true, false);
    fake.emu.lock().unwrap().frames = 500;
    let d = IpcPortalDriver::with_path(&fake.path);

    let first = d.read_state().unwrap();
    assert_eq!(first.status, "running");
    assert_eq!(first.frames, 501);
    assert_eq!((first.progr_done, first.progr_total), (8, 8));
    assert_eq!((first.seg_done, first.seg_total), (4, 4));
    assert!(first.is_playable());
    // The trait method is what the server's boot wait and freeze detector poll.
    let second = d.emu_state().unwrap().expect("IPC reports state");
    assert_eq!(second.frames, 502);

    let _ = std::fs::remove_file(&fake.path);
}

#[test]
fn window_handle_round_trips() {
    let fake = spawn_fake(false, false);
    let d = IpcPortalDriver::with_path(&fake.path);
    assert_eq!(d.window_handle().unwrap(), WINDOW_HANDLE);
    assert_eq!(d.game_window_handle().unwrap(), Some(WINDOW_HANDLE));

    let _ = std::fs::remove_file(&fake.path);
}

#[test]
fn before_the_window_exists() {
    let fake = spawn_fake(false, false);
    fake.emu.lock().unwrap().no_window = true;
    let d = IpcPortalDriver::with_path(&fake.path);

    assert_eq!(d.game_window_handle().unwrap(), None);
    assert_eq!(d.game_surface().unwrap(), None);
    let err = d.window_set(0, 24, 1280, 720).unwrap_err().to_string();
    assert!(err.contains("no_window"), "got: {err}");

    let _ = std::fs::remove_file(&fake.path);
}

#[test]
fn window_set_below_the_minimum_is_refused() {
    let fake = spawn_fake(false, false);
    let d = IpcPortalDriver::with_path(&fake.path);
    d.window_set(0, 0, 160, 90).expect("the minimum itself");
    for (w, h) in [(159, 90), (160, 89)] {
        let err = d.window_set(0, 0, w, h).unwrap_err().to_string();
        assert!(err.contains("invalid_geometry"), "{w}x{h} got: {err}");
    }

    let _ = std::fs::remove_file(&fake.path);
}

#[test]
fn every_pad_button_is_one_the_emulator_knows() {
    use PadButton::*;
    let (sock, _loads) = spawn_fake_server(false);
    let d = IpcPortalDriver::with_path(&sock);
    for button in [
        Cross, Circle, Square, Triangle, Start, Select, Up, Down, Left, Right, L1, R1,
    ] {
        d.press_button(button, 120)
            .unwrap_or_else(|e| panic!("{button:?}: {e}"));
    }

    let _ = std::fs::remove_file(&sock);
}

#[test]
fn button_press_refusals() {
    let fake = spawn_fake(false, false);
    let d = IpcPortalDriver::with_path(&fake.path);
    let refused = |ms| {
        d.press_button(PadButton::Cross, ms)
            .unwrap_err()
            .to_string()
    };

    d.press_button(PadButton::Cross, 1).expect("shortest press");
    d.press_button(PadButton::Cross, 5000)
        .expect("longest press");
    for ms in [0, 5001] {
        let err = refused(ms);
        assert!(err.contains("bad_duration"), "{ms} ms got: {err}");
    }

    fake.emu.lock().unwrap().no_pad = true;
    let err = refused(120);
    assert!(err.contains("pad_not_ready"), "got: {err}");

    // `PadButton` can't name an unknown button, so this one goes raw. The name
    // is checked first.
    let reply = ask(&fake.path, "BUTTON_PRESS L2 0");
    assert_eq!(reply, "ERR unknown_button");
    let err = proto::parse_ok(&reply).unwrap_err().to_string();
    assert!(err.contains("unknown_button"), "got: {err}");

    let _ = std::fs::remove_file(&fake.path);
}

#[test]
fn refused_load_leaves_the_portal_as_it_was() {
    let fake = spawn_fake(false, false);
    let d = IpcPortalDriver::with_path(&fake.path);
    let path = PathBuf::from("/pack/Fire/Spyro.sky");

    for (refusal, reason) in [
        // `portal_full` with all eight slots free.
        (LoadRefusal::FilledAfterCheck, "portal_full"),
        (LoadRefusal::OpenFailed, "open_failed"),
        (LoadRefusal::ReadFailed, "read_failed"),
    ] {
        fake.emu.lock().unwrap().refuse_next_load = Some(refusal);
        let err = d.load(slot(0), &path).unwrap_err().to_string();
        assert!(err.contains(reason), "got: {err}");
        assert!(
            d.read_slots()
                .unwrap()
                .iter()
                .all(|s| matches!(s, SlotState::Empty))
        );
    }
    d.load(slot(0), &path).expect("the refusal was one-off");

    let _ = std::fs::remove_file(&fake.path);
}

#[test]
fn a_figure_already_on_the_portal_is_refused() {
    let fake = spawn_fake(false, false);
    let d = IpcPortalDriver::with_path(&fake.path);
    let path = PathBuf::from("/pack/Fire/Spyro.sky");
    d.load(slot(0), &path).unwrap();

    let err = d.load(slot(1), &path).unwrap_err().to_string();
    assert!(err.contains("open_failed"), "got: {err}");
    let slots = d.read_slots().unwrap();
    assert!(
        matches!(&slots[0], SlotState::Loaded { display_name, .. } if display_name == "Spyro"),
        "got {:?}",
        slots[0]
    );
    assert!(slots[1..].iter().all(|s| matches!(s, SlotState::Empty)));

    // Clearing the slot releases the file.
    d.clear(slot(0)).unwrap();
    d.load(slot(1), &path).expect("free to load again");

    let _ = std::fs::remove_file(&fake.path);
}

#[test]
fn a_returning_figure_gets_its_old_slot_back() {
    let fake = spawn_fake(false, false);
    let d = IpcPortalDriver::with_path(&fake.path);
    let first = PathBuf::from("/pack/Spyro.sky");
    let second = PathBuf::from("/pack/Eruptor.sky");
    d.load(slot(0), &first).unwrap();
    d.load(slot(0), &second).unwrap();
    d.clear(slot(0)).unwrap();
    d.clear(slot(1)).unwrap();

    // Slot 0 is free and lower, but the emulator puts it back in slot 1; the
    // driver has to name the slot from the reply.
    d.load(slot(0), &second).unwrap();
    let slots = d.read_slots().unwrap();
    assert!(matches!(slots[0], SlotState::Empty));
    assert!(
        matches!(&slots[1], SlotState::Loaded { display_name, .. } if display_name == "Eruptor"),
        "got {:?}",
        slots[1]
    );

    let _ = std::fs::remove_file(&fake.path);
}
