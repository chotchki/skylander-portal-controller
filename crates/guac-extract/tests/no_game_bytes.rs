//! The game-magic guard (openspec AB, design decision 10; the HARD rule in
//! docs/native/guacamole-design.md, "No game bytes in the repo"): fails when any
//! file git would commit or push starts with a game magic, is a gzip or zstd
//! file whose inflated head does (RPCS3 writes RSX captures as `.rrc.gz` and
//! savestates as `.SAVESTAT.zst`, openspec AF design decision 11), is a
//! big-endian PPC64 ELF (a decrypted EBOOT), is bare MPEG Layer III frames
//! (the extract's sounds, AR.5) or is a story save's shape: whole big-endian
//! words under a trailer that is FNV-1a over them (a slot or header the
//! oracle's `save slot` writes, openspec AS.3500; it has no magic).
//!
//! It reads git, not the working tree: the index, because that's what the next
//! commit holds, plus every blob reachable from HEAD or a local branch that no
//! remote-tracking ref reaches yet, because that's what a push can send (a file
//! committed and then deleted still ships with its commit). A guest memory dump
//! has no magic at all; only keeping it outside the tree stops that one.
//!
//! The magic list and `classify` live in `guac_extract::magic`, shared with
//! the census (AB.5). Fixtures are built in code at test time in throwaway
//! repos, so nothing here trips the guard on this repo.

use std::collections::HashSet;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use guac_extract::magic::{EM_PPC64, GAME_MAGICS, classify};

const GZIP: &[u8] = &[0x1f, 0x8b];
const ZSTD: &[u8] = &[0x28, 0xb5, 0x2f, 0xfd];
/// How much of a blob, or of an inflated stream, the guard reads: every check
/// needs only the first bytes, and 64 KiB covers a gzip header's name and
/// comment. A staged multi-GB disc image costs this, not its size.
const HEAD: u64 = 64 * 1024;
/// A zstd block runs to 128 KiB compressed and libzstd emits a compressed one
/// only whole, so a zstd blob's head is read this far: the frame header plus
/// the first block, whatever the compressor did with it.
const ZSTD_HEAD: u64 = 256 * 1024;
/// A compressed stream inside a compressed stream inside another is as deep as
/// the guard looks.
const MAX_INFLATE_DEPTH: usize = 3;

/// FNV-1a, 32-bit: the story save's trailer (`oracle save slot`'s `fnv1a`).
fn fnv1a(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5u32, |h, &b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// Whether `file` (whole, under [`HEAD`]) is a story save's shape: at least
/// two whole words, the last FNV-1a over the rest, big-endian. A file of any
/// other kind lands there once in 2^32.
fn save_shaped(file: &[u8]) -> bool {
    if file.len() < 8 || !file.len().is_multiple_of(4) || file.len() as u64 >= HEAD {
        return false;
    }
    let (body, tail) = file.split_at(file.len() - 4);
    u32::from_be_bytes(tail.try_into().unwrap()) == fnv1a(body)
}

/// What a blob's head would leak, or `None` when it's clean.
fn offence(head: &[u8], depth: usize) -> Option<String> {
    if let Some(what) = classify(head) {
        return Some(what.to_string());
    }
    if save_shaped(head) {
        return Some("story save (FNV-1a trailer)".to_string());
    }
    if depth >= MAX_INFLATE_DEPTH {
        return None;
    }
    // A truncated or corrupt stream keeps whatever inflated before the error.
    let mut inflated = Vec::new();
    if head.starts_with(GZIP) {
        let _ = GzDecoder::new(head).take(HEAD).read_to_end(&mut inflated);
        return offence(&inflated, depth + 1).map(|what| format!("gzip of a {what}"));
    }
    if head.starts_with(ZSTD) {
        // libzstd's streaming decoder hands each block over as it decodes it;
        // ruzstd's holds back a whole window (2 MiB in RPCS3's states) first.
        if let Ok(decoder) = zstd::stream::read::Decoder::with_buffer(head) {
            let _ = decoder.take(HEAD).read_to_end(&mut inflated);
        }
        return offence(&inflated, depth + 1).map(|what| format!("zstd of a {what}"));
    }
    None
}

fn git(repo: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("the guard needs git on PATH");
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}",
        repo.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

/// `(object id, path)` for every regular file in the index, then for every blob
/// HEAD or a local branch reaches and no remote-tracking ref does, each object
/// once. Submodule gitlinks (mode 160000) and symlinks (120000) in the index
/// hold no file bytes.
fn blobs_to_check(repo: &Path) -> Vec<(String, String)> {
    let listing = git(repo, &["ls-files", "--stage", "-z"]);
    let mut blobs: Vec<(String, String)> = listing
        .split(|b| *b == 0)
        .filter(|record| !record.is_empty())
        .filter_map(|record| {
            // "<mode> <oid> <stage>\t<path>"
            let record = String::from_utf8_lossy(record);
            let (meta, path) = record.split_once('\t')?;
            let mut meta = meta.split(' ');
            let (mode, oid) = (meta.next()?, meta.next()?);
            (mode != "160000" && mode != "120000").then(|| (oid.to_string(), path.to_string()))
        })
        .collect();

    // HEAD covers a detached checkout (CI's); a repo with only `git add`
    // behind it has none, and naming it there would fail.
    let has_head = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--verify", "-q", "HEAD"])
        .output()
        .is_ok_and(|out| out.status.success());
    let mut rev_list = vec!["rev-list", "--objects", "--filter=object:type=blob"];
    if has_head {
        rev_list.push("HEAD");
    }
    rev_list.extend(["--branches", "--not", "--remotes"]);
    let history = git(repo, &rev_list);
    // "<oid> <path>" per blob; a commit's line is its bare oid.
    blobs.extend(
        String::from_utf8_lossy(&history)
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(oid, path)| (oid.to_string(), path.to_string())),
    );

    let mut seen = HashSet::new();
    blobs.retain(|(oid, _)| seen.insert(oid.clone()));
    blobs
}

/// Every blob to check that starts with a game magic, as `(path, what)`.
fn scan(repo: &Path) -> Vec<(String, String)> {
    let blobs = blobs_to_check(repo);
    let mut child = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the guard needs git on PATH");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut findings = Vec::new();
    // One object per round trip: git flushes after each when --buffer is off,
    // so neither pipe fills up and deadlocks.
    for (oid, path) in blobs {
        writeln!(stdin, "{oid}").unwrap();
        stdin.flush().unwrap();
        let mut header = String::new();
        stdout.read_line(&mut header).unwrap();
        // "<oid> <type> <size>", or "<oid> missing" (an intent-to-add entry)
        // with no body after it.
        let mut fields = header.split_whitespace().skip(1);
        let (Some(kind), Some(size)) = (fields.next(), fields.next()) else {
            continue;
        };
        let size: u64 = size.parse().unwrap();
        // Only the head decides; the rest is drained unread.
        let mut head = Vec::new();
        (&mut stdout)
            .take(size.min(HEAD))
            .read_to_end(&mut head)
            .unwrap();
        if head.starts_with(ZSTD) {
            (&mut stdout)
                .take(size.min(ZSTD_HEAD) - head.len() as u64)
                .read_to_end(&mut head)
                .unwrap();
        }
        let rest = size - head.len() as u64 + 1; // + the newline after each object
        assert_eq!(
            io::copy(&mut (&mut stdout).take(rest), &mut io::sink()).unwrap(),
            rest,
            "git cat-file cut {oid} short"
        );
        if kind != "blob" {
            continue;
        }
        if let Some(what) = offence(&head, 0) {
            findings.push((path, what));
        }
    }
    drop(stdin);
    assert!(child.wait().unwrap().success(), "git cat-file failed");
    findings
}

#[test]
fn the_index_and_unpushed_history_carry_no_game_bytes() {
    let top = git(
        Path::new(env!("CARGO_MANIFEST_DIR")),
        &["rev-parse", "--show-toplevel"],
    );
    let top = String::from_utf8(top).unwrap();
    let findings = scan(Path::new(top.trim()));
    assert!(
        findings.is_empty(),
        "game bytes would be committed or pushed (HARD rule, docs/native/guacamole-design.md): \
         `git rm --cached` each, and rewrite every unpushed commit that carried one before \
         pushing\n{}",
        findings
            .iter()
            .map(|(path, what)| format!("  {path}: {what}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

// The guard tested on throwaway repos.

/// A fresh repo with these files staged (`git add` is enough for ls-files).
fn repo_with(files: &[(&str, Vec<u8>)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    for (path, bytes) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    git(dir.path(), &["add", "-A"]);
    dir
}

/// Commits what's staged, whoever runs the test and whatever their git config.
fn commit(repo: &Path, message: &str) {
    git(
        repo,
        &[
            "-c",
            "user.name=guard",
            "-c",
            "user.email=guard@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "--no-verify",
            "--allow-empty",
            "-m",
            message,
        ],
    );
}

/// A magic followed by zeros, so git sees a binary file.
fn starting_with(magic: &[u8]) -> Vec<u8> {
    let mut bytes = magic.to_vec();
    bytes.resize(64, 0);
    bytes
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(bytes).unwrap();
    enc.finish().unwrap()
}

/// An ELF header: `class` 1 = 32-bit, 2 = 64-bit; `data` 1 = little-endian,
/// 2 = big-endian.
fn elf(class: u8, data: u8, machine: u16) -> Vec<u8> {
    let mut head = vec![0u8; 64];
    head[..4].copy_from_slice(b"\x7fELF");
    head[4] = class;
    head[5] = data;
    head[6] = 1;
    let machine = if data == 2 {
        machine.to_be_bytes()
    } else {
        machine.to_le_bytes()
    };
    head[18..20].copy_from_slice(&machine);
    head
}

fn paths(findings: &[(String, String)]) -> Vec<&str> {
    findings.iter().map(|(path, _)| path.as_str()).collect()
}

#[test]
fn flags_a_file_starting_with_iga() {
    let repo = repo_with(&[("assets/a.arc", starting_with(b"IGA\x1a"))]);
    let findings = scan(repo.path());
    assert_eq!(paths(&findings), ["assets/a.arc"]);
    assert!(findings[0].1.contains("IGA archive"), "{findings:?}");
}

#[test]
fn flags_a_big_endian_iga() {
    // Every .pak on Swap Force, SuperChargers and Imaginators starts this way.
    let repo = repo_with(&[("a.pak", starting_with(b"\x1aAGI"))]);
    let findings = scan(repo.path());
    assert_eq!(paths(&findings), ["a.pak"]);
    assert!(findings[0].1.contains("big-endian"), "{findings:?}");
}

#[test]
fn flags_a_gzip_whose_inflated_head_is_rrc() {
    let repo = repo_with(&[("capture.rrc.gz", gzip(&starting_with(b"RRC")))]);
    let findings = scan(repo.path());
    assert_eq!(paths(&findings), ["capture.rrc.gz"]);
    assert_eq!(findings[0].1, "gzip of a RPCS3 RSX capture");
}

fn zstd(bytes: &[u8]) -> Vec<u8> {
    zstd::encode_all(bytes, 1).unwrap()
}

/// A savestate's head (the magic, then the subsystem version list) followed by
/// `len` bytes of xorshift noise over 32 values: 5 bits a byte, so zstd keeps a
/// block compressed but can't get a 128 KiB one under 64 KiB.
fn savestate(len: usize) -> Vec<u8> {
    let mut bytes = b"RPCS3SAV\x01\x00\x13\x00".to_vec();
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    bytes.extend((0..len).map(|_| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 32) as u8 & 0x1f
    }));
    bytes
}

#[test]
fn flags_a_savestate_raw_gzipped_and_zstd_compressed() {
    // The noise makes the zstd frame's first block a compressed one bigger than
    // HEAD, which only the longer zstd head reaches (checked: with ZSTD_HEAD at
    // 64 KiB this test fails).
    let state = savestate(1 << 20);
    let zst = zstd(&state);
    assert!(zst.len() as u64 > HEAD, "{}", zst.len());
    let repo = repo_with(&[
        ("BLUS30968_1_0.SAVESTAT", state.clone()),
        ("BLUS30968_1_0.SAVESTAT.gz", gzip(&state)),
        ("BLUS30968_1_0.SAVESTAT.zst", zst),
        ("small.SAVESTAT.zst", zstd(&savestate(16))),
    ]);
    let mut findings = scan(repo.path());
    findings.sort();
    assert_eq!(
        findings,
        [
            ("BLUS30968_1_0.SAVESTAT", "RPCS3 savestate"),
            ("BLUS30968_1_0.SAVESTAT.gz", "gzip of a RPCS3 savestate"),
            ("BLUS30968_1_0.SAVESTAT.zst", "zstd of a RPCS3 savestate"),
            ("small.SAVESTAT.zst", "zstd of a RPCS3 savestate"),
        ]
        .map(|(p, w)| (p.to_string(), w.to_string()))
    );
}

#[test]
fn passes_a_zstd_file_that_isnt_a_state() {
    let mut text = b"plain notes, zstd-compressed\n".repeat(10_000);
    text.extend(savestate(4096).iter().skip(8)); // the state's body without its magic
    let repo = repo_with(&[
        ("notes.zst", zstd(&text)),
        ("empty.zst", zstd(b"")),
        ("broken.zst", vec![0x28, 0xb5, 0x2f, 0xfd, 0xff, 0xff]),
    ]);
    assert_eq!(scan(repo.path()), Vec::<(String, String)>::new());
}

#[test]
fn flags_a_zstd_of_a_gzipped_capture() {
    let repo = repo_with(&[("c.rrc.gz.zst", zstd(&gzip(&starting_with(b"RRC"))))]);
    let findings = scan(repo.path());
    assert_eq!(paths(&findings), ["c.rrc.gz.zst"]);
    assert_eq!(findings[0].1, "zstd of a gzip of a RPCS3 RSX capture");
}

#[test]
fn flags_a_staged_ktx2() {
    // The extract keeps the disc's textures in KTX2 (AE.3): one staged by
    // mistake, under any name, is caught by its identifier.
    let repo = repo_with(&[(
        "textures/0f3a.bin",
        starting_with(b"\xabKTX 20\xbb\r\n\x1a\n"),
    )]);
    let findings = scan(repo.path());
    assert_eq!(paths(&findings), ["textures/0f3a.bin"]);
    assert!(findings[0].1.contains("KTX2"), "{findings:?}");
    // KTX 1 isn't what the extract writes, and isn't flagged.
    let repo = repo_with(&[("old.ktx", starting_with(b"\xabKTX 11\xbb\r\n\x1a\n"))]);
    assert_eq!(scan(repo.path()), Vec::<(String, String)>::new());
}

#[test]
fn flags_the_extracts_bare_mpeg_audio() {
    // The sounds part (AR.5) keeps the disc's MPEG frames as `.mp3` with no
    // tag, and a bank's sample has the same frames with zeros between: either,
    // staged under any name, is caught by its first two frame headers.
    use guac_formats::mpeg::builder::stream;
    let repo = repo_with(&[("a/9e0a.mp3", stream(4, 0)), ("b/sample.bin", stream(4, 3))]);
    let findings = scan(repo.path());
    assert_eq!(paths(&findings), ["a/9e0a.mp3", "b/sample.bin"]);
    assert!(findings[0].1.contains("MPEG"), "{findings:?}");
    // One valid-looking header followed by something else isn't flagged.
    let mut lone = stream(1, 0);
    lone.extend(b"plain text after one header");
    let repo = repo_with(&[("lone.bin", lone)]);
    assert_eq!(scan(repo.path()), Vec::<(String, String)>::new());
}

#[test]
fn flags_a_big_endian_ppc64_elf() {
    let repo = repo_with(&[("EBOOT.elf", elf(2, 2, EM_PPC64))]);
    let findings = scan(repo.path());
    assert_eq!(paths(&findings), ["EBOOT.elf"]);
    assert!(findings[0].1.contains("PPC64"), "{findings:?}");
}

#[test]
fn flags_every_listed_magic() {
    let names: Vec<String> = (0..GAME_MAGICS.len()).map(|i| format!("f{i}")).collect();
    let files: Vec<(&str, Vec<u8>)> = names
        .iter()
        .zip(GAME_MAGICS)
        .map(|(name, (magic, _))| (name.as_str(), starting_with(magic)))
        .collect();
    assert_eq!(scan(repo_with(&files).path()).len(), GAME_MAGICS.len());
}

#[test]
fn flags_nested_gzip() {
    let repo = repo_with(&[("x.gz.gz", gzip(&gzip(&starting_with(b"FSB5"))))]);
    let findings = scan(repo.path());
    assert_eq!(paths(&findings), ["x.gz.gz"]);
    assert_eq!(findings[0].1, "gzip of a gzip of a FMOD sound bank");
}

#[test]
fn reads_the_index_not_the_working_tree() {
    let repo = repo_with(&[("staged.bin", starting_with(b"BIKi"))]);
    fs::write(
        repo.path().join("staged.bin"),
        b"clean now, but not in the index",
    )
    .unwrap();
    assert_eq!(paths(&scan(repo.path())), ["staged.bin"]);
}

#[test]
fn reads_blobs_bigger_than_the_head_and_stays_in_step() {
    // Each big blob is drained past its head; if it weren't, the next object's
    // header would be read out of the middle of it.
    let mut big_clean = vec![0u8; 3 * HEAD as usize];
    big_clean[..5].copy_from_slice(b"plain");
    let mut big_bink = starting_with(b"BIKi");
    big_bink.resize(3 * HEAD as usize + 7, 0xaa);
    let repo = repo_with(&[
        ("a.bin", big_clean),
        ("b.bik", big_bink),
        ("c.arc", starting_with(b"IGA\x1a")),
    ]);
    assert_eq!(paths(&scan(repo.path())), ["b.bik", "c.arc"]);
}

#[test]
fn flags_a_file_committed_then_deleted() {
    // The index is clean again, but the push would still send commit A.
    let repo = repo_with(&[
        ("README.md", b"hi\n".to_vec()),
        ("x.arc", starting_with(b"IGA\x1a")),
    ]);
    commit(repo.path(), "A");
    git(repo.path(), &["rm", "-q", "x.arc"]);
    commit(repo.path(), "B");
    assert_eq!(paths(&scan(repo.path())), ["x.arc"]);
}

#[test]
fn flags_a_committed_file_only_unstaged() {
    // `git rm --cached` alone cleans the index, not HEAD.
    let repo = repo_with(&[("x.arc", starting_with(b"IGA\x1a"))]);
    commit(repo.path(), "A");
    git(repo.path(), &["rm", "-q", "--cached", "x.arc"]);
    assert_eq!(paths(&scan(repo.path())), ["x.arc"]);
}

#[test]
fn flags_a_blob_on_another_local_branch() {
    // HEAD never had it, but `git push origin side` or `--all` would send it.
    let repo = repo_with(&[("README.md", b"hi\n".to_vec())]);
    commit(repo.path(), "base");
    git(repo.path(), &["checkout", "-q", "-b", "side"]);
    fs::write(repo.path().join("x.bik"), starting_with(b"BIKi")).unwrap();
    git(repo.path(), &["add", "x.bik"]);
    commit(repo.path(), "side");
    git(repo.path(), &["checkout", "-q", "-"]);
    assert_eq!(paths(&scan(repo.path())), ["x.bik"]);
}

#[test]
fn leaves_history_a_remote_already_has() {
    // Already pushed is past what a guard can stop, and walking it would make
    // every run cost the whole history.
    let repo = repo_with(&[("x.arc", starting_with(b"IGA\x1a"))]);
    commit(repo.path(), "A");
    git(
        repo.path(),
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    git(repo.path(), &["rm", "-q", "x.arc"]);
    commit(repo.path(), "B");
    assert_eq!(scan(repo.path()), Vec::<(String, String)>::new());
}

/// openspec AS.3500: a story slot, raw and gzipped, as `oracle save slot`
/// writes one (whole words, FNV-1a trailer), built here from zeros and a
/// counter, no save's bytes; the same words under a trailer that doesn't sum
/// pass.
#[test]
fn flags_a_story_save_slot() {
    let mut slot: Vec<u8> = (0..178u32).flat_map(|w| (w * 3).to_be_bytes()).collect();
    let sum = fnv1a(&slot);
    let mut wrong = slot.clone();
    slot.extend_from_slice(&sum.to_be_bytes());
    wrong.extend_from_slice(&(sum ^ 1).to_be_bytes());
    let repo = repo_with(&[
        ("E_SLOT_1", slot.clone()),
        ("slot.gz", gzip(&slot)),
        ("near.bin", wrong),
    ]);
    let mut findings = paths(&scan(repo.path()))
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
    findings.sort();
    assert_eq!(findings, ["E_SLOT_1", "slot.gz"]);
}

#[test]
fn passes_a_repo_with_none_of_them() {
    let repo = repo_with(&[
        (
            "README.md",
            b"docs name IGA\x1a and RRC mid-file\n".to_vec(),
        ),
        ("notes.txt.gz", gzip(b"plain text, gzipped")),
        ("broken.gz", vec![0x1f, 0x8b, 0, 0]),
        ("host.elf", elf(2, 1, 62)),    // little-endian x86-64
        ("ppc32.elf", elf(1, 2, 20)),   // big-endian 32-bit PPC
        ("sparc64.elf", elf(2, 2, 43)), // big-endian 64-bit, not PPC
        ("empty", Vec::new()),
        ("nested/dir/data.bin", vec![0xde, 0xad, 0xbe, 0xef]),
    ]);
    // Committed, so the history walk runs too and finds the same clean blobs.
    commit(repo.path(), "clean");
    // Untracked files aren't the guard's business: nothing pushes them.
    fs::write(repo.path().join("untracked.arc"), starting_with(b"IGA\x1a")).unwrap();
    assert_eq!(scan(repo.path()), Vec::<(String, String)>::new());
}
