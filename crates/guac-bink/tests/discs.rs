//! The container reader over every Bink file on the discs (AW.7): each file
//! whose first three bytes are `BIK` or `KB2`, whatever its name, has its
//! header read and every frame split. Read in place and never written; one
//! frame in memory at a time, so the 4 GiB of movies never load at once.
//!
//! `#[ignore]`d: it needs the dumps. Run with `GUAC_DUMP_DIRS` (colon-separated
//! folders, the game_discs folder on the Mac) and `--profile disc`.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use guac_bink::{Family, Header};

/// Every regular file under `root`, symlinks not followed.
fn walk(root: &Path, out: &mut Vec<PathBuf>) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        for entry in entries {
            let entry = entry.unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
            let ty = entry.file_type().unwrap();
            if ty.is_dir() {
                stack.push(entry.path());
            } else if ty.is_file() {
                out.push(entry.path());
            }
        }
    }
}

/// The file's first `n` bytes, or all of a shorter file, which the reader then
/// refuses by what's missing.
fn prefix(file: &mut File, n: u64) -> Vec<u8> {
    file.seek(SeekFrom::Start(0)).unwrap();
    let mut buf = Vec::new();
    file.by_ref().take(n).read_to_end(&mut buf).unwrap();
    buf
}

#[derive(Default)]
struct Tally {
    files: u64,
    frames: u64,
    keyframes: u64,
    multi_keyframe_files: u64,
    first_not_key: u64,
    audio_packets: u64,
    empty_video: u64,
    unaligned_packets: u64,
    over_largest_decoded: u64,
    largest_frame_off: u64,
}

#[test]
#[ignore = "reads every Bink file under GUAC_DUMP_DIRS"]
fn every_bink_file_on_the_discs_reads_and_splits() {
    let dirs = std::env::var("GUAC_DUMP_DIRS").expect(
        "GUAC_DUMP_DIRS is unset: name the folder(s) holding the disc dumps, colon-separated",
    );
    let mut paths = Vec::new();
    for dir in dirs.split(':').filter(|d| !d.is_empty()) {
        walk(Path::new(dir), &mut paths);
    }
    paths.sort();

    let mut by_kind: BTreeMap<String, Tally> = BTreeMap::new();
    let mut buf = Vec::new();
    for path in &paths {
        let mut file = File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut magic = [0u8; 3];
        if file.read_exact(&mut magic).is_err() || !(&magic == b"BIK" || &magic == b"KB2") {
            continue;
        }
        let len = file.metadata().unwrap().len();
        let mut head = prefix(&mut file, 64);
        let header = loop {
            match Header::read(&head) {
                Ok(h) => break h,
                Err(e) => match e.needs_more() {
                    Some(total) if total <= len => head = prefix(&mut file, total),
                    _ => panic!("{}: {e}", path.display()),
                },
            }
        };
        assert_eq!(
            header.file_size(),
            len,
            "{}: the header's size isn't the file's",
            path.display()
        );
        let family = match header.family() {
            Family::Bink1 => "BIK",
            Family::Bink2 => "KB2",
        };
        let t = by_kind
            .entry(format!("{family}{}", header.revision() as char))
            .or_default();
        t.files += 1;

        let mut longest = 0;
        t.multi_keyframe_files += u64::from(header.keyframe_count() > 1);
        t.first_not_key += u64::from(header.is_keyframe(0) != Some(true));
        for f in header.frames() {
            let n = (f.range.end - f.range.start) as usize;
            longest = longest.max(n);
            buf.resize(n, 0);
            file.seek(SeekFrom::Start(f.range.start)).unwrap();
            file.read_exact(&mut buf).unwrap();
            let parts = header
                .split_frame(f.index, &buf)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            t.frames += 1;
            t.keyframes += u64::from(f.keyframe);
            if parts.video().is_empty() {
                t.empty_video += 1;
            }
            if parts.video().len() % 4 != 0 {
                t.unaligned_packets += 1;
            }
            for (k, p) in parts.audio_packets().iter().enumerate() {
                let Some(p) = p else { continue };
                t.audio_packets += 1;
                if (p.data().len() + 4) % 4 != 0 {
                    t.unaligned_packets += 1;
                }
                if p.decoded_bytes() > header.tracks()[k].largest_decoded_packet() {
                    t.over_largest_decoded += 1;
                }
            }
        }
        if longest as u64 != u64::from(header.largest_frame()) {
            t.largest_frame_off += 1;
        }
    }

    let mut files = 0;
    let mut frames = 0;
    for (kind, t) in &by_kind {
        println!(
            "{kind}: {} files, {} frames, {} keyframes, {} files with more than one, \
             {} audio packets; {} files whose frame 0 isn't a keyframe, \
             {} empty video packets, {} packets not whole words, \
             {} audio packets over their track's largest, \
             {} files whose largest-frame field isn't their longest frame",
            t.files,
            t.frames,
            t.keyframes,
            t.multi_keyframe_files,
            t.audio_packets,
            t.first_not_key,
            t.empty_video,
            t.unaligned_packets,
            t.over_largest_decoded,
            t.largest_frame_off
        );
        files += t.files;
        frames += t.frames;
    }
    println!("total: {files} files, {frames} frames");
    let count = |k: &str| by_kind.get(k).map_or((0, 0), |t| (t.files, t.frames));
    // Measured by this walk on 2026-12-10 (AW.7). docs/native/bink/README.md
    // says 494 files, 569,640 frames and 271 KB2i files of 317,519 frames: its
    // count missed Trap Team's movies/beenoxlogo.avi (KB2i, 201 frames), and
    // AW.40 restates the page.
    assert_eq!(count("BIKi"), (133, 138_936));
    assert_eq!(count("KB2f"), (18, 19_916));
    assert_eq!(count("KB2g"), (72, 93_269));
    assert_eq!(count("KB2i"), (272, 317_720));
    assert_eq!((files, frames), (495, 569_841));
}
