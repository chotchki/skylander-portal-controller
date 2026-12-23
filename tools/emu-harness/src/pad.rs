//! Pad scripts: what pads 0 and 1 hold, frame by frame, and the loader's half
//! that turns one into `PAD` lines. Knows no game: a script names buttons by
//! their position on the pad, and sticks by their bytes.
//!
//! A step names a frame offset and the state of port 0, port 1 or both from that
//! offset on; a port holds it until its next step. Offset 0 is the script's base
//! frame, the first flip it applies to. Before a port's first step the emulator
//! gives that port the host's input, so a script that owns a port sets it at 0.
//!
//! The file is RON, a step a line:
//!
//! ```ron
//! (
//!     steps: [
//!         (at: 0, pads: {0: (left: (x: 128, y: 0)), 1: ()}),
//!         (at: 60, pads: {0: (buttons: [South], left: (x: 128, y: 0))}),
//!         (at: 64, pads: {0: ()}),
//!     ],
//! )
//! ```
//!
//! Buttons are `South East North West` (the face buttons), `LeftTrigger
//! RightTrigger` (L1, R1), `LeftTrigger2 RightTrigger2` (L2, R2), `Select
//! Start`, `LeftThumb RightThumb` (L3, R3) and `DPadUp DPadDown DPadLeft
//! DPadRight`. Sticks are a DualShock 3's bytes: 128 centred, x 0 full left, y 0
//! full up. `()` is a pad at rest.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Deserialize;
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};

use crate::verbs::Verb;

/// The ports a script drives: 0 and 1, the two the emulator schedules.
pub const PORTS: usize = 2;

/// The largest frame number the emulator reads: 19 digits.
pub const MAX_FLIP: u64 = 9_999_999_999_999_999_999;

/// A button by its position on the pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub enum Button {
    South,
    East,
    North,
    West,
    LeftTrigger,
    LeftTrigger2,
    RightTrigger,
    RightTrigger2,
    Select,
    Start,
    LeftThumb,
    RightThumb,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
}

/// Which of a DualShock 3's two digital words a button reports in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Word {
    Digital1,
    Digital2,
}

impl Button {
    pub const ALL: [Button; 16] = [
        Button::South,
        Button::East,
        Button::North,
        Button::West,
        Button::LeftTrigger,
        Button::LeftTrigger2,
        Button::RightTrigger,
        Button::RightTrigger2,
        Button::Select,
        Button::Start,
        Button::LeftThumb,
        Button::RightThumb,
        Button::DPadUp,
        Button::DPadDown,
        Button::DPadLeft,
        Button::DPadRight,
    ];

    /// Where a DualShock 3 reports the button at this position: its word and
    /// `CELL_PAD_CTRL_*` bit (libpad's layout, RPCS3's `pad_types.h`).
    pub fn ds3_bit(self) -> (Word, u8) {
        use Word::{Digital1, Digital2};
        match self {
            Button::Select => (Digital1, 0x01),
            Button::LeftThumb => (Digital1, 0x02),
            Button::RightThumb => (Digital1, 0x04),
            Button::Start => (Digital1, 0x08),
            Button::DPadUp => (Digital1, 0x10),
            Button::DPadRight => (Digital1, 0x20),
            Button::DPadDown => (Digital1, 0x40),
            Button::DPadLeft => (Digital1, 0x80),
            Button::LeftTrigger2 => (Digital2, 0x01),
            Button::RightTrigger2 => (Digital2, 0x02),
            Button::LeftTrigger => (Digital2, 0x04),
            Button::RightTrigger => (Digital2, 0x08),
            Button::North => (Digital2, 0x10),
            Button::East => (Digital2, 0x20),
            Button::South => (Digital2, 0x40),
            Button::West => (Digital2, 0x80),
        }
    }
}

/// A stick's two axes as a DualShock 3 reports them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawStick")]
pub struct Stick {
    pub x: u8,
    pub y: u8,
}

impl Stick {
    /// Where a stick rests, mid-range on both axes.
    pub const CENTRED: Stick = Stick { x: 128, y: 128 };
}

impl Default for Stick {
    fn default() -> Self {
        Self::CENTRED
    }
}

/// A stick as written, wide enough that an axis past 0-255 is refused by value
/// and not as a type error.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStick {
    x: i64,
    y: i64,
}

impl TryFrom<RawStick> for Stick {
    type Error = String;

    fn try_from(raw: RawStick) -> Result<Self, String> {
        let axis =
            |value: i64| u8::try_from(value).map_err(|_| format!("axis {value} is outside 0-255"));
        Ok(Stick {
            x: axis(raw.x)?,
            y: axis(raw.y)?,
        })
    }
}

/// What one pad holds: the buttons down (each at full pressure) and both
/// sticks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PadState {
    pub buttons: BTreeSet<Button>,
    pub left: Stick,
    pub right: Stick,
}

impl PadState {
    /// Each button down sets its bit in one of the two words; the sticks pass
    /// through.
    pub fn ds3(&self) -> Ds3Pad {
        let mut pad = Ds3Pad {
            left: self.left,
            right: self.right,
            ..Ds3Pad::REST
        };
        for button in &self.buttons {
            match button.ds3_bit() {
                (Word::Digital1, bit) => pad.digital1 |= bit,
                (Word::Digital2, bit) => pad.digital2 |= bit,
            }
        }
        pad
    }
}

/// A pad as a DualShock 3 reports it, and as `PAD` and `PAD_STATE` carry it: the
/// two words of `CELL_PAD_CTRL_*` bits and the two sticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ds3Pad {
    pub digital1: u8,
    pub digital2: u8,
    pub left: Stick,
    pub right: Stick,
}

impl Ds3Pad {
    /// What an untouched pad reports.
    pub const REST: Ds3Pad = Ds3Pad {
        digital1: 0,
        digital2: 0,
        left: Stick::CENTRED,
        right: Stick::CENTRED,
    };
}

/// From a frame offset on, these ports hold these states.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub at: u64,
    pub pads: Pads,
}

/// A step's ports and their states: ports 0 and 1 only, each at most once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pads(pub BTreeMap<u8, PadState>);

impl<'de> Deserialize<'de> for Pads {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PadsVisitor;

        impl<'de> Visitor<'de> for PadsVisitor {
            type Value = Pads;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a map from port (0 or 1) to a pad state")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Pads, A::Error> {
                let mut pads = BTreeMap::new();
                // Both checks come before the value is read, while the parser is
                // still on the port's line.
                while let Some(port) = map.next_key::<i64>()? {
                    let port = u8::try_from(port)
                        .ok()
                        .filter(|p| usize::from(*p) < PORTS)
                        .ok_or_else(|| {
                            de::Error::custom(format!("port {port} is outside 0-{}", PORTS - 1))
                        })?;
                    if pads.contains_key(&port) {
                        return Err(de::Error::custom(format!(
                            "port {port} is named twice in one step"
                        )));
                    }
                    pads.insert(port, map.next_value::<PadState>()?);
                }
                Ok(Pads(pads))
            }
        }

        deserializer.deserialize_map(PadsVisitor)
    }
}

/// One step, checked against those before it. A seed, so a refusal is raised
/// before the parser moves past the step: it carries the step's own line.
struct NextStep<'a>(&'a mut BTreeSet<(u8, u64)>);

impl<'de> DeserializeSeed<'de> for NextStep<'_> {
    type Value = Step;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Step, D::Error> {
        let step = Step::deserialize(deserializer)?;
        if step.pads.0.is_empty() {
            return Err(de::Error::custom(format!(
                "the step at offset {} names no port",
                step.at
            )));
        }
        for &port in step.pads.0.keys() {
            if !self.0.insert((port, step.at)) {
                return Err(de::Error::custom(format!(
                    "port {port} has two steps at offset {}",
                    step.at
                )));
            }
        }
        Ok(step)
    }
}

fn steps<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Step>, D::Error> {
    struct StepsVisitor;

    impl<'de> Visitor<'de> for StepsVisitor {
        type Value = Vec<Step>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a list of steps")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<Step>, A::Error> {
            let mut seen = BTreeSet::new();
            let mut steps = Vec::new();
            while let Some(step) = seq.next_element_seed(NextStep(&mut seen))? {
                steps.push(step);
            }
            Ok(steps)
        }
    }

    deserializer.deserialize_seq(StepsVisitor)
}

/// Why a script didn't load, with the line it's on (from 1). A comma or bracket
/// left out at the end of a line is only missed at the next token, so that one
/// carries the next token's line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("line {line}: {what}")]
pub struct ScriptError {
    pub line: usize,
    pub what: String,
}

/// An offset that puts a frame past what the emulator reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("offset {at} from frame {base} is past the last frame, {MAX_FLIP}")]
pub struct OffsetOverflow {
    pub at: u64,
    pub base: u64,
}

/// A whole script. Steps may come in any order; a port may be named at most once
/// an offset, and a step names at least one port.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputScript {
    #[serde(deserialize_with = "steps")]
    steps: Vec<Step>,
}

impl InputScript {
    pub fn from_ron(text: &str) -> Result<Self, ScriptError> {
        ron::from_str(text).map_err(|e| ScriptError {
            line: e.span.end.line,
            what: e.code.to_string(),
        })
    }

    /// The last offset any step names, 0 for a script with none.
    pub fn last_offset(&self) -> u64 {
        self.steps.iter().map(|s| s.at).max().unwrap_or(0)
    }

    /// The ports whose last step leaves a button down or a stick off centre.
    pub fn ports_held_at_end(&self) -> Vec<u8> {
        (0u8..)
            .take(PORTS)
            .filter(|port| {
                self.steps
                    .iter()
                    .filter_map(|s| Some((s.at, s.pads.0.get(port)?)))
                    .max_by_key(|(at, _)| *at)
                    .is_some_and(|(_, pad)| pad.ds3() != Ds3Pad::REST)
            })
            .collect()
    }

    /// The `PAD` verbs that load this script with its offset 0 at frame `base`:
    /// port 0's entries in offset order, then port 1's. All or none: one offset
    /// out of range refuses the script.
    pub fn verbs(&self, base: u64) -> Result<Vec<Verb>, OffsetOverflow> {
        let mut verbs = Vec::new();
        for port in (0u8..).take(PORTS) {
            let mut entries: Vec<(u64, &PadState)> = self
                .steps
                .iter()
                .filter_map(|s| Some((s.at, s.pads.0.get(&port)?)))
                .collect();
            entries.sort_by_key(|(at, _)| *at);
            for (at, pad) in entries {
                let flip = base
                    .checked_add(at)
                    .filter(|f| *f <= MAX_FLIP)
                    .ok_or(OffsetOverflow { at, base })?;
                verbs.push(Verb::Pad {
                    port,
                    flip,
                    pad: pad.ds3(),
                });
            }
        }
        Ok(verbs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A made-up sequence: it walks no menu of anything.
    const SCRIPT: &str = r#"// comments and blank lines are fine
(
    steps: [
        (at: 30, pads: {1: (buttons: [South, Start], left: (x: 0, y: 255))}),

        (at: 0, pads: {0: (left: (x: 11, y: 22), right: (x: 33, y: 44)), 1: ()}),
        (at: 4, pads: {0: (buttons: [West, DPadLeft, RightTrigger2], right: (x: 7, y: 200))}),
        (at: 34, pads: {1: ()}),
    ],
)
"#;

    fn lines(script: &str, base: u64) -> Vec<String> {
        InputScript::from_ron(script)
            .unwrap()
            .verbs(base)
            .unwrap()
            .into_iter()
            .map(Verb::encode)
            .collect()
    }

    #[test]
    fn a_script_becomes_the_exact_pad_lines() {
        assert_eq!(
            lines(SCRIPT, 1_000),
            [
                "PAD 0 1000 00 00 11 22 33 44\n",
                "PAD 0 1004 80 82 128 128 7 200\n",
                "PAD 1 1000 00 00 128 128 128 128\n",
                "PAD 1 1030 08 40 0 255 128 128\n",
                "PAD 1 1034 00 00 128 128 128 128\n",
            ]
        );
    }

    #[test]
    fn an_offset_past_the_last_frame_refuses_the_script() {
        let script = |at: u64| {
            InputScript::from_ron(&format!(
                "(steps: [(at: 0, pads: {{0: ()}}), (at: {at}, pads: {{1: ()}})])"
            ))
            .unwrap()
        };
        assert_eq!(
            script(u64::MAX).verbs(2),
            Err(OffsetOverflow {
                at: u64::MAX,
                base: 2
            })
        );
        assert_eq!(
            script(MAX_FLIP).verbs(1),
            Err(OffsetOverflow {
                at: MAX_FLIP,
                base: 1
            })
        );
        assert_eq!(script(MAX_FLIP - 1).verbs(1).unwrap().len(), 2);
    }

    /// The script with `bad` as its third line, between two good steps.
    fn refusal_of(bad: &str) -> ScriptError {
        let text = format!(
            "(steps: [\n  (at: 0, pads: {{0: ()}}),\n  {bad},\n\n  // after\n  (at: 9, pads: {{0: ()}}),\n])"
        );
        InputScript::from_ron(&text).expect_err(bad)
    }

    #[test]
    fn a_malformed_line_is_refused_with_its_number() {
        for (bad, says) in [
            (
                "(at: 1, pads: {0: (left: (x: 256, y: 0))})",
                "axis 256 is outside 0-255",
            ),
            (
                "(at: 1, pads: {0: (right: (x: 0, y: -1))})",
                "axis -1 is outside 0-255",
            ),
            ("(at: 1, pads: {2: ()})", "port 2 is outside 0-1"),
            ("(at: 1, pads: {-1: ()})", "port -1 is outside 0-1"),
            (
                "(at: 1, pads: {0: (), 0: ()})",
                "port 0 is named twice in one step",
            ),
            ("(at: 0, pads: {0: ()})", "port 0 has two steps at offset 0"),
            ("(at: 1, pads: {})", "the step at offset 1 names no port"),
            // Not positions: a pad's printed name, and the button left to the host.
            ("(at: 1, pads: {0: (buttons: [Cross])})", "Cross"),
            ("(at: 1, pads: {0: (buttons: [PS])})", "PS"),
            ("(at: 1, pads: {0: (left: (x: 1, y: 2, z: 3))})", "z"),
            ("(at: -1, pads: {0: ()})", ""),
            ("(at: 99999999999999999999, pads: {0: ()})", ""),
            ("(at: 1, pads: {0: ()} junk", ""),
        ] {
            let error = refusal_of(bad);
            assert_eq!(error.line, 3, "{bad}: {error}");
            assert!(error.what.contains(says), "{bad}: {error}");
            assert!(error.to_string().starts_with("line 3: "), "{error}");
        }
    }

    #[test]
    fn a_refusal_on_the_last_step_keeps_its_line() {
        let error = InputScript::from_ron(
            "(steps: [\n (at: 0, pads: {0: ()}),\n (at: 0, pads: {0: ()})\n])",
        )
        .unwrap_err();
        assert_eq!(error.line, 3, "{error}");
    }

    #[test]
    fn a_step_over_several_lines_is_refused_on_the_line_at_fault() {
        let error = InputScript::from_ron(
            "(steps: [\n (at: 1, pads: {\n  0: (left: (x: 300, y: 0)),\n  1: (),\n }),\n])",
        )
        .unwrap_err();
        assert_eq!(error.line, 3, "{error}");
    }

    #[test]
    fn a_comma_left_out_is_refused_at_the_next_token() {
        let error = InputScript::from_ron(
            "(steps: [\n (at: 0, pads: {0: ()})\n (at: 1, pads: {0: ()}),\n])",
        )
        .unwrap_err();
        assert_eq!(error.line, 3, "{error}");
    }

    #[test]
    fn every_position_has_its_own_bit() {
        let mut words = [0u8; 2];
        for button in Button::ALL {
            let (word, bit) = button.ds3_bit();
            assert_eq!(bit.count_ones(), 1, "{button:?}");
            let into = &mut words[usize::from(word == Word::Digital2)];
            assert_eq!(*into & bit, 0, "{button:?} shares a bit");
            *into |= bit;
        }
        assert_eq!(words, [0xff, 0xff], "16 positions fill both words");
        // Each word from its lowest bit up, as RPCS3's `pad_types.h` lists
        // CELL_PAD_CTRL_*: SELECT L3 R3 START UP RIGHT DOWN LEFT, then L2 R2 L1
        // R1 TRIANGLE CIRCLE CROSS SQUARE.
        use Button::*;
        let digital1 = [
            Select, LeftThumb, RightThumb, Start, DPadUp, DPadRight, DPadDown, DPadLeft,
        ];
        let digital2 = [
            LeftTrigger2,
            RightTrigger2,
            LeftTrigger,
            RightTrigger,
            North,
            East,
            South,
            West,
        ];
        for (word, buttons) in [(Word::Digital1, digital1), (Word::Digital2, digital2)] {
            for (i, button) in buttons.into_iter().enumerate() {
                assert_eq!(button.ds3_bit(), (word, 1 << i), "{button:?}");
            }
        }
    }
}
