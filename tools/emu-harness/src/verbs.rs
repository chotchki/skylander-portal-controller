//! The codec for H1's five verbs, which `rpcs3-patches/harness/0001` adds to
//! P1's line protocol. Pure: every line shape unit-tests without a socket.
//!
//! ```text
//! ->  PAUSE_AT <flip>  <-  OK | ERR bad_flip | ERR no_renderer | ERR past
//! ->  RESUME           <-  OK | ERR not_paused
//! ->  RSXCAP           <-  OK | ERR busy | ERR no_renderer
//! ->  SCREENSHOT       <-  OK flip=<n> | ERR busy | ERR no_renderer | ERR timeout
//! ->  SAVESTATE        <-  OK | ERR not_running
//! (any of them, without SKYLANDER_HARNESS=1)  <-  ERR unknown_cmd
//! ```
//!
//! `<flip>` is the counter `STATE` and the heartbeat report as `frames=`.

use std::fmt;

/// One harness request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    /// Pause when the flip counter reaches this flip. The emulator refuses 0 and
    /// anything past 19 digits; a target the counter jumps over is dropped and
    /// logged there, and the emulator keeps running.
    PauseAt(u64),
    /// Resume a paused emulator.
    Resume,
    /// Arm an RSX capture; the emulator writes it at a later frame end and pauses.
    RsxCap,
    /// Write a PNG of the frame the counter names into the emulator's
    /// `screenshots/` folder.
    Screenshot,
    /// Ask for a savestate. `OK` means asked for, not landed; the caller sends
    /// P5's `RECONNECT` once the emulator has booted the state again.
    SaveState,
}

impl Verb {
    /// The wire word.
    pub fn name(self) -> &'static str {
        match self {
            Verb::PauseAt(_) => "PAUSE_AT",
            Verb::Resume => "RESUME",
            Verb::RsxCap => "RSXCAP",
            Verb::Screenshot => "SCREENSHOT",
            Verb::SaveState => "SAVESTATE",
        }
    }

    /// The newline-terminated request line.
    pub fn encode(self) -> String {
        match self {
            Verb::PauseAt(flip) => format!("{} {flip}\n", self.name()),
            _ => format!("{}\n", self.name()),
        }
    }

    /// The refusals this verb can get besides `unknown_cmd`, which every verb
    /// gets with the gate off.
    pub fn refusals(self) -> &'static [Refusal] {
        match self {
            Verb::PauseAt(_) => &[Refusal::BadFlip, Refusal::NoRenderer, Refusal::Past],
            Verb::Resume => &[Refusal::NotPaused],
            Verb::RsxCap => &[Refusal::Busy, Refusal::NoRenderer],
            Verb::Screenshot => &[Refusal::Busy, Refusal::NoRenderer, Refusal::Timeout],
            Verb::SaveState => &[Refusal::NotRunning],
        }
    }
}

/// The `<reason>` of an `ERR <reason>` reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The gate is off, or the emulator doesn't have the series.
    UnknownCmd,
    /// Not a decimal flip number above 0.
    BadFlip,
    /// RSX isn't up (not yet, or not mid-savestate).
    NoRenderer,
    /// The counter is at or beyond that flip already.
    Past,
    /// `RESUME` while not paused.
    NotPaused,
    /// A capture or screenshot request is already pending.
    Busy,
    /// No present took the screenshot request within 5 s; it was withdrawn.
    Timeout,
    /// `SAVESTATE` while neither running nor paused.
    NotRunning,
}

impl Refusal {
    /// The reason as it is on the wire.
    pub fn wire(self) -> &'static str {
        match self {
            Refusal::UnknownCmd => "unknown_cmd",
            Refusal::BadFlip => "bad_flip",
            Refusal::NoRenderer => "no_renderer",
            Refusal::Past => "past",
            Refusal::NotPaused => "not_paused",
            Refusal::Busy => "busy",
            Refusal::Timeout => "timeout",
            Refusal::NotRunning => "not_running",
        }
    }
}

/// A verb's good answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    /// A bare `OK`.
    Done,
    /// `SCREENSHOT`'s `OK flip=<n>`: the flip the shot is of (exact at a pause).
    Shot { flip: u64 },
}

/// Why a reply isn't a [`Reply`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyError {
    /// A refusal this verb can get.
    Refused { verb: Verb, refusal: Refusal },
    /// A line the patch never sends for this verb.
    Unexpected { verb: Verb, line: String },
}

impl ReplyError {
    pub fn refusal(&self) -> Option<Refusal> {
        match self {
            ReplyError::Refused { refusal, .. } => Some(*refusal),
            ReplyError::Unexpected { .. } => None,
        }
    }
}

impl fmt::Display for ReplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReplyError::Refused { verb, refusal } => {
                write!(f, "emulator refused {}: {}", verb.name(), refusal.wire())?;
                if *refusal == Refusal::UnknownCmd {
                    write!(
                        f,
                        " (SKYLANDER_HARNESS=1 unset, or no harness series in the build)"
                    )?;
                }
                Ok(())
            }
            ReplyError::Unexpected { verb, line } => {
                write!(f, "unexpected reply to {}: {line:?}", verb.name())
            }
        }
    }
}

impl std::error::Error for ReplyError {}

/// One reply line (no newline) to `verb`.
pub fn parse_reply(verb: Verb, line: &str) -> Result<Reply, ReplyError> {
    let unexpected = || ReplyError::Unexpected {
        verb,
        line: line.to_owned(),
    };
    if let Some(reason) = line.strip_prefix("ERR ") {
        let refusal = std::iter::once(&Refusal::UnknownCmd)
            .chain(verb.refusals())
            .copied()
            .find(|r| r.wire() == reason)
            .ok_or_else(unexpected)?;
        return Err(ReplyError::Refused { verb, refusal });
    }
    match verb {
        Verb::Screenshot => line
            .strip_prefix("OK flip=")
            .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|n| n.parse().ok())
            .map(|flip| Reply::Shot { flip })
            .ok_or_else(unexpected),
        _ if line == "OK" => Ok(Reply::Done),
        _ => Err(unexpected()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERBS: [Verb; 5] = [
        Verb::PauseAt(12),
        Verb::Resume,
        Verb::RsxCap,
        Verb::Screenshot,
        Verb::SaveState,
    ];

    // Spelled out here and not taken from `Refusal`, so the two can disagree.
    const WIRE: [(&str, Refusal); 8] = [
        ("unknown_cmd", Refusal::UnknownCmd),
        ("bad_flip", Refusal::BadFlip),
        ("no_renderer", Refusal::NoRenderer),
        ("past", Refusal::Past),
        ("not_paused", Refusal::NotPaused),
        ("busy", Refusal::Busy),
        ("timeout", Refusal::Timeout),
        ("not_running", Refusal::NotRunning),
    ];

    #[test]
    fn each_verb_encodes_as_the_patch_reads_it() {
        let lines: Vec<String> = VERBS.iter().map(|v| v.encode()).collect();
        assert_eq!(
            lines,
            [
                "PAUSE_AT 12\n",
                "RESUME\n",
                "RSXCAP\n",
                "SCREENSHOT\n",
                "SAVESTATE\n"
            ]
        );
    }

    #[test]
    fn each_good_answer_parses() {
        for verb in VERBS {
            if verb != Verb::Screenshot {
                assert_eq!(parse_reply(verb, "OK"), Ok(Reply::Done), "{verb:?}");
            }
        }
        assert_eq!(
            parse_reply(Verb::Screenshot, "OK flip=4031"),
            Ok(Reply::Shot { flip: 4031 })
        );
    }

    #[test]
    fn a_refusal_maps_for_the_verbs_that_get_it_and_no_other() {
        let table: [(Verb, &[&str]); 5] = [
            (Verb::PauseAt(12), &["bad_flip", "no_renderer", "past"]),
            (Verb::Resume, &["not_paused"]),
            (Verb::RsxCap, &["busy", "no_renderer"]),
            (Verb::Screenshot, &["busy", "no_renderer", "timeout"]),
            (Verb::SaveState, &["not_running"]),
        ];
        for (verb, theirs) in table {
            for (word, refusal) in WIRE {
                let got = parse_reply(verb, &format!("ERR {word}"));
                if word == "unknown_cmd" || theirs.contains(&word) {
                    assert_eq!(
                        got,
                        Err(ReplyError::Refused { verb, refusal }),
                        "{verb:?} {word}"
                    );
                } else {
                    assert!(
                        matches!(got, Err(ReplyError::Unexpected { .. })),
                        "{verb:?} {word}: {got:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_reply_off_the_table_is_unexpected() {
        for (verb, line) in [
            (Verb::Resume, "OK flip=3"),
            (Verb::Resume, "OKAY"),
            (Verb::Resume, "PONG"),
            (Verb::Resume, ""),
            (Verb::Resume, "ERR"),
            (Verb::Screenshot, "OK"),
            (Verb::Screenshot, "OK flip="),
            (Verb::Screenshot, "OK flip=+3"),
            (Verb::Screenshot, "OK flip=3 extra"),
            (Verb::Screenshot, "OK flip=99999999999999999999"),
        ] {
            assert_eq!(
                parse_reply(verb, line),
                Err(ReplyError::Unexpected {
                    verb,
                    line: line.to_owned()
                }),
                "{verb:?} {line:?}"
            );
        }
    }
}
