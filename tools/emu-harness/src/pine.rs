//! A read-only client for PINE, the memory server RPCS3 runs when `ipc.yml`
//! turns it on (openspec AZ.7). From 2.0's `pine.rs`, cut to the protocol.
//!
//! The wire, as `3rdparty/pine/pine_server.h` reads and writes it at pin
//! `717274790b`, every integer little-endian:
//! - request: a u32 total size (its own 4 bytes included), then ops back to
//!   back, each an opcode byte and its arguments (a u32 address for a read);
//! - reply: a u32 total size, a status byte (0 OK, 0xFF failed), then each op's
//!   answer in order: a read's value at its width, a string as a u32 length
//!   (NUL included) and its bytes and NUL, a status as a u32.
//!
//! Values cross as numbers: RPCS3 reads the guest's big-endian word, so a read's
//! value is the guest bytes taken big-endian. A reply that would reach
//! [`MAX_REPLY`] bytes fails the whole batch, and one failed op (an unmapped
//! address) fails its batch with nothing answered. The server consumes 4 request
//! bytes after `MsgStatus`'s opcode, so the client pads it.
//!
//! The server's one thread serves one client with a blocking read and checks for
//! its abort only between messages, so anything that stops the emulator
//! (`SAVESTATE`'s reboot, a shutdown) waits on it for as long as an idle client
//! stays connected. This module is private: the one connection that outlives a
//! call belongs to [`Session`](crate::session::Session), which drops it before
//! either.
//!
//! PINE has no pause of its own, so a read of a running game isn't one moment in
//! time. [`Pine::read`] and [`Pine::scan`] ask PINE's own status before and
//! after, and refuse unless the emulator is paused both times.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};

/// The default slot's socket, `$TMPDIR/rpcs3.sock` on the Mac: what
/// [`template::ipc_yml`](crate::template::ipc_yml) leaves RPCS3 on.
pub(crate) const SOCKET_NAME: &str = "rpcs3.sock";

/// `MAX_IPC_SIZE`: the longest request the server reads, size field included.
const MAX_REQUEST: usize = 650_000;
/// `MAX_IPC_RETURN_SIZE`: a reply must stay strictly below it.
const MAX_REPLY: usize = 450_000;
const SIZE_FIELD: usize = 4;
const REPLY_HEAD: usize = SIZE_FIELD + 1;

const TIMEOUT: Duration = Duration::from_secs(10);

/// What a scan reads at once: 8,192 64-bit reads.
const CHUNK: u64 = 64 << 10;
/// RPCS3's page-table granularity: what a failed chunk is read again in.
const PAGE: u64 = 4 << 10;

/// PINE's socket, beside the P1 socket in the session's run dir.
pub(crate) fn socket_beside(p1_socket: &Path) -> PathBuf {
    p1_socket.with_file_name(SOCKET_NAME)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Width {
    W8,
    W64,
}

impl Width {
    fn bytes(self) -> usize {
        match self {
            Width::W8 => 1,
            Width::W64 => 8,
        }
    }
}

/// One PINE command. There is no write: the harness only reads memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Read {
        width: Width,
        addr: u32,
    },
    /// `RPCS3 <version and branch>`.
    Version,
    /// The running game's serial.
    TitleId,
    Status,
}

impl Op {
    fn opcode(self) -> u8 {
        match self {
            Op::Read {
                width: Width::W8, ..
            } => 0x00,
            Op::Read {
                width: Width::W64, ..
            } => 0x03,
            Op::Version => 0x08,
            Op::TitleId => 0x0C,
            Op::Status => 0x0F,
        }
    }

    fn request_len(self) -> usize {
        match self {
            Op::Read { .. } | Op::Status => 1 + 4,
            _ => 1,
        }
    }

    /// The answer's length, `None` for a string (its length comes first).
    fn reply_len(self) -> Option<usize> {
        match self {
            Op::Read { width, .. } => Some(width.bytes()),
            Op::Status => Some(4),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    Value(u64),
    Text(String),
    Status(EmuStatus),
}

/// What PINE says the emulator is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmuStatus {
    Running,
    Paused,
    /// Anything else, a stopped or booting emulator included.
    Shutdown,
    /// A code PINE doesn't define.
    Other(u32),
}

impl From<u32> for EmuStatus {
    fn from(code: u32) -> Self {
        match code {
            0 => EmuStatus::Running,
            1 => EmuStatus::Paused,
            2 => EmuStatus::Shutdown,
            n => EmuStatus::Other(n),
        }
    }
}

/// Why a batch didn't come back with its answers.
#[derive(Debug)]
pub(crate) enum PineError {
    /// Status 0xFF: an op hit an unmapped address, or the reply ran past the
    /// cap. The connection is still good.
    Failed,
    /// Anything else, after which the stream may be out of step.
    Broken(anyhow::Error),
}

impl std::fmt::Display for PineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PineError::Failed => f.write_str("PINE failed the batch (an unmapped address)"),
            PineError::Broken(e) => write!(f, "{e:#}"),
        }
    }
}

impl std::error::Error for PineError {}

fn encode(ops: &[Op]) -> Result<Vec<u8>> {
    let len = SIZE_FIELD + ops.iter().map(|op| op.request_len()).sum::<usize>();
    let reply = REPLY_HEAD + ops.iter().filter_map(|op| op.reply_len()).sum::<usize>();
    if len > MAX_REQUEST || reply >= MAX_REPLY {
        bail!("{len} request and {reply} reply bytes are over PINE's caps");
    }
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(&(len as u32).to_le_bytes());
    for &op in ops {
        out.push(op.opcode());
        match op {
            Op::Read { addr, .. } => out.extend_from_slice(&addr.to_le_bytes()),
            Op::Status => out.extend_from_slice(&[0; 4]),
            _ => {}
        }
    }
    Ok(out)
}

/// The answers in `reply` (size field included) to `ops`.
fn decode(ops: &[Op], reply: &[u8]) -> Result<Vec<Answer>, PineError> {
    let broken = |why: String| PineError::Broken(anyhow!("PINE reply {why}"));
    if reply.len() < REPLY_HEAD {
        return Err(broken(format!("is only {} bytes", reply.len())));
    }
    let field = u32::from_le_bytes([reply[0], reply[1], reply[2], reply[3]]) as usize;
    if field != reply.len() {
        return Err(broken(format!(
            "says {field} bytes but {} came",
            reply.len()
        )));
    }
    match reply[4] {
        0x00 => {}
        0xFF => return Err(PineError::Failed),
        other => return Err(broken(format!("has status {other}, neither OK nor FAIL"))),
    }
    let mut at = REPLY_HEAD;
    let mut take = |n: usize| -> Result<&[u8], PineError> {
        let got = reply
            .get(at..at + n)
            .ok_or_else(|| broken(format!("is short of the {} bytes the ops need", at + n)))?;
        at += n;
        Ok(got)
    };
    let mut answers = Vec::with_capacity(ops.len());
    for &op in ops {
        answers.push(match op {
            Op::Read { width, .. } => {
                let mut word = [0u8; 8];
                word[..width.bytes()].copy_from_slice(take(width.bytes())?);
                Answer::Value(u64::from_le_bytes(word))
            }
            Op::Status => {
                let mut word = [0u8; 4];
                word.copy_from_slice(take(4)?);
                Answer::Status(u32::from_le_bytes(word).into())
            }
            Op::Version | Op::TitleId => {
                let mut word = [0u8; 4];
                word.copy_from_slice(take(4)?);
                let text = take(u32::from_le_bytes(word) as usize)?;
                let Some((&0, body)) = text.split_last() else {
                    return Err(broken("has a string with no closing NUL".into()));
                };
                Answer::Text(
                    String::from_utf8(body.to_vec())
                        .map_err(|e| broken(format!("has a string that isn't UTF-8: {e}")))?,
                )
            }
        });
    }
    if at != reply.len() {
        return Err(broken(format!(
            "has {} bytes past the last answer",
            reply.len() - at
        )));
    }
    Ok(answers)
}

/// The ops that read `len` guest bytes from `addr`: 64-bit reads over the
/// aligned middle, byte reads at the ragged ends.
fn read_ops(addr: u32, len: usize) -> Result<Vec<Op>> {
    let end = u64::from(addr) + len as u64;
    if end > 1 << 32 {
        bail!("they run past the 32-bit address space");
    }
    let mut ops = Vec::new();
    let mut at = u64::from(addr);
    while at < end {
        let width = if at.is_multiple_of(8) && end - at >= 8 {
            Width::W64
        } else {
            Width::W8
        };
        ops.push(Op::Read {
            width,
            addr: at as u32,
        });
        at += width.bytes() as u64;
    }
    Ok(ops)
}

/// The guest bytes `answers` to [`read_ops`] spell.
fn bytes_of(ops: &[Op], answers: &[Answer]) -> Vec<u8> {
    let mut out = Vec::new();
    for (op, answer) in ops.iter().zip(answers) {
        if let (Op::Read { width, .. }, Answer::Value(v)) = (op, answer) {
            out.extend_from_slice(&v.to_be_bytes()[8 - width.bytes()..]);
        }
    }
    out
}

/// A stretch of guest memory the caller names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub len: u32,
}

/// The hits of a [`scan`](Pine::scan), and what it could not search.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ScanResult {
    /// Where the pattern starts, ascending.
    pub hits: Vec<u32>,
    /// Pages (or the parts of them inside a span) that didn't read, so nothing
    /// in them was searched.
    pub unreadable: Vec<Span>,
    /// Totalled over every span, so a span named twice counts twice.
    pub bytes: u64,
}

/// One connection to the PINE server, which serves one client at a time.
#[derive(Debug)]
pub(crate) struct Pine {
    stream: UnixStream,
    /// An exchange broke off mid-message: the next reply's size field would be
    /// stale bytes.
    poisoned: bool,
}

impl Pine {
    pub(crate) fn connect(path: &Path) -> Result<Self> {
        let stream = UnixStream::connect(path)
            .with_context(|| format!("connect RPCS3's PINE socket {}", path.display()))?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        Ok(Self {
            stream,
            poisoned: false,
        })
    }

    pub(crate) fn is_poisoned(&self) -> bool {
        self.poisoned
    }

    /// `ops` as one message.
    fn batch(&mut self, ops: &[Op]) -> Result<Vec<Answer>, PineError> {
        if self.poisoned {
            return Err(PineError::Broken(anyhow!(
                "this PINE connection broke off mid-message; connect again"
            )));
        }
        let request = encode(ops).map_err(PineError::Broken)?;
        let reply = self.exchange(&request).map_err(|e| {
            self.poisoned = true;
            PineError::Broken(e)
        })?;
        let answers = decode(ops, &reply);
        if let Err(PineError::Broken(_)) = answers {
            self.poisoned = true;
        }
        answers
    }

    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>> {
        self.stream.write_all(request).context("send to PINE")?;
        let mut field = [0u8; SIZE_FIELD];
        self.stream
            .read_exact(&mut field)
            .context("read PINE's reply (it serves one client at a time)")?;
        let len = u32::from_le_bytes(field) as usize;
        if !(REPLY_HEAD..MAX_REPLY).contains(&len) {
            bail!("PINE reply says {len} bytes, which it can't be");
        }
        let mut reply = field.to_vec();
        reply.resize(len, 0);
        self.stream
            .read_exact(&mut reply[SIZE_FIELD..])
            .context("read the rest of PINE's reply")?;
        Ok(reply)
    }

    fn one(&mut self, op: Op) -> Result<Answer> {
        self.batch(&[op])?.pop().context("PINE answered nothing")
    }

    pub(crate) fn status(&mut self) -> Result<EmuStatus> {
        match self.one(Op::Status)? {
            Answer::Status(status) => Ok(status),
            other => bail!("PINE answered {other:?} to a status"),
        }
    }

    fn text(&mut self, op: Op) -> Result<String> {
        match self.one(op)? {
            Answer::Text(text) => Ok(text),
            other => bail!("PINE answered {other:?} to {op:?}"),
        }
    }

    pub(crate) fn version(&mut self) -> Result<String> {
        self.text(Op::Version)
    }

    pub(crate) fn title_id(&mut self) -> Result<String> {
        self.text(Op::TitleId)
    }

    fn require_paused(&mut self, when: &str) -> Result<()> {
        match self.status()? {
            EmuStatus::Paused => Ok(()),
            other => bail!(
                "PINE reports the emulator {other:?} {when}; memory is read only while it's \
                 paused, since a running game changes under the read"
            ),
        }
    }

    /// The bytes of `len` bytes of guest memory from `addr`, in as many messages
    /// as the reply cap needs.
    fn bytes(&mut self, addr: u32, len: usize) -> Result<Vec<u8>, PineError> {
        let ops = read_ops(addr, len).map_err(PineError::Broken)?;
        // A 64-bit read answers 8 bytes, the most any read does.
        let per_batch = (MAX_REPLY - 1 - REPLY_HEAD) / 8;
        let mut out = Vec::with_capacity(len);
        for batch in ops.chunks(per_batch) {
            out.extend(bytes_of(batch, &self.batch(batch)?));
        }
        Ok(out)
    }

    /// [`Self::bytes`], refused unless the emulator is paused before and after.
    pub(crate) fn read(&mut self, addr: u32, len: usize) -> Result<Vec<u8>> {
        self.require_paused("before the read")
            .and_then(|()| Ok(self.bytes(addr, len)?))
            .and_then(|bytes| {
                self.require_paused("after the read")?;
                Ok(bytes)
            })
            .with_context(|| format!("reading {len} bytes at {addr:#010x}"))
    }

    /// Every place in `spans` where `pattern` starts on a multiple of `align`
    /// (1 for any byte, 4 for a word). A span is read 64 KiB at a time, and a
    /// chunk that fails again page by page; what still fails is reported, not
    /// guessed at. A match may cross reads, but not an unreadable gap or a
    /// span's end. Refused unless the emulator is paused before and after.
    pub(crate) fn scan(
        &mut self,
        spans: &[Span],
        pattern: &[u8],
        align: u32,
    ) -> Result<ScanResult> {
        self.search_spans(spans, pattern, align)
            .with_context(|| format!("scanning {}", named(spans)))
    }

    fn search_spans(&mut self, spans: &[Span], pattern: &[u8], align: u32) -> Result<ScanResult> {
        if pattern.is_empty() || align == 0 {
            bail!("a scan takes a pattern of at least a byte and an alignment of at least 1");
        }
        self.require_paused("before the search")?;
        let mut found = ScanResult::default();
        for &span in spans {
            let asked = || named(&[span]);
            let end = u64::from(span.start) + u64::from(span.len);
            if end > 1 << 32 {
                return Err(anyhow!("{} runs past the 32-bit address space", asked()));
            }
            // The last `pattern - 1` bytes read, while they run on unbroken.
            let mut held = Vec::new();
            let mut at = u64::from(span.start);
            while at < end {
                let next = ((at / CHUNK + 1) * CHUNK).min(end);
                match self.bytes(at as u32, (next - at) as usize) {
                    Ok(bytes) => search(&mut held, at, &bytes, pattern, align, &mut found),
                    Err(PineError::Failed) => {
                        let mut page = at;
                        while page < next {
                            let stop = ((page / PAGE + 1) * PAGE).min(next);
                            match self.bytes(page as u32, (stop - page) as usize) {
                                Ok(bytes) => {
                                    search(&mut held, page, &bytes, pattern, align, &mut found)
                                }
                                Err(PineError::Failed) => {
                                    held.clear();
                                    found.unreadable.push(Span {
                                        start: page as u32,
                                        len: (stop - page) as u32,
                                    });
                                }
                                Err(e) => return Err(anyhow::Error::new(e)).with_context(asked),
                            }
                            page = stop;
                        }
                    }
                    Err(e) => return Err(anyhow::Error::new(e)).with_context(asked),
                }
                at = next;
            }
        }
        self.require_paused("after the search")?;
        found.hits.sort_unstable();
        found.hits.dedup();
        Ok(found)
    }
}

/// The spans as asked for: each one's length and address.
fn named(spans: &[Span]) -> String {
    let named: Vec<String> = spans
        .iter()
        .map(|s| format!("{} bytes at {:#010x}", s.len, s.start))
        .collect();
    named.join(", ")
}

/// Searches `bytes` (read from `at`) with what was `held` before them.
fn search(
    held: &mut Vec<u8>,
    at: u64,
    bytes: &[u8],
    pattern: &[u8],
    align: u32,
    found: &mut ScanResult,
) {
    let start = at - held.len() as u64;
    found.bytes += bytes.len() as u64;
    held.extend_from_slice(bytes);
    for (i, window) in held.windows(pattern.len()).enumerate() {
        let address = start + i as u64;
        if window == pattern && address.is_multiple_of(u64::from(align)) {
            found.hits.push(address as u32);
        }
    }
    let keep = (pattern.len() - 1).min(held.len());
    held.drain(..held.len() - keep);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(status: u8, body: &[u8]) -> Vec<u8> {
        let mut out = ((REPLY_HEAD + body.len()) as u32).to_le_bytes().to_vec();
        out.push(status);
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn requests_encode_as_rpcs3_reads_them() {
        let ops = [
            Op::Read {
                width: Width::W8,
                addr: 0x1001,
            },
            Op::Read {
                width: Width::W64,
                addr: 0x1008,
            },
            Op::Version,
            Op::Status,
            Op::TitleId,
        ];
        #[rustfmt::skip]
        let want: Vec<u8> = [
            &[21, 0, 0, 0][..],
            &[0x00, 0x01, 0x10, 0x00, 0x00],
            &[0x03, 0x08, 0x10, 0x00, 0x00],
            &[0x08],
            &[0x0F, 0, 0, 0, 0], // RPCS3 skips 4 bytes after MsgStatus
            &[0x0C],
        ]
        .concat();
        assert_eq!(encode(&ops).unwrap(), want);
        let too_many = vec![
            Op::Read {
                width: Width::W64,
                addr: 0
            };
            (MAX_REPLY - REPLY_HEAD) / 8 + 1
        ];
        assert!(encode(&too_many).is_err());
    }

    #[test]
    fn replies_decode_every_answer_shape_and_refuse_what_doesnt_fit() {
        let ops = [
            Op::Read {
                width: Width::W8,
                addr: 0,
            },
            Op::Read {
                width: Width::W64,
                addr: 8,
            },
            Op::Status,
            Op::TitleId,
        ];
        let body = [
            &[0x34][..],
            &0x0102_0304_0506_0708u64.to_le_bytes(),
            &1u32.to_le_bytes(),
            &10u32.to_le_bytes(),
            b"FAKE00000\0",
        ]
        .concat();
        assert_eq!(
            decode(&ops, &reply(0, &body)).unwrap(),
            [
                Answer::Value(0x34),
                Answer::Value(0x0102_0304_0506_0708),
                Answer::Status(EmuStatus::Paused),
                Answer::Text("FAKE00000".into()),
            ]
        );
        assert!(matches!(
            decode(&ops, &reply(0xFF, &[])),
            Err(PineError::Failed)
        ));
        let mut cut = reply(0, &body);
        cut.pop();
        for bad in [
            reply(1, &body),
            reply(0, &body[..body.len() - 1]),
            reply(0, &[body.clone(), vec![0]].concat()),
            cut,
            vec![5, 0],
        ] {
            assert!(
                matches!(decode(&ops, &bad), Err(PineError::Broken(_))),
                "{bad:?}"
            );
        }
        let text = reply(0, &[3, 0, 0, 0, b'a', b'b', b'c']);
        assert!(matches!(
            decode(&[Op::Version], &text),
            Err(PineError::Broken(_))
        ));
        for (code, want) in [
            (0, EmuStatus::Running),
            (1, EmuStatus::Paused),
            (2, EmuStatus::Shutdown),
            (7, EmuStatus::Other(7)),
        ] {
            assert_eq!(EmuStatus::from(code), want);
        }
    }

    #[test]
    fn byte_ranges_map_to_aligned_reads_and_back() {
        let ops = read_ops(0x1006, 13).unwrap();
        let widths: Vec<_> = ops
            .iter()
            .map(|op| match op {
                Op::Read { width, addr } => (*addr, width.bytes()),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(
            widths,
            [
                (0x1006, 1),
                (0x1007, 1),
                (0x1008, 8),
                (0x1010, 1),
                (0x1011, 1),
                (0x1012, 1)
            ]
        );
        let guest: Vec<u8> = (0..13).collect();
        let answers: Vec<Answer> = ops
            .iter()
            .map(|op| {
                let Op::Read { width, addr } = op else {
                    unreachable!()
                };
                let at = (*addr - 0x1006) as usize;
                let mut word = [0u8; 8];
                word[8 - width.bytes()..].copy_from_slice(&guest[at..at + width.bytes()]);
                Answer::Value(u64::from_be_bytes(word))
            })
            .collect();
        assert_eq!(bytes_of(&ops, &answers), guest);
        assert!(read_ops(u32::MAX - 7, 9).is_err());
        assert_eq!(read_ops(u32::MAX - 7, 8).unwrap().len(), 1);
    }

    #[test]
    fn the_harness_config_leaves_pine_on_the_slot_the_socket_name_is_for() {
        // RPCS3 adds `.<port>` to the name for any port but 28012.
        assert_eq!(
            crate::template::ipc_yml(),
            "IPC Server enabled: true\nIPC Port: 28012\n"
        );
        assert_eq!(
            socket_beside(Path::new("/run/p1.sock")),
            Path::new("/run/rpcs3.sock")
        );
    }
}
