//! What a launcher that was killed outright left running (openspec AX.121).
//!
//! Nothing runs in a process that gets SIGKILL or `abort()`, so each product
//! launch writes down the emulator it started, and the next start of the same
//! install ends it. A record names the emulator and the launcher by pid AND the
//! time each process started (pids are reused), and the emulator's executable.
//! All of it has to match before anything is signalled.
//!
//! macOS only: elsewhere no process can be identified, so nothing is written
//! and nothing is ended (Windows has its Job Object).

use std::ffi::OsString;
use std::io::{self, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

/// The record files' extension. Anything else in the folder isn't read.
const EXTENSION: &str = "emulator";

/// One process: a pid alone may be anybody's by now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Identity {
    pid: libc::pid_t,
    /// When it started, in seconds and microseconds.
    start: (u64, u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Record {
    emulator: Identity,
    /// The launcher that started it. While it runs, the emulator is its own.
    owner: Identity,
    exe: PathBuf,
}

/// What the system says of a recorded process now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Now {
    /// Pid and start time both match what was recorded.
    Same,
    /// No process has the pid, or another one does.
    Gone,
    /// There is one and it can't be read.
    Unknown,
}

/// A process as the system describes it: when it started, and whether it has
/// ended and is only waiting to be reaped.
struct Info {
    start: (u64, u64),
    zombie: bool,
}

#[cfg(target_os = "macos")]
fn info(pid: libc::pid_t) -> Option<Info> {
    // SAFETY: a zeroed `proc_bsdinfo` is plain integers, and the call writes no
    // more than the size it is given.
    let (info, read) = unsafe {
        let mut info: libc::proc_bsdinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        // The 1 has it describe a zombie too, which would otherwise look like
        // a process that can't be read.
        let read = libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 1, (&raw mut info).cast(), size);
        (info, read == size)
    };
    read.then_some(Info {
        start: (info.pbi_start_tvsec, info.pbi_start_tvusec),
        zombie: info.pbi_status == libc::SZOMB,
    })
}

/// The start of the process `pid`, if it is running and can be read.
fn started(pid: libc::pid_t) -> Option<(u64, u64)> {
    info(pid).filter(|i| !i.zombie).map(|i| i.start)
}

#[cfg(target_os = "macos")]
fn executable(pid: libc::pid_t) -> Option<PathBuf> {
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is as long as the length given.
    let len = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    path.truncate(usize::try_from(len).ok().filter(|&n| n > 0)?);
    Some(OsString::from_vec(path).into())
}

#[cfg(not(target_os = "macos"))]
fn info(_pid: libc::pid_t) -> Option<Info> {
    None
}

#[cfg(not(target_os = "macos"))]
fn executable(_pid: libc::pid_t) -> Option<PathBuf> {
    None
}

/// Whether there is a process `pid`, reaped or not.
fn exists(pid: libc::pid_t) -> bool {
    // SAFETY: signal 0 sends nothing.
    let sent = unsafe { libc::kill(pid, 0) };
    sent == 0 || io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

fn now(recorded: Identity) -> Now {
    match info(recorded.pid) {
        Some(i) if i.zombie || i.start != recorded.start => Now::Gone,
        Some(_) => Now::Same,
        None if exists(recorded.pid) => Now::Unknown,
        None => Now::Gone,
    }
}

impl Record {
    fn encode(&self) -> Vec<u8> {
        let line =
            |name: &str, p: Identity| format!("{name} {} {} {}\n", p.pid, p.start.0, p.start.1);
        let mut out = line("emulator", self.emulator).into_bytes();
        out.extend_from_slice(line("owner", self.owner).as_bytes());
        out.extend_from_slice(b"exe ");
        out.extend_from_slice(self.exe.as_os_str().as_bytes());
        out.push(b'\n');
        out
    }

    /// `None` for anything [`Self::encode`] didn't write whole.
    fn decode(bytes: &[u8]) -> Option<Self> {
        fn identity<'a>(bytes: &'a [u8], name: &str) -> Option<(Identity, &'a [u8])> {
            let end = bytes.iter().position(|&b| b == b'\n')?;
            let mut fields = std::str::from_utf8(&bytes[..end]).ok()?.split(' ');
            if fields.next()? != name {
                return None;
            }
            let pid: libc::pid_t = fields.next()?.parse().ok()?;
            let start = (fields.next()?.parse().ok()?, fields.next()?.parse().ok()?);
            // 0 and 1, and below, name groups and the system.
            if pid <= 1 || fields.next().is_some() {
                return None;
            }
            Some((Identity { pid, start }, &bytes[end + 1..]))
        }
        let (emulator, rest) = identity(bytes, "emulator")?;
        let (owner, rest) = identity(rest, "owner")?;
        let exe = rest.strip_prefix(b"exe ")?.strip_suffix(b"\n")?;
        (!exe.is_empty()).then(|| Self {
            emulator,
            owner,
            exe: OsString::from_vec(exe.to_vec()).into(),
        })
    }
}

/// Writes down the emulator `pid`, a child of this process leading a group of
/// its own, in `dir`. Returns the file, to be removed once the group is ended.
pub(crate) fn write(dir: &Path, pid: u32) -> io::Result<PathBuf> {
    let unreadable = || io::Error::other("the process can't be identified");
    let own = std::process::id();
    let identify = |pid: u32| {
        let pid = libc::pid_t::try_from(pid).ok()?;
        Some(Identity {
            pid,
            start: started(pid)?,
        })
    };
    let emulator = identify(pid).ok_or_else(unreadable)?;
    let record = Record {
        emulator,
        owner: identify(own).ok_or_else(unreadable)?,
        exe: executable(emulator.pid).ok_or_else(unreadable)?,
    };
    std::fs::create_dir_all(dir)?;
    let file = dir.join(format!("{pid}.{EXTENSION}"));
    // Whole or not at all: a second launcher may be reading the folder.
    let partial = dir.join(format!("{pid}.partial"));
    std::fs::File::create(&partial)?.write_all(&record.encode())?;
    std::fs::rename(&partial, &file)?;
    Ok(file)
}

/// Ends the emulators recorded in `dir` whose launcher is gone, and forgets
/// every record that names nothing to end. Only ever signals the group of a
/// process that is still the one recorded; a pid that leads none has no group
/// to signal.
pub(crate) fn end_leftovers(dir: &Path) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            if e.kind() != io::ErrorKind::NotFound {
                tracing::warn!(dir = %dir.display(), "can't look for a leftover emulator: {e}");
            }
            return;
        }
    };
    for file in entries.flatten().map(|e| e.path()) {
        if file.extension().is_none_or(|x| x != EXTENSION) {
            continue;
        }
        let record = match std::fs::read(&file) {
            Ok(bytes) => Record::decode(&bytes),
            Err(e) => {
                tracing::warn!(file = %file.display(), "can't read an emulator record: {e}");
                continue;
            }
        };
        if record.as_ref().is_some_and(|r| !settle(r)) {
            continue;
        }
        if let Err(e) = std::fs::remove_file(&file) {
            tracing::warn!(file = %file.display(), "can't remove an emulator record: {e}");
        }
    }
}

/// Ends `record`'s emulator if it is a leftover. Returns whether the record is
/// finished with.
fn settle(record: &Record) -> bool {
    // A launcher that can't be read counts as running.
    if now(record.owner) != Now::Gone {
        return false;
    }
    let pid = record.emulator.pid;
    match now(record.emulator) {
        Now::Gone => true,
        Now::Unknown => false,
        Now::Same => {
            let Some(exe) = executable(pid) else {
                return false;
            };
            if exe != record.exe {
                tracing::warn!(pid, "a recorded emulator doesn't match; leaving it alone");
                return true;
            }
            tracing::warn!(
                pid,
                exe = %exe.display(),
                "ending an emulator a launcher that is gone left running"
            );
            crate::process_unix::end_group(record.emulator.pid as u32);
            true
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    /// A stand-in leading a group of its own, with a child in it. Both are
    /// killed when it drops.
    struct StandIn {
        leader: Child,
        child: libc::pid_t,
        dir: tempfile::TempDir,
    }

    impl StandIn {
        fn start() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("child");
            let leader = Command::new("/bin/bash")
                .args(["-c", "sleep 300 & echo $! > \"$1\"; wait", "stand-in"])
                .arg(&file)
                .stdin(Stdio::null())
                .process_group(0)
                .spawn()
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(20);
            let child = loop {
                if let Ok(text) = std::fs::read_to_string(&file)
                    && text.ends_with('\n')
                {
                    break text.trim().parse().unwrap();
                }
                assert!(Instant::now() < deadline, "no child");
                std::thread::sleep(Duration::from_millis(10));
            };
            Self { leader, child, dir }
        }

        fn identity(&self) -> Identity {
            let pid = self.leader.id() as libc::pid_t;
            Identity {
                pid,
                start: started(pid).expect("the stand-in's start"),
            }
        }

        /// The record a launcher that has since gone would have left.
        fn record(&self) -> Record {
            Record {
                emulator: self.identity(),
                owner: dead(),
                exe: executable(self.identity().pid).expect("its executable"),
            }
        }

        fn records(&self) -> PathBuf {
            self.dir.path().join("records")
        }

        /// Puts `bytes` where a record goes, then looks for leftovers.
        fn look(&self, bytes: &[u8]) -> PathBuf {
            std::fs::create_dir_all(self.records()).unwrap();
            let file = self.records().join("1.emulator");
            std::fs::write(&file, bytes).unwrap();
            end_leftovers(&self.records());
            file
        }

        fn untouched(&mut self) -> bool {
            self.leader.try_wait().unwrap().is_none() && exists(self.child)
        }

        /// Ended, and its child with it.
        fn ended(&mut self) -> bool {
            let deadline = Instant::now() + Duration::from_secs(10);
            while self.leader.try_wait().unwrap().is_none() || exists(self.child) {
                if Instant::now() > deadline {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            true
        }
    }

    impl Drop for StandIn {
        fn drop(&mut self) {
            if self.leader.try_wait().ok().flatten().is_none() {
                // SAFETY: the group this test's unreaped child leads.
                unsafe { libc::kill(-(self.leader.id() as libc::pid_t), libc::SIGKILL) };
                let _ = self.leader.wait();
            }
            // A broken end can take the leader alone.
            // SAFETY: getpgid(2) takes no memory; the child is signalled only
            // while it is still in this stand-in's group.
            unsafe {
                if libc::getpgid(self.child) == self.leader.id() as libc::pid_t {
                    libc::kill(self.child, libc::SIGKILL);
                }
            }
        }
    }

    /// A launcher that has exited and been reaped.
    fn dead() -> Identity {
        let mut child = Command::new("/bin/sleep").arg("300").spawn().unwrap();
        let pid = child.id() as libc::pid_t;
        let start = started(pid).expect("its start");
        child.kill().unwrap();
        child.wait().unwrap();
        Identity { pid, start }
    }

    #[test]
    fn a_record_that_matches_ends_the_emulator_and_its_group() {
        let mut up = StandIn::start();
        let file = up.look(&up.record().encode());
        assert!(up.ended(), "the leftover is still running");
        assert!(!file.exists());
    }

    /// Each field that doesn't match, alone: nothing signalled, record gone.
    #[test]
    fn a_record_that_doesnt_match_signals_nothing() {
        let mut up = StandIn::start();
        let good = up.record();
        let (sec, usec) = good.emulator.start;
        let mut wrong = vec![
            ("its executable", good.clone()),
            ("its start", good.clone()),
        ];
        wrong[0].1.exe = "/bin/sleep".into();
        wrong[1].1.emulator.start = (sec - 1, usec);
        wrong.push(("its start's microseconds", good.clone()));
        wrong[2].1.emulator.start = (sec, usec ^ 1);
        for (what, record) in wrong {
            let file = up.look(&record.encode());
            assert!(up.untouched(), "{what} was wrong and it was signalled");
            assert!(!file.exists(), "{what}: the record stayed");
        }
    }

    #[test]
    fn a_record_of_a_process_that_isnt_there_is_removed() {
        let mut up = StandIn::start();
        let mut record = up.record();
        record.emulator = dead();
        let file = up.look(&record.encode());
        assert!(!file.exists());
        assert!(up.untouched());
    }

    /// The pid was reused: it names a live process that was never recorded.
    #[test]
    fn a_reused_pid_comes_through_untouched() {
        let mut up = StandIn::start();
        let mut bystander = StandIn::start();
        let mut record = up.record();
        // The dead emulator's start and executable, the bystander's pid.
        record.emulator = Identity {
            pid: bystander.identity().pid,
            start: dead().start,
        };
        let file = up.look(&record.encode());
        assert!(bystander.untouched(), "an unrelated process was signalled");
        assert!(!file.exists());
        assert!(up.untouched());
    }

    #[test]
    fn a_recorded_pid_that_leads_no_group_is_not_signalled() {
        let up = StandIn::start();
        let mut record = up.record();
        record.emulator = Identity {
            pid: up.child,
            start: started(up.child).unwrap(),
        };
        record.exe = executable(up.child).unwrap();
        let file = up.look(&record.encode());
        assert!(exists(up.child), "a group member was signalled");
        assert!(!file.exists());
    }

    /// Its launcher is running (this process), so it is nobody's leftover.
    #[test]
    fn a_running_launchers_emulator_is_left_to_it() {
        let mut up = StandIn::start();
        let file = write(&up.records(), up.leader.id()).unwrap();
        end_leftovers(&up.records());
        assert!(up.untouched(), "a running launcher's emulator was ended");
        assert!(file.exists(), "its record was forgotten");
    }

    /// The launcher's pid is somebody else's now.
    #[test]
    fn a_launchers_reused_pid_doesnt_keep_its_emulator() {
        let mut up = StandIn::start();
        let mut record = up.record();
        record.owner = Identity {
            pid: std::process::id() as libc::pid_t,
            start: (1, 0),
        };
        up.look(&record.encode());
        assert!(up.ended());
    }

    /// A killed launcher whose parent hasn't looked yet is gone all the same.
    #[test]
    fn a_launcher_that_is_a_zombie_doesnt_keep_its_emulator() {
        let mut up = StandIn::start();
        let mut launcher = Command::new("/bin/sleep").arg("300").spawn().unwrap();
        let pid = launcher.id() as libc::pid_t;
        let mut record = up.record();
        record.owner = Identity {
            pid,
            start: started(pid).expect("its start"),
        };
        launcher.kill().unwrap();
        // Dead and not reaped: wait for the first without doing the second.
        // SAFETY: a zeroed siginfo_t is a valid one to be written over.
        unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            assert_eq!(
                libc::waitid(
                    libc::P_PID,
                    pid as libc::id_t,
                    &mut info,
                    libc::WEXITED | libc::WNOWAIT
                ),
                0
            );
        }
        assert_eq!(now(record.owner), Now::Gone);
        up.look(&record.encode());
        assert!(up.ended());
        launcher.wait().unwrap();
    }

    /// launchd's start can't be read by a user, like any process of another's.
    #[test]
    fn a_launcher_that_cant_be_read_counts_as_running() {
        let mut up = StandIn::start();
        let mut record = up.record();
        record.owner = Identity {
            pid: 1,
            start: (1, 0),
        };
        assert_eq!(now(record.owner), Now::Unknown);
        assert!(!settle(&record), "the record was finished with");
        assert!(up.untouched());
    }

    /// What `write` puts down is what `end_leftovers` acts on.
    #[test]
    fn a_written_record_ends_the_emulator_once_its_launcher_is_gone() {
        let mut up = StandIn::start();
        let file = write(&up.records(), up.leader.id()).unwrap();
        let mut record = Record::decode(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(record.owner.pid as u32, std::process::id());
        record.owner = dead();
        std::fs::write(&file, record.encode()).unwrap();
        end_leftovers(&up.records());
        assert!(up.ended());
        assert!(!file.exists());
    }

    /// One install's records say nothing to another's: a dev build and a
    /// release have runtime folders of their own.
    #[test]
    fn another_folders_record_is_left_alone() {
        let mut up = StandIn::start();
        std::fs::create_dir_all(up.records()).unwrap();
        let file = up.records().join("1.emulator");
        std::fs::write(&file, up.record().encode()).unwrap();
        let other = up.dir.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        end_leftovers(&other);
        assert!(up.untouched());
        assert!(file.exists());
    }

    #[test]
    fn a_file_that_doesnt_parse_is_removed_and_nothing_is_signalled() {
        let mut up = StandIn::start();
        let record = up.record();
        let good = record.encode();
        assert_eq!(Record::decode(&good), Some(record));
        let text = String::from_utf8(good.clone()).unwrap();
        let pid = up.identity().pid.to_string();
        let bad: Vec<Vec<u8>> = vec![
            Vec::new(),
            b"not a record\n".to_vec(),
            // Cut short.
            good[..good.len() - 1].to_vec(),
            good[..good.len() / 2].to_vec(),
            text.replacen("emulator ", "owner ", 1).into_bytes(),
            text.replacen(&format!("emulator {pid} "), "emulator 0 ", 1)
                .into_bytes(),
            text.replacen(&format!("emulator {pid} "), "emulator 1 ", 1)
                .into_bytes(),
            text.replacen(&format!("emulator {pid} "), "emulator -1 ", 1)
                .into_bytes(),
            text.replacen(
                &format!("emulator {pid} "),
                &format!("emulator {pid} x "),
                1,
            )
            .into_bytes(),
        ];
        for (n, bytes) in bad.iter().enumerate() {
            assert!(Record::decode(bytes).is_none(), "case {n} parsed");
            let file = up.look(bytes);
            assert!(!file.exists(), "case {n}: the file stayed");
            assert!(up.untouched(), "case {n}: something was signalled");
        }
    }
}
