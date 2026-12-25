//! A stand-in world for the launch: temp folders play the real RPCS3 folders
//! and the dump, and a shell script plays the emulator.

#![allow(dead_code)]

pub mod fake;
pub mod pine;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use skylander_disc_formats::sfo::builder::SfoBuilder;
use skylander_emu_harness::home::{self, HarnessHome, InitOptions, RealRpcs3};
use skylander_emu_harness::session::BootOptions;

/// Listens on the socket the harness gave it, as P1's listener does, and stays.
/// Without the test's stdin: `nc` sends what it reads there to its client, and
/// dies of SIGPIPE when that was a readiness probe, already gone (a git hook's
/// stdin holds the refs being pushed).
pub const SERVE: &str = r#"exec nc -lkU "$SKYLANDER_IPC_PATH" < /dev/null"#;

/// The strings a stand-in is told from a stock RPCS3 by, as a comment in it.
pub const MARKERS: &str = "# SKYLANDER_IPC_PATH SKYLANDER_SURFACE_2X SKYLANDER_HARNESS \
                           Harness: fatal error, exiting";

/// A child of the stand-in's own, left running: RPCS3's `rpcs3 --error` box is
/// one. Put ahead of a body; it holds the stand-in's output pipes, as that does.
pub const CHILD: &str = r#"sleep 300 & echo $! > "$HOME/child"
"#;

pub struct World {
    _tmp: tempfile::TempDir,
    pub root: PathBuf,
    pub real: RealRpcs3,
    pub home: HarnessHome,
}

pub fn put(path: &Path, bytes: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A port nothing listens on, below the range the system hands out. Counted and
/// not found by binding: a child some other test spawns at that instant would
/// inherit the listener and hold the port.
pub fn free_port() -> u16 {
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let block = (std::process::id() % 200) as u16 * 60;
    20_000 + block + NEXT.fetch_add(1, Ordering::Relaxed) % 60
}

impl World {
    pub fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let real = RealRpcs3::under(&root.join("user")).with_gdb_port(free_port());
        put(&real.config_dir().join("dev_flash/sys/a.sprx"), "flash");
        put(&real.config_dir().join("dev_hdd0/save"), "mine");
        put(
            &root.join("dump/PS3_GAME/PARAM.SFO"),
            SfoBuilder::disc_game("BLUS00001", "01.00", "01.00").build(),
        );
        put(&root.join("dump/PS3_GAME/USRDIR/EBOOT.BIN"), "stand-in");
        let home = home::init(
            &root.join("home"),
            &real,
            &InitOptions {
                dump: root.join("dump"),
                firmware_from: real.config_dir().to_path_buf(),
                gdb_port: free_port(),
            },
        )
        .unwrap();
        Self {
            _tmp: tmp,
            root,
            real,
            home,
        }
    }

    /// A program that answers `--version`, then writes its pid and what it was
    /// given into the home and runs `body`. [`MARKERS`] is where a real
    /// binary holds its patches' strings.
    pub fn stand_in(&self, name: &str, body: &str) -> PathBuf {
        let exe = self.root.join("bin").join(name);
        put(
            &exe,
            format!(
                "#!/bin/sh\n\
                 {MARKERS}\n\
                 case \"$*\" in *--version*) echo 'Debugger: 0'; echo 'RPCS3 stand-in'; exit 0;; esac\n\
                 echo $$ > \"$HOME/pid\"\n\
                 for a in \"$@\"; do printf 'arg=%s\\n' \"$a\"; done > \"$HOME/seen\"\n\
                 {{\n\
                 echo \"HOME=$HOME\"\n\
                 echo \"TMPDIR=$TMPDIR\"\n\
                 echo \"harness=${{SKYLANDER_HARNESS-unset}}\"\n\
                 echo \"borderless=${{SKYLANDER_BORDERLESS-unset}}\"\n\
                 echo \"surface2x=${{SKYLANDER_SURFACE_2X-unset}}\"\n\
                 echo \"config=${{RPCS3_CONFIG_DIR-unset}}\"\n\
                 }} >> \"$HOME/seen\"\n\
                 {body}\n"
            ),
        );
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        exe
    }

    pub fn options(&self, exe: PathBuf) -> BootOptions {
        BootOptions {
            ready_timeout: Duration::from_secs(20),
            stall: Duration::from_secs(10),
            ..BootOptions::new(exe, self.root.join("out"))
        }
    }

    /// The pid the stand-in wrote.
    pub fn emulator_pid(&self) -> i32 {
        std::fs::read_to_string(self.home.root().join("pid"))
            .expect("the stand-in ran")
            .trim()
            .parse()
            .unwrap()
    }

    /// The pid of the stand-in's own child ([`CHILD`], or a probe's).
    pub fn child_pid(&self, file: &str) -> i32 {
        std::fs::read_to_string(self.home.root().join(file))
            .expect("the stand-in started its child")
            .trim()
            .parse()
            .unwrap()
    }

    pub fn seen(&self) -> String {
        std::fs::read_to_string(self.home.root().join("seen")).unwrap()
    }
}

/// By pid: whether the process exists.
pub fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 sends nothing, it only asks.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// Waits for `pid` to go, failing after 20 s. The longest the design takes is a
/// killed harness's deaf child: the watchdog's SIGKILL comes 10 to 11 s after
/// the harness dies, plus one poll (openspec AY.104). The rest of the 20 is for
/// a busy machine to run that.
pub fn gone(pid: i32) {
    let asked = Instant::now();
    let deadline = asked + Duration::from_secs(20);
    while alive(pid) {
        if Instant::now() > deadline {
            // What it was, and whether a watchdog is still at it, before the
            // evidence goes.
            let processes = std::process::Command::new("/bin/ps")
                .args(["-axo", "pid,ppid,pgid,stat,etime,command"])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                .unwrap_or_default();
            let near: Vec<String> = processes
                .lines()
                .filter(|l| {
                    l.split_whitespace().take(3).any(|f| f == pid.to_string())
                        || l.contains("read -r pid")
                })
                // The watchdog's script spans lines; its first is enough.
                .map(|l| l.chars().take(100).collect())
                .collect();
            // Don't leave it behind.
            // SAFETY: a pid this test started.
            unsafe { libc::kill(pid, libc::SIGKILL) };
            panic!(
                "pid {pid} outlived the harness by {:?}:\n{}",
                asked.elapsed(),
                near.join("\n")
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A stand-in that is the fake: P1's and PINE's sockets are links to it. On the
/// emulator's SIGTERM it gives a PINE client a moment to be gone, as the real
/// stop waits on one, and writes down whether it went.
pub fn stand_in_over(world: &World, fake: &fake::Fake) -> PathBuf {
    let dir = fake.dir.path().display();
    // PINE's first: the emulator binds it before P1's, whose socket is what says
    // the boot is ready.
    let body = format!(
        r#"ln -s '{pine}' "$TMPDIR/rpcs3.sock"
ln -s '{socket}' "$SKYLANDER_IPC_PATH"
trap 'n=0; while [ -e "{dir}/pine-open" ] && [ $n -lt 40 ]; do sleep 0.05; n=$((n+1)); done
if [ -e "{dir}/pine-open" ]; then echo stopped with PINE open; else echo stopped; fi > "{dir}/stopped"
kill $!; exit 0' TERM
sleep 60 &
wait"#,
        socket = fake.socket.display(),
        pine = fake.pine.display(),
    );
    world.stand_in("rpcs3", &body)
}
