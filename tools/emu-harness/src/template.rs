//! The files the harness writes into the isolated home's RPCS3 config dir.
//! Each is partial on purpose: RPCS3 fills every key a file leaves out with the
//! pin's default, so what's here is exactly what a harness run changes. Every
//! key was read against the source at pin `717274790b` (P1-P8). From 2.0's
//! `template.rs`.

use std::path::Path;

use anyhow::{Result, bail};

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

/// RPCS3's `Resolution Scale`, in percent: the size of the image behind each of
/// the game's render targets. Held to the range the pin's config takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolutionScale(u32);

impl ResolutionScale {
    pub fn new(percent: u32) -> Result<Self> {
        if !(25..=800).contains(&percent) {
            bail!("RPCS3's Resolution Scale is 25 to 800 percent, not {percent}");
        }
        Ok(Self(percent))
    }

    pub fn percent(self) -> u32 {
        self.0
    }
}

/// RPCS3's `Anisotropic Filter Override`; 0 leaves each texture what the game
/// asks for. The config takes any number up to 16, but the renderer ignores one
/// that isn't a step of the RSX's own, so those are refused too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anisotropy(u32);

impl Anisotropy {
    pub const STEPS: [u32; 9] = [0, 1, 2, 4, 6, 8, 10, 12, 16];

    pub fn new(level: u32) -> Result<Self> {
        if !Self::STEPS.contains(&level) {
            bail!(
                "RPCS3's Anisotropic Filter Override is one of {:?}, not {level}",
                Self::STEPS
            );
        }
        Ok(Self(level))
    }

    pub fn level(self) -> u32 {
        self.0
    }
}

/// What RPCS3 takes for a key of [`VIDEO_KEYS`].
#[derive(Debug, Clone, Copy)]
enum Takes {
    Number(u32, u32),
    Switch,
    OneOf(&'static [&'static str]),
}

/// The other `Video` keys a boot may set, each with the pin's own name and
/// range (`system_config.h`). RPCS3 skips a name it doesn't know and a value it
/// won't take, so one that isn't here is refused rather than quietly nothing.
const VIDEO_KEYS: [(&str, Takes); 4] = [
    // The longest side up to which a render target stays at the game's own size
    // whatever the scale.
    ("Minimum Scalable Dimension", Takes::Number(1, 1024)),
    ("Disable Blit Engine Upscaling", Takes::Switch),
    ("Disable MSL Fast Math", Takes::Switch),
    ("Shader Precision", Takes::OneOf(&["Low", "High", "Ultra"])),
];

/// One of [`VIDEO_KEYS`] and a value RPCS3 takes for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoExtra {
    key: &'static str,
    value: String,
}

impl VideoExtra {
    /// From `<key>=<value>`, the key spelled as RPCS3's config spells it.
    pub fn parse(text: &str) -> Result<Self> {
        let Some((name, value)) = text.split_once('=') else {
            bail!("a video key is written <key>=<value>, not {text:?}");
        };
        let Some((key, takes)) = VIDEO_KEYS.into_iter().find(|(key, _)| *key == name) else {
            let known = VIDEO_KEYS.map(|(key, _)| key).join(", ");
            bail!("no video key {name:?} here; there is {known}");
        };
        let value = match takes {
            Takes::Number(low, high) => match value.parse::<u32>() {
                Ok(n) if (low..=high).contains(&n) => n.to_string(),
                _ => bail!("RPCS3's {key} is {low} to {high}, not {value:?}"),
            },
            Takes::Switch if ["true", "false"].contains(&value) => value.to_owned(),
            Takes::Switch => bail!("RPCS3's {key} is true or false, not {value:?}"),
            Takes::OneOf(words) if words.contains(&value) => value.to_owned(),
            Takes::OneOf(words) => bail!("RPCS3's {key} is one of {words:?}, not {value:?}"),
        };
        Ok(Self { key, value })
    }
}

/// The video settings one boot asks for. An absent one isn't written, so RPCS3
/// keeps the pin's default (scale 100, no override).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VideoSettings {
    pub scale: Option<ResolutionScale>,
    pub anisotropy: Option<Anisotropy>,
    /// Filled by [`add`](Self::add), which holds each key to one entry.
    pub extra: Vec<VideoExtra>,
}

impl VideoSettings {
    /// Adds a key; one already there is refused, since a config holds each once.
    pub fn add(&mut self, extra: VideoExtra) -> Result<()> {
        if self.extra.iter().any(|e| e.key == extra.key) {
            bail!("the video key {} is given twice", extra.key);
        }
        self.extra.push(extra);
        Ok(())
    }
}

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
/// `SCREENSHOT` never gets its re-present. `video` adds the keys it holds, or nothing.
pub fn config_yml(gdb_port: u16, video: &VideoSettings) -> String {
    let mut chosen = String::new();
    if let Some(level) = video.anisotropy {
        chosen += &format!("  Anisotropic Filter Override: {}\n", level.level());
    }
    if let Some(scale) = video.scale {
        chosen += &format!("  Resolution Scale: {}\n", scale.percent());
    }
    for extra in &video.extra {
        chosen += &format!("  {}: {}\n", extra.key, extra.value);
    }
    format!(
        "# Written by the emulator harness at init and before every boot.\n\
         Audio:\n  Enable Buffering: false\n  Music Handler: \"{NULL_AUDIO}\"\n  Renderer: \"{NULL_AUDIO}\"\n\
         Miscellaneous:\n  GDB Server: 127.0.0.1:{gdb_port}\n  Play music during boot sequence: false\n  \
         Show trophy popups: false\n  Start games in fullscreen mode: false\n\
         Net:\n  Internet enabled: Disconnected\n\
         Savestate:\n  Compatible Savestate Mode: true\n  Start Paused: true\n  Suspend Emulation Savestate Mode: false\n\
         Video:\n{chosen}  Disable FIFO Reordering: true\n  Record With Overlays: false\n  \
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
        let entries = parse(&config_yml(2400, &VideoSettings::default()));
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
    fn the_config_holds_the_scale_and_anisotropy_a_boot_asks_for() {
        let video = VideoSettings {
            scale: Some(ResolutionScale::new(300).unwrap()),
            anisotropy: Some(Anisotropy::new(16).unwrap()),
            ..VideoSettings::default()
        };
        let entries = parse(&config_yml(2400, &video));
        // As RPCS3's `cfg_root` spells them (`system_config.h` at the pin).
        assert_eq!(value(&entries, "Video", "Resolution Scale"), "300");
        assert_eq!(
            value(&entries, "Video", "Anisotropic Filter Override"),
            "16"
        );
        // Nothing else moved: without the two lines it's the config of a boot
        // that asks for neither.
        let rest: Vec<_> = entries
            .into_iter()
            .filter(|(_, k, _)| k != "Resolution Scale" && k != "Anisotropic Filter Override")
            .collect();
        let plain = parse(&config_yml(2400, &VideoSettings::default()));
        assert_eq!(rest, plain);
    }

    #[test]
    fn a_setting_nobody_asked_for_is_not_in_the_config() {
        let has = |video: &VideoSettings, key| config_yml(2400, video).contains(key);
        let (scale, anisotropy) = ("Resolution Scale", "Anisotropic Filter Override");
        let none = VideoSettings::default();
        assert!(!has(&none, scale) && !has(&none, anisotropy));
        let only_scale = VideoSettings {
            scale: Some(ResolutionScale::new(100).unwrap()),
            ..none.clone()
        };
        assert!(has(&only_scale, scale) && !has(&only_scale, anisotropy));
        // 0 is a setting too: it's written, not taken for absent.
        let only_anisotropy = VideoSettings {
            anisotropy: Some(Anisotropy::new(0).unwrap()),
            ..none
        };
        assert!(!has(&only_anisotropy, scale) && has(&only_anisotropy, anisotropy));
    }

    #[test]
    fn a_scale_or_anisotropy_rpcs3_would_not_take_is_refused() {
        for percent in [25, 100, 400, 800] {
            assert_eq!(ResolutionScale::new(percent).unwrap().percent(), percent);
        }
        for percent in [0, 24, 801, u32::MAX] {
            let error = ResolutionScale::new(percent).unwrap_err().to_string();
            assert!(error.contains("25 to 800"), "{percent}: {error}");
        }
        for level in Anisotropy::STEPS {
            assert_eq!(Anisotropy::new(level).unwrap().level(), level);
        }
        // 3 and 14 are in the config's range, and the renderer drops them.
        for level in [3, 14, 17, u32::MAX] {
            let error = Anisotropy::new(level).unwrap_err().to_string();
            assert!(error.contains("is one of"), "{level}: {error}");
        }
    }

    fn extra(keys: &[&str]) -> VideoSettings {
        let mut video = VideoSettings::default();
        for key in keys {
            video.add(VideoExtra::parse(key).unwrap()).unwrap();
        }
        video
    }

    #[test]
    fn the_config_holds_the_video_keys_a_boot_asks_for_and_no_other() {
        let video = extra(&[
            "Minimum Scalable Dimension=512",
            "Disable Blit Engine Upscaling=true",
            "Disable MSL Fast Math=false",
            "Shader Precision=Ultra",
        ]);
        let entries = parse(&config_yml(2400, &video));
        // Spelled out: as RPCS3's `system_config.h` has them at the pin.
        for (key, want) in [
            ("Minimum Scalable Dimension", "512"),
            ("Disable Blit Engine Upscaling", "true"),
            ("Disable MSL Fast Math", "false"),
            ("Shader Precision", "Ultra"),
        ] {
            assert_eq!(value(&entries, "Video", key), want, "{key}");
        }
        let one = config_yml(2400, &extra(&["Minimum Scalable Dimension=512"]));
        let none = config_yml(2400, &VideoSettings::default());
        assert_eq!(one.replace("  Minimum Scalable Dimension: 512\n", ""), none);
        for (key, _) in VIDEO_KEYS {
            assert!(!none.contains(key), "{key} in {none}");
        }
    }

    #[test]
    fn a_video_key_rpcs3_would_not_take_is_refused() {
        for edge in ["1", "1024"] {
            VideoExtra::parse(&format!("Minimum Scalable Dimension={edge}")).unwrap();
        }
        for (text, says) in [
            ("Minimum Scalable Dimension=0", "is 1 to 1024"),
            ("Minimum Scalable Dimension=1025", "is 1 to 1024"),
            ("Minimum Scalable Dimension=big", "is 1 to 1024"),
            ("Disable MSL Fast Math=yes", "is true or false"),
            ("Shader Precision=high", "is one of"),
            ("Minimum Scalable Dimension", "<key>=<value>"),
            ("minimum scalable dimension=512", "no video key"),
            // Its own option, with its own check.
            ("Resolution Scale=200", "no video key"),
        ] {
            let error = VideoExtra::parse(text).unwrap_err().to_string();
            assert!(error.contains(says), "{text}: {error}");
        }
        let again = VideoExtra::parse("Minimum Scalable Dimension=16").unwrap();
        let error = extra(&["Minimum Scalable Dimension=512"]).add(again);
        assert!(error.unwrap_err().to_string().contains("given twice"));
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
