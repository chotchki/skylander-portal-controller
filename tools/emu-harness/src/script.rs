//! The session-script file (openspec AZ.7): what one run does from its boot on,
//! in RON as the pad scripts are. Knows no game: every path, frame and bound is
//! the script's.
//!
//! ```ron
//! (
//!     steps: [
//!         Boot(),
//!         WaitFrame(frame: 600),
//!         Pads(script: "pads.ron"),
//!         Load(figure: "figure.sky"),
//!         WaitFrame(frame: 900),
//!         Screenshot(name: "placed"),
//!         Compare(shot: "placed", reference: "refs/placed.png", bound: 0.02,
//!             masks: [(x: 0, y: 0, w: 64, h: 16)]),
//!         Clear(slot: 0),
//!     ],
//! )
//! ```
//!
//! - `Boot` is the first step and the only one of its kind. `Boot(savestate:
//!   "x.SAVESTAT.zst")` boots a state and waits for the pause it comes up in,
//!   where the portal is reconnected (P5). `scale: 200` and `anisotropy: 16`
//!   are RPCS3's Resolution Scale and Anisotropic Filter Override for this boot;
//!   left out, neither is set. `video: ["Minimum Scalable Dimension=512"]` sets
//!   other `Video` keys, of the few the harness knows.
//! - `reconnect: false` leaves the portal of a booted state as it is. A state
//!   saved with a figure placed comes up with an empty portal: reconnected, the
//!   game sees that and asks for a figure; left alone, the level runs on.
//! - `WaitFrame` runs the emulator to that frame of its flip counter and pauses
//!   it there.
//! - `Pads` loads a [pad script](crate::pad) at the pause, its offset 0 on the
//!   next frame, and runs to the frame after its last step. It needs a pause
//!   before it. A new script's load lets go of everything for the paused frame,
//!   so a `Pads` after one that left something held is refused: end a script at
//!   rest.
//! - `Load` places a copy of the figure file (the emulator writes to what it
//!   loads) with the product's `LOAD`; `Clear` empties a slot with its `CLEAR`.
//! - `Screenshot` names a shot, and `Compare` judges one against a reference by
//!   [FLIP](crate::picture).
//!
//! Paths are taken from the script's own folder. Every one is checked when the
//! script loads, before anything boots, and a reference inside a git work tree
//! is refused.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};

use crate::pad::{InputScript, ScriptError};
use crate::paths::outside_checkout;
use crate::picture::{Mask, check_bound};
use crate::template::{Anisotropy, ResolutionScale, VideoExtra, VideoSettings};

const SLOTS: u8 = skylander_core::SLOT_COUNT as u8;

/// A step as the file writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
enum Step {
    Boot {
        #[serde(default)]
        savestate: Option<String>,
        #[serde(default)]
        scale: Option<u32>,
        #[serde(default)]
        anisotropy: Option<u32>,
        #[serde(default)]
        video: Vec<String>,
        #[serde(default)]
        reconnect: Option<bool>,
    },
    WaitFrame {
        frame: u64,
    },
    Pads {
        script: String,
    },
    Load {
        figure: String,
    },
    Clear {
        slot: u8,
    },
    Screenshot {
        name: String,
    },
    Compare {
        shot: String,
        reference: String,
        bound: f64,
        #[serde(default)]
        masks: Vec<Mask>,
    },
}

/// A step checked, its paths resolved and its pad script read.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Boot {
        savestate: Option<PathBuf>,
        video: VideoSettings,
        /// Whether a booted state's portal is reconnected at its pause.
        reconnect: bool,
    },
    WaitFrame(u64),
    Pads {
        path: PathBuf,
        script: InputScript,
    },
    Load(PathBuf),
    Clear(u8),
    Screenshot(String),
    Compare {
        shot: String,
        reference: PathBuf,
        bound: f64,
        masks: Vec<Mask>,
    },
}

/// What the steps so far leave for the next one to be judged by.
#[derive(Default)]
struct Rules {
    booted: bool,
    paused: bool,
    /// The ports the last pad script left holding something.
    held: Vec<u8>,
    /// Lowercased: names a file on a disk that may not tell case apart.
    shot_files: BTreeSet<String>,
    shots: BTreeSet<String>,
}

impl Rules {
    fn check(&mut self, step: Step, dir: &Path) -> Result<Action, String> {
        match (&step, self.booted) {
            (Step::Boot { .. }, true) => return Err("a script boots once".into()),
            (Step::Boot { .. }, false) => {}
            (_, false) => return Err("the first step is Boot()".into()),
            _ => {}
        }
        Ok(match step {
            Step::Boot {
                savestate,
                scale,
                anisotropy,
                video: extra,
                reconnect,
            } => {
                if reconnect.is_some() && savestate.is_none() {
                    return Err("reconnect is for a state: there is no savestate here".into());
                }
                let mut video = VideoSettings {
                    scale: scale
                        .map(ResolutionScale::new)
                        .transpose()
                        .map_err(|e| e.to_string())?,
                    anisotropy: anisotropy
                        .map(Anisotropy::new)
                        .transpose()
                        .map_err(|e| e.to_string())?,
                    ..VideoSettings::default()
                };
                for key in &extra {
                    VideoExtra::parse(key)
                        .and_then(|key| video.add(key))
                        .map_err(|e| e.to_string())?;
                }
                self.booted = true;
                self.paused = savestate.is_some();
                Action::Boot {
                    savestate: savestate.map(|s| file(dir, &s)).transpose()?,
                    video,
                    reconnect: reconnect.unwrap_or(true),
                }
            }
            Step::WaitFrame { frame: 0 } => return Err("there is no frame 0 to wait for".into()),
            Step::WaitFrame { frame } => {
                self.paused = true;
                Action::WaitFrame(frame)
            }
            Step::Pads { script } => {
                if !self.paused {
                    return Err("Pads loads at a pause: put a WaitFrame before it".into());
                }
                if let Some(port) = self.held.first() {
                    return Err(format!(
                        "the pad script before leaves port {port} holding something, which \
                         loading this one would let go of for a frame; end that script at rest"
                    ));
                }
                let path = file(dir, &script)?;
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| format!("reading {}: {e}", path.display()))?;
                let script =
                    InputScript::from_ron(&text).map_err(|e| format!("{}: {e}", path.display()))?;
                self.held = script.ports_held_at_end();
                Action::Pads { path, script }
            }
            Step::Load { figure } => Action::Load(file(dir, &figure)?),
            Step::Clear { slot } => {
                if slot >= SLOTS {
                    return Err(format!("slot {slot} is outside 0-{}", SLOTS - 1));
                }
                Action::Clear(slot)
            }
            Step::Screenshot { name } => {
                let plain = !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
                if !plain {
                    return Err(format!(
                        "a shot's name is letters, digits, `-` and `_`, not {name:?}"
                    ));
                }
                if !self.shot_files.insert(name.to_ascii_lowercase()) {
                    return Err(format!("two shots are named {name:?} (case aside)"));
                }
                self.shots.insert(name.clone());
                Action::Screenshot(name)
            }
            Step::Compare {
                shot,
                reference,
                bound,
                masks,
            } => {
                if !self.shots.contains(&shot) {
                    return Err(format!("no Screenshot before this is named {shot:?}"));
                }
                check_bound(bound).map_err(|e| e.to_string())?;
                let reference = outside_checkout(&dir.join(reference))
                    .map_err(|e| format!("the reference: {e:#}"))?;
                if !reference.is_file() {
                    return Err(format!("no reference at {}", reference.display()));
                }
                Action::Compare {
                    shot,
                    reference,
                    bound,
                    masks,
                }
            }
        })
    }
}

fn file(dir: &Path, path: &str) -> Result<PathBuf, String> {
    let path = dir.join(path);
    if !path.is_file() {
        return Err(format!("no file at {}", path.display()));
    }
    Ok(path)
}

/// One step, judged before the parser moves past it, so a refusal carries the
/// step's own line.
struct NextStep<'a>(&'a mut Rules, &'a Path);

impl<'de> DeserializeSeed<'de> for NextStep<'_> {
    type Value = Action;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Action, D::Error> {
        let step = Step::deserialize(deserializer)?;
        self.0.check(step, self.1).map_err(de::Error::custom)
    }
}

/// The `steps` list, as a seed and as the visitor of its sequence.
struct Steps<'a>(&'a Path);

impl<'de> DeserializeSeed<'de> for Steps<'_> {
    type Value = Vec<Action>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Vec<Action>, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Steps<'_> {
    type Value = Vec<Action>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list of steps")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<Action>, A::Error> {
        let mut rules = Rules::default();
        let mut actions = Vec::new();
        while let Some(action) = seq.next_element_seed(NextStep(&mut rules, self.0))? {
            actions.push(action);
        }
        if actions.is_empty() {
            return Err(de::Error::custom("a script with no step does nothing"));
        }
        Ok(actions)
    }
}

/// The file's outer `(steps: [...])`.
struct Root<'a>(&'a Path);

impl<'de> DeserializeSeed<'de> for Root<'_> {
    type Value = Vec<Action>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Vec<Action>, D::Error> {
        deserializer.deserialize_struct("Session", &["steps"], self)
    }
}

impl<'de> Visitor<'de> for Root<'_> {
    type Value = Vec<Action>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("(steps: [...])")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Vec<Action>, A::Error> {
        let mut steps = None;
        while let Some(Field::Steps) = map.next_key::<Field>()? {
            if steps.is_some() {
                return Err(de::Error::duplicate_field("steps"));
            }
            steps = Some(map.next_value_seed(Steps(self.0))?);
        }
        steps.ok_or_else(|| de::Error::missing_field("steps"))
    }
}

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "lowercase")]
enum Field {
    Steps,
}

/// Only [`from_ron`](Self::from_ron) makes one, so holding it means every step
/// passed its checks before anything boots.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionScript {
    actions: Vec<Action>,
}

impl SessionScript {
    /// Parses `text`, its paths taken from `dir`.
    pub fn from_ron(text: &str, dir: &Path) -> Result<Self, ScriptError> {
        let options = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        let actions = options
            .from_str_seed(text, Root(dir))
            .map_err(|e| ScriptError {
                line: e.span.end.line,
                what: e.code.to_string(),
            })?;
        Ok(Self { actions })
    }

    pub fn load(path: &Path) -> anyhow::Result<Self> {
        use anyhow::Context;
        let path = std::path::absolute(path)?;
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading the session script {}", path.display()))?;
        let dir = path.parent().context("the script has no folder")?;
        Self::from_ron(&text, dir).with_context(|| path.display().to_string())
    }

    pub fn actions(&self) -> &[Action] {
        &self.actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder holding a stand-in for every file a script names.
    fn folder() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in [
            (
                "pads.ron",
                "(steps: [(at: 0, pads: {0: (buttons: [South])}), (at: 4, pads: {0: ()})])",
            ),
            (
                "held.ron",
                "(steps: [(at: 0, pads: {1: (buttons: [Start])})])",
            ),
            ("broken.ron", "(steps: [\n (at: 0, pads: {7: ()}),\n])"),
            ("figure.sky", "made up"),
            ("state.SAVESTAT.zst", "made up"),
            ("refs/placed.png", "made up"),
        ] {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    #[test]
    fn every_step_parses_with_its_paths_taken_from_the_scripts_folder() {
        let dir = folder();
        let text = r#"(steps: [
            Boot(),
            WaitFrame(frame: 600),
            Pads(script: "pads.ron"),
            Load(figure: "figure.sky"),
            Screenshot(name: "placed"),
            Compare(shot: "placed", reference: "refs/placed.png", bound: 0.02,
                masks: [(x: 0, y: 1, w: 2, h: 3)]),
            Clear(slot: 7),
        ])"#;
        let script = SessionScript::from_ron(text, dir.path()).unwrap();
        let at = |name: &str| dir.path().join(name);
        let pads = std::fs::read_to_string(at("pads.ron")).unwrap();
        assert_eq!(
            script.actions(),
            [
                Action::Boot {
                    savestate: None,
                    video: VideoSettings::default(),
                    reconnect: true,
                },
                Action::WaitFrame(600),
                Action::Pads {
                    path: at("pads.ron"),
                    script: InputScript::from_ron(&pads).unwrap(),
                },
                Action::Load(at("figure.sky")),
                Action::Screenshot("placed".into()),
                Action::Compare {
                    shot: "placed".into(),
                    reference: at("refs/placed.png").canonicalize().unwrap(),
                    bound: 0.02,
                    masks: vec![Mask {
                        x: 0,
                        y: 1,
                        w: 2,
                        h: 3
                    }],
                },
                Action::Clear(7),
            ]
        );
        // A state comes up paused, so pads need no wait after it.
        let text = r#"(steps: [Boot(savestate: "state.SAVESTAT.zst"), Pads(script: "pads.ron")])"#;
        let script = SessionScript::from_ron(text, dir.path()).unwrap();
        assert_eq!(
            script.actions()[0],
            Action::Boot {
                savestate: Some(at("state.SAVESTAT.zst")),
                video: VideoSettings::default(),
                reconnect: true,
            }
        );
    }

    #[test]
    fn a_boot_takes_a_scale_and_an_anisotropy_rpcs3_would() {
        let dir = folder();
        let load = |text: &str| SessionScript::from_ron(text, dir.path());
        let script = load("(steps: [Boot(scale: 200, anisotropy: 16)])").unwrap();
        assert_eq!(
            script.actions(),
            [Action::Boot {
                savestate: None,
                video: VideoSettings {
                    scale: Some(ResolutionScale::new(200).unwrap()),
                    anisotropy: Some(Anisotropy::new(16).unwrap()),
                    ..VideoSettings::default()
                },
                reconnect: true,
            }]
        );
        let mut video = VideoSettings::default();
        video
            .add(VideoExtra::parse("Minimum Scalable Dimension=512").unwrap())
            .unwrap();
        let script = load("(steps: [Boot(video: [\"Minimum Scalable Dimension=512\"])])");
        assert_eq!(
            script.unwrap().actions(),
            [Action::Boot {
                savestate: None,
                video,
                reconnect: true,
            }]
        );
        for (boot, says) in [
            ("Boot(scale: 24)", "25 to 800"),
            ("Boot(scale: 801)", "25 to 800"),
            ("Boot(anisotropy: 3)", "is one of"),
            (
                "Boot(video: [\"Minimum Scalable Dimension=1025\"])",
                "is 1 to 1024",
            ),
            (
                "Boot(video: [\"Shader Precision=Low\", \"Shader Precision=Low\"])",
                "given twice",
            ),
            ("Boot(reconnect: false)", "is for a state"),
        ] {
            let error = load(&format!("(steps: [\n  {boot},\n])")).unwrap_err();
            assert_eq!(error.line, 2, "{boot}: {error}");
            assert!(error.what.contains(says), "{boot}: {error}");
        }
    }

    /// The script with `bad` as its fourth line, after a boot, a wait and a
    /// shot.
    fn refusal_of(bad: &str) -> ScriptError {
        let dir = folder();
        let text = format!(
            "(steps: [\n  Boot(), WaitFrame(frame: 2),\n  Screenshot(name: \"a\"),\n  {bad},\n\n  // after\n  Clear(slot: 0),\n])"
        );
        SessionScript::from_ron(&text, dir.path()).expect_err(bad)
    }

    #[test]
    fn a_bad_step_is_refused_naming_its_line() {
        for (bad, says) in [
            ("Teleport(to: 3)", "Teleport"),
            ("Load()", "figure"),
            ("WaitFrame()", "frame"),
            (
                "Compare(shot: \"a\", reference: \"refs/placed.png\")",
                "bound",
            ),
            ("Clear(slot: 0, hard: true)", "hard"),
            ("Load(figure: \"nowhere.sky\")", "no file at"),
            ("Load(figure: \"refs\")", "no file at"),
            ("Pads(script: \"nowhere.ron\")", "no file at"),
            // The pad script's own line comes with the session script's.
            ("Pads(script: \"broken.ron\")", "broken.ron: line 2: port 7"),
            (
                "Compare(shot: \"a\", reference: \"refs/none.png\", bound: 0.1)",
                "no reference at",
            ),
            (
                "Compare(shot: \"b\", reference: \"refs/placed.png\", bound: 0.1)",
                "no Screenshot before this",
            ),
            (
                "Compare(shot: \"a\", reference: \"refs/placed.png\", bound: 2.0)",
                "from 0 to 1",
            ),
            ("Boot()", "boots once"),
            ("WaitFrame(frame: 0)", "no frame 0"),
            ("Clear(slot: 8)", "outside 0-7"),
            ("Screenshot(name: \"a\")", "two shots"),
            // One file on the Mac's disk.
            ("Screenshot(name: \"A\")", "two shots"),
            ("Screenshot(name: \"../a\")", "letters, digits"),
        ] {
            let error = refusal_of(bad);
            assert_eq!(error.line, 4, "{bad}: {error}");
            assert!(error.what.contains(says), "{bad}: {error}");
        }
    }

    #[test]
    fn a_reference_inside_a_work_tree_is_refused() {
        // A stand-in tree holding a real file, so only the check can refuse it.
        let dir = folder();
        std::fs::create_dir_all(dir.path().join("tree/.git")).unwrap();
        std::fs::write(dir.path().join("tree/ref.png"), "made up").unwrap();
        let text = "(steps: [\n Boot(),\n Screenshot(name: \"a\"),\n \
                    Compare(shot: \"a\", reference: \"tree/ref.png\", bound: 0.1),\n])";
        let error = SessionScript::from_ron(text, dir.path()).unwrap_err();
        assert_eq!(error.line, 4, "{error}");
        assert!(error.what.contains("git work tree"), "{error}");
    }

    #[test]
    fn the_first_step_boots_and_pads_need_a_pause_and_a_rest() {
        let dir = folder();
        let refused = |text: &str| SessionScript::from_ron(text, dir.path()).unwrap_err();
        for (text, line, says) in [
            (
                "(steps: [\n WaitFrame(frame: 1),\n])",
                2,
                "the first step is Boot()",
            ),
            ("(steps: [\n])", 2, "no step"),
            (
                "(steps: [\n Boot(),\n Pads(script: \"pads.ron\"),\n])",
                3,
                "put a WaitFrame before it",
            ),
            (
                "(steps: [\n Boot(), WaitFrame(frame: 1),\n Pads(script: \"held.ron\"),\n \
                 WaitFrame(frame: 50),\n Pads(script: \"pads.ron\"),\n])",
                5,
                "port 1 holding",
            ),
        ] {
            let error = refused(text);
            assert_eq!(error.line, line, "{text}: {error}");
            assert!(error.what.contains(says), "{text}: {error}");
        }
        // Holding to the end of the run is fine when nothing loads after it.
        let text = "(steps: [Boot(), WaitFrame(frame: 1), Pads(script: \"held.ron\")])";
        SessionScript::from_ron(text, dir.path()).unwrap();
        assert!(refused("(steps: [Boot()], more: 1)").what.contains("more"));
    }
}
