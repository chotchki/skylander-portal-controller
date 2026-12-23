//! The files the harness writes into the isolated home's RPCS3 config dir.
//! Each is partial on purpose: RPCS3 fills every key a file leaves out with the
//! pin's default, so what's here is exactly what a harness run changes. Every
//! key was read against the source at pin `717274790b` (P1-P8). From 2.0's
//! `template.rs`.

use std::path::Path;

/// `Audio: Renderer`: RPCS3's no-device backend. The pin's default plays to the
/// Mac's output device. Double-quoted in the file: yaml-cpp reads a plain
/// `Null` as a YAML null, RPCS3 skips a value that isn't a scalar, and keeps
/// Cubeb.
pub const NULL_AUDIO: &str = "Null";

/// The files under `<config>/sounds/` whose absence makes RPCS3 beep: the game
/// window plays them after a screenshot and a stopped recording, and with no
/// file it calls `QApplication::beep()`, the Mac's alert sound, which no audio
/// setting reaches.
pub const BEEP_SOUNDS: [&str; 2] = ["snd_screenshot.wav", "snd_recording.wav"];

/// The GDB stub's port in a harness home, off RPCS3's default 2345: a
/// connection to the stub pauses the emulator, so a debugger aimed at another
/// RPCS3 must not reach a harness run.
pub const GDB_PORT: u16 = 2346;

/// 10 ms of silence, 16-bit mono PCM at 48 kHz: what RPCS3 plays in place of a
/// beep.
pub fn silent_wav() -> Vec<u8> {
    const RATE: u32 = 48_000;
    const DATA: u32 = RATE / 100 * 2;
    let mut wav = Vec::with_capacity(44 + DATA as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + DATA).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    // PCM, 1 channel, the rate, bytes a second, bytes a frame, bits a sample.
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&DATA.to_le_bytes());
    wav.resize(44 + DATA as usize, 0);
    wav
}

/// `config.yml`: silent (null renderer and music handler, no boot music), never
/// fullscreen, a savestate boot stopping 2 flips in, and overlays kept out of a
/// `SCREENSHOT`. FIFO reordering off keeps the RSX command order the guest's.
/// The native overlay is on by default and set anyway: without it a paused
/// `SCREENSHOT` never gets its re-present.
pub fn config_yml(gdb_port: u16) -> String {
    format!(
        "# Written by the emulator harness at init and before every boot.\n\
         Audio:\n  Enable Buffering: false\n  Music Handler: \"{NULL_AUDIO}\"\n  Renderer: \"{NULL_AUDIO}\"\n\
         Miscellaneous:\n  GDB Server: 127.0.0.1:{gdb_port}\n  Play music during boot sequence: false\n  \
         Show trophy popups: false\n  Start games in fullscreen mode: false\n\
         Net:\n  Internet enabled: Disconnected\n\
         Savestate:\n  Compatible Savestate Mode: true\n  Start Paused: true\n  Suspend Emulation Savestate Mode: false\n\
         Video:\n  Disable FIFO Reordering: true\n  Record With Overlays: false\n  \
         Native UI:\n    Render native user interface: true\n"
    )
}

/// `ipc.yml`: PINE on, on its default slot. On the Mac its socket lands at
/// `$TMPDIR/rpcs3.sock`, the session's own dir.
pub fn ipc_yml() -> &'static str {
    "IPC Server enabled: true\nIPC Port: 28012\n"
}

/// `input_configs/global/Default.yml`: ports 0 and 1 on the keyboard handler,
/// the one handler RPCS3 reports connected with no device behind it.
pub fn input_config() -> &'static str {
    "Player 1 Input:\n  Handler: Keyboard\n  Device: Keyboard\n\
     Player 2 Input:\n  Handler: Keyboard\n  Device: Keyboard\n"
}

/// `GuiConfigs/CurrentSettings.ini`: no first-run welcome dialog (it blocks a
/// no-GUI boot forever) and no update check.
pub fn gui_settings() -> &'static str {
    "[main_window]\ninfoBoxEnabledWelcome=false\n\n[Meta]\ncheckUpdateStart=false\n"
}

/// `games.yml`: the one dump this home was given, under its own title id.
/// Quoted, since a dump path may hold `: `.
pub fn games_yml(title_id: &str, dump: &Path) -> String {
    let mut dir = dump.display().to_string();
    if !dir.ends_with('/') {
        dir.push('/');
    }
    format!(
        "{title_id}: \"{}\"\n",
        dir.replace('\\', "\\\\").replace('"', "\\\"")
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// `section -> key -> value` for the YAML RPCS3's configs use (a nested
    /// node's section reads `Video/Native UI`),
    /// each value the scalar yaml-cpp hands RPCS3: a double-quoted value
    /// unquoted, and a plain one yaml-cpp reads as null refused, since RPCS3
    /// drops it and keeps the pin's default.
    pub(crate) fn parse(yaml: &str) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        let mut section = String::new();
        let mut nested = String::new();
        for line in yaml.lines().filter(|l| !l.trim_start().starts_with('#')) {
            if let Some(name) = line.strip_suffix(':').filter(|_| !line.starts_with(' ')) {
                section = name.to_owned();
                nested.clear();
            } else if let Some(name) = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':')) {
                nested = format!("{section}/{name}");
            } else if let Some(body) = line.strip_prefix("  ") {
                let (at, body) = match body.strip_prefix("  ") {
                    Some(inner) => (nested.clone(), inner),
                    None => (section.clone(), body),
                };
                let (k, v) = body.split_once(": ").expect("key: value");
                let v = match v.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
                    Some(quoted) => quoted,
                    None => {
                        assert!(
                            !["~", "null", "Null", "NULL"].contains(&v),
                            "{section}: {k}: {v} is a YAML null, which RPCS3 skips"
                        );
                        v
                    }
                };
                out.push((at, k.to_owned(), v.to_owned()));
            } else {
                panic!("unexpected line {line:?}");
            }
        }
        out
    }

    pub(crate) fn value<'a>(
        entries: &'a [(String, String, String)],
        section: &str,
        key: &str,
    ) -> &'a str {
        let hits: Vec<_> = entries
            .iter()
            .filter(|(s, k, _)| s == section && k == key)
            .collect();
        assert_eq!(hits.len(), 1, "{section}: {key} in {entries:?}");
        &hits[0].2
    }

    #[test]
    #[should_panic(expected = "is a YAML null")]
    fn a_plain_null_is_refused_as_rpcs3_would_drop_it() {
        parse("Audio:\n  Renderer: Null\n");
    }

    #[test]
    fn the_config_is_silent_and_hidden() {
        let entries = parse(&config_yml(2400));
        for (section, key, want) in [
            ("Audio", "Renderer", "Null"),
            ("Audio", "Music Handler", "Null"),
            ("Audio", "Enable Buffering", "false"),
            ("Miscellaneous", "Play music during boot sequence", "false"),
            ("Miscellaneous", "Show trophy popups", "false"),
            ("Miscellaneous", "Start games in fullscreen mode", "false"),
            ("Miscellaneous", "GDB Server", "127.0.0.1:2400"),
            ("Net", "Internet enabled", "Disconnected"),
            ("Savestate", "Compatible Savestate Mode", "true"),
            ("Savestate", "Start Paused", "true"),
            ("Savestate", "Suspend Emulation Savestate Mode", "false"),
            ("Video", "Disable FIFO Reordering", "true"),
            ("Video", "Record With Overlays", "false"),
            ("Video/Native UI", "Render native user interface", "true"),
        ] {
            assert_eq!(value(&entries, section, key), want, "{section}: {key}");
        }
    }

    #[test]
    fn no_first_run_dialog_and_no_update_check() {
        let lines: Vec<&str> = gui_settings().lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(
            lines,
            [
                "[main_window]",
                "infoBoxEnabledWelcome=false",
                "[Meta]",
                "checkUpdateStart=false"
            ]
        );
    }

    #[test]
    fn the_silent_wav_is_pcm_silence() {
        let wav = silent_wav();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(
            u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize,
            wav.len() - 8
        );
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + 960);
        assert!(wav[44..].iter().all(|&b| b == 0));
    }

    #[test]
    fn the_games_list_names_the_dumps_own_title() {
        assert_eq!(
            games_yml("BLUS00000", Path::new("/d/a: \"b\"")),
            "BLUS00000: \"/d/a: \\\"b\\\"/\"\n"
        );
    }
}
