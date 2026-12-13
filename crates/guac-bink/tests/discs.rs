//! The container reader over every Bink file on the discs (AW.7): each file
//! whose first three bytes are `BIK` or `KB2`, whatever its name, has its
//! header read and every frame split. Read in place and never written; one
//! frame in memory at a time, so the discs' 19.4 GiB of frames (20,820,458,176
//! bytes, summed by `discs_seek.rs`, AW.183) never load at once.
//!
//! It asserts what docs/native/bink/container.md cites `[probe:container]` and
//! this test for: the layout on every file and frame, and the counts. Each
//! check names the file (and frame) it fails on.
//!
//! `#[ignore]`d: it needs the dumps. Run with `GUAC_DUMP_DIRS` (colon-separated
//! folders, the game_discs folder on the Mac; the process environment or the
//! repo's `.env.dev`) and `--profile disc`.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use guac_bink::harness::dev_env;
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

/// The file's first `n` bytes, or all of a shorter file.
fn prefix(file: &mut File, n: u64) -> Vec<u8> {
    file.seek(SeekFrom::Start(0)).unwrap();
    let mut buf = Vec::new();
    file.by_ref().take(n).read_to_end(&mut buf).unwrap();
    buf
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

#[derive(Default)]
struct Tally {
    files: u64,
    frames: u64,
    keyframes: u64,
    multi_keyframe_files: u64,
    audio_packets: u64,
}

#[test]
#[ignore = "reads every Bink file under GUAC_DUMP_DIRS"]
fn every_bink_file_on_the_discs_reads_and_splits() {
    let dirs = dev_env("GUAC_DUMP_DIRS").expect(
        "GUAC_DUMP_DIRS is unset (process env or .env.dev): name the folder(s) holding the disc \
         dumps, colon-separated",
    );
    let mut paths = Vec::new();
    for dir in dirs.to_string_lossy().split(':').filter(|d| !d.is_empty()) {
        walk(Path::new(dir), &mut paths);
    }
    paths.sort();

    let mut by_kind: BTreeMap<String, Tally> = BTreeMap::new();
    let mut extra_words: BTreeMap<Option<u32>, u64> = BTreeMap::new();
    let mut buf = Vec::new();
    for path in &paths {
        let mut file = File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut magic = [0u8; 3];
        if file.read_exact(&mut magic).is_err() || !(&magic == b"BIK" || &magic == b"KB2") {
            continue;
        }
        let p = path.display();
        let len = file.metadata().unwrap().len();
        let mut head = prefix(&mut file, 64);
        let header = loop {
            match Header::read(&head, len) {
                Ok(h) => break h,
                Err(e) => match e.needs_more() {
                    Some(total) if total > head.len() as u64 && total <= len => {
                        head = prefix(&mut file, total)
                    }
                    _ => panic!("{p}: {e}"),
                },
            }
        };
        assert_eq!(
            header.file_size(),
            len,
            "{p}: the size field isn't the file's"
        );
        let family = match header.family() {
            Family::Bink1 => "BIK",
            Family::Bink2 => "KB2",
        };
        let t = by_kind
            .entry(format!("{family}{}", header.revision() as char))
            .or_default();
        t.files += 1;

        // The header's words the reader keeps no field for, from the prefix
        // it read them from (which holds the whole index).
        let n = header.tracks().len();
        let frames = header.frame_count();
        assert_eq!(le32(&head, 16), frames, "{p}: the second frame count");
        let index_at = if header.extra().is_some() { 48 } else { 44 } + 12 * n;
        let end_word = le32(&head, index_at + 4 * frames as usize);
        assert_eq!(end_word & 1, 0, "{p}: the end entry has the keyframe bit");
        assert!(n <= 15, "{p}: {n} tracks");
        for (k, track) in header.tracks().iter().enumerate() {
            assert_ne!(
                track.flags() & 0x4000,
                0,
                "{p}: track {k}'s flags {:#x}",
                track.flags()
            );
        }
        assert!(
            matches!(header.extra(), None | Some(0x0204_0c00 | 0x0204_0300)),
            "{p}: extra word {:#x?}",
            header.extra()
        );
        *extra_words.entry(header.extra()).or_default() += 1;

        // The bit itself, which container.md cites this walk for: the reader
        // answers true for frame 0 whatever the bit says (AW.57).
        assert_eq!(
            le32(&head, index_at) & 1,
            1,
            "{p}: entry 0 lacks the keyframe bit"
        );
        t.multi_keyframe_files += u64::from(header.keyframe_count() > 1);
        let mut longest = 0u64;
        for f in header.frames() {
            let f = f.unwrap_or_else(|e| panic!("{p}: {e}"));
            let i = f.index;
            let len = f.range.end - f.range.start;
            longest = longest.max(len);
            buf.resize(len as usize, 0);
            file.seek(SeekFrom::Start(f.range.start)).unwrap();
            file.read_exact(&mut buf).unwrap();
            let parts = header
                .split_frame(i, &buf)
                .unwrap_or_else(|e| panic!("{p}: {e}"));
            t.frames += 1;
            t.keyframes += u64::from(f.keyframe);
            assert!(!parts.video().is_empty(), "{p} frame {i}: no video packet");
            assert_eq!(
                parts.video().len() % 4,
                0,
                "{p} frame {i}: video not whole words"
            );
            for (k, a) in parts.audio_packets().iter().enumerate() {
                let Some(a) = a else { continue };
                t.audio_packets += 1;
                assert_eq!(
                    a.bytes().len() % 4,
                    0,
                    "{p} frame {i}: track {k} not whole words"
                );
                assert!(
                    a.decoded_bytes() <= header.tracks()[k].largest_decoded_packet(),
                    "{p} frame {i}: track {k} decodes past its track's largest"
                );
            }
        }
        assert_eq!(
            longest,
            u64::from(header.largest_frame()),
            "{p}: largest-frame field"
        );
        assert_eq!(longest, header.longest_frame(), "{p}: the longest frame");
    }

    let mut files = 0;
    let mut frames = 0;
    for (kind, t) in &by_kind {
        println!(
            "{kind}: {} files, {} frames, {} keyframes, {} files with more than one, {} audio \
             packets",
            t.files, t.frames, t.keyframes, t.multi_keyframe_files, t.audio_packets
        );
        files += t.files;
        frames += t.frames;
    }
    println!("total: {files} files, {frames} frames");
    for (word, n) in &extra_words {
        let word = word.map_or("none".to_string(), |w| format!("{w:#010x}"));
        println!("extra word {word}: {n} files");
    }
    let count = |k: &str| {
        by_kind.get(k).map_or((0, 0, 0, 0, 0), |t| {
            (
                t.files,
                t.frames,
                t.keyframes,
                t.multi_keyframe_files,
                t.audio_packets,
            )
        })
    };
    // Measured by this walk, 2026-12-10 (AW.7, AW.50): files, frames,
    // keyframes, files with more than one keyframe, audio packets. AW.1's
    // count (494 files, 569,640 frames, 271 KB2i files of 317,519) walked by
    // extension and missed Trap Team's movies/beenoxlogo.avi (KB2i, 201
    // frames); AW.40 restated the pages from this walk.
    assert_eq!(count("BIKi"), (133, 138_936, 133, 0, 999_451));
    assert_eq!(count("KB2f"), (18, 19_916, 149, 9, 227_943));
    assert_eq!(count("KB2g"), (72, 93_269, 240, 59, 1_143_576));
    assert_eq!(count("KB2i"), (272, 317_720, 510, 139, 2_666_681));
    assert_eq!((files, frames), (495, 569_841));
    // container.md: 207 of the 362 Bink 2 files can be sought into.
    let multi: u64 = ["KB2f", "KB2g", "KB2i"].map(|k| count(k).3).iter().sum();
    assert_eq!(multi, 207);
    // container.md's extra word: present only for KB2i, one of two values.
    assert_eq!(
        extra_words,
        BTreeMap::from([
            (None, 223),
            (Some(0x0204_0300), 54),
            (Some(0x0204_0c00), 218)
        ])
    );
}
