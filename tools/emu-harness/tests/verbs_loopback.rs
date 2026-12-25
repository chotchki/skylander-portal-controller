//! The harness verbs against the fake of P1's listener in `common/fake.rs`.

#![cfg(unix)]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use common::fake::*;
use common::{World, put};
use skylander_emu_harness::client::Client;
use skylander_emu_harness::control::Control;
use skylander_emu_harness::home::{HomeLock, SESSION};
use skylander_emu_harness::pad::{Ds3Pad, InputScript, Stick};
use skylander_emu_harness::verbs::{PadRead, Refusal, Reply, ReplyError, Verb};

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
    assert!(std::fs::read_dir(fake.dir.path()).unwrap().all(|e| {
        let name = e.unwrap().file_name();
        name == "ipc.sock" || name == "rpcs3.sock"
    }));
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
    // Flip 101 came before the script: the host's input.
    for (flip, port0, port1) in [
        (101, Ds3Pad::REST, Ds3Pad::REST),
        (103, first, Ds3Pad::REST),
        (104, first, Ds3Pad::REST),
        (105, first, pressed),
        (106, left, pressed),
        (108, left, pressed),
    ] {
        assert_eq!(read(&client, 0, flip).pad, port0, "port 0 at {flip}");
        assert_eq!(read(&client, 1, flip).pad, port1, "port 1 at {flip}");
    }
    // The guest never read the flip the run paused on, and read the next twice.
    let paused_on = client.send(Verb::PadState {
        port: 0,
        flip: Some(102),
    });
    assert_eq!(refusal(paused_on), Refusal::NoRead);
    assert_eq!(read(&client, 0, 103).reads, 2);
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
    assert_eq!((saved.rebooted.frames, saved.refused), (2, 0));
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
    assert!(
        err.contains("turned the savestate down 10 times, last at frame"),
        "{err}"
    );
    assert!(err.contains("Failed to savestate: made up"), "{err}");
    assert!(start.elapsed() < STEP, "waited out the stall instead");
}

/// Asked again at the same pause RPCS3 turns it down again, so each try is a
/// flip further on (seen live, openspec AZ.110).
#[test]
fn a_savestate_turned_down_at_a_pause_is_asked_for_again_a_flip_on() {
    let fake = Fake::start(true);
    let control = fake.control();
    assert_eq!(control.pause_at(105, STEP).unwrap().frames, 105);
    fake.set(|e| {
        e.unsavable_before = 107;
        e.received.clear();
    });
    let out = tempfile::tempdir().unwrap();
    let saved = control.savestate(out.path(), STEP).unwrap();
    assert_eq!((saved.saved_at.frames, saved.refused), (107, 2));
    assert_eq!(std::fs::read(&saved.path).unwrap(), STATE_BYTES);
    fake.set(|e| {
        assert_eq!(
            e.received,
            [
                "SAVESTATE",
                "PAUSE_AT 106",
                "RESUME",
                "SAVESTATE",
                "PAUSE_AT 107",
                "RESUME",
                "SAVESTATE",
            ]
        );
    });
}

/// Seen live: RPCS3 can compile shaders for minutes before its first frame, and
/// `STATE` says `starting` and nothing else all the while.
#[test]
fn a_starting_emulator_is_given_longer_than_the_stall() {
    let fake = Fake::start(true);
    let stall = Duration::from_millis(200);
    fake.set(|e| (e.booting, e.frames) = (20, 0));
    let start = std::time::Instant::now();
    assert!(fake.control().wait_rendering(stall).unwrap().frames > 0);
    assert!(start.elapsed() > 2 * stall, "it never outlasted the stall");
    // Only there: a paused run that shows no frame is given up on.
    fake.set(|e| (e.status, e.frames) = (Status::Paused, 0));
    let err = gives_up(fake.control(), stall);
    assert!(format!("{err:#}").contains("nothing moved for 200ms"));
}

/// How `wait_rendering` fails, itself failing when it hasn't by [`STEP`].
fn gives_up(control: Control, stall: Duration) -> anyhow::Error {
    let (done, waited) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let _ = done.send(control.wait_rendering(stall));
    });
    let waited = waited.recv_timeout(STEP);
    waited.expect("still waiting").unwrap_err()
}

/// RPCS3 can die while it still reads `starting` (openspec AZ.123's abort is at
/// its start). Then nothing answers, and the longer wait isn't for that.
#[test]
fn an_emulator_that_dies_while_starting_is_given_up_on_at_the_stall() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("ipc.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let gone = socket.clone();
    let emulator = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        (&stream)
            .write_all(b"OK status=starting frames=0 progr=0/0 seg=0/0\n")
            .unwrap();
        std::fs::remove_file(gone).unwrap();
        line
    });
    let control = Control::new(&socket, dir.path(), &dir.path().join("RPCS3.log"));
    let err = gives_up(control, Duration::from_millis(200));
    assert!(
        format!("{err:#}").contains("STATE hasn't answered for 200ms"),
        "{err:#}"
    );
    assert_eq!(emulator.join().unwrap(), "STATE\n");
}

/// Seen live now and then: the state is good, and that one load of it dies in
/// RPCS3's own code.
#[test]
fn a_reboot_that_freezes_is_reported_with_the_states_path() {
    let fake = Fake::start(true);
    fake.set(|e| e.restore_freezes = true);
    let out = tempfile::tempdir().unwrap();
    let control = fake.control();
    let start = std::time::Instant::now();
    let err = format!("{:#}", control.savestate(out.path(), STEP).unwrap_err());
    assert!(err.contains("the state is written ("), "{err}");
    assert!(err.contains("RPCS3 reports frozen at frame 0"), "{err}");
    assert!(start.elapsed() < STEP, "waited out the stall instead");
    let err = format!("{:#}", control.savestate(out.path(), STEP).unwrap_err());
    assert!(err.contains("nothing to save"), "{err}");
}

/// While the modules compile RPCS3 takes the request with its own progress
/// screen, answers `OK flip=0` and writes nothing.
#[test]
fn a_shot_before_the_first_frame_is_refused_and_not_waited_for() {
    let fake = Fake::start(true);
    fake.set(|e| e.frames = 0);
    let out = tempfile::tempdir().unwrap();
    let start = std::time::Instant::now();
    let err = fake
        .control()
        .screenshot(out.path(), STEP)
        .unwrap_err()
        .to_string();
    assert!(err.contains("before the game's first frame"), "{err}");
    assert!(start.elapsed() < STEP, "waited for a file");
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
