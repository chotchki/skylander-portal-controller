//! The RPCS3 folder, and what is read off it and written into it. A drive can
//! be plugged in or pulled while the app runs, and nothing polls: the folder is
//! looked at ([`Rpcs3Folder::look`]) at start, when a phone asks for the games,
//! before a launch or the settings screen and before a restart after a crash.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use skylander_core::{Event, GameSerial, InstalledGame, SKYLANDERS_SERIALS};
use skylander_rpcs3_control::games_yml::{games_yml_path, read_games_yml};
use tokio::sync::broadcast;
use tracing::{info, warn};

use crate::config::DriverKind;
use crate::rpcs3_config::{self, ConfigLayout};
use crate::state::LauncherStatus;

/// The games as the last look found them.
#[derive(Debug, Default)]
pub struct GameShelf {
    /// Never held across a disk read: every phone that connects is sent the
    /// list, and a sleeping drive can hold a read for a long time.
    shelf: Mutex<Shelf>,
    /// Held for the whole of a look, so there is one at a time. Whether the
    /// network keys are owed to the folder: it was seen missing, or the last
    /// write failed.
    keys_due: Mutex<bool>,
}

#[derive(Debug, Default)]
struct Shelf {
    games: Vec<InstalledGame>,
    /// Serial to game folder, every entry of `games.yml`.
    dirs: HashMap<String, PathBuf>,
}

impl GameShelf {
    pub fn new(games: Vec<InstalledGame>, dirs: HashMap<String, PathBuf>) -> Self {
        Self {
            shelf: Mutex::new(Shelf { games, dirs }),
            keys_due: Mutex::new(false),
        }
    }

    /// What the phone's picker offers.
    pub fn list(&self) -> Vec<InstalledGame> {
        self.held().games.clone()
    }

    pub fn find(&self, serial: &GameSerial) -> Option<InstalledGame> {
        self.held()
            .games
            .iter()
            .find(|g| &g.serial == serial)
            .cloned()
    }

    pub fn dir_of(&self, serial: &GameSerial) -> Option<PathBuf> {
        self.held().dirs.get(serial.as_str()).cloned()
    }

    fn held(&self) -> MutexGuard<'_, Shelf> {
        self.shelf.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn looking(&self) -> MutexGuard<'_, bool> {
        self.keys_due.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The folder this run is set up with, and who hears what a look at it finds.
#[derive(Clone)]
pub struct Rpcs3Folder {
    pub driver: DriverKind,
    pub dir: PathBuf,
    pub layout: ConfigLayout,
    pub games: Arc<GameShelf>,
    pub status: Arc<Mutex<LauncherStatus>>,
    pub events: broadcast::Sender<Event>,
}

impl Rpcs3Folder {
    /// Demo mode's, which a restart finds nothing wrong with.
    #[cfg(test)]
    pub(crate) fn none() -> Self {
        Self {
            driver: DriverKind::Mock,
            dir: PathBuf::new(),
            layout: ConfigLayout::HOST,
            games: Default::default(),
            status: Default::default(),
            events: broadcast::channel(1).0,
        }
    }

    /// The first look. Demo mode offers every game, reads no folder and writes
    /// into none.
    pub fn start(&self) {
        if self.driver == DriverKind::Mock {
            self.games.held().games = catalogue(SKYLANDERS_SERIALS.iter().map(|(s, _)| *s));
            return;
        }
        *self.games.looking() = true;
        if self.look() {
            warn!(dir = %self.dir.display(), "the RPCS3 folder is missing: nothing is written there");
            return;
        }
        let found = self.games.list().len();
        if found == 0 {
            warn!(
                path = %games_yml_path(&self.dir, self.layout).display(),
                "no Skylanders games in RPCS3's games.yml"
            );
        }
    }

    /// Looks again: `true` while the folder is missing. A folder that is there
    /// gets the network keys if it is owed them and has its `games.yml` read,
    /// so both are done when this returns. The TV and the phones are told what
    /// changed.
    pub fn look(&self) -> bool {
        if self.driver == DriverKind::Mock {
            return false;
        }
        // Held to the end: a second looker (a launch beside a phone's ask) may
        // not find the folder there before the first has written the keys, and
        // two lookers can't deliver the older answer last.
        let mut keys_due = self.games.looking();
        let missing = rpcs3_config::missing_rpcs3_folder(self.driver, &self.dir);
        let is_missing = missing.is_some();
        if is_missing {
            *keys_due = true;
        } else {
            if *keys_due {
                match rpcs3_config::ensure_net_config_in(&self.dir, self.layout) {
                    // It writes nothing if the folder went meanwhile.
                    Ok(()) => *keys_due = !self.dir.is_dir(),
                    Err(e) => warn!("ensure RPCS3 Net config failed (non-fatal): {e:#}"),
                }
            }
            self.read();
        }
        if let Ok(mut st) = self.status.lock() {
            let was_missing = st.missing_rpcs3_folder.is_some();
            st.missing_rpcs3_folder = missing;
            if was_missing != is_missing {
                info!(missing = is_missing, "the RPCS3 folder changed");
                let _ = self.events.send(Event::Rpcs3FolderChanged {
                    missing: is_missing,
                });
            }
        }
        is_missing
    }

    /// Re-reads `games.yml`, every time: a family adds a game while the app
    /// runs, and the file is small. One that can't be read keeps the last list.
    fn read(&self) {
        let dirs = match read_games_yml(&self.dir, self.layout) {
            Ok(dirs) => dirs,
            Err(e)
                if e.downcast_ref::<std::io::Error>()
                    .is_some_and(|io| io.kind() == ErrorKind::NotFound) =>
            {
                // The folder itself went: the next look says so.
                if !self.dir.is_dir() {
                    return;
                }
                HashMap::new()
            }
            Err(e) => {
                warn!("read games.yml failed: {e:#}");
                return;
            }
        };
        let games = catalogue(dirs.keys().map(String::as_str));
        if self.games.list() != games {
            info!(
                installed = games.len(),
                yml_entries = dirs.len(),
                path = %games_yml_path(&self.dir, self.layout).display(),
                "loaded Skylanders game catalogue from RPCS3 games.yml"
            );
        }
        let mut shelf = self.games.held();
        shelf.dirs = dirs;
        if shelf.games != games {
            shelf.games = games.clone();
            let _ = self.events.send(Event::GamesChanged { games });
        }
    }
}

/// The Skylanders games among `serials`, in release order.
fn catalogue<'a>(serials: impl Iterator<Item = &'a str>) -> Vec<InstalledGame> {
    let serials: Vec<&str> = serials.collect();
    SKYLANDERS_SERIALS
        .iter()
        .filter(|(serial, _)| serials.contains(serial))
        .map(|(serial, display)| InstalledGame {
            serial: GameSerial::new(*serial),
            display_name: (*display).to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUTS: [ConfigLayout; 2] = [ConfigLayout::Windows, ConfigLayout::Unix];
    const GIANTS: &str = "BLUS30968";
    const SWAP_FORCE: &str = "BLUS31076";

    struct Drive {
        temp: tempfile::TempDir,
        folder: Rpcs3Folder,
        heard: broadcast::Receiver<Event>,
    }

    impl Drive {
        /// An app set up with a folder that isn't there yet.
        fn unplugged(layout: ConfigLayout) -> Self {
            let temp = tempfile::tempdir().unwrap();
            let dir = temp.path().join("rpcs3");
            let (events, heard) = broadcast::channel(32);
            let status = Arc::new(Mutex::new(LauncherStatus::at_start(DriverKind::Ipc, &dir)));
            let folder = Rpcs3Folder {
                driver: DriverKind::Ipc,
                dir,
                layout,
                games: Default::default(),
                status,
                events,
            };
            folder.start();
            Self {
                temp,
                folder,
                heard,
            }
        }

        /// The folder appears, holding the file the system's emulator reads.
        fn plug_in(&self, serials: &[&str]) {
            std::fs::create_dir_all(&self.folder.dir).unwrap();
            self.games_yml(serials);
        }

        fn games_yml(&self, serials: &[&str]) {
            let path = games_yml_path(&self.folder.dir, self.folder.layout);
            // With no file yet the rule names the system's own.
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let body: String = serials.iter().map(|s| format!("{s}: /g/{s}\n")).collect();
            std::fs::write(path, body).unwrap();
        }

        fn pull(&self) {
            std::fs::remove_dir_all(&self.folder.dir).unwrap();
        }

        fn serials(&self) -> Vec<String> {
            let list = self.folder.games.list();
            list.iter().map(|g| g.serial.as_str().into()).collect()
        }

        fn config(&self) -> Option<String> {
            let path = rpcs3_config::emulator_config_yml(&self.folder.dir, self.folder.layout);
            std::fs::read_to_string(path).ok()
        }

        /// What the phones were told since the last call.
        fn told(&mut self) -> Vec<String> {
            std::iter::from_fn(|| self.heard.try_recv().ok())
                .map(|e| match e {
                    Event::Rpcs3FolderChanged { missing } => format!("missing {missing}"),
                    Event::GamesChanged { games } => {
                        let serials: Vec<_> = games.iter().map(|g| g.serial.as_str()).collect();
                        format!("games {}", serials.join(" "))
                    }
                    other => format!("{other:?}"),
                })
                .collect()
        }

        fn nothing_made(&self) -> bool {
            std::fs::read_dir(self.temp.path())
                .unwrap()
                .next()
                .is_none()
        }
    }

    fn keys_in(config: Option<String>) -> bool {
        config.is_some_and(|c| {
            rpcs3_config::NET_KEYS
                .iter()
                .all(|(k, v)| c.contains(&format!("{k}: {v}")))
        })
    }

    #[test]
    fn a_folder_that_comes_back_brings_its_games_and_gets_the_keys() {
        for layout in LAYOUTS {
            let mut drive = Drive::unplugged(layout);
            assert!(drive.folder.look());
            assert!(drive.serials().is_empty());
            assert!(drive.nothing_made(), "{layout:?}");
            drive.told();

            drive.plug_in(&[SWAP_FORCE, GIANTS, "BLUS99999"]);
            assert!(!drive.folder.look(), "{layout:?}");
            assert_eq!(drive.serials(), [GIANTS, SWAP_FORCE], "{layout:?}");
            assert!(keys_in(drive.config()), "{layout:?}: {:?}", drive.config());
            // The list first: the line must not clear over an empty picker.
            assert_eq!(
                drive.told(),
                [
                    format!("games {GIANTS} {SWAP_FORCE}"),
                    "missing false".to_string()
                ]
            );
            assert_eq!(
                drive.folder.games.dir_of(&GameSerial::new(GIANTS)),
                Some(drive.folder.dir.join(format!("/g/{GIANTS}")))
            );
        }
    }

    #[test]
    fn a_game_added_while_the_folder_stays_is_listed_at_the_next_look() {
        for layout in LAYOUTS {
            let mut drive = Drive::unplugged(layout);
            drive.plug_in(&[GIANTS]);
            drive.folder.look();
            drive.told();

            drive.games_yml(&[GIANTS, SWAP_FORCE]);
            drive.folder.look();
            assert_eq!(drive.told(), [format!("games {GIANTS} {SWAP_FORCE}")]);
            // Nothing changed, nothing to say.
            drive.folder.look();
            assert!(drive.told().is_empty());
        }
    }

    /// A drive can come back under another letter: the list is the same, and a
    /// launch has to use the new place.
    #[test]
    fn a_game_that_moved_is_launched_from_where_it_is_now() {
        for layout in LAYOUTS {
            let mut drive = Drive::unplugged(layout);
            drive.plug_in(&[GIANTS]);
            drive.folder.look();
            drive.told();

            let path = games_yml_path(&drive.folder.dir, layout);
            std::fs::write(path, format!("{GIANTS}: /moved/giants\n")).unwrap();
            drive.folder.look();
            assert!(drive.told().is_empty());
            assert_eq!(
                drive.folder.games.dir_of(&GameSerial::new(GIANTS)),
                Some(drive.folder.dir.join("/moved/giants")),
                "{layout:?}"
            );
        }
    }

    /// A pulled drive takes no list off the phones; what it brings back counts.
    #[test]
    fn a_pulled_folder_keeps_the_list_until_it_is_back() {
        for layout in LAYOUTS {
            let mut drive = Drive::unplugged(layout);
            drive.plug_in(&[GIANTS]);
            drive.folder.look();
            drive.told();

            drive.pull();
            assert!(drive.folder.look());
            assert_eq!(drive.serials(), [GIANTS]);
            assert_eq!(drive.told(), ["missing true"]);
            assert!(drive.nothing_made(), "{layout:?}");

            drive.plug_in(&[SWAP_FORCE]);
            drive.folder.look();
            assert_eq!(drive.serials(), [SWAP_FORCE]);
            // Another copy of the folder: owed the keys again.
            assert!(keys_in(drive.config()), "{layout:?}");
        }
    }

    /// The emulator's settings are the user's: a phone opening the picker
    /// doesn't write them over again.
    #[test]
    fn a_folder_that_stayed_is_not_written_again() {
        for layout in LAYOUTS {
            let drive = Drive::unplugged(layout);
            drive.plug_in(&[GIANTS]);
            drive.folder.look();
            let path = rpcs3_config::emulator_config_yml(&drive.folder.dir, layout);
            std::fs::write(&path, "Net:\n  PSN status: RPCN\n").unwrap();
            drive.folder.look();
            assert_eq!(drive.config().unwrap(), "Net:\n  PSN status: RPCN\n");
        }
    }

    #[test]
    fn a_write_that_fails_is_tried_at_the_next_look() {
        for layout in LAYOUTS {
            let drive = Drive::unplugged(layout);
            drive.plug_in(&[GIANTS]);
            let path = rpcs3_config::emulator_config_yml(&drive.folder.dir, layout);
            // A folder where the file goes can't be read or written.
            std::fs::create_dir_all(&path).unwrap();
            drive.folder.look();
            assert_eq!(drive.serials(), [GIANTS], "the games still count");
            std::fs::remove_dir(&path).unwrap();
            drive.folder.look();
            assert!(keys_in(drive.config()), "{layout:?}");
        }
    }

    #[test]
    fn a_games_yml_that_cant_be_read_keeps_the_list_and_one_that_went_empties_it() {
        let drive = Drive::unplugged(ConfigLayout::HOST);
        drive.plug_in(&[GIANTS]);
        drive.folder.look();
        let path = games_yml_path(&drive.folder.dir, ConfigLayout::HOST);
        std::fs::write(&path, b"\xff\xfe").unwrap();
        drive.folder.look();
        assert_eq!(drive.serials(), [GIANTS]);
        std::fs::remove_file(&path).unwrap();
        drive.folder.look();
        assert!(drive.serials().is_empty());
    }

    /// A sleeping drive or a dead share can hold a read for a long time, and
    /// every phone that connects is sent the list.
    #[cfg(unix)]
    #[test]
    fn a_look_stuck_on_the_disk_holds_up_no_phones_list() {
        let drive = Drive::unplugged(ConfigLayout::HOST);
        drive.plug_in(&[GIANTS]);
        drive.folder.look();
        // Opening a pipe nobody writes to blocks, as such a drive does.
        let path = rpcs3_config::emulator_config_yml(&drive.folder.dir, ConfigLayout::HOST);
        std::fs::remove_file(&path).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(made.unwrap().success());
        *drive.folder.games.looking() = true;
        let folder = drive.folder.clone();
        let look = std::thread::spawn(move || folder.look());
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!look.is_finished(), "the look isn't stuck");

        let (tx, rx) = std::sync::mpsc::channel();
        let games = drive.folder.games.clone();
        std::thread::spawn(move || tx.send(games.list().len()));
        let listed = rx.recv_timeout(std::time::Duration::from_secs(5));

        // Not text, so the look reads it, writes nothing and goes on.
        std::fs::write(&path, b"\xff").unwrap();
        assert!(!look.join().unwrap());
        assert_eq!(listed, Ok(1));
    }

    #[test]
    fn demo_offers_every_game_and_looks_at_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("rpcs3");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("games.yml"), "BLUS30968: /g\n").unwrap();
        let (events, _heard) = broadcast::channel(4);
        let folder = Rpcs3Folder {
            driver: DriverKind::Mock,
            dir: dir.clone(),
            layout: ConfigLayout::HOST,
            games: Default::default(),
            status: Default::default(),
            events,
        };
        folder.start();
        assert!(!folder.look());
        assert_eq!(folder.games.list().len(), SKYLANDERS_SERIALS.len());
        let held = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(held, 1, "demo wrote into the folder");
    }
}
