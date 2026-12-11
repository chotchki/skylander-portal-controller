//! The `guac-extract` binary's bink verbs run as a process on a movie built
//! in code (nothing from a disc, outputs in a temp folder): what it prints is
//! the library's text, and its exit codes split a refusal (1) from a bad
//! command line (2). A print dropped from `main` shows only here.

use std::path::Path;
use std::process::{Command, Output};

use guac_bink::audio_dct::TrackParams;
use guac_bink::audio_dct::writer::{self as aw, HeadValue};
use guac_bink::fixtures::{AudioSpec, FrameSpec, Movie, TrackSpec};
use guac_bink::video1::writer::{self as vw, Block, Picture, PlaneSpec};
use guac_bink::{Family, Header};
use guac_extract::bink::{self, Request};

const STEREO: u16 = 0x7000;

/// Three 32 by 24 pictures at Eruptor's rate and one stereo track whose
/// packets decode past the movie's end (2, 1 and 1 blocks: 7,680 samples a
/// channel against 4,401), so the report's counts differ.
fn movie() -> Vec<u8> {
    let p = TrackParams::new(
        Family::Bink1,
        b'i',
        48_000,
        STEREO,
        guac_bink::audio_dct::MAX_LARGEST_DECODED,
    )
    .unwrap();
    let block = aw::Block::new(
        (0..p.channels())
            .map(|c| {
                aw::channel(
                    &p,
                    [HeadValue::new(20, 1 << 22, false), HeadValue::ZERO],
                    40,
                    &[(4 + c, 4), (9 + 2 * c, -2)],
                    3,
                )
            })
            .collect(),
    );
    let picture = Picture {
        y: PlaneSpec::grid(4, 3, |x, y| Block::Fill((9 * (x + 4 * y)) as u8)),
        v: PlaneSpec::grid(2, 2, |_, _| Block::Fill(100)),
        u: PlaneSpec::grid(2, 2, |_, _| Block::Fill(50)),
    };
    let mut m = Movie::new(Family::Bink1, b'i', 32, 24)
        .rate(1_087_911, 33_250)
        .track(TrackSpec::new(STEREO, 48_000, 0, aw::decoded_for(&p, 8)));
    for f in 0..3 {
        let blocks = vec![block.clone(); if f == 0 { 2 } else { 1 }];
        let audio = AudioSpec::new(aw::decoded_for(&p, blocks.len()), aw::bitstream(&blocks));
        m = m.frame(FrameSpec::new(
            f == 0,
            vec![Some(audio)],
            vw::packet(32, 24, &picture),
        ));
    }
    m.build()
}

fn guac_extract(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_guac-extract"))
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap()
}

#[test]
fn the_bink_verbs_print_the_librarys_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let bytes = movie();
    let input = tmp.path().join("m.bik");
    std::fs::write(&input, &bytes).unwrap();
    let os = |s: &'static str| std::ffi::OsStr::new(s);
    let path = |p: &Path| p.as_os_str().to_owned();

    let out = guac_extract(&[os("bink"), os("info"), &path(&input)]);
    assert!(out.status.success(), "{}", text(out.stderr));
    let header = Header::read(&bytes, bytes.len() as u64).unwrap();
    assert_eq!(text(out.stdout), bink::info_text(&header));

    let (v, a) = (tmp.path().join("m.y4m"), tmp.path().join("m.wav"));
    let args = [
        os("bink"),
        os("convert"),
        &path(&input),
        os("--video"),
        &path(&v),
        os("--audio"),
        &path(&a),
    ];
    let out = guac_extract(&args);
    assert!(out.status.success(), "{}", text(out.stderr));
    let printed = text(out.stdout);
    let (lines, took) = printed
        .rsplit_once("took        ")
        .unwrap_or_else(|| panic!("no took line: {printed}"));
    assert!(took.ends_with(" s\n"), "{took}");
    // The same conversion through the library: what the binary printed.
    let r = bink::convert(&Request {
        input: input.clone(),
        video: Some(v.clone()),
        audio: Some(a.clone()),
        track: None,
    })
    .unwrap();
    assert_eq!(lines, bink::report_text(&r));
    assert!(lines.contains("4401 samples a channel of the movie's 4401, 7680 decoded"));

    // A refusal: exit 1, the error's code on stderr, nothing on stdout.
    let out = guac_extract(&[
        os("bink"),
        os("convert"),
        &path(&input),
        os("--video"),
        &path(tmp.path()),
    ]);
    assert_eq!(out.status.code(), Some(1));
    let err = text(out.stderr);
    assert!(
        err.contains("GUAC-E-BINK-OUTPUT") && err.contains("is a folder"),
        "{err}"
    );
    assert!(out.stdout.is_empty());
    // A command line the verb can't run: exit 2 and the reason.
    let out = guac_extract(&[os("bink"), os("convert"), &path(&input), os("--video")]);
    assert_eq!(out.status.code(), Some(2));
    let err = text(out.stderr);
    assert!(err.contains("bink convert: --video needs a value"), "{err}");
    assert!(out.stdout.is_empty());
}

/// `--video /dev/stdout` (AW.156): into a pipe, stdout carries the Y4M alone
/// and the report goes to stderr, where it used to follow the last frame;
/// with stdout redirected to a file (macOS names it `/dev/fd/<name>`, whose
/// real place no check can read) it is refused by name before the movie is
/// read, the file left empty.
#[cfg(unix)]
#[test]
fn a_y4m_into_stdout_carries_the_y4m_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("m.bik");
    std::fs::write(&input, movie()).unwrap();
    let os = |s: &'static str| std::ffi::OsStr::new(s);
    let args = [
        os("bink"),
        os("convert"),
        input.as_os_str(),
        os("--video"),
        os("/dev/stdout"),
    ];
    let out = guac_extract(&args);
    assert!(out.status.success(), "{}", text(out.stderr));
    let file = tmp.path().join("m.y4m");
    let r = bink::convert(&Request {
        input: input.clone(),
        video: Some(file.clone()),
        audio: None,
        track: None,
    })
    .unwrap();
    let want = std::fs::read(&file).unwrap();
    assert!(
        out.stdout == want,
        "stdout holds {} bytes, the Y4M {}; its tail: {:?}",
        out.stdout.len(),
        want.len(),
        String::from_utf8_lossy(&out.stdout[out.stdout.len().saturating_sub(80)..])
    );
    let err = text(out.stderr);
    assert!(
        err.contains("(3 frames, ") && err.contains("took "),
        "{err}"
    );
    assert!(bink::report_text(&r).starts_with("video       "));

    #[cfg(target_os = "macos")]
    {
        let redirected = tmp.path().join("redirected.y4m");
        let out = Command::new(env!("CARGO_BIN_EXE_guac-extract"))
            .args(args)
            .stdout(std::fs::File::create(&redirected).unwrap())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        let err = text(out.stderr);
        assert!(
            err.contains("GUAC-E-BINK-OUTPUT") && err.contains("through a descriptor"),
            "{err}"
        );
        assert_eq!(std::fs::read(&redirected).unwrap(), b"");
    }
}
