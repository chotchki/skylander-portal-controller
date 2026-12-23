//! The codec for the harness verbs, which `rpcs3-patches/harness/` (H1, H2)
//! adds to P1's line protocol. Pure: every line shape unit-tests without a socket.
//!
//! ```text
//! ->  PAUSE_AT <flip>  <-  OK | ERR bad_flip | ERR no_renderer | ERR past
//! ->  RESUME           <-  OK | ERR not_paused
//! ->  RSXCAP           <-  OK | ERR busy | ERR no_renderer
//! ->  SCREENSHOT       <-  OK flip=<n> | ERR busy | ERR no_renderer | ERR timeout
//! ->  SAVESTATE        <-  OK | ERR not_running
//! ->  PAD <port> <flip> <d1> <d2> <lx> <ly> <rx> <ry>
//!                      <-  OK | ERR bad_args | ERR bad_port | ERR bad_flip | ERR bad_button
//!                          | ERR bad_axis | ERR no_renderer | ERR past | ERR full
//! ->  PAD_CLEAR        <-  OK | ERR bad_args
//! ->  PAD_STATE <port> [<flip>]
//!                      <-  OK flip=<n> reads=<k> differ=<m> d1=<hh> d2=<hh> lx=<n> ly=<n> rx=<n> ry=<n>
//!                          | ERR bad_args | ERR bad_port | ERR bad_flip | ERR no_read
//! (any of them, without SKYLANDER_HARNESS=1)  <-  ERR unknown_cmd
//! ```
//!
//! `<flip>` is the counter `STATE` and the heartbeat report as `frames=`. A
//! pad's words are `CELL_PAD_CTRL_*` bits in two hex digits and its axes
//! decimal bytes ([`Ds3Pad`]).

use std::fmt;

use crate::pad::{Ds3Pad, Stick};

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
    /// From `flip` on, `port` (0 or 1) reads `pad`, held until that port's next
    /// entry. `flip` has to be ahead of the counter, so load at a pause.
    Pad { port: u8, flip: u64, pad: Ds3Pad },
    /// Drop both ports' schedules.
    PadClear,
    /// What the guest read on `port`: its last read, or `flip`'s first.
    PadState { port: u8, flip: Option<u64> },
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
            Verb::Pad { .. } => "PAD",
            Verb::PadClear => "PAD_CLEAR",
            Verb::PadState { .. } => "PAD_STATE",
        }
    }

    /// The newline-terminated request line.
    pub fn encode(self) -> String {
        match self {
            Verb::PauseAt(flip) => format!("{} {flip}\n", self.name()),
            Verb::Pad { port, flip, pad } => format!(
                "{} {port} {flip} {:02x} {:02x} {} {} {} {}\n",
                self.name(),
                pad.digital1,
                pad.digital2,
                pad.left.x,
                pad.left.y,
                pad.right.x,
                pad.right.y
            ),
            Verb::PadState { port, flip: None } => format!("{} {port}\n", self.name()),
            Verb::PadState {
                port,
                flip: Some(flip),
            } => format!("{} {port} {flip}\n", self.name()),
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
            Verb::Pad { .. } => &[
                Refusal::BadArgs,
                Refusal::BadPort,
                Refusal::BadFlip,
                Refusal::BadButton,
                Refusal::BadAxis,
                Refusal::NoRenderer,
                Refusal::Past,
                Refusal::Full,
            ],
            Verb::PadClear => &[Refusal::BadArgs],
            Verb::PadState { .. } => &[
                Refusal::BadArgs,
                Refusal::BadPort,
                Refusal::BadFlip,
                Refusal::NoRead,
            ],
        }
    }
}

/// The `<reason>` of an `ERR <reason>` reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The gate is off, or the emulator doesn't have the series.
    UnknownCmd,
    /// Not a decimal flip number of at most 19 digits (above 0, for
    /// `PAUSE_AT` and `PAD`).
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
    /// The wrong number of fields.
    BadArgs,
    /// A port other than 0 or 1.
    BadPort,
    /// A button word that isn't hex up to `ff`.
    BadButton,
    /// A stick axis that isn't 0-255.
    BadAxis,
    /// The port's schedule holds 65,536 entries.
    Full,
    /// The guest made no read in that flip, or it's older than the 4,096 kept.
    NoRead,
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
            Refusal::BadArgs => "bad_args",
            Refusal::BadPort => "bad_port",
            Refusal::BadButton => "bad_button",
            Refusal::BadAxis => "bad_axis",
            Refusal::Full => "full",
            Refusal::NoRead => "no_read",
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
    /// `PAD_STATE`'s answer.
    PadRead(PadRead),
}

/// What the guest read on a port, recorded where the game's own call reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadRead {
    pub flip: u64,
    /// The guest's reads of the port in that flip.
    pub reads: u32,
    /// How many of them weren't the first one's state.
    pub differ: u32,
    /// The last read's state for `PAD_STATE <port>`, the flip's first read's
    /// for `PAD_STATE <port> <flip>`. The host's PS button isn't in it.
    pub pad: Ds3Pad,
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
        Verb::PadState { .. } => parse_pad_read(line)
            .map(Reply::PadRead)
            .ok_or_else(unexpected),
        _ if line == "OK" => Ok(Reply::Done),
        _ => Err(unexpected()),
    }
}

/// `PAD_STATE`'s `OK` line, field for field as the patch prints it.
fn parse_pad_read(line: &str) -> Option<PadRead> {
    fn decimal<T: std::str::FromStr>(s: &str) -> Option<T> {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse().ok())
            .flatten()
    }
    fn hex_byte(s: &str) -> Option<u8> {
        (s.len() == 2 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
            .then(|| u8::from_str_radix(s, 16).ok())
            .flatten()
    }
    let mut words = line.strip_prefix("OK ")?.split(' ');
    let mut field = |key: &str| words.next()?.strip_prefix(key)?.strip_prefix('=');
    let read = PadRead {
        flip: decimal(field("flip")?)?,
        reads: decimal(field("reads")?)?,
        differ: decimal(field("differ")?)?,
        pad: Ds3Pad {
            digital1: hex_byte(field("d1")?)?,
            digital2: hex_byte(field("d2")?)?,
            left: Stick {
                x: decimal(field("lx")?)?,
                y: decimal(field("ly")?)?,
            },
            right: Stick {
                x: decimal(field("rx")?)?,
                y: decimal(field("ry")?)?,
            },
        },
    };
    words.next().is_none().then_some(read)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every byte of the pad differs, so a swapped field shows.
    const PAD: Ds3Pad = Ds3Pad {
        digital1: 0x0a,
        digital2: 0xf1,
        left: Stick { x: 1, y: 2 },
        right: Stick { x: 3, y: 255 },
    };

    const VERBS: [Verb; 9] = [
        Verb::PauseAt(12),
        Verb::Resume,
        Verb::RsxCap,
        Verb::Screenshot,
        Verb::SaveState,
        Verb::Pad {
            port: 1,
            flip: 40,
            pad: PAD,
        },
        Verb::PadClear,
        Verb::PadState {
            port: 0,
            flip: None,
        },
        Verb::PadState {
            port: 1,
            flip: Some(40),
        },
    ];

    // Spelled out here and not taken from `Refusal`, so the two can disagree.
    const WIRE: [(&str, Refusal); 14] = [
        ("unknown_cmd", Refusal::UnknownCmd),
        ("bad_flip", Refusal::BadFlip),
        ("no_renderer", Refusal::NoRenderer),
        ("past", Refusal::Past),
        ("not_paused", Refusal::NotPaused),
        ("busy", Refusal::Busy),
        ("timeout", Refusal::Timeout),
        ("not_running", Refusal::NotRunning),
        ("bad_args", Refusal::BadArgs),
        ("bad_port", Refusal::BadPort),
        ("bad_button", Refusal::BadButton),
        ("bad_axis", Refusal::BadAxis),
        ("full", Refusal::Full),
        ("no_read", Refusal::NoRead),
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
                "SAVESTATE\n",
                "PAD 1 40 0a f1 1 2 3 255\n",
                "PAD_CLEAR\n",
                "PAD_STATE 0\n",
                "PAD_STATE 1 40\n",
            ]
        );
    }

    #[test]
    fn each_good_answer_parses() {
        for verb in VERBS {
            if !matches!(verb, Verb::Screenshot | Verb::PadState { .. }) {
                assert_eq!(parse_reply(verb, "OK"), Ok(Reply::Done), "{verb:?}");
            }
        }
        assert_eq!(
            parse_reply(Verb::Screenshot, "OK flip=4031"),
            Ok(Reply::Shot { flip: 4031 })
        );
        assert_eq!(
            parse_reply(
                VERBS[7],
                "OK flip=77 reads=3 differ=2 d1=0a d2=f1 lx=1 ly=2 rx=3 ry=255"
            ),
            Ok(Reply::PadRead(PadRead {
                flip: 77,
                reads: 3,
                differ: 2,
                pad: PAD,
            }))
        );
    }

    #[test]
    fn a_refusal_maps_for_the_verbs_that_get_it_and_no_other() {
        let pad: &[&str] = &[
            "bad_args",
            "bad_port",
            "bad_flip",
            "bad_button",
            "bad_axis",
            "no_renderer",
            "past",
            "full",
        ];
        let table: [(Verb, &[&str]); 8] = [
            (VERBS[5], pad),
            (Verb::PadClear, &["bad_args"]),
            (VERBS[8], &["bad_args", "bad_port", "bad_flip", "no_read"]),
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
            (VERBS[5], "OK flip=3"),
            (Verb::PadClear, "OK "),
            (VERBS[7], "OK"),
            // A field short, one over, out of order, past its range, hex that
            // isn't two lowercase digits.
            (
                VERBS[7],
                "OK flip=1 reads=1 differ=0 d1=00 d2=00 lx=1 ly=1 rx=1",
            ),
            (
                VERBS[7],
                "OK flip=1 reads=1 differ=0 d1=00 d2=00 lx=1 ly=1 rx=1 ry=1 z=1",
            ),
            (
                VERBS[7],
                "OK flip=1 reads=1 differ=0 d1=00 d2=00 ly=1 lx=1 rx=1 ry=1",
            ),
            (
                VERBS[7],
                "OK flip=1 reads=1 differ=0 d1=00 d2=00 lx=256 ly=1 rx=1 ry=1",
            ),
            (
                VERBS[7],
                "OK flip=1 reads=1 differ=0 d1=0 d2=00 lx=1 ly=1 rx=1 ry=1",
            ),
            (
                VERBS[7],
                "OK flip=1 reads=1 differ=0 d1=00 d2=0A lx=1 ly=1 rx=1 ry=1",
            ),
            // The PS bit, which the patch leaves out.
            (
                VERBS[7],
                "OK flip=1 reads=1 differ=0 d1=100 d2=00 lx=1 ly=1 rx=1 ry=1",
            ),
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
