//! The comparison harness over the discs (AW.8): the disc tests' front end on
//! [`guac_bink::harness`], beside `examples/bink_cmp.rs`.
//!
//! `#[ignore]`d: they read the dumps (`GUAC_DUMP_DIRS`, colon-separated) and
//! run the references (`GUAC_FFMPEG`, default `/opt/homebrew/bin/ffmpeg`;
//! `GUAC_BINK2_REF` for Bink 2 pictures), each from the process environment
//! or the repo's `.env.dev`. Run with `--profile disc`. `GUAC_BINK_ONLY`
//! keeps the files whose path holds that text. Nothing decoded is written
//! anywhere: the reference's output is read from a pipe.
//!
//! Bink 2 pictures are compared like the reference
//! ([`harness::compare_video_like_the_reference`]), which needs the
//! decoder's test-only switches: this test has them through the crate's
//! dev-dependency on itself with `test-fixtures`, never through `harness`.

use std::path::{Path, PathBuf};

use guac_bink::harness::{
    self, AudioOutcome, BINK2_KEY, Measure, NoMeasure, Options, Verdict, VideoOutcome, bink_files,
    dev_env,
};

fn dump_dirs() -> Vec<PathBuf> {
    let dirs = dev_env("GUAC_DUMP_DIRS").expect(
        "GUAC_DUMP_DIRS is unset (process env or .env.dev): name the folder(s) holding the disc \
         dumps, colon-separated",
    );
    dirs.to_string_lossy()
        .split(':')
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Every file answers video and every audio track, each equal or unsupported
/// (or, for Bink 2 pictures, that `GUAC_BINK2_REF` is unset when it is).
/// Bink 1 pictures (AW.10) and every audio track (AW.9) must equal their
/// reference, and Bink 2 `g` and `i` pictures (AW.11, AW.12), decoded with the
/// reference's V14 and V18 faults reproduced as `tests/discs_video2.rs` does,
/// must equal it byte for byte (AW.165).
///
/// The Bink 2 differences that print for RAD to judge instead
/// ([`VideoReport::for_rad`](guac_bink::harness::VideoReport::for_rad)) are
/// on a picture the reference misreads, by video2.md's condition (a one-slice
/// `g` picture, 6.1, 6.3 and V8), and any on a `KB2f` movie (AW.14), of any
/// size and at any frame: the reference is no measure of revision `f`
/// (video2f.md 11), RAD's frames are, and `tests/discs_video2.rs` judges every
/// `f` frame by them. Any other difference fails, one the decoder as it ships
/// would leave to RAD included, and so does a crash, a short or long stream or
/// a shape.
#[test]
#[ignore = "reads every Bink file under GUAC_DUMP_DIRS and runs the references"]
fn every_bink_file_answers_the_harness() {
    let key_set = dev_env(BINK2_KEY).is_some_and(|v| !v.is_empty());
    let only = std::env::var("GUAC_BINK_ONLY").unwrap_or_default();
    let opts = Options {
        env: dev_env,
        ..Options::default()
    };
    let mut bad = Vec::new();
    let mut for_rad = Vec::new();
    let mut tally: std::collections::BTreeMap<(String, &str, Verdict), u64> = Default::default();
    for dir in dump_dirs() {
        for file in bink_files(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
            if !file.path.to_string_lossy().contains(&only) {
                continue;
            }
            let name = file.path.display().to_string();
            let v = harness::compare_video_like_the_reference(&file.path, &opts);
            let no_key =
                matches!(&v.outcome, VideoOutcome::NoReference(w) if w.starts_with(BINK2_KEY));
            let rads = matches!(
                v.measure(),
                Some(Measure::Rad(NoMeasure::OneSliceG | NoMeasure::RevisionF))
            );
            if v.for_rad() && rads {
                for_rad.push(v.line(&name));
            } else if !(matches!(v.verdict(), Verdict::Equal | Verdict::Unsupported)
                || (no_key && !key_set))
            {
                bad.push(v.line(&name));
            }
            *tally.entry((file.tag(), "video", v.verdict())).or_default() += 1;
            let tracks = v.movie.map_or(0, |m| m.tracks);
            for t in 0..tracks {
                let a = harness::compare_audio(&file.path, t, &opts);
                if !matches!(a.verdict(), Verdict::Equal | Verdict::Unsupported) {
                    bad.push(a.line(&name));
                }
                *tally.entry((file.tag(), "audio", a.verdict())).or_default() += 1;
            }
        }
    }
    for ((tag, what, verdict), n) in &tally {
        println!("{tag} {what}: {n} {verdict:?}");
    }
    println!("{} first differences for RAD to judge", for_rad.len());
    for line in &for_rad {
        println!("  {line}");
    }
    assert!(
        tally.values().sum::<u64>() > 0,
        "no Bink file under GUAC_DUMP_DIRS"
    );
    assert!(
        bad.is_empty(),
        "{} answers neither equal nor unsupported:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// The harness's framing against the real reference: stock FFmpeg's raw
/// output for Giants' `eruptor.mov` (a 1280 by 720 Bink 1 intro, under a
/// path with spaces) is exactly the header's frame count of whole frames.
#[test]
#[ignore = "runs stock FFmpeg over a Giants intro read in place"]
fn stock_ffmpeg_gives_a_giants_intro_at_the_harness_frame_size() {
    let intro = dump_dirs()
        .into_iter()
        .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
        .map(|e| e.path().join("PS3_GAME/USRDIR/movies/eruptor.mov"))
        .find(|p| p.is_file())
        .expect("no */PS3_GAME/USRDIR/movies/eruptor.mov under GUAC_DUMP_DIRS");
    assert!(intro.to_string_lossy().contains(' '), "{}", intro.display());
    let opts = Options {
        reference_only: true,
        env: dev_env,
        ..Options::default()
    };
    let r = harness::compare_video(&intro, &opts);
    println!("{}", r.line(&display(&intro)));
    let m = r.movie.expect("the header reads");
    assert_eq!(
        (m.tag(), m.width, m.height),
        ("BIKi".to_string(), 1280, 720)
    );
    assert_eq!(
        r.outcome,
        VideoOutcome::Counted { stopped: false },
        "{}",
        r.line("eruptor.mov")
    );
    assert_eq!(r.compared, m.frames);
    // And its sound: the reference starts and the track opens to our seam.
    let a = harness::compare_audio(&intro, 0, &opts);
    println!("{}", a.line(&display(&intro)));
    assert!(
        matches!(
            a.outcome,
            AudioOutcome::Unsupported(_) | AudioOutcome::Equal { .. }
        ),
        "{}",
        a.line("eruptor.mov")
    );
}

fn display(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}
