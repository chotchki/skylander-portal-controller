use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use skylander_emu_harness::client::Client;
use skylander_emu_harness::control::Control;
use skylander_emu_harness::env;
use skylander_emu_harness::home::{self, HarnessHome, InitOptions, RealRpcs3};
use skylander_emu_harness::pad::InputScript;
use skylander_emu_harness::picture::{self, Mask, Picture};
use skylander_emu_harness::runner::{self, STEP};
use skylander_emu_harness::script::SessionScript;
use skylander_emu_harness::session::{self, BootOptions};
use skylander_emu_harness::template::{Anisotropy, GDB_PORT, ResolutionScale, VideoExtra};
use skylander_emu_harness::verbs::{Reply, Verb};

const USAGE: &str = "\
usage: emu-harness [--home <dir>] <command>   (the home is $HARNESS_HOME otherwise)
  home init --dump <dir> [--from <rpcs3 config dir>] [--gdb-port <n>]
      build the isolated home: dev_flash copied from --from (the real RPCS3 folder
      otherwise, only read), the games list from the dump's own title id, a silent
      config. <dir> is the folder holding PS3_GAME
  boot [--savestate <file>] [--ready-secs <n>] [--stall-secs <n>] [--hash-contents]
       [--gate-off] [--scale <25-800>] [--anisotropy <0|1|2|4|6|8|10|12|16>]
       [--video <key>=<value>]...
      boot $HARNESS_EXE in the home, hidden, and hold it until stdin closes (or
      Ctrl-C); then check the real RPCS3 folders are untouched. Output lands in a
      dir of its own under $HARNESS_OUT_DIR. --gate-off leaves SKYLANDER_HARNESS
      unset: every harness verb is refused, and a fatal error opens a DIALOG on
      the desktop. --scale and --anisotropy are RPCS3's Resolution Scale (percent)
      and Anisotropic Filter Override (0 is the game's own) for this boot; left
      out, neither is set. --video is another of its Video keys, by its own name
      (\"Minimum Scalable Dimension=512\"), of the few the harness knows
  state | pause-at <flip> | resume | screenshot | savestate
  pad-load <script.ron> <frame> | pad-clear | pad-state <port> [<frame>]
      against the session `boot` is holding in the home. state prints the product's
      STATE (status, frames, compile progress), with the gate on or off; frames is
      the counter pause-at and pad-load aim ahead of. pad-load clears both
      ports' schedules first (the paused frame's entry with them), then loads the
      script with its offset 0 on <frame>, ahead of the counter; pad-state prints
      what the guest read, its last read or <frame>'s first
  read <addr> <len>
      print guest memory at <addr> (0x hex or decimal) from that session, which
      has to be paused
  run <script.ron> [--ready-secs <n>] [--stall-secs <n>] [--hash-contents]
      boot $HARNESS_EXE, play the session script and end the session
  compare <reference> <other> [--bound <f> | --exact] [--mask <x,y,w,h>]...
      FLIP of two pictures (over --bound fails); --exact counts differing pixels
      and fails on any";

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

extern "C" fn interrupted(_: libc::c_int) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

pub fn run(args: &[String]) -> Result<()> {
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut home = None;
    if let ["--home", dir, ..] = args.as_slice() {
        home = Some(PathBuf::from(dir));
        args.drain(..2);
    }
    let home = || match &home {
        Some(dir) => Ok(dir.clone()),
        None => env::require(env::HOME),
    };
    match args.as_slice() {
        ["home", "init", rest @ ..] => home_init(&home()?, rest),
        ["boot", rest @ ..] => boot(&home()?, rest),
        ["run", script, rest @ ..] => run_script(&home()?, script, rest),
        ["compare", reference, other, rest @ ..] => compare(reference, other, rest),
        ["read", addr, len] => read(&home()?, addr, len),
        [
            verb @ ("state" | "pause-at" | "resume" | "screenshot" | "savestate"),
            rest @ ..,
        ] => step(&home()?, verb, rest),
        [verb @ ("pad-load" | "pad-clear" | "pad-state"), rest @ ..] => pad(&home()?, verb, rest),
        _ => bail!("{USAGE}"),
    }
}

fn home_init(root: &std::path::Path, mut rest: &[&str]) -> Result<()> {
    let real = RealRpcs3::of_this_user()?;
    let (mut dump, mut from, mut gdb_port) = (None, None, GDB_PORT);
    while let [flag, value, tail @ ..] = rest {
        rest = tail;
        match *flag {
            "--dump" => dump = Some(PathBuf::from(value)),
            "--from" => from = Some(PathBuf::from(value)),
            "--gdb-port" => gdb_port = value.parse().context("--gdb-port takes a port")?,
            _ => bail!("{USAGE}"),
        }
    }
    if !rest.is_empty() {
        bail!("{USAGE}");
    }
    let opts = InitOptions {
        dump: dump.context("home init takes --dump <dir>")?,
        firmware_from: from.unwrap_or_else(|| real.config_dir().to_path_buf()),
        gdb_port,
    };
    let built = home::init(root, &real, &opts)?;
    println!(
        "home ready: {} ({} from {})",
        built.root().display(),
        built.title_id(),
        built.dump().display()
    );
    Ok(())
}

/// The flags `boot` and `run` share, over the keys they both read.
/// `--savestate`, `--scale`, `--anisotropy` and `--video` are `boot`'s alone,
/// since a script's `Boot` names its own, and so is `--gate-off`, which also takes the
/// crash-dialog patch (H3) off.
fn boot_options(mut rest: &[&str], is_boot: bool) -> Result<BootOptions> {
    let mut opts = BootOptions::new(env::require(env::EXE)?, env::require(env::OUT_DIR)?);
    while let [flag, tail @ ..] = rest {
        rest = tail;
        match (*flag, rest) {
            ("--savestate", [file, tail @ ..]) if is_boot => {
                opts.savestate = Some(PathBuf::from(file));
                rest = tail;
            }
            ("--scale", [n, tail @ ..]) if is_boot => {
                let percent = n.parse().context("--scale takes a percentage")?;
                opts.video.scale = Some(ResolutionScale::new(percent)?);
                rest = tail;
            }
            ("--anisotropy", [n, tail @ ..]) if is_boot => {
                let level = n.parse().context("--anisotropy takes a number")?;
                opts.video.anisotropy = Some(Anisotropy::new(level)?);
                rest = tail;
            }
            ("--video", [key, tail @ ..]) if is_boot => {
                opts.video.add(VideoExtra::parse(key)?)?;
                rest = tail;
            }
            ("--ready-secs", [n, tail @ ..]) => {
                opts.ready_timeout = Duration::from_secs(n.parse()?);
                rest = tail;
            }
            ("--stall-secs", [n, tail @ ..]) => {
                opts.stall = Duration::from_secs(n.parse()?);
                rest = tail;
            }
            ("--hash-contents", _) => opts.hash_contents = true,
            ("--gate-off", _) if is_boot => opts.gate_off = true,
            ("--gate-off", _) => bail!(
                "run takes no --gate-off: without SKYLANDER_HARNESS the harness's own steps \
                 are refused and a fatal error opens a dialog on the desktop. \
                 Use `boot --gate-off` with someone at the screen"
            ),
            _ => bail!("{USAGE}"),
        }
    }
    Ok(opts)
}

/// An interrupt from here on ends the wait for the emulator or the session, and
/// the real folders are still compared.
fn catch_interrupts(opts: &mut BootOptions) {
    opts.cancel = Some(&INTERRUPTED);
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: the handler only stores to an atomic.
        unsafe {
            libc::signal(signal, interrupted as *const () as libc::sighandler_t);
        }
    }
}

fn run_script(root: &std::path::Path, script: &str, rest: &[&str]) -> Result<()> {
    let script = SessionScript::load(std::path::Path::new(script))?;
    let mut opts = boot_options(rest, false)?;
    let home = HarnessHome::open(root)?;
    catch_interrupts(&mut opts);
    let ended = runner::run(
        &script,
        &home,
        &RealRpcs3::of_this_user()?,
        opts,
        &mut |line| println!("{line}"),
    )?;
    println!(
        "passed ({:?}); the real RPCS3 folders: {} entries, unchanged",
        ended.shutdown, ended.real_entries
    );
    Ok(())
}

fn compare(reference: &str, other: &str, mut rest: &[&str]) -> Result<()> {
    let (mut bound, mut exact, mut masks) = (None, false, Vec::new());
    while let [flag, tail @ ..] = rest {
        rest = tail;
        match (*flag, rest) {
            ("--bound", [f, tail @ ..]) => {
                bound = Some(f.parse::<f64>().context("--bound takes a number")?);
                rest = tail;
            }
            ("--mask", [m, tail @ ..]) => {
                let n: Vec<u32> = m
                    .split(',')
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .context("--mask takes x,y,w,h")?;
                let [x, y, w, h] = n[..] else {
                    bail!("--mask takes x,y,w,h");
                };
                masks.push(Mask { x, y, w, h });
                rest = tail;
            }
            ("--exact", _) => exact = true,
            _ => bail!("{USAGE}"),
        }
    }
    if exact && bound.is_some() {
        bail!("{USAGE}");
    }
    let reference = Picture::load(std::path::Path::new(reference))?;
    let other = Picture::load(std::path::Path::new(other))?;
    if exact {
        let count = picture::differing_pixels(&reference, &other, &masks)?;
        if count > 0 {
            bail!("{count} pixels differ");
        }
        println!("equal");
    } else if let Some(bound) = bound {
        let judged = picture::judge(&reference, &other, &masks, bound)?;
        println!("FLIP {:.5}, bound {bound}", judged.score);
    } else {
        println!("FLIP {:.5}", picture::flip(&reference, &other, &masks)?);
    }
    Ok(())
}

fn read(root: &std::path::Path, addr: &str, len: &str) -> Result<()> {
    let number = |s: &str| match s.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16),
        None => s.parse(),
    };
    let addr = u32::try_from(number(addr).context("<addr> is a number")?)
        .context("<addr> is past the 32-bit address space")?;
    let len = number(len).context("<len> is a number")?;
    // The whole answer is printed, so keep it to what a terminal can hold.
    if len == 0 || len > 1 << 16 {
        bail!("<len> is 1 to 65536 bytes");
    }
    let home = HarnessHome::open(root)?;
    let (socket, _) = session::running(&home)?;
    let control = Control::new(&socket, &home.config_dir(), &home.log());
    let bytes = control.read_memory(addr, len as usize)?;
    for (n, row) in bytes.chunks(16).enumerate() {
        let hex: Vec<String> = row.iter().map(|b| format!("{b:02x}")).collect();
        println!("{:08x}  {}", addr as usize + n * 16, hex.join(" "));
    }
    Ok(())
}

fn boot(root: &std::path::Path, rest: &[&str]) -> Result<()> {
    let mut opts = boot_options(rest, true)?;
    let home = HarnessHome::open(root)?;
    catch_interrupts(&mut opts);
    let mut session = session::boot(&home, &RealRpcs3::of_this_user()?, &opts)?;
    println!("{}", session.identity().line());
    println!(
        "booted pid {}; output in {}; close stdin (Ctrl-D) or Ctrl-C to end",
        session.pid(),
        session.out_dir().display()
    );
    let (closed, on_close) = mpsc::channel();
    std::thread::spawn(move || {
        let mut sink = String::new();
        while matches!(std::io::stdin().read_line(&mut sink), Ok(n) if n > 0) {
            sink.clear();
        }
        let _ = closed.send(());
    });
    let exited = loop {
        if on_close.recv_timeout(Duration::from_millis(200)).is_ok()
            || INTERRUPTED.load(Ordering::SeqCst)
        {
            break Ok(());
        }
        if let Err(e) = session.check_alive() {
            break Err(e);
        }
    };
    let ended = session.end()?;
    println!(
        "ended ({:?}); the real RPCS3 folders: {} entries, unchanged",
        ended.shutdown, ended.real_entries
    );
    // An emulator that exited as the interrupt arrived is the interrupt's end.
    if INTERRUPTED.load(Ordering::SeqCst) {
        return Ok(());
    }
    exited
}

fn step(root: &std::path::Path, verb: &str, rest: &[&str]) -> Result<()> {
    let home = HarnessHome::open(root)?;
    let (socket, out) = session::running(&home)?;
    let control = Control::new(&socket, &home.config_dir(), &home.log());
    match (verb, rest) {
        ("state", []) => {
            let s = control.state()?;
            println!(
                "status={} frames={} progr={}/{} seg={}/{}",
                s.status, s.frames, s.progr_done, s.progr_total, s.seg_done, s.seg_total
            );
        }
        ("pause-at", [flip]) => {
            let state = control.pause_at(flip.parse().context("<flip> is a decimal")?, STEP)?;
            println!("paused: frames={}", state.frames);
        }
        ("resume", []) => {
            control.resume()?;
            println!("resumed");
        }
        ("screenshot", []) => {
            let shot = control.screenshot(&out, STEP)?;
            println!("{} flip={}", shot.path.display(), shot.flip);
        }
        ("savestate", []) => {
            let saved = control.savestate(&out, STEP)?;
            println!(
                "{} saved at frames={}, rebooted to {} frames={}, portal reconnected",
                saved.path.display(),
                saved.saved_at.frames,
                saved.rebooted.status,
                saved.rebooted.frames
            );
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}

fn pad(root: &std::path::Path, verb: &str, rest: &[&str]) -> Result<()> {
    let home = HarnessHome::open(root)?;
    let client = || session::running(&home).map(|(socket, _)| Client::new(socket));
    match (verb, rest) {
        ("pad-load", [file, base]) => {
            let base = base.parse().context("<frame> is a decimal")?;
            let text = std::fs::read_to_string(file).with_context(|| format!("reading {file}"))?;
            let script = InputScript::from_ron(&text).with_context(|| (*file).to_string())?;
            let lines = client()?.load_script(&script, base)?;
            println!("cleared both ports and loaded {lines} PAD lines from frame {base}");
        }
        ("pad-clear", []) => {
            client()?.send(Verb::PadClear)?;
            println!("cleared");
        }
        ("pad-state", [port, frame @ ..]) if frame.len() <= 1 => {
            let port = port.parse().context("<port> is 0 or 1")?;
            let flip = frame
                .first()
                .map(|f| f.parse().context("<frame> is a decimal"))
                .transpose()?;
            let Reply::PadRead(read) = client()?.send(Verb::PadState { port, flip })? else {
                bail!("PAD_STATE was answered without a read");
            };
            println!(
                "flip={} reads={} differ={} d1={:02x} d2={:02x} lx={} ly={} rx={} ry={}",
                read.flip,
                read.reads,
                read.differ,
                read.pad.digital1,
                read.pad.digital2,
                read.pad.left.x,
                read.pad.left.y,
                read.pad.right.x,
                read.pad.right.y
            );
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}
