//! Is PS3 firmware installed where the emulator will look for it?
//!
//! One check for setup and for a launch. A boot without firmware under
//! `--no-gui` ends in a modal error dialog on the TV that nobody can dismiss,
//! so the launch route refuses first. Paths and rules are RPCS3's, read at pin
//! `717274790b`: the proof file is the one `Emulator::Load` tests
//! (`Emu/System.cpp`), the version file is `utils::get_firmware_version`'s
//! (`util/sysinfo.cpp`), and `dev_flash` can be moved by `vfs.yml`
//! (`Emu/vfs_config.cpp`).

use std::path::{Path, PathBuf};

use crate::config::System;
use crate::rpcs3_config::ConfigLayout;

/// The file the emulator's own boot requires, under `dev_flash`.
pub const BOOT_FILE: &str = "sys/external/liblv2.sprx";
/// Where the installed version is written, under `dev_flash`.
pub const VERSION_FILE: &str = "vsh/etc/version.txt";

/// What a phone is told. "File, Install Firmware" is the menu at the pin
/// (`rpcs3qt/main_window.ui`, `bootInstallPupAct` in `menuFile`).
pub const MISSING_AT_LAUNCH: &str = "PS3 firmware isn't installed in RPCS3 yet. \
     On the TV's computer, open RPCS3 and use File, Install Firmware.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Firmware {
    /// Both files are there. The version is `None` if its file won't parse.
    Installed(Option<String>),
    Missing,
    /// The check couldn't tell, for the reason given. Never blocks a launch.
    Unknown(String),
}

/// The folder the emulator keeps its data in, which is where it looks for
/// firmware. A Mac's has one place and ignores `config_dir`; elsewhere
/// `config_dir` is handed to it as `RPCS3_CONFIG_DIR`.
pub fn emulator_data_dir(system: System, config_dir: &Path) -> PathBuf {
    match system {
        System::Mac => crate::paths::mac_rpcs3_dir().unwrap_or_else(|| config_dir.to_path_buf()),
        System::Windows => config_dir.to_path_buf(),
    }
}

/// Check the firmware under `emulator_dir`. A `portable` folder beside the
/// emulator's executable would override it, and isn't handled.
pub fn check(emulator_dir: &Path, layout: ConfigLayout) -> Firmware {
    let dev_flash = match dev_flash_dir(emulator_dir, layout) {
        Ok(dir) => dir,
        Err(why) => return Firmware::Unknown(why),
    };
    for file in [BOOT_FILE, VERSION_FILE] {
        let path = dev_flash.join(file);
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() => {}
            Ok(_) => return Firmware::Missing,
            Err(e) if is_absent(&e) => return Firmware::Missing,
            Err(e) => return Firmware::Unknown(format!("{}: {e}", path.display())),
        }
    }
    let version = std::fs::read_to_string(dev_flash.join(VERSION_FILE))
        .ok()
        .and_then(|text| parse_version(&text));
    Firmware::Installed(version)
}

fn is_absent(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
    )
}

/// Where `vfs.yml` puts `/dev_flash/`: `<dir>/config/vfs.yml` on Windows,
/// `<dir>/vfs.yml` elsewhere. No file, or no value, is the default.
/// `$(EmulatorDir)` is the setting of that name, else the data folder.
fn dev_flash_dir(emulator_dir: &Path, layout: ConfigLayout) -> Result<PathBuf, String> {
    let vfs = match layout {
        ConfigLayout::Windows => emulator_dir.join("config").join("vfs.yml"),
        ConfigLayout::Unix => emulator_dir.join("vfs.yml"),
    };
    let default = emulator_dir.join("dev_flash");
    let body = match std::fs::read_to_string(&vfs) {
        Ok(body) => body,
        Err(e) if is_absent(&e) => return Ok(default),
        Err(e) => return Err(format!("can't read {}: {e}", vfs.display())),
    };
    let bad = |what: &str| format!("can't parse {}: {what}", vfs.display());

    let (mut emu_dir, mut dev_flash) = (String::new(), String::new());
    let mut ours = false;
    for line in body.lines() {
        let text = line.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        // Nested lines are the USB device map's, which isn't asked about.
        if line.starts_with([' ', '\t']) {
            if ours {
                return Err(bad("a value over more than one line"));
            }
            continue;
        }
        let Some((key, value)) = skylander_rpcs3_control::games_yml::split_entry(text) else {
            return Err(bad("a line that isn't a setting"));
        };
        let slot = match scalar(key).ok_or_else(|| bad(key))?.as_str() {
            "$(EmulatorDir)" => Some(&mut emu_dir),
            "/dev_flash/" => Some(&mut dev_flash),
            _ => None,
        };
        ours = slot.is_some();
        if let Some(slot) = slot {
            *slot = scalar(value).ok_or_else(|| bad(key))?;
        }
    }
    if dev_flash.is_empty() {
        dev_flash = "$(EmulatorDir)dev_flash/".to_string();
    }
    let mut base = if emu_dir.is_empty() {
        emulator_dir.display().to_string()
    } else {
        emu_dir
    };
    if !base.ends_with(['/', std::path::MAIN_SEPARATOR]) {
        base.push('/');
    }
    let dir = PathBuf::from(dev_flash.replace("$(EmulatorDir)", &base));
    // The emulator would resolve it against its working directory.
    if !dir.has_root() {
        return Err(bad("a relative /dev_flash/ path"));
    }
    Ok(dir)
}

/// One YAML scalar on one line: plain (up to a comment) or quoted. `None` for
/// anything else, so what this can't follow is unknown and never "missing".
fn scalar(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if let Some(rest) = raw.strip_prefix('"') {
        let inner = rest.strip_suffix('"')?;
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next()? {
                    e @ ('\\' | '"') => out.push(e),
                    _ => return None,
                },
                '"' => return None,
                c => out.push(c),
            }
        }
        return Some(out);
    }
    if let Some(rest) = raw.strip_prefix('\'') {
        let inner = rest.strip_suffix('\'')?;
        if inner.replace("''", "").contains('\'') {
            return None;
        }
        return Some(inner.replace("''", "'"));
    }
    if raw.starts_with('#') {
        return Some(String::new());
    }
    if raw.starts_with(['[', '{', '|', '>', '&', '*', '!']) {
        return None;
    }
    let end = raw.find(" #").unwrap_or(raw.len());
    Some(raw[..end].trim_end().to_string())
}

/// `release:04.8900:` is version 4.89, trimmed as the emulator trims it.
fn parse_version(text: &str) -> Option<String> {
    let version = text.split(':').nth(1)?;
    let (major, minor) = version.trim().split_once('.')?;
    let major = major.trim_start_matches('0');
    let minor = minor.trim_end_matches('0');
    if !major
        .chars()
        .chain(minor.chars())
        .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let major = if major.is_empty() { "0" } else { major };
    let minor = if minor.is_empty() { "0" } else { minor };
    Some(format!("{major}.{minor}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const LAYOUTS: [ConfigLayout; 2] = [ConfigLayout::Windows, ConfigLayout::Unix];

    fn install(dev_flash: &Path, files: &[&str]) {
        for file in files {
            let path = dev_flash.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "release:04.8900:\nbuild:1:\n").unwrap();
        }
    }

    fn write_vfs(dir: &Path, layout: ConfigLayout, body: &[u8]) {
        let path = match layout {
            ConfigLayout::Windows => dir.join("config").join("vfs.yml"),
            ConfigLayout::Unix => dir.join("vfs.yml"),
        };
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    /// A YAML path as RPCS3 writes it on either system: forward slashes.
    fn yaml(path: &Path) -> String {
        path.display().to_string().replace('\\', "/")
    }

    #[test]
    fn both_files_are_installed_with_the_version() {
        for layout in LAYOUTS {
            let d = tempdir().unwrap();
            install(&d.path().join("dev_flash"), &[BOOT_FILE, VERSION_FILE]);
            assert_eq!(
                check(d.path(), layout),
                Firmware::Installed(Some("4.89".into()))
            );
        }
    }

    #[test]
    fn either_file_alone_is_missing() {
        for files in [&[][..], &[BOOT_FILE], &[VERSION_FILE]] {
            let d = tempdir().unwrap();
            install(&d.path().join("dev_flash"), files);
            assert_eq!(
                check(d.path(), ConfigLayout::HOST),
                Firmware::Missing,
                "{files:?}"
            );
        }
        let gone = tempdir().unwrap().path().join("no-such-folder");
        assert_eq!(check(&gone, ConfigLayout::HOST), Firmware::Missing);
    }

    #[test]
    fn an_unparsable_version_is_still_installed() {
        let d = tempdir().unwrap();
        let flash = d.path().join("dev_flash");
        install(&flash, &[BOOT_FILE, VERSION_FILE]);
        std::fs::write(flash.join(VERSION_FILE), "nonsense").unwrap();
        assert_eq!(
            check(d.path(), ConfigLayout::HOST),
            Firmware::Installed(None)
        );
    }

    #[test]
    fn versions_trim_as_the_emulator_trims_them() {
        assert_eq!(parse_version("release:04.8900:").as_deref(), Some("4.89"));
        assert_eq!(parse_version("release:00.3100:").as_deref(), Some("0.31"));
        assert_eq!(parse_version("release:05.0000:").as_deref(), Some("5.0"));
        assert_eq!(parse_version("release:").as_deref(), None);
    }

    #[test]
    fn vfs_moves_dev_flash() {
        for layout in LAYOUTS {
            let d = tempdir().unwrap();
            let elsewhere = tempdir().unwrap();
            let flash = elsewhere.path().join("flash");
            write_vfs(
                d.path(),
                layout,
                format!("$(EmulatorDir): \"\"\n/dev_flash/: {}/\n", yaml(&flash)).as_bytes(),
            );
            // Firmware at the default is not where the setting points.
            install(&d.path().join("dev_flash"), &[BOOT_FILE, VERSION_FILE]);
            assert_eq!(check(d.path(), layout), Firmware::Missing, "{layout:?}");
            install(&flash, &[BOOT_FILE, VERSION_FILE]);
            assert!(matches!(check(d.path(), layout), Firmware::Installed(_)));
        }
    }

    #[test]
    fn emulator_dir_expands_and_its_setting_wins() {
        for layout in LAYOUTS {
            let d = tempdir().unwrap();
            let root = tempdir().unwrap();
            write_vfs(
                d.path(),
                layout,
                format!(
                    "$(EmulatorDir): {}\n/dev_hdd0/: $(EmulatorDir)dev_hdd0/\n\
                     /dev_flash/: \"$(EmulatorDir)moved_flash/\"\n\
                     /dev_usb***/:\n  /dev_usb000:\n    Path: $(EmulatorDir)dev_usb000/\n",
                    yaml(root.path())
                )
                .as_bytes(),
            );
            install(&root.path().join("moved_flash"), &[BOOT_FILE, VERSION_FILE]);
            assert!(
                matches!(check(d.path(), layout), Firmware::Installed(_)),
                "{layout:?}: {:?}",
                check(d.path(), layout)
            );
        }
    }

    #[test]
    fn emulator_dir_alone_is_the_data_folder() {
        let d = tempdir().unwrap();
        write_vfs(
            d.path(),
            ConfigLayout::HOST,
            b"$(EmulatorDir): \"\"\n/dev_flash/: $(EmulatorDir)other/\n",
        );
        install(&d.path().join("other"), &[BOOT_FILE, VERSION_FILE]);
        assert!(matches!(
            check(d.path(), ConfigLayout::HOST),
            Firmware::Installed(_)
        ));
    }

    // What a hand edit leaves: a comment, quotes round the key.
    #[test]
    fn comments_and_quoted_keys_are_read_as_yaml() {
        for line in [
            "/dev_flash/: {} # the big disk",
            "/dev_flash/: \"{}\" # the big disk",
            "/dev_flash/: '{}' # the 'big' disk",
            "'/dev_flash/': {}",
            "\"/dev_flash/\": '{}'",
        ] {
            let d = tempdir().unwrap();
            let flash = tempdir().unwrap();
            install(flash.path(), &[BOOT_FILE, VERSION_FILE]);
            let body = line.replace("{}", &yaml(flash.path()));
            write_vfs(d.path(), ConfigLayout::HOST, body.as_bytes());
            let found = check(d.path(), ConfigLayout::HOST);
            assert!(
                matches!(found, Firmware::Installed(_) | Firmware::Unknown(_)),
                "{line}: {found:?}"
            );
        }
    }

    // The file the other system's emulator would read is not this one's.
    #[test]
    fn each_layout_reads_its_own_vfs() {
        let d = tempdir().unwrap();
        write_vfs(d.path(), ConfigLayout::Windows, b"/dev_flash/: /nowhere/\n");
        install(&d.path().join("dev_flash"), &[BOOT_FILE, VERSION_FILE]);
        assert_eq!(check(d.path(), ConfigLayout::Windows), Firmware::Missing);
        assert!(matches!(
            check(d.path(), ConfigLayout::Unix),
            Firmware::Installed(_)
        ));
    }

    #[test]
    fn a_setting_that_cant_be_read_is_unknown() {
        for body in [
            &b"\xff\xfe\x00"[..],
            b"not a setting\n",
            b"/dev_flash/: \"unterminated\n",
            b"/dev_flash/: [a, b]\n",
            b"/dev_flash/: relative/flash/\n",
            // By hand: legal YAML this reader doesn't follow.
            b"/dev_flash/:\n  /elsewhere/\n",
            b"/dev_flash/: /else\n  where/\n",
            b"$(EmulatorDir): |\n  /elsewhere/\n",
            b"{/dev_flash/: /elsewhere/}\n",
        ] {
            let d = tempdir().unwrap();
            write_vfs(d.path(), ConfigLayout::HOST, body);
            install(&d.path().join("dev_flash"), &[BOOT_FILE, VERSION_FILE]);
            assert!(
                matches!(check(d.path(), ConfigLayout::HOST), Firmware::Unknown(_)),
                "{:?}",
                String::from_utf8_lossy(body)
            );
        }
        // A folder where the file should be can't be read either.
        let d = tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("vfs.yml")).unwrap();
        assert!(matches!(
            check(d.path(), ConfigLayout::Unix),
            Firmware::Unknown(_)
        ));
    }

    #[test]
    fn a_windows_data_folder_is_the_configured_one() {
        assert_eq!(
            emulator_data_dir(System::Windows, Path::new("picked")),
            PathBuf::from("picked")
        );
        // A Mac's emulator ignores the picked folder. Windows CI has no HOME to
        // find the emulator's own under, and there the picked one is all there is.
        let mac = emulator_data_dir(System::Mac, Path::new("picked"));
        match crate::paths::mac_rpcs3_dir() {
            Some(own) => assert_eq!(mac, own),
            None => assert_eq!(mac, PathBuf::from("picked")),
        }
    }
}
