//! A session over the fake emulator: the launch runs a shell script that puts
//! the fake's two sockets where the session looks for its own. PINE's ownership,
//! paused reads, and whole scripted runs. No RPCS3 runs here.

#![cfg(unix)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use common::fake::{FIGURE_BYTES, Fake, Status};
use common::{CHILD, World, alive, gone, put, stand_in_over as stand_in};
use skylander_emu_harness::home::SESSION;
use skylander_emu_harness::runner;
use skylander_emu_harness::script::SessionScript;
use skylander_emu_harness::session::{self, BootOptions, Session};
use skylander_emu_harness::{EmuStatus, Span};

const STEP: Duration = Duration::from_secs(5);
/// As long as a figure, and nothing else like one.
const FIGURE: [u8; FIGURE_BYTES] = [0x5A; FIGURE_BYTES];

fn world_and_fake() -> (World, Fake) {
    let world = World::new();
    let fake = Fake::start_over(true, Some(&world.home.config_dir()));
    (world, fake)
}

fn boot(world: &World, fake: &Fake) -> Session {
    let exe = stand_in(world, fake);
    session::boot(&world.home, &world.real, &world.options(exe)).unwrap()
}

fn paused(fake: &Fake) {
    fake.set(|e| e.status = Status::Paused);
}

/// Mapped at 0x1000 to 0x3000 and 0xF000 to 0x11000, the rest not.
fn map(fake: &Fake) {
    fake.set(|e| {
        let ramp = |len: usize| (0..len).map(|i| (i % 251) as u8).collect::<Vec<u8>>();
        e.memory.insert(0x1000, ramp(0x2000));
        e.memory.insert(0xF000, ramp(0x2000));
    });
}

fn stopped(fake: &Fake) -> String {
    std::fs::read_to_string(fake.dir.path().join("stopped")).expect("the stop was seen")
}

#[test]
fn a_paused_read_returns_the_bytes_and_keeps_one_connection() {
    let (world, fake) = world_and_fake();
    map(&fake);
    let mut session = boot(&world, &fake);
    paused(&fake);
    let expected: Vec<u8> = (3..3 + 20).map(|i| (i % 251) as u8).collect();
    assert_eq!(session.read_memory(0x1003, 20).unwrap(), expected);
    assert_eq!(session.read_memory(0x1003, 1).unwrap(), [3]);
    assert_eq!(session.pine_version().unwrap(), "RPCS3 fake");
    assert_eq!(session.pine_title_id().unwrap(), "FAKE00000");
    assert_eq!(session.pine_status().unwrap(), EmuStatus::Paused);
    session.end().unwrap();
    let opens = fake
        .trace
        .events()
        .iter()
        .filter(|e| *e == "pine open")
        .count();
    assert_eq!(opens, 1, "{:?}", fake.trace.events());
}

#[test]
fn a_read_of_a_running_emulator_or_an_unmapped_address_is_refused_naming_it() {
    let (world, fake) = world_and_fake();
    map(&fake);
    let mut session = boot(&world, &fake);
    let refused = |session: &mut Session, addr, len| {
        format!("{:#}", session.read_memory(addr, len).unwrap_err())
    };

    let error = refused(&mut session, 0x1000, 8);
    assert!(error.contains("reading 8 bytes at 0x00001000"), "{error}");
    assert!(error.contains("Running before the read"), "{error}");
    assert!(!fake.trace.events().iter().any(|e| e == "pine read"));

    paused(&fake);
    let error = refused(&mut session, 0x2FFC, 8);
    assert!(error.contains("reading 8 bytes at 0x00002ffc"), "{error}");
    assert!(error.contains("unmapped"), "{error}");
    // The failed batch left the connection usable.
    assert_eq!(session.read_memory(0x1000, 2).unwrap(), [0, 1]);

    // An answer cut short leaves that connection out of step: the next read
    // opens another.
    fake.set(|e| e.cuts_a_read_short = true);
    let error = refused(&mut session, 0x1000, 4);
    assert!(error.contains("the rest of PINE's reply"), "{error}");
    assert_eq!(session.read_memory(0x1000, 2).unwrap(), [0, 1]);

    // Another client resuming under the read: not one moment in time.
    fake.set(|e| e.resumes_under_a_read = true);
    let error = refused(&mut session, 0x1000, 4);
    assert!(error.contains("Running after the read"), "{error}");
    session.end().unwrap();
}

#[test]
fn a_scan_finds_the_pattern_across_reads_and_reports_what_it_could_not_read() {
    let (world, fake) = world_and_fake();
    map(&fake);
    let pattern = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE];
    fake.set(|e| {
        let put = |m: &mut Vec<u8>, at: usize| m[at..at + 5].copy_from_slice(&pattern);
        // Unaligned, aligned, over the 64 KiB read boundary, and past the span.
        let low = e.memory.get_mut(&0x1000).unwrap();
        put(low, 0x0101);
        put(low, 0x0200);
        put(low, 0x1FF0);
        put(e.memory.get_mut(&0xF000).unwrap(), 0x0FFE);
    });
    let mut session = boot(&world, &fake);
    let span = |start, len| Span { start, len };
    let spans = [
        span(0x1000, 0x1FF0),
        span(0x3000, 0x2000),
        span(0xF000, 0x2000),
    ];
    let refused = format!("{:#}", session.scan(&spans, &pattern, 1).unwrap_err());
    assert!(refused.contains("Running before the search"), "{refused}");
    assert!(refused.contains("8176 bytes at 0x00001000"), "{refused}");

    paused(&fake);
    let found = session.scan(&spans, &pattern, 1).unwrap();
    assert_eq!(found.hits, [0x1101, 0x1200, 0xFFFE]);
    // 0x3000 to 0x5000, a 4 KiB page at a time.
    assert_eq!(
        found.unreadable,
        [span(0x3000, 0x1000), span(0x4000, 0x1000)]
    );
    assert_eq!(found.bytes, 0x1FF0 + 0x2000);
    assert_eq!(session.scan(&spans, &pattern, 4).unwrap().hits, [0x1200]);
    // Two halves either side of an unreadable gap are no match.
    fake.set(|e| {
        e.memory.get_mut(&0x1000).unwrap()[0x1FFE..].copy_from_slice(&pattern[..2]);
        e.memory.get_mut(&0xF000).unwrap()[..3].copy_from_slice(&pattern[2..]);
    });
    let across = session.scan(&[span(0x2000, 0xE000)], &pattern, 1).unwrap();
    assert_eq!(across.hits, [0x2FF0]);
    let error = format!("{:#}", session.scan(&spans, &[], 1).unwrap_err());
    assert!(error.contains("at least a byte"), "{error}");
    let past = [span(u32::MAX - 3, 8)];
    let error = format!("{:#}", session.scan(&past, &[1], 1).unwrap_err());
    assert!(error.contains("8 bytes at 0xfffffffc runs past"), "{error}");
    session.end().unwrap();
}

/// The events from the first PINE connection on.
fn pine_events(fake: &Fake) -> Vec<String> {
    fake.trace
        .events()
        .into_iter()
        .filter(|e| e.starts_with("pine") || e.starts_with("SAVESTATE"))
        .filter(|e| e != "pine read")
        .collect()
}

#[test]
fn a_savestate_with_pine_open_closes_it_first() {
    let (world, fake) = world_and_fake();
    map(&fake);
    let mut session = boot(&world, &fake);
    paused(&fake);
    session.read_memory(0x1000, 4).unwrap();
    session.savestate(STEP).unwrap();
    assert_eq!(
        pine_events(&fake),
        ["pine open", "pine close", "SAVESTATE with PINE closed"]
    );
    // The next read connects again.
    session.read_memory(0x1000, 4).unwrap();
    // As the borrowed control's savestate does. The fake says it rebooted by
    // the counter starting over, so put it well past a reboot's 2 flips.
    fake.set(|e| e.frames = 500);
    session
        .control()
        .savestate(session_out(&world).as_path(), STEP)
        .unwrap();
    assert_eq!(
        pine_events(&fake)[3..],
        ["pine open", "pine close", "SAVESTATE with PINE closed"]
    );
    session.end().unwrap();
}

fn session_out(world: &World) -> PathBuf {
    session::running(&world.home).unwrap().1
}

#[test]
fn the_end_closes_pine_before_it_stops_the_emulator() {
    for dropped in [false, true] {
        let (world, fake) = world_and_fake();
        map(&fake);
        let mut session = boot(&world, &fake);
        paused(&fake);
        session.read_memory(0x1000, 4).unwrap();
        if dropped {
            drop(session);
        } else {
            session.end().unwrap();
        }
        assert_eq!(stopped(&fake), "stopped\n", "dropped: {dropped}");
    }
}

/// One end owes all three: PINE closed before the stop, what the emulator
/// started killed with it, and the real folders compared.
#[test]
fn an_end_with_pine_open_kills_the_group_and_still_compares_the_real_folders() {
    let (world, fake) = world_and_fake();
    map(&fake);
    let added = world.real.config_dir().join("added");
    let exe = stand_in(&world, &fake);
    let body = std::fs::read_to_string(&exe).unwrap().replacen(
        "ln -s '",
        &format!("{CHILD}echo x > '{}'\nln -s '", added.display()),
        1,
    );
    std::fs::write(&exe, body).unwrap();
    let mut session = session::boot(&world.home, &world.real, &world.options(exe)).unwrap();
    paused(&fake);
    session.read_memory(0x1000, 4).unwrap();
    let (pid, child) = (world.emulator_pid(), world.child_pid("child"));
    assert!(alive(child));

    let error = format!("{:#}", session.end().unwrap_err());
    assert!(error.contains("changed during the session"), "{error}");
    assert_eq!(stopped(&fake), "stopped\n");
    gone(pid);
    gone(child);
}

/// Gradients, so a FLIP of it against itself and against another is meaningful.
fn png(path: &Path, shift: u8) -> Vec<u8> {
    let image = image::RgbImage::from_fn(96, 64, |x, y| {
        image::Rgb([(x * 2) as u8, (y * 3) as u8, shift])
    });
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    image.save(path).unwrap();
    std::fs::read(path).unwrap()
}

/// A session script in a folder of its own, with its pad script, figure and
/// reference; the fake's screenshot is the gradient the reference holds.
struct Scripted {
    world: World,
    fake: Fake,
    folder: PathBuf,
}

impl Scripted {
    fn new() -> Self {
        let (world, fake) = world_and_fake();
        let folder = world.root.join("script");
        let shot = png(&folder.join("refs/same.png"), 40);
        png(&folder.join("refs/other.png"), 240);
        fake.set(|e| e.shot = shot);
        put(&folder.join("figure.sky"), FIGURE);
        put(
            &folder.join("pads.ron"),
            "(steps: [(at: 0, pads: {0: (buttons: [South])}), (at: 3, pads: {0: ()})])",
        );
        Self {
            world,
            fake,
            folder,
        }
    }

    fn script(&self, steps: &str) -> SessionScript {
        SessionScript::from_ron(&format!("(steps: [Boot(), {steps}])"), &self.folder).unwrap()
    }

    fn options(&self) -> BootOptions {
        self.world.options(stand_in(&self.world, &self.fake))
    }

    /// Runs it, returning the lines it said and how it ended.
    fn run(&self, steps: &str, opts: BootOptions) -> (Vec<String>, anyhow::Result<session::Ended>) {
        let mut said = Vec::new();
        let ended = runner::run(
            &self.script(steps),
            &self.world.home,
            &self.world.real,
            opts,
            &mut |line| said.push(line.to_owned()),
        );
        (said, ended)
    }

    /// The one session dir under the output root.
    fn out_dir(&self) -> PathBuf {
        let mut dirs = std::fs::read_dir(self.world.root.join("out")).unwrap();
        let dir = dirs.next().unwrap().unwrap().path();
        assert!(dirs.next().is_none());
        dir
    }

    /// The session's own end ran: the emulator gone, its file removed, the real
    /// folders compared.
    fn ended_properly(&self) {
        gone(self.world.emulator_pid());
        assert!(!self.world.home.root().join(SESSION).exists());
        let report = std::fs::read_to_string(self.out_dir().join("real-folders.txt")).unwrap();
        assert!(report.ends_with("entries, unchanged\n"), "{report}");
    }
}

#[test]
fn a_whole_scripted_session_places_shoots_compares_and_clears() {
    let scripted = Scripted::new();
    let steps = r#"
        WaitFrame(frame: 120),
        Pads(script: "pads.ron"),
        Load(figure: "figure.sky"),
        Screenshot(name: "placed"),
        Compare(shot: "placed", reference: "refs/same.png", bound: 0.001),
        Clear(slot: 0),
    "#;
    let (said, ended) = scripted.run(steps, scripted.options());
    let ended = ended.unwrap();
    scripted.ended_properly();
    let out = scripted.out_dir();
    assert_eq!(ended.out_dir, out);
    assert!(out.join("placed.png").is_file());
    assert!(
        said.iter()
            .any(|l| l.contains("step 6: shot \"placed\" matches")),
        "{said:?}"
    );

    // The product's LOAD got a copy under the session's dir, not the file.
    let copy = out.join("load-4-figure.sky");
    let events = scripted.fake.trace.events();
    let loaded = format!("LOAD {}", copy.display());
    let order: Vec<&str> = events
        .iter()
        .map(String::as_str)
        .filter(|e| {
            ["PAUSE_AT", "PAD_CLEAR", "LOAD", "SCREENSHOT", "CLEAR "]
                .iter()
                .any(|p| e.starts_with(p))
        })
        .collect();
    // The pads run from the paused frame 120 to the frame after their last step.
    assert_eq!(
        order,
        [
            "PAUSE_AT 120",
            "PAD_CLEAR",
            "PAUSE_AT 125",
            loaded.as_str(),
            "SCREENSHOT",
            "CLEAR 0",
        ]
    );
    assert_eq!(std::fs::read(&copy).unwrap(), FIGURE);
    assert_eq!(
        std::fs::read(scripted.folder.join("figure.sky")).unwrap(),
        FIGURE
    );
    // The guest read the script's press on its frame.
    scripted.fake.set(|e| {
        let (_, pad, _) = e.pads[0].history[&121];
        assert_eq!(pad.digital2, 0x40);
    });
}

#[test]
fn a_compare_over_its_bound_fails_with_both_numbers_and_still_ends() {
    let scripted = Scripted::new();
    let (_, ended) = scripted.run(
        r#"Screenshot(name: "a"), Compare(shot: "a", reference: "refs/other.png", bound: 0.001), Load(figure: "figure.sky")"#,
        scripted.options(),
    );
    let error = format!("{:#}", ended.unwrap_err());
    assert!(error.contains("step 3 failed"), "{error}");
    assert!(error.contains("over the bound 0.001"), "{error}");
    assert!(error.contains("FLIP 0."), "{error}");
    assert!(error.contains("ended cleanly after it"), "{error}");
    // Nothing after the failing step ran.
    assert!(
        !scripted
            .fake
            .trace
            .events()
            .iter()
            .any(|e| e.starts_with("LOAD"))
    );
    scripted.ended_properly();
}

#[test]
fn a_step_the_emulator_refuses_ends_the_session_too() {
    let scripted = Scripted::new();
    let (_, ended) = scripted.run("Clear(slot: 3)", scripted.options());
    let error = format!("{:#}", ended.unwrap_err());
    assert!(error.contains("step 2 failed"), "{error}");
    assert!(error.contains("not_loaded"), "{error}");
    scripted.ended_properly();
}

#[test]
fn a_failing_step_and_a_changed_real_folder_are_both_reported() {
    let scripted = Scripted::new();
    let added = scripted.world.real.config_dir().join("added");
    let exe = stand_in(&scripted.world, &scripted.fake);
    let mut body = std::fs::read_to_string(&exe).unwrap();
    // Before P1's socket, so it has happened by the time the boot returns.
    body = body.replace(
        "ln -s '",
        &format!("[ -e '{0}' ] || echo x > '{0}'\nln -s '", added.display()),
    );
    std::fs::write(&exe, body).unwrap();
    let (_, ended) = scripted.run("Clear(slot: 3)", scripted.world.options(exe));
    let error = format!("{:#}", ended.unwrap_err());
    assert!(error.contains("not_loaded"), "{error}");
    assert!(error.contains("changed during the session"), "{error}");
    gone(scripted.world.emulator_pid());
}

#[test]
fn a_wait_right_after_the_boot_waits_for_the_renderer() {
    let scripted = Scripted::new();
    scripted.fake.set(|e| {
        e.frames = 0;
        e.renderer = false;
        e.booting = 3;
    });
    let (_, ended) = scripted.run("WaitFrame(frame: 40)", scripted.options());
    ended.unwrap();
}

/// A wait the counter never reaches: the fake's stands still, so only the flag
/// ends it.
#[test]
fn an_interrupt_ends_a_wait_and_the_session() {
    static STOP: AtomicBool = AtomicBool::new(false);
    let scripted = Scripted::new();
    scripted.fake.set(|e| e.status = Status::Stopped);
    let opts = BootOptions {
        cancel: Some(&STOP),
        ..scripted.options()
    };
    let emu = std::sync::Arc::clone(&scripted.fake.emu);
    let interrupter = std::thread::spawn(move || {
        // The step asks twice before its `PAUSE_AT`, then once a poll.
        let deadline = Instant::now() + Duration::from_secs(20);
        while emu.lock().unwrap().states < 4 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        STOP.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    let start = Instant::now();
    let (_, ended) = scripted.run("WaitFrame(frame: 5000)", opts);
    interrupter.join().unwrap();
    let error = format!("{:#}", ended.unwrap_err());
    assert!(error.contains("interrupted while waiting"), "{error}");
    assert!(start.elapsed() < Duration::from_secs(30), "{error}");
    scripted.ended_properly();
}

/// The socket opens before `Start Paused`'s pause, and the restored game can't
/// see the portal until P5's `RECONNECT`.
#[test]
fn a_booted_state_is_at_its_pause_and_reconnected_before_the_next_step() {
    let scripted = Scripted::new();
    scripted.fake.set(|e| {
        e.frames = 0;
        e.renderer = false;
        e.booting = 3;
        e.start_paused = true;
    });
    put(&scripted.folder.join("a.SAVESTAT.zst"), "made up");
    let script = SessionScript::from_ron(
        r#"(steps: [Boot(savestate: "a.SAVESTAT.zst"), Pads(script: "pads.ron"), Load(figure: "figure.sky")])"#,
        &scripted.folder,
    )
    .unwrap();
    runner::run(
        &script,
        &scripted.world.home,
        &scripted.world.real,
        scripted.options(),
        &mut |_| {},
    )
    .unwrap();
    let events = scripted.fake.trace.events();
    let order: Vec<&str> = events.iter().filter_map(|e| e.split(' ').next()).collect();
    assert_eq!(order, ["RECONNECT", "PAD_CLEAR", "PAUSE_AT", "LOAD"]);
    scripted.ended_properly();
}

/// A `RECONNECT` shows a game saved with a figure placed that its portal is
/// empty now (openspec AZ.140).
#[test]
fn a_booted_state_told_not_to_reconnect_is_held_and_resumed_without_it() {
    let scripted = Scripted::new();
    scripted.fake.set(|e| {
        e.frames = 0;
        e.renderer = false;
        e.booting = 3;
        e.start_paused = true;
    });
    put(&scripted.folder.join("a.SAVESTAT.zst"), "made up");
    let script = SessionScript::from_ron(
        r#"(steps: [Boot(savestate: "a.SAVESTAT.zst", reconnect: false), Pads(script: "pads.ron")])"#,
        &scripted.folder,
    )
    .unwrap();
    let mut said = Vec::new();
    runner::run(
        &script,
        &scripted.world.home,
        &scripted.world.real,
        scripted.options(),
        &mut |line| said.push(line.to_owned()),
    )
    .unwrap();
    assert!(
        said.iter().any(|l| l.contains("the state paused at frame")),
        "{said:?}"
    );
    let events = scripted.fake.trace.events();
    let order: Vec<&str> = events.iter().filter_map(|e| e.split(' ').next()).collect();
    assert_eq!(order, ["PAD_CLEAR", "PAUSE_AT"]);
    scripted.ended_properly();
}

#[test]
fn a_scripts_boot_carries_its_video_settings_to_the_config() {
    let scripted = Scripted::new();
    let script = SessionScript::from_ron(
        r#"(steps: [Boot(scale: 300, anisotropy: 8, video: ["Minimum Scalable Dimension=512"])])"#,
        &scripted.folder,
    )
    .unwrap();
    runner::run(
        &script,
        &scripted.world.home,
        &scripted.world.real,
        scripted.options(),
        &mut |_| {},
    )
    .unwrap();
    let config = scripted.world.home.config_dir().join("config.yml");
    let written = std::fs::read_to_string(config).unwrap();
    assert!(written.contains("  Resolution Scale: 300\n"), "{written}");
    assert!(
        written.contains("  Anisotropic Filter Override: 8\n"),
        "{written}"
    );
    assert!(
        written.contains("  Minimum Scalable Dimension: 512\n"),
        "{written}"
    );
    scripted.ended_properly();
}

/// The emulator opens what it loads for writing.
#[test]
fn a_read_only_figure_is_placed() {
    use std::os::unix::fs::PermissionsExt;
    let scripted = Scripted::new();
    let figure = scripted.folder.join("figure.sky");
    std::fs::set_permissions(&figure, std::fs::Permissions::from_mode(0o444)).unwrap();
    let (_, ended) = scripted.run(r#"Load(figure: "figure.sky")"#, scripted.options());
    ended.unwrap();
}

/// `SCREENSHOT` answers before RPCS3 has written the file, which may never come.
#[test]
fn an_interrupt_ends_the_wait_for_a_shots_file() {
    static STOP: AtomicBool = AtomicBool::new(false);
    let scripted = Scripted::new();
    scripted.fake.set(|e| e.shot = b"never whole".to_vec());
    let opts = BootOptions {
        cancel: Some(&STOP),
        ..scripted.options()
    };
    let shared = std::sync::Arc::clone(&scripted.fake.trace);
    let interrupter = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !shared.events().iter().any(|e| e == "SCREENSHOT") && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        STOP.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    let start = Instant::now();
    let (_, ended) = scripted.run(r#"Screenshot(name: "a")"#, opts);
    interrupter.join().unwrap();
    let error = format!("{:#}", ended.unwrap_err());
    assert!(error.contains("interrupted while waiting"), "{error}");
    assert!(start.elapsed() < Duration::from_secs(40), "{error}");
    scripted.ended_properly();
}
