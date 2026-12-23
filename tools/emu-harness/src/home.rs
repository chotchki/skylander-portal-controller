//! The harness's isolated HOME. RPCS3 on the Mac keeps its config, hdd0, hdd1
//! and savestates under `$HOME/Library/Application Support/rpcs3/` and its logs
//! and caches under `$HOME/Library/Caches/rpcs3/`, so a HOME of its own keeps
//! every write of a run, a savestate load's wipe of hdd0 and hdd1 included, away
//! from the real folders. From 2.0's `home.rs`.
//!
//! `init` copies `dev_flash` out of an RPCS3 folder (a copy, never a link: a
//! link would carry a write back), takes one dump and writes the games list from
//! the title id its PARAM.SFO holds. It refuses a home inside a git work tree,
//! one that overlaps the real folders, one that holds something and no marker,
//! and any link on the way to the virtual disks. A boot checks all that again.

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use skylander_disc_formats::sfo::ParamSfo;

use crate::paths::{outside_checkout, overlaps, physical};
use crate::template;

/// The file that marks a directory as a harness home.
pub const MARKER: &str = ".emu-harness-home";
/// Held (`flock`) by the session or the init working in the home.
pub const LOCK: &str = ".emu-harness.lock";
/// Where the running session says its socket and output dir are.
pub const SESSION: &str = ".emu-harness-session";

/// RPCS3's config dir under a HOME, as `fs::get_config_dir` resolves it.
pub fn rpcs3_config_dir(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/rpcs3")
    } else {
        home.join(".config/rpcs3")
    }
}

/// RPCS3's cache dir (logs, its lock, compiled caches) under a HOME.
pub fn rpcs3_cache_dir(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Library/Caches/rpcs3")
    } else {
        home.join(".cache/rpcs3")
    }
}

/// The RPCS3 install a run must leave alone. Tests point it at temp dirs.
#[derive(Debug, Clone)]
pub struct RealRpcs3 {
    config: PathBuf,
    cache: PathBuf,
    gdb: SocketAddr,
}

impl RealRpcs3 {
    /// The folders under `user_home`, and RPCS3's stock GDB stub port.
    pub fn under(user_home: &Path) -> Self {
        Self {
            config: rpcs3_config_dir(user_home),
            cache: rpcs3_cache_dir(user_home),
            gdb: SocketAddr::new(Ipv4Addr::LOCALHOST.into(), 2345),
        }
    }

    /// The harness process's own `HOME` (only the RPCS3 it launches gets the
    /// isolated one).
    pub fn of_this_user() -> Result<Self> {
        let home = std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .context("HOME is unset, so the real RPCS3 folders can't be found")?;
        Ok(Self::under(Path::new(&home)))
    }

    /// Where that install's GDB stub listens; a listener there means it runs.
    pub fn with_gdb_port(mut self, port: u16) -> Self {
        self.gdb.set_port(port);
        self
    }

    pub fn config_dir(&self) -> &Path {
        &self.config
    }

    pub fn dirs(&self) -> [PathBuf; 2] {
        [self.config.clone(), self.cache.clone()]
    }

    pub fn gdb_stub(&self) -> SocketAddr {
        self.gdb
    }

    /// Refuses `path` (physical) when it overlaps either folder.
    pub(crate) fn refuse_overlap(&self, path: &Path) -> Result<()> {
        for dir in self.dirs() {
            let dir = physical(&dir)?;
            if overlaps(path, &dir) {
                bail!(
                    "refusing {}: it overlaps the real RPCS3 folder {}, which a run must never write",
                    path.display(),
                    dir.display()
                );
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct InitOptions {
    /// The dump folder, the one holding `PS3_GAME`.
    pub dump: PathBuf,
    /// The RPCS3 config dir `dev_flash` is copied from; only read.
    pub firmware_from: PathBuf,
    /// The port the home's GDB stub listens on.
    pub gdb_port: u16,
}

/// A home `init` built.
#[derive(Debug, Clone)]
pub struct HarnessHome {
    root: PathBuf,
    dump: PathBuf,
    title_id: String,
    gdb_port: u16,
}

impl HarnessHome {
    /// Opens a home `init` built, checking it as `init` did.
    pub fn open(root: &Path) -> Result<Self> {
        let root = outside_checkout(root)?;
        let marker = root.join(MARKER);
        let text = fs::read_to_string(&marker).with_context(|| {
            format!(
                "{} isn't a harness home (no {MARKER}); run `emu-harness home init` first",
                root.display()
            )
        })?;
        let field = |key: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(key))
                .with_context(|| format!("{} has no {key} line", marker.display()))
        };
        let home = Self {
            dump: PathBuf::from(field("dump=")?),
            title_id: field("title_id=")?.to_owned(),
            gdb_port: field("gdb_port=")?
                .parse()
                .with_context(|| format!("gdb_port in {}", marker.display()))?,
            root,
        };
        refuse_links(&home.root)?;
        Ok(home)
    }

    /// The directory RPCS3 gets as `HOME`.
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_dir(&self) -> PathBuf {
        rpcs3_config_dir(&self.root)
    }

    pub fn cache_dir(&self) -> PathBuf {
        rpcs3_cache_dir(&self.root)
    }

    /// RPCS3's log in this home.
    pub fn log(&self) -> PathBuf {
        self.cache_dir().join("RPCS3.log")
    }

    pub fn dump(&self) -> &Path {
        &self.dump
    }

    pub fn title_id(&self) -> &str {
        &self.title_id
    }

    pub fn gdb_port(&self) -> u16 {
        self.gdb_port
    }

    /// The executable a cold boot passes RPCS3, as a PS3 disc names it.
    pub fn eboot(&self) -> PathBuf {
        self.dump.join("PS3_GAME/USRDIR/EBOOT.BIN")
    }

    /// The isolation checks again, for a launch: no link on the way to the
    /// virtual disks, nothing that moves them, no overlap with the real folders.
    pub fn check_isolated(&self, real: &RealRpcs3) -> Result<()> {
        refuse_links(&self.root)?;
        real.refuse_overlap(&self.root)?;
        for dir in [self.config_dir(), self.cache_dir()] {
            real.refuse_overlap(&physical(&dir)?)?;
        }
        Ok(())
    }

    /// Refuses while an RPCS3 runs from this home: it holds an exclusive
    /// `flock` on `RPCS3.buf` for its whole life, so one that outlived its
    /// harness still shows.
    pub fn refuse_running_emulator(&self) -> Result<()> {
        refuse_running_emulator(&self.root)
    }

    /// Writes the config files from the templates. Done at init and before every
    /// boot, so neither the emulator's own saves of them nor a hand edit can
    /// turn audio or a first-run dialog back on.
    pub fn write_config(&self) -> Result<()> {
        let config = self.config_dir();
        write(&config.join("config.yml"), template::config_yml(self.gdb_port))?;
        write(&config.join("ipc.yml"), template::ipc_yml())?;
        write(
            &config.join("games.yml"),
            template::games_yml(&self.title_id, &self.dump),
        )?;
        write(
            &config.join("input_configs/global/Default.yml"),
            template::input_config(),
        )?;
        write(
            &config.join("GuiConfigs/CurrentSettings.ini"),
            template::gui_settings(),
        )?;
        for name in template::BEEP_SOUNDS {
            write(&config.join("sounds").join(name), template::silent_wav())?;
        }
        Ok(())
    }
}

/// Builds (or refreshes) the home at `root`. `dev_flash` is copied once; the
/// config files are rewritten every time. hdd0 and hdd1 are left as RPCS3 or a
/// savestate load left them.
pub fn init(root: &Path, real: &RealRpcs3, opts: &InitOptions) -> Result<HarnessHome> {
    if cfg!(not(unix)) {
        bail!("the harness is Unix only");
    }
    let root = outside_checkout(root)?;
    real.refuse_overlap(&root)?;
    let dump = physical(&opts.dump)?;
    let source = physical(&opts.firmware_from)?;
    for (what, dir) in [("the dump", &dump), ("the firmware source", &source)] {
        if overlaps(&root, dir) {
            bail!(
                "refusing {}: it overlaps {what} {}, which is only read",
                root.display(),
                dir.display()
            );
        }
    }
    refuse_unmarked(&root)?;
    let title_id = title_id(&dump)?;
    let flash_source = source.join("dev_flash");
    if !flash_source.is_dir() {
        bail!(
            "no dev_flash in {} (install the PS3 firmware there first)",
            source.display()
        );
    }
    refuse_links(&root)?;

    fs::create_dir_all(&root).with_context(|| format!("creating {}", root.display()))?;
    let _lock = HomeLock::acquire(&root, "home init")?;
    refuse_running_emulator(&root)?;
    let home = HarnessHome {
        root,
        dump,
        title_id,
        gdb_port: opts.gdb_port,
    };
    // First, so an init cut short can be run again.
    write(
        &home.root.join(MARKER),
        format!(
            "# An emulator harness home: RPCS3 runs with HOME set here.\n\
             dump={}\ntitle_id={}\ngdb_port={}\n",
            home.dump.display(),
            home.title_id,
            home.gdb_port
        ),
    )?;

    let config = home.config_dir();
    for dir in [&config, &home.cache_dir()] {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    home.check_isolated(real)?;
    let flash = config.join("dev_flash");
    if !flash.exists() {
        let partial = config.join("dev_flash.partial");
        if partial.symlink_metadata().is_ok() {
            fs::remove_dir_all(&partial)?;
        }
        copy_tree(&flash_source, &partial)?;
        fs::rename(&partial, &flash)?;
    }
    for name in ["dev_hdd0", "dev_hdd1"] {
        fs::create_dir_all(config.join(name))?;
    }
    home.write_config()?;
    Ok(home)
}

/// Refuses a `root` that holds anything and no marker.
fn refuse_unmarked(root: &Path) -> Result<()> {
    if root.join(MARKER).is_file() {
        return Ok(());
    }
    match fs::read_dir(root) {
        Ok(mut entries) => match entries.next() {
            None => Ok(()),
            Some(_) => bail!(
                "refusing {}: it isn't empty and isn't a harness home (no {MARKER})",
                root.display()
            ),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("reading {}", root.display())),
    }
}

/// The dirs from the home down that a run writes through.
fn written_dirs(root: &Path) -> [PathBuf; 4] {
    let config = rpcs3_config_dir(root);
    [
        config.join("dev_flash"),
        config.join("dev_hdd0"),
        config.join("dev_hdd1"),
        rpcs3_cache_dir(root),
    ]
}

/// Refuses a link at any part below `root` of the way to the virtual disks and
/// the cache, any link the harness's own config files would be written through,
/// and a `vfs.yml`, which would move the disks somewhere else.
fn refuse_links(root: &Path) -> Result<()> {
    let config = rpcs3_config_dir(root);
    let written = [
        "config.yml",
        "ipc.yml",
        "games.yml",
        "input_configs/global/Default.yml",
        "GuiConfigs/CurrentSettings.ini",
        "sounds/snd_screenshot.wav",
        "sounds/snd_recording.wav",
        "screenshots",
        "savestates",
        "captures",
    ]
    .map(|f| config.join(f));
    for path in written_dirs(root).iter().chain(&written) {
        refuse_link_on_the_way(root, path)?;
    }
    let vfs = config.join("vfs.yml");
    if vfs.symlink_metadata().is_ok() {
        bail!(
            "refusing {}: a harness home has none, since it can point the virtual disks anywhere",
            vfs.display()
        );
    }
    Ok(())
}

fn refuse_link_on_the_way(root: &Path, path: &Path) -> Result<()> {
    let mut at = root.to_path_buf();
    for part in path.strip_prefix(root)?.components() {
        at.push(part);
        if at
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
        {
            bail!("{} is a link; a harness home holds its own", at.display());
        }
    }
    Ok(())
}

fn refuse_running_emulator(root: &Path) -> Result<()> {
    let lock = rpcs3_cache_dir(root).join("RPCS3.buf");
    let file = match fs::File::open(&lock) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("opening {}", lock.display())),
    };
    match file.try_lock() {
        Ok(()) => Ok(()),
        Err(fs::TryLockError::WouldBlock) => bail!(
            "an RPCS3 is running from {} (it holds {}); stop it first",
            root.display(),
            lock.display()
        ),
        Err(fs::TryLockError::Error(e)) => {
            Err(e).with_context(|| format!("probing the lock on {}", lock.display()))
        }
    }
}

/// The dump's title id, read off its PARAM.SFO.
fn title_id(dump: &Path) -> Result<String> {
    /// Real ones are about 1 KiB.
    const MAX: u64 = 64 * 1024;
    let path = dump.join("PS3_GAME/PARAM.SFO");
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .and_then(|f| f.take(MAX + 1).read_to_end(&mut bytes))
        .with_context(|| {
            format!(
                "reading {} (the dump folder is the one holding PS3_GAME)",
                path.display()
            )
        })?;
    if bytes.len() as u64 > MAX {
        bail!("{} is larger than a PARAM.SFO", path.display());
    }
    let sfo = ParamSfo::parse(&bytes).with_context(|| format!("parsing {}", path.display()))?;
    let id = sfo
        .title_id()
        .with_context(|| format!("{} has no TITLE_ID", path.display()))?;
    // It becomes a YAML key and a dir name under the emulator's folders.
    if id.len() != 9 || !id.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) {
        bail!("{} holds a title id that isn't one", path.display());
    }
    Ok(id.to_owned())
}

/// Copies a tree file by file, refusing links in it: what lands is the bytes.
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if kind.is_symlink() {
            bail!("refusing to copy the link {}", src.display());
        } else if kind.is_dir() {
            copy_tree(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).with_context(|| format!("copying {}", src.display()))?;
        }
    }
    Ok(())
}

fn write(path: &Path, bytes: impl AsRef<[u8]>) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))
}

/// The home's lock, let go on drop (and by the kernel if the process dies).
#[derive(Debug)]
pub struct HomeLock {
    _file: fs::File,
}

impl HomeLock {
    /// Takes the lock, writing down who holds it. A second taker is refused
    /// with those words.
    pub fn acquire(root: &Path, who: &str) -> Result<Self> {
        let path = root.join(LOCK);
        refuse_link_on_the_way(root, &path)?;
        let mut file = fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .with_context(|| format!("opening {}", path.display()))?;
        // A child some other thread is spawning holds a copy of a descriptor
        // for the instant before its exec, so a lock just let go can read as
        // held.
        let deadline = Instant::now() + Duration::from_millis(500);
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(fs::TryLockError::WouldBlock) => {
                    let mut holder = String::new();
                    let _ = file.read_to_string(&mut holder);
                    bail!(
                        "{} is in use by {}: one emulator a home",
                        root.display(),
                        holder.trim()
                    );
                }
                Err(fs::TryLockError::Error(e)) => {
                    return Err(e).with_context(|| format!("locking {}", path.display()));
                }
            }
        }
        file.set_len(0)?;
        file.seek(SeekFrom::Start(0))?;
        write!(file, "pid {} ({who})", std::process::id())?;
        Ok(Self { _file: file })
    }

    /// Whether someone holds the home's lock now.
    pub fn is_held(root: &Path) -> bool {
        fs::File::open(root.join(LOCK))
            .is_ok_and(|f| matches!(f.try_lock(), Err(fs::TryLockError::WouldBlock)))
    }
}
